//! Read-only library-quality checks on authored footprints.
//!
//! # Rules
//! - Checks only read the definition; they return findings and never mutate pads or graphics.
//! - Stable `code` strings on each finding are part of the library contract.
//!
//! # Dependencies
//! - crates/library/src/lib.rs `FootprintDefinition`, `Graphic`, `Model3D`
//! - crates/library/src/footprint_pad_outline.rs `pad_outline_closed`, `pad_outlines_overlap`
//! - crates/geom/src/lib.rs segment and polygon helpers
use crate::footprint_pad_outline::{pad_outline_closed, pad_outlines_overlap};
use crate::{FootprintDefinition, Graphic, Model3D};
use pcbcraft_geom::{Point, point_in_polygon, polygon_edges, segments_cross};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

const SILK_PAD_CLEARANCE_MM: f64 = 0.2;
/// Smallest ring of empty board a courtyard has to leave around the copper
/// and artwork it encloses, in millimetres.
///
/// This is the least-density excess. A courtyard drawn at any density passes.
/// The courtyard generator refuses a margin below this number, so a generated
/// courtyard always satisfies `lib_courtyard_too_small`.
pub const MIN_COURTYARD_EXCESS_MM: f64 = 0.10;
const GRID_MM: f64 = 0.01;
const MM_PER_INCH: f64 = 25.4;
/// Allowed drift between summed clockwise pad steps and one full turn (`TAU`).
/// Monotonic clockwise numbering around the centroid sums to `TAU`; only `atan2` rounding is expected.
const PIN_ORDER_FULL_TURN_EPS: f64 = 1e-6;
/// Layers a courtyard rectangle may be drawn on: the native one and the
/// front and back courtyard layers of imported footprints.
const COURTYARD_LAYERS: [&str; 3] = ["pcbcraft.courtyard", "F.CrtYd", "B.CrtYd"];
const SILK_LAYER: &str = "F.SilkS";
const FAB_LAYER: &str = "F.Fab";
const REFDES_LAYER: &str = "F.Fab";

/// Severity of a footprint validation finding.
///
/// # Rules
/// - `Error` findings must be fixed before the footprint can be published.
/// - `Warning` findings are advisory and may be accepted by the library owner.
///
/// # Do not
/// - Add intermediate severity levels; the two-tier model is intentional.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FindingSeverity {
    /// Must be fixed before the footprint is treated as library quality.
    Error,
    /// Advisory; the library owner may accept the footprint anyway.
    Warning,
}

/// A single validation finding for a footprint.
///
/// # Rules
/// - `code` is a stable machine-readable identifier (e.g. `lib_pad_overlap`)
/// - `severity` indicates how critical the issue is
/// - `message` and `hint` describe the problem and fix
///
/// # Do not
/// - Change `code` values without updating all callers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FootprintFinding {
    /// Stable machine-readable id (for example `lib_pad_overlap`).
    pub code: String,
    /// How critical the issue is for publication.
    pub severity: FindingSeverity,
    /// Plain sentence describing the problem.
    pub message: String,
    /// Suggested fix shown beside the message.
    pub hint: String,
}

/// Whether `layer` is a courtyard layer. Shared by library checks, overlap and 3D alignment.
///
/// # Rules
/// - `pcbcraft.courtyard`, `F.CrtYd` and `B.CrtYd` count as courtyard layers.
///
/// # Do not
/// - Compare layer names to a courtyard literal anywhere else.
pub fn is_courtyard_layer(layer: &str) -> bool {
    COURTYARD_LAYERS.contains(&layer)
}

/// Whether a courtyard layer is on the back of the board (`B.CrtYd`).
///
/// # Rules
/// - Returns `true` for `B.CrtYd`, `false` for front courtyard layers
/// - Returns `None` when `layer` is not a courtyard layer
///
/// # Dependencies
/// - crates/library/src/footprint_check.rs `is_courtyard_layer`
pub fn courtyard_layer_is_back(layer: &str) -> Option<bool> {
    is_courtyard_layer(layer).then(|| layer == "B.CrtYd")
}

/// Run library-quality checks on a footprint definition.
///
/// # Rules
/// - Returns a vector of findings; empty vector means all checks pass
/// - Checks run in a fixed order: pad, pin, pin order, courtyard, silk, fab, origin, drill, layers
///
/// # Dependencies
/// - crates/library/src/lib.rs `FootprintDefinition`
/// - crates/library/src/footprint_check.rs `FootprintFinding`
///
/// # Do not
/// - Add checks that mutate the definition; this function is read-only.
pub fn check_footprint(def: &FootprintDefinition) -> Vec<FootprintFinding> {
    let mut findings = Vec::new();
    check_pad_overlap(def, &mut findings);
    check_duplicate_pad_numbers(def, &mut findings);
    check_pad_number_sequence(def, &mut findings);
    check_pin1(def, &mut findings);
    check_pin1_quadrant(def, &mut findings);
    check_pin_order(def, &mut findings);
    check_courtyard(def, &mut findings);
    check_courtyard_grid(def, &mut findings);
    check_silk_over_pad(def, &mut findings);
    check_silk_under_body(def, &mut findings);
    check_silk_stroke(def, &mut findings);
    check_fab_outline(def, &mut findings);
    check_origin_centre(def, &mut findings);
    check_drill_in_pad(def, &mut findings);
    check_npth_copper(def, &mut findings);
    check_smd_layers(def, &mut findings);
    check_refdes_text(def, &mut findings);
    check_model(def, &mut findings);
    check_ipc_name_hint(def, &mut findings);
    findings
}

pub(crate) fn push(
    findings: &mut Vec<FootprintFinding>,
    code: &str,
    severity: FindingSeverity,
    message: &str,
    hint: &str,
) {
    findings.push(FootprintFinding {
        code: code.to_owned(),
        severity,
        message: message.to_owned(),
        hint: hint.to_owned(),
    });
}

fn check_pad_overlap(def: &FootprintDefinition, findings: &mut Vec<FootprintFinding>) {
    for i in 0..def.pads.len() {
        for j in (i + 1)..def.pads.len() {
            // Pads of one pin may overlap: a split ground pad with its holes.
            if def.pads[i].number != def.pads[j].number
                && pad_outlines_overlap(&def.pads[i], &def.pads[j])
            {
                push(
                    findings,
                    "lib_pad_overlap",
                    FindingSeverity::Error,
                    "Two pads share the same copper area",
                    "Move or resize the pads so their outlines no longer overlap",
                );
                return;
            }
        }
    }
}

fn check_duplicate_pad_numbers(def: &FootprintDefinition, findings: &mut Vec<FootprintFinding>) {
    let mut seen = BTreeSet::new();
    for pad in &def.pads {
        if !seen.insert(pad.number.as_str()) {
            push(
                findings,
                "lib_pad_number_duplicate",
                FindingSeverity::Warning,
                "More than one pad uses the same number",
                "Those pads are one pin and take one net; renumber any that should be separate",
            );
            return;
        }
    }
}

fn check_pad_number_sequence(def: &FootprintDefinition, findings: &mut Vec<FootprintFinding>) {
    if def.pads.is_empty() {
        return;
    }
    let mut numbers = BTreeSet::new();
    for pad in &def.pads {
        let Ok(value) = pad.number.parse::<u32>() else {
            continue;
        };
        if value == 0 {
            push(
                findings,
                "lib_pad_number_missing",
                FindingSeverity::Error,
                "Pad numbers should start at 1, not 0",
                "Renumber the first pad to 1 and count up without gaps",
            );
            return;
        }
        numbers.insert(value);
    }
    if numbers.is_empty() {
        push(
            findings,
            "lib_pad_number_missing",
            FindingSeverity::Error,
            "Pad numbers should include decimal integers starting at 1",
            "Renumber signal pads as 1, 2, 3 without gaps",
        );
        return;
    }
    let expected = numbers.len() as u32;
    for n in 1..=expected {
        if !numbers.contains(&n) {
            push(
                findings,
                "lib_pad_number_missing",
                FindingSeverity::Error,
                "Pad numbers skip a value in the 1..N sequence",
                "Fill in the missing pad number or renumber contiguously from 1",
            );
            return;
        }
    }
}

fn check_pin1(def: &FootprintDefinition, findings: &mut Vec<FootprintFinding>) {
    if def.pads.iter().any(|p| p.number == "1") && pin1_mark_present(def) {
        return;
    }
    push(
        findings,
        "lib_pin1_missing",
        FindingSeverity::Error,
        "Pin 1 is not marked on silk or with a distinct pad",
        "Add a small silk circle near the top-left corner or chamfer pad 1",
    );
}

fn pin1_mark_present(def: &FootprintDefinition) -> bool {
    for pad in &def.pads {
        if pad.number == "1" && pad.chamfer.is_some() {
            return true;
        }
    }
    if pin1_marked_via_positive_pad_polarity(def) {
        return true;
    }
    let pad1 = def.pads.iter().find(|p| p.number.trim() == "1");
    for graphic in &def.graphics {
        let Graphic::Circle {
            center,
            radius,
            layer,
            ..
        } = graphic
        else {
            continue;
        };
        if layer != SILK_LAYER || *radius <= 0.05 || *radius >= 2.0 {
            continue;
        }
        if center.x <= 0.0 && center.y <= 0.0 {
            return true;
        }
        if let Some(pad1) = pad1 {
            let reach = pad1.size.x.max(pad1.size.y) + 1.5;
            let dx = center.x - pad1.position.x;
            let dy = center.y - pad1.position.y;
            let d1_sq = dx * dx + dy * dy;
            if d1_sq <= reach * reach {
                let nearer_pad1 = def.pads.iter().all(|pad| {
                    if pad.number.trim() == "1" {
                        return true;
                    }
                    let pdx = center.x - pad.position.x;
                    let pdy = center.y - pad.position.y;
                    pdx * pdx + pdy * pdy >= d1_sq - 1e-12
                });
                if nearer_pad1 {
                    return true;
                }
            }
        }
    }
    false
}

/// True when a two-pad polarised land pattern marks only the positive pad.
///
/// Pad 1 stays unchamfered; the other pad has a top-corner chamfer and a silk plus beside it.
fn pin1_marked_via_positive_pad_polarity(def: &FootprintDefinition) -> bool {
    let Some(pad1) = def.pads.iter().find(|p| p.number.trim() == "1") else {
        return false;
    };
    if pad1.chamfer.is_some() {
        return false;
    }
    let polar_pads: Vec<_> = def
        .pads
        .iter()
        .filter(|p| p.number.trim() != "1" && p.chamfer.is_some())
        .collect();
    if polar_pads.len() != 1 {
        return false;
    }
    let polar = polar_pads[0];
    let Some(ch) = &polar.chamfer else {
        return false;
    };
    if ch.corners.bottom_left || ch.corners.bottom_right {
        return false;
    }
    if !ch.corners.top_left && !ch.corners.top_right {
        return false;
    }
    silk_plus_cross_near_pad(def, polar)
}

/// True when a silk plus sits beside `pad` and no other pad is closer to it.
///
/// A body wider than the pads pushes the plus outward, so the reach grows by the
/// distance from the pad centre to the nearest edge of the fabrication outline.
fn silk_plus_cross_near_pad(def: &FootprintDefinition, pad: &crate::FootprintPad) -> bool {
    const AXIS_EPS: f64 = 0.02;
    let mut vertical_centers = Vec::new();
    let mut horizontal_centers = Vec::new();
    for graphic in &def.graphics {
        let Graphic::Line {
            start, end, layer, ..
        } = graphic
        else {
            continue;
        };
        if layer != SILK_LAYER {
            continue;
        }
        if (start.x - end.x).abs() <= AXIS_EPS {
            let cx = (start.x + end.x) / 2.0;
            let cy = (start.y + end.y) / 2.0;
            vertical_centers.push(Point::new(cx, cy));
        } else if (start.y - end.y).abs() <= AXIS_EPS {
            let cx = (start.x + end.x) / 2.0;
            let cy = (start.y + end.y) / 2.0;
            horizontal_centers.push(Point::new(cx, cy));
        }
    }
    let to_body_edge = fab_rectangle(def).map_or(0.0, |(min, max)| {
        (pad.position.x - min.x)
            .min(max.x - pad.position.x)
            .min(pad.position.y - min.y)
            .min(max.y - pad.position.y)
            .max(0.0)
    });
    let reach = pad.size.x.max(pad.size.y) + 2.0 + to_body_edge;
    for v in &vertical_centers {
        for h in &horizontal_centers {
            if (v.x - h.x).abs() > AXIS_EPS || (v.y - h.y).abs() > AXIS_EPS {
                continue;
            }
            let distance = v.distance(pad.position);
            let nearest_to_pad = def
                .pads
                .iter()
                .all(|other| v.distance(other.position) >= distance);
            if distance <= reach && nearest_to_pad {
                return true;
            }
        }
    }
    false
}

fn check_pin1_quadrant(def: &FootprintDefinition, findings: &mut Vec<FootprintFinding>) {
    let Some(pad1) = def.pads.iter().find(|p| p.number == "1") else {
        return;
    };
    if pad1.position.x <= 0.05 && pad1.position.y <= 0.05 {
        return;
    }
    push(
        findings,
        "lib_pin1_not_top_left",
        FindingSeverity::Warning,
        "Pad 1 is not in the top-left quadrant of the footprint origin",
        "Move pad 1 toward the top-left corner or rotate the footprint to match zero orientation",
    );
}

/// Warn when decimal pad numbers wind clockwise around the body centre.
///
/// # Rules
/// - Footprint coordinates are y down; clockwise seen from above means
///   `atan2(y, x)` about the pad centroid rises with pad number.
/// - Uses the first pad per decimal number, drops unplated pads and pads
///   near the centroid (typical exposed thermal pads).
/// - Fires only when every step in number order turns clockwise and the
///   steps add to one full turn within [`PIN_ORDER_FULL_TURN_EPS`]. Zigzag
///   headers, ball grids and short rows are skipped. A lead row plus tab is
///   skipped only when the tab pad number lies strictly between the lowest and highest pin number;
///   see `is_lead_row_plus_tab` (highest-number tabs are checked like any other layout).
///
/// # Dependencies
/// - crates/library/src/lib.rs `FootprintDefinition`, `FootprintPad`
///
/// # Do not
/// - Treat a non monotonic sequence as clockwise; partial turns stay silent.
fn check_pin_order(def: &FootprintDefinition, findings: &mut Vec<FootprintFinding>) {
    let mut numbered: Vec<(u32, Point)> = Vec::new();
    let mut seen = BTreeSet::new();
    for pad in &def.pads {
        if pad.pad_type == "unplated" {
            continue;
        }
        let Ok(value) = pad.number.parse::<u32>() else {
            continue;
        };
        if value == 0 || !seen.insert(value) {
            continue;
        }
        numbered.push((value, pad.position));
    }
    numbered.sort_by_key(|(n, _)| *n);
    if numbered.len() < 3 {
        return;
    }
    let count = numbered.len() as f64;
    let centroid = Point::new(
        numbered.iter().map(|(_, p)| p.x).sum::<f64>() / count,
        numbered.iter().map(|(_, p)| p.y).sum::<f64>() / count,
    );
    let max_r = numbered
        .iter()
        .map(|(_, p)| p.distance(centroid))
        .fold(0.0_f64, f64::max);
    if max_r <= 1e-6 {
        return;
    }
    let near = max_r * 0.2;
    numbered.retain(|(_, p)| p.distance(centroid) > near);
    if numbered.len() < 3 {
        return;
    }
    if is_lead_row_plus_tab(&numbered, max_r) {
        return;
    }
    let angles: Vec<f64> = numbered
        .iter()
        .map(|(_, p)| (p.y - centroid.y).atan2(p.x - centroid.x))
        .collect();
    let tau = std::f64::consts::TAU;
    let mut total = 0.0;
    for i in 0..angles.len() {
        let mut step = angles[(i + 1) % angles.len()] - angles[i];
        if step <= 0.0 {
            step += tau;
        }
        if step <= 1e-9 {
            return;
        }
        total += step;
    }
    if (total - tau).abs() > PIN_ORDER_FULL_TURN_EPS {
        return;
    }
    push(
        findings,
        "lib_pin_order_clockwise",
        FindingSeverity::Warning,
        "Pins run clockwise seen from above; the drawing may show the bottom of the package",
        "Renumber pads counterclockwise from pin 1 seen from the top, or mirror the footprint if the drawing is from below",
    );
}

/// Whether pads form one lead row or column with a numbered tab pad between pin 1 and the last pin.
///
/// # Rules
/// - Needs at least three pads after centroid filtering.
/// - Along x or y, pads fall in exactly two groups with one group of size one.
/// - The lone pad is numbered between the lowest and highest pin, as with tab pad 2 on a three-lead
///   package. A single pin on the far row at the highest number, as on SOT-23, is not a tab layout.
///
/// # Do not
/// - Treat dual-row packages as tab layouts; both rows must hold at least two pads.
fn is_lead_row_plus_tab(numbered: &[(u32, Point)], max_r: f64) -> bool {
    if numbered.len() < 3 {
        return false;
    }
    let min_n = numbered.first().map(|(n, _)| *n).unwrap_or(0);
    let max_n = numbered.last().map(|(n, _)| *n).unwrap_or(0);
    let eps = (max_r * 0.15).max(0.05);
    numbered_interior_tab_along(numbered, eps, min_n, max_n, |p| p.x)
        || numbered_interior_tab_along(numbered, eps, min_n, max_n, |p| p.y)
}

fn numbered_interior_tab_along(
    numbered: &[(u32, Point)],
    eps: f64,
    min_n: u32,
    max_n: u32,
    along: impl Fn(&Point) -> f64,
) -> bool {
    let singleton = singleton_cluster_numbers(numbered, eps, along);
    singleton.len() == 1 && singleton[0] > min_n && singleton[0] < max_n
}

fn singleton_cluster_numbers(
    numbered: &[(u32, Point)],
    eps: f64,
    along: impl Fn(&Point) -> f64,
) -> Vec<u32> {
    let mut clusters: Vec<(f64, Vec<u32>)> = Vec::new();
    for (n, p) in numbered {
        let v = along(p);
        let mut placed = false;
        for (centre, nums) in &mut clusters {
            if (v - *centre).abs() <= eps {
                nums.push(*n);
                placed = true;
                break;
            }
        }
        if !placed {
            clusters.push((v, vec![*n]));
        }
    }
    if clusters.len() != 2 {
        return Vec::new();
    }
    clusters.sort_by_key(|a| a.1.len());
    if clusters[0].1.len() == 1 && clusters[1].1.len() >= 2 {
        clusters[0].1.clone()
    } else {
        Vec::new()
    }
}

fn check_courtyard(def: &FootprintDefinition, findings: &mut Vec<FootprintFinding>) {
    let Some((start, end)) = courtyard_rectangle(def) else {
        push(
            findings,
            "lib_courtyard_missing",
            FindingSeverity::Error,
            "No courtyard rectangle is drawn on a courtyard layer",
            "Generate or draw a courtyard that encloses all pads and the body outline",
        );
        return;
    };
    let (need_min, need_max) = required_courtyard_bounds(def);
    if need_min.x > need_max.x {
        return;
    }
    let margin = 1e-3;
    if start.x > need_min.x + margin
        || start.y > need_min.y + margin
        || end.x + margin < need_max.x
        || end.y + margin < need_max.y
    {
        push(
            findings,
            "lib_courtyard_too_small",
            FindingSeverity::Error,
            "The courtyard does not surround all pads and artwork with enough margin",
            "Expand the courtyard rectangle or regenerate it with a larger margin",
        );
    }
}

fn check_courtyard_grid(def: &FootprintDefinition, findings: &mut Vec<FootprintFinding>) {
    let Some((start, end)) = courtyard_rectangle(def) else {
        return;
    };
    for coord in [start.x, start.y, end.x, end.y] {
        if !on_grid(coord, GRID_MM) {
            push(
                findings,
                "lib_courtyard_off_grid",
                FindingSeverity::Error,
                "Courtyard corners are not on the 0.01 mm grid",
                "Snap the courtyard rectangle to a 0.01 mm grid",
            );
            return;
        }
    }
}

/// Half width and half height of the courtyard rectangle in millimetres, when one is drawn.
///
/// # Rules
/// - Uses the courtyard rectangle (any courtyard layer) when present.
///
/// # Dependencies
/// - crates/library/src/footprint_check.rs `courtyard_rectangle`
///
/// # Do not
/// - Include silk or fab bounds; courtyard layer only.
pub fn courtyard_half_extents(def: &FootprintDefinition) -> Option<(f64, f64)> {
    let (min, max) = courtyard_rectangle(def)?;
    Some((min.x.abs().max(max.x.abs()), min.y.abs().max(max.y.abs())))
}

fn courtyard_rectangle(def: &FootprintDefinition) -> Option<(Point, Point)> {
    for graphic in &def.graphics {
        #[allow(clippy::collapsible_if)]
        if let Graphic::Rectangle {
            start, end, layer, ..
        } = graphic
        {
            if is_courtyard_layer(layer) {
                let min = Point::new(start.x.min(end.x), start.y.min(end.y));
                let max = Point::new(start.x.max(end.x), start.y.max(end.y));
                return Some((min, max));
            }
        }
    }
    None
}

/// Minimum axis-aligned bounds a courtyard must enclose, with `MIN_COURTYARD_EXCESS_MM` margin.
///
/// # Rules
/// - Pads and non-courtyard graphics set the inner extent; empty pads yield inverted bounds.
///
/// # Dependencies
/// - crates/library/src/footprint_pad_outline.rs `pad_outline_closed`
///
/// # Do not
/// - Mutate the definition; generators resize courtyards in `footprint_generate/courtyard.rs`.
pub(crate) fn required_courtyard_bounds(def: &FootprintDefinition) -> (Point, Point) {
    let mut min = Point::new(f64::MAX, f64::MAX);
    let mut max = Point::new(f64::MIN, f64::MIN);
    let mut grow_point = |at: Point| {
        min.x = min.x.min(at.x);
        min.y = min.y.min(at.y);
        max.x = max.x.max(at.x);
        max.y = max.y.max(at.y);
    };
    for pad in &def.pads {
        for p in pad_outline_closed(pad) {
            grow_point(p);
        }
    }
    for graphic in &def.graphics {
        if matches!(
            graphic,
            Graphic::Rectangle { layer, .. } if is_courtyard_layer(layer)
        ) {
            continue;
        }
        for p in graphic_path_sample(graphic) {
            grow_point(p);
        }
    }
    let excess = MIN_COURTYARD_EXCESS_MM;
    (
        Point::new(min.x - excess, min.y - excess),
        Point::new(max.x + excess, max.y + excess),
    )
}

fn check_silk_over_pad(def: &FootprintDefinition, findings: &mut Vec<FootprintFinding>) {
    let silk_segments: Vec<(Point, Point)> = def.graphics.iter().flat_map(silk_segments).collect();
    if silk_segments.is_empty() {
        return;
    }
    for pad in &def.pads {
        let outline = pad_outline_closed(pad);
        let ring = open_ring(&outline);
        if ring.len() < 3 {
            continue;
        }
        for (a, b) in &silk_segments {
            if segment_near_polygon(*a, *b, &ring, SILK_PAD_CLEARANCE_MM) {
                push(
                    findings,
                    "lib_silk_over_pad",
                    FindingSeverity::Error,
                    "Silkscreen artwork passes within 0.2 mm of a pad opening",
                    "Move silk lines away from pads or shrink the body outline",
                );
                return;
            }
        }
    }
}

fn silk_segments(graphic: &Graphic) -> Vec<(Point, Point)> {
    match graphic {
        Graphic::Line {
            start, end, layer, ..
        } if layer == SILK_LAYER => vec![(*start, *end)],
        Graphic::Rectangle {
            start, end, layer, ..
        } if layer == SILK_LAYER => {
            let min = Point::new(start.x.min(end.x), start.y.min(end.y));
            let max = Point::new(start.x.max(end.x), start.y.max(end.y));
            vec![
                (Point::new(min.x, min.y), Point::new(max.x, min.y)),
                (Point::new(max.x, min.y), Point::new(max.x, max.y)),
                (Point::new(max.x, max.y), Point::new(min.x, max.y)),
                (Point::new(min.x, max.y), Point::new(min.x, min.y)),
            ]
        }
        Graphic::Polyline { points, layer, .. } if layer == SILK_LAYER && points.len() >= 2 => {
            points.windows(2).map(|w| (w[0], w[1])).collect()
        }
        Graphic::Arc {
            start,
            mid,
            end,
            layer,
            ..
        } if layer == SILK_LAYER => match pcbcraft_geom::arc_through(*start, *mid, *end) {
            Some(arc) => (0..=8)
                .map(|i| arc.point_at(i as f64 / 8.0))
                .collect::<Vec<_>>()
                .windows(2)
                .map(|w| (w[0], w[1]))
                .collect(),
            None => vec![],
        },
        _ => vec![],
    }
}

fn segment_near_polygon(a: Point, b: Point, ring: &[Point], clearance: f64) -> bool {
    for p in ring {
        if point_to_segment_distance(*p, a, b) < clearance {
            return true;
        }
    }
    for (c, d) in polygon_edges(ring) {
        if segment_segment_distance(a, b, c, d) < clearance {
            return true;
        }
        if segments_cross(a, b, c, d) {
            return true;
        }
    }
    let mid = Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
    point_in_polygon(mid, ring)
}

fn point_to_segment_distance(p: Point, a: Point, b: Point) -> f64 {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let len_sq = dx * dx + dy * dy;
    if len_sq < 1e-18 {
        return p.distance(a);
    }
    let t = ((p.x - a.x) * dx + (p.y - a.y) * dy) / len_sq;
    let t = t.clamp(0.0, 1.0);
    let proj = Point::new(a.x + t * dx, a.y + t * dy);
    p.distance(proj)
}

fn segment_segment_distance(a: Point, b: Point, c: Point, d: Point) -> f64 {
    [
        point_to_segment_distance(a, c, d),
        point_to_segment_distance(b, c, d),
        point_to_segment_distance(c, a, b),
        point_to_segment_distance(d, a, b),
    ]
    .into_iter()
    .fold(f64::MAX, f64::min)
}

fn check_silk_under_body(def: &FootprintDefinition, findings: &mut Vec<FootprintFinding>) {
    if def.pads.is_empty() || def.pads.iter().any(|p| p.pad_type != "smd") {
        return;
    }
    let Some((body_min, body_max)) = fab_rectangle(def) else {
        return;
    };
    let inset = 0.05;
    let inner_min = Point::new(body_min.x + inset, body_min.y + inset);
    let inner_max = Point::new(body_max.x - inset, body_max.y - inset);
    if inner_min.x >= inner_max.x || inner_min.y >= inner_max.y {
        return;
    }
    for (a, b) in def.graphics.iter().flat_map(silk_segments) {
        if point_in_rect(a, inner_min, inner_max) && point_in_rect(b, inner_min, inner_max) {
            push(
                findings,
                "lib_silk_under_body",
                FindingSeverity::Error,
                "Silkscreen runs under the package body on a surface-mount footprint",
                "Keep silk outside the fabrication body outline or move it to a keep-out layer",
            );
            return;
        }
    }
}

fn check_silk_stroke(def: &FootprintDefinition, findings: &mut Vec<FootprintFinding>) {
    for graphic in &def.graphics {
        let width = match graphic {
            Graphic::Line { width, layer, .. }
            | Graphic::Rectangle { width, layer, .. }
            | Graphic::Circle { width, layer, .. }
            | Graphic::Arc { width, layer, .. }
            | Graphic::Polyline { width, layer, .. } => {
                if layer == SILK_LAYER {
                    Some(*width)
                } else {
                    None
                }
            }
            _ => None,
        };
        if width.is_some_and(|w| w > 0.0 && w < 0.10) {
            push(
                findings,
                "lib_silk_too_thin",
                FindingSeverity::Error,
                "Silkscreen stroke is thinner than 0.10 mm",
                "Use at least 0.10 mm silk width for readable fabrication output",
            );
            return;
        }
    }
}

fn check_origin_centre(def: &FootprintDefinition, findings: &mut Vec<FootprintFinding>) {
    if def.pads.is_empty() || def.pads.iter().any(|p| p.pad_type != "smd") {
        return;
    }
    let (min, max) = pad_bounds(def);
    if min.x > max.x {
        return;
    }
    let centre = Point::new((min.x + max.x) / 2.0, (min.y + max.y) / 2.0);
    if centre.x.abs() <= 0.05 && centre.y.abs() <= 0.05 {
        return;
    }
    push(
        findings,
        "lib_origin_not_centre",
        FindingSeverity::Error,
        "The footprint origin is not at the body centre used for pick and place",
        "Move pads and artwork so the package centre sits on the origin",
    );
}

fn check_drill_in_pad(def: &FootprintDefinition, findings: &mut Vec<FootprintFinding>) {
    for pad in &def.pads {
        let Some(drill) = &pad.drill else {
            continue;
        };
        let hole = Point::new(
            pad.position.x + drill.offset.x,
            pad.position.y + drill.offset.y,
        );
        let outline = pad_outline_closed(pad);
        if outline.len() >= 3 && point_in_polygon(hole, &outline) {
            continue;
        }
        push(
            findings,
            "lib_drill_outside_pad",
            FindingSeverity::Error,
            "A drill centre lies outside its pad copper",
            "Centre the drill within the pad outline or enlarge the pad",
        );
        return;
    }
}

fn check_npth_copper(def: &FootprintDefinition, findings: &mut Vec<FootprintFinding>) {
    for pad in &def.pads {
        if pad.pad_type == "np_thru_hole" && pad.layers.iter().any(|l| l.contains("Cu")) {
            push(
                findings,
                "lib_npth_has_copper",
                FindingSeverity::Error,
                "A non-plated hole still lists copper layers",
                "Remove copper layers from np_thru_hole pads",
            );
            return;
        }
    }
}

fn check_smd_layers(def: &FootprintDefinition, findings: &mut Vec<FootprintFinding>) {
    for pad in &def.pads {
        if pad.pad_type != "smd" {
            continue;
        }
        let has_mask = pad.layers.iter().any(|l| l.contains("Mask"));
        let has_paste = pad.layers.iter().any(|l| l.contains("Paste"));
        if has_mask && has_paste {
            continue;
        }
        // A lone round or custom-shaped pad with a mask opening and no paste
        // is a test point: it takes a probe, not solder.
        if has_mask && def.pads.len() == 1 && matches!(pad.shape.as_str(), "circle" | "custom") {
            continue;
        }
        push(
            findings,
            "lib_smd_pad_missing_mask_or_paste",
            FindingSeverity::Error,
            "A surface-mount pad is missing solder mask or paste layers",
            "Add F.Mask and F.Paste (or B-side equivalents) to every SMD pad",
        );
        return;
    }
}

fn check_refdes_text(def: &FootprintDefinition, findings: &mut Vec<FootprintFinding>) {
    for graphic in &def.graphics {
        if let Graphic::Text {
            size, layer, text, ..
        } = graphic
        {
            if !matches!(layer.as_str(), REFDES_LAYER | SILK_LAYER) {
                continue;
            }
            if text.contains("REF") || text.contains('*') {
                let height = size.y.max(size.x);
                if height > 0.0 && height < 1.0 {
                    push(
                        findings,
                        "lib_refdes_text_small",
                        FindingSeverity::Error,
                        "Reference designator text is shorter than 1.0 mm",
                        "Increase reference text height to at least 1.0 mm for assembly legibility",
                    );
                    return;
                }
            }
        }
    }
}

fn check_model(def: &FootprintDefinition, findings: &mut Vec<FootprintFinding>) {
    let smd = !def.pads.is_empty() && def.pads.iter().all(|p| p.pad_type == "smd");
    // An explicit box body is the body the 3D view and the exports use, so
    // it stands in for an attached model.
    if smd && def.model.is_none() && def.box_body.is_none() {
        push(
            findings,
            "lib_model_missing",
            FindingSeverity::Warning,
            "No 3D model is attached to this surface-mount footprint",
            "Attach a STEP or WRL model aligned to the footprint origin and pin 1",
        );
    }
    let Some(model) = &def.model else {
        return;
    };
    if model_offset_looks_like_inches(model) {
        push(
            findings,
            "lib_model_origin_mismatch",
            FindingSeverity::Error,
            "The 3D model offset looks like inch values stored as millimetres",
            "Use the offset form in millimetres or the legacy at form in inches, not both mixed up",
        );
    }
    if model_scale_looks_like_inches(model) {
        push(
            findings,
            "lib_model_units_mismatch",
            FindingSeverity::Error,
            "The 3D model scale factor looks like an inch-to-millimetre conversion",
            "Use a scale of 1.0 for models in millimetres; do not bake a unit conversion into the scale",
        );
    }
}

fn check_ipc_name_hint(def: &FootprintDefinition, findings: &mut Vec<FootprintFinding>) {
    if ipc_land_pattern_name(&def.name) {
        return;
    }
    push(
        findings,
        "lib_name_not_ipc",
        FindingSeverity::Warning,
        "The footprint name does not follow the IPC land-pattern pattern with an M, N or L density suffix",
        "Rename to the family pattern with a Most, Nominal or Least suffix, for example a chip name ending in N",
    );
}

fn check_fab_outline(def: &FootprintDefinition, findings: &mut Vec<FootprintFinding>) {
    let has_fab = def.graphics.iter().any(|g| match g {
        Graphic::Rectangle { layer, .. } | Graphic::Polyline { layer, .. } => layer == FAB_LAYER,
        _ => false,
    });
    if !has_fab {
        push(
            findings,
            "lib_fab_outline_missing",
            FindingSeverity::Error,
            "No fabrication outline is drawn on F.Fab",
            "Add a rectangle on F.Fab that matches the package body",
        );
    }
}

fn graphic_path_sample(graphic: &Graphic) -> Vec<Point> {
    match graphic {
        Graphic::Line { start, end, .. } => vec![*start, *end],
        Graphic::Rectangle { start, end, .. } => vec![*start, *end],
        Graphic::Circle { center, .. } => vec![*center],
        Graphic::Arc {
            start, mid, end, ..
        } => vec![*start, *mid, *end],
        Graphic::Polyline { points, .. } => points.clone(),
        Graphic::Text { position, .. } => vec![*position],
    }
}

#[allow(clippy::collapsible_if)]
fn open_ring(closed: &[Point]) -> Vec<Point> {
    if closed.len() < 2 {
        return closed.to_vec();
    }
    let mut ring = closed.to_vec();
    if ring.len() > 1 {
        if let (Some(first), Some(last)) = (ring.first(), ring.last()) {
            if first.distance(*last) < 1e-9 {
                ring.pop();
            }
        }
    }
    ring
}

fn on_grid(value: f64, step: f64) -> bool {
    if !value.is_finite() || !step.is_finite() || step <= 0.0 {
        return false;
    }
    let scaled = value / step;
    (scaled - scaled.round()).abs() <= 1e-3
}

fn fab_rectangle(def: &FootprintDefinition) -> Option<(Point, Point)> {
    for graphic in &def.graphics {
        if let Graphic::Rectangle {
            start, end, layer, ..
        } = graphic
            && layer == FAB_LAYER
        {
            let min = Point::new(start.x.min(end.x), start.y.min(end.y));
            let max = Point::new(start.x.max(end.x), start.y.max(end.y));
            return Some((min, max));
        }
    }
    None
}

fn point_in_rect(p: Point, min: Point, max: Point) -> bool {
    p.x >= min.x && p.x <= max.x && p.y >= min.y && p.y <= max.y
}

fn pad_bounds(def: &FootprintDefinition) -> (Point, Point) {
    let mut min = Point::new(f64::MAX, f64::MAX);
    let mut max = Point::new(f64::MIN, f64::MIN);
    for pad in &def.pads {
        for p in pad_outline_closed(pad) {
            min.x = min.x.min(p.x);
            min.y = min.y.min(p.y);
            max.x = max.x.max(p.x);
            max.y = max.y.max(p.y);
        }
    }
    (min, max)
}

fn model_offset_looks_like_inches(model: &Model3D) -> bool {
    if !model.raw_source.contains("(offset") {
        return false;
    }
    model.offset.iter().any(|component| {
        if component.abs() < MM_PER_INCH - 0.01 {
            return false;
        }
        let inches = component / MM_PER_INCH;
        (inches - inches.round()).abs() < 0.02 && inches.abs() >= 1.0
    })
}

fn model_scale_looks_like_inches(model: &Model3D) -> bool {
    if !model.raw_source.contains("(scale") {
        return false;
    }
    let factor = model.scale[0];
    if factor <= 0.0 {
        return false;
    }
    let mm_per_inch = 25.4;
    (factor - 1.0 / mm_per_inch).abs() < 0.001
}

fn ipc_land_pattern_name(name: &str) -> bool {
    let trimmed = name.trim();
    if trimmed.len() < 2 {
        return false;
    }
    let Some(last) = trimmed.chars().last() else {
        return false;
    };
    matches!(last, 'M' | 'N' | 'L')
        && trimmed
            .chars()
            .take(trimmed.len().saturating_sub(1))
            .any(|c| c.is_ascii_alphanumeric())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Drill, FootprintPad};

    fn minimal_smd_pad() -> FootprintPad {
        FootprintPad {
            number: "1".into(),
            pad_type: "smd".into(),
            shape: "rect".into(),
            position: Point::new(-1.0, 0.0),
            rotation: 0.0,
            size: Point::new(1.0, 1.0),
            layers: vec!["F.Cu".into(), "F.Mask".into(), "F.Paste".into()],
            drill: None,
            roundrect_ratio: None,
            chamfer: None,
            polygon: vec![],
            raw_source: String::new(),
        }
    }

    fn bare(pads: Vec<FootprintPad>, graphics: Vec<Graphic>) -> FootprintDefinition {
        FootprintDefinition {
            name: "RESC2012X70N".into(),
            description: String::new(),
            keywords: String::new(),
            pads,
            graphics,
            model: None,
            rules: None,
            box_body: None,
            source: None,
            raw_source: String::new(),
            unsupported: vec![],
            retained: vec![],
        }
    }

    fn courtyard_on(layer: &str) -> Graphic {
        Graphic::Rectangle {
            start: Point::new(-1.75, -0.75),
            end: Point::new(0.75, 0.75),
            width: 0.05,
            fill: String::new(),
            layer: layer.into(),
        }
    }

    #[test]
    fn courtyard_on_any_courtyard_layer_is_seen() {
        for layer in ["pcbcraft.courtyard", "F.CrtYd", "B.CrtYd"] {
            let def = bare(vec![minimal_smd_pad()], vec![courtyard_on(layer)]);
            let codes: Vec<_> = check_footprint(&def).into_iter().map(|f| f.code).collect();
            assert!(
                !codes.iter().any(|c| c == "lib_courtyard_missing"),
                "{layer}: {codes:?}"
            );
        }
        let def = bare(vec![minimal_smd_pad()], vec![courtyard_on("F.Fab")]);
        assert!(
            check_footprint(&def)
                .iter()
                .any(|f| f.code == "lib_courtyard_missing")
        );
    }

    #[test]
    fn courtyard_layer_predicate_matches_the_sides() {
        assert_eq!(courtyard_layer_is_back("pcbcraft.courtyard"), Some(false));
        assert_eq!(courtyard_layer_is_back("F.CrtYd"), Some(false));
        assert_eq!(courtyard_layer_is_back("B.CrtYd"), Some(true));
        assert_eq!(courtyard_layer_is_back("F.Fab"), None);
    }

    #[test]
    fn a_box_body_satisfies_the_model_check() {
        let mut def = bare(vec![minimal_smd_pad()], vec![]);
        assert!(
            check_footprint(&def)
                .iter()
                .any(|f| f.code == "lib_model_missing")
        );
        def.box_body = Some(crate::FootprintBoxBody {
            width: 1.0,
            depth: 0.5,
            height: 0.5,
        });
        assert!(
            !check_footprint(&def)
                .iter()
                .any(|f| f.code == "lib_model_missing")
        );
    }

    #[test]
    fn a_lone_round_test_point_needs_no_paste_but_still_needs_mask() {
        let mut pad = minimal_smd_pad();
        pad.shape = "circle".into();
        pad.layers = vec!["F.Cu".into(), "F.Mask".into()];
        let def = bare(vec![pad.clone()], vec![]);
        let missing = |d: &FootprintDefinition| {
            check_footprint(d)
                .iter()
                .any(|f| f.code == "lib_smd_pad_missing_mask_or_paste")
        };
        assert!(!missing(&def), "test point without paste is fine");
        pad.layers = vec!["F.Cu".into()];
        assert!(missing(&bare(vec![pad.clone()], vec![])), "no mask is not");
        let mut two = minimal_smd_pad();
        two.number = "2".into();
        two.shape = "circle".into();
        two.layers = vec!["F.Cu".into(), "F.Mask".into()];
        let mut one = two.clone();
        one.number = "1".into();
        assert!(
            missing(&bare(vec![one, two], vec![])),
            "two pads are not test points"
        );
    }

    #[test]
    fn ipc_name_hint_flags_generic_names() {
        let def = FootprintDefinition {
            name: "MyFootprint".into(),
            description: String::new(),
            keywords: String::new(),
            pads: vec![],
            graphics: vec![],
            model: None,
            rules: None,
            box_body: None,
            source: None,
            raw_source: String::new(),
            unsupported: vec![],
            retained: vec![],
        };
        let codes: Vec<_> = check_footprint(&def).into_iter().map(|f| f.code).collect();
        assert!(codes.iter().any(|c| c == "lib_name_not_ipc"));
    }

    #[test]
    fn model_offset_inches_in_mm_form_is_flagged() {
        let def = FootprintDefinition {
            name: "RESC2012X70N".into(),
            description: String::new(),
            keywords: String::new(),
            pads: vec![minimal_smd_pad()],
            graphics: vec![],
            model: Some(Model3D {
                path: "pkg.step".into(),
                offset: [25.4, 0.0, 0.0],
                scale: [1.0, 1.0, 1.0],
                rotate: [0.0, 0.0, 0.0],
                cad_part: None,
                raw_source: "(offset (xyz 25.4 0 0))".into(),
                body_id: None,
                embedded: String::new(),
            }),
            rules: None,
            box_body: None,
            source: None,
            raw_source: String::new(),
            unsupported: vec![],
            retained: vec![],
        };
        assert!(
            check_footprint(&def)
                .iter()
                .any(|f| f.code == "lib_model_origin_mismatch")
        );
    }

    #[test]
    fn a_lone_pad_two_chamfer_without_a_silk_plus_still_needs_pin_one_marked() {
        let mut pad1 = minimal_smd_pad();
        pad1.position = Point::new(-1.27, 0.0);
        let mut pad2 = pad1.clone();
        pad2.number = "2".into();
        pad2.position = Point::new(1.27, 0.0);
        pad2.shape = "chamfered".into();
        pad2.chamfer = Some(crate::PadChamfer {
            ratio: 0.3,
            corners: crate::ChamferCorners {
                top_left: false,
                top_right: true,
                bottom_left: false,
                bottom_right: false,
            },
        });
        let def = bare(vec![pad1, pad2], vec![]);
        assert!(
            check_footprint(&def)
                .iter()
                .any(|f| f.code == "lib_pin1_missing"),
            "chamfer on pad 2 alone is not a pin 1 mark"
        );
    }

    #[test]
    fn a_silk_plus_on_the_positive_pad_counts_as_pin_one_marked() -> Result<(), String> {
        use crate::polarized_capacitor_generator::generate_electrolytic;

        let part = generate_electrolytic(10e-6, "16 V", "P2.5", "positive_pad_2")?;
        assert!(
            !check_footprint(&part.footprint)
                .iter()
                .any(|f| f.code == "lib_pin1_missing"),
            "positive pad 2 pinout should satisfy pin 1 without marking the negative pad"
        );
        Ok(())
    }

    #[test]
    fn a_silk_plus_at_the_negative_end_of_a_wide_can_does_not_mark_pin_one() -> Result<(), String> {
        use crate::polarized_capacitor_generator::generate_electrolytic;

        let mut part = generate_electrolytic(1000e-6, "16 V", "P2.5", "positive_pad_2")?;
        for graphic in &mut part.footprint.graphics {
            if let Graphic::Line {
                start, end, layer, ..
            } = graphic
                && layer == SILK_LAYER
            {
                start.x = -start.x;
                end.x = -end.x;
            }
        }
        assert!(
            check_footprint(&part.footprint)
                .iter()
                .any(|f| f.code == "lib_pin1_missing"),
            "a plus beside pad 1 does not confirm the chamfer on pad 2"
        );
        Ok(())
    }

    #[test]
    fn a_pin1_silk_dot_beside_pad_two_does_not_count_as_pin_one_marked() {
        let mut pad1 = minimal_smd_pad();
        pad1.position = Point::new(0.0, 0.0);
        let mut pad2 = pad1.clone();
        pad2.number = "2".into();
        pad2.position = Point::new(2.54, 0.0);
        let mark = Graphic::Circle {
            center: Point::new(1.8, 0.8),
            radius: 0.25,
            width: 0.12,
            fill: String::new(),
            layer: SILK_LAYER.into(),
        };
        let def = bare(vec![pad1, pad2], vec![mark]);
        assert!(
            check_footprint(&def)
                .iter()
                .any(|f| f.code == "lib_pin1_missing"),
            "a mark nearer pad 2 than pad 1 should not satisfy pin 1"
        );
    }

    #[test]
    fn drill_outside_pad_is_reported() {
        let mut pad = minimal_smd_pad();
        pad.drill = Some(Drill {
            size: Point::new(0.8, 0.8),
            offset: Point::new(5.0, 0.0),
        });
        let def = FootprintDefinition {
            name: "RESC2012X70N".into(),
            description: String::new(),
            keywords: String::new(),
            pads: vec![pad],
            graphics: vec![],
            model: None,
            rules: None,
            box_body: None,
            source: None,
            raw_source: String::new(),
            unsupported: vec![],
            retained: vec![],
        };
        assert!(
            check_footprint(&def)
                .iter()
                .any(|f| f.code == "lib_drill_outside_pad")
        );
    }

    #[test]
    fn pin_order_full_turn_epsilon_is_float_slack_not_partial_turns() {
        const _: () = assert!(
            PIN_ORDER_FULL_TURN_EPS < 1e-3,
            "slack must not admit partial turns; only atan2 rounding"
        );
    }

    fn pad_at(number: &str, x: f64, y: f64) -> FootprintPad {
        let mut pad = minimal_smd_pad();
        pad.number = number.into();
        pad.position = Point::new(x, y);
        pad
    }

    #[test]
    fn a_counterclockwise_quad_on_a_circle_emits_no_pin_order_warning() {
        let r = 5.0;
        let def = bare(
            vec![
                pad_at("1", r, 0.0),
                pad_at("2", 0.0, -r),
                pad_at("3", -r, 0.0),
                pad_at("4", 0.0, r),
            ],
            vec![],
        );
        assert!(
            !check_footprint(&def)
                .iter()
                .any(|f| f.code == "lib_pin_order_clockwise")
        );
    }

    #[test]
    fn a_clockwise_quad_on_a_circle_still_warns() {
        let r = 5.0;
        let def = bare(
            vec![
                pad_at("1", r, 0.0),
                pad_at("2", 0.0, r),
                pad_at("3", -r, 0.0),
                pad_at("4", 0.0, -r),
            ],
            vec![],
        );
        assert!(
            check_footprint(&def)
                .iter()
                .any(|f| f.code == "lib_pin_order_clockwise")
        );
    }

    #[test]
    fn lead_row_plus_tab_is_detected_on_either_axis() {
        let left_tab = [
            (1_u32, Point::new(-5.0, -2.0)),
            (2, Point::new(1.0, 0.0)),
            (3, Point::new(-5.0, 2.0)),
        ];
        assert!(is_lead_row_plus_tab(&left_tab, 6.0));
        let top_tab = [
            (1_u32, Point::new(-2.0, -3.0)),
            (2, Point::new(0.0, 1.0)),
            (3, Point::new(2.0, -3.0)),
        ];
        assert!(is_lead_row_plus_tab(&top_tab, 5.0));
        let sot_three = [
            (1_u32, Point::new(-0.95, -1.0)),
            (2, Point::new(0.95, -1.0)),
            (3, Point::new(0.0, 1.0)),
        ];
        assert!(!is_lead_row_plus_tab(&sot_three, 2.0));
        let dual_row = [
            (1_u32, Point::new(-2.0, -1.0)),
            (2, Point::new(2.0, -1.0)),
            (3, Point::new(-2.0, 1.0)),
            (4, Point::new(2.0, 1.0)),
        ];
        assert!(!is_lead_row_plus_tab(&dual_row, 3.0));
    }
}
