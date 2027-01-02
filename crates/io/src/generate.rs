//! Turns an `Artifact` into bytes and hashes the result for staleness checks.
//! `write_generated` is the only disk access in this file.
//! # Rules
//! - Kinds without a writer return a refusal naming the tracking issue.
//! - Artifact paths never escape the output folder.
//! # Dependencies
//! - crates/doc/src/lib.rs (`Artifact`, `Project`, kind list)
//! # Do not
//! - Add a per-kind branch in the engine. New kinds go in `generate`.
use pcbcraft_doc::{Artifact, Project};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Component, Path};

use crate::cam::{CncProfile, isolation_gcode, isolation_options_from_value};
use crate::cam_drill::{
    CamProfile as DrillCamProfile, Dialect as DrillDialect, DrillOptions, DrillOrder,
    OutlineCompensation, OutlineOptions, Tabs, Tool as DrillMillTool, ToolChange, drill_gcode,
    outline_gcode,
};
use crate::machine_library::resolve_machine_profile;
use crate::snapmaker::{
    drill_mill_tool, drill_tool_ids_from_settings, mill_drill_cam_profile, mill_tool_change_mode,
    resolve_mill_tool, snapmaker_cnc_profile, snapmaker_drill_cam_profile, snapmaker_files,
    snapmaker_finalize, snapmaker_settings, spindle_percent, spindle_percent_for_tool,
};
use crate::{
    BomDnp, ComplianceReportOptions, GerberArcOptions, PACKAGE_CREATION_DATE, PlacementOptions,
    bom_artifact_csv_grouped, bom_csv, bom_xlsx_grouped, bundled_placement_flavours, cmp_text,
    compliance_report_markdown, drill_chart_csv, dxf_board, fab_drawing_pdf, gencad_text,
    gerber_files, gerber_files_with_options, hpgl_plot, hyperlynx_csv, idf_board, idf_library,
    impedance_table_csv, ipc356_netlist, ipc2581_text, netlist_text, odb_package, pdf_document,
    placement_flavoured, placement_text, plot_csv, postscript, report_text, si_net_results_csv,
    specctra_dsn, spice_netlist, stackup_text, stats_text, step_board, svg, testpoints_csv,
    touchstone_text, vrml_board,
};

/// What one artifact produces: one text file, one binary file, or a named set
/// of files (a package). A single type lets the engine hash, encode and write
/// every kind the same way.
///
/// # Rules
/// - `Files` keys are relative names; the map order is the hash order.
///
/// # Dependencies
/// - crates/engine/src/artifacts.rs
/// - `artifact.generate`
///
/// # Do not
/// - Put absolute paths or `..` segments in `Files` keys.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GeneratedOutput {
    /// One text file.
    Text(String),
    /// One binary file.
    Bytes(Vec<u8>),
    /// Several text files keyed by relative file name.
    Files(BTreeMap<String, String>),
    /// Several binary files keyed by relative file name.
    BinaryFiles(BTreeMap<String, Vec<u8>>),
}

/// Gives a project saved before artifacts existed one artifact per legacy
/// output job entry, so old files keep exporting the same outputs.
///
/// # Rules
/// - Artifacts: runs only when `artifacts` is empty and `output_jobs` is not.
/// - Pdf jobs: on a format 4 or older file only, rewrites legacy `fab_drawing`
///   records at `board.pdf` to `package`.
/// - Sourcing: copies free-form `MPN`, `Manufacturer`, `Description` and supplier number
///   fields into the typed record (`Project::adopt_free_form_sourcing`); originals stay.
/// - Ids start above the highest id in use.
///
/// # Dependencies
/// - `crates/doc/src/lib.rs` for `Project::migrate_output_jobs_to_artifacts`
/// - `crates/doc/src/lib.rs` for `Project::migrate_legacy_pdf_fab_drawing_artifacts`
/// - `crates/doc/src/part_record_height.rs` for height reconciliation from component bodies
/// - `crates/doc/src/lib.rs` for `Project::prune_variant_component_refs`
///
/// # Do not
/// - Call it after validation; `load` runs it before `validate`.
///
/// `source_file_version` is the format version in the file before migration,
/// or `None` when the project was not read from a saved design (treat as current).
pub fn migrate_loaded_project(
    project: &mut Project,
    source_file_version: Option<u32>,
) -> Result<(), String> {
    if project.artifacts.is_empty() && !project.output_jobs.is_empty() {
        let mut next = project.ids().max().unwrap_or(0).saturating_add(1);
        project.migrate_output_jobs_to_artifacts(&mut next)?;
    }
    let file_version = source_file_version.unwrap_or(project.version);
    if file_version < 5 {
        project.migrate_legacy_pdf_fab_drawing_artifacts();
    }
    project.adopt_free_form_sourcing();
    // Files from before component kinds were stored carry "library"; give
    // each part the kind its symbol and footprint imply.
    project.migrate_component_kinds();
    project.migrate_layer_connection_from_machines();
    project.reconcile_library_part_heights_from_component_bodies();
    project.prune_variant_component_refs();
    Ok(())
}

/// SHA-256 of the canonical bytes of an output, as 64 lowercase hex digits.
/// The engine compares it with the stored hash to decide staleness.
///
/// # Rules
/// - Identical bytes always give the same hash; `Files` hash in name order.
///
/// # Dependencies
/// - `crates/engine/src/artifacts.rs` `artifact_is_stale`.
///
/// # Do not
/// - Hash anything that varies between runs, such as timestamps.
pub fn output_hash(output: &GeneratedOutput) -> String {
    let mut hasher = Sha256::new();
    match output {
        GeneratedOutput::Text(text) => hasher.update(text.as_bytes()),
        GeneratedOutput::Bytes(bytes) => hasher.update(bytes.as_slice()),
        GeneratedOutput::Files(map) => {
            for (name, body) in map {
                hasher.update(name.as_bytes());
                hasher.update(body.as_bytes());
            }
        }
        GeneratedOutput::BinaryFiles(map) => {
            for (name, body) in map {
                hasher.update(name.as_bytes());
                hasher.update(body.as_slice());
            }
        }
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for byte in digest {
        hex.push(nibble(byte >> 4));
        hex.push(nibble(byte & 0x0f));
    }
    hex
}

fn nibble(value: u8) -> char {
    match value {
        0..=9 => (b'0' + value) as char,
        10..=15 => (b'a' + (value - 10)) as char,
        _ => '0',
    }
}

/// The bill of materials artifact: the classic CSV when `settings` is empty,
/// or the artifact CSV/XLSX writer configured by `dnp`, `variant`, `fields`,
/// `format` and `group`.
///
/// # Rules
/// - Empty settings (`null` or `{}`) keep the exact output of `bom_csv`.
/// - Allowed setting keys: `dnp` (`list` | `exclude`), `variant` (string | null),
///   `fields` (array of strings), `format` (`csv` | `xlsx`), `group` (bool).
/// - Unknown keys or invalid values are refused.
///
/// # Dependencies
/// - `crates/io/src/lib.rs` (`bom_csv`, `bom_artifact_csv_grouped`, `bom_xlsx_grouped`).
///
/// # Do not
/// - Ignore unknown settings; refuse them loudly.
fn bom_artifact(p: &Project, artifact: &Artifact) -> Result<GeneratedOutput, String> {
    if artifact.settings.is_null() {
        return Ok(GeneratedOutput::Text(bom_csv(p, &[], None)?));
    }
    let map = artifact
        .settings
        .as_object()
        .ok_or("bom settings must be a JSON object")?;
    if map.is_empty() {
        return Ok(GeneratedOutput::Text(bom_csv(p, &[], None)?));
    }
    for key in map.keys() {
        if !matches!(
            key.as_str(),
            "dnp" | "variant" | "fields" | "format" | "group"
        ) {
            return Err(format!("unknown bom setting: {key}"));
        }
    }
    let dnp = match map.get("dnp") {
        None => BomDnp::List,
        Some(v) => match v.as_str() {
            Some("list") => BomDnp::List,
            Some("exclude") => BomDnp::Exclude,
            _ => return Err("bom dnp setting must be \"list\" or \"exclude\"".into()),
        },
    };
    let variant = match map.get("variant") {
        None | Some(serde_json::Value::Null) => None,
        Some(v) => Some(v.as_str().ok_or("bom variant setting must be a string")?),
    };
    let fields: Vec<String> = match map.get("fields") {
        None | Some(serde_json::Value::Null) => Vec::new(),
        Some(v) => {
            let arr = v
                .as_array()
                .ok_or("bom fields setting must be an array of strings")?;
            arr.iter()
                .map(|item| {
                    item.as_str()
                        .map(str::to_string)
                        .ok_or_else(|| "bom fields entries must be strings".to_string())
                })
                .collect::<Result<Vec<_>, _>>()?
        }
    };
    let format = match map.get("format") {
        None => "csv",
        Some(v) => match v.as_str() {
            Some("csv") => "csv",
            Some("xlsx") => "xlsx",
            _ => return Err("bom format setting must be \"csv\" or \"xlsx\"".into()),
        },
    };
    let group = match map.get("group") {
        None => true,
        Some(v) => v.as_bool().ok_or("bom group setting must be a boolean")?,
    };
    match format {
        "csv" => Ok(GeneratedOutput::Text(bom_artifact_csv_grouped(
            p, &fields, variant, dnp, group,
        )?)),
        "xlsx" => Ok(GeneratedOutput::Bytes(bom_xlsx_grouped(
            p, &fields, variant, dnp, group,
        )?)),
        _ => Err("bom format setting must be \"csv\" or \"xlsx\"".into()),
    }
}

/// The placement artifact: the classic file, or a bundled flavour when the
/// artifact settings name one (`flavour`, optionally `variant`).
///
/// # Rules
/// - No `flavour` setting keeps the output of `placement_text` exactly.
/// - One file comes back as text; a split flavour comes back as named files.
///
/// # Dependencies
/// - `crates/io/src/placement_flavour.rs`
///
/// # Do not
/// - Read a flavour from anywhere but the bundled table here; user records go
///   through `placement_flavoured` directly.
fn placement_artifact(p: &Project, artifact: &Artifact) -> Result<GeneratedOutput, String> {
    let Some(id) = artifact.settings.get("flavour").and_then(|v| v.as_str()) else {
        return Ok(GeneratedOutput::Text(placement_text(p)?));
    };
    let flavour = bundled_placement_flavours()?
        .into_iter()
        .find(|f| f.id == id)
        .ok_or_else(|| format!("no placement flavour named {id}"))?;
    let options = PlacementOptions {
        variant: artifact
            .settings
            .get("variant")
            .and_then(|v| v.as_str())
            .map(str::to_string),
        offsets: Vec::new(),
    };
    let mut files = placement_flavoured(p, &flavour, &options)?.files;
    if files.len() == 1 {
        return Ok(GeneratedOutput::Text(files.remove(0).1));
    }
    Ok(GeneratedOutput::Files(files.into_iter().collect()))
}

/// The pick and place files for the machine profile the artifact names.
fn placement_job_artifact(p: &Project, artifact: &Artifact) -> Result<GeneratedOutput, String> {
    let machine_id = artifact
        .machine
        .as_deref()
        .ok_or("placement_job artifacts must name a machine profile on the design")?;
    let profile = p
        .machine_profiles
        .iter()
        .find(|m| m.id == machine_id)
        .ok_or_else(|| format!("no machine profile named {machine_id} in the design"))?;
    let (side, options) = crate::neoden_yy1_from_artifact_settings(&artifact.settings)?;
    let out = crate::placement_job(p, side, profile, &options)?;
    // The files are CSV text.
    Ok(GeneratedOutput::Files(
        out.files
            .into_iter()
            .map(|(name, bytes)| (name, String::from_utf8_lossy(&bytes).into_owned()))
            .collect(),
    ))
}

fn settings_view(settings: &serde_json::Value) -> &str {
    settings
        .get("view")
        .and_then(|v| v.as_str())
        .unwrap_or("pcb")
}

fn copper_gerber_name(layer: &str) -> Option<&'static str> {
    match layer {
        "F.Cu" => Some("pcb-F.Cu.gbr"),
        "B.Cu" => Some("pcb-B.Cu.gbr"),
        _ => None,
    }
}

fn plot_gerber_name(kind: &str, layer: &str) -> Option<&'static str> {
    match (kind, layer) {
        ("mask_plot", "F.Mask") => Some("pcb-F.Mask.gbr"),
        ("mask_plot", "B.Mask") => Some("pcb-B.Mask.gbr"),
        ("paste_plot", "F.Paste") => Some("pcb-F.Paste.gbr"),
        ("paste_plot", "B.Paste") => Some("pcb-B.Paste.gbr"),
        ("silk_plot", "F.SilkS") => Some("pcb-F.SilkS.gbr"),
        ("silk_plot", "B.SilkS") => Some("pcb-B.SilkS.gbr"),
        ("profile_plot", "Edge.Cuts") => Some("pcb-Edge.gbr"),
        _ => None,
    }
}

fn artifact_quick_swap(settings: &serde_json::Value) -> bool {
    settings
        .get("quick_swap")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false)
}

fn resolve_cnc_mill_profile(
    p: &Project,
    machine_id: &str,
) -> Result<pcbcraft_doc::MachineProfile, String> {
    let profile = resolve_machine_profile(&p.machine_profiles, &[], machine_id)?;
    if profile.kind != "cnc_mill" {
        return Err(format!(
            "machine profile {machine_id} is not a CNC mill profile"
        ));
    }
    Ok(profile)
}

fn isolation_gcode_artifact(p: &Project, artifact: &Artifact) -> Result<GeneratedOutput, String> {
    let opts = isolation_options_from_value(&artifact.settings)?;
    let files = if let Some(machine_id) = artifact.machine.as_deref() {
        let profile = resolve_cnc_mill_profile(p, machine_id)?;
        if opts.tool.depth_mm > p.board.thickness {
            return Err(format!(
                "cut depth {} mm is deeper than the {} mm board",
                opts.tool.depth_mm, p.board.thickness
            ));
        }
        if profile.output.dialect == "snapmaker" {
            let snap = snapmaker_settings(&profile, artifact_quick_swap(&artifact.settings))?;
            spindle_percent_for_tool(&opts.tool, &snap)?;
            let out = isolation_gcode(p, &opts, &snapmaker_cnc_profile(&snap))?;
            snapmaker_files(out.files, &snap)?
        } else {
            let out = isolation_gcode(p, &opts, &CncProfile::default())?;
            out.files
        }
    } else {
        let out = isolation_gcode(p, &opts, &CncProfile::default())?;
        out.files
    };
    let mut map = BTreeMap::new();
    for (name, body) in files {
        map.insert(name, body);
    }
    Ok(GeneratedOutput::Files(map))
}

fn drill_options_from_artifact_settings(
    settings: &serde_json::Value,
    tools: Vec<DrillMillTool>,
    profile: &pcbcraft_doc::MachineProfile,
) -> Result<DrillOptions, String> {
    let peck_mm = match settings.get("peck_mm") {
        None | Some(serde_json::Value::Null) => None,
        Some(v) => {
            let p = v
                .as_f64()
                .filter(|n| n.is_finite() && *n > 0.0)
                .ok_or_else(|| "peck_mm must be positive".to_string())?;
            Some(p)
        }
    };
    let order = match settings.get("order").and_then(serde_json::Value::as_str) {
        None | Some("nearest") => DrillOrder::Nearest,
        Some("scan") => DrillOrder::Scan,
        _ => return Err("order must be nearest or scan".into()),
    };
    Ok(DrillOptions {
        tools,
        peck_mm,
        order,
        alignment_holes: vec![],
        tool_change: mill_tool_change_mode(profile),
    })
}

/// Returns the default GRBL CAM profile for drill and outline artifacts with no machine.
fn legacy_drill_cam_profile() -> DrillCamProfile {
    DrillCamProfile {
        dialect: DrillDialect::Grbl,
        work_x_mm: 320.0,
        work_y_mm: 350.0,
        safe_z_mm: 5.0,
        retract_z_mm: 2.0,
        direction: crate::cam_drill::CutDirection::Conventional,
        plating_allowance_mm: 0.0,
        fab_plated: false,
    }
}

fn legacy_drill_gcode_artifact(p: &Project) -> Result<Vec<(String, String)>, String> {
    let tools = vec![
        DrillMillTool {
            number: 1,
            diameter_mm: 0.3,
            spindle_rpm: 10_000,
            cut_feed_mm_min: 300.0,
            plunge_feed_mm_min: 100.0,
        },
        DrillMillTool {
            number: 2,
            diameter_mm: 1.0,
            spindle_rpm: 10_000,
            cut_feed_mm_min: 300.0,
            plunge_feed_mm_min: 100.0,
        },
        DrillMillTool {
            number: 3,
            diameter_mm: 2.0,
            spindle_rpm: 10_000,
            cut_feed_mm_min: 300.0,
            plunge_feed_mm_min: 100.0,
        },
    ];
    let options = DrillOptions {
        tools,
        peck_mm: None,
        order: DrillOrder::Nearest,
        alignment_holes: vec![],
        tool_change: ToolChange::PauseM0,
    };
    drill_gcode(p, &options, &legacy_drill_cam_profile())
}

fn drill_gcode_artifact(p: &Project, artifact: &Artifact) -> Result<GeneratedOutput, String> {
    let files = if let Some(machine_id) = artifact.machine.as_deref() {
        let profile = resolve_cnc_mill_profile(p, machine_id)?;
        let quick = artifact_quick_swap(&artifact.settings);
        let snap = if profile.output.dialect == "snapmaker" {
            Some(snapmaker_settings(&profile, quick)?)
        } else {
            None
        };
        let tool_ids = drill_tool_ids_from_settings(&artifact.settings, &profile)?;
        let mut tools = Vec::new();
        for (i, id) in tool_ids.iter().enumerate() {
            let resolved = resolve_mill_tool(&profile, id, &artifact.settings)?;
            if let Some(s) = snap.as_ref() {
                spindle_percent(
                    crate::cam::Spindle::Percent(
                        resolved.spindle_percent.round().clamp(0.0, 255.0) as u8,
                    ),
                    s,
                )?;
            }
            tools.push(drill_mill_tool(
                &profile,
                &resolved,
                (i + 1) as u8,
                snap.as_ref(),
            )?);
        }
        let options = drill_options_from_artifact_settings(&artifact.settings, tools, &profile)?;
        let cam = match snap.as_ref() {
            Some(s) => snapmaker_drill_cam_profile(s),
            None => mill_drill_cam_profile(&profile)?,
        };
        let plain = drill_gcode(p, &options, &cam)?;
        match snap.as_ref() {
            Some(s) => snapmaker_files(plain, s)?,
            None => plain,
        }
    } else {
        legacy_drill_gcode_artifact(p)?
    };
    let mut map = BTreeMap::new();
    for (name, body) in files {
        map.insert(name, body);
    }
    Ok(GeneratedOutput::Files(map))
}

/// Writes outline G-code when the artifact names no machine profile.
/// Uses a fixed GRBL work area and default feeds instead of a stored mill profile.
/// Reads `tabs` from `settings` with the same 0 to 16 rules as profiled outline artifacts.
/// Missing or null `tabs` keeps four tabs with 5 mm width and 0.4 mm leave height.
fn legacy_outline_gcode_artifact(
    p: &Project,
    settings: &serde_json::Value,
) -> Result<String, String> {
    let tabs = legacy_outline_tabs(settings, p.board.thickness)?;
    let tool = DrillMillTool {
        number: 1,
        diameter_mm: 3.0,
        spindle_rpm: 10_000,
        cut_feed_mm_min: 300.0,
        plunge_feed_mm_min: 100.0,
    };
    let options = OutlineOptions {
        tool,
        pass_depth_mm: 0.6,
        tabs,
        compensation: OutlineCompensation::Outside,
        cutouts: false,
    };
    outline_gcode(p, &options, &legacy_drill_cam_profile())
}

fn outline_pass_depth(settings: &serde_json::Value, thickness: f64) -> Result<f64, String> {
    let pass = match settings.get("pass_depth_mm") {
        None | Some(serde_json::Value::Null) => 0.5,
        Some(v) => v
            .as_f64()
            .filter(|n| n.is_finite() && *n > 0.0)
            .ok_or_else(|| "pass_depth_mm must be greater than zero".to_string())?,
    };
    if pass > thickness {
        return Err(format!(
            "pass depth {pass} mm is deeper than the {thickness} mm board"
        ));
    }
    Ok(pass)
}

fn outline_tab_count(settings: &serde_json::Value) -> Result<u8, String> {
    let count = match settings.get("tabs") {
        None | Some(serde_json::Value::Null) => 4,
        Some(value) => value
            .as_u64()
            .ok_or_else(|| "tabs must be 0 to 16".to_string())?,
    };
    if count > 16 {
        return Err("tabs must be 0 to 16".into());
    }
    Ok(count as u8)
}

fn legacy_outline_tabs(settings: &serde_json::Value, thickness: f64) -> Result<Tabs, String> {
    let tabs = Tabs {
        count: outline_tab_count(settings)?,
        width_mm: 5.0,
        height_mm: 0.4,
    };
    if !tabs.valid_for_thickness(thickness) {
        return Err("outline tab settings are out of range".into());
    }
    Ok(tabs)
}

fn outline_tabs(settings: &serde_json::Value, thickness: f64) -> Result<Tabs, String> {
    let tabs = Tabs {
        count: outline_tab_count(settings)?,
        width_mm: 3.0,
        height_mm: 0.6_f64.min(thickness),
    };
    if !tabs.valid_for_thickness(thickness) {
        return Err("outline tab settings are out of range".into());
    }
    Ok(tabs)
}

fn outline_gcode_artifact(p: &Project, artifact: &Artifact) -> Result<GeneratedOutput, String> {
    let text = if let Some(machine_id) = artifact.machine.as_deref() {
        let profile = resolve_cnc_mill_profile(p, machine_id)?;
        let tool_id = artifact
            .settings
            .get("tool_id")
            .and_then(serde_json::Value::as_str)
            .filter(|id| !id.is_empty())
            .ok_or_else(|| "outline settings must name tool_id".to_string())?;
        let quick = artifact_quick_swap(&artifact.settings);
        let snap = if profile.output.dialect == "snapmaker" {
            Some(snapmaker_settings(&profile, quick)?)
        } else {
            None
        };
        let resolved = resolve_mill_tool(&profile, tool_id, &artifact.settings)?;
        if let Some(s) = snap.as_ref() {
            spindle_percent(
                crate::cam::Spindle::Percent(
                    resolved.spindle_percent.round().clamp(0.0, 255.0) as u8
                ),
                s,
            )?;
        }
        let pass_depth = outline_pass_depth(&artifact.settings, p.board.thickness)?;
        let options = OutlineOptions {
            tool: drill_mill_tool(&profile, &resolved, 1, snap.as_ref())?,
            pass_depth_mm: pass_depth,
            tabs: outline_tabs(&artifact.settings, p.board.thickness)?,
            compensation: OutlineCompensation::Outside,
            cutouts: false,
        };
        let cam = match snap.as_ref() {
            Some(s) => snapmaker_drill_cam_profile(s),
            None => mill_drill_cam_profile(&profile)?,
        };
        let plain = outline_gcode(p, &options, &cam)?;
        match snap.as_ref() {
            Some(s) => snapmaker_finalize(&plain, s)?,
            None => plain,
        }
    } else {
        legacy_outline_gcode_artifact(p, &artifact.settings)?
    };
    Ok(GeneratedOutput::Text(text))
}

fn package_from_path(p: &Project, artifact: &Artifact) -> Result<GeneratedOutput, String> {
    let path = artifact.path.as_str();
    if path == "gerber/" || path.starts_with("gerber/") {
        let opts = GerberArcOptions::default_for(p, &artifact.settings);
        let (files, _report) = gerber_files_with_options(p, PACKAGE_CREATION_DATE, opts)?;
        if path == "gerber/" {
            return Ok(GeneratedOutput::Files(files));
        }
        let name = path
            .strip_prefix("gerber/")
            .filter(|n| !n.is_empty() && !n.contains('/'))
            .ok_or_else(|| "gerber package path must be gerber/ or gerber/<file>".to_string())?;
        let text = files
            .get(name)
            .ok_or_else(|| format!("gerber export has no layer named {name}"))?
            .clone();
        return Ok(GeneratedOutput::Text(text));
    }
    if path.ends_with(".odb.zip") {
        let bytes = odb_package(p)?;
        crate::validate_odb_package(&bytes)?;
        return Ok(GeneratedOutput::Bytes(bytes));
    }
    if path.ends_with(".xml") {
        let text = ipc2581_text(p)?;
        crate::validate_ipc2581_document(&text)?;
        return Ok(GeneratedOutput::Text(text));
    }
    let text_output = |text: String| Ok(GeneratedOutput::Text(text));
    match path {
        "pcb-netlist.net" => text_output(netlist_text(p)?),
        "bom.csv" => text_output(bom_csv(p, &[], None)?),
        "placement.txt" => text_output(placement_text(p)?),
        "board-drill-tools.csv" => text_output(drill_chart_csv(p)?),
        "board.pdf" => Ok(GeneratedOutput::Bytes(pdf_document(p, "pcb")?)),
        "board.svg" => text_output(svg(p, "pcb")?),
        "pcb.dxf" => text_output(dxf_board(p)?),
        "pcb.cmp" => text_output(cmp_text(p)?),
        "board.idf" => text_output(idf_board(p)?),
        "library.idf" => text_output(idf_library(p)?),
        "board.wrl" => text_output(vrml_board(p)?),
        "board.step" => text_output(step_board(p)?),
        "pcb.dsn" => text_output(specctra_dsn(p)?),
        "test.brd" => text_output(ipc356_netlist(p)?),
        "testpoints.csv" => text_output(testpoints_csv(p)?),
        "board.gencad" => text_output(gencad_text(p)?),
        "netlist.csv" => text_output(hyperlynx_csv(p)?),
        "plot-report.csv" => text_output(plot_csv(p)?),
        "board-report.txt" => text_output(report_text(p)?),
        "pcb.ps" => text_output(postscript(p, "pcb")?),
        "board.hpgl" => text_output(hpgl_plot(p, "pcb")?),
        "board-stackup.txt" => text_output(stackup_text(p)?),
        "board-stats.csv" => text_output(stats_text(p)?),
        "compliance-report.md" => text_output(compliance_report_markdown(
            p,
            &ComplianceReportOptions::default(),
        )?),
        "schematic.cir" => text_output(spice_netlist(p)?),
        "si-net-results.csv" => text_output(si_net_results_csv(p)?),
        "impedance-table.csv" => text_output(impedance_table_csv(p)?),
        "touchstone.s2p" => text_output(touchstone_text(p)?),
        other => Err(format!(
            "package output for {other} is not available yet; see issue #322"
        )),
    }
}

/// Produces the output for one artifact by dispatching on its `kind` to the
/// existing writers. Settings pick the view where a writer needs one.
///
/// # Rules
/// - Refuses an invalid artifact before any writer runs.
/// - Kinds without a writer yet refuse with the issue that tracks them.
///
/// # Dependencies
/// - `crates/doc/src/lib.rs` `Artifact::valid`.
///
/// # Do not
/// - Write to disk here; use `write_generated`.
pub fn generate(p: &Project, artifact: &Artifact) -> Result<GeneratedOutput, String> {
    if !artifact.valid() {
        return Err("artifact record is invalid".into());
    }
    match artifact.kind.as_str() {
        "bom" => bom_artifact(p, artifact),
        "placement" => placement_artifact(p, artifact),
        "drill_map" => Ok(GeneratedOutput::Text(drill_chart_csv(p)?)),
        "fab_drawing" => Ok(GeneratedOutput::Bytes(fab_drawing_pdf(p)?)),
        "assembly_drawing" => {
            if !artifact.path.ends_with('/') {
                return Err(
                    "assembly_drawing path must be a folder ending in /, for example assembly/"
                        .into(),
                );
            }
            Ok(GeneratedOutput::BinaryFiles(
                crate::assembly_drawing::assembly_drawing_pdfs(p)?,
            ))
        }
        "raster_image" => Ok(GeneratedOutput::Text(svg(
            p,
            settings_view(&artifact.settings),
        )?)),
        "package" => package_from_path(p, artifact),
        "copper_plot" => {
            let layer = artifact
                .layers
                .first()
                .map(|s| s.as_str())
                .unwrap_or("F.Cu");
            let file = copper_gerber_name(layer).ok_or_else(|| {
                format!("copper plot for layer {layer} is not available yet; see issue #325")
            })?;
            let files = gerber_files(p)?;
            let text = files
                .get(file)
                .ok_or_else(|| format!("gerber export has no layer named {file}"))?
                .clone();
            Ok(GeneratedOutput::Text(text))
        }
        "mask_plot" | "silk_plot" | "paste_plot" | "profile_plot" => {
            let kind = artifact.kind.as_str();
            let layer = match kind {
                "mask_plot" => artifact
                    .layers
                    .first()
                    .map(|s| s.as_str())
                    .unwrap_or("F.Mask"),
                "silk_plot" => artifact
                    .layers
                    .first()
                    .map(|s| s.as_str())
                    .unwrap_or("F.SilkS"),
                "paste_plot" => artifact
                    .layers
                    .first()
                    .map(|s| s.as_str())
                    .unwrap_or("F.Paste"),
                "profile_plot" => artifact
                    .layers
                    .first()
                    .map(|s| s.as_str())
                    .unwrap_or("Edge.Cuts"),
                _ => "F.Cu",
            };
            let file = plot_gerber_name(kind, layer)
                .ok_or_else(|| format!("{kind} for layer {layer} is not available"))?;
            let files = gerber_files(p)?;
            let text = files
                .get(file)
                .ok_or_else(|| format!("gerber export has no layer named {file}"))?
                .clone();
            Ok(GeneratedOutput::Text(text))
        }
        "drill_plated" | "drill_unplated" => {
            let key = if artifact.kind == "drill_plated" {
                "pcb-Plated.drl"
            } else {
                "pcb-NPTH.drl"
            };
            let files = gerber_files(p)?;
            let text = files
                .get(key)
                .ok_or_else(|| format!("gerber export has no drill file named {key}"))
                .cloned()?;
            Ok(GeneratedOutput::Text(text))
        }
        "isolation_gcode" => isolation_gcode_artifact(p, artifact),
        "drill_gcode" => drill_gcode_artifact(p, artifact),
        "outline_gcode" => outline_gcode_artifact(p, artifact),
        "stencil" => Err("stencil output is not available yet; see issue #325".into()),
        "laser_path" => Err("laser path output is not available yet; see issue #358".into()),
        "placement_job" | "placement_yy1" => placement_job_artifact(p, artifact),
        "conformal_coat_plot" => {
            if p.board.conformal_coat_keepout.is_none() {
                return Err(
                    "conformal coat plot is not available yet: the board has no keep-out configured"
                        .into(),
                );
            }
            Ok(GeneratedOutput::Text(crate::conformal_coat_keepout_gerber(
                p,
            )?))
        }
        other => Err(format!("unknown artifact kind {other}")),
    }
}

/// Writes a generated output under `directory`, at the artifact's relative
/// path (or inside it for a package), and returns the relative names written.
///
/// # Rules
/// - Rejects an empty directory and any file name that escapes it.
/// - Writes each file atomically and creates parent folders.
///
/// # Dependencies
/// - crates/io/src/lib.rs `atomic_write` refuses on WASM
///
/// # Do not
/// - Record staleness here; the engine does that in the same undo step.
pub fn write_generated(
    directory: &Path,
    artifact: &Artifact,
    output: &GeneratedOutput,
) -> Result<Vec<String>, String> {
    if directory.as_os_str().is_empty() {
        return Err("output directory is empty".into());
    }
    match output {
        GeneratedOutput::Text(text) => {
            let path = directory.join(&artifact.path);
            write_parent(&path)?;
            crate::atomic_write(&path, text.as_bytes())?;
            Ok(vec![artifact.path.clone()])
        }
        GeneratedOutput::Bytes(bytes) => {
            let path = directory.join(&artifact.path);
            write_parent(&path)?;
            crate::atomic_write(&path, bytes)?;
            Ok(vec![artifact.path.clone()])
        }
        GeneratedOutput::Files(map) => {
            let base = if artifact.path.ends_with('/') {
                directory.join(&artifact.path)
            } else if artifact.path.is_empty() {
                directory.to_path_buf()
            } else {
                directory.join(&artifact.path)
            };
            let mut written = Vec::new();
            for (name, body) in map {
                if name.contains("..")
                    || Path::new(name)
                        .components()
                        .any(|c| c == Component::ParentDir)
                {
                    return Err("generated file name escapes the output folder".into());
                }
                let path = base.join(name);
                write_parent(&path)?;
                crate::atomic_write(&path, body.as_bytes())?;
                let rel = if artifact.path.ends_with('/') {
                    format!("{}{name}", artifact.path)
                } else if artifact.path.is_empty() {
                    name.clone()
                } else {
                    format!("{}/{}", artifact.path, name)
                };
                written.push(rel);
            }
            written.sort();
            Ok(written)
        }
        GeneratedOutput::BinaryFiles(map) => {
            let base = if artifact.path.ends_with('/') {
                directory.join(&artifact.path)
            } else if artifact.path.is_empty() {
                directory.to_path_buf()
            } else {
                directory.join(&artifact.path)
            };
            let mut written = Vec::new();
            for (name, body) in map {
                if name.contains("..")
                    || Path::new(name)
                        .components()
                        .any(|c| c == Component::ParentDir)
                {
                    return Err("generated file name escapes the output folder".into());
                }
                let path = base.join(name);
                write_parent(&path)?;
                crate::atomic_write(&path, body)?;
                let rel = if artifact.path.ends_with('/') {
                    format!("{}{name}", artifact.path)
                } else if artifact.path.is_empty() {
                    name.clone()
                } else {
                    format!("{}/{}", artifact.path, name)
                };
                written.push(rel);
            }
            written.sort();
            Ok(written)
        }
    }
}

/// Build the named download entries for an artifact, for use by the browser
/// host. This is the pure counterpart of [`write_generated`], producing the
/// same file names but returning bytes in memory instead of writing them to
/// disk.
///
/// # Rules
/// - Artifact paths are never joined with `..` segments.
/// - Files are sorted by name so exports are deterministic.
///
/// # Dependencies
/// - `crates/doc/src/lib.rs` for `Artifact`.
///
/// # Do not
/// - Call `std::fs` or `Path::join`; use plain string formatting.
pub fn download_entries(
    artifact: &Artifact,
    output: &GeneratedOutput,
) -> Result<Vec<(String, Vec<u8>)>, String> {
    match output {
        GeneratedOutput::Text(text) => Ok(vec![(artifact.path.clone(), text.as_bytes().to_vec())]),
        GeneratedOutput::Bytes(bytes) => Ok(vec![(artifact.path.clone(), bytes.clone())]),
        GeneratedOutput::Files(map) => {
            let mut entries = Vec::new();
            for (name, body) in map {
                if name.contains("..") {
                    return Err("generated file name escapes the output folder".into());
                }
                let rel = if artifact.path.ends_with('/') {
                    format!("{}{}", artifact.path, name)
                } else if artifact.path.is_empty() {
                    name.clone()
                } else {
                    format!("{}/{}", artifact.path, name)
                };
                entries.push((rel, body.as_bytes().to_vec()));
            }
            entries.sort_by(|a, b| a.0.cmp(&b.0));
            Ok(entries)
        }
        GeneratedOutput::BinaryFiles(map) => {
            let mut entries = Vec::new();
            for (name, body) in map {
                if name.contains("..") {
                    return Err("generated file name escapes the output folder".into());
                }
                let rel = if artifact.path.ends_with('/') {
                    format!("{}{}", artifact.path, name)
                } else if artifact.path.is_empty() {
                    name.clone()
                } else {
                    format!("{}/{}", artifact.path, name)
                };
                entries.push((rel, body.clone()));
            }
            entries.sort_by(|a, b| a.0.cmp(&b.0));
            Ok(entries)
        }
    }
}

fn write_parent(path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod generate_tests {
    use super::*;
    use pcbcraft_doc::Project;

    #[test]
    fn output_hash_is_stable_for_identical_bytes() -> Result<(), String> {
        let a = GeneratedOutput::Text("same".into());
        let b = GeneratedOutput::Text("same".into());
        assert_eq!(output_hash(&a), output_hash(&b));
        let c = GeneratedOutput::Text("different".into());
        assert_ne!(output_hash(&a), output_hash(&c));
        let mut map = BTreeMap::new();
        map.insert("a.gbr".into(), "1".into());
        map.insert("b.gbr".into(), "2".into());
        assert_eq!(
            output_hash(&GeneratedOutput::Files(map.clone())),
            output_hash(&GeneratedOutput::Files(map))
        );
        Ok(())
    }

    #[test]
    fn generate_isolation_gcode_returns_nc_file() -> Result<(), String> {
        let mut project = Project::default();
        project.board.width = 20.0;
        project.board.height = 20.0;
        project.board.thickness = 1.6;
        project.nets.push(pcbcraft_doc::Net {
            id: 1,
            name: "SIG".into(),
            ..pcbcraft_doc::Net::default()
        });
        project.board.tracks.push(pcbcraft_doc::Track {
            id: 3,
            net: 1,
            start: pcbcraft_geom::Point::new(5.0, 10.0),
            end: pcbcraft_geom::Point::new(15.0, 10.0),
            width: 0.4,
            layer: pcbcraft_doc::Layer::Front,
            arc: None,
            preserved: Default::default(),
        });
        let artifact = Artifact {
            id: 2,
            name: "isolation".into(),
            kind: "isolation_gcode".into(),
            layers: vec![],
            settings: serde_json::json!({
                "side":"top",
                "tool":{"diameter_mm":0.1,"feed_mm_min":300.0,"plunge_mm_min":60.0,"depth_mm":0.08,"passes":1,"spindle_rpm":18000}
            }),
            machine: None,
            path: "cam/".into(),
            generated_at_revision: None,
            generated_hash: None,
            job: None,
        };
        let out = generate(&project, &artifact)?;
        let GeneratedOutput::Files(map) = out else {
            return Err("expected a file map".into());
        };
        assert!(map.contains_key("isolation-top.nc"));
        assert!(map["isolation-top.nc"].starts_with("G21\n"));
        Ok(())
    }

    #[test]
    fn generate_assembly_drawing_writes_top_and_bottom_pdfs() -> Result<(), String> {
        let project = Project::default();
        let artifact = Artifact {
            id: 1,
            name: "assembly".into(),
            kind: "assembly_drawing".into(),
            layers: vec![],
            settings: serde_json::json!({}),
            machine: None,
            path: "assembly/".into(),
            generated_at_revision: None,
            generated_hash: None,
            job: None,
        };
        let out = generate(&project, &artifact)?;
        let GeneratedOutput::BinaryFiles(map) = out else {
            return Err("expected binary file map".into());
        };
        assert_eq!(map.len(), 2);
        assert!(map["assembly-top.pdf"].starts_with(b"%PDF-1.4"));
        assert!(map["assembly-bottom.pdf"].starts_with(b"%PDF-1.4"));
        Ok(())
    }

    #[test]
    fn generate_package_gerbers_matches_gerber_files() -> Result<(), String> {
        let project = Project::default();
        let artifact = Artifact {
            id: 1,
            name: "gerbers".into(),
            kind: "package".into(),
            layers: vec![],
            settings: serde_json::json!({}),
            machine: None,
            path: "gerber/".into(),
            generated_at_revision: None,
            generated_hash: None,
            job: None,
        };
        // The mask, paste, silk and drill map files are stamped from the clock, so
        // pin it: the two exports must not straddle a second. The pinned time is
        // not the package date, so a job, copper or outline file stamped from the
        // clock instead of the package date still fails here.
        let (out, expected) = crate::with_fixed_clock(1_800_000_000, || {
            let out = generate(&project, &artifact)?;
            let expected = crate::gerber_files_at(&project, PACKAGE_CREATION_DATE)?;
            Ok::<_, String>((out, expected))
        })?;
        let GeneratedOutput::Files(map) = out else {
            return Err("expected a file map".into());
        };
        assert_eq!(map, expected);
        Ok(())
    }

    fn placement_artifact_with(settings: serde_json::Value) -> Artifact {
        Artifact {
            id: 2,
            name: "placement".into(),
            kind: "placement".into(),
            layers: vec![],
            settings,
            machine: None,
            path: "placement.txt".into(),
            generated_at_revision: None,
            generated_hash: None,
            job: None,
        }
    }

    #[test]
    fn placement_artifact_without_a_flavour_keeps_the_classic_file() -> Result<(), String> {
        let project = Project::default();
        let out = generate(&project, &placement_artifact_with(serde_json::json!({})))?;
        assert_eq!(out, GeneratedOutput::Text(placement_text(&project)?));
        Ok(())
    }

    #[test]
    fn placement_artifact_with_a_flavour_writes_that_flavour() -> Result<(), String> {
        let project = Project::default();
        let one = generate(
            &project,
            &placement_artifact_with(serde_json::json!({"flavour": "cpl_mm"})),
        )?;
        assert_eq!(
            one,
            GeneratedOutput::Text("Designator,Mid X,Mid Y,Rotation,Layer\n".into())
        );
        let split = generate(
            &project,
            &placement_artifact_with(serde_json::json!({"flavour": "cpl_inch"})),
        )?;
        let GeneratedOutput::Files(map) = split else {
            return Err("a split flavour returns files".into());
        };
        assert_eq!(
            map.keys().map(String::as_str).collect::<Vec<_>>(),
            ["placement-bottom.csv", "placement-top.csv"]
        );
        assert!(
            generate(
                &project,
                &placement_artifact_with(serde_json::json!({"flavour": "nope"})),
            )
            .is_err()
        );
        Ok(())
    }

    fn bom_artifact_with(settings: serde_json::Value) -> Artifact {
        Artifact {
            id: 3,
            name: "bom".into(),
            kind: "bom".into(),
            layers: vec![],
            settings,
            machine: None,
            path: "bom.csv".into(),
            generated_at_revision: None,
            generated_hash: None,
            job: None,
        }
    }

    fn bom_sample_project() -> Result<Project, String> {
        use pcbcraft_doc::{Component, ComponentField, Pin, Variant};
        use pcbcraft_geom::Point;
        let mut project = Project::default();
        for (id, reference) in [(1, "R1"), (2, "R2"), (3, "R3")] {
            project.components.push(Component {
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
                fields: vec![ComponentField {
                    key: "MPN".into(),
                    value: "AC-10K".into(),
                }],
                compliance: Default::default(),
                include_in_bom: true,
                include_in_placement: true,
                part: None,
            });
        }
        project.variants.push(Variant {
            name: "Build A".into(),
            note: None,
            dnp: vec![3],
            omitted_parts: Default::default(),
            footprints: vec![],
        });
        project.validate()?;
        Ok(project)
    }

    #[test]
    fn bom_artifact_without_settings_keeps_the_current_file() -> Result<(), String> {
        let project = bom_sample_project()?;
        let out = generate(&project, &bom_artifact_with(serde_json::json!({})))?;
        assert_eq!(out, GeneratedOutput::Text(bom_csv(&project, &[], None)?));
        Ok(())
    }

    #[test]
    fn bom_artifact_excludes_dnp_when_set() -> Result<(), String> {
        let project = bom_sample_project()?;
        let listed = generate(
            &project,
            &bom_artifact_with(serde_json::json!({"variant": "Build A", "dnp": "list"})),
        )?;
        let GeneratedOutput::Text(listed_csv) = listed else {
            return Err("expected CSV text".into());
        };
        assert!(listed_csv.contains("DNP"));
        assert!(listed_csv.contains("R3"));

        let excluded = generate(
            &project,
            &bom_artifact_with(serde_json::json!({"variant": "Build A", "dnp": "exclude"})),
        )?;
        let GeneratedOutput::Text(excluded_csv) = excluded else {
            return Err("expected CSV text".into());
        };
        assert!(!excluded_csv.contains("DNP"));
        assert!(!excluded_csv.contains("R3"));
        Ok(())
    }

    #[test]
    fn bom_artifact_can_list_one_row_per_part() -> Result<(), String> {
        let project = bom_sample_project()?;
        let out = generate(
            &project,
            &bom_artifact_with(serde_json::json!({"group": false})),
        )?;
        let GeneratedOutput::Text(csv) = out else {
            return Err("expected CSV text".into());
        };
        assert!(csv.contains("R1,1,10k"));
        assert!(csv.contains("R2,1,10k"));
        assert!(csv.contains("R3,1,10k"));
        assert!(csv.contains("# 3 lines, 3 parts"));

        let xlsx = generate(
            &project,
            &bom_artifact_with(serde_json::json!({"format": "xlsx", "group": false})),
        )?;
        let GeneratedOutput::Bytes(bytes) = xlsx else {
            return Err("expected XLSX bytes".into());
        };
        assert!(bytes.starts_with(b"PK\x03\x04"));
        Ok(())
    }

    #[test]
    fn bom_artifact_refuses_an_unknown_setting() -> Result<(), String> {
        let project = bom_sample_project()?;
        assert!(
            generate(
                &project,
                &bom_artifact_with(serde_json::json!({"unknown": true})),
            )
            .is_err()
        );
        assert!(
            generate(
                &project,
                &bom_artifact_with(serde_json::json!({"dnp": "maybe"})),
            )
            .is_err()
        );
        assert!(
            generate(
                &project,
                &bom_artifact_with(serde_json::json!({"format": "pdf"})),
            )
            .is_err()
        );
        assert!(
            generate(
                &project,
                &bom_artifact_with(serde_json::json!({"group": "no"})),
            )
            .is_err()
        );
        Ok(())
    }

    fn plot_project() -> Project {
        use pcbcraft_doc::{Component, Footprint, Pad};
        use pcbcraft_geom::Point;
        use pcbcraft_library::FootprintPad;
        let pad = FootprintPad {
            number: "1".into(),
            pad_type: "smd".into(),
            shape: "rect".into(),
            position: Point::default(),
            rotation: 0.0,
            size: Point::new(1.0, 0.5),
            layers: vec!["F.Cu".into(), "F.Mask".into(), "F.Paste".into()],
            drill: None,
            roundrect_ratio: None,
            raw_source: String::new(),
            chamfer: None,
            polygon: Vec::new(),
        };
        let mut project = Project::default();
        project.components.push(Component {
            id: 1,
            reference: "C1".into(),
            value: "cap".into(),
            kind: "capacitor".into(),
            position: Point::default(),
            rotation: 0.0,
            pins: vec![pcbcraft_doc::Pin::default()],
            units: vec![],
            library_symbol: None,
            library_footprint: Some(pcbcraft_doc::LibraryFootprint {
                library: "Test".into(),
                definition: pcbcraft_library::FootprintDefinition {
                    name: "C0402".into(),
                    description: String::new(),
                    keywords: String::new(),
                    pads: vec![pad],
                    graphics: vec![],
                    model: None,
                    rules: None,
                    raw_source: String::new(),
                    unsupported: vec![],
                    box_body: Default::default(),
                    source: None,
                    retained: Default::default(),
                },
            }),
            fields: vec![],
            compliance: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
            instance: Default::default(),
            part: None,
            prototype: Default::default(),
            sourcing: Default::default(),
            sheet: 0,
        });
        project.board.footprints.push(Footprint {
            id: 2,
            component: 1,
            position: Point::new(10.0, 10.0),
            rotation: 0.0,
            locked: None,
            pads: vec![Pad {
                number: "1".into(),
                offset: Point::default(),
                diameter: 0.5,
                net: None,
                castellated: None,
                geometry: Some(FootprintPad {
                    number: "1".into(),
                    pad_type: "smd".into(),
                    shape: "rect".into(),
                    position: Point::default(),
                    rotation: 0.0,
                    size: Point::new(1.0, 0.5),
                    layers: vec!["F.Cu".into(), "F.Mask".into(), "F.Paste".into()],
                    drill: None,
                    roundrect_ratio: None,
                    raw_source: String::new(),
                    chamfer: None,
                    polygon: Vec::new(),
                }),
            }],
            side: None,
            preserved: Default::default(),
        });
        project
    }

    #[test]
    fn a_mask_plot_artifact_makes_the_top_mask_file() -> Result<(), String> {
        let project = plot_project();
        let artifact = Artifact {
            id: 3,
            name: "top mask".into(),
            kind: "mask_plot".into(),
            layers: vec!["F.Mask".into()],
            settings: serde_json::json!({}),
            machine: None,
            path: "pcb-F.Mask.gbr".into(),
            generated_at_revision: None,
            generated_hash: None,
            job: None,
        };
        let out = generate(&project, &artifact)?;
        let GeneratedOutput::Text(text) = out else {
            return Err("expected text output".into());
        };
        assert!(
            text.contains("%TF.FileFunction,Soldermask,Top*%"),
            "top mask must have the Soldermask,Top file function tag"
        );
        Ok(())
    }

    #[test]
    fn a_mask_plot_artifact_makes_the_bottom_mask_file() -> Result<(), String> {
        let project = plot_project();
        let artifact = Artifact {
            id: 3,
            name: "bottom mask".into(),
            kind: "mask_plot".into(),
            layers: vec!["B.Mask".into()],
            settings: serde_json::json!({}),
            machine: None,
            path: "pcb-B.Mask.gbr".into(),
            generated_at_revision: None,
            generated_hash: None,
            job: None,
        };
        let out = generate(&project, &artifact)?;
        let GeneratedOutput::Text(text) = out else {
            return Err("expected text output".into());
        };
        assert!(
            text.contains("%TF.FileFunction,Soldermask,Bot*%"),
            "bottom mask must have the Soldermask,Bot file function tag"
        );
        Ok(())
    }

    #[test]
    fn a_paste_plot_artifact_makes_the_bottom_paste_file() -> Result<(), String> {
        let project = plot_project();
        let artifact = Artifact {
            id: 3,
            name: "bottom paste".into(),
            kind: "paste_plot".into(),
            layers: vec!["B.Paste".into()],
            settings: serde_json::json!({}),
            machine: None,
            path: "pcb-B.Paste.gbr".into(),
            generated_at_revision: None,
            generated_hash: None,
            job: None,
        };
        let out = generate(&project, &artifact)?;
        let GeneratedOutput::Text(text) = out else {
            return Err("expected text output".into());
        };
        assert!(
            text.contains("%TF.FileFunction,Paste,Bot*%"),
            "bottom paste must have the Paste,Bot file function tag"
        );
        Ok(())
    }

    #[test]
    fn a_silk_plot_artifact_makes_legend_files() -> Result<(), String> {
        let project = plot_project();
        let artifact = Artifact {
            id: 3,
            name: "top silk".into(),
            kind: "silk_plot".into(),
            layers: vec!["F.SilkS".into()],
            settings: serde_json::json!({}),
            machine: None,
            path: "pcb-F.SilkS.gbr".into(),
            generated_at_revision: None,
            generated_hash: None,
            job: None,
        };
        let out = generate(&project, &artifact)?;
        let GeneratedOutput::Text(text) = out else {
            return Err("expected text output".into());
        };
        assert!(
            text.contains("%TF.FileFunction,Legend,Top*%"),
            "top silk must have the Legend,Top file function tag"
        );
        Ok(())
    }

    #[test]
    fn a_profile_plot_artifact_makes_the_outline() -> Result<(), String> {
        let project = plot_project();
        let artifact = Artifact {
            id: 3,
            name: "outline".into(),
            kind: "profile_plot".into(),
            layers: vec![],
            settings: serde_json::json!({}),
            machine: None,
            path: "pcb-Edge.gbr".into(),
            generated_at_revision: None,
            generated_hash: None,
            job: None,
        };
        let out = generate(&project, &artifact)?;
        let GeneratedOutput::Text(text) = out else {
            return Err("expected text output".into());
        };
        assert!(
            text.contains("%TF.FileFunction,Profile,NP*%"),
            "outline must have the Profile,NP file function tag"
        );
        Ok(())
    }

    #[test]
    fn a_plot_artifact_on_a_layer_it_cannot_make_is_refused() -> Result<(), String> {
        let project = plot_project();
        let artifact = Artifact {
            id: 3,
            name: "mask on inner layer".into(),
            kind: "mask_plot".into(),
            layers: vec!["In1.Cu".into()],
            settings: serde_json::json!({}),
            machine: None,
            path: "pcb-In1.Cu.gbr".into(),
            generated_at_revision: None,
            generated_hash: None,
            job: None,
        };
        let result = generate(&project, &artifact);
        let err = match result {
            Err(e) => e,
            Ok(_) => return Err("expected error for unsupported layer".into()),
        };
        assert!(
            err.contains("In1.Cu"),
            "error must name the layer it cannot make: {err}"
        );
        Ok(())
    }

    #[test]
    fn a_plated_drill_artifact_lists_only_plated_holes() -> Result<(), String> {
        use pcbcraft_doc::{Hole, Via};
        let mut project = Project::default();
        project.nets.push(pcbcraft_doc::Net {
            id: 1,
            name: "SIG".into(),
            ..Default::default()
        });
        project.board.vias.push(Via {
            id: 3,
            net: 1,
            position: pcbcraft_geom::Point::new(5.0, 5.0),
            diameter: 0.8,
            drill: 0.4,
            from_layer: None,
            to_layer: None,
            covering: None,
            covering_bottom: None,
            backdrill: None,
            preserved: Default::default(),
        });
        project.board.holes.push(Hole {
            id: 4,
            position: pcbcraft_geom::Point::new(20.0, 20.0),
            diameter: 3.2,
            end: None,
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        });
        project.validate()?;
        let artifact = Artifact {
            id: 2,
            name: "plated drill".into(),
            kind: "drill_plated".into(),
            layers: vec![],
            settings: serde_json::json!({}),
            machine: None,
            path: "pcb-Plated.drl".into(),
            generated_at_revision: None,
            generated_hash: None,
            job: None,
        };
        let out = generate(&project, &artifact)?;
        let GeneratedOutput::Text(text) = out else {
            return Err("expected text output".into());
        };
        assert!(text.starts_with("M48"), "drill file must start with M48");
        assert!(
            text.contains("C0.400"),
            "plated drill must list the 0.4mm via tool: {text}"
        );
        assert!(
            !text.contains("C3.200"),
            "plated drill must not list the 3.2mm mounting hole tool: {text}"
        );
        Ok(())
    }

    #[test]
    fn an_unplated_drill_artifact_lists_only_npth_holes() -> Result<(), String> {
        use pcbcraft_doc::{Hole, Via};
        let mut project = Project::default();
        project.nets.push(pcbcraft_doc::Net {
            id: 1,
            name: "SIG".into(),
            ..Default::default()
        });
        project.board.vias.push(Via {
            id: 3,
            net: 1,
            position: pcbcraft_geom::Point::new(5.0, 5.0),
            diameter: 0.8,
            drill: 0.4,
            from_layer: None,
            to_layer: None,
            covering: None,
            covering_bottom: None,
            backdrill: None,
            preserved: Default::default(),
        });
        project.board.holes.push(Hole {
            id: 4,
            position: pcbcraft_geom::Point::new(20.0, 20.0),
            diameter: 3.2,
            end: None,
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        });
        project.validate()?;
        let artifact = Artifact {
            id: 3,
            name: "unplated drill".into(),
            kind: "drill_unplated".into(),
            layers: vec![],
            settings: serde_json::json!({}),
            machine: None,
            path: "pcb-NPTH.drl".into(),
            generated_at_revision: None,
            generated_hash: None,
            job: None,
        };
        let out = generate(&project, &artifact)?;
        let GeneratedOutput::Text(text) = out else {
            return Err("expected text output".into());
        };
        assert!(text.starts_with("M48"), "drill file must start with M48");
        assert!(
            text.contains("C3.200"),
            "unplated drill must list the 3.2mm mounting hole tool: {text}"
        );
        assert!(
            !text.contains("C0.400"),
            "unplated drill must not list the 0.4mm via tool: {text}"
        );
        Ok(())
    }

    #[test]
    fn a_text_output_downloads_as_one_file_named_by_the_artifact_path() -> Result<(), String> {
        let artifact = Artifact {
            id: 1,
            name: "top copper".into(),
            kind: "copper_gerber".into(),
            layers: vec!["Front".into()],
            settings: serde_json::json!({}),
            machine: None,
            path: "pcb-F.Cu.gbr".into(),
            generated_at_revision: None,
            generated_hash: None,
            job: None,
        };
        let output = GeneratedOutput::Text("G04*\n".into());
        let entries = download_entries(&artifact, &output)?;
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].0, "pcb-F.Cu.gbr");
        assert_eq!(entries[0].1, b"G04*\n");
        Ok(())
    }

    #[test]
    fn a_package_output_downloads_inside_its_folder() -> Result<(), String> {
        let artifact = Artifact {
            id: 1,
            name: "assembly".into(),
            kind: "assembly_drawing".into(),
            layers: vec![],
            settings: serde_json::json!({}),
            machine: None,
            path: "assembly/".into(),
            generated_at_revision: None,
            generated_hash: None,
            job: None,
        };
        let mut files = BTreeMap::new();
        files.insert("top.pdf".into(), b"%PDF-1.4 top".to_vec());
        files.insert("bottom.pdf".into(), b"%PDF-1.4 bottom".to_vec());
        let output = GeneratedOutput::BinaryFiles(files);
        let entries = download_entries(&artifact, &output)?;
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].0, "assembly/bottom.pdf");
        assert_eq!(entries[1].0, "assembly/top.pdf");
        assert_eq!(entries[0].1, b"%PDF-1.4 bottom");
        Ok(())
    }

    #[test]
    fn a_file_name_that_climbs_out_is_refused() -> Result<(), String> {
        let artifact = Artifact {
            id: 1,
            name: "bad".into(),
            kind: "bom_csv".into(),
            layers: vec![],
            settings: serde_json::json!({}),
            machine: None,
            path: "make/".into(),
            generated_at_revision: None,
            generated_hash: None,
            job: None,
        };
        let mut files = BTreeMap::new();
        files.insert("../x.csv".into(), "data".into());
        let output = GeneratedOutput::Files(files);
        let result = download_entries(&artifact, &output);
        assert!(
            result.is_err(),
            "expected error for path escaping the output folder"
        );
        assert!(
            matches!(result, Err(e) if e.contains("escapes")),
            "error message should mention escaping"
        );
        Ok(())
    }

    #[test]
    fn download_entries_match_write_generated_names() -> Result<(), String> {
        let artifact = Artifact {
            id: 1,
            name: "gerbers".into(),
            kind: "package".into(),
            layers: vec![],
            settings: serde_json::json!({}),
            machine: None,
            path: "pcb-out".into(),
            generated_at_revision: None,
            generated_hash: None,
            job: None,
        };
        let mut files = BTreeMap::new();
        files.insert("F.Cu.gbr".into(), "G04 top\n".into());
        files.insert("B.Cu.gbr".into(), "G04 bottom\n".into());
        let output = GeneratedOutput::Files(files);

        // Get download entries (pure, no filesystem)
        let entries = download_entries(&artifact, &output)?;
        let download_names: Vec<String> = entries.iter().map(|e| e.0.clone()).collect();

        // Write to a temp directory and collect the names that were written
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let written = write_generated(dir.path(), &artifact, &output)?;

        assert_eq!(download_names, written);
        Ok(())
    }

    const SNAPMAKER_A350T: &str = "snapmaker-2-a350t-200w-cnc";

    /// Isolation `check_bounds` names a coordinate pair; finalize uses axis and line number instead.
    const ISOLATION_OUTSIDE_WORK_AREA: &str = "is outside the machine work area";
    /// Outline writer refuses before Snapmaker finalize runs on the text.
    const OUTLINE_EXCEEDS_WORK_AREA: &str = "outline exceeds the machine work area";

    fn snapmaker_isolation_work_area_refusal(err: &str) -> bool {
        err.contains("coordinate") && err.contains(ISOLATION_OUTSIDE_WORK_AREA)
    }

    fn snapmaker_outline_work_area_refusal(err: &str) -> bool {
        err.contains(OUTLINE_EXCEEDS_WORK_AREA)
    }

    fn snapmaker_drill_work_area_refusal(err: &str) -> bool {
        err.contains("on line") && err.contains("work area of profile")
    }

    fn outline_without_profile_artifact(settings: serde_json::Value) -> Artifact {
        Artifact {
            id: 1,
            name: "outline".into(),
            kind: "outline_gcode".into(),
            layers: vec![],
            settings,
            machine: None,
            path: "outline.nc".into(),
            generated_at_revision: None,
            generated_hash: None,
            job: None,
        }
    }

    fn drill_without_profile_artifact() -> Artifact {
        Artifact {
            id: 1,
            name: "drill".into(),
            kind: "drill_gcode".into(),
            layers: vec![],
            settings: serde_json::json!({}),
            machine: None,
            path: "drill.nc".into(),
            generated_at_revision: None,
            generated_hash: None,
            job: None,
        }
    }

    fn legacy_drill_fixture_project() -> Project {
        let mut p = Project::default();
        p.nets.push(pcbcraft_doc::Net {
            id: 100,
            name: "GND".into(),
            ..Default::default()
        });
        p.board.vias.push(pcbcraft_doc::Via {
            preserved: Default::default(),
            id: 1,
            net: 100,
            position: pcbcraft_geom::Point::new(10.0, 10.0),
            diameter: 0.6,
            drill: 0.3,
            from_layer: None,
            to_layer: None,
            covering: None,
            covering_bottom: None,
            backdrill: None,
        });
        p.board.holes.push(pcbcraft_doc::Hole {
            id: 2,
            position: pcbcraft_geom::Point::new(20.0, 15.0),
            diameter: 1.0,
            end: None,
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        });
        p.board.holes.push(pcbcraft_doc::Hole {
            id: 3,
            position: pcbcraft_geom::Point::new(30.0, 20.0),
            diameter: 2.0,
            end: None,
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        });
        p
    }

    #[test]
    fn drill_and_outline_legacy_artifacts_use_one_shared_cam_profile() -> Result<(), String> {
        let profile = legacy_drill_cam_profile();
        let p = legacy_drill_fixture_project();
        let options = DrillOptions {
            tools: vec![
                DrillMillTool {
                    number: 1,
                    diameter_mm: 0.3,
                    spindle_rpm: 10_000,
                    cut_feed_mm_min: 300.0,
                    plunge_feed_mm_min: 100.0,
                },
                DrillMillTool {
                    number: 2,
                    diameter_mm: 1.0,
                    spindle_rpm: 10_000,
                    cut_feed_mm_min: 300.0,
                    plunge_feed_mm_min: 100.0,
                },
                DrillMillTool {
                    number: 3,
                    diameter_mm: 2.0,
                    spindle_rpm: 10_000,
                    cut_feed_mm_min: 300.0,
                    plunge_feed_mm_min: 100.0,
                },
            ],
            peck_mm: None,
            order: DrillOrder::Nearest,
            alignment_holes: vec![],
            tool_change: ToolChange::PauseM0,
        };
        assert_eq!(
            legacy_drill_gcode_artifact(&p)?,
            drill_gcode(&p, &options, &profile)?
        );
        let mut outline_project = Project::default();
        outline_project.board.thickness = 1.6;
        let settings = serde_json::json!({});
        let outline_options = OutlineOptions {
            tool: DrillMillTool {
                number: 1,
                diameter_mm: 3.0,
                spindle_rpm: 10_000,
                cut_feed_mm_min: 300.0,
                plunge_feed_mm_min: 100.0,
            },
            pass_depth_mm: 0.6,
            tabs: legacy_outline_tabs(&settings, outline_project.board.thickness)?,
            compensation: OutlineCompensation::Outside,
            cutouts: false,
        };
        assert_eq!(
            legacy_outline_gcode_artifact(&outline_project, &settings)?,
            outline_gcode(&outline_project, &outline_options, &profile)?
        );
        Ok(())
    }

    #[test]
    fn legacy_drill_gcode_unchanged_when_no_machine_selected() -> Result<(), String> {
        let project = legacy_drill_fixture_project();
        let out = generate(&project, &drill_without_profile_artifact())?;
        let GeneratedOutput::Files(map) = out else {
            return Err("expected files".into());
        };
        let text = map
            .values()
            .next()
            .ok_or("missing drill file")?
            .as_str();
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/drill_three_tools.nc");
        let expected = std::fs::read_to_string(&fixture).map_err(|e| e.to_string())?;
        assert_eq!(text, expected, "legacy drill G-code drifted from fixture");
        Ok(())
    }

    #[test]
    fn legacy_outline_gcode_unchanged_when_no_machine_selected() -> Result<(), String> {
        let mut project = Project::default();
        project.board.thickness = 1.6;
        let out = generate(
            &project,
            &outline_without_profile_artifact(serde_json::json!({})),
        )?;
        let GeneratedOutput::Text(text) = out else {
            return Err("expected text".into());
        };
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/outline_four_tabs_three_passes.nc");
        let expected = std::fs::read_to_string(&fixture).map_err(|e| e.to_string())?;
        assert_eq!(text, expected, "legacy outline G-code drifted from fixture");
        Ok(())
    }

    fn legacy_tab_depth_hits_in_final_pass(gcode: &str, thickness: f64) -> Result<usize, String> {
        let tab_depth_mm = thickness - 0.4;
        let needle = format!("Z-{tab_depth_mm:.3}");
        let final_pass = gcode
            .match_indices("(pass ")
            .last()
            .map(|(i, _)| &gcode[i..])
            .ok_or("missing pass")?;
        Ok(final_pass.matches(&needle).count())
    }

    fn assert_snapmaker_body(text: &str) -> Result<(), String> {
        assert!(
            text.starts_with(";Header Start\n"),
            "expected Snapmaker header"
        );
        assert!(text.contains("M3 P"), "expected M3 P spindle");
        assert!(
            !text.lines().any(|l| l.contains('S') && !l.starts_with(';')),
            "unexpected S spindle word"
        );
        Ok(())
    }

    fn track_project_for_isolation() -> Project {
        let mut project = Project::default();
        project.board.width = 20.0;
        project.board.height = 20.0;
        project.board.thickness = 1.6;
        project.nets.push(pcbcraft_doc::Net {
            id: 1,
            name: "SIG".into(),
            ..pcbcraft_doc::Net::default()
        });
        project.board.tracks.push(pcbcraft_doc::Track {
            id: 3,
            net: 1,
            start: pcbcraft_geom::Point::new(5.0, 10.0),
            end: pcbcraft_geom::Point::new(15.0, 10.0),
            width: 0.4,
            layer: pcbcraft_doc::Layer::Front,
            arc: None,
            preserved: Default::default(),
        });
        project
    }

    fn snapmaker_drill_project() -> Result<Project, String> {
        let mut p = Project::default();
        p.board.width = 40.0;
        p.board.height = 30.0;
        p.board.thickness = 1.6;
        p.nets.push(pcbcraft_doc::Net {
            id: 100,
            name: "GND".into(),
            ..Default::default()
        });
        p.board.vias.push(pcbcraft_doc::Via {
            preserved: Default::default(),
            id: 1,
            net: 100,
            position: pcbcraft_geom::Point::new(10.0, 10.0),
            diameter: 0.6,
            drill: 0.3,
            from_layer: None,
            to_layer: None,
            covering: None,
            covering_bottom: None,
            backdrill: None,
        });
        p.board.holes.push(pcbcraft_doc::Hole {
            id: 2,
            position: pcbcraft_geom::Point::new(20.0, 15.0),
            diameter: 1.0,
            end: None,
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        });
        p.board.holes.push(pcbcraft_doc::Hole {
            id: 3,
            position: pcbcraft_geom::Point::new(30.0, 20.0),
            diameter: 2.0,
            end: None,
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        });
        let mut profile = crate::machine_profile::builtin_machine_profile(SNAPMAKER_A350T)?;
        profile.mill.tool = vec![
            pcbcraft_doc::MillTool {
                id: "drill-0.3".into(),
                diameter_mm: 0.3,
                feed_mm_min: 300.0,
                plunge_mm_min: 100.0,
                spindle_percent: 100.0,
            },
            pcbcraft_doc::MillTool {
                id: "drill-1.0".into(),
                diameter_mm: 1.0,
                feed_mm_min: 300.0,
                plunge_mm_min: 100.0,
                spindle_percent: 100.0,
            },
            pcbcraft_doc::MillTool {
                id: "drill-2.0".into(),
                diameter_mm: 2.0,
                feed_mm_min: 300.0,
                plunge_mm_min: 100.0,
                spindle_percent: 100.0,
            },
        ];
        p.machine_profiles.push(profile);
        Ok(p)
    }

    #[test]
    fn snapmaker_isolation_artifact_uses_machine_profile_header() -> Result<(), String> {
        let project = track_project_for_isolation();
        let artifact = Artifact {
            id: 1,
            name: "iso".into(),
            kind: "isolation_gcode".into(),
            layers: vec![],
            settings: serde_json::json!({
                "side":"top",
                "tool":{"diameter_mm":0.2,"feed_mm_min":300.0,"plunge_mm_min":100.0,"depth_mm":0.08,"passes":1,"spindle_rpm":18000}
            }),
            machine: Some(SNAPMAKER_A350T.into()),
            path: "cam/".into(),
            generated_at_revision: None,
            generated_hash: None,
            job: None,
        };
        let out = generate(&project, &artifact)?;
        let GeneratedOutput::Files(map) = out else {
            return Err("expected files".into());
        };
        let body = map.values().next().ok_or("missing isolation file")?;
        assert_snapmaker_body(body)?;
        Ok(())
    }

    #[test]
    fn snapmaker_drill_artifact_without_tool_ids_uses_drill_bits_only() -> Result<(), String> {
        let mut project = Project::default();
        project.board.width = 40.0;
        project.board.height = 30.0;
        project.board.thickness = 1.6;
        project.board.holes.push(pcbcraft_doc::Hole {
            id: 1,
            position: pcbcraft_geom::Point::new(10.0, 10.0),
            diameter: 0.8,
            end: None,
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        });
        project.board.holes.push(pcbcraft_doc::Hole {
            id: 2,
            position: pcbcraft_geom::Point::new(20.0, 15.0),
            diameter: 0.2,
            end: None,
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        });
        project
            .machine_profiles
            .push(crate::machine_profile::builtin_machine_profile(
                SNAPMAKER_A350T,
            )?);
        let artifact = Artifact {
            id: 1,
            name: "drill".into(),
            kind: "drill_gcode".into(),
            layers: vec![],
            settings: serde_json::json!({}),
            machine: Some(SNAPMAKER_A350T.into()),
            path: "cam/".into(),
            generated_at_revision: None,
            generated_hash: None,
            job: None,
        };
        let out = generate(&project, &artifact)?;
        let GeneratedOutput::Files(map) = out else {
            return Err("expected files".into());
        };
        assert_eq!(map.len(), 1);
        let body = map.values().next().ok_or("missing drill file")?;
        assert_snapmaker_body(body)?;
        Ok(())
    }

    #[test]
    fn snapmaker_drill_artifact_yields_one_file_per_profile_tool_with_header() -> Result<(), String>
    {
        let project = snapmaker_drill_project()?;
        let artifact = Artifact {
            id: 1,
            name: "drill".into(),
            kind: "drill_gcode".into(),
            layers: vec![],
            settings: serde_json::json!({
                "tool_ids":["drill-0.3","drill-1.0","drill-2.0"]
            }),
            machine: Some(SNAPMAKER_A350T.into()),
            path: "cam/".into(),
            generated_at_revision: None,
            generated_hash: None,
            job: None,
        };
        let out = generate(&project, &artifact)?;
        let GeneratedOutput::Files(map) = out else {
            return Err("expected files".into());
        };
        assert_eq!(map.len(), 3);
        for body in map.values() {
            assert_snapmaker_body(body)?;
        }
        Ok(())
    }

    #[test]
    fn outline_without_profile_respects_tabs_setting() -> Result<(), String> {
        let mut project = Project::default();
        project.board.thickness = 1.6;
        let two = generate(
            &project,
            &outline_without_profile_artifact(serde_json::json!({ "tabs": 2 })),
        )?;
        let eight = generate(
            &project,
            &outline_without_profile_artifact(serde_json::json!({ "tabs": 8 })),
        )?;
        let GeneratedOutput::Text(two_body) = two else {
            return Err("expected text".into());
        };
        let GeneratedOutput::Text(eight_body) = eight else {
            return Err("expected text".into());
        };
        let two_hits = legacy_tab_depth_hits_in_final_pass(&two_body, project.board.thickness)?;
        let eight_hits = legacy_tab_depth_hits_in_final_pass(&eight_body, project.board.thickness)?;
        assert!(
            two_hits > 0,
            "two tabs should lift to tab depth on the final pass"
        );
        assert!(
            eight_hits > two_hits,
            "eight tabs should cut more tab depth than two"
        );
        Ok(())
    }

    #[test]
    fn outline_without_profile_rejects_invalid_tabs() -> Result<(), String> {
        let mut project = Project::default();
        project.board.thickness = 1.6;
        for tabs in [
            serde_json::json!(4.5),
            serde_json::json!(-1),
            serde_json::json!(17),
        ] {
            let artifact = outline_without_profile_artifact(serde_json::json!({ "tabs": tabs }));
            let err = generate(&project, &artifact)
                .err()
                .ok_or("expected refusal")?;
            assert!(err.contains("tabs must be 0 to 16"), "tabs {tabs}: {err}");
        }
        Ok(())
    }

    #[test]
    fn outline_without_profile_missing_tabs_matches_legacy_four_tabs() -> Result<(), String> {
        let mut project = Project::default();
        project.board.thickness = 1.6;
        let default_out = generate(
            &project,
            &outline_without_profile_artifact(serde_json::json!({})),
        )?;
        let explicit_out = generate(
            &project,
            &outline_without_profile_artifact(serde_json::json!({ "tabs": 4 })),
        )?;
        let null_out = generate(
            &project,
            &outline_without_profile_artifact(serde_json::json!({ "tabs": null })),
        )?;
        let GeneratedOutput::Text(default_body) = default_out else {
            return Err("expected text".into());
        };
        let GeneratedOutput::Text(explicit_body) = explicit_out else {
            return Err("expected text".into());
        };
        let GeneratedOutput::Text(null_body) = null_out else {
            return Err("expected text".into());
        };
        assert_eq!(default_body, explicit_body);
        assert_eq!(default_body, null_body);
        let hits = legacy_tab_depth_hits_in_final_pass(&default_body, project.board.thickness)?;
        assert!(
            hits > 0,
            "four default tabs should lift to tab depth on the final pass"
        );
        Ok(())
    }

    #[test]
    fn snapmaker_outline_artifact_uses_machine_profile_header() -> Result<(), String> {
        let mut project = Project::default();
        project.board.width = 40.0;
        project.board.height = 30.0;
        project.board.thickness = 1.6;
        let artifact = Artifact {
            id: 1,
            name: "outline".into(),
            kind: "outline_gcode".into(),
            layers: vec![],
            settings: serde_json::json!({
                "tool_id":"iso-0.2",
                "pass_depth_mm":0.5
            }),
            machine: Some(SNAPMAKER_A350T.into()),
            path: "outline.nc".into(),
            generated_at_revision: None,
            generated_hash: None,
            job: None,
        };
        let out = generate(&project, &artifact)?;
        let GeneratedOutput::Text(body) = out else {
            return Err("expected text".into());
        };
        assert_snapmaker_body(&body)?;
        Ok(())
    }

    #[test]
    fn outline_without_a_tool_id_is_refused() -> Result<(), String> {
        let mut project = Project::default();
        project.board.width = 40.0;
        project.board.height = 30.0;
        project.board.thickness = 1.6;
        let artifact = Artifact {
            id: 1,
            name: "outline".into(),
            kind: "outline_gcode".into(),
            layers: vec![],
            settings: serde_json::json!({
                "pass_depth_mm":0.5
            }),
            machine: Some(SNAPMAKER_A350T.into()),
            path: "outline.nc".into(),
            generated_at_revision: None,
            generated_hash: None,
            job: None,
        };
        let err = generate(&project, &artifact)
            .err()
            .ok_or("expected refusal")?;
        assert!(err.contains("tool_id"), "{err}");
        Ok(())
    }

    #[test]
    fn snapmaker_outline_artifact_refuses_tab_count_above_range() -> Result<(), String> {
        for tabs in [17_u64, 260] {
            let mut project = Project::default();
            project.board.width = 40.0;
            project.board.height = 30.0;
            project.board.thickness = 1.6;
            let artifact = Artifact {
                id: 1,
                name: "outline".into(),
                kind: "outline_gcode".into(),
                layers: vec![],
                settings: serde_json::json!({
                    "tool_id":"iso-0.2",
                    "pass_depth_mm":0.5,
                    "tabs": tabs
                }),
                machine: Some(SNAPMAKER_A350T.into()),
                path: "outline.nc".into(),
                generated_at_revision: None,
                generated_hash: None,
                job: None,
            };
            let err = generate(&project, &artifact)
                .err()
                .ok_or("expected refusal")?;
            assert!(err.contains("tabs must be 0 to 16"), "tabs {tabs}: {err}");
        }
        Ok(())
    }

    #[test]
    fn snapmaker_outline_artifact_refuses_non_integer_tab_count() -> Result<(), String> {
        let mut project = Project::default();
        project.board.width = 40.0;
        project.board.height = 30.0;
        project.board.thickness = 1.6;
        let artifact = Artifact {
            id: 1,
            name: "outline".into(),
            kind: "outline_gcode".into(),
            layers: vec![],
            settings: serde_json::json!({
                "tool_id":"iso-0.2",
                "pass_depth_mm":0.5,
                "tabs": 4.5
            }),
            machine: Some(SNAPMAKER_A350T.into()),
            path: "outline.nc".into(),
            generated_at_revision: None,
            generated_hash: None,
            job: None,
        };
        let err = generate(&project, &artifact)
            .err()
            .ok_or("expected refusal")?;
        assert!(err.contains("tabs must be 0 to 16"), "{err}");
        Ok(())
    }

    fn snapmaker_outline_board_larger_than_work_area_err() -> Result<String, String> {
        let mut project = Project::default();
        project.board.width = 100.0;
        project.board.height = 340.0;
        project.board.thickness = 1.6;
        let artifact = Artifact {
            id: 1,
            name: "outline".into(),
            kind: "outline_gcode".into(),
            layers: vec![],
            settings: serde_json::json!({
                "tool_id":"iso-0.2",
                "pass_depth_mm":0.5
            }),
            machine: Some(SNAPMAKER_A350T.into()),
            path: "outline.nc".into(),
            generated_at_revision: None,
            generated_hash: None,
            job: None,
        };
        generate(&project, &artifact)
            .err()
            .ok_or("expected refusal".into())
    }

    #[test]
    fn snapmaker_outline_artifact_refuses_board_larger_than_work_area() -> Result<(), String> {
        let err = snapmaker_outline_board_larger_than_work_area_err()?;
        assert!(snapmaker_outline_work_area_refusal(&err), "{err}");
        Ok(())
    }

    #[test]
    fn snapmaker_drill_artifact_on_board_with_no_holes_says_no_holes() -> Result<(), String> {
        let mut project = Project::default();
        project.board.width = 40.0;
        project.board.height = 30.0;
        project.board.thickness = 1.6;
        let mut profile = crate::machine_profile::builtin_machine_profile(SNAPMAKER_A350T)?;
        profile.mill.tool = vec![pcbcraft_doc::MillTool {
            id: "drill-0.3".into(),
            diameter_mm: 0.3,
            feed_mm_min: 300.0,
            plunge_mm_min: 100.0,
            spindle_percent: 100.0,
        }];
        project.machine_profiles.push(profile);
        let artifact = Artifact {
            id: 1,
            name: "drill".into(),
            kind: "drill_gcode".into(),
            layers: vec![],
            settings: serde_json::json!({
                "tool_ids":["drill-0.3"]
            }),
            machine: Some(SNAPMAKER_A350T.into()),
            path: "cam/".into(),
            generated_at_revision: None,
            generated_hash: None,
            job: None,
        };
        let err = generate(&project, &artifact)
            .err()
            .ok_or("expected refusal")?;
        assert!(err.contains("no holes to drill"), "{err}");
        assert!(!err.contains("never starts the spindle"), "{err}");
        Ok(())
    }

    #[test]
    fn snapmaker_drill_artifact_refuses_spindle_percent_below_range() -> Result<(), String> {
        let project = snapmaker_drill_project()?;
        let artifact = Artifact {
            id: 1,
            name: "drill".into(),
            kind: "drill_gcode".into(),
            layers: vec![],
            settings: serde_json::json!({
                "tool_ids":["drill-0.3"],
                "spindle_percent":40.0
            }),
            machine: Some(SNAPMAKER_A350T.into()),
            path: "cam/".into(),
            generated_at_revision: None,
            generated_hash: None,
            job: None,
        };
        let err = generate(&project, &artifact)
            .err()
            .ok_or("expected refusal")?;
        assert!(err.contains("50 to 100"), "{err}");
        Ok(())
    }

    #[test]
    fn snapmaker_isolation_artifact_refuses_depth_past_board_thickness() -> Result<(), String> {
        let project = track_project_for_isolation();
        let artifact = Artifact {
            id: 1,
            name: "iso".into(),
            kind: "isolation_gcode".into(),
            layers: vec![],
            settings: serde_json::json!({
                "side":"top",
                "tool":{"diameter_mm":0.2,"feed_mm_min":300.0,"plunge_mm_min":100.0,"depth_mm":5.0,"passes":1,"spindle_rpm":18000}
            }),
            machine: Some(SNAPMAKER_A350T.into()),
            path: "cam/".into(),
            generated_at_revision: None,
            generated_hash: None,
            job: None,
        };
        let err = generate(&project, &artifact)
            .err()
            .ok_or("expected refusal")?;
        assert!(err.contains("deeper than"), "{err}");
        Ok(())
    }

    fn snapmaker_isolation_path_outside_work_area_err() -> Result<String, String> {
        let mut project = track_project_for_isolation();
        project.board.width = 350.0;
        project.board.tracks[0].start = pcbcraft_geom::Point::new(300.0, 10.0);
        project.board.tracks[0].end = pcbcraft_geom::Point::new(330.0, 10.0);
        let artifact = Artifact {
            id: 1,
            name: "iso".into(),
            kind: "isolation_gcode".into(),
            layers: vec![],
            settings: serde_json::json!({
                "side":"top",
                "tool":{"diameter_mm":0.2,"feed_mm_min":300.0,"plunge_mm_min":100.0,"depth_mm":0.08,"passes":1,"spindle_rpm":18000}
            }),
            machine: Some(SNAPMAKER_A350T.into()),
            path: "cam/".into(),
            generated_at_revision: None,
            generated_hash: None,
            job: None,
        };
        generate(&project, &artifact)
            .err()
            .ok_or("expected refusal".into())
    }

    #[test]
    fn snapmaker_isolation_artifact_refuses_path_outside_work_area() -> Result<(), String> {
        let err = snapmaker_isolation_path_outside_work_area_err()?;
        assert!(snapmaker_isolation_work_area_refusal(&err), "{err}");
        Ok(())
    }

    fn snapmaker_drill_hole_outside_work_area_err() -> Result<String, String> {
        let mut project = snapmaker_drill_project()?;
        // Mounting holes need larger bits than the single tool in settings; only the via is past reach.
        project.board.holes.clear();
        project.board.vias[0].position = pcbcraft_geom::Point::new(350.0, 10.0);
        let artifact = Artifact {
            id: 1,
            name: "drill".into(),
            kind: "drill_gcode".into(),
            layers: vec![],
            settings: serde_json::json!({
                "tool_ids":["drill-0.3"]
            }),
            machine: Some(SNAPMAKER_A350T.into()),
            path: "cam/".into(),
            generated_at_revision: None,
            generated_hash: None,
            job: None,
        };
        generate(&project, &artifact)
            .err()
            .ok_or("expected refusal".into())
    }

    #[test]
    fn snapmaker_drill_artifact_refuses_hole_outside_work_area() -> Result<(), String> {
        let err = snapmaker_drill_hole_outside_work_area_err()?;
        assert!(snapmaker_drill_work_area_refusal(&err), "{err}");
        Ok(())
    }

    #[test]
    fn each_snapmaker_refusal_test_uses_unique_expected_wording() -> Result<(), String> {
        let needles = [
            ("isolation", ISOLATION_OUTSIDE_WORK_AREA),
            ("outline", OUTLINE_EXCEEDS_WORK_AREA),
            ("drill finalize", "work area of profile"),
        ];
        for (i, (name_a, needle_a)) in needles.iter().enumerate() {
            for (name_b, needle_b) in needles.iter().skip(i + 1) {
                if needle_a == needle_b {
                    return Err(format!("{name_a} and {name_b} share the same needle"));
                }
            }
        }
        Ok(())
    }

    #[test]
    fn no_snapmaker_work_area_test_accepts_work_area_or_outside_alone() -> Result<(), String> {
        let src = include_str!("generate.rs");
        let loose = [r#"err.contains("work area")"#, r#"err.contains("outside")"#].join(" || ");
        if src.contains(&loose) {
            return Err("work area tests still use a loose OR assertion".into());
        }
        Ok(())
    }

    #[test]
    fn isolation_refusal_test_fails_when_drill_or_finish_check_refused() -> Result<(), String> {
        let drill_finalize = format!(
            "X 350 mm on line 42 is outside the 0 to 320 mm work area of profile {SNAPMAKER_A350T}"
        );
        if snapmaker_isolation_work_area_refusal(&drill_finalize) {
            return Err("drill finalize text must not pass the isolation needle".into());
        }
        if snapmaker_isolation_work_area_refusal(OUTLINE_EXCEEDS_WORK_AREA) {
            return Err("outline text must not pass the isolation needle".into());
        }
        Ok(())
    }

    #[test]
    fn drill_refusal_test_fails_when_isolation_or_finish_check_refused() -> Result<(), String> {
        let isolation = "coordinate (330.000, 10.000) is outside the machine work area";
        if snapmaker_drill_work_area_refusal(isolation) {
            return Err("isolation text must not pass the drill needle".into());
        }
        if snapmaker_drill_work_area_refusal(OUTLINE_EXCEEDS_WORK_AREA) {
            return Err("outline text must not pass the drill needle".into());
        }
        Ok(())
    }

    #[test]
    fn snapmaker_work_area_refusal_tests_pass_in_generate_rs() -> Result<(), String> {
        let iso = snapmaker_isolation_path_outside_work_area_err()?;
        assert!(snapmaker_isolation_work_area_refusal(&iso), "{iso}");
        let drill = snapmaker_drill_hole_outside_work_area_err()?;
        assert!(snapmaker_drill_work_area_refusal(&drill), "{drill}");
        let outline = snapmaker_outline_board_larger_than_work_area_err()?;
        assert!(snapmaker_outline_work_area_refusal(&outline), "{outline}");
        Ok(())
    }

    #[test]
    fn snapmaker_drill_artifact_refuses_zero_feed() -> Result<(), String> {
        let project = snapmaker_drill_project()?;
        let artifact = Artifact {
            id: 1,
            name: "drill".into(),
            kind: "drill_gcode".into(),
            layers: vec![],
            settings: serde_json::json!({
                "tool_ids":["drill-0.3"],
                "feed_mm_min":0.0
            }),
            machine: Some(SNAPMAKER_A350T.into()),
            path: "cam/".into(),
            generated_at_revision: None,
            generated_hash: None,
            job: None,
        };
        let err = generate(&project, &artifact)
            .err()
            .ok_or("expected refusal")?;
        assert!(err.contains("feed") && err.contains("zero"), "{err}");
        Ok(())
    }

    #[test]
    fn snapmaker_outline_artifact_refuses_zero_feed() -> Result<(), String> {
        let mut project = Project::default();
        project.board.width = 40.0;
        project.board.height = 30.0;
        project.board.thickness = 1.6;
        let artifact = Artifact {
            id: 1,
            name: "outline".into(),
            kind: "outline_gcode".into(),
            layers: vec![],
            settings: serde_json::json!({
                "tool_id":"iso-0.2",
                "pass_depth_mm":0.5,
                "feed_mm_min":0.0
            }),
            machine: Some(SNAPMAKER_A350T.into()),
            path: "outline.nc".into(),
            generated_at_revision: None,
            generated_hash: None,
            job: None,
        };
        let err = generate(&project, &artifact)
            .err()
            .ok_or("expected refusal")?;
        assert!(err.contains("feed") && err.contains("zero"), "{err}");
        Ok(())
    }

    #[test]
    fn snapmaker_drill_artifact_refuses_unknown_tool() -> Result<(), String> {
        let project = snapmaker_drill_project()?;
        let artifact = Artifact {
            id: 1,
            name: "drill".into(),
            kind: "drill_gcode".into(),
            layers: vec![],
            settings: serde_json::json!({
                "tool_ids":["no-such-bit"]
            }),
            machine: Some(SNAPMAKER_A350T.into()),
            path: "cam/".into(),
            generated_at_revision: None,
            generated_hash: None,
            job: None,
        };
        let err = generate(&project, &artifact)
            .err()
            .ok_or("expected refusal")?;
        assert!(err.contains("no tool named"), "{err}");
        Ok(())
    }

    #[test]
    fn snapmaker_outline_artifact_refuses_unknown_tool() -> Result<(), String> {
        let mut project = Project::default();
        project.board.width = 40.0;
        project.board.height = 30.0;
        project.board.thickness = 1.6;
        let artifact = Artifact {
            id: 1,
            name: "outline".into(),
            kind: "outline_gcode".into(),
            layers: vec![],
            settings: serde_json::json!({
                "tool_id":"no-such-bit",
                "pass_depth_mm":0.5
            }),
            machine: Some(SNAPMAKER_A350T.into()),
            path: "outline.nc".into(),
            generated_at_revision: None,
            generated_hash: None,
            job: None,
        };
        let err = generate(&project, &artifact)
            .err()
            .ok_or("expected refusal")?;
        assert!(err.contains("no tool named"), "{err}");
        Ok(())
    }
}
