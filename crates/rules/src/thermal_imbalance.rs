//! `thermal_imbalance`: small two-pad parts whose pads see very different copper width.
//!
//! # Rules
//! - Only surface footprints with exactly two pads, both surface mount, on the
//!   part side. Body span along pads must stay within a 1206-sized envelope.
//! - Per pad, on its copper layer: sum the width of each track segment that
//!   crosses the pad outline from inside to outside, reached through wholly
//!   inside segments, plus solid pour credit or thermal spoke width when poured
//!   copper covers the pad. A straight track through the pad counts once.
//! - One warning when the heavier connection is several times the lighter one.
//! - Code `thermal_imbalance`, default severity `warning` through
//!   `Project::rule_severity`. Objects are the footprint id.
//!
//! # Dependencies
//! - crates/rules/src/lib.rs (`copper`, `touching`)
//! - crates/doc/src/fill.rs (`zone_fill`)
//!
//! # Do not
//! - Report through-hole or multi-pad packages here.
//! - Filter by `rule_disabled`; `drc` does that for every code.
use super::{Finding, FindingMarkers, copper, inside, touching};
use pcbcraft_doc::{Footprint, Layer, Pad, Project, Track, ZoneConnect};
use pcbcraft_geom::{Point, point_segment, segment_distance};
use std::collections::{HashSet, VecDeque};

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

fn same_point(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() < 1e-6 && (a.y - b.y).abs() < 1e-6
}

fn pad_copper<'a>(
    items: &'a [super::Copper],
    footprint: &Footprint,
    pad: &Pad,
    layer: Layer,
) -> Option<&'a super::Copper> {
    let at = footprint.pad_world_position(pad);
    items
        .iter()
        .find(|c| c.pad && c.id == footprint.id && c.layer == layer && same_point(c.start, at))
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

fn in_or_on_pad(point: Point, outline: &[Point]) -> bool {
    inside(point, outline) || on_outline_boundary(point, outline, PAD_EDGE_TOUCH_MM)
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

fn tracks_share_endpoint(a: &Track, b: &Track) -> bool {
    a.start.distance(b.start) < ENDPOINT_MERGE_MM
        || a.start.distance(b.end) < ENDPOINT_MERGE_MM
        || a.end.distance(b.start) < ENDPOINT_MERGE_MM
        || a.end.distance(b.end) < ENDPOINT_MERGE_MM
}

fn track_touches_pad(pad_item: &super::Copper, track: &Track, items: &[super::Copper]) -> bool {
    items
        .iter()
        .filter(|c| c.id == track.id && !c.pad && c.layer == track.layer)
        .any(|c| touching(pad_item, c))
}

fn shared_junction_on_pad(outline: &[Point], a: &Track, b: &Track) -> Option<Point> {
    let pairs = [
        (a.start, b.start),
        (a.start, b.end),
        (a.end, b.start),
        (a.end, b.end),
    ];
    pairs.into_iter().find_map(|(p, q)| {
        if p.distance(q) < ENDPOINT_MERGE_MM && in_or_on_pad(p, outline) {
            Some(p)
        } else {
            None
        }
    })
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
            let Some(junction) = shared_junction_on_pad(outline, left, right) else {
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

/// Sum track widths for each segment that crosses the pad outline from the pad side.
fn track_width_sum(
    project: &Project,
    footprint: &Footprint,
    pad: &Pad,
    layer: Layer,
    items: &[super::Copper],
) -> f64 {
    let Some(pad_item) = pad_copper(items, footprint, pad, layer) else {
        return 0.0;
    };
    let net = pad.net.unwrap_or(0);
    let outline = pad_outline_world(footprint, pad);
    let layer_tracks: Vec<&Track> = project
        .board
        .tracks
        .iter()
        .filter(|t| t.layer == layer && t.net == net)
        .collect();
    let mut seeds: HashSet<u64> = layer_tracks
        .iter()
        .filter(|t| track_touches_pad(pad_item, t, items))
        .map(|t| t.id)
        .collect();
    for t in &layer_tracks {
        if segment_crosses_pad_outline(&outline, t) {
            seeds.insert(t.id);
        }
    }
    if seeds.is_empty() {
        return 0.0;
    }
    let mut seen = HashSet::new();
    let mut queue = VecDeque::new();
    for &seed in &seeds {
        queue.push_back(seed);
    }
    let mut crossing = Vec::new();
    while let Some(id) = queue.pop_front() {
        if !seen.insert(id) {
            continue;
        }
        let Some(track) = layer_tracks.iter().find(|t| t.id == id) else {
            continue;
        };
        if segment_crosses_pad_outline(&outline, track) {
            crossing.push(*track);
        }
        for other in &layer_tracks {
            if other.id != id && tracks_share_endpoint(track, other) {
                queue.push_back(other.id);
            }
        }
    }
    let mut sum = crossing.iter().map(|t| t.width).sum::<f64>();
    sum -= through_pad_outline_double_count(&crossing, &outline);
    sum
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
        match settings.pad_connect {
            ZoneConnect::Solid if inside(at, &zone.outline) => {
                let (w, h) = pad_size_mm(pad);
                sum += w.max(h);
            }
            ZoneConnect::Relief => {
                let fill = pcbcraft_doc::zone_fill(project, zone)?;
                if fill.contains(at) {
                    sum += f64::from(settings.spokes) * settings.spoke_width;
                }
            }
            ZoneConnect::Solid | ZoneConnect::None => {}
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
