//! Anchor and satellite placement helpers for `layout.place_suggest` and
//! `layout.rules_for`.
//!
//! # Rules
//! - Candidates keep the satellite pad within the rule distance of the anchor pad,
//!   stay on the board and add no design rule error.
//! - Edge placement goes to the nearest edge of the real board outline.
//! - Scores use `wirelength::hpwl` on the relevant net when it has two or more pads.
//! - When no candidate passes, the command is refused with a plain reason.
//! - Design rule acceptance compares error counts per check code, not the total.
//! - At most `MAX_CANDIDATES` legal poses are returned after sorting by score and DRC.
//! - The anchor grid is four radii times eight angles; DRC walks every pose in score order.
//!
//! # Dependencies
//! - crates/engine/src/wirelength.rs
//! - crates/doc/src/lib.rs
//! - crates/rules/src/lib.rs (`is_tvs`)
//!
//! # Do not
//! - Mutate the project.
use super::Error;
use crate::wirelength;
use pcbcraft_doc::{Component, Footprint, Id, Project, is_ic_like_kind, kind_matches};
use pcbcraft_geom::Point;
use pcbcraft_rules::{is_ground_name, is_tvs};
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn round_mm(x: f64) -> f64 {
    let v = (x * 10_000.0).round() / 10_000.0;
    if v == 0.0 { 0.0 } else { v }
}

use super::MAX_CANDIDATES;

/// Default crystal-to-oscillator-pin distance when no project setting exists, in mm.
pub const CRYSTAL_MAX_DISTANCE_MM: f64 = 5.0;

const ANGLES: [f64; 8] = [0.0, 45.0, 90.0, 135.0, 180.0, 225.0, 270.0, 315.0];

/// Pad distances tried, as fractions of the rule limit: one ring at the limit
/// alone misses every closer free spot.
const RADII: [f64; 4] = [0.4, 0.6, 0.8, 1.0];

/// Chord error used to turn an arced outline into edges, in millimetres.
const OUTLINE_CHORD_ERROR_MM: f64 = 0.01;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlacementRule {
    Decoupling,
    Crystal,
    Esd,
    Edge,
}

impl PlacementRule {
    fn from_str(s: &str) -> Result<Self, Error> {
        match s {
            "decoupling" => Ok(Self::Decoupling),
            "crystal" => Ok(Self::Crystal),
            "esd" => Ok(Self::Esd),
            "edge" => Ok(Self::Edge),
            _ => Err(Error::Invalid(format!(
                "placement rule '{s}' is not implemented yet"
            ))),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Decoupling => "decoupling",
            Self::Crystal => "crystal",
            Self::Esd => "esd",
            Self::Edge => "edge",
        }
    }
}

fn component_footprint(p: &Project, component: Id) -> Result<&Footprint, Error> {
    let c = p
        .component(component)
        .ok_or_else(|| Error::Invalid(format!("no component with id {component}")))?;
    p.board
        .footprints
        .iter()
        .find(|f| f.component == component)
        .ok_or_else(|| {
            Error::Invalid(format!(
                "component {} is not placed on the board",
                c.reference
            ))
        })
}

fn is_crystal_kind(kind: &str) -> bool {
    let k = kind.to_ascii_lowercase();
    k == "crystal" || k == "oscillator"
}

fn shared_nets(a: &Component, b: &Component) -> Vec<Id> {
    let mut out = Vec::new();
    for pin in &a.pins {
        let Some(net) = pin.net else { continue };
        if b.pins.iter().any(|p| p.net == Some(net)) {
            out.push(net);
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// Shared nets that are not a return path.
fn signal_nets(p: &Project, a: &Component, b: &Component) -> Vec<Id> {
    let mut nets = shared_nets(a, b);
    nets.retain(|n| !is_ground_name(p.net_name(*n)));
    nets
}

/// Whether the net carries supply, not including return paths.
fn is_power_net(p: &Project, net: Id) -> bool {
    if is_ground_name(p.net_name(net)) {
        return false;
    }
    if Project::is_power_net_name(p.net_name(net)) {
        return true;
    }
    if p.labels.iter().any(|l| l.net == net && l.kind == "power") {
        return true;
    }
    p.components.iter().any(|c| {
        c.pins.iter().any(|p| {
            p.net == Some(net)
                && (p.electrical_type == "power_out" || p.electrical_type == "power_in")
        })
    })
}

/// First shared non-ground net that is not a supply net, for crystal anchors.
fn crystal_anchor_net(p: &Project, a: &Component, b: &Component) -> Option<Id> {
    signal_nets(p, a, b)
        .into_iter()
        .find(|net| !is_power_net(p, *net))
}

fn anchor_pin_on_net(anchor: &Component, net: Id) -> Result<&pcbcraft_doc::Pin, Error> {
    anchor
        .pins
        .iter()
        .find(|p| p.net == Some(net))
        .ok_or_else(|| {
            Error::Invalid(format!(
                "anchor {} has no pin on the shared net",
                anchor.reference
            ))
        })
}

fn net_hpwl_with_satellite_at(p: &Project, net: Id, satellite: Id, centre: Point) -> f64 {
    let Some(sat_fp) = p.board.footprints.iter().find(|f| f.component == satellite) else {
        return f64::INFINITY;
    };
    let delta = Point::new(centre.x - sat_fp.position.x, centre.y - sat_fp.position.y);
    let mut points = Vec::new();
    for f in &p.board.footprints {
        for pad in &f.pads {
            if pad.net != Some(net) {
                continue;
            }
            let mut pt = f.pad_world_position(pad);
            if f.component == satellite {
                pt = Point::new(pt.x + delta.x, pt.y + delta.y);
            }
            points.push(pt);
        }
    }
    wirelength::hpwl(&points)
}

fn satellite_on_board_at(p: &Project, satellite: Id, centre: Point) -> bool {
    let Some(sat_fp) = p.board.footprints.iter().find(|f| f.component == satellite) else {
        return false;
    };
    let delta = Point::new(centre.x - sat_fp.position.x, centre.y - sat_fp.position.y);
    sat_fp.pads.iter().all(|pad| {
        let pt = sat_fp.pad_world_position(pad);
        let moved = Point::new(pt.x + delta.x, pt.y + delta.y);
        p.board_contains(moved)
    })
}

struct AnchorPin {
    component: Id,
    pin_number: String,
    point: Point,
    net: Option<Id>,
}

/// The first power input of `anchor` that sits on one of the satellite's supply nets.
fn supply_pin<'a>(
    p: &Project,
    satellite: &Component,
    anchor: &'a Component,
) -> Option<&'a pcbcraft_doc::Pin> {
    let nets = signal_nets(p, satellite, anchor);
    anchor
        .pins
        .iter()
        .find(|pin| pin.electrical_type == "power_in" && pin.net.is_some_and(|n| nets.contains(&n)))
}

/// Kinds that are not integrated circuits for placement anchors.
const PLACEMENT_NON_IC_KINDS: &[&str] = &[
    "test_point",
    "diode",
    "tvs",
    "inductor",
    "common_mode_choke",
    "fuse",
    "transistor",
    "mosfet",
    "antenna",
    "relay",
    "crystal",
];

/// Integrated circuit anchor for decoupling and crystal placement: ic-like kind or `U`
/// reference, never a connector, connector_power, or other non-integrated-circuit kind.
fn is_placement_ic_anchor(c: &Component) -> bool {
    if kind_matches(&c.kind, "connector") || kind_matches(&c.kind, "connector_power") {
        return false;
    }
    if PLACEMENT_NON_IC_KINDS
        .iter()
        .any(|excluded| kind_matches(&c.kind, excluded))
    {
        return false;
    }
    is_ic_like_kind(&c.kind) || c.reference.starts_with('U')
}

/// Pick the decoupling anchor pin for `satellite`, using `anchor` when given
/// or the first `is_placement_ic_anchor` in component order with a `power_in`
/// pin on `satellite`'s supply net.
fn decoupling_anchor(p: &Project, satellite: Id, anchor: Option<Id>) -> Result<AnchorPin, Error> {
    let sat = p
        .component(satellite)
        .ok_or_else(|| Error::Invalid(format!("no component with id {satellite}")))?;
    let anchor_component = match anchor {
        Some(id) => p
            .component(id)
            .ok_or_else(|| Error::Invalid(format!("no component with id {id}")))?,
        None => p
            .components
            .iter()
            .find(|c| {
                c.id != satellite && is_placement_ic_anchor(c) && supply_pin(p, sat, c).is_some()
            })
            .ok_or_else(|| {
                Error::Invalid(format!(
                    "no integrated circuit has a power input pin on the supply net of {}",
                    sat.reference
                ))
            })?,
    };
    let anchor_fp = component_footprint(p, anchor_component.id)?;
    let power_pin = supply_pin(p, sat, anchor_component).ok_or_else(|| {
        Error::Invalid(format!(
            "component {} has no power_in pin on the supply net of {}",
            anchor_component.reference, sat.reference
        ))
    })?;
    let pin_point = anchor_fp.pad_position(&power_pin.number).ok_or_else(|| {
        Error::Invalid(format!(
            "pin {} of {} is not placed",
            power_pin.number, anchor_component.reference
        ))
    })?;
    Ok(AnchorPin {
        component: anchor_component.id,
        pin_number: power_pin.number.clone(),
        point: pin_point,
        net: power_pin.net,
    })
}

/// Pick the crystal anchor pin on the first `is_placement_ic_anchor` in
/// component order that shares a non-ground, non-supply net with `satellite`.
fn infer_ic_anchor(p: &Project, satellite: &Component) -> Result<AnchorPin, Error> {
    let mut best: Option<(Id, Id, String, Point)> = None;
    for other in &p.components {
        if other.id == satellite.id {
            continue;
        }
        if !is_placement_ic_anchor(other) {
            continue;
        }
        if let Some(net) = crystal_anchor_net(p, satellite, other) {
            let fp = component_footprint(p, other.id)?;
            let pin = anchor_pin_on_net(other, net)?;
            let pt = fp.pad_position(&pin.number).ok_or_else(|| {
                Error::Invalid(format!(
                    "pin {} of {} is not placed",
                    pin.number, other.reference
                ))
            })?;
            best = Some((other.id, net, pin.number.clone(), pt));
        }
        if best.is_some() {
            break;
        }
    }
    let Some((component, net, pin_number, point)) = best else {
        return Err(Error::Invalid(format!(
            "no integrated circuit shares a net with {} for crystal placement",
            satellite.reference
        )));
    };
    Ok(AnchorPin {
        component,
        pin_number,
        point,
        net: Some(net),
    })
}

fn esd_anchor(p: &Project, satellite: &Component, anchor: Option<Id>) -> Result<AnchorPin, Error> {
    if !is_tvs(satellite) {
        return Err(Error::Invalid(format!(
            "component {} is not an ESD protection part",
            satellite.reference
        )));
    }
    if let Some(anchor_id) = anchor {
        let connector = p
            .component(anchor_id)
            .ok_or_else(|| Error::Invalid(format!("no component with id {anchor_id}")))?;
        if connector.kind != "connector" {
            return Err(Error::Invalid(format!(
                "component {} is not a connector for ESD placement",
                connector.reference
            )));
        }
        let nets = signal_nets(p, satellite, connector);
        let net = *nets.first().ok_or_else(|| {
            Error::Invalid(format!(
                "{} and {} share no net for ESD placement",
                satellite.reference, connector.reference
            ))
        })?;
        let fp = component_footprint(p, anchor_id)?;
        let pin = anchor_pin_on_net(connector, net)?;
        let point = fp.pad_position(&pin.number).ok_or_else(|| {
            Error::Invalid(format!(
                "pin {} of {} is not placed",
                pin.number, connector.reference
            ))
        })?;
        return Ok(AnchorPin {
            component: anchor_id,
            pin_number: pin.number.clone(),
            point,
            net: Some(net),
        });
    }
    for connector in p.components.iter().filter(|c| c.kind == "connector") {
        let nets = signal_nets(p, satellite, connector);
        let Some(net) = nets.first() else {
            continue;
        };
        let fp = component_footprint(p, connector.id).ok();
        let Some(fp) = fp else { continue };
        let pin = anchor_pin_on_net(connector, *net).ok();
        let Some(pin) = pin else { continue };
        let point = fp.pad_position(&pin.number).ok_or_else(|| {
            Error::Invalid(format!(
                "pin {} of {} is not placed",
                pin.number, connector.reference
            ))
        })?;
        return Ok(AnchorPin {
            component: connector.id,
            pin_number: pin.number.clone(),
            point,
            net: Some(*net),
        });
    }
    Err(Error::Invalid(format!(
        "no connector on the same net as {} for ESD placement",
        satellite.reference
    )))
}

fn crystal_anchor(
    p: &Project,
    satellite: &Component,
    anchor: Option<Id>,
) -> Result<AnchorPin, Error> {
    if !is_crystal_kind(&satellite.kind) {
        return Err(Error::Invalid(format!(
            "component {} is not a crystal for crystal placement",
            satellite.reference
        )));
    }
    if let Some(anchor_id) = anchor {
        let anchor_component = p
            .component(anchor_id)
            .ok_or_else(|| Error::Invalid(format!("no component with id {anchor_id}")))?;
        let nets = signal_nets(p, satellite, anchor_component);
        let net = *nets.first().ok_or_else(|| {
            Error::Invalid(format!(
                "{} and {} share no net for crystal placement",
                satellite.reference, anchor_component.reference
            ))
        })?;
        let fp = component_footprint(p, anchor_id)?;
        let pin = anchor_pin_on_net(anchor_component, net)?;
        let point = fp.pad_position(&pin.number).ok_or_else(|| {
            Error::Invalid(format!(
                "pin {} of {} is not placed",
                pin.number, anchor_component.reference
            ))
        })?;
        return Ok(AnchorPin {
            component: anchor_id,
            pin_number: pin.number.clone(),
            point,
            net: Some(net),
        });
    }
    infer_ic_anchor(p, satellite)
}

/// Error findings per check code. Moving a part changes which objects a
/// finding names, so candidates are judged by how many of each code there are.
fn error_counts(p: &Project) -> BTreeMap<&'static str, usize> {
    let mut counts = BTreeMap::new();
    for f in pcbcraft_rules::drc(p)
        .iter()
        .filter(|f| f.severity == "error")
    {
        *counts.entry(f.code).or_insert(0) += 1;
    }
    counts
}

/// The errors of the board without the satellite, the most a candidate may show.
fn errors_without(p: &Project, satellite: Id) -> BTreeMap<&'static str, usize> {
    let mut bare = p.clone();
    bare.board.footprints.retain(|f| f.component != satellite);
    error_counts(&bare)
}

/// True when the satellite at `centre` adds no error outside `ignored`.
fn clear_at(
    p: &Project,
    satellite: Id,
    centre: Point,
    allowed: &BTreeMap<&'static str, usize>,
    ignored: Option<&str>,
) -> bool {
    let mut trial = p.clone();
    for f in &mut trial.board.footprints {
        if f.component == satellite {
            f.position = centre;
        }
    }
    error_counts(&trial)
        .iter()
        .all(|(code, n)| Some(*code) == ignored || *n <= allowed.get(code).copied().unwrap_or(0))
}

fn candidates_around(
    p: &Project,
    satellite: Id,
    anchor: &AnchorPin,
    max_dist: f64,
) -> Result<Vec<Value>, Error> {
    candidates_around_with_cap(p, satellite, anchor, max_dist, MAX_CANDIDATES)
}

fn candidates_around_with_cap(
    p: &Project,
    satellite: Id,
    anchor: &AnchorPin,
    max_dist: f64,
    max_returns: usize,
) -> Result<Vec<Value>, Error> {
    let fp = component_footprint(p, satellite)?;
    let pad = fp
        .pads
        .iter()
        .find(|pad| pad.net.is_some() && pad.net == anchor.net)
        .ok_or_else(|| {
            Error::Invalid("the part has no pad on the net it shares with the anchor".into())
        })?;
    let at_pad = fp.pad_world_position(pad);
    let offset = Point::new(at_pad.x - fp.position.x, at_pad.y - fp.position.y);
    let mut raw = Vec::new();
    for part in RADII {
        let dist = max_dist * part;
        for angle in ANGLES {
            let rad = angle.to_radians();
            let centre = Point::new(
                round_mm(anchor.point.x + dist * rad.cos() - offset.x),
                round_mm(anchor.point.y + dist * rad.sin() - offset.y),
            );
            if !satellite_on_board_at(p, satellite, centre) {
                continue;
            }
            let landed = Point::new(centre.x + offset.x, centre.y + offset.y);
            let hpwl = anchor
                .net
                .map(|n| net_hpwl_with_satellite_at(p, n, satellite, centre));
            raw.push((centre, landed.distance(anchor.point), hpwl));
        }
    }
    let min_hpwl = raw
        .iter()
        .filter_map(|(_, _, h)| *h)
        .fold(f64::INFINITY, f64::min);
    let mut scored: Vec<(f64, f64, Point)> = raw
        .into_iter()
        .map(|(centre, dist, hpwl)| {
            let score = match hpwl {
                Some(h) if min_hpwl.is_finite() && min_hpwl > 0.0 => round_mm(h / min_hpwl),
                Some(_) => 0.0,
                None => round_mm(dist / max_dist),
            };
            (score, dist, centre)
        })
        .collect();
    scored.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let allowed = errors_without(p, satellite);
    let candidates: Vec<Value> = scored
        .into_iter()
        .filter(|(_, _, centre)| clear_at(p, satellite, *centre, &allowed, None))
        .take(max_returns)
        .map(|(score, dist, centre)| {
            json!({
                "position": {"x": centre.x, "y": centre.y},
                "score": score,
                "distance_mm": round_mm(dist),
            })
        })
        .collect();
    if candidates.is_empty() {
        return Err(Error::Invalid(
            "No position meets the rule distance, stays on the board and clears other parts and copper."
                .into(),
        ));
    }
    Ok(candidates)
}

/// The board outline as a ring of corners.
fn outline_ring(p: &Project) -> Vec<Point> {
    let ring = p.board.edge_ring(OUTLINE_CHORD_ERROR_MM);
    if ring.len() >= 3 {
        return ring;
    }
    let (w, h) = (p.board.width, p.board.height);
    vec![
        Point::new(0.0, 0.0),
        Point::new(w, 0.0),
        Point::new(w, h),
        Point::new(0.0, h),
    ]
}

fn edge_name(normal: Point) -> &'static str {
    const ALONG: f64 = 0.999;
    if normal.x < -ALONG {
        "left"
    } else if normal.x > ALONG {
        "right"
    } else if normal.y < -ALONG {
        "bottom"
    } else if normal.y > ALONG {
        "top"
    } else {
        "edge"
    }
}

/// Moves that put the connector's copper on an outline edge, nearest first.
fn edge_moves(p: &Project, fp: &Footprint) -> Vec<(f64, Point, &'static str)> {
    let pads: Vec<(Point, f64)> = fp
        .pads
        .iter()
        .map(|pad| (fp.pad_world_position(pad), pad.bounding_radius()))
        .collect();
    let ring = outline_ring(p);
    let next = || ring.iter().cycle().skip(1);
    let area: f64 = ring
        .iter()
        .zip(next())
        .map(|(a, b)| a.x * b.y - b.x * a.y)
        .sum();
    let turn = if area >= 0.0 { 1.0 } else { -1.0 };
    let mut moves = Vec::new();
    for (a, b) in ring.iter().zip(next()) {
        let length = a.distance(*b);
        if length < 1e-9 {
            continue;
        }
        let along = Point::new((b.x - a.x) / length, (b.y - a.y) / length);
        let out = Point::new(along.y * turn, -along.x * turn);
        // The pad reaching furthest towards this edge is the one that touches it.
        let Some((reach, foot)) = pads
            .iter()
            .map(|(c, radius)| {
                let (dx, dy) = (c.x - a.x, c.y - a.y);
                (
                    dx * out.x + dy * out.y + radius,
                    dx * along.x + dy * along.y,
                )
            })
            .max_by(|x, y| x.0.total_cmp(&y.0))
        else {
            continue;
        };
        if foot < 0.0 || foot > length {
            continue;
        }
        let centre = Point::new(
            round_mm(fp.position.x - reach * out.x),
            round_mm(fp.position.y - reach * out.y),
        );
        moves.push((reach.abs(), centre, edge_name(out)));
    }
    moves.sort_by(|a, b| a.0.total_cmp(&b.0));
    moves
}

fn edge_candidates(p: &Project, satellite: Id) -> Result<Vec<Value>, Error> {
    edge_candidates_with_cap(p, satellite, MAX_CANDIDATES)
}

fn edge_candidates_with_cap(
    p: &Project,
    satellite: Id,
    max_returns: usize,
) -> Result<Vec<Value>, Error> {
    let sat = p
        .component(satellite)
        .ok_or_else(|| Error::Invalid(format!("no component with id {satellite}")))?;
    if sat.kind != "connector" {
        return Err(Error::Invalid(format!(
            "component {} is not a connector for edge placement",
            sat.reference
        )));
    }
    let fp = component_footprint(p, satellite)?;
    if fp.pads.is_empty() {
        return Err(Error::Invalid(
            "that connector has no copper to place against a board edge".into(),
        ));
    }
    let moves = edge_moves(p, fp);
    // Round-off of the stored position, in millimetres.
    if moves.first().is_some_and(|(shift, ..)| *shift < 1e-3) {
        return Err(Error::Invalid(
            "This connector is already on its nearest board edge, so nothing moved.".into(),
        ));
    }
    let allowed = errors_without(p, satellite);
    let candidates: Vec<Value> = moves
        .into_iter()
        .filter(|(_, centre, _)| {
            // Copper on the edge is the point of this rule, so that check is left out.
            satellite_on_board_at(p, satellite, *centre)
                && clear_at(p, satellite, *centre, &allowed, Some("board_edge"))
        })
        .take(max_returns)
        .map(|(shift, centre, name)| {
            json!({
                "position": {"x": centre.x, "y": centre.y},
                "score": round_mm(shift),
                "distance_mm": round_mm(shift),
                "edge": name,
            })
        })
        .collect();
    if candidates.is_empty() {
        return Err(Error::Invalid(
            "No board edge has room for this connector clear of other parts and copper.".into(),
        ));
    }
    Ok(candidates)
}

pub(super) fn infer_rule_for_component(
    p: &Project,
    satellite: Id,
) -> Result<(PlacementRule, Option<Id>, f64), Error> {
    let sat = p
        .component(satellite)
        .ok_or_else(|| Error::Invalid(format!("no component with id {satellite}")))?;
    component_footprint(p, satellite)?;
    if sat.kind == "capacitor" {
        return Ok((
            PlacementRule::Decoupling,
            None,
            p.decoupling.max_distance_mm,
        ));
    }
    if is_crystal_kind(&sat.kind) {
        return Ok((PlacementRule::Crystal, None, CRYSTAL_MAX_DISTANCE_MM));
    }
    if is_tvs(sat) {
        return Ok((PlacementRule::Esd, None, p.esd_max_distance_mm));
    }
    if sat.kind == "connector" {
        return Ok((PlacementRule::Edge, None, 0.0));
    }
    Err(Error::Invalid(format!(
        "no placement rule applies to {}",
        sat.reference
    )))
}

pub(super) fn rules_for(p: &Project, params: &Value) -> Result<Value, Error> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Params {
        component: Id,
    }
    let a: Params = super::parse_params(params)?;
    let (rule, _, max_mm) = infer_rule_for_component(p, a.component)?;
    let sat = p
        .component(a.component)
        .ok_or_else(|| Error::Invalid(format!("no component with id {}", a.component)))?;
    match rule {
        PlacementRule::Decoupling => {
            let anchor_pin = decoupling_anchor(p, a.component, None)?;
            let anchor_ref = p
                .component(anchor_pin.component)
                .map(|c| c.reference.clone())
                .unwrap_or_default();
            Ok(json!({
                "component": a.component,
                "reference": sat.reference,
                "rule": rule.name(),
                "anchor": anchor_pin.component,
                "anchor_reference": anchor_ref,
                "max_distance_mm": max_mm,
            }))
        }
        PlacementRule::Crystal => {
            let anchor_pin = crystal_anchor(p, sat, None)?;
            let anchor_ref = p
                .component(anchor_pin.component)
                .map(|c| c.reference.clone())
                .unwrap_or_default();
            Ok(json!({
                "component": a.component,
                "reference": sat.reference,
                "rule": rule.name(),
                "anchor": anchor_pin.component,
                "anchor_reference": anchor_ref,
                "max_distance_mm": max_mm,
            }))
        }
        PlacementRule::Esd => {
            let anchor_pin = esd_anchor(p, sat, None)?;
            let anchor_ref = p
                .component(anchor_pin.component)
                .map(|c| c.reference.clone())
                .unwrap_or_default();
            Ok(json!({
                "component": a.component,
                "reference": sat.reference,
                "rule": rule.name(),
                "anchor": anchor_pin.component,
                "anchor_reference": anchor_ref,
                "max_distance_mm": max_mm,
            }))
        }
        PlacementRule::Edge => Ok(json!({
            "component": a.component,
            "reference": sat.reference,
            "rule": rule.name(),
            "max_distance_mm": max_mm,
        })),
    }
}

pub(super) fn suggest(p: &Project, params: &Value) -> Result<Value, Error> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Params {
        satellite: Id,
        anchor: Option<Id>,
        rule: Option<String>,
    }
    let a: Params = super::parse_params(params)?;
    let rule = match &a.rule {
        Some(s) => PlacementRule::from_str(s)?,
        None => infer_rule_for_component(p, a.satellite)?.0,
    };
    let sat_component = p
        .component(a.satellite)
        .ok_or_else(|| Error::Invalid(format!("no component with id {}", a.satellite)))?;
    component_footprint(p, a.satellite)?;

    match rule {
        PlacementRule::Decoupling => {
            let anchor = decoupling_anchor(p, a.satellite, a.anchor)?;
            let max_dist = p.decoupling.max_distance_mm;
            let candidates = candidates_around(p, a.satellite, &anchor, max_dist)?;
            let anchor_ref = p
                .component(anchor.component)
                .map(|c| c.reference.clone())
                .unwrap_or_default();
            Ok(json!({
                "satellite": {"id": a.satellite, "reference": sat_component.reference},
                "anchor": {"id": anchor.component, "reference": anchor_ref, "pin": anchor.pin_number},
                "rule": "decoupling",
                "max_distance_mm": max_dist,
                "candidates": candidates,
            }))
        }
        PlacementRule::Crystal => {
            let anchor = crystal_anchor(p, sat_component, a.anchor)?;
            let candidates = candidates_around(p, a.satellite, &anchor, CRYSTAL_MAX_DISTANCE_MM)?;
            let anchor_ref = p
                .component(anchor.component)
                .map(|c| c.reference.clone())
                .unwrap_or_default();
            Ok(json!({
                "satellite": {"id": a.satellite, "reference": sat_component.reference},
                "anchor": {"id": anchor.component, "reference": anchor_ref, "pin": anchor.pin_number},
                "rule": "crystal",
                "max_distance_mm": CRYSTAL_MAX_DISTANCE_MM,
                "candidates": candidates,
            }))
        }
        PlacementRule::Esd => {
            let anchor = esd_anchor(p, sat_component, a.anchor)?;
            let max_dist = p.esd_max_distance_mm;
            let candidates = candidates_around(p, a.satellite, &anchor, max_dist)?;
            let anchor_ref = p
                .component(anchor.component)
                .map(|c| c.reference.clone())
                .unwrap_or_default();
            Ok(json!({
                "satellite": {"id": a.satellite, "reference": sat_component.reference},
                "anchor": {"id": anchor.component, "reference": anchor_ref, "pin": anchor.pin_number},
                "rule": "esd",
                "max_distance_mm": max_dist,
                "candidates": candidates,
            }))
        }
        PlacementRule::Edge => {
            let candidates = edge_candidates(p, a.satellite)?;
            Ok(json!({
                "satellite": {"id": a.satellite, "reference": sat_component.reference},
                "rule": "edge",
                "candidates": candidates,
            }))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Session;
    use serde_json::json;

    const GRID_POSES: usize = ANGLES.len() * RADII.len();

    fn id(v: &serde_json::Value) -> Result<u64, String> {
        v["result"]["id"]
            .as_u64()
            .ok_or_else(|| "no id".to_string())
    }

    /// U1 on VCC, C1 decoupling capacitor, J1 power connector; parts sit near the
    /// board centre so multiple anchor radii stay on-board and clear courtyard DRC.
    fn decoupling_fixture() -> Result<(Session, u64, u64), String> {
        let mut s = Session::default();
        s.project.auto_sync = false;
        let u1 = id(&s
            .execute(
                "component.add",
                json!({"kind":"resistor","reference":"U1","value":"MCU","position":{"x":10,"y":10}}),
                None,
            )
            .map_err(|e| e.to_string())?)?;
        let c1 = id(&s
            .execute(
                "component.add",
                json!({"kind":"capacitor","reference":"C1","value":"100n","position":{"x":20,"y":10}}),
                None,
            )
            .map_err(|e| e.to_string())?)?;
        let j1 = id(&s
            .execute(
                "component.add",
                json!({"kind":"connector","reference":"J1","value":"Power","position":{"x":30,"y":10}}),
                None,
            )
            .map_err(|e| e.to_string())?)?;
        let vcc = id(&s
            .execute("net.create", json!({"name":"VCC"}), None)
            .map_err(|e| e.to_string())?)?;
        let gnd = id(&s
            .execute("net.create", json!({"name":"GND"}), None)
            .map_err(|e| e.to_string())?)?;
        for (net, a, ap, b, bp) in [
            (vcc, u1, "1", c1, "1"),
            (vcc, c1, "1", j1, "1"),
            (gnd, c1, "2", j1, "2"),
        ] {
            s.execute(
                "wire.connect",
                json!({"net":net,"from":{"component":a,"pin":ap},"to":{"component":b,"pin":bp}}),
                None,
            )
            .map_err(|e| e.to_string())?;
        }
        for c in &mut s.project.components {
            if c.id == u1 {
                c.kind = "mcu".into();
                for p in &mut c.pins {
                    if p.number == "1" {
                        p.electrical_type = "power_in".into();
                        p.name = "VDD".into();
                    }
                }
            }
        }
        s.execute("board.sync", json!({}), None)
            .map_err(|e| e.to_string())?;
        s.execute(
            "rules.decoupling_set",
            json!({"max_distance_mm": 8.0}),
            None,
        )
        .map_err(|e| e.to_string())?;
        let fp_u1 = s
            .project
            .board
            .footprints
            .iter()
            .find(|f| f.component == u1)
            .ok_or("no u1 footprint")?
            .id;
        let fp_c1 = s
            .project
            .board
            .footprints
            .iter()
            .find(|f| f.component == c1)
            .ok_or("no c1 footprint")?
            .id;
        s.execute(
            "footprint.move",
            json!({"id":fp_u1,"position":{"x":28.0,"y":20.0}}),
            None,
        )
        .map_err(|e| e.to_string())?;
        s.execute(
            "footprint.move",
            json!({"id":fp_c1,"position":{"x":40.0,"y":20.0}}),
            None,
        )
        .map_err(|e| e.to_string())?;
        let fp_j1 = s
            .project
            .board
            .footprints
            .iter()
            .find(|f| f.component == j1)
            .ok_or("no j1 footprint")?
            .id;
        s.execute(
            "footprint.move",
            json!({"id":fp_j1,"position":{"x":52.0,"y":34.0}}),
            None,
        )
        .map_err(|e| e.to_string())?;
        Ok((s, u1, c1))
    }

    fn best_score(candidates: &[Value]) -> Result<f64, String> {
        candidates
            .first()
            .and_then(|c| c["score"].as_f64())
            .ok_or_else(|| "no score".to_string())
    }

    /// On the decoupling fixture, capping returned poses at eight never beats the
    /// best legal pose on the full anchor grid; a larger cap only lists more choices.
    #[test]
    fn a_larger_return_cap_does_not_lower_the_best_score_on_the_decoupling_fixture()
    -> Result<(), String> {
        let (s, u1, c1) = decoupling_fixture()?;
        let anchor = decoupling_anchor(&s.project, c1, Some(u1)).map_err(|e| e.to_string())?;
        let max_dist = s.project.decoupling.max_distance_mm;
        let at_eight = candidates_around_with_cap(&s.project, c1, &anchor, max_dist, 8)
            .map_err(|e| e.to_string())?;
        let at_grid = candidates_around_with_cap(&s.project, c1, &anchor, max_dist, GRID_POSES)
            .map_err(|e| e.to_string())?;
        assert_eq!(
            best_score(&at_eight)?,
            best_score(&at_grid)?,
            "the eight pose cap hid a better legal pose"
        );
        assert!(
            at_grid.len() > at_eight.len(),
            "expected more than eight legal poses on the fixture, got {}",
            at_grid.len()
        );
        Ok(())
    }
}
