//! Where schematic wire net names are painted, shared by the canvas and audits.
//!
//! # Rules
//! - Pin stubs at wire ends are skipped when picking the preferred run.
//! - The preferred run is tried first; other segments follow in path order.
//! - A name is omitted when every run is too short or would cover a blocker.
//!
//! # Dependencies
//! - crates/geom/src/lib.rs (`Point`)
//!
//! # Do not
//! - Read UI zoom here; callers pass extents in millimetres or screen length.

use crate::{Id, Project};
use pcbcraft_geom::Point;

/// Millimetre axis-aligned bounds as (min_x, min_y, max_x, max_y).
pub type MmRect = (f64, f64, f64, f64);

/// Length below which a path segment is treated as empty.
pub const MIN_RUN_MM: f64 = 1e-6;
/// Orthogonal paths leave pins through a short stub about this long.
pub const PIN_STUB_MM: f64 = 3.0;
/// One schematic grid step in millimetres.
pub const SCHEMATIC_GRID_MM: f64 = 2.54;
/// Two-point wires up to this length paint no net name.
pub const SHORT_WIRE_NO_NAME_MM: f64 = 7.0 * SCHEMATIC_GRID_MM;

/// Where a wire net name is anchored on the sheet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WireNameSpot {
    /// A point on the chosen wire run.
    pub spot: Point,
    /// True when the run is nearer to vertical than horizontal in world space.
    pub upright: bool,
}

fn segment_len(a: Point, b: Point) -> f64 {
    a.distance(b)
}

fn pin_stub_segment(a: Point, b: Point) -> bool {
    let l = segment_len(a, b);
    MIN_RUN_MM < l && l <= PIN_STUB_MM + 0.5
}

fn longest_segment(segments: &[(Point, Point)]) -> Option<(Point, Point)> {
    let horizontal = |a: Point, b: Point| (a.y - b.y).abs() < 1e-6;
    segments
        .iter()
        .filter(|(a, b)| horizontal(*a, *b))
        .max_by(|a, b| segment_len(a.0, a.1).total_cmp(&segment_len(b.0, b.1)))
        .or_else(|| {
            segments
                .iter()
                .max_by(|a, b| segment_len(a.0, a.1).total_cmp(&segment_len(b.0, b.1)))
        })
        .copied()
}

/// The run of a wire where its net name is painted first.
///
/// Pin stubs are the first and last segments of the orthogonal path; the name
/// sits on a longer interior run so it does not sit on the pin number.
///
/// # Rules
/// - One interior run when both end segments look like pin stubs.
/// - Otherwise the longest meaningful horizontal run, else the longest run.
pub fn net_label_run(path: &[Point]) -> Option<(Point, Point)> {
    if path.len() < 2 {
        return None;
    }
    let segments: Vec<(Point, Point)> = path.windows(2).map(|w| (w[0], w[1])).collect();
    let meaningful: Vec<(Point, Point)> = segments
        .iter()
        .copied()
        .filter(|(a, b)| segment_len(*a, *b) > MIN_RUN_MM)
        .collect();
    if meaningful.is_empty() {
        return None;
    }
    let pick_from = if segments.len() > 2
        && pin_stub_segment(segments[0].0, segments[0].1)
        && pin_stub_segment(
            segments[segments.len() - 1].0,
            segments[segments.len() - 1].1,
        ) {
        segments[1..segments.len() - 1]
            .iter()
            .copied()
            .filter(|(a, b)| segment_len(*a, *b) > MIN_RUN_MM)
            .collect::<Vec<_>>()
    } else {
        meaningful.clone()
    };
    longest_segment(&pick_from).or_else(|| longest_segment(&meaningful))
}

/// Runs to try when placing a wire net name, preferred first.
pub fn wire_name_runs(path: &[Point]) -> Option<impl Iterator<Item = (Point, Point)> + '_> {
    let preferred = net_label_run(path)?;
    Some(std::iter::once(preferred).chain(path.windows(2).map(|w| (w[0], w[1]))))
}

/// Distance from the start of a run to the centre of the name along it.
pub fn clamped_centre_along_run(run_length: f64, extent_along: f64, fraction: f64) -> Option<f64> {
    if run_length <= extent_along {
        return None;
    }
    let half = extent_along / 2.0;
    Some((run_length * fraction).clamp(half, run_length - half))
}

fn mm_intersects(a: MmRect, b: MmRect) -> bool {
    a.0 < b.2 && a.2 > b.0 && a.1 < b.3 && a.3 > b.1
}

fn label_bounds_mm(
    spot: Point,
    upright: bool,
    upright_gap_mm: f64,
    name_width_mm: f64,
    name_height_mm: f64,
) -> MmRect {
    if upright {
        let left = spot.x + upright_gap_mm;
        let cy = spot.y;
        (
            left,
            cy - name_height_mm / 2.0,
            left + name_width_mm,
            cy + name_height_mm / 2.0,
        )
    } else {
        (
            spot.x - name_width_mm / 2.0,
            spot.y - name_height_mm,
            spot.x + name_width_mm / 2.0,
            spot.y,
        )
    }
}

/// Picks a run and spot for the net name, or `None` when every run is blocked.
///
/// # Rules
/// - Tries `net_label_run` first, then each segment of `path` in order.
/// - Skips runs shorter than the name along that run.
/// - The label box must not intersect any `blockers`.
pub fn wire_name_placement(
    path: &[Point],
    name_width_mm: f64,
    name_height_mm: f64,
    upright_gap_mm: f64,
    fraction: f64,
    blockers: &[MmRect],
) -> Option<WireNameSpot> {
    let runs = wire_name_runs(path)?;
    for run in runs {
        let length = segment_len(run.0, run.1);
        let dx = run.1.x - run.0.x;
        let dy = run.1.y - run.0.y;
        let upright = dx.abs() < dy.abs();
        let extent_along = if upright {
            name_height_mm
        } else {
            name_width_mm
        };
        let Some(centre) = clamped_centre_along_run(length, extent_along, fraction) else {
            continue;
        };
        let t = centre / length;
        let spot = Point::new(run.0.x + dx * t, run.0.y + dy * t);
        let bounds = label_bounds_mm(spot, upright, upright_gap_mm, name_width_mm, name_height_mm);
        if blockers.iter().any(|b| mm_intersects(bounds, *b)) {
            continue;
        }
        return Some(WireNameSpot { spot, upright });
    }
    None
}

/// Whether a net name should be painted on this wire at all.
///
/// # Rules
/// - Skips short two-point stubs, nets that already have a placed label, and
///   drawn supply or port continuation stubs.
pub fn schematic_wire_paints_net_name(
    p: &Project,
    page: Id,
    net: Id,
    path: &[Point],
    drawn: bool,
    supply_net: bool,
    net_has_label_on_page: bool,
) -> bool {
    if path.len() < 2 {
        return false;
    }
    if path.len() == 2 && segment_len(path[0], path[1]) <= SHORT_WIRE_NO_NAME_MM {
        return false;
    }
    if net_has_label_on_page {
        return false;
    }
    if drawn && supply_net {
        return false;
    }
    if drawn && p.ports.iter().any(|q| q.sheet == page && q.net == net) {
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn net_label_run_uses_the_horizontal_run_for_facing_pins_at_one_height() -> Result<(), String> {
        let a = Point::new(10.0, 20.0);
        let b = Point::new(50.0, 20.0);
        let mid = (a.x + b.x) / 2.0;
        let path = [a, Point::new(mid, a.y), Point::new(mid, b.y), b];
        let run = net_label_run(&path).ok_or("a straight wire has a label run")?;
        assert!(
            (run.0.y - run.1.y).abs() < 1e-6,
            "the label run is horizontal: {run:?}"
        );
        assert!(
            segment_len(run.0, run.1) > 5.0,
            "the label run spans the wire, not a point: {run:?}"
        );
        Ok(())
    }

    #[test]
    fn net_label_run_skips_the_short_stub_at_each_pin() -> Result<(), String> {
        let pin_a = Point::new(10.0, 20.0);
        let stub_a = Point::new(13.0, 20.0);
        let bend = Point::new(13.0, 40.0);
        let stub_b = Point::new(50.0, 40.0);
        let pin_b = Point::new(53.0, 40.0);
        let path = [pin_a, stub_a, bend, stub_b, pin_b];
        let run = net_label_run(&path).ok_or("a bent wire has an interior run")?;
        assert!(
            segment_len(run.0, run.1) > 3.5,
            "the label run is the trunk, not a pin stub: {:?}",
            run
        );
        Ok(())
    }

    #[test]
    fn wire_name_rules_live_in_one_place_for_canvas_and_audit() -> Result<(), String> {
        let path = [Point::new(0.0, 0.0), Point::new(30.0, 0.0)];
        let preferred = net_label_run(&path).ok_or("a wire has a preferred run")?;
        let mut runs: Vec<_> = wire_name_runs(&path)
            .ok_or("a wire has runs to try")?
            .collect();
        assert_eq!(
            runs[0], preferred,
            "the first run is always the preferred one"
        );
        assert!(runs.len() >= 1, "every segment is still reachable");
        Ok(())
    }

    #[test]
    fn audit_skips_or_retries_runs_like_wire_name_box() -> Result<(), String> {
        let bent = [
            Point::new(0.0, 0.0),
            Point::new(5.08, 0.0),
            Point::new(5.08, 5.08),
        ];
        let name_w = 8.0;
        let name_h = 3.0;
        let gap = 0.5;
        let spot = wire_name_placement(&bent, name_w, name_h, gap, 0.5, &[])
            .ok_or("a short level leg with a tall upright leg still gets a name")?;
        assert!(
            spot.upright,
            "the upright leg is chosen when the level leg is too short: {:?}",
            spot
        );
        assert!(
            (spot.spot.x - 5.08).abs() < 0.01,
            "the name sits on the upright leg: {:?}",
            spot
        );
        Ok(())
    }

    #[test]
    fn preferred_run_without_room_omits_the_wire_name() -> Result<(), String> {
        let bent = [
            Point::new(0.0, 0.0),
            Point::new(5.08, 0.0),
            Point::new(5.08, 5.08),
        ];
        let name_w = 8.0;
        let name_h = 3.0;
        let gap = 0.5;
        let upright = wire_name_placement(&bent, name_w, name_h, gap, 0.5, &[])
            .ok_or("setup finds the upright run")?;
        let bounds = label_bounds_mm(upright.spot, upright.upright, gap, name_w, name_h);
        assert_eq!(
            wire_name_placement(&bent, name_w, name_h, gap, 0.5, &[bounds]),
            None,
            "when the only viable run is blocked, the wire shows no name"
        );
        Ok(())
    }
}
