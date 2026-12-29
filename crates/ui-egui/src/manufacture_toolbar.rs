//! The Manufacture tab tool bar: generate outputs, panel export, and preview.
//!
//! Context: page layouts section 2, Manufacture. One 40 high row under the tab nav.
//!
//! # Rules
//! - Generate all is the only primary control on this row.
//! - Buttons call the same engine paths as the File menu and Properties card.
//! - Tools that are not wired yet stay disabled and their tooltip says why.
//!
//! # Dependencies
//! - crates/ui-egui/src/artifact_rows.rs (`generate_fabrication_files`, `record`)
//! - crates/ui-egui/src/ui_kit/button.rs
//! - crates/ui-egui/src/plot_viewer.rs (`State::show_preview`)
//!
//! # Do not
//! - Draw manufacture actions anywhere else on this tab.
use super::*;
use crate::a11y::Named;
use crate::artifact_rows;
use crate::selection::Selection;
use crate::theme;
use crate::ui_kit::button::{self, Size};
use crate::ui_kit::checkbox::checkbox;
use crate::ui_kit::icons;

/// Narrowest tool bar that still shows a label beside each icon.
const LABELS_FROM: f32 = 860.0;

impl App {
    /// The tool bar on the Manufacture tab.
    ///
    /// # Rules
    /// - In a narrow window the tools are icons only, named for screen readers, and the
    ///   words beside the icons and the stale count are left out so the row still fits.
    pub(crate) fn manufacture_toolbar(&mut self, ui: &mut egui::Ui) {
        let tokens = theme::tokens(ui.ctx());
        let stale = self.tree.stale_ids(&self.project, self.revision);
        let stale_count = self
            .project
            .artifacts
            .iter()
            .filter(|a| stale.contains(&a.id))
            .count();
        let has_artifacts = !self.project.artifacts.is_empty();
        let generate_tip = if has_artifacts {
            t!("menu.file.generate_fabrication.tip")
        } else {
            t!("menu.file.generate_fabrication.none")
        };
        let panel_tip = if self.panel_enabled {
            t!("manufacture.tool.panelize.tip")
        } else {
            t!("manufacture.tool.panelize.off_tip")
        };
        let export_tip = if self.manufacture_export_enabled() {
            t!("manufacture.tool.export.tip")
        } else {
            t!("manufacture.tool.export.off_tip")
        };
        let run_tip = if self.manufacture_run_enabled() {
            t!("manufacture.tool.run.tip")
        } else {
            t!("manufacture.tool.run.off_tip")
        };
        let labels = ui.available_width() >= LABELS_FROM;
        let tool = |ui: &mut egui::Ui, icon: icons::Icon, label: &str, tip: &str, enabled| {
            if labels {
                button::ghost_button(ui, Some(icon), label, tip, Size::Normal, enabled).clicked()
            } else {
                button::icon_button(ui, icon, label, tip, Size::Normal, enabled).clicked()
            }
        };
        ui.horizontal_centered(|ui| {
            ui.add_space(Self::PAGE_GUTTER - theme::SPACE[1]);
            ui.spacing_mut().item_spacing.x = theme::SPACE[0];
            let generate = t!("manufacture.tool.generate_all");
            let generate_clicked = if labels {
                button::primary_button(
                    ui,
                    None,
                    &generate,
                    &generate_tip,
                    Size::Normal,
                    has_artifacts,
                )
                .clicked()
            } else {
                tool(ui, icons::BOLT, &generate, &generate_tip, has_artifacts)
            };
            if generate_clicked {
                self.generate_fabrication_files();
            }
            Self::toolbar_divider(ui, &tokens);
            if tool(
                ui,
                icons::PLUS,
                &t!("manufacture.tool.add_output"),
                &t!("manufacture.tool.add_output.tip"),
                true,
            ) {
                self.manufacture_add_default_output();
            }
            if tool(
                ui,
                icons::LAYERS,
                &t!("manufacture.tool.panelize"),
                &panel_tip,
                self.panel_enabled,
            ) {
                self.export_panel_files();
            }
            Self::toolbar_divider(ui, &tokens);
            if tool(
                ui,
                icons::GEAR,
                &t!("manufacture.tool.machine_picker"),
                &t!("manufacture.tool.machine_picker.tip"),
                true,
            ) {
                self.region().left_tab = "machines".to_owned();
            }
            if tool(
                ui,
                icons::REFRESH,
                &t!("manufacture.tool.run"),
                &run_tip,
                self.manufacture_run_enabled(),
            ) {
                self.manufacture_run_selection();
            }
            if tool(
                ui,
                icons::UPLOAD,
                &t!("manufacture.tool.export"),
                &export_tip,
                self.manufacture_export_enabled(),
            ) {
                self.manufacture_export_selection();
            }
            Self::toolbar_divider(ui, &tokens);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = theme::SPACE[2];
                if labels && stale_count > 0 {
                    let label = t!("manufacture.tool.stale_count", count = stale_count);
                    ui.label(crate::fonts::caption(label.clone()).color(tokens.gold))
                        .on_hover_text(t!("manufacture.tool.stale_count.tip"))
                        .named(&label);
                }
                ui.add_space(theme::SPACE[2]);
                if labels {
                    // Right to left: the words come first so they sit right of the box.
                    ui.label(
                        crate::fonts::text(
                            crate::fonts::Role::Body,
                            t!("manufacture.tool.preview"),
                        )
                        .color(tokens.text),
                    )
                    .on_hover_text(t!("manufacture.tool.preview.tip"));
                }
                checkbox(
                    ui,
                    &mut self.plot_viewer.show_preview,
                    &t!("manufacture.tool.preview"),
                    &t!("manufacture.tool.preview.tip"),
                );
            });
        });
    }

    fn manufacture_add_default_output(&mut self) {
        if self
            .project
            .artifacts
            .iter()
            .any(|a| a.kind == "copper_plot")
        {
            self.message = t!("manufacture.tool.add_output.exists");
            return;
        }
        let before = self.revision;
        self.run(
            "artifact.add",
            json!({
                "name": t!("manufacture.tool.add_output.default_name"),
                "kind": "copper_plot",
                "path": "pcb-F.Cu.gbr",
                "layers": ["F.Cu"]
            }),
        );
        if self.revision != before {
            self.refresh();
            self.message = t!("manufacture.tool.add_output.done");
            if let Some(a) = self
                .project
                .artifacts
                .iter()
                .find(|a| a.kind == "copper_plot")
            {
                self.select_subject(Selection::Artifact(artifact_rows::rest_of(a)));
            }
        }
    }

    fn manufacture_export_enabled(&self) -> bool {
        matches!(self.subject, Selection::Artifact(_))
            && self.manufacture_selected_artifact().is_some()
    }

    fn manufacture_run_enabled(&self) -> bool {
        self.manufacture_export_enabled()
    }

    fn manufacture_selected_artifact(&self) -> Option<Id> {
        let Selection::Artifact(rest) = &self.subject else {
            return None;
        };
        artifact_rows::record(&self.project, rest).map(|a| a.id)
    }

    fn manufacture_export_selection(&mut self) {
        let Selection::Artifact(rest) = self.subject.clone() else {
            return;
        };
        let Some(id) = self.manufacture_selected_artifact() else {
            return;
        };
        let directory = self.make_directory();
        if std::fs::create_dir_all(&directory).is_err() {
            self.message = t!("status.write_make_files.that_folder_could_not_be");
            return;
        }
        self.run(
            "artifact.export",
            json!({"id": id, "directory": &directory}),
        );
        // The command reports the record id, which `run` takes for an object.
        self.select_subject(Selection::Artifact(rest));
    }

    fn manufacture_run_selection(&mut self) {
        self.manufacture_export_selection();
    }
}
