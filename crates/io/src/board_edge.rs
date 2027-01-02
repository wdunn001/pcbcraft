//! Board outline for fabrication: true arcs in Gerber, DXF and SVG; flattened
//! rings everywhere else.
use pcbcraft_doc::{Cutout, Project, segment_arc};
use pcbcraft_geom::{Arc, Point};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum EdgeSegment {
    Line { from: Point, to: Point },
    Arc { from: Point, to: Point, arc: Arc },
}

pub(crate) fn rectangle_points(p: &Project) -> Vec<Point> {
    vec![
        Point::new(0.0, 0.0),
        Point::new(p.board.width, 0.0),
        Point::new(p.board.width, p.board.height),
        Point::new(0.0, p.board.height),
    ]
}

pub(crate) fn outline_vertices(p: &Project) -> Option<Vec<Point>> {
    p.board.outline.as_ref().filter(|o| o.len() >= 3).cloned()
}

pub(crate) fn segments(p: &Project) -> Vec<EdgeSegment> {
    let Some(points) = outline_vertices(p) else {
        let rect = rectangle_points(p);
        let mut out: Vec<EdgeSegment> = rect
            .windows(2)
            .map(|w| EdgeSegment::Line {
                from: w[0],
                to: w[1],
            })
            .collect();
        out.push(EdgeSegment::Line {
            from: rect[3],
            to: rect[0],
        });
        return out;
    };
    ring_segments(&points, &p.board.outline_arcs)
}

/// The lines and true arcs of one closed ring of corners and arc midpoints.
pub(crate) fn ring_segments(points: &[Point], arcs: &[Option<Point>]) -> Vec<EdgeSegment> {
    let n = points.len();
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let from = points[i];
        let to = points[(i + 1) % n];
        if let Some(arc) = segment_arc(points, arcs, i) {
            out.push(EdgeSegment::Arc { from, to, arc });
        } else {
            out.push(EdgeSegment::Line { from, to });
        }
    }
    out
}

/// The lines and true arcs round one cut-out.
pub(crate) fn cutout_segments(cut: &Cutout) -> Vec<EdgeSegment> {
    let (points, arcs) = cut.edges();
    ring_segments(&points, &arcs)
}

pub(crate) fn flat_ring(p: &Project, max_chord_error: f64) -> Vec<Point> {
    let ring = p.board.edge_ring(max_chord_error);
    if ring.is_empty() {
        rectangle_points(p)
    } else {
        ring
    }
}

pub(crate) fn gerber_body(scale: f64, p: &Project) -> Result<(String, usize), String> {
    gerber_segments(scale, &segments(p))
}

/// Gerber draw operations for one closed ring, and how many draws it took.
pub(crate) fn gerber_segments(scale: f64, segs: &[EdgeSegment]) -> Result<(String, usize), String> {
    if segs.is_empty() {
        return Ok((String::new(), 0));
    }
    // The layer files declare format 4.6, so coordinates are whole millionths.
    let n = |v: f64| (v * scale * 1_000_000.0).round() as i64;
    let mut out = String::new();
    let mut ops = 0usize;
    for (i, seg) in segs.iter().enumerate() {
        match seg {
            EdgeSegment::Line { from, to } => {
                if i == 0 {
                    out.push_str(&format!("X{}Y{}D02*\n", n(from.x), n(from.y)));
                }
                out.push_str(&format!("X{}Y{}D01*\n", n(to.x), n(to.y)));
                ops += 1;
            }
            EdgeSegment::Arc { from, to, arc } => {
                if i == 0 {
                    out.push_str(&format!("X{}Y{}D02*\n", n(from.x), n(from.y)));
                }
                out.push_str("G75*\n");
                let clockwise = arc.sweep < 0.0;
                out.push_str(&format!(
                    "X{}Y{}D02*\nG0{}*\nX{}Y{}I{}J{}D01*\nG01*\n",
                    n(from.x),
                    n(from.y),
                    if clockwise { 2 } else { 3 },
                    n(to.x),
                    n(to.y),
                    n(arc.center.x - from.x),
                    n(arc.center.y - from.y),
                ));
                ops += 1;
            }
        }
    }
    Ok((out, ops))
}

pub(crate) fn write_dxf_edge(w: &mut super::DxfWriter, p: &Project) -> Result<(), String> {
    write_dxf_segments(w, segments(p))
}

/// One cut-out on the Edge layer: a circle entity, or lines and arcs.
pub(crate) fn write_dxf_cutout(w: &mut super::DxfWriter, cut: &Cutout) -> Result<(), String> {
    match cut.as_circle() {
        Some((center, radius)) => w.circle("Edge", center.x, center.y, radius),
        None => write_dxf_segments(w, cutout_segments(cut)),
    }
}

fn write_dxf_segments(w: &mut super::DxfWriter, segs: Vec<EdgeSegment>) -> Result<(), String> {
    if segs.is_empty() {
        return Ok(());
    }
    let all_lines = segs.iter().all(|s| matches!(s, EdgeSegment::Line { .. }));
    if all_lines {
        let mut points: Vec<(f64, f64)> = Vec::with_capacity(segs.len());
        for s in &segs {
            let EdgeSegment::Line { from, .. } = s else {
                return Err("edge segment kind changed".into());
            };
            points.push((from.x, from.y));
        }
        return w.polyline("Edge", &points, true);
    }
    let deg = |a: f64| {
        let mut d = a.to_degrees() % 360.0;
        if d < 0.0 {
            d += 360.0;
        }
        d
    };
    for seg in segs {
        match seg {
            EdgeSegment::Line { from, to } => {
                w.line("Edge", (from.x, from.y), (to.x, to.y))?;
            }
            EdgeSegment::Arc { arc, .. } => {
                let end_angle = arc.start_angle + arc.sweep;
                let (from, to) = if arc.sweep >= 0.0 {
                    (arc.start_angle, end_angle)
                } else {
                    (end_angle, arc.start_angle)
                };
                w.arc(
                    "Edge",
                    (arc.center.x, arc.center.y),
                    arc.radius,
                    deg(from),
                    deg(to),
                )?;
            }
        }
    }
    Ok(())
}

const DXF_EPS: f64 = 1e-4;

fn points_close(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() <= DXF_EPS && (a.y - b.y).abs() <= DXF_EPS
}

fn dxf_arc_endpoints(center: Point, radius: f64, start_deg: f64, end_deg: f64) -> (Point, Point) {
    let at = |deg: f64| {
        let rad = deg.to_radians();
        Point::new(center.x + radius * rad.cos(), center.y + radius * rad.sin())
    };
    (at(start_deg), at(end_deg))
}

#[derive(Clone)]
struct DxfRawSeg {
    a: Point,
    b: Point,
    mid: Option<Point>,
}

/// Chains Edge-layer segments into one closed loop. Valid outlines are a single
/// cycle: each vertex has degree two, so greedy extension from the first segment
/// in list order is unique.
fn chain_raw_segments(raw: &[DxfRawSeg]) -> Result<Vec<DxfRawSeg>, String> {
    if raw.is_empty() {
        return Err("edge segments do not form one closed loop".into());
    }
    let mut unused: Vec<usize> = (1..raw.len()).collect();
    let mut chain = vec![raw[0].clone()];
    while !unused.is_empty() {
        let tail = chain
            .last()
            .ok_or_else(|| "edge segments do not form one closed loop".to_string())?
            .b;
        let pos = unused
            .iter()
            .position(|&i| points_close(raw[i].a, tail) || points_close(raw[i].b, tail))
            .ok_or_else(|| "edge segments do not form one closed loop".to_string())?;
        let idx = unused.remove(pos);
        let mut seg = raw[idx].clone();
        if points_close(seg.b, tail) && !points_close(seg.a, tail) {
            std::mem::swap(&mut seg.a, &mut seg.b);
        }
        if !points_close(seg.a, tail) {
            return Err("edge segments do not form one closed loop".into());
        }
        chain.push(seg);
    }
    let first = chain
        .first()
        .ok_or_else(|| "edge segments do not form one closed loop".to_string())?
        .a;
    let last = chain
        .last()
        .ok_or_else(|| "edge segments do not form one closed loop".to_string())?
        .b;
    if !points_close(first, last) {
        return Err("edge segments do not form one closed loop".into());
    }
    Ok(chain)
}

/// Counter-clockwise sweep in degrees from `start_deg` to `end_deg`; equal angles count as one full turn.
fn dxf_arc_ccw_sweep_deg(start_deg: f64, end_deg: f64) -> f64 {
    let mut sweep_deg = (end_deg - start_deg).rem_euclid(360.0);
    if sweep_deg == 0.0 {
        sweep_deg = 360.0;
    }
    sweep_deg
}

/// Midpoint on a DXF arc along the counter-clockwise sweep from start to end.
fn dxf_arc_mid(center: Point, radius: f64, start_deg: f64, end_deg: f64) -> Option<Point> {
    let (start, end) = dxf_arc_endpoints(center, radius, start_deg, end_deg);
    let sweep = dxf_arc_ccw_sweep_deg(start_deg, end_deg).to_radians();
    let mid_angle = start_deg.to_radians() + sweep / 2.0;
    let mid = Point::new(
        center.x + radius * mid_angle.cos(),
        center.y + radius * mid_angle.sin(),
    );
    pcbcraft_geom::arc_through(start, mid, end).map(|_| mid)
}

/// How an imported outline was encoded in the drawing file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DxfOutlineSource {
    /// One closed lightweight polyline entity.
    Polyline(usize),
    /// Several Edge-layer lines and arcs chained into one loop.
    Chained,
}

type DxfOutlineImport = (DxfOutlineSource, Vec<Point>, Vec<Option<Point>>);

/// Closed board outline from DXF entities on the Edge layer: a closed polyline
/// or a single loop of lines and arcs.
pub fn dxf_import_outline(
    entities: &[super::DxfEntity],
) -> Result<Option<DxfOutlineImport>, String> {
    let candidate = |e: &super::DxfEntity| {
        matches!(
            &e.shape,
            super::DxfShape::Polyline { points, closed: true }
                if points.len() >= 3 && points.len() <= 64
        )
    };
    if let Some(index) = entities
        .iter()
        .position(|e| candidate(e) && e.layer.eq_ignore_ascii_case("edge"))
        .or_else(|| entities.iter().position(candidate))
    {
        let super::DxfShape::Polyline { points, .. } = &entities[index].shape else {
            return Err("outline candidate changed".into());
        };
        let distinct: std::collections::BTreeSet<(u64, u64)> = points
            .iter()
            .map(|q| (q.x.to_bits(), q.y.to_bits()))
            .collect();
        if distinct.len() != points.len() {
            return Err("outline vertices must be distinct".into());
        }
        return Ok(Some((
            DxfOutlineSource::Polyline(index),
            points.clone(),
            Vec::new(),
        )));
    }

    let mut raw: Vec<DxfRawSeg> = Vec::new();
    for e in entities {
        if !e.layer.eq_ignore_ascii_case("edge") {
            continue;
        }
        match &e.shape {
            super::DxfShape::Line { start, end } => {
                raw.push(DxfRawSeg {
                    a: *start,
                    b: *end,
                    mid: None,
                });
            }
            super::DxfShape::Arc {
                center,
                radius,
                start_deg,
                end_deg,
            } => {
                let (a, b) = dxf_arc_endpoints(*center, *radius, *start_deg, *end_deg);
                let mid = dxf_arc_mid(*center, *radius, *start_deg, *end_deg);
                raw.push(DxfRawSeg { a, b, mid });
            }
            _ => {}
        }
    }
    if raw.len() < 3 || raw.len() > 64 {
        return Ok(None);
    }
    let chain = chain_raw_segments(&raw)?;
    let vertices: Vec<Point> = chain.iter().map(|s| s.a).collect();
    if vertices.len() < 3 || vertices.len() > 64 {
        return Ok(None);
    }
    let distinct: std::collections::BTreeSet<(u64, u64)> = vertices
        .iter()
        .map(|q| (q.x.to_bits(), q.y.to_bits()))
        .collect();
    if distinct.len() != vertices.len() {
        return Err("outline vertices must be distinct".into());
    }
    let arcs: Vec<Option<Point>> = chain.iter().map(|s| s.mid).collect();
    Ok(Some((DxfOutlineSource::Chained, vertices, arcs)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DxfEntity, DxfShape};
    use pcbcraft_doc::{Cutout, Project};
    use std::f64::consts::{FRAC_1_SQRT_2, PI};

    #[test]
    fn default_board_outline_is_a_closed_rectangle() {
        let p = Project::default();
        let segs = segments(&p);
        assert_eq!(segs.len(), 4);
        assert!(segs.iter().all(|s| matches!(s, EdgeSegment::Line { .. })));
    }

    #[test]
    fn gerber_body_writes_arc_commands_for_rounded_corners() -> Result<(), String> {
        let mut p = Project::default();
        p.board.width = 40.0;
        p.board.height = 30.0;
        p.board.outline = Some(vec![
            Point::new(0.0, 0.0),
            Point::new(40.0, 0.0),
            Point::new(40.0, 20.0),
            Point::new(30.0, 30.0),
            Point::new(0.0, 30.0),
        ]);
        let mid = Point::new(
            30.0 + 10.0 * (PI / 4.0).cos(),
            20.0 + 10.0 * (PI / 4.0).sin(),
        );
        p.board.outline_arcs = vec![None, None, Some(mid), None, None];
        let segs = segments(&p);
        let Some(EdgeSegment::Arc { from, arc, .. }) =
            segs.iter().find(|s| matches!(s, EdgeSegment::Arc { .. }))
        else {
            return Err("rounded corner must export as an arc".into());
        };
        let n = |v: f64| (v * 1_000_000.0).round() as i64;
        let g = if arc.sweep < 0.0 { 2 } else { 3 };
        let i = n(arc.center.x - from.x);
        let j = n(arc.center.y - from.y);
        let (body, ops) = gerber_body(1.0, &p)?;
        assert!(ops >= 4, "outline must draw every edge");
        assert!(body.contains("G75*"), "rounded outline uses I/J arcs");
        assert!(
            body.contains(&format!("G0{g}*")),
            "arc sweep must pick G02 or G03: {body}"
        );
        assert!(
            body.contains(&format!("I{i}J{j}")),
            "arc must write center offset from start: {body}"
        );
        Ok(())
    }

    #[test]
    fn dxf_import_reads_a_closed_edge_polyline() -> Result<(), String> {
        let entities = vec![DxfEntity {
            layer: "Edge".into(),
            shape: DxfShape::Polyline {
                points: vec![
                    Point::new(0.0, 0.0),
                    Point::new(10.0, 0.0),
                    Point::new(10.0, 8.0),
                    Point::new(0.0, 8.0),
                ],
                closed: true,
            },
        }];
        let imported = dxf_import_outline(&entities)?.ok_or("closed polyline should import")?;
        assert!(matches!(imported.0, DxfOutlineSource::Polyline(0)));
        assert_eq!(imported.1.len(), 4);
        assert!(imported.2.is_empty());
        Ok(())
    }

    #[test]
    fn chain_raw_segments_closes_a_rectangle_from_segment_zero() -> Result<(), String> {
        let seg = |a: Point, b: Point| DxfRawSeg { a, b, mid: None };
        let p = Point::new;
        let raw = vec![
            seg(p(12.0, 0.0), p(0.0, 0.0)),
            seg(p(12.0, 0.0), p(12.0, 9.0)),
            seg(p(12.0, 9.0), p(0.0, 9.0)),
            seg(p(0.0, 9.0), p(0.0, 0.0)),
        ];
        let chained = chain_raw_segments(&raw)?;
        assert_eq!(chained.len(), 4);
        assert!(
            points_close(
                chained.first().ok_or("empty chain")?.a,
                chained.last().ok_or("empty chain")?.b
            ),
            "chained loop must close"
        );
        Ok(())
    }

    #[test]
    fn dxf_import_chains_edge_lines_into_one_loop() -> Result<(), String> {
        let line = |a: Point, b: Point| DxfEntity {
            layer: "Edge".into(),
            shape: DxfShape::Line { start: a, end: b },
        };
        let entities = vec![
            line(Point::new(0.0, 0.0), Point::new(12.0, 0.0)),
            line(Point::new(12.0, 0.0), Point::new(12.0, 9.0)),
            line(Point::new(12.0, 9.0), Point::new(0.0, 9.0)),
            line(Point::new(0.0, 9.0), Point::new(0.0, 0.0)),
        ];
        let imported = dxf_import_outline(&entities)?.ok_or("four edge lines should chain")?;
        assert_eq!(imported.0, DxfOutlineSource::Chained);
        assert_eq!(imported.1.len(), 4);
        Ok(())
    }

    #[test]
    fn dxf_import_rejects_duplicate_outline_vertices() -> Result<(), String> {
        let entities = vec![DxfEntity {
            layer: "Edge".into(),
            shape: DxfShape::Polyline {
                points: vec![
                    Point::new(0.0, 0.0),
                    Point::new(5.0, 0.0),
                    Point::new(5.0, 0.0),
                    Point::new(0.0, 5.0),
                ],
                closed: true,
            },
        }];
        match dxf_import_outline(&entities) {
            Err(msg) => {
                assert!(
                    msg.contains("distinct"),
                    "duplicate vertices must be rejected clearly: {msg}"
                );
            }
            Ok(_) => return Err("duplicate outline vertices should fail".into()),
        }
        Ok(())
    }

    #[test]
    fn dxf_import_chains_reversed_and_shuffled_edges_with_an_arc() -> Result<(), String> {
        let line = |a: Point, b: Point| DxfEntity {
            layer: "Edge".into(),
            shape: DxfShape::Line { start: a, end: b },
        };
        let p = Point::new;
        let entities = vec![
            line(p(12.0, 0.0), p(0.0, 0.0)),
            line(p(0.0, 9.0), p(9.0, 9.0)),
            DxfEntity {
                layer: "Edge".into(),
                shape: DxfShape::Arc {
                    center: p(12.0, 9.0),
                    radius: 3.0,
                    start_deg: -90.0,
                    end_deg: 180.0,
                },
            },
            line(p(12.0, 6.0), p(12.0, 0.0)),
            line(p(0.0, 0.0), p(0.0, 9.0)),
        ];
        let imported = dxf_import_outline(&entities)?.ok_or("mixed lines and arc should chain")?;
        assert_eq!(imported.0, DxfOutlineSource::Chained);
        assert_eq!(imported.1.len(), 5);
        let arc_mid = imported
            .2
            .iter()
            .filter_map(|m| *m)
            .next()
            .ok_or("arc segment should keep a midpoint")?;
        let r = 3.0 * FRAC_1_SQRT_2;
        let expect = p(12.0 + r, 9.0 + r);
        assert!(
            points_close(arc_mid, expect),
            "270 degree arc midpoint should lie on the counter-clockwise sweep, got ({}, {})",
            arc_mid.x,
            arc_mid.y
        );
        Ok(())
    }

    #[test]
    fn dxf_import_arc_under_180_degrees_midpoint_on_ccw_sweep() -> Result<(), String> {
        let center = Point::new(0.0, 0.0);
        let mid =
            dxf_arc_mid(center, 10.0, 0.0, 90.0).ok_or("quarter arc should have a midpoint")?;
        let expect = Point::new(10.0 * FRAC_1_SQRT_2, 10.0 * FRAC_1_SQRT_2);
        assert!(
            points_close(mid, expect),
            "midpoint should sit at 45 degrees on the counter-clockwise sweep"
        );
        Ok(())
    }

    #[test]
    fn start_350_end_10_midpoint_unchanged() -> Result<(), String> {
        let center = Point::new(50.0, 50.0);
        let mid = dxf_arc_mid(center, 10.0, 350.0, 10.0)
            .ok_or("small arc crossing 0 degrees should have a midpoint")?;
        let expect = Point::new(60.0, 50.0);
        assert!(
            points_close(mid, expect),
            "midpoint should sit on the counter-clockwise sweep across 0 degrees"
        );
        Ok(())
    }

    #[test]
    fn start_720_end_90_midpoint_at_45_degrees() -> Result<(), String> {
        let center = Point::new(0.0, 0.0);
        let mid =
            dxf_arc_mid(center, 10.0, 720.0, 90.0).ok_or("quarter arc should have a midpoint")?;
        let expect = Point::new(10.0 * FRAC_1_SQRT_2, 10.0 * FRAC_1_SQRT_2);
        assert!(
            points_close(mid, expect),
            "multi-turn start angles should normalise to the same quarter arc midpoint"
        );
        Ok(())
    }

    #[test]
    fn start_0_end_450_midpoint_at_45_degrees() -> Result<(), String> {
        let center = Point::new(0.0, 0.0);
        let mid =
            dxf_arc_mid(center, 10.0, 0.0, 450.0).ok_or("quarter arc should have a midpoint")?;
        let expect = Point::new(10.0 * FRAC_1_SQRT_2, 10.0 * FRAC_1_SQRT_2);
        assert!(
            points_close(mid, expect),
            "end angles past one full turn should normalise to the same quarter arc midpoint"
        );
        Ok(())
    }

    #[test]
    fn equal_start_and_end_use_a_full_turn_sweep() -> Result<(), String> {
        assert!(
            (dxf_arc_ccw_sweep_deg(90.0, 90.0) - 360.0).abs() < 1e-9,
            "equal start and end angles should sweep a full turn counter-clockwise"
        );
        Ok(())
    }

    #[test]
    fn equal_start_and_end_midpoint_is_none() -> Result<(), String> {
        let center = Point::new(0.0, 0.0);
        assert!(
            dxf_arc_mid(center, 10.0, 90.0, 90.0).is_none(),
            "coincident arc endpoints with an antipodal midpoint are not a real arc"
        );
        Ok(())
    }

    #[test]
    fn a_path_cutout_keeps_true_arcs_in_edge_segments() -> Result<(), String> {
        let center = Point::new(15.0, 15.0);
        let radius = 5.0;
        let at = |x: f64, y: f64| Point::new(center.x + x, center.y + y);
        let m = radius * FRAC_1_SQRT_2;
        let cut = Cutout::path(
            1,
            vec![
                at(radius, 0.0),
                at(0.0, radius),
                at(-radius, 0.0),
                at(0.0, -radius),
            ],
            vec![
                Some(at(m, m)),
                Some(at(-m, m)),
                Some(at(-m, -m)),
                Some(at(m, -m)),
            ],
        );
        let segs = cutout_segments(&cut);
        assert_eq!(segs.len(), 4);
        assert!(
            segs.iter().all(|s| matches!(s, EdgeSegment::Arc { .. })),
            "each quarter arc should export as a true arc"
        );
        Ok(())
    }
}
