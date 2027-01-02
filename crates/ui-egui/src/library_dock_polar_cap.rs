//! Electrolytic and tantalum capacitor generators in the Library dock (issue #975).
//!
//! Context: `generate_electrolytic` and `generate_tantalum` build a generic symbol and footprint
//! from capacitance, voltage rating and a named pinout. The dock lists one card each. Place passes
//! symbol, footprint, value and rating parameters through `part.place` in one undo step.
//!
//! # Rules
//! - Ratings are only what the person enters; invalid input is refused in plain text.
//! - Pinout names are fixed choices; the pin map shows pin to pad before Place.
//! - Electrolytic cards show the land body size the generator will use before Place.
//!
//! # Dependencies
//! - crates/library/src/polarized_capacitor_generator.rs
//! - crates/engine/src/authoring.rs
//! - `part.place`
//! - crates/ui-egui/src/library_dock_passive.rs (value chips and E series)
//!
//! # Do not
//! - Offer a package or pinout the generator does not know.

use crate::library_dock_passive::{SERIES, decade_values, nearest, tolerance_for, value_text};
use crate::ui_kit::button::{self, Size};
use crate::{App, Tab, fonts, t};
use pcbcraft_library::passive_series::{ESeries, PassiveKind};
use pcbcraft_library::polarized_capacitor_generator::offered_pinouts;
use pcbcraft_library::{
    ELECTROLYTIC_PITCHES, GeneratedPolarCap, POLAR_CAP_PINOUTS, PolarCapKind, PolarCapPinout,
    TANTALUM_CASES, electrolytic_land_dims, generate_electrolytic, generate_tantalum,
};
use serde_json::json;

const VOLTAGES: [&str; 8] = [
    "6.3 V", "10 V", "16 V", "25 V", "35 V", "50 V", "63 V", "100 V",
];

/// State for the open electrolytic or tantalum generator card.
pub(crate) struct PolarCapState {
    open: Option<PolarCapKind>,
    series: ESeries,
    exp: i32,
    value: f64,
    voltage: &'static str,
    pitch: &'static str,
    case_code: &'static str,
    pinout_electrolytic: &'static str,
    pinout_tantalum: &'static str,
}

impl Default for PolarCapState {
    fn default() -> Self {
        Self {
            open: None,
            series: ESeries::E12,
            exp: -6,
            value: 1e-6,
            voltage: "16 V",
            pitch: "P2.5",
            case_code: "B",
            pinout_electrolytic: POLAR_CAP_PINOUTS[0].id,
            pinout_tantalum: POLAR_CAP_PINOUTS[0].id,
        }
    }
}

/// Largest chip tantalum capacitance listed in the dock (cases A to D, typical catalog).
const TANTALUM_DOCK_MAX_F: f64 = 470e-6;

/// Capacitance decades offered on the value row for one polar capacitor kind.
fn decades(kind: PolarCapKind) -> std::ops::RangeInclusive<i32> {
    match kind {
        PolarCapKind::Electrolytic => -9..=-3,
        PolarCapKind::Tantalum => -9..=-4,
    }
}

/// Whether a capacitance appears on the value row for one polar capacitor kind.
fn value_row_offers(kind: PolarCapKind, value_f: f64) -> bool {
    match kind {
        PolarCapKind::Electrolytic => true,
        PolarCapKind::Tantalum => value_f <= TANTALUM_DOCK_MAX_F,
    }
}

/// Every selectable capacitance for a kind across series and decades.
#[cfg(test)]
fn offered_capacitances(kind: PolarCapKind) -> Vec<f64> {
    let mut out = Vec::new();
    for exp in decades(kind) {
        for (series, _) in SERIES {
            for v in decade_values(series, exp) {
                if value_row_offers(kind, v) {
                    out.push(v);
                }
            }
        }
    }
    out.sort_by(|a, b| a.total_cmp(b));
    out.dedup_by(|a, b| (*a / *b - 1.0).abs() < 1e-9);
    out
}

fn query_has_cap_word(q: &str) -> bool {
    q == "cap" || q.split_whitespace().any(|token| token == "cap")
}

fn polar_cap_keyword_matches(q: &str, keyword: &str) -> bool {
    if keyword == "cap" {
        return query_has_cap_word(q);
    }
    keyword.contains(q) || q.contains(keyword)
}

pub(crate) fn polar_cap_cards(query: &str) -> Vec<PolarCapKind> {
    let q = query.trim().to_lowercase();
    let mut out = Vec::new();
    let cards: [(PolarCapKind, &[&str]); 2] = [
        (
            PolarCapKind::Electrolytic,
            &[
                "electrolytic",
                "radial",
                "ecap",
                "polarized",
                "polarised",
                "capacitor",
                "cap",
            ],
        ),
        (
            PolarCapKind::Tantalum,
            &["tantalum", "polarized", "polarised", "capacitor", "cap"],
        ),
    ];
    for (kind, words) in cards {
        if q.is_empty() || words.iter().any(|w| polar_cap_keyword_matches(&q, w)) {
            out.push(kind);
        }
    }
    out
}

fn pinout_label(pinout: &PolarCapPinout) -> String {
    if pinout.positive_pad == "1" {
        t!("library.dock.polar_cap.pinout.positive_pad_1")
    } else {
        t!("library.dock.polar_cap.pinout.positive_pad_2")
    }
}

fn format_electrolytic_body_mm(mm: f64) -> String {
    let rounded = (mm * 10.0).round() / 10.0;
    if (rounded.fract()).abs() < 1e-6 {
        format!("{rounded:.0}")
    } else {
        format!("{rounded:.1}")
    }
}

fn pin_map_text(pinout: &PolarCapPinout) -> String {
    t!(
        "library.dock.polar_cap.pin_map",
        pin1 = pinout.pin1_name,
        pad1 = "1",
        pin2 = pinout.pin2_name,
        pad2 = "2"
    )
}

impl PolarCapState {
    #[cfg(test)]
    pub(crate) fn open_for_test(&self) -> Option<PolarCapKind> {
        self.open
    }

    pub(crate) fn is_open(&self, kind: PolarCapKind) -> bool {
        self.open == Some(kind)
    }

    pub(crate) fn close(&mut self) {
        self.open = None;
    }

    pub(crate) fn start(&mut self, kind: PolarCapKind) {
        self.open = Some(kind);
        self.series = ESeries::E12;
        self.exp = -6;
        self.value = nearest(&decade_values(self.series, self.exp), 1e-6);
    }

    pub(crate) fn set_series(&mut self, series: ESeries) {
        self.series = series;
        self.value = nearest(&decade_values(series, self.exp), self.value);
    }

    pub(crate) fn set_decade(&mut self, exp: i32) {
        self.exp = exp;
        if let Some(first) = decade_values(self.series, exp).first() {
            self.value = *first;
        }
    }

    pub(crate) fn pinout(&self, kind: PolarCapKind) -> &'static PolarCapPinout {
        let id = match kind {
            PolarCapKind::Electrolytic => self.pinout_electrolytic,
            PolarCapKind::Tantalum => self.pinout_tantalum,
        };
        offered_pinouts()
            .iter()
            .find(|p| p.id == id)
            .unwrap_or(&POLAR_CAP_PINOUTS[0])
    }

    pub(crate) fn make(&self, kind: PolarCapKind) -> Result<GeneratedPolarCap, String> {
        let pinout = self.pinout(kind);
        match kind {
            PolarCapKind::Electrolytic => {
                generate_electrolytic(self.value, self.voltage, self.pitch, pinout.id)
            }
            PolarCapKind::Tantalum => {
                generate_tantalum(self.value, self.voltage, self.case_code, pinout.id)
            }
        }
    }

    pub(crate) fn value_label(&self) -> String {
        value_text(PassiveKind::Capacitor, self.value)
    }
}

impl App {
    pub(crate) fn dock_polar_cap_wanted(&self, query: &str) -> Vec<PolarCapKind> {
        if self.dock.tag.is_some() {
            return Vec::new();
        }
        polar_cap_cards(query)
            .into_iter()
            .filter(|_| self.kind_allows("capacitor"))
            .collect()
    }

    pub(crate) fn dock_polar_cap_toggle(&mut self, kind: PolarCapKind) {
        if self.dock.polar_cap.is_open(kind) {
            self.dock.polar_cap.close();
        } else {
            self.dock.passive.close();
            self.dock.series.close();
            self.dock.network.close();
            self.dock.led_tvs.close();
            self.dock.inductor.close();
            self.dock.header.close();
            self.dock.polar_cap.start(kind);
        }
    }

    pub(crate) fn dock_polar_cap_panel(&mut self, ui: &mut egui::Ui, kind: PolarCapKind) {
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
            let state = &mut self.dock.polar_cap;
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
                ui.label(fonts::caption(t!("library.dock.passive.range")).color(muted));
                for exp in decades(kind) {
                    let low = 10f64.powi(exp);
                    let text = value_text(PassiveKind::Capacitor, low);
                    let tip = t!(
                        "library.dock.passive.range.tip",
                        low = text,
                        high = value_text(PassiveKind::Capacitor, low * 10.0)
                    );
                    if chip(ui, &text, &tip, state.exp == exp) {
                        state.set_decade(exp);
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(fonts::caption(t!("library.dock.passive.value_label")).color(muted));
                for v in decade_values(state.series, state.exp) {
                    if !value_row_offers(kind, v) {
                        continue;
                    }
                    let text = value_text(PassiveKind::Capacitor, v);
                    let tip = t!("library.dock.passive.value.tip", value = text);
                    let on = (state.value / v - 1.0).abs() < 1e-9;
                    if chip(ui, &text, &tip, on) {
                        state.value = v;
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(fonts::caption(t!("library.dock.polar_cap.voltage")).color(muted));
                for v in VOLTAGES {
                    let tip = t!("library.dock.polar_cap.voltage.tip", rating = v);
                    if chip(ui, v, &tip, state.voltage == v) {
                        state.voltage = v;
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(fonts::caption(t!("library.dock.passive.package")).color(muted));
                match kind {
                    PolarCapKind::Electrolytic => {
                        for code in ELECTROLYTIC_PITCHES {
                            let tip = t!("library.dock.polar_cap.pitch.tip", pitch = code);
                            if chip(ui, code, &tip, state.pitch == code) {
                                state.pitch = code;
                            }
                        }
                    }
                    PolarCapKind::Tantalum => {
                        for code in TANTALUM_CASES {
                            let tip = t!("library.dock.polar_cap.case.tip", case = code);
                            if chip(ui, code, &tip, state.case_code == code) {
                                state.case_code = code;
                            }
                        }
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(fonts::caption(t!("library.dock.polar_cap.pinout")).color(muted));
                for pinout in offered_pinouts() {
                    let name = pinout_label(pinout);
                    let id = pinout.id;
                    let on = match kind {
                        PolarCapKind::Electrolytic => state.pinout_electrolytic == id,
                        PolarCapKind::Tantalum => state.pinout_tantalum == id,
                    };
                    if chip(ui, &name, &name, on) {
                        match kind {
                            PolarCapKind::Electrolytic => state.pinout_electrolytic = id,
                            PolarCapKind::Tantalum => state.pinout_tantalum = id,
                        }
                    }
                }
            });
            let pinout = state.pinout(kind);
            ui.label(fonts::caption(pin_map_text(pinout)).color(muted));
        });
        let made = self.dock.polar_cap.make(kind);
        match &made {
            Ok(part) => {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(t!(
                            "library.dock.polar_cap.makes",
                            name = part.generic_name,
                            value = self.dock.polar_cap.value_label(),
                            voltage = part.voltage_rating
                        ))
                        .strong(),
                    )
                    .truncate(),
                );
                if kind == PolarCapKind::Electrolytic
                    && let Ok((_, body_l, body_w)) = electrolytic_land_dims(
                        self.dock.polar_cap.value,
                        self.dock.polar_cap.voltage,
                        self.dock.polar_cap.pitch,
                    )
                {
                    let length = format_electrolytic_body_mm(body_l);
                    let width = format_electrolytic_body_mm(body_w);
                    ui.label(fonts::caption(t!(
                        "library.dock.polar_cap.body_size",
                        length = length,
                        width = width
                    )))
                    .on_hover_text(t!("library.dock.polar_cap.body_size.tip"));
                }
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
            self.dock_polar_cap_place(part, target);
        }
        ui.add_space(6.0);
    }

    fn dock_polar_cap_place(&mut self, part: GeneratedPolarCap, target: &str) {
        let at = crate::canvas::snap(if target == "board" {
            self.pcb.center
        } else {
            self.schematic.center
        });
        let sheet = self.dock_sheet(target);
        let value = format!(
            "{} {}",
            self.dock.polar_cap.value_label(),
            part.voltage_rating
        );
        let params = crate::library_dock::with_sheet(
            json!({
                "target": target,
                "position": at,
                "symbol": part.symbol,
                "footprint": part.footprint,
                "notice": t!("library.dock.polar_cap.notice", name = part.generic_name),
                "value": value,
                "parameters": part.parameters,
            }),
            sheet,
        );
        self.run("part.place", params);
        self.dock_after_place(target);
    }

    #[cfg(test)]
    pub(crate) fn dock_polar_cap_place_for_test(&mut self, part: GeneratedPolarCap, target: &str) {
        self.dock_polar_cap_place(part, target);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_electrolytic_card_opens_and_makes_a_part() -> Result<(), String> {
        let mut state = PolarCapState::default();
        state.start(PolarCapKind::Electrolytic);
        assert_eq!(state.open_for_test(), Some(PolarCapKind::Electrolytic));
        let part = state.make(PolarCapKind::Electrolytic)?;
        assert!(part.generic_name.starts_with("GEN-ECAP"));
        Ok(())
    }

    #[test]
    fn a_tantalum_card_makes_a_part_with_voltage_stored() -> Result<(), String> {
        let mut state = PolarCapState::default();
        state.start(PolarCapKind::Tantalum);
        let part = state.make(PolarCapKind::Tantalum)?;
        assert_eq!(part.voltage_rating, "16 V");
        assert!(part.generic_name.contains("GEN-TANT"));
        Ok(())
    }

    #[test]
    fn card_choices_fill_parameters_for_part_place() -> Result<(), String> {
        let mut state = PolarCapState::default();
        state.start(PolarCapKind::Electrolytic);
        state.voltage = "50 V";
        state.pitch = "P5.0";
        let part = state.make(PolarCapKind::Electrolytic)?;
        assert_eq!(
            part.parameters.get("voltage_rating").map(String::as_str),
            Some("50 V")
        );
        assert_eq!(
            part.parameters.get("package").map(String::as_str),
            Some("P5.0")
        );
        assert!(part.parameters.contains_key("value_f"));
        Ok(())
    }

    #[test]
    fn polar_cap_search_finds_both_generators() {
        assert_eq!(polar_cap_cards("").len(), 2);
        assert!(polar_cap_cards("electrolytic").contains(&PolarCapKind::Electrolytic));
    }

    fn polar_cap_both_kinds(query: &str) -> Vec<PolarCapKind> {
        let found = polar_cap_cards(query);
        assert_eq!(found.len(), 2, "query {query}");
        assert!(found.contains(&PolarCapKind::Electrolytic), "query {query}");
        assert!(found.contains(&PolarCapKind::Tantalum), "query {query}");
        found
    }

    #[test]
    fn searching_polarized_shows_electrolytic_and_tantalum_cards() {
        polar_cap_both_kinds("polarized");
    }

    #[test]
    fn searching_polarised_shows_electrolytic_and_tantalum_cards() {
        polar_cap_both_kinds("polarised");
    }

    #[test]
    fn searching_tantalum_shows_only_tantalum_card() {
        assert_eq!(polar_cap_cards("tantalum"), vec![PolarCapKind::Tantalum]);
    }

    #[test]
    fn both_polarized_spellings_are_covered_in_tests() {
        for query in ["polarized", "polarised"] {
            polar_cap_both_kinds(query);
        }
    }

    #[test]
    fn polar_cap_search_matches_capacitor_and_cap_queries() {
        for query in ["capacitor", "cap"] {
            let found = polar_cap_cards(query);
            assert_eq!(found.len(), 2, "query {query}");
            assert!(found.contains(&PolarCapKind::Electrolytic), "query {query}");
            assert!(found.contains(&PolarCapKind::Tantalum), "query {query}");
        }
    }

    #[test]
    fn escape_shows_neither_polar_cap_card() {
        assert!(polar_cap_cards("escape").is_empty());
    }

    #[test]
    fn capture_shows_neither_polar_cap_card() {
        assert!(polar_cap_cards("capture").is_empty());
    }

    #[test]
    fn ecap_shows_electrolytic_not_tantalum() {
        let found = polar_cap_cards("ecap");
        assert_eq!(
            found,
            vec![PolarCapKind::Electrolytic],
            "ecap should match electrolytic only"
        );
    }

    #[test]
    fn ten_uf_cap_as_separate_word_shows_both_polar_cap_cards() {
        let found = polar_cap_cards("10uF cap");
        assert_eq!(found.len(), 2, "10uF cap");
        assert!(found.contains(&PolarCapKind::Electrolytic));
        assert!(found.contains(&PolarCapKind::Tantalum));
    }

    #[test]
    fn each_capacitor_kind_has_its_own_value_range_in_the_dock() {
        let electrolytic = decades(PolarCapKind::Electrolytic);
        let tantalum = decades(PolarCapKind::Tantalum);
        assert_ne!(*electrolytic.end(), *tantalum.end());
        assert!(electrolytic.contains(&-3));
        assert!(tantalum.contains(&-4));
        assert!(!tantalum.contains(&-3));
    }

    #[test]
    fn tantalum_card_does_not_offer_unrealistic_values_for_cases_a_to_d() {
        let values = offered_capacitances(PolarCapKind::Tantalum);
        let hundred_uf = 1e-4;
        assert!(
            values.iter().any(|v| (*v / hundred_uf - 1.0).abs() < 1e-9),
            "tantalum should list 100 uF"
        );
        assert!(
            values.iter().all(|v| *v <= TANTALUM_DOCK_MAX_F + 1e-12),
            "tantalum must not list above the dock maximum"
        );
        assert!(
            values.iter().all(|v| *v < 1e-3),
            "tantalum must stay below 1000 uF"
        );
        let five_sixty_uf = 560e-6;
        assert!(
            !values
                .iter()
                .any(|v| (*v / five_sixty_uf - 1.0).abs() < 1e-9),
            "tantalum must not list E12 values above the dock maximum"
        );
    }

    #[test]
    fn electrolytic_card_still_offers_1000_uf_and_up() {
        let values = offered_capacitances(PolarCapKind::Electrolytic);
        let thousand_uf = 1e-3;
        assert!(
            values.iter().any(|v| (*v / thousand_uf - 1.0).abs() < 1e-9),
            "electrolytic should list 1000 uF"
        );
        assert!(
            values.iter().any(|v| *v > thousand_uf),
            "electrolytic should list values above 1000 uF"
        );
    }

    #[test]
    fn offered_capacitance_range_is_checked_for_each_kind() {
        for kind in [PolarCapKind::Electrolytic, PolarCapKind::Tantalum] {
            let list = offered_capacitances(kind);
            assert!(!list.is_empty(), "{kind:?} should offer values");
            for exp in decades(kind) {
                let low = 10f64.powi(exp);
                let high = low * 10.0;
                assert!(
                    list.iter().any(|v| *v >= low && *v < high),
                    "{kind:?} should offer a value in decade 10^{exp}"
                );
            }
        }
    }

    fn library_tab_markdown() -> Result<String, String> {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/library-tab.md");
        std::fs::read_to_string(&path).map_err(|e| format!("docs/library-tab.md is missing: {e}"))
    }

    fn passive_generator_section(text: &str) -> Result<&str, String> {
        let heading = "## Make a resistor, capacitor or inductor from a value";
        let after = text
            .split(heading)
            .nth(1)
            .ok_or_else(|| format!("{heading} section missing from library-tab.md"))?;
        Ok(after.split("\n## ").next().unwrap_or(after))
    }

    #[test]
    fn electrolytic_and_tantalum_ranges_in_library_tab_doc_match_the_dock() -> Result<(), String> {
        use pcbcraft_library::passive_series::PassiveKind;
        let text = library_tab_markdown()?;
        let section = passive_generator_section(&text)?;
        let electrolytic = offered_capacitances(PolarCapKind::Electrolytic);
        let tantalum = offered_capacitances(PolarCapKind::Tantalum);
        let e_min = value_text(PassiveKind::Capacitor, electrolytic[0]);
        let t_min = value_text(PassiveKind::Capacitor, tantalum[0]);
        let t_max = value_text(
            PassiveKind::Capacitor,
            *tantalum
                .last()
                .ok_or_else(|| "tantalum offered capacitances must not be empty".to_string())?,
        );
        let lower = section.to_lowercase();
        assert!(
            lower.contains("electrolytic capacitor generator"),
            "library-tab.md should name the electrolytic generator"
        );
        assert!(
            lower.contains("tantalum capacitor generator"),
            "library-tab.md should name the tantalum generator"
        );
        assert!(
            section.contains(&e_min),
            "library-tab.md electrolytic minimum should match the dock ({e_min})"
        );
        assert!(
            section.contains("just under 10 mF"),
            "library-tab.md electrolytic maximum should match the dock decade limit"
        );
        assert!(
            section.contains(&t_min),
            "library-tab.md tantalum minimum should match the dock ({t_min})"
        );
        assert!(
            section.contains(&t_max),
            "library-tab.md tantalum maximum should match the dock ({t_max})"
        );
        Ok(())
    }

    #[test]
    fn under_100uf_limit_documented_only_for_chip_capacitor_generator() -> Result<(), String> {
        let text = library_tab_markdown()?;
        let section = passive_generator_section(&text)?;
        let lower = section.to_lowercase();
        assert!(
            lower.contains("chip capacitor generator"),
            "library-tab.md should call out the chip capacitor generator"
        );
        assert!(
            lower.contains("just under 100 uf"),
            "library-tab.md should keep the chip capacitor upper limit"
        );
        assert!(
            !lower.contains("capacitors from 1 pf"),
            "library-tab.md should not read as one capacitor limit for every generator"
        );
        assert!(
            lower.contains("just under 10 mf"),
            "library-tab.md should document a higher electrolytic range than the chip generator"
        );
        Ok(())
    }

    #[test]
    fn schematic_place_adds_one_component_for_a_generated_electrolytic() -> Result<(), String> {
        use crate::Preferences;
        use pcbcraft_engine::Session;
        use pcbcraft_mcp::shared;

        let shared = shared(Session::default());
        let mut app = App::create(shared, Preferences::default(), None, None);
        app.refresh();
        assert!(app.tool_call("sample_design", json!({})));
        let part = generate_electrolytic(10e-6, "16 V", "P2.5", "positive_pad_1")?;
        let before = app.project.components.len();
        app.dock_polar_cap_place_for_test(part, "schematic");
        assert_eq!(
            app.project.components.len(),
            before + 1,
            "part.place should add one schematic component"
        );
        Ok(())
    }
}
