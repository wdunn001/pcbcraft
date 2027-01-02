//! The bottom sheet: a collapsible panel under the canvas with the tabs
//! Findings, Output and Console.
//!
//! Context: it replaces the old Checks page (epic #758, tickets #769, #779).
//! Collapsed it is a 36 px tab strip; View > Checks and the status bar counts
//! open it on Findings.
//!
//! Open, the sheet is resized by dragging its top edge. The height it was dragged to is
//! kept for the session, once for the Parts tab and once for the other tabs, and the
//! collapse chevron still folds it to the strip and reopens it at that height.
//!
//! Local rules: all words come from `crates/text/strings/en.json`; every
//! control carries a tooltip; findings are read from `App::checks` and
//! changed only through engine commands (`rules.exclude`,
//! `rules.exclude_region`).

use super::finding_set::{Counts, FindingSet, Loudness, Row};
use super::*;
use pcbcraft_doc::Id;
use pcbcraft_rules::is_signal_integrity;

#[path = "decoupling_table.rs"]
mod decoupling_table;
#[path = "plot/mod.rs"]
mod plot;
#[path = "simulation_tab.rs"]
mod simulation_tab;

/// What a row of a finding's right-click menu does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FindingAct {
    Show,
    Hide,
    Mute,
}

/// The tabs of the bottom sheet.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum SheetTab {
    #[default]
    Findings,
    Output,
    Console,
    Parts,
    Simulation,
}

impl SheetTab {
    /// The region tab id this variant answers to.
    fn id(self) -> &'static str {
        match self {
            SheetTab::Findings => "findings",
            SheetTab::Output => "output",
            SheetTab::Console => "console",
            SheetTab::Parts => "parts",
            SheetTab::Simulation => "simulation",
        }
    }
    fn from_id(id: &str) -> Self {
        match id {
            "output" => SheetTab::Output,
            "console" => SheetTab::Console,
            "parts" => SheetTab::Parts,
            "simulation" => SheetTab::Simulation,
            _ => SheetTab::Findings,
        }
    }
}

/// Which findings the Findings tab lists.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum SeverityFilter {
    #[default]
    All,
    Errors,
    Warnings,
    Notes,
}

/// A batch export of artifact files shown on the Output tab.
#[derive(Clone, Debug)]
pub(crate) struct OutputRun {
    directory: String,
    total: usize,
    done: usize,
    ids: Vec<Id>,
    cancelled: bool,
    /// Set when a second start is refused; shown on the Output tab until the run ends.
    refusal: Option<String>,
}

impl OutputRun {
    pub(crate) fn total(&self) -> usize {
        self.total
    }

    pub(crate) fn done(&self) -> usize {
        self.done
    }

    pub(crate) fn ids(&self) -> &[Id] {
        &self.ids
    }

    pub(crate) fn directory(&self) -> &str {
        &self.directory
    }

    pub(crate) fn refusal(&self) -> Option<&str> {
        self.refusal.as_deref()
    }
}

/// Why a file-manager child exit counts as failure (language-neutral; translate on the UI thread).
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FolderOpenWaitError {
    Unavailable,
}

/// State of the bottom sheet.
#[derive(Debug, Default)]
pub(crate) struct SheetState {
    pub(crate) filter: SeverityFilter,
    pub(crate) group: si_findings::FindingsGroup,
    /// Simulation tab: plot settings, run rows and the selected rail.
    pub(crate) simulation: simulation_tab::SimulationTabState,
    /// While set, one artifact is written per frame on the Output tab.
    pub(crate) output_run: Option<OutputRun>,
    /// Console tab: show tool commands and other technical lines.
    pub(crate) console_detail: bool,
    /// Recent fabrication runs on the Output tab, newest last.
    pub(crate) output_lines: Vec<SheetOutputLine>,
    /// Set while a background thread waits on the file manager child.
    #[cfg(not(target_arch = "wasm32"))]
    open_folder_pending: Option<std::sync::mpsc::Receiver<Result<(), FolderOpenWaitError>>>,
}

/// One finished fabrication run shown on the Output tab.
#[derive(Clone, Debug)]
pub(crate) struct SheetOutputLine {
    pub(crate) at_secs: u64,
    pub(crate) status: crate::ui_kit::rows::OutputLineStatus,
    pub(crate) text: String,
}

impl App {
    /// Height of the tab strip, and of the sheet when collapsed.
    const SHEET_STRIP: f32 = 36.0;
    /// Height of the sheet when open.
    const SHEET_OPEN: f32 = 232.0;
    /// Height of the sheet when open on the Parts tab, which carries a tool row above the grid.
    const SHEET_PARTS: f32 = 330.0;
    /// The shortest an open sheet can be dragged: the tab strip and a couple of rows.
    const SHEET_SHORTEST: f32 = 120.0;
    /// The share of the window height an open sheet can be dragged up to, so the canvas stays.
    const SHEET_TALLEST_SHARE: f32 = 0.7;

    /// Opens the sheet on a tab.
    ///
    /// # Rules
    /// Used by View > Checks and the status bar counts.
    pub(crate) fn open_sheet(&mut self, tab: SheetTab) {
        let region = self.region();
        region.bottom_open = true;
        region.bottom_tab = tab.id().to_owned();
    }

    /// Starts writing stale artifact files into `directory`, one per frame.
    ///
    /// # Rules
    /// - Opens the bottom sheet on Output. `tick_sheet_output_run` does the work.
    /// - Refuses when a batch is still writing, stores the notice on that run, and opens Output.
    pub(crate) fn begin_sheet_output_run(&mut self, ids: Vec<Id>, directory: String) {
        if ids.is_empty() {
            return;
        }
        if matches!(
            self.sheet.output_run.as_ref(),
            Some(run) if !run.cancelled && run.done() < run.total()
        ) {
            if let Some(run) = self.sheet.output_run.as_mut() {
                run.refusal = Some(t!("sheet.output_already_running"));
            }
            self.open_sheet(SheetTab::Output);
            return;
        }
        let total = ids.len();
        self.sheet.output_run = Some(OutputRun {
            directory,
            total,
            done: 0,
            ids,
            cancelled: false,
            refusal: None,
        });
        self.open_sheet(SheetTab::Output);
    }

    /// Drops a batch export that was still writing when the open design changes.
    ///
    /// # Rules
    /// - Called when the shell replaces the open design (close, open, or new).
    pub(crate) fn drop_sheet_output_run(&mut self) {
        self.sheet.output_run = None;
    }

    /// Writes the next artifact file or finishes the batch started by
    /// [`begin_sheet_output_run`].
    ///
    /// # Rules
    /// - Runs on the first layout pass only: a frame that is laid out again still writes one file.
    /// - Leaves the selection as it was, also when a file cannot be written.
    pub(crate) fn tick_sheet_output_run(&mut self, ctx: &egui::Context) {
        if ctx.current_pass_index() > 0 {
            return;
        }
        if matches!(
            self.sheet.output_run.as_ref(),
            Some(run) if run.cancelled
        ) {
            self.message = t!("sheet.output_cancelled");
            self.sheet.output_run = None;
            return;
        }
        if matches!(
            self.sheet.output_run.as_ref(),
            Some(run) if run.done() >= run.total()
        ) {
            self.sheet.output_run = None;
            return;
        }
        let Some(run) = self.sheet.output_run.as_ref() else {
            return;
        };
        let index = run.done();
        let id = run.ids()[index];
        let directory = run.directory().to_owned();
        let total = run.total();
        let revision = self.revision;
        // The command reports the record id, which `run` takes for a picked object.
        let kept = (self.selected, self.selected_unit);
        self.run(
            "artifact.export",
            serde_json::json!({"id": id, "directory": &directory}),
        );
        (self.selected, self.selected_unit) = kept;
        if self.revision == revision {
            self.sheet.output_run = None;
            return;
        }
        let Some(run) = self.sheet.output_run.as_mut() else {
            return;
        };
        run.done = index + 1;
        if run.done < total {
            ctx.request_repaint();
            return;
        }
        let directory = run.directory().to_owned();
        self.sheet.output_run = None;
        self.sheet.output_lines.push(SheetOutputLine {
            at_secs: crate::wall_clock::unix_secs_now(),
            status: crate::ui_kit::rows::OutputLineStatus::Ok,
            text: t!("sheet.output_finished", done = total, directory = directory),
        });
        if self.sheet.output_lines.len() > 20 {
            let drop = self.sheet.output_lines.len() - 20;
            self.sheet.output_lines.drain(0..drop);
        }
        self.message = t!("menu.file.generate_fabrication.done", count = total);
    }

    /// Opens the make folder in the system file manager when the host allows it.
    pub(crate) fn open_make_folder(&mut self) {
        let directory = self.make_directory();
        if directory.trim().is_empty() {
            self.message = t!("sheet.open_folder.no_folder");
            return;
        }
        #[cfg(target_arch = "wasm32")]
        {
            match open_folder_in_file_manager(&directory) {
                Ok(()) => self.message = t!("sheet.open_folder.done"),
                Err(reason) => self.message = t!("sheet.open_folder.failed", reason = reason),
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            if self.sheet.open_folder_pending.is_some() {
                return;
            }
            match start_open_folder_in_file_manager(&directory) {
                Ok(rx) => self.sheet.open_folder_pending = Some(rx),
                Err(reason) => self.message = t!("sheet.open_folder.failed", reason = reason),
            }
        }
    }

    /// Applies the result of a background file-manager launch when it is ready.
    fn poll_open_folder_pending(&mut self, ctx: &egui::Context) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            use std::sync::mpsc::TryRecvError;
            use std::time::Duration;
            let Some(rx) = self.sheet.open_folder_pending.as_ref() else {
                return;
            };
            match rx.try_recv() {
                Ok(outcome) => {
                    self.sheet.open_folder_pending = None;
                    self.message = folder_open_message_after_wait(outcome);
                }
                Err(TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(100));
                }
                Err(TryRecvError::Disconnected) => {
                    self.sheet.open_folder_pending = None;
                }
            }
        }
        let _ = ctx;
    }

    /// Draws the sheet at the bottom of the centre area.
    ///
    /// # Rules
    /// Call before the canvas so the canvas gets the remaining height.
    ///
    /// # Do not
    /// Draw it across the asides; it sits under the canvas only.
    pub(crate) fn bottom_sheet(&mut self, ui: &mut egui::Ui) {
        self.poll_open_folder_pending(ui.ctx());
        let findings = self.findings();
        let count = findings.counts();
        let open = self.region().bottom_open;
        let tab = SheetTab::from_id(&self.region().bottom_tab);
        let panel = if open {
            let (id, default) = if tab == SheetTab::Parts {
                ("bottom-sheet-parts", Self::SHEET_PARTS)
            } else {
                ("bottom-sheet-open", Self::SHEET_OPEN)
            };
            let tallest = (ui.ctx().content_rect().height() * Self::SHEET_TALLEST_SHARE)
                .max(Self::SHEET_SHORTEST + 1.0);
            egui::Panel::bottom(id)
                .resizable(true)
                .default_size(default)
                .size_range(Self::SHEET_SHORTEST..=tallest)
        } else {
            egui::Panel::bottom("bottom-sheet")
                .exact_size(Self::SHEET_STRIP)
                .resizable(false)
        };
        panel
            .frame(Self::dock_frame(ui.style()).inner_margin(egui::Margin::symmetric(12, 4)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.set_min_height(Self::SHEET_STRIP - 8.0);
                    self.sheet_tab_strip(ui, count, open, tab);
                });
                if open {
                    ui.separator();
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| match tab {
                            SheetTab::Findings => self.sheet_findings(ui, &findings),
                            SheetTab::Output => self.sheet_output(ui),
                            SheetTab::Console => self.sheet_console(ui),
                            SheetTab::Parts => self.sheet_parts(ui),
                            SheetTab::Simulation => self.sheet_simulation(ui),
                        });
                }
            });
    }

    fn sheet_tab_strip(&mut self, ui: &mut egui::Ui, count: Counts, open: bool, current: SheetTab) {
        use crate::ui_kit::{
            button::{Size, icon_button},
            chip::BadgeKind,
            icons as kit_icons,
            tab_bar::{TabBarExtras, TabItem, TabSize, tab_bar},
        };
        let tabs = self.workspace().bottom_tabs();
        let labels: Vec<(SheetTab, String, String)> = tabs
            .iter()
            .map(|t| (SheetTab::from_id(t.id), (t.label)(), (t.tip)()))
            .collect();
        let findings_header = open && current == SheetTab::Findings;
        // Below 480 points the run and filter controls move to a second row so the tab labels fit.
        let narrow = findings_header && ui.available_width() < 480.0;
        let items: Vec<TabItem<'_>> = labels
            .iter()
            .map(|(tab, label, tip)| {
                let mut item = TabItem::new(label, tip);
                if *tab == SheetTab::Findings && count.total() > 0 && !narrow {
                    let kind = if count.errors > 0 {
                        BadgeKind::Error
                    } else {
                        BadgeKind::Warning
                    };
                    item.badge = Some((count.total().to_string(), kind));
                }
                item
            })
            .collect();
        let mut index = labels.iter().position(|(t, ..)| *t == current).unwrap_or(0);
        // The tab bar takes the width left after the buttons at the right.
        let right_w = if findings_header && !narrow {
            300.0
        } else {
            40.0
        };
        let bar_w = (ui.available_width() - right_w).max(120.0);
        let ws = self.workspace().id();
        let region_ids: Vec<String> = tabs
            .iter()
            .map(|t| tour::anchor::region_tab_id(ws, t.id))
            .collect();
        let region_refs: Vec<&str> = region_ids.iter().map(String::as_str).collect();
        let mut paint_tabs = |ui: &mut egui::Ui| {
            ui.allocate_ui(egui::vec2(bar_w, TabSize::Sheet.height()), |ui| {
                let mut pick = None;
                tab_bar(
                    ui,
                    "bottom-sheet-tabs",
                    &mut index,
                    &items,
                    TabSize::Sheet,
                    TabBarExtras {
                        tour_anchors: Some(&region_refs),
                        context_pick: &mut pick,
                        context_menu: None,
                    },
                )
            })
            .inner
        };
        let collapse_clicked = |ui: &mut egui::Ui| {
            let (icon, name, tip) = if open {
                (
                    kit_icons::CHEVRON_DOWN,
                    t!("sheet.collapse"),
                    t!("sheet.collapse.tip"),
                )
            } else {
                (
                    kit_icons::CHEVRON_UP,
                    t!("sheet.expand"),
                    t!("sheet.expand.tip"),
                )
            };
            icon_button(ui, icon, &name, &tip, Size::Normal, true).clicked()
        };
        let response = if narrow {
            let mut tab_response = None;
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    tab_response = Some(paint_tabs(ui));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if collapse_clicked(ui) {
                            self.region().bottom_open = !open;
                        }
                    });
                });
                ui.horizontal(|ui| {
                    self.sheet_findings_toolbar(
                        ui,
                        (ui.available_width() * 0.55).clamp(96.0, 160.0),
                    );
                });
            });
            tab_response.unwrap_or_else(|| paint_tabs(ui))
        } else {
            let tab_response = paint_tabs(ui);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if collapse_clicked(ui) {
                    self.region().bottom_open = !open;
                }
                if findings_header {
                    self.sheet_findings_toolbar(ui, 140.0);
                }
            });
            tab_response
        };
        if response.changed()
            && let Some((tab, ..)) = labels.get(index)
        {
            self.open_sheet(*tab);
        }
    }

    /// Run checks and the severity filter on the Findings tab header.
    fn sheet_findings_toolbar(&mut self, ui: &mut egui::Ui, filter_width: f32) {
        use crate::ui_kit::button::{Size, secondary_button};
        self.tour_panel_hints(ui);
        let run = t!("sheet.run_checks");
        if secondary_button(
            ui,
            None,
            &run,
            &t!("sheet.run_checks.tip"),
            Size::Normal,
            true,
        )
        .clicked()
        {
            // Checks are recomputed from the session whenever its
            // revision differs from ours, so a mismatch forces a rerun.
            self.revision = self.revision.wrapping_add(1);
            self.message = t!("sheet.checks_ran");
        }
        let options = [
            SeverityFilter::All,
            SeverityFilter::Errors,
            SeverityFilter::Warnings,
            SeverityFilter::Notes,
        ];
        let labels: Vec<String> = options.iter().map(|f| Self::filter_label(*f)).collect();
        let names: Vec<&str> = labels.iter().map(String::as_str).collect();
        let mut idx = options
            .iter()
            .position(|f| *f == self.sheet.filter)
            .unwrap_or(0);
        crate::ui_kit::select::select(
            ui,
            "sheet-severity",
            &mut idx,
            &names,
            &t!("sheet.filter.name"),
            &t!("sheet.filter.tip"),
            filter_width,
        );
        if let Some(f) = options.get(idx) {
            self.sheet.filter = *f;
        }
    }

    /// The check family the Findings tab lists.
    fn sheet_group_select(&mut self, ui: &mut egui::Ui, width: f32) {
        let options = [
            si_findings::FindingsGroup::All,
            si_findings::FindingsGroup::SignalIntegrity,
        ];
        let labels: Vec<String> = options.iter().map(|g| App::si_group_label(*g)).collect();
        let names: Vec<&str> = labels.iter().map(String::as_str).collect();
        let mut idx = options
            .iter()
            .position(|g| *g == self.sheet.group)
            .unwrap_or(0);
        crate::ui_kit::select::select(
            ui,
            "sheet-group",
            &mut idx,
            &names,
            &t!("sheet.group.name"),
            &t!("sheet.group.tip"),
            width,
        );
        if let Some(g) = options.get(idx) {
            self.sheet.group = *g;
        }
    }

    fn filter_label(f: SeverityFilter) -> String {
        match f {
            SeverityFilter::All => t!("sheet.filter_all"),
            SeverityFilter::Errors => t!("sheet.filter_errors"),
            SeverityFilter::Warnings => t!("sheet.filter_warnings"),
            SeverityFilter::Notes => t!("sheet.filter_notes"),
        }
    }

    fn sheet_findings(&mut self, ui: &mut egui::Ui, findings: &FindingSet) {
        let filter = self.sheet.filter;
        self.checks_view(ui);
        self.sheet_decoupling_table(ui);
        // In the body: the header row has no room for it on a narrow window.
        ui.horizontal_wrapped(|ui| self.sheet_group_select(ui, 140.0));
        self.si_group_kinds_line(ui);
        let rows: Vec<Row> = findings
            .visible(filter)
            .filter(|r| self.sheet.group.allows(&r.code))
            .cloned()
            .collect();
        if findings.counts().total() == 0 {
            empty_state(ui, EMPTY_CHECKS, self.muted());
            ui.label(
                egui::RichText::new(t!("checks.checks_view.no_problems"))
                    .font(crate::fonts::Role::Body.font())
                    .color(self.accent()),
            );
        }
        for (i, row) in rows.into_iter().enumerate() {
            ui.push_id(i, |ui| self.sheet_row(ui, row));
        }
        ui.add_space(8.0);
        self.about_these_checks(ui);
    }

    /// Scope text for the built-in checks, tucked under a closed disclosure.
    fn about_these_checks(&mut self, ui: &mut egui::Ui) {
        let muted = self.muted();
        let header = egui::CollapsingHeader::new(t!("sheet.about_these_checks"))
            .id_salt("about-these-checks")
            .default_open(false)
            .show(ui, |ui| {
                ui.label(
                    egui::RichText::new(t!("checks.checks_view.electrical"))
                        .strong()
                        .color(muted),
                );
                ui.label(t!("checks.checks_view.whether_the_wiring_makes_electrical"));
                ui.label(t!("checks.checks_view.electrical_does_not_cover"));
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new(t!("checks.checks_view.board"))
                        .strong()
                        .color(muted),
                );
                ui.label(t!("checks.checks_view.whether_the_copper_can_actually"));
                ui.label(t!("checks.checks_view.board_does_not_cover"));
            });
        header
            .header_response
            .on_hover_text(t!("sheet.about_these_checks.tip"));
    }

    /// The width Show, Hide and Mute take side by side on a finding row.
    fn finding_buttons_width(ui: &egui::Ui) -> f32 {
        use crate::ui_kit::button::{Kind, Look, Size, measure};
        let width = |kind, label: String| {
            measure(
                ui,
                &Look {
                    kind,
                    size: Size::Small,
                    icon: None,
                    label: &label,
                },
            )
            .x
        };
        width(Kind::Secondary, t!("sheet.show"))
            + width(Kind::Ghost, t!("sheet.hide"))
            + width(Kind::Ghost, t!("sheet.mute"))
            + 2.0 * ui.spacing().item_spacing.x
    }

    fn sheet_row(&mut self, ui: &mut egui::Ui, row: Row) {
        // The whole row answers a right click; the buttons inside sit above it.
        let (area, area_response) = ui.allocate_exact_size(
            egui::vec2(
                ui.available_width(),
                crate::ui_kit::rows::FINDING_COMPACT_HEIGHT,
            ),
            egui::Sense::hover(),
        );
        if let Some(act) =
            crate::ui_kit::menu::context(&area_response, "finding", || Self::finding_menu(&row))
        {
            match act {
                FindingAct::Show => self.show_finding(&row),
                FindingAct::Hide => self.run(
                    "rules.exclude",
                    json!({"code": row.code, "ids": row.objects.clone()}),
                ),
                FindingAct::Mute => self.mute_area(&row),
            }
        }
        // The buttons keep their room at the right; the message takes what is left.
        let buttons_width = Self::finding_buttons_width(ui);
        let split = (area.right() - buttons_width).max(area.left());
        let mut words = area;
        words.set_right((split - ui.spacing().item_spacing.x).max(area.left()));
        let mut buttons = area;
        buttons.set_left(split);
        let (colour, word) = match row.loudness {
            Loudness::Error => (Color32::from_rgb(225, 90, 80), t!("sheet.severity_error")),
            Loudness::Warning => (
                Color32::from_rgb(230, 170, 60),
                t!("sheet.severity_warning"),
            ),
            Loudness::Note => (self.muted(), t!("sheet.severity_note")),
        };
        let net = row
            .objects
            .first()
            .map(|&first| self.project.net_name(first).to_owned())
            .filter(|net| net != "unassigned");
        let chip_width = net.as_ref().map_or(0.0, |net| {
            ui.painter()
                .layout_no_wrap(
                    net.clone(),
                    crate::fonts::Role::Caption.font(),
                    Color32::PLACEHOLDER,
                )
                .size()
                .x
                + ui.spacing().item_spacing.x
        });
        let tip = if row.hint.is_empty() {
            t!("sheet.show.tip")
        } else {
            // Library findings carry their fix in the tooltip, which
            // keeps the row on one line beside its buttons.
            t!("library.library_checks_section.fix_hint", hint = row.hint)
        };
        let gap = ui.spacing().item_spacing.x;
        let dot_rect = egui::Rect::from_center_size(
            egui::pos2(words.min.x + 7.0, words.center().y),
            egui::vec2(14.0, 14.0),
        );
        let dot_response = ui.allocate_rect(dot_rect, egui::Sense::hover());
        ui.painter().circle_filled(dot_rect.center(), 5.0, colour);
        let heading = custom_heading(&self.project, &row.code);
        dot_response.on_hover_text(t!(
            "sheet.finding_dot.tip",
            severity = word.as_str(),
            heading = heading.as_str()
        ));
        let chip_left = (words.right() - chip_width).max(words.left());
        let message_rect = egui::Rect::from_min_max(
            egui::pos2((dot_rect.right() + gap).min(chip_left), words.top()),
            egui::pos2(chip_left, words.bottom()),
        );
        // Pointer users open the finding from the message; keyboard users use Show.
        // The click target stays out of AccessKit so Tab follows Show, Hide, Mute only.
        let message_response = ui.allocate_rect(message_rect, egui::Sense::click());
        ui.ctx()
            .accesskit_node_builder(message_response.id, |node| {
                node.set_hidden();
            });
        let ink = ui.style().visuals.text_color();
        let mut job = egui::text::LayoutJob::simple_singleline(
            row.message.clone(),
            crate::fonts::Role::Body.font(),
            ink,
        );
        let room = message_rect.width().max(0.0);
        if room > 0.0 {
            job.wrap = egui::text::TextWrapping::truncate_at_width(room);
        }
        let galley = ui.painter().layout_job(job);
        let cy = message_rect.center().y;
        ui.painter().galley(
            egui::pos2(message_rect.min.x, cy - galley.size().y / 2.0),
            galley,
            ink,
        );
        if message_response.on_hover_text(tip).clicked() {
            self.show_finding(&row);
        }
        if let Some(net) = net {
            let chip_rect = egui::Rect::from_min_max(
                egui::pos2(chip_left, words.top()),
                egui::pos2(words.right(), words.bottom()),
            );
            let mut chip_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(chip_rect)
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            chip_ui
                .label(
                    egui::RichText::new(net)
                        .font(crate::fonts::Role::Caption.font())
                        .background_color(self.colours().icon_fill),
                )
                .on_hover_text(t!("sheet.net_chip.tip"));
        }
        // Added left to right, so Tab visits Show, Hide, Mute as they read.
        let mut buttons_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(buttons)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        {
            let ui = &mut buttons_ui;
            let has = !row.objects.is_empty();
            use crate::ui_kit::button::{Size, ghost_button, secondary_button};
            if secondary_button(
                ui,
                None,
                &t!("sheet.show"),
                &t!("sheet.show.tip"),
                Size::Small,
                has,
            )
            .clicked()
            {
                self.show_finding(&row);
            }
            if ghost_button(
                ui,
                None,
                &t!("sheet.hide"),
                &t!("sheet.hide.tip"),
                Size::Small,
                has,
            )
            .clicked()
            {
                self.run(
                    "rules.exclude",
                    json!({"code": row.code, "ids": row.objects.clone()}),
                );
            }
            if ghost_button(
                ui,
                None,
                &t!("sheet.mute"),
                &t!("sheet.mute.tip"),
                Size::Small,
                has,
            )
            .clicked()
            {
                self.mute_area(&row);
            }
        }
    }

    /// The right-click menu of a finding: show it, hide it, mute its area.
    ///
    /// # Rules
    /// - Hide and Mute need an object to act on; without one they are disabled and say why.
    ///
    /// # Dependencies
    /// - crates/ui-egui/src/ui_kit/menu.rs (`Menu`, `Item`).
    ///
    /// # Do not
    /// - Run the command here; `sheet_row` runs the returned [`FindingAct`].
    fn finding_menu(row: &Row) -> Vec<crate::ui_kit::menu::Entry<FindingAct>> {
        use crate::ui_kit::menu::{Item, Menu};
        use crate::ui_kit::{icons as kit, menu_icons as glyph};
        let has = !row.objects.is_empty();
        let why = t!("sheet.menu.no_objects.tip");
        Menu::new()
            .group([
                Item::new(FindingAct::Show, t!("sheet.show"), t!("sheet.show.tip"))
                    .icon(kit::EYE)
                    .enabled_if(has, why.clone())
                    .into(),
            ])
            .group([
                Item::new(FindingAct::Hide, t!("sheet.hide"), t!("sheet.hide.tip"))
                    .icon(kit::EYE_OFF)
                    .enabled_if(has, why.clone())
                    .into(),
                Item::new(FindingAct::Mute, t!("sheet.mute"), t!("sheet.mute.tip"))
                    .icon(glyph::MUTE)
                    .enabled_if(has, why)
                    .into(),
            ])
            .entries()
    }

    /// Selects the first object a finding names, on the sheet or board that
    /// the finding belongs to.
    pub(crate) fn show_finding(&mut self, row: &Row) {
        if let Some(name) = &row.footprint {
            if let Some(def) = self
                .project
                .library
                .footprints
                .iter()
                .find(|d| d.name == *name)
                .cloned()
            {
                self.library.editor.draft = Some(authoring::Draft::footprint(def));
                self.library_show_editor();
            }
            return;
        }
        // A finding with no net to focus (a zone, say) is shown like any other.
        if is_signal_integrity(&row.code) && self.focus_signal_integrity_finding(row) {
            return;
        }
        if let Some(id) = row.objects.first().copied() {
            self.change_tab(if row.key == "erc" || row.key == "peripheral" {
                Tab::Schematic
            } else {
                Tab::Pcb
            });
            self.select(Some(id));
            if let Some(net) = self.net_for_finding_object(id) {
                self.highlight_net = Some(net);
            }
        }
    }

    /// Board points used to build the mute region for one finding row.
    pub(crate) fn mute_spots_for_finding(&self, row: &Row) -> Vec<Point> {
        let mut spots: Vec<Point> = row
            .objects
            .iter()
            .filter_map(|o| self.project.object_position(*o))
            .collect();
        if let Some([x, y]) = row.markers.gap_mm {
            spots.push(Point::new(x, y));
        }
        if let Some([x, y]) = row.markers.stitch_mm {
            spots.push(Point::new(x, y));
        }
        if let Some([[ax, ay], [bx, by]]) = row.markers.parallel_mm {
            spots.push(Point::new(ax, ay));
            spots.push(Point::new(bx, by));
        }
        if spots.is_empty() {
            for object in &row.objects {
                if self.project.nets.iter().any(|n| n.id == *object) {
                    spots.extend(self.project.board.tracks.iter().filter_map(|t| {
                        if t.net == *object {
                            Some(Point::new(
                                (t.start.x + t.end.x) / 2.0,
                                (t.start.y + t.end.y) / 2.0,
                            ))
                        } else {
                            None
                        }
                    }));
                }
            }
        }
        spots
    }

    /// Asks the check to leave the box around this finding's objects alone.
    pub(crate) fn mute_area(&mut self, row: &Row) {
        let spots = self.mute_spots_for_finding(row);
        if spots.is_empty() {
            return;
        }
        let fold = |f: fn(f64, f64) -> f64, g: fn(&Point) -> f64| {
            spots.iter().map(g).reduce(f).unwrap_or(0.0)
        };
        let (min_x, max_x) = (fold(f64::min, |p| p.x), fold(f64::max, |p| p.x));
        let (min_y, max_y) = (fold(f64::min, |p| p.y), fold(f64::max, |p| p.y));
        let pad = 2.0;
        self.run(
            "rules.exclude_region",
            json!({
                "code": row.code,
                "x": min_x - pad,
                "y": min_y - pad,
                "width": (max_x - min_x) + pad * 2.0,
                "height": (max_y - min_y) + pad * 2.0,
            }),
        );
    }

    fn sheet_output(&mut self, ui: &mut egui::Ui) {
        use crate::ui_kit::button::{Size, ghost_button, secondary_button};
        let tokens = theme::tokens(ui.ctx());
        if let Some(run) = &self.sheet.output_run {
            let progress = if run.total() == 0 {
                0.0
            } else {
                (run.done() as f32 / run.total() as f32).clamp(0.0, 1.0)
            };
            ui.label(crate::fonts::strong(t!("sheet.output_generating")));
            ui.add(
                egui::ProgressBar::new(progress)
                    .desired_width(ui.available_width())
                    .fill(tokens.copper),
            );
            ui.label(t!(
                "sheet.output_progress",
                done = run.done(),
                total = run.total()
            ));
            if let Some(notice) = run.refusal() {
                ui.label(egui::RichText::new(notice).color(self.muted()));
            }
            let cancel = t!("sheet.output_cancel");
            let cancel_tip = t!("sheet.output_cancel.tip");
            if ghost_button(ui, None, &cancel, &cancel_tip, Size::Normal, true).clicked()
                && let Some(r) = self.sheet.output_run.as_mut()
            {
                r.cancelled = true;
            }
            return;
        }
        let counts = self.findings().counts();
        ui.label(t!(
            "sheet.output_summary",
            errors = counts.errors,
            warnings = counts.warnings,
            notes = counts.notes
        ));
        for line in &self.sheet.output_lines {
            crate::ui_kit::rows::output_log_row(
                ui,
                &crate::ui_kit::rows::OutputLogLine {
                    at_secs: line.at_secs,
                    status: line.status,
                    text: &line.text,
                },
            );
        }
        if !self.message.is_empty() {
            ui.label(egui::RichText::new(&self.message).color(self.muted()));
        }
        let open_label = t!("sheet.output_open_folder");
        let open_tip = t!("sheet.output_open_folder.tip");
        if secondary_button(
            ui,
            None,
            &open_label,
            &open_tip,
            Size::Normal,
            !self.make_directory().trim().is_empty(),
        )
        .clicked()
        {
            self.open_make_folder();
        }
    }

    fn sheet_console(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(t!("sheet.console_revision", revision = self.revision))
                    .color(self.muted()),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let label = t!("sheet.console_detail");
                ui.checkbox(&mut self.sheet.console_detail, label)
                    .on_hover_text(t!("sheet.console_detail.tip"));
            });
        });
        if !self.message.is_empty() {
            ui.label(egui::RichText::new(&self.message).color(self.muted()));
        }
        let detail = self.sheet.console_detail;
        let tail = self.assistant.transcript.items.len().saturating_sub(8);
        for item in self.assistant.transcript.items.iter().skip(tail) {
            for line in console_lines(item, detail) {
                ui.label(egui::RichText::new(line).color(self.muted()));
            }
        }
    }

    fn sheet_simulation(&mut self, ui: &mut egui::Ui) {
        let muted = self.muted();
        let simulation = &mut self.sheet.simulation;
        simulation_tab::simulation_tab_frame_ui(ui, simulation, muted);
    }
}

fn console_lines(item: &pcbcraft_assistant::Item, detail: bool) -> Vec<String> {
    use pcbcraft_assistant::Item;
    match item {
        Item::User { text } => vec![format!("> {text}")],
        Item::Assistant { text } => vec![text.clone()],
        Item::Note { text, .. } => vec![text.clone()],
        Item::Queued { text, .. } => vec![text.clone()],
        Item::Step {
            title,
            result,
            commands,
            ..
        } if detail => {
            let mut lines = vec![format!("{title}: {result}")];
            for cmd in commands {
                lines.push(format!("  {cmd}"));
            }
            lines
        }
        Item::Step { title, result, .. } => vec![format!("{title}: {result}")],
        Item::ToolCall { title, content, .. } if detail => {
            let mut lines = vec![title.clone()];
            if let Some(body) = content {
                lines.push(body.clone());
            }
            lines
        }
        Item::ToolCall { title, .. } => vec![title.clone()],
        _ => vec![],
    }
}

/// Opens a folder in the browser build (always unsupported).
#[cfg(target_arch = "wasm32")]
fn open_folder_in_file_manager(directory: &str) -> Result<(), String> {
    let path = std::path::Path::new(directory);
    if !path.is_dir() {
        return Err(t!("sheet.open_folder.missing", path = directory));
    }
    let _ = path;
    Err(t!("sheet.open_folder.browser"))
}

/// Builds the status-line message after the background thread reports how the child exited.
#[cfg(not(target_arch = "wasm32"))]
fn folder_open_message_after_wait(result: Result<(), FolderOpenWaitError>) -> String {
    match result {
        Ok(()) => t!("sheet.open_folder.done"),
        Err(FolderOpenWaitError::Unavailable) => {
            let reason = t!("sheet.open_folder.unavailable");
            t!("sheet.open_folder.failed", reason = reason)
        }
    }
}

/// Spawns the host file manager on `directory` and returns a channel for its outcome.
#[cfg(not(target_arch = "wasm32"))]
fn start_open_folder_in_file_manager(
    directory: &str,
) -> Result<std::sync::mpsc::Receiver<Result<(), FolderOpenWaitError>>, String> {
    let path = std::path::Path::new(directory);
    if !path.is_dir() {
        return Err(t!("sheet.open_folder.missing", path = directory));
    }
    launch_folder_open(file_manager_command(path), cfg!(target_os = "windows"))
        .map_err(|_| t!("sheet.open_folder.unavailable"))
}

/// Starts a file-manager open command and returns a channel that says whether the folder opened.
///
/// On Windows the shell often exits with a failure code after the folder opens, so a
/// successful `spawn` counts at once. Other hosts need a clean process exit, which a
/// background thread waits for.
#[cfg(not(target_arch = "wasm32"))]
fn launch_folder_open(
    mut command: std::process::Command,
    windows: bool,
) -> std::io::Result<std::sync::mpsc::Receiver<Result<(), FolderOpenWaitError>>> {
    use std::process::Stdio;
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        if windows {
            let _ = tx.send(Ok(()));
        }
        let exit = child.wait();
        if !windows {
            let _ = tx.send(match exit {
                Ok(status) => outcome_after_folder_open_wait(status),
                Err(_) => Err(FolderOpenWaitError::Unavailable),
            });
        }
    });
    Ok(rx)
}

/// Maps a file-manager child exit to the status-line reason on failure.
#[cfg(not(target_arch = "wasm32"))]
fn outcome_after_folder_open_wait(
    status: std::process::ExitStatus,
) -> Result<(), FolderOpenWaitError> {
    if status.success() {
        Ok(())
    } else {
        Err(FolderOpenWaitError::Unavailable)
    }
}

#[cfg(test)]
static SLOW_FILE_MANAGER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(not(target_arch = "wasm32"))]
fn file_manager_command(path: &std::path::Path) -> std::process::Command {
    #[cfg(test)]
    {
        let _ = path;
        if SLOW_FILE_MANAGER.load(std::sync::atomic::Ordering::Relaxed) {
            #[cfg(unix)]
            {
                let mut cmd = std::process::Command::new("sleep");
                cmd.arg("30");
                return cmd;
            }
            #[cfg(not(unix))]
            {
                let mut cmd = std::process::Command::new("ping");
                cmd.args(["-n", "31", "127.0.0.1"]);
                return cmd;
            }
        }
        #[cfg(unix)]
        {
            std::process::Command::new("true")
        }
        #[cfg(not(unix))]
        {
            let mut cmd = std::process::Command::new("cmd");
            cmd.args(["/C", "exit", "0"]);
            cmd
        }
    }
    #[cfg(not(test))]
    {
        #[cfg(target_os = "linux")]
        let mut cmd = std::process::Command::new("xdg-open");
        #[cfg(target_os = "macos")]
        let mut cmd = std::process::Command::new("open");
        #[cfg(all(not(target_os = "linux"), not(target_os = "macos")))]
        let mut cmd = std::process::Command::new("explorer");
        cmd.arg(path);
        cmd
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn opening_a_folder_returns_before_the_file_manager_closes() -> Result<(), String> {
        SLOW_FILE_MANAGER.store(true, std::sync::atomic::Ordering::Relaxed);
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let path = dir.path().to_string_lossy().into_owned();
        let start = pcbcraft_clock::instant_now();
        let rx = start_open_folder_in_file_manager(&path)?;
        let elapsed = start.elapsed();
        assert!(
            matches!(rx.try_recv(), Err(std::sync::mpsc::TryRecvError::Empty)),
            "start_open_folder_in_file_manager must not wait on the file manager"
        );
        pcbcraft_clock::time_limit("starting the file manager", elapsed, Duration::from_secs(2));
        SLOW_FILE_MANAGER.store(false, std::sync::atomic::Ordering::Relaxed);
        Ok(())
    }

    #[test]
    fn a_nonzero_file_manager_exit_reports_unavailable() -> Result<(), String> {
        #[cfg(unix)]
        {
            let status = std::process::Command::new("false")
                .status()
                .map_err(|e| e.to_string())?;
            let outcome = outcome_after_folder_open_wait(status);
            assert_eq!(
                outcome,
                Err(FolderOpenWaitError::Unavailable),
                "a failed launcher must not be reported as success"
            );
        }
        #[cfg(not(unix))]
        {
            let mut status = std::process::Command::new("cmd");
            status.args(["/C", "exit", "1"]);
            let status = status.status().map_err(|e| e.to_string())?;
            let outcome = outcome_after_folder_open_wait(status);
            assert_eq!(outcome, Err(FolderOpenWaitError::Unavailable));
        }
        Ok(())
    }

    #[test]
    fn a_failed_folder_open_status_line_is_fully_translated() -> Result<(), String> {
        use std::sync::Arc;
        use std::sync::mpsc;
        #[cfg(unix)]
        {
            let status = std::process::Command::new("false")
                .status()
                .map_err(|e| e.to_string())?;
            let outcome = outcome_after_folder_open_wait(status);
            let (tx, rx) = mpsc::channel();
            let _ = tx.send(outcome);
            let from_channel = rx.recv().map_err(|e| e.to_string())?;
            let german = Arc::new(pcbcraft_text::Catalog::for_language("de"));
            pcbcraft_text::activate(&german);
            let message = folder_open_message_after_wait(from_channel);
            let english_unavailable =
                pcbcraft_text::Catalog::english().get("sheet.open_folder.unavailable");
            assert!(
                !message.contains(&english_unavailable),
                "the status line must not embed English when German is active: {message}"
            );
            assert!(
                message.contains("Ordner konnte nicht"),
                "the failure prefix is translated: {message}"
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod open_folder_tests {
    use super::launch_folder_open;
    #[cfg(target_arch = "wasm32")]
    use super::open_folder_in_file_manager;
    #[cfg(not(target_arch = "wasm32"))]
    use super::start_open_folder_in_file_manager;
    use std::process::Command;

    const MISSING_PROGRAM: &str = "pcbcraft-folder-open-missing-test-binary";

    /// Launches `command` and waits for the outcome the status line would show.
    fn folder_open_launch_succeeded(command: Command, windows: bool) -> bool {
        launch_folder_open(command, windows).is_ok_and(|rx| matches!(rx.recv(), Ok(Ok(()))))
    }

    #[test]
    fn a_missing_directory_names_the_path() -> Result<(), String> {
        let path = std::env::temp_dir().join(format!(
            "pcbcraft-sheet-open-missing-{}",
            std::process::id()
        ));
        let text = path.to_string_lossy().into_owned();
        let _ = std::fs::remove_dir_all(&path);
        let err = {
            #[cfg(target_arch = "wasm32")]
            {
                match open_folder_in_file_manager(&text) {
                    Err(reason) => reason,
                    Ok(()) => return Err("a missing directory should not open".into()),
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                match start_open_folder_in_file_manager(&text) {
                    Err(reason) => reason,
                    Ok(_) => return Err("a missing directory should not open".into()),
                }
            }
        };
        assert!(
            err.contains(&text),
            "the message should name the folder, got {err}"
        );
        let lower = err.to_lowercase();
        assert!(
            lower.contains("missing") || lower.contains("empty"),
            "the message should say missing or empty, got {err}"
        );
        Ok(())
    }

    #[test]
    fn a_missing_file_manager_binary_never_counts_as_opened() -> Result<(), String> {
        let command = Command::new(MISSING_PROGRAM);
        assert!(
            !folder_open_launch_succeeded(command, true),
            "Windows mode should report failure when the program does not exist"
        );
        let command = Command::new(MISSING_PROGRAM);
        assert!(
            !folder_open_launch_succeeded(command, false),
            "Non-Windows mode should report failure when the program does not exist"
        );
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn windows_mode_treats_a_launched_nonzero_exit_as_opened() -> Result<(), String> {
        assert!(
            folder_open_launch_succeeded(Command::new("false"), true),
            "Windows mode should count a successful spawn as opened even when the child exits with an error"
        );
        assert!(
            !folder_open_launch_succeeded(Command::new("false"), false),
            "Non-Windows mode should require a clean exit from the file manager"
        );
        Ok(())
    }
}
