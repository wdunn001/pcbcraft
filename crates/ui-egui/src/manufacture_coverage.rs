//! Probe pad coverage in the Manufacture tab Properties aside.
//!
//! Context: issue #412. Lists how many routed nets have a qualifying probe site and
//! offers Add pad for nets that still lack one.
//!
//! # Rules
//! - Every control has a tooltip. Status is never conveyed by colour alone.
//!
//! # Dependencies
//! - crates/rules/src/testpoint.rs (`coverage_report`, `probe_settings`)
//! - crates/ui-egui/src/pad_tool.rs (`PadFields`, `Tool::Pad`)
//! - crates/ui-egui/src/lib.rs `inspector_body`
//!
//! # Do not
//! - Edit the design here except through `App::run` and the pad tool draft.
use super::*;
use crate::fonts;
use crate::ui_kit::{
    button::{Size, ghost_button},
    form_row::{FormWidth, form_row},
    section::section,
};
use pcbcraft_doc::Id;
use pcbcraft_rules::testpoint;

const ROW: FormWidth = FormWidth::Aside;

impl App {
    /// Coverage summary and uncovered nets when the Manufacture tab is showing.
    pub(crate) fn manufacture_probe_coverage_section(&mut self, ui: &mut egui::Ui) {
        let Ok(report) = testpoint::coverage_report(&self.project) else {
            return;
        };
        let covered = report.covered.len();
        let total = covered + report.uncovered.len();
        let t = theme::tokens(ui.ctx());
        section(
            ui,
            "manufacture-probe-coverage",
            &t!("props.testpoint_coverage"),
            &t!("props.testpoint_coverage.tip"),
            |ui| {
                let summary = if report.uncovered.is_empty() {
                    t!(
                        "props.testpoint_coverage.all_ok",
                        covered = covered,
                        total = total
                    )
                } else {
                    t!(
                        "props.testpoint_coverage.summary",
                        covered = covered,
                        total = total
                    )
                };
                form_row(
                    ui,
                    ROW,
                    &t!("props.testpoint_coverage.count"),
                    None,
                    None,
                    |ui| {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.add(
                                egui::Label::new(fonts::text(fonts::Role::Body, summary)).wrap(),
                            );
                            if !report.uncovered.is_empty() {
                                ui.add(
                                    egui::Label::new(
                                        fonts::caption(t!("props.testpoint_coverage.gaps_label"))
                                            .color(t.gold),
                                    )
                                    .wrap(),
                                );
                            }
                        });
                    },
                );
                for net in &report.uncovered {
                    let name = self.project.net_name(*net).to_owned();
                    let net_id = *net;
                    form_row(ui, ROW, &name, None, None, |ui| {
                        let button = ghost_button(
                            ui,
                            None,
                            &t!("props.testpoint_add_pad"),
                            &t!("props.testpoint_add_pad.tip"),
                            Size::Small,
                            true,
                        );
                        // Every row paints the same word, so the name carries the net.
                        let spoken = t!("props.testpoint_add_pad.name", name = &name);
                        button.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &spoken)
                        });
                        if button.clicked() {
                            self.begin_probe_pad_for_net(net_id);
                        }
                    });
                }
            },
        );
    }

    /// Arm the Pad tool on Layout with the probe minimum and the chosen net.
    pub(crate) fn begin_probe_pad_for_net(&mut self, net: Id) {
        let settings = testpoint::probe_settings(&self.project);
        self.pad_draft.net = Some(net);
        self.pad_draft.width = settings.min_pad_mm;
        self.pad_draft.height = settings.min_pad_mm;
        self.pad_draft.shape = 0;
        self.highlight_net = Some(net);
        self.change_tab(Tab::Pcb);
        self.tool = Tool::Pad;
        self.needs_fit = true;
        self.message = t!(
            "props.testpoint_add_pad.message",
            name = self.project.net_name(net)
        );
    }
}
