//! Grow or replace courtyard rectangles on generated footprints.
//!
//! # Rules
//! - Uses the same minimum excess as library courtyard checks (`MIN_COURTYARD_EXCESS_MM`).
//! - Snaps expanded corners to the 0.01 mm grid like generated land patterns.
//!
//! # Dependencies
//! - crates/library/src/footprint_check.rs `is_courtyard_layer`, `required_courtyard_bounds`
//! - crates/library/src/lib.rs `FootprintDefinition`, `Graphic`
//! - crates/geom/src/lib.rs `Point`
//!
//! # Do not
//! - Call from read-only validation; use `footprint_check` for checks only.
use crate::footprint_check::{is_courtyard_layer, required_courtyard_bounds};
use crate::{FootprintDefinition, Graphic};
use pcbcraft_geom::Point;

const GRID_MM: f64 = 0.01;

/// Grows the courtyard rectangle so it encloses pads and other artwork with margin.
///
/// # Rules
/// - Updates the first courtyard-layer rectangle when present; no-op when bounds are empty.
/// - Corners move outward only and snap to the land-pattern grid.
///
/// # Dependencies
/// - crates/library/src/footprint_check.rs `required_courtyard_bounds`, `is_courtyard_layer`
///
/// # Do not
/// - Add a new courtyard when the footprint has none; generators draw one first.
pub(crate) fn expand_courtyard_to_fit(def: &mut FootprintDefinition) {
    let (need_min, need_max) = required_courtyard_bounds(def);
    if need_min.x > need_max.x {
        return;
    }
    let snap_floor = |v: f64| (v / GRID_MM).floor() * GRID_MM;
    let snap_ceil = |v: f64| (v / GRID_MM).ceil() * GRID_MM;
    for graphic in &mut def.graphics {
        let Graphic::Rectangle {
            start, end, layer, ..
        } = graphic
        else {
            continue;
        };
        if !is_courtyard_layer(layer) {
            continue;
        }
        let cur_min = Point::new(start.x.min(end.x), start.y.min(end.y));
        let cur_max = Point::new(start.x.max(end.x), start.y.max(end.y));
        let new_min = Point::new(
            snap_floor(cur_min.x.min(need_min.x)),
            snap_floor(cur_min.y.min(need_min.y)),
        );
        let new_max = Point::new(
            snap_ceil(cur_max.x.max(need_max.x)),
            snap_ceil(cur_max.y.max(need_max.y)),
        );
        *start = new_min;
        *end = new_max;
        return;
    }
}

#[cfg(test)]
mod tests {
    // Courtyard growth stays in footprint_generate::courtyard, not footprint_check.
    // Module boundaries are layout and review, not substring scans of footprint_check.rs.
    // Issue #3446 dropped the test that scanned footprint_check.rs for `&mut FootprintDefinition`
    // because unrelated comments could false-fail. No test here proves the helper cannot move
    // into footprint_check; the issue allows stating that limit instead of a weak placement guard.

    use super::*;
    use crate::FootprintPad;
    use crate::footprint_check::check_footprint;

    fn smd_pad() -> FootprintPad {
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

    fn def_with_small_courtyard() -> FootprintDefinition {
        FootprintDefinition {
            name: "RESC2012X70N".into(),
            description: String::new(),
            keywords: String::new(),
            pads: vec![smd_pad()],
            graphics: vec![Graphic::Rectangle {
                start: Point::new(-0.5, -0.5),
                end: Point::new(0.5, 0.5),
                width: 0.05,
                fill: String::new(),
                layer: "pcbcraft.courtyard".into(),
            }],
            model: None,
            rules: None,
            box_body: None,
            source: None,
            raw_source: String::new(),
            unsupported: vec![],
            retained: vec![],
        }
    }

    #[test]
    fn expand_courtyard_to_fit_clears_too_small_finding() {
        let mut def = def_with_small_courtyard();
        assert!(
            check_footprint(&def)
                .iter()
                .any(|f| f.code == "lib_courtyard_too_small")
        );
        expand_courtyard_to_fit(&mut def);
        assert!(
            !check_footprint(&def)
                .iter()
                .any(|f| f.code == "lib_courtyard_too_small")
        );
    }
}
