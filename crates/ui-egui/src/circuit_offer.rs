//! The parts a datasheet circuit asks for, offered while its chip is being placed: which ones,
//! from which inputs, and how each size is worked out.
//!
//! # Rules
//! - Required parts start ticked, recommended ones do not. The person can change every tick.
//! - Each row shows its size, its datasheet page and, in its tooltip, the formula.
//! - Inputs are the person's own numbers; a size that does not work out blocks placing.
//!
//! # Dependencies
//! - crates/library/src/circuit.rs
//! - crates/engine/src/circuit.rs (places the parts)
//! - crates/ui-egui/src/distributor_place.rs
use crate::a11y::Named;
use crate::t;
use eframe::egui;
use pcbcraft_doc::Id;
use pcbcraft_library::circuit::{Circuit, Inputs, rating};
use serde_json::{Value, json};
use std::collections::BTreeSet;

/// The person's choices for one circuit.
#[derive(Clone, Debug)]
pub(crate) struct Offer {
    circuit: Circuit,
    pub(crate) typed: Inputs,
    pub(crate) picked: BTreeSet<String>,
}

impl Offer {
    /// The offer for a part, `None` when its circuit has nothing to place.
    pub(crate) fn new(circuit: Option<&Circuit>) -> Option<Self> {
        let circuit = circuit.filter(|c| !c.parts.is_empty())?.clone();
        Some(Self {
            typed: circuit
                .inputs
                .iter()
                .map(|i| (i.id.clone(), i.value))
                .collect(),
            picked: circuit
                .parts
                .iter()
                .filter(|p| p.required)
                .map(|p| p.id.clone())
                .collect(),
            circuit,
        })
    }

    /// True when the row for a position with this name is shown by the offer.
    pub(crate) fn covers(&self, role: &str) -> bool {
        self.circuit.parts.iter().any(|p| p.label == role)
    }

    /// Why the ticked parts cannot be sized, when they cannot.
    pub(crate) fn trouble(&self) -> Option<String> {
        if self.picked.is_empty() {
            return None;
        }
        self.circuit.sizes(&self.typed).err()
    }

    /// Parameters of `library.add_circuit` for the placed chip, `None` when nothing is ticked.
    pub(crate) fn params(&self, chip: Id) -> Option<Value> {
        (!self.picked.is_empty())
            .then(|| json!({"component": chip, "inputs": self.typed, "parts": self.picked}))
    }

    /// The rows of the offer.
    pub(crate) fn ui(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.0);
        ui.label(t!("library.circuit.title"))
            .on_hover_text(t!("library.circuit.title.tip"));
        for input in &self.circuit.inputs {
            let value = self.typed.entry(input.id.clone()).or_insert(input.value);
            let speed = (*value / 100.0).max(1e-6);
            ui.horizontal(|ui| {
                ui.add(
                    egui::DragValue::new(value)
                        .range(1e-6..=1e6)
                        .speed(speed)
                        .max_decimals(6)
                        .suffix(format!(" {}", input.unit)),
                )
                .named(&input.label)
                .on_hover_text(match input.page {
                    Some(page) => t!("library.circuit.input.page", page = page),
                    None => t!("library.circuit.input.tip"),
                });
                ui.label(&input.label);
            });
        }
        let sizes = self.circuit.sizes(&self.typed);
        for (at, part) in self.circuit.parts.iter().enumerate() {
            let mut on = self.picked.contains(&part.id);
            let size = match sizes.as_ref().ok().and_then(|s| s.get(at)) {
                Some(size) => {
                    let value = part.kind.shown(size.value);
                    match size.power {
                        Some(heat) => format!("{value}, {} W", rating(heat)),
                        None => value,
                    }
                }
                None => "?".to_owned(),
            };
            let label = if part.required {
                t!(
                    "library.circuit.required",
                    part = part.label,
                    size = size,
                    page = part.page
                )
            } else {
                t!(
                    "library.circuit.recommended",
                    part = part.label,
                    size = size,
                    page = part.page
                )
            };
            let changed = ui
                .checkbox(&mut on, label)
                .named(&t!("library.circuit.add", part = part.label))
                .on_hover_text(t!(
                    "library.circuit.formula",
                    from = part.from,
                    to = part.to,
                    formula = part.value
                ))
                .changed();
            if changed && on {
                self.picked.insert(part.id.clone());
            } else if changed {
                self.picked.remove(&part.id);
            }
        }
    }
}
