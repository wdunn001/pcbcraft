//! Connection points schematic wiring may end on, and whether a spot counts as
//! one on a given page and net.
//!
//! # Rules
//! - Two points within [`SAME_SPOT`] millimetres are the same spot.
//! - A wire end may sit on a pin, power symbol, net label, port, junction, or
//!   another wire vertex of its net on the same page.
//!
//! # Dependencies
//! - crates/doc/src/lib.rs (`Project`, `DrawnWire`, `Label`)
//!
//! # Do not
//! - Treat two different nets as joinable here.

use crate::{Component, DrawnWire, Id, Pin, Project};
use pcbcraft_geom::{Point, point_segment};
use std::collections::BTreeSet;

/// Two points this close are the same spot, in millimetres.
pub(crate) const SAME_SPOT: f64 = 0.05;

/// True when `a` and `b` are the same schematic connection spot.
pub(crate) fn same_spot(a: Point, b: Point) -> bool {
    a.distance(b) < SAME_SPOT
}

fn bus_stem_allowed(stem: &str) -> bool {
    !stem.is_empty()
        && stem.len() <= 63
        && stem.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// True when `name` ends with digits and the prefix matches bus notation stems.
pub(crate) fn bus_member_net_name(name: &str) -> bool {
    let digit_len = name
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit())
        .count();
    if digit_len == 0 || digit_len == name.len() {
        return false;
    }
    bus_stem_allowed(&name[..name.len() - digit_len])
}

/// The stem of a bus member net name such as DB from DB0 when no bus labels help.
pub(crate) fn bus_member_stem(name: &str) -> Option<&str> {
    if !bus_member_net_name(name) {
        return None;
    }
    let digit_len = name
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit())
        .count();
    Some(&name[..name.len() - digit_len])
}

/// Bus stem when `name` matches a placed bus label such as I2C_D0 from I2C_D*4.
pub(crate) fn bus_stem_from_declared_labels(p: &Project, name: &str) -> Option<String> {
    for label in &p.labels {
        if label.kind != "bus" {
            continue;
        }
        let Some((stem, count)) = parse_bus_notation(&label.text) else {
            continue;
        };
        if name.len() <= stem.len() || !name.starts_with(stem.as_str()) {
            continue;
        }
        let suffix = &name[stem.len()..];
        if !suffix.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let Ok(index) = suffix.parse::<usize>() else {
            continue;
        };
        if index < count {
            return Some(stem);
        }
    }
    None
}

/// Best stem for a member net, preferring declared bus labels on the design.
pub(crate) fn bus_member_stem_for_net(p: &Project, name: &str) -> Option<String> {
    if let Some(stem) = bus_stem_from_declared_labels(p, name) {
        return Some(stem);
    }
    for split in (1..name.len()).rev() {
        let (stem, suffix) = name.split_at(split);
        if !suffix.chars().all(|c| c.is_ascii_digit()) || !bus_stem_allowed(stem) {
            continue;
        }
        let zero = format!("{stem}0");
        if p.nets.iter().any(|n| n.name == zero) {
            return Some(stem.to_string());
        }
    }
    bus_member_stem(name).map(|s| s.to_string())
}

/// Split bus notation such as DB*8 into stem and member count.
pub(crate) fn parse_bus_notation(name: &str) -> Option<(String, usize)> {
    let (stem, digits) = name.rsplit_once('*')?;
    if stem.is_empty()
        || stem.len() > 63
        || !stem.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return None;
    }
    let count = digits.parse::<usize>().ok()?;
    if count == 0 || count > 64 {
        return None;
    }
    Some((stem.to_string(), count))
}

/// True when `name` names a fan-out member such as DB0 from a bus on the design.
pub(crate) fn net_is_bus_fanout_member(p: &Project, name: &str) -> bool {
    if bus_stem_from_declared_labels(p, name).is_some() {
        return true;
    }
    let Some(stem) = bus_member_stem(name) else {
        return false;
    };
    let zero = format!("{stem}0");
    p.nets.iter().any(|n| n.name == zero)
}

/// True when `at` lies within `max_dist` of some segment of `points`.
pub(crate) fn on_polyline(at: Point, points: &[Point], max_dist: f64) -> bool {
    points
        .windows(2)
        .any(|pair| point_segment(at, pair[0], pair[1]) < max_dist)
}

/// Nearest point on `points` to `at`.
pub fn project_onto_polyline(at: Point, points: &[Point]) -> Point {
    let mut best = (f64::INFINITY, at);
    for pair in points.windows(2) {
        let a = pair[0];
        let b = pair[1];
        let d = point_segment(at, a, b);
        if d >= best.0 {
            continue;
        }
        let dx = b.x - a.x;
        let dy = b.y - a.y;
        let len_sq = dx * dx + dy * dy;
        let t = if len_sq < 1e-20 {
            0.0
        } else {
            (((at.x - a.x) * dx + (at.y - a.y) * dy) / len_sq).clamp(0.0, 1.0)
        };
        best = (d, Point::new(a.x + t * dx, a.y + t * dy));
    }
    best.1
}

/// Which kind of thing owns a connection point.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ConnectionOwner<'a> {
    Pin(Id, &'a str, u32),
    Label(Id),
    Port(Id),
}

/// One schematic spot a wire may attach to.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ConnectionPoint<'a> {
    pub owner: ConnectionOwner<'a>,
    pub page: Id,
    pub net: Option<Id>,
    pub at: Point,
}

/// Every place pin `pin` of `c` is drawn, its home unit first.
pub(crate) fn pin_spots(c: &Component, pin: &Pin) -> Vec<(u32, Point)> {
    let mut units: Vec<u32> = vec![pin.unit];
    for a in &pin.appearances {
        if !units.contains(&a.unit) {
            units.push(a.unit);
        }
    }
    units
        .into_iter()
        .filter_map(|unit| Some((unit, c.pin_world_position(&pin.number, Some(unit))?)))
        .collect()
}

/// Every pin, label and port as a connection point. `paged` records each label's
/// page, which needs a search through the design.
pub(crate) fn connection_points(p: &Project, paged: bool) -> Vec<ConnectionPoint<'_>> {
    let mut out = vec![];
    for c in &p.components {
        for pin in &c.pins {
            for (unit, at) in pin_spots(c, pin) {
                out.push(ConnectionPoint {
                    owner: ConnectionOwner::Pin(c.id, &pin.number, unit),
                    page: c.sheet,
                    net: pin.net,
                    at,
                });
            }
        }
    }
    for l in &p.labels {
        if l.kind != "junction" && l.kind != "bus" {
            out.push(ConnectionPoint {
                owner: ConnectionOwner::Label(l.id),
                page: if paged { p.schematic_label_page(l) } else { 0 },
                net: Some(l.net),
                at: l.position,
            });
        }
    }
    for q in &p.ports {
        out.push(ConnectionPoint {
            owner: ConnectionOwner::Port(q.id),
            page: q.sheet,
            net: Some(q.net),
            at: q.position,
        });
    }
    out
}

/// The connection points and wire pages of one design, worked out once.
pub(crate) struct Drawing<'a> {
    project: &'a Project,
    points: Vec<ConnectionPoint<'a>>,
    /// The page of each drawn wire, in the order of `drawn_wires`.
    wire_pages: Vec<Id>,
    /// Junction dots as net, page and spot.
    junctions: Vec<(Id, Id, Point)>,
    /// Indices in `drawn_wires` that are bus polylines, worked out once.
    bus_wire_indices: Vec<usize>,
}

impl<'a> Drawing<'a> {
    pub(crate) fn new(project: &'a Project) -> Self {
        Self {
            project,
            points: connection_points(project, true),
            wire_pages: project
                .drawn_wires
                .iter()
                .map(|w| project.schematic_drawn_wire_page(w))
                .collect(),
            junctions: project
                .labels
                .iter()
                .filter(|l| l.kind == "junction")
                .map(|l| (l.net, project.schematic_label_page(l), l.position))
                .collect(),
            bus_wire_indices: project
                .drawn_wires
                .iter()
                .enumerate()
                .filter_map(|(i, w)| project.is_schematic_bus_wire(w).then_some(i))
                .collect(),
        }
    }

    /// Connection points on the schematic, with page when known.
    pub(crate) fn connection_points(&self) -> &[ConnectionPoint<'a>] {
        &self.points
    }

    /// Indices of bus polylines in `drawn_wires`, in wire order.
    pub(crate) fn bus_wire_indices(&self) -> &[usize] {
        &self.bus_wire_indices
    }

    fn junction_at(&self, page: Id, net: Id, at: Point) -> bool {
        self.junctions
            .iter()
            .any(|(n, p, q)| *n == net && *p == page && same_spot(*q, at))
    }

    /// True when a junction dot at `at` joins this wire to something else on `net`.
    fn junction_meets_elsewhere(&self, page: Id, net: Id, at: Point, skip_wire: Id) -> bool {
        if !self.junction_at(page, net, at) {
            return false;
        }
        if self
            .project
            .drawn_wires
            .iter()
            .zip(&self.wire_pages)
            .any(|(w, on)| {
                w.id != skip_wire
                    && *on == page
                    && w.net == Some(net)
                    && w.points.iter().any(|q| same_spot(*q, at))
            })
        {
            return true;
        }
        self.points
            .iter()
            .any(|a| a.page == page && a.net == Some(net) && same_spot(a.at, at))
    }

    fn on_bus_wire(&self, wire: &DrawnWire) -> bool {
        self.project.is_schematic_bus_wire(wire)
    }

    /// True when `net` may end on `at` because it taps the bus polyline `bus`.
    pub(crate) fn net_on_bus_wire(&self, bus: &DrawnWire, net: Id) -> bool {
        let Some(net_name) = self
            .project
            .nets
            .iter()
            .find(|n| n.id == net)
            .map(|n| &n.name[..])
        else {
            return false;
        };
        if !net_is_bus_fanout_member(self.project, net_name) {
            return false;
        }
        let Some(stem) = bus_member_stem_for_net(self.project, net_name) else {
            return false;
        };
        if let Some(head) = bus.points.first()
            && let Some(label) = self
                .project
                .labels
                .iter()
                .find(|l| l.kind == "bus" && same_spot(l.position, *head))
            && let Some((bus_stem, _)) = parse_bus_notation(&label.text)
        {
            return bus_stem == stem.as_str();
        }
        self.project.drawn_wires.iter().any(|stub| {
            stub.net == Some(net)
                && stub
                    .points
                    .first()
                    .is_some_and(|tap| on_polyline(*tap, &bus.points, SAME_SPOT))
        })
    }

    /// True when `at` on `page` is a bus tap held by `net`.
    fn on_bus_for_net(&self, page: Id, net: Id, at: Point) -> bool {
        self.project
            .drawn_wires
            .iter()
            .zip(&self.wire_pages)
            .any(|(w, on)| {
                *on == page
                    && self.on_bus_wire(w)
                    && on_polyline(at, &w.points, SAME_SPOT)
                    && self.net_on_bus_wire(w, net)
            })
    }

    /// True when `at` on `page` is held by a pin, symbol, label, port or a
    /// vertex of another wire of `net`. `dots` also counts a junction dot.
    ///
    /// `co_moving` lists other drawn wires that move in the same batch; their
    /// vertices do not hold this end while the batch is applied.
    pub(crate) fn held(
        &self,
        page: Id,
        net: Id,
        at: Point,
        skip_wire: Id,
        dots: bool,
        co_moving: &[Id],
    ) -> bool {
        self.points
            .iter()
            .any(|a| a.page == page && same_spot(a.at, at) && a.net.is_some_and(|n| n == net))
            || self
                .project
                .drawn_wires
                .iter()
                .zip(&self.wire_pages)
                .any(|(w, on)| {
                    w.id != skip_wire
                        && !co_moving.contains(&w.id)
                        && *on == page
                        && w.net == Some(net)
                        && w.points.iter().any(|q| same_spot(*q, at))
                })
            || self.on_bus_for_net(page, net, at)
            || (dots && self.junction_meets_elsewhere(page, net, at, skip_wire))
            || self.wire_end_held_by_label_or_port_on_segment(page, net, skip_wire, at)
    }

    /// True when `at` is an end of `skip_wire` and a label or port of `net` sits at `at`.
    fn wire_end_held_by_label_or_port_on_segment(
        &self,
        page: Id,
        net: Id,
        skip_wire: Id,
        at: Point,
    ) -> bool {
        let Some(wire) = self.project.drawn_wires.iter().find(|w| w.id == skip_wire) else {
            return false;
        };
        if wire.net != Some(net) {
            return false;
        }
        let on_end = wire.points.first().is_some_and(|p| same_spot(*p, at))
            || wire.points.last().is_some_and(|p| same_spot(*p, at));
        if !on_end {
            return false;
        }
        self.project.labels.iter().any(|l| {
            l.kind != "junction"
                && l.kind != "bus"
                && l.net == net
                && self.project.schematic_label_page(l) == page
                && same_spot(l.position, at)
        }) || self
            .project
            .ports
            .iter()
            .any(|p| p.net == net && p.sheet == page && same_spot(p.position, at))
    }

    /// The page of the wire at `index` in `drawn_wires`.
    pub(crate) fn wire_page(&self, index: usize) -> Id {
        self.wire_pages.get(index).copied().unwrap_or(0)
    }

    /// True when the drawing shows pin `number` of `component`, at `at` on
    /// `page`, joined to `net`.
    pub(crate) fn pin_joined(
        &self,
        page: Id,
        net: Id,
        at: Point,
        component: Id,
        number: &str,
    ) -> bool {
        let wire_end = self
            .project
            .drawn_wires
            .iter()
            .zip(&self.wire_pages)
            .any(|(w, on)| {
                w.net == Some(net)
                    && *on == page
                    && [w.points.first(), w.points.last()]
                        .iter()
                        .any(|e| e.is_some_and(|e| same_spot(*e, at)))
            });
        wire_end
            || self.points.iter().any(|a| {
                let itself = matches!(
                    a.owner,
                    ConnectionOwner::Pin(c, n, _) if c == component && n == number
                );
                !itself && a.page == page && a.net == Some(net) && same_spot(a.at, at)
            })
            || self.junction_at(page, net, at)
            || self.project.wires.iter().any(|w| {
                w.net == net
                    && (w.from.component == component && w.from.pin == number
                        || w.to.component == component && w.to.pin == number)
            })
    }
}

impl Project {
    /// True when `wire` is a netless bus polyline with its bus label at the head
    /// or a two-point member stub from `wire.bus_entry` whose tap lies on it.
    pub fn is_schematic_bus_wire(&self, wire: &DrawnWire) -> bool {
        if wire.net.is_some() {
            return false;
        }
        let page = self.schematic_drawn_wire_page(wire);
        let Some(head) = wire.points.first() else {
            return false;
        };
        if self
            .labels
            .iter()
            .any(|l| l.kind == "bus" && same_spot(l.position, *head))
        {
            return true;
        }
        let bus_points = &wire.points;
        self.drawn_wires.iter().any(|w| {
            w.id != wire.id
                && w.net.is_some()
                && self.schematic_drawn_wire_page(w) == page
                && w.points
                    .first()
                    .is_some_and(|tap| on_polyline(*tap, bus_points, SAME_SPOT))
                && w.net
                    .and_then(|id| self.nets.iter().find(|n| n.id == id))
                    .is_some_and(|n| net_is_bus_fanout_member(self, &n.name))
        })
    }

    /// Labels and ports `wire.move` offsets on this wire so a group move does not
    /// also `object.nudge` them.
    ///
    /// Endpoints held by a label or port are omitted: `wire.move` leaves those
    /// anchors in place, so they still need their own nudge in the batch.
    pub fn label_ids_carried_by_drawn_wire_move(
        &self,
        wire_id: Id,
        co_moving: &[Id],
    ) -> BTreeSet<Id> {
        let Some(wire) = self.drawn_wires.iter().find(|w| w.id == wire_id) else {
            return BTreeSet::new();
        };
        let wire_page = self.schematic_drawn_wire_page(wire);
        let net = wire.net;
        let (first, last) = (wire.points.first().copied(), wire.points.last().copied());
        let drawing = Drawing::new(self);
        let mut out = BTreeSet::new();
        let is_bus = net.is_none() && self.is_schematic_bus_wire(wire);
        if is_bus && let Some(head) = wire.points.first() {
            for label in &self.labels {
                if label.kind == "bus"
                    && self.schematic_label_page(label) == wire_page
                    && same_spot(label.position, *head)
                {
                    out.insert(label.id);
                }
            }
        }
        for label in &self.labels {
            if label.kind == "bus" {
                continue;
            }
            if label.kind != "junction" {
                if net.is_none_or(|n| label.net != n)
                    || self.schematic_label_page(label) != wire_page
                {
                    continue;
                }
                if wire.points.iter().any(|p| same_spot(*p, label.position))
                    || on_polyline(label.position, &wire.points, SAME_SPOT)
                {
                    out.insert(label.id);
                }
                continue;
            }
            if net.is_none_or(|n| label.net != n) || self.schematic_label_page(label) != wire_page {
                continue;
            }
            if wire.points.iter().any(|p| same_spot(*p, label.position)) {
                out.insert(label.id);
            }
        }
        if let Some(n) = net {
            for port in &self.ports {
                if port.sheet == wire_page
                    && port.net == n
                    && (wire.points.iter().any(|p| same_spot(*p, port.position))
                        || on_polyline(port.position, &wire.points, SAME_SPOT))
                {
                    out.insert(port.id);
                }
            }
        }
        out.into_iter()
            .filter(|id| {
                let Some(n) = net else {
                    return true;
                };
                let at = self
                    .labels
                    .iter()
                    .find(|l| l.id == *id)
                    .map(|l| l.position)
                    .or_else(|| self.ports.iter().find(|p| p.id == *id).map(|p| p.position));
                let Some(at) = at else {
                    return true;
                };
                let on_end = first.is_some_and(|p| same_spot(p, at))
                    || last.is_some_and(|p| same_spot(p, at));
                !(on_end && drawing.held(wire_page, n, at, wire_id, false, co_moving))
            })
            .collect()
    }

    /// Move net labels and ports that sat on a wire segment to the same logical
    /// spot after the polyline changes shape.
    pub fn carry_labels_on_drawn_wire(&mut self, wire_id: Id, before: &[Point], after: &[Point]) {
        let (wire_page, net) = match self.drawn_wires.iter().find(|w| w.id == wire_id) {
            Some(w) => (self.schematic_drawn_wire_page(w), w.net),
            None => return,
        };
        let label_pages: Vec<Id> = self
            .labels
            .iter()
            .map(|l| self.schematic_label_page(l))
            .collect();
        for (label, lpage) in self.labels.iter_mut().zip(label_pages) {
            if label.kind == "junction" || label.kind == "bus" {
                continue;
            }
            let Some(n) = net else {
                continue;
            };
            if label.net != n || lpage != wire_page {
                continue;
            }
            if on_polyline(label.position, before, SAME_SPOT) {
                let at_end = before
                    .first()
                    .is_some_and(|p| same_spot(*p, label.position))
                    || before.last().is_some_and(|p| same_spot(*p, label.position));
                if !at_end {
                    label.position = project_onto_polyline(label.position, after);
                }
            }
        }
        for port in &mut self.ports {
            if port.sheet != wire_page {
                continue;
            }
            if net.is_some_and(|n| port.net == n) && on_polyline(port.position, before, SAME_SPOT) {
                let at_end = before.first().is_some_and(|p| same_spot(*p, port.position))
                    || before.last().is_some_and(|p| same_spot(*p, port.position));
                if !at_end {
                    port.position = project_onto_polyline(port.position, after);
                }
            }
        }
    }

    /// True when a mixed group move needs `wire.move` in addition to follow and
    /// `object.nudge`, for example a selected wire whose ends stay on parts that
    /// are not in the selection, or a plain line pulled along with a part.
    pub fn drawn_wire_needs_translate_in_group_move(
        &self,
        wire: &DrawnWire,
        selected: &[Id],
    ) -> bool {
        let Some(net) = wire.net else {
            return true;
        };
        let selected: BTreeSet<Id> = selected.iter().copied().collect();
        let drawing = Drawing::new(self);
        let page = self.schematic_drawn_wire_page(wire);
        let anchors = connection_points(self, true);
        let (Some(&first), Some(&last)) = (wire.points.first(), wire.points.last()) else {
            return true;
        };
        let moved_by_batch = |at: Point| -> bool {
            anchors.iter().any(|a| {
                a.page == page
                    && a.net == Some(net)
                    && same_spot(a.at, at)
                    && match a.owner {
                        ConnectionOwner::Pin(component, _, _) => selected.contains(&component),
                        ConnectionOwner::Label(id) | ConnectionOwner::Port(id) => {
                            selected.contains(&id)
                        }
                    }
            })
        };
        let held = |at: Point| drawing.held(page, net, at, wire.id, false, &[]);
        if !held(first) || !held(last) {
            return true;
        }
        let (first_moves, last_moves) = (moved_by_batch(first), moved_by_batch(last));
        let joint_slides = |at: Point, pin_moves: bool| -> bool {
            if pin_moves {
                return false;
            }
            self.wire_joint_moves_with_selection(wire, page, net, at, &selected)
        };
        if joint_slides(first, first_moves) || joint_slides(last, last_moves) {
            return true;
        }
        if !first_moves && !last_moves {
            return true;
        }
        false
    }

    /// Bus polylines to move when the selection picked a bus label but not the wire.
    pub fn selection_move_extra_bus_wire_ids(&self, ids: &[Id]) -> BTreeSet<Id> {
        let selected: BTreeSet<Id> = ids.iter().copied().collect();
        let mut out = BTreeSet::new();
        for id in ids {
            let Some(label) = self.labels.iter().find(|l| l.id == *id && l.kind == "bus") else {
                continue;
            };
            let lpage = self.schematic_label_page(label);
            for wire in &self.drawn_wires {
                if !self.is_schematic_bus_wire(wire) {
                    continue;
                }
                if self.schematic_drawn_wire_page(wire) != lpage {
                    continue;
                }
                let Some(head) = wire.points.first() else {
                    continue;
                };
                if same_spot(*head, label.position) && !selected.contains(&wire.id) {
                    out.insert(wire.id);
                }
            }
        }
        out
    }

    /// Junction dots are not nudged on their own; wire follow and `wire.move` carry them.
    pub fn selection_move_skips_object_nudge(&self, id: Id) -> bool {
        self.labels
            .iter()
            .any(|l| l.id == id && l.kind == "junction")
    }

    /// True when `at` is a wire to wire joint and every wire there has its other
    /// end on a pin, symbol or port in `selected`.
    fn wire_joint_moves_with_selection(
        &self,
        wire: &DrawnWire,
        page: Id,
        net: Id,
        at: Point,
        selected: &BTreeSet<Id>,
    ) -> bool {
        let anchors = connection_points(self, true);
        let pin_at = |point: Point| -> bool {
            anchors.iter().any(|a| {
                a.page == page
                    && a.net == Some(net)
                    && same_spot(a.at, point)
                    && match a.owner {
                        ConnectionOwner::Pin(component, _, _) => selected.contains(&component),
                        ConnectionOwner::Label(id) | ConnectionOwner::Port(id) => {
                            selected.contains(&id)
                        }
                    }
            })
        };
        let mut saw = false;
        for other in &self.drawn_wires {
            if other.id == wire.id || other.net != Some(net) {
                continue;
            }
            if self.schematic_drawn_wire_page(other) != page {
                continue;
            }
            let (Some(&first), Some(&last)) = (other.points.first(), other.points.last()) else {
                continue;
            };
            let on_joint = same_spot(first, at) || same_spot(last, at);
            if !on_joint {
                continue;
            }
            saw = true;
            let far = if same_spot(first, at) { last } else { first };
            if !pin_at(far) {
                return false;
            }
        }
        saw
    }
}
