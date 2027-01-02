//! Differential-pair impedance target checks from edge-coupled microstrip estimates.
use crate::Finding;
use crate::FindingMarkers;
use pcbcraft_doc::{DiffPair, Id, Layer, Project, Track};
use pcbcraft_geom::impedance as imp;
use pcbcraft_geom::{Point, point_segment};
use std::collections::BTreeMap;

fn dielectric_for(p: &Project, layer: Layer) -> (f64, f64) {
    p.dielectric_beside(&p.layer_name(layer))
        .unwrap_or((p.board.thickness, p.board.er))
}

fn dominant_layer(p: &Project, net_p: Id, net_n: Id) -> Option<Layer> {
    let mut per_layer: BTreeMap<Layer, f64> = BTreeMap::new();
    for track in p
        .board
        .tracks
        .iter()
        .filter(|t| t.net == net_p || t.net == net_n)
    {
        *per_layer.entry(track.layer).or_default() += track.length();
    }
    per_layer
        .into_iter()
        .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
        .map(|(layer, _)| layer)
}

fn routed_width_on_layer(p: &Project, net_p: Id, net_n: Id, layer: Layer) -> Option<f64> {
    p.board
        .tracks
        .iter()
        .filter(|t| t.layer == layer && (t.net == net_p || t.net == net_n))
        .map(|t| t.width)
        .fold(None, |best: Option<f64>, w| match best {
            Some(b) if b >= w => Some(b),
            _ => Some(w),
        })
}

fn estimate_diff_ohm(p: &Project, width: f64, gap: f64, layer: Layer) -> Option<f64> {
    let (height, er) = dielectric_for(p, layer);
    let coupled = imp::coupled_microstrip(width, gap, height, er)?;
    let z = coupled.z_diff();
    z.is_finite().then_some(z)
}

fn outside_tolerance(estimated: f64, target: f64, tolerance: f64) -> bool {
    let band = target * tolerance;
    (estimated - target).abs() > band + 1e-6
}

/// Track ends closer than this share one graph node, in millimetres.
const NODE_MERGE_MM: f64 = 1e-6;
/// Pad and track-body attachment slack, in millimetres.
const ENDPOINT_ATTACH_EPS: f64 = 1e-6;

struct NetPad {
    center: Point,
    radius: f64,
}

fn net_pads_on_net(project: &Project, net: Id) -> Vec<NetPad> {
    let mut out = Vec::new();
    for footprint in &project.board.footprints {
        for pad in &footprint.pads {
            if pad.net == Some(net) {
                out.push(NetPad {
                    center: footprint.pad_world_position(pad),
                    radius: pad.bounding_radius(),
                });
            }
        }
    }
    out
}

fn pad_index_at(pads: &[NetPad], point: Point) -> Option<usize> {
    pads.iter()
        .position(|p| point.distance(p.center) <= p.radius + ENDPOINT_ATTACH_EPS)
}

fn node_index(nodes: &mut Vec<Point>, at: Point) -> usize {
    if let Some(i) = nodes.iter().position(|n| n.distance(at) <= NODE_MERGE_MM) {
        return i;
    }
    nodes.push(at);
    nodes.len() - 1
}

fn resolve_loose_end_on_pad(
    nodes: &mut Vec<Point>,
    pad_to_node: &mut BTreeMap<usize, usize>,
    pads: &[NetPad],
    at: Point,
) -> usize {
    if let Some(pi) = pad_index_at(pads, at) {
        if let Some(&n) = pad_to_node.get(&pi) {
            return n;
        }
        let n = nodes.len();
        nodes.push(pads[pi].center);
        pad_to_node.insert(pi, n);
        return n;
    }
    node_index(nodes, at)
}

fn track_endpoint_joined(tracks: &[&Track], track_idx: usize, at: Point) -> bool {
    for (j, tj) in tracks.iter().enumerate() {
        if j == track_idx {
            continue;
        }
        if tj.start.distance(at) <= NODE_MERGE_MM || tj.end.distance(at) <= NODE_MERGE_MM {
            return true;
        }
        if track_body_parameter(at, tj).is_some() {
            return true;
        }
    }
    false
}

fn point_on_track(track: &Track, t: f64) -> Point {
    Point::new(
        track.start.x + t * (track.end.x - track.start.x),
        track.start.y + t * (track.end.y - track.start.y),
    )
}

/// Parameter along the track centreline when `point` lies on the copper body.
fn track_body_parameter(point: Point, track: &Track) -> Option<f64> {
    if point_segment(point, track.start, track.end) > track.width / 2.0 + ENDPOINT_ATTACH_EPS {
        return None;
    }
    let dx = track.end.x - track.start.x;
    let dy = track.end.y - track.start.y;
    let len2 = dx * dx + dy * dy;
    if len2 < 1e-20 {
        return None;
    }
    let t = ((point.x - track.start.x) * dx + (point.y - track.start.y) * dy) / len2;
    if t <= ENDPOINT_ATTACH_EPS || t >= 1.0 - ENDPOINT_ATTACH_EPS {
        return None;
    }
    Some(t)
}

fn add_undirected_edge(
    adj: &mut [Vec<(usize, f64)>],
    node_count: usize,
    a: usize,
    b: usize,
    len: f64,
) {
    if a == b || !len.is_finite() || len < 0.0 || a >= node_count || b >= node_count {
        return;
    }
    adj[a].push((b, len));
    adj[b].push((a, len));
}

/// Pad graph nodes that are link ends (one incident edge), not through pads.
fn link_end_pad_nodes(
    adj: &[Vec<(usize, f64)>],
    pad_to_node: &BTreeMap<usize, usize>,
) -> Vec<usize> {
    pad_to_node
        .values()
        .copied()
        .filter(|&n| n < adj.len() && adj[n].len() == 1)
        .collect()
}

/// Shortest routed length between two nodes in a tiny adjacency list.
fn graph_distance(adj: &[Vec<(usize, f64)>], from: usize, to: usize) -> Option<f64> {
    if from >= adj.len() || to >= adj.len() {
        return None;
    }
    if from == to {
        return Some(0.0);
    }
    let mut dist = vec![f64::INFINITY; adj.len()];
    let mut done = vec![false; adj.len()];
    dist[from] = 0.0;
    for _ in 0..adj.len() {
        let u = (0..adj.len()).filter(|i| !done[*i]).min_by(|a, b| {
            dist[*a]
                .partial_cmp(&dist[*b])
                .unwrap_or(std::cmp::Ordering::Equal)
        })?;
        if !dist[u].is_finite() {
            break;
        }
        if u == to {
            return Some(dist[u]);
        }
        done[u] = true;
        for (v, weight) in &adj[u] {
            if *v >= adj.len() || !weight.is_finite() || *weight < 0.0 {
                continue;
            }
            let next = dist[u] + weight;
            if next < dist[*v] {
                dist[*v] = next;
            }
        }
    }
    None
}

/// Routed length between the link ends of `net`, excluding side branches and stubs.
fn net_link_path_length(project: &Project, net: Id) -> f64 {
    let tracks: Vec<&Track> = project
        .board
        .tracks
        .iter()
        .filter(|t| t.net == net)
        .collect();
    if tracks.is_empty() {
        return 0.0;
    }
    let sum_all = tracks.iter().map(|t| t.length()).sum::<f64>();
    let pads = net_pads_on_net(project, net);
    if pads.len() < 2 {
        return sum_all;
    }
    let mut nodes: Vec<Point> = vec![];
    let mut adj: Vec<Vec<(usize, f64)>> = vec![];
    let mut pad_to_node: BTreeMap<usize, usize> = BTreeMap::new();
    let track_count = tracks.len();
    let mut split_t: Vec<Vec<f64>> = vec![vec![0.0, 1.0]; track_count];
    for (i, ti) in tracks.iter().enumerate() {
        for end in [ti.start, ti.end] {
            for (j, tj) in tracks.iter().enumerate() {
                if i == j {
                    continue;
                }
                if let Some(t) = track_body_parameter(end, tj) {
                    split_t[j].push(t);
                }
            }
        }
    }
    for params in &mut split_t {
        params.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        params.dedup_by(|a, b| (*a - *b).abs() <= ENDPOINT_ATTACH_EPS);
    }
    for (i, track) in tracks.iter().enumerate() {
        for window in split_t[i].windows(2) {
            let t0 = window[0];
            let t1 = window[1];
            let len = (t1 - t0) * track.length();
            let p0 = point_on_track(track, t0);
            let p1 = point_on_track(track, t1);
            let loose0 = t0 <= ENDPOINT_ATTACH_EPS && !track_endpoint_joined(&tracks, i, p0);
            let loose1 = t1 >= 1.0 - ENDPOINT_ATTACH_EPS && !track_endpoint_joined(&tracks, i, p1);
            let a = if loose0 {
                resolve_loose_end_on_pad(&mut nodes, &mut pad_to_node, &pads, p0)
            } else {
                node_index(&mut nodes, p0)
            };
            let b = if loose1 {
                resolve_loose_end_on_pad(&mut nodes, &mut pad_to_node, &pads, p1)
            } else {
                node_index(&mut nodes, p1)
            };
            if adj.len() < nodes.len() {
                adj.resize(nodes.len(), vec![]);
            }
            add_undirected_edge(&mut adj, nodes.len(), a, b, len);
        }
    }
    if adj.is_empty() || adj.iter().all(|edges| edges.is_empty()) {
        return sum_all;
    }
    let pad_endpoints: Vec<usize> = pad_to_node.values().copied().collect();
    let link_ends = link_end_pad_nodes(&adj, &pad_to_node);
    let endpoints: Vec<usize> = if link_ends.len() >= 2 {
        link_ends
    } else if pad_endpoints.len() >= 2 {
        pad_endpoints
    } else {
        let leaves: Vec<usize> = (0..adj.len()).filter(|i| adj[*i].len() == 1).collect();
        if leaves.len() < 2 {
            return sum_all;
        }
        leaves
    };
    if pad_to_node.len() >= 2 {
        for (i, &from) in endpoints.iter().enumerate() {
            for &to in &endpoints[(i + 1)..] {
                if graph_distance(&adj, from, to).is_none() {
                    return sum_all;
                }
            }
        }
    }
    let mut longest = 0.0_f64;
    let mut any = false;
    for (i, &from) in endpoints.iter().enumerate() {
        for &to in &endpoints[(i + 1)..] {
            if let Some(dist) = graph_distance(&adj, from, to) {
                any = true;
                longest = longest.max(dist);
            }
        }
    }
    if any && longest >= 1e-9 {
        longest
    } else {
        sum_all
    }
}

fn pair_routed_length(project: &Project, pair: &DiffPair) -> f64 {
    net_link_path_length(project, pair.net_p).max(net_link_path_length(project, pair.net_n))
}

/// Routed length, trace width and dielectric height for eye estimates on `pair`.
pub fn routed_channel_dims(project: &Project, pair: &DiffPair) -> Option<(f64, f64, f64)> {
    let layer = dominant_layer(project, pair.net_p, pair.net_n)?;
    let width = routed_width_on_layer(project, pair.net_p, pair.net_n, layer)?;
    let (height, _) = dielectric_for(project, layer);
    let length = pair_routed_length(project, pair);
    if length < 1e-6 || width <= 0.0 || !height.is_finite() || height <= 0.0 {
        return None;
    }
    Some((length, width, height))
}

/// Routed width and differential impedance the check judges `pair` by.
pub(super) fn estimate(project: &Project, pair: &DiffPair) -> Option<(f64, f64)> {
    let layer = dominant_layer(project, pair.net_p, pair.net_n)?;
    let width = routed_width_on_layer(project, pair.net_p, pair.net_n, layer)?;
    let ohms = estimate_diff_ohm(project, width, pair.gap, layer)?;
    Some((width, ohms))
}

pub fn findings(project: &Project) -> Vec<Finding> {
    let mut result = Vec::new();
    for pair in &project.board.diff_pairs {
        let Some(target) = pair.target_impedance else {
            continue;
        };
        let tolerance = pair.impedance_tolerance.unwrap_or(0.0);
        let Some(layer) = dominant_layer(project, pair.net_p, pair.net_n) else {
            continue;
        };
        let Some(width) = routed_width_on_layer(project, pair.net_p, pair.net_n, layer) else {
            continue;
        };
        let Some(estimated) = estimate_diff_ohm(project, width, pair.gap, layer) else {
            continue;
        };
        if !outside_tolerance(estimated, target, tolerance) {
            continue;
        }
        let layer_name = project.layer_name(layer);
        result.push(Finding {
            code: "diffpair_impedance",
            severity: project.rule_severity("diffpair_impedance", "error"),
            message: format!(
                "{}: differential impedance on {layer_name} is about {estimated:.1} ohm, target {target:.1} ohm within {pct:.0}% tolerance (width {width:.3} mm, gap {gap:.3} mm)",
                pair.name,
                estimated = estimated,
                target = target,
                pct = tolerance * 100.0,
                width = width,
                gap = pair.gap,
            ),
            objects: vec![pair.net_p, pair.net_n],
            hint: None,
            markers: FindingMarkers::default(),
        });
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use pcbcraft_doc::{DiffPair, Net, Track};

    fn usb_pair_project(width: f64) -> Project {
        let mut p = Project::default();
        p.board.thickness = 1.6;
        p.board.er = 4.5;
        p.nets.push(Net {
            id: 1,
            name: "USB_D+".into(),
            ..Default::default()
        });
        p.nets.push(Net {
            id: 2,
            name: "USB_D-".into(),
            ..Default::default()
        });
        p.board.diff_pairs.push(DiffPair {
            id: 10,
            name: "USB".into(),
            net_p: 1,
            net_n: 2,
            gap: 0.4,
            length_tolerance: None,
            profile: None,
            target_impedance: Some(90.0),
            impedance_tolerance: Some(0.1),
            equal_vias: Default::default(),
            max_uncoupled_length: Default::default(),
            skew_limit_mm: Default::default(),
            skew_limit_ps: Default::default(),
        });
        for (id, net) in [(100, 1), (101, 2)] {
            p.board.tracks.push(Track {
                id,
                net,
                layer: Layer::Front,
                width,
                start: pcbcraft_geom::Point::new(0.0, 0.0),
                end: pcbcraft_geom::Point::new(10.0, 0.0),
                arc: None,
                preserved: Default::default(),
            });
        }
        p
    }

    #[test]
    fn pair_with_target_flags_when_estimate_misses() {
        let p = usb_pair_project(3.0);
        let codes: Vec<_> = findings(&p).into_iter().map(|f| f.code).collect();
        assert!(codes.contains(&"diffpair_impedance"));
    }

    #[test]
    fn pair_at_target_width_passes() {
        let p = usb_pair_project(1.6);
        assert!(findings(&p).is_empty());
    }

    #[test]
    fn routed_channel_dims_match_the_usb_fixture() -> Result<(), String> {
        let p = usb_pair_project(1.6);
        let pair = &p.board.diff_pairs[0];
        let Some((length, width, height)) = routed_channel_dims(&p, pair) else {
            return Err("routed usb pair should yield dims".into());
        };
        assert!((length - 10.0).abs() < 1e-6);
        assert!((width - 1.6).abs() < 1e-6);
        assert!((height - 1.6).abs() < 1e-6);
        Ok(())
    }

    #[test]
    fn pair_without_target_is_silent() {
        let mut p = usb_pair_project(3.0);
        p.board.diff_pairs[0].target_impedance = None;
        p.board.diff_pairs[0].impedance_tolerance = None;
        assert!(findings(&p).is_empty());
    }

    #[test]
    fn branch_free_route_length_unchanged_from_before() -> Result<(), String> {
        let p = usb_pair_project(1.6);
        let pair = &p.board.diff_pairs[0];
        let Some((length, _, _)) = routed_channel_dims(&p, pair) else {
            return Err("branch-free usb pair should yield dims".into());
        };
        assert!(
            (length - 10.0).abs() < 1e-6,
            "expected 10 mm channel, got {length}"
        );
        Ok(())
    }

    fn paired_routed_project(main_mm: f64, width: f64) -> Result<Project, String> {
        use pcbcraft_doc::{Footprint, Pad, component_template};
        let mut p = Project::default();
        p.board.thickness = 1.6;
        p.board.er = 4.5;
        p.nets.push(Net {
            id: 1,
            name: "USB_D+".into(),
            ..Default::default()
        });
        p.nets.push(Net {
            id: 2,
            name: "USB_D-".into(),
            ..Default::default()
        });
        p.board.diff_pairs.push(DiffPair {
            id: 10,
            name: "USB".into(),
            net_p: 1,
            net_n: 2,
            gap: 0.4,
            length_tolerance: None,
            profile: None,
            target_impedance: Some(90.0),
            impedance_tolerance: Some(0.1),
            equal_vias: Default::default(),
            max_uncoupled_length: Default::default(),
            skew_limit_mm: Default::default(),
            skew_limit_ps: Default::default(),
        });
        let pad_at = |p: &mut Project, component: Id, footprint: Id, net: Id, at: Point| {
            if let Some(mut c) =
                component_template("resistor", component, format!("R{component}"), at)
            {
                for pin in &mut c.pins {
                    pin.net = Some(net);
                }
                p.components.push(c);
            }
            p.board.footprints.push(Footprint {
                preserved: pcbcraft_doc::PreservedSource::default(),
                id: footprint,
                component,
                position: at,
                rotation: 0.0,
                locked: None,
                side: None,
                pads: vec![Pad {
                    number: "1".into(),
                    offset: Point::default(),
                    diameter: 1.0,
                    net: Some(net),
                    geometry: None,
                    castellated: Default::default(),
                }],
            });
        };
        pad_at(&mut p, 20, 12, 1, Point::new(10.0, 10.0));
        pad_at(&mut p, 21, 13, 1, Point::new(10.0 + main_mm, 10.0));
        pad_at(&mut p, 22, 14, 2, Point::new(10.0, 10.4));
        pad_at(&mut p, 23, 15, 2, Point::new(10.0 + main_mm, 10.4));
        let track = |p: &mut Project, id: Id, net: Id, a: Point, b: Point| {
            p.board.tracks.push(Track {
                id,
                net,
                layer: Layer::Front,
                width,
                start: a,
                end: b,
                arc: None,
                preserved: Default::default(),
            });
        };
        track(
            &mut p,
            100,
            1,
            Point::new(10.0, 10.0),
            Point::new(10.0 + main_mm / 2.0, 10.0),
        );
        track(
            &mut p,
            101,
            1,
            Point::new(10.0 + main_mm / 2.0, 10.0),
            Point::new(10.0 + main_mm, 10.0),
        );
        track(
            &mut p,
            102,
            2,
            Point::new(10.0, 10.4),
            Point::new(10.0 + main_mm / 2.0, 10.4),
        );
        track(
            &mut p,
            103,
            2,
            Point::new(10.0 + main_mm / 2.0, 10.4),
            Point::new(10.0 + main_mm, 10.4),
        );
        p.validate()?;
        Ok(p)
    }

    #[test]
    fn stub_on_one_net_matches_route_without_stub() -> Result<(), String> {
        let base = paired_routed_project(20.0, 0.35)?;
        let pair = &base.board.diff_pairs[0];
        let base_len = routed_channel_dims(&base, pair)
            .ok_or("base pair should yield dims")?
            .0;
        let mut with_stub = paired_routed_project(20.0, 0.35)?;
        with_stub.board.tracks.push(Track {
            id: 200,
            net: 1,
            layer: Layer::Front,
            width: 0.35,
            start: Point::new(20.0, 10.0),
            end: Point::new(20.0, 14.0),
            arc: None,
            preserved: Default::default(),
        });
        with_stub.validate()?;
        let stub_len = routed_channel_dims(&with_stub, pair)
            .ok_or("stubbed pair should yield dims")?
            .0;
        assert!(
            (stub_len - base_len).abs() < 1e-6,
            "stub should not change channel length: {stub_len} vs {base_len}"
        );
        Ok(())
    }

    #[test]
    fn bend_inside_end_pad_keeps_full_route_length() -> Result<(), String> {
        use pcbcraft_doc::{Footprint, Pad, component_template};
        let mut p = Project::default();
        p.nets.push(Net {
            id: 1,
            name: "LN".into(),
            ..Default::default()
        });
        let pad_at = |p: &mut Project, component: Id, footprint: Id, at: Point| {
            if let Some(mut c) =
                component_template("resistor", component, format!("R{component}"), at)
            {
                for pin in &mut c.pins {
                    pin.net = Some(1);
                }
                p.components.push(c);
            }
            p.board.footprints.push(Footprint {
                preserved: pcbcraft_doc::PreservedSource::default(),
                id: footprint,
                component,
                position: at,
                rotation: 0.0,
                locked: None,
                side: None,
                pads: vec![Pad {
                    number: "1".into(),
                    offset: Point::default(),
                    diameter: 1.0,
                    net: Some(1),
                    geometry: None,
                    castellated: Default::default(),
                }],
            });
        };
        pad_at(&mut p, 20, 11, Point::new(0.0, 10.0));
        pad_at(&mut p, 21, 12, Point::new(20.0, 10.0));
        for (id, a, b) in [
            (100, (0.0, 10.0), (0.4, 10.0)),
            (101, (0.4, 10.0), (20.0, 10.0)),
        ] {
            p.board.tracks.push(Track {
                id,
                net: 1,
                layer: Layer::Front,
                width: 0.35,
                start: Point::new(a.0, a.1),
                end: Point::new(b.0, b.1),
                arc: None,
                preserved: Default::default(),
            });
        }
        p.validate()?;
        let length = net_link_path_length(&p, 1);
        assert!(
            (length - 20.0).abs() < 1e-6,
            "bend inside the start pad should still sum to 20 mm, got {length}"
        );
        Ok(())
    }

    #[test]
    fn segments_on_middle_pad_count_full_route_length() -> Result<(), String> {
        use pcbcraft_doc::{Footprint, Pad, component_template};
        let mut p = Project::default();
        p.board.thickness = 1.6;
        p.board.er = 4.5;
        p.nets.push(Net {
            id: 1,
            name: "LN".into(),
            ..Default::default()
        });
        let pad_at = |p: &mut Project, component: Id, footprint: Id, at: Point| {
            if let Some(mut c) =
                component_template("resistor", component, format!("R{component}"), at)
            {
                for pin in &mut c.pins {
                    pin.net = Some(1);
                }
                p.components.push(c);
            }
            p.board.footprints.push(Footprint {
                preserved: pcbcraft_doc::PreservedSource::default(),
                id: footprint,
                component,
                position: at,
                rotation: 0.0,
                locked: None,
                side: None,
                pads: vec![Pad {
                    number: "1".into(),
                    offset: Point::default(),
                    diameter: 1.0,
                    net: Some(1),
                    geometry: None,
                    castellated: Default::default(),
                }],
            });
        };
        pad_at(&mut p, 20, 11, Point::new(0.0, 10.0));
        pad_at(&mut p, 21, 12, Point::new(10.0, 10.0));
        pad_at(&mut p, 22, 13, Point::new(20.0, 10.0));
        for (id, a, b) in [
            (100, (0.0, 10.0), (9.8, 10.0)),
            (101, (10.2, 10.0), (20.0, 10.0)),
        ] {
            p.board.tracks.push(Track {
                id,
                net: 1,
                layer: Layer::Front,
                width: 0.35,
                start: Point::new(a.0, a.1),
                end: Point::new(b.0, b.1),
                arc: None,
                preserved: Default::default(),
            });
        }
        p.validate()?;
        let length = net_link_path_length(&p, 1);
        assert!(
            (length - 19.6).abs() < 1e-6,
            "both legs through the middle pad should sum to 19.6 mm, got {length}"
        );
        Ok(())
    }

    #[test]
    fn stub_from_off_center_pad_end_is_excluded() -> Result<(), String> {
        let mut p = paired_routed_project(20.0, 0.35)?;
        let first = p
            .board
            .tracks
            .iter_mut()
            .find(|t| t.id == 100)
            .ok_or("missing main leg")?;
        first.start = Point::new(10.2, 10.0);
        let first_n = p
            .board
            .tracks
            .iter_mut()
            .find(|t| t.id == 102)
            .ok_or("missing paired leg")?;
        first_n.start = Point::new(10.2, 10.4);
        p.board.tracks.push(Track {
            id: 202,
            net: 1,
            layer: Layer::Front,
            width: 0.35,
            start: Point::new(28.0, 10.0),
            end: Point::new(28.0, 15.0),
            arc: None,
            preserved: Default::default(),
        });
        p.validate()?;
        let pair = &p.board.diff_pairs[0];
        let length = routed_channel_dims(&p, pair)
            .ok_or("pair should yield dims")?
            .0;
        assert!(
            (length - 19.8).abs() < 1e-6,
            "stub at a T junction should not add length; got {length}"
        );
        Ok(())
    }

    #[test]
    fn branched_route_uses_link_ends_not_side_branches() -> Result<(), String> {
        let mut p = paired_routed_project(20.0, 0.35)?;
        p.board.tracks.push(Track {
            id: 201,
            net: 1,
            layer: Layer::Front,
            width: 0.35,
            start: Point::new(20.0, 10.0),
            end: Point::new(25.0, 10.0),
            arc: None,
            preserved: Default::default(),
        });
        p.validate()?;
        let pair = &p.board.diff_pairs[0];
        let length = routed_channel_dims(&p, pair)
            .ok_or("branched pair should yield dims")?
            .0;
        assert!(
            (length - 20.0).abs() < 1e-6,
            "side branch should not add to channel length: {length}"
        );
        Ok(())
    }
}
