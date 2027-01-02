//! `thermal_imbalance`: small two-pad parts whose pads see very different copper width.
//!
//! # Rules
//! - Only surface footprints with exactly two pads, both surface mount, on the
//!   part side. Body span along pads must stay within a 1206-sized envelope.
//! - Per pad, on its copper layer: sum track widths that touch the pad, plus
//!   solid pour credit or reachable thermal spoke width when poured copper
//!   covers the pad.
//! - One warning when the heavier connection is several times the lighter one;
//!   thermal relief pours use a higher ratio than solid copper or tracks.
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
use super::{Finding, FindingMarkers, copper, touching};
use pcbcraft_doc::{Footprint, Layer, Pad, Project, ZoneConnect};
use pcbcraft_geom::Point;

/// Longest chip body edge treated as a small part (1206 class), in millimetres.
const SMALL_CHIP_MAX_MM: f64 = 3.25;
/// Width ratio between pad connections that raises a warning.
const CONNECTION_RATIO: f64 = 5.0;
/// Same check when the heavier join is mostly thermal spokes into a pour.
const RELIEF_IMBALANCE_RATIO: f64 = 6.5;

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
        let Some((tracks_a, relief_a, layer_a)) =
            pad_connection_width(project, footprint, pad_a, &items)
        else {
            continue;
        };
        let Some((tracks_b, relief_b, layer_b)) =
            pad_connection_width(project, footprint, pad_b, &items)
        else {
            continue;
        };
        if layer_a != layer_b {
            continue;
        }
        let w_a = tracks_a + relief_a;
        let w_b = tracks_b + relief_b;
        let (light, heavy, light_no, heavy_no, heavy_relief, heavy_tracks) = if w_a <= w_b {
            (w_a, w_b, &pad_a.number, &pad_b.number, relief_b, tracks_b)
        } else {
            (w_b, w_a, &pad_b.number, &pad_a.number, relief_a, tracks_a)
        };
        let ratio_limit = if heavy_relief > 0.0 && heavy_relief >= heavy_tracks {
            RELIEF_IMBALANCE_RATIO
        } else {
            CONNECTION_RATIO
        };
        if light <= 0.0 || heavy / light < ratio_limit {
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
    let mut sum = 0.0;
    for track in &project.board.tracks {
        if track.layer != layer || track.net != net {
            continue;
        }
        let Some(track_item) = items.iter().find(|c| c.id == track.id) else {
            continue;
        };
        if touching(pad_item, track_item) {
            sum += track.width;
        }
    }
    sum
}

fn pad_connection_width(
    project: &Project,
    footprint: &Footprint,
    pad: &Pad,
    items: &[super::Copper],
) -> Option<(f64, f64, Layer)> {
    if !footprint.pad_on_copper(pad, project.face_layer(footprint.pad_layer(pad))) {
        return None;
    }
    let layer = project.face_layer(footprint.pad_layer(pad));
    let tracks = track_width_sum(project, footprint, pad, layer, items);
    let relief = relief_pour_width(project, footprint, pad, layer).ok()?;
    let solid = solid_pour_width(project, footprint, pad, layer).ok()?;
    if tracks + relief + solid <= 0.0 {
        return None;
    }
    Some((tracks + solid, relief, layer))
}

fn solid_pour_width(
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
        if settings.pad_connect != ZoneConnect::Solid {
            continue;
        }
        let fill = pcbcraft_doc::zone_fill(project, zone)?;
        if !fill.contains(at) {
            continue;
        }
        let (w, h) = pad_size_mm(pad);
        sum += w.max(h);
    }
    Ok(sum)
}

fn relief_pour_width(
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
        if settings.pad_connect != ZoneConnect::Relief {
            continue;
        }
        let fill = pcbcraft_doc::zone_fill(project, zone)?;
        if !fill.contains(at) {
            continue;
        }
        let spokes = fill.relief_spokes_at(at);
        sum += f64::from(spokes) * settings.spoke_width;
    }
    Ok(sum)
}
