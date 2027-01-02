//! Differential-pair impedance target checks from edge-coupled microstrip estimates.
use crate::Finding;
use crate::FindingMarkers;
use pcbcraft_doc::{DiffPair, Id, Layer, Project, Track};
use pcbcraft_geom::Point;
use pcbcraft_geom::impedance as imp;
use std::collections::{BTreeMap, BTreeSet};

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

fn node_index(nodes: &mut Vec<Point>, at: Point) -> usize {
    if let Some(i) = nodes.iter().position(|n| n.distance(at) <= NODE_MERGE_MM) {
        return i;
    }
    nodes.push(at);
    nodes.len() - 1
}

fn pad_positions_on_net(project: &Project, net: Id) -> Vec<Point> {
    let mut out = Vec::new();
    for footprint in &project.board.footprints {
        for pad in &footprint.pads {
            if pad.net == Some(net) {
                out.push(footprint.pad_world_position(pad));
            }
        }
    }
    out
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
    let pad_pts = pad_positions_on_net(project, net);
    if pad_pts.len() < 2 {
        return sum_all;
    }
    let mut nodes: Vec<Point> = vec![];
    let mut adj: Vec<Vec<(usize, f64)>> = vec![];
    for track in &tracks {
        let a = node_index(&mut nodes, track.start);
        let b = node_index(&mut nodes, track.end);
        if a >= adj.len() {
            adj.resize(nodes.len(), vec![]);
        }
        if b >= adj.len() {
            adj.resize(nodes.len(), vec![]);
        }
        if a == b {
            continue;
        }
        let len = track.length();
        adj[a].push((b, len));
        adj[b].push((a, len));
    }
    if adj.is_empty() {
        return sum_all;
    }
    let mut pad_nodes: BTreeSet<usize> = BTreeSet::new();
    for at in pad_pts {
        if let Some(i) = nodes.iter().position(|n| n.distance(at) <= NODE_MERGE_MM)
            && !adj[i].is_empty()
        {
            pad_nodes.insert(i);
        }
    }
    let endpoints: Vec<usize> = if pad_nodes.len() >= 2 {
        pad_nodes.into_iter().collect()
    } else {
        let leaves: Vec<usize> = (0..adj.len()).filter(|i| adj[*i].len() == 1).collect();
        if leaves.len() < 2 {
            return sum_all;
        }
        leaves
    };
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
