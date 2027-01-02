//! Ranked EMC risk list from layout estimates and existing signal checks.
//!
//! Context: issue #1348. Collects return path, crosstalk, electrically long nets,
//! length-group skew, switching-loop area and cable-connector filtering estimates,
//! scores each entry and sorts highest first.
//!
//! # Rules
//! - Score is `severity_base * detail`, then estimates use their own floor.
//! - `severity_base` is 80 for error, 40 for warning and 15 for info.
//! - Crosstalk multiplies by `1 + coupling_percent / 40` when the message names one.
//! - Electrically long nets multiply by `routed_mm / limit_mm` capped at 3.
//! - Length skew multiplies by `1 + skew_mm / 10`.
//! - Switching-loop score is the bounding-box area in mm² when above the limit.
//! - `measurement_needed` is true for coupling, loop area and cable-filter estimates.
//!
//! # Dependencies
//! - crates/rules/src/return_path.rs
//! - crates/rules/src/parallel_crosstalk.rs
//! - crates/rules/src/lib.rs (`drc`, `Finding`)
//! - crates/doc/src/component_kind.rs (`kind_matches`)
//!
//! # Do not
//! - Mutate the project or add DRC codes here.
use crate::decoupling::is_ground_name;
use crate::{Finding, drc};
use pcbcraft_doc::{Component, Id, Pin, Project, kind_matches};
use pcbcraft_geom::Point;
use serde::Serialize;
use std::collections::BTreeSet;

/// One ranked EMC risk line.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct EmcRisk {
    /// Stable kind string such as `parallel_crosstalk` or `switching_loop`.
    pub kind: &'static str,
    /// Sort key; higher is more severe.
    pub score: f64,
    /// True when only a bench measurement can confirm the estimate.
    pub measurement_needed: bool,
    /// Plain sentence for the UI and commands.
    pub message: String,
    /// Assumption text for estimate kinds; none for direct check findings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assumption: Option<String>,
    /// Related object ids.
    pub objects: Vec<Id>,
}

const DRC_EMC_CODES: &[&str] = &[
    "return_path",
    "parallel_crosstalk",
    "net_electrically_long",
    "length_group_skew",
];

/// Loop area above this limit is listed, in mm².
const SWITCHING_LOOP_LIMIT_MM2: f64 = 50.0;

/// Switching-loop geometry is taken within this radius of the regulator, in mm.
const LOOP_RADIUS_MM: f64 = 30.0;

/// Cable pins need a filter part within this radius on the board, in mm.
const CABLE_FILTER_RADIUS_MM: f64 = 15.0;

const LOOP_ASSUMPTION: &str = "Loop area is the bounding box of VIN, SW and GND copper within 30 mm of each buck; radiated emission needs a bench measurement.";

const FILTER_ASSUMPTION: &str = "Each off-board signal pin needs a capacitor to ground or a series inductor within 15 mm on the board; conducted emission needs a bench measurement.";

fn severity_base(severity: &str) -> f64 {
    match severity {
        "error" => 80.0,
        "warning" => 40.0,
        _ => 15.0,
    }
}

fn coupling_percent(message: &str) -> Option<f64> {
    let tail = message.split("coupling estimate ").nth(1)?;
    let num = tail.split('%').next()?.trim();
    num.parse().ok()
}

fn long_net_ratio(message: &str) -> Option<f64> {
    let routed = message
        .split("routed ")
        .nth(1)?
        .split(" mm")
        .next()?
        .trim()
        .parse::<f64>()
        .ok()?;
    let limit = message
        .split("longer than ")
        .nth(1)?
        .split(" mm")
        .next()?
        .trim()
        .parse::<f64>()
        .ok()?;
    if limit > 0.0 {
        Some((routed / limit).clamp(1.0, 3.0))
    } else {
        None
    }
}

fn skew_mm(message: &str) -> Option<f64> {
    let part = message.split(" differ by ").nth(1)?;
    let num = part.split(" mm").next()?.trim();
    num.parse().ok()
}

fn score_finding(finding: &Finding) -> f64 {
    let base = severity_base(&finding.severity);
    match finding.code {
        "parallel_crosstalk" => {
            let pct = coupling_percent(&finding.message).unwrap_or(5.0);
            base * (1.0 + pct / 40.0)
        }
        "net_electrically_long" => base * long_net_ratio(&finding.message).unwrap_or(1.2),
        "length_group_skew" => base * (1.0 + skew_mm(&finding.message).unwrap_or(1.0) / 10.0),
        _ => base,
    }
}

fn risk_from_finding(finding: &Finding) -> EmcRisk {
    let measurement_needed = finding.code == "parallel_crosstalk";
    EmcRisk {
        kind: finding.code,
        score: score_finding(finding),
        measurement_needed,
        message: finding.message.clone(),
        assumption: None,
        objects: finding.objects.clone(),
    }
}

fn footprint_anchor(project: &Project, component: Id) -> Option<Point> {
    project
        .board
        .footprints
        .iter()
        .find(|f| f.component == component)
        .map(|f| f.position)
}

fn pad_world(project: &Project, footprint_id: Id, pad: &pcbcraft_doc::Pad) -> Point {
    if let Some(fp) = project
        .board
        .footprints
        .iter()
        .find(|f| f.id == footprint_id)
    {
        let c = fp.rotation.to_radians().cos();
        let s = fp.rotation.to_radians().sin();
        let x = pad.offset.x * c - pad.offset.y * s + fp.position.x;
        let y = pad.offset.x * s + pad.offset.y * c + fp.position.y;
        Point::new(x, y)
    } else {
        pad.offset
    }
}

fn collect_net_points(
    project: &Project,
    nets: &BTreeSet<Id>,
    near: Point,
    radius_mm: f64,
) -> Vec<Point> {
    let mut out = vec![];
    let r2 = radius_mm * radius_mm;
    for track in &project.board.tracks {
        if !nets.contains(&track.net) {
            continue;
        }
        for p in [track.start, track.end] {
            if p.distance(near) <= radius_mm + 1e-6 {
                out.push(p);
            }
        }
    }
    for fp in &project.board.footprints {
        for pad in &fp.pads {
            if pad.net.is_some_and(|n| nets.contains(&n)) {
                let w = pad_world(project, fp.id, pad);
                if w.distance(near) <= radius_mm + 1e-6 {
                    out.push(w);
                }
            }
        }
    }
    if out.is_empty() {
        for track in &project.board.tracks {
            if nets.contains(&track.net) {
                out.push(track.start);
                out.push(track.end);
            }
        }
    }
    let _ = r2;
    out
}

fn bbox_area(points: &[Point]) -> f64 {
    if points.len() < 2 {
        return 0.0;
    }
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for p in points {
        min_x = min_x.min(p.x);
        min_y = min_y.min(p.y);
        max_x = max_x.max(p.x);
        max_y = max_y.max(p.y);
    }
    (max_x - min_x).max(0.1) * (max_y - min_y).max(0.1)
}

fn buck_loop_nets(project: &Project, c: &Component) -> Option<(Id, Id, Id)> {
    let vin = c
        .pins
        .iter()
        .find(|p| p.electrical_type == "power_in")
        .and_then(|p| p.net)?;
    let sw = c.pins.iter().find_map(|p| {
        let net = p.net?;
        if net == vin {
            return None;
        }
        let name = p.name.to_ascii_uppercase();
        if p.electrical_type == "power_out" || name == "SW" || name == "LX" || name == "OUT" {
            Some(net)
        } else {
            None
        }
    })?;
    let gnd = c.pins.iter().find_map(|p| {
        let net = p.net?;
        if net == vin || net == sw {
            return None;
        }
        let ground_pin = p.electrical_type == "power_in"
            && project
                .nets
                .iter()
                .find(|n| n.id == net)
                .is_some_and(|n| is_ground_name(&n.name));
        let passive_ground = p.electrical_type == "passive"
            && project
                .nets
                .iter()
                .find(|n| n.id == net)
                .is_some_and(|n| is_ground_name(&n.name));
        if ground_pin || passive_ground || is_ground_name(&p.name) {
            Some(net)
        } else {
            None
        }
    })?;
    Some((vin, sw, gnd))
}

fn switching_loop_estimates(project: &Project) -> Vec<EmcRisk> {
    if project.rule_disabled("switching_loop") {
        return vec![];
    }
    let mut out = vec![];
    for c in &project.components {
        if !kind_matches(&c.kind, "buck") {
            continue;
        }
        let Some((vin, sw, gnd)) = buck_loop_nets(project, c) else {
            continue;
        };
        let Some(anchor) = footprint_anchor(project, c.id) else {
            continue;
        };
        let nets: BTreeSet<Id> = [vin, sw, gnd].into_iter().collect();
        let points = collect_net_points(project, &nets, anchor, LOOP_RADIUS_MM);
        let area = bbox_area(&points);
        if area <= SWITCHING_LOOP_LIMIT_MM2 + 1e-6 {
            continue;
        }
        out.push(EmcRisk {
            kind: "switching_loop",
            score: area,
            measurement_needed: true,
            message: format!(
                "{} switching loop estimate {:.1} mm² (VIN, SW and GND within {:.0} mm)",
                c.reference, area, LOOP_RADIUS_MM
            ),
            assumption: Some(LOOP_ASSUMPTION.into()),
            objects: vec![c.id, vin, sw, gnd],
        });
    }
    out
}

fn is_filter_part(c: &Component) -> bool {
    kind_matches(&c.kind, "capacitor") || kind_matches(&c.kind, "inductor")
}

fn is_ground_net(project: &Project, net: Id) -> bool {
    is_ground_name(project.net_name(net))
}

fn capacitor_has_ground_terminal(
    project: &Project,
    fp: &pcbcraft_doc::Footprint,
    cable_net: Id,
) -> bool {
    fp.pads.iter().any(|pad| {
        pad.net
            .filter(|&n| n != cable_net)
            .is_some_and(|n| is_ground_net(project, n))
    })
}

fn filter_part_near_pin(
    project: &Project,
    part: &Component,
    fp: &pcbcraft_doc::Footprint,
    net: Id,
    at: Point,
) -> bool {
    for pad in &fp.pads {
        if pad.net != Some(net) {
            continue;
        }
        let w = pad_world(project, fp.id, pad);
        if w.distance(at) > CABLE_FILTER_RADIUS_MM + 1e-6 {
            continue;
        }
        if kind_matches(&part.kind, "capacitor") {
            if capacitor_has_ground_terminal(project, fp, net) {
                return true;
            }
        } else if kind_matches(&part.kind, "inductor") {
            return true;
        }
    }
    false
}

fn filter_parts_near_pin(project: &Project, net: Id, at: Point) -> bool {
    for fp in &project.board.footprints {
        let Some(part) = project.component(fp.component) else {
            continue;
        };
        if !is_filter_part(part) {
            continue;
        }
        if filter_part_near_pin(project, part, fp, net, at) {
            return true;
        }
    }
    false
}

fn connector_pin_world(project: &Project, component: Id, pin: &Pin) -> Option<Point> {
    let fp = project
        .board
        .footprints
        .iter()
        .find(|f| f.component == component)?;
    let pad = fp.pads.iter().find(|p| p.number == pin.number)?;
    Some(pad_world(project, fp.id, pad))
}

fn cable_filter_estimates(project: &Project) -> Vec<EmcRisk> {
    if project.rule_disabled("cable_filter") {
        return vec![];
    }
    let mut out = vec![];
    for c in &project.components {
        if !kind_matches(&c.kind, "connector") {
            continue;
        }
        let Some(_anchor) = footprint_anchor(project, c.id) else {
            continue;
        };
        for pin in &c.pins {
            let Some(net) = pin.net else {
                continue;
            };
            let net_name = project.net_name(net);
            if is_ground_name(net_name) {
                continue;
            }
            if matches!(
                pin.electrical_type.as_str(),
                "power_in" | "power_out" | "open_collector"
            ) {
                continue;
            }
            let Some(at) = connector_pin_world(project, c.id, pin) else {
                continue;
            };
            if filter_parts_near_pin(project, net, at) {
                continue;
            }
            out.push(EmcRisk {
                kind: "cable_filter",
                score: 48.0,
                measurement_needed: true,
                message: format!(
                    "{} pin {} on {} has no capacitor or inductor within {:.0} mm on the board",
                    c.reference, pin.number, net_name, CABLE_FILTER_RADIUS_MM
                ),
                assumption: Some(FILTER_ASSUMPTION.into()),
                objects: vec![c.id, net],
            });
        }
    }
    out
}

/// Ranked EMC risks for the project, highest score first.
pub fn emc_risks(project: &Project) -> Vec<EmcRisk> {
    let mut risks: Vec<EmcRisk> = drc(project)
        .into_iter()
        .filter(|f| DRC_EMC_CODES.contains(&f.code))
        .map(|f| risk_from_finding(&f))
        .collect();
    risks.extend(switching_loop_estimates(project));
    risks.extend(cable_filter_estimates(project));
    risks.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    risks
}

#[cfg(test)]
mod tests {
    use super::*;
    use pcbcraft_doc::{Footprint, Layer, Net, Pad, Project, Track, component_template};
    use pcbcraft_geom::Point;

    fn add_track(p: &mut Project, id: Id, net: Id, x0: f64, y0: f64, x1: f64, y1: f64) {
        p.board.tracks.push(Track {
            id: id + 100,
            net,
            start: Point::new(x0, y0),
            end: Point::new(x1, y1),
            width: 0.3,
            layer: Layer::Front,
            arc: None,
            preserved: Default::default(),
        });
    }

    fn buck_with_large_loop() -> Result<Project, String> {
        let mut p = Project::default();
        for (id, name) in [(1, "VIN"), (2, "SW"), (3, "GND")] {
            p.nets.push(Net {
                id,
                name: name.into(),
                ..Default::default()
            });
        }
        let at = Point::new(10.0, 10.0);
        let mut buck = component_template("buck", 10, "U1".into(), at).ok_or("buck template")?;
        if let Some(pn) = buck.pins.iter_mut().find(|p| p.number == "1") {
            pn.net = Some(1);
            pn.electrical_type = "power_in".into();
            pn.name = "VIN".into();
        }
        if let Some(pn) = buck.pins.iter_mut().find(|p| p.number == "2") {
            pn.net = Some(2);
            pn.electrical_type = "power_out".into();
            pn.name = "SW".into();
        }
        buck.pins.push(pcbcraft_doc::Pin {
            number: "3".into(),
            name: "GND".into(),
            offset: Point::new(0.0, -2.0),
            net: Some(3),
            electrical_type: "passive".into(),
            direction: None,
            unit: 1,
            appearances: vec![],
        });
        p.components.push(buck);
        p.board.footprints.push(Footprint {
            id: 60,
            component: 10,
            position: at,
            rotation: 0.0,
            locked: None,
            side: None,
            pads: vec![
                Pad {
                    number: "1".into(),
                    offset: Point::new(-1.0, 0.0),
                    diameter: 1.0,
                    net: Some(1),
                    castellated: None,
                    geometry: None,
                },
                Pad {
                    number: "2".into(),
                    offset: Point::new(1.0, 0.0),
                    diameter: 1.0,
                    net: Some(2),
                    castellated: None,
                    geometry: None,
                },
                Pad {
                    number: "3".into(),
                    offset: Point::new(0.0, -1.0),
                    diameter: 1.0,
                    net: Some(3),
                    castellated: None,
                    geometry: None,
                },
            ],
            preserved: Default::default(),
        });
        add_track(&mut p, 1, 1, 0.0, 0.0, 30.0, 0.0);
        add_track(&mut p, 2, 2, 0.0, 25.0, 30.0, 25.0);
        add_track(&mut p, 3, 3, 30.0, 0.0, 30.0, 25.0);
        p.validate().map_err(|e| e.to_string())?;
        Ok(p)
    }

    fn connector_without_filter() -> Result<Project, String> {
        let mut p = Project::default();
        p.nets.push(Net {
            id: 4,
            name: "CABLE".into(),
            ..Default::default()
        });
        let at = Point::new(50.0, 5.0);
        let mut j = component_template("connector", 20, "J1".into(), at).ok_or("connector")?;
        if let Some(pin) = j.pins.first_mut() {
            pin.net = Some(4);
            pin.electrical_type = "bidirectional".into();
        }
        p.components.push(j);
        p.board.footprints.push(Footprint {
            id: 70,
            component: 20,
            position: at,
            rotation: 0.0,
            locked: None,
            side: None,
            pads: vec![Pad {
                number: "1".into(),
                offset: Point::default(),
                diameter: 1.0,
                net: Some(4),
                castellated: None,
                geometry: None,
            }],
            preserved: Default::default(),
        });
        p.board.tracks.push(Track {
            id: 104,
            net: 4,
            start: Point::new(51.0, 5.0),
            end: Point::new(80.0, 5.0),
            width: 0.3,
            layer: Layer::Front,
            arc: None,
            preserved: Default::default(),
        });
        p.validate().map_err(|e| e.to_string())?;
        Ok(p)
    }

    fn buck_and_connector() -> Result<Project, String> {
        let mut p = Project::default();
        for (id, name) in [(1, "VIN"), (2, "SW"), (3, "GND"), (4, "CABLE")] {
            p.nets.push(Net {
                id,
                name: name.into(),
                ..Default::default()
            });
        }
        let at = Point::new(10.0, 10.0);
        let mut buck = component_template("buck", 10, "U1".into(), at).ok_or("buck template")?;
        if let Some(pn) = buck.pins.iter_mut().find(|p| p.number == "1") {
            pn.net = Some(1);
            pn.electrical_type = "power_in".into();
            pn.name = "VIN".into();
        }
        if let Some(pn) = buck.pins.iter_mut().find(|p| p.number == "2") {
            pn.net = Some(2);
            pn.electrical_type = "power_out".into();
            pn.name = "SW".into();
        }
        buck.pins.push(pcbcraft_doc::Pin {
            number: "3".into(),
            name: "GND".into(),
            offset: Point::new(0.0, -2.0),
            net: Some(3),
            electrical_type: "passive".into(),
            direction: None,
            unit: 1,
            appearances: vec![],
        });
        p.components.push(buck);
        let j_at = Point::new(50.0, 5.0);
        let mut j = component_template("connector", 20, "J1".into(), j_at).ok_or("connector")?;
        if let Some(pin) = j.pins.first_mut() {
            pin.net = Some(4);
            pin.electrical_type = "bidirectional".into();
        }
        p.components.push(j);
        p.board.footprints.push(Footprint {
            id: 60,
            component: 10,
            position: at,
            rotation: 0.0,
            locked: None,
            side: None,
            pads: vec![
                Pad {
                    number: "1".into(),
                    offset: Point::new(-1.0, 0.0),
                    diameter: 1.0,
                    net: Some(1),
                    castellated: None,
                    geometry: None,
                },
                Pad {
                    number: "2".into(),
                    offset: Point::new(1.0, 0.0),
                    diameter: 1.0,
                    net: Some(2),
                    castellated: None,
                    geometry: None,
                },
                Pad {
                    number: "3".into(),
                    offset: Point::new(0.0, -1.0),
                    diameter: 1.0,
                    net: Some(3),
                    castellated: None,
                    geometry: None,
                },
            ],
            preserved: Default::default(),
        });
        p.board.footprints.push(Footprint {
            id: 70,
            component: 20,
            position: j_at,
            rotation: 0.0,
            locked: None,
            side: None,
            pads: vec![Pad {
                number: "1".into(),
                offset: Point::default(),
                diameter: 1.0,
                net: Some(4),
                castellated: None,
                geometry: None,
            }],
            preserved: Default::default(),
        });
        add_track(&mut p, 1, 1, 0.0, 0.0, 30.0, 0.0);
        add_track(&mut p, 2, 2, 0.0, 25.0, 30.0, 25.0);
        add_track(&mut p, 3, 3, 30.0, 0.0, 30.0, 25.0);
        p.board.tracks.push(Track {
            id: 104,
            net: 4,
            start: Point::new(51.0, 5.0),
            end: Point::new(80.0, 5.0),
            width: 0.3,
            layer: Layer::Front,
            arc: None,
            preserved: Default::default(),
        });
        p.validate().map_err(|e| e.to_string())?;
        Ok(p)
    }

    #[test]
    fn a_large_switching_loop_is_listed() -> Result<(), String> {
        let p = buck_with_large_loop()?;
        let loops: Vec<_> = emc_risks(&p)
            .into_iter()
            .filter(|r| r.kind == "switching_loop")
            .collect();
        assert_eq!(loops.len(), 1, "expected one switching loop risk");
        assert!(
            loops[0].score > SWITCHING_LOOP_LIMIT_MM2,
            "score should reflect area"
        );
        Ok(())
    }

    #[test]
    fn an_unfiltered_cable_pin_is_listed() -> Result<(), String> {
        let p = connector_without_filter()?;
        let filters: Vec<_> = emc_risks(&p)
            .into_iter()
            .filter(|r| r.kind == "cable_filter")
            .collect();
        assert_eq!(filters.len(), 1, "expected one cable filter risk");
        assert!(filters[0].measurement_needed);
        Ok(())
    }

    #[test]
    fn estimates_are_marked_as_needing_a_measurement() -> Result<(), String> {
        let p = buck_and_connector()?;
        for r in emc_risks(&p) {
            if matches!(
                r.kind,
                "parallel_crosstalk" | "switching_loop" | "cable_filter"
            ) && !r.measurement_needed
            {
                return Err(format!(
                    "estimate kind {} should need a measurement",
                    r.kind
                ));
            }
            if matches!(r.kind, "switching_loop" | "cable_filter") && r.assumption.is_none() {
                return Err(format!("estimate kind {} needs an assumption", r.kind));
            }
        }
        Ok(())
    }

    fn cable_pin_fixture() -> Result<(Project, Id, Point), String> {
        let mut p = Project::default();
        for (id, name) in [(3, "GND"), (4, "CABLE"), (5, "OTHER")] {
            p.nets.push(Net {
                id,
                name: name.into(),
                ..Default::default()
            });
        }
        let at = Point::new(50.0, 5.0);
        let mut j = component_template("connector", 20, "J1".into(), at).ok_or("connector")?;
        if let Some(pin) = j.pins.first_mut() {
            pin.net = Some(4);
            pin.electrical_type = "bidirectional".into();
        }
        p.components.push(j);
        p.board.footprints.push(Footprint {
            id: 70,
            component: 20,
            position: at,
            rotation: 0.0,
            locked: None,
            side: None,
            pads: vec![Pad {
                number: "1".into(),
                offset: Point::default(),
                diameter: 1.0,
                net: Some(4),
                castellated: None,
                geometry: None,
            }],
            preserved: Default::default(),
        });
        let pin_at = at;
        p.validate().map_err(|e| e.to_string())?;
        Ok((p, 4, pin_at))
    }

    struct TwoPinPartPlacement<'a> {
        kind: &'a str,
        comp_id: Id,
        fp_id: Id,
        reference: &'a str,
        position: Point,
        net_a: Id,
        net_b: Id,
    }

    fn place_two_pin_part(p: &mut Project, spec: TwoPinPartPlacement<'_>) -> Result<(), String> {
        let TwoPinPartPlacement {
            kind,
            comp_id,
            fp_id,
            reference,
            position,
            net_a,
            net_b,
        } = spec;
        let mut part =
            component_template(kind, comp_id, reference.into(), position).ok_or("template")?;
        for (pin, net) in part.pins.iter_mut().zip([net_a, net_b]) {
            pin.net = Some(net);
        }
        p.components.push(part);
        p.board.footprints.push(Footprint {
            id: fp_id,
            component: comp_id,
            position,
            rotation: 0.0,
            locked: None,
            side: None,
            pads: vec![
                Pad {
                    number: "1".into(),
                    offset: Point::new(-0.5, 0.0),
                    diameter: 1.0,
                    net: Some(net_a),
                    castellated: None,
                    geometry: None,
                },
                Pad {
                    number: "2".into(),
                    offset: Point::new(0.5, 0.0),
                    diameter: 1.0,
                    net: Some(net_b),
                    castellated: None,
                    geometry: None,
                },
            ],
            preserved: Default::default(),
        });
        p.validate().map_err(|e| e.to_string())?;
        Ok(())
    }

    #[test]
    fn a_capacitor_between_two_signal_nets_near_pin_is_not_a_filter() -> Result<(), String> {
        let (mut p, cable_net, at) = cable_pin_fixture()?;
        place_two_pin_part(
            &mut p,
            TwoPinPartPlacement {
                kind: "capacitor",
                comp_id: 30,
                fp_id: 80,
                reference: "C1",
                position: Point::new(52.0, 5.0),
                net_a: cable_net,
                net_b: 5,
            },
        )?;
        assert!(
            !filter_parts_near_pin(&p, cable_net, at),
            "signal-to-signal capacitor must not count as a cable filter"
        );
        let risks: Vec<_> = emc_risks(&p)
            .into_iter()
            .filter(|r| r.kind == "cable_filter")
            .collect();
        assert_eq!(
            risks.len(),
            1,
            "missing-filter risk should remain when only a signal capacitor is present"
        );
        Ok(())
    }

    #[test]
    fn a_capacitor_with_one_side_on_ground_near_pin_is_a_filter() -> Result<(), String> {
        let (mut p, cable_net, at) = cable_pin_fixture()?;
        place_two_pin_part(
            &mut p,
            TwoPinPartPlacement {
                kind: "capacitor",
                comp_id: 30,
                fp_id: 80,
                reference: "C1",
                position: Point::new(52.0, 5.0),
                net_a: cable_net,
                net_b: 3,
            },
        )?;
        assert!(
            filter_parts_near_pin(&p, cable_net, at),
            "capacitor to ground should count as a filter"
        );
        let risks: Vec<_> = emc_risks(&p)
            .into_iter()
            .filter(|r| r.kind == "cable_filter")
            .collect();
        assert!(
            risks.is_empty(),
            "filtered cable pin should not list a risk"
        );
        Ok(())
    }

    #[test]
    fn a_ferrite_bead_in_series_on_the_cable_net_near_pin_is_a_filter() -> Result<(), String> {
        let (mut p, cable_net, at) = cable_pin_fixture()?;
        place_two_pin_part(
            &mut p,
            TwoPinPartPlacement {
                kind: "inductor",
                comp_id: 31,
                fp_id: 81,
                reference: "L1",
                position: Point::new(52.0, 5.0),
                net_a: cable_net,
                net_b: 5,
            },
        )?;
        if let Some(c) = p.components.iter_mut().find(|c| c.id == 31) {
            c.value = "120R@100MHz".into();
        }
        assert!(
            filter_parts_near_pin(&p, cable_net, at),
            "series inductor on the cable net should count as a filter"
        );
        let risks: Vec<_> = emc_risks(&p)
            .into_iter()
            .filter(|r| r.kind == "cable_filter")
            .collect();
        assert!(
            risks.is_empty(),
            "ferrite in series should satisfy the filter check"
        );
        Ok(())
    }

    #[test]
    fn risks_are_listed_highest_first() -> Result<(), String> {
        let p = buck_and_connector()?;
        let risks = emc_risks(&p);
        assert!(risks.len() >= 2, "need multiple risks to test order");
        let scores: Vec<f64> = risks.iter().map(|r| r.score).collect();
        let mut sorted = scores.clone();
        sorted.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
        assert_eq!(scores, sorted, "risks must be highest score first");
        assert_eq!(
            risks[0].kind, "switching_loop",
            "the large loop should outrank the cable pin"
        );
        Ok(())
    }
}
