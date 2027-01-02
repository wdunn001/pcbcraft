//! `missing_decoupling`: IC power pins need a close capacitor. `erc` once; path checks from `drc`.
//!
//! # Rules
//! - Power pin: `power_in` on IC kind or `U` reference. Skip no-connect and ground-named nets.
//! - Capacitor: kind `capacitor` or `C` reference with a digit.
//! - No capacitor on the net yields `missing_decoupling`.
//! - Path cost: track length, board thickness per via, zero for pads and pours.
//! - One finding per pin per code, component then pin order.
//! - `decoupling_distance` when path exceeds limit.
//! - `decoupling_ground_via` without via or ground pour within `GROUND_RETURN_MM` of cap ground pad.
//! - Limit via `DecouplingRule::limit_for`: net class, non-2.0 mm project limit, else value tier.
//!
//! # Dependencies
//! - crates/doc/src/lib.rs (`DecouplingRule`, `Footprint`, `Project`)
//! - crates/rules/src/lib.rs (`copper`, `touching`, `Grid`, `gap`, `inside`)
use super::{Copper, Finding, FindingMarkers};
use pcbcraft_doc::{Component, Id, Pin, Project};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

/// One row of the decoupling table: an IC power pin and one bypass capacitor on its net.
///
/// # Rules
/// - `distance_mm` is the copper path from the pin pad to the capacitor supply pad.
/// - `ground_return_mm` is absent when the return check does not apply to the ground pad,
///   and `DECOUPLING_TABLE_NO_RETURN_MM` when no via or pour lies within `GROUND_RETURN_MM`.
/// - `loop_mm` is supply distance plus ground return gap when both are known.
/// - `unrouted` is true when no copper connects the pin to the capacitor.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DecouplingTableRow {
    /// Id of the integrated circuit.
    pub part_id: Id,
    /// Reference designator of the integrated circuit.
    pub part_reference: String,
    /// Pin number on the integrated circuit.
    pub pin_number: String,
    /// Pin name on the integrated circuit.
    pub pin_name: String,
    /// Net name on the power pin.
    pub net_name: String,
    /// Id of the bypass capacitor on that net.
    pub capacitor_id: Id,
    /// Reference designator of the capacitor.
    pub capacitor_reference: String,
    /// Copper path from the power pad to the capacitor supply pad, in millimetres.
    pub distance_mm: Option<f64>,
    /// Maximum allowed distance for this pin from project decoupling rules.
    pub limit_mm: f64,
    /// Gap from the capacitor ground pad to return copper, in millimetres.
    pub ground_return_mm: Option<f64>,
    /// Supply distance plus ground return gap when both are known.
    pub loop_mm: Option<f64>,
    /// True when no copper connects the pin to the capacitor.
    pub unrouted: bool,
}

/// True for a net name that is a return path rather than a supply.
pub fn is_ground_name(name: &str) -> bool {
    let n = name.to_ascii_uppercase();
    ["GND", "VSS", "GROUND", "EARTH"]
        .iter()
        .any(|g| n.contains(g))
}

/// True when the part is a capacitor by kind or by reference.
fn is_capacitor(c: &Component) -> bool {
    if c.kind == "capacitor" {
        return true;
    }
    let mut chars = c.reference.chars();
    chars.next() == Some('C') && chars.next().is_some_and(|d| d.is_ascii_digit())
}

/// One capacitor that decouples a net, with the pad numbers of its pins on it.
struct Cap<'a> {
    part: &'a Component,
    pads: Vec<&'a str>,
}

/// Capacitors with a pin on `net`.
fn caps_on_net(project: &Project, net: Id) -> Vec<Cap<'_>> {
    project
        .components
        .iter()
        .filter(|c| is_capacitor(c))
        .filter_map(|c| {
            let pads: Vec<&str> = c
                .pins
                .iter()
                .filter(|p| p.net == Some(net))
                .map(|p| p.number.as_str())
                .collect();
            (!pads.is_empty()).then_some(Cap { part: c, pads })
        })
        .collect()
}

/// Findings for power pins without a nearby capacitor on their net.
///
/// # Rules
/// - Code `missing_decoupling`, default severity `warning` through
///   `Project::rule_severity`. Objects are the part id, plus the nearest
///   capacitor id when the finding is about distance.
/// - The message names the part, the pin number and name, the net, and the
///   suggested value, so a person can act on it without opening the part.
///
/// # Dependencies
/// - crates/doc/src/lib.rs `DecouplingRule` supplies distance and value
///
/// # Do not
/// - Guess a distance for a part that is not on the board.
/// - Filter by `rule_disabled` here; `erc` does that for every code.
pub(crate) fn missing_decoupling(project: &Project) -> Vec<Finding> {
    let rule = &project.decoupling;
    let mut result = vec![];
    for c in &project.components {
        // An integrated circuit by kind, or by its U reference when the kind says otherwise.
        let ic_like = pcbcraft_doc::is_ic_like_kind(&c.kind) || c.reference.starts_with('U');
        if is_capacitor(c) || !ic_like {
            continue;
        }
        for pin in &c.pins {
            let Some(net) = pin.net.filter(|_| pin.electrical_type == "power_in") else {
                continue;
            };
            if super::pin_flagged_no_connect(project, c.id, &pin.number) {
                continue;
            }
            let net_name = project
                .nets
                .iter()
                .find(|n| n.id == net)
                .map(|n| n.name.clone())
                .unwrap_or_default();
            if is_ground_name(&net_name) {
                continue;
            }
            let label = if pin.name.is_empty() || pin.name == pin.number {
                format!("{} pin {}", c.reference, pin.number)
            } else {
                format!("{} pin {} ({})", c.reference, pin.number, pin.name)
            };
            let caps = caps_on_net(project, net);
            if caps.is_empty() {
                result.push(finding(
                    project,
                    format!(
                        "{label} has no capacitor on {net_name}; add {} next to the pin",
                        rule.suggested_value
                    ),
                    vec![c.id],
                ));
                continue;
            }
            // Presence is enough here. The distance of the copper path needs
            // placed copper, so `decoupling_path_findings` reports it inside
            // `drc`, along with the capacitor ground return check.
        }
    }
    result
}

fn finding(project: &Project, message: String, objects: Vec<Id>) -> Finding {
    Finding {
        code: "missing_decoupling",
        severity: project.rule_severity("missing_decoupling", "warning"),
        message,
        objects,
        hint: None,
        markers: FindingMarkers::default(),
    }
}

/// Millimetres a capacitor ground pad must stay within of return copper.
const GROUND_RETURN_MM: f64 = 1.0;

/// Table and command JSON value when the ground pad has no via or pour in reach.
/// Real gaps are board-scale; this sentinel survives JSON number encoding.
pub const DECOUPLING_TABLE_NO_RETURN_MM: f64 = 1_000_000.0;

/// The capacitor on a power net nearest by copper path, with the pad the path
/// ends on and the path length in millimetres.
struct CapPath<'a> {
    part: &'a Component,
    ground_pad: String,
    mm: f64,
}

/// Shortest copper path from the pad of `pin` to the nearest capacitor pad on
/// its net, or `None` when no copper connects them.
///
/// # Rules
/// - The walk uses the touching graph `airwires` builds, so a capacitor with no
///   copper between it and the pin is `unrouted` and never a distance.
/// - Tracks cost their length, vias the board thickness, pads and poured copper
///   nothing, and the first capacitor pad reached wins.
///
/// # Dependencies
/// - crates/rules/src/lib.rs (`copper`, `touching`, `Grid`, `Copper`).
///
/// # Do not
/// - Fall back to a pad centre to pad centre straight line when nothing touches.
fn cap_path_by_copper<'a>(
    project: &Project,
    items: &[Copper],
    neighbours: &[Vec<usize>],
    part: &'a Component,
    pin: &Pin,
    cap: &Cap<'a>,
) -> Option<CapPath<'a>> {
    let net = pin.net?;
    let power_footprint = footprint_of(project, part.id)?;
    let power_pad = board_pad_number(project, part, &pin.number, net)?;
    let sources = copper_indices(project, items, power_footprint, &power_pad);
    let footprint = footprint_of(project, cap.part.id)?;
    let mut targets: BTreeMap<usize, CapPath<'a>> = BTreeMap::new();
    for pad in &cap.pads {
        for index in copper_indices(project, items, footprint, pad) {
            targets.insert(
                index,
                CapPath {
                    part: cap.part,
                    ground_pad: other_board_pad(project, cap.part, pad, net),
                    mm: 0.0,
                },
            );
        }
    }
    let wanted: BTreeSet<usize> = targets.keys().copied().collect();
    if wanted.is_empty() {
        return None;
    }
    // A pin with several pads is served by whichever of them lies closest.
    let (index, mm) = sources
        .into_iter()
        .filter_map(|from| copper_path(items, neighbours, from, &wanted, project.board.thickness))
        .min_by(|a, b| a.1.total_cmp(&b.1))?;
    let mut best = targets.remove(&index)?;
    best.mm = mm;
    Some(best)
}

fn nearest_cap_by_copper<'a>(
    project: &Project,
    items: &[Copper],
    neighbours: &[Vec<usize>],
    part: &'a Component,
    pin: &Pin,
    caps: &[Cap<'a>],
) -> Option<CapPath<'a>> {
    caps.iter()
        .filter_map(|cap| cap_path_by_copper(project, items, neighbours, part, pin, cap))
        .min_by(|a, b| a.mm.total_cmp(&b.mm))
}
/// Board footprint of the component, when the part is placed.
fn footprint_of(project: &Project, component: Id) -> Option<Id> {
    project
        .board
        .footprints
        .iter()
        .find(|f| f.component == component)
        .map(|f| f.id)
}

/// Footprint pad number carrying the net of schematic pin `number`, matched by
/// footprint position first so a multi unit part names the pad the fab plots.
fn board_pad_number(project: &Project, part: &Component, number: &str, net: Id) -> Option<String> {
    let footprint = project
        .board
        .footprints
        .iter()
        .find(|f| f.component == part.id)?;
    let definition = project
        .component(part.id)
        .and_then(|c| c.library_footprint.as_ref())
        .map(|l| l.definition.pads.as_slice())
        .unwrap_or(&[]);
    let by_position = definition
        .iter()
        .find(|def| def.number == number)
        .and_then(|def| {
            footprint.pads.iter().find(|pad| {
                pad.geometry
                    .as_ref()
                    .is_some_and(|g| g.position.distance(def.position) < 1e-9)
            })
        })
        .map(|pad| pad.number.clone());
    by_position.or_else(|| {
        footprint
            .pads
            .iter()
            .find(|pad| pad.number == number && pad.net == Some(net))
            .map(|pad| pad.number.clone())
    })
}

/// Footprint pad number of the capacitor that is not `power_pad` and not on the
/// power net: the pad the return current has to reach.
fn other_board_pad(project: &Project, cap: &Component, power_pad: &str, net: Id) -> String {
    project
        .board
        .footprints
        .iter()
        .find(|f| f.component == cap.id)
        .and_then(|footprint| {
            footprint
                .pads
                .iter()
                .find(|pad| pad.number != power_pad && pad.net != Some(net))
                .or_else(|| footprint.pads.iter().find(|pad| pad.number != power_pad))
                .map(|pad| pad.number.clone())
        })
        .unwrap_or_default()
}

/// Indices in `items` of the copper of every pad `number` of footprint
/// `footprint`, one per pad.
fn copper_indices(project: &Project, items: &[Copper], footprint: Id, number: &str) -> Vec<usize> {
    let Some(f) = project.board.footprints.iter().find(|f| f.id == footprint) else {
        return Vec::new();
    };
    f.pads_numbered(number)
        .filter_map(|pad| {
            let at = f.pad_world_position(pad);
            items
                .iter()
                .position(|item| item.pad && item.id == footprint && item.start.distance(at) < 1e-6)
        })
        .collect()
}

/// Shortest copper path in millimetres from item `from` to the first of
/// `targets`, over the touching graph `airwires` builds.
fn copper_path(
    items: &[Copper],
    neighbours: &[Vec<usize>],
    from: usize,
    targets: &BTreeSet<usize>,
    thickness: f64,
) -> Option<(usize, f64)> {
    let net = items.get(from)?.net;
    let nodes: Vec<usize> = (0..items.len()).filter(|i| items[*i].net == net).collect();
    let mut slot = vec![usize::MAX; items.len()];
    for (k, i) in nodes.iter().enumerate() {
        if let Some(place) = slot.get_mut(*i) {
            *place = k;
        }
    }
    let start = *slot.get(from)?;
    let mut dist = vec![f64::INFINITY; nodes.len()];
    let mut done = vec![false; nodes.len()];
    if let Some(first) = dist.get_mut(start) {
        *first = 0.0;
    }
    loop {
        let mut pick: Option<(f64, usize)> = None;
        for k in 0..nodes.len() {
            if done.get(k).copied().unwrap_or(true) {
                continue;
            }
            let distance = dist.get(k).copied().unwrap_or(f64::INFINITY);
            if !distance.is_finite() || pick.is_some_and(|(best, _)| distance >= best) {
                continue;
            }
            pick = Some((distance, k));
        }
        let (distance, k) = pick?;
        let reached = *nodes.get(k)?;
        if targets.contains(&reached) {
            return Some((reached, distance));
        }
        if let Some(flag) = done.get_mut(k) {
            *flag = true;
        }
        for &next in neighbours.get(reached).map(Vec::as_slice).unwrap_or(&[]) {
            let place = *slot.get(next)?;
            if place == usize::MAX || done.get(place).copied().unwrap_or(true) {
                continue;
            }
            let Some(item) = items.get(next) else {
                continue;
            };
            let cost = distance + step_cost(item, thickness);
            if dist.get(place).is_some_and(|current| *current > cost)
                && let Some(current) = dist.get_mut(place)
            {
                *current = cost;
            }
        }
    }
}

/// Neighbour lists of the touching graph `airwires` builds, both directions.
fn adjacency(items: &[Copper]) -> Vec<Vec<usize>> {
    let grid = super::Grid::new(items, 0.0);
    let mut result: Vec<Vec<usize>> = vec![vec![]; items.len()];
    for (i, candidates) in grid.near.iter().enumerate() {
        let Some(a) = items.get(i) else {
            continue;
        };
        for &j in candidates.iter() {
            let Some(b) = items.get(j) else {
                continue;
            };
            if i == j || !super::touching(a, b) {
                continue;
            }
            if let Some(list) = result.get_mut(i) {
                list.push(j);
            }
            if let Some(list) = result.get_mut(j) {
                list.push(i);
            }
        }
    }
    result
}

/// Millimetres a step into `item` costs: a track its length, a via the board
/// thickness, and a pad or poured copper nothing.
fn step_cost(item: &Copper, thickness: f64) -> f64 {
    if item.bridge.as_ref().is_some_and(|(_, kind)| kind == "via") {
        return thickness.max(0.0);
    }
    if item.pad || item.outline.is_some() {
        0.0
    } else {
        item.start.distance(item.end)
    }
}

/// Millimetres from a capacitor ground pad to the nearest return copper,
/// infinite when the net has no via or pour at all. `None` when the check does
/// not apply: the pad is off the board, its net is not a return path, or the
/// pad is drilled and so reaches the other layers by itself.
///
/// Pour cutouts are excluded from copper, so a pad inside a cutout measures to
/// the cutout boundary.
fn ground_return_gap(project: &Project, items: &[Copper], cap: &CapPath<'_>) -> Option<f64> {
    let pin = cap.part.pins.iter().find(|p| p.number == cap.ground_pad)?;
    let ground = pin.net?;
    if !is_return_net(project, ground) {
        return None;
    }
    let footprint = footprint_of(project, cap.part.id)?;
    let pads: Vec<&Copper> = copper_indices(project, items, footprint, &cap.ground_pad)
        .into_iter()
        .filter_map(|index| items.get(index))
        .collect();
    // A drilled pad of the pin reaches the other layers by itself.
    if pads.is_empty() || pads.iter().any(|pad| pad.bridge.is_some()) {
        return None;
    }
    let mut best = f64::INFINITY;
    for (pad, item) in pads.iter().flat_map(|pad| {
        items
            .iter()
            .filter(|item| item.net == ground && item.id != footprint)
            .map(move |item| (*pad, item))
    }) {
        let plated_via = item.bridge.as_ref().is_some_and(|(_, kind)| kind == "via");
        // A pour is return copper on its own layer only, and another part's
        // pad never is, whatever shape it has.
        let pour = item
            .outline
            .as_ref()
            .is_some_and(|ring| !item.pad && item.layer == pad.layer && ring.len() > 2);
        if !plated_via && !pour {
            continue;
        }
        // `gap` measures around pour cutouts, so a pad inside a cutout only
        // sees copper at the cutout boundary.
        let distance = super::gap(pad, item);
        best = best.min(distance.max(0.0));
    }
    Some(best)
}

/// Name of the net the capacitor ground pad sits on, empty when it has none.
fn ground_net_name(project: &Project, cap: &CapPath<'_>) -> String {
    cap.part
        .pins
        .iter()
        .find(|p| p.number == cap.ground_pad)
        .and_then(|p| p.net)
        .map(|net| project.net_name(net).to_string())
        .unwrap_or_default()
}

/// A decoupling distance finding at the severity the project set for `code`.
fn path_finding(
    project: &Project,
    code: &'static str,
    message: String,
    hint: Option<String>,
    objects: Vec<Id>,
) -> Finding {
    Finding {
        code,
        severity: project.rule_severity(code, "warning"),
        message,
        objects,
        hint,
        markers: FindingMarkers::default(),
    }
}

/// True when the net is a return path: named like one, or a power net driven by
/// a power output pin or a power symbol.
fn is_return_net(project: &Project, net: Id) -> bool {
    let name = project.net_name(net).to_string();
    if is_ground_name(&name) {
        return true;
    }
    project
        .labels
        .iter()
        .any(|label| label.net == net && label.kind == "power")
        || project.components.iter().any(|c| {
            c.pins
                .iter()
                .any(|p| p.net == Some(net) && p.electrical_type == "power_out")
        })
}

/// Lists every decoupling capacitor row for IC power pins, longest loop first.
///
/// # Rules
/// - One row per bypass capacitor on each decoupled power input pin.
/// - Loop length is the supply copper distance plus the ground return gap when both apply.
/// - No ground return leaves `loop_mm` empty and sorts above finite loops.
/// - A pin with no copper path to a capacitor stays in the table and sets `unrouted`.
///
/// # Dependencies
/// - crates/doc/src/lib.rs `DecouplingRule::limit_for` gives the limit.
/// - crates/rules/src/lib.rs `copper`, `touching` and `Grid` give the path.
///
/// # Do not
/// - Drop a pin because copper is missing; that is what `unrouted` records.
pub fn decoupling_table(project: &Project) -> Vec<DecouplingTableRow> {
    let mut rows = decoupling_table_rows(project);
    rows.sort_by(|a, b| {
        sort_loop_mm(b)
            .total_cmp(&sort_loop_mm(a))
            .then_with(|| table_row_distance_mm(b).total_cmp(&table_row_distance_mm(a)))
            .then_with(|| a.capacitor_reference.cmp(&b.capacitor_reference))
    });
    rows
}

fn table_row_no_ground_return(row: &DecouplingTableRow) -> bool {
    matches!(
        row.ground_return_mm,
        Some(g) if g >= DECOUPLING_TABLE_NO_RETURN_MM
    )
}

fn table_row_distance_mm(row: &DecouplingTableRow) -> f64 {
    row.distance_mm.unwrap_or(f64::NEG_INFINITY)
}

fn sort_loop_mm(row: &DecouplingTableRow) -> f64 {
    if row.unrouted {
        return f64::NEG_INFINITY;
    }
    if table_row_no_ground_return(row) {
        return f64::INFINITY;
    }
    match row.loop_mm {
        Some(v) if v.is_finite() => v,
        None => f64::INFINITY,
        _ => f64::NEG_INFINITY,
    }
}

fn round_table_mm(v: f64) -> f64 {
    (v * 10_000.0).round() / 10_000.0
}

fn table_ground_return_mm(gap_mm: f64) -> f64 {
    if gap_mm.is_finite() && gap_mm <= GROUND_RETURN_MM {
        round_table_mm(gap_mm)
    } else {
        DECOUPLING_TABLE_NO_RETURN_MM
    }
}

fn loop_mm_from(distance_mm: Option<f64>, ground_return_mm: Option<f64>) -> Option<f64> {
    let distance = distance_mm?;
    match ground_return_mm {
        None => Some(round_table_mm(distance)),
        Some(g) if g >= DECOUPLING_TABLE_NO_RETURN_MM => None,
        Some(g) if g.is_finite() => Some(round_table_mm(distance + g)),
        Some(_) => None,
    }
}

fn decoupling_table_rows(project: &Project) -> Vec<DecouplingTableRow> {
    let rule = &project.decoupling;
    if project.board.footprints.is_empty() {
        return vec![];
    }
    let mut result = vec![];
    let mut graph: Option<(Vec<Copper>, Vec<Vec<usize>>)> = None;
    for c in &project.components {
        let ic_like = pcbcraft_doc::is_ic_like_kind(&c.kind) || c.reference.starts_with('U');
        if is_capacitor(c) || !ic_like {
            continue;
        }
        for pin in &c.pins {
            let Some(net) = pin.net.filter(|_| pin.electrical_type == "power_in") else {
                continue;
            };
            if super::pin_flagged_no_connect(project, c.id, &pin.number) {
                continue;
            }
            let net_name = project.net_name(net).to_string();
            if is_ground_name(&net_name) {
                continue;
            }
            let caps = caps_on_net(project, net);
            if caps.is_empty() {
                continue;
            }
            let (items, neighbours) = graph.get_or_insert_with(|| {
                let items = super::copper(project);
                let neighbours = adjacency(&items);
                (items, neighbours)
            });
            let (items, neighbours) = (items.as_slice(), neighbours.as_slice());
            let class = project
                .net_classes
                .iter()
                .find(|k| k.nets.contains(&net))
                .map(|k| k.id);
            for cap in &caps {
                let (cap_part, distance_mm, unrouted, ground_return_mm) =
                    match cap_path_by_copper(project, items, neighbours, c, pin, cap) {
                        Some(path) => {
                            let gap = ground_return_gap(project, items, &path)
                                .map(table_ground_return_mm);
                            (path.part, Some(round_table_mm(path.mm)), false, gap)
                        }
                        None => (cap.part, None, true, None),
                    };
                let limit = rule.limit_for(class, &cap_part.value);
                result.push(DecouplingTableRow {
                    part_id: c.id,
                    part_reference: c.reference.clone(),
                    pin_number: pin.number.clone(),
                    pin_name: pin.name.clone(),
                    net_name: net_name.clone(),
                    capacitor_id: cap_part.id,
                    capacitor_reference: cap_part.reference.clone(),
                    distance_mm,
                    limit_mm: round_table_mm(limit),
                    ground_return_mm,
                    loop_mm: loop_mm_from(distance_mm, ground_return_mm),
                    unrouted,
                });
            }
        }
    }
    result
}

/// Findings for a capacitor too far from its power pin in copper, and for a
/// capacitor ground pad with no return copper beside it.
///
/// # Rules
/// - `decoupling_distance` names the part and the capacitor.
/// - `decoupling_ground_via` names the capacitor. Both default to `warning`.
/// - `drc` runs this on placed copper and applies exclusions and regions.
/// - A pin with no copper path to its capacitor is left to `unrouted`.
///
/// # Dependencies
/// - crates/doc/src/lib.rs `DecouplingRule::limit_for` gives the limit.
/// - crates/rules/src/lib.rs `copper`, `touching` and `Grid` give the path.
///
/// # Do not
/// - Measure a straight line. Parts with no copper between them are unconnected.
pub(crate) fn decoupling_path_findings(project: &Project) -> Vec<Finding> {
    let rule = &project.decoupling;
    if project.board.footprints.is_empty() {
        return vec![];
    }
    let mut result = vec![];
    let mut graph: Option<(Vec<Copper>, Vec<Vec<usize>>)> = None;
    for c in &project.components {
        let ic_like = pcbcraft_doc::is_ic_like_kind(&c.kind) || c.reference.starts_with('U');
        if is_capacitor(c) || !ic_like {
            continue;
        }
        for pin in &c.pins {
            let Some(net) = pin.net.filter(|_| pin.electrical_type == "power_in") else {
                continue;
            };
            if super::pin_flagged_no_connect(project, c.id, &pin.number) {
                continue;
            }
            let net_name = project.net_name(net).to_string();
            if is_ground_name(&net_name) {
                continue;
            }
            let caps = caps_on_net(project, net);
            if caps.is_empty() {
                continue;
            }
            let label = if pin.name.is_empty() || pin.name == pin.number {
                format!("{} pin {}", c.reference, pin.number)
            } else {
                format!("{} pin {} ({})", c.reference, pin.number, pin.name)
            };
            let (items, neighbours) = graph.get_or_insert_with(|| {
                let items = super::copper(project);
                let neighbours = adjacency(&items);
                (items, neighbours)
            });
            let (items, neighbours) = (items.as_slice(), neighbours.as_slice());
            let Some(cap) = nearest_cap_by_copper(project, items, neighbours, c, pin, &caps) else {
                continue;
            };
            let class = project
                .net_classes
                .iter()
                .find(|k| k.nets.contains(&net))
                .map(|k| k.id);
            let limit = rule.limit_for(class, &cap.part.value);
            if cap.mm > limit + 1e-9 {
                result.push(path_finding(
                    project,
                    "decoupling_distance",
                    format!(
                        "{label}: nearest capacitor {} is {:.1} mm of copper away, at most \
                         {:.1} mm",
                        cap.part.reference, cap.mm, limit
                    ),
                    Some(format!(
                        "move {} next to the pin or add {}",
                        cap.part.reference, rule.suggested_value
                    )),
                    vec![c.id, cap.part.id],
                ));
            }
            if let Some(gap_mm) = ground_return_gap(project, items, &cap)
                && gap_mm > GROUND_RETURN_MM
            {
                let nearest = if gap_mm.is_finite() {
                    format!("the nearest return copper is {gap_mm:.1} mm away")
                } else {
                    "the net has no via or pour".to_string()
                };
                result.push(path_finding(
                    project,
                    "decoupling_ground_via",
                    format!(
                        "{} ground pad on {} has no ground via or ground pour within {:.1} mm; \
                         {nearest}",
                        cap.part.reference,
                        ground_net_name(project, &cap),
                        GROUND_RETURN_MM,
                    ),
                    Some(format!(
                        "add a via on {} next to the capacitor ground pad",
                        ground_net_name(project, &cap)
                    )),
                    vec![cap.part.id],
                ));
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use pcbcraft_doc::{CopperZone, Footprint, Layer, Net, Pad, PreservedSource, Track};
    use pcbcraft_geom::Point;

    fn rect_ring(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Point> {
        vec![
            Point::new(x0, y0),
            Point::new(x1, y0),
            Point::new(x1, y1),
            Point::new(x0, y1),
            Point::new(x0, y0),
        ]
    }

    fn board_with_cutout(cutout: Vec<Point>) -> Result<Project, String> {
        let mut p = Project::default();
        let vcc = 1;
        let gnd = 2;
        p.nets.push(Net {
            id: vcc,
            name: "VCC".into(),
            ..Default::default()
        });
        p.nets.push(Net {
            id: gnd,
            name: "GND".into(),
            ..Default::default()
        });
        p.components.push(Component {
            id: 10,
            kind: "ic".into(),
            reference: "U1".into(),
            pins: vec![Pin {
                number: "1".into(),
                name: "VCC".into(),
                offset: Point::default(),
                net: Some(vcc),
                electrical_type: "power_in".into(),
                direction: Some(0.0),
                unit: 1,
                appearances: Default::default(),
            }],
            ..Default::default()
        });
        p.components.push(Component {
            id: 11,
            kind: "capacitor".into(),
            reference: "C1".into(),
            value: "100nF".into(),
            pins: vec![
                Pin {
                    number: "1".into(),
                    name: "1".into(),
                    offset: Point::new(-0.5, 0.0),
                    net: Some(vcc),
                    electrical_type: "passive".into(),
                    direction: Some(0.0),
                    unit: 1,
                    appearances: Default::default(),
                },
                Pin {
                    number: "2".into(),
                    name: "2".into(),
                    offset: Point::new(0.5, 0.0),
                    net: Some(gnd),
                    electrical_type: "passive".into(),
                    direction: Some(0.0),
                    unit: 1,
                    appearances: Default::default(),
                },
            ],
            ..Default::default()
        });
        p.board.width = 40.0;
        p.board.height = 40.0;
        p.board.footprints.push(Footprint {
            preserved: PreservedSource::default(),
            id: 20,
            component: 10,
            position: Point::new(10.0, 10.0),
            rotation: 0.0,
            locked: None,
            side: None,
            pads: vec![Pad {
                number: "1".into(),
                offset: Point::default(),
                diameter: 0.6,
                net: Some(vcc),
                castellated: None,
                geometry: None,
            }],
        });
        p.board.footprints.push(Footprint {
            preserved: PreservedSource::default(),
            id: 21,
            component: 11,
            position: Point::new(11.5, 10.0),
            rotation: 0.0,
            locked: None,
            side: None,
            pads: vec![
                Pad {
                    number: "1".into(),
                    offset: Point::new(-0.5, 0.0),
                    diameter: 0.4,
                    net: Some(vcc),
                    castellated: None,
                    geometry: None,
                },
                Pad {
                    number: "2".into(),
                    offset: Point::new(0.5, 0.0),
                    diameter: 0.4,
                    net: Some(gnd),
                    castellated: None,
                    geometry: None,
                },
            ],
        });
        p.board.tracks.push(Track {
            preserved: PreservedSource::default(),
            id: 30,
            net: vcc,
            start: Point::new(10.0, 10.0),
            end: Point::new(11.0, 10.0),
            width: 0.25,
            layer: Layer::Front,
            arc: None,
        });
        p.board.zones.push(CopperZone {
            preserved: PreservedSource::default(),
            id: 40,
            net: gnd,
            layer: Layer::Front,
            outline: rect_ring(2.0, 2.0, 38.0, 38.0),
            cutouts: vec![cutout],
            filled: true,
            kind: None,
            pour: None,
        });
        p.validate()?;
        Ok(p)
    }

    #[test]
    fn a_ground_pad_deep_in_a_pour_cutout_raises_the_finding() -> Result<(), String> {
        let p = board_with_cutout(rect_ring(9.5, 7.5, 14.5, 12.5))?;
        let findings = decoupling_path_findings(&p);
        let ground_findings: Vec<_> = findings
            .iter()
            .filter(|f| f.code == "decoupling_ground_via")
            .collect();
        assert_eq!(ground_findings.len(), 1, "{findings:?}");
        assert_eq!(ground_findings[0].objects, vec![11]);
        Ok(())
    }

    #[test]
    fn a_pad_near_the_cutout_edge_is_within_reach() -> Result<(), String> {
        let p = board_with_cutout(rect_ring(9.5, 7.5, 12.6, 12.5))?;
        let findings = decoupling_path_findings(&p);
        let ground_findings: Vec<_> = findings
            .iter()
            .filter(|f| f.code == "decoupling_ground_via")
            .collect();
        assert!(ground_findings.is_empty(), "{ground_findings:?}");
        Ok(())
    }
}
