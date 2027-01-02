//! Pin header and socket generators in the Library dock (issue #976).
//!
//! The dock lists two cards among the other parts. Each opens a form with pitch, rows,
//! positions per row, a named pinout, optional ratings and a pin to pad table. Place
//! uses `part.place`, the same path as the passive and connector generators.
//!
//! # Rules
//! - Only pitches, row counts and pinouts the library crate offers are shown.
//! - Pinout, row count or positions per row changes clear a custom pin to pad map; pads may be edited before place.
//!
//! # Dependencies
//! - crates/library/src/header_generator.rs (`generate_header`, `HeaderPinout`, `header_input_uses_custom_map`, `header_physical_pad_labels`, `pin_pad_preview_rows`, `swap_pin_pad_on_strip`)
//! - crates/ui-egui/src/a11y.rs (`Named`)
//! - crates/engine/src/authoring.rs
//! - `part.place`
//! - crates/ui-egui/src/library_dock.rs (`kind_allows`, `dock_sheet`, `with_sheet`)
//!
//! # Do not
//! - Offer a row count or pitch the generator does not know.

use crate::a11y::Named;
use crate::ui_kit::button::{self, Size};
use crate::{App, Tab, fonts, t};
use pcbcraft_library::pin_pad_map::PinPadMap;
use pcbcraft_library::{
    GeneratedHeader, HeaderConnectorKind, HeaderGeneratorInput, HeaderPinout, PITCHES_MM,
    POSITIONS_PER_ROW_MAX, POSITIONS_PER_ROW_MIN, generate_header, header_input_uses_custom_map,
    header_physical_pad_labels, pin_pad_preview_rows, swap_pin_pad_on_strip,
};
use serde_json::json;

/// What the person has chosen for the generator that is open.
#[derive(Default)]
pub(crate) struct HeaderState {
    open: Option<HeaderConnectorKind>,
    pitch_mm: f64,
    rows: u32,
    positions: u32,
    pinout: HeaderPinout,
    voltage: String,
    current: String,
    pin_pad_map: Option<PinPadMap>,
}

impl HeaderState {
    #[cfg(test)]
    pub(crate) fn open_for_test(&self) -> Option<HeaderConnectorKind> {
        self.open
    }

    #[cfg(test)]
    pub(crate) fn positions_for_test(&self) -> u32 {
        self.positions
    }

    #[cfg(test)]
    pub(crate) fn has_custom_pin_pad_map_for_test(&self) -> bool {
        self.pin_pad_map.is_some()
    }

    pub(crate) fn is_open(&self, kind: HeaderConnectorKind) -> bool {
        self.open == Some(kind)
    }

    pub(crate) fn close(&mut self) {
        self.open = None;
    }

    pub(crate) fn start(&mut self, kind: HeaderConnectorKind) {
        self.open = Some(kind);
        self.pitch_mm = 2.54;
        self.rows = 1;
        self.positions = 10;
        self.pinout = HeaderPinout::Linear;
        self.voltage.clear();
        self.current.clear();
        self.pin_pad_map = None;
    }

    fn pinouts(&self) -> &'static [HeaderPinout] {
        HeaderPinout::for_rows(self.rows)
    }

    fn ensure_pinout(&mut self) {
        if !self.pinouts().contains(&self.pinout) {
            self.pinout = self.pinouts()[0];
            self.pin_pad_map = None;
        }
    }

    pub(crate) fn set_rows(&mut self, rows: u32) {
        self.rows = rows;
        self.ensure_pinout();
    }

    pub(crate) fn set_pinout(&mut self, pinout: HeaderPinout) {
        self.pinout = pinout;
        self.pin_pad_map = None;
    }

    pub(crate) fn set_positions(&mut self, positions: u32) {
        if self.positions != positions {
            self.positions = positions;
            self.pin_pad_map = None;
        }
    }

    fn input(&self, kind: HeaderConnectorKind) -> HeaderGeneratorInput {
        HeaderGeneratorInput {
            kind,
            pitch_mm: self.pitch_mm,
            rows: self.rows,
            positions_per_row: self.positions,
            pinout: self.pinout,
            voltage_rating: (!self.voltage.is_empty()).then(|| self.voltage.clone()),
            current_rating: (!self.current.is_empty()).then(|| self.current.clone()),
            pin_pad_map: self.pin_pad_map.clone(),
        }
    }

    pub(crate) fn make(&self, kind: HeaderConnectorKind) -> Result<GeneratedHeader, String> {
        generate_header(&self.input(kind))
    }
}

pub(crate) fn header_cards(query: &str) -> Vec<HeaderConnectorKind> {
    let q = query.trim().to_lowercase();
    let mut cards = Vec::new();
    for (kind, word) in [
        (HeaderConnectorKind::PinHeader, "pin header"),
        (HeaderConnectorKind::Socket, "socket"),
    ] {
        if q.is_empty()
            || word.contains(&q)
            || q.contains("header generator")
            || q.contains("connector generator")
        {
            cards.push(kind);
        }
    }
    cards
}

pub(crate) fn header_words(kind: HeaderConnectorKind) -> (String, String, String, &'static str) {
    match kind {
        HeaderConnectorKind::PinHeader => (
            t!("library.dock.header.pin.row"),
            t!("library.dock.header.pin.row.tip"),
            t!("library.dock.header.pin.summary"),
            "plug",
        ),
        HeaderConnectorKind::Socket => (
            t!("library.dock.header.socket.row"),
            t!("library.dock.header.socket.row.tip"),
            t!("library.dock.header.socket.summary"),
            "plug",
        ),
    }
}

fn pitch_label(mm: f64) -> String {
    t!("library.dock.header.pitch.value", mm = format!("{mm}"))
}

fn pinout_label(pinout: HeaderPinout) -> String {
    pcbcraft_text::lookup(pinout.label_key(), &[])
}

fn pinout_numbering(pinout: HeaderPinout, rows: u32, positions: u32) -> String {
    let n = positions * rows;
    match pinout {
        HeaderPinout::DualRowMajor => pcbcraft_text::lookup(
            pinout.numbering_key(),
            &[("positions", &positions.to_string())],
        ),
        _ => pcbcraft_text::lookup(pinout.numbering_key(), &[("n", &n.to_string())]),
    }
}

impl App {
    pub(crate) fn dock_header_wanted(&self, query: &str) -> Vec<HeaderConnectorKind> {
        if self.dock.tag.is_some() {
            return Vec::new();
        }
        header_cards(query)
            .into_iter()
            .filter(|_| self.kind_allows("connector"))
            .collect()
    }

    pub(crate) fn dock_header_toggle(&mut self, kind: HeaderConnectorKind) {
        if self.dock.header.is_open(kind) {
            self.dock.header.close();
        } else {
            self.dock.passive.close();
            self.dock.series.close();
            self.dock.network.close();
            self.dock.led_tvs.close();
            self.dock.polar_cap.close();
            self.dock.inductor.close();
            self.dock.header.start(kind);
        }
    }

    pub(crate) fn dock_header_panel(&mut self, ui: &mut egui::Ui, kind: HeaderConnectorKind) {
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
        let state = &mut self.dock.header;
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(fonts::caption(t!("library.dock.header.pitch")).color(muted));
                for mm in PITCHES_MM {
                    let text = pitch_label(mm);
                    let tip = t!("library.dock.header.pitch.tip", mm = format!("{mm}"));
                    if chip(ui, &text, &tip, (state.pitch_mm - mm).abs() < 0.001) {
                        state.pitch_mm = mm;
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(fonts::caption(t!("library.dock.header.rows")).color(muted));
                for rows in [1u32, 2] {
                    let text = t!("library.dock.header.rows.n", count = rows);
                    let tip = t!("library.dock.header.rows.tip", count = rows);
                    if chip(ui, &text, &tip, state.rows == rows) {
                        state.set_rows(rows);
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(fonts::caption(t!("library.dock.header.positions")).color(muted));
                for n in [2u32, 3, 4, 5, 6, 8, 10, 16, 20, 40] {
                    if !(POSITIONS_PER_ROW_MIN..=POSITIONS_PER_ROW_MAX).contains(&n) {
                        continue;
                    }
                    let text = n.to_string();
                    let tip = t!("library.dock.header.positions.tip", count = n);
                    if chip(ui, &text, &tip, state.positions == n) {
                        state.set_positions(n);
                    }
                }
            });
            let custom_map = state.pin_pad_map.is_some();
            ui.horizontal_wrapped(|ui| {
                ui.label(fonts::caption(t!("library.dock.header.pinout")).color(muted));
                for pinout in state.pinouts() {
                    let label = pinout_label(*pinout);
                    let text = label.clone();
                    let tip = t!(
                        "library.dock.header.pinout.tip",
                        name = label,
                        order = pinout_numbering(*pinout, state.rows, state.positions)
                    );
                    let on = !custom_map && state.pinout == *pinout;
                    if chip(ui, &text, &tip, on) {
                        state.set_pinout(*pinout);
                    }
                }
                if custom_map {
                    let text = t!("library.dock.header.pinout.custom");
                    let tip = t!("library.dock.header.pinout.custom.tip");
                    chip(ui, &text, &tip, true);
                }
            });
            ui.horizontal(|ui| {
                ui.label(fonts::caption(t!("library.dock.header.voltage")).color(muted));
                let tip = t!("library.dock.header.voltage.tip");
                ui.add(
                    egui::TextEdit::singleline(&mut state.voltage)
                        .desired_width(80.0)
                        .hint_text(t!("library.dock.header.optional")),
                )
                .named(&t!("library.dock.header.voltage"))
                .on_hover_text(tip);
                ui.add_space(8.0);
                ui.label(fonts::caption(t!("library.dock.header.current")).color(muted));
                let tip = t!("library.dock.header.current.tip");
                ui.add(
                    egui::TextEdit::singleline(&mut state.current)
                        .desired_width(80.0)
                        .hint_text(t!("library.dock.header.optional")),
                )
                .named(&t!("library.dock.header.current"))
                .on_hover_text(tip);
            });
        });
        let made = state.make(kind);
        match &made {
            Ok(part) => {
                let custom_map = header_input_uses_custom_map(&state.input(kind));
                let makes = if custom_map {
                    t!("library.dock.header.makes.custom", name = part.name)
                } else {
                    t!(
                        "library.dock.header.makes",
                        name = part.name,
                        pinout = pinout_label(part.pinout)
                    )
                };
                ui.label(fonts::text(fonts::Role::Body, makes).strong());
                if !custom_map {
                    ui.label(
                        fonts::caption(pinout_numbering(
                            part.pinout,
                            part.rows,
                            part.positions_per_row,
                        ))
                        .color(muted),
                    );
                }
                if state.positions >= POSITIONS_PER_ROW_MAX {
                    ui.label(
                        fonts::caption(t!(
                            "library.dock.header.limit.max",
                            max = POSITIONS_PER_ROW_MAX
                        ))
                        .color(muted),
                    );
                }
                let preview = pin_pad_preview_rows(&part.symbol, &part.pin_pad_map);
                ui.label(fonts::section_caption(t!("library.dock.header.mapping")).color(muted));
                let kind_key = match kind {
                    HeaderConnectorKind::PinHeader => "pin",
                    HeaderConnectorKind::Socket => "socket",
                };
                egui::Grid::new(("library-header-pin-map", kind_key))
                    .num_columns(2)
                    .spacing([16.0, 4.0])
                    .show(ui, |ui| {
                        let pad_labels = header_physical_pad_labels(
                            part.pinout,
                            part.positions_per_row,
                            part.rows,
                        );
                        for (pin, pad) in &preview {
                            ui.label(fonts::mono(pin).color(muted));
                            let shown = t!("libws.padmap.pad_n", number = pad);
                            let current = part
                                .pin_pad_map
                                .pads_for_pin(pin)
                                .and_then(|p| p.first().cloned());
                            egui::ComboBox::from_id_salt(("library-header-pad", pin.clone()))
                                .selected_text(shown)
                                .show_ui(ui, |ui| {
                                    for label in &pad_labels {
                                        if ui
                                            .selectable_label(
                                                current.as_deref() == Some(label.as_str()),
                                                t!("libws.padmap.pad_n", number = label),
                                            )
                                            .on_hover_text(t!("library.dock.header.mapping.tip"))
                                            .clicked()
                                        {
                                            state.pin_pad_map = Some({
                                                let mut map = state
                                                    .pin_pad_map
                                                    .clone()
                                                    .unwrap_or_else(|| part.pin_pad_map.clone());
                                                swap_pin_pad_on_strip(&mut map, pin, label);
                                                map
                                            });
                                        }
                                    }
                                })
                                .response
                                .named(&t!("libws.padmap.pad_for", pin = pin))
                                .on_hover_text(t!("library.dock.header.mapping.tip"));
                        }
                    });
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
                t!("library.dock.header.place_board"),
                t!("library.dock.header.place_board.tip"),
            )
        } else {
            (
                t!("library.dock.header.place"),
                t!("library.dock.header.place.tip"),
            )
        };
        if button::primary_button(ui, None, &label, &tip, Size::Normal, ready).clicked()
            && let Ok(part) = made
        {
            self.dock_header_place(kind, part, target);
        }
        ui.add_space(6.0);
    }

    fn dock_header_place(
        &mut self,
        kind: HeaderConnectorKind,
        part: GeneratedHeader,
        target: &str,
    ) {
        let at = crate::canvas::snap(if target == "board" {
            self.pcb.center
        } else {
            self.schematic.center
        });
        let sheet = self.dock_sheet(target);
        let value = match kind {
            HeaderConnectorKind::PinHeader => t!("library.dock.header.value.pin"),
            HeaderConnectorKind::Socket => t!("library.dock.header.value.socket"),
        };
        let params = crate::library_dock::with_sheet(
            json!({
                "target": target,
                "position": at,
                "symbol": part.symbol,
                "footprint": part.footprint,
                "notice": t!("library.dock.header.notice", name = part.name),
                "value": value,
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
    use crate::authoring::tests as authoring_tests;
    use crate::e2e::audit::fold_label;
    use crate::e2e::support::*;
    use crate::{App, Preferences};
    use pcbcraft_engine::Session;

    fn settle_header_panel(ctx: &egui::Context, app: &mut App) {
        for _ in 0..6 {
            frame(ctx, app, vec![], egui::Modifiers::NONE);
        }
    }

    fn dock_with_header_card() -> (egui::Context, App) {
        let shared = pcbcraft_mcp::shared(Session::default());
        let mut app = App::create(shared, Preferences::default(), None, None);
        app.refresh();
        app.tool_call("sample_design", json!({}));
        app.region().left_tab = "library".to_owned();
        let ctx = egui::Context::default();
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        settle_header_panel(&ctx, &mut app);
        (ctx, app)
    }

    fn open_pin_header_card(ctx: &egui::Context, app: &mut App) -> Result<(), String> {
        const CONNECTOR_CHIP: &str = "Show only connectors and headers. Click again to clear.";
        let chip = format!("button:{}", fold_label(CONNECTOR_CHIP));
        tap_id(ctx, app, &chip)?;
        let steady = waits_until(ctx, app, |app| {
            app.dock.requests_sent > 0 && app.dock.applied == app.dock.requests_sent
        });
        assert!(steady, "the dock finished listing connector parts");
        settle_header_panel(ctx, app);
        tap_id(ctx, app, "button:Pin header generator")?;
        settle_header_panel(ctx, app);
        Ok(())
    }

    fn press_header_chip(ctx: &egui::Context, app: &mut App, spoken: &str) -> Result<(), String> {
        tap_named_holding(ctx, app, spoken, egui::Modifiers::NONE)?;
        settle_header_panel(ctx, app);
        Ok(())
    }

    fn pick_pad_for_pin(
        ctx: &egui::Context,
        app: &mut App,
        pin: &str,
        pad: &str,
    ) -> Result<(), String> {
        let picker = format!("ComboBox Pad driven by pin {pin}");
        tap_named_holding(ctx, app, &picker, egui::Modifiers::NONE)?;
        frame(ctx, app, vec![], egui::Modifiers::NONE);
        authoring_tests::tap(ctx, app, &format!("Pad {pad}"))?;
        settle_header_panel(ctx, app);
        Ok(())
    }

    #[test]
    fn a_pin_header_card_opens_on_ten_positions_at_2_54_mm() -> Result<(), String> {
        let mut state = HeaderState::default();
        state.start(HeaderConnectorKind::PinHeader);
        assert_eq!(state.open_for_test(), Some(HeaderConnectorKind::PinHeader));
        assert_eq!(state.positions_for_test(), 10);
        let part = state.make(HeaderConnectorKind::PinHeader)?;
        assert!(part.name.starts_with("GEN-HDR-254-1x10-linear"));
        Ok(())
    }

    #[test]
    fn switching_to_two_rows_picks_a_dual_pinout() {
        let mut state = HeaderState::default();
        state.start(HeaderConnectorKind::Socket);
        state.set_rows(2);
        assert!(matches!(
            state.pinout,
            HeaderPinout::DualInterleaved | HeaderPinout::DualRowMajor
        ));
    }

    #[test]
    fn a_search_keeps_headers_when_the_word_matches() {
        assert_eq!(header_cards("header").len(), 1);
        assert_eq!(header_cards("").len(), 2);
    }

    #[test]
    fn a_custom_pin_pad_map_uses_a_custom_part_name_not_a_preset_pinout() -> Result<(), String> {
        let mut state = HeaderState::default();
        state.start(HeaderConnectorKind::PinHeader);
        state.positions = 5;
        let base = state.make(HeaderConnectorKind::PinHeader)?;
        let physical =
            header_physical_pad_labels(HeaderPinout::Linear, state.positions, state.rows);
        let mut map = base.pin_pad_map.clone();
        swap_pin_pad_on_strip(&mut map, "1", &physical[4]);
        state.pin_pad_map = Some(map);
        let part = state.make(HeaderConnectorKind::PinHeader)?;
        assert!(
            part.name.contains("-custom"),
            "part name should mark a custom map: {}",
            part.name
        );
        assert!(
            !part.footprint.description.contains("Pin 1 is"),
            "stored description should not state preset pin 1 placement"
        );
        Ok(())
    }

    #[test]
    fn set_positions_clears_a_custom_pin_pad_map() -> Result<(), String> {
        let mut state = HeaderState::default();
        state.start(HeaderConnectorKind::PinHeader);
        let part = state.make(HeaderConnectorKind::PinHeader)?;
        let physical = header_physical_pad_labels(part.pinout, part.positions_per_row, part.rows);
        let mut map = part.pin_pad_map.clone();
        swap_pin_pad_on_strip(&mut map, "1", physical[1].as_str());
        swap_pin_pad_on_strip(&mut map, "2", physical[0].as_str());
        state.pin_pad_map = Some(map);
        state.set_positions(16);
        assert!(state.pin_pad_map.is_none());
        let after = state.make(HeaderConnectorKind::PinHeader)?;
        assert_eq!(after.positions_per_row, 16);
        assert!(after.name.contains("1x16"));
        Ok(())
    }

    #[test]
    fn changing_positions_clears_a_custom_pin_pad_map() -> Result<(), String> {
        let (ctx, mut app) = dock_with_header_card();
        open_pin_header_card(&ctx, &mut app)?;
        pick_pad_for_pin(&ctx, &mut app, "1", "2")?;
        assert!(
            app.dock.header.has_custom_pin_pad_map_for_test(),
            "the picker should store a custom pin to pad map"
        );
        assert!(
            paints_text_tall(&ctx, &mut app, "pin to pad map edited")?,
            "the form should name the edited map before positions change"
        );
        press_header_chip(&ctx, &mut app, "Button 16")?;
        assert_eq!(app.dock.header.positions_for_test(), 16);
        assert!(
            !app.dock.header.has_custom_pin_pad_map_for_test(),
            "changing positions on a chip must clear a custom pin to pad map"
        );
        assert!(
            paints_text_tall(
                &ctx,
                &mut app,
                "Makes GEN-HDR-254-1x16-linear, pinout Linear 1 to N"
            )?,
            "the form should show the preset pinout after the map is cleared"
        );
        assert!(
            !paints_text_tall(&ctx, &mut app, "pin to pad map edited")?,
            "the custom map summary should be gone"
        );
        let before = app.project.components.len();
        tap_id(&ctx, &mut app, "button:Place on schematic")?;
        settle_header_panel(&ctx, &mut app);
        assert_eq!(
            app.project.components.len(),
            before + 1,
            "Place should stay enabled after positions change: {}",
            app.message
        );
        Ok(())
    }
}
