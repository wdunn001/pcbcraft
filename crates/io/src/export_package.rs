//! Export packages: name templates, the writer table and the package builder.
//! # Rules
//! - A `PackageDef` becomes a ZIP with a 256 file cap.
//! - [`CONTENT_FORMATS`] lists writer ids. A format with no writer is unavailable, with its reason and tracking issue.
//! - A package that uses an unavailable format never builds a partial file set.
//! - Unknown options are refused. `{date}` and `{rev}` come from project metadata.
//! - `stencil_cut` names files from the content name template, with default cut
//!   geometry from [`crate::StencilOptions`].
//! # Dependencies
//! - crates/doc/src/package_def.rs (`PackageDef`, `check_template`)
//! - crates/io/src/package.rs (`package_zip`, `package_manifest`, `PackageEntry`)
//! - crates/io/src/lib.rs (the writers)
//! - crates/io/src/gerber_job.rs (`gerber_job_at`, `with_fixed_clock`)
//! - crates/io/data/packages.json (the bundled records)
//! # Do not
//! - Add a writer id without a row in [`CONTENT_FORMATS`] and a branch in `render_content`.
//! - Read the wall clock or the file system while building.
use crate::package::{
    PACKAGE_CREATION_DATE, PACKAGE_CREATION_SECONDS, PackageEntry, package_manifest, package_zip,
};
use pcbcraft_doc::{PackageContent, PackageDef, Project, check_template};
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// Whether a writer exists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// The writer runs.
    Ready,
    /// The writer is a stub or missing: why, and the tracking issue on the fork.
    Unavailable(&'static str, u32),
}

/// One writer format a package content may name.
#[derive(Clone, Copy, Debug)]
pub struct ContentFormat {
    /// Stable id used in package records.
    pub id: &'static str,
    /// Plain English label for the file list.
    pub label: &'static str,
    /// Options it accepts, as (key, allowed values); the first value is the default.
    pub options: &'static [(&'static str, &'static [&'static str])],
    /// Whether it can run.
    pub status: Status,
}

const NAMING: &[(&str, &[&str])] = &[("naming", &["ucamco", "protel"])];
const NONE: &[(&str, &[&str])] = &[];
const fn ready(id: &'static str, label: &'static str) -> ContentFormat {
    ContentFormat {
        id,
        label,
        options: NONE,
        status: Status::Ready,
    }
}
const fn waiting(
    id: &'static str,
    label: &'static str,
    reason: &'static str,
    issue: u32,
) -> ContentFormat {
    ContentFormat {
        id,
        label,
        options: NONE,
        status: Status::Unavailable(reason, issue),
    }
}

/// Every writer format a package may name.
pub static CONTENT_FORMATS: &[ContentFormat] = &[
    ContentFormat {
        id: "gerber_layers",
        label: "Gerber layers",
        options: NAMING,
        status: Status::Ready,
    },
    ContentFormat {
        id: "gerber_drill",
        label: "Drill files",
        options: NAMING,
        status: Status::Ready,
    },
    ready("gerber_job", "Gerber job file"),
    ready("drill_map", "Drill map"),
    ready("fab_readme", "Fabrication readme"),
    ContentFormat {
        id: "bom_csv",
        label: "Bill of materials (CSV)",
        options: &[
            ("profile", &["generic"]),
            ("flavour", &["plain", "grouped"]),
            ("dnp", &["list", "exclude"]),
        ],
        status: Status::Ready,
    },
    ContentFormat {
        id: "bom_xlsx",
        label: "Bill of materials (spreadsheet)",
        options: &[("dnp", &["list", "exclude"])],
        status: Status::Ready,
    },
    ContentFormat {
        id: "cpl_csv",
        label: "Component placement (CSV)",
        options: &[("profile", &["prototype"])],
        status: Status::Ready,
    },
    ready("ipc2581", "IPC-2581 XML"),
    ready("odb", "ODB++ archive"),
    ready("ipc356", "IPC-D-356 test netlist"),
    ready("step", "STEP board"),
    ready("idf_board", "IDF board"),
    ready("dxf_board", "DXF drawing"),
    ready("pdf_schematic", "Schematic PDF"),
    ready("pdf_board", "Board PDF"),
    ready("stackup", "Stackup report"),
    ready("drill_chart", "Drill chart"),
    ready("fab_drawing", "Fab drawing"),
    waiting(
        "bom_contract",
        "Contract assembler BOM",
        "vendor BOM column profiles are not written yet",
        226,
    ),
    waiting(
        "cpl_contract",
        "Contract assembler placement",
        "placement file flavours (per side, inches, lower-left origin) are not written yet",
        228,
    ),
    ready("assembly_drawing_top", "Assembly drawing, top"),
    ready("assembly_drawing_bottom", "Assembly drawing, bottom"),
    waiting(
        "idf_library",
        "IDF library",
        "the IDF library file is not written yet",
        411,
    ),
    ready("paste_gerbers", "Paste layers"),
    ready("stencil_cut", "Stencil cut file"),
    ready("revision_notes", "Revision notes"),
];

/// The writer row for `id`.
pub fn content_format(id: &str) -> Option<&'static ContentFormat> {
    CONTENT_FORMATS.iter().find(|f| f.id == id)
}

/// Refuses writer option pairs that each value allows alone but not together.
fn validate_content_option_pairs(
    package_id: &str,
    format_id: &str,
    options: &BTreeMap<String, String>,
) -> Result<(), String> {
    if format_id == "bom_csv" {
        let grouped = options.get("flavour").is_some_and(|v| v == "grouped");
        if !grouped && options.get("dnp").is_some_and(|v| v == "list") {
            return Err(format!(
                "{package_id}: dnp: list is not supported for the plain bill flavour; use grouped flavour"
            ));
        }
    }
    Ok(())
}

/// Whether a package can run, and if not why.
///
/// # Rules
/// - `reasons` has one line per distinct waiting writer; `issues` the fork issue numbers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Availability {
    /// True when every content can run.
    pub available: bool,
    /// Plain-language reasons, empty when available.
    pub reasons: Vec<String>,
    /// Tracking issues the package waits on.
    pub issues: Vec<u32>,
}

/// Checks a record against the writer table: known formats, known options. A format that is
/// not written yet makes the package unavailable (not an error); an unknown format or option
/// is an error.
pub fn availability(def: &PackageDef) -> Result<Availability, String> {
    def.validate()?;
    let mut reasons = Vec::new();
    let mut issues = Vec::new();
    for c in &def.files {
        let f = content_format(&c.format)
            .ok_or_else(|| format!("{}: unknown format {}", def.id, c.format))?;
        for (k, v) in &c.options {
            let allowed = f
                .options
                .iter()
                .find(|(name, _)| name == k)
                .ok_or_else(|| format!("{}: {} has no option {k}", def.id, f.id))?;
            if !allowed.1.contains(&v.as_str()) {
                return Err(format!("{}: {k} cannot be {v} for {}", def.id, f.id));
            }
        }
        validate_content_option_pairs(&def.id, &c.format, &c.options)?;
        if let Status::Unavailable(why, issue) = f.status {
            let line = format!("{}: {why} (#{issue})", f.label);
            if !reasons.contains(&line) {
                reasons.push(line);
            }
            if !issues.contains(&issue) {
                issues.push(issue);
            }
        }
    }
    Ok(Availability {
        available: reasons.is_empty(),
        reasons,
        issues,
    })
}

/// The packages that ship with PCBCraft, from `data/packages.json`.
///
/// # Rules
/// - Parsed once; a record that fails validation is a build-time test failure, and at run
///   time the list is empty rather than partly loaded.
pub fn bundled_packages() -> &'static [PackageDef] {
    static LIST: OnceLock<Vec<PackageDef>> = OnceLock::new();
    LIST.get_or_init(|| {
        serde_json::from_str::<Vec<PackageDef>>(include_str!("../data/packages.json"))
            .ok()
            .filter(|l| l.iter().all(|d| availability(d).is_ok()))
            .unwrap_or_default()
    })
}

/// Resolves a package by id: the project's own first, then the bundled ones.
pub fn find_package(p: &Project, id: &str) -> Option<PackageDef> {
    p.packages
        .iter()
        .find(|d| d.id == id)
        .cloned()
        .or_else(|| bundled_packages().iter().find(|d| d.id == id).cloned())
}

/// Lists the file names a package will write, as a pure function.
///
/// Why: the Export as... dialog shows what a package will write before the user
/// commits to writing it, and a disabled package (one whose writer is missing)
/// still shows its intended file names so the user knows what it would hold.
///
/// # Rules
/// - Returns the real file names if the package is available.
/// - Returns template-expanded names if a writer is missing.
/// - Fails loudly on an unknown variant, just like `build_package`.
///
/// # Dependencies
/// - crates/io/src/export_package.rs (`availability`, `build_package`, `Tokens::of`, `expand`)
///
/// # Do not
/// - Write to disk or call any writer; this is a preview only.
pub fn preview_package_files(
    p: &Project,
    def: &PackageDef,
    variant: Option<&str>,
) -> Result<Vec<String>, String> {
    let a = availability(def)?;
    if a.available {
        return build_package(p, def, variant).map(|out| out.entries);
    }
    // A writer is missing; show what it would write by expanding the templates.
    let t = Tokens::of(p, variant);
    let mut names = Vec::new();
    for c in &def.files {
        let name = expand(&c.name, &t, None, None, None).unwrap_or_else(|_| c.name.clone());
        names.push(name);
    }
    names.sort();
    Ok(names)
}

/// Values the name tokens take for one export.
#[derive(Clone, Debug)]
pub struct Tokens {
    project: String,
    rev: String,
    date: String,
    variant: String,
}

fn clean(text: &str, fallback: &str) -> String {
    let s: String = text
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let s = s.trim_matches(['.', '_']).to_string();
    if s.is_empty() {
        fallback.into()
    } else {
        s.chars().take(48).collect()
    }
}

impl Tokens {
    /// Token values from the project: its name, its `revision` and `date` metadata and the
    /// chosen variant. Missing metadata reads as `A`, `undated` and `base`.
    pub fn of(p: &Project, variant: Option<&str>) -> Self {
        let meta = |k: &str, d: &str| clean(p.meta.get(k).map(String::as_str).unwrap_or(""), d);
        Self {
            project: clean(&p.name, "project"),
            rev: meta("revision", "A"),
            date: meta("date", "undated"),
            variant: clean(variant.unwrap_or(""), "base"),
        }
    }
}

/// Expands a name template. `side`, `layer` and `ext` are `None` when the content has no
/// such value; a template that asks for one then fails loudly.
pub fn expand(
    template: &str,
    t: &Tokens,
    side: Option<&str>,
    layer: Option<&str>,
    ext: Option<&str>,
) -> Result<String, String> {
    check_template(template)?;
    let mut out = String::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let close = after.find('}').ok_or("a brace is not closed")?;
        let value = match &after[..close] {
            "project" => Some(t.project.as_str()),
            "rev" => Some(t.rev.as_str()),
            "date" => Some(t.date.as_str()),
            "variant" => Some(t.variant.as_str()),
            "side" => side,
            "layer" => layer,
            "ext" => ext,
            _ => None,
        };
        let token = &after[..close];
        out.push_str(value.ok_or_else(|| format!("{template}: {{{token}}} has no value here"))?);
        rest = &after[close + 1..];
    }
    out.push_str(rest);
    check_template(&out)?;
    Ok(out)
}

/// Protel-style extension for a Gerber layer name such as `F.Cu`.
fn protel_ext(layer: &str) -> &'static str {
    match layer {
        "F.Cu" => "GTL",
        "B.Cu" => "GBL",
        "F.Mask" => "GTS",
        "B.Mask" => "GBS",
        "F.SilkS" => "GTO",
        "B.SilkS" => "GBO",
        "F.Paste" => "GTP",
        "B.Paste" => "GBP",
        "Edge" => "GKO",
        _ => "gbr",
    }
}

fn side_of(layer: &str) -> &'static str {
    if layer.starts_with("F.") {
        "top"
    } else if layer.starts_with("B.") {
        "bottom"
    } else {
        "both"
    }
}

/// Surface-mount parts only, as `Designator,Mid X,Mid Y,Rotation,Layer` in millimetres from
/// the design origin; parts a variant leaves off and parts unticked for placement are
/// dropped.
fn cpl_prototype(p: &Project, variant: Option<&str>) -> Result<String, String> {
    p.validate()?;
    let dnp: Vec<u64> = match variant {
        None => vec![],
        Some(name) => p
            .variants
            .iter()
            .find(|v| v.name == name)
            .ok_or_else(|| format!("no variant named {name}"))?
            .dnp
            .clone(),
    };
    let mut rows: Vec<(String, String)> = Vec::new();
    for f in &p.board.footprints {
        let c = p
            .components
            .iter()
            .find(|c| c.id == f.component)
            .ok_or("footprint references an unknown component")?;
        let tht = f.pads.iter().any(|pad| {
            pad.geometry
                .as_ref()
                .is_some_and(|g| g.pad_type == "thru_hole")
        });
        if tht || dnp.contains(&c.id) || !c.in_placement() {
            continue;
        }
        let back = f.board_side() == pcbcraft_doc::Layer::Back;
        rows.push((
            c.reference.clone(),
            format!(
                "{},{:.3},{:.3},{:.1},{}",
                c.reference,
                f.position.x,
                f.position.y,
                f.rotation.rem_euclid(360.0),
                if back { "Bottom" } else { "Top" }
            ),
        ));
    }
    rows.sort();
    let body: Vec<String> = rows.into_iter().map(|(_, r)| r).collect();
    Ok(format!(
        "Designator,Mid X,Mid Y,Rotation,Layer\n{}\n",
        body.join("\n")
    ))
}

/// One content rendered: the files it wrote, as (name, kind, bytes).
type Rendered = Vec<PackageEntry>;

fn text_entry(name: String, kind: &str, text: String) -> PackageEntry {
    PackageEntry {
        name,
        kind: kind.into(),
        bytes: text.into_bytes(),
    }
}

fn package_bom_dnp(options: &BTreeMap<String, String>) -> Result<crate::BomDnp, String> {
    match options.get("dnp").map(String::as_str) {
        None | Some("list") => Ok(crate::BomDnp::List),
        Some("exclude") => Ok(crate::BomDnp::Exclude),
        Some(other) => Err(format!("unknown dnp option: {other}")),
    }
}

fn package_plain_bom_dnp(options: &BTreeMap<String, String>) -> Result<crate::BomDnp, String> {
    match options.get("dnp").map(String::as_str) {
        None | Some("exclude") => Ok(crate::BomDnp::Exclude),
        Some("list") => {
            Err("dnp: list is not supported for the plain bill flavour; use grouped flavour".into())
        }
        Some(other) => Err(format!("unknown dnp option: {other}")),
    }
}

fn render_content(
    p: &Project,
    c: &PackageContent,
    t: &Tokens,
    variant: Option<&str>,
    gerbers: &BTreeMap<String, String>,
) -> Result<Rendered, String> {
    let name = |side: Option<&str>, layer: Option<&str>, ext: Option<&str>| {
        expand(&c.name, t, side, layer, ext)
    };
    let protel = c.options.get("naming").is_some_and(|v| v == "protel");
    let one = |ext: &str, text: String| -> Result<Rendered, String> {
        Ok(vec![text_entry(
            name(None, None, Some(ext))?,
            &c.kind,
            text,
        )])
    };
    match c.format.as_str() {
        "gerber_layers" => {
            let mut out = Vec::new();
            for (file, text) in gerbers {
                let Some(layer) = file
                    .strip_prefix("pcb-")
                    .and_then(|f| f.strip_suffix(".gbr"))
                    .filter(|l| *l != "DrillMap")
                else {
                    continue;
                };
                // Assembly component layers have no Protel extension and are
                // not fabrication layers; a Protel-style package leaves them out.
                if protel && layer.ends_with(".Cmp") {
                    continue;
                }
                let ext = if protel { protel_ext(layer) } else { "gbr" };
                out.push(text_entry(
                    name(Some(side_of(layer)), Some(layer), Some(ext))?,
                    &c.kind,
                    text.clone(),
                ));
            }
            Ok(out)
        }
        "gerber_drill" => {
            let mut out = Vec::new();
            for (file, text) in gerbers {
                let Some(layer) = file
                    .strip_prefix("pcb-")
                    .and_then(|f| f.strip_suffix(".drl"))
                    .map(|l| match l {
                        "Plated" => "PTH",
                        other => other,
                    })
                    .filter(|l| *l != "Drill")
                else {
                    continue;
                };
                let ext = if protel { "TXT" } else { "drl" };
                out.push(text_entry(
                    name(None, Some(layer), Some(ext))?,
                    &c.kind,
                    text.clone(),
                ));
            }
            Ok(out)
        }
        "drill_map" => {
            let text = gerbers
                .get("pcb-DrillMap.gbr")
                .ok_or("the design has no drill map")?;
            let n = name(None, Some("DrillMap"), Some("gbr"))?;
            Ok(vec![text_entry(n, &c.kind, text.clone())])
        }
        "paste_gerbers" => {
            let mut out = Vec::new();
            for (file, text) in crate::paste_gerber_files(p)? {
                let side = if file.contains("top") {
                    "top"
                } else {
                    "bottom"
                };
                out.push(text_entry(
                    name(Some(side), None, Some("gbr"))?,
                    &c.kind,
                    text,
                ));
            }
            Ok(out)
        }
        "stencil_cut" => {
            let cuts = crate::stencil_cut_files(p, &crate::StencilOptions::default())?;
            let mut out = Vec::new();
            let mut seen: Vec<String> = Vec::with_capacity(cuts.len());
            for cut in cuts {
                let side = if cut.side == pcbcraft_doc::Layer::Front {
                    "top"
                } else {
                    "bottom"
                };
                let entry_name = name(Some(side), None, Some("svg"))?;
                if seen.contains(&entry_name) {
                    return Err(format!(
                        "stencil cut exports share the name {entry_name}; put {{side}} in {}",
                        c.name
                    ));
                }
                seen.push(entry_name.clone());
                out.push(text_entry(entry_name, &c.kind, cut.text));
            }
            Ok(out)
        }
        "bom_csv" if c.options.get("flavour").is_some_and(|v| v == "grouped") => one(
            "csv",
            crate::bom_artifact_csv(p, &[], variant, package_bom_dnp(&c.options)?)?,
        ),
        "bom_csv" => one(
            "csv",
            crate::bom_csv_with_dnp(p, &[], variant, package_plain_bom_dnp(&c.options)?)?,
        ),
        "bom_xlsx" => Ok(vec![PackageEntry {
            name: name(None, None, Some("xlsx"))?,
            kind: c.kind.clone(),
            bytes: crate::bom_xlsx(p, &[], variant, package_bom_dnp(&c.options)?)?,
        }]),
        "cpl_csv" => one("csv", cpl_prototype(p, variant)?),
        "ipc2581" => one("xml", crate::ipc2581_text(p)?),
        "odb" => Ok(vec![PackageEntry {
            name: name(None, None, Some("odb.zip"))?,
            kind: c.kind.clone(),
            bytes: crate::odb_package(p)?,
        }]),
        "ipc356" => {
            let mut out = one("txt", crate::ipc356_netlist(p)?)?;
            out.push(text_entry(
                name(None, None, Some("csv"))?,
                &c.kind,
                crate::testpoints_csv(p)?,
            ));
            Ok(out)
        }
        "step" => one("step", crate::step_board(p)?),
        "idf_board" => one("emn", crate::idf_board(p)?),
        "dxf_board" => one("dxf", crate::dxf_board(p)?),
        "pdf_schematic" => Ok(vec![PackageEntry {
            name: name(None, Some("schematic"), Some("pdf"))?,
            kind: c.kind.clone(),
            bytes: crate::pdf_document(p, "schematic")?,
        }]),
        "pdf_board" => Ok(vec![PackageEntry {
            name: name(None, Some("board"), Some("pdf"))?,
            kind: c.kind.clone(),
            bytes: crate::pdf_document(p, "pcb")?,
        }]),
        "stackup" => one("txt", crate::stackup_text(p)?),
        "drill_chart" => one("csv", crate::drill_chart_csv(p)?),
        "fab_drawing" => Ok(vec![PackageEntry {
            name: name(None, None, Some("pdf"))?,
            kind: c.kind.clone(),
            bytes: crate::fab_drawing_pdf(p)?,
        }]),
        "assembly_drawing_top" => Ok(vec![PackageEntry {
            name: expand(&c.name, t, None, None, None)?,
            kind: c.kind.clone(),
            bytes: crate::pdf_document(p, "assembly-top")?,
        }]),
        "assembly_drawing_bottom" => Ok(vec![PackageEntry {
            name: expand(&c.name, t, None, None, None)?,
            kind: c.kind.clone(),
            bytes: crate::pdf_document(p, "assembly-bottom")?,
        }]),
        other => Err(format!("{other} has no writer here")),
    }
}

/// What a package export produces: the files to put on disk and the files inside them.
///
/// # Rules
/// - `files` are (relative name, bytes) in write order; for a zip package it is the one
///   archive, for a folder the entries and `manifest.json`, for a file package the one file.
/// - `entries` names what the package holds, sorted, whatever the container.
#[derive(Clone, Debug)]
pub struct PackageOutput {
    /// Package id.
    pub id: String,
    /// What to write.
    pub files: Vec<(String, Vec<u8>)>,
    /// File names inside the package.
    pub entries: Vec<String>,
}

/// Builds a package from a record.
///
/// Why: this is the single place a package becomes bytes, so the export command, the tests
/// and the dialog preview agree.
///
/// # Rules
/// - Refuses an unavailable package, listing every reason, and builds nothing.
/// - Refuses duplicate or out-of-range file names and more than 256 files.
/// - Same design, same record, same variant: same bytes.
///
/// # Dependencies
/// - crates/io/src/package.rs for the archive manifest
///
/// # Do not
/// - Write to disk; the engine command does that.
pub fn build_package(
    p: &Project,
    def: &PackageDef,
    variant: Option<&str>,
) -> Result<PackageOutput, String> {
    build_package_with_previous(p, def, variant, None, None)
}

/// Builds a package and compares its parts with an earlier package of the same design.
///
/// Why: the revision notes list the parts added and removed since the last export; they
/// can only do that when the earlier package's bill of materials is given.
///
/// # Rules
/// - `previous` is the bytes of an earlier package ZIP; one the reader refuses fails the
///   build before anything is rendered.
/// - Without `previous` the notes say that no previous export was supplied.
/// - Every layer carries the fixed package date, also from writers that read the clock.
///
/// # Dependencies
/// - crates/io/src/package.rs (`previous_bom_from_package`, `package_revision_notes`)
/// - crates/io/src/gerber_job.rs (`with_fixed_clock`)
///
/// # Do not
/// - Read a file here; the caller passes the bytes.
pub fn build_package_with_previous(
    p: &Project,
    def: &PackageDef,
    variant: Option<&str>,
    previous: Option<&[u8]>,
    finding_counts: Option<crate::package::ExportFindingCounts>,
) -> Result<PackageOutput, String> {
    crate::gerber_job::with_fixed_clock(PACKAGE_CREATION_SECONDS, || {
        build_package_dated(p, def, variant, previous, finding_counts)
    })
}

/// Builds the package; the caller holds the clock at the package date.
fn build_package_dated(
    p: &Project,
    def: &PackageDef,
    variant: Option<&str>,
    previous: Option<&[u8]>,
    finding_counts: Option<crate::package::ExportFindingCounts>,
) -> Result<PackageOutput, String> {
    let previous_bom = match previous {
        None => None,
        Some(zip) => Some(crate::package::previous_bom_from_package(zip)?),
    };
    let a = availability(def)?;
    if !a.available {
        return Err(format!(
            "{} is not available: {}",
            def.name,
            a.reasons.join("; ")
        ));
    }
    p.validate()?;
    if let Some(v) = variant
        && !p.variants.iter().any(|x| x.name == v)
    {
        return Err(format!("no variant named {v}"));
    }
    let t = Tokens::of(p, variant);
    let needs_gerbers = def.files.iter().any(|c| {
        matches!(
            c.format.as_str(),
            "gerber_layers" | "gerber_drill" | "drill_map" | "gerber_job" | "fab_readme"
        )
    });
    let gerbers = if needs_gerbers {
        crate::gerber_files_at(p, PACKAGE_CREATION_DATE)?
    } else {
        BTreeMap::new()
    };
    let mut entries: Vec<PackageEntry> = Vec::new();
    for c in def.files.iter().filter(|c| {
        !matches!(
            c.format.as_str(),
            "gerber_job" | "fab_readme" | "revision_notes"
        )
    }) {
        entries.extend(render_content(p, c, &t, variant, &gerbers)?);
    }
    // The job file and the readme describe the files, so they are written last, from the
    // names the package really uses.
    for c in def.files.iter().filter(|c| c.format == "gerber_job") {
        let set: BTreeMap<String, String> = entries
            .iter()
            .filter(|e| matches!(e.kind.as_str(), "gerbers"))
            .map(|e| {
                (
                    e.name.clone(),
                    String::from_utf8_lossy(&e.bytes).into_owned(),
                )
            })
            .collect();
        let text =
            crate::gerber_job::gerber_job_at(p, &set, crate::package::PACKAGE_CREATION_DATE)?;
        entries.push(text_entry(
            expand(&c.name, &t, None, Some("job"), Some("gbrjob"))?,
            &c.kind,
            text,
        ));
    }
    for c in def.files.iter().filter(|c| c.format == "fab_readme") {
        let n = expand(&c.name, &t, None, Some("README"), Some("txt"))?;
        let mut names: Vec<String> = entries.iter().map(|e| e.name.clone()).collect();
        names.push(n.clone());
        names.sort();
        entries.push(text_entry(
            n,
            &c.kind,
            crate::fab_readme_text(p, &names, variant)?,
        ));
    }
    for c in def.files.iter().filter(|c| c.format == "revision_notes") {
        let n = expand(&c.name, &t, None, Some("NOTES"), Some("txt"))?;
        let mut names: Vec<String> = entries.iter().map(|e| e.name.clone()).collect();
        names.push(n.clone());
        names.sort();
        entries.push(text_entry(
            n,
            &c.kind,
            crate::package_revision_notes(
                p,
                &def.id,
                variant,
                &names,
                previous_bom.as_ref().map(|bom| bom.as_deref()),
            )?,
        ));
    }
    if entries.is_empty() {
        return Err(format!("{} wrote no files", def.name));
    }
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    let names: Vec<String> = entries.iter().map(|e| e.name.clone()).collect();
    let files = match def.container.as_str() {
        "zip" => {
            let archive = expand(&def.archive, &t, None, None, None)?;
            vec![(
                archive,
                package_zip(p, &def.id, variant, &entries, finding_counts)?,
            )]
        }
        "folder" => {
            let manifest = package_manifest(p, &def.id, variant, &entries, finding_counts)?;
            let mut files = vec![(
                crate::package::MANIFEST_NAME.to_string(),
                manifest.into_bytes(),
            )];
            files.extend(entries.into_iter().map(|e| (e.name, e.bytes)));
            files
        }
        _ => entries
            .into_iter()
            .take(1)
            .map(|e| (e.name, e.bytes))
            .collect(),
    };
    Ok(PackageOutput {
        id: def.id.clone(),
        files,
        entries: names,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_expand_and_a_missing_value_fails_loudly() -> Result<(), String> {
        let p = Project {
            name: "My board!".into(),
            ..Project::default()
        };
        let t = Tokens::of(&p, None);
        assert_eq!(
            expand("{project}-fab-{rev}.zip", &t, None, None, None)?,
            "My_board-fab-A.zip"
        );
        assert_eq!(
            expand(
                "{project}-{layer}.{ext}",
                &t,
                None,
                Some("F.Cu"),
                Some("gbr")
            )?,
            "My_board-F.Cu.gbr"
        );
        assert!(expand("{project}.{ext}", &t, None, None, None).is_err());
        assert!(expand("{nope}", &t, None, None, None).is_err());
        assert!(expand("../{project}", &t, None, None, None).is_err());
        Ok(())
    }

    #[test]
    fn every_bundled_package_names_only_known_formats() -> Result<(), String> {
        let list = bundled_packages();
        assert_eq!(list.len(), 12, "the starting set has twelve packages");
        let mut ids = std::collections::BTreeSet::new();
        for d in list {
            assert!(ids.insert(d.id.clone()), "duplicate id {}", d.id);
            availability(d)?;
            for c in &d.files {
                assert!(
                    content_format(&c.format).is_some(),
                    "{}: {}",
                    d.id,
                    c.format
                );
            }
        }
        Ok(())
    }

    #[test]
    fn waiting_writers_make_a_package_unavailable_with_the_issue() -> Result<(), String> {
        let by = |id: &str| bundled_packages().iter().find(|d| d.id == id).cloned();
        let q = availability(&by("fab_quickturn").ok_or("missing")?)?;
        assert!(q.available);
        // A package that holds a file whose writer is still to come is unavailable and names the issue.
        let mut waiting_def = by("fab_prototype").ok_or("missing")?;
        let mut extra = waiting_def
            .files
            .first()
            .cloned()
            .ok_or("a package has files")?;
        extra.format = "bom_contract".into();
        extra.options.clear();
        waiting_def.files.push(extra);
        let w = availability(&waiting_def)?;
        assert!(!w.available && w.issues == vec![226]);
        for id in [
            "fab_prototype",
            "fab_x2",
            "assembly_prototype",
            "assembly_workbook",
            "stencil",
            "ipc2581",
            "odb",
        ] {
            assert!(availability(&by(id).ok_or("missing")?)?.available, "{id}");
        }
        Ok(())
    }

    #[test]
    fn component_placement_csv_leaves_out_an_unticked_part() -> Result<(), String> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/showcase.pcbcraft");
        let mut p = crate::load(&path)?;
        let lists =
            |p: &Project| -> Result<bool, String> { Ok(cpl_prototype(p, None)?.contains("\nR1,")) };
        assert!(lists(&p)?, "R1 is listed while ticked");
        for c in p.components.iter_mut().filter(|c| c.reference == "R1") {
            c.include_in_placement = false;
        }
        assert!(!lists(&p)?, "R1 is left out once unticked");
        Ok(())
    }

    #[test]
    fn prototype_fab_package_carries_revision_notes() -> Result<(), String> {
        let def = bundled_packages()
            .iter()
            .find(|d| d.id == "fab_prototype")
            .cloned()
            .ok_or("missing")?;
        let p = Project {
            name: "TestBoard".into(),
            ..Project::default()
        };
        let out = build_package(&p, &def, None)?;
        assert!(
            out.entries.iter().any(|e| e.contains("-revision-notes-")),
            "the prototype fab package lists revision notes"
        );
        Ok(())
    }

    #[test]
    fn repeat_export_is_byte_identical() -> Result<(), String> {
        let by = |id: &str| bundled_packages().iter().find(|d| d.id == id).cloned();
        let def = by("fab_prototype").ok_or("missing")?;
        let p = Project {
            name: "TestBoard".into(),
            ..Project::default()
        };
        let bytes1 = build_package(&p, &def, None)?;
        let bytes2 = build_package(&p, &def, None)?;
        assert_eq!(
            bytes1.files, bytes2.files,
            "repeat export must be byte-identical"
        );
        assert_eq!(
            bytes1.entries, bytes2.entries,
            "repeat export lists the same entries"
        );
        Ok(())
    }

    #[test]
    fn a_package_exported_at_another_time_has_the_same_bytes() -> Result<(), String> {
        assert_eq!(
            crate::with_fixed_clock(PACKAGE_CREATION_SECONDS, crate::gerber_job::now_utc),
            PACKAGE_CREATION_DATE,
            "both forms of the package date name the same moment"
        );
        let p = Project {
            name: "TestBoard".into(),
            ..Project::default()
        };
        for id in ["fab_prototype", "stencil"] {
            let def = bundled_packages()
                .iter()
                .find(|d| d.id == id)
                .ok_or("missing")?;
            let early = crate::with_fixed_clock(1_700_000_000, || build_package(&p, def, None))?;
            let late = crate::with_fixed_clock(1_800_000_000, || build_package(&p, def, None))?;
            assert!(
                early.files == late.files,
                "{id}: the time of the export must not reach the package"
            );
        }
        Ok(())
    }

    #[test]
    fn documentation_package_renders_both_assembly_drawing_pdfs() -> Result<(), String> {
        let def = bundled_packages()
            .iter()
            .find(|d| d.id == "documentation")
            .cloned()
            .ok_or("missing")?;
        let a = availability(&def)?;
        assert!(
            a.available,
            "the documentation package is available: {}",
            a.reasons.join("; ")
        );
        let p = Project {
            name: "TestBoard".into(),
            ..Project::default()
        };
        let out = build_package(&p, &def, None)?;
        let top_name = out
            .entries
            .iter()
            .find(|e| e.contains("assembly-top"))
            .ok_or("entries name the top assembly drawing")?;
        let bottom_name = out
            .entries
            .iter()
            .find(|e| e.contains("assembly-bottom"))
            .ok_or("entries name the bottom assembly drawing")?;
        let archive = out
            .files
            .iter()
            .find(|(name, _)| name.ends_with("-docs-A.zip"))
            .map(|(_, bytes)| bytes.as_slice())
            .ok_or("the documentation archive was written")?;
        let top = crate::stored_zip_entry(archive, top_name)?;
        let bottom = crate::stored_zip_entry(archive, bottom_name)?;
        assert!(
            top.starts_with(b"%PDF-1.4"),
            "top assembly drawing is a PDF"
        );
        assert!(
            bottom.starts_with(b"%PDF-1.4"),
            "bottom assembly drawing is a PDF"
        );
        Ok(())
    }

    #[test]
    fn the_workbook_package_renders_a_spreadsheet_and_a_grouped_list() -> Result<(), String> {
        let def = bundled_packages()
            .iter()
            .find(|d| d.id == "assembly_workbook")
            .cloned()
            .ok_or("missing")?;
        let p = Project {
            name: "TestBoard".into(),
            ..Project::default()
        };
        let out = build_package(&p, &def, None)?;
        let by = |suffix: &str| out.files.iter().find(|(n, _)| n.ends_with(suffix));
        let (_, book) = by(".xlsx").ok_or("no spreadsheet was rendered")?;
        assert!(book.starts_with(b"PK\x03\x04"), "the workbook is a zip");
        let (_, grouped) = by("-grouped-A.csv").ok_or("no grouped list was rendered")?;
        assert!(
            String::from_utf8_lossy(grouped).contains("# 0 lines, 0 parts"),
            "the grouped list ends with its summary line"
        );
        Ok(())
    }

    #[test]
    fn bom_package_entries_honour_dnp_option() -> Result<(), String> {
        use pcbcraft_doc::{Component, PackageContent, Pin, Variant};
        use pcbcraft_geom::Point;
        let mut p = Project {
            name: "TestBoard".into(),
            ..Project::default()
        };
        for (id, reference) in [(1, "R1"), (2, "R2")] {
            p.components.push(Component {
                sourcing: Default::default(),
                sheet: 0,
                instance: None,
                prototype: None,
                id,
                reference: reference.into(),
                value: "10k".into(),
                kind: "resistor".into(),
                position: Point::new(10.0, 10.0),
                rotation: 0.0,
                pins: vec![
                    Pin {
                        number: "1".into(),
                        offset: Point::new(-1.0, 0.0),
                        net: None,
                        electrical_type: "passive".into(),
                        direction: None,
                        appearances: vec![],
                        name: String::new(),
                        unit: 1,
                    },
                    Pin {
                        number: "2".into(),
                        name: String::new(),
                        offset: Point::new(1.0, 0.0),
                        net: None,
                        electrical_type: "passive".into(),
                        direction: None,
                        unit: 1,
                        appearances: vec![],
                    },
                ],
                units: vec![],
                library_symbol: None,
                library_footprint: None,
                fields: vec![],
                compliance: Default::default(),
                include_in_bom: true,
                include_in_placement: true,
                part: None,
            });
        }
        p.variants.push(Variant {
            name: "Build A".into(),
            note: None,
            dnp: vec![2],
            omitted_parts: Default::default(),
            footprints: vec![],
        });
        p.validate()?;

        let mut def = bundled_packages()
            .iter()
            .find(|d| d.id == "assembly_workbook")
            .cloned()
            .ok_or("missing")?;
        def.files.push(PackageContent {
            kind: "bom".into(),
            format: "bom_csv".into(),
            name: "{project}-bom-plain-{rev}.{ext}".into(),
            options: std::collections::BTreeMap::from([("flavour".into(), "plain".into())]),
        });
        for f in &mut def.files {
            f.options.insert("dnp".into(), "exclude".into());
        }
        assert!(availability(&def)?.available);
        let out = build_package(&p, &def, Some("Build A"))?;
        let (_, grouped) = out
            .files
            .iter()
            .find(|(n, _)| n.ends_with("-grouped-A.csv"))
            .ok_or("no grouped list was rendered")?;
        let text = String::from_utf8_lossy(grouped);
        assert!(!text.contains("DNP"));
        assert!(!text.contains("R2"));
        assert!(text.contains("R1"));
        let (_, plain) = out
            .files
            .iter()
            .find(|(n, _)| n.ends_with("-bom-plain-A.csv"))
            .ok_or("no plain list was rendered")?;
        let plain_text = String::from_utf8_lossy(plain);
        assert!(!plain_text.contains("R2"));
        assert!(plain_text.contains("R1"));

        let mut def_plain_default = bundled_packages()
            .iter()
            .find(|d| d.id == "assembly_workbook")
            .cloned()
            .ok_or("missing")?;
        def_plain_default.files = vec![PackageContent {
            kind: "bom".into(),
            format: "bom_csv".into(),
            name: "{project}-bom-plain-{rev}.{ext}".into(),
            options: std::collections::BTreeMap::from([("flavour".into(), "plain".into())]),
        }];
        let out_plain_default = build_package(&p, &def_plain_default, Some("Build A"))?;
        let (_, plain_default) = out_plain_default
            .files
            .iter()
            .find(|(n, _)| n.ends_with("-bom-plain-A.csv"))
            .ok_or("no plain list was rendered")?;
        let plain_default_text = String::from_utf8_lossy(plain_default);
        assert!(!plain_default_text.contains("R2"));
        assert!(plain_default_text.contains("R1"));

        let mut def_list = bundled_packages()
            .iter()
            .find(|d| d.id == "assembly_workbook")
            .cloned()
            .ok_or("missing")?;
        def_list.files = vec![PackageContent {
            kind: "bom".into(),
            format: "bom_csv".into(),
            name: "{project}-bom-plain-{rev}.{ext}".into(),
            options: std::collections::BTreeMap::from([
                ("flavour".into(), "plain".into()),
                ("dnp".into(), "list".into()),
            ]),
        }];
        match availability(&def_list) {
            Ok(_) => return Err("dnp: list on plain bill flavour should be refused".into()),
            Err(msg) => {
                assert!(
                    msg.contains("plain"),
                    "refusal should name the flavour: {msg}"
                );
                assert!(
                    msg.contains("list"),
                    "refusal should name the option: {msg}"
                );
            }
        }
        assert!(
            build_package(&p, &def_list, Some("Build A")).is_err(),
            "build should stay refused after validation"
        );
        Ok(())
    }

    #[test]
    fn package_stencil_cut_refuses_a_shared_name_without_side_in_the_template() -> Result<(), String>
    {
        use pcbcraft_doc::{Component, Footprint, Layer, PackageContent, PackageDef};
        use pcbcraft_geom::Point;
        use std::collections::BTreeMap;

        let mut p = Project {
            name: "project".into(),
            ..Default::default()
        };
        let at = Point::new(10.0, 20.0);
        let pad = pcbcraft_doc::Pad {
            number: "1".into(),
            diameter: 0.8,
            offset: Point::default(),
            geometry: Some(pcbcraft_library::FootprintPad {
                number: "1".into(),
                pad_type: "smd".into(),
                shape: "rect".into(),
                position: Point::default(),
                rotation: 0.0,
                size: Point::new(1.2, 0.8),
                layers: vec!["F.Cu".into(), "F.Paste".into(), "F.Mask".into()],
                drill: None,
                roundrect_ratio: None,
                chamfer: None,
                polygon: vec![],
                raw_source: String::new(),
            }),
            castellated: Default::default(),
            net: Default::default(),
        };
        let smd_fp = |footprint_id: u64, component_id: u64, side: Option<Layer>| Footprint {
            id: footprint_id,
            component: component_id,
            position: at,
            rotation: 0.0,
            pads: vec![pad.clone()],
            side,
            ..Default::default()
        };
        p.board.footprints = vec![smd_fp(3, 1, None), smd_fp(4, 2, Some(Layer::Back))];
        let component = |id: u64, reference: &str| Component {
            id,
            reference: reference.into(),
            value: "part".into(),
            kind: "resistor".into(),
            position: Point::default(),
            rotation: 0.0,
            pins: vec![],
            units: vec![],
            library_symbol: None,
            library_footprint: None,
            fields: vec![],
            sheet: 0,
            compliance: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
            instance: Default::default(),
            part: None,
            prototype: Default::default(),
            sourcing: Default::default(),
        };
        p.components = vec![component(1, "U1"), component(2, "U2")];
        crate::test_support::embed_pad_geometry(&mut p);
        p.validate()?;

        let def = PackageDef {
            id: "stencil_shared_cut".into(),
            name: "Stencil cut collision test".into(),
            audience: "test".into(),
            container: "zip".into(),
            archive: "{project}-stencil-{rev}.zip".into(),
            experimental: false,
            files: vec![PackageContent {
                kind: "svg".into(),
                format: "stencil_cut".into(),
                options: BTreeMap::new(),
                name: "{project}-stencil-cut.{ext}".into(),
            }],
        };
        let err = match build_package(&p, &def, None) {
            Err(message) => message,
            Ok(_) => return Err("expected stencil cut name collision".into()),
        };
        assert!(
            err.contains("{side}") && err.contains("project-stencil-cut.svg"),
            "the package builder names the shared file and the fix: {err}"
        );
        Ok(())
    }

    #[test]
    fn package_stencil_cut_names_entries_from_the_record_template() -> Result<(), String> {
        use pcbcraft_doc::{Component, Footprint};
        use pcbcraft_geom::Point;

        let mut p = Project {
            name: "TestBoard".into(),
            ..Default::default()
        };
        let at = Point::new(10.0, 20.0);
        let pad = pcbcraft_doc::Pad {
            number: "1".into(),
            diameter: 0.8,
            offset: Point::default(),
            geometry: Some(pcbcraft_library::FootprintPad {
                number: "1".into(),
                pad_type: "smd".into(),
                shape: "rect".into(),
                position: Point::default(),
                rotation: 0.0,
                size: Point::new(1.2, 0.8),
                layers: vec!["F.Cu".into(), "F.Paste".into(), "F.Mask".into()],
                drill: None,
                roundrect_ratio: None,
                chamfer: None,
                polygon: vec![],
                raw_source: String::new(),
            }),
            castellated: Default::default(),
            net: Default::default(),
        };
        let smd_fp = |footprint_id: u64, component_id: u64| Footprint {
            id: footprint_id,
            component: component_id,
            position: at,
            rotation: 0.0,
            pads: vec![pad.clone()],
            side: None,
            ..Default::default()
        };
        p.board.footprints = vec![smd_fp(3, 1)];
        p.components.push(Component {
            id: 1,
            reference: "U1".into(),
            value: "part".into(),
            kind: "resistor".into(),
            position: Point::default(),
            rotation: 0.0,
            pins: vec![],
            units: vec![],
            library_symbol: None,
            library_footprint: None,
            fields: vec![],
            sheet: 0,
            compliance: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
            instance: Default::default(),
            part: None,
            prototype: Default::default(),
            sourcing: Default::default(),
        });
        crate::test_support::embed_pad_geometry(&mut p);
        p.validate()?;

        let def = bundled_packages()
            .iter()
            .find(|d| d.id == "stencil")
            .cloned()
            .ok_or("missing bundled stencil package")?;
        let out = build_package(&p, &def, None)?;
        assert!(
            out.entries.iter().any(|e| e == "TestBoard-stencil-top.svg"),
            "package export uses the record template: {:?}",
            out.entries
        );
        assert!(
            !out.entries.iter().any(|e| e == "stencil-cut-top.svg"),
            "package export must not use stencil package cut names: {:?}",
            out.entries
        );
        Ok(())
    }
}
