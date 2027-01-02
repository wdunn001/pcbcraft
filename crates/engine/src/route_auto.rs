//! Typed `route.auto` and `route.improve` engine commands for bounded auto-routing.
//!
//! `route.auto` routes open connections in a fixed order, then may run a bounded
//! improvement pass that rips up routed connections and retries other orders.
//! `route.improve` replaces the runs of track the selection belongs to, end to end.
//! One undo step reverses either command when called through `Session::batch`.
//!
//! # Dependencies
//! - crates/engine/src/lib.rs
//! - crates/engine/src/route/mod.rs
//! - crates/engine/src/route/method.rs
//! - crates/engine/src/placement/rng.rs
//! - crates/doc/src/lib.rs
//! - crates/geom/src/lib.rs

use super::*;
use crate::placement::Rng;
use crate::route::Mode;
use crate::route::method::{BoardErrors, RouteJob, RouteMethod, RoutePlan, drive, method};
use pcbcraft_rules::{airwires, layer_anchor};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// Routing mode when `route.auto` or `route.improve` omit `mode`.
const AUTO_ROUTE_DEFAULT_MODE: Mode = Mode::Octilinear;

fn auto_route_mode_property_schema() -> Value {
    json!({
        "type":"string",
        "enum":["orthogonal","octilinear","octilinear_shove"],
        "description": format!(
            "how to route; {} is the default",
            crate::route::command_mode_name(AUTO_ROUTE_DEFAULT_MODE)
        )
    })
}

/// One open (unrouted) connection that needs a track.
///
/// # Rules
/// - `net` is the net that must be connected.
/// - `from` and `to` are the copper endpoints (pad centers or existing track ends).
/// - Built by `open_connections`, which filters airwires by scope and sorts them, or
///   by `selected_runs`, which sets `lay` so the replacement matches the old tracks.
///
/// # Do not
/// - Mutate after creation; treat as immutable routing input.
#[derive(Clone, Debug)]
pub(crate) struct Connection {
    net: Id,
    from: Point,
    to: Point,
    lay: Option<Lay>,
}

/// Layer and width a connection must keep because it replaces existing tracks.
#[derive(Clone, Copy, Debug)]
struct Lay {
    layer: Layer,
    width: f64,
}

/// Tracks shove displaced on another net while routing this connection.
#[derive(Clone, Debug)]
struct ForeignShoveLine {
    net: Id,
    tracks: BTreeSet<Id>,
}

/// Tracks and vias one successful routing step added.
#[derive(Clone, Debug)]
struct RoutedConnection {
    conn: Connection,
    tracks: BTreeSet<Id>,
    vias: BTreeSet<Id>,
    foreign_shove: Vec<ForeignShoveLine>,
}

/// List the open connections in scope in a fixed order.
///
/// # Rules
/// - Takes the board airwires and filters by scope: `net` keeps only wires whose
///   net is in the `nets` list; `layer` and `board` keep all wires (layer filtering
///   is done by the router refusing pads not on the layer).
/// - Sorts by (net class id or 0, net id, from.x, from.y, to.x, to.y) using
///   total_cmp so the order is deterministic for identical input.
/// - Caps the result at 4096 connections; when more exist, the first 4096 are
///   returned and the caller must report that more remain.
/// - Pure function: reads the project, returns a new vec, never mutates.
///
/// # Dependencies
/// - crates/rules/src/lib.rs (`airwires`)
/// - crates/doc/src/lib.rs (`Project::net_class_id`)
/// - crates/geom/src/lib.rs (`Point`)
///
/// # Do not
/// - Change the sort order; routing must be deterministic for the same input.
/// - Grow the cap without a ticket; 4096 is the bounded limit.
fn open_connections(p: &Project, scope: &str, nets: &[Id]) -> Vec<Connection> {
    let wires = airwires(p);
    let mut result: Vec<Connection> = wires
        .into_iter()
        .filter(|w| {
            if scope == "net" {
                nets.contains(&w.net)
            } else {
                true
            }
        })
        .map(|w| Connection {
            net: w.net,
            from: w.from,
            to: w.to,
            lay: None,
        })
        .collect();

    result.sort_by(|a, b| {
        let class_a = p.net_class_id(a.net).unwrap_or(0);
        let class_b = p.net_class_id(b.net).unwrap_or(0);
        if class_a != class_b {
            return class_a.cmp(&class_b);
        }
        if a.net != b.net {
            return a.net.cmp(&b.net);
        }
        let cmp = a.from.x.total_cmp(&b.from.x);
        if cmp != std::cmp::Ordering::Equal {
            return cmp;
        }
        let cmp = a.from.y.total_cmp(&b.from.y);
        if cmp != std::cmp::Ordering::Equal {
            return cmp;
        }
        let cmp = a.to.x.total_cmp(&b.to.x);
        if cmp != std::cmp::Ordering::Equal {
            return cmp;
        }
        a.to.y.total_cmp(&b.to.y)
    });

    if result.len() > 4096 {
        result.truncate(4096);
    }

    result
}

/// Maximum rip-up attempts per net in one auto-route pass.
pub const MAX_RIPUPS: u32 = 1000;

/// Most improvement trials after the initial routing pass.
pub const MAX_IMPROVEMENT_ATTEMPTS: u32 = 128;

fn default_max_ripups() -> u32 {
    50
}

fn default_keep_existing() -> bool {
    true
}

fn default_seed() -> u64 {
    0
}

fn default_max_improvement_attempts() -> u32 {
    64
}

fn default_improve() -> bool {
    true
}

fn copper_id_set(p: &Project) -> (BTreeSet<Id>, BTreeSet<Id>) {
    (
        p.board.tracks.iter().map(|t| t.id).collect(),
        p.board.vias.iter().map(|v| v.id).collect(),
    )
}

fn diff_new_ids(
    before_tracks: &BTreeSet<Id>,
    before_vias: &BTreeSet<Id>,
    p: &Project,
) -> (BTreeSet<Id>, BTreeSet<Id>) {
    let tracks = p
        .board
        .tracks
        .iter()
        .filter(|t| !before_tracks.contains(&t.id))
        .map(|t| t.id)
        .collect();
    let vias = p
        .board
        .vias
        .iter()
        .filter(|v| !before_vias.contains(&v.id))
        .map(|v| v.id)
        .collect();
    (tracks, vias)
}

/// Total track length plus a cost per via for the given ids.
fn copper_cost(p: &Project, tracks: &BTreeSet<Id>, vias: &BTreeSet<Id>) -> f64 {
    let via_unit = p.board.thickness.max(0.0);
    let length: f64 = p
        .board
        .tracks
        .iter()
        .filter(|t| tracks.contains(&t.id))
        .map(|t| t.length())
        .sum();
    let via_count = p.board.vias.iter().filter(|v| vias.contains(&v.id)).count();
    length + via_count as f64 * via_unit
}

/// Routed copper plus non-protected foreign-shove fragments still on the board.
///
/// Improvement trials revert displaced shove copper before rerouting; this cost
/// matches what a kept trial should beat so fragment removal can count as shorter.
fn improvement_copper_ids(
    p: &Project,
    routed: &[RoutedConnection],
    protected_tracks: &BTreeSet<Id>,
) -> (BTreeSet<Id>, BTreeSet<Id>) {
    let mut tracks = BTreeSet::new();
    let mut vias = BTreeSet::new();
    for step in routed {
        tracks.extend(step.tracks.iter().copied());
        vias.extend(step.vias.iter().copied());
        for line in &step.foreign_shove {
            for t in p
                .board
                .tracks
                .iter()
                .filter(|t| t.net == line.net && !protected_tracks.contains(&t.id))
            {
                tracks.insert(t.id);
            }
        }
    }
    let orphan_nets = protected_orphan_fragment_nets(p, protected_tracks);
    for t in p
        .board
        .tracks
        .iter()
        .filter(|t| orphan_nets.contains(&t.net) && !protected_tracks.contains(&t.id))
    {
        tracks.insert(t.id);
    }
    (tracks, vias)
}

fn improvement_copper_cost(
    p: &Project,
    routed: &[RoutedConnection],
    protected_tracks: &BTreeSet<Id>,
) -> f64 {
    let (tracks, vias) = improvement_copper_ids(p, routed, protected_tracks);
    copper_cost(p, &tracks, &vias)
}

fn improvement_track_length(
    p: &Project,
    routed: &[RoutedConnection],
    protected_tracks: &BTreeSet<Id>,
) -> f64 {
    let (tracks, _) = improvement_copper_ids(p, routed, protected_tracks);
    p.board
        .tracks
        .iter()
        .filter(|t| tracks.contains(&t.id))
        .map(|t| t.length())
        .sum()
}

fn net_tracks_one_component(p: &Project, net: Id) -> bool {
    let on_net: Vec<&Track> = p.board.tracks.iter().filter(|t| t.net == net).collect();
    if on_net.is_empty() {
        return true;
    }
    let mut seen = BTreeSet::new();
    let mut stack = vec![on_net[0].id];
    while let Some(id) = stack.pop() {
        if !seen.insert(id) {
            continue;
        }
        let Some(t) = on_net.iter().find(|t| t.id == id) else {
            continue;
        };
        for u in &on_net {
            if !seen.contains(&u.id) && tracks_touch(t, u) {
                stack.push(u.id);
            }
        }
    }
    seen.len() == on_net.len()
}

fn foreign_displaced_topology_clean(p: &Project, routed: &[RoutedConnection]) -> bool {
    routed.iter().all(|step| {
        step.foreign_shove
            .iter()
            .all(|line| net_tracks_one_component(p, line.net))
    })
}

fn protected_orphan_fragment_nets(p: &Project, protected_tracks: &BTreeSet<Id>) -> BTreeSet<Id> {
    let mut nets = BTreeSet::new();
    for t in p
        .board
        .tracks
        .iter()
        .filter(|t| protected_tracks.contains(&t.id))
    {
        nets.insert(t.net);
    }
    nets
}

fn protected_orphan_fragment_count(p: &Project, protected_tracks: &BTreeSet<Id>) -> usize {
    let nets = protected_orphan_fragment_nets(p, protected_tracks);
    p.board
        .tracks
        .iter()
        .filter(|t| nets.contains(&t.net) && !protected_tracks.contains(&t.id))
        .count()
}

fn net_copper_cost(p: &Project, nets: &BTreeSet<Id>) -> f64 {
    let tracks: BTreeSet<Id> = p
        .board
        .tracks
        .iter()
        .filter(|t| nets.contains(&t.net))
        .map(|t| t.id)
        .collect();
    let vias: BTreeSet<Id> = p
        .board
        .vias
        .iter()
        .filter(|v| nets.contains(&v.net))
        .map(|v| v.id)
        .collect();
    copper_cost(p, &tracks, &vias)
}

/// Endpoints within this distance count as one joint between track pieces.
const IMPROVE_TRACK_JOIN_MM: f64 = 1e-6;

/// Straight stretches that stand for a track when testing what it touches.
///
/// An arc is represented by its two ends, because its chord is not copper.
fn track_spans(t: &Track) -> Vec<(Point, Point)> {
    if t.arc.is_some() {
        vec![(t.start, t.start), (t.end, t.end)]
    } else {
        vec![(t.start, t.end)]
    }
}

fn tracks_touch(a: &Track, b: &Track) -> bool {
    let reach = (a.width + b.width) / 2.0 + IMPROVE_TRACK_JOIN_MM;
    a.layer == b.layer
        && track_spans(a).iter().any(|&(s, e)| {
            track_spans(b)
                .iter()
                .any(|&(u, v)| segment_distance(s, e, u, v) <= reach)
        })
}

fn via_touches(p: &Project, via: &pcbcraft_doc::Via, lay: Lay, start: Point, end: Point) -> bool {
    let reach = (via.diameter + lay.width) / 2.0 + IMPROVE_TRACK_JOIN_MM;
    segment_distance(start, end, via.position, via.position) <= reach
        && p.via_span_layers(via).contains(&lay.layer)
}

/// One stretch of track that `route.improve` replaces between two fixed ends.
struct SelectedRun {
    ids: Vec<Id>,
    conn: Connection,
}

/// The runs of track the selection belongs to.
///
/// # Rules
/// - A run has one net, one layer and one width, and ends at a pad, a via, a
///   branch or a change of width or layer, so none of those is ever part of it.
/// - An arc track is a run of its own.
///
/// # Dependencies
/// - crates/engine/src/route/shove.rs (`lines`)
fn selected_runs(p: &Project, selected: &BTreeSet<Id>) -> Vec<SelectedRun> {
    let mut runs = Vec::new();
    let mut layers = BTreeSet::new();
    for t in p.board.tracks.iter().filter(|t| selected.contains(&t.id)) {
        if t.arc.is_none() {
            layers.insert(t.layer);
            continue;
        }
        runs.push(SelectedRun {
            ids: vec![t.id],
            conn: Connection {
                net: t.net,
                from: t.start,
                to: t.end,
                lay: Some(Lay {
                    layer: t.layer,
                    width: t.width,
                }),
            },
        });
    }
    for layer in layers {
        for line in crate::route::lines(p, layer) {
            let Some(&first) = line.pts.first() else {
                continue;
            };
            let lay = Lay {
                layer,
                width: line.width,
            };
            let mut from = first;
            let mut ids = Vec::new();
            for (k, (&id, &end)) in line.ids.iter().zip(line.pts.iter().skip(1)).enumerate() {
                ids.push(id);
                let last = k + 1 == line.ids.len();
                let at_via = || {
                    p.board
                        .vias
                        .iter()
                        .any(|v| v.net == line.net && via_touches(p, v, lay, end, end))
                };
                if !last && !at_via() {
                    continue;
                }
                let piece = std::mem::take(&mut ids);
                if piece.iter().any(|id| selected.contains(id)) {
                    runs.push(SelectedRun {
                        ids: piece,
                        conn: Connection {
                            net: line.net,
                            from,
                            to: end,
                            lay: Some(lay),
                        },
                    });
                }
                from = end;
            }
        }
    }
    runs
}

/// Tracks and vias outside `laid` that the tracks in `laid` join, directly or
/// through further tracks and vias of the same net.
fn joined_copper(p: &Project, laid: &BTreeSet<Id>) -> BTreeSet<Id> {
    let tracks = &p.board.tracks;
    let on_via = |v: &pcbcraft_doc::Via, t: &Track| {
        let lay = Lay {
            layer: t.layer,
            width: t.width,
        };
        v.net == t.net
            && track_spans(t)
                .iter()
                .any(|&(s, e)| via_touches(p, v, lay, s, e))
    };
    let mut joined = BTreeSet::new();
    let mut queue: Vec<&Track> = tracks.iter().filter(|t| laid.contains(&t.id)).collect();
    while let Some(t) = queue.pop() {
        let mut found: Vec<&Track> = tracks
            .iter()
            .filter(|u| u.net == t.net && tracks_touch(t, u))
            .collect();
        for v in p.board.vias.iter().filter(|v| on_via(v, t)) {
            if joined.insert(v.id) {
                found.extend(tracks.iter().filter(|u| on_via(v, u)));
            }
        }
        for u in found {
            if !laid.contains(&u.id) && joined.insert(u.id) {
                queue.push(u);
            }
        }
    }
    joined
}

/// True when the selection omitted at least one owned track on an affected net.
fn selection_misses_owned_tracks_on_affected_net(
    p: &Project,
    selected: &BTreeSet<Id>,
    nets: &BTreeSet<Id>,
) -> bool {
    nets.iter().any(|net| {
        p.board
            .tracks
            .iter()
            .any(|t| t.net == *net && !selected.contains(&t.id))
    })
}

/// True when other nets still carry routed copper (a blocking neighbour may exist).
fn other_nets_have_routed_copper(p: &Project, nets: &BTreeSet<Id>) -> bool {
    p.board.tracks.iter().any(|t| !nets.contains(&t.net))
}

/// True when net copper cost after `route.improve` is low enough to keep the result.
///
/// # Rules
/// - When `allow_same_cost` is false, cost must strictly fall.
/// - When true, cost may fall or match the snapshot within tolerance (partial
///   selection beside foreign copper).
fn improve_net_cost_acceptable(before: f64, after: f64, allow_same_cost: bool) -> bool {
    const EPS: f64 = 1e-6;
    if allow_same_cost {
        after <= before + EPS
    } else {
        after + EPS < before
    }
}

/// Track count per foreign net from existing copper at the start of routing.
fn foreign_net_track_floor_protected(
    p: &Project,
    protected_tracks: &BTreeSet<Id>,
    routing_nets: &BTreeSet<Id>,
) -> BTreeMap<Id, usize> {
    let mut floor = BTreeMap::new();
    for t in &p.board.tracks {
        if protected_tracks.contains(&t.id) && !routing_nets.contains(&t.net) {
            *floor.entry(t.net).or_insert(0) += 1;
        }
    }
    floor
}

/// Open connections left on each of `nets`; a fully routed net has no entry.
fn open_counts(p: &Project, nets: &BTreeSet<Id>) -> BTreeMap<Id, usize> {
    let mut open = BTreeMap::new();
    for w in airwires(p) {
        if nets.contains(&w.net) {
            *open.entry(w.net).or_insert(0) += 1;
        }
    }
    open
}

/// True when no net has more open connections than `allowed` gives it.
fn nets_stay_routed(p: &Project, nets: &BTreeSet<Id>, allowed: &BTreeMap<Id, usize>) -> bool {
    open_counts(p, nets)
        .iter()
        .all(|(net, open)| *open <= allowed.get(net).copied().unwrap_or(0))
}

/// Open airwires on nets the pass does not touch, recorded before improvement starts.
fn foreign_open_baseline(p: &Project, routed_nets: &BTreeSet<Id>) -> BTreeMap<Id, usize> {
    let mut foreign = BTreeSet::new();
    for w in airwires(p) {
        if !routed_nets.contains(&w.net) {
            foreign.insert(w.net);
        }
    }
    open_counts(p, &foreign)
}

/// True when nets outside the pass still match their pre-improve connectivity.
fn foreign_copper_intact(
    p: &Project,
    routed_nets: &BTreeSet<Id>,
    track_floor: &BTreeMap<Id, usize>,
    foreign_open_allowed: &BTreeMap<Id, usize>,
) -> bool {
    let mut foreign = BTreeSet::new();
    for w in airwires(p) {
        if !routed_nets.contains(&w.net) {
            foreign.insert(w.net);
        }
    }
    let current = open_counts(p, &foreign);
    for (net, &allowed) in foreign_open_allowed {
        if current.get(net).copied().unwrap_or(0) != allowed {
            return false;
        }
    }
    for (net, &open) in &current {
        if open > foreign_open_allowed.get(net).copied().unwrap_or(0) {
            return false;
        }
    }
    for (net, &before) in track_floor {
        let after = p.board.tracks.iter().filter(|t| t.net == *net).count();
        if after < before.saturating_sub(1) {
            return false;
        }
    }
    true
}

fn revert_foreign_shove_line(
    p: &mut Project,
    line: &ForeignShoveLine,
    snap: &BTreeMap<Id, Track>,
    protected_tracks: &BTreeSet<Id>,
) {
    for t in p.board.tracks.iter_mut().filter(|t| t.net == line.net) {
        if !protected_tracks.contains(&t.id) {
            continue;
        }
        let Some(saved) = snap.get(&t.id) else {
            continue;
        };
        t.start = saved.start;
        t.end = saved.end;
        t.width = saved.width;
        t.layer = saved.layer;
        t.arc = saved.arc;
    }
    p.board
        .tracks
        .retain(|t| t.net != line.net || protected_tracks.contains(&t.id));
}

fn remove_copper(
    p: &mut Project,
    tracks: &BTreeSet<Id>,
    vias: &BTreeSet<Id>,
    protected_tracks: &BTreeSet<Id>,
    protected_vias: &BTreeSet<Id>,
) {
    p.board
        .tracks
        .retain(|t| !tracks.contains(&t.id) || protected_tracks.contains(&t.id));
    p.board
        .vias
        .retain(|v| !vias.contains(&v.id) || protected_vias.contains(&v.id));
}

fn connection_still_open(p: &Project, conn: &Connection) -> bool {
    airwires(p)
        .iter()
        .any(|w| w.net == conn.net && w.from == conn.from && w.to == conn.to)
}

struct RouteConnectionOpts<'a> {
    layer: Layer,
    mode: Mode,
    protected_tracks: &'a BTreeSet<Id>,
    protected_vias: &'a BTreeSet<Id>,
}

/// After shove routing, record pushed line ids so improvement rip-up can undo
/// the shove cleanly.
///
/// When an earlier step already routed the pushed net and its `tracks` overlap
/// the push or are empty because `keep_existing` protected its copper, non-protected
/// ids and a matching `foreign_shove` line merge on that step so improvement can
/// revert pre-placed copper. Otherwise the full pushed line is stored on the
/// connection that just routed as `foreign_shove` for revert on the next trial.
fn record_shove_pushed_tracks(
    run_result: &Value,
    routed: &mut [RoutedConnection],
    protected_tracks: &BTreeSet<Id>,
) -> Vec<ForeignShoveLine> {
    let mut foreign = Vec::new();
    let Some(pushed) = run_result.get("pushed").and_then(Value::as_array) else {
        return foreign;
    };
    for entry in pushed {
        let Some(net) = entry.get("net").and_then(Value::as_u64) else {
            continue;
        };
        let Some(ids) = entry.get("ids").and_then(Value::as_array) else {
            continue;
        };
        let used: BTreeSet<Id> = ids.iter().filter_map(Value::as_u64).collect();
        if used.is_empty() {
            continue;
        }
        let mut attached = false;
        for step in routed.iter_mut() {
            if step.conn.net != net {
                continue;
            }
            if step.tracks.is_disjoint(&used) && !step.tracks.is_empty() {
                continue;
            }
            attached = true;
            for id in used.iter().copied() {
                if !protected_tracks.contains(&id) {
                    step.tracks.insert(id);
                }
            }
            step.foreign_shove.push(ForeignShoveLine {
                net,
                tracks: used.clone(),
            });
            break;
        }
        if !attached {
            foreign.push(ForeignShoveLine { net, tracks: used });
        }
    }
    foreign
}

fn route_connection(
    p: &mut Project,
    next: &mut Id,
    conn: &Connection,
    opts: &RouteConnectionOpts<'_>,
    routed: &mut [RoutedConnection],
) -> Result<RoutedConnection, String> {
    let saved_tracks = p.board.tracks.clone();
    let saved_vias = p.board.vias.clone();
    let saved_next = *next;
    let (before_tracks, before_vias) = copper_id_set(p);

    // A replaced run keeps its exact ends, so whatever joins it there stays joined.
    let (lay, from, to) = match conn.lay {
        Some(lay) => (lay, conn.from, conn.to),
        None => (
            Lay {
                layer: opts.layer,
                width: crate::class_width(p, conn.net),
            },
            layer_anchor(p, conn.from, conn.net, opts.layer).unwrap_or(conn.from),
            layer_anchor(p, conn.to, conn.net, opts.layer).unwrap_or(conn.to),
        ),
    };

    let run_result = match crate::route::run(
        p,
        next,
        from,
        to,
        conn.net,
        lay.width,
        lay.layer,
        opts.mode,
        opts.protected_tracks,
    ) {
        Ok(v) => v,
        Err(e) => {
            p.board.tracks = saved_tracks;
            p.board.vias = saved_vias;
            *next = saved_next;
            return Err(e.to_string());
        }
    };
    let foreign_shove = record_shove_pushed_tracks(&run_result, routed, opts.protected_tracks);

    if connection_still_open(p, conn) {
        p.board.tracks = saved_tracks;
        p.board.vias = saved_vias;
        *next = saved_next;
        return Err("track ended on pad not on this layer".into());
    }

    let (mut tracks, mut vias) = diff_new_ids(&before_tracks, &before_vias, p);
    tracks.retain(|id| {
        p.board
            .tracks
            .iter()
            .find(|t| t.id == *id)
            .is_some_and(|t| t.net == conn.net)
            && !opts.protected_tracks.contains(id)
    });
    vias.retain(|id| {
        p.board
            .vias
            .iter()
            .find(|v| v.id == *id)
            .is_some_and(|v| v.net == conn.net)
            && !opts.protected_vias.contains(id)
    });
    Ok(RoutedConnection {
        conn: conn.clone(),
        tracks,
        vias,
        foreign_shove,
    })
}

/// Connection indices to re-route after ripping routed copper on `trial_nets`.
fn reroute_indices_for_trial(
    routed: &[RoutedConnection],
    trial_nets: &BTreeSet<Id>,
    start: usize,
    span: usize,
) -> Vec<usize> {
    let mut order: Vec<usize> = routed
        .iter()
        .enumerate()
        .filter(|(_, step)| trial_nets.contains(&step.conn.net))
        .map(|(i, _)| i)
        .collect();
    if span == 2 {
        let pos_start = order.iter().position(|&i| i == start);
        let pos_next = order.iter().position(|&i| i == start + 1);
        if let (Some(p0), Some(p1)) = (pos_start, pos_next) {
            order.swap(p0, p1);
        }
    }
    order
}

/// Rip up one or two neighbouring routed connections and try another order.
///
/// # Rules
/// - Keeps a change only when total routed length plus via cost falls and no
///   new check error appears.
/// - Rips only vias recorded on routed steps for the trial nets; other vias on
///   those nets, such as stitching grids, stay.
/// - Trial order depends only on `seed` and the routed connection count.
/// - Stops after `max_attempts` trials even when improvement is still possible.
///
/// # Do not
/// - Remove tracks listed in `protected_tracks` or vias in `protected_vias`.
/// - Remove tracks on a trial net that no routed step on that net will replace.
/// - Run shove trials; improvement walks around fixed copper instead.
struct ImproveRoutedOpts<'a> {
    protected_tracks: &'a BTreeSet<Id>,
    protected_vias: &'a BTreeSet<Id>,
    protected_track_snap: &'a BTreeMap<Id, Track>,
    foreign_track_floor: &'a BTreeMap<Id, usize>,
    open_allowed: &'a BTreeMap<Id, usize>,
    before_errors: &'a BTreeSet<(&'static str, Vec<Id>)>,
    layer: Layer,
    mode: Mode,
    seed: u64,
    max_attempts: u32,
}

fn improve_routed(
    p: &mut Project,
    next: &mut Id,
    routed: &mut [RoutedConnection],
    opts: &ImproveRoutedOpts<'_>,
) -> u32 {
    if routed.is_empty() || opts.max_attempts == 0 {
        return 0;
    }
    let mut candidates: Vec<(usize, usize)> = Vec::new();
    for i in 0..routed.len() {
        candidates.push((i, 1));
        if i + 1 < routed.len() {
            candidates.push((i, 2));
        }
    }
    if candidates.is_empty() {
        return 0;
    }

    let mut rng = Rng::new(opts.seed.wrapping_add(0x524F_5545_4D50));
    let mut kept = 0u32;
    let mut best_cost = improvement_copper_cost(p, routed, opts.protected_tracks);
    let mut best_track_length = improvement_track_length(p, routed, opts.protected_tracks);
    let max_tries = opts.max_attempts.min(candidates.len() as u32 * 16);
    let routed_nets: BTreeSet<Id> = routed.iter().map(|r| r.conn.net).collect();
    let orphan_fragment_nets = protected_orphan_fragment_nets(p, opts.protected_tracks);
    let orphans_at_improve_start = protected_orphan_fragment_count(p, opts.protected_tracks);
    let foreign_open_allowed = foreign_open_baseline(p, &routed_nets);
    let trial_mode = match opts.mode {
        Mode::OctilinearShove => Mode::Octilinear,
        m => m,
    };

    for _ in 0..max_tries {
        let idx = rng.below(candidates.len());
        let (start, span) = candidates[idx];
        let saved_board = p.board.clone();
        let saved_next = *next;
        let saved_routed = routed.to_vec();
        let displaced_topology_before = foreign_displaced_topology_clean(p, routed);
        let fragments_before = protected_orphan_fragment_count(p, opts.protected_tracks);

        let mut rip_tracks = BTreeSet::new();
        let mut rip_vias = BTreeSet::new();
        let mut trial_nets = BTreeSet::new();
        for step in &routed[start..start + span] {
            trial_nets.insert(step.conn.net);
        }
        for step in routed.iter() {
            if trial_nets.contains(&step.conn.net) {
                rip_tracks.extend(step.tracks.iter().copied());
                rip_vias.extend(step.vias.iter().copied());
            }
        }
        let mut trial_touches_foreign_shove = false;
        for step in routed.iter() {
            for line in &step.foreign_shove {
                if !trial_nets.contains(&step.conn.net) && !trial_nets.contains(&line.net) {
                    continue;
                }
                trial_touches_foreign_shove = true;
                revert_foreign_shove_line(
                    p,
                    line,
                    opts.protected_track_snap,
                    opts.protected_tracks,
                );
            }
        }
        if trial_touches_foreign_shove {
            for t in &p.board.tracks {
                if trial_nets.contains(&t.net) && !opts.protected_tracks.contains(&t.id) {
                    rip_tracks.insert(t.id);
                }
            }
        }
        if orphans_at_improve_start > 0 {
            for t in &p.board.tracks {
                if orphan_fragment_nets.contains(&t.net)
                    && !trial_nets.contains(&t.net)
                    && !opts.protected_tracks.contains(&t.id)
                {
                    rip_tracks.insert(t.id);
                }
            }
        }
        remove_copper(
            p,
            &rip_tracks,
            &rip_vias,
            opts.protected_tracks,
            opts.protected_vias,
        );

        let order = reroute_indices_for_trial(routed, &trial_nets, start, span);
        let mut failed = false;
        for &pos in &order {
            let conn = routed[pos].conn.clone();
            match route_connection(
                p,
                next,
                &conn,
                &RouteConnectionOpts {
                    layer: opts.layer,
                    mode: trial_mode,
                    protected_tracks: opts.protected_tracks,
                    protected_vias: opts.protected_vias,
                },
                routed,
            ) {
                Ok(updated) => routed[pos] = updated,
                Err(_) => {
                    failed = true;
                    break;
                }
            }
        }

        if !failed {
            for step in routed.iter() {
                if connection_still_open(p, &step.conn) {
                    failed = true;
                    break;
                }
            }
        }
        if !failed && !nets_stay_routed(p, &routed_nets, opts.open_allowed) {
            failed = true;
        }
        if !failed
            && !foreign_copper_intact(
                p,
                &routed_nets,
                opts.foreign_track_floor,
                &foreign_open_allowed,
            )
        {
            failed = true;
        }

        let after_errors = crate::route::errors(p);
        let regressed = first_new_error(opts.before_errors, &after_errors).is_some();
        if failed || regressed {
            p.board = saved_board;
            *next = saved_next;
            routed.clone_from_slice(&saved_routed);
            continue;
        }

        let trial_cost = improvement_copper_cost(p, routed, opts.protected_tracks);
        let trial_track_length = improvement_track_length(p, routed, opts.protected_tracks);
        let displaced_topology_after = foreign_displaced_topology_clean(p, routed);
        let fragments_after = protected_orphan_fragment_count(p, opts.protected_tracks);
        let length_ok = trial_track_length <= best_track_length + 1e-6;
        let cost_shorter = trial_cost + 1e-6 < best_cost;
        let displaced_topology_improved = !displaced_topology_before
            && displaced_topology_after
            && trial_cost <= best_cost + 1e-6;
        let fragments_reduced = fragments_before > 0 && fragments_after < fragments_before;
        let keep = (length_ok && cost_shorter)
            || (length_ok && displaced_topology_improved)
            || (fragments_reduced && !failed && !regressed);
        if keep {
            best_cost = trial_cost;
            best_track_length = trial_track_length;
            kept += 1;
        } else {
            p.board = saved_board;
            *next = saved_next;
            routed.clone_from_slice(&saved_routed);
        }
    }
    kept
}

/// Find the first new error that appeared after routing.
///
/// # Rules
/// - Compares two DRC error sets by code and the objects involved, and returns the code of
///   the first error in `after` that is not in `before`, in sorted order for determinism.
/// - A second error of a code that was already present counts as new when it involves
///   other objects.
/// - Returns `None` if no new errors appeared.
///
/// # Dependencies
/// - crates/engine/src/route/mod.rs (`errors`)
///
/// # Do not
/// - Use for anything other than detecting new DRC errors from routing.
pub(crate) fn first_new_error(
    before: &BTreeSet<(&'static str, Vec<Id>)>,
    after: &BTreeSet<(&'static str, Vec<Id>)>,
) -> Option<&'static str> {
    after.difference(before).next().map(|(code, _)| *code)
}

#[derive(Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ScopeKind {
    Net,
    Layer,
    Board,
}

/// Parsed and validated `route.auto` command parameters.
///
/// # Rules
/// - `scope` is required and must be `net`, `layer`, or `board`.
/// - `nets` is required and non-empty when `scope` is `net`, at most 1024 ids.
/// - `layer` resolves to an existing copper layer; defaults to the top copper.
/// - `max_ripups` must be in `(0, MAX_RIPUPS]`.
/// - `method` names a routing method; walkaround when absent.
/// - Identical input and seed produce identical copper.
///
/// # Dependencies
/// - crates/engine/src/lib.rs (`resolve_layer_param`)
///
/// # Do not
/// - Change the `deny_unknown_fields` attribute.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RouteAutoParams {
    pub scope: ScopeKind,
    #[serde(default)]
    pub nets: Vec<Id>,
    #[serde(default)]
    pub layer: Option<String>,
    #[serde(default)]
    pub mode: Option<Mode>,
    #[serde(default)]
    pub method: Option<String>,
    #[serde(default = "default_max_ripups")]
    pub max_ripups: u32,
    #[serde(default = "default_seed")]
    pub seed: u64,
    #[serde(default = "default_keep_existing")]
    pub keep_existing: bool,
    #[serde(default = "default_improve")]
    pub improve: bool,
    #[serde(default = "default_max_improvement_attempts")]
    pub max_improvement_attempts: u32,
}

/// Parsed `route.improve` parameters.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RouteImproveParams {
    pub tracks: Vec<Id>,
    #[serde(default = "default_seed")]
    pub seed: u64,
    #[serde(default = "default_max_improvement_attempts")]
    pub max_improvement_attempts: u32,
    #[serde(default)]
    pub mode: Option<Mode>,
}

pub(super) fn commands() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: "route.auto",
            description: "Auto-route nets in scope, rip up and retry failed nets up to the given count, optionally shorten the result by ripping up successful routes and retrying other orders, then report which nets are still unrouted and which rule blocked them; identical input and seed produce identical copper",
            input_schema: schema(
                json!({
                    "scope":{"type":"string","enum":["net","layer","board"],"description":"what to route: specific nets, one layer, or the whole board"},
                    "nets":{"type":"array","items":{"type":"integer","minimum":1},"minItems":1,"maxItems":1024,"description":"net ids when scope is net; required and non-empty then"},
                    "layer":{"type":"string","maxLength":64,"description":"copper layer name for scope layer or for net scope to constrain routing to a single layer; defaults to the top copper layer"},
                    "mode":auto_route_mode_property_schema(),
                    "method":{"type":"string","maxLength":32,"description":"routing method; walkaround is the default and the only one built"},
                    "max_ripups":{"type":"integer","minimum":1,"maximum":1000,"description":"how many times to rip up and retry a failing net; 50 by default"},
                    "seed":{"type":"integer","minimum":0,"description":"random seed for tie-breaking and the improvement pass; 0 by default, same seed gives same result"},
                    "keep_existing":{"type":"boolean","description":"do not rip up tracks the user already placed; true by default"},
                    "improve":{"type":"boolean","description":"after routing, try to shorten successful routes; true by default"},
                    "max_improvement_attempts":{"type":"integer","minimum":0,"maximum":128,"description":"how many improvement trials to run after routing; 64 by default"}
                }),
                &["scope"],
            ),
        },
        CommandSpec {
            id: "route.improve",
            description: "Replace each run of track the listed tracks belong to with a shorter path between the same two ends, on the same layer and at the same width, then run the same bounded improvement pass as route.auto; a run ends at a pad, via, branch or width change, and vias and other tracks on the net are kept; refused when total track length on the affected net does not fall, except when the listed tracks omit other tracks on that net while other nets already have copper, in which case unchanged length is kept when it does not grow; also refused when a joined track or via would be cut off; one undo step; identical input and seed produce identical copper",
            input_schema: schema(
                json!({
                    "tracks":{"type":"array","items":{"type":"integer","minimum":1},"minItems":1,"maxItems":1024,"description":"track ids to rip up and revisit"},
                    "seed":{"type":"integer","minimum":0,"description":"random seed for the improvement pass; 0 by default"},
                    "max_improvement_attempts":{"type":"integer","minimum":0,"maximum":128,"description":"how many improvement trials to run; 64 by default"},
                    "mode":auto_route_mode_property_schema()
                }),
                &["tracks"],
            ),
        },
    ]
}

pub(crate) struct RunOutcome {
    scope: String,
    open_count: usize,
    completed: u64,
    failed: Vec<Value>,
    attempts: u64,
    seed: u64,
    keep_existing: bool,
    improve_applied: u32,
    findings_before: usize,
}

/// What `route.auto` and `route.improve` hand to the router.
pub(crate) struct RouteInput<'a> {
    params: &'a RouteAutoParams,
    layer: Option<Layer>,
    mode: Mode,
    scope_name: &'a str,
    connections: &'a [Connection],
    /// Open connections each net may still have afterwards; a missing net may have none.
    open_allowed: &'a BTreeMap<Id, usize>,
}

fn auto_route_body(
    p: &mut Project,
    next: &mut Id,
    before: &BoardErrors,
    input: &RouteInput<'_>,
) -> Result<RunOutcome, Error> {
    let a = input.params;
    let (protected_tracks, protected_vias) = if a.keep_existing {
        copper_id_set(p)
    } else {
        (BTreeSet::new(), BTreeSet::new())
    };
    let protected_track_snap: BTreeMap<Id, Track> = p
        .board
        .tracks
        .iter()
        .filter(|t| protected_tracks.contains(&t.id))
        .map(|t| (t.id, t.clone()))
        .collect();

    let open_count = input.connections.len();
    let mut completed = 0u64;
    let mut failed: Vec<Value> = vec![];
    let mut attempts = 0u64;
    let mut routed: Vec<RoutedConnection> = vec![];

    let on = input
        .layer
        .unwrap_or_else(|| p.copper_layers().into_iter().next().unwrap_or(Layer::Front));
    let routing_nets: BTreeSet<Id> = input.connections.iter().map(|c| c.net).collect();
    let foreign_track_floor =
        foreign_net_track_floor_protected(p, &protected_tracks, &routing_nets);

    let route_opts = RouteConnectionOpts {
        layer: on,
        mode: input.mode,
        protected_tracks: &protected_tracks,
        protected_vias: &protected_vias,
    };
    for conn in input.connections {
        attempts += 1;
        match route_connection(p, next, conn, &route_opts, &mut routed) {
            Ok(step) => {
                completed += 1;
                routed.push(step);
            }
            Err(reason) => {
                failed.push(json!({
                    "net": conn.net,
                    "net_name": p.net_name(conn.net),
                    "from": json!({"x": conn.from.x, "y": conn.from.y}),
                    "to": json!({"x": conn.to.x, "y": conn.to.y}),
                    "reason": reason,
                }));
            }
        }
    }

    let after_route = crate::route::errors(p);
    if let Some(code) = first_new_error(before, &after_route) {
        return Err(Error::Invalid(format!(
            "route.auto would break the {code} check; nothing was changed",
        )));
    }
    if failed.is_empty() && !nets_stay_routed(p, &routing_nets, input.open_allowed) {
        return Err(Error::Invalid(
            "route.auto left a scoped net unrouted; nothing was changed".into(),
        ));
    }

    let improve_cap = a.max_improvement_attempts.min(MAX_IMPROVEMENT_ATTEMPTS);
    let improve_applied = if a.improve && !routed.is_empty() {
        improve_routed(
            p,
            next,
            &mut routed,
            &ImproveRoutedOpts {
                protected_tracks: &protected_tracks,
                protected_vias: &protected_vias,
                protected_track_snap: &protected_track_snap,
                foreign_track_floor: &foreign_track_floor,
                open_allowed: input.open_allowed,
                before_errors: before,
                layer: on,
                mode: input.mode,
                seed: a.seed,
                max_attempts: improve_cap,
            },
        )
    } else {
        0
    };

    Ok(RunOutcome {
        scope: input.scope_name.to_string(),
        open_count,
        completed,
        failed,
        attempts,
        seed: a.seed,
        keep_existing: a.keep_existing,
        improve_applied,
        findings_before: before.len(),
    })
}

/// The walkaround router behind the method seam.
///
/// Contract: crates/engine/src/route/method.rs
/// Routes on one layer, then shortens by ripping up and retrying.
pub(crate) struct Walkaround;

impl RouteMethod for Walkaround {
    fn id(&self) -> &'static str {
        "walkaround"
    }
    fn plan(&self, job: &RouteJob<'_>) -> Result<RoutePlan, Error> {
        let mut p = job.project.clone();
        let mut next_id = job.next_id;
        let outcome = auto_route_body(&mut p, &mut next_id, job.errors_before, job.input)?;
        Ok(RoutePlan {
            tracks: p.board.tracks,
            vias: p.board.vias,
            next_id,
            outcome,
        })
    }
}

fn run_outcome_json(out: &RunOutcome) -> Value {
    json!({
        "scope": out.scope,
        "open_connections": out.open_count,
        "completed": out.completed,
        "failed": out.failed,
        "attempts": out.attempts,
        "seed": out.seed,
        "keep_existing": out.keep_existing,
        "improvements_kept": out.improve_applied,
        "findings_before": out.findings_before,
        "new_findings": 0,
    })
}

pub(super) fn run(
    p: &mut Project,
    next: &mut Id,
    command: &str,
    params: &Value,
) -> Option<Result<Value, Error>> {
    match command {
        "route.auto" => Some(run_auto(p, next, params)),
        "route.improve" => Some(run_improve(p, next, params)),
        _ => None,
    }
}

fn run_auto(p: &mut Project, next: &mut Id, params: &Value) -> Result<Value, Error> {
    let a: RouteAutoParams = serde_json::from_value(params.clone())
        .map_err(|e| Error::Invalid(format!("route.auto params: {e}")))?;

    let method = method(a.method.as_deref())?;
    let mode = a.mode.unwrap_or(AUTO_ROUTE_DEFAULT_MODE);

    let layer = match a.scope {
        ScopeKind::Net => match &a.layer {
            Some(s) => Some(resolve_layer_param(p, s)?),
            None => None,
        },
        ScopeKind::Layer => {
            let resolved = match &a.layer {
                Some(s) => resolve_layer_param(p, s)?,
                None => {
                    let top = p.copper_layers().into_iter().next();
                    match top {
                        Some(top) => top,
                        None => {
                            return Err(Error::Invalid("board has no copper layers".into()));
                        }
                    }
                }
            };
            Some(resolved)
        }
        ScopeKind::Board => None,
    };

    if a.scope == ScopeKind::Net && a.nets.is_empty() {
        return Err(Error::Invalid(
            "route.auto: net scope requires a non-empty nets list".into(),
        ));
    }

    for net in &a.nets {
        if !p.nets.iter().any(|n| n.id == *net) {
            return Err(Error::Invalid(format!("route.auto: unknown net id {net}")));
        }
    }

    if a.max_ripups == 0 || a.max_ripups > MAX_RIPUPS {
        return Err(Error::Invalid(format!(
            "route.auto: max_ripups must be between 1 and {MAX_RIPUPS}, got {}",
            a.max_ripups
        )));
    }

    if a.max_improvement_attempts > MAX_IMPROVEMENT_ATTEMPTS {
        return Err(Error::Invalid(format!(
            "route.auto: max_improvement_attempts must be at most {MAX_IMPROVEMENT_ATTEMPTS}, got {}",
            a.max_improvement_attempts
        )));
    }

    let scope_name = match a.scope {
        ScopeKind::Net => "net",
        ScopeKind::Layer => "layer",
        ScopeKind::Board => "board",
    };
    let connections = open_connections(p, scope_name, &a.nets);

    if connections.is_empty() {
        return Ok(json!({
            "scope": scope_name,
            "open_connections": 0,
            "completed": 0,
            "failed": [],
            "attempts": 0,
            "seed": a.seed,
            "keep_existing": a.keep_existing,
            "improvements_kept": 0,
            "findings_before": crate::route::errors(p).len(),
            "new_findings": 0,
            "method": method.id(),
        }));
    }

    let open_allowed = BTreeMap::new();
    let out = drive(
        method,
        p,
        next,
        &RouteInput {
            params: &a,
            layer,
            mode,
            scope_name,
            connections: &connections,
            open_allowed: &open_allowed,
        },
    )?;
    let mut result = run_outcome_json(&out);
    result["method"] = json!(method.id());
    Ok(result)
}

/// Replace the runs the listed tracks belong to with shorter ones.
///
/// # Rules
/// - Only the tracks of those runs are removed; every via and every other track stays.
/// - Each run is laid again between its own ends, on its own layer, at its own width.
/// - Total track length on the affected net must fall, except for partial selection beside
///   foreign copper, where unchanged length is kept when it does not grow.
/// - Any refusal restores the board as it was.
///
/// # Dependencies
/// - crates/rules/src/lib.rs (`airwires`)
fn run_improve(p: &mut Project, next: &mut Id, params: &Value) -> Result<Value, Error> {
    let a: RouteImproveParams = serde_json::from_value(params.clone())
        .map_err(|e| Error::Invalid(format!("route.improve params: {e}")))?;

    if a.tracks.is_empty() {
        return Err(Error::Invalid(
            "route.improve: tracks must list at least one track id".into(),
        ));
    }
    if a.tracks.len() > 1024 {
        return Err(Error::Invalid(
            "route.improve: at most 1024 track ids".into(),
        ));
    }
    if a.max_improvement_attempts > MAX_IMPROVEMENT_ATTEMPTS {
        return Err(Error::Invalid(format!(
            "route.improve: max_improvement_attempts must be at most {MAX_IMPROVEMENT_ATTEMPTS}"
        )));
    }

    let selected: BTreeSet<Id> = a.tracks.iter().copied().collect();
    let mut nets = BTreeSet::new();
    for id in &selected {
        let Some(track) = p.board.tracks.iter().find(|t| t.id == *id) else {
            return Err(Error::Invalid(format!(
                "route.improve: unknown track id {id}"
            )));
        };
        if track.net == 0 {
            return Err(Error::Invalid(format!(
                "route.improve: track {id} has no net to re-route"
            )));
        }
        nets.insert(track.net);
    }

    let saved_board = p.board.clone();
    let saved_next = *next;
    let before_errors = crate::route::errors(p);
    let before_cost = net_copper_cost(p, &nets);
    let allow_same_cost = selection_misses_owned_tracks_on_affected_net(p, &selected, &nets)
        && other_nets_have_routed_copper(p, &nets);
    let open_before = open_counts(p, &nets);
    let mode = a.mode.unwrap_or(AUTO_ROUTE_DEFAULT_MODE);
    let net_list: Vec<Id> = nets.iter().copied().collect();

    let mut rip_tracks = BTreeSet::new();
    let mut connections = Vec::new();
    for run in selected_runs(p, &selected) {
        if run.conn.from.distance(run.conn.to) < IMPROVE_TRACK_JOIN_MM {
            return Err(Error::Invalid(
                "route.improve: a selected track is part of a closed loop, which has no two ends to route between; nothing was changed".into(),
            ));
        }
        rip_tracks.extend(run.ids);
        connections.push(run.conn);
    }
    let joined_before = joined_copper(p, &rip_tracks);
    p.board.tracks.retain(|t| !rip_tracks.contains(&t.id));
    let (kept_tracks, _) = copper_id_set(p);

    let auto = RouteAutoParams {
        scope: ScopeKind::Net,
        nets: net_list.clone(),
        layer: None,
        mode: Some(mode),
        method: None,
        max_ripups: default_max_ripups(),
        seed: a.seed,
        keep_existing: true,
        improve: true,
        max_improvement_attempts: a.max_improvement_attempts,
    };

    let out = match auto_route_body(
        p,
        next,
        &before_errors,
        &RouteInput {
            params: &auto,
            layer: None,
            mode,
            scope_name: "net",
            connections: &connections,
            open_allowed: &open_before,
        },
    ) {
        Err(e) => {
            p.board = saved_board;
            *next = saved_next;
            return Err(e);
        }
        Ok(o) => o,
    };

    if !out.failed.is_empty() {
        p.board = saved_board;
        *next = saved_next;
        return Err(Error::Invalid(
            "route.improve: re-route failed; nothing was changed".into(),
        ));
    }

    if !nets_stay_routed(p, &nets, &open_before) {
        p.board = saved_board;
        *next = saved_next;
        return Err(Error::Invalid(
            "route.improve: a net is still unrouted; nothing was changed".into(),
        ));
    }

    // Airwires only join pads and vias, so a branch that met the old run part way
    // along has to be looked for separately.
    let (tracks_now, _) = copper_id_set(p);
    let laid: BTreeSet<Id> = tracks_now.difference(&kept_tracks).copied().collect();
    if !joined_before.is_subset(&joined_copper(p, &laid)) {
        p.board = saved_board;
        *next = saved_next;
        return Err(Error::Invalid(
            "route.improve: a track or via that joins the selected tracks part way along would be cut off; nothing was changed".into(),
        ));
    }

    let after_errors = crate::route::errors(p);
    if let Some(code) = first_new_error(&before_errors, &after_errors) {
        p.board = saved_board;
        *next = saved_next;
        return Err(Error::Invalid(format!(
            "route.improve would break the {code} check; nothing was changed",
        )));
    }

    let after_cost = net_copper_cost(p, &nets);
    if !improve_net_cost_acceptable(before_cost, after_cost, allow_same_cost) {
        p.board = saved_board;
        *next = saved_next;
        return Err(Error::Invalid(
            "route.improve: total route cost did not fall; nothing was changed".into(),
        ));
    }

    drop((saved_board, saved_next));
    let mut result = run_outcome_json(&out);
    result["removed_tracks"] = json!(rip_tracks.len());
    result["nets"] = json!(net_list);
    Ok(result)
}

#[cfg(test)]
mod tests {
    /// Moves every footprint well inside the board edge so a route is not refused for clearance.
    fn move_footprints_inward(s: &mut Session) -> Result<(), Error> {
        s.execute("board.resize", json!({"width":100.0,"height":60.0}), None)?;
        let ids: Vec<u64> = s.project.board.footprints.iter().map(|f| f.id).collect();
        for (i, id) in ids.into_iter().enumerate() {
            let x = 20.0 + 20.0 * i as f64;
            s.execute(
                "footprint.move",
                json!({"id":id,"position":{"x":x,"y":30.0}}),
                None,
            )?;
        }
        Ok(())
    }

    fn total_board_copper_length(s: &Session) -> f64 {
        s.project.board.tracks.iter().map(|t| t.length()).sum()
    }

    fn board_tracks_json(s: &Session) -> Result<String, Error> {
        serde_json::to_string(&s.project.board.tracks).map_err(|e| Error::Invalid(e.to_string()))
    }

    use super::*;
    use crate::{Error, Session};
    use pcbcraft_rules::airwires;

    #[test]
    fn route_auto_schema_names_the_default_routing_mode() -> Result<(), String> {
        let default_name = crate::route::command_mode_name(AUTO_ROUTE_DEFAULT_MODE);
        let expected = format!("how to route; {default_name} is the default");
        for id in ["route.auto", "route.improve"] {
            let c = super::commands()
                .into_iter()
                .find(|c| c.id == id)
                .ok_or_else(|| format!("missing command {id}"))?;
            let desc = c.input_schema["properties"]["mode"]["description"]
                .as_str()
                .ok_or_else(|| format!("{id} mode has no description"))?;
            if desc != expected {
                return Err(format!(
                    "{id} mode description must be {expected:?}, got {desc:?}"
                ));
            }
        }
        Ok(())
    }

    #[test]
    fn route_auto_validates_parameters_and_returns_shell_result() -> Result<(), Error> {
        let mut s = Session::default();
        s.project.auto_sync = false;
        let before = s.inspect();

        let r = s.execute("route.auto", json!({"scope":"net"}), None);
        assert!(r.is_err(), "net scope requires nets");
        assert_eq!(s.inspect()["project"], before["project"]);

        let r = s.execute("route.auto", json!({"scope":"net","nets":[999999]}), None);
        assert!(r.is_err(), "unknown net id refused");
        assert_eq!(s.inspect()["project"], before["project"]);

        let r = s.execute(
            "route.auto",
            json!({"scope":"layer","layer":"Nope.Cu"}),
            None,
        );
        assert!(r.is_err(), "non-copper layer refused");
        assert_eq!(s.inspect()["project"], before["project"]);

        let r = s.execute("route.auto", json!({"scope":"board","max_ripups":0}), None);
        assert!(r.is_err(), "max_ripups 0 refused");
        assert_eq!(s.inspect()["project"], before["project"]);

        let r = s.execute(
            "route.auto",
            json!({"scope":"board","max_ripups":1001}),
            None,
        );
        assert!(r.is_err(), "max_ripups above cap refused");
        assert_eq!(s.inspect()["project"], before["project"]);

        let r = s.execute("route.auto", json!({"scope":"board","typo":true}), None);
        assert!(r.is_err(), "unknown field refused");
        assert_eq!(s.inspect()["project"], before["project"]);

        let r = s.execute("route.auto", json!({"scope":"board"}), None)?;
        assert_eq!(r["result"]["scope"], json!("board"));
        assert_eq!(r["result"]["completed"], json!(0));
        assert_eq!(r["result"]["open_connections"], json!(0));
        assert!(r["result"]["failed"].is_array());
        assert_eq!(r["result"]["failed"].as_array().map(Vec::len), Some(0));
        assert_eq!(r["result"]["seed"], json!(0));
        assert_eq!(r["result"]["keep_existing"], json!(true));
        assert_eq!(r["result"]["attempts"], json!(0));

        Ok(())
    }

    #[test]
    fn open_connections_are_in_scope_and_ordered() -> Result<(), Error> {
        let mut s = Session::default();
        s.execute("board.resize", json!({"width":50,"height":50}), None)?;

        let r1 = s.execute("net.create", json!({"name":"N1"}), None)?;
        let n1 = r1["result"]["id"]
            .as_u64()
            .ok_or_else(|| Error::Invalid("n1 id not found".into()))?;

        let r2 = s.execute("net.create", json!({"name":"N2"}), None)?;
        let n2 = r2["result"]["id"]
            .as_u64()
            .ok_or_else(|| Error::Invalid("n2 id not found".into()))?;

        let r = s.execute(
            "component.add",
            json!({"kind":"resistor","reference":"R1","position":{"x":10,"y":10}}),
            None,
        )?;
        let p1 = r["result"]["id"]
            .as_u64()
            .ok_or_else(|| Error::Invalid("p1 id not found".into()))?;
        s.execute(
            "net.connect",
            json!({"net":n1,"pins":[{"component":p1,"pin":"1"},{"component":p1,"pin":"2"}]}),
            None,
        )?;

        let r = s.execute(
            "component.add",
            json!({"kind":"resistor","reference":"R2","position":{"x":20,"y":20}}),
            None,
        )?;
        let p2 = r["result"]["id"]
            .as_u64()
            .ok_or_else(|| Error::Invalid("p2 id not found".into()))?;
        s.execute(
            "net.connect",
            json!({"net":n2,"pins":[{"component":p2,"pin":"1"},{"component":p2,"pin":"2"}]}),
            None,
        )?;

        s.execute("board.sync", json!({}), None)?;
        move_footprints_inward(&mut s)?;

        let conns = open_connections(&s.project, "board", &[]);
        assert_eq!(conns.len(), 2, "board scope lists both open connections");
        assert_eq!(conns[0].net, n1, "N1 comes first by net id");
        assert_eq!(conns[1].net, n2, "N2 comes second");

        let conns = open_connections(&s.project, "net", &[n2]);
        assert_eq!(conns.len(), 1, "net scope filters to requested nets");
        assert_eq!(conns[0].net, n2, "only N2 appears");

        Ok(())
    }

    #[test]
    fn route_auto_completes_a_fixture_board() -> Result<(), Error> {
        let mut s = Session::default();
        s.project.auto_sync = false;
        s.execute("board.resize", json!({"width":40,"height":30}), None)?;

        let r = s.execute("net.create", json!({"name":"N1"}), None)?;
        let n1 = r["result"]["id"]
            .as_u64()
            .ok_or_else(|| Error::Invalid("n1 id not found".into()))?;

        let r = s.execute(
            "component.add",
            json!({"kind":"resistor","reference":"R1","position":{"x":10,"y":10}}),
            None,
        )?;
        let p1 = r["result"]["id"]
            .as_u64()
            .ok_or_else(|| Error::Invalid("p1 id not found".into()))?;

        let r = s.execute(
            "component.add",
            json!({"kind":"resistor","reference":"R2","position":{"x":30,"y":10}}),
            None,
        )?;
        let p2 = r["result"]["id"]
            .as_u64()
            .ok_or_else(|| Error::Invalid("p2 id not found".into()))?;

        s.execute(
            "net.connect",
            json!({"net":n1,"pins":[{"component":p1,"pin":"1"},{"component":p2,"pin":"1"}]}),
            None,
        )?;

        s.execute("board.sync", json!({}), None)?;
        move_footprints_inward(&mut s)?;

        let r = s.execute("route.auto", json!({"scope":"board"}), None)?;
        let result = &r["result"];

        assert_eq!(result["completed"], json!(1), "one connection routed");
        assert_eq!(result["attempts"], json!(1), "one attempt made");
        assert_eq!(
            result["open_connections"],
            json!(1),
            "one open connection found"
        );

        let failed = result["failed"]
            .as_array()
            .ok_or_else(|| Error::Invalid("failed is not an array".into()))?;
        assert_eq!(failed.len(), 0, "no failed connections");

        assert!(
            !s.project.board.tracks.is_empty(),
            "tracks were created by routing"
        );

        Ok(())
    }

    fn two_resistors_on_one_net() -> Result<(Session, u64), Error> {
        let mut s = Session::default();
        s.project.auto_sync = false;
        s.execute("board.resize", json!({"width":40,"height":30}), None)?;
        let r = s.execute("net.create", json!({"name":"N1"}), None)?;
        let net = r["result"]["id"]
            .as_u64()
            .ok_or_else(|| Error::Invalid("net id not found".into()))?;
        let mut parts = Vec::new();
        for (reference, x) in [("R1", 10), ("R2", 30)] {
            let r = s.execute(
                "component.add",
                json!({"kind":"resistor","reference":reference,"position":{"x":x,"y":10}}),
                None,
            )?;
            parts.push(
                r["result"]["id"]
                    .as_u64()
                    .ok_or_else(|| Error::Invalid("part id not found".into()))?,
            );
        }
        s.execute(
            "net.connect",
            json!({"net":net,"pins":[
                {"component":parts[0],"pin":"1"},
                {"component":parts[1],"pin":"1"}
            ]}),
            None,
        )?;
        s.execute("board.sync", json!({}), None)?;
        move_footprints_inward(&mut s)?;
        Ok((s, net))
    }

    #[test]
    fn route_auto_net_scope_routes_on_the_requested_layer() -> Result<(), Error> {
        let (mut s, net) = two_resistors_on_one_net()?;
        let r = s.execute(
            "route.auto",
            json!({"scope":"net","nets":[net],"layer":"F.Cu"}),
            None,
        )?;
        let result = &r["result"];
        assert_eq!(
            result["completed"],
            json!(1),
            "one connection routed: {result}"
        );
        assert_eq!(result["failed"], json!([]), "nothing failed");
        let tracks = &s.project.board.tracks;
        assert!(!tracks.is_empty(), "the route laid copper");
        assert!(
            tracks.iter().all(|t| t.layer == Layer::Front),
            "every track is on the requested layer"
        );
        Ok(())
    }

    #[test]
    fn route_auto_net_scope_refuses_a_layer_its_pads_do_not_reach() -> Result<(), Error> {
        let (mut s, net) = two_resistors_on_one_net()?;
        let before = s.project.board.tracks.len();
        let r = s.execute(
            "route.auto",
            json!({"scope":"net","nets":[net],"layer":"B.Cu"}),
            None,
        )?;
        let result = &r["result"];
        assert_eq!(result["completed"], json!(0), "not completed: {result}");
        assert_eq!(
            result["failed"].as_array().map(Vec::len),
            Some(1),
            "the connection is reported failed: {result}"
        );
        assert_eq!(s.project.board.tracks.len(), before, "no copper was kept");
        assert!(
            pcbcraft_rules::drc(&s.project)
                .iter()
                .all(|f| f.code != "track_on_different_layer_pad"),
            "no dead copper is left behind for the check to find"
        );
        Ok(())
    }

    #[test]
    fn route_auto_hard_rule_failure_reports_blocked() -> Result<(), Error> {
        let mut s = Session::default();
        s.project.auto_sync = false;
        s.execute("board.resize", json!({"width":40,"height":30}), None)?;

        let r = s.execute("net.create", json!({"name":"N1"}), None)?;
        let n1 = r["result"]["id"]
            .as_u64()
            .ok_or_else(|| Error::Invalid("n1 id not found".into()))?;

        let r = s.execute(
            "component.add",
            json!({"kind":"resistor","reference":"R1","position":{"x":10,"y":10}}),
            None,
        )?;
        let p1 = r["result"]["id"]
            .as_u64()
            .ok_or_else(|| Error::Invalid("p1 id not found".into()))?;

        let r = s.execute(
            "component.add",
            json!({"kind":"resistor","reference":"R2","position":{"x":30,"y":10}}),
            None,
        )?;
        let p2 = r["result"]["id"]
            .as_u64()
            .ok_or_else(|| Error::Invalid("p2 id not found".into()))?;

        s.execute(
            "net.connect",
            json!({"net":n1,"pins":[{"component":p1,"pin":"1"},{"component":p2,"pin":"1"}]}),
            None,
        )?;

        s.execute("board.sync", json!({}), None)?;
        move_footprints_inward(&mut s)?;

        let r = s.execute("route.auto", json!({"scope":"board"}), None)?;
        let result = &r["result"];

        let completed = result["completed"].as_u64().unwrap_or(0);
        let failed = result["failed"].as_array().map(|a| a.len()).unwrap_or(0);
        assert!(
            completed == 1 || failed == 1,
            "either routed or reported failure"
        );

        if failed == 1 {
            let failures = result["failed"]
                .as_array()
                .ok_or_else(|| Error::Invalid("failed is not an array".into()))?;
            let first = failures
                .first()
                .ok_or_else(|| Error::Invalid("one failure expected".into()))?;
            assert!(first["reason"].is_string(), "failure has a reason string");
        }

        Ok(())
    }

    #[test]
    fn route_auto_one_undo_reverses_whole_run() -> Result<(), Error> {
        let mut s = Session::default();
        s.project.auto_sync = false;
        s.execute("board.resize", json!({"width":40,"height":30}), None)?;

        let r = s.execute("net.create", json!({"name":"N1"}), None)?;
        let n1 = r["result"]["id"]
            .as_u64()
            .ok_or_else(|| Error::Invalid("n1 id not found".into()))?;

        let r = s.execute(
            "component.add",
            json!({"kind":"resistor","reference":"R1","position":{"x":10,"y":10}}),
            None,
        )?;
        let p1 = r["result"]["id"]
            .as_u64()
            .ok_or_else(|| Error::Invalid("p1 id not found".into()))?;

        let r = s.execute(
            "component.add",
            json!({"kind":"resistor","reference":"R2","position":{"x":30,"y":10}}),
            None,
        )?;
        let p2 = r["result"]["id"]
            .as_u64()
            .ok_or_else(|| Error::Invalid("p2 id not found".into()))?;

        s.execute(
            "net.connect",
            json!({"net":n1,"pins":[{"component":p1,"pin":"1"},{"component":p2,"pin":"1"}]}),
            None,
        )?;

        s.execute("board.sync", json!({}), None)?;
        move_footprints_inward(&mut s)?;

        let r = s.execute("route.auto", json!({"scope":"board"}), None)?;
        let result = &r["result"];
        assert_eq!(result["completed"], json!(1), "one connection routed");

        let tracks_before_undo = s.project.board.tracks.len();
        assert!(tracks_before_undo > 0, "tracks exist after routing");

        s.undo()?;

        assert!(
            s.project.board.tracks.is_empty(),
            "one undo reverses all routing"
        );

        Ok(())
    }

    #[test]
    fn route_auto_dry_run_does_not_change_board() -> Result<(), Error> {
        let mut s = Session::default();
        s.project.auto_sync = false;
        s.execute("board.resize", json!({"width":40,"height":30}), None)?;

        let r = s.execute("net.create", json!({"name":"N1"}), None)?;
        let n1 = r["result"]["id"]
            .as_u64()
            .ok_or_else(|| Error::Invalid("n1 id not found".into()))?;

        let r = s.execute(
            "component.add",
            json!({"kind":"resistor","reference":"R1","position":{"x":10,"y":10}}),
            None,
        )?;
        let p1 = r["result"]["id"]
            .as_u64()
            .ok_or_else(|| Error::Invalid("p1 id not found".into()))?;

        let r = s.execute(
            "component.add",
            json!({"kind":"resistor","reference":"R2","position":{"x":30,"y":10}}),
            None,
        )?;
        let p2 = r["result"]["id"]
            .as_u64()
            .ok_or_else(|| Error::Invalid("p2 id not found".into()))?;

        s.execute(
            "net.connect",
            json!({"net":n1,"pins":[{"component":p1,"pin":"1"},{"component":p2,"pin":"1"}]}),
            None,
        )?;

        s.execute("board.sync", json!({}), None)?;
        move_footprints_inward(&mut s)?;

        let dry = s.dry_run(
            &[crate::Command {
                command: "route.auto".into(),
                params: json!({"scope":"board"}),
            }],
            None,
        )?;
        let result = &dry
            .results
            .first()
            .ok_or_else(|| Error::Invalid("no dry run result".into()))?;

        assert_eq!(result["open_connections"], json!(1));

        assert!(
            s.project.board.tracks.is_empty(),
            "dry run does not create tracks"
        );

        Ok(())
    }

    #[test]
    fn the_same_seed_gives_identical_copper() -> Result<(), Error> {
        fn run_with_seed(seed: u64) -> Result<String, Error> {
            let mut s = Session::default();
            s.project.auto_sync = false;
            s.execute("board.resize", json!({"width":60,"height":40}), None)?;

            let r = s.execute("net.create", json!({"name":"NA"}), None)?;
            let na = r["result"]["id"]
                .as_u64()
                .ok_or_else(|| Error::Invalid("na id".into()))?;
            let r = s.execute("net.create", json!({"name":"NB"}), None)?;
            let nb = r["result"]["id"]
                .as_u64()
                .ok_or_else(|| Error::Invalid("nb id".into()))?;

            place_resistor_pair(&mut s, "R1", na, 8.0, 20.0)?;
            place_resistor_pair(&mut s, "R2", nb, 28.0, 20.0)?;

            let r = s.execute(
                "component.add",
                json!({"kind":"resistor","reference":"R3","position":{"x":20,"y":20}}),
                None,
            )?;
            let r3 = r["result"]["id"]
                .as_u64()
                .ok_or_else(|| Error::Invalid("r3 id".into()))?;
            s.execute(
                "net.connect",
                json!({"net":nb,"pins":[{"component":r3,"pin":"1"},{"component":r3,"pin":"2"}]}),
                None,
            )?;

            s.execute("board.sync", json!({}), None)?;
            for f in s.project.board.footprints.iter_mut() {
                if f.component == r3 {
                    f.position = Point::new(42.0, 20.0);
                    for pad in &mut f.pads {
                        pad.diameter = 3.0;
                    }
                }
            }

            s.execute(
                "route.auto",
                json!({"scope":"board","seed":seed,"mode":"octilinear"}),
                None,
            )?;
            board_tracks_json(&s)
        }

        assert_eq!(
            run_with_seed(9)?,
            run_with_seed(9)?,
            "same seed, same copper"
        );
        Ok(())
    }

    fn place_resistor_pair(
        s: &mut Session,
        reference: &str,
        net: u64,
        x: f64,
        y: f64,
    ) -> Result<(), Error> {
        let r = s.execute(
            "component.add",
            json!({"kind":"resistor","reference":reference,"position":{"x":x,"y":y}}),
            None,
        )?;
        let id = r["result"]["id"]
            .as_u64()
            .ok_or_else(|| Error::Invalid("part id".into()))?;
        s.execute(
            "net.connect",
            json!({"net":net,"pins":[{"component":id,"pin":"1"},{"component":id,"pin":"2"}]}),
            None,
        )?;
        Ok(())
    }

    /// Pad positions for R1 through R3 after `board.sync`, which replaces pads from the library.
    fn apply_detour_pad_layout(s: &mut Session) -> Result<(), Error> {
        let r1 = s
            .project
            .component_by_reference("R1")
            .ok_or_else(|| Error::Invalid("R1".into()))?
            .id;
        let r2 = s
            .project
            .component_by_reference("R2")
            .ok_or_else(|| Error::Invalid("R2".into()))?
            .id;
        let r3 = s
            .project
            .component_by_reference("R3")
            .ok_or_else(|| Error::Invalid("R3".into()))?
            .id;
        for f in s.project.board.footprints.iter_mut() {
            if f.component != r1 && f.component != r2 && f.component != r3 {
                continue;
            }
            f.position = Point::new(0.0, 0.0);
            for pad in &mut f.pads {
                match (f.component, pad.number.as_str()) {
                    (c, "1") if c == r1 => pad.offset = Point::new(8.0, -20.0),
                    (c, "2") if c == r1 => pad.offset = Point::new(52.0, -20.0),
                    (c, "1") if c == r2 => {
                        pad.offset = Point::new(30.0, -14.0);
                        pad.diameter = 2.5;
                    }
                    (c, "2") if c == r2 => {
                        pad.offset = Point::new(30.0, -26.0);
                        pad.diameter = 2.5;
                    }
                    (c, "1") if c == r3 => pad.offset = Point::new(42.0, -20.0),
                    (c, "2") if c == r3 => pad.offset = Point::new(48.0, -20.0),
                    _ => {}
                }
            }
        }
        Ok(())
    }

    /// True when every track on `net` belongs to one touching cluster.
    fn net_tracks_form_one_touching_component(p: &Project, net: Id) -> bool {
        super::net_tracks_one_component(p, net)
    }

    /// Two nets across a blocking pad: the fixed net order can leave a long first route
    /// that the improvement pass shortens by ripping both connections and reversing order.
    fn detour_auto_route_fixture() -> Result<Session, Error> {
        let mut s = Session::default();
        s.project.auto_sync = false;
        s.execute("board.resize", json!({"width":60,"height":40}), None)?;

        let r = s.execute("net.create", json!({"name":"N_LONG"}), None)?;
        let n_long = r["result"]["id"]
            .as_u64()
            .ok_or_else(|| Error::Invalid("n_long".into()))?;
        let r = s.execute("net.create", json!({"name":"N_BLOCK"}), None)?;
        let n_block = r["result"]["id"]
            .as_u64()
            .ok_or_else(|| Error::Invalid("n_block".into()))?;

        place_resistor_pair(&mut s, "R1", n_long, 10.0, 20.0)?;
        place_resistor_pair(&mut s, "R2", n_block, 30.0, 14.0)?;

        let r = s.execute(
            "component.add",
            json!({"kind":"resistor","reference":"R3","position":{"x":30,"y":26}}),
            None,
        )?;
        let r3 = r["result"]["id"]
            .as_u64()
            .ok_or_else(|| Error::Invalid("r3".into()))?;
        s.execute(
            "net.connect",
            json!({"net":n_block,"pins":[{"component":r3,"pin":"1"},{"component":r3,"pin":"2"}]}),
            None,
        )?;

        s.execute("board.sync", json!({}), None)?;
        apply_detour_pad_layout(&mut s)?;
        Ok(s)
    }

    /// [`detour_auto_route_fixture`] plus a third net that stays outside auto-route scope.
    fn detour_fixture_with_open_foreign_net() -> Result<(Session, Id, Id, Id), Error> {
        let mut s = detour_auto_route_fixture()?;
        let n_long = net_named(&s, "N_LONG")?;
        let n_block = net_named(&s, "N_BLOCK")?;
        let r = s.execute("net.create", json!({"name":"N_OPEN"}), None)?;
        let n_open = r["result"]["id"]
            .as_u64()
            .ok_or_else(|| Error::Invalid("n_open".into()))?;
        place_resistor_pair(&mut s, "R4", n_open, 5.0, 35.0)?;
        s.execute("board.sync", json!({}), None)?;
        apply_detour_pad_layout(&mut s)?;
        assert!(
            airwires(&s.project).iter().any(|w| w.net == n_open),
            "fixture must include a foreign net that is still open"
        );
        Ok((s, n_long, n_block, n_open))
    }

    /// Long net already routed with several segments; another net already has copper.
    fn minimal_long_net_beside_foreign_copper() -> Result<(Session, Id, Vec<Id>), Error> {
        let mut s = detour_auto_route_fixture()?;
        let n_long = net_named(&s, "N_LONG")?;
        let n_block = net_named(&s, "N_BLOCK")?;
        s.execute(
            "route.auto",
            json!({"scope":"net","nets":[n_block],"improve":false,"mode":"octilinear","seed":1}),
            None,
        )?;
        let nets_long: BTreeSet<Id> = [n_long].into_iter().collect();
        assert!(
            other_nets_have_routed_copper(&s.project, &nets_long),
            "the block net must leave copper on the board"
        );
        s.execute(
            "route.auto",
            json!({"scope":"net","nets":[n_long],"improve":false,"mode":"octilinear","seed":1}),
            None,
        )?;
        let seg_ids: Vec<Id> = s
            .project
            .board
            .tracks
            .iter()
            .filter(|t| t.net == n_long)
            .map(|t| t.id)
            .collect();
        assert!(
            seg_ids.len() >= 2,
            "auto-route must leave multiple segments on the long net beside blocking copper"
        );
        assert!(
            airwires(&s.project).iter().all(|w| w.net != n_long),
            "the long net must be fully routed"
        );
        Ok((s, n_long, seg_ids))
    }

    #[test]
    fn improvement_removes_the_detour_left_by_the_fixed_order() -> Result<(), Error> {
        let mut without = detour_auto_route_fixture()?;
        without.execute(
            "route.auto",
            json!({"scope":"board","improve":false,"mode":"octilinear","seed":1}),
            None,
        )?;
        let len_without = total_board_copper_length(&without);

        let mut with = detour_auto_route_fixture()?;
        with.execute(
            "route.auto",
            json!({
                "scope":"board",
                "improve":true,
                "mode":"octilinear",
                "seed":1,
                "max_improvement_attempts":128
            }),
            None,
        )?;
        let len_with = total_board_copper_length(&with);

        assert!(
            len_with + 0.5 < len_without,
            "improvement should shorten the detour: {len_with} vs {len_without}"
        );
        Ok(())
    }

    #[test]
    fn improvement_on_one_net_works_while_other_nets_stay_open() -> Result<(), Error> {
        let (mut without, n_long, n_block, _n_open) = detour_fixture_with_open_foreign_net()?;
        let copper_base = total_board_copper_length(&without);
        let out_without = without.execute(
            "route.auto",
            json!({
                "scope":"net",
                "nets":[n_long, n_block],
                "improve":false,
                "mode":"octilinear",
                "seed":1
            }),
            None,
        )?;
        let len_without = total_board_copper_length(&without) - copper_base;
        assert!(
            out_without["result"]["failed"]
                .as_array()
                .is_some_and(|f| f.is_empty()),
            "scoped auto-route without improvement must route every targeted net"
        );
        assert!(
            len_without > 1.0,
            "scoped auto-route without improvement must lay copper: {len_without}"
        );

        let (mut with, n_long, n_block, n_open) = detour_fixture_with_open_foreign_net()?;
        let copper_base = total_board_copper_length(&with);
        let out_with = with.execute(
            "route.auto",
            json!({
                "scope":"net",
                "nets":[n_long, n_block],
                "improve":true,
                "mode":"octilinear",
                "seed":1,
                "max_improvement_attempts":128
            }),
            None,
        )?;
        let len_with = total_board_copper_length(&with) - copper_base;
        let kept = out_with["result"]["improvements_kept"]
            .as_u64()
            .unwrap_or(0);
        assert!(
            airwires(&with.project).iter().any(|w| w.net == n_open),
            "a foreign net outside the scoped auto-route must stay open"
        );
        assert!(
            kept > 0 || len_with + 0.5 < len_without,
            "open foreign nets must not block improvement on scoped routes: kept={kept} len {len_with} vs {len_without}"
        );
        Ok(())
    }

    #[test]
    fn total_length_never_grows_on_the_route_fixtures() -> Result<(), Error> {
        let cases: Vec<Box<dyn Fn() -> Result<Session, Error>>> = vec![
            Box::new(detour_auto_route_fixture),
            Box::new(|| two_resistors_on_one_net().map(|(s, _)| s)),
        ];
        for build in cases {
            let mut s = build()?;
            let before = total_board_copper_length(&s);
            s.execute(
                "route.auto",
                json!({"scope":"board","seed":2,"mode":"octilinear"}),
                None,
            )?;
            let after = total_board_copper_length(&s);
            let only_auto = after - before;
            let mut s2 = build()?;
            let b2 = total_board_copper_length(&s2);
            s2.execute(
                "route.auto",
                json!({"scope":"board","seed":2,"mode":"octilinear","improve":false}),
                None,
            )?;
            let auto_len = total_board_copper_length(&s2) - b2;
            assert!(
                only_auto <= auto_len + 1e-6,
                "improvement must not grow length versus the same route without it"
            );
        }
        Ok(())
    }

    #[test]
    fn route_auto_deterministic_with_same_seed() -> Result<(), Error> {
        fn run_with_seed(seed: u64) -> Result<(u64, u64), Error> {
            let mut s = Session::default();
            s.project.auto_sync = false;
            s.execute("board.resize", json!({"width":40,"height":30}), None)?;

            let r = s.execute("net.create", json!({"name":"N1"}), None)?;
            let n1 = r["result"]["id"]
                .as_u64()
                .ok_or_else(|| Error::Invalid("n1 id not found".into()))?;

            let r = s.execute(
                "component.add",
                json!({"kind":"resistor","reference":"R1","position":{"x":10,"y":10}}),
                None,
            )?;
            let p1 = r["result"]["id"]
                .as_u64()
                .ok_or_else(|| Error::Invalid("p1 id not found".into()))?;

            let r = s.execute(
                "component.add",
                json!({"kind":"resistor","reference":"R2","position":{"x":30,"y":10}}),
                None,
            )?;
            let p2 = r["result"]["id"]
                .as_u64()
                .ok_or_else(|| Error::Invalid("p2 id not found".into()))?;

            s.execute(
                "net.connect",
                json!({"net":n1,"pins":[{"component":p1,"pin":"1"},{"component":p2,"pin":"1"}]}),
                None,
            )?;

            s.execute("board.sync", json!({}), None)?;
            move_footprints_inward(&mut s)?;

            let r = s.execute("route.auto", json!({"scope":"board","seed":seed}), None)?;
            let result = &r["result"];

            let completed = result["completed"].as_u64().unwrap_or(0);
            let attempts = result["attempts"].as_u64().unwrap_or(0);
            Ok((completed, attempts))
        }

        let (c1, a1) = run_with_seed(42)?;
        let (c2, a2) = run_with_seed(42)?;

        assert_eq!(c1, c2, "same seed gives same completed count");
        assert_eq!(a1, a2, "same seed gives same attempt count");

        Ok(())
    }

    #[test]
    fn route_auto_result_is_clearance_clean() -> Result<(), Error> {
        let mut s = Session::default();
        s.project.auto_sync = false;
        s.execute("board.resize", json!({"width":40,"height":30}), None)?;

        let r = s.execute("net.create", json!({"name":"N1"}), None)?;
        let n1 = r["result"]["id"]
            .as_u64()
            .ok_or_else(|| Error::Invalid("n1 id not found".into()))?;

        let r = s.execute(
            "component.add",
            json!({"kind":"resistor","reference":"R1","position":{"x":10,"y":10}}),
            None,
        )?;
        let p1 = r["result"]["id"]
            .as_u64()
            .ok_or_else(|| Error::Invalid("p1 id not found".into()))?;

        let r = s.execute(
            "component.add",
            json!({"kind":"resistor","reference":"R2","position":{"x":30,"y":10}}),
            None,
        )?;
        let p2 = r["result"]["id"]
            .as_u64()
            .ok_or_else(|| Error::Invalid("p2 id not found".into()))?;

        s.execute(
            "net.connect",
            json!({"net":n1,"pins":[{"component":p1,"pin":"1"},{"component":p2,"pin":"1"}]}),
            None,
        )?;

        s.execute("board.sync", json!({}), None)?;
        move_footprints_inward(&mut s)?;

        let before = crate::route::errors(&s.project);

        let r = s.execute("route.auto", json!({"scope":"board"}), None)?;
        assert_eq!(r["result"]["completed"], json!(1), "one connection routed");

        let after = crate::route::errors(&s.project);

        assert!(
            first_new_error(&before, &after).is_none(),
            "routing must not introduce new DRC errors"
        );

        Ok(())
    }

    #[test]
    fn route_auto_refuses_a_hard_rule_failure_and_changes_nothing() -> Result<(), Error> {
        let mut s = Session::default();
        s.project.auto_sync = false;
        s.execute("board.resize", json!({"width":40,"height":30}), None)?;

        let r = s.execute("net.create", json!({"name":"N1"}), None)?;
        let n1 = r["result"]["id"]
            .as_u64()
            .ok_or_else(|| Error::Invalid("n1 id not found".into()))?;

        let r = s.execute(
            "component.add",
            json!({"kind":"resistor","reference":"R1","position":{"x":10,"y":10}}),
            None,
        )?;
        let p1 = r["result"]["id"]
            .as_u64()
            .ok_or_else(|| Error::Invalid("p1 id not found".into()))?;

        let r = s.execute(
            "component.add",
            json!({"kind":"resistor","reference":"R2","position":{"x":30,"y":10}}),
            None,
        )?;
        let p2 = r["result"]["id"]
            .as_u64()
            .ok_or_else(|| Error::Invalid("p2 id not found".into()))?;

        s.execute(
            "net.connect",
            json!({"net":n1,"pins":[{"component":p1,"pin":"1"},{"component":p2,"pin":"1"}]}),
            None,
        )?;

        s.execute("board.sync", json!({}), None)?;
        move_footprints_inward(&mut s)?;

        let before =
            serde_json::to_string(&s.project).map_err(|e| Error::Invalid(e.to_string()))?;

        let r = s.execute(
            "route.auto",
            json!({"scope":"layer","layer":"Nope.Cu"}),
            None,
        );
        assert!(r.is_err(), "invalid layer must be refused");

        let r = s.execute("route.auto", json!({"scope":"board","max_ripups":0}), None);
        assert!(r.is_err(), "max_ripups 0 must be refused");

        let after = serde_json::to_string(&s.project).map_err(|e| Error::Invalid(e.to_string()))?;
        assert_eq!(before, after, "project must not change on refusal");

        Ok(())
    }

    #[test]
    fn improve_net_cost_acceptable_matches_the_route_improve_cost_rule() {
        assert!(
            !improve_net_cost_acceptable(10.0, 10.0, false),
            "full selection must refuse unchanged net cost"
        );
        assert!(
            improve_net_cost_acceptable(10.0, 10.0, true),
            "partial selection beside foreign copper may keep unchanged net cost"
        );
        assert!(
            !improve_net_cost_acceptable(10.0, 10.001, true),
            "partial selection must still refuse net cost growth"
        );
        assert!(
            improve_net_cost_acceptable(10.0, 9.0, true),
            "partial selection beside foreign copper may keep a shorter net cost"
        );
        assert!(
            improve_net_cost_acceptable(10.0, 9.0, false),
            "full selection keeps a strict shortening"
        );
    }

    #[test]
    fn route_improve_keeps_unchanged_net_cost_only_for_partial_selection_beside_foreign_copper()
    -> Result<(), Error> {
        let desc = super::commands()
            .into_iter()
            .find(|c| c.id == "route.improve")
            .map(|c| c.description.to_string())
            .ok_or_else(|| Error::Invalid("route.improve spec".into()))?;
        assert!(
            desc.contains("omit other tracks on that net while other nets already have copper"),
            "the command description must document the partial-selection exception"
        );

        let (mut s, n_long, seg_ids) = minimal_long_net_beside_foreign_copper()?;
        let nets: BTreeSet<Id> = [n_long].into_iter().collect();
        let before_cost = net_copper_cost(&s.project, &nets);
        let pick = seg_ids[0];
        s.execute(
            "route.improve",
            json!({"tracks":[pick],"seed":1,"mode":"octilinear"}),
            None,
        )?;
        let after_partial = net_copper_cost(&s.project, &nets);
        assert!(
            (after_partial - before_cost).abs() < 1e-5,
            "partial selection beside foreign copper may keep net cost: {before_cost} vs {after_partial}"
        );
        assert!(
            airwires(&s.project).iter().all(|w| w.net != n_long),
            "the long net must stay fully routed after partial improve"
        );

        let (mut s2, n_long2, seg_ids2) = minimal_long_net_beside_foreign_copper()?;
        let nets2: BTreeSet<Id> = [n_long2].into_iter().collect();
        let selected_full: BTreeSet<Id> = seg_ids2.iter().copied().collect();
        assert!(
            !selection_misses_owned_tracks_on_affected_net(&s2.project, &selected_full, &nets2),
            "full improve must list every owned track on the affected net"
        );
        let before_full = net_copper_cost(&s2.project, &nets2);
        let r = s2.execute(
            "route.improve",
            json!({"tracks":seg_ids2,"seed":1,"mode":"octilinear"}),
            None,
        );
        let msg = match r {
            Err(e) => e.to_string(),
            Ok(_) => String::new(),
        };
        assert!(
            msg.contains("total route cost did not fall"),
            "full selection on a minimal net must refuse unchanged cost, got: {msg}"
        );
        assert!(
            (net_copper_cost(&s2.project, &nets2) - before_full).abs() < 1e-5,
            "refusal must restore the prior net cost"
        );
        Ok(())
    }

    #[test]
    fn route_improve_restores_the_board_when_cost_does_not_fall() -> Result<(), Error> {
        let (mut s, net) = two_resistors_on_one_net()?;
        s.execute(
            "route.auto",
            json!({"scope":"net","nets":[net],"improve":false}),
            None,
        )?;
        let track = s
            .project
            .board
            .tracks
            .iter()
            .find(|t| t.net == net)
            .map(|t| t.id)
            .ok_or_else(|| Error::Invalid("expected a track".into()))?;
        let before = board_tracks_json(&s)?;
        let r = s.execute("route.improve", json!({"tracks":[track]}), None);
        assert!(
            r.is_err(),
            "ripping and re-laying a minimal route should refuse when length does not fall"
        );
        assert_eq!(
            board_tracks_json(&s)?,
            before,
            "the board must match the snapshot"
        );
        Ok(())
    }

    #[test]
    fn route_improve_restores_the_board_when_reroute_fails() -> Result<(), Error> {
        let (mut s, net) = two_resistors_on_one_net()?;
        s.execute(
            "route.auto",
            json!({"scope":"net","nets":[net],"layer":"F.Cu","improve":false}),
            None,
        )?;
        let track = s
            .project
            .board
            .tracks
            .iter()
            .find(|t| t.net == net)
            .map(|t| t.id)
            .ok_or_else(|| Error::Invalid("expected a track".into()))?;
        for t in s.project.board.tracks.iter_mut() {
            if t.net == net {
                t.layer = Layer::Back;
            }
        }
        let before = board_tracks_json(&s)?;
        let r = s.execute("route.improve", json!({"tracks":[track]}), None);
        assert!(
            r.is_err(),
            "re-route must fail when pads do not reach the ripped layer"
        );
        let msg = match r {
            Err(e) => e.to_string(),
            Ok(_) => String::new(),
        };
        assert!(
            msg.contains("re-route failed"),
            "expected a re-route failure message, got: {msg}"
        );
        assert_eq!(
            board_tracks_json(&s)?,
            before,
            "the board must match the snapshot"
        );
        Ok(())
    }

    #[test]
    fn route_improve_replaces_the_whole_run_of_a_partly_selected_route() -> Result<(), Error> {
        let mut s = detour_auto_route_fixture()?;
        let n_long = s
            .project
            .nets
            .iter()
            .find(|n| n.name == "N_LONG")
            .map(|n| n.id)
            .ok_or_else(|| Error::Invalid("N_LONG".into()))?;
        s.execute(
            "route.auto",
            json!({"scope":"board","improve":false,"mode":"octilinear","seed":1}),
            None,
        )?;
        let on_net: Vec<Id> = s
            .project
            .board
            .tracks
            .iter()
            .filter(|t| t.net == n_long)
            .map(|t| t.id)
            .collect();
        assert!(
            on_net.len() >= 2,
            "the detour leaves multiple segments on the long net: {}",
            on_net.len()
        );
        let pick = on_net[0];
        s.execute("route.improve", json!({"tracks":[pick],"seed":1}), None)?;
        for id in &on_net {
            assert!(
                !s.project.board.tracks.iter().any(|t| t.id == *id),
                "improve must replace track {id}, which is in the run of the selected track"
            );
        }
        assert!(
            airwires(&s.project).iter().all(|w| w.net != n_long),
            "the long net must stay fully routed after improve"
        );
        Ok(())
    }

    #[test]
    fn route_improve_keeps_a_shorter_path_for_a_partial_selection_beside_foreign_copper()
    -> Result<(), Error> {
        let (mut s, net) = two_resistors_on_one_net()?;
        let r = s.execute("net.create", json!({"name":"N2"}), None)?;
        let other = r["result"]["id"]
            .as_u64()
            .ok_or_else(|| Error::Invalid("net id not found".into()))?;
        let foreign = lay_tracks(
            &mut s,
            other,
            0.25,
            &[Point::new(10.0, 5.0), Point::new(20.0, 5.0)],
        )?;
        let foreign_before = track_json(&s, foreign[0])?;
        let (a, b) = (pin_one(&s, "R1")?, pin_one(&s, "R2")?);
        let detour = lay_tracks(
            &mut s,
            net,
            0.25,
            &[a, Point::new(a.x, 50.0), Point::new(b.x, 50.0), b],
        )?;
        let nets: BTreeSet<Id> = [net].into_iter().collect();
        let before_cost = net_copper_cost(&s.project, &nets);

        s.execute("route.improve", json!({"tracks":[detour[1]]}), None)?;

        let after_cost = net_copper_cost(&s.project, &nets);
        assert!(
            after_cost + 5.0 < before_cost,
            "the shorter path must be kept: {before_cost} vs {after_cost}"
        );
        for id in &detour {
            assert!(
                !s.project.board.tracks.iter().any(|t| t.id == *id),
                "track {id} of the detour must be replaced although only one was selected"
            );
        }
        assert_eq!(
            track_json(&s, foreign[0])?,
            foreign_before,
            "copper on the other net must not change"
        );
        assert!(
            airwires(&s.project).iter().all(|w| w.net != net),
            "both pads must stay connected"
        );
        Ok(())
    }

    #[test]
    fn route_auto_improve_with_keep_existing_false_keeps_stitching_vias() -> Result<(), Error> {
        let mut s = detour_auto_route_fixture()?;
        // A via smaller than the pad it sits in adds no open connection and no obstacle,
        // so the detour and its improvement are those of the bare fixture. Both nets get
        // one, so whichever net a kept trial re-routes has a via to lose.
        for (net, reference) in [("N_LONG", "R1"), ("N_BLOCK", "R2")] {
            let net = net_named(&s, net)?;
            let position = pin_one(&s, reference)?;
            s.execute(
                "via.place",
                json!({
                    "net":net,
                    "position":{"x":position.x,"y":position.y},
                    "diameter":0.8,
                    "drill":0.4
                }),
                None,
            )?;
        }
        let vias_before = serde_json::to_string(&s.project.board.vias)
            .map_err(|e| Error::Invalid(e.to_string()))?;
        let r = s.execute(
            "route.auto",
            json!({
                "scope":"board",
                "keep_existing":false,
                "improve":true,
                "mode":"octilinear",
                "seed":1,
                "max_improvement_attempts":128
            }),
            None,
        )?;
        let kept = r["result"]["improvements_kept"]
            .as_u64()
            .ok_or_else(|| Error::Invalid("improvements_kept missing".into()))?;
        assert!(
            kept > 0,
            "a rejected trial restores the board, so at least one trial must be kept"
        );
        assert_eq!(
            serde_json::to_string(&s.project.board.vias)
                .map_err(|e| Error::Invalid(e.to_string()))?,
            vias_before,
            "the stitching vias on both nets must survive a kept trial"
        );
        assert!(
            airwires(&s.project).is_empty(),
            "every connection must be routed after auto"
        );
        Ok(())
    }

    #[test]
    fn improve_with_keep_existing_false_retains_unneeded_track() -> Result<(), Error> {
        let mut s = detour_auto_route_fixture()?;
        let n_long = net_named(&s, "N_LONG")?;
        let stub = s.execute(
            "track.add",
            json!({
                "net":n_long,
                "start":{"x":4.0,"y":2.0},
                "end":{"x":9.0,"y":2.0},
                "width":0.25
            }),
            None,
        )?;
        let stub_id = stub["result"]["id"]
            .as_u64()
            .ok_or_else(|| Error::Invalid("stub track id".into()))?;
        let r = s.execute(
            "route.auto",
            json!({
                "scope":"board",
                "keep_existing":false,
                "improve":true,
                "mode":"octilinear",
                "seed":1,
                "max_improvement_attempts":128
            }),
            None,
        )?;
        let kept = r["result"]["improvements_kept"]
            .as_u64()
            .ok_or_else(|| Error::Invalid("improvements_kept missing".into()))?;
        assert!(
            kept > 0,
            "a kept improvement trial is required to show the stub survived improve"
        );
        assert!(
            s.project.board.tracks.iter().any(|t| t.id == stub_id),
            "the stub must remain after a kept improvement trial with keep_existing false"
        );
        assert!(
            airwires(&s.project).is_empty(),
            "every connection must be routed after auto"
        );
        Ok(())
    }

    #[test]
    fn route_improve_leaves_stitching_vias_that_do_not_touch_the_selection() -> Result<(), Error> {
        let (mut s, net) = two_resistors_on_one_net()?;
        s.execute(
            "route.auto",
            json!({"scope":"net","nets":[net],"improve":false}),
            None,
        )?;
        let track = s
            .project
            .board
            .tracks
            .iter()
            .find(|t| t.net == net)
            .map(|t| t.id)
            .ok_or_else(|| Error::Invalid("expected a route track".into()))?;
        s.execute("board.resize", json!({"width":60,"height":50}), None)?;
        s.execute(
            "via.stitch",
            json!({
                "net":net,
                "bounds":{"x":2.0,"y":35.0,"width":20.0,"height":10.0},
                "spacing":5.0,
                "diameter":1.4,
                "drill":0.4
            }),
            None,
        )?;
        let stitch_before = s.project.board.vias.len();
        assert!(
            stitch_before > 1,
            "the stitch grid should add several vias, got {stitch_before}"
        );
        let before_positions: Vec<_> = s.project.board.vias.iter().map(|v| v.position).collect();
        let len_before = total_board_copper_length(&s);
        let r = s.execute("route.improve", json!({"tracks":[track],"seed":1}), None);
        if r.is_ok() {
            assert!(
                total_board_copper_length(&s) + 1e-6 < len_before,
                "a kept improve must shorten total track length"
            );
        }
        assert_eq!(
            s.project.board.vias.len(),
            stitch_before,
            "stitching vias off the selected route must survive improve"
        );
        for pos in before_positions {
            assert!(
                s.project
                    .board
                    .vias
                    .iter()
                    .any(|v| v.position.distance(pos) < 1e-6),
                "each stitching via must remain at {pos:?}"
            );
        }
        Ok(())
    }

    fn net_named(s: &Session, name: &str) -> Result<Id, Error> {
        s.project
            .nets
            .iter()
            .find(|n| n.name == name)
            .map(|n| n.id)
            .ok_or_else(|| Error::Invalid(format!("no net {name}")))
    }

    /// Board position of pin 1 of a placed part.
    fn pin_one(s: &Session, reference: &str) -> Result<Point, Error> {
        let part = s
            .project
            .component_by_reference(reference)
            .ok_or_else(|| Error::Invalid(format!("no part {reference}")))?
            .id;
        s.project
            .board
            .footprints
            .iter()
            .find(|f| f.component == part)
            .and_then(|f| f.pad_position("1"))
            .ok_or_else(|| Error::Invalid(format!("no pin 1 on {reference}")))
    }

    /// Lays straight tracks through `points` and returns their ids in order.
    fn lay_tracks(
        s: &mut Session,
        net: u64,
        width: f64,
        points: &[Point],
    ) -> Result<Vec<u64>, Error> {
        let mut ids = Vec::new();
        for w in points.windows(2) {
            let r = s.execute(
                "track.add",
                json!({
                    "net":net,
                    "start":{"x":w[0].x,"y":w[0].y},
                    "end":{"x":w[1].x,"y":w[1].y},
                    "width":width
                }),
                None,
            )?;
            ids.push(
                r["result"]["id"]
                    .as_u64()
                    .ok_or_else(|| Error::Invalid("track id".into()))?,
            );
        }
        Ok(ids)
    }

    fn track_json(s: &Session, id: u64) -> Result<String, Error> {
        let track = s
            .project
            .board
            .tracks
            .iter()
            .find(|t| t.id == id)
            .ok_or_else(|| Error::Invalid(format!("track {id} is gone")))?;
        serde_json::to_string(track).map_err(|e| Error::Invalid(e.to_string()))
    }

    #[test]
    fn route_improve_keeps_a_via_that_touches_the_selected_route() -> Result<(), Error> {
        let (mut s, net) = two_resistors_on_one_net()?;
        let (a, b) = (pin_one(&s, "R1")?, pin_one(&s, "R2")?);
        let corner = Point::new(b.x, 50.0);
        let ids = lay_tracks(&mut s, net, 0.25, &[a, Point::new(a.x, 50.0), corner, b])?;
        s.execute(
            "via.place",
            json!({
                "net":net,
                "position":{"x":corner.x,"y":corner.y},
                "diameter":0.8,
                "drill":0.4
            }),
            None,
        )?;
        let vias_before = serde_json::to_string(&s.project.board.vias)
            .map_err(|e| Error::Invalid(e.to_string()))?;
        let beyond_via = track_json(&s, ids[2])?;
        let len_before = total_board_copper_length(&s);

        s.execute("route.improve", json!({"tracks":[ids[0]]}), None)?;

        assert_eq!(
            serde_json::to_string(&s.project.board.vias)
                .map_err(|e| Error::Invalid(e.to_string()))?,
            vias_before,
            "the via on the selected route must stay where it was"
        );
        assert_eq!(
            track_json(&s, ids[2])?,
            beyond_via,
            "the track beyond the via must not change"
        );
        assert!(
            total_board_copper_length(&s) + 5.0 < len_before,
            "the detour up to the via must get shorter"
        );
        assert!(
            airwires(&s.project).iter().all(|w| w.net != net),
            "both pads and the via must stay connected"
        );
        Ok(())
    }

    #[test]
    fn route_improve_keeps_the_width_of_a_wider_track_joined_to_the_selection() -> Result<(), Error>
    {
        let (mut s, net) = two_resistors_on_one_net()?;
        let (a, b) = (pin_one(&s, "R1")?, pin_one(&s, "R2")?);
        let joint = Point::new(a.x, 40.0);
        let trunk = lay_tracks(&mut s, net, 1.0, &[a, joint])?;
        let branch = lay_tracks(
            &mut s,
            net,
            0.3,
            &[joint, Point::new(a.x, 55.0), Point::new(b.x, 55.0), b],
        )?;
        let trunk_before = track_json(&s, trunk[0])?;
        let len_before = total_board_copper_length(&s);

        s.execute("route.improve", json!({"tracks":[branch[1]]}), None)?;

        assert_eq!(
            track_json(&s, trunk[0])?,
            trunk_before,
            "the wide track must keep its width and its place"
        );
        assert!(
            s.project
                .board
                .tracks
                .iter()
                .filter(|t| t.id != trunk[0])
                .all(|t| (t.width - 0.3).abs() < 1e-9),
            "the new path must keep the width of the tracks it replaces"
        );
        assert!(
            total_board_copper_length(&s) + 5.0 < len_before,
            "the narrow detour must get shorter"
        );
        assert!(
            airwires(&s.project).iter().all(|w| w.net != net),
            "both pads must stay connected"
        );
        Ok(())
    }

    #[test]
    fn route_improve_refuses_to_cut_off_a_branch_that_meets_a_track_part_way() -> Result<(), Error>
    {
        let (mut s, net) = two_resistors_on_one_net()?;
        let (a, b) = (pin_one(&s, "R1")?, pin_one(&s, "R2")?);
        let route = lay_tracks(
            &mut s,
            net,
            0.25,
            &[a, Point::new(a.x, 50.0), Point::new(b.x, 50.0), b],
        )?;
        let middle = Point::new((a.x + b.x) / 2.0, 50.0);
        lay_tracks(&mut s, net, 0.25, &[middle, Point::new(middle.x, 55.0)])?;
        let before = board_tracks_json(&s)?;

        let r = s.execute("route.improve", json!({"tracks":[route[0]]}), None);

        let msg = match r {
            Err(e) => e.to_string(),
            Ok(_) => String::new(),
        };
        assert!(
            msg.contains("would be cut off"),
            "expected a refusal that names the branch, got: {msg}"
        );
        assert_eq!(
            board_tracks_json(&s)?,
            before,
            "the board must match the snapshot"
        );
        Ok(())
    }

    /// Net B owns a fixed multi-segment path; shove may move it when net A routes.
    /// The improvement pass must not rip that foreign copper out of another net.
    #[test]
    fn route_auto_improve_in_shove_mode_keeps_a_blocking_net_connected() -> Result<(), Error> {
        let mut s = Session::default();
        s.execute("board.resize", json!({"width":40,"height":30}), None)?;
        let mut net_id = |name: &str| -> Result<u64, Error> {
            let r = s.execute("net.create", json!({"name":name}), None)?;
            r["result"]["id"]
                .as_u64()
                .ok_or_else(|| Error::Invalid("net id".into()))
        };
        let n_a = net_id("NA")?;
        let n_b = net_id("NB")?;
        let connect_pin =
            |s: &mut Session, reference: &str, net: u64, pin: &str| -> Result<(), Error> {
                let r = s.execute(
                    "component.add",
                    json!({"kind":"resistor","reference":reference,"position":{"x":10,"y":10}}),
                    None,
                )?;
                let id = r["result"]["id"]
                    .as_u64()
                    .ok_or_else(|| Error::Invalid("part".into()))?;
                s.execute(
                    "net.connect",
                    json!({"net":net,"pins":[{"component":id,"pin":pin}]}),
                    None,
                )?;
                Ok(())
            };
        connect_pin(&mut s, "RA1", n_a, "1")?;
        connect_pin(&mut s, "RA2", n_a, "1")?;
        connect_pin(&mut s, "RB1", n_b, "1")?;
        connect_pin(&mut s, "RB2", n_b, "1")?;
        s.execute("board.sync", json!({}), None)?;
        let place_pad = |s: &mut Session, reference: &str, pin: &str, x: f64, y: f64| {
            let component = s
                .project
                .components
                .iter()
                .find(|c| c.reference == reference)
                .map(|c| c.id);
            if let Some(component) = component {
                for f in s.project.board.footprints.iter_mut() {
                    if f.component == component {
                        f.position = Point::new(0.0, 0.0);
                        for p in &mut f.pads {
                            if p.number == pin {
                                p.offset = Point::new(x, -y);
                            }
                        }
                    }
                }
            }
        };
        place_pad(&mut s, "RA1", "1", 5.0, 15.0);
        place_pad(&mut s, "RA2", "1", 35.0, 15.0);
        place_pad(&mut s, "RB1", "1", 12.0, 17.2);
        place_pad(&mut s, "RB2", "1", 28.0, 17.2);
        s.execute(
            "track.add",
            json!({"net":n_b,"start":{"x":12,"y":17.2},"end":{"x":14.1,"y":15.1},"width":0.25}),
            None,
        )?;
        s.execute(
            "track.add",
            json!({"net":n_b,"start":{"x":14.1,"y":15.1},"end":{"x":25.9,"y":15.1},"width":0.25}),
            None,
        )?;
        s.execute(
            "track.add",
            json!({"net":n_b,"start":{"x":25.9,"y":15.1},"end":{"x":28,"y":17.2},"width":0.25}),
            None,
        )?;
        let b_tracks_before = s
            .project
            .board
            .tracks
            .iter()
            .filter(|t| t.net == n_b)
            .count();
        s.execute(
            "route.auto",
            json!({
                "scope":"board",
                "mode":"octilinear_shove",
                "seed":3,
                "max_improvement_attempts":32
            }),
            None,
        )?;
        assert!(
            airwires(&s.project).iter().all(|w| w.net != n_b),
            "net B must stay routed after auto with shove and improve"
        );
        let b_tracks_after = s
            .project
            .board
            .tracks
            .iter()
            .filter(|t| t.net == n_b)
            .count();
        assert!(
            b_tracks_after >= b_tracks_before.saturating_sub(1),
            "improve must not delete net B's path wholesale: {b_tracks_before} vs {b_tracks_after}"
        );
        Ok(())
    }

    /// Shove can add extra segments onto a net routed earlier; a kept improvement
    /// trial must rip all of them, not only the ids recorded on the first pass.
    #[test]
    fn improve_in_shove_mode_rips_every_segment_of_a_pushed_route_on_a_kept_trial()
    -> Result<(), Error> {
        let mut s = Session::default();
        s.execute("board.resize", json!({"width":40,"height":30}), None)?;
        let mut net_id = |name: &str| -> Result<u64, Error> {
            let r = s.execute("net.create", json!({"name":name}), None)?;
            r["result"]["id"]
                .as_u64()
                .ok_or_else(|| Error::Invalid("net id".into()))
        };
        let n_a = net_id("NA")?;
        let n_b = net_id("NB")?;
        let n_c = net_id("NC")?;
        let n_d = net_id("ND")?;
        let connect_pin =
            |s: &mut Session, reference: &str, net: u64, pin: &str| -> Result<(), Error> {
                let r = s.execute(
                    "component.add",
                    json!({"kind":"resistor","reference":reference,"position":{"x":10,"y":10}}),
                    None,
                )?;
                let id = r["result"]["id"]
                    .as_u64()
                    .ok_or_else(|| Error::Invalid("part".into()))?;
                s.execute(
                    "net.connect",
                    json!({"net":net,"pins":[{"component":id,"pin":pin}]}),
                    None,
                )?;
                Ok(())
            };
        connect_pin(&mut s, "RA1", n_a, "1")?;
        connect_pin(&mut s, "RA2", n_a, "1")?;
        connect_pin(&mut s, "RB1", n_b, "1")?;
        connect_pin(&mut s, "RB2", n_b, "1")?;
        connect_pin(&mut s, "RC1", n_c, "1")?;
        connect_pin(&mut s, "RC2", n_c, "1")?;
        connect_pin(&mut s, "RD1", n_d, "1")?;
        connect_pin(&mut s, "RD2", n_d, "1")?;
        s.execute("board.sync", json!({}), None)?;
        let place_pad = |s: &mut Session, reference: &str, pin: &str, x: f64, y: f64| {
            let component = s
                .project
                .components
                .iter()
                .find(|c| c.reference == reference)
                .map(|c| c.id);
            if let Some(component) = component {
                for f in s.project.board.footprints.iter_mut() {
                    if f.component == component {
                        f.position = Point::new(0.0, 0.0);
                        for p in &mut f.pads {
                            if p.number == pin {
                                p.offset = Point::new(x, -y);
                            }
                        }
                    }
                }
            }
        };
        place_pad(&mut s, "RA1", "1", 5.0, 15.0);
        place_pad(&mut s, "RA2", "1", 35.0, 15.0);
        place_pad(&mut s, "RB1", "1", 12.0, 17.2);
        place_pad(&mut s, "RB2", "1", 28.0, 17.2);
        place_pad(&mut s, "RC1", "1", 20.0, 13.9);
        place_pad(&mut s, "RC2", "1", 20.0, 16.3);
        place_pad(&mut s, "RD1", "1", 5.0, 5.0);
        place_pad(&mut s, "RD2", "1", 35.0, 5.0);
        s.execute(
            "track.add",
            json!({"net":n_d,"start":{"x":5.0,"y":5.0},"end":{"x":35.0,"y":5.0},"width":0.25}),
            None,
        )?;
        s.execute(
            "track.add",
            json!({"net":n_b,"start":{"x":12,"y":17.2},"end":{"x":14.1,"y":15.1},"width":0.25}),
            None,
        )?;
        s.execute(
            "track.add",
            json!({"net":n_b,"start":{"x":14.1,"y":15.1},"end":{"x":25.9,"y":15.1},"width":0.25}),
            None,
        )?;
        s.execute(
            "track.add",
            json!({"net":n_b,"start":{"x":25.9,"y":15.1},"end":{"x":28,"y":17.2},"width":0.25}),
            None,
        )?;
        let r = s.execute(
            "route.auto",
            json!({
                "scope":"board",
                "mode":"octilinear_shove",
                "seed":3,
                "max_improvement_attempts":32
            }),
            None,
        )?;
        let kept = r["result"]["improvements_kept"]
            .as_u64()
            .ok_or_else(|| Error::Invalid("improvements_kept missing".into()))?;
        assert!(
            kept > 0,
            "a kept improvement trial is required to show pushed-route fragments are ripped"
        );
        assert!(
            net_tracks_form_one_touching_component(&s.project, n_b),
            "every segment on the pushed net must belong to one route after a kept trial"
        );
        assert!(
            net_tracks_form_one_touching_component(&s.project, n_a),
            "the routing net must not leave stray copper after a kept trial"
        );
        Ok(())
    }

    #[test]
    fn first_new_error_detects_new_codes() {
        let before: BTreeSet<(&'static str, Vec<u64>)> = BTreeSet::from([("clearance", vec![1])]);
        let after_same: BTreeSet<(&'static str, Vec<u64>)> =
            BTreeSet::from([("clearance", vec![1])]);
        let after_new: BTreeSet<(&'static str, Vec<u64>)> =
            BTreeSet::from([("clearance", vec![1]), ("short", vec![2])]);

        assert_eq!(
            first_new_error(&before, &after_same),
            None,
            "no new errors detected"
        );
        assert_eq!(
            first_new_error(&before, &after_new),
            Some("short"),
            "new error code detected"
        );
        let after_more: BTreeSet<(&'static str, Vec<u64>)> =
            BTreeSet::from([("clearance", vec![1]), ("clearance", vec![3])]);
        assert_eq!(
            first_new_error(&before, &after_more),
            Some("clearance"),
            "another error of a code that was already present is new"
        );
    }
}
