//! Decoupling capacitor table on the Findings sheet: distances and ground return per pin.
//!
//! Context: issue #1349. Rows come from `rules.decoupling_table`, read once per revision.
//!
//! Local rules: a row click selects the capacitor on the board. Loop length is supply
//! copper plus ground return gap when both numbers are known. When the body exceeds
//! `DECOUPLING_TABLE_MAX_BODY_ROWS`, it scrolls vertically so the finding list below stays reachable.
//!
//! # Dependencies
//! - crates/engine command `rules.decoupling_table`
//! - crates/ui-egui/src/ui_kit/table.rs
//!
//! # Do not
//! - Recompute copper paths here; the rules crate owns the numbers.
use super::*;
use crate::a11y::Named;
use crate::ui_kit::{
    button::{Kind, Look, Size, measure, secondary_button},
    table::{self, Column},
};
use pcbcraft_doc::Id;
use serde_json::Value;

/// Least width of the Part column in points; it takes what the other columns leave.
const PART_MIN: f32 = 80.0;
/// Widths in points of the columns Pin, Cap, Distance, Limit, Return and Loop.
const FIXED: [f32; 6] = [70.0, 70.0, 80.0, 70.0, 80.0, 70.0];
/// Body rows shown before the table scrolls vertically; extra rows stay reachable inside.
pub(crate) const DECOUPLING_TABLE_MAX_BODY_ROWS: usize = 5;

/// Max height in points of the decoupling table body before it scrolls vertically.
pub(crate) fn decoupling_table_body_max_height() -> f32 {
    table::ROW_HEIGHT * DECOUPLING_TABLE_MAX_BODY_ROWS as f32
}

#[derive(Clone)]
struct Row {
    capacitor_id: Id,
    part_reference: String,
    pin_number: String,
    capacitor_reference: String,
    distance_text: String,
    limit_text: String,
    return_text: String,
    loop_text: String,
}

fn cache_id() -> egui::Id {
    egui::Id::new("decoupling-table-cache")
}

#[derive(Clone)]
struct Cache {
    revision: u64,
    rows: Vec<Row>,
}

fn table_mm_is_real(value: f64) -> bool {
    value.is_finite() && value < pcbcraft_rules::DECOUPLING_TABLE_NO_RETURN_MM
}

fn mm_text(v: Option<f64>, unrouted_label: &str) -> String {
    match v {
        Some(x) if table_mm_is_real(x) => format!("{x:.1} mm"),
        Some(_) => t!("sheet.decoupling_table.no_via"),
        None => unrouted_label.into(),
    }
}

fn rows_from_json(array: &[Value]) -> Vec<Row> {
    let unrouted = t!("sheet.decoupling_table.unrouted");
    array
        .iter()
        .filter_map(|row| {
            let unrouted_flag = row
                .get("unrouted")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let distance = row.get("distance_mm").and_then(Value::as_f64);
            let distance_text = if unrouted_flag {
                unrouted.clone()
            } else {
                mm_text(distance, &unrouted)
            };
            Some(Row {
                capacitor_id: row.get("capacitor_id").and_then(Value::as_u64)?,
                part_reference: row
                    .get("part_reference")
                    .and_then(Value::as_str)?
                    .to_string(),
                pin_number: row.get("pin_number").and_then(Value::as_str)?.to_string(),
                capacitor_reference: row
                    .get("capacitor_reference")
                    .and_then(Value::as_str)?
                    .to_string(),
                distance_text,
                limit_text: mm_text(row.get("limit_mm").and_then(Value::as_f64), &unrouted),
                return_text: match row.get("ground_return_mm").and_then(Value::as_f64) {
                    Some(x) if table_mm_is_real(x) => format!("{x:.1} mm"),
                    Some(_) => t!("sheet.decoupling_table.no_via"),
                    None => t!("sheet.decoupling_table.not_applicable"),
                },
                loop_text: if unrouted_flag {
                    unrouted.clone()
                } else {
                    match row.get("loop_mm").and_then(Value::as_f64) {
                        Some(x) if table_mm_is_real(x) => format!("{x:.1} mm"),
                        Some(_) => t!("sheet.decoupling_table.no_via"),
                        None => match row.get("ground_return_mm").and_then(Value::as_f64) {
                            Some(g) if !table_mm_is_real(g) => {
                                t!("sheet.decoupling_table.no_via")
                            }
                            _ => t!("sheet.decoupling_table.not_applicable"),
                        },
                    }
                },
            })
        })
        .collect()
}

impl App {
    fn decoupling_table_rows(&mut self, ctx: &egui::Context) -> Vec<Row> {
        let revision = self.revision;
        if let Some(cache) = ctx.data(|d| d.get_temp::<Cache>(cache_id()))
            && cache.revision == revision
        {
            return cache.rows;
        }
        let rows = self
            .session
            .lock()
            .ok()
            .and_then(|s| {
                s.query("rules.decoupling_table", serde_json::json!({}), None)
                    .ok()
            })
            .and_then(|out| out.get("result").cloned())
            .and_then(|result| {
                result
                    .get("rows")
                    .and_then(Value::as_array)
                    .map(|a| rows_from_json(a))
            })
            .unwrap_or_default();
        ctx.data_mut(|d| {
            d.insert_temp(
                cache_id(),
                Cache {
                    revision,
                    rows: rows.clone(),
                },
            );
        });
        rows
    }

    /// Decoupling table above the finding list on the Findings tab.
    pub(super) fn sheet_decoupling_table(&mut self, ui: &mut egui::Ui) {
        let rows = self.decoupling_table_rows(ui.ctx());
        if rows.is_empty() {
            return;
        }
        let tokens = theme::tokens(ui.ctx());
        let title = t!("sheet.decoupling_table.title");
        let tip = t!("sheet.decoupling_table.title.tip");
        let header = egui::CollapsingHeader::new(title)
            .id_salt("decoupling-cap-table")
            .default_open(true);
        header
            .show(ui, |ui| {
                ui.label(fonts::caption(t!("sheet.decoupling_table.caption")).color(tokens.muted));
                ui.add_space(6.0);
                egui::Frame::NONE
                    .inner_margin(egui::Margin::symmetric(8, 0))
                    .show(ui, |ui| {
                        let open_label = t!("sheet.decoupling_table.open");
                        let open_width = theme::SPACE[1]
                            + measure(
                                ui,
                                &Look {
                                    kind: Kind::Secondary,
                                    size: Size::Small,
                                    icon: None,
                                    label: &open_label,
                                },
                            )
                            .x;
                        let taken = FIXED.iter().sum::<f32>() + open_width;
                        // Below its least width the table scrolls sideways, so Loop and Open
                        // stay within reach on a narrow window.
                        let width = ui.available_width().floor().max(PART_MIN + taken);
                        let [pin, cap, distance, limit, ground_return, loop_length] = FIXED;
                        let columns = [
                            Column {
                                title: &t!("sheet.decoupling_table.col_part"),
                                width: width - taken,
                            },
                            Column {
                                title: &t!("sheet.decoupling_table.col_pin"),
                                width: pin,
                            },
                            Column {
                                title: &t!("sheet.decoupling_table.col_cap"),
                                width: cap,
                            },
                            Column {
                                title: &t!("sheet.decoupling_table.col_distance"),
                                width: distance,
                            },
                            Column {
                                title: &t!("sheet.decoupling_table.col_limit"),
                                width: limit,
                            },
                            Column {
                                title: &t!("sheet.decoupling_table.col_return"),
                                width: ground_return,
                            },
                            Column {
                                title: &t!("sheet.decoupling_table.col_loop"),
                                width: loop_length,
                            },
                            Column {
                                title: "",
                                width: 0.0,
                            },
                        ];
                        let mut open: Option<Id> = None;
                        let body_tallest = decoupling_table_body_max_height();
                        egui::ScrollArea::horizontal()
                            .id_salt("decoupling-cap-table-scroll")
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                ui.set_width(width);
                                table::head(ui, &columns);
                                egui::ScrollArea::vertical()
                                    .id_salt("decoupling-cap-table-body")
                                    .max_height(body_tallest)
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        ui.set_width(width);
                                        for row in &rows {
                                            table::row(ui, &columns, |cells| {
                                                cells.cell(|ui| {
                                                    ui.label(
                                                        fonts::text(
                                                            fonts::Role::Body,
                                                            &row.part_reference,
                                                        )
                                                        .color(tokens.text),
                                                    );
                                                });
                                                cells.cell(|ui| {
                                                    ui.label(
                                                        fonts::mono(row.pin_number.clone())
                                                            .color(tokens.muted),
                                                    );
                                                });
                                                cells.cell(|ui| {
                                                    ui.label(
                                                        fonts::strong(&row.capacitor_reference)
                                                            .color(tokens.text),
                                                    );
                                                });
                                                cells.cell(|ui| {
                                                    ui.label(
                                                        fonts::mono(row.distance_text.clone())
                                                            .color(tokens.text),
                                                    );
                                                });
                                                cells.cell(|ui| {
                                                    ui.label(
                                                        fonts::mono(row.limit_text.clone())
                                                            .color(tokens.muted),
                                                    );
                                                });
                                                cells.cell(|ui| {
                                                    ui.label(
                                                        fonts::mono(row.return_text.clone())
                                                            .color(tokens.text),
                                                    );
                                                });
                                                cells.cell(|ui| {
                                                    ui.label(
                                                        fonts::mono(row.loop_text.clone())
                                                            .color(tokens.text),
                                                    );
                                                });
                                                cells.cell(|ui| {
                                                    let name = t!(
                                                        "sheet.decoupling_table.open_named",
                                                        reference = row.capacitor_reference.clone()
                                                    );
                                                    let open_cap = secondary_button(
                                                        ui,
                                                        None,
                                                        &open_label,
                                                        &t!("sheet.decoupling_table.open.tip"),
                                                        Size::Small,
                                                        true,
                                                    );
                                                    crate::a11y::name_control(
                                                        &open_cap, &name, None,
                                                    );
                                                    if open_cap.named(&name).clicked() {
                                                        open = Some(row.capacitor_id);
                                                    }
                                                });
                                            });
                                        }
                                    });
                            });
                        if let Some(id) = open {
                            self.change_tab(Tab::Pcb);
                            self.select(Some(id));
                        }
                    });
            })
            .header_response
            .on_hover_text(tip);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_kit::table::ROW_HEIGHT;

    #[test]
    fn decoupling_table_body_max_height_matches_the_visible_row_cap() {
        assert_eq!(
            decoupling_table_body_max_height(),
            ROW_HEIGHT * DECOUPLING_TABLE_MAX_BODY_ROWS as f32
        );
    }
}
