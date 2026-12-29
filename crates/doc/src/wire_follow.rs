//! Keeping drawn schematic wiring attached when parts and symbols move, and
//! keeping each wire and label on the page it was drawn on.
//!
//! A drawn wire reaches a pin only by ending on the pin's point, so a part that
//! moves alone leaves its wire behind. The engine runs one pass after an edit
//! that compares where every connection point was with where it is now.
//!
//! # Rules
//! - A wire that ended on a moved pin, label or port of its net ends on it
//!   again. A square run stays square, and the whole wire slides when both
//!   ends move the same way.
//! - A label, port or other pin that sat on a moved point on the same net and
//!   stayed behind is joined to it by a new wire.
//! - A wire that shrinks to nothing is removed.
//! - A wire or label keeps its page; it is not worked out again from whichever
//!   pin happens to be nearest after a move.
//!
//! # Dependencies
//! - crates/engine/src/follow.rs (calls this once per edit)
//! - crates/doc/src/power_port.rs (`drag_wire_end`)
//!
//! # Do not
//! - Join two different nets here; only items already on one net are wired.

use crate::power_port::drag_wire_end;
use crate::{DrawnWire, Id, Project};
use pcbcraft_geom::Point;
use std::collections::BTreeMap;

fn same(a: Point, b: Point) -> bool {
    a.distance(b) < 0.05
}

/// A pin of one unit, a label or a port.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Owner<'a> {
    Pin(Id, &'a str, u32),
    Label(Id),
    Port(Id),
}

/// One spot a wire may end on.
struct Anchor<'a> {
    owner: Owner<'a>,
    page: Id,
    net: Option<Id>,
    at: Point,
}

/// Every pin, label and port. `paged` works out each label's page, which needs
/// a search through the design.
fn anchors(p: &Project, paged: bool) -> Vec<Anchor<'_>> {
    let mut out = vec![];
    for c in &p.components {
        for pin in &c.pins {
            let mut units = vec![pin.unit];
            units.extend(pin.appearances.iter().map(|a| a.unit));
            units.sort_unstable();
            units.dedup();
            for unit in units {
                if let Some(at) = c.pin_world_position(&pin.number, Some(unit)) {
                    out.push(Anchor {
                        owner: Owner::Pin(c.id, &pin.number, unit),
                        page: c.sheet,
                        net: pin.net,
                        at,
                    });
                }
            }
        }
    }
    for l in &p.labels {
        if l.kind != "junction" && l.kind != "bus" {
            out.push(Anchor {
                owner: Owner::Label(l.id),
                page: if paged { p.schematic_label_page(l) } else { 0 },
                net: Some(l.net),
                at: l.position,
            });
        }
    }
    for q in &p.ports {
        out.push(Anchor {
            owner: Owner::Port(q.id),
            page: q.sheet,
            net: Some(q.net),
            at: q.position,
        });
    }
    out
}

/// One pin, label or port that changed place on its page.
struct Move<'a> {
    owner: Owner<'a>,
    page: Id,
    net: Option<Id>,
    from: Point,
    to: Point,
}

impl Project {
    /// Record the page of every drawn wire and label from where it shows now.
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

    /// Carry the drawn wiring along with every pin, label and port that is
    /// somewhere else than it was in `before`.
    ///
    /// # Rules
    /// - See the module rules.
    /// - Only wires `before` already had are moved, and only ends that are still
    ///   where `before` had them.
    /// - `new_id` supplies ids for the wires added to keep a connection.
    ///
    /// # Do not
    /// - Call it across a project import or replace; ids may be reused there.
    pub fn follow_moved_pins(
        &mut self,
        before: &Project,
        mut new_id: impl FnMut() -> Result<Id, String>,
    ) -> Result<(), String> {
        if before.components == self.components
            && before.labels == self.labels
            && before.ports == self.ports
        {
            return Ok(());
        }
        let old = anchors(before, true);
        let now: BTreeMap<Owner, (Id, Option<Id>, Point)> = anchors(self, false)
            .into_iter()
            .map(|a| (a.owner, (a.page, a.net, a.at)))
            .collect();
        let moves: Vec<Move> = old
            .iter()
            .filter_map(|was| {
                let &(page, net, at) = now.get(&was.owner)?;
                let stayed_on_page = matches!(was.owner, Owner::Label(_)) || page == was.page;
                (stayed_on_page && was.at.distance(at) > 1e-6).then_some(Move {
                    owner: was.owner,
                    page: was.page,
                    net,
                    from: was.at,
                    to: at,
                })
            })
            .collect();
        if moves.is_empty() {
            return Ok(());
        }
        // Connections to keep by a new wire: from the moved point to what stayed.
        let mut bridges: Vec<(Id, Id, Point, Point)> = vec![];
        let mut done: Vec<(Id, Id, Point)> = vec![];
        for m in &moves {
            let Some(net) = m.net else { continue };
            if done
                .iter()
                .any(|(page, n, from)| *page == m.page && *n == net && same(*from, m.from))
            {
                continue;
            }
            done.push((m.page, net, m.from));
            // Pins joined by a pin to pin record are drawn by that record.
            let linked = |other: Owner| {
                let (Owner::Pin(a, a_pin, _), Owner::Pin(b, b_pin, _)) = (m.owner, other) else {
                    return false;
                };
                self.wires.iter().any(|w| {
                    let ends = [(w.from.component, &w.from.pin), (w.to.component, &w.to.pin)];
                    ends.iter().any(|(c, p)| *c == a && *p == a_pin)
                        && ends.iter().any(|(c, p)| *c == b && *p == b_pin)
                })
            };
            let mut reached = vec![m.to];
            for other in &old {
                if other.page != m.page || !same(other.at, m.from) || linked(other.owner) {
                    continue;
                }
                let Some(&(_, other_net, at)) = now.get(&other.owner) else {
                    continue;
                };
                if other_net != Some(net) || reached.iter().any(|q| same(*q, at)) {
                    continue;
                }
                reached.push(at);
                bridges.push((net, m.page, m.to, at));
            }
        }
        self.keep_schematic_pages(before);
        self.drag_wires(before, &moves);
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
            let mut points = vec![from];
            if (from.x - to.x).abs() > 1e-9 && (from.y - to.y).abs() > 1e-9 {
                points.push(Point::new(to.x, from.y));
            }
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
        Ok(())
    }

    /// Record the page each wire and label of `before` showed on, where none is
    /// recorded yet, so a move cannot change it. A design with one page needs none.
    fn keep_schematic_pages(&mut self, before: &Project) {
        if self.sheets.is_empty() {
            return;
        }
        for w in &before.drawn_wires {
            self.schematic_pages
                .entry(w.id)
                .or_insert_with(|| before.schematic_drawn_wire_page(w));
        }
        for l in &before.labels {
            self.schematic_pages
                .entry(l.id)
                .or_insert_with(|| before.schematic_label_page(l));
        }
    }

    fn drag_wires(&mut self, before: &Project, moves: &[Move]) {
        let mut doomed: Vec<Id> = vec![];
        let mut junctions: Vec<(Id, Point)> = vec![];
        for wire in &mut self.drawn_wires {
            let Some(was) = before.drawn_wires.iter().find(|w| w.id == wire.id) else {
                continue;
            };
            let (id, net) = (wire.id, wire.net);
            let page = before.schematic_drawn_wire_page(was);
            let hit = |was_end: Option<&Point>, is_end: Option<&Point>| {
                let (was_end, is_end) = (*was_end?, *is_end?);
                moves.iter().find(|m| {
                    m.page == page
                        && same(m.from, was_end)
                        && same(was_end, is_end)
                        && net.zip(m.net).is_some_and(|(a, b)| a == b)
                })
            };
            let start = hit(was.points.first(), wire.points.first());
            let end = hit(was.points.last(), wire.points.last());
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
            for m in [start, end].into_iter().flatten() {
                for l in &before.labels {
                    if l.kind == "junction"
                        && Some(l.net) == net
                        && before.schematic_label_page(l) == page
                        && same(l.position, m.from)
                    {
                        junctions.push((l.id, m.to));
                    }
                }
            }
            let mut points = wire.points.clone();
            let together = start.zip(end).and_then(|(a, b)| {
                let d = Point::new(a.to.x - a.from.x, a.to.y - a.from.y);
                let e = Point::new(b.to.x - b.from.x, b.to.y - b.from.y);
                let inner = points.get(1..points.len().saturating_sub(1))?;
                (same(d, e) && points == was.points && !inner.iter().any(|q| shared(*q)))
                    .then_some(d)
            });
            if let Some(d) = together {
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
            let closed = points
                .first()
                .zip(points.last())
                .is_some_and(|(a, b)| same(*a, *b));
            let branched = was.points.iter().any(|q| shared(*q));
            if points.len() < 2 || (closed && !branched) {
                doomed.push(id);
            } else if !closed {
                wire.points = points;
            }
        }
        for (id, to) in junctions {
            if let Some(l) = self.labels.iter_mut().find(|l| l.id == id) {
                l.position = to;
            }
        }
        self.drawn_wires.retain(|w| !doomed.contains(&w.id));
        for id in doomed {
            self.schematic_pages.remove(&id);
        }
    }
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
