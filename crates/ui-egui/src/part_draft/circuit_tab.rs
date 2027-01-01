//! The Circuit tab of the datasheet window: the parts the datasheet asks for around the chip,
//! how each is sized, and the layout rules that go with them.
//!
//! # Rules
//! - Every value the person changes stops counting as read from the page.
//! - A circuit can be left out; the part is then saved without one.
//!
//! # Dependencies
//! - crates/library/src/circuit.rs
//! - crates/ui-egui/src/part_draft.rs
use super::{Ask, Open, confirm_cell, page_cell};
use crate::a11y::Named;
use crate::t;
use crate::targets::text_field;
use crate::ui_kit::button::{Size, secondary_button};
use crate::ui_kit::select::select;
use eframe::egui;
use pcbcraft_library::circuit::{
    Circuit, Fit, Inputs, LayoutRule, MAX_SUPPORT, Support, SupportKind, rating,
};
use pcbcraft_library::part_draft::Issue;

const KINDS: [SupportKind; 3] = [
    SupportKind::Resistor,
    SupportKind::Capacitor,
    SupportKind::Inductor,
];

fn kind_text(kind: SupportKind) -> String {
    match kind {
        SupportKind::Resistor => t!("part_draft.circuit.resistor"),
        SupportKind::Capacitor => t!("part_draft.circuit.capacitor"),
        SupportKind::Inductor => t!("part_draft.circuit.inductor"),
    }
}

fn rule_text(rule: &LayoutRule) -> (String, u32) {
    match rule {
        LayoutRule::Near {
            part,
            pin,
            max_mm,
            page,
        } => (
            t!(
                "part_draft.circuit.near",
                part = part,
                pin = pin,
                size = max_mm
            ),
            *page,
        ),
        LayoutRule::Kelvin {
            part,
            pins: [a, b],
            page,
        } => (
            t!("part_draft.circuit.kelvin", part = part, a = a, b = b),
            *page,
        ),
        LayoutRule::Matched {
            pins: [a, b],
            max_mm,
            page,
            ..
        } => (
            t!("part_draft.circuit.matched", a = a, b = b, size = max_mm),
            *page,
        ),
        LayoutRule::KeepClear { min, max, page } => (
            t!(
                "part_draft.circuit.keep_clear",
                x1 = min[0],
                y1 = min[1],
                x2 = max[0],
                y2 = max[1]
            ),
            *page,
        ),
    }
}

/// Take row `at` out of the circuit, with the layout rules that need it.
fn remove(circuit: &mut Circuit, at: usize) {
    if at >= circuit.parts.len() {
        return;
    }
    let gone = circuit.parts.remove(at).id;
    circuit.layout.retain(|rule| match rule {
        LayoutRule::Near { part, .. }
        | LayoutRule::Kelvin { part, .. }
        | LayoutRule::Matched { part, .. } => *part != gone,
        LayoutRule::KeepClear { .. } => true,
    });
}

impl Open {
    pub(super) fn circuit_ui(&mut self, ui: &mut egui::Ui, issues: &[Issue], ask: &mut Ask) {
        ui.add(egui::Label::new(t!("part_draft.circuit.hint")).wrap());
        if let Some(circuit) = &mut self.draft.circuit {
            let seen = &mut self.draft.circuit_seen;
            for input in &mut circuit.inputs {
                ui.horizontal(|ui| {
                    let speed = (input.value.abs() / 100.0).max(1e-6);
                    let changed = ui
                        .add(
                            egui::DragValue::new(&mut input.value)
                                .speed(speed)
                                .max_decimals(6)
                                .suffix(format!(" {}", input.unit)),
                        )
                        .named(&input.label)
                        .on_hover_text(t!("part_draft.circuit.input.tip"))
                        .changed();
                    ui.label(&input.label);
                    if changed {
                        // It is the person's own number now.
                        input.page = None;
                    }
                    let words = vec![input.value.to_string()];
                    page_cell(ui, &mut input.page, &input.label, words, ask);
                });
            }
            let sizes = circuit.sizes(&Inputs::new()).unwrap_or_default();
            let mut gone = None;
            for (row, part) in circuit.parts.iter_mut().enumerate() {
                ui.separator();
                let what = t!("part_draft.circuit.part", number = row + 1);
                let mut changed = false;
                ui.horizontal_wrapped(|ui| {
                    changed |= ui
                        .add(text_field(&mut part.label).desired_width(170.0))
                        .named(&t!("part_draft.circuit.label", number = row + 1))
                        .on_hover_text(t!("part_draft.circuit.label.tip"))
                        .changed();
                    let kinds: Vec<String> = KINDS.iter().map(|k| kind_text(*k)).collect();
                    let labels: Vec<&str> = kinds.iter().map(String::as_str).collect();
                    let mut at = KINDS.iter().position(|k| *k == part.kind).unwrap_or(0);
                    select(
                        ui,
                        ("part-draft-support", row),
                        &mut at,
                        &labels,
                        &t!("part_draft.circuit.kind", number = row + 1),
                        &t!("part_draft.circuit.kind.tip"),
                        110.0,
                    );
                    if let Some(kind) = KINDS.get(at) {
                        part.kind = *kind;
                    }
                    ui.checkbox(&mut part.required, t!("part_draft.circuit.needed"))
                        .named(&t!("part_draft.circuit.needed_of", number = row + 1))
                        .on_hover_text(t!("part_draft.circuit.needed.tip"));
                    let away = t!("part_draft.circuit.remove", number = row + 1);
                    if ui
                        .add(
                            egui::Button::new("\u{d7}")
                                .min_size(egui::Vec2::splat(crate::targets::MIN_TARGET)),
                        )
                        .named(&away)
                        .on_hover_text(&away)
                        .clicked()
                    {
                        gone = Some(row);
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    for (text, width, name, tip) in [
                        (
                            &mut part.from,
                            60.0,
                            t!("part_draft.circuit.from", number = row + 1),
                            t!("part_draft.circuit.end.tip"),
                        ),
                        (
                            &mut part.to,
                            60.0,
                            t!("part_draft.circuit.to", number = row + 1),
                            t!("part_draft.circuit.end.tip"),
                        ),
                        (
                            &mut part.value,
                            200.0,
                            t!("part_draft.circuit.value", number = row + 1),
                            t!("part_draft.circuit.value.tip"),
                        ),
                    ] {
                        changed |= ui
                            .add(text_field(text).desired_width(width))
                            .named(&name)
                            .on_hover_text(tip)
                            .changed();
                    }
                    let mut page = Some(part.page).filter(|p| *p > 0);
                    changed |= page_cell(ui, &mut page, &what, vec![part.quote.clone()], ask);
                    part.page = page.unwrap_or(0);
                    if changed {
                        seen.remove(&part.id);
                    }
                    let mut confirmed = seen.contains(&part.id);
                    let unseen = issues
                        .iter()
                        .any(|i| i.code == "not_on_page" && i.support.as_ref() == Some(&part.id));
                    if confirm_cell(ui, &mut confirmed, unseen, &what) {
                        if confirmed {
                            seen.insert(part.id.clone());
                        } else {
                            seen.remove(&part.id);
                        }
                    }
                });
                if let Some(size) = sizes.get(row) {
                    let value = part.kind.shown(size.value);
                    let text = match size.power {
                        Some(heat) => t!(
                            "part_draft.circuit.size_heat",
                            value = value,
                            rating = rating(heat)
                        ),
                        None => t!("part_draft.circuit.size", value = value),
                    };
                    ui.label(crate::fonts::caption(text));
                }
                if !part.quote.is_empty() {
                    let quote = t!("part_draft.circuit.quote", text = part.quote);
                    ui.add(egui::Label::new(crate::fonts::caption(quote)).wrap());
                }
            }
            if let Some(row) = gone {
                remove(circuit, row);
            }
            ui.separator();
            let rules = circuit.layout.iter().map(rule_text);
            let notes = circuit.notes.iter().map(|n| (n.text.clone(), n.page));
            for (text, page) in rules.chain(notes).collect::<Vec<_>>() {
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add(
                            egui::Button::new(t!("part_draft.circuit.page", page = page))
                                .min_size(egui::Vec2::splat(crate::targets::MIN_TARGET)),
                        )
                        .named(&t!("part_draft.show", what = text))
                        .on_hover_text(t!("part_draft.show.tip"))
                        .clicked()
                    {
                        *ask = Some((page, Vec::new()));
                    }
                    ui.add(egui::Label::new(&text).wrap());
                });
            }
        }
        self.circuit_buttons(ui);
    }

    fn circuit_buttons(&mut self, ui: &mut egui::Ui) {
        let count = self.draft.circuit.as_ref().map_or(0, |c| c.parts.len());
        ui.horizontal(|ui| {
            if secondary_button(
                ui,
                None,
                &t!("part_draft.circuit.add"),
                &t!("part_draft.circuit.add.tip"),
                Size::Small,
                count < MAX_SUPPORT,
            )
            .clicked()
            {
                let circuit = self.draft.circuit.get_or_insert_with(Circuit::default);
                let taken = |id: &String| circuit.parts.iter().any(|p| p.id == *id);
                let id = (1..=MAX_SUPPORT + 1)
                    .map(|n| format!("part_{n}"))
                    .find(|id| !taken(id))
                    .unwrap_or_default();
                circuit.parts.push(Support {
                    id,
                    label: String::new(),
                    kind: SupportKind::Capacitor,
                    from: String::new(),
                    to: String::new(),
                    value: "100e-9".into(),
                    power: String::new(),
                    fit: Fit::About,
                    required: true,
                    page: 0,
                    quote: String::new(),
                });
            }
            if secondary_button(
                ui,
                None,
                &t!("part_draft.circuit.leave_out"),
                &t!("part_draft.circuit.leave_out.tip"),
                Size::Small,
                self.draft.circuit.is_some(),
            )
            .clicked()
            {
                self.draft.circuit = None;
                self.draft.circuit_seen.clear();
                self.draft.circuit_left_out = 0;
            }
        });
    }
}
