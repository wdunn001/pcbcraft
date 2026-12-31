//! Project-library part records in the dock and Properties: verification badge,
//! thumbnails, Verify now, failure lines and requirements with datasheet pages.
//!
//! # Rules
//! - Every control has a catalog tooltip; edits go through `part.verify` only here.
//! - Manufacturer and part number come from the record when a component links to it.
//!
//! # Dependencies
//! - crates/library/src/part_types.rs (`Part`, `Verification`)
//! - crates/engine/src/part.rs
//! - crates/ui-egui/src/properties.rs (`part_properties` calls `part_record_aside`)
//! - crates/ui-egui/src/library_workspace/model.rs (`part_project_for_record`)
//!
//! # Do not
//! - Store verification messages on the document; the last run lives in egui temp data.
use super::*;
use crate::fonts::{self, Role};
use crate::library_workspace::model::part_project_for_record;
use crate::theme;
use crate::ui_kit::{
    button::{Size, ghost_button, secondary_button},
    chip::{self, BadgeKind},
    form_row::{FormWidth, form_row},
    section::section,
};
use pcbcraft_library::Part;

const ROW: FormWidth = FormWidth::Aside;

fn verify_messages_id(part_id: Id) -> egui::Id {
    egui::Id::new(("part-verify-messages", part_id))
}

impl App {
    /// The project-library part for `id`, if it exists.
    pub(crate) fn project_part_record(&self, id: Id) -> Option<&Part> {
        self.project.library.parts.iter().find(|p| p.id == id)
    }

    /// Words and colour for the verification badge on a record.
    pub(crate) fn part_record_badge(part: &Part) -> (String, BadgeKind) {
        if part.verification.verified {
            (t!("part.record.verified"), BadgeKind::Success)
        } else {
            (t!("part.record.unverified"), BadgeKind::Warning)
        }
    }

    /// Catalog hover help for the verification badge on a record.
    pub(crate) fn part_record_badge_tip(part: &Part) -> String {
        if part.verification.verified {
            t!("part.record.verified.tip")
        } else {
            t!("part.record.unverified.tip")
        }
    }

    /// A small 3D preview from the record's model on a library card.
    pub(crate) fn paint_part_record_3d_thumb(
        &mut self,
        ui: &egui::Ui,
        part: &Part,
        spot: egui::Rect,
    ) {
        let Some(def) = self
            .project
            .library
            .footprints
            .iter()
            .find(|f| f.name == part.footprint)
            .cloned()
        else {
            return;
        };
        let (project, _) = part_project_for_record(part, &def);
        let part_key = format!("part-record-3d|{}", part.id);
        let fp_key = format!(
            "record-3d|{}|{}|{:?}",
            part.id, part.footprint, part.model3d
        );
        let config = self.user_config();
        let bg = self.surface();
        let muted = self.muted();
        let design_dir = std::path::Path::new(&self.path).parent();
        self.libws.compare_3d.paint_still(
            &part_key,
            &fp_key,
            &config,
            ui,
            &project,
            (bg, muted),
            spot,
            design_dir,
        );
    }

    /// Properties section for one linked or library-selected part record.
    pub(crate) fn part_record_aside(
        &mut self,
        ui: &mut egui::Ui,
        part_id: Id,
        show_datasheet: bool,
        datasheet_fallback: Option<String>,
    ) {
        let Some(part) = self.project_part_record(part_id).cloned() else {
            return;
        };
        let badge_tip = Self::part_record_badge_tip(&part);
        section(
            ui,
            "part-record",
            &t!("part.record.section"),
            &t!("part.record.section.tip"),
            |ui| {
                let tkn = theme::tokens(ui.ctx());
                ui.horizontal(|ui| {
                    let (badge, kind) = Self::part_record_badge(&part);
                    let size = chip::badge_size(ui, &badge);
                    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
                    chip::paint_badge(ui, rect, &badge, kind, &tkn);
                    response.on_hover_text(badge_tip);
                });
                form_row(
                    ui,
                    ROW,
                    &t!("props.sourcing.manufacturer"),
                    None,
                    None,
                    |ui| {
                        let shown = if part.manufacturer.is_empty() {
                            t!("libws.not_listed")
                        } else {
                            part.manufacturer.clone()
                        };
                        ui.label(fonts::text(Role::Body, shown).color(tkn.text))
                            .on_hover_text(t!("props.sourcing.manufacturer.tip"));
                    },
                );
                form_row(ui, ROW, &t!("props.sourcing.mpn"), None, None, |ui| {
                    ui.label(fonts::text(Role::Mono, &part.mpn).color(tkn.text))
                        .on_hover_text(t!("props.sourcing.mpn.tip"));
                });
                if !part.requirements.is_empty() {
                    ui.add_space(4.0);
                    ui.label(fonts::caption(t!("part.record.requirements")).color(tkn.muted))
                        .on_hover_text(t!("part.record.requirements.tip"));
                    for req in &part.requirements {
                        let line = if req.detail.is_empty() {
                            req.kind.clone()
                        } else {
                            format!("{}: {}", req.kind, req.detail)
                        };
                        let page = req.source.trim();
                        let tip = if page.is_empty() {
                            t!("part.record.requirement_line.tip")
                        } else {
                            t!("part.record.requirement_page.tip", page = page)
                        };
                        // A rule is a sentence, so it wraps at full width above its page.
                        ui.add(
                            egui::Label::new(fonts::text(Role::Body, line).color(tkn.text)).wrap(),
                        );
                        let page_shown = if page.is_empty() {
                            t!("part.record.requirement_no_page")
                        } else {
                            t!("part.record.requirement_page", page = page)
                        };
                        ui.label(fonts::text(Role::Caption, page_shown).color(tkn.muted))
                            .on_hover_text(tip);
                    }
                }
                let messages: Vec<String> = ui
                    .ctx()
                    .data(|d| d.get_temp(verify_messages_id(part_id)).unwrap_or_default());
                if !messages.is_empty() {
                    ui.add_space(4.0);
                    ui.label(fonts::caption(t!("part.record.failures")).color(tkn.muted))
                        .on_hover_text(t!("part.record.failures.tip"));
                    for msg in &messages {
                        ui.add(
                            egui::Label::new(fonts::text(Role::Body, msg).color(tkn.text)).wrap(),
                        )
                        .on_hover_text(t!("part.record.failure_line.tip"));
                    }
                }
                if secondary_button(
                    ui,
                    None,
                    &t!("part.record.verify_now"),
                    &t!("part.record.verify_now.tip"),
                    Size::Small,
                    true,
                )
                .clicked()
                {
                    let result = self.run_and_keep("part.verify", json!({"id": part_id}));
                    self.refresh();
                    if let Some(msgs) = result.get("messages").and_then(Value::as_array) {
                        let parsed: Vec<String> = msgs
                            .iter()
                            .filter_map(|m| m.as_str().map(str::to_owned))
                            .collect();
                        ui.ctx()
                            .data_mut(|d| d.insert_temp(verify_messages_id(part_id), parsed));
                    }
                }
                if show_datasheet {
                    let url = part
                        .datasheet
                        .as_ref()
                        .map(|d| d.url.clone())
                        .filter(|u| !u.is_empty())
                        .or(datasheet_fallback);
                    form_row(ui, ROW, &t!("props.datasheet"), None, None, |ui| {
                        if ghost_button(
                            ui,
                            None,
                            &t!("board.inspector.view_datasheet"),
                            &if url.is_some() {
                                t!("board.inspector.open_this_part_s_datasheet")
                            } else {
                                t!("board.inspector.this_part_has_no_web")
                            },
                            Size::Small,
                            url.is_some(),
                        )
                        .clicked()
                            && let Some(url) = url
                        {
                            self.open_datasheet(ui.ctx(), url);
                        }
                    });
                }
            },
        );
    }
}
