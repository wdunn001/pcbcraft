//! Courtyard overlap check: two parts whose keep-out areas intersect.
//! `drc` calls it once. It reads placed footprints and courtyard graphics.
//!
//! # Rules
//! - Layers: `pcbcraft.courtyard` and `F.CrtYd` (front), `B.CrtYd` (back).
//! - `Footprint::board_side` picks the side. Bottom parts mirror x like pads.
//! - Overlap is a separating-axis test on the true rotated polygons.
//! - A part with no courtyard gets the box of `Footprint::drawing_points`
//!   grown by `FALLBACK_MARGIN_MM`. The message says it is estimated.
//! - Board rules `courtyard_excess` replaces that margin when set.
//!
//! # Dependencies
//! - crates/doc/src/lib.rs (`Footprint`, `Project`)
//! - crates/library/src/lib.rs (`Graphic`)
use super::{Finding, FindingMarkers};
use pcbcraft_doc::{Footprint, Id, Layer, Project};
use pcbcraft_geom::{Point, point_in_polygon, point_segment};
use pcbcraft_library::Graphic;

/// Margin added to the drawn extent when a footprint has no courtyard, in
/// millimetres (the nominal IPC-7351 courtyard excess).
const FALLBACK_MARGIN_MM: f64 = 0.25;
/// Overlap depth below which two courtyards count as touching, in millimetres.
const TOUCH_MM: f64 = 1e-6;

#[derive(Clone)]
struct Yard {
    footprint: Id,
    label: String,
    side: Layer,
    polygon: Vec<Point>,
    estimated: bool,
}

fn side_of(layer: &str) -> Option<Layer> {
    pcbcraft_library::courtyard_layer_is_back(layer)
        .map(|back| if back { Layer::Back } else { Layer::Front })
}

/// Which board side a courtyard graphic occupies once the footprint is placed.
fn courtyard_side(f: &Footprint, layer: &str) -> Option<Layer> {
    let authored = side_of(layer)?;
    if f.board_side() == Layer::Front {
        return Some(authored);
    }
    Some(if authored == Layer::Front {
        Layer::Back
    } else {
        Layer::Front
    })
}

fn courtyard_margin(project: &Project) -> f64 {
    project
        .board
        .rules
        .as_ref()
        .and_then(|r| r.courtyard_excess)
        .unwrap_or(FALLBACK_MARGIN_MM)
}

fn to_world(f: &Footprint, p: Point) -> Point {
    let local = if f.board_side() == Layer::Back {
        Point::new(-p.x, p.y)
    } else {
        p
    };
    f.place(local)
}

/// Convex hull by monotone chain; fewer than three points come back as given.
fn convex_hull(points: &[Point]) -> Vec<Point> {
    let mut sorted = points.to_vec();
    sorted.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    sorted.dedup_by(|a, b| a.distance(*b) < 1e-9);
    if sorted.len() < 3 {
        return sorted;
    }
    let cross =
        |o: Point, a: Point, b: Point| (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x);
    let mut hull: Vec<Point> = vec![];
    for pass in 0..2 {
        let start = hull.len();
        let iter: Box<dyn Iterator<Item = &Point>> = if pass == 0 {
            Box::new(sorted.iter())
        } else {
            Box::new(sorted.iter().rev())
        };
        for &p in iter {
            while hull.len() >= start + 2
                && hull
                    .get(hull.len() - 2)
                    .zip(hull.last())
                    .is_some_and(|(a, b)| cross(*a, *b, p) <= 0.0)
            {
                hull.pop();
            }
            hull.push(p);
        }
        hull.pop();
    }
    hull
}

/// Courtyards of one footprint in world coordinates.
fn yards_of(project: &Project, f: &Footprint) -> Vec<Yard> {
    let label = project
        .component(f.component)
        .map_or_else(|| format!("footprint {}", f.id), |c| c.reference.clone());
    let mut yards = vec![];
    let mut loose: Vec<(Layer, Vec<Point>)> = vec![];
    if let Some(def) = project
        .component(f.component)
        .and_then(|c| c.library_footprint.as_ref())
        .map(|l| &l.definition)
    {
        for g in &def.graphics {
            let layer = match g {
                Graphic::Line { layer, .. }
                | Graphic::Rectangle { layer, .. }
                | Graphic::Circle { layer, .. }
                | Graphic::Arc { layer, .. }
                | Graphic::Polyline { layer, .. }
                | Graphic::Text { layer, .. } => layer,
            };
            let Some(side) = courtyard_side(f, layer) else {
                continue;
            };
            if let Graphic::Rectangle { start, end, .. } = g {
                let corners = [
                    *start,
                    Point::new(end.x, start.y),
                    *end,
                    Point::new(start.x, end.y),
                ];
                yards.push(Yard {
                    footprint: f.id,
                    label: label.clone(),
                    side,
                    polygon: corners.iter().map(|c| to_world(f, *c)).collect(),
                    estimated: false,
                });
            } else if !matches!(g, Graphic::Text { .. }) {
                match loose.iter_mut().find(|(s, _)| *s == side) {
                    Some((_, points)) => points.extend(g.path_points()),
                    None => loose.push((side, g.path_points())),
                }
            }
        }
    }
    for (side, points) in loose {
        let hull = convex_hull(&points);
        if hull.len() >= 3 {
            yards.push(Yard {
                footprint: f.id,
                label: label.clone(),
                side,
                polygon: hull.iter().map(|p| to_world(f, *p)).collect(),
                estimated: false,
            });
        }
    }
    if yards.is_empty() {
        let points = f.drawing_points(project);
        let (mut lo, mut hi) = (
            Point::new(f64::MAX, f64::MAX),
            Point::new(f64::MIN, f64::MIN),
        );
        for p in &points {
            lo = Point::new(lo.x.min(p.x), lo.y.min(p.y));
            hi = Point::new(hi.x.max(p.x), hi.y.max(p.y));
        }
        if !points.is_empty() {
            let m = courtyard_margin(project);
            let corners = [
                Point::new(lo.x - m, lo.y - m),
                Point::new(hi.x + m, lo.y - m),
                Point::new(hi.x + m, hi.y + m),
                Point::new(lo.x - m, hi.y + m),
            ];
            yards.push(Yard {
                footprint: f.id,
                label,
                side: f.board_side(),
                polygon: corners.iter().map(|c| to_world(f, *c)).collect(),
                estimated: true,
            });
        }
    }
    yards
}

fn yard_meets_hardware_circle(poly: &[Point], center: Point, radius: f64, slack: f64) -> bool {
    if poly.len() < 3 {
        return false;
    }
    if point_in_polygon(center, poly) {
        return true;
    }
    for (a, b) in pcbcraft_geom::polygon_edges(poly) {
        if point_segment(center, a, b) < radius - slack {
            return true;
        }
    }
    false
}

pub(crate) fn estimated_courtyard_note(project: &Project, label: &str) -> String {
    format!(
        "; the courtyard of {label} is estimated from its pads and drawing plus {:.2} mm",
        courtyard_margin(project)
    )
}

/// True when a courtyard polygon of `f` meets the disk around `center` with `radius`.
///
/// When the disk meets only an estimated fallback courtyard, the result is `Some(true)`;
/// when a drawn courtyard meets, the result is `Some(false)` even if an estimate also meets.
pub(crate) fn footprint_meets_hardware_circle(
    project: &Project,
    f: &Footprint,
    center: Point,
    radius: f64,
    slack: f64,
) -> Option<bool> {
    let mut estimated_only = None;
    for yard in yards_of(project, f) {
        if !yard_meets_hardware_circle(&yard.polygon, center, radius, slack) {
            continue;
        }
        if !yard.estimated {
            return Some(false);
        }
        estimated_only = Some(true);
    }
    estimated_only
}

/// Depth and push direction for two overlapping convex polygons, or `None` when apart.
///
/// Separating-axis test over the edge normals of both polygons; the depth is the smallest
/// overlap found on any axis. The direction is the unit vector along that axis oriented so
/// it points from polygon a to polygon b (used to push a away from b).
fn overlap_depth(a: &[Point], b: &[Point]) -> Option<(f64, (f64, f64))> {
    let mut best = f64::INFINITY;
    let mut best_axis = (0.0, 0.0);
    for poly in [a, b] {
        for (i, p) in poly.iter().enumerate() {
            let q = poly.get((i + 1) % poly.len()).copied()?;
            let (dx, dy) = (q.x - p.x, q.y - p.y);
            let len = dx.hypot(dy);
            if len < 1e-12 {
                continue;
            }
            let axis = Point::new(-dy / len, dx / len);
            let project = |poly: &[Point]| {
                poly.iter().fold((f64::MAX, f64::MIN), |(lo, hi), v| {
                    let d = v.x * axis.x + v.y * axis.y;
                    (lo.min(d), hi.max(d))
                })
            };
            let (a_lo, a_hi) = project(a);
            let (b_lo, b_hi) = project(b);
            let overlap = a_hi.min(b_hi) - a_lo.max(b_lo);
            if overlap <= TOUCH_MM {
                return None;
            }
            if overlap < best {
                best = overlap;
                best_axis = (axis.x, axis.y);
            }
        }
    }
    if !best.is_finite() {
        return None;
    }
    let (ax, ay) = best_axis;
    let centroid_a = a.iter().fold((0.0f64, 0.0f64), |(acc_x, acc_y), p| {
        (acc_x + p.x, acc_y + p.y)
    });
    let centroid_b = b.iter().fold((0.0f64, 0.0f64), |(acc_x, acc_y), p| {
        (acc_x + p.x, acc_y + p.y)
    });
    let cx = (centroid_b.0 / b.len() as f64) - (centroid_a.0 / a.len() as f64);
    let cy = (centroid_b.1 / b.len() as f64) - (centroid_a.1 / a.len() as f64);
    let dot = cx * ax + cy * ay;
    let dir = if dot < 0.0 { (-ax, -ay) } else { (ax, ay) };
    Some((best, dir))
}

/// A pair of footprints whose courtyards overlap, with the depth and the direction
/// to push one away from the other.
/// A pair of footprints whose courtyards overlap, with the depth and the direction
/// to push one away from the other.
pub struct CourtyardPair {
    /// The lower footprint id of the overlapping pair.
    pub a: Id,
    /// The higher footprint id of the overlapping pair.
    pub b: Id,
    /// The minimum translation distance to clear the overlap, in millimetres.
    pub depth: f64,
    /// The unit vector from footprint a to footprint b; move a by depth times
    /// this vector to clear the overlap.
    pub push: (f64, f64),
}

/// Shared overlap detection for the findings and the pairs API.
fn courtyard_overlap_pairs(project: &Project) -> Vec<(Id, Id, f64, (f64, f64))> {
    let yards: Vec<Yard> = project
        .board
        .footprints
        .iter()
        .flat_map(|f| yards_of(project, f))
        .collect();
    let mut result = vec![];
    let mut seen: Vec<(Id, Id)> = vec![];
    for (i, a) in yards.iter().enumerate() {
        for b in yards.iter().skip(i + 1) {
            if a.footprint == b.footprint || a.side != b.side {
                continue;
            }
            let key = (a.footprint.min(b.footprint), a.footprint.max(b.footprint));
            if seen.contains(&key) {
                continue;
            }
            let Some((depth, push)) = overlap_depth(&a.polygon, &b.polygon) else {
                continue;
            };
            seen.push(key);
            result.push((key.0, key.1, depth, push));
        }
    }
    result
}

/// Overlapping courtyard pairs with depth and push direction.
///
/// # Rules
/// One pair per overlapping footprint pair on the same side, lower footprint id
/// first. The depth is the minimum translation distance; the push direction is
/// the unit vector pointing from footprint a to footprint b (so moving a by
/// depth times push clears the overlap).
///
/// # Dependencies
/// `crates/doc/src/lib.rs` (`Footprint::drawing_points`).
///
/// # Do not
/// Do not compare bounding boxes of rotated courtyards.
pub fn courtyard_pairs(project: &Project) -> Vec<CourtyardPair> {
    courtyard_overlap_pairs(project)
        .into_iter()
        .map(|(a, b, depth, push)| CourtyardPair { a, b, depth, push })
        .collect()
}

/// One `courtyard_overlap` finding per pair of footprints whose courtyards
/// intersect on the same side.
///
/// # Rules
/// Severity is `project.rule_severity("courtyard_overlap", "error")`. The
/// footprint ids are the finding's objects, lower id first.
///
/// # Dependencies
/// `crates/doc/src/lib.rs` (`Footprint::drawing_points`).
///
/// # Do not
/// Do not compare bounding boxes of rotated courtyards.
pub(crate) fn courtyard_findings(project: &Project) -> Vec<Finding> {
    let pairs = courtyard_overlap_pairs(project);
    let yards: Vec<Yard> = project
        .board
        .footprints
        .iter()
        .flat_map(|f| yards_of(project, f))
        .collect();
    let mut result = vec![];
    for (a_id, b_id, depth, _push) in pairs {
        let yard_a = yards.iter().find(|y| y.footprint == a_id).cloned();
        let yard_b = yards.iter().find(|y| y.footprint == b_id).cloned();
        let label_a = yard_a
            .as_ref()
            .map_or_else(|| format!("footprint {}", a_id), |y| y.label.clone());
        let label_b = yard_b
            .as_ref()
            .map_or_else(|| format!("footprint {}", b_id), |y| y.label.clone());
        let mut message = format!(
            "{} and {} courtyards overlap by {depth:.3} mm",
            label_a, label_b
        );
        if yard_a.as_ref().is_some_and(|y| y.estimated)
            || yard_b.as_ref().is_some_and(|y| y.estimated)
        {
            for y in yard_a.iter().chain(yard_b.iter()) {
                if y.estimated {
                    message.push_str(&estimated_courtyard_note(project, &y.label));
                }
            }
        }
        result.push(Finding {
            code: "courtyard_overlap",
            severity: project.rule_severity("courtyard_overlap", "error"),
            message,
            objects: vec![a_id, b_id],
            hint: None,
            markers: FindingMarkers::default(),
        });
    }
    result
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use pcbcraft_doc::Footprint;
    use pcbcraft_doc::{LibraryFootprint, Pad, component_template};
    use pcbcraft_library::{FootprintDefinition, Graphic};

    /// A part at `at`, turned by `rotation`, with a courtyard rectangle of
    /// `half` (x, y) on `layer`, or with no courtyard when `half` is none.
    fn part(
        p: &mut Project,
        id: Id,
        at: Point,
        rotation: f64,
        half: Option<(f64, f64)>,
        layer: &str,
        side: Option<Layer>,
    ) {
        if let Some(mut c) = component_template("resistor", id, format!("R{id}"), at) {
            if let Some((hx, hy)) = half {
                c.library_footprint = Some(LibraryFootprint {
                    library: "test".into(),
                    definition: FootprintDefinition {
                        name: "T".into(),
                        description: String::new(),
                        keywords: String::new(),
                        pads: vec![],
                        graphics: vec![Graphic::Rectangle {
                            start: Point::new(-hx, -hy),
                            end: Point::new(hx, hy),
                            width: 0.05,
                            fill: String::new(),
                            layer: layer.into(),
                        }],
                        model: None,
                        rules: None,
                        box_body: None,
                        source: None,
                        raw_source: String::new(),
                        unsupported: vec![],
                        retained: vec![],
                    },
                });
            }
            p.components.push(c);
        }
        p.board.footprints.push(Footprint {
            preserved: pcbcraft_doc::PreservedSource::default(),
            id: id + 10,
            component: id,
            position: at,
            rotation,
            locked: None,
            side,
            pads: vec![Pad {
                number: "1".into(),
                offset: Point::default(),
                diameter: 1.0,
                net: None,
                castellated: None,
                geometry: None,
            }],
        });
    }
    fn found(p: &Project) -> Vec<Finding> {
        drc(p)
            .into_iter()
            .filter(|f| f.code == "courtyard_overlap")
            .collect()
    }

    #[test]
    fn overlapping_courtyards_name_both_footprints_with_the_depth() {
        let mut p = Project::default();
        part(
            &mut p,
            2,
            Point::new(0.0, 0.0),
            0.0,
            Some((2.0, 1.0)),
            "F.CrtYd",
            None,
        );
        part(
            &mut p,
            3,
            Point::new(3.5, 0.0),
            0.0,
            Some((2.0, 1.0)),
            "F.CrtYd",
            None,
        );
        let f = found(&p);
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].objects, vec![12, 13]);
        assert_eq!(f[0].message, "R2 and R3 courtyards overlap by 0.500 mm");
        assert_eq!(f[0].severity, "error");
    }
    #[test]
    fn courtyards_on_opposite_sides_do_not_collide() {
        let mut p = Project::default();
        part(
            &mut p,
            2,
            Point::new(0.0, 0.0),
            0.0,
            Some((2.0, 1.0)),
            "F.CrtYd",
            None,
        );
        part(
            &mut p,
            3,
            Point::new(1.0, 0.0),
            0.0,
            Some((2.0, 1.0)),
            "B.CrtYd",
            None,
        );
        assert!(found(&p).is_empty());
    }
    #[test]
    fn bottom_mounted_courtyard_does_not_collide_with_the_top_at_the_same_xy() {
        let mut p = Project::default();
        part(
            &mut p,
            2,
            Point::new(0.0, 0.0),
            0.0,
            Some((2.0, 1.0)),
            "F.CrtYd",
            None,
        );
        part(
            &mut p,
            3,
            Point::new(1.0, 0.0),
            0.0,
            Some((2.0, 1.0)),
            "F.CrtYd",
            Some(Layer::Back),
        );
        assert!(found(&p).is_empty());
    }
    #[test]
    fn rotated_courtyards_overlap_by_their_true_rectangles() {
        // Part 2: x -2..2, y -0.5..0.5. Part 3 is a 3 by 0.4 strip turned 315
        // degrees, running down to the right. Their bounding boxes overlap in both placements; only the
        // second placement lays the strip across part 2's corner.
        let mut p = Project::default();
        part(
            &mut p,
            2,
            Point::new(0.0, 0.0),
            0.0,
            Some((2.0, 0.5)),
            "F.CrtYd",
            None,
        );
        part(
            &mut p,
            3,
            Point::new(2.8, 1.2),
            315.0,
            Some((1.5, 0.2)),
            "F.CrtYd",
            None,
        );
        assert!(found(&p).is_empty(), "boxes overlap, shapes do not");
        p.board.footprints[1].position = Point::new(1.5, 1.0);
        let f = found(&p);
        assert_eq!(f.len(), 1, "the strip now reaches the corner");
        assert_eq!(f[0].objects, vec![12, 13]);
    }
    #[test]
    fn template_footprint_without_courtyard_uses_the_fallback_margin() {
        // No courtyard: the drawing spans x -3.75..3.75, so the estimate is
        // 4.0 mm either side. Parts 7.9 mm apart overlap by 0.1 mm; 8.1 do not.
        let mut p = Project::default();
        part(&mut p, 2, Point::new(0.0, 0.0), 0.0, None, "", None);
        part(&mut p, 3, Point::new(7.9, 0.0), 0.0, None, "", None);
        let f = found(&p);
        assert_eq!(f.len(), 1);
        assert!(f[0].message.contains("overlap by 0.100 mm"));
        assert!(f[0].message.contains("estimated"));
        p.board.footprints[1].position = Point::new(8.1, 0.0);
        assert!(found(&p).is_empty());
    }
    #[test]
    fn touching_courtyards_are_not_an_overlap() {
        let mut p = Project::default();
        part(
            &mut p,
            2,
            Point::new(0.0, 0.0),
            0.0,
            Some((2.0, 1.0)),
            "F.CrtYd",
            None,
        );
        part(
            &mut p,
            3,
            Point::new(4.0, 0.0),
            0.0,
            Some((2.0, 1.0)),
            "F.CrtYd",
            None,
        );
        assert!(found(&p).is_empty());
    }
    #[test]
    fn courtyard_overlap_follows_severity_and_exclusion_settings() {
        let mut p = Project::default();
        part(
            &mut p,
            2,
            Point::new(0.0, 0.0),
            0.0,
            Some((2.0, 1.0)),
            "F.CrtYd",
            None,
        );
        part(
            &mut p,
            3,
            Point::new(3.0, 0.0),
            0.0,
            Some((2.0, 1.0)),
            "F.CrtYd",
            None,
        );
        p.rule_severity
            .insert("courtyard_overlap".into(), "warning".into());
        assert_eq!(found(&p)[0].severity, "warning");
        p.rule_severity
            .insert("courtyard_overlap".into(), "off".into());
        assert!(found(&p).is_empty());
    }
    #[test]
    fn courtyard_pairs_give_depth_and_push_direction() {
        // Two 2x1 mm courtyards, a at (0,0) and b at (1.5,0): overlap by 0.5 mm in x.
        let mut p = Project::default();
        part(
            &mut p,
            2,
            Point::new(0.0, 0.0),
            0.0,
            Some((1.0, 0.5)),
            "F.CrtYd",
            None,
        );
        part(
            &mut p,
            3,
            Point::new(1.5, 0.0),
            0.0,
            Some((1.0, 0.5)),
            "F.CrtYd",
            None,
        );
        let pairs = courtyard_pairs(&p);
        assert_eq!(pairs.len(), 1);
        assert_eq!(pairs[0].a, 12);
        assert_eq!(pairs[0].b, 13);
        assert!(
            (pairs[0].depth - 0.5).abs() < 1e-9,
            "depth: {}",
            pairs[0].depth
        );
        assert!(
            (pairs[0].push.0 - 1.0).abs() < 1e-9,
            "push.x: {}",
            pairs[0].push.0
        );
        assert!(
            (pairs[0].push.1 - 0.0).abs() < 1e-9,
            "push.y: {}",
            pairs[0].push.1
        );
        // Mirrored: b at (-1.5, 0) pushes in the opposite direction.
        p.board.footprints[1].position = Point::new(-1.5, 0.0);
        let pairs = courtyard_pairs(&p);
        assert_eq!(pairs.len(), 1);
        assert!(
            (pairs[0].push.0 - -1.0).abs() < 1e-9,
            "mirrored push.x: {}",
            pairs[0].push.0
        );
        // 3 mm apart: no overlap.
        p.board.footprints[1].position = Point::new(3.0, 0.0);
        assert!(courtyard_pairs(&p).is_empty());
        // Findings and pairs agree on which pairs overlap.
        p.board.footprints[1].position = Point::new(1.5, 0.0);
        let pairs = courtyard_pairs(&p);
        let findings = found(&p);
        assert_eq!(pairs.len(), findings.len());
    }

    #[test]
    fn a_recorded_courtyard_excess_replaces_the_default_margin() -> Result<(), String> {
        // With excess 0.5: estimate is 4.25 either side, so parts 8.4 mm apart
        // overlap by 0.1 mm and 8.6 mm apart do not.
        let mut p = Project::default();
        p.board.rules = Some(FabRules {
            courtyard_excess: Some(0.5),
            ..FabRules::default()
        });
        part(&mut p, 2, Point::new(0.0, 0.0), 0.0, None, "", None);
        part(&mut p, 3, Point::new(8.4, 0.0), 0.0, None, "", None);
        let f = found(&p);
        assert_eq!(f.len(), 1, "should overlap with 0.5 excess");
        assert!(f[0].message.contains("overlap by 0.100 mm"));
        p.board.footprints[1].position = Point::new(8.6, 0.0);
        assert!(found(&p).is_empty(), "should not overlap at 8.6");
        // Without the setting, the old 8.1 / 7.9 cases still pass.
        let mut p2 = Project::default();
        part(&mut p2, 2, Point::new(0.0, 0.0), 0.0, None, "", None);
        part(&mut p2, 3, Point::new(7.9, 0.0), 0.0, None, "", None);
        assert_eq!(found(&p2).len(), 1);
        p2.board.footprints[1].position = Point::new(8.1, 0.0);
        assert!(found(&p2).is_empty());
        Ok(())
    }
}
