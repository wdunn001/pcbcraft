//! Keeping the drawing and the netlist in step when an edit takes away what a
//! wire or pin stood on, or adds connected parts with no wiring (#1079).
//!
//! # Rules
//! - A wire end that was joined and no longer is, is cut back to the next joined
//!   vertex; a wire with nothing left is removed.
//! - After a delete, a pin the drawing no longer shows connected leaves its net.
//! - After a paste, a duplicate, a change of page or a netlist edit, such a pin
//!   keeps its net and gets a label or power symbol of that net on it.
//! - A pasted wire with a loose end loses its net and is plain drawing.
//! - What was already broken before the edit is left for Findings to report.
//!
//! # Dependencies
//! - crates/doc/src/schematic_connections.rs (`Drawing`)
//! - crates/engine/src/follow.rs (calls this once per edit)
//!
//! # Do not
//! - Move a pin from one net to another here.

use crate::schematic_connections::{Drawing, same_spot};
use crate::{DrawnWire, Id, Label, Project};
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

/// A netted pin as component, pin number, net, page and spot.
type NettedPin = (Id, String, Id, Id, Point);

fn netted_pins(p: &Project) -> Vec<NettedPin> {
    let mut out = vec![];
    for c in &p.components {
        for pin in &c.pins {
            if let Some(net) = pin.net
                && let Some(at) = c.pin_world_position(&pin.number, Some(pin.unit))
            {
                out.push((c.id, pin.number.clone(), net, c.sheet, at));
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
        let netted: BTreeSet<(Id, String, Id)> = netted_pins(before)
            .into_iter()
            .map(|(c, n, net, ..)| (c, n, net))
            .collect();
        let was: BTreeSet<(Id, String, Id)> = {
            let drawing = Drawing::new(before);
            netted_pins(before)
                .into_iter()
                .filter(|(c, n, net, page, at)| drawing.pin_joined(*page, *net, *at, *c, n))
                .map(|(c, n, net, ..)| (c, n, net))
                .collect()
        };
        let unjoined: Vec<NettedPin> = {
            let drawing = Drawing::new(self);
            netted_pins(self)
                .into_iter()
                .filter(|(c, n, net, page, at)| {
                    let pin = (*c, n.clone(), *net);
                    // On a new part, or newly put on this net by the edit.
                    let fresh = repair == WiringRepair::Added && !netted.contains(&pin);
                    (fresh || was.contains(&pin)) && !drawing.pin_joined(*page, *net, *at, *c, n)
                })
                .collect()
        };
        // Stacked pins need one label between them.
        let mut labelled: Vec<(Id, Id, Point)> = vec![];
        for (component, number, net, page, at) in unjoined {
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
        Ok(())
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
                        q.is_some_and(|q| drawing.held(page, net, *q, w.id, false))
                    };
                    Some((w.id, held(w.points.first()), held(w.points.last())))
                })
                .collect()
        };
        let mut dropped: Vec<DrawnWire> = vec![];
        loop {
            let cut = {
                let drawing = Drawing::new(self);
                self.drawn_wires.iter().enumerate().find_map(|(i, w)| {
                    let net = w.net?;
                    let (_, first, last) = joined.iter().find(|(id, ..)| *id == w.id)?;
                    let loose = |q: Option<&Point>| {
                        q.is_some_and(|q| !drawing.held(drawing.wire_page(i), net, *q, w.id, false))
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
            let Some(wire) = self.drawn_wires.get_mut(index) else {
                break;
            };
            let whole = wire.clone();
            if first && !wire.points.is_empty() {
                wire.points.remove(0);
            } else {
                wire.points.pop();
            }
            if wire.points.len() < 2 {
                self.schematic_pages.remove(&wire.id);
                self.drawn_wires.remove(index);
                dropped.push(whole);
            }
        }
        // A dot whose wires are all gone marks nothing.
        let wires = &self.drawn_wires;
        let on = |w: &DrawnWire, q: Point| w.points.iter().any(|x| same_spot(*x, q));
        self.labels.retain(|l| {
            l.kind != "junction"
                || wires.iter().any(|w| on(w, l.position))
                || !dropped.iter().any(|w| on(w, l.position))
        });
    }

    fn unbind_loose_new_wires(&mut self, before: &Project) {
        let old: BTreeSet<Id> = before.drawn_wires.iter().map(|w| w.id).collect();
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
                        .any(|q| !drawing.held(drawing.wire_page(i), net, *q, w.id, true))
                        .then_some(w.id)
                })
                .collect()
        };
        for wire in self
            .drawn_wires
            .iter_mut()
            .filter(|w| loose.contains(&w.id))
        {
            wire.net = None;
        }
    }
}
