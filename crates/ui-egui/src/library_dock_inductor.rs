//! The chip inductor generator in the Library dock (issue #972).
//!
//! Context: `generate_inductor` builds the footprint, symbol and part number from an E-series
//! value, a current rating and a named pinout. The dock lists one Inductor generator entry.
//! The form shows series, package, value decade, pinout, the pin to pad mapping, current rating
//! and the part it makes. Place goes through `part.place` like the resistor generator.
//!
//! # Rules
//! - Only values from the chosen series can be picked.
//! - Current rating and pinout are shown before Place; ratings are stored as entered.
//! - Sizes are the four chip sizes the passive generator knows.
//!
//! # Dependencies
//! - crates/library/src/inductor_generator.rs
//! - crates/library/src/passive_series.rs
//! - crates/engine/src/authoring.rs
//! - `part.place`
//! - crates/ui-egui/src/library_dock_passive.rs (`PACKAGES`, tolerance helpers)
//!
//! # Do not
//! - Offer a value the series does not hold or guess a current rating.
use crate::library_dock_passive::{PACKAGES, SERIES, decade_values, nearest, tolerance_for};
use crate::ui_kit::button::{self, Size};
use crate::{App, Tab, fonts, t};
use pcbcraft_library::passive_series::ESeries;
use pcbcraft_library::{GeneratedInductor, INDUCTOR_PINOUTS, InductorPinout, generate_inductor};
use serde_json::json;

/// State for the inductor generator card.
pub(crate) struct InductorState {
    open: bool,
    series: ESeries,
    package: &'static str,
    exp: i32,
    value: f64,
    pinout: InductorPinout,
    current_rating: String,
}

impl Default for InductorState {
    fn default() -> Self {
        Self {
            open: false,
            series: ESeries::E12,
            package: "0603",
            exp: -5,
            value: 10e-6,
            pinout: InductorPinout::Pin1AtPad1,
            current_rating: "1 A".into(),
        }
    }
}

/// Largest inductance accepted by `generate_inductor` (1 mH).
const MAX_INDUCTANCE_H: f64 = 1e-3;

fn decades() -> std::ops::RangeInclusive<i32> {
    -9..=-3
}

/// Values in `exp` offered by the inductor card, capped at `MAX_INDUCTANCE_H`.
fn offered_values(series: ESeries, exp: i32) -> Vec<f64> {
    decade_values(series, exp)
        .into_iter()
        .filter(|&v| v <= MAX_INDUCTANCE_H)
        .collect()
}

fn value_text(value: f64) -> String {
    let (scale, unit) = if value >= 1e-3 {
        (1e-3, "mH")
    } else if value >= 1e-6 {
        (1e-6, "uH")
    } else {
        (1e-9, "nH")
    };
    let number = (value / scale * 100.0).round() / 100.0;
    t!(
        "library.dock.inductor.value",
        n = number.to_string(),
        unit = unit
    )
}

fn pinout_label(pinout: InductorPinout) -> String {
    match pinout {
        InductorPinout::Pin1AtPad1 => t!("library.dock.inductor.pinout.pin_1_at_pad_1"),
        InductorPinout::Pin1AtPad2 => t!("library.dock.inductor.pinout.pin_1_at_pad_2"),
    }
}

pub(crate) fn inductor_card_wanted(query: &str) -> bool {
    let q = query.trim().to_lowercase();
    q.is_empty()
        || q.contains("induct")
        || "inductor".contains(&q)
        || q.contains("inductor")
        || "passive generator".contains(&q)
}

impl InductorState {
    #[cfg(test)]
    pub(crate) fn open_for_test(&self) -> bool {
        self.open
    }

    #[cfg(test)]
    pub(crate) fn value_for_test(&self) -> f64 {
        self.value
    }

    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    pub(crate) fn close(&mut self) {
        self.open = false;
    }

    pub(crate) fn start(&mut self) {
        self.open = true;
        self.series = ESeries::E12;
        self.package = "0603";
        self.exp = -5;
        self.value = nearest(&offered_values(self.series, self.exp), 10e-6);
        self.pinout = InductorPinout::Pin1AtPad1;
        self.current_rating = "1 A".into();
    }

    pub(crate) fn set_series(&mut self, series: ESeries) {
        self.series = series;
        self.value = nearest(&offered_values(series, self.exp), self.value);
    }

    pub(crate) fn set_decade(&mut self, exp: i32) {
        self.exp = exp;
        if let Some(first) = offered_values(self.series, exp).first() {
            self.value = *first;
        }
    }

    pub(crate) fn make(&self) -> Result<GeneratedInductor, String> {
        generate_inductor(
            self.series,
            self.value,
            self.package,
            tolerance_for(self.series),
            &self.current_rating,
            self.pinout,
        )
    }
}

impl App {
    pub(crate) fn dock_inductor_wanted(&self, query: &str) -> bool {
        if self.dock.tag.is_some() {
            return false;
        }
        inductor_card_wanted(query) && self.kind_allows("inductor")
    }

    pub(crate) fn dock_inductor_toggle(&mut self) {
        if self.dock.inductor.is_open() {
            self.dock.inductor.close();
        } else {
            self.dock.passive.close();
            self.dock.series.close();
            self.dock.network.close();
            self.dock.led_tvs.close();
            self.dock.polar_cap.close();
            self.dock.header.close();
            self.dock.bipolar.close();
            self.dock.inductor.start();
        }
    }

    pub(crate) fn dock_inductor_panel(&mut self, ui: &mut egui::Ui) {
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
            let state = &mut self.dock.inductor;
            ui.horizontal_wrapped(|ui| {
                ui.label(fonts::caption(t!("library.dock.passive.series")).color(muted));
                for (series, name) in SERIES {
                    let tip = t!(
                        "library.dock.passive.series.tip",
                        series = name,
                        count = pcbcraft_library::passive_series::decade(series).len(),
                        tol = tolerance_for(series)
                    );
                    if chip(ui, name, &tip, state.series == series) {
                        state.set_series(series);
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(fonts::caption(t!("library.dock.passive.package")).color(muted));
                for code in PACKAGES {
                    let tip = t!("library.dock.passive.package.tip", code = code);
                    if chip(ui, code, &tip, state.package == code) {
                        state.package = code;
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(fonts::caption(t!("library.dock.passive.range")).color(muted));
                for exp in decades() {
                    let low = 10f64.powi(exp);
                    let text = value_text(low);
                    let tip = t!(
                        "library.dock.passive.range.tip",
                        low = text,
                        high = value_text(low * 10.0)
                    );
                    if chip(ui, &text, &tip, state.exp == exp) {
                        state.set_decade(exp);
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(fonts::caption(t!("library.dock.passive.value_label")).color(muted));
                for v in offered_values(state.series, state.exp) {
                    let text = value_text(v);
                    let tip = t!("library.dock.passive.value.tip", value = text);
                    let on = (state.value / v - 1.0).abs() < 1e-9;
                    if chip(ui, &text, &tip, on) {
                        state.value = v;
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(fonts::caption(t!("library.dock.inductor.pinout_label")).color(muted));
                for pinout in INDUCTOR_PINOUTS {
                    let label = pinout_label(pinout);
                    let tip = t!("library.dock.inductor.pinout.tip", name = label);
                    if chip(ui, &label, &tip, state.pinout == pinout) {
                        state.pinout = pinout;
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.label(fonts::caption(t!("library.dock.inductor.current_label")).color(muted));
                ui.add(
                    egui::TextEdit::singleline(&mut state.current_rating)
                        .hint_text(t!("library.dock.inductor.current_hint"))
                        .desired_width(120.0),
                )
                .on_hover_text(t!("library.dock.inductor.current.tip"));
            });
            ui.label(
                fonts::caption(t!(
                    "library.dock.inductor.pinmap",
                    pin1 = "1",
                    pad1 = state.pinout.pad_for_logical("1").unwrap_or("?"),
                    pin2 = "2",
                    pad2 = state.pinout.pad_for_logical("2").unwrap_or("?")
                ))
                .color(muted),
            );
        });
        let made = self.dock.inductor.make();
        match &made {
            Ok(part) => {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(t!(
                            "library.dock.inductor.makes",
                            number = part.mpn,
                            value = value_text(part.value),
                            current = part.current_rating.as_str()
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
            self.dock_inductor_place(part, target);
        }
        ui.add_space(6.0);
    }

    fn dock_inductor_place(&mut self, part: GeneratedInductor, target: &str) {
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
                "notice": t!("library.dock.inductor.notice", number = part.mpn),
                "value": value_text(part.value),
                "parameters": {
                    "Current rating": part.current_rating,
                },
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
    fn opening_the_card_starts_on_ten_microhenries() -> Result<(), String> {
        let mut state = InductorState::default();
        state.start();
        assert!(state.open_for_test());
        assert!((state.value_for_test() - 10e-6).abs() < 1e-12);
        state.make()?;
        Ok(())
    }

    #[test]
    fn one_millihenry_decade_offers_only_one_millihenry_and_builds() -> Result<(), String> {
        assert!(decades().contains(&-3));
        for (series, _) in SERIES {
            let values = offered_values(series, -3);
            assert_eq!(values.len(), 1);
            assert!((values[0] - 1e-3).abs() < 1e-12);
        }
        let mut state = InductorState::default();
        state.start();
        state.set_decade(-3);
        assert!((state.value_for_test() - 1e-3).abs() < 1e-12);
        let made = state.make()?;
        assert!((made.value - 1e-3).abs() < 1e-12);
        assert_eq!(value_text(made.value), "1 mH");
        Ok(())
    }
}
