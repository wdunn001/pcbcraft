//! `thermal_imbalance`: small two-pad parts whose pads see very different copper width.
//!
//! # Rules
//! - Only surface footprints with exactly two pads, both surface mount, on the
//!   part side. Body span along pads must stay within a 1206-sized envelope.
//! - Per pad, on its copper layer: sum track widths that touch the pad, plus
//!   solid pour credit or thermal spoke width when poured copper covers the pad.
//! - One warning when the heavier connection is several times the lighter one.
//! - Code `thermal_imbalance`, default severity `warning` through
//!   `Project::rule_severity`. Objects are the footprint id.
//!
//! # Dependencies
//! - crates/rules/src/lib.rs (`copper`, `touching`)
//! - crates/doc/src/fill.rs (`zone_fill`, `ZoneFill`)
//!
//! # Do not
//! - Report through-hole or multi-pad packages here.
//! - Filter by `rule_disabled`; `drc` does that for every code.
use super::{Finding, FindingMarkers, copper, touching};
use pcbcraft_doc::{CopperZone, Footprint, Id, Layer, Pad, Project, ZoneConnect, ZoneFill};
use pcbcraft_geom::Point;
use std::collections::{BTreeMap, HashMap};

/// Longest chip body edge treated as a small part (1206 class), in millimetres.
const SMALL_CHIP_MAX_MM: f64 = 3.25;
/// Width ratio between pad connections that raises a warning.
const CONNECTION_RATIO: f64 = 5.0;

/// Counts from one thermal imbalance pass, for tests and timing notes.
pub struct ThermalImbalanceBench {
    /// DRC findings from the thermal imbalance check.
    pub findings: Vec<Finding>,
    /// How many zones had `zone_fill` run during this pass.
    pub zone_fill_computes: usize,
    /// How many track copper items were resolved by id index (one per candidate track).
    pub track_copper_lookups: usize,
    /// How many track iterations matched layer and net.
    pub matching_track_checks: usize,
    /// Length of the copper list built for the pass.
    pub copper_item_count: usize,
}

/// Runs the thermal imbalance check and returns findings plus internal counters.
pub fn thermal_imbalance_bench(project: &Project) -> Result<ThermalImbalanceBench, String> {
    let items = copper(project);
    let copper_item_count = items.len();
    let mut run = Run::new(project, &items);
    let findings = thermal_imbalance_findings_with_run(project, &mut run)?;
    Ok(ThermalImbalanceBench {
        findings,
        zone_fill_computes: run.zone_fill_computes,
        track_copper_lookups: run.track_copper_lookups,
        matching_track_checks: run.matching_track_checks,
        copper_item_count,
    })
}

/// DRC findings for uneven thermal connections on small two-pad footprints.
pub(crate) fn thermal_imbalance_findings(project: &Project) -> Vec<Finding> {
    thermal_imbalance_bench(project)
        .map(|b| b.findings)
        .unwrap_or_default()
}

struct Run<'a> {
    project: &'a Project,
    items: &'a [super::Copper],
    zone_fills: BTreeMap<Id, ZoneFill>,
    track_index: HashMap<Id, usize>,
    pad_index: HashMap<(Id, Layer, i64, i64), usize>,
    zone_fill_computes: usize,
    track_copper_lookups: usize,
    matching_track_checks: usize,
}

fn quantize_point(p: Point) -> (i64, i64) {
    let scale = 1_000_000.0;
    ((p.x * scale).round() as i64, (p.y * scale).round() as i64)
}

impl<'a> Run<'a> {
    fn new(project: &'a Project, items: &'a [super::Copper]) -> Self {
        let mut track_index = HashMap::new();
        let mut pad_index = HashMap::new();
        for (index, item) in items.iter().enumerate() {
            if item.pad {
                let (qx, qy) = quantize_point(item.start);
                pad_index.insert((item.id, item.layer, qx, qy), index);
            } else if item.outline.is_none() {
                track_index.entry(item.id).or_insert(index);
            }
        }
        Self {
            project,
            items,
            zone_fills: BTreeMap::new(),
            track_index,
            pad_index,
            zone_fill_computes: 0,
            track_copper_lookups: 0,
            matching_track_checks: 0,
        }
    }

    fn zone_fill_cached(&mut self, zone: &CopperZone) -> Result<&ZoneFill, String> {
        let id = zone.id;
        if !self.zone_fills.contains_key(&id) {
            let fill = pcbcraft_doc::zone_fill(self.project, zone)?;
            self.zone_fill_computes += 1;
            self.zone_fills.insert(id, fill);
        }
        self.zone_fills
            .get(&id)
            .ok_or_else(|| format!("zone {id} fill missing after cache insert"))
    }
}

fn thermal_imbalance_findings_with_run(
    project: &Project,
    run: &mut Run<'_>,
) -> Result<Vec<Finding>, String> {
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
        let Some((w_a, layer_a)) = pad_connection_width(project, footprint, pad_a, run)? else {
            continue;
        };
        let Some((w_b, _)) = pad_connection_width(project, footprint, pad_b, run)? else {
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
        if light <= 0.0 || heavy / light < CONNECTION_RATIO {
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
    Ok(result)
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

fn pad_copper_index(
    run: &Run<'_>,
    footprint: &Footprint,
    pad: &Pad,
    layer: Layer,
) -> Option<usize> {
    let at = footprint.pad_world_position(pad);
    let (qx, qy) = quantize_point(at);
    let key = (footprint.id, layer, qx, qy);
    run.pad_index.get(&key).copied()
}

fn track_width_sum(
    project: &Project,
    footprint: &Footprint,
    pad: &Pad,
    layer: Layer,
    run: &mut Run<'_>,
) -> f64 {
    let Some(pad_idx) = pad_copper_index(run, footprint, pad, layer) else {
        return 0.0;
    };
    let net = pad.net.unwrap_or(0);
    let mut sum = 0.0;
    for track in &project.board.tracks {
        if track.layer != layer || track.net != net {
            continue;
        }
        run.matching_track_checks += 1;
        run.track_copper_lookups += 1;
        let Some(&track_idx) = run.track_index.get(&track.id) else {
            continue;
        };
        if touching(&run.items[pad_idx], &run.items[track_idx]) {
            sum += track.width;
        }
    }
    sum
}

fn pour_width(
    footprint: &Footprint,
    pad: &Pad,
    layer: Layer,
    run: &mut Run<'_>,
) -> Result<f64, String> {
    let net = pad.net.unwrap_or(0);
    if net == 0 {
        return Ok(0.0);
    }
    let at = footprint.pad_world_position(pad);
    let mut sum = 0.0;
    for zone in run
        .project
        .board
        .zones
        .iter()
        .filter(|z| z.filled && z.layer == layer && z.net == net)
    {
        let settings = zone.pour_settings();
        if settings.pad_connect == ZoneConnect::None {
            continue;
        }
        let fill = run.zone_fill_cached(zone)?;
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
    run: &mut Run<'_>,
) -> Result<Option<(f64, Layer)>, String> {
    if !footprint.pad_on_copper(pad, project.face_layer(footprint.pad_layer(pad))) {
        return Ok(None);
    }
    let layer = project.face_layer(footprint.pad_layer(pad));
    let tracks = track_width_sum(project, footprint, pad, layer, run);
    let pours = pour_width(footprint, pad, layer, run).ok();
    let Some(pours) = pours else {
        return Ok(None);
    };
    if tracks + pours <= 0.0 {
        return Ok(None);
    }
    Ok(Some((tracks + pours, layer)))
}
