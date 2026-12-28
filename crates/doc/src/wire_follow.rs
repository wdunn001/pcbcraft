//! Keeping schematic wiring attached when parts and symbols move, and keeping
//! each wire and label on the page it was drawn on.
//!
//! A drawn wire reaches a pin only by ending on the pin's point, so a part that
//! moves alone leaves its wire behind. The engine runs one pass after an edit
//! that compares where every connection point was with where it is now.
//!
//! # Rules
//! - A wire that ended on a moved pin or power symbol ends on it again. A
//!   square run stays square, and the whole wire slides when both ends move
//!   the same way.
//! - A power symbol, net label, port or other pin that sat on a moved point on
//!   the same net and stayed behind is joined to it by a new wire.
//! - A wire dragged by itself keeps its connected ends where they are.
//! - A wire that shrinks to nothing is removed.
//! - A wire or label keeps the page recorded for it; it is never worked out
//!   again from whichever pin happens to be nearest after a move.
//!
//! # Dependencies
//! - crates/engine/src/follow.rs (calls this once per edit)
//! - crates/doc/src/power_port.rs (`drag_wire_end`)
//!
//! # Do not
//! - Join two different nets here; only items already on one net are wired.

use crate::power_port::drag_wire_end;
use crate::schematic_connections::{
    ConnectionOwner, ConnectionPoint, Drawing, SAME_SPOT, connection_points, on_polyline,
    project_onto_polyline, same_spot,
};
use crate::{DrawnWire, Id, Project};
use pcbcraft_geom::Point;
use std::collections::BTreeMap;
use std::collections::BTreeSet;

type Owner<'a> = ConnectionOwner<'a>;
type Anchor<'a> = ConnectionPoint<'a>;

fn anchors(p: &Project, paged: bool) -> Vec<Anchor<'_>> {
    connection_points(p, paged)
}

fn same(a: Point, b: Point) -> bool {
    same_spot(a, b)
}

/// One pin or power symbol that changed place.
struct Move {
    page: Id,
    new_page: Id,
    net: Option<Id>,
    from: Point,
    to: Point,
}

impl Project {
    /// Record the page of every drawn wire and label that has none yet, from
    /// where it shows now.
    ///
    /// # Rules
    /// - Does nothing in a design with only the first page.
    /// - A recorded page is kept; entries of deleted objects are dropped.
    pub fn record_schematic_pages(&mut self) {
        if self.sheets.is_empty() {
            self.schematic_pages.clear();
            return;
        }
        let mut found = vec![];
        for w in &self.drawn_wires {
            found.push((w.id, self.schematic_drawn_wire_page(w)));
        }
        for l in &self.labels {
            found.push((l.id, self.schematic_label_page(l)));
        }
        self.schematic_pages = found.into_iter().collect();
    }

    /// The recorded page of a drawn wire or label, when that page still exists.
    pub(crate) fn recorded_page(&self, object: Id) -> Option<Id> {
        self.schematic_pages
            .get(&object)
            .copied()
            .filter(|page| *page == 0 || self.sheets.iter().any(|s| s.id == *page))
    }

    /// The vertices drawn wire `id` takes when it is dragged by `delta`: an end
    /// that is connected stays put and a square leg reaches it.
    ///
    /// # Rules
    /// - An end is connected when a pin, label, port or another wire of its net
    ///   holds it. A free end moves with the wire.
    /// - `None` when there is no such wire.
    ///
    /// # Do not
    /// - Apply it to a pin to pin connection record; it has no vertices.
    pub fn dragged_wire_points(
        &self,
        id: Id,
        delta: Point,
        co_moving: &[Id],
    ) -> Option<Vec<Point>> {
        let wire = self.drawn_wires.iter().find(|w| w.id == id)?;
        let page = self.schematic_drawn_wire_page(wire);
        let (first, last) = (*wire.points.first()?, *wire.points.last()?);
        let net = wire.net;
        let drawing = Drawing::new(self);
        let held = |q: Point| {
            let Some(n) = net else {
                return false;
            };
            drawing.held(page, n, q, id, false, co_moving)
        };
        let (hold_first, hold_last) = (held(first), held(last));
        let mut points: Vec<Point> = wire
            .points
            .iter()
            .map(|q| Point::new(q.x + delta.x, q.y + delta.y))
            .collect();
        if hold_first {
            let next = *points.first()?;
            points.splice(0..0, leg(first, next));
        }
        if hold_last {
            let previous = *points.last()?;
            let mut back = leg(last, previous);
            back.reverse();
            points.extend(back);
        }
        if hold_first || hold_last {
            let others = |q: Point| {
                self.drawn_wires
                    .iter()
                    .any(|w| w.id != id && w.points.iter().any(|x| same(*x, q)))
            };
            tidy(&mut points, &others);
        }
        Some(points)
    }

    /// Carry the wiring along with every pin and power symbol that is somewhere
    /// else than it was in `before`.
    ///
    /// # Rules
    /// - See the module rules.
    /// - Only wires `before` already had are moved; a `wire.move` earlier in
    ///   the same batch is kept while held ends catch up to their pins.
    /// - `new_id` supplies ids for the wires added to keep a connection.
    ///
    /// # Do not
    /// - Call it across a project import or replace; ids may be reused there.
    pub fn follow_moved_pins(
        &mut self,
        before: &Project,
        mut new_id: impl FnMut() -> Result<Id, String>,
    ) -> Result<(), String> {
        if before.drawn_wires == self.drawn_wires
            && before.components == self.components
            && before.labels == self.labels
            && before.ports == self.ports
        {
            return Ok(());
        }
        let pin_geometry_changed = self.components != before.components
            || self.labels != before.labels
            || self.ports != before.ports;
        let drag_settled = if pin_geometry_changed {
            self.follow_moved_pins_inner(before, &mut new_id)?
        } else {
            BTreeSet::new()
        };
        if before.drawn_wires != self.drawn_wires {
            self.follow_moved_wire_vertices(before, &drag_settled);
        }
        Ok(())
    }

    fn follow_moved_pins_inner(
        &mut self,
        before: &Project,
        new_id: &mut impl FnMut() -> Result<Id, String>,
    ) -> Result<BTreeSet<Id>, String> {
        let old = anchors(before, true);
        let now = anchors(self, false);
        let owner_key = |owner: Owner<'_>| match owner {
            Owner::Pin(c, pin, unit) => (0u8, c, unit, pin.to_string()),
            Owner::Label(id) => (1, id, 0u32, String::new()),
            Owner::Port(id) => (2, id, 0, String::new()),
        };
        let now_by_owner: BTreeMap<_, usize> = now
            .iter()
            .enumerate()
            .map(|(i, a)| (owner_key(a.owner), i))
            .collect();
        let at_now = |owner: Owner<'_>| now_by_owner.get(&owner_key(owner)).map(|&i| &now[i]);
        let moves: Vec<(usize, Move)> = old
            .iter()
            .enumerate()
            .filter_map(|(i, was)| {
                let is = at_now(was.owner)?;
                let new_page = match was.owner {
                    Owner::Pin(..) | Owner::Port(_) => is.page,
                    Owner::Label(_) => was.page,
                };
                let moved = was.at.distance(is.at) > 1e-6 || was.page != new_page;
                moved.then_some((
                    i,
                    Move {
                        page: was.page,
                        new_page,
                        net: is.net,
                        from: was.at,
                        to: is.at,
                    },
                ))
            })
            .collect();
        if moves.is_empty() {
            return Ok(BTreeSet::new());
        }
        // Connections to keep by a new wire: from the moved point to what stayed.
        let mut bridges: Vec<(Id, Id, Point, Point)> = vec![];
        let mut done: Vec<(Id, Point, Id)> = vec![];
        for (i, m) in &moves {
            let Some(net) = m.net else { continue };
            if m.page != m.new_page
                || done
                    .iter()
                    .any(|(page, from, n)| *page == m.page && *n == net && same(*from, m.from))
            {
                continue;
            }
            done.push((m.page, m.from, net));
            let mover = old.get(*i).map(|a| a.owner);
            let linked = |other: Owner<'_>| {
                let (Some(Owner::Pin(mover, mover_pin, _)), Owner::Pin(c, n, _)) = (mover, other)
                else {
                    return false;
                };
                self.wires.iter().any(|w| {
                    let ends = [(w.from.component, &w.from.pin), (w.to.component, &w.to.pin)];
                    ends.iter().any(|(e, p)| *e == mover && *p == mover_pin)
                        && ends.iter().any(|(e, p)| *e == c && *p == n)
                })
            };
            let mut reached = vec![m.to];
            for other in &old {
                if other.page != m.page || !same(other.at, m.from) {
                    continue;
                }
                let Some(is) = at_now(other.owner) else {
                    continue;
                };
                if is.net != Some(net) {
                    continue;
                }
                if linked(other.owner) || reached.iter().any(|q| same(*q, is.at)) {
                    continue;
                }
                reached.push(is.at);
                bridges.push((net, m.page, m.to, is.at));
            }
        }
        let drag_settled = self.drag_wires(before, &moves);
        for (net, page, from, to) in bridges {
            let joined = self.drawn_wires.iter().any(|w| {
                let ends = [w.points.first(), w.points.last()];
                w.net == Some(net)
                    && ends.iter().any(|q| q.is_some_and(|q| same(*q, from)))
                    && ends.iter().any(|q| q.is_some_and(|q| same(*q, to)))
            });
            if joined {
                continue;
            }
            let mut points = leg(from, to);
            points.push(to);
            let id = new_id()?;
            self.drawn_wires.push(DrawnWire {
                id,
                net: Some(net),
                points,
            });
            if !self.sheets.is_empty() {
                self.schematic_pages.insert(id, page);
            }
        }
        Ok(drag_settled)
    }

    fn drag_wires(&mut self, before: &Project, moves: &[(usize, Move)]) -> BTreeSet<Id> {
        let mut settled = BTreeSet::new();
        let mut doomed: Vec<Id> = vec![];
        let mut junctions: Vec<(Id, Point)> = vec![];
        let mut repaged: Vec<(Id, Id)> = vec![];
        let mut carry_labels: Vec<(Id, Vec<Point>, Vec<Point>)> = vec![];
        for wire in &mut self.drawn_wires {
            let Some(was) = before.drawn_wires.iter().find(|w| w.id == wire.id) else {
                continue;
            };
            let batch_edited = was.points != wire.points;
            if batch_edited {
                let (Some(first), Some(last)) = (was.points.first(), was.points.last()) else {
                    continue;
                };
                let page = before.schematic_drawn_wire_page(was);
                let net = wire.net;
                let anchor_moves = |q: Point| {
                    moves.iter().any(|(_, m)| {
                        m.page == page
                            && same(m.from, q)
                            && net.zip(m.net).is_some_and(|(n, mn)| n == mn)
                    })
                };
                if !(anchor_moves(*first) || anchor_moves(*last)) {
                    continue;
                }
            }
            let (id, net) = (wire.id, wire.net);
            let page = before.schematic_drawn_wire_page(was);
            let hit = |q: Point| {
                moves.iter().map(|(_, m)| m).find(|m| {
                    m.page == page
                        && same(m.from, q)
                        && net.zip(m.net).is_some_and(|(n, mn)| n == mn)
                })
            };
            let (Some(first), Some(last)) = (was.points.first(), was.points.last()) else {
                continue;
            };
            let (start, end) = (hit(*first), hit(*last));
            // A wire changes page only when both ends do; otherwise it stays
            // and `repair_schematic_wiring` settles the end that left.
            if let Some((a, b)) = start.zip(end)
                && a.page != a.new_page
                && a.new_page == b.new_page
            {
                repaged.push((id, a.new_page));
                settled.insert(id);
                continue;
            }
            let (start, end) = (
                start.filter(|m| m.page == m.new_page),
                end.filter(|m| m.page == m.new_page),
            );
            if start.is_none() && end.is_none() {
                continue;
            }
            // A point other wiring also uses must stay a point of this wire.
            let shared = |q: Point| {
                before
                    .drawn_wires
                    .iter()
                    .any(|w| w.id != id && w.points.iter().any(|x| same(*x, q)))
                    || before
                        .labels
                        .iter()
                        .any(|l| l.kind == "junction" && same(l.position, q))
            };
            for (q, m) in [(*first, start), (*last, end)] {
                let Some(m) = m else { continue };
                for l in &before.labels {
                    if l.kind == "junction"
                        && Some(l.net) == net
                        && before.schematic_label_page(l) == page
                        && same(l.position, q)
                    {
                        junctions.push((l.id, m.to));
                    }
                }
            }
            let mut points = if batch_edited {
                wire.points.clone()
            } else {
                was.points.clone()
            };
            let together = start.zip(end).and_then(|(a, b)| {
                let d = Point::new(a.to.x - a.from.x, a.to.y - a.from.y);
                let e = Point::new(b.to.x - b.from.x, b.to.y - b.from.y);
                let inner = points.get(1..points.len().saturating_sub(1))?;
                (same(d, e) && !inner.iter().any(|q| shared(*q))).then_some(d)
            });
            if let Some(d) = together {
                if !batch_edited {
                    for q in &mut points {
                        *q = Point::new(q.x + d.x, q.y + d.y);
                    }
                } else {
                    if let Some(m) = start {
                        stretch(&mut points, true, m.to, &shared);
                    }
                    if let Some(m) = end {
                        stretch(&mut points, false, m.to, &shared);
                    }
                    tidy(&mut points, &shared);
                }
            } else {
                if let Some(m) = start {
                    stretch(&mut points, true, m.to, &shared);
                }
                if let Some(m) = end {
                    stretch(&mut points, false, m.to, &shared);
                }
                tidy(&mut points, &shared);
            }
            let closed = points
                .first()
                .zip(points.last())
                .is_some_and(|(a, b)| same(*a, *b));
            let other_wiring = |pts: &[Point]| {
                before.drawn_wires.iter().any(|w| {
                    w.id != id && w.points.iter().any(|p| pts.iter().any(|q| same(*p, *q)))
                }) || before
                    .labels
                    .iter()
                    .any(|l| l.kind == "junction" && pts.iter().any(|q| same(l.position, *q)))
            };
            if points.len() < 2 || (closed && !other_wiring(&was.points)) {
                doomed.push(id);
            } else if closed {
                wire.points = was.points.clone();
            } else {
                let before_pts = was.points.clone();
                let after_pts = points.clone();
                wire.points = after_pts.clone();
                carry_labels.push((id, before_pts, after_pts));
                settled.insert(id);
            }
        }
        for (id, before_pts, after_pts) in carry_labels {
            self.carry_labels_on_drawn_wire(id, &before_pts, &after_pts);
        }
        self.schematic_pages.extend(repaged);
        for (id, to) in junctions {
            if let Some(l) = self.labels.iter_mut().find(|l| l.id == id) {
                l.position = to;
            }
        }
        self.drawn_wires.retain(|w| !doomed.contains(&w.id));
        for id in doomed {
            self.schematic_pages.remove(&id);
            settled.insert(id);
        }
        settled
    }

    /// After a bus polyline moves, carry its label and member stubs with it.
    pub fn follow_bus_wire_drag(&mut self, bus_id: Id, before: &[Point], after: &[Point]) {
        if before == after {
            return;
        }
        let Some(bus_page) = self
            .drawn_wires
            .iter()
            .find(|w| w.id == bus_id)
            .map(|w| self.schematic_drawn_wire_page(w))
        else {
            return;
        };
        if let (Some(old_head), Some(new_head)) = (before.first().copied(), after.first().copied())
        {
            let bus_labels: Vec<Id> = self
                .labels
                .iter()
                .filter(|label| {
                    label.kind == "bus"
                        && self.schematic_label_page(label) == bus_page
                        && same(old_head, label.position)
                })
                .map(|label| label.id)
                .collect();
            for id in bus_labels {
                if let Some(label) = self.labels.iter_mut().find(|l| l.id == id) {
                    label.position = new_head;
                }
            }
        }
        let taps: Vec<(usize, Point)> = {
            let drawing = Drawing::new(self);
            let Some(bus_wire) = self.drawn_wires.iter().find(|w| w.id == bus_id) else {
                return;
            };
            let mut out = vec![];
            for (idx, wire) in self.drawn_wires.iter().enumerate() {
                if wire.id == bus_id {
                    continue;
                }
                let Some(net) = wire.net else {
                    continue;
                };
                if self.schematic_drawn_wire_page(wire) != bus_page {
                    continue;
                }
                let Some(tap) = wire.points.first().copied() else {
                    continue;
                };
                if !on_polyline(tap, before, SAME_SPOT) || !drawing.net_on_bus_wire(bus_wire, net) {
                    continue;
                }
                out.push((idx, project_onto_polyline(tap, after)));
            }
            out
        };
        for (idx, tap) in taps {
            self.drawn_wires[idx].points[0] = tap;
        }
    }

    /// Move wire ends that sat on a vertex another wire dragged away.
    fn follow_moved_wire_vertices(&mut self, before: &Project, drag_settled: &BTreeSet<Id>) {
        let wire_pages: Vec<(Id, Id, Option<Id>)> = self
            .drawn_wires
            .iter()
            .map(|w| (w.id, self.schematic_drawn_wire_page(w), w.net))
            .collect();
        let before_anchor_at = |page: Id, at: Point| -> bool {
            anchors(before, true)
                .iter()
                .any(|a| a.page == page && same(a.at, at))
        };
        let mut shifts: Vec<(Id, Option<Id>, Id, Point, Point)> = vec![];
        for w in &self.drawn_wires {
            let Some(was) = before.drawn_wires.iter().find(|x| x.id == w.id) else {
                continue;
            };
            let page = wire_pages
                .iter()
                .find(|(id, ..)| *id == w.id)
                .map(|(_, p, _)| *p)
                .unwrap_or(0);
            for (from, to) in wire_vertex_shifts(&was.points, &w.points) {
                let on_end = was.points.first().is_some_and(|p| same(*p, from))
                    || was.points.last().is_some_and(|p| same(*p, from));
                if on_end && before_anchor_at(page, from) {
                    continue;
                }
                // A vertex that still exists on another wire after a tee or split is
                // not a move; skip only when that spot is an interior vertex there.
                if w.net.is_some_and(|net| {
                    self.drawn_wires.iter().any(|other| {
                        other.id != w.id
                            && other.net == Some(net)
                            && self.schematic_drawn_wire_page(other) == page
                            && other.points.iter().enumerate().any(|(i, p)| {
                                same(*p, from) && i != 0 && i + 1 != other.points.len()
                            })
                    })
                }) {
                    continue;
                }
                shifts.push((w.id, w.net, page, from, to));
            }
        }
        let mut updates: BTreeMap<(Id, usize), Point> = BTreeMap::new();
        for (skip, skip_net, page, from, to) in shifts {
            let Some(skip_net) = skip_net else {
                continue;
            };
            for (wire_id, wire_page, wire_net) in &wire_pages {
                if *wire_id == skip || drag_settled.contains(wire_id) {
                    continue;
                }
                if *wire_page != page || *wire_net != Some(skip_net) {
                    continue;
                }
                let Some(was_wire) = before.drawn_wires.iter().find(|x| x.id == *wire_id) else {
                    continue;
                };
                for (idx, pt) in was_wire.points.iter().enumerate() {
                    if same(*pt, from) {
                        updates.insert((*wire_id, idx), to);
                    }
                }
            }
        }
        let wire_vertices: Vec<(Id, Vec<Point>)> = self
            .drawn_wires
            .iter()
            .map(|w| (w.id, w.points.clone()))
            .collect();
        let vertex_shared = |wire_id: Id, q: Point| {
            wire_vertices
                .iter()
                .any(|(id, pts)| *id != wire_id && pts.iter().any(|p| same(*p, q)))
        };
        for ((wire_id, idx), to) in updates {
            let Some(wi) = self.drawn_wires.iter().position(|w| w.id == wire_id) else {
                continue;
            };
            if idx >= self.drawn_wires[wi].points.len() {
                continue;
            }
            let shared = |q: Point| vertex_shared(wire_id, q);
            if idx == 0 {
                stretch(&mut self.drawn_wires[wi].points, true, to, &shared);
                tidy(&mut self.drawn_wires[wi].points, &shared);
            } else if idx + 1 == self.drawn_wires[wi].points.len() {
                stretch(&mut self.drawn_wires[wi].points, false, to, &shared);
                tidy(&mut self.drawn_wires[wi].points, &shared);
            } else {
                self.drawn_wires[wi].points[idx] = to;
            }
        }
        let mut label_carries: Vec<(Id, Vec<Point>, Vec<Point>)> = Vec::new();
        for w in &self.drawn_wires {
            let Some(was) = before.drawn_wires.iter().find(|x| x.id == w.id) else {
                continue;
            };
            if was.points != w.points {
                label_carries.push((w.id, was.points.clone(), w.points.clone()));
            }
        }
        for (wire_id, was_pts, after_pts) in label_carries {
            self.carry_labels_on_drawn_wire(wire_id, &was_pts, &after_pts);
        }
    }
}

/// Each vertex of `old` that is not at the same spot in `new`.
fn wire_vertex_shifts(old: &[Point], new: &[Point]) -> Vec<(Point, Point)> {
    if old.len() == new.len() {
        return old
            .iter()
            .zip(new.iter())
            .filter(|(a, b)| !same(**a, **b))
            .map(|(a, b)| (*a, *b))
            .collect();
    }
    let mut out = Vec::new();
    for (i, old_pt) in old.iter().enumerate() {
        if new.iter().any(|p| same(*p, *old_pt)) {
            continue;
        }
        if i == 0 || i + 1 == old.len() {
            continue;
        }
        let Some(new_pt) = new
            .iter()
            .filter(|p| !old.iter().any(|o| same(**p, *o)))
            .min_by(|a, b| a.distance(*old_pt).total_cmp(&b.distance(*old_pt)))
        else {
            continue;
        };
        out.push((*old_pt, *new_pt));
    }
    out
}

/// The points of a square run from `from` towards `to`, without `to` itself.
fn leg(from: Point, to: Point) -> Vec<Point> {
    let mut out = vec![from];
    if (from.x - to.x).abs() > 1e-9 && (from.y - to.y).abs() > 1e-9 {
        out.push(Point::new(to.x, from.y));
    }
    out
}

/// Move one end of a wire: slide the bend beside it when that keeps the run
/// square, and add a bend only when there is none to slide.
fn stretch(points: &mut Vec<Point>, first: bool, to: Point, shared: &dyn Fn(Point) -> bool) {
    let n = points.len();
    if n >= 3 {
        let (end, bend, beyond) = if first {
            (0, 1, 2)
        } else {
            (n - 1, n - 2, n - 3)
        };
        let (a, b, c) = (points[end], points[bend], points[beyond]);
        let flat = |p: Point, q: Point| (p.y - q.y).abs() < 1e-9;
        let upright = |p: Point, q: Point| (p.x - q.x).abs() < 1e-9;
        if !shared(b) && flat(a, b) && upright(b, c) {
            points[bend] = Point::new(b.x, to.y);
            points[end] = to;
            return;
        }
        if !shared(b) && upright(a, b) && flat(b, c) {
            points[bend] = Point::new(to.x, b.y);
            points[end] = to;
            return;
        }
    }
    drag_wire_end(points, first, to);
}

/// Drop repeated points and bends that no longer turn.
fn tidy(points: &mut Vec<Point>, shared: &dyn Fn(Point) -> bool) {
    points.dedup_by(|a, b| same(*a, *b));
    let mut i = 1;
    while i + 1 < points.len() {
        let (a, b, c) = (points[i - 1], points[i], points[i + 1]);
        let cross = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
        if cross.abs() < 1e-9 && !shared(b) {
            points.remove(i);
            points.dedup_by(|a, b| same(*a, *b));
            i = 1;
        } else {
            i += 1;
        }
    }
}
