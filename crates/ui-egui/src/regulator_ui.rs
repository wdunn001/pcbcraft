//! Regulator section of Properties for parts of kind `ldo`.
//!
//! # Rules
//! - One row per `reg.*` value, with its `reg.*.source` field under the value box.
//! - While a value box has focus, its text lives in egui temp data keyed by part and field.
//! - Edits commit through `component.field` when the box loses focus with a changed value.
//!
//! # Dependencies
//! - crates/doc/src/regulator.rs (field names and source slugs)
//! - crates/ui-egui/src/properties.rs (caller)

use super::*;
use crate::ui_kit::{
    form_row::{FormWidth, form_row},
    section::section,
    select::select,
};
use pcbcraft_doc::{
    FIELD_AMBIENT, FIELD_AMBIENT_SOURCE, FIELD_ILOAD, FIELD_ILOAD_SOURCE, FIELD_IOUT_MAX,
    FIELD_IOUT_MAX_SOURCE, FIELD_IQ, FIELD_IQ_SOURCE, FIELD_THETA_JA, FIELD_THETA_JA_SOURCE,
    FIELD_TJ_MAX, FIELD_TJ_MAX_SOURCE, FIELD_VIN, FIELD_VIN_SOURCE, FIELD_VOUT, FIELD_VOUT_SOURCE,
    REGULATOR_SOURCE_SLUGS, kind_matches,
};

fn source_label(slug: &str) -> String {
    match slug {
        "datasheet" => t!("props.regulator.source.datasheet"),
        "calculated" => t!("props.regulator.source.calculated"),
        "estimate" => t!("props.regulator.source.estimate"),
        _ => t!("props.regulator.source.user"),
    }
}

const ROW: FormWidth = FormWidth::Aside;
const VALUE_WIDTH: f32 = 110.0;
const SOURCE_WIDTH: f32 = 120.0;

struct Row<'a> {
    value_key: &'static str,
    source_key: &'static str,
    label: String,
    value_tip: String,
    source_tip: String,
    a11y_value: &'a str,
    a11y_source: &'a str,
}

impl App {
    /// Thermal inputs for a linear regulator part.
    pub(crate) fn regulator_section(
        &mut self,
        ui: &mut egui::Ui,
        id: Id,
        c: &pcbcraft_doc::Component,
    ) {
        if !kind_matches(&c.kind, "ldo") {
            return;
        }
        let rows = [
            Row {
                value_key: FIELD_VIN,
                source_key: FIELD_VIN_SOURCE,
                label: t!("props.regulator.vin"),
                value_tip: t!("props.regulator.vin.tip"),
                source_tip: t!("props.regulator.vin.source.tip"),
                a11y_value: "Regulator input voltage",
                a11y_source: "Regulator input voltage source",
            },
            Row {
                value_key: FIELD_VOUT,
                source_key: FIELD_VOUT_SOURCE,
                label: t!("props.regulator.vout"),
                value_tip: t!("props.regulator.vout.tip"),
                source_tip: t!("props.regulator.vout.source.tip"),
                a11y_value: "Regulator output voltage",
                a11y_source: "Regulator output voltage source",
            },
            Row {
                value_key: FIELD_ILOAD,
                source_key: FIELD_ILOAD_SOURCE,
                label: t!("props.regulator.iload"),
                value_tip: t!("props.regulator.iload.tip"),
                source_tip: t!("props.regulator.iload.source.tip"),
                a11y_value: "Regulator load current",
                a11y_source: "Regulator load current source",
            },
            Row {
                value_key: FIELD_IQ,
                source_key: FIELD_IQ_SOURCE,
                label: t!("props.regulator.iq"),
                value_tip: t!("props.regulator.iq.tip"),
                source_tip: t!("props.regulator.iq.source.tip"),
                a11y_value: "Regulator quiescent current",
                a11y_source: "Regulator quiescent current source",
            },
            Row {
                value_key: FIELD_AMBIENT,
                source_key: FIELD_AMBIENT_SOURCE,
                label: t!("props.regulator.ambient"),
                value_tip: t!("props.regulator.ambient.tip"),
                source_tip: t!("props.regulator.ambient.source.tip"),
                a11y_value: "Regulator ambient temperature",
                a11y_source: "Regulator ambient temperature source",
            },
            Row {
                value_key: FIELD_THETA_JA,
                source_key: FIELD_THETA_JA_SOURCE,
                label: t!("props.regulator.theta_ja"),
                value_tip: t!("props.regulator.theta_ja.tip"),
                source_tip: t!("props.regulator.theta_ja.source.tip"),
                a11y_value: "Regulator thermal resistance",
                a11y_source: "Regulator thermal resistance source",
            },
            Row {
                value_key: FIELD_TJ_MAX,
                source_key: FIELD_TJ_MAX_SOURCE,
                label: t!("props.regulator.tj_max"),
                value_tip: t!("props.regulator.tj_max.tip"),
                source_tip: t!("props.regulator.tj_max.source.tip"),
                a11y_value: "Regulator maximum junction temperature",
                a11y_source: "Regulator maximum junction temperature source",
            },
            Row {
                value_key: FIELD_IOUT_MAX,
                source_key: FIELD_IOUT_MAX_SOURCE,
                label: t!("props.regulator.iout_max"),
                value_tip: t!("props.regulator.iout_max.tip"),
                source_tip: t!("props.regulator.iout_max.source.tip"),
                a11y_value: "Regulator rated output current",
                a11y_source: "Regulator rated output current source",
            },
        ];
        section(
            ui,
            "regulator",
            &t!("props.regulator"),
            &t!("props.regulator.tip"),
            |ui| {
                for row in rows {
                    self.regulator_value_row(ui, id, c, row);
                }
            },
        );
    }

    fn regulator_value_row(
        &mut self,
        ui: &mut egui::Ui,
        id: Id,
        c: &pcbcraft_doc::Component,
        row: Row<'_>,
    ) {
        form_row(ui, ROW, &row.label, None, None, |ui| {
            // Side by side the two boxes are wider than the control column and push the whole
            // aside wider, so the source sits under its value.
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = crate::theme::SPACE[0];
                ui.add_space(crate::theme::SPACE[0]);
                let field_id = egui::Id::new(("reg-value", id, row.value_key));
                let current = c.field(row.value_key).unwrap_or("");
                let mut buffer: String = ui
                    .data(|d| d.get_temp(field_id))
                    .unwrap_or_else(|| current.to_string());
                let focused = ui.memory(|m| m.has_focus(field_id));
                if !focused && buffer != current {
                    buffer = current.to_owned();
                }
                let response = ui
                    .add(
                        crate::targets::text_field(&mut buffer)
                            .id(field_id)
                            .desired_width(VALUE_WIDTH),
                    )
                    .named(row.a11y_value)
                    .on_hover_text(&row.value_tip);
                if response.lost_focus() && buffer != current {
                    self.run(
                        "component.field",
                        json!({"id": id, "key": row.value_key, "value": buffer}),
                    );
                }
                ui.data_mut(|d| d.insert_temp(field_id, buffer));
                let options: Vec<String> = REGULATOR_SOURCE_SLUGS
                    .iter()
                    .map(|slug| source_label(slug))
                    .collect();
                let option_refs: Vec<&str> = options.iter().map(|s| s.as_str()).collect();
                let current = c.field(row.source_key).unwrap_or("user");
                let mut selected = REGULATOR_SOURCE_SLUGS
                    .iter()
                    .position(|s| *s == current)
                    .unwrap_or(0);
                let salt = format!("reg-src-{}", row.source_key);
                let source_response = select(
                    ui,
                    salt,
                    &mut selected,
                    &option_refs,
                    row.a11y_source,
                    &row.source_tip,
                    SOURCE_WIDTH,
                )
                .on_hover_text(&row.source_tip);
                if source_response.changed() {
                    let slug = REGULATOR_SOURCE_SLUGS[selected];
                    self.run(
                        "component.field",
                        json!({"id": id, "key": row.source_key, "value": slug}),
                    );
                }
                ui.add_space(crate::theme::SPACE[0]);
            });
        });
    }
}
