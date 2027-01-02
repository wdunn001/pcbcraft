//! `thermal_imbalance`: small two-pad parts whose pads see very different copper width.
//!
//! # Rules
//! - Only surface footprints with exactly two pads, both surface mount, on the
//!   part side. Body span along pads must stay within a 1206-sized envelope.
//! - Per pad, on its copper layer: sum the width of each track segment that
//!   crosses the pad outline, plus solid pour credit or thermal spoke width when
//!   poured copper covers the pad. Segments wholly inside the pad add nothing,
//!   and a straight track through the pad counts once.
//! - A track whose centreline stays outside the pad but whose copper overlaps it
//!   counts too, unless it only continues a track that is already counted.
//! - One warning when the heavier connection is several times the lighter one.
//! - Code `thermal_imbalance`, default severity `warning` through
//!   `Project::rule_severity`. Objects are the footprint id.
//!
//! # Dependencies
//! - crates/rules/src/lib.rs (`copper`, `inside`, `polygon_segment`)
//! - crates/doc/src/fill.rs (`zone_fill`)
//!
//! # Do not
//! - Report through-hole or multi-pad packages here.
//! - Filter by `rule_disabled`; `drc` does that for every code.
use super::{Finding, FindingMarkers, copper, inside, polygon_segment};
use pcbcraft_doc::{Footprint, Layer, Pad, Project, Track, ZoneConnect};
use pcbcraft_geom::{Point, point_segment, segment_distance};

/// Longest chip body edge treated as a small part (1206 class), in millimetres.
const SMALL_CHIP_MAX_MM: f64 = 3.25;
/// Width ratio between pad connections that raises a warning.
const CONNECTION_RATIO: f64 = 5.0;
/// Track ends closer than this share one junction, in millimetres.
const ENDPOINT_MERGE_MM: f64 = 1e-6;
/// Points within this distance of a pad outline edge count as on the pad.
const PAD_EDGE_TOUCH_MM: f64 = 1e-3;
/// Cosine below this treats two exit directions as one straight through path.
const THROUGH_PATH_ANTI_PARALLEL_COS: f64 = -0.99;

/// DRC findings for uneven thermal connections on small two-pad footprints.
pub(crate) fn thermal_imbalance_findings(project: &Project) -> Vec<Finding> {
    let items = copper(project);
    let mut result = Vec::new();
    for footprint in &project.board.footprints {
        let Some(reference) = project
            .component(footprint.component)
            .map(|c| c.reference.clone())
        else {
            continue;
        };
        if !small_two_pad_smd(footprint) {
            continue;
        }
        let [pad_a, pad_b] = pair_pads(footprint);
        let Some((w_a, layer_a)) = pad_connection_width(project, footprint, pad_a, &items) else {
            continue;
        };
        let Some((w_b, _)) = pad_connection_width(project, footprint, pad_b, &items) else {
            continue;
        };
        if layer_a != project.face_layer(footprint.pad_layer(pad_b)) {
            continue;
        }
        let (light, heavy, light_no, heavy_no) = if w_a <= w_b {
            (w_a, w_b, &pad_a.number, &pad_b.number)
        } else {
            (w_b, w_a, &pad_b.number, &pad_a.number)
        };
        if light <= 0.0 || heavy < light * CONNECTION_RATIO {
            continue;
        }
        result.push(Finding {
            code: "thermal_imbalance",
            severity: project.rule_severity("thermal_imbalance", "warning"),
            message: format!(
                "{reference} pad {heavy_no} has much more joined copper than pad {light_no}, which can lift during soldering; balance tracks or thermals"
            ),
            objects: vec![footprint.id],
            hint: None,
            markers: FindingMarkers::default(),
        });
    }
    result
}

fn pair_pads(footprint: &Footprint) -> [&Pad; 2] {
    let a = &footprint.pads[0];
    let b = &footprint.pads[1];
    [a, b]
}

fn small_two_pad_smd(footprint: &Footprint) -> bool {
    if footprint.pads.len() != 2 {
        return false;
    }
    if !footprint.pads.iter().all(smd_pad) {
        return false;
    }
    body_span_mm(footprint) <= SMALL_CHIP_MAX_MM
}

fn smd_pad(pad: &Pad) -> bool {
    pad.geometry.as_ref().is_some_and(|g| g.pad_type == "smd")
}

/// Pad centre span plus pad size along the longer axis, in millimetres.
fn body_span_mm(footprint: &Footprint) -> f64 {
    let a = footprint.pad_world_position(&footprint.pads[0]);
    let b = footprint.pad_world_position(&footprint.pads[1]);
    let centre_gap = a.distance(b);
    let mut extent = 0.0f64;
    for pad in &footprint.pads {
        let (w, h) = pad_size_mm(pad);
        extent = extent.max(w.max(h));
    }
    centre_gap + extent
}

fn pad_size_mm(pad: &Pad) -> (f64, f64) {
    pad.geometry
        .as_ref()
        .map_or((pad.diameter, pad.diameter), |g| (g.size.x, g.size.y))
}

fn pad_outline_world(footprint: &Footprint, pad: &Pad) -> Vec<Point> {
    pad.outline_points()
        .into_iter()
        .map(|local| footprint.place(local))
        .collect()
}

fn on_outline_boundary(point: Point, outline: &[Point], tol: f64) -> bool {
    outline
        .windows(2)
        .any(|edge| point_segment(point, edge[0], edge[1]) <= tol)
}

fn within_pad_reach(point: Point, outline: &[Point], reach: f64) -> bool {
    inside(point, outline) || on_outline_boundary(point, outline, reach)
}

fn in_or_on_pad(point: Point, outline: &[Point]) -> bool {
    within_pad_reach(point, outline, PAD_EDGE_TOUCH_MM)
}

fn segment_crosses_pad_outline(outline: &[Point], track: &Track) -> bool {
    let start_in = in_or_on_pad(track.start, outline);
    let end_in = in_or_on_pad(track.end, outline);
    if start_in != end_in {
        return true;
    }
    if start_in && end_in {
        return false;
    }
    let mid = Point::new(
        (track.start.x + track.end.x) * 0.5,
        (track.start.y + track.end.y) * 0.5,
    );
    if in_or_on_pad(mid, outline) {
        return true;
    }
    outline
        .windows(2)
        .any(|edge| segment_distance(edge[0], edge[1], track.start, track.end) <= PAD_EDGE_TOUCH_MM)
}

/// True when the full width of the track, not only its centreline, meets the pad.
fn track_copper_meets_pad(outline: &[Point], track: &Track, items: &[super::Copper]) -> bool {
    items
        .iter()
        .filter(|c| c.id == track.id && !c.pad && c.layer == track.layer)
        .any(|c| polygon_segment(outline, c.start, c.end) <= c.radius)
}

/// Point where two tracks join, when it lies on the pad or within `reach` of it.
fn shared_junction(outline: &[Point], a: &Track, b: &Track, reach: f64) -> Option<Point> {
    let pairs = [
        (a.start, b.start),
        (a.start, b.end),
        (a.end, b.start),
        (a.end, b.end),
    ];
    pairs.into_iter().find_map(|(p, q)| {
        if p.distance(q) < ENDPOINT_MERGE_MM && within_pad_reach(p, outline, reach) {
            Some(p)
        } else {
            None
        }
    })
}

/// True when two tracks join so close to the pad that their copper meets it as one contact.
fn share_pad_contact(outline: &[Point], a: &Track, b: &Track) -> bool {
    shared_junction(outline, a, b, a.width.max(b.width) / 2.0).is_some()
}

fn other_endpoint(track: &Track, junction: Point) -> Point {
    if track.start.distance(junction) < ENDPOINT_MERGE_MM {
        track.end
    } else {
        track.start
    }
}

/// Two outline crossings that meet on the pad and continue straight through count once.
fn through_pad_outline_double_count(crossing: &[&Track], outline: &[Point]) -> f64 {
    let mut used = vec![false; crossing.len()];
    let mut extra = 0.0;
    for i in 0..crossing.len() {
        if used[i] {
            continue;
        }
        let left = crossing[i];
        for j in (i + 1)..crossing.len() {
            if used[j] {
                continue;
            }
            let right = crossing[j];
            if (left.width - right.width).abs() > 1e-9 {
                continue;
            }
            let Some(junction) = shared_junction(outline, left, right, PAD_EDGE_TOUCH_MM) else {
                continue;
            };
            let out_a = other_endpoint(left, junction);
            let out_b = other_endpoint(right, junction);
            if in_or_on_pad(out_a, outline) || in_or_on_pad(out_b, outline) {
                continue;
            }
            let va = Point::new(out_a.x - junction.x, out_a.y - junction.y);
            let vb = Point::new(out_b.x - junction.x, out_b.y - junction.y);
            let la = (va.x * va.x + va.y * va.y).sqrt();
            let lb = (vb.x * vb.x + vb.y * vb.y).sqrt();
            if la < 1e-12 || lb < 1e-12 {
                continue;
            }
            let cos = (va.x * vb.x + va.y * vb.y) / (la * lb);
            if cos > THROUGH_PATH_ANTI_PARALLEL_COS {
                continue;
            }
            used[i] = true;
            used[j] = true;
            extra += left.width;
            break;
        }
    }
    extra
}

/// Width of tracks whose copper overlaps the pad while their centreline stays outside it.
///
/// # Rules
/// - Tracks joined within reach of the pad are one contact and count once, at the widest.
/// - A contact that continues a track in `crossing` adds nothing; that track is counted.
fn edge_contact_width(
    layer_tracks: &[&Track],
    crossing: &[&Track],
    outline: &[Point],
    items: &[super::Copper],
) -> f64 {
    let mut waiting: Vec<&Track> = layer_tracks
        .iter()
        .copied()
        .filter(|t| {
            !in_or_on_pad(t.start, outline)
                && !segment_crosses_pad_outline(outline, t)
                && track_copper_meets_pad(outline, t, items)
        })
        .collect();
    let mut sum = 0.0;
    while let Some(first) = waiting.pop() {
        let mut contact = vec![first];
        let mut next = 0;
        while let Some(current) = contact.get(next).copied() {
            let (joined, rest): (Vec<&Track>, Vec<&Track>) = waiting
                .into_iter()
                .partition(|t| share_pad_contact(outline, current, t));
            waiting = rest;
            contact.extend(joined);
            next += 1;
        }
        let counted = contact
            .iter()
            .any(|t| crossing.iter().any(|c| share_pad_contact(outline, t, c)));
        if !counted {
            sum += contact.iter().map(|t| t.width).fold(0.0, f64::max);
        }
    }
    sum
}

/// Sum track widths for each separate track contact that leaves the pad.
fn track_width_sum(
    project: &Project,
    footprint: &Footprint,
    pad: &Pad,
    layer: Layer,
    items: &[super::Copper],
) -> f64 {
    let net = pad.net.unwrap_or(0);
    let outline = pad_outline_world(footprint, pad);
    let layer_tracks: Vec<&Track> = project
        .board
        .tracks
        .iter()
        .filter(|t| t.layer == layer && t.net == net)
        .collect();
    let crossing: Vec<&Track> = layer_tracks
        .iter()
        .copied()
        .filter(|t| segment_crosses_pad_outline(&outline, t))
        .collect();
    let crossed = crossing.iter().map(|t| t.width).sum::<f64>();
    crossed - through_pad_outline_double_count(&crossing, &outline)
        + edge_contact_width(&layer_tracks, &crossing, &outline, items)
}

fn pour_width(
    project: &Project,
    footprint: &Footprint,
    pad: &Pad,
    layer: Layer,
) -> Result<f64, String> {
    let net = pad.net.unwrap_or(0);
    if net == 0 {
        return Ok(0.0);
    }
    let at = footprint.pad_world_position(pad);
    let mut sum = 0.0;
    for zone in project
        .board
        .zones
        .iter()
        .filter(|z| z.filled && z.layer == layer && z.net == net)
    {
        let settings = zone.pour_settings();
        if settings.pad_connect == ZoneConnect::None {
            continue;
        }
        let fill = pcbcraft_doc::zone_fill(project, zone)?;
        if !fill.contains(at) {
            continue;
        }
        match settings.pad_connect {
            ZoneConnect::Solid => {
                let (w, h) = pad_size_mm(pad);
                sum += w.max(h);
            }
            ZoneConnect::Relief => {
                sum += f64::from(settings.spokes) * settings.spoke_width;
            }
            ZoneConnect::None => {}
        }
    }
    Ok(sum)
}

fn pad_connection_width(
    project: &Project,
    footprint: &Footprint,
    pad: &Pad,
    items: &[super::Copper],
) -> Option<(f64, Layer)> {
    if !footprint.pad_on_copper(pad, project.face_layer(footprint.pad_layer(pad))) {
        return None;
    }
    let layer = project.face_layer(footprint.pad_layer(pad));
    let tracks = track_width_sum(project, footprint, pad, layer, items);
    let pours = pour_width(project, footprint, pad, layer).ok()?;
    if tracks + pours <= 0.0 {
        return None;
    }
    Some((tracks + pours, layer))
}
