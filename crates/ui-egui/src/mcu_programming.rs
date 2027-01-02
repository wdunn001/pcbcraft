//! Loading connections, boot pins and recovery notes for the firmware MCU.
//!
//! # Rules
//! - Shown only for the microcontroller named in the firmware design.
//! - Recovery text commits on focus loss through `programming.recovery.set`; a failed
//!   commit keeps the draft in the field and shows the engine reason in the status line.
//!
//! # Dependencies
//! - crates/doc/src/programming.rs `programming_detail`
//! - crates/doc/src/firmware_design.rs `load_firmware_context`
//!
//! # Do not
//! - Store recovery notes outside the engine commands.
use super::*;
use crate::fonts::{self, Role};
use crate::theme;
use crate::ui_kit::section::section;
use pcbcraft_doc::Component;
use pcbcraft_doc::firmware_design::load_firmware_context;
use pcbcraft_doc::programming::programming_detail;
use serde_json::json;

/// Whether a recovery-note commit attempt updated the design revision.
pub(crate) fn recovery_note_commit_succeeded(revision_before: u64, revision_after: u64) -> bool {
    revision_before != revision_after
}

fn keep_or_drop_recovery_draft(
    ui: &mut egui::Ui,
    field_id: egui::Id,
    buffer: &str,
    commit_succeeded: bool,
) {
    ui.data_mut(|d| {
        if commit_succeeded {
            d.remove::<String>(field_id);
        } else {
            d.insert_temp(field_id, buffer.to_owned());
        }
    });
}

pub(crate) fn mcu_programming_section(app: &mut App, ui: &mut egui::Ui, c: &Component) {
    let Some(detail) = load_firmware_context(&app.project)
        .ok()
        .filter(|ctx| ctx.mcu_component.id == c.id)
        .and_then(|_| programming_detail(&app.project, c.id).ok())
    else {
        return;
    };
    let t = theme::tokens(ui.ctx());
    section(
        ui,
        "mcu-programming",
        &t!("props.mcu_programming"),
        &t!("props.mcu_programming.tip"),
        |ui| {
            if !detail.loading_reachable {
                ui.label(
                    fonts::text(Role::Body, t!("props.mcu_programming.unreachable")).color(t.gold),
                )
                .on_hover_text(t!("props.mcu_programming.unreachable.tip"));
            }
            ui.label(fonts::section_caption(t!("props.mcu_programming.boot")).color(t.muted));
            if detail.boot_pins.is_empty() {
                ui.label(fonts::caption(t!("props.mcu_programming.boot_none")).color(t.muted));
            } else {
                egui::Grid::new("mcu-boot-table")
                    .num_columns(3)
                    .spacing([12.0, 6.0])
                    .show(ui, |ui| {
                        for head in [
                            t!("props.mcu_programming.col_pin"),
                            t!("props.mcu_programming.col_level"),
                            t!("props.mcu_programming.col_net"),
                        ] {
                            ui.label(fonts::section_caption(head).color(t.muted));
                        }
                        ui.end_row();
                        for row in &detail.boot_pins {
                            ui.label(fonts::mono(&row.pin).color(t.text));
                            ui.label(fonts::text(Role::Body, &row.level).color(t.text));
                            ui.label(fonts::text(Role::Body, &row.net).color(t.text));
                            ui.end_row();
                        }
                    });
            }
            ui.add_space(8.0);
            ui.label(fonts::section_caption(t!("props.mcu_programming.loading")).color(t.muted));
            if detail.loading.is_empty() {
                ui.label(fonts::caption(t!("props.mcu_programming.loading_none")).color(t.muted));
            } else {
                for iface in &detail.loading {
                    let title = if iface.label.is_empty() {
                        iface.id.clone()
                    } else {
                        format!("{} ({})", iface.label, iface.id)
                    };
                    ui.label(fonts::text(Role::Body, &title).color(t.text));
                    for pin in &iface.pins {
                        ui.horizontal(|ui| {
                            ui.label(fonts::mono(&pin.pin).color(t.text));
                            ui.label(fonts::text(Role::Body, &pin.net).color(t.muted));
                            if iface.reachable {
                                ui.label(
                                    fonts::caption(t!("props.mcu_programming.reachable"))
                                        .color(t.mask),
                                );
                            }
                        });
                    }
                }
            }
            ui.add_space(8.0);
            ui.label(fonts::section_caption(t!("props.mcu_programming.recovery")).color(t.muted));
            let field_id = egui::Id::new(("programming-recovery", c.id));
            let current = detail.recovery_note.as_str();
            let mut buffer: String = ui
                .data(|d| d.get_temp(field_id))
                .unwrap_or_else(|| current.to_owned());
            let response = ui
                .add(
                    crate::targets::text_field(&mut buffer)
                        .id(field_id)
                        .desired_width(f32::INFINITY),
                )
                .named(&t!("a11y.programming_recovery_note"))
                .on_hover_text(t!("props.mcu_programming.recovery.tip"));
            if response.changed() {
                ui.data_mut(|d| d.insert_temp(field_id, buffer.clone()));
            }
            if response.lost_focus() {
                let trimmed = buffer.trim();
                let revision_before = app.revision;
                if trimmed.is_empty() && !current.is_empty() {
                    app.run("programming.recovery.clear", json!({"component": c.id}));
                    keep_or_drop_recovery_draft(
                        ui,
                        field_id,
                        &buffer,
                        recovery_note_commit_succeeded(revision_before, app.revision),
                    );
                } else if !trimmed.is_empty() && trimmed != current {
                    app.run(
                        "programming.recovery.set",
                        json!({"component": c.id, "note": trimmed}),
                    );
                    keep_or_drop_recovery_draft(
                        ui,
                        field_id,
                        &buffer,
                        recovery_note_commit_succeeded(revision_before, app.revision),
                    );
                } else {
                    ui.data_mut(|d| d.remove::<String>(field_id));
                }
            } else if !response.has_focus() && !response.changed() && buffer.trim() == current {
                ui.data_mut(|d| d.remove::<String>(field_id));
            }
        },
    );
}

#[cfg(test)]
mod tests {
    use super::recovery_note_commit_succeeded;

    #[test]
    fn recovery_note_commit_succeeded_when_revision_changes() {
        assert!(recovery_note_commit_succeeded(1, 2));
    }

    #[test]
    fn recovery_note_unchanged_when_revision_is_stale() {
        assert!(!recovery_note_commit_succeeded(3, 3));
    }
}
