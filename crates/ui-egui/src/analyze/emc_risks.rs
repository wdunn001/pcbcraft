//! EMC risks page of the Analyze tab: ranked list from `pcbcraft_rules::emc_risks`.
//!
//! Context: issue #1348. The list is read only and matches the `emc.risks` engine command.
//!
//! # Rules
//! - Rows are sorted by score in the rules crate; the UI does not re-rank.
//! - Caption formula text in `crates/text/strings/en.json` matches `crates/rules/src/emc.rs`.
//! - Each row states whether a measurement is needed to confirm the estimate.
//!
//! # Dependencies
//! - crates/rules/src/emc.rs
//! - crates/ui-egui/src/analyze/mod.rs
//! - crates/ui-egui/src/ui_kit/card.rs
//! - crates/ui-egui/src/ui_kit/rows.rs
//!
//! # Do not
//! - Invent scores or measurement flags in the UI.
use super::*;
use crate::ui_kit::{card::card, rows::list_row_high};
use pcbcraft_rules::EmcRisk;

impl App {
    /// Centre column for the EMC risks entry.
    pub(super) fn analyze_emc_center(&mut self, ui: &mut egui::Ui) {
        let risks = pcbcraft_rules::emc_risks(&self.project);
        if self.analyze.emc_row >= risks.len() {
            self.analyze.emc_row = risks.len().saturating_sub(1);
        }
        let title = t!("analyze.emc.title");
        let caption = t!("analyze.emc.caption", count = risks.len());
        let tokens = theme::tokens(ui.ctx());
        card(
            ui,
            &title,
            Some(&caption),
            |_| {},
            |ui| {
                if risks.is_empty() {
                    ui.label(fonts::text(fonts::Role::Body, t!("analyze.emc.empty")));
                    return;
                }
                ui.label(fonts::caption(t!("analyze.emc.formula")).color(tokens.muted));
                ui.add_space(8.0);
                for (i, risk) in risks.iter().enumerate() {
                    let selected = i == self.analyze.emc_row;
                    let tip = risk.message.clone();
                    let response = list_row_high(ui, 48.0, selected, &tip, &tip, |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        ui.label(fonts::mono((i + 1).to_string()).color(tokens.muted));
                        ui.label(fonts::mono(format!("{:.0}", risk.score)).color(tokens.text));
                        let measurement = if risk.measurement_needed {
                            t!("analyze.emc.measurement_yes")
                        } else {
                            t!("analyze.emc.measurement_no")
                        };
                        ui.label(fonts::caption(measurement).color(tokens.muted));
                        ui.add(
                            egui::Label::new(
                                fonts::text(fonts::Role::Body, risk.message.clone())
                                    .color(tokens.text),
                            )
                            .truncate(),
                        );
                    });
                    if response.clicked() {
                        self.analyze.emc_row = i;
                    }
                }
            },
        );
    }

    /// Properties aside for the picked EMC risk row.
    pub(super) fn analyze_emc_properties(&mut self, ui: &mut egui::Ui) {
        let risks = pcbcraft_rules::emc_risks(&self.project);
        let Some(risk) = risks.get(self.analyze.emc_row) else {
            ui.label(fonts::text(fonts::Role::Body, t!("analyze.emc.empty")));
            return;
        };
        draw_risk_properties(ui, risk);
    }
}

fn draw_risk_properties(ui: &mut egui::Ui, risk: &EmcRisk) {
    use crate::ui_kit::form_row::{FormWidth, form_row};
    form_row(
        ui,
        FormWidth::Aside,
        &t!("analyze.emc.column_score"),
        None,
        None,
        |ui| {
            ui.label(fonts::mono(format!("{:.1}", risk.score)));
        },
    );
    form_row(
        ui,
        FormWidth::Aside,
        &t!("analyze.emc.column_measurement"),
        None,
        None,
        |ui| {
            let words = if risk.measurement_needed {
                t!("analyze.emc.measurement_yes")
            } else {
                t!("analyze.emc.measurement_no")
            };
            ui.label(fonts::text(fonts::Role::Body, words));
        },
    );
    if let Some(note) = &risk.assumption {
        form_row(
            ui,
            FormWidth::Aside,
            &t!("analyze.emc.assumption"),
            None,
            None,
            |ui| {
                ui.label(fonts::text(fonts::Role::Body, note.clone()));
            },
        );
    }
}
