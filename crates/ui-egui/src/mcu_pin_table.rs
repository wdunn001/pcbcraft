//! MCU pin function table in Properties for the firmware design MCU.
//!
//! # Rules
//! - Shown only when the selected part is the MCU named in the firmware design.
//! - Status text is never colour alone; each row has a plain status label.
//! - The table scrolls sideways. Status and Fix come right after the pin, so long function and
//!   net names cannot push them out of view.
//! - Pin names and choosing a pin number light the pad, like the general pin table on other parts.
//! - Fix calls `pinmap.assignment.relocate` to drop duplicates or move invalid functions.
//!
//! # Dependencies
//! - crates/engine/src/pin_map.rs `pin_map_detail`
//! - crates/doc/src/firmware_design.rs `load_firmware_context`
//! - crates/ui-egui/src/pad_info.rs (`focus_pin_from_properties`, `pin_rows`)
//! - crates/ui-egui/src/properties.rs (`part_properties`)
//!
//! # Do not
//! - Edit assignments except through the engine command.
use super::*;
use crate::fonts::{self, Role};
use crate::pad_info::pin_rows;
use crate::theme;
use crate::ui_kit::{
    button::{Size, secondary_button},
    chip::{self, BadgeKind},
    section::section,
};
use pcbcraft_doc::Component;
use pcbcraft_doc::firmware_design::{FirmwareContext, load_firmware_context};
use pcbcraft_engine::{PinRowState, pin_map_detail, pin_row_state};
use std::collections::BTreeSet;

/// True when `c` is the MCU named in the loaded firmware design.
pub(crate) fn is_firmware_design_mcu(app: &App, c: &Component) -> bool {
    load_firmware_context(&app.project)
        .ok()
        .is_some_and(|ctx| ctx.mcu_component.id == c.id)
}

struct DisplayRow {
    number: String,
    name: String,
    assignment_pin: String,
    function: String,
    net: String,
    state: PinRowState,
}

fn assignment_matches_pin(assignment_pin: &str, number: &str, name: &str) -> bool {
    assignment_pin == number || (!name.is_empty() && assignment_pin == name)
}

/// Problems to fix: every bad row, and each doubled function once.
fn problem_count(rows: &[DisplayRow]) -> usize {
    let mut doubled = BTreeSet::new();
    let mut bad = 0;
    for row in rows {
        match row.state {
            PinRowState::Ok => {}
            PinRowState::Conflict | PinRowState::ConflictKeep => {
                doubled.insert(row.function.as_str());
            }
            PinRowState::UnknownPin | PinRowState::Invalid => bad += 1,
        }
    }
    bad + doubled.len()
}

fn build_rows(app: &App, ctx: &FirmwareContext, c: &Component) -> Result<Vec<DisplayRow>, String> {
    let detail = pin_map_detail(&app.project)?;
    let pins = pin_rows(&app.project, c);
    let mut used = vec![false; detail.rows.len()];
    let mut rows = Vec::with_capacity(pins.len() + detail.rows.len());
    for info in pins {
        let mut matched = None;
        for (i, row) in detail.rows.iter().enumerate() {
            if used[i] {
                continue;
            }
            if assignment_matches_pin(&row.pin, &info.number, &info.name) {
                matched = Some(i);
                break;
            }
        }
        if let Some(i) = matched {
            used[i] = true;
            let row = &detail.rows[i];
            let net = if row.net.is_empty() {
                info.net.clone().unwrap_or_default()
            } else {
                row.net.clone()
            };
            rows.push(DisplayRow {
                state: pin_row_state(&ctx.mcu, &ctx.design, &row.pin, &row.function),
                number: info.number,
                name: info.name,
                assignment_pin: row.pin.clone(),
                function: row.function.clone(),
                net,
            });
        } else {
            rows.push(DisplayRow {
                state: PinRowState::Ok,
                number: info.number,
                name: info.name,
                assignment_pin: String::new(),
                function: String::new(),
                net: info.net.clone().unwrap_or_default(),
            });
        }
    }
    for (i, row) in detail.rows.iter().enumerate() {
        if used[i] {
            continue;
        }
        rows.push(DisplayRow {
            state: pin_row_state(&ctx.mcu, &ctx.design, &row.pin, &row.function),
            number: row.pin.clone(),
            name: String::new(),
            assignment_pin: row.pin.clone(),
            function: row.function.clone(),
            net: row.net.clone(),
        });
    }
    Ok(rows)
}

/// Pin, status, fix, function and net for the firmware MCU, under a conflict count.
pub(crate) fn mcu_pin_functions_section(app: &mut App, ui: &mut egui::Ui, c: &Component) {
    let ctx = match load_firmware_context(&app.project) {
        Ok(ctx) if ctx.mcu_component.id == c.id => ctx,
        _ => return,
    };
    let mut picked = None;
    let rows = match build_rows(app, &ctx, c) {
        Ok(rows) => rows,
        Err(_) => return,
    };
    let conflicts = problem_count(&rows);
    let t = theme::tokens(ui.ctx());
    section(
        ui,
        "mcu-pin-functions",
        &t!("props.mcu_pins"),
        &t!("props.mcu_pins.tip"),
        |ui| {
            if conflicts > 0 {
                let (text, kind) = (
                    t!("props.mcu_pins.conflicts", count = conflicts),
                    BadgeKind::Warning,
                );
                chip::badge(ui, &text, kind, &t!("props.mcu_pins.conflicts.tip"));
            }
            egui::ScrollArea::horizontal()
                .id_salt("mcu-pin-function-table-scroll")
                .show(ui, |ui| {
                    egui::Grid::new("mcu-pin-function-table")
                        .num_columns(6)
                        .spacing([12.0, 8.0])
                        .show(ui, |ui| {
                            for head in [
                                t!("props.mcu_pins.col_pin"),
                                t!("props.mcu_pins.col_status"),
                                t!("props.mcu_pins.col_fix"),
                                t!("props.pins.col_name"),
                                t!("props.mcu_pins.col_function"),
                                t!("props.mcu_pins.col_net"),
                            ] {
                                ui.label(fonts::section_caption(head).color(t.muted));
                            }
                            ui.end_row();
                            for row in &rows {
                                let lit = app.pin_lit(c.id, &row.number);
                                let tip = t!("props.pins.row.tip", number = row.number.as_str());
                                let response = ui
                                    .selectable_label(lit, fonts::mono(&row.number))
                                    .on_hover_text(tip);
                                let control_name =
                                    t!("props.pins.row.name", number = row.number.as_str());
                                crate::a11y::name_control(&response, &control_name, Some(lit));
                                if response.clicked() {
                                    picked = Some(row.number.clone());
                                }
                                let assigned = !row.function.is_empty();
                                if assigned {
                                    let (kind, status, tip) = match row.state {
                                        PinRowState::Ok => (
                                            BadgeKind::Success,
                                            t!("props.mcu_pins.status_ok"),
                                            t!("props.mcu_pins.status_ok.tip"),
                                        ),
                                        PinRowState::UnknownPin => (
                                            BadgeKind::Warning,
                                            t!("props.mcu_pins.status_unknown_pin"),
                                            t!("props.mcu_pins.status_unknown_pin.tip"),
                                        ),
                                        PinRowState::Invalid => (
                                            BadgeKind::Warning,
                                            t!("props.mcu_pins.status_invalid"),
                                            t!("props.mcu_pins.status_invalid.tip"),
                                        ),
                                        PinRowState::Conflict => (
                                            BadgeKind::Warning,
                                            t!("props.mcu_pins.status_conflict"),
                                            t!("props.mcu_pins.status_conflict.tip"),
                                        ),
                                        PinRowState::ConflictKeep => (
                                            BadgeKind::Warning,
                                            t!("props.mcu_pins.status_conflict"),
                                            t!("props.mcu_pins.status_keep.tip"),
                                        ),
                                    };
                                    chip::badge(ui, &status, kind, &tip);
                                } else {
                                    ui.label("");
                                }
                                let needs_fix = assigned
                                    && !matches!(
                                        row.state,
                                        PinRowState::Ok | PinRowState::ConflictKeep
                                    );
                                if secondary_button(
                                    ui,
                                    None,
                                    &t!("props.mcu_pins.fix"),
                                    &t!("props.mcu_pins.fix.tip"),
                                    Size::Small,
                                    needs_fix,
                                )
                                .clicked()
                                {
                                    app.run(
                                        "pinmap.assignment.relocate",
                                        json!({
                                            "pin": row.assignment_pin,
                                            "function": row.function,
                                        }),
                                    );
                                }
                                ui.label(fonts::text(Role::Body, &row.name).color(t.text));
                                ui.label(fonts::text(Role::Body, &row.function).color(t.text));
                                let net = if row.net.is_empty() {
                                    t!("props.pin_unassigned")
                                } else {
                                    row.net.clone()
                                };
                                ui.label(fonts::text(Role::Body, &net).color(t.text));
                                ui.end_row();
                            }
                        });
                });
        },
    );
    if let Some(number) = picked {
        app.focus_pin_from_properties(c.id, number);
    }
}
