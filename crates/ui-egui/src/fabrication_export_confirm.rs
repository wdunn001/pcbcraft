//! Confirms fabrication export when checks report errors or unrouted nets.
//!
//! Context: issue #1305. Nothing is written until the person exports anyway.
//!
//! # Rules
//! - Warnings alone export with no extra step.
//! - Show list opens the Findings sheet; Go back drops the pending export.
//!
//! # Dependencies
//! - crates/engine/src/finding_set.rs (`FabricationFindingCounts`)
//! - crates/ui-egui/src/bottom_sheet.rs (`SheetTab::Findings`)
//!
//! # Do not
//! - Block MCP or engine exports; the UI only gates controls that write files here.

use crate::a11y::Named;
use crate::{App, Tab, bottom_sheet, t};
use pcbcraft_doc::Id;
use pcbcraft_engine::FabricationFindingCounts;
use serde_json::Value;

/// What runs after the person chooses Export anyway.
#[derive(Clone)]
pub(crate) enum PendingFabricationExport {
    ToolCall {
        name: String,
        args: Value,
    },
    GenerateStaleArtifacts,
    ExportArtifact {
        id: Id,
    },
    ExportPanel,
    ExportPackage {
        params: Value,
    },
    DialogGo,
    UvPrint {
        side: String,
        label: String,
    },
    JobFile {
        job: String,
        kind: String,
        label: String,
    },
    FabComplete,
}

/// Dialog state for a blocked fabrication export.
#[derive(Clone, Default)]
pub(crate) struct State {
    /// Whether the confirm window is visible.
    pub open: bool,
    /// Counts shown in the window.
    pub counts: FabricationFindingCounts,
    pending: Option<PendingFabricationExport>,
}

impl State {
    /// Close the window and forget any pending export.
    pub fn clear(&mut self) {
        self.open = false;
        self.pending = None;
    }
}

impl App {
    /// Live counts from the open session for export gating.
    pub(crate) fn fabrication_finding_counts(&self) -> FabricationFindingCounts {
        match self.session.lock() {
            Ok(session) => session.fabrication_finding_counts(),
            Err(_) => FabricationFindingCounts::default(),
        }
    }

    /// Returns true when export is held for confirmation.
    pub(crate) fn offer_fabrication_export_confirm(
        &mut self,
        pending: PendingFabricationExport,
    ) -> bool {
        let counts = self.fabrication_finding_counts();
        if !counts.needs_confirm() {
            return false;
        }
        self.fabrication_export_confirm.open = true;
        self.fabrication_export_confirm.counts = counts;
        self.fabrication_export_confirm.pending = Some(pending);
        true
    }

    fn run_pending_fabrication_export(
        &mut self,
        ctx: &egui::Context,
        pending: PendingFabricationExport,
    ) {
        match pending {
            PendingFabricationExport::ToolCall { name, args } => {
                if name == "gerber.export"
                    && let Some(path) = args.get("path").and_then(|v| v.as_str())
                    && std::fs::create_dir_all(path).is_err()
                {
                    self.message = t!("status.write_make_files.that_folder_could_not_be");
                    return;
                }
                let _ = self.tool_call(&name, args);
            }
            PendingFabricationExport::GenerateStaleArtifacts => {
                self.generate_fabrication_files_confirmed();
            }
            PendingFabricationExport::ExportArtifact { id } => {
                self.export_artifact_confirmed(id);
            }
            PendingFabricationExport::ExportPanel => {
                self.export_panel_files_confirmed();
            }
            PendingFabricationExport::UvPrint { side, label } => {
                self.write_uv_print_files_confirmed(&side, &label);
            }
            PendingFabricationExport::JobFile { job, kind, label } => {
                self.write_job_file_confirmed(&job, &kind, &label);
            }
            PendingFabricationExport::FabComplete => {
                self.write_fab_complete_confirmed();
            }
            PendingFabricationExport::ExportPackage { params } => {
                if self.tool_call("package.export", params) {
                    self.edit.dialog.open = false;
                }
            }
            PendingFabricationExport::DialogGo => {
                self.fabrication_export_skip_confirm = true;
                let dialog = self.edit.dialog.clone();
                if self.run_dialog_export_confirmed(ctx, &dialog) {
                    self.edit.dialog.open = false;
                }
                self.fabrication_export_skip_confirm = false;
            }
        }
    }

    /// Paints the confirm window when fabrication export is blocked.
    pub(super) fn fabrication_export_confirm_window(&mut self, ctx: &egui::Context) {
        if !self.fabrication_export_confirm.open {
            return;
        }
        let counts = self.fabrication_export_confirm.counts;
        let mut open = true;
        let mut go_back = false;
        let mut export_anyway = false;
        egui::Window::new(t!("export.confirm.title"))
            .id(egui::Id::new("fabrication-export-confirm"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .order(egui::Order::Foreground)
            .default_width(320.0)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(t!("export.confirm.intro"));
                ui.add_space(6.0);
                ui.label(t!("export.confirm.errors", count = counts.errors));
                ui.label(t!("export.confirm.warnings", count = counts.warnings));
                ui.label(t!("export.confirm.unrouted", count = counts.unrouted_nets));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let show = ui
                        .button(t!("export.confirm.show_list"))
                        .named(&t!("export.confirm.show_list"))
                        .on_hover_text(t!("export.confirm.show_list.tip"));
                    if show.clicked() {
                        self.change_tab(Tab::Analyze);
                        self.open_sheet(bottom_sheet::SheetTab::Findings);
                    }
                    if ui
                        .button(t!("export.confirm.go_back"))
                        .named(&t!("export.confirm.go_back"))
                        .on_hover_text(t!("export.confirm.go_back.tip"))
                        .clicked()
                    {
                        go_back = true;
                    }
                    if ui
                        .button(t!("export.confirm.export_anyway"))
                        .named(&t!("export.confirm.export_anyway"))
                        .on_hover_text(t!("export.confirm.export_anyway.tip"))
                        .clicked()
                    {
                        export_anyway = true;
                    }
                });
            });
        if export_anyway && let Some(pending) = self.fabrication_export_confirm.pending.take() {
            self.fabrication_export_confirm.open = false;
            self.run_pending_fabrication_export(ctx, pending);
        }
        if !open || go_back || export_anyway {
            self.fabrication_export_confirm.clear();
        }
    }
}
