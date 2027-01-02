//! Crystal and oscillator generators in the Library dock (issue #981).
//!
//! Context: `generate_timing_part` builds the footprint, symbol and generic part number from a
//! frequency, package, ratings and a named pinout. The dock lists Crystal and Oscillator entries.
//! The form shows frequency, package, pinout, pad roles, ratings and the part it makes.
//! Place uses `part.place` like the resistor generator.
//!
//! # Rules
//! - Pinout and pad roles are shown before Place; ratings are stored as entered.
//! - Oscillators do not offer the HC-49 can package.
//!
//! # Dependencies
//! - crates/library/src/timing_generator.rs
//! - crates/engine/src/authoring.rs
//! - `part.place`
//! - crates/ui-egui/src/library_dock_passive.rs for `nearest`
//!
//! # Do not
//! - Guess load capacitance or supply voltage.
use crate::library_dock_passive::nearest;
use crate::ui_kit::button::{self, Size};
use crate::{App, Tab, fonts, t};
use pcbcraft_library::{
    CRYSTAL_PINOUTS, CrystalPinout, GeneratedTimingPart, OSCILLATOR_PINOUTS, OscillatorPinout,
    TimingKind, TimingPackage, frequencies_for_decade, generate_timing_part, pad_role_lines,
    timing_generator::PadRole,
};
use serde_json::json;

const CHIP_PACKAGES: [TimingPackage; 3] = [
    TimingPackage::Chip3225,
    TimingPackage::Chip5032,
    TimingPackage::Chip7050,
];

fn package_label(package: TimingPackage) -> String {
    match package {
        TimingPackage::Chip3225 => t!("library.dock.timing.package.3225"),
        TimingPackage::Chip5032 => t!("library.dock.timing.package.5032"),
        TimingPackage::Chip7050 => t!("library.dock.timing.package.7050"),
        TimingPackage::Hc49Can => t!("library.dock.timing.package.hc49"),
    }
}

fn pinout_label_crystal(pinout: CrystalPinout) -> String {
    match pinout {
        CrystalPinout::CaseOn13 => t!("library.dock.timing.crystal.pinout.case_on_1_3"),
        CrystalPinout::CaseOn24 => t!("library.dock.timing.crystal.pinout.case_on_2_4"),
    }
}

fn pinout_label_osc(pinout: OscillatorPinout) -> String {
    match pinout {
        OscillatorPinout::VddOnPin1 => t!("library.dock.timing.osc.pinout.vdd_on_pin_1"),
        OscillatorPinout::VddOnPin4 => t!("library.dock.timing.osc.pinout.vdd_on_pin_4"),
    }
}

fn pad_role_text(role: PadRole) -> String {
    match role {
        PadRole::Crystal => t!("library.dock.timing.role.crystal"),
        PadRole::Case => t!("library.dock.timing.role.case"),
        PadRole::Unused => t!("library.dock.timing.role.unused"),
        PadRole::Vdd => t!("library.dock.timing.role.vdd"),
        PadRole::Gnd => t!("library.dock.timing.role.gnd"),
        PadRole::Out => t!("library.dock.timing.role.out"),
        PadRole::Enable => t!("library.dock.timing.role.enable"),
    }
}

pub(crate) fn frequency_text(hz: f64) -> String {
    if hz >= 1_000_000.0 {
        let mhz = hz / 1_000_000.0;
        let n = (mhz * 1000.0).round() / 1000.0;
        t!("library.dock.timing.freq_mhz", n = n.to_string())
    } else if hz >= 1_000.0 {
        let khz = hz / 1_000.0;
        let n = (khz * 1000.0).round() / 1000.0;
        t!("library.dock.timing.freq_khz", n = n.to_string())
    } else {
        t!("library.dock.timing.freq_hz", n = hz.round().to_string())
    }
}

fn decades() -> std::ops::RangeInclusive<i32> {
    3..=8
}

/// State for crystal and oscillator generator cards.
pub(crate) struct TimingState {
    open: Option<TimingKind>,
    package: TimingPackage,
    exp: i32,
    frequency_hz: f64,
    crystal_pinout: CrystalPinout,
    oscillator_pinout: OscillatorPinout,
    load_capacitance: String,
    supply_voltage: String,
}

impl Default for TimingState {
    fn default() -> Self {
        Self {
            open: None,
            package: TimingPackage::Chip3225,
            exp: 7,
            frequency_hz: 16e6,
            crystal_pinout: CrystalPinout::CaseOn24,
            oscillator_pinout: OscillatorPinout::VddOnPin4,
            load_capacitance: "18 pF".into(),
            supply_voltage: "3.3 V".into(),
        }
    }
}

pub(crate) fn timing_cards(query: &str) -> Vec<TimingKind> {
    let q = query.trim().to_lowercase();
    let mut out = Vec::new();
    const CARDS: [(TimingKind, &[&str]); 2] = [
        (TimingKind::Crystal, &["crystal", "xtal", "quartz"]),
        (TimingKind::Oscillator, &["oscillator", "clock"]),
    ];
    for (kind, words) in CARDS {
        let hit = q.is_empty()
            || words.iter().any(|w| w.contains(&q) || q.contains(w))
            || "timing generator".contains(&q);
        if hit {
            out.push(kind);
        }
    }
    out
}

impl TimingState {
    #[cfg(test)]
    pub(crate) fn open_for_test(&self) -> Option<TimingKind> {
        self.open
    }

    #[cfg(test)]
    pub(crate) fn frequency_for_test(&self) -> f64 {
        self.frequency_hz
    }

    pub(crate) fn is_open(&self, kind: TimingKind) -> bool {
        self.open == Some(kind)
    }

    pub(crate) fn start(&mut self, kind: TimingKind) {
        self.open = Some(kind);
        self.package = TimingPackage::Chip3225;
        self.exp = 7;
        self.frequency_hz = nearest(&frequencies_for_decade(7), 16e6);
        self.crystal_pinout = CrystalPinout::CaseOn24;
        self.oscillator_pinout = OscillatorPinout::VddOnPin4;
        self.load_capacitance = "18 pF".into();
        self.supply_voltage = "3.3 V".into();
    }

    pub(crate) fn set_decade(&mut self, exp: i32) {
        self.exp = exp;
        if let Some(first) = frequencies_for_decade(exp).first() {
            self.frequency_hz = *first;
        }
    }

    pub(crate) fn make(&self, kind: TimingKind) -> Result<GeneratedTimingPart, String> {
        generate_timing_part(
            kind,
            self.frequency_hz,
            self.package,
            &self.load_capacitance,
            &self.supply_voltage,
            self.crystal_pinout,
            self.oscillator_pinout,
        )
    }
}

impl App {
    pub(crate) fn dock_timing_wanted(&self, query: &str) -> Vec<TimingKind> {
        if self.dock.tag.is_some() {
            return Vec::new();
        }
        timing_cards(query)
            .into_iter()
            .filter(|kind| match kind {
                TimingKind::Crystal => self.kind_allows("crystal"),
                TimingKind::Oscillator => self.kind_allows("crystal"),
            })
            .collect()
    }

    pub(crate) fn dock_timing_toggle(&mut self, kind: TimingKind) {
        if self.dock.timing.is_open(kind) {
            self.dock.timing.open = None;
        } else {
            self.dock.timing.start(kind);
        }
    }

    pub(crate) fn dock_timing_panel(&mut self, ui: &mut egui::Ui, kind: TimingKind) {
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
            let state = &mut self.dock.timing;
            ui.horizontal_wrapped(|ui| {
                ui.label(fonts::caption(t!("library.dock.timing.range")).color(muted));
                for exp in decades() {
                    let list = frequencies_for_decade(exp);
                    if list.is_empty() {
                        continue;
                    }
                    let low = list[0];
                    let text = frequency_text(low);
                    let high = list.last().copied().unwrap_or(low);
                    let tip = t!(
                        "library.dock.passive.range.tip",
                        low = text,
                        high = frequency_text(high)
                    );
                    if chip(ui, &text, &tip, state.exp == exp) {
                        state.set_decade(exp);
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(fonts::caption(t!("library.dock.passive.value_label")).color(muted));
                for hz in frequencies_for_decade(state.exp) {
                    let text = frequency_text(hz);
                    let tip = t!("library.dock.timing.frequency.tip", value = text);
                    let on = (state.frequency_hz / hz - 1.0).abs() < 1e-9;
                    if chip(ui, &text, &tip, on) {
                        state.frequency_hz = hz;
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(fonts::caption(t!("library.dock.passive.package")).color(muted));
                let packages: Vec<TimingPackage> = match kind {
                    TimingKind::Crystal => {
                        let mut v = CHIP_PACKAGES.to_vec();
                        v.push(TimingPackage::Hc49Can);
                        v
                    }
                    TimingKind::Oscillator => CHIP_PACKAGES.to_vec(),
                };
                for package in packages {
                    let label = package_label(package);
                    let tip = t!("library.dock.timing.package.tip", code = label);
                    if chip(ui, &label, &tip, state.package == package) {
                        state.package = package;
                    }
                }
            });
            match kind {
                TimingKind::Crystal => {
                    if !matches!(state.package, TimingPackage::Hc49Can) {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                fonts::caption(t!("library.dock.timing.pinout_label")).color(muted),
                            );
                            for pinout in CRYSTAL_PINOUTS {
                                let label = pinout_label_crystal(pinout);
                                let tip =
                                    t!("library.dock.timing.pinout.tip", name = label.clone());
                                if chip(ui, &label, &tip, state.crystal_pinout == pinout) {
                                    state.crystal_pinout = pinout;
                                }
                            }
                        });
                    }
                    ui.horizontal(|ui| {
                        ui.label(fonts::caption(t!("library.dock.timing.load_label")).color(muted));
                        ui.add(
                            egui::TextEdit::singleline(&mut state.load_capacitance)
                                .hint_text(t!("library.dock.timing.load_hint"))
                                .desired_width(120.0),
                        )
                        .on_hover_text(t!("library.dock.timing.load.tip"));
                    });
                }
                TimingKind::Oscillator => {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            fonts::caption(t!("library.dock.timing.pinout_label")).color(muted),
                        );
                        for pinout in OSCILLATOR_PINOUTS {
                            let label = pinout_label_osc(pinout);
                            let tip = t!("library.dock.timing.pinout.tip", name = label.clone());
                            if chip(ui, &label, &tip, state.oscillator_pinout == pinout) {
                                state.oscillator_pinout = pinout;
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label(
                            fonts::caption(t!("library.dock.timing.supply_label")).color(muted),
                        );
                        ui.add(
                            egui::TextEdit::singleline(&mut state.supply_voltage)
                                .hint_text(t!("library.dock.timing.supply_hint"))
                                .desired_width(120.0),
                        )
                        .on_hover_text(t!("library.dock.timing.supply.tip"));
                    });
                }
            }
            for (pad, role) in pad_role_lines(
                kind,
                state.package,
                state.crystal_pinout,
                state.oscillator_pinout,
            ) {
                ui.label(
                    fonts::caption(t!(
                        "library.dock.timing.pad_role",
                        pad = pad,
                        role = pad_role_text(role)
                    ))
                    .color(muted),
                );
            }
            let logical_pins: &[&str] = match (kind, state.package) {
                (TimingKind::Crystal, TimingPackage::Hc49Can) => &["X1", "X2"],
                (TimingKind::Crystal, _) => &["X1", "X2", "CASE1", "CASE2"],
                (TimingKind::Oscillator, _) => &["VDD", "GND", "OUT", "EN"],
            };
            for pin in logical_pins {
                if let Some(pad) = match (kind, state.package) {
                    (TimingKind::Crystal, TimingPackage::Hc49Can) => match *pin {
                        "X1" => Some("1"),
                        "X2" => Some("2"),
                        _ => None,
                    },
                    (TimingKind::Crystal, _) => state.crystal_pinout.pad_for_logical(pin),
                    (TimingKind::Oscillator, _) => state.oscillator_pinout.pad_for_logical(pin),
                } {
                    ui.label(
                        fonts::caption(t!("library.dock.timing.pinmap", pin = pin, pad = pad))
                            .color(muted),
                    );
                }
            }
        });
        let made = self.dock.timing.make(kind);
        match &made {
            Ok(part) => {
                let line = match kind {
                    TimingKind::Crystal => t!(
                        "library.dock.timing.makes_crystal",
                        number = part.mpn,
                        value = frequency_text(part.frequency_hz),
                        load = part.load_capacitance.as_str()
                    ),
                    TimingKind::Oscillator => t!(
                        "library.dock.timing.makes_osc",
                        number = part.mpn,
                        value = frequency_text(part.frequency_hz),
                        supply = part.supply_voltage.as_str()
                    ),
                };
                ui.add(egui::Label::new(egui::RichText::new(line).strong()).truncate());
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
            self.dock_timing_place(kind, part, target);
        }
        ui.add_space(6.0);
    }

    fn dock_timing_place(&mut self, kind: TimingKind, part: GeneratedTimingPart, target: &str) {
        let at = crate::canvas::snap(if target == "board" {
            self.pcb.center
        } else {
            self.schematic.center
        });
        let sheet = self.dock_sheet(target);
        let notice = match kind {
            TimingKind::Crystal => t!(
                "library.dock.timing.notice_crystal",
                number = part.mpn,
                load = part.load_capacitance.as_str()
            ),
            TimingKind::Oscillator => t!(
                "library.dock.timing.notice_osc",
                number = part.mpn,
                supply = part.supply_voltage.as_str()
            ),
        };
        let params = crate::library_dock::with_sheet(
            json!({
                "target": target,
                "position": at,
                "symbol": part.symbol,
                "footprint": part.footprint,
                "notice": notice,
                "value": frequency_text(part.frequency_hz),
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
    fn opening_the_crystal_card_starts_on_sixteen_megahertz() -> Result<(), String> {
        let mut state = TimingState::default();
        state.start(TimingKind::Crystal);
        assert_eq!(state.open_for_test(), Some(TimingKind::Crystal));
        assert!((state.frequency_for_test() - 16e6).abs() < 1.0);
        state.make(TimingKind::Crystal)?;
        Ok(())
    }

    #[test]
    fn the_oscillator_card_stays_visible_when_the_passive_kind_chip_is_on() {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = crate::App::create(shared, crate::Preferences::default(), None, None);
        app.dock.kinds.insert("passive".to_owned());
        assert!(
            app.dock_timing_wanted("").contains(&TimingKind::Oscillator),
            "the passive kind chip must still list the oscillator generator"
        );
    }
}
