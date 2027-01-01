//! Resistor network and bridge rectifier generators in the Library dock (issue #983).
//!
//! Context: `generate_isolated_network`, `generate_bussed_network` and `generate_bridge` build
//! generic footprints and symbols from ratings, package and a named pinout. The form shows each
//! terminal to pad mapping and Place uses `part.place` like the passive generator.
//!
//! # Rules
//! - Only pinouts listed for the package may be picked; custom maps stay a permutation of pads.
//! - Ratings are sent as entered; a bad field is shown as a plain sentence.
//!
//! # Dependencies
//! - crates/library/src/resistor_network_generator.rs
//! - crates/library/src/bridge_generator.rs
//! - crates/engine/src/authoring.rs
//! - `part.place`
//! - crates/ui-egui/src/library_dock.rs
//!
//! # Do not
//! - Invent a manufacturer part number.

use crate::ui_kit::button::{self, Size};
use crate::{App, Tab, fonts, t};
use pcbcraft_library::{
    BridgePackage, BridgePinout, BridgeRatings, BridgeTerminal, BussedPinout, BussedTerminal,
    GeneratedBridge, GeneratedResistorNetwork, IsolatedPinout, IsolatedTerminal, NetworkRatings,
    NetworkStyle, bridge_pinout_by_id, bridge_pinouts, bridge_value_text, bussed_pinout_by_id,
    bussed_pinouts, generate_bridge, generate_bussed_network, generate_isolated_network,
    isolated_pinout_by_id, isolated_pinouts, network_value_text,
};
use serde_json::json;

/// Which built-in generator card is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NetworkCard {
    ResistorNetwork,
    Bridge,
}

pub(crate) struct ResistorNetworkState {
    open: bool,
    style: NetworkStyle,
    isolated_preset: Option<&'static str>,
    bussed_preset: Option<&'static str>,
    isolated_pads: [u32; 8],
    bussed: BussedPinout,
    pub(crate) resistance_ohms: f64,
    tolerance_pct: u8,
    power_w: f64,
}

impl Default for ResistorNetworkState {
    fn default() -> Self {
        let iso = isolated_pinouts()[0];
        let bus = bussed_pinouts()[0];
        Self {
            open: false,
            style: NetworkStyle::Isolated,
            isolated_preset: Some(iso.id),
            bussed_preset: Some(bus.id),
            isolated_pads: iso.pads,
            bussed: bus,
            resistance_ohms: 10_000.0,
            tolerance_pct: 5,
            power_w: 0.125,
        }
    }
}

impl ResistorNetworkState {
    #[cfg(test)]
    pub(crate) fn is_open_for_test(&self) -> bool {
        self.open
    }

    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    pub(crate) fn start(&mut self) {
        *self = Self::default();
        self.open = true;
    }

    fn ratings(&self) -> NetworkRatings {
        NetworkRatings {
            resistance_ohms: self.resistance_ohms,
            tolerance_pct: self.tolerance_pct,
            power_w: self.power_w,
        }
    }

    fn isolated_pinout(&self) -> IsolatedPinout {
        IsolatedPinout {
            id: self.isolated_preset.unwrap_or("custom"),
            label: "custom",
            pads: self.isolated_pads,
        }
    }

    pub(crate) fn set_style(&mut self, style: NetworkStyle) {
        self.style = style;
    }

    pub(crate) fn set_isolated_preset(&mut self, id: &'static str) {
        if let Some(p) = isolated_pinout_by_id(id) {
            self.isolated_preset = Some(p.id);
            self.isolated_pads = p.pads;
        }
    }

    pub(crate) fn set_bussed_preset(&mut self, id: &'static str) {
        if let Some(p) = bussed_pinout_by_id(id) {
            self.bussed_preset = Some(p.id);
            self.bussed = p;
        }
    }

    pub(crate) fn set_isolated_pad(&mut self, terminal: IsolatedTerminal, pad: u32) {
        self.isolated_preset = None;
        let idx = match terminal {
            IsolatedTerminal::R1A => 0,
            IsolatedTerminal::R1B => 1,
            IsolatedTerminal::R2A => 2,
            IsolatedTerminal::R2B => 3,
            IsolatedTerminal::R3A => 4,
            IsolatedTerminal::R3B => 5,
            IsolatedTerminal::R4A => 6,
            IsolatedTerminal::R4B => 7,
        };
        self.isolated_pads[idx] = pad;
    }

    pub(crate) fn set_bussed_pad(&mut self, terminal: BussedTerminal, pad: u32) {
        self.bussed_preset = None;
        match terminal {
            BussedTerminal::Common => self.bussed.common_pad = pad,
            BussedTerminal::R1 => self.bussed.r1_pad = pad,
            BussedTerminal::R2 => self.bussed.r2_pad = pad,
            BussedTerminal::R3 => self.bussed.r3_pad = pad,
            BussedTerminal::R4 => self.bussed.r4_pad = pad,
        }
    }

    pub(crate) fn make(&self) -> Result<GeneratedResistorNetwork, String> {
        let ratings = self.ratings();
        match self.style {
            NetworkStyle::Isolated => generate_isolated_network(self.isolated_pinout(), &ratings),
            NetworkStyle::CommonPin => generate_bussed_network(self.bussed, &ratings),
        }
    }
}

pub(crate) struct BridgeState {
    open: bool,
    package: BridgePackage,
    preset_id: Option<&'static str>,
    pinout: BridgePinout,
    vrrm_v: f64,
    if_a: f64,
}

impl Default for BridgeState {
    fn default() -> Self {
        let preset = bridge_pinouts()[0];
        Self {
            open: false,
            package: BridgePackage::Dip4,
            preset_id: Some(preset.id),
            pinout: preset,
            vrrm_v: 600.0,
            if_a: 1.5,
        }
    }
}

impl BridgeState {
    #[cfg(test)]
    pub(crate) fn is_open_for_test(&self) -> bool {
        self.open
    }

    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    pub(crate) fn start(&mut self) {
        *self = Self::default();
        self.open = true;
    }

    fn ratings(&self) -> BridgeRatings {
        BridgeRatings {
            vrrm_v: self.vrrm_v,
            if_a: self.if_a,
        }
    }

    pub(crate) fn set_package(&mut self, package: BridgePackage) {
        self.package = package;
    }

    pub(crate) fn set_preset(&mut self, id: &'static str) {
        if let Some(p) = bridge_pinout_by_id(id) {
            self.preset_id = Some(p.id);
            self.pinout = p;
        }
    }

    pub(crate) fn set_terminal_pad(&mut self, terminal: BridgeTerminal, pad: u32) {
        self.preset_id = None;
        match terminal {
            BridgeTerminal::Plus => self.pinout.plus_pad = pad,
            BridgeTerminal::Minus => self.pinout.minus_pad = pad,
            BridgeTerminal::AcA => self.pinout.ac_a_pad = pad,
            BridgeTerminal::AcB => self.pinout.ac_b_pad = pad,
        }
    }

    pub(crate) fn make(&self) -> Result<GeneratedBridge, String> {
        generate_bridge(self.package, self.pinout, &self.ratings())
    }
}

#[derive(Default)]
pub(crate) struct NetworkDockState {
    pub(crate) resistor: ResistorNetworkState,
    pub(crate) bridge: BridgeState,
}

impl NetworkDockState {
    pub(crate) fn close(&mut self) {
        self.resistor.open = false;
        self.bridge.open = false;
    }
}

pub(crate) fn network_cards_wanted(query: &str) -> Vec<NetworkCard> {
    let q = query.trim().to_lowercase();
    // Part of a word is enough, and so is a whole word inside a longer search.
    let hit =
        |words: &[&str]| q.is_empty() || words.iter().any(|w| w.contains(&q) || q.contains(w));
    let mut out = Vec::new();
    if hit(&["resistor", "network", "rnet", "array"]) {
        out.push(NetworkCard::ResistorNetwork);
    }
    if hit(&["bridge", "rectifier"]) {
        out.push(NetworkCard::Bridge);
    }
    out
}

/// The catalog name of an offered pinout, in the person's language.
fn preset_name(id: &str) -> String {
    match id {
        "iso-1-2-3-4" => t!("library.dock.network.preset.adjacent"),
        "bus-com-pin-1" => t!("library.dock.network.preset.common_first"),
        "bus-com-pin-5" => t!("library.dock.network.preset.common_last"),
        "plus-minus-ac-ac" => t!("library.dock.bridge.preset.dc_first"),
        "ac-ac-plus-minus" => t!("library.dock.bridge.preset.ac_first"),
        other => other.to_owned(),
    }
}

fn chip(ui: &mut egui::Ui, text: &str, tip: &str, on: bool) -> egui::Response {
    ui.add(
        egui::Button::new(text)
            .selected(on)
            .min_size(egui::Vec2::splat(crate::targets::MIN_TARGET)),
    )
    .on_hover_text(tip)
}

/// One pad number for one terminal. It is spoken with both, since the digit alone says nothing.
fn pad_chip(ui: &mut egui::Ui, terminal: &str, pad: u32, on: bool, tip: &str) -> bool {
    let response = chip(ui, &pad.to_string(), tip, on);
    let name = t!(
        "library.dock.network.pad.name",
        terminal = terminal,
        pad = pad.to_string()
    );
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Button, true, on, name.clone())
    });
    response.clicked()
}

impl App {
    pub(crate) fn dock_network_wanted(&self, query: &str) -> Vec<NetworkCard> {
        if self.dock.tag.is_some() {
            return Vec::new();
        }
        network_cards_wanted(query)
            .into_iter()
            .filter(|card| match card {
                NetworkCard::ResistorNetwork => self.kind_allows("resistor"),
                NetworkCard::Bridge => self.kind_allows("diode"),
            })
            .collect()
    }

    pub(crate) fn dock_resistor_network_toggle(&mut self) {
        if self.dock.network.resistor.is_open() {
            self.dock.network.resistor.open = false;
        } else {
            self.dock.inductor.close();
            self.dock.header.close();
            self.dock.polar_cap.close();
            self.dock.led_tvs.close();
            self.dock.passive.close();
            self.dock.series.close();
            self.dock.network.bridge.open = false;
            self.dock.network.resistor.start();
        }
    }

    pub(crate) fn dock_bridge_toggle(&mut self) {
        if self.dock.network.bridge.is_open() {
            self.dock.network.bridge.open = false;
        } else {
            self.dock.inductor.close();
            self.dock.header.close();
            self.dock.polar_cap.close();
            self.dock.led_tvs.close();
            self.dock.passive.close();
            self.dock.series.close();
            self.dock.network.resistor.open = false;
            self.dock.network.bridge.start();
        }
    }

    pub(crate) fn dock_resistor_network_panel(&mut self, ui: &mut egui::Ui) {
        let muted = self.muted();
        ui.add_space(4.0);
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let state = &mut self.dock.network.resistor;
            ui.horizontal_wrapped(|ui| {
                ui.label(fonts::caption(t!("library.dock.network.style")).color(muted));
                for (style, label) in [
                    (NetworkStyle::Isolated, t!("library.dock.network.isolated")),
                    (NetworkStyle::CommonPin, t!("library.dock.network.common")),
                ] {
                    let tip = t!("library.dock.network.style.tip", style = label.clone());
                    if chip(ui, &label, &tip, state.style == style).clicked() {
                        state.set_style(style);
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(fonts::caption(t!("library.dock.network.pinout")).color(muted));
                match state.style {
                    NetworkStyle::Isolated => {
                        for preset in isolated_pinouts() {
                            let name = preset_name(preset.id);
                            let tip = t!("library.dock.network.pinout.tip", name = name.clone());
                            let on = state.isolated_preset == Some(preset.id);
                            if chip(ui, &name, &tip, on).clicked() {
                                state.set_isolated_preset(preset.id);
                            }
                        }
                    }
                    NetworkStyle::CommonPin => {
                        for preset in bussed_pinouts() {
                            let name = preset_name(preset.id);
                            let tip = t!("library.dock.network.pinout.tip", name = name.clone());
                            let on = state.bussed_preset == Some(preset.id);
                            if chip(ui, &name, &tip, on).clicked() {
                                state.set_bussed_preset(preset.id);
                            }
                        }
                    }
                }
            });
            ui.label(fonts::caption(t!("library.dock.network.mapping")).color(muted));
            match state.style {
                NetworkStyle::Isolated => {
                    let pinout = state.isolated_pinout();
                    for terminal in IsolatedTerminal::ALL {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(terminal.label());
                            for pad in 1..=8_u32 {
                                let tip = t!(
                                    "library.dock.network.pad.tip",
                                    terminal = terminal.label(),
                                    pad = pad.to_string()
                                );
                                let current = pinout.pad_for(terminal);
                                if pad_chip(ui, terminal.label(), pad, current == pad, &tip) {
                                    state.set_isolated_pad(terminal, pad);
                                }
                            }
                        });
                    }
                }
                NetworkStyle::CommonPin => {
                    let pinout = state.bussed;
                    for terminal in BussedTerminal::ALL {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(terminal.label());
                            for pad in 1..=5_u32 {
                                let tip = t!(
                                    "library.dock.network.pad.tip",
                                    terminal = terminal.label(),
                                    pad = pad.to_string()
                                );
                                let current = pinout.pad_for(terminal);
                                if pad_chip(ui, terminal.label(), pad, current == pad, &tip) {
                                    state.set_bussed_pad(terminal, pad);
                                }
                            }
                        });
                    }
                }
            }
            ui.horizontal(|ui| {
                ui.label(fonts::caption(t!("library.dock.network.resistance")).color(muted));
                ui.add(crate::number_entry::localized_active(
                    egui::DragValue::new(&mut state.resistance_ohms)
                        .speed(100.0)
                        .range(0.0..=1e12),
                    0,
                ));
            });
            ui.horizontal(|ui| {
                ui.label(fonts::caption(t!("library.dock.network.tolerance")).color(muted));
                ui.add(crate::number_entry::localized_active(
                    egui::DragValue::new(&mut state.tolerance_pct)
                        .speed(1.0)
                        .range(1..=20),
                    0,
                ));
            });
            ui.horizontal(|ui| {
                ui.label(fonts::caption(t!("library.dock.network.power")).color(muted));
                ui.add(crate::number_entry::localized_active(
                    egui::DragValue::new(&mut state.power_w)
                        .speed(0.01)
                        .range(0.0..=10.0),
                    3,
                ));
            });
        });
        let made = self.dock.network.resistor.make();
        self.dock_network_makes_line(ui, &made, |part| {
            network_value_text(part.style, &part.ratings)
        });
        self.dock_resistor_network_place_buttons(ui, made);
        ui.add_space(6.0);
    }

    pub(crate) fn dock_bridge_panel(&mut self, ui: &mut egui::Ui) {
        let muted = self.muted();
        ui.add_space(4.0);
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let state = &mut self.dock.network.bridge;
            ui.horizontal_wrapped(|ui| {
                ui.label(fonts::caption(t!("library.dock.bridge.package")).color(muted));
                for (package, label) in [
                    (BridgePackage::Dip4, "DIP-4"),
                    (BridgePackage::Soic4, "SOIC-4"),
                ] {
                    let tip = t!("library.dock.bridge.package.tip", package = label);
                    if chip(ui, label, &tip, state.package == package).clicked() {
                        state.set_package(package);
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(fonts::caption(t!("library.dock.bridge.pinout")).color(muted));
                for preset in bridge_pinouts() {
                    let name = preset_name(preset.id);
                    let tip = t!("library.dock.bridge.pinout.tip", name = name.clone());
                    let on = state.preset_id == Some(preset.id);
                    if chip(ui, &name, &tip, on).clicked() {
                        state.set_preset(preset.id);
                    }
                }
            });
            ui.label(fonts::caption(t!("library.dock.bridge.mapping")).color(muted));
            let pinout = state.pinout;
            for terminal in BridgeTerminal::ALL {
                ui.horizontal_wrapped(|ui| {
                    ui.label(terminal.label());
                    for pad in 1..=4_u32 {
                        let tip = t!(
                            "library.dock.bridge.pad.tip",
                            terminal = terminal.label(),
                            pad = pad.to_string()
                        );
                        let current = pinout.pad_for(terminal);
                        if pad_chip(ui, terminal.label(), pad, current == pad, &tip) {
                            state.set_terminal_pad(terminal, pad);
                        }
                    }
                });
            }
            ui.horizontal(|ui| {
                ui.label(fonts::caption(t!("library.dock.bridge.vrrm")).color(muted));
                ui.add(crate::number_entry::localized_active(
                    egui::DragValue::new(&mut state.vrrm_v)
                        .speed(10.0)
                        .range(0.0..=10_000.0),
                    0,
                ));
            });
            ui.horizontal(|ui| {
                ui.label(fonts::caption(t!("library.dock.bridge.if")).color(muted));
                ui.add(crate::number_entry::localized_active(
                    egui::DragValue::new(&mut state.if_a)
                        .speed(0.1)
                        .range(0.0..=100.0),
                    2,
                ));
            });
        });
        let made = self.dock.network.bridge.make();
        self.dock_network_makes_line(ui, &made, |part| bridge_value_text(&part.ratings));
        self.dock_bridge_place_buttons(ui, made);
        ui.add_space(6.0);
    }

    fn dock_network_makes_line<T>(
        &self,
        ui: &mut egui::Ui,
        made: &Result<T, String>,
        value_for: impl FnOnce(&T) -> String,
    ) where
        T: NetworkPlacePart,
    {
        match made {
            Ok(part) => {
                let value = value_for(part);
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(t!(
                            "library.dock.network.makes",
                            name = part.catalog_name(),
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
    }

    fn dock_resistor_network_place_buttons(
        &mut self,
        ui: &mut egui::Ui,
        made: Result<GeneratedResistorNetwork, String>,
    ) {
        let ready = made.is_ok();
        let target = if self.tab == Tab::Pcb {
            "board"
        } else {
            "schematic"
        };
        let (label, tip) = if target == "board" {
            (
                t!("library.dock.network.place_board"),
                t!("library.dock.network.place_board.tip"),
            )
        } else {
            (
                t!("library.dock.network.place"),
                t!("library.dock.network.place.tip"),
            )
        };
        if button::primary_button(ui, None, &label, &tip, Size::Normal, ready).clicked()
            && let Ok(part) = made
        {
            self.dock_resistor_network_place(part, target);
        }
    }

    fn dock_bridge_place_buttons(
        &mut self,
        ui: &mut egui::Ui,
        made: Result<GeneratedBridge, String>,
    ) {
        let ready = made.is_ok();
        let target = if self.tab == Tab::Pcb {
            "board"
        } else {
            "schematic"
        };
        let (label, tip) = if target == "board" {
            (
                t!("library.dock.bridge.place_board"),
                t!("library.dock.bridge.place_board.tip"),
            )
        } else {
            (
                t!("library.dock.bridge.place"),
                t!("library.dock.bridge.place.tip"),
            )
        };
        if button::primary_button(ui, None, &label, &tip, Size::Normal, ready).clicked()
            && let Ok(part) = made
        {
            self.dock_bridge_place(part, target);
        }
    }

    fn dock_resistor_network_place(&mut self, part: GeneratedResistorNetwork, target: &str) {
        let at = crate::canvas::snap(if target == "board" {
            self.pcb.center
        } else {
            self.schematic.center
        });
        let sheet = self.dock_sheet(target);
        let value = network_value_text(part.style, &part.ratings);
        let params = crate::library_dock::with_sheet(
            json!({
                "target": target,
                "position": at,
                "symbol": part.symbol,
                "footprint": part.footprint,
                "notice": t!("library.dock.network.notice", name = part.catalog_name),
                "value": value,
                "parameters": part.parameters,
            }),
            sheet,
        );
        self.run("part.place", params);
        self.dock_after_place(target);
    }

    fn dock_bridge_place(&mut self, part: GeneratedBridge, target: &str) {
        let at = crate::canvas::snap(if target == "board" {
            self.pcb.center
        } else {
            self.schematic.center
        });
        let sheet = self.dock_sheet(target);
        let value = bridge_value_text(&part.ratings);
        let params = crate::library_dock::with_sheet(
            json!({
                "target": target,
                "position": at,
                "symbol": part.symbol,
                "footprint": part.footprint,
                "notice": t!("library.dock.bridge.notice", name = part.catalog_name),
                "value": value,
                "parameters": part.parameters,
            }),
            sheet,
        );
        self.run("part.place", params);
        self.dock_after_place(target);
    }
}

trait NetworkPlacePart {
    fn catalog_name(&self) -> &str;
}

impl NetworkPlacePart for GeneratedResistorNetwork {
    fn catalog_name(&self) -> &str {
        &self.catalog_name
    }
}

impl NetworkPlacePart for GeneratedBridge {
    fn catalog_name(&self) -> &str {
        &self.catalog_name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn part_of_a_word_finds_the_generator_cards() {
        for q in ["resis", "netw", "arr", "10k resistor"] {
            assert!(
                network_cards_wanted(q).contains(&NetworkCard::ResistorNetwork),
                "{q}"
            );
        }
        for q in ["bri", "rect", "600v bridge"] {
            assert_eq!(network_cards_wanted(q), vec![NetworkCard::Bridge], "{q}");
        }
        assert!(network_cards_wanted("capacitor").is_empty());
    }

    #[test]
    fn a_resistor_network_card_opens_and_makes_a_part() -> Result<(), String> {
        let mut state = ResistorNetworkState::default();
        state.start();
        assert!(state.is_open_for_test());
        state.make()?;
        Ok(())
    }

    #[test]
    fn a_bridge_card_opens_and_makes_a_part() -> Result<(), String> {
        let mut state = BridgeState::default();
        state.start();
        assert!(state.is_open_for_test());
        state.make()?;
        Ok(())
    }
}
