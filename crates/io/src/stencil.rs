//! Solder paste stencil package: paste Gerbers, a laser cut path, and a manifest
//! with area-ratio warnings.
//!
//! # Rules
//! - `stencil_files` names cut SVGs with [`STENCIL_CUT_FILE_NAME`].
//! - Export packages name stencil cuts from each package record template in
//!   `crates/io/src/export_package.rs`, not `STENCIL_CUT_FILE_NAME`.

use crate::gerber::gerber_paste_stencil;
use pcbcraft_doc::{Footprint, Layer, Pad, Project};
use pcbcraft_geom::Point;
use pcbcraft_geom::poly::{self, Ring};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Minimum recommended area ratio (opening area over perimeter times thickness).
pub const DEFAULT_MIN_AREA_RATIO: f64 = 0.66;
/// Default stencil foil thickness used when settings omit one.
pub const DEFAULT_STENCIL_THICKNESS_MM: f64 = 0.12;
/// Relative cut SVG name inside a [`stencil_files`] package; `{side}` is `top` or `bottom`.
pub const STENCIL_CUT_FILE_NAME: &str = "stencil-cut-{side}.svg";

/// Top paste Gerber name inside a [`stencil_files`] package.
const STENCIL_PACKAGE_PASTE_TOP_GBR: &str = "paste-top.gbr";
/// Bottom paste Gerber name inside a [`stencil_files`] package.
const STENCIL_PACKAGE_PASTE_BOTTOM_GBR: &str = "paste-bottom.gbr";
/// Manifest JSON name inside a [`stencil_files`] package.
const STENCIL_PACKAGE_MANIFEST_JSON: &str = "manifest.json";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StencilOptions {
    #[serde(default)]
    pub kerf_mm: f64,
    #[serde(default)]
    pub reduction_pct: f64,
    #[serde(default = "default_thickness")]
    pub thickness_mm: f64,
    #[serde(default = "default_true")]
    pub cut_file: bool,
}

fn default_thickness() -> f64 {
    DEFAULT_STENCIL_THICKNESS_MM
}

fn default_true() -> bool {
    true
}

/// Names `stencil_files` always writes besides cut SVGs.
const STENCIL_PACKAGE_OUTPUT_NAMES: &[&str] = &[
    STENCIL_PACKAGE_PASTE_TOP_GBR,
    STENCIL_PACKAGE_PASTE_BOTTOM_GBR,
    STENCIL_PACKAGE_MANIFEST_JSON,
];

impl Default for StencilOptions {
    fn default() -> Self {
        Self {
            kerf_mm: 0.0,
            reduction_pct: 0.0,
            thickness_mm: DEFAULT_STENCIL_THICKNESS_MM,
            cut_file: true,
        }
    }
}

pub fn stencil_options_from_settings(
    settings: &serde_json::Value,
) -> Result<StencilOptions, String> {
    if settings.is_null() {
        return Ok(StencilOptions::default());
    }
    let opts: StencilOptions = serde_json::from_value(settings.clone())
        .map_err(|e| format!("stencil settings are invalid: {e}"))?;
    validate_stencil_options(&opts)?;
    Ok(opts)
}

const STENCIL_KERF_RANGE_MSG: &str = "stencil kerf must be 0 to 0.5 mm";

fn stencil_kerf_acceptable(kerf_mm: f64) -> bool {
    (0.0..=0.5).contains(&kerf_mm) && kerf_mm.is_finite()
}

/// Refuse kerf values the standalone stencil cut export accepts.
pub fn validate_stencil_kerf_mm(kerf_mm: f64) -> Result<(), String> {
    if stencil_kerf_acceptable(kerf_mm) {
        Ok(())
    } else {
        Err(STENCIL_KERF_RANGE_MSG.into())
    }
}

/// Refuse kerf on a machine profile laser operation row; names the profile and row.
pub(crate) fn validate_stencil_kerf_on_profile_row(
    profile_name: &str,
    row_name: &str,
    kerf_mm: f64,
) -> Result<(), String> {
    if stencil_kerf_acceptable(kerf_mm) {
        Ok(())
    } else {
        Err(format!(
            "\"{profile_name}\", row {row_name}: {STENCIL_KERF_RANGE_MSG}"
        ))
    }
}

fn validated_stencil_cut_file_name(raw: &str) -> Result<&str, String> {
    if raw != raw.trim() {
        return Err("stencil cut file name must not have leading or trailing spaces".into());
    }
    if raw.is_empty() {
        return Err("stencil cut file name must not be empty".into());
    }
    if raw == "." || raw == ".." {
        return Err("stencil cut file name must not be . or ..".into());
    }
    if raw.contains('/') || raw.contains('\\') {
        return Err("stencil cut file name must be a single file name".into());
    }
    Ok(raw)
}

pub fn validate_stencil_options(o: &StencilOptions) -> Result<(), String> {
    validate_stencil_kerf_mm(o.kerf_mm)?;
    if !(0.0..=50.0).contains(&o.reduction_pct) || !o.reduction_pct.is_finite() {
        return Err("stencil reduction must be 0 to 50 percent".into());
    }
    if !(0.02..=0.5).contains(&o.thickness_mm) || !o.thickness_mm.is_finite() {
        return Err("stencil thickness must be 0.02 to 0.5 mm".into());
    }
    validate_stencil_cut_name_pattern(STENCIL_CUT_FILE_NAME, o.cut_file)
}

/// Refuse cut SVG names that are unsafe or collide with other files in a stencil package.
///
/// # Rules
/// - Collisions count only when `cut_file` is on, because no cut SVG is written otherwise.
fn validate_stencil_cut_name_pattern(pattern: &str, cut_file: bool) -> Result<(), String> {
    let name = validated_stencil_cut_file_name(pattern)?;
    if cut_file {
        for layer in [Layer::Front, Layer::Back] {
            let resolved = stencil_cut_relative_name(name, layer);
            if stencil_cut_resolved_name_collides_with_package_file(&resolved) {
                return Err(format!(
                    "stencil cut file name {resolved} is already used by another file in the stencil package"
                ));
            }
        }
    }
    Ok(())
}

/// One stencil cut SVG with the board side it belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StencilCutFile {
    /// Relative file name inside the stencil package.
    pub name: String,
    /// Board face the openings were taken from.
    pub side: Layer,
    /// SVG text of the laser cut paths.
    pub text: String,
}

fn stencil_cut_side_label(layer: Layer) -> &'static str {
    if layer == Layer::Front {
        "top"
    } else {
        "bottom"
    }
}

fn stencil_cut_relative_name(pattern: &str, layer: Layer) -> String {
    pattern.replace("{side}", stencil_cut_side_label(layer))
}

fn stencil_cut_resolved_name_collides_with_package_file(resolved: &str) -> bool {
    STENCIL_PACKAGE_OUTPUT_NAMES
        .iter()
        .any(|package_name| resolved.eq_ignore_ascii_case(package_name))
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AreaRatioWarning {
    pub reference: String,
    pub pad: String,
    pub side: String,
    pub area_ratio: f64,
    pub minimum: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StencilManifest {
    pub format: String,
    pub version: u32,
    pub files: Vec<String>,
    pub area_ratio_warnings: Vec<AreaRatioWarning>,
}

fn reference_for(p: &Project, footprint: &Footprint) -> String {
    p.component(footprint.component)
        .map(|c| c.reference.clone())
        .unwrap_or_else(|| format!("U{}", footprint.component))
}

fn paste_margin(p: &Project, footprint: &Footprint) -> f64 {
    p.component(footprint.component)
        .and_then(|c| c.library_footprint.as_ref())
        .and_then(|lf| lf.definition.rules.as_ref())
        .and_then(|r| r.paste_margin)
        .unwrap_or(crate::gerber::DEFAULT_PASTE_MARGIN)
}

/// Whether the pad takes stencil paste on `layer`: a surface-mounted pad on
/// the face its part sits on, as the paste Gerber decides it.
fn pad_on_layer(fp: &Footprint, pad: &Pad, layer: Layer) -> bool {
    crate::gerber::pad_is_smd(pad) && crate::gerber::pad_on_side(fp, pad, layer)
}

/// The paste openings of one pad in board coordinates: the pad as it lies on
/// the turned footprint, grown by the paste margin, shrunk about the pad's own
/// centre, then pulled in by half the kerf.
///
/// # Rules
/// - The stencil cut file and the laser package both use this, so they agree.
/// - `None` means the offset left the range of the geometry engine.
///
/// # Dependencies
/// - crates/geom/src/poly.rs
pub(crate) fn opening_rings(
    fp: &Footprint,
    pad: &Pad,
    margin: f64,
    reduction_pct: f64,
    kerf_mm: f64,
) -> Option<Vec<Ring>> {
    let scale = 1.0 - reduction_pct / 100.0;
    let mut outline: Ring = pad
        .outline_points()
        .into_iter()
        .map(|v| fp.place(v))
        .collect();
    if outline.first() != outline.last()
        && let Some(first) = outline.first().copied()
    {
        outline.push(first);
    }
    let centre = fp.pad_world_position(pad);
    let mut pieces = poly::offset(&[vec![outline]], margin)?;
    for point in pieces.iter_mut().flatten().flatten() {
        *point = Point::new(
            centre.x + (point.x - centre.x) * scale,
            centre.y + (point.y - centre.y) * scale,
        );
    }
    if kerf_mm > 0.0 {
        pieces = poly::offset(&pieces, -kerf_mm / 2.0)?;
    }
    Some(pieces.into_iter().flatten().collect())
}

fn polygon_area(points: &[Point]) -> f64 {
    if points.len() < 3 {
        return 0.0;
    }
    let mut area = 0.0;
    for pair in points.windows(2) {
        area += pair[0].x * pair[1].y - pair[1].x * pair[0].y;
    }
    (area / 2.0).abs()
}

fn polygon_perimeter(points: &[Point]) -> f64 {
    points
        .windows(2)
        .map(|pair| {
            let dx = pair[1].x - pair[0].x;
            let dy = pair[1].y - pair[0].y;
            (dx * dx + dy * dy).sqrt()
        })
        .sum()
}

pub fn area_ratio_warnings(
    p: &Project,
    options: &StencilOptions,
) -> Result<Vec<AreaRatioWarning>, String> {
    p.validate()?;
    validate_stencil_options(options)?;
    let mut warnings = Vec::new();
    for layer in [Layer::Front, Layer::Back] {
        let side = if layer == Layer::Front {
            "top"
        } else {
            "bottom"
        };
        for fp in &p.board.footprints {
            let reference = reference_for(p, fp);
            let margin = paste_margin(p, fp);
            for pad in &fp.pads {
                if !pad_on_layer(fp, pad, layer) {
                    continue;
                }
                let Some(ring) = opening_rings(fp, pad, margin, options.reduction_pct, 0.0)
                    .and_then(|rings| rings.into_iter().next())
                else {
                    continue;
                };
                let area = polygon_area(&ring);
                let perimeter = polygon_perimeter(&ring);
                if perimeter <= 0.0 {
                    continue;
                }
                let ratio = area / (perimeter * options.thickness_mm);
                if ratio < DEFAULT_MIN_AREA_RATIO {
                    warnings.push(AreaRatioWarning {
                        reference: reference.clone(),
                        pad: pad.number.clone(),
                        side: side.into(),
                        area_ratio: (ratio * 1000.0).round() / 1000.0,
                        minimum: DEFAULT_MIN_AREA_RATIO,
                    });
                }
            }
        }
    }
    warnings.sort_by(|a, b| (&a.reference, &a.pad, &a.side).cmp(&(&b.reference, &b.pad, &b.side)));
    Ok(warnings)
}

fn board_center_x(p: &Project) -> f64 {
    let edge = p
        .board
        .outline
        .as_ref()
        .map(|o| {
            o.iter()
                .map(|pt| pt.x)
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| {
                    (lo.min(x), hi.max(x))
                })
        })
        .unwrap_or((0.0, p.board.width));
    (edge.0 + edge.1) / 2.0
}

fn mirror_ring_x(ring: &mut [Point], center_x: f64) {
    for pt in ring.iter_mut() {
        pt.x = 2.0 * center_x - pt.x;
    }
}

fn mm_num(v: f64) -> String {
    let r = (v * 1000.0).round() / 1000.0;
    let r = if r == 0.0 { 0.0 } else { r };
    r.to_string()
}

fn ring_to_svg_path(ring: &[Point]) -> String {
    let Some(first) = ring.first() else {
        return String::new();
    };
    let mut d = format!("M {} {}", mm_num(first.x), mm_num(first.y));
    for p in ring.iter().skip(1) {
        d.push_str(&format!(" L {} {}", mm_num(p.x), mm_num(p.y)));
    }
    if ring.len() > 2 {
        d.push_str(" Z");
    }
    d
}

fn bounds_of_rings(rings: &[Vec<Point>]) -> (Point, Point) {
    let mut min = Point::new(f64::INFINITY, f64::INFINITY);
    let mut max = Point::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
    for ring in rings {
        for p in ring {
            min.x = min.x.min(p.x);
            min.y = min.y.min(p.y);
            max.x = max.x.max(p.x);
            max.y = max.y.max(p.y);
        }
    }
    if !min.x.is_finite() {
        return (Point::default(), Point::new(1.0, 1.0));
    }
    (min, max)
}

fn stencil_cut_rings(
    p: &Project,
    layer: Layer,
    options: &StencilOptions,
) -> Result<Vec<Vec<Point>>, String> {
    p.validate()?;
    validate_stencil_options(options)?;
    let center_x = board_center_x(p);
    let mut rings: Vec<Vec<Point>> = Vec::new();
    for fp in &p.board.footprints {
        let margin = paste_margin(p, fp);
        for pad in &fp.pads {
            if !pad_on_layer(fp, pad, layer) {
                continue;
            }
            let openings = opening_rings(fp, pad, margin, options.reduction_pct, options.kerf_mm)
                .ok_or_else(|| "a paste opening is out of range".to_string())?;
            for mut ring in openings {
                if layer == Layer::Back {
                    mirror_ring_x(&mut ring, center_x);
                }
                rings.push(ring);
            }
        }
    }
    Ok(rings)
}

/// Laser cut SVG for paste openings on one board face.
///
/// # Rules
/// - Back openings are mirrored about the board centre like a bottom stencil.
/// - An empty side still yields a minimal SVG; package writers skip empty sides.
pub fn stencil_cut_svg(
    p: &Project,
    layer: Layer,
    options: &StencilOptions,
) -> Result<String, String> {
    let rings = stencil_cut_rings(p, layer, options)?;
    let (min, max) = bounds_of_rings(&rings);
    let width = (max.x - min.x).max(0.001);
    let height = (max.y - min.y).max(0.001);
    let mut body = String::new();
    body.push_str(
        "<g id=\"paste-openings\" fill=\"none\" stroke=\"black\" stroke-width=\"0.05\">\n",
    );
    for ring in &rings {
        body.push_str(&format!("<path d=\"{}\"/>\n", ring_to_svg_path(ring)));
    }
    body.push_str("</g>\n");
    Ok(format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}mm\" height=\"{h}mm\" viewBox=\"{min_x} {min_y} {w} {h}\">\n\
         <g transform=\"scale(1,-1)\">\n\
         {body}\
         </g>\n</svg>\n",
        w = mm_num(width),
        h = mm_num(height),
        min_x = mm_num(min.x),
        min_y = mm_num(-max.y),
        body = body
    ))
}

pub fn stencil_manifest_text(
    p: &Project,
    files: &[&str],
    warnings: &[AreaRatioWarning],
) -> Result<String, String> {
    p.validate()?;
    let manifest = StencilManifest {
        format: "pcbcraft-stencil-package".into(),
        version: 1,
        files: files.iter().map(|s| (*s).to_string()).collect(),
        area_ratio_warnings: warnings.to_vec(),
    };
    serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())
}

/// All files in a stencil package keyed by relative name.
///
/// # Rules
/// - Cut SVG keys use [`STENCIL_CUT_FILE_NAME`], not export package records.
pub fn stencil_files(
    p: &Project,
    options: &StencilOptions,
) -> Result<BTreeMap<String, String>, String> {
    p.validate()?;
    validate_stencil_options(options)?;
    let mut map = BTreeMap::new();
    map.insert(
        STENCIL_PACKAGE_PASTE_TOP_GBR.into(),
        gerber_paste_stencil(p, Layer::Front)?,
    );
    map.insert(
        STENCIL_PACKAGE_PASTE_BOTTOM_GBR.into(),
        gerber_paste_stencil(p, Layer::Back)?,
    );
    let mut names = vec![
        STENCIL_PACKAGE_PASTE_TOP_GBR.to_string(),
        STENCIL_PACKAGE_PASTE_BOTTOM_GBR.to_string(),
    ];
    if options.cut_file {
        for cut in stencil_cut_files(p, options)? {
            names.push(cut.name.clone());
            map.insert(cut.name, cut.text);
        }
    }
    let warnings = area_ratio_warnings(p, options)?;
    let manifest = stencil_manifest_text(
        p,
        &names.iter().map(String::as_str).collect::<Vec<_>>(),
        &warnings,
    )?;
    map.insert(STENCIL_PACKAGE_MANIFEST_JSON.into(), manifest);
    Ok(map)
}

/// Stencil cut SVG files; sides with no openings are omitted.
pub fn stencil_cut_files(
    p: &Project,
    options: &StencilOptions,
) -> Result<Vec<StencilCutFile>, String> {
    p.validate()?;
    validate_stencil_options(options)?;
    let mut out: Vec<StencilCutFile> = Vec::new();
    for layer in [Layer::Front, Layer::Back] {
        let rings = stencil_cut_rings(p, layer, options)?;
        if rings.is_empty() {
            continue;
        }
        let name = stencil_cut_relative_name(STENCIL_CUT_FILE_NAME, layer);
        if out.iter().any(|f| f.name == name) {
            return Err(format!(
                "stencil cut file name {name} is shared by more than one side; put {{side}} in the name"
            ));
        }
        out.push(StencilCutFile {
            name,
            side: layer,
            text: stencil_cut_svg(p, layer, options)?,
        });
    }
    Ok(out)
}

/// Paste Gerbers for export-package `paste_gerbers` (top and bottom, not mirrored).
pub fn paste_gerber_files(p: &Project) -> Result<BTreeMap<String, String>, String> {
    let mut map = BTreeMap::new();
    map.insert(
        STENCIL_PACKAGE_PASTE_TOP_GBR.into(),
        gerber_paste_stencil(p, Layer::Front)?,
    );
    map.insert(
        STENCIL_PACKAGE_PASTE_BOTTOM_GBR.into(),
        gerber_paste_stencil(p, Layer::Back)?,
    );
    Ok(map)
}

#[cfg(test)]
mod stencil_tests {
    use super::*;
    use pcbcraft_doc::{Footprint, Project};

    fn back_smd_fixture() -> Result<Project, String> {
        smd_fixture_at(Point::default())
    }

    /// One 1.2 by 0.8 pad, `offset` from the origin of its part.
    fn smd_fixture_at(offset: Point) -> Result<Project, String> {
        let mut p = Project::default();
        let pad = pcbcraft_doc::Pad {
            number: "1".into(),
            diameter: 0.8,
            offset,
            geometry: Some(pcbcraft_library::FootprintPad {
                number: "1".into(),
                pad_type: "smd".into(),
                shape: "rect".into(),
                position: offset,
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
        p.board.footprints.push(Footprint {
            id: 3,
            component: 1,
            position: Point::new(30.0, 20.0),
            rotation: 0.0,
            pads: vec![pad.clone()],
            side: Some(Layer::Back),
            ..Default::default()
        });
        p.components.push(pcbcraft_doc::Component {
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
        p.board.fiducials.push(pcbcraft_doc::Fiducial {
            id: 2,
            position: Point::new(5.0, 5.0),
            diameter: 1.0,
            layer: Layer::Back,
        });
        crate::test_support::embed_pad_geometry(&mut p);
        p.validate()?;
        Ok(p)
    }

    /// The offset of a pad counts once and the part's rotation counts too:
    /// a 1.2 by 0.8 pad, 2 mm right of a part turned a quarter.
    #[test]
    fn saved_stencil_settings_reject_removed_cut_file_name() -> Result<(), String> {
        let settings = serde_json::json!({"cut_file_name": "x-{side}.svg"});
        if stencil_options_from_settings(&settings).is_ok() {
            return Err(
                "legacy stencil cut_file_name settings must be refused after the field was removed"
                    .into(),
            );
        }
        Ok(())
    }

    #[test]
    fn stencil_kerf_must_stay_between_zero_and_half_a_millimetre() -> Result<(), String> {
        const MSG: &str = "stencil kerf must be 0 to 0.5 mm";
        for bad in [-0.01, 0.51, f64::NAN, f64::INFINITY] {
            let refused = validate_stencil_kerf_mm(bad);
            if !refused.as_ref().is_err_and(|e| e == MSG) {
                return Err(format!(
                    "kerf {bad} must be refused with {MSG:?}, got {refused:?}"
                ));
            }
        }
        validate_stencil_kerf_mm(0.0)?;
        validate_stencil_kerf_mm(0.5)?;
        Ok(())
    }

    #[test]
    fn a_turned_part_gets_its_opening_on_the_pad() -> Result<(), String> {
        let mut p = smd_fixture_at(Point::new(2.0, 0.0))?;
        let fp = p.board.footprints.first_mut().ok_or("no footprint")?;
        fp.side = None;
        fp.rotation = 90.0;
        let svg = stencil_cut_svg(&p, Layer::Front, &StencilOptions::default())?;
        assert!(svg.contains("scale(1,-1)"), "{svg}");
        assert!(svg.contains("viewBox=\"29.6 -22.6 0.8 1.2\""), "{svg}");
        let kerfed = StencilOptions {
            kerf_mm: 0.2,
            ..StencilOptions::default()
        };
        let svg = stencil_cut_svg(&p, Layer::Front, &kerfed)?;
        assert!(svg.contains("viewBox=\"29.7 -22.5 0.6 1\""), "{svg}");
        Ok(())
    }

    #[test]
    fn stencil_paste_gerber_keeps_bottom_coordinates() -> Result<(), String> {
        let p = back_smd_fixture()?;
        let fab = crate::gerber::gerber_paste(&p, Layer::Back)?;
        let stencil = gerber_paste_stencil(&p, Layer::Back)?;
        assert!(
            fab.contains("X30000000Y20000000"),
            "fab paste keeps design x on the bottom"
        );
        assert!(
            stencil.contains("X30000000Y20000000"),
            "stencil paste keeps board x"
        );
        assert!(
            stencil.contains("FiducialMark"),
            "fiducials use their own aperture"
        );
        Ok(())
    }

    #[test]
    fn stencil_cut_mirrors_bottom_openings_only() -> Result<(), String> {
        let mut p = back_smd_fixture()?;
        // Off the centre line of the 60 mm board, so the mirror moves the pad.
        p.board.footprints[0].position = Point::new(10.0, 20.0);
        let svg = stencil_cut_svg(&p, Layer::Back, &StencilOptions::default())?;
        assert!(
            svg.contains("viewBox=\"49.4 -20.4 1.2 0.8\""),
            "bottom pad appears mirrored in cut view: {svg}"
        );
        Ok(())
    }

    fn smd_footprint(
        footprint_id: u64,
        component_id: u64,
        position: Point,
        side: Option<Layer>,
    ) -> Footprint {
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
        Footprint {
            id: footprint_id,
            component: component_id,
            position,
            rotation: 0.0,
            pads: vec![pad],
            side,
            ..Default::default()
        }
    }

    fn smd_component(id: u64, reference: &str) -> pcbcraft_doc::Component {
        pcbcraft_doc::Component {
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
        }
    }

    fn paste_opening_path_count(svg: &str) -> Result<usize, String> {
        let openings = svg
            .split("<g id=\"paste-openings\"")
            .nth(1)
            .and_then(|chunk| chunk.split("</g>").next())
            .ok_or("paste openings group missing")?;
        Ok(openings.matches("<path ").count())
    }

    #[test]
    fn stencil_cut_files_hold_one_side_per_drawing() -> Result<(), String> {
        let mut p = Project::default();
        // Same x so the bottom mirror differs from the top viewBox (not x=50, which mirrors to match).
        let at = Point::new(10.0, 20.0);
        p.board.footprints = vec![
            smd_footprint(3, 1, at, None),
            smd_footprint(4, 2, at, Some(Layer::Back)),
        ];
        p.components = vec![smd_component(1, "U1"), smd_component(2, "U2")];
        crate::test_support::embed_pad_geometry(&mut p);
        p.validate()?;
        let cuts = stencil_cut_files(&p, &StencilOptions::default())?;
        assert_eq!(cuts.len(), 2, "both sides with paste each get a drawing");
        let top = cuts
            .iter()
            .find(|c| c.name == "stencil-cut-top.svg")
            .ok_or("top cut file")?;
        let bottom = cuts
            .iter()
            .find(|c| c.name == "stencil-cut-bottom.svg")
            .ok_or("bottom cut file")?;
        assert_eq!(paste_opening_path_count(&top.text)?, 1);
        assert_eq!(paste_opening_path_count(&bottom.text)?, 1);
        assert!(
            top.text.contains("viewBox=\"9.4 -20.4 1.2 0.8\""),
            "top drawing keeps top coordinates: {}",
            top.text
        );
        assert!(
            bottom.text.contains("viewBox=\"49.4 -20.4 1.2 0.8\""),
            "bottom drawing mirrors the back pad: {}",
            bottom.text
        );
        Ok(())
    }

    #[test]
    fn stencil_cut_files_omit_sides_with_no_openings() -> Result<(), String> {
        let p = back_smd_fixture()?;
        let cuts = stencil_cut_files(&p, &StencilOptions::default())?;
        assert_eq!(cuts.len(), 1);
        assert_eq!(cuts[0].name, "stencil-cut-bottom.svg");
        assert_eq!(cuts[0].side, Layer::Back);
        Ok(())
    }

    #[test]
    fn stencil_cut_files_returns_side() -> Result<(), String> {
        let mut p = Project::default();
        let at = Point::new(10.0, 20.0);
        p.board.footprints = vec![
            smd_footprint(3, 1, at, None),
            smd_footprint(4, 2, at, Some(Layer::Back)),
        ];
        p.components = vec![smd_component(1, "U1"), smd_component(2, "U2")];
        crate::test_support::embed_pad_geometry(&mut p);
        p.validate()?;
        let cuts = stencil_cut_files(&p, &StencilOptions::default())?;
        let top = cuts
            .iter()
            .find(|c| c.side == Layer::Front)
            .ok_or("top side cut")?;
        let bottom = cuts
            .iter()
            .find(|c| c.side == Layer::Back)
            .ok_or("bottom side cut")?;
        assert_eq!(top.name, "stencil-cut-top.svg");
        assert_eq!(bottom.name, "stencil-cut-bottom.svg");
        Ok(())
    }

    #[test]
    fn stencil_cut_file_name_refuses_parent_segment_and_outer_spaces() -> Result<(), String> {
        for bad in ["..", ".", " stencil.svg", "stencil.svg "] {
            for cut_file in [true, false] {
                if validate_stencil_cut_name_pattern(bad, cut_file).is_ok() {
                    return Err(format!(
                        "stencil cut file name {bad:?} must be refused with cut_file {cut_file}"
                    ));
                }
            }
        }
        Ok(())
    }

    #[test]
    fn cut_file_false_allows_colliding_cut_file_name() -> Result<(), String> {
        for colliding in [
            STENCIL_PACKAGE_PASTE_TOP_GBR,
            STENCIL_PACKAGE_PASTE_BOTTOM_GBR,
            STENCIL_PACKAGE_MANIFEST_JSON,
            "paste-{side}.gbr",
        ] {
            validate_stencil_cut_name_pattern(colliding, false).map_err(|err| {
                format!("cut_file false must allow colliding name {colliding:?}, got {err}")
            })?;
        }
        Ok(())
    }

    #[test]
    fn cut_file_true_refuses_colliding_cut_file_name() -> Result<(), String> {
        for colliding in [
            STENCIL_PACKAGE_PASTE_TOP_GBR,
            STENCIL_PACKAGE_PASTE_BOTTOM_GBR,
            STENCIL_PACKAGE_MANIFEST_JSON,
            "paste-{side}.gbr",
        ] {
            let err = match validate_stencil_cut_name_pattern(colliding, true) {
                Err(message) => message,
                Ok(()) => {
                    return Err(format!(
                        "cut_file true must refuse colliding name {colliding:?}"
                    ));
                }
            };
            assert!(
                err.contains("stencil cut file name") && err.contains("stencil package"),
                "collision with another output is reported clearly: {err}"
            );
        }
        Ok(())
    }

    fn assert_refuses_stencil_cut_name_for_package_collision(bad: &str) -> Result<(), String> {
        let err = match validate_stencil_cut_name_pattern(bad, true) {
            Err(message) => message,
            Ok(()) => {
                return Err(format!(
                    "expected refusal for stencil cut file name {bad:?}"
                ));
            }
        };
        assert!(
            err.contains("stencil cut file name") && err.contains("stencil package"),
            "collision with another output is reported clearly: {err}"
        );
        Ok(())
    }

    #[test]
    fn refuses_manifest_json_when_only_letter_case_differs() -> Result<(), String> {
        for bad in ["Manifest.json", "MANIFEST.JSON"] {
            assert_refuses_stencil_cut_name_for_package_collision(bad)?;
        }
        Ok(())
    }

    #[test]
    fn refuses_paste_top_and_bottom_gbr_when_only_letter_case_differs() -> Result<(), String> {
        for bad in ["PASTE-TOP.GBR", "paste-BOTTOM.gbr"] {
            assert_refuses_stencil_cut_name_for_package_collision(bad)?;
        }
        Ok(())
    }

    #[test]
    fn refuses_cut_name_after_side_placeholder_replaced_with_wrong_case() -> Result<(), String> {
        assert_refuses_stencil_cut_name_for_package_collision("Paste-{side}.GBR")
    }

    #[test]
    fn each_stencil_package_output_name_has_one_shared_constant() -> Result<(), String> {
        assert_eq!(
            STENCIL_PACKAGE_OUTPUT_NAMES,
            &[
                STENCIL_PACKAGE_PASTE_TOP_GBR,
                STENCIL_PACKAGE_PASTE_BOTTOM_GBR,
                STENCIL_PACKAGE_MANIFEST_JSON,
            ]
        );
        assert_eq!(STENCIL_PACKAGE_PASTE_TOP_GBR, "paste-top.gbr");
        assert_eq!(STENCIL_PACKAGE_PASTE_BOTTOM_GBR, "paste-bottom.gbr");
        assert_eq!(STENCIL_PACKAGE_MANIFEST_JSON, "manifest.json");
        Ok(())
    }

    #[test]
    fn each_stencil_package_output_literal_appears_once_in_source() -> Result<(), String> {
        let src = include_str!("stencil.rs");
        let production = src
            .split_once("#[cfg(test)]")
            .map(|(before, _)| before)
            .ok_or("stencil.rs must have a test module")?;
        for literal in ["paste-top.gbr", "paste-bottom.gbr", "manifest.json"] {
            let needle = format!("\"{literal}\"");
            let count = production.matches(&needle).count();
            if count != 1 {
                return Err(format!(
                    "expected exactly one {needle} in production code, found {count}"
                ));
            }
        }
        Ok(())
    }

    #[test]
    fn stencil_collision_check_uses_shared_output_name_constants() -> Result<(), String> {
        for name in STENCIL_PACKAGE_OUTPUT_NAMES {
            assert!(stencil_cut_resolved_name_collides_with_package_file(name));
            let upper = name.to_ascii_uppercase();
            assert!(stencil_cut_resolved_name_collides_with_package_file(&upper));
        }
        Ok(())
    }

    #[test]
    fn stencil_files_writes_files_named_by_shared_constants() -> Result<(), String> {
        let p = back_smd_fixture()?;
        let files = stencil_files(&p, &StencilOptions::default())?;
        for name in STENCIL_PACKAGE_OUTPUT_NAMES {
            if !files.contains_key(*name) {
                return Err(format!("stencil_files must write {name}"));
            }
        }
        Ok(())
    }

    #[test]
    fn paste_gerber_files_uses_shared_paste_name_constants() -> Result<(), String> {
        let p = back_smd_fixture()?;
        let files = paste_gerber_files(&p)?;
        for name in [
            STENCIL_PACKAGE_PASTE_TOP_GBR,
            STENCIL_PACKAGE_PASTE_BOTTOM_GBR,
        ] {
            if !files.contains_key(name) {
                return Err(format!("paste_gerber_files must write {name}"));
            }
        }
        assert_eq!(files.len(), 2);
        Ok(())
    }

    #[test]
    fn stencil_package_lists_area_ratio_warnings_in_manifest() -> Result<(), String> {
        let p = back_smd_fixture()?;
        let opts = StencilOptions {
            thickness_mm: 0.5,
            ..StencilOptions::default()
        };
        let files = stencil_files(&p, &opts)?;
        let manifest = files.get(STENCIL_PACKAGE_MANIFEST_JSON).ok_or("manifest")?;
        assert!(manifest.contains("area_ratio_warnings"));
        assert!(files.contains_key(STENCIL_PACKAGE_PASTE_TOP_GBR));
        assert!(files.contains_key("stencil-cut-bottom.svg"));
        Ok(())
    }

    #[test]
    fn stencil_package_writes_paste_and_cut_for_sample_led_board() -> Result<(), String> {
        let json = include_str!("../tests/fixtures/sample_led_panel_base.json");
        let mut p: Project = serde_json::from_str(json).map_err(|e| e.to_string())?;
        // The LED sample is through-hole only; add one back SMD so cut export has a side to write.
        p.board.footprints.push(smd_footprint(
            15,
            16,
            Point::new(30.0, 20.0),
            Some(Layer::Back),
        ));
        p.components.push(smd_component(16, "U4"));
        crate::test_support::embed_pad_geometry(&mut p);
        p.validate()?;
        let files = stencil_files(&p, &StencilOptions::default())?;
        assert!(files.contains_key(STENCIL_PACKAGE_PASTE_TOP_GBR));
        assert!(files.contains_key(STENCIL_PACKAGE_PASTE_BOTTOM_GBR));
        assert!(
            files.contains_key("stencil-cut-bottom.svg"),
            "cut files are per side"
        );
        assert!(
            !files.contains_key("stencil-cut-top.svg"),
            "the LED sample has no top paste openings"
        );
        let manifest = files.get(STENCIL_PACKAGE_MANIFEST_JSON).ok_or("manifest")?;
        assert!(manifest.contains("area_ratio_warnings"));
        Ok(())
    }
}
