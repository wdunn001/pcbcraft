//! Design rules tab: fabrication preset picker, one field per limit, check strictness, custom checks.
//!
//! # Rules
//! - A missing limit reads "not set". A button records a starting number.
//! - A preset writes every number in one undo step (`rules.preset_apply`). A hand edit writes one key (`board.rules.set`).
//! - The origin word is "preset NAME" while the number still equals the preset value.
//!
//! # Dependencies
//! - crates/doc/src/fab.rs (`FabRules`, `fab_preset`, `fab_preset_list`)
//! - crates/engine/src/lib.rs
//! - `rules.preset_apply`
//! - crates/engine/src/lib.rs
//! - `board.rules.set`
//! - crates/engine/src/lib.rs
//! - `board.layer_connection.set`
//! - crates/doc/src/layer_connection.rs
//! - crates/engine/src/lib.rs
//! - `rules.severity`
//! - crates/engine/src/lib.rs
//! - `checks.custom_add`
//! - crates/engine/src/lib.rs
//! - `checks.custom_remove`
//! - crates/ui-egui/src/lib.rs (`CUSTOM_MEASURES`, `custom_measure_line`, `human_code`)
//!
//! # Do not
//! - Hold limit numbers here; `FIELDS` names keys, the project holds values.
use super::{
    NAME_WIDTH, NUMBER_WIDTH, SELECT_NARROW, SELECT_WIDE, control_width, ghost, mm_spec, note, num,
    secondary,
};
use crate::ui_kit::button::{Size, secondary_button};
use crate::ui_kit::card::card;
use crate::ui_kit::form_row::{FormWidth, form_row};
use crate::ui_kit::number_field::NumberSpec;
use crate::ui_kit::rows::{table_head, table_row};
use crate::ui_kit::select::select;
use crate::{App, CUSTOM_MEASURES, custom_measure_line, human_code, theme};
use pcbcraft_doc::{
    FabRules, LayerConnection, LayerConnectionMethod, ViaRivet, fab_preset, fab_preset_list,
};
use pcbcraft_text::t;
use serde_json::{Value, json};

/// What kind of number a limit holds, for its range and unit.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// Millimetres, 0.001 to 100.
    Mm,
    /// A plain ratio, 1 to 50.
    Ratio,
    /// Millimetres, 0 to 0.5.
    Plating,
}

/// One fabrication limit: the `board.rules.set` key, the number recorded when the
/// person presses Set a limit, and its kind.
struct Field {
    key: &'static str,
    start: f64,
    kind: Kind,
}

const fn f(key: &'static str, start: f64, kind: Kind) -> Field {
    Field { key, start, kind }
}

/// Copper card: the narrowest track, the gaps and rings that keep copper buildable.
const COPPER: [Field; 6] = [
    f("min_track", 0.15, Kind::Mm),
    f("min_space", 0.15, Kind::Mm),
    f("min_ring_via", 0.13, Kind::Mm),
    f("min_ring_pth", 0.15, Kind::Mm),
    f("edge_routed", 0.3, Kind::Mm),
    f("edge_vscore", 0.4, Kind::Mm),
];

/// Drilling card.
const DRILLING: [Field; 9] = [
    f("min_drill", 0.3, Kind::Mm),
    f("min_npth", 0.5, Kind::Mm),
    f("hole_to_hole_via", 0.25, Kind::Mm),
    f("hole_to_hole_pad", 0.5, Kind::Mm),
    f("hole_to_copper_via", 0.25, Kind::Mm),
    f("hole_to_copper_pth", 0.25, Kind::Mm),
    f("hole_to_copper_npth", 0.25, Kind::Mm),
    f("max_aspect_ratio", 10.0, Kind::Ratio),
    f("plating_allowance", 0.1, Kind::Plating),
];

/// Mask and silkscreen card.
const MASK_SILK: [Field; 4] = [
    f("silk_line", 0.15, Kind::Mm),
    f("silk_text_height", 0.8, Kind::Mm),
    f("silk_to_pad", 0.15, Kind::Mm),
    f("mask_dam", 0.1, Kind::Mm),
];

/// Check codes whose strictness the person may change on this tab.
const STRICTNESS: [&str; 7] = [
    "clearance",
    "copper_short",
    "board_edge",
    "track_width",
    "track_length",
    "unrouted",
    "missing_footprint",
];

/// A limit as a plain number, read by its key.
fn rule_value(rules: &FabRules, key: &str) -> Option<f64> {
    serde_json::to_value(rules)
        .ok()
        .and_then(|v| v.get(key).and_then(Value::as_f64))
}

/// Where a limit came from: the named preset while the number still equals the
/// preset's own, otherwise the person who typed it.
fn origin(rules: &FabRules, key: &str, value: f64) -> String {
    if let Some(name) = rules.preset.as_deref()
        && let Some(preset) = fab_preset(name)
        && rule_value(&preset.rules, key).is_some_and(|p| (p - value).abs() < 1e-9)
    {
        return t!("settings.project.origin.preset", name = name);
    }
    t!("settings.project.origin.yours")
}

/// Height the cards of a side by side pair should share, from the frame before.
fn pair_height(ui: &egui::Ui, key: &str) -> f32 {
    ui.data(|d| d.get_temp::<[f32; 2]>(egui::Id::new(key)))
        .map_or(0.0, |h| h[0].max(h[1]))
}

/// Minimum height of a card body so the card is `total` high.
fn body_height(total: f32) -> f32 {
    (total - crate::ui_kit::card::CARD_HEADER_HEIGHT - 2.0 * theme::SPACE[1] - 2.0 * theme::BORDER)
        .max(0.0)
}

/// Remember how high one card of a pair came out.
fn remember_height(ui: &egui::Ui, key: &str, side: usize, height: f32) {
    let id = egui::Id::new(key);
    let mut heights: [f32; 2] = ui.data(|d| d.get_temp(id)).unwrap_or([0.0; 2]);
    heights[side] = height;
    ui.data_mut(|d| d.insert_temp(id, heights));
}

impl App {
    /// The Design rules tab.
    ///
    /// # Rules
    /// - A preset runs `rules.preset_apply` (one undo step); a field runs `board.rules.set`.
    ///
    /// # Dependencies
    /// - crates/doc/src/fab.rs
    ///
    /// # Do not
    /// - Write limits into the project directly.
    pub(super) fn settings_rules(&mut self, ui: &mut egui::Ui) {
        self.settings_preset(ui);
        ui.add_space(theme::SPACE[1]);
        self.settings_layer_connection(ui);
        ui.add_space(theme::SPACE[1]);
        let rules = self.project.board.rules.clone().unwrap_or_default();
        let paired = ui.available_width() >= 520.0;
        if paired {
            ui.columns(2, |columns| {
                let shared = pair_height(&columns[0], "ps-rules-pair-1");
                let made = self.settings_rules_copper(&mut columns[0], &rules, shared);
                remember_height(
                    &columns[0],
                    "ps-rules-pair-1",
                    0,
                    made.response.rect.height(),
                );
                let made = self.settings_rules_drilling(&mut columns[1], &rules, shared);
                remember_height(
                    &columns[1],
                    "ps-rules-pair-1",
                    1,
                    made.response.rect.height(),
                );
            });
        } else {
            self.settings_rules_copper(ui, &rules, 0.0);
            ui.add_space(theme::SPACE[1]);
            self.settings_rules_drilling(ui, &rules, 0.0);
        }
        ui.add_space(theme::SPACE[1]);
        if paired {
            ui.columns(2, |columns| {
                let shared = pair_height(&columns[0], "ps-rules-pair-2");
                let made = self.settings_rules_mask(&mut columns[0], &rules, shared);
                remember_height(
                    &columns[0],
                    "ps-rules-pair-2",
                    0,
                    made.response.rect.height(),
                );
                let made = self.settings_rules_strict(&mut columns[1], shared);
                remember_height(
                    &columns[1],
                    "ps-rules-pair-2",
                    1,
                    made.response.rect.height(),
                );
            });
        } else {
            self.settings_rules_mask(ui, &rules, 0.0);
            ui.add_space(theme::SPACE[1]);
            self.settings_rules_strict(ui, 0.0);
        }
        ui.add_space(theme::SPACE[1]);
        self.settings_custom_rules(ui);
    }

    fn settings_rules_copper(
        &mut self,
        ui: &mut egui::Ui,
        rules: &FabRules,
        shared: f32,
    ) -> egui::InnerResponse<()> {
        card(
            ui,
            &t!("settings.project.rules.copper"),
            None,
            |_| {},
            |ui| {
                if shared > 0.0 {
                    ui.set_min_height(body_height(shared));
                }
                let name = t!("settings.project.rules.clearance");
                if let Some(v) = form_row(
                    ui,
                    FormWidth::Page,
                    &name,
                    Some(&t!("settings.project.rules.clearance.hint")),
                    None,
                    |ui| {
                        let mut spec = mm_spec(0.001, 100.0);
                        spec.width = control_width(ui, NUMBER_WIDTH);
                        num(
                            ui,
                            "ps-clearance",
                            self.project.board.clearance,
                            &spec,
                            &name,
                            &t!("settings.project.rules.clearance.tip"),
                        )
                    },
                ) {
                    self.settings_run("board.rules.set", json!({"clearance": v}));
                }
                self.fab_rows(ui, &COPPER, rules);
            },
        )
    }

    fn settings_rules_drilling(
        &mut self,
        ui: &mut egui::Ui,
        rules: &FabRules,
        shared: f32,
    ) -> egui::InnerResponse<()> {
        card(
            ui,
            &t!("settings.project.rules.drilling"),
            None,
            |_| {},
            |ui| {
                if shared > 0.0 {
                    ui.set_min_height(body_height(shared));
                }
                self.fab_rows(ui, &DRILLING, rules);
            },
        )
    }

    fn settings_rules_mask(
        &mut self,
        ui: &mut egui::Ui,
        rules: &FabRules,
        shared: f32,
    ) -> egui::InnerResponse<()> {
        card(
            ui,
            &t!("settings.project.rules.mask"),
            None,
            |_| {},
            |ui| {
                if shared > 0.0 {
                    ui.set_min_height(body_height(shared));
                }
                self.fab_rows(ui, &MASK_SILK, rules);
            },
        )
    }

    fn settings_rules_strict(&mut self, ui: &mut egui::Ui, shared: f32) -> egui::InnerResponse<()> {
        card(
            ui,
            &t!("settings.project.rules.strict"),
            None,
            |_| {},
            |ui| {
                if shared > 0.0 {
                    ui.set_min_height(body_height(shared));
                }
                note(ui, t!("settings.project.rules.strict.intro"));
                self.severity_rows(ui, &STRICTNESS);
            },
        )
    }

    fn push_layer_connection(&mut self, next: LayerConnection) {
        if let Ok(body) = serde_json::to_value(&next) {
            self.settings_run("board.layer_connection.set", body);
        }
    }

    /// How vias join the two board sides: plated holes, rivets or soldered wire.
    fn settings_layer_connection(&mut self, ui: &mut egui::Ui) {
        let conn = self.project.board.layer_connection.clone();
        card(
            ui,
            &t!("settings.project.layer_connection.title"),
            Some(&t!("settings.project.layer_connection.caption")),
            |_| {},
            |ui| {
                let methods = [
                    LayerConnectionMethod::Plated,
                    LayerConnectionMethod::Rivet,
                    LayerConnectionMethod::SolderedWire,
                ];
                let labels: Vec<String> = methods
                    .iter()
                    .map(|m| match m {
                        LayerConnectionMethod::Plated => {
                            t!("settings.project.layer_connection.plated")
                        }
                        LayerConnectionMethod::Rivet => {
                            t!("settings.project.layer_connection.rivet")
                        }
                        LayerConnectionMethod::SolderedWire => {
                            t!("settings.project.layer_connection.wire")
                        }
                    })
                    .collect();
                let options: Vec<&str> = labels.iter().map(String::as_str).collect();
                let mut at = methods.iter().position(|m| *m == conn.method).unwrap_or(0);
                let before = at;
                let name = t!("settings.project.layer_connection.method");
                form_row(ui, FormWidth::Page, &name, None, None, |ui| {
                    select(
                        ui,
                        "ps-layer-connection-method",
                        &mut at,
                        &options,
                        &name,
                        &t!("settings.project.layer_connection.method.tip"),
                        SELECT_WIDE,
                    );
                });
                if at != before {
                    let mut next = conn.clone();
                    next.method = methods[at].clone();
                    if next.method != LayerConnectionMethod::Rivet {
                        next.rivet.clear();
                        next.via_rivet = None;
                        next.rivet_clearance_mm = None;
                        next.rivet_flare_mm = None;
                    }
                    self.push_layer_connection(next);
                    return;
                }
                if conn.method != LayerConnectionMethod::Rivet {
                    return;
                }
                let mut next = conn.clone();
                let mut names = vec![t!("laser.rivet.none")];
                names.extend(next.rivet.iter().map(|r| r.name.clone()));
                let name_opts: Vec<&str> = names.iter().map(String::as_str).collect();
                let mut pick = next
                    .via_rivet
                    .as_ref()
                    .and_then(|n| name_opts.iter().position(|label| *label == n))
                    .unwrap_or(0);
                let pick_before = pick;
                form_row(
                    ui,
                    FormWidth::Page,
                    &t!("laser.rivet.used"),
                    None,
                    None,
                    |ui| {
                        select(
                            ui,
                            "ps-layer-connection-rivet",
                            &mut pick,
                            &name_opts,
                            &t!("laser.rivet.used"),
                            &t!("laser.rivet.used.tip"),
                            SELECT_WIDE,
                        );
                    },
                );
                if pick != pick_before {
                    next.via_rivet = (pick > 0).then(|| names[pick].clone());
                    self.push_layer_connection(next);
                    return;
                }
                let mm = NumberSpec {
                    unit: "mm",
                    min: 0.0,
                    max: 5.0,
                    step: 0.01,
                    places: 2,
                    width: control_width(ui, NUMBER_WIDTH),
                };
                let clearance = next.rivet_clearance_mm.unwrap_or(0.05);
                if let Some(v) = form_row(
                    ui,
                    FormWidth::Page,
                    &t!("settings.project.layer_connection.clearance"),
                    None,
                    None,
                    |ui| {
                        num(
                            ui,
                            "ps-rivet-clearance",
                            clearance,
                            &mm,
                            &t!("settings.project.layer_connection.clearance"),
                            &t!("settings.project.layer_connection.clearance.tip"),
                        )
                    },
                ) {
                    next.rivet_clearance_mm = Some(v);
                    self.push_layer_connection(next);
                    return;
                }
                let flare = next.rivet_flare_mm.unwrap_or(0.3);
                if let Some(v) = form_row(
                    ui,
                    FormWidth::Page,
                    &t!("settings.project.layer_connection.flare"),
                    None,
                    None,
                    |ui| {
                        num(
                            ui,
                            "ps-rivet-flare",
                            flare,
                            &mm,
                            &t!("settings.project.layer_connection.flare"),
                            &t!("settings.project.layer_connection.flare.tip"),
                        )
                    },
                ) {
                    next.rivet_flare_mm = Some(v);
                    self.push_layer_connection(next);
                    return;
                }
                egui::Grid::new("ps-layer-connection-rivet-grid")
                    .num_columns(5)
                    .spacing([8.0, 4.0])
                    .show(ui, |ui| {
                        ui.label(t!("laser.rivet.size"));
                        ui.label(t!("laser.rivet.barrel"));
                        ui.label(t!("laser.rivet.length"));
                        ui.label(t!("laser.rivet.head"));
                        ui.label(t!("laser.rivet.pad"));
                        ui.end_row();
                        let rivet_mm = NumberSpec {
                            unit: "mm",
                            min: 0.1,
                            max: 20.0,
                            step: 0.1,
                            places: 2,
                            width: control_width(ui, NUMBER_WIDTH),
                        };
                        for i in 0..next.rivet.len() {
                            let name = next.rivet[i].name.clone();
                            ui.label(&name);
                            let tip = t!("laser.rivet.used.tip");
                            let salt = ("ps-rivet-barrel", name.clone());
                            if let Some(v) =
                                num(ui, salt, next.rivet[i].barrel_mm, &rivet_mm, &name, &tip)
                            {
                                next.rivet[i].barrel_mm = v;
                                self.push_layer_connection(next.clone());
                            }
                            let salt = ("ps-rivet-length", name.clone());
                            if let Some(v) =
                                num(ui, salt, next.rivet[i].length_mm, &rivet_mm, &name, &tip)
                            {
                                next.rivet[i].length_mm = v;
                                self.push_layer_connection(next.clone());
                            }
                            let head = next.rivet[i].head_mm.unwrap_or(0.0);
                            let head_spec = NumberSpec {
                                unit: "mm",
                                min: 0.0,
                                max: 20.0,
                                step: 0.1,
                                places: 2,
                                width: control_width(ui, NUMBER_WIDTH),
                            };
                            let salt = ("ps-rivet-head", name.clone());
                            if let Some(v) = num(ui, salt, head, &head_spec, &name, &tip) {
                                next.rivet[i].head_mm = (v > 0.0).then_some(v);
                                self.push_layer_connection(next.clone());
                            }
                            let pad = next.rivet[i]
                                .pad_mm
                                .unwrap_or(next.rivet[i].barrel_mm * 2.0);
                            let salt = ("ps-rivet-pad", name.clone());
                            if let Some(v) = num(ui, salt, pad, &rivet_mm, &name, &tip) {
                                next.rivet[i].pad_mm = Some(v);
                                self.push_layer_connection(next.clone());
                            }
                            ui.end_row();
                        }
                    });
                if secondary_button(
                    ui,
                    None,
                    &t!("laser.rivet.add"),
                    &t!("laser.rivet.add.tip"),
                    Size::Small,
                    true,
                )
                .clicked()
                {
                    let number = next.rivet.len() + 1;
                    next.rivet.push(ViaRivet {
                        name: format!("rivet {number}"),
                        barrel_mm: 1.0,
                        length_mm: 3.0,
                        head_mm: None,
                        pad_mm: None,
                    });
                    self.push_layer_connection(next);
                }
            },
        );
    }

    /// The preset picker and the line saying where the preset's numbers come from.
    fn settings_preset(&mut self, ui: &mut egui::Ui) {
        let rules = self.project.board.rules.clone().unwrap_or_default();
        card(
            ui,
            &t!("settings.project.rules.preset"),
            Some(&t!("settings.project.rules.preset.caption")),
            |_| {},
            |ui| {
                let names = fab_preset_list();
                let mut labels: Vec<String> = vec![t!("settings.project.rules.preset.none")];
                labels.extend(names.iter().map(|n| (*n).to_owned()));
                let options: Vec<&str> = labels.iter().map(String::as_str).collect();
                let mut at = rules
                    .preset
                    .as_deref()
                    .and_then(|p| names.iter().position(|n| *n == p))
                    .map_or(0, |p| p + 1);
                let name = t!("settings.project.rules.preset.name");
                let changed = form_row(
                    ui,
                    FormWidth::Page,
                    &name,
                    Some(&t!("settings.project.rules.preset.hint")),
                    None,
                    |ui| {
                        select(
                            ui,
                            "ps-preset",
                            &mut at,
                            &options,
                            &name,
                            &t!("settings.project.rules.preset.tip"),
                            control_width(ui, SELECT_WIDE),
                        )
                        .changed()
                    },
                );
                if changed && at > 0 {
                    self.settings_run("rules.preset_apply", json!({"name": names[at - 1]}));
                }
                if let (Some(preset), Some(date)) = (&rules.preset, &rules.retrieved) {
                    note(
                        ui,
                        t!(
                            "settings.project.rules.source",
                            name = preset,
                            date = date,
                            url = rules.source_url.clone().unwrap_or_default()
                        ),
                    );
                }
            },
        );
    }

    /// One form row per limit: label, field, origin word.
    fn fab_rows(&mut self, ui: &mut egui::Ui, fields: &[Field], rules: &FabRules) {
        for field in fields {
            let key = field.key;
            let name = pcbcraft_text::lookup(&format!("settings.project.rules.{key}"), &[]);
            let tip = pcbcraft_text::lookup(&format!("settings.project.rules.{key}.tip"), &[]);
            let current = rule_value(rules, key);
            let origin_word = match current {
                Some(v) => origin(rules, key, v),
                None => t!("settings.project.origin.unset"),
            };
            let (lo, hi, unit, step, places) = match field.kind {
                Kind::Mm => (0.001, 100.0, "mm", 0.01, 3),
                Kind::Ratio => (1.0, 50.0, "", 0.5, 1),
                Kind::Plating => (0.0, 0.5, "mm", 0.01, 3),
            };
            let spec = NumberSpec {
                unit,
                min: lo,
                max: hi,
                step,
                places,
                width: control_width(ui, NUMBER_WIDTH),
            };
            // A limit the project does not carry shows the number a first edit starts from.
            let shown = current.unwrap_or(field.start);
            let write = form_row(ui, FormWidth::Page, &name, Some(&origin_word), None, |ui| {
                num(ui, ("ps-fab", key), shown, &spec, &name, &tip)
            });
            if let Some(v) = write {
                self.settings_run("board.rules.set", json!({ key: v }));
            }
        }
    }

    /// One row per check code: how strict it is, with a default setting.
    ///
    /// # Rules
    /// - Runs `rules.severity`; Default clears the override.
    ///
    /// # Do not
    /// - Offer codes the engine does not list.
    pub(super) fn severity_rows(&mut self, ui: &mut egui::Ui, codes: &[&str]) {
        let levels = ["default", "error", "warning", "off"];
        let labels: Vec<String> = levels
            .iter()
            .map(|l| pcbcraft_text::lookup(&format!("settings.project.level.{l}"), &[]))
            .collect();
        let options: Vec<&str> = labels.iter().map(String::as_str).collect();
        for code in codes {
            let current = self.project.rule_severity.get(*code).map(String::as_str);
            let mut at = levels.iter().position(|l| Some(*l) == current).unwrap_or(0);
            let before = at;
            let name = human_code(code);
            form_row(ui, FormWidth::Page, &name, None, None, |ui| {
                select(
                    ui,
                    ("ps-severity", *code),
                    &mut at,
                    &options,
                    &name,
                    &t!("settings.project.level.tip", name = name.to_lowercase()),
                    SELECT_NARROW,
                );
            });
            if at != before {
                let severity = if at == 0 {
                    Value::Null
                } else {
                    json!(levels[at])
                };
                self.settings_run(
                    "rules.severity",
                    json!({"code": code, "severity": severity}),
                );
            }
        }
    }

    /// The checks you write: the list, and the row that adds one.
    fn settings_custom_rules(&mut self, ui: &mut egui::Ui) {
        use crate::a11y::Named;
        let checks = self.project.custom_checks.clone();
        card(
            ui,
            &t!("settings.project.custom"),
            Some(&t!("settings.project.custom.caption")),
            |_| {},
            |ui| {
                let tokens = theme::tokens(ui.ctx());
                if checks.is_empty() {
                    note(ui, t!("settings.project.custom.empty"));
                } else {
                    const COLUMNS: [f32; 4] = [3.0, 4.0, 2.0, 1.0];
                    let heads = [
                        t!("settings.project.custom.col.name"),
                        t!("settings.project.custom.col.rule"),
                        t!("settings.project.custom.col.level"),
                        String::new(),
                    ];
                    let head_refs: Vec<&str> = heads.iter().map(String::as_str).collect();
                    table_head(ui, &COLUMNS, &head_refs);
                    let mut remove = None;
                    for c in &checks {
                        table_row(
                            ui,
                            false,
                            &c.name,
                            &t!("settings.project.custom.row.tip"),
                            &COLUMNS,
                            |ui, column| match column {
                                0 => {
                                    ui.add(
                                        egui::Label::new(
                                            crate::fonts::strong(&c.name).color(tokens.text),
                                        )
                                        .truncate(),
                                    );
                                }
                                1 => {
                                    ui.add(
                                        egui::Label::new(
                                            crate::fonts::mono(custom_measure_line(
                                                &c.measure, c.limit,
                                            ))
                                            .color(tokens.muted),
                                        )
                                        .truncate(),
                                    );
                                }
                                2 => {
                                    let level = if c.severity == "error" {
                                        t!("settings.project.custom.loud")
                                    } else {
                                        t!("settings.project.custom.soft")
                                    };
                                    ui.label(crate::fonts::caption(level).color(tokens.muted));
                                }
                                _ => {
                                    if ghost(
                                        ui,
                                        &t!("settings.project.custom.remove"),
                                        &t!("settings.project.custom.remove.tip"),
                                        true,
                                    )
                                    .clicked()
                                    {
                                        remove = Some(c.id);
                                    }
                                }
                            },
                        );
                    }
                    if let Some(id) = remove {
                        self.settings_run("checks.custom_remove", json!({"id": id}));
                    }
                }
                if checks.len() >= 32 {
                    note(ui, t!("settings.project.custom.full"));
                    return;
                }
                ui.add_space(theme::SPACE[1]);
                let name_label = t!("settings.project.custom.name");
                ui.with_layout(
                    egui::Layout::left_to_right(egui::Align::TOP).with_main_wrap(true),
                    |ui| {
                        let state = &mut self.project_settings;
                        ui.add(
                            crate::targets::text_field(&mut state.rule_name)
                                .hint_text(&name_label)
                                .desired_width(control_width(ui, NAME_WIDTH)),
                        )
                        .named(&name_label)
                        .on_hover_text(t!("settings.project.custom.name.tip"));
                        let labels: Vec<String> = CUSTOM_MEASURES
                            .iter()
                            .map(|(key, _)| pcbcraft_text::lookup(key, &[]))
                            .collect();
                        let options: Vec<&str> = labels.iter().map(String::as_str).collect();
                        state.rule_measure = state.rule_measure.min(CUSTOM_MEASURES.len() - 1);
                        select(
                            ui,
                            "ps-custom-measure",
                            &mut state.rule_measure,
                            &options,
                            &t!("settings.project.custom.measure"),
                            &t!("settings.project.custom.measure.tip"),
                            220.0,
                        );
                        let count = CUSTOM_MEASURES[state.rule_measure].1.contains("count");
                        let spec = if count {
                            NumberSpec {
                                unit: "",
                                min: 1.0,
                                max: 100000.0,
                                step: 1.0,
                                places: 0,
                                width: 96.0,
                            }
                        } else {
                            mm_spec(0.01, 100000.0)
                        };
                        if let Some(v) = num(
                            ui,
                            "ps-custom-limit",
                            state.rule_limit,
                            &spec,
                            &t!("settings.project.custom.limit"),
                            &t!("settings.project.custom.limit.tip"),
                        ) {
                            state.rule_limit = v;
                        }
                        let mut loud = usize::from(!state.rule_loud);
                        let levels = [
                            t!("settings.project.custom.loud"),
                            t!("settings.project.custom.soft"),
                        ];
                        let options: Vec<&str> = levels.iter().map(String::as_str).collect();
                        select(
                            ui,
                            "ps-custom-level",
                            &mut loud,
                            &options,
                            &t!("settings.project.custom.level"),
                            &t!("settings.project.custom.level.tip"),
                            120.0,
                        );
                        state.rule_loud = loud == 0;
                        let ready = !state.rule_name.trim().is_empty();
                        let tip = if ready {
                            t!("settings.project.custom.add.tip")
                        } else {
                            t!("settings.project.custom.add.disabled_tip")
                        };
                        if secondary(ui, &t!("settings.project.custom.add"), &tip, ready).clicked()
                        {
                            let params = json!({
                                "name": state.rule_name.trim(),
                                "measure": CUSTOM_MEASURES[state.rule_measure].1,
                                "limit": state.rule_limit,
                                "severity": if state.rule_loud { "error" } else { "warning" },
                            });
                            state.rule_name.clear();
                            self.settings_run("checks.custom_add", params);
                        }
                    },
                );
            },
        );
    }
}
