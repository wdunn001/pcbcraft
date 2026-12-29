//! Test point generator in the Library dock (issue #985).
//!
//! # Rules
//! - Sizes and pinouts come from the library generator only.
//! - Place uses `part.place` like the passive and connector generators.
//!
//! # Dependencies
//! - crates/library/src/test_point_generator.rs
//! - crates/engine/src/authoring.rs
//! - crates/ui-egui/src/library_dock.rs
//!
//! # Do not
//! - Offer a size or pinout the generator does not know.

use crate::ui_kit::button::{self, Size};
use crate::{App, Tab, fonts, t};
use pcbcraft_library::{GeneratedTestPoint, TestPointPinout, TestPointStyle, generate_test_point};
use serde_json::json;

pub(crate) const SMD_SIZES_MM: [f64; 6] = [0.5, 0.8, 1.0, 1.27, 1.5, 2.0];
pub(crate) const THRU_DRILL_MM: [f64; 5] = [0.5, 0.8, 1.0, 1.2, 1.5];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OpenTestPoint {
    RoundSmd,
    RoundThru,
}

impl OpenTestPoint {
    fn style(self) -> TestPointStyle {
        match self {
            Self::RoundSmd => TestPointStyle::RoundSmd,
            Self::RoundThru => TestPointStyle::RoundThru,
        }
    }
}

pub(crate) struct TestPointState {
    open: Option<OpenTestPoint>,
    size_mm: f64,
    pinout: TestPointPinout,
}

impl Default for TestPointState {
    fn default() -> Self {
        Self {
            open: None,
            size_mm: 1.0,
            pinout: TestPointPinout::Pin1,
        }
    }
}

impl TestPointState {
    #[cfg(test)]
    pub(crate) fn open_for_test(&self) -> Option<OpenTestPoint> {
        self.open
    }

    pub(crate) fn is_open(&self, kind: OpenTestPoint) -> bool {
        self.open == Some(kind)
    }

    pub(crate) fn start(&mut self, kind: OpenTestPoint) {
        self.open = Some(kind);
        self.size_mm = 1.0;
        self.pinout = TestPointPinout::Pin1;
    }

    pub(crate) fn make(&self, kind: OpenTestPoint) -> Result<GeneratedTestPoint, String> {
        generate_test_point(kind.style(), self.size_mm, self.pinout)
    }
}

/// The cards a search shows: every typed word must start one of the card's words.
pub(crate) fn test_point_cards(query: &str) -> Vec<OpenTestPoint> {
    const SMD: &[&str] = &["round", "smd", "surface", "mount"];
    const THRU: &[&str] = &["through", "hole", "thru", "plated"];
    const BOTH: &[&str] = &["test", "point", "testpoint", "pad", "probe"];
    let q = query.to_lowercase();
    [
        (OpenTestPoint::RoundSmd, SMD),
        (OpenTestPoint::RoundThru, THRU),
    ]
    .into_iter()
    .filter(|(_, own)| {
        q.split(|c: char| c.is_whitespace() || c == '-')
            .filter(|typed| !typed.is_empty())
            .all(|typed| own.iter().chain(BOTH).any(|word| word.starts_with(typed)))
    })
    .map(|(kind, _)| kind)
    .collect()
}

pub(crate) fn size_label(style: TestPointStyle, size_mm: f64) -> String {
    let n = (size_mm * 100.0).round() / 100.0;
    match style {
        TestPointStyle::RoundSmd => t!("library.dock.test_point.size_smd", n = n.to_string()),
        TestPointStyle::RoundThru => t!("library.dock.test_point.size_thru", n = n.to_string()),
    }
}

pub(crate) fn pin_map_line(pinout: TestPointPinout) -> String {
    t!(
        "library.dock.test_point.pin_map",
        pin = pinout.pad_number(),
        pad = pinout.pad_number()
    )
}

impl App {
    pub(crate) fn dock_test_point_wanted(&self, query: &str) -> Vec<OpenTestPoint> {
        if self.dock.tag.is_some() {
            return Vec::new();
        }
        test_point_cards(query)
            .into_iter()
            .filter(|_| self.kind_allows("test_point"))
            .collect()
    }

    pub(crate) fn dock_test_point_toggle(&mut self, kind: OpenTestPoint) {
        if self.dock.test_point.is_open(kind) {
            self.dock.test_point.open = None;
        } else {
            self.dock.test_point.start(kind);
        }
    }

    pub(crate) fn dock_test_point_panel(&mut self, ui: &mut egui::Ui, kind: OpenTestPoint) {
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
            let state = &mut self.dock.test_point;
            let style = kind.style();
            let sizes: &[f64] = match kind {
                OpenTestPoint::RoundSmd => &SMD_SIZES_MM,
                OpenTestPoint::RoundThru => &THRU_DRILL_MM,
            };
            ui.horizontal_wrapped(|ui| {
                ui.label(fonts::caption(t!("library.dock.test_point.size")).color(muted));
                for &size in sizes {
                    let label = size_label(style, size);
                    let tip = t!("library.dock.test_point.size.tip", size = label.clone());
                    if chip(ui, &label, &tip, (state.size_mm - size).abs() < 1e-9) {
                        state.size_mm = size;
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(fonts::caption(t!("library.dock.test_point.pinout")).color(muted));
                for pinout in TestPointPinout::ALL {
                    let tip = t!(
                        "library.dock.test_point.pinout.tip",
                        name = pinout.label(),
                        map = pin_map_line(pinout)
                    );
                    if chip(ui, pinout.label(), &tip, state.pinout == pinout) {
                        state.pinout = pinout;
                    }
                }
            });
            ui.label(fonts::caption(pin_map_line(state.pinout)).color(muted));
            let made = state.make(kind);
            match &made {
                Ok(part) => {
                    ui.label(fonts::text(
                        fonts::Role::Body,
                        t!(
                            "library.dock.test_point.makes",
                            number = part.id.clone(),
                            map = pin_map_line(state.pinout)
                        ),
                    ));
                }
                Err(said) => {
                    ui.label(
                        fonts::caption(said.clone()).color(crate::theme::tokens(ui.ctx()).red),
                    );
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
                    t!("library.dock.test_point.place_board"),
                    t!("library.dock.test_point.place_board.tip"),
                )
            } else {
                (
                    t!("library.dock.test_point.place"),
                    t!("library.dock.test_point.place.tip"),
                )
            };
            if button::primary_button(ui, None, &label, &tip, Size::Normal, ready).clicked()
                && let Ok(part) = made
            {
                self.dock_test_point_place(part, target);
            }
            ui.add_space(6.0);
        });
    }

    fn dock_test_point_place(&mut self, part: GeneratedTestPoint, target: &str) {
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
                "notice": t!("library.dock.test_point.notice", number = part.id),
                "value": part.symbol.value,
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
    fn a_search_shows_the_cards_whose_words_it_starts() {
        let both = vec![OpenTestPoint::RoundSmd, OpenTestPoint::RoundThru];
        assert_eq!(test_point_cards(""), both);
        assert_eq!(test_point_cards("test po"), both);
        assert_eq!(test_point_cards("rou"), vec![OpenTestPoint::RoundSmd]);
        assert_eq!(
            test_point_cards("through-hole"),
            vec![OpenTestPoint::RoundThru]
        );
        assert!(test_point_cards("keypad").is_empty());
        assert!(test_point_cards("through-hole resistor").is_empty());
    }

    #[test]
    fn a_round_smd_card_opens_on_one_millimetre_pin_one() -> Result<(), String> {
        let mut state = TestPointState::default();
        state.start(OpenTestPoint::RoundSmd);
        assert_eq!(state.open_for_test(), Some(OpenTestPoint::RoundSmd));
        let part = state.make(OpenTestPoint::RoundSmd)?;
        assert!(part.id.contains("GEN-TP-SMD"));
        Ok(())
    }

    #[test]
    fn every_listed_size_and_pinout_makes_a_part() -> Result<(), String> {
        let mut state = TestPointState::default();
        for kind in [OpenTestPoint::RoundSmd, OpenTestPoint::RoundThru] {
            state.start(kind);
            let sizes = match kind {
                OpenTestPoint::RoundSmd => SMD_SIZES_MM.as_slice(),
                OpenTestPoint::RoundThru => THRU_DRILL_MM.as_slice(),
            };
            for &size in sizes {
                state.size_mm = size;
                for pinout in TestPointPinout::ALL {
                    state.pinout = pinout;
                    state
                        .make(kind)
                        .map_err(|e| format!("{kind:?} {size} {pinout:?}: {e}"))?;
                }
            }
        }
        Ok(())
    }
}
