//! Reports same-net copper that is closer than the recorded spacing floor but not touching.
//!
//! Context: issue 1343. Fabricators need a minimum gap between disjoint copper
//! pieces of one net so etch does not bridge them. The limit is
//! `board.rules.min_space` when it is set.
//!
//! # Rules
//! - Only same-layer pairs with the same non-zero net are measured.
//! - Touching or overlapping copper (`gap` at or below zero) is left quiet.
//! - Net ties (`bridge`) are skipped like in clearance checks.
//! - Arc track samples with the same id on one layer are not compared.
//! - A pair is skipped when other same-net copper on that layer fills the space
//!   between the two pieces wherever that space is narrower than the limit.
//! - Copper that joins two pieces may leave a notch beside it no longer than the
//!   limit. A longer open stretch is a slot and is reported.
//! - One finding per pair that violates the limit.
//!
//! # Dependencies
//! - crates/rules/src/lib.rs (`Finding`, `Copper`, `copper`, `gap`, `Grid`, `drc`)
//! - crates/doc/src/fab.rs (`FabRules::min_space`)
//!
//! # Do not
//! - Reuse `min_space` findings for different nets; that check stays separate.
use super::{
    Copper, Finding, FindingMarkers, Grid, copper, copper_segment, gap, point_to_copper,
    region_point_distance,
};
use pcbcraft_doc::Project;
use pcbcraft_geom::{Point, point_segment};

/// Distances closer than this count as equal, in millimetres, as in the other copper checks.
const TOLERANCE: f64 = 1e-6;
/// Boundary samples per length of the spacing limit, so a slot longer than the limit spans several.
const SAMPLES_PER_LIMIT: f64 = 4.0;
/// Shortest boundary step in millimetres; it bounds the work when the limit is tiny.
const SHORTEST_STEP: f64 = 0.01;
/// Points tested for copper across the space at each boundary sample.
const CROSSING_STEPS: usize = 8;
/// Chords per half circle when a round end is walked; the error is about 0.1% of the radius.
const HALF_CIRCLE_CHORDS: usize = 32;

/// Same-net gap findings when disjoint copper sits below `min_space`.
///
/// # Rules
/// - Severity is set by `project.rule_severity("same_net_gap", "warning")`.
/// - Returns empty when fabrication rules or `min_space` are unset.
///
/// # Dependencies
/// - crates/rules/src/lib.rs (`drc` calls this once)
///
/// # Do not
/// - Run when `same_net_gap` is disabled on the project.
pub(crate) fn same_net_gap_findings(project: &Project) -> Vec<Finding> {
    if project.rule_disabled("same_net_gap") {
        return vec![];
    }
    let Some(rules) = project.board.rules.as_ref() else {
        return vec![];
    };
    let Some(min) = rules.min_space else {
        return vec![];
    };
    let items = copper(project);
    let grid = Grid::new(&items, min.max(0.0));
    let mut result = vec![];
    for (i, a) in items.iter().enumerate() {
        let candidates = grid.near.get(i).map(Vec::as_slice).unwrap_or_default();
        for &j in candidates.iter().filter(|other| **other > i) {
            let Some(b) = items.get(j) else {
                continue;
            };
            if a.net != b.net || a.net == 0 || a.layer != b.layer {
                continue;
            }
            if a.bridge.is_some() && a.bridge == b.bridge {
                continue;
            }
            if track_arc_samples(a, b) {
                continue;
            }
            let separation = gap(a, b);
            if separation <= TOLERANCE || separation + TOLERANCE >= min {
                continue;
            }
            // Copper between the two lies within the limit of `a`, so the grid
            // already lists it as a neighbour of `a`.
            let fillers: Vec<&Copper> = candidates
                .iter()
                .filter(|k| **k != j)
                .filter_map(|k| items.get(*k))
                .filter(|piece| piece.net == a.net && piece.layer == a.layer)
                .collect();
            if space_is_filled(a, b, min, &fillers) {
                continue;
            }
            result.push(Finding {
                code: "same_net_gap",
                severity: project.rule_severity("same_net_gap", "warning"),
                message: format!(
                    "{} has disjoint copper {:.3} mm apart; fabrication needs at least {:.3} mm between same-net pieces",
                    project.net_name(a.net),
                    separation,
                    min
                ),
                objects: vec![a.id, b.id],
                hint: Some(
                    "Merge the copper, move it apart, or lower the spacing floor only if the maker allows it."
                        .into(),
                ),
                markers: FindingMarkers::default(),
            });
        }
    }
    result
}

/// Two chord samples from one arc track on the same layer (same id, not pads).
fn track_arc_samples(a: &Copper, b: &Copper) -> bool {
    a.id == b.id && a.layer == b.layer && !a.pad && !b.pad
}

/// True when `fillers` close the space between `a` and `b` wherever it is below `min`.
///
/// # Rules
/// - Walks the edge of whichever piece has the shorter one, so tracks, pads,
///   vias and zones are all measured the same way.
/// - An open stretch longer than `min` is a slot, whatever joins the pieces elsewhere.
/// - A shorter open stretch is the notch any joint leaves beside it: at a square
///   corner between two tracks it is never longer than `min`.
/// - A pair that nothing joins is never filled, however short the facing length.
fn space_is_filled(a: &Copper, b: &Copper, min: f64, fillers: &[&Copper]) -> bool {
    if fillers.is_empty() {
        return false;
    }
    let (a_edges, b_edges) = (boundary(a), boundary(b));
    let (a_length, b_length) = (total_length(&a_edges), total_length(&b_edges));
    let (walked, other, edges, perimeter) = if a_length <= b_length {
        (a, b, a_edges, a_length)
    } else {
        (b, a, b_edges, b_length)
    };
    let step = (min / SAMPLES_PER_LIMIT).max(SHORTEST_STEP);
    // Going a little past one full turn keeps a slot across the start whole.
    let stop = perimeter + 2.0 * min;
    let mut at = 0.0;
    let mut edge_start = 0.0;
    let mut open_from: Option<f64> = None;
    let mut joined = false;
    for edge in edges.iter().chain(edges.iter()) {
        let length = edge[0].distance(edge[1]);
        while at < edge_start + length {
            if at > stop {
                return joined;
            }
            let p = lerp(edge[0], edge[1], (at - edge_start) / length);
            let nearest = closest_on_copper(other, p);
            let to_surface = point_to_copper(other, p);
            let local_gap = to_surface;
            if local_gap + TOLERANCE >= min {
                open_from = None;
                // A long jump is safe only when the facing gap stays well above the
                // limit. Near the limit, a capsule cap can tighten faster than the
                // jump advances, so the walk never sees filler copper that joins the net.
                let jump = if local_gap < 2.0 * min {
                    step
                } else {
                    step.max(local_gap - min)
                };
                at += jump;
                continue;
            }
            if crossing_is_copper(p, nearest, to_surface, walked, other, fillers) {
                joined = true;
                open_from = None;
            } else {
                let from = *open_from.get_or_insert(at);
                if at - from > min + TOLERANCE {
                    return false;
                }
            }
            at += step;
        }
        edge_start += length;
    }
    joined
}

/// True when copper covers the straight segment from `p` to the facing surface on `other`.
///
/// # Rules
/// - Several pieces may cover it together, the two measured ones included.
fn crossing_is_copper(
    p: Point,
    nearest: Point,
    to_surface: f64,
    walked: &Copper,
    other: &Copper,
    fillers: &[&Copper],
) -> bool {
    if to_surface <= TOLERANCE {
        return true;
    }
    let distance = p.distance(nearest);
    if distance <= TOLERANCE {
        return true;
    }
    let along = (to_surface / distance).clamp(0.0, 1.0);
    let end = lerp(p, nearest, along);
    (0..=CROSSING_STEPS).all(|i| {
        let q = lerp(p, end, i as f64 / CROSSING_STEPS as f64);
        on_copper(walked, q) || on_copper(other, q) || fillers.iter().any(|f| on_copper(f, q))
    })
}

fn on_copper(piece: &Copper, p: Point) -> bool {
    let distance = match &piece.outline {
        Some(outline) => region_point_distance(outline, &piece.cutouts, p),
        None => {
            let (start, end) = copper_segment(piece);
            point_segment(p, start, end)
        }
    };
    distance <= reach(piece) + TOLERANCE
}

/// How far the copper extends past its outline, or past its centre line when it has none.
fn reach(c: &Copper) -> f64 {
    if c.outline.is_some() {
        c.outline_error
    } else {
        c.radius
    }
}

/// The closed outer edge of a piece as segments; round ends become short chords.
fn boundary(c: &Copper) -> Vec<[Point; 2]> {
    if let Some(points) = &c.outline {
        return points.windows(2).map(|edge| [edge[0], edge[1]]).collect();
    }
    let (start, end) = copper_segment(c);
    let along = (end.y - start.y).atan2(end.x - start.x);
    let mut ring = Vec::with_capacity(2 * HALF_CIRCLE_CHORDS + 3);
    for (centre, facing) in [(end, along), (start, along + std::f64::consts::PI)] {
        for i in 0..=HALF_CIRCLE_CHORDS {
            let turn = i as f64 / HALF_CIRCLE_CHORDS as f64 - 0.5;
            let angle = facing + turn * std::f64::consts::PI;
            ring.push(Point::new(
                centre.x + c.radius * angle.cos(),
                centre.y + c.radius * angle.sin(),
            ));
        }
    }
    ring.extend(ring.first().copied());
    ring.windows(2).map(|edge| [edge[0], edge[1]]).collect()
}

fn total_length(edges: &[[Point; 2]]) -> f64 {
    edges.iter().map(|edge| edge[0].distance(edge[1])).sum()
}

fn lerp(a: Point, b: Point, t: f64) -> Point {
    Point::new(a.x + t * (b.x - a.x), a.y + t * (b.y - a.y))
}

/// The point nearest `p` on the outline, or on the centre line when there is no outline.
fn closest_on_copper(c: &Copper, p: Point) -> Point {
    let Some(points) = &c.outline else {
        let (start, end) = copper_segment(c);
        return closest_on_segment(p, start, end);
    };
    let (anchor, _) = copper_segment(c);
    let mut best = f64::INFINITY;
    let mut closest = anchor;
    for edge in points.windows(2) {
        let q = closest_on_segment(p, edge[0], edge[1]);
        let distance = p.distance(q);
        if distance < best {
            best = distance;
            closest = q;
        }
    }
    closest
}

fn closest_on_segment(point: Point, a: Point, b: Point) -> Point {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let length_sq = dx * dx + dy * dy;
    if length_sq < 1e-20 {
        return a;
    }
    let t = (((point.x - a.x) * dx + (point.y - a.y) * dy) / length_sq).clamp(0.0, 1.0);
    lerp(a, b, t)
}
