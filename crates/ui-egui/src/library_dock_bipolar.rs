//! NPN and PNP bipolar generators in the Library dock (issue #974).
//!
//! Context: `generate_bipolar` builds a generic footprint and symbol from ratings,
//! package and a named pinout. The form shows each terminal to pad mapping.
//! Place passes symbol, footprint, value and rating parameters through `part.place`.
//!
//! # Rules
//! - Only pinouts listed for the package may be picked; custom maps stay a permutation of pads 1 to 3.
//! - Ratings are sent as entered; a bad field is shown as a plain sentence.
//!
//! # Dependencies
//! - crates/library/src/bipolar_generator.rs
//! - crates/library/src/bjt_pinout.rs
//! - crates/engine/src/authoring.rs
//! - `part.place`
//! - crates/ui-egui/src/library_dock.rs
//!
//! # Do not
//! - Invent a manufacturer part number.

use crate::ui_kit::button::{self, Size};
use crate::{App, Tab, fonts, t};
use pcbcraft_library::{
    BipolarPackage, BipolarPolarity, BipolarRatings, BjtPinout, BjtTerminal, GeneratedBipolar,
    bipolar_value_text, bjt_pinout_by_id, bjt_pinouts_for_package, generate_bipolar,
};
use serde_json::json;

/// What the person chose for the open bipolar card.
pub(crate) struct BipolarState {
    open: Option<BipolarPolarity>,
    package: BipolarPackage,
    preset_id: Option<&'static str>,
    base_pad: u32,
    emitter_pad: u32,
    collector_pad: u32,
    vceo_v: f64,
    ic_a: f64,
    gain: f64,
}

impl Default for BipolarState {
    fn default() -> Self {
        let package = BipolarPackage::Sot23;
        let preset = bjt_pinouts_for_package(package)[0];
        Self {
            open: None,
            package,
            preset_id: Some(preset.id),
            base_pad: preset.base_pad,
            emitter_pad: preset.emitter_pad,
            collector_pad: preset.collector_pad,
            vceo_v: 40.0,
            ic_a: 0.2,
            gain: 100.0,
        }
    }
}

impl BipolarState {
    #[cfg(test)]
    pub(crate) fn open_for_test(&self) -> Option<BipolarPolarity> {
        self.open
    }

    pub(crate) fn is_open(&self, polarity: BipolarPolarity) -> bool {
        self.open == Some(polarity)
    }

    pub(crate) fn close(&mut self) {
        self.open = None;
    }

    fn ratings(&self) -> BipolarRatings {
        BipolarRatings {
            vceo_v: self.vceo_v,
            ic_a: self.ic_a,
            gain: self.gain,
        }
    }

    fn pinout(&self) -> BjtPinout {
        if let Some(id) = self.preset_id
            && let Some(preset) = bjt_pinout_by_id(self.package, id)
        {
            return preset;
        }
        BjtPinout {
            id: "custom",
            label: "custom",
            base_pad: self.base_pad,
            emitter_pad: self.emitter_pad,
            collector_pad: self.collector_pad,
        }
    }

    fn apply_preset(&mut self, pinout: BjtPinout) {
        self.preset_id = Some(pinout.id);
        self.base_pad = pinout.base_pad;
        self.emitter_pad = pinout.emitter_pad;
        self.collector_pad = pinout.collector_pad;
    }

    pub(crate) fn start(&mut self, polarity: BipolarPolarity) {
        *self = Self::default();
        self.open = Some(polarity);
    }

    pub(crate) fn set_package(&mut self, package: BipolarPackage) {
        self.package = package;
        let preset = bjt_pinouts_for_package(package)[0];
        self.apply_preset(preset);
    }

    pub(crate) fn set_preset(&mut self, id: &'static str) {
        if let Some(p) = bjt_pinout_by_id(self.package, id) {
            self.apply_preset(p);
        }
    }

    pub(crate) fn set_terminal_pad(&mut self, terminal: BjtTerminal, pad: u32) {
        self.preset_id = None;
        match terminal {
            BjtTerminal::Base => self.base_pad = pad,
            BjtTerminal::Emitter => self.emitter_pad = pad,
            BjtTerminal::Collector => self.collector_pad = pad,
        }
    }

    pub(crate) fn make(&self, polarity: BipolarPolarity) -> Result<GeneratedBipolar, String> {
        generate_bipolar(polarity, self.package, self.pinout(), &self.ratings())
    }
}

pub(crate) fn bipolar_cards(query: &str) -> Vec<BipolarPolarity> {
    let q = query.trim().to_lowercase();
    let mut out = Vec::new();
    for (polarity, words) in [
        (BipolarPolarity::Npn, ["npn", "transistor", "bjt"]),
        (BipolarPolarity::Pnp, ["pnp", "transistor", "bjt"]),
    ] {
        if q.is_empty()
            || words
                .iter()
                .any(|w| w.contains(q.as_str()) || q.contains(w))
        {
            out.push(polarity);
        }
    }
    out
}

impl App {
    pub(crate) fn dock_bipolar_wanted(&self, query: &str) -> Vec<BipolarPolarity> {
        if self.dock.tag.is_some() {
            return Vec::new();
        }
        bipolar_cards(query)
            .into_iter()
            .filter(|_| self.kind_allows("transistor"))
            .collect()
    }

    pub(crate) fn dock_bipolar_toggle(&mut self, polarity: BipolarPolarity) {
        if self.dock.bipolar.is_open(polarity) {
            self.dock.bipolar.close();
        } else {
            self.dock.inductor.close();
            self.dock.bipolar.start(polarity);
        }
    }

    pub(crate) fn dock_bipolar_panel(&mut self, ui: &mut egui::Ui, polarity: BipolarPolarity) {
        let muted = self.muted();
        let chip = |ui: &mut egui::Ui, text: &str, tip: &str, on: bool| {
            ui.add(
                egui::Button::new(text)
                    .selected(on)
                    .min_size(egui::Vec2::splat(crate::targets::MIN_TARGET)),
            )
            .on_hover_text(tip)
            .clicked()
        };
        ui.add_space(4.0);
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let state = &mut self.dock.bipolar;
            ui.horizontal_wrapped(|ui| {
                ui.label(fonts::caption(t!("library.dock.bipolar.package")).color(muted));
                for (package, label) in [
                    (BipolarPackage::Sot23, "SOT-23"),
                    (BipolarPackage::To92, "TO-92"),
                ] {
                    let tip = t!("library.dock.bipolar.package.tip", package = label);
                    if chip(ui, label, &tip, state.package == package) {
                        state.set_package(package);
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(fonts::caption(t!("library.dock.bipolar.pinout")).color(muted));
                for preset in bjt_pinouts_for_package(state.package) {
                    let tip = t!("library.dock.bipolar.pinout.tip", name = preset.label);
                    let on = state.preset_id == Some(preset.id);
                    if chip(ui, preset.label, &tip, on) {
                        state.set_preset(preset.id);
                    }
                }
            });
            ui.label(fonts::caption(t!("library.dock.bipolar.mapping")).color(muted));
            for terminal in [
                BjtTerminal::Base,
                BjtTerminal::Emitter,
                BjtTerminal::Collector,
            ] {
                ui.horizontal(|ui| {
                    ui.label(terminal.letter());
                    for pad in 1..=3_u32 {
                        let label = pad.to_string();
                        let tip = t!(
                            "library.dock.bipolar.pad.tip",
                            terminal = terminal.letter(),
                            pad = label
                        );
                        let current = state.pinout().pad_for(terminal);
                        let on = current == pad;
                        let response = ui.add(
                            egui::Button::new(&label)
                                .selected(on)
                                .min_size(egui::Vec2::splat(crate::targets::MIN_TARGET)),
                        );
                        crate::a11y::name_control(&response, &tip, Some(on));
                        if response.on_hover_text(&tip).clicked() {
                            state.set_terminal_pad(terminal, pad);
                        }
                    }
                });
            }
            ui.horizontal(|ui| {
                ui.label(fonts::caption(t!("library.dock.bipolar.vceo")).color(muted));
                ui.add(crate::number_entry::localized_active(
                    egui::DragValue::new(&mut state.vceo_v)
                        .speed(1.0)
                        .range(0.0..=1000.0),
                    2,
                ));
            });
            ui.horizontal(|ui| {
                ui.label(fonts::caption(t!("library.dock.bipolar.ic")).color(muted));
                ui.add(crate::number_entry::localized_active(
                    egui::DragValue::new(&mut state.ic_a)
                        .speed(0.01)
                        .range(0.0..=100.0),
                    3,
                ));
            });
            ui.horizontal(|ui| {
                ui.label(fonts::caption(t!("library.dock.bipolar.gain")).color(muted));
                ui.add(crate::number_entry::localized_active(
                    egui::DragValue::new(&mut state.gain)
                        .speed(1.0)
                        .range(0.0..=1_000_000.0),
                    0,
                ));
            });
        });
        let made = self.dock.bipolar.make(polarity);
        match &made {
            Ok(part) => {
                let value = bipolar_value_text(polarity, &part.ratings);
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(t!(
                            "library.dock.bipolar.makes",
                            name = part.catalog_name,
                            value = value
                        ))
                        .strong(),
                    )
                    .truncate(),
                );
            }
            Err(said) => {
                ui.label(fonts::caption(said.clone()).color(crate::theme::tokens(ui.ctx()).red));
            }
        }
        let ready = made.is_ok();
        let target = if self.tab == Tab::Pcb {
            "board"
        } else {
            "schematic"
        };
        let (label, tip) = if target == "board" {
            (
                t!("library.dock.bipolar.place_board"),
                t!("library.dock.bipolar.place_board.tip"),
            )
        } else {
            (
                t!("library.dock.bipolar.place"),
                t!("library.dock.bipolar.place.tip"),
            )
        };
        if button::primary_button(ui, None, &label, &tip, Size::Normal, ready).clicked()
            && let Ok(part) = made
        {
            self.dock_bipolar_place(polarity, part, target);
        }
        ui.add_space(6.0);
    }

    fn dock_bipolar_place(
        &mut self,
        polarity: BipolarPolarity,
        part: GeneratedBipolar,
        target: &str,
    ) {
        let at = crate::canvas::snap(if target == "board" {
            self.pcb.center
        } else {
            self.schematic.center
        });
        let sheet = self.dock_sheet(target);
        let value = bipolar_value_text(polarity, &part.ratings);
        let params = crate::library_dock::with_sheet(
            json!({
                "target": target,
                "position": at,
                "symbol": part.symbol,
                "footprint": part.footprint,
                "notice": t!("library.dock.bipolar.notice", name = part.catalog_name),
                "value": value,
                "parameters": part.parameters,
            }),
            sheet,
        );
        self.run("part.place", params);
        self.dock_after_place(target);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_npn_card_starts_on_sot23_and_makes_a_part() -> Result<(), String> {
        let mut state = BipolarState::default();
        state.start(BipolarPolarity::Npn);
        assert_eq!(state.open_for_test(), Some(BipolarPolarity::Npn));
        let part = state.make(BipolarPolarity::Npn)?;
        assert!(part.catalog_name.contains("NPN"));
        Ok(())
    }

    #[test]
    fn a_partial_transistor_search_keeps_both_polarity_cards() {
        let cards = bipolar_cards("transist");
        assert_eq!(cards.len(), 2);
        assert!(cards.contains(&BipolarPolarity::Npn));
        assert!(cards.contains(&BipolarPolarity::Pnp));
    }

    #[test]
    fn a_named_preset_keeps_its_label_in_the_generated_description() -> Result<(), String> {
        let mut state = BipolarState::default();
        state.start(BipolarPolarity::Npn);
        state.set_package(BipolarPackage::To92);
        state.set_preset("to92-ebc");
        let part = state.make(BipolarPolarity::Npn)?;
        assert!(
            part.symbol.description.contains("TO-92 E B C"),
            "description names the preset: {}",
            part.symbol.description
        );
        Ok(())
    }

    #[test]
    fn changing_a_pad_clears_the_preset_selection() -> Result<(), String> {
        let mut state = BipolarState::default();
        state.start(BipolarPolarity::Npn);
        state.set_terminal_pad(BjtTerminal::Base, 2);
        assert!(state.preset_id.is_none());
        state.set_terminal_pad(BjtTerminal::Emitter, 1);
        state.make(BipolarPolarity::Npn)?;
        Ok(())
    }
}
