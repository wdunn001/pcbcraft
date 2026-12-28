//! Keeping the drawing and the netlist in step when an edit takes away what a
//! wire or pin stood on, or adds connected parts with no wiring (#1079).
//!
//! # Rules
//! - A wire end that was joined and no longer is, is cut back to the next joined
//!   vertex; a wire with nothing left is removed.
//! - After a delete, a pin the drawing no longer shows connected leaves its net.
//! - After a paste, a duplicate, a change of page, or a named `net.disconnect`,
//!   such a pin keeps its net and gets a label or power symbol of that net on it.
//! - A pasted wire with a loose end loses its net and is plain drawing.
//! - What was already broken before the edit is left for Findings to report.
//!
//! # Dependencies
//! - crates/doc/src/schematic_connections.rs (`Drawing`)
//! - crates/engine/src/follow.rs (calls this once per edit)
//!
//! # Do not
//! - Move a pin from one net to another here.

use crate::schematic_connections::{
    Drawing, SAME_SPOT, on_polyline, pin_spots, project_onto_polyline, same_spot,
};
use crate::{Id, Label, Project};
use pcbcraft_geom::Point;
use std::collections::BTreeSet;

/// What the edit did, which decides how an unjoined pin is settled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WiringRepair {
    /// Objects were deleted: the netlist follows the drawing.
    Deleted,
    /// Parts were copied in or changed page: the drawing follows the netlist.
    Added,
}

/// A netted pin as component, pin number, net, page and every spot it is drawn
/// at, home unit first.
type NettedPin = (Id, String, Id, Id, Vec<Point>);

fn distance_along_wire_from_first(points: &[Point], at: Point) -> f64 {
    let mut dist = 0.0;
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if on_polyline(at, &[a, b], SAME_SPOT) {
            return dist + a.distance(project_onto_polyline(at, &[a, b]));
        }
        dist += a.distance(b);
    }
    f64::INFINITY
}

fn logical_anchors_on_wire(
    project: &Project,
    page: Id,
    net: Id,
    wire_id: Id,
    points: &[Point],
) -> Vec<Point> {
    let mut out = vec![];
    for l in &project.labels {
        if l.kind == "bus" {
            continue;
        }
        if l.net != net || project.schematic_label_page(l) != page {
            continue;
        }
        if on_polyline(l.position, points, SAME_SPOT) {
            if !out.iter().any(|a| same_spot(*a, l.position)) {
                out.push(l.position);
            }
        }
    }
    for p in &project.ports {
        if p.net != net || p.sheet != page {
            continue;
        }
        if on_polyline(p.position, points, SAME_SPOT)
            && !out.iter().any(|a| same_spot(*a, p.position))
        {
            out.push(p.position);
        }
    }
    for pt in points {
        let shared = project.drawn_wires.iter().any(|w| {
            w.id != wire_id
                && w.net == Some(net)
                && project.schematic_drawn_wire_page(w) == page
                && w.points.iter().any(|q| same_spot(*q, *pt))
        });
        if shared && !out.iter().any(|a| same_spot(*a, *pt)) {
            out.push(*pt);
        }
    }
    out
}

fn logical_anchor_to_retain(
    project: &Project,
    page: Id,
    net: Id,
    wire_id: Id,
    points: &[Point],
    loose_first: bool,
) -> Option<Point> {
    let Some(first) = points.first() else {
        return None;
    };
    let Some(last) = points.last() else {
        return None;
    };
    let mut anchors = logical_anchors_on_wire(project, page, net, wire_id, points);
    if loose_first {
        anchors.retain(|a| !same_spot(*a, *first));
        anchors.into_iter().min_by(|a, b| {
            distance_along_wire_from_first(points, *a)
                .total_cmp(&distance_along_wire_from_first(points, *b))
        })
    } else {
        anchors.retain(|a| !same_spot(*a, *last));
        anchors.into_iter().max_by(|a, b| {
            distance_along_wire_from_first(points, *a)
                .total_cmp(&distance_along_wire_from_first(points, *b))
        })
    }
}

fn trim_wire_from_start_to_anchor(points: &mut Vec<Point>, anchor: Point) {
    if points.len() < 2 {
        return;
    }
    if let Some(idx) = points.iter().position(|p| same_spot(*p, anchor)) {
        points.truncate(idx + 1);
        return;
    }
    let mut out = vec![points[0]];
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if !same_spot(*out.last().unwrap_or(&a), a) {
            out.push(a);
        }
        if on_polyline(anchor, &[a, b], SAME_SPOT) {
            let proj = project_onto_polyline(anchor, &[a, b]);
            if !out.iter().any(|p| same_spot(*p, proj)) {
                out.push(proj);
            }
            *points = out;
            return;
        }
        out.push(b);
    }
}

fn trim_loose_first_end(points: &mut Vec<Point>, anchor: Point) {
    points.reverse();
    trim_wire_from_start_to_anchor(points, anchor);
    points.reverse();
}

fn netted_pins(p: &Project) -> Vec<NettedPin> {
    let mut out = vec![];
    for c in &p.components {
        for pin in &c.pins {
            if let Some(net) = pin.net {
                let spots: Vec<Point> = pin_spots(c, pin).into_iter().map(|(_, at)| at).collect();
                if !spots.is_empty() {
                    out.push((c.id, pin.number.clone(), net, c.sheet, spots));
                }
            }
        }
    }
    out
}

impl Project {
    /// Settle the wiring after an edit that removed or added objects.
    ///
    /// # Rules
    /// - See the module rules. `before` is the design the edit started from.
    /// - `new_id` supplies ids for added labels.
    pub fn repair_schematic_wiring(
        &mut self,
        before: &Project,
        repair: WiringRepair,
        mut new_id: impl FnMut() -> Result<Id, String>,
    ) -> Result<(), String> {
        self.cut_back_orphaned_wires(before);
        if repair == WiringRepair::Added {
            self.unbind_loose_new_wires(before);
        }
        let was: BTreeSet<(Id, String, Id)> = {
            let drawing = Drawing::new(before);
            netted_pins(before)
                .into_iter()
                .filter(|(c, n, net, page, spots)| {
                    spots
                        .iter()
                        .any(|at| drawing.pin_joined(*page, *net, *at, *c, n))
                })
                .map(|(c, n, net, ..)| (c, n, net))
                .collect()
        };
        let old_parts: BTreeSet<Id> = before.components.iter().map(|c| c.id).collect();
        let unjoined: Vec<NettedPin> = {
            let drawing = Drawing::new(self);
            netted_pins(self)
                .into_iter()
                .filter(|(c, n, net, page, spots)| {
                    let fresh = repair == WiringRepair::Added && !old_parts.contains(c);
                    (fresh || was.contains(&(*c, n.clone(), *net)))
                        && !spots
                            .iter()
                            .any(|at| drawing.pin_joined(*page, *net, *at, *c, n))
                })
                .collect()
        };
        // Stacked pins need one label between them.
        let mut labelled: Vec<(Id, Id, Point)> = vec![];
        for (component, number, net, page, spots) in unjoined {
            let Some(&at) = spots.first() else {
                continue;
            };
            match repair {
                WiringRepair::Deleted => self.release_pin(component, &number),
                WiringRepair::Added => {
                    if labelled
                        .iter()
                        .any(|(n, p, q)| *n == net && *p == page && same_spot(*q, at))
                    {
                        continue;
                    }
                    labelled.push((net, page, at));
                    let id = new_id()?;
                    let power = self
                        .labels
                        .iter()
                        .find(|l| l.net == net && l.kind == "power")
                        .map(|l| l.style.clone());
                    self.labels.push(Label {
                        id,
                        kind: if power.is_some() { "power" } else { "label" }.into(),
                        net,
                        position: at,
                        rotation: 0.0,
                        text: String::new(),
                        style: power.unwrap_or_default(),
                    });
                    if !self.sheets.is_empty() {
                        self.schematic_pages.insert(id, page);
                    }
                }
            }
        }
        self.drop_stray_dots();
        Ok(())
    }

    /// Remove junction dots left on no vertex of a wire of their net. The design
    /// the edit started from had none, so each one is left over from the repair
    /// or the delete, and would make the whole edit invalid.
    fn drop_stray_dots(&mut self) {
        let wires = &self.drawn_wires;
        let pages = &mut self.schematic_pages;
        self.labels.retain(|l| {
            let kept = l.kind != "junction"
                || wires
                    .iter()
                    .any(|w| w.net == Some(l.net) && w.points.contains(&l.position));
            if !kept {
                pages.remove(&l.id);
            }
            kept
        });
    }

    fn release_pin(&mut self, component: Id, number: &str) {
        for c in self.components.iter_mut().filter(|c| c.id == component) {
            for pin in c.pins.iter_mut().filter(|p| p.number == number) {
                pin.net = None;
            }
        }
        for f in self
            .board
            .footprints
            .iter_mut()
            .filter(|f| f.component == component)
        {
            for pad in f.pads.iter_mut().filter(|p| p.number == number) {
                pad.net = None;
            }
        }
    }

    fn cut_back_orphaned_wires(&mut self, before: &Project) {
        // Which ends of which wires were joined before the edit.
        let joined: Vec<(Id, bool, bool)> = {
            let drawing = Drawing::new(before);
            before
                .drawn_wires
                .iter()
                .enumerate()
                .filter_map(|(i, w)| {
                    let (net, page) = (w.net?, drawing.wire_page(i));
                    let held = |q: Option<&Point>| {
                        q.is_some_and(|q| drawing.held(page, net, *q, w.id, false, &[]))
                    };
                    Some((w.id, held(w.points.first()), held(w.points.last())))
                })
                .collect()
        };
        loop {
            let cut = {
                let drawing = Drawing::new(self);
                self.drawn_wires.iter().enumerate().find_map(|(i, w)| {
                    let net = w.net?;
                    let (_, first, last) = joined.iter().find(|(id, ..)| *id == w.id)?;
                    let loose = |q: Option<&Point>| {
                        q.is_some_and(|q| {
                            !drawing.held(drawing.wire_page(i), net, *q, w.id, false, &[])
                        })
                    };
                    if *first && loose(w.points.first()) {
                        Some((i, true))
                    } else if *last && loose(w.points.last()) {
                        Some((i, false))
                    } else {
                        None
                    }
                })
            };
            let Some((index, first)) = cut else {
                break;
            };
            let (page, net, wire_id) = {
                let drawing = Drawing::new(self);
                let w = &self.drawn_wires[index];
                let net = w.net.unwrap_or(0);
                (drawing.wire_page(index), net, w.id)
            };
            let points = self.drawn_wires[index].points.clone();
            if let Some(anchor) = logical_anchor_to_retain(self, page, net, wire_id, &points, first)
            {
                let Some(wire) = self.drawn_wires.get_mut(index) else {
                    break;
                };
                if first {
                    trim_loose_first_end(&mut wire.points, anchor);
                } else {
                    trim_wire_from_start_to_anchor(&mut wire.points, anchor);
                }
                if wire.points.len() < 2 {
                    self.schematic_pages.remove(&wire_id);
                    self.drawn_wires.remove(index);
                }
                continue;
            }
            let Some(wire) = self.drawn_wires.get_mut(index) else {
                break;
            };
            if first && !wire.points.is_empty() {
                wire.points.remove(0);
            } else {
                wire.points.pop();
            }
            if wire.points.len() < 2 {
                self.schematic_pages.remove(&wire.id);
                self.drawn_wires.remove(index);
            }
        }
    }

    fn unbind_loose_new_wires(&mut self, before: &Project) {
        let old: BTreeSet<Id> = before.drawn_wires.iter().map(|w| w.id).collect();
        loop {
            let loose: Vec<Id> = {
                let drawing = Drawing::new(self);
                self.drawn_wires
                    .iter()
                    .enumerate()
                    .filter(|(_, w)| !old.contains(&w.id))
                    .filter_map(|(i, w)| {
                        let net = w.net?;
                        [w.points.first(), w.points.last()]
                            .into_iter()
                            .flatten()
                            .any(|q| !drawing.held(drawing.wire_page(i), net, *q, w.id, true, &[]))
                            .then_some(w.id)
                    })
                    .collect()
            };
            if loose.is_empty() {
                break;
            }
            for wire in self
                .drawn_wires
                .iter_mut()
                .filter(|w| loose.contains(&w.id))
            {
                wire.net = None;
            }
        }
    }
}
