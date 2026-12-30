//! Sharp track joints and shallow rectangular pad joins for the acute angle check.
//!
//! # Rules
//! - Straight `Track` segments only; arc tracks are skipped here.
//! - Endpoints within `NODE_MERGE_MM` merge; collinear joints never report.
//! - One finding per track pair at a junction; one per track and footprint for
//!   pad joins, naming every shallow pad. Width-only overlap and a full crossing
//!   through a pad are not checked.
//!
//! # Dependencies
//! - crates/doc/src/lib.rs
//! - crates/geom
use super::{Finding, FindingMarkers, inside};
use pcbcraft_doc::{Id, Pad, Project, Track};
use pcbcraft_geom::{Point, point_segment};
use std::collections::{BTreeMap, BTreeSet};

/// Track ends closer than this are the same junction, in millimetres.
const NODE_MERGE_MM: f64 = 1e-6;
/// Corners at or above this internal angle pass, in degrees.
const MIN_INTERNAL_ANGLE_DEG: f64 = 90.0;
/// Rectangular pad entries within this many degrees of perpendicular pass.
const NEAR_PERP_PAD_SLACK_DEG: f64 = 1.0;
/// Points within this distance of a pad outline edge count as on the pad.
const PAD_EDGE_TOUCH_MM: f64 = 1e-3;
struct Node {
    at: Point,
    /// Indices into the layer track slice.
    tracks: Vec<(usize, bool)>,
}

fn node_index(nodes: &mut Vec<Node>, at: Point) -> usize {
    if let Some(i) = nodes
        .iter()
        .position(|n| n.at.distance(at) <= NODE_MERGE_MM)
    {
        return i;
    }
    nodes.push(Node { at, tracks: vec![] });
    nodes.len() - 1
}

fn direction_from(node_at: Point, other: Point) -> (f64, f64, f64) {
    let dx = other.x - node_at.x;
    let dy = other.y - node_at.y;
    let len = dx.hypot(dy);
    if len <= NODE_MERGE_MM {
        return (0.0, 0.0, 0.0);
    }
    (dx / len, dy / len, len)
}

fn angle_between_deg(ax: f64, ay: f64, bx: f64, by: f64) -> Option<f64> {
    let cross = ax * by - ay * bx;
    if cross.abs() <= 1e-12 && ax * bx + ay * by < 0.0 {
        return None;
    }
    let between = (ax * bx + ay * by).clamp(-1.0, 1.0).acos().to_degrees();
    Some(between)
}

/// True when track half-width along the pad edge reaches the vertex the track
/// leans toward, so centreline-only geometry would falsely flag a join.
fn track_width_covers_lean_vertex(
    hit: Point,
    v0: Point,
    v1: Point,
    dx: f64,
    dy: f64,
    angle_deg: f64,
    half_width: f64,
) -> bool {
    let tol = PAD_EDGE_TOUCH_MM;
    let to_v0x = v0.x - hit.x;
    let to_v0y = v0.y - hit.y;
    let to_v1x = v1.x - hit.x;
    let to_v1y = v1.y - hit.y;
    let lean_v = if dx * to_v1x + dy * to_v1y > dx * to_v0x + dy * to_v0y {
        v1
    } else {
        v0
    };
    let dist = hit.distance(lean_v);
    let sin_a = angle_deg.to_radians().sin();
    if sin_a <= 1e-9 {
        return false;
    }
    dist <= half_width / sin_a + tol
}

/// Interior corner where a track meets a sharp rectangular pad edge, in degrees.
///
/// Uses `a.min(180.0 - a)` between the track direction and the edge tangent so
/// outline winding cannot flip a shallow join to an obtuse reading.
fn rect_pad_join_corner_deg(ax: f64, ay: f64, tx: f64, ty: f64) -> Option<f64> {
    let a = angle_between_deg(ax, ay, tx, ty)?;
    Some(a.min(180.0 - a))
}

fn is_sharp_rect_pad(pad: &Pad) -> bool {
    let Some(g) = pad.geometry.as_ref() else {
        return false;
    };
    g.shape == "rect" && g.roundrect_ratio.unwrap_or(0.0) <= 1e-9
}

fn pad_outline_world(footprint: &pcbcraft_doc::Footprint, pad: &Pad) -> Vec<Point> {
    pad.outline_points()
        .into_iter()
        .map(|local| footprint.place(local))
        .collect()
}

fn on_outline_boundary(point: Point, outline: &[Point], tol: f64) -> bool {
    for i in 0..outline.len().saturating_sub(1) {
        if point_segment(point, outline[i], outline[i + 1]) <= tol {
            return true;
        }
    }
    false
}

fn in_or_on_pad(point: Point, outline: &[Point]) -> bool {
    inside(point, outline) || on_outline_boundary(point, outline, PAD_EDGE_TOUCH_MM)
}

fn segment_cross_t(a: Point, b: Point, c: Point, d: Point, pad_end_on_edge: bool) -> Option<f64> {
    let rx = b.x - a.x;
    let ry = b.y - a.y;
    let sx = d.x - c.x;
    let sy = d.y - c.y;
    let denom = rx * sy - ry * sx;
    if denom.abs() <= 1e-15 {
        return None;
    }
    let t = ((c.x - a.x) * sy - (c.y - a.y) * sx) / denom;
    let u = ((c.x - a.x) * ry - (c.y - a.y) * rx) / denom;
    let t_max = if pad_end_on_edge {
        let edge_len = sx.hypot(sy);
        1.0 + PAD_EDGE_TOUCH_MM * edge_len / denom.abs()
    } else {
        1.0
    };
    if (0.0..=t_max).contains(&t) && (0.0..=1.0).contains(&u) {
        Some(t)
    } else {
        None
    }
}

fn entry_on_rect_pad(
    from_outside: Point,
    pad_end: Point,
    outline: &[Point],
) -> Option<(Point, usize)> {
    if outline.len() < 2 || inside(from_outside, outline) {
        return None;
    }
    if !in_or_on_pad(pad_end, outline) {
        return None;
    }
    let pad_end_on_edge = on_outline_boundary(pad_end, outline, PAD_EDGE_TOUCH_MM);
    let track_len = pad_end.distance(from_outside);
    if track_len <= NODE_MERGE_MM {
        return None;
    }
    let mut best: Option<(f64, Point, usize)> = None;
    for i in 0..outline.len().saturating_sub(1) {
        let c = outline[i];
        let d = outline[i + 1];
        let Some(t) = segment_cross_t(from_outside, pad_end, c, d, pad_end_on_edge) else {
            continue;
        };
        if t <= NODE_MERGE_MM {
            continue;
        }
        let hit = Point::new(
            from_outside.x + t * (pad_end.x - from_outside.x),
            from_outside.y + t * (pad_end.y - from_outside.y),
        );
        let replace = best.as_ref().is_none_or(|(bt, _, _)| t < *bt);
        if replace {
            best = Some((t, hit, i));
        }
    }
    best.map(|(_, hit, edge)| (hit, edge))
}

/// Unit vector along the pad outline edge from `v0` toward `v1`.
fn edge_unit_tangent(v0: Point, v1: Point) -> Option<(f64, f64)> {
    let dx = v1.x - v0.x;
    let dy = v1.y - v0.y;
    let len = dx.hypot(dy);
    if len <= NODE_MERGE_MM {
        return None;
    }
    Some((dx / len, dy / len))
}

/// Component reference and pad number, such as `U1.1`, for findings text.
fn footprint_pad_reference(
    project: &Project,
    footprint: &pcbcraft_doc::Footprint,
    pad: &Pad,
) -> String {
    match project.component(footprint.component) {
        Some(c) => format!("{}.{}", c.reference, pad.number),
        None => format!("{}.{}", footprint.id, pad.number),
    }
}

struct RectPadJoinAccum {
    net_name: String,
    track_id: Id,
    footprint_id: Id,
    limit: f64,
    seen_pad: BTreeSet<usize>,
    pads: Vec<(String, Point, f64)>,
}

/// Join two or more short phrases for findings text: "a and b", or "a, b, and c".
fn join_natural_language(parts: &[String]) -> String {
    match parts.len() {
        0 => String::new(),
        1 => parts[0].clone(),
        2 => format!("{} and {}", parts[0], parts[1]),
        _ => {
            let (head, tail) = parts.split_at(parts.len() - 1);
            format!("{}, and {}", head.join(", "), tail[0])
        }
    }
}

fn pad_meet_detail(pad_ref: &str, hit: Point, angle: f64) -> String {
    format!(
        "{} at ({:.3}, {:.3}) with a {:.1}° corner",
        pad_ref, hit.x, hit.y, angle
    )
}

/// One clause per distinct pad reference; repeated numbers keep one reference label.
fn pad_meet_clauses(pads: &[(String, Point, f64)]) -> Vec<String> {
    let mut groups: Vec<(String, Vec<(Point, f64)>)> = Vec::new();
    for (pad_ref, hit, angle) in pads {
        if let Some((_reference, hits)) = groups.iter_mut().find(|(r, _)| r == pad_ref) {
            hits.push((*hit, *angle));
        } else {
            groups.push((pad_ref.clone(), vec![(*hit, *angle)]));
        }
    }
    groups
        .into_iter()
        .map(|(pad_ref, hits)| {
            if hits.len() == 1 {
                let (hit, angle) = hits[0];
                pad_meet_detail(&pad_ref, hit, angle)
            } else {
                let mut parts: Vec<String> = Vec::with_capacity(hits.len());
                for (i, (hit, angle)) in hits.iter().enumerate() {
                    if i == 0 {
                        parts.push(pad_meet_detail(&pad_ref, *hit, *angle));
                    } else {
                        parts.push(format!(
                            "at ({:.3}, {:.3}) with a {:.1}° corner",
                            hit.x, hit.y, angle
                        ));
                    }
                }
                join_natural_language(&parts)
            }
        })
        .collect()
}

fn format_rect_pad_join_message(acc: &RectPadJoinAccum) -> String {
    if acc.pads.len() == 1 {
        let (pad_ref, hit, angle) = &acc.pads[0];
        format!(
            "{}: track {} meets {} at ({:.3}, {:.3}) with a {:.1}° corner; at least {:.0}° is easier to etch; route into the pad perpendicular to its edge",
            acc.net_name, acc.track_id, pad_ref, hit.x, hit.y, angle, acc.limit,
        )
    } else {
        let joined = join_natural_language(&pad_meet_clauses(&acc.pads));
        format!(
            "{}: track {} meets {}; at least {:.0}° is easier to etch; route into each pad perpendicular to its edge",
            acc.net_name, acc.track_id, joined, acc.limit,
        )
    }
}

fn acute_rect_pad_findings(project: &Project) -> Vec<Finding> {
    let mut grouped: BTreeMap<(Id, Id), RectPadJoinAccum> = BTreeMap::new();
    for layer in project.copper_layers() {
        for track in project
            .board
            .tracks
            .iter()
            .filter(|t| t.layer == layer && t.arc.is_none())
        {
            for &(end, other) in &[(track.start, track.end), (track.end, track.start)] {
                let (dx, dy, len) = direction_from(end, other);
                if len <= NODE_MERGE_MM {
                    continue;
                }
                for footprint in &project.board.footprints {
                    for (pad_index, pad) in footprint.pads.iter().enumerate() {
                        if pad.net != Some(track.net) || !is_sharp_rect_pad(pad) {
                            continue;
                        }
                        if !project.pad_on_copper(footprint, pad, layer) {
                            continue;
                        }
                        let outline = pad_outline_world(footprint, pad);
                        let Some((hit, edge)) = entry_on_rect_pad(other, end, &outline) else {
                            continue;
                        };
                        let v0 = outline[edge];
                        let v1 = outline[edge + 1];
                        let half_width = track.width / 2.0;
                        let Some((ex, ey)) = edge_unit_tangent(v0, v1) else {
                            continue;
                        };
                        let Some(angle) = rect_pad_join_corner_deg(dx, dy, ex, ey) else {
                            continue;
                        };
                        let limit = MIN_INTERNAL_ANGLE_DEG - NEAR_PERP_PAD_SLACK_DEG;
                        if angle + 1e-6 >= limit {
                            continue;
                        }
                        if track_width_covers_lean_vertex(hit, v0, v1, dx, dy, angle, half_width) {
                            continue;
                        }
                        let pad_ref = footprint_pad_reference(project, footprint, pad);
                        let key = (track.id, footprint.id);
                        let entry = grouped.entry(key).or_insert_with(|| RectPadJoinAccum {
                            net_name: project.net_name(track.net).to_string(),
                            track_id: track.id,
                            footprint_id: footprint.id,
                            limit,
                            seen_pad: BTreeSet::new(),
                            pads: vec![],
                        });
                        if !entry.seen_pad.insert(pad_index) {
                            continue;
                        }
                        entry.pads.push((pad_ref, hit, angle));
                    }
                }
            }
        }
    }
    grouped
        .into_values()
        .map(|acc| Finding {
            code: "acute_angle",
            severity: project.rule_severity("acute_angle", "warning"),
            message: format_rect_pad_join_message(&acc),
            objects: vec![acc.track_id, acc.footprint_id],
            hint: None,
            markers: FindingMarkers::default(),
        })
        .collect()
}

/// `acute_angle` findings for track joints and shallow rectangular pad entries.
///
/// Severity is `project.rule_severity("acute_angle", "warning")`.
pub(crate) fn acute_angle_findings(project: &Project) -> Vec<Finding> {
    let mut result = vec![];
    let mut seen: BTreeSet<(Id, Id)> = BTreeSet::new();
    for layer in project.copper_layers() {
        let tracks: Vec<&Track> = project
            .board
            .tracks
            .iter()
            .filter(|t| t.layer == layer && t.arc.is_none())
            .collect();
        let mut by_net: BTreeSet<Id> = BTreeSet::new();
        for t in &tracks {
            by_net.insert(t.net);
        }
        for net in by_net {
            let net_tracks: Vec<&Track> = tracks.iter().copied().filter(|t| t.net == net).collect();
            let mut nodes: Vec<Node> = vec![];
            for (i, track) in net_tracks.iter().enumerate() {
                let a = node_index(&mut nodes, track.start);
                let b = node_index(&mut nodes, track.end);
                nodes[a].tracks.push((i, true));
                if a != b {
                    nodes[b].tracks.push((i, false));
                }
            }
            for node in &nodes {
                if node.tracks.len() < 2 {
                    continue;
                }
                let dirs: Vec<(usize, f64, f64)> = node
                    .tracks
                    .iter()
                    .filter_map(|(i, at_start)| {
                        let track = net_tracks[*i];
                        let other = if *at_start { track.end } else { track.start };
                        let (dx, dy, len) = direction_from(node.at, other);
                        (len > NODE_MERGE_MM).then_some((*i, dx, dy))
                    })
                    .collect();
                for a in 0..dirs.len() {
                    for b in a + 1..dirs.len() {
                        let (ia, ax, ay) = dirs[a];
                        let (ib, bx, by) = dirs[b];
                        let Some(angle) = angle_between_deg(ax, ay, bx, by) else {
                            continue;
                        };
                        if angle + 1e-6 >= MIN_INTERNAL_ANGLE_DEG {
                            continue;
                        }
                        let id_a = net_tracks[ia].id;
                        let id_b = net_tracks[ib].id;
                        let key = if id_a <= id_b {
                            (id_a, id_b)
                        } else {
                            (id_b, id_a)
                        };
                        if !seen.insert(key) {
                            continue;
                        }
                        result.push(Finding {
                            code: "acute_angle",
                            severity: project.rule_severity("acute_angle", "warning"),
                            message: format!(
                                "{}: tracks {} and {} meet at ({:.3}, {:.3}) with a {:.1}° corner; at least {:.0}° is easier to etch; try track.round_corners",
                                project.net_name(net),
                                id_a,
                                id_b,
                                node.at.x,
                                node.at.y,
                                angle,
                                MIN_INTERNAL_ANGLE_DEG,
                            ),
                            objects: vec![id_a, id_b],
                            hint: None,
                            markers: FindingMarkers::default(),
                        });
                    }
                }
            }
        }
    }
    result.extend(acute_rect_pad_findings(project));
    result
}

#[cfg(test)]
mod tests {
    use super::super::Finding;
    use super::super::drc;
    use super::pad_outline_world;
    use super::{RectPadJoinAccum, format_rect_pad_join_message};
    use pcbcraft_doc::{Footprint, Id, Layer, Net, Pad, Project, Track, component_template};
    use pcbcraft_geom::Point;
    use pcbcraft_library::{Drill, FootprintPad};
    use std::collections::BTreeSet;

    fn track(p: &mut Project, id: Id, a: Point, b: Point) {
        track_on_layer(p, id, a, b, Layer::Front);
    }

    fn track_on_layer(p: &mut Project, id: Id, a: Point, b: Point, layer: Layer) {
        p.board.tracks.push(Track {
            id,
            net: 1,
            start: a,
            end: b,
            width: 0.25,
            layer,
            arc: None,
            preserved: Default::default(),
        });
    }

    fn rect_pad_geom(number: &str, shape: &str, roundrect_ratio: Option<f64>) -> FootprintPad {
        rect_pad_geom_sized(number, shape, roundrect_ratio, Point::new(2.0, 2.0))
    }

    fn pad_diameter(geom: &FootprintPad) -> f64 {
        geom.size.x.min(geom.size.y)
    }

    fn rect_pad_geom_sized(
        number: &str,
        shape: &str,
        roundrect_ratio: Option<f64>,
        size: Point,
    ) -> FootprintPad {
        FootprintPad {
            number: number.into(),
            shape: shape.into(),
            pad_type: "smd".into(),
            position: Point::default(),
            rotation: 0.0,
            size,
            layers: vec!["F.Cu".into()],
            drill: None,
            roundrect_ratio,
            chamfer: None,
            polygon: vec![],
            raw_source: String::new(),
        }
    }

    fn rect_pad_at(p: &mut Project, fp_id: Id, at: Point) -> Result<(), String> {
        let comp_id = fp_id - 10;
        let mut component =
            component_template("resistor", comp_id, "U1".into(), at).ok_or("component template")?;
        component.pins.truncate(1);
        component.pins[0].net = Some(1);
        let geometry = rect_pad_geom("1", "rect", None);
        component.library_footprint = Some(pcbcraft_doc::LibraryFootprint {
            library: "test".into(),
            definition: pcbcraft_library::FootprintDefinition {
                name: "pad".into(),
                pads: vec![geometry.clone()],
                ..Default::default()
            },
        });
        p.components.push(component);
        p.board.footprints.push(Footprint {
            preserved: pcbcraft_doc::PreservedSource::default(),
            id: fp_id,
            component: comp_id,
            position: at,
            rotation: 0.0,
            locked: None,
            side: None,
            pads: vec![Pad {
                number: "1".into(),
                offset: Point::default(),
                diameter: pad_diameter(&geometry),
                net: Some(1),
                geometry: Some(geometry),
                castellated: Default::default(),
            }],
        });
        Ok(())
    }

    fn rect_pad_with_options(
        p: &mut Project,
        fp_id: Id,
        at: Point,
        rotation: f64,
        side: Option<Layer>,
        pads: &[(String, Point, FootprintPad)],
    ) -> Result<(), String> {
        let comp_id = fp_id - 10;
        let mut component = component_template("resistor", comp_id, format!("U{fp_id}"), at)
            .ok_or("component template")?;
        let pin_seed = component
            .pins
            .first()
            .cloned()
            .ok_or("component template pins")?;
        while component.pins.len() < pads.len() {
            component.pins.push(pin_seed.clone());
        }
        component.pins.truncate(pads.len());
        for (i, pin) in component.pins.iter_mut().enumerate() {
            pin.net = Some(1);
            pin.number = pads[i].0.clone();
        }
        let fp_defs: Vec<FootprintPad> = pads
            .iter()
            .map(|(num, offset, g)| {
                let mut pad = g.clone();
                pad.number = num.clone();
                pad.position = *offset;
                pad
            })
            .collect();
        component.library_footprint = Some(pcbcraft_doc::LibraryFootprint {
            library: "test".into(),
            definition: pcbcraft_library::FootprintDefinition {
                name: "pad".into(),
                pads: fp_defs,
                ..Default::default()
            },
        });
        p.components.push(component);
        let doc_pads: Vec<Pad> = pads
            .iter()
            .map(|(num, offset, geom)| {
                let mut g = geom.clone();
                g.number = num.clone();
                g.position = *offset;
                Pad {
                    number: num.clone(),
                    offset: *offset,
                    diameter: pad_diameter(&g),
                    net: Some(1),
                    geometry: Some(g),
                    castellated: Default::default(),
                }
            })
            .collect();
        p.board.footprints.push(Footprint {
            preserved: pcbcraft_doc::PreservedSource::default(),
            id: fp_id,
            component: comp_id,
            position: at,
            rotation,
            locked: None,
            side,
            pads: doc_pads,
        });
        Ok(())
    }

    fn acute(p: &Project) -> Vec<Finding> {
        drc(p)
            .into_iter()
            .filter(|f| f.code == "acute_angle")
            .collect()
    }

    #[test]
    fn ninety_degree_corner_does_not_report_acute_angle() -> Result<(), String> {
        let mut p = Project::default();
        p.nets.push(Net {
            id: 1,
            name: "sig".into(),
            ..Default::default()
        });
        track(&mut p, 10, Point::new(0.0, 0.0), Point::new(10.0, 0.0));
        track(&mut p, 11, Point::new(10.0, 0.0), Point::new(10.0, 10.0));
        p.validate()?;
        assert!(acute(&p).is_empty());
        Ok(())
    }

    #[test]
    fn mitred_corner_passes() -> Result<(), String> {
        let mut p = Project::default();
        p.nets.push(Net {
            id: 1,
            name: "sig".into(),
            ..Default::default()
        });
        track(&mut p, 10, Point::new(0.0, 0.0), Point::new(9.0, 0.0));
        track(&mut p, 11, Point::new(9.0, 0.0), Point::new(10.0, 1.0));
        track(&mut p, 12, Point::new(10.0, 1.0), Point::new(10.0, 11.0));
        p.validate()?;
        assert!(acute(&p).is_empty());
        Ok(())
    }

    #[test]
    fn sixty_degree_join_is_reported() -> Result<(), String> {
        let mut p = Project::default();
        p.nets.push(Net {
            id: 1,
            name: "sig".into(),
            ..Default::default()
        });
        track(&mut p, 20, Point::new(0.0, 0.0), Point::new(10.0, 0.0));
        track(
            &mut p,
            21,
            Point::new(10.0, 0.0),
            Point::new(5.0, 5.0 * 3.0_f64.sqrt()),
        );
        p.validate()?;
        let found = acute(&p);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].objects, vec![20, 21]);
        assert!(found[0].message.contains("60.0°") || found[0].message.contains("60.0"));
        assert!(
            found[0].message.contains("track.round_corners"),
            "track joints name the round_corners command: {}",
            found[0].message
        );
        Ok(())
    }

    #[test]
    fn collinear_joint_does_not_report_acute_angle() -> Result<(), String> {
        let mut p = Project::default();
        p.nets.push(Net {
            id: 1,
            name: "sig".into(),
            ..Default::default()
        });
        track(&mut p, 30, Point::new(0.0, 0.0), Point::new(10.0, 0.0));
        track(&mut p, 31, Point::new(10.0, 0.0), Point::new(20.0, 0.0));
        p.validate()?;
        assert!(acute(&p).is_empty());
        Ok(())
    }

    #[test]
    fn shallow_rect_pad_join_is_reported() -> Result<(), String> {
        let mut p = Project::default();
        p.nets.push(Net {
            id: 1,
            name: "sig".into(),
            ..Default::default()
        });
        rect_pad_at(&mut p, 40, Point::new(10.0, 10.0))?;
        track(&mut p, 50, Point::new(0.0, 5.0), Point::new(10.0, 10.0));
        p.validate()?;
        let found = acute(&p);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].objects, vec![50, 40]);
        assert!(found[0].message.contains("track 50"));
        assert!(
            found[0].message.contains('°'),
            "the finding names the measured angle: {}",
            found[0].message
        );
        assert!(
            found[0].message.contains("perpendicular to its edge"),
            "pad joins steer routing, not round_corners: {}",
            found[0].message
        );
        assert!(
            found[0].message.contains("U1.1"),
            "the finding names the part and pad, not a footprint id: {}",
            found[0].message
        );
        Ok(())
    }

    #[test]
    fn shallow_rect_pad_join_other_lean_is_reported() -> Result<(), String> {
        let mut p = Project::default();
        p.nets.push(Net {
            id: 1,
            name: "sig".into(),
            ..Default::default()
        });
        rect_pad_at(&mut p, 40, Point::new(10.0, 10.0))?;
        track(&mut p, 51, Point::new(0.0, 15.0), Point::new(10.0, 10.0));
        p.validate()?;
        let found = acute(&p);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].objects, vec![51, 40]);
        Ok(())
    }

    #[test]
    fn perpendicular_rect_pad_join_passes() -> Result<(), String> {
        let mut p = Project::default();
        p.nets.push(Net {
            id: 1,
            name: "sig".into(),
            ..Default::default()
        });
        rect_pad_at(&mut p, 40, Point::new(10.0, 10.0))?;
        track(&mut p, 50, Point::new(0.0, 10.0), Point::new(10.0, 10.0));
        p.validate()?;
        assert!(acute(&p).is_empty());
        Ok(())
    }

    #[test]
    fn perpendicular_rect_pad_join_from_other_side_passes() -> Result<(), String> {
        let mut p = Project::default();
        p.nets.push(Net {
            id: 1,
            name: "sig".into(),
            ..Default::default()
        });
        rect_pad_at(&mut p, 40, Point::new(10.0, 10.0))?;
        track(&mut p, 52, Point::new(20.0, 10.0), Point::new(10.0, 10.0));
        p.validate()?;
        assert!(acute(&p).is_empty());
        Ok(())
    }

    #[test]
    fn near_perpendicular_rect_pad_join_passes() -> Result<(), String> {
        let mut p = Project::default();
        p.nets.push(Net {
            id: 1,
            name: "sig".into(),
            ..Default::default()
        });
        rect_pad_at(&mut p, 40, Point::new(10.0, 10.0))?;
        let one_deg = 1.0_f64.to_radians();
        track(
            &mut p,
            50,
            Point::new(0.0, 10.0),
            Point::new(10.0, 10.0 - 10.0 * one_deg.tan()),
        );
        p.validate()?;
        assert!(acute(&p).is_empty());
        Ok(())
    }

    #[test]
    fn near_perpendicular_rect_pad_join_other_lean_passes() -> Result<(), String> {
        let mut p = Project::default();
        p.nets.push(Net {
            id: 1,
            name: "sig".into(),
            ..Default::default()
        });
        rect_pad_at(&mut p, 40, Point::new(10.0, 10.0))?;
        let one_deg = 1.0_f64.to_radians();
        track(
            &mut p,
            53,
            Point::new(0.0, 10.0),
            Point::new(10.0, 10.0 + 10.0 * one_deg.tan()),
        );
        p.validate()?;
        assert!(acute(&p).is_empty());
        Ok(())
    }

    #[test]
    fn shallow_rect_pad_join_on_each_pad_edge_is_reported() -> Result<(), String> {
        let cases = [
            (Point::new(-1.0, 0.0), Point::new(-8.0, 2.0), 60u64),
            (Point::new(1.0, 0.0), Point::new(8.0, 2.0), 61),
            (Point::new(0.0, -1.0), Point::new(2.0, -8.0), 62),
            (Point::new(0.0, 1.0), Point::new(2.0, 8.0), 63),
        ];
        for (edge_end, from_outside, track_id) in cases {
            let mut p = Project::default();
            p.nets.push(Net {
                id: 1,
                name: "sig".into(),
                ..Default::default()
            });
            rect_pad_at(&mut p, 40, Point::default())?;
            track(&mut p, track_id, from_outside, edge_end);
            p.validate()?;
            let found = acute(&p);
            assert_eq!(
                found.len(),
                1,
                "edge {:?} should report a shallow join",
                edge_end
            );
        }
        Ok(())
    }

    #[test]
    fn just_past_near_perpendicular_pad_slack_is_reported() -> Result<(), String> {
        let mut p = Project::default();
        p.nets.push(Net {
            id: 1,
            name: "sig".into(),
            ..Default::default()
        });
        rect_pad_at(&mut p, 40, Point::default())?;
        let two_deg = 2.0_f64.to_radians();
        let run = 9.0;
        track(
            &mut p,
            70,
            Point::new(-10.0, 0.0),
            Point::new(-1.0, run * two_deg.tan()),
        );
        p.validate()?;
        let found = acute(&p);
        assert_eq!(found.len(), 1);
        assert!(
            found[0].message.contains("88.0°") || found[0].message.contains("88.0"),
            "the measured corner is pinned just inside the pad slack: {}",
            found[0].message
        );
        Ok(())
    }

    #[test]
    fn excluding_one_track_footprint_join_does_not_hide_a_second_pad() -> Result<(), String> {
        let mut p = Project::default();
        p.nets.push(Net {
            id: 1,
            name: "sig".into(),
            ..Default::default()
        });
        let g1 = rect_pad_geom("1", "rect", None);
        let g2 = rect_pad_geom("2", "rect", None);
        rect_pad_with_options(
            &mut p,
            40,
            Point::default(),
            0.0,
            None,
            &[
                ("1".into(), Point::new(-3.0, 0.0), g1),
                ("2".into(), Point::new(3.0, 0.0), g2),
            ],
        )?;
        track(&mut p, 80, Point::new(-4.0, 0.5), Point::new(4.0, -0.5));
        p.validate()?;
        let found = acute(&p);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].objects, vec![80, 40]);
        assert!(
            found[0].message.contains("U40.1"),
            "both pads must be named in one finding: {}",
            found[0].message
        );
        assert!(
            found[0].message.contains("U40.2"),
            "both pads must be named in one finding: {}",
            found[0].message
        );
        p.rule_exclusions.insert("acute_angle".into(), vec![80, 40]);
        assert!(
            acute(&p).is_empty(),
            "excluding the track and footprint must silence the combined join"
        );
        Ok(())
    }

    #[test]
    fn pad_messages_include_coordinates_and_angles() -> Result<(), String> {
        let mut p = Project::default();
        p.nets.push(Net {
            id: 1,
            name: "sig".into(),
            ..Default::default()
        });
        let g1 = rect_pad_geom("1", "rect", None);
        let g2 = rect_pad_geom("2", "rect", None);
        rect_pad_with_options(
            &mut p,
            40,
            Point::default(),
            0.0,
            None,
            &[
                ("1".into(), Point::new(-3.0, 0.0), g1),
                ("2".into(), Point::new(3.0, 0.0), g2),
            ],
        )?;
        track(&mut p, 80, Point::new(-4.0, 0.5), Point::new(4.0, -0.5));
        p.validate()?;
        let found = acute(&p);
        assert_eq!(found.len(), 1);
        let msg = &found[0].message;
        assert!(
            !msg.contains("shallow corners"),
            "multi-pad joins name each hit: {msg}"
        );
        assert!(
            msg.contains("U40.1 at (") && msg.contains("U40.2 at ("),
            "each pad keeps coordinates and angle text: {msg}"
        );
        assert!(
            msg.contains('°'),
            "each pad names its measured angle: {msg}"
        );
        Ok(())
    }

    #[test]
    fn duplicate_pad_names_are_deduplicated() -> Result<(), String> {
        let mut p = Project::default();
        p.nets.push(Net {
            id: 1,
            name: "sig".into(),
            ..Default::default()
        });
        let g1 = rect_pad_geom("1", "rect", None);
        let g2 = rect_pad_geom("2", "rect", None);
        rect_pad_with_options(
            &mut p,
            40,
            Point::default(),
            0.0,
            None,
            &[
                ("1".into(), Point::new(-3.0, 0.0), g1),
                ("2".into(), Point::new(3.0, 0.0), g2),
            ],
        )?;
        track(&mut p, 80, Point::new(-4.0, 0.5), Point::new(4.0, -0.5));
        p.validate()?;
        let fp = p
            .board
            .footprints
            .iter_mut()
            .find(|f| f.id == 40)
            .ok_or("footprint")?;
        for pad in &mut fp.pads {
            pad.number = "1".into();
            if let Some(g) = &mut pad.geometry {
                g.number = "1".into();
            }
        }
        let found = acute(&p);
        assert_eq!(found.len(), 1);
        let msg = &found[0].message;
        assert!(
            !msg.contains("U40.1 and U40.1"),
            "the same pad number is named once: {msg}"
        );
        assert_eq!(
            msg.matches("U40.1").count(),
            1,
            "the reference label appears once: {msg}"
        );
        Ok(())
    }

    #[test]
    fn multiple_pad_names_use_comma_separation() -> Result<(), String> {
        let acc = RectPadJoinAccum {
            net_name: "sig".into(),
            track_id: 80,
            footprint_id: 40,
            limit: 89.0,
            seen_pad: BTreeSet::new(),
            pads: vec![
                ("U40.1".into(), Point::new(-2.0, 0.25), 82.9),
                ("U40.2".into(), Point::new(0.0, 0.0), 82.9),
                ("U40.3".into(), Point::new(2.0, -0.25), 82.9),
            ],
        };
        let msg = format_rect_pad_join_message(&acc);
        assert!(
            msg.contains("U40.1 at (")
                && msg.contains("U40.2 at (")
                && msg.contains(", and U40.3 at ("),
            "three pads use commas, not chained and: {msg}"
        );
        Ok(())
    }

    #[test]
    fn roundrect_and_circle_pad_joins_are_not_reported() -> Result<(), String> {
        let mut p = Project::default();
        p.nets.push(Net {
            id: 1,
            name: "sig".into(),
            ..Default::default()
        });
        let roundrect = rect_pad_geom("1", "roundrect", Some(0.25));
        let circle = rect_pad_geom_sized("1", "circle", None, Point::new(4.0, 4.0));
        rect_pad_with_options(
            &mut p,
            40,
            Point::new(0.0, 0.0),
            0.0,
            None,
            &[("1".into(), Point::new(-4.0, 0.0), roundrect)],
        )?;
        rect_pad_with_options(
            &mut p,
            41,
            Point::new(10.0, 0.0),
            0.0,
            None,
            &[("1".into(), Point::default(), circle)],
        )?;
        track(&mut p, 90, Point::new(-10.0, 3.0), Point::new(-5.0, 0.0));
        p.board.tracks.push(Track {
            id: 91,
            net: 1,
            start: Point::new(2.0, 0.5),
            end: Point::new(10.0, 0.5),
            width: 0.05,
            layer: Layer::Front,
            arc: None,
            preserved: Default::default(),
        });
        p.validate()?;
        assert!(acute(&p).is_empty());
        Ok(())
    }

    fn footprint_local_to_world(footprint_at: Point, footprint_deg: f64, local: Point) -> Point {
        pcbcraft_doc::place_local(footprint_at, footprint_deg, local)
    }

    #[test]
    fn pad_outline_world_follows_footprint_place() -> Result<(), String> {
        let mut p = Project::default();
        p.nets.push(Net {
            id: 1,
            name: "sig".into(),
            ..Default::default()
        });
        let g = rect_pad_geom_sized("1", "rect", None, Point::new(4.0, 2.0));
        rect_pad_with_options(
            &mut p,
            40,
            Point::new(5.0, -3.0),
            45.0,
            None,
            &[("1".into(), Point::new(1.0, 2.0), g)],
        )?;
        let footprint = p.board.footprints.first().ok_or("no footprint")?;
        let pad = footprint.pads.first().ok_or("no pad")?;
        let outline = pad_outline_world(footprint, pad);
        for local in pad.outline_points() {
            let want = footprint.place(local);
            assert!(
                outline
                    .iter()
                    .any(|p| (p.x - want.x).abs() < 1e-9 && (p.y - want.y).abs() < 1e-9),
                "outline missing {want:?} from local {local:?}"
            );
        }
        Ok(())
    }

    #[test]
    fn shallow_rect_pad_join_on_rotated_footprint_is_reported() -> Result<(), String> {
        let mut p = Project::default();
        p.nets.push(Net {
            id: 1,
            name: "sig".into(),
            ..Default::default()
        });
        let g = rect_pad_geom_sized("1", "rect", None, Point::new(4.0, 2.0));
        let fp_at = Point::default();
        let rotation = 30.0;
        rect_pad_with_options(
            &mut p,
            40,
            fp_at,
            rotation,
            None,
            &[("1".into(), Point::default(), g)],
        )?;
        track(
            &mut p,
            92,
            footprint_local_to_world(fp_at, rotation, Point::new(-10.0, 4.0)),
            footprint_local_to_world(fp_at, rotation, Point::new(-2.0, -0.5)),
        );
        p.validate()?;
        assert_eq!(acute(&p).len(), 1);
        Ok(())
    }

    #[test]
    fn perpendicular_rect_pad_join_on_rotated_footprint_passes() -> Result<(), String> {
        let mut p = Project::default();
        p.nets.push(Net {
            id: 1,
            name: "sig".into(),
            ..Default::default()
        });
        let g = rect_pad_geom_sized("1", "rect", None, Point::new(4.0, 2.0));
        let fp_at = Point::default();
        let rotation = 30.0;
        rect_pad_with_options(
            &mut p,
            40,
            fp_at,
            rotation,
            None,
            &[("1".into(), Point::default(), g)],
        )?;
        track(
            &mut p,
            95,
            footprint_local_to_world(fp_at, rotation, Point::new(-12.0, 0.0)),
            footprint_local_to_world(fp_at, rotation, Point::new(-2.0, 0.0)),
        );
        p.validate()?;
        assert!(acute(&p).is_empty());
        Ok(())
    }

    #[test]
    fn diagonal_exit_through_pad_corner_is_not_reported() -> Result<(), String> {
        let mut p = Project::default();
        p.nets.push(Net {
            id: 1,
            name: "sig".into(),
            ..Default::default()
        });
        rect_pad_at(&mut p, 40, Point::default())?;
        track(&mut p, 96, Point::new(0.0, 0.0), Point::new(8.0, 8.0));
        p.validate()?;
        assert!(acute(&p).is_empty());
        Ok(())
    }

    #[test]
    fn near_corner_shallow_join_leans_away_from_vertex_is_reported() -> Result<(), String> {
        let mut p = Project::default();
        p.nets.push(Net {
            id: 1,
            name: "sig".into(),
            ..Default::default()
        });
        rect_pad_at(&mut p, 40, Point::default())?;
        track(&mut p, 108, Point::new(-8.0, -3.1), Point::new(-1.0, 0.9));
        p.validate()?;
        assert_eq!(
            acute(&p).len(),
            1,
            "shallow join near a vertex must report when the acute notch is on the far side of the edge"
        );
        Ok(())
    }

    #[test]
    fn near_pad_vertex_diagonal_route_to_centre_is_not_reported() -> Result<(), String> {
        let mut p = Project::default();
        p.nets.push(Net {
            id: 1,
            name: "sig".into(),
            ..Default::default()
        });
        let g = rect_pad_geom_sized("1", "rect", None, Point::new(2.0, 2.02));
        rect_pad_with_options(
            &mut p,
            40,
            Point::default(),
            0.0,
            None,
            &[("1".into(), Point::default(), g)],
        )?;
        track(&mut p, 96, Point::new(-8.0, -8.0), Point::new(0.0, 0.0));
        p.validate()?;
        assert!(
            acute(&p).is_empty(),
            "centreline-only check must not warn when track width spans the corner"
        );
        Ok(())
    }

    #[test]
    fn forty_five_degree_rect_pad_entry_is_reported() -> Result<(), String> {
        let mut p = Project::default();
        p.nets.push(Net {
            id: 1,
            name: "sig".into(),
            ..Default::default()
        });
        rect_pad_at(&mut p, 40, Point::default())?;
        track(&mut p, 97, Point::new(-10.0, -9.0), Point::new(-1.0, 0.0));
        p.validate()?;
        let found = acute(&p);
        assert_eq!(found.len(), 1);
        assert!(
            found[0].message.contains("45.0°") || found[0].message.contains("45.0"),
            "ordinary 45° pad entries are flagged today: {}",
            found[0].message
        );
        Ok(())
    }

    #[test]
    fn five_degree_pad_entry_just_outside_edge_still_reports() -> Result<(), String> {
        let mut p = Project::default();
        p.nets.push(Net {
            id: 1,
            name: "sig".into(),
            ..Default::default()
        });
        rect_pad_at(&mut p, 40, Point::default())?;
        let five_deg = 5.0_f64.to_radians();
        let short = 8e-4;
        let run = 12.0;
        let end = Point::new(0.9, 1.0 + short);
        let start = Point::new(-11.1, 1.0 + short + run * five_deg.tan());
        track(&mut p, 101, start, end);
        p.validate()?;
        assert_eq!(
            acute(&p).len(),
            1,
            "5° entry ending just outside the pad top edge must still report"
        );
        Ok(())
    }

    #[test]
    fn pad_end_just_outside_outline_edge_still_reports_shallow_join() -> Result<(), String> {
        let mut p = Project::default();
        p.nets.push(Net {
            id: 1,
            name: "sig".into(),
            ..Default::default()
        });
        rect_pad_at(&mut p, 40, Point::default())?;
        let outside = 5e-4;
        track(
            &mut p,
            98,
            Point::new(-10.0, 2.0),
            Point::new(-1.0 - outside, 0.0),
        );
        p.validate()?;
        assert_eq!(acute(&p).len(), 1);
        Ok(())
    }

    #[test]
    fn shallow_rect_pad_join_on_back_copper_is_reported() -> Result<(), String> {
        let mut p = Project::default();
        p.nets.push(Net {
            id: 1,
            name: "sig".into(),
            ..Default::default()
        });
        let g = rect_pad_geom("1", "rect", None);
        rect_pad_with_options(
            &mut p,
            40,
            Point::new(10.0, 10.0),
            0.0,
            Some(Layer::Back),
            &[("1".into(), Point::default(), g)],
        )?;
        track_on_layer(
            &mut p,
            93,
            Point::new(0.0, 5.0),
            Point::new(10.0, 10.0),
            Layer::Back,
        );
        p.validate()?;
        assert_eq!(acute(&p).len(), 1);
        Ok(())
    }

    #[test]
    fn shallow_rect_pad_join_on_thru_hole_pad_is_reported() -> Result<(), String> {
        let mut p = Project::default();
        p.nets.push(Net {
            id: 1,
            name: "sig".into(),
            ..Default::default()
        });
        let mut g = rect_pad_geom("1", "rect", None);
        g.pad_type = "thru_hole".into();
        g.layers = vec!["*.Cu".into()];
        g.drill = Some(Drill {
            size: Point::new(0.5, 0.5),
            offset: Point::default(),
        });
        rect_pad_with_options(
            &mut p,
            40,
            Point::new(10.0, 10.0),
            0.0,
            None,
            &[("1".into(), Point::default(), g)],
        )?;
        track(&mut p, 94, Point::new(0.0, 15.0), Point::new(10.0, 10.0));
        p.validate()?;
        assert_eq!(acute(&p).len(), 1);
        Ok(())
    }

    fn four_layer_project() -> Project {
        let mut p = Project::default();
        for name in ["F.Cu", "In1.Cu", "In2.Cu", "B.Cu"] {
            p.board.layer_records.push(pcbcraft_doc::LayerRecord {
                name: name.into(),
                kind: "copper".into(),
                thickness: 0.035,
                copper_role: None,
                ..Default::default()
            });
        }
        p
    }

    #[test]
    fn shallow_rect_pad_join_on_four_layer_bottom_copper_is_reported() -> Result<(), String> {
        let mut p = four_layer_project();
        assert_eq!(p.bottom_layer().index(), 3);
        p.nets.push(Net {
            id: 1,
            name: "sig".into(),
            ..Default::default()
        });
        let g = rect_pad_geom("1", "rect", None);
        rect_pad_with_options(
            &mut p,
            40,
            Point::new(10.0, 10.0),
            0.0,
            Some(Layer::Back),
            &[("1".into(), Point::default(), g)],
        )?;
        let bottom = p.bottom_layer();
        track_on_layer(
            &mut p,
            99,
            Point::new(0.0, 5.0),
            Point::new(10.0, 10.0),
            bottom,
        );
        p.validate()?;
        assert_eq!(acute(&p).len(), 1);
        Ok(())
    }

    #[test]
    fn back_smd_pad_ignores_inner_copper_tracks_on_four_layers() -> Result<(), String> {
        let mut p = four_layer_project();
        p.nets.push(Net {
            id: 1,
            name: "sig".into(),
            ..Default::default()
        });
        let g = rect_pad_geom("1", "rect", None);
        rect_pad_with_options(
            &mut p,
            40,
            Point::new(10.0, 10.0),
            0.0,
            Some(Layer::Back),
            &[("1".into(), Point::default(), g)],
        )?;
        let inner = Layer::from_index(1)?;
        track_on_layer(
            &mut p,
            100,
            Point::new(0.0, 5.0),
            Point::new(10.0, 10.0),
            inner,
        );
        p.validate()?;
        assert!(acute(&p).is_empty());
        Ok(())
    }

    #[test]
    fn sixty_degree_join_on_four_layer_bottom_is_reported() -> Result<(), String> {
        let mut p = four_layer_project();
        p.nets.push(Net {
            id: 1,
            name: "sig".into(),
            ..Default::default()
        });
        let bottom = p.bottom_layer();
        track_on_layer(
            &mut p,
            110,
            Point::new(0.0, 0.0),
            Point::new(10.0, 0.0),
            bottom,
        );
        track_on_layer(
            &mut p,
            111,
            Point::new(10.0, 0.0),
            Point::new(5.0, 5.0 * 3.0_f64.sqrt()),
            bottom,
        );
        p.validate()?;
        let found = acute(&p);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].objects, vec![110, 111]);
        Ok(())
    }

    #[test]
    fn sixty_degree_join_on_four_layer_inner_is_reported() -> Result<(), String> {
        let mut p = four_layer_project();
        p.nets.push(Net {
            id: 1,
            name: "sig".into(),
            ..Default::default()
        });
        let inner = Layer::from_index(2)?;
        track_on_layer(
            &mut p,
            112,
            Point::new(0.0, 0.0),
            Point::new(10.0, 0.0),
            inner,
        );
        track_on_layer(
            &mut p,
            113,
            Point::new(10.0, 0.0),
            Point::new(5.0, 5.0 * 3.0_f64.sqrt()),
            inner,
        );
        p.validate()?;
        let found = acute(&p);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].objects, vec![112, 113]);
        Ok(())
    }
}
