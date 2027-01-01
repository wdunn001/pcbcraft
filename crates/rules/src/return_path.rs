//! Return-path check for fast nets: reference-plane coverage and stitching at layer changes.
//!
//! Context: called from `drc` in `lib.rs` after pour geometry is available. Uses
//! poured zone polygons on the adjacent reference copper layer, not bare outlines.
//!
//! Local rules:
//! - Scope is nets marked fast on their net class, or either side of a differential pair.
//! - A track must sit over reference pour copper on the layer below or above it in the stack.
//! - A layer change on a fast net needs a ground (stitching) via within the stitching distance of
//!   the transition. The distance is a project setting, `stitch_distance_mm`, 2 mm by default.
//! - The return path rule of a net, its own or else its class, adds to this:
//!   unset and `continuous` ask only that every point of a track is over ground pour;
//!   `no_split` also asks that one filled piece holds the whole of each track;
//!   `same_net_plane` also asks that the pour under all of a net's tracks, on every layer,
//!   belongs to one ground net.
//! - When a reference pour cannot be computed, the check refuses once with a plain message.
//! - A stitching via suggestion stays inside the board, on ground pour when possible, and keeps
//!   clearance to tracks, pads, vias and holes of other nets. Filled zone pours of other nets are
//!   not obstacles; a refill would knock out clearance around the new via.
//! - When no candidate clears, the stitch marker is omitted.
//!
//! Dependencies: `pcbcraft_doc::zone_fill`, `super::inside`, `super::copper`, `super::point_to_copper`,
//! stackup rows on the board.
use super::{Finding, FindingMarkers, copper, inside, point_to_copper};
use pcbcraft_doc::{Id, Layer, Project, Track};
use pcbcraft_geom::Point;
use std::collections::{BTreeMap, BTreeSet};

/// Sample spacing along a track centreline, in millimetres.
const SAMPLE_SPACING_MM: f64 = 0.25;

/// Fallback stitch via diameter when the board names none yet, in millimetres.
const DEFAULT_STITCH_VIA_DIAMETER_MM: f64 = 0.8;

const STITCH_CLEARANCE_SLACK_MM: f64 = 1e-6;

type Rings = (Vec<Point>, Vec<Vec<Point>>);

/// One filled piece of reference pour and the ground net it belongs to.
struct PourPiece {
    net: Id,
    rings: Rings,
}

/// Findings for return-path violations on fast nets.
pub(crate) fn return_path_findings(project: &Project) -> Vec<Finding> {
    if project.rule_disabled("return_path") {
        return vec![];
    }
    let fast: BTreeSet<Id> = project
        .nets
        .iter()
        .filter(|n| project.net_is_fast(n.id))
        .map(|n| n.id)
        .collect();
    if fast.is_empty() {
        return vec![];
    }
    let ground: BTreeSet<Id> = project
        .nets
        .iter()
        .filter(|n| reference_net_name(&n.name))
        .map(|n| n.id)
        .collect();
    if ground.is_empty() {
        return vec![];
    }

    let mut ref_layers: BTreeSet<Layer> = BTreeSet::new();
    for track in &project.board.tracks {
        if fast.contains(&track.net)
            && let Some(layer) = reference_layer_for(project, track.layer)
        {
            ref_layers.insert(layer);
        }
    }

    let mut pours: BTreeSet<(Layer, Id)> = BTreeSet::new();
    for zone in &project.board.zones {
        if zone.filled && ground.contains(&zone.net) && ref_layers.contains(&zone.layer) {
            pours.insert((zone.layer, zone.id));
        }
    }

    let mut pieces_by_layer: BTreeSet<Layer> = BTreeSet::new();
    let mut findings = vec![];
    for (layer, zone_id) in &pours {
        let zone = match project.board.zones.iter().find(|z| z.id == *zone_id) {
            Some(z) => z,
            None => continue,
        };
        match pour_pieces(project, zone) {
            Ok(pieces) => {
                if !pieces.is_empty() {
                    pieces_by_layer.insert(*layer);
                }
            }
            Err(message) => {
                findings.push(Finding {
                    code: "return_path",
                    severity: project.rule_severity("return_path", "warning"),
                    message: format!(
                        "Return path check skipped: plane pour on {} could not be computed ({message})",
                        project.layer_name(*layer),
                    ),
                    objects: vec![*zone_id],
                    hint: Some("Add a ground via beside the layer change, or keep the track over solid ground.".into()),
                    markers: FindingMarkers::default(),
                });
                return findings;
            }
        }
    }

    if pieces_by_layer.is_empty() {
        return findings;
    }

    let mut reported_gap: BTreeSet<(Id, Id)> = BTreeSet::new();
    // For each `same_net_plane` net, the ground nets that have covered every sample so far.
    let mut plane_nets: BTreeMap<Id, BTreeSet<Id>> = BTreeMap::new();
    let mut reported_plane: BTreeSet<Id> = BTreeSet::new();
    for track in &project.board.tracks {
        if !fast.contains(&track.net) {
            continue;
        }
        let Some(ref_layer) = reference_layer_for(project, track.layer) else {
            continue;
        };
        let layer_pieces = match reference_pieces(project, ref_layer, &ground, &pours) {
            Ok(p) => p,
            Err(message) => {
                findings.push(Finding {
                    code: "return_path",
                    severity: project.rule_severity("return_path", "warning"),
                    message: format!(
                        "Return path check skipped: plane pour on {} could not be computed ({message})",
                        project.layer_name(ref_layer),
                    ),
                    objects: vec![track.id],
                    hint: Some("Add a ground via beside the layer change, or keep the track over solid ground.".into()),
                    markers: FindingMarkers::default(),
                });
                return findings;
            }
        };
        if layer_pieces.is_empty() {
            continue;
        }
        let samples = sample_track(track);
        let bad = samples
            .iter()
            .copied()
            .find(|p| !point_on_reference(*p, &layer_pieces));
        if let Some(at) = bad
            && reported_gap.insert((track.net, track.id))
        {
            findings.push(Finding {
                code: "return_path",
                severity: project.rule_severity("return_path", "warning"),
                message: format!(
                    "{}: track {} crosses a gap in the reference plane on {} near ({:.2}, {:.2}) mm",
                    project.net_name(track.net),
                    track.id,
                    project.layer_name(ref_layer),
                    at.x,
                    at.y,
                ),
                objects: vec![track.id],
                hint: Some("Add a ground via beside the layer change, or keep the track over solid ground.".into()),
                markers: gap_marker(at),
            });
        }
        let rule = project
            .nets
            .iter()
            .find(|n| n.id == track.net)
            .and_then(|n| project.net_effective_return_path_rule(n));
        if rule == Some("no_split")
            && bad.is_none()
            && !layer_pieces
                .iter()
                .any(|piece| samples.iter().all(|p| on_piece(*p, piece)))
        {
            findings.push(Finding {
                code: "return_path",
                severity: project.rule_severity("return_path", "warning"),
                message: format!(
                    "{}: track {} steps between pieces of the reference plane on {}, which the no_split return path rule does not allow",
                    project.net_name(track.net),
                    track.id,
                    project.layer_name(ref_layer),
                ),
                objects: vec![track.id],
                hint: Some("Join the pour pieces under the track, or keep the track over one of them.".into()),
                markers: FindingMarkers::default(),
            });
        }
        if rule == Some("same_net_plane") && !reported_plane.contains(&track.net) {
            for point in samples {
                let under: BTreeSet<Id> = layer_pieces
                    .iter()
                    .filter(|piece| on_piece(point, piece))
                    .map(|piece| piece.net)
                    .collect();
                // A point over no pour is the gap finding above.
                if under.is_empty() {
                    continue;
                }
                let common = plane_nets.entry(track.net).or_insert_with(|| under.clone());
                if common.is_disjoint(&under) {
                    reported_plane.insert(track.net);
                    findings.push(Finding {
                        code: "return_path",
                        severity: project.rule_severity("return_path", "warning"),
                        message: format!(
                            "{}: track {} changes the ground net of its reference plane on {} near ({:.2}, {:.2}) mm, which the same_net_plane return path rule does not allow",
                            project.net_name(track.net),
                            track.id,
                            project.layer_name(ref_layer),
                            point.x,
                            point.y,
                        ),
                        objects: vec![track.id],
                        hint: Some("Keep every track of this net over pour of one ground net.".into()),
                        markers: gap_marker(point),
                    });
                    break;
                }
                common.retain(|net| under.contains(net));
            }
        }
    }

    let mut reported_stitch: BTreeSet<(Id, Id)> = BTreeSet::new();
    for via in &project.board.vias {
        if !fast.contains(&via.net) {
            continue;
        }
        let span = project.via_span_layers(via);
        if span.len() < 2 {
            continue;
        }
        if has_stitch_near(project, via.position, &ground, project.stitch_distance_mm) {
            continue;
        }
        if reported_stitch.insert((via.net, via.id)) {
            findings.push(Finding {
                code: "return_path",
                severity: project.rule_severity("return_path", "warning"),
                message: format!(
                    "{}: layer change at via {} has no stitching via within {:.1} mm",
                    project.net_name(via.net),
                    via.id,
                    project.stitch_distance_mm,
                ),
                objects: vec![via.id],
                hint: Some("Add a ground via beside the layer change, or keep the track over solid ground.".into()),
                markers: FindingMarkers {
                    stitch_mm: stitch_suggestion(
                        project,
                        via.position,
                        &ground,
                        project.stitch_distance_mm,
                    )
                    .map(|p| [p.x, p.y]),
                    ..FindingMarkers::default()
                },
            });
        }
    }

    findings
}

fn reference_net_name(name: &str) -> bool {
    matches!(
        name.trim().to_uppercase().as_str(),
        "GND" | "VSS" | "AGND" | "DGND" | "PGND" | "0V" | "GROUND"
    )
}

fn reference_layer_for(project: &Project, signal: Layer) -> Option<Layer> {
    let idx = signal.index();
    let count = project.copper_layer_count();
    if count <= 1 {
        return None;
    }
    let copper: Vec<_> = project.copper_layer_records().collect();
    if copper.is_empty() {
        if idx == 0 {
            return Layer::from_index(count - 1).ok();
        }
        if idx + 1 == count {
            return Layer::from_index(0).ok();
        }
        return None;
    }
    let plane_index = |i: usize| -> bool {
        copper
            .get(i)
            .is_some_and(|r| r.function() == "plane" || r.copper_role.as_deref() == Some("plane"))
    };
    if idx == 0 {
        return (1..count as usize)
            .find(|&i| plane_index(i))
            .and_then(|i| Layer::from_index(i as u8).ok())
            .or_else(|| Layer::from_index(1).ok());
    }
    if idx + 1 == count {
        return (0..count as usize - 1)
            .rfind(|&i| plane_index(i))
            .and_then(|i| Layer::from_index(i as u8).ok())
            .or_else(|| Layer::from_index(count - 2).ok());
    }
    let below = (0..idx as usize).rfind(|&i| plane_index(i));
    let above = ((idx as usize + 1)..count as usize).find(|&i| plane_index(i));
    match (below, above) {
        (Some(b), Some(a)) => {
            let db = idx as usize - b;
            let da = a - idx as usize;
            if db <= da {
                Layer::from_index(b as u8).ok()
            } else {
                Layer::from_index(a as u8).ok()
            }
        }
        (Some(b), None) => Layer::from_index(b as u8).ok(),
        (None, Some(a)) => Layer::from_index(a as u8).ok(),
        (None, None) => {
            if idx > 0 {
                Layer::from_index(idx - 1).ok()
            } else {
                Layer::from_index(idx + 1).ok()
            }
        }
    }
}

fn pour_pieces(project: &Project, zone: &pcbcraft_doc::CopperZone) -> Result<Vec<Rings>, String> {
    let fill = pcbcraft_doc::zone_fill(project, zone)?;
    Ok(fill
        .pieces
        .iter()
        .filter_map(|piece| {
            let mut rings = piece.iter();
            let outer = rings.next()?.clone();
            Some((outer, rings.cloned().collect()))
        })
        .collect())
}

fn reference_pieces(
    project: &Project,
    layer: Layer,
    ground: &BTreeSet<Id>,
    pours: &BTreeSet<(Layer, Id)>,
) -> Result<Vec<PourPiece>, String> {
    let mut out = vec![];
    for (pour_layer, zone_id) in pours {
        if *pour_layer != layer {
            continue;
        }
        let zone = project
            .board
            .zones
            .iter()
            .find(|z| z.id == *zone_id)
            .ok_or_else(|| format!("zone {zone_id} missing"))?;
        if !ground.contains(&zone.net) {
            continue;
        }
        out.extend(
            pour_pieces(project, zone)?
                .into_iter()
                .map(|rings| PourPiece {
                    net: zone.net,
                    rings,
                }),
        );
    }
    Ok(out)
}

fn point_on_reference(point: Point, pieces: &[PourPiece]) -> bool {
    pieces.iter().any(|piece| on_piece(point, piece))
}

fn on_piece(point: Point, piece: &PourPiece) -> bool {
    let (outer, holes) = &piece.rings;
    inside(point, outer) && !holes.iter().any(|hole| inside(point, hole))
}

fn sample_track(track: &Track) -> Vec<Point> {
    if let Some(arc) = track.curve() {
        let len = arc.length();
        let steps = ((len / SAMPLE_SPACING_MM).ceil() as usize).clamp(1, 4096);
        (0..=steps)
            .map(|i| arc.point_at(i as f64 / steps as f64))
            .collect()
    } else {
        let len = track.start.distance(track.end);
        let steps = ((len / SAMPLE_SPACING_MM).ceil() as usize).clamp(1, 4096);
        (0..=steps)
            .map(|i| {
                let t = i as f64 / steps as f64;
                Point::new(
                    track.start.x + (track.end.x - track.start.x) * t,
                    track.start.y + (track.end.y - track.start.y) * t,
                )
            })
            .collect()
    }
}

fn has_stitch_near(project: &Project, at: Point, ground: &BTreeSet<Id>, radius: f64) -> bool {
    project
        .board
        .vias
        .iter()
        .any(|v| ground.contains(&v.net) && v.position.distance(at) <= radius + 1e-9)
}

fn gap_marker(at: Point) -> FindingMarkers {
    FindingMarkers {
        gap_mm: Some([at.x, at.y]),
        ..FindingMarkers::default()
    }
}

/// A point on the board where a ground via would satisfy the stitching distance.
fn stitch_suggestion(
    project: &Project,
    at: Point,
    ground: &BTreeSet<Id>,
    radius: f64,
) -> Option<Point> {
    let stitch_radius = stitch_via_radius(project, ground);
    let ground_net = ground.iter().next().copied().unwrap_or(0);
    let acceptable = |p: Point| {
        project.board_contains(p)
            && stitch_point_clear(project, p, ground_net, stitch_radius, ground)
    };
    if let Some(p) = stitch_toward_nearest_ground_via(&project.board.vias, at, ground, radius)
        && acceptable(p)
    {
        return Some(p);
    }
    stitch_on_board_near_ground_pour(project, at, ground, radius, acceptable)
}

fn stitch_via_radius(project: &Project, ground: &BTreeSet<Id>) -> f64 {
    if let Some(via) = project.board.vias.iter().find(|v| ground.contains(&v.net)) {
        return via.diameter / 2.0;
    }
    for net in ground {
        if let Some(class) = project.net_class(*net)
            && let Some(diameter) = class.via_diameter
        {
            return diameter / 2.0;
        }
    }
    DEFAULT_STITCH_VIA_DIAMETER_MM / 2.0
}

/// True when a ground via centred here would keep required clearance to every other net.
fn stitch_point_clear(
    project: &Project,
    point: Point,
    ground_net: Id,
    stitch_radius: f64,
    ground: &BTreeSet<Id>,
) -> bool {
    for item in copper(project) {
        if ground.contains(&item.net) {
            continue;
        }
        if project
            .board
            .zones
            .iter()
            .any(|zone| zone.filled && zone.id == item.id)
        {
            continue;
        }
        let required = project
            .required_clearance_at(ground_net, item.net, point, point, item.layer, item.layer)
            .max(item.clearance.unwrap_or(0.0));
        if point_to_copper(&item, point) - stitch_radius + STITCH_CLEARANCE_SLACK_MM < required {
            return false;
        }
    }
    true
}

/// Step from the layer change toward the nearest existing ground via, when one exists.
fn stitch_toward_nearest_ground_via(
    vias: &[pcbcraft_doc::Via],
    at: Point,
    ground: &BTreeSet<Id>,
    radius: f64,
) -> Option<Point> {
    let mut nearest: Option<(f64, Point)> = None;
    for via in vias.iter().filter(|v| ground.contains(&v.net)) {
        let d = via.position.distance(at);
        if d <= radius + 1e-9 {
            return None;
        }
        if nearest.is_none_or(|(best, _)| d < best) {
            nearest = Some((d, via.position));
        }
    }
    let (_, target) = nearest?;
    let dx = target.x - at.x;
    let dy = target.y - at.y;
    let len = dx.hypot(dy);
    if len < 1e-9 {
        return Some(at);
    }
    let step = radius.min(len);
    Some(Point::new(at.x + dx / len * step, at.y + dy / len * step))
}

fn ground_pour_covers(project: &Project, point: Point, ground: &BTreeSet<Id>) -> bool {
    project.board.zones.iter().any(|zone| {
        zone.filled
            && ground.contains(&zone.net)
            && zone.outline.len() >= 3
            && inside(point, &zone.outline)
    })
}

fn stitch_on_board_near_ground_pour(
    project: &Project,
    at: Point,
    ground: &BTreeSet<Id>,
    radius: f64,
    acceptable: impl Fn(Point) -> bool,
) -> Option<Point> {
    const STEPS: usize = 16;
    for i in 0..STEPS {
        let angle = i as f64 / STEPS as f64 * std::f64::consts::TAU;
        let p = Point::new(at.x + radius * angle.cos(), at.y + radius * angle.sin());
        if acceptable(p) && ground_pour_covers(project, p, ground) {
            return Some(p);
        }
    }
    for i in 0..STEPS {
        let angle = i as f64 / STEPS as f64 * std::f64::consts::TAU;
        let p = Point::new(at.x + radius * angle.cos(), at.y + radius * angle.sin());
        if acceptable(p) {
            return Some(p);
        }
    }
    for i in 0..STEPS * 4 {
        let angle = i as f64 / (STEPS * 4) as f64 * std::f64::consts::TAU;
        let p = Point::new(at.x + radius * angle.cos(), at.y + radius * angle.sin());
        if acceptable(p) {
            return Some(p);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use pcbcraft_doc::{CopperZone, LayerRecord, Net, NetClass, Track, Via};

    fn square(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Point> {
        vec![
            Point::new(x0, y0),
            Point::new(x1, y0),
            Point::new(x1, y1),
            Point::new(x0, y1),
            Point::new(x0, y0),
        ]
    }

    fn fast_class(p: &mut Project, net: Id) {
        p.net_classes.push(NetClass {
            id: 50,
            name: "Fast".into(),
            clearance: 0.2,
            width: 0.25,
            min_width: None,
            max_width: None,
            target_length: None,
            length_tolerance: None,
            max_stub: None,
            via_diameter: None,
            via_drill: None,
            pair_width: None,
            pair_gap: None,
            nets: vec![net],
            profile: None,
            fast: true,
            backdrill: Default::default(),
            current: Default::default(),
            impedance_target: Default::default(),
            corner_radius: Default::default(),
            impedance_tolerance_pct: Default::default(),
            insulation: Default::default(),
            line_structure: Default::default(),
            max_vias: Default::default(),
            min_radius: Default::default(),
            reference_layers: Default::default(),
            return_path_rule: Default::default(),
            rise_time: Default::default(),
            target_impedance: Default::default(),
            temperature_rise: Default::default(),
            working_voltage: Default::default(),
            max_length: Default::default(),
        });
    }

    fn two_layer_board_with_ground_pour() -> Project {
        let mut p = Project::default();
        p.board.width = 40.0;
        p.board.height = 40.0;
        p.nets.push(Net {
            id: 1,
            name: "GND".into(),
            ..Default::default()
        });
        p.nets.push(Net {
            id: 2,
            name: "SIG".into(),
            ..Default::default()
        });
        p.board.zones.push(CopperZone {
            id: 10,
            net: 1,
            layer: Layer::Back,
            outline: square(0.0, 0.0, 40.0, 40.0),
            cutouts: vec![],
            filled: true,
            kind: None,
            pour: None,
            preserved: Default::default(),
        });
        fast_class(&mut p, 2);
        p
    }

    #[test]
    fn track_over_reference_slot_is_flagged_and_moving_clears_it() -> Result<(), String> {
        let mut p = two_layer_board_with_ground_pour();
        p.board.zones[0]
            .cutouts
            .push(square(15.0, 18.0, 25.0, 22.0));
        p.board.tracks.push(Track {
            id: 20,
            net: 2,
            start: Point::new(10.0, 20.0),
            end: Point::new(30.0, 20.0),
            width: 0.25,
            layer: Layer::Front,
            arc: None,
            preserved: Default::default(),
        });
        p.validate()?;
        assert!(
            !return_path_findings(&p).is_empty(),
            "a fast track over a reference slot should report"
        );
        p.board.tracks[0].start.y = 10.0;
        p.board.tracks[0].end.y = 10.0;
        p.validate()?;
        assert!(
            return_path_findings(&p).is_empty(),
            "moving off the slot clears the finding"
        );
        Ok(())
    }

    /// F.Cu, In1.Cu, In2.Cu, B.Cu with a ground plane on In2.Cu: a signal on In1.Cu is stripline
    /// and its reference plane is the next copper layer down.
    fn four_layer_board_with_inner_ground_pour() -> Result<Project, String> {
        let mut p = Project::default();
        p.board.width = 40.0;
        p.board.height = 40.0;
        p.board.layer_records = ["F.Cu", "In1.Cu", "In2.Cu", "B.Cu"]
            .iter()
            .map(|name| LayerRecord {
                name: (*name).into(),
                kind: "copper".into(),
                thickness: 0.035,
                copper_role: (*name == "In2.Cu").then(|| "plane".to_string()),
                ..LayerRecord::default()
            })
            .collect();
        p.nets.push(Net {
            id: 1,
            name: "GND".into(),
            ..Default::default()
        });
        p.nets.push(Net {
            id: 2,
            name: "SIG".into(),
            ..Default::default()
        });
        p.board.zones.push(CopperZone {
            id: 10,
            net: 1,
            layer: Layer::from_index(2).map_err(|e| e.to_string())?,
            outline: square(0.0, 0.0, 40.0, 40.0),
            cutouts: vec![],
            filled: true,
            kind: None,
            pour: None,
            preserved: Default::default(),
        });
        fast_class(&mut p, 2);
        Ok(p)
    }

    #[test]
    fn an_inner_layer_track_over_its_inner_reference_slot_is_flagged() -> Result<(), String> {
        let mut p = four_layer_board_with_inner_ground_pour()?;
        let inner = Layer::from_index(1).map_err(|e| e.to_string())?;
        assert_eq!(
            reference_layer_for(&p, inner),
            Layer::from_index(2).ok(),
            "the plane on In2.Cu is the reference for a signal on In1.Cu"
        );
        p.board.zones[0]
            .cutouts
            .push(square(15.0, 18.0, 25.0, 22.0));
        p.board.tracks.push(Track {
            id: 20,
            net: 2,
            start: Point::new(10.0, 20.0),
            end: Point::new(30.0, 20.0),
            width: 0.25,
            layer: inner,
            arc: None,
            preserved: Default::default(),
        });
        p.validate()?;
        assert!(
            !return_path_findings(&p).is_empty(),
            "an inner layer track over a slot in its inner plane should report"
        );
        p.board.tracks[0].start.y = 10.0;
        p.board.tracks[0].end.y = 10.0;
        p.validate()?;
        assert!(
            return_path_findings(&p).is_empty(),
            "moving off the slot clears the finding"
        );
        Ok(())
    }

    #[test]
    fn layer_change_without_stitching_via_is_flagged() -> Result<(), String> {
        let mut p = two_layer_board_with_ground_pour();
        p.board.tracks.push(Track {
            id: 21,
            net: 2,
            start: Point::new(10.0, 10.0),
            end: Point::new(20.0, 10.0),
            width: 0.25,
            layer: Layer::Front,
            arc: None,
            preserved: Default::default(),
        });
        p.board.tracks.push(Track {
            id: 22,
            net: 2,
            start: Point::new(20.0, 10.0),
            end: Point::new(30.0, 10.0),
            width: 0.25,
            layer: Layer::Back,
            arc: None,
            preserved: Default::default(),
        });
        p.board.vias.push(Via {
            id: 30,
            net: 2,
            position: Point::new(20.0, 10.0),
            diameter: 0.8,
            drill: 0.4,
            from_layer: None,
            to_layer: None,
            covering: None,
            backdrill: Default::default(),
            covering_bottom: Default::default(),
            preserved: Default::default(),
        });
        p.validate()?;
        assert!(
            return_path_findings(&p)
                .iter()
                .any(|f| f.message.contains("stitching via")),
            "missing ground stitch should report"
        );
        p.board.vias.push(Via {
            id: 31,
            net: 1,
            position: Point::new(20.5, 10.0),
            diameter: 0.8,
            drill: 0.4,
            from_layer: None,
            to_layer: None,
            covering: None,
            backdrill: Default::default(),
            covering_bottom: Default::default(),
            preserved: Default::default(),
        });
        p.validate()?;
        assert!(
            !return_path_findings(&p)
                .iter()
                .any(|f| f.message.contains("stitching via")),
            "a nearby ground via satisfies the stitch rule"
        );
        Ok(())
    }

    /// One layer change at x = 20 with a ground via `ground_gap` millimetres away from it; the findings that
    /// complain about a missing stitching via, for the given stitching distance.
    fn stitch_findings(ground_gap: f64, stitch_distance_mm: f64) -> Result<Vec<String>, String> {
        let mut p = two_layer_board_with_ground_pour();
        p.stitch_distance_mm = stitch_distance_mm;
        p.board.tracks.push(Track {
            id: 21,
            net: 2,
            start: Point::new(10.0, 10.0),
            end: Point::new(20.0, 10.0),
            width: 0.25,
            layer: Layer::Front,
            arc: None,
            preserved: Default::default(),
        });
        p.board.tracks.push(Track {
            id: 22,
            net: 2,
            start: Point::new(20.0, 10.0),
            end: Point::new(30.0, 10.0),
            width: 0.25,
            layer: Layer::Back,
            arc: None,
            preserved: Default::default(),
        });
        for (id, net, x) in [(30, 2, 20.0), (31, 1, 20.0 + ground_gap)] {
            p.board.vias.push(Via {
                id,
                net,
                position: Point::new(x, 10.0),
                diameter: 0.8,
                drill: 0.4,
                from_layer: None,
                to_layer: None,
                covering: None,
                backdrill: Default::default(),
                covering_bottom: Default::default(),
                preserved: Default::default(),
            });
        }
        p.validate()?;
        Ok(return_path_findings(&p)
            .into_iter()
            .filter(|f| f.message.contains("stitching via"))
            .map(|f| f.message)
            .collect())
    }

    #[test]
    fn the_stitching_distance_setting_decides_how_near_the_ground_via_must_be() -> Result<(), String>
    {
        // A ground via 1 mm from the layer change: fine at the 2 mm default, not at 0.5 mm.
        assert!(stitch_findings(1.0, 2.0)?.is_empty(), "inside the default");
        let tight = stitch_findings(1.0, 0.5)?;
        assert_eq!(tight.len(), 1, "{tight:?}");
        assert!(tight[0].contains("within 0.5 mm"), "{tight:?}");
        // A ground via 3 mm away: reported at the default, accepted at 4 mm.
        let default = stitch_findings(3.0, 2.0)?;
        assert_eq!(default.len(), 1, "{default:?}");
        assert!(default[0].contains("within 2.0 mm"), "{default:?}");
        assert!(
            stitch_findings(3.0, 4.0)?.is_empty(),
            "inside the wider setting"
        );
        // The edge counts as inside, as before.
        assert!(
            stitch_findings(2.0, 2.0)?.is_empty(),
            "exactly at the distance"
        );
        Ok(())
    }

    #[test]
    fn stale_reference_pour_refuses_with_plain_message() -> Result<(), String> {
        let mut p = two_layer_board_with_ground_pour();
        p.board.tracks.push(Track {
            id: 20,
            net: 2,
            start: Point::new(10.0, 10.0),
            end: Point::new(12.0, 10.0),
            width: 0.25,
            layer: Layer::Front,
            arc: None,
            preserved: Default::default(),
        });
        let mut heavy = square(0.0, 0.0, 40.0, 40.0);
        while heavy.len() < 257 {
            heavy.insert(1, Point::new(1.0, 0.0));
        }
        p.board.zones[0].outline = heavy;
        p.validate()?;
        let findings = return_path_findings(&p);
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].code, "return_path");
        assert!(
            findings[0].message.contains("skipped"),
            "stale pour produces a refusal message"
        );
        Ok(())
    }

    #[test]
    fn unclassified_slow_net_is_never_checked() -> Result<(), String> {
        let mut p = two_layer_board_with_ground_pour();
        p.net_classes.clear();
        p.board.zones[0]
            .cutouts
            .push(square(15.0, 18.0, 25.0, 22.0));
        p.board.tracks.push(Track {
            id: 20,
            net: 2,
            start: Point::new(10.0, 20.0),
            end: Point::new(30.0, 20.0),
            width: 0.25,
            layer: Layer::Front,
            arc: None,
            preserved: Default::default(),
        });
        p.validate()?;
        assert!(return_path_findings(&p).is_empty());
        Ok(())
    }

    #[test]
    fn return_path_findings_have_a_fix_hint() -> Result<(), String> {
        let mut p = two_layer_board_with_ground_pour();
        p.board.zones[0]
            .cutouts
            .push(square(15.0, 18.0, 25.0, 22.0));
        p.board.tracks.push(Track {
            id: 20,
            net: 2,
            start: Point::new(10.0, 20.0),
            end: Point::new(30.0, 20.0),
            width: 0.25,
            layer: Layer::Front,
            arc: None,
            preserved: Default::default(),
        });
        p.validate()?;
        let findings = return_path_findings(&p);
        assert!(!findings.is_empty(), "expected return path findings");
        for finding in &findings {
            assert_eq!(
                finding.hint.as_deref(),
                Some(
                    "Add a ground via beside the layer change, or keep the track over solid ground."
                )
            );
        }
        p.board.tracks[0].start.y = 10.0;
        p.board.tracks[0].end.y = 10.0;
        p.validate()?;
        assert!(
            return_path_findings(&p).is_empty(),
            "no finding when track is over solid ground"
        );
        Ok(())
    }

    #[test]
    fn reference_gap_finding_carries_a_gap_marker() -> Result<(), String> {
        let mut p = two_layer_board_with_ground_pour();
        p.board.zones[0]
            .cutouts
            .push(square(15.0, 18.0, 25.0, 22.0));
        p.board.tracks.push(Track {
            id: 20,
            net: 2,
            start: Point::new(10.0, 20.0),
            end: Point::new(30.0, 20.0),
            width: 0.25,
            layer: Layer::Front,
            arc: None,
            preserved: Default::default(),
        });
        p.validate()?;
        let gap = return_path_findings(&p)
            .into_iter()
            .find(|f| f.markers.gap_mm.is_some())
            .ok_or("a gap in the pour should publish gap_mm")?;
        let [x, y] = gap.markers.gap_mm.ok_or("gap_mm set")?;
        assert!(
            (15.0..=25.0).contains(&x) && (18.0..=22.0).contains(&y),
            "marker sits in the slot, not at ({x:.2}, {y:.2})"
        );
        Ok(())
    }

    #[test]
    fn stitch_finding_suggests_a_point_with_no_ground_via_on_the_board() -> Result<(), String> {
        let mut p = two_layer_board_with_ground_pour();
        p.board.tracks.push(Track {
            id: 21,
            net: 2,
            start: Point::new(10.0, 10.0),
            end: Point::new(20.0, 10.0),
            width: 0.25,
            layer: Layer::Front,
            arc: None,
            preserved: Default::default(),
        });
        p.board.tracks.push(Track {
            id: 22,
            net: 2,
            start: Point::new(20.0, 10.0),
            end: Point::new(30.0, 10.0),
            width: 0.25,
            layer: Layer::Back,
            arc: None,
            preserved: Default::default(),
        });
        p.board.vias.push(Via {
            id: 30,
            net: 2,
            position: Point::new(20.0, 10.0),
            diameter: 0.8,
            drill: 0.4,
            from_layer: None,
            to_layer: None,
            covering: None,
            backdrill: Default::default(),
            covering_bottom: Default::default(),
            preserved: Default::default(),
        });
        p.validate()?;
        let stitch = return_path_findings(&p)
            .into_iter()
            .find(|f| f.message.contains("stitching via"))
            .ok_or("missing stitch finding")?;
        let [x, y] = stitch
            .markers
            .stitch_mm
            .ok_or("stitch_mm when no ground via exists")?;
        let at = Point::new(x, y);
        assert!(
            p.board_contains(at),
            "suggestion stays inside the board at ({x:.2}, {y:.2})"
        );
        assert!(
            ground_pour_covers(&p, at, &BTreeSet::from([1])),
            "suggestion lands on ground pour copper"
        );
        Ok(())
    }

    #[test]
    fn stitch_suggestion_keeps_clearance_to_copper_of_other_nets() -> Result<(), String> {
        use crate::{copper, point_to_copper};

        let mut p = two_layer_board_with_ground_pour();
        p.board.tracks.push(Track {
            id: 21,
            net: 2,
            start: Point::new(10.0, 10.0),
            end: Point::new(20.0, 10.0),
            width: 0.25,
            layer: Layer::Front,
            arc: None,
            preserved: Default::default(),
        });
        p.board.tracks.push(Track {
            id: 22,
            net: 2,
            start: Point::new(20.0, 10.0),
            end: Point::new(30.0, 10.0),
            width: 0.25,
            layer: Layer::Back,
            arc: None,
            preserved: Default::default(),
        });
        p.board.vias.push(Via {
            id: 30,
            net: 2,
            position: Point::new(20.0, 10.0),
            diameter: 0.8,
            drill: 0.4,
            from_layer: None,
            to_layer: None,
            covering: None,
            backdrill: Default::default(),
            covering_bottom: Default::default(),
            preserved: Default::default(),
        });
        p.board.tracks.push(Track {
            id: 23,
            net: 2,
            start: Point::new(21.5, 10.0),
            end: Point::new(23.5, 10.0),
            width: 0.25,
            layer: Layer::Front,
            arc: None,
            preserved: Default::default(),
        });
        p.validate()?;
        let stitch = return_path_findings(&p)
            .into_iter()
            .find(|f| f.message.contains("stitching via"))
            .ok_or("missing stitch finding")?;
        let [x, y] = stitch.markers.stitch_mm.ok_or("stitch_mm on the finding")?;
        let at = Point::new(x, y);
        let ground: BTreeSet<Id> = BTreeSet::from([1]);
        let stitch_radius = stitch_via_radius(&p, &ground);
        for item in copper(&p) {
            if item.net == 2 {
                let required = p
                    .required_clearance_at(1, item.net, at, at, item.layer, item.layer)
                    .max(item.clearance.unwrap_or(0.0));
                let gap = point_to_copper(&item, at) - stitch_radius;
                assert!(
                    gap + STITCH_CLEARANCE_SLACK_MM >= required,
                    "suggestion ({x:.2}, {y:.2}) is only {gap:.3} mm from net 2 copper, need {required:.3} mm"
                );
            }
        }
        assert!(
            (x - 22.0).abs() > 0.4 || (y - 10.0).abs() > 0.4,
            "should not sit on the blocked eastward point, got ({x:.2}, {y:.2})"
        );
        Ok(())
    }

    #[test]
    fn stitch_suggestion_ignores_filled_pour_on_another_net() -> Result<(), String> {
        use crate::{copper, point_to_copper};

        let mut p = two_layer_board_with_ground_pour();
        p.nets.push(Net {
            id: 3,
            name: "VCC".into(),
            ..Default::default()
        });
        p.board.zones.push(CopperZone {
            id: 11,
            net: 3,
            layer: Layer::Front,
            outline: square(0.0, 0.0, 40.0, 40.0),
            cutouts: vec![],
            filled: true,
            kind: None,
            pour: None,
            preserved: Default::default(),
        });
        p.board.tracks.push(Track {
            id: 21,
            net: 2,
            start: Point::new(10.0, 10.0),
            end: Point::new(20.0, 10.0),
            width: 0.25,
            layer: Layer::Front,
            arc: None,
            preserved: Default::default(),
        });
        p.board.tracks.push(Track {
            id: 22,
            net: 2,
            start: Point::new(20.0, 10.0),
            end: Point::new(30.0, 10.0),
            width: 0.25,
            layer: Layer::Back,
            arc: None,
            preserved: Default::default(),
        });
        p.board.vias.push(Via {
            id: 30,
            net: 2,
            position: Point::new(20.0, 10.0),
            diameter: 0.8,
            drill: 0.4,
            from_layer: None,
            to_layer: None,
            covering: None,
            backdrill: Default::default(),
            covering_bottom: Default::default(),
            preserved: Default::default(),
        });
        p.validate()?;
        let stitch = return_path_findings(&p)
            .into_iter()
            .find(|f| f.message.contains("stitching via"))
            .ok_or("missing stitch finding")?;
        let [x, y] = stitch.markers.stitch_mm.ok_or("stitch_mm on the finding")?;
        let dist = Point::new(x, y).distance(Point::new(20.0, 10.0));
        assert!(
            dist > 1.0,
            "suggestion should sit away from the signal via, got ({x:.2}, {y:.2})"
        );
        let at = Point::new(x, y);
        let ground: BTreeSet<Id> = BTreeSet::from([1]);
        let stitch_radius = stitch_via_radius(&p, &ground);
        for item in copper(&p) {
            if item.net != 2 {
                continue;
            }
            if p.board
                .zones
                .iter()
                .any(|zone| zone.filled && zone.id == item.id)
            {
                continue;
            }
            let required = p
                .required_clearance_at(1, item.net, at, at, item.layer, item.layer)
                .max(item.clearance.unwrap_or(0.0));
            let gap = point_to_copper(&item, at) - stitch_radius;
            assert!(
                gap + STITCH_CLEARANCE_SLACK_MM >= required,
                "suggestion ({x:.2}, {y:.2}) is only {gap:.3} mm from net 2 copper, need {required:.3} mm"
            );
        }
        Ok(())
    }

    #[test]
    fn stitch_finding_omits_marker_when_no_point_clears() -> Result<(), String> {
        let mut p = two_layer_board_with_ground_pour();
        p.board.tracks.push(Track {
            id: 21,
            net: 2,
            start: Point::new(10.0, 10.0),
            end: Point::new(20.0, 10.0),
            width: 0.25,
            layer: Layer::Front,
            arc: None,
            preserved: Default::default(),
        });
        p.board.tracks.push(Track {
            id: 22,
            net: 2,
            start: Point::new(20.0, 10.0),
            end: Point::new(30.0, 10.0),
            width: 0.25,
            layer: Layer::Back,
            arc: None,
            preserved: Default::default(),
        });
        p.board.vias.push(Via {
            id: 30,
            net: 2,
            position: Point::new(20.0, 10.0),
            diameter: 0.8,
            drill: 0.4,
            from_layer: None,
            to_layer: None,
            covering: None,
            backdrill: Default::default(),
            covering_bottom: Default::default(),
            preserved: Default::default(),
        });
        // Block each stitch sample on the stitching circle without exceeding pour fill limits.
        let at = Point::new(20.0, 10.0);
        let radius = p.stitch_distance_mm;
        const STEPS: usize = 16;
        let mut track_id = 100;
        for i in 0..STEPS * 4 {
            let angle = i as f64 / (STEPS * 4) as f64 * std::f64::consts::TAU;
            let cx = at.x + radius * angle.cos();
            let cy = at.y + radius * angle.sin();
            for layer in [Layer::Back, Layer::Front] {
                p.board.tracks.push(Track {
                    id: track_id,
                    net: 2,
                    start: Point::new(cx - 0.25, cy),
                    end: Point::new(cx + 0.25, cy),
                    width: 0.6,
                    layer,
                    arc: None,
                    preserved: Default::default(),
                });
                track_id += 1;
            }
        }
        p.validate()?;
        let stitch = return_path_findings(&p)
            .into_iter()
            .find(|f| f.message.contains("stitching via"))
            .ok_or("missing stitch finding")?;
        assert!(
            stitch.markers.stitch_mm.is_none(),
            "no suggestion when every candidate violates clearance"
        );
        Ok(())
    }
}
