//! Crystal and oscillator generators in the Library dock (issue #981).
//!
//! Context: `generate_timing_part` builds the footprint, symbol and generic part number from a
//! frequency, package, ratings and a named pinout. The dock lists Crystal and Oscillator entries.
//! The form shows frequency, package, pinout, pad roles, ratings and the part it makes.
//! Place uses `part.place` like the resistor generator.
//!
//! # Rules
//! - Pinout and pad roles are shown before Place; ratings are stored as entered.
//! - Frequency may be picked from presets or typed; values must stay within the generator bounds.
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
    TIMING_FREQUENCY_MAX_HZ, TIMING_FREQUENCY_MIN_HZ, TimingKind, TimingPackage,
    frequencies_for_decade, generate_timing_part,
    listing::{Unit, parse_value},
    pad_role_lines,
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

fn trim_frequency_digits(mut digits: String) -> String {
    if digits.contains('.') {
        while digits.ends_with('0') {
            digits.pop();
        }
        if digits.ends_with('.') {
            digits.pop();
        }
    }
    digits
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

/// Format a stored frequency for part value text without rounding away typed decimals.
pub(crate) fn frequency_value_text(hz: f64) -> String {
    if hz >= 1_000_000.0 {
        let mhz = hz / 1_000_000.0;
        let n = trim_frequency_digits(format!("{mhz:.9}"));
        t!("library.dock.timing.freq_mhz", n = n)
    } else if hz >= 1_000.0 {
        let khz = hz / 1_000.0;
        let n = trim_frequency_digits(format!("{khz:.6}"));
        t!("library.dock.timing.freq_khz", n = n)
    } else {
        t!("library.dock.timing.freq_hz", n = hz.round().to_string())
    }
}

fn decades() -> std::ops::RangeInclusive<i32> {
    3..=8
}

fn frequency_range_error() -> String {
    t!(
        "library.dock.timing.frequency.range_error",
        min = frequency_text(TIMING_FREQUENCY_MIN_HZ),
        max = frequency_text(TIMING_FREQUENCY_MAX_HZ)
    )
}

/// Read a frequency in hertz from text the form accepts.
pub(crate) fn parse_timing_frequency(text: &str) -> Result<f64, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(t!("library.dock.timing.frequency.parse_error"));
    }
    let (hz, unit) = parse_value(trimmed, Some(Unit::Hertz))
        .ok_or_else(|| t!("library.dock.timing.frequency.parse_error"))?;
    if unit != Unit::Hertz {
        return Err(t!("library.dock.timing.frequency.parse_error"));
    }
    if !hz.is_finite() || !(TIMING_FREQUENCY_MIN_HZ..=TIMING_FREQUENCY_MAX_HZ).contains(&hz) {
        return Err(frequency_range_error());
    }
    Ok(hz)
}

/// State for crystal and oscillator generator cards.
pub(crate) struct TimingState {
    open: Option<TimingKind>,
    package: TimingPackage,
    exp: i32,
    frequency_hz: f64,
    frequency_draft: String,
    frequency_error: Option<String>,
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
            frequency_draft: frequency_text(16e6),
            frequency_error: None,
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
        self.frequency_draft = frequency_text(self.frequency_hz);
        self.frequency_error = None;
        self.crystal_pinout = CrystalPinout::CaseOn24;
        self.oscillator_pinout = OscillatorPinout::VddOnPin4;
        self.load_capacitance = "18 pF".into();
        self.supply_voltage = "3.3 V".into();
    }

    pub(crate) fn set_decade(&mut self, exp: i32) {
        self.exp = exp;
        if let Some(first) = frequencies_for_decade(exp).first() {
            self.set_frequency_hz(*first);
        }
    }

    pub(crate) fn set_frequency_hz(&mut self, hz: f64) {
        self.frequency_hz = hz;
        self.frequency_draft = frequency_text(hz);
        self.frequency_error = None;
    }

    /// Apply typed frequency text when it is in range; otherwise return the reason.
    pub(crate) fn apply_frequency_text(&mut self, text: &str) -> Result<(), String> {
        let trimmed = text.trim();
        let hz = parse_timing_frequency(trimmed)?;
        self.frequency_hz = hz;
        self.frequency_draft = trimmed.to_owned();
        self.frequency_error = None;
        Ok(())
    }

    pub(crate) fn commit_frequency_draft(&mut self) {
        let draft = self.frequency_draft.clone();
        if let Err(reason) = self.apply_frequency_text(&draft) {
            self.frequency_error = Some(reason);
        }
    }

    pub(crate) fn make(&mut self, kind: TimingKind) -> Result<GeneratedTimingPart, String> {
        let hz = match parse_timing_frequency(&self.frequency_draft) {
            Ok(parsed) => {
                self.frequency_hz = parsed;
                self.frequency_error = None;
                parsed
            }
            Err(reason) => {
                self.frequency_error = Some(reason.clone());
                return Err(reason);
            }
        };
        generate_timing_part(
            kind,
            hz,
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
                        state.set_frequency_hz(hz);
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.label(
                    fonts::caption(t!("library.dock.timing.frequency.custom_label")).color(muted),
                );
                let tip = t!(
                    "library.dock.timing.frequency.custom.tip",
                    min = frequency_text(TIMING_FREQUENCY_MIN_HZ),
                    max = frequency_text(TIMING_FREQUENCY_MAX_HZ)
                );
                let response = ui
                    .add(
                        egui::TextEdit::singleline(&mut state.frequency_draft)
                            .hint_text(t!("library.dock.timing.frequency.custom_hint"))
                            .desired_width(120.0),
                    )
                    .on_hover_text(tip);
                if response.lost_focus() {
                    state.commit_frequency_draft();
                }
            });
            if let Some(reason) = &state.frequency_error {
                ui.label(fonts::caption(reason.clone()).color(crate::theme::tokens(ui.ctx()).red));
            }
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
        let made = {
            let state = &mut self.dock.timing;
            state.make(kind)
        };
        match &made {
            Ok(part) => {
                let line = match kind {
                    TimingKind::Crystal => t!(
                        "library.dock.timing.makes_crystal",
                        number = part.mpn,
                        value = frequency_value_text(part.frequency_hz),
                        load = part.load_capacitance.as_str()
                    ),
                    TimingKind::Oscillator => t!(
                        "library.dock.timing.makes_osc",
                        number = part.mpn,
                        value = frequency_value_text(part.frequency_hz),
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
                "value": frequency_value_text(part.frequency_hz),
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
    fn a_user_types_eleven_point_zero_five_nine_two_megahertz_and_make_keeps_it()
    -> Result<(), String> {
        let mut state = TimingState::default();
        state.start(TimingKind::Crystal);
        state.apply_frequency_text("11.0592 MHz")?;
        assert!(
            (state.frequency_for_test() - 11_059_200.0).abs() < 0.5,
            "the form should store the exact parsed frequency"
        );
        let part = state.make(TimingKind::Crystal)?;
        assert!(
            (part.frequency_hz - 11_059_200.0).abs() < 0.5,
            "the generated part should use 11 059 200 Hz, not a rounded value"
        );
        Ok(())
    }

    #[test]
    fn a_user_sets_crystal_frequency_above_100_mhz_through_form_state() -> Result<(), String> {
        let mut state = TimingState::default();
        state.start(TimingKind::Crystal);
        state.apply_frequency_text("150 MHz")?;
        assert!(
            state.frequency_for_test() > 100e6,
            "the crystal form should hold a frequency above 100 MHz"
        );
        let part = state.make(TimingKind::Crystal)?;
        assert!(
            (part.frequency_hz - 150e6).abs() < 1.0,
            "the generated crystal should match the form frequency"
        );
        Ok(())
    }

    #[test]
    fn a_user_sets_oscillator_frequency_above_100_mhz_through_form_state() -> Result<(), String> {
        let mut state = TimingState::default();
        state.start(TimingKind::Oscillator);
        state.apply_frequency_text("200 MHz")?;
        let part = state.make(TimingKind::Oscillator)?;
        assert!(
            (part.frequency_hz - 200e6).abs() < 1.0,
            "the generated oscillator should match 200 MHz"
        );
        Ok(())
    }

    #[test]
    fn frequency_below_timing_frequency_min_hz_is_rejected_with_reason() -> Result<(), String> {
        let mut state = TimingState::default();
        state.start(TimingKind::Crystal);
        let before = state.frequency_for_test();
        let err = state
            .apply_frequency_text("1 kHz")
            .err()
            .ok_or("1 kHz should be below the minimum timing frequency")?;
        assert!(
            err.contains("32 kHz"),
            "the form should name the lower bound: {err}"
        );
        assert!(
            err.contains("200 MHz"),
            "the form should name the upper bound: {err}"
        );
        assert_eq!(
            state.frequency_for_test(),
            before,
            "an out of range entry must not change the stored frequency"
        );
        Ok(())
    }

    #[test]
    fn frequency_above_timing_frequency_max_hz_is_rejected_with_reason() -> Result<(), String> {
        let mut state = TimingState::default();
        state.start(TimingKind::Oscillator);
        let err = state
            .apply_frequency_text("250 MHz")
            .err()
            .ok_or("250 MHz should be above the maximum timing frequency")?;
        assert!(
            err.contains("200 MHz"),
            "the form should name the upper bound: {err}"
        );
        assert!(
            err.contains("32 kHz"),
            "the form should name the lower bound: {err}"
        );
        Ok(())
    }

    #[test]
    fn generated_part_frequency_matches_form_state_above_100_mhz() -> Result<(), String> {
        let mut state = TimingState::default();
        state.start(TimingKind::Crystal);
        state.set_frequency_hz(125e6);
        let part = state.make(TimingKind::Crystal)?;
        assert!(
            (part.frequency_hz - 125e6).abs() < 1.0,
            "generate should use the form frequency above 100 MHz"
        );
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
