//! LED and TVS generators in the Library dock (issue #971).
//!
//! Context: `generate_led` and `generate_tvs` build a generic symbol and footprint from
//! ratings and a named pinout. The dock lists one card each for LED and TVS. A card opens
//! a form with package, ratings, pinout and a pin map preview. Place uses `part.place`
//! in one undo step.
//!
//! # Rules
//! - Ratings are only what the person enters; invalid input is refused in plain text.
//! - Pinout names are fixed choices; the pin map shows pin to pad before Place.
//!
//! # Dependencies
//! - crates/library/src/led_tvs_generator.rs
//! - crates/engine/src/authoring.rs
//! - `part.place`
//! - crates/ui-egui/src/library_dock.rs (`kind_allows`, `dock_sheet`, `with_sheet`)
//!
//! # Do not
//! - Offer a package or pinout the generator does not know.

use crate::ui_kit::button::{self, Size};
use crate::{App, Tab, fonts, t};
use pcbcraft_library::{
    GeneratedLedTvs, LED_PACKAGES, LedTvsKind, POLAR_PINOUTS, PolarPinout, SYMMETRIC_PINOUT,
    TVS_PACKAGES, TvsTopology, generate_led, generate_tvs, offered_pinouts, pinout_by_id,
};
use serde_json::json;

const LED_TVS_SEARCH: [(LedTvsKind, &[&str]); 2] = [
    (LedTvsKind::Led, &["led", "light", "diode", "generator"]),
    (
        LedTvsKind::Tvs,
        &[
            "tvs",
            "tv",
            "esd",
            "transil",
            "suppressor",
            "diode",
            "generator",
        ],
    ),
];

const LED_COLOUR_IDS: [&str; 5] = ["red", "green", "blue", "amber", "white"];
const TVS_VOLTAGES: [f64; 8] = [3.3, 5.0, 12.0, 15.0, 24.0, 33.0, 48.0, 54.0];

fn token_has_word(token: &str, word: &str) -> bool {
    if token == word {
        return true;
    }
    if word.len() > 1
        && token.len() == word.len() + 1
        && token.ends_with('s')
        && let Some(stem) = token.strip_suffix('s')
        && stem == word
    {
        return true;
    }
    let mut start = 0;
    while let Some(at) = token[start..].find(word) {
        let at = start + at;
        let before = at == 0 || !token.as_bytes()[at - 1].is_ascii_alphanumeric();
        let after_at = at + word.len();
        let after = after_at >= token.len() || !token.as_bytes()[after_at].is_ascii_alphanumeric();
        if before && after {
            return true;
        }
        start = at + 1;
    }
    false
}

fn any_token_matches_words(query: &str, words: &[&str]) -> bool {
    for token in query.split_whitespace() {
        if words.iter().any(|word| token_has_word(token, word)) {
            return true;
        }
    }
    words.iter().any(|word| token_has_word(query, word))
}

fn led_query_matches(query: &str, words: &[&str]) -> bool {
    query.is_empty()
        || any_token_matches_words(query, words)
        || "generator".contains(query)
        || query.contains("generator")
}

fn tvs_query_matches(query: &str, words: &[&str]) -> bool {
    query.is_empty() || words.iter().any(|w| w.contains(query) || query.contains(w))
}

/// Cards a search keeps for LED and TVS generators.
pub(crate) fn led_tvs_cards(query: &str) -> Vec<LedTvsKind> {
    let q = query.trim().to_lowercase();
    let mut out = Vec::new();
    for (kind, words) in LED_TVS_SEARCH {
        let keep = match kind {
            LedTvsKind::Led => led_query_matches(&q, words),
            LedTvsKind::Tvs => tvs_query_matches(&q, words),
        };
        if keep {
            out.push(kind);
        }
    }
    out
}

pub(crate) fn colour_label(id: &str) -> String {
    match id {
        "red" => t!("library.dock.led_tvs.colour.red"),
        "green" => t!("library.dock.led_tvs.colour.green"),
        "blue" => t!("library.dock.led_tvs.colour.blue"),
        "amber" => t!("library.dock.led_tvs.colour.amber"),
        "white" => t!("library.dock.led_tvs.colour.white"),
        other => other.to_owned(),
    }
}

fn pinout_label(pinout: &PolarPinout) -> String {
    if pinout.id == SYMMETRIC_PINOUT.id {
        t!("library.dock.led_tvs.pinout.symmetric")
    } else if pinout.cathode_pad == "2" {
        t!("library.dock.led_tvs.pinout.cathode_pad_2")
    } else {
        t!("library.dock.led_tvs.pinout.cathode_pad_1")
    }
}

fn pinout_tip(pinout: &PolarPinout) -> String {
    if pinout.id == SYMMETRIC_PINOUT.id {
        t!("library.dock.led_tvs.pinout.symmetric.tip")
    } else if pinout.cathode_pad == "2" {
        t!("library.dock.led_tvs.pinout.cathode_pad_2.tip")
    } else {
        t!("library.dock.led_tvs.pinout.cathode_pad_1.tip")
    }
}

fn standoff_chip_text(v: f64) -> String {
    let mut s = format!("{v:.2}");
    while s.contains('.') && (s.ends_with('0') || s.ends_with('.')) {
        s.pop();
    }
    format!("{s} V")
}

fn pin_map_text(pinout: &PolarPinout) -> String {
    t!(
        "library.dock.led_tvs.pin_map",
        pin1 = pinout.pin1_name,
        pad1 = "1",
        pin2 = pinout.pin2_name,
        pad2 = "2"
    )
}

/// State for the open LED or TVS generator card.
pub(crate) struct LedTvsState {
    open: Option<LedTvsKind>,
    colour: &'static str,
    package_led: &'static str,
    package_tvs: &'static str,
    pinout_led: &'static str,
    pinout_tvs: &'static str,
    standoff_v: f64,
    topology: TvsTopology,
}

impl Default for LedTvsState {
    fn default() -> Self {
        Self {
            open: None,
            colour: "green",
            package_led: "0603",
            package_tvs: "SOD-323",
            pinout_led: POLAR_PINOUTS[0].id,
            pinout_tvs: POLAR_PINOUTS[0].id,
            standoff_v: 5.0,
            topology: TvsTopology::OneWay,
        }
    }
}

impl LedTvsState {
    #[cfg(test)]
    pub(crate) fn open_for_test(&self) -> Option<LedTvsKind> {
        self.open
    }

    pub(crate) fn is_open(&self, kind: LedTvsKind) -> bool {
        self.open == Some(kind)
    }

    pub(crate) fn close(&mut self) {
        self.open = None;
    }

    pub(crate) fn start(&mut self, kind: LedTvsKind) {
        self.open = Some(kind);
    }

    pub(crate) fn pinout(&self, kind: LedTvsKind) -> &'static PolarPinout {
        let topology = if kind == LedTvsKind::Tvs {
            self.topology
        } else {
            TvsTopology::OneWay
        };
        let id = match kind {
            LedTvsKind::Led => self.pinout_led,
            LedTvsKind::Tvs if topology == TvsTopology::TwoWay => SYMMETRIC_PINOUT.id,
            LedTvsKind::Tvs => self.pinout_tvs,
        };
        pinout_by_id(kind, topology, id).unwrap_or(&POLAR_PINOUTS[0])
    }

    pub(crate) fn make(&self, kind: LedTvsKind) -> Result<GeneratedLedTvs, String> {
        let pinout = self.pinout(kind);
        match kind {
            LedTvsKind::Led => generate_led(
                &colour_label(self.colour),
                self.colour,
                self.package_led,
                pinout.id,
            ),
            LedTvsKind::Tvs => {
                generate_tvs(self.standoff_v, self.topology, self.package_tvs, pinout.id)
            }
        }
    }
}

impl App {
    pub(crate) fn dock_led_tvs_wanted(&self, query: &str) -> Vec<LedTvsKind> {
        if self.dock.tag.is_some() {
            return Vec::new();
        }
        led_tvs_cards(query)
            .into_iter()
            .filter(|kind| match kind {
                LedTvsKind::Led => self.kind_allows("led"),
                LedTvsKind::Tvs => self.kind_allows("tvs") || self.kind_allows("diode"),
            })
            .collect()
    }

    pub(crate) fn dock_led_tvs_toggle(&mut self, kind: LedTvsKind) {
        if self.dock.led_tvs.is_open(kind) {
            self.dock.led_tvs.close();
        } else {
            self.dock.passive.close();
            self.dock.series.close();
            self.dock.network.close();
            self.dock.inductor.close();
            self.dock.header.close();
            self.dock.polar_cap.close();
            self.dock.led_tvs.start(kind);
        }
    }

    pub(crate) fn dock_led_tvs_panel(&mut self, ui: &mut egui::Ui, kind: LedTvsKind) {
        let muted = self.muted();
        let chip = |ui: &mut egui::Ui, text: &str, tip: &str, on: bool| -> bool {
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
            let state = &mut self.dock.led_tvs;
            match kind {
                LedTvsKind::Led => {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(fonts::caption(t!("library.dock.led_tvs.colour")).color(muted));
                        for id in LED_COLOUR_IDS {
                            let label = colour_label(id);
                            let tip = t!("library.dock.led_tvs.colour.tip", colour = label);
                            if chip(ui, &label, &tip, state.colour == id) {
                                state.colour = id;
                            }
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.label(fonts::caption(t!("library.dock.passive.package")).color(muted));
                        for code in LED_PACKAGES {
                            let tip = t!("library.dock.passive.package.tip", code = code);
                            if chip(ui, code, &tip, state.package_led == code) {
                                state.package_led = code;
                            }
                        }
                    });
                }
                LedTvsKind::Tvs => {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(fonts::caption(t!("library.dock.led_tvs.topology")).color(muted));
                        let one = t!("library.dock.led_tvs.topology.one_way");
                        let two = t!("library.dock.led_tvs.topology.two_way");
                        let one_tip = t!("library.dock.led_tvs.topology.one_way.tip");
                        let two_tip = t!("library.dock.led_tvs.topology.two_way.tip");
                        if chip(ui, &one, &one_tip, state.topology == TvsTopology::OneWay) {
                            state.topology = TvsTopology::OneWay;
                        }
                        if chip(ui, &two, &two_tip, state.topology == TvsTopology::TwoWay) {
                            state.topology = TvsTopology::TwoWay;
                            state.pinout_tvs = SYMMETRIC_PINOUT.id;
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.label(fonts::caption(t!("library.dock.led_tvs.standoff")).color(muted));
                        for v in TVS_VOLTAGES {
                            let text = standoff_chip_text(v);
                            let tip = t!("library.dock.led_tvs.standoff.tip", volts = text);
                            let on = (state.standoff_v - v).abs() < 1e-9;
                            if chip(ui, &text, &tip, on) {
                                state.standoff_v = v;
                            }
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.label(fonts::caption(t!("library.dock.passive.package")).color(muted));
                        for code in TVS_PACKAGES {
                            let tip = t!("library.dock.led_tvs.package.tip", code = code);
                            if chip(ui, code, &tip, state.package_tvs == code) {
                                state.package_tvs = code;
                            }
                        }
                    });
                }
            }
            if kind == LedTvsKind::Tvs && state.topology == TvsTopology::TwoWay {
                ui.label(fonts::caption(t!("library.dock.led_tvs.pinout.symmetric")).color(muted));
            } else {
                ui.horizontal_wrapped(|ui| {
                    ui.label(fonts::caption(t!("library.dock.led_tvs.pinout")).color(muted));
                    let topology = if kind == LedTvsKind::Tvs {
                        state.topology
                    } else {
                        TvsTopology::OneWay
                    };
                    for pinout in offered_pinouts(kind, topology) {
                        let name = pinout_label(pinout);
                        let tip = pinout_tip(pinout);
                        let id = pinout.id;
                        let on = match kind {
                            LedTvsKind::Led => state.pinout_led == id,
                            LedTvsKind::Tvs => state.pinout_tvs == id,
                        };
                        if chip(ui, &name, &tip, on) {
                            match kind {
                                LedTvsKind::Led => state.pinout_led = id,
                                LedTvsKind::Tvs => state.pinout_tvs = id,
                            }
                        }
                    }
                });
            }
            let pinout = state.pinout(kind);
            ui.label(fonts::caption(pin_map_text(pinout)).color(muted));
        });
        let made = self.dock.led_tvs.make(kind);
        match &made {
            Ok(part) => {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(t!(
                            "library.dock.led_tvs.makes",
                            name = part.generic_name,
                            value = part.value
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
                t!("library.dock.passive.place_board"),
                t!("library.dock.passive.place_board.tip"),
            )
        } else {
            (
                t!("library.dock.passive.place"),
                t!("library.dock.passive.place.tip"),
            )
        };
        if button::primary_button(ui, None, &label, &tip, Size::Normal, ready).clicked()
            && let Ok(part) = made
        {
            self.dock_led_tvs_place(part, target);
        }
        ui.add_space(6.0);
    }

    fn dock_led_tvs_place(&mut self, part: GeneratedLedTvs, target: &str) {
        let at = crate::canvas::snap(if target == "board" {
            self.pcb.center
        } else {
            self.schematic.center
        });
        let sheet = self.dock_sheet(target);
        let params = crate::library_dock::with_sheet(
            json!({
                "target": target,
                "position": at,
                "symbol": part.symbol,
                "footprint": part.footprint,
                "notice": t!("library.dock.led_tvs.notice", name = part.generic_name),
                "value": part.value,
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
    fn an_led_card_opens_and_makes_a_green_0603_part() -> Result<(), String> {
        let mut state = LedTvsState::default();
        state.start(LedTvsKind::Led);
        assert_eq!(state.open_for_test(), Some(LedTvsKind::Led));
        let part = state.make(LedTvsKind::Led)?;
        assert!(part.generic_name.contains("GEN-LED"));
        assert_eq!(part.parameters.get("colour"), Some(&"green".to_string()));
        Ok(())
    }

    #[test]
    fn a_tvs_card_makes_a_five_volt_one_way_part() -> Result<(), String> {
        let mut state = LedTvsState::default();
        state.start(LedTvsKind::Tvs);
        let part = state.make(LedTvsKind::Tvs)?;
        assert!(part.value.contains("5"));
        Ok(())
    }

    #[test]
    fn led_search_finds_both_generators() {
        assert_eq!(led_tvs_cards("").len(), 2);
        assert_eq!(led_tvs_cards("led"), vec![LedTvsKind::Led]);
        assert_eq!(led_tvs_cards("tvs"), vec![LedTvsKind::Tvs]);
        assert_eq!(
            led_tvs_cards("diode"),
            vec![LedTvsKind::Led, LedTvsKind::Tvs]
        );
        assert_eq!(led_tvs_cards("generator").len(), 2);
        assert_eq!(led_tvs_cards("tv"), vec![LedTvsKind::Tvs]);
        assert_eq!(led_tvs_cards("leds"), vec![LedTvsKind::Led]);
        assert_eq!(led_tvs_cards("lights"), vec![LedTvsKind::Led]);
        assert_eq!(led_tvs_cards("handled led"), vec![LedTvsKind::Led]);
        assert!(led_tvs_cards("handled").is_empty());
        assert!(led_tvs_cards("colored").is_empty());
    }

    #[test]
    fn pinout_tip_does_not_repeat_its_label() {
        for pinout in offered_pinouts(LedTvsKind::Led, TvsTopology::OneWay) {
            let label = pinout_label(pinout);
            let tip = pinout_tip(pinout);
            assert_ne!(label, tip, "{}", pinout.id);
        }
    }
}
