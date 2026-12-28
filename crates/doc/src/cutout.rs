//! Openings cut through the board: a circle, or any closed shape of straight
//! and arced segments.
//!
//! A circle is stored as `center` and `radius`; any other shape is stored as
//! `points` and `arcs`, the same vertex and midpoint form as the board outline.
//! Every consumer reads the real shape through the methods here, so checks,
//! pours, routing, views and exports agree on what is cut.
//!
//! # Dependencies
//! - crates/doc/src/outline.rs
//! - crates/geom/src/lib.rs

use crate::{Id, flatten_outline, outline_area, outline_extent, validate_outline_arcs};
use pcbcraft_geom::{
    Point, point_in_polygon, point_segment, polygon_edges, polygon_is_simple, positive,
    segment_distance,
};
use serde::{Deserialize, Serialize};
use std::f64::consts::{FRAC_1_SQRT_2, TAU};

/// Chord error used where a curved cut is read as a polygon, in millimetres.
pub const CUTOUT_CHORD_ERROR: f64 = 0.005;
/// Most corners a cut-out shape may have.
pub const MAX_CUTOUT_POINTS: usize = 64;

/// One opening cut through the board substrate. It is not plated and carries
/// no net.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Cutout {
    /// Stable id within the board.
    pub id: Id,
    /// What is removed.
    #[serde(flatten)]
    pub shape: CutoutShape,
}

/// The geometry of a cut-out, in board millimetres.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum CutoutShape {
    /// A round opening.
    Circle {
        /// Centre of the circle.
        center: Point,
        /// Radius of the cut.
        radius: f64,
    },
    /// A closed outline of straight and arced segments.
    Path {
        /// Corners in order around the opening; the first is not repeated.
        points: Vec<Point>,
        /// Arc midpoints, one entry per segment, or empty when all are straight.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        arcs: Vec<Option<Point>>,
    },
}

impl Cutout {
    /// A round cut-out.
    pub fn circle(id: Id, center: Point, radius: f64) -> Self {
        Self {
            id,
            shape: CutoutShape::Circle { center, radius },
        }
    }

    /// A cut-out of straight and arced segments.
    pub fn path(id: Id, points: Vec<Point>, arcs: Vec<Option<Point>>) -> Self {
        Self {
            id,
            shape: CutoutShape::Path { points, arcs },
        }
    }

    /// Centre and radius when the opening is a circle.
    pub fn as_circle(&self) -> Option<(Point, f64)> {
        match self.shape {
            CutoutShape::Circle { center, radius } => Some((center, radius)),
            CutoutShape::Path { .. } => None,
        }
    }

    /// The opening as corners and arc midpoints. A circle is four quarter arcs.
    pub fn edges(&self) -> (Vec<Point>, Vec<Option<Point>>) {
        match &self.shape {
            CutoutShape::Path { points, arcs } => (points.clone(), arcs.clone()),
            CutoutShape::Circle { center, radius } => {
                let at = |x: f64, y: f64| Point::new(center.x + x, center.y + y);
                let (r, m) = (*radius, *radius * FRAC_1_SQRT_2);
                (
                    vec![at(r, 0.0), at(0.0, r), at(-r, 0.0), at(0.0, -r)],
                    vec![
                        Some(at(m, m)),
                        Some(at(-m, m)),
                        Some(at(-m, -m)),
                        Some(at(m, -m)),
                    ],
                )
            }
        }
    }

    /// The opening as a polygon whose first corner is not repeated, no chord
    /// further than `max_error` from a true arc.
    pub fn ring(&self, max_error: f64) -> Vec<Point> {
        match &self.shape {
            CutoutShape::Path { points, arcs } => flatten_outline(points, arcs, max_error),
            CutoutShape::Circle { center, radius } => {
                let ratio = 1.0 - max_error.max(1e-6) / radius.max(1e-6);
                let step = 2.0 * ratio.clamp(-1.0, 1.0).acos();
                let n = if step > 0.0 {
                    ((TAU / step).ceil() as usize).clamp(32, 256)
                } else {
                    256
                };
                (0..n)
                    .map(|i| {
                        let a = TAU * i as f64 / n as f64;
                        Point::new(center.x + radius * a.cos(), center.y + radius * a.sin())
                    })
                    .collect()
            }
        }
    }

    /// Lower-left and upper-right corners of the box round the opening.
    pub fn extent(&self) -> (Point, Point) {
        match &self.shape {
            CutoutShape::Circle { center, radius } => (
                Point::new(center.x - radius, center.y - radius),
                Point::new(center.x + radius, center.y + radius),
            ),
            CutoutShape::Path { points, arcs } => outline_extent(points, arcs).unwrap_or_default(),
        }
    }

    /// Centre of the circle, or of the box round any other shape.
    pub fn center(&self) -> Point {
        match self.shape {
            CutoutShape::Circle { center, .. } => center,
            CutoutShape::Path { .. } => {
                let (lo, hi) = self.extent();
                Point::new((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0)
            }
        }
    }

    /// Move the whole opening.
    pub fn translate(&mut self, dx: f64, dy: f64) {
        let shift = |p: &mut Point| *p = Point::new(p.x + dx, p.y + dy);
        match &mut self.shape {
            CutoutShape::Circle { center, .. } => shift(center),
            CutoutShape::Path { points, arcs } => {
                points.iter_mut().for_each(shift);
                arcs.iter_mut().flatten().for_each(shift);
            }
        }
    }

    /// True when `point` lies in the opening.
    pub fn contains(&self, point: Point) -> bool {
        match self.shape {
            CutoutShape::Circle { center, radius } => point.distance(center) <= radius,
            CutoutShape::Path { .. } => point_in_polygon(point, &self.ring(CUTOUT_CHORD_ERROR)),
        }
    }

    /// Distance from the edge of the opening to the centre line `a` to `b`.
    ///
    /// # Rules
    /// - For a circle the value is negative inside the opening.
    /// - For any other shape it is zero when the line touches or enters it.
    pub fn segment_gap(&self, a: Point, b: Point) -> f64 {
        match self.shape {
            CutoutShape::Circle { center, radius } => point_segment(center, a, b) - radius,
            CutoutShape::Path { .. } => {
                let ring = self.ring(CUTOUT_CHORD_ERROR);
                if point_in_polygon(a, &ring) || point_in_polygon(b, &ring) {
                    return 0.0;
                }
                polygon_edges(&ring)
                    .map(|(c, d)| segment_distance(a, b, c, d))
                    .fold(f64::INFINITY, f64::min)
            }
        }
    }

    /// The nearest distance from the edge of the opening to `point`, whether
    /// the point is inside or outside.
    pub fn edge_distance(&self, point: Point) -> f64 {
        match self.shape {
            CutoutShape::Circle { center, radius } => (point.distance(center) - radius).abs(),
            CutoutShape::Path { .. } => polygon_edges(&self.ring(CUTOUT_CHORD_ERROR))
                .map(|(a, b)| point_segment(point, a, b))
                .fold(f64::INFINITY, f64::min),
        }
    }

    /// Why this opening cannot be cut from a board of the given extent.
    ///
    /// # Rules
    /// - Every part of it stays strictly inside the extent.
    /// - A shape has 3 to 64 distinct corners, or 2 when arcs close the loop,
    ///   some area, and does not cross itself.
    pub fn check(&self, width: f64, height: f64) -> Result<(), String> {
        match &self.shape {
            CutoutShape::Circle { center, radius } => {
                if !center.valid() || !positive(*radius) {
                    return Err("a cutout needs a centre and a positive radius".into());
                }
            }
            CutoutShape::Path { points, arcs } => {
                let min_corners = if arcs.is_empty() { 3 } else { 2 };
                if !(min_corners..=MAX_CUTOUT_POINTS).contains(&points.len()) {
                    return Err(
                        "a cutout shape needs 3 to 64 corners, or 2 when arcs close the loop"
                            .into(),
                    );
                }
                if !points.iter().all(|p| p.valid()) {
                    return Err("a cutout corner is out of range".into());
                }
                if arcs.is_empty() {
                    if !polygon_is_simple(points) {
                        return Err("the cutout crosses itself or has no area".into());
                    }
                } else {
                    validate_outline_arcs(points, arcs)
                        .map_err(|e| format!("the cutout cannot be cut: {e}"))?;
                }
                if outline_area(&self.ring(CUTOUT_CHORD_ERROR)) < 0.01 {
                    return Err("the cutout has no area".into());
                }
            }
        }
        let (lo, hi) = self.extent();
        if lo.x <= 0.0 || lo.y <= 0.0 || hi.x >= width || hi.y >= height {
            return Err("cutout must be strictly inside the board".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ell() -> Cutout {
        let p = Point::new;
        Cutout::path(
            7,
            vec![
                p(10.0, 10.0),
                p(20.0, 10.0),
                p(20.0, 14.0),
                p(14.0, 14.0),
                p(14.0, 20.0),
                p(10.0, 20.0),
            ],
            vec![],
        )
    }

    #[test]
    fn a_circle_keeps_its_old_form_in_the_file() -> Result<(), serde_json::Error> {
        let text = r#"{"id":3,"center":{"x":5.0,"y":6.0},"radius":1.6}"#;
        let cutout: Cutout = serde_json::from_str(text)?;
        assert_eq!(cutout.as_circle(), Some((Point::new(5.0, 6.0), 1.6)));
        assert_eq!(serde_json::to_string(&cutout)?, text);
        Ok(())
    }

    #[test]
    fn a_shape_round_trips_through_the_file() -> Result<(), serde_json::Error> {
        let cutout = ell();
        let back: Cutout = serde_json::from_str(&serde_json::to_string(&cutout)?)?;
        assert_eq!(back, cutout);
        Ok(())
    }

    #[test]
    fn the_notch_of_an_l_is_not_part_of_the_opening() {
        let cut = ell();
        assert!(cut.contains(Point::new(12.0, 18.0)));
        assert!(!cut.contains(Point::new(18.0, 18.0)));
        let gap = cut.segment_gap(Point::new(18.0, 18.0), Point::new(18.0, 17.0));
        assert!((gap - 3.0).abs() < 1e-9, "{gap}");
        assert_eq!(
            cut.segment_gap(Point::new(5.0, 12.0), Point::new(25.0, 12.0)),
            0.0
        );
    }

    #[test]
    fn a_line_and_arc_loop_passes_check_after_refine() -> Result<(), String> {
        use crate::refine_outline_arcs;
        let p = Point::new;
        let (points, arcs) = refine_outline_arcs(
            vec![p(20.0, 10.0), p(30.0, 10.0)],
            vec![None, Some(p(25.0, 18.0))],
        );
        let cut = Cutout::path(1, points, arcs);
        cut.check(50.0, 30.0)?;
        assert!(cut.contains(Point::new(25.0, 14.0)));
        Ok(())
    }

    #[test]
    fn a_crossing_or_overhanging_shape_is_refused() {
        let p = Point::new;
        let bow = Cutout::path(
            1,
            vec![p(1.0, 1.0), p(5.0, 5.0), p(5.0, 1.0), p(1.0, 5.0)],
            vec![],
        );
        assert!(bow.check(40.0, 30.0).is_err());
        assert!(ell().check(40.0, 30.0).is_ok());
        assert!(ell().check(18.0, 30.0).is_err());
    }

    #[test]
    fn a_two_corner_arc_loop_is_refused_until_refined() {
        let cut = Cutout::path(
            2,
            vec![Point::new(20.0, 10.0), Point::new(30.0, 10.0)],
            vec![None, Some(Point::new(25.0, 18.0))],
        );
        assert!(
            cut.check(60.0, 40.0).is_err(),
            "a wide closing arc must be refined before the shape passes check"
        );
    }
}
