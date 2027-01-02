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
//! - crates/ui-egui/src/pad_info.rs (`focus_pin_from_properties`)
//! - crates/ui-egui/src/properties.rs (`part_properties`)
//!
//! # Do not
//! - Edit assignments except through the engine command.
use super::*;
use crate::fonts::{self, Role};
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

fn pin_name(c: &Component, number: &str) -> String {
    c.pins
        .iter()
        .find(|p| p.number == number)
        .map(|p| p.name.as_str())
        .filter(|name| *name != number && *name != "~")
        .unwrap_or_default()
        .to_owned()
}

struct DisplayRow {
    pin: String,
    function: String,
    net: String,
    state: PinRowState,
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

fn build_rows(app: &App, ctx: &FirmwareContext) -> Result<Vec<DisplayRow>, String> {
    let detail = pin_map_detail(&app.project)?;
    Ok(detail
        .rows
        .into_iter()
        .map(|row| DisplayRow {
            state: pin_row_state(&ctx.mcu, &ctx.design, &row.pin, &row.function),
            pin: row.pin,
            function: row.function,
            net: row.net,
        })
        .collect())
}

/// Pin, status, fix, function and net for the firmware MCU, under a conflict count.
pub(crate) fn mcu_pin_functions_section(app: &mut App, ui: &mut egui::Ui, c: &Component) {
    let ctx = match load_firmware_context(&app.project) {
        Ok(ctx) if ctx.mcu_component.id == c.id => ctx,
        _ => return,
    };
    let mut picked = None;
    let rows = match build_rows(app, &ctx) {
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
                                let lit = app.pin_lit(c.id, &row.pin);
                                let tip = t!("props.pins.row.tip", number = row.pin.as_str());
                                let response = ui
                                    .selectable_label(lit, fonts::mono(&row.pin))
                                    .on_hover_text(tip);
                                let control_name =
                                    t!("props.pins.row.name", number = row.pin.as_str());
                                crate::a11y::name_control(&response, &control_name, Some(lit));
                                if response.clicked() {
                                    picked = Some(row.pin.clone());
                                }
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
                                let needs_fix = !matches!(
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
                                        json!({"pin": row.pin, "function": row.function}),
                                    );
                                }
                                let name = pin_name(c, &row.pin);
                                ui.label(fonts::text(Role::Body, &name).color(t.text));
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
