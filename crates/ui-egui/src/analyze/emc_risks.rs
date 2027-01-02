//! EMC risks page of the Analyze tab: ranked list from `pcbcraft_rules::emc_risks`.
//!
//! Context: issue #1348. The list is read only and matches the `emc.risks` engine command.
//! The list is computed once per design revision and shared by the centre column and Properties.
//!
//! # Rules
//! - Rows are sorted by score in the rules crate; the UI does not re-rank.
//! - Each row states whether a measurement is needed to confirm the estimate.
//! - `Cache` holds the last result for `App::revision`; an unchanged revision does not rerun `drc`.
//!
//! # Dependencies
//! - crates/rules/src/emc.rs
//! - crates/ui-egui/src/analyze/mod.rs
//! - crates/ui-egui/src/ui_kit/card.rs
//! - crates/ui-egui/src/ui_kit/rows.rs
//!
//! # Do not
//! - Invent scores or measurement flags in the UI.
//! - Call `pcbcraft_rules::emc_risks` outside `emc_risks_cached`.
use super::*;
use crate::ui_kit::{card::card, rows::list_row_high};
use pcbcraft_rules::EmcRisk;

/// One ranked risk list valid for a single design revision.
#[derive(Clone, Debug, Default)]
pub(crate) struct Cache {
    pub(crate) revision: Option<u64>,
    pub(crate) risks: Vec<EmcRisk>,
}

impl App {
    /// Returns the ranked EMC risks, recomputing only when the design revision changed.
    pub(crate) fn emc_risks_cached(&mut self) -> &[EmcRisk] {
        if self.analyze.emc.revision == Some(self.revision) {
            return &self.analyze.emc.risks;
        }
        let risks = pcbcraft_rules::emc_risks(&self.project);
        self.analyze.emc = Cache {
            revision: Some(self.revision),
            risks,
        };
        &self.analyze.emc.risks
    }

    /// Centre column for the EMC risks entry.
    pub(super) fn analyze_emc_center(&mut self, ui: &mut egui::Ui) {
        let risks: Vec<EmcRisk> = self.emc_risks_cached().to_vec();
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
        let row = self.analyze.emc_row;
        let risks = self.emc_risks_cached();
        let Some(risk) = risks.get(row) else {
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

#[cfg(test)]
mod tests {
    use super::*;
    use pcbcraft_doc::{Footprint, Layer, Net, Pad, Project, Track, component_template};
    use pcbcraft_geom::Point;

    fn buck_board() -> Result<Project, String> {
        let mut p = Project::default();
        for (id, name) in [(1, "VIN"), (2, "SW"), (3, "GND")] {
            p.nets.push(Net {
                id,
                name: name.into(),
                ..Default::default()
            });
        }
        let at = Point::new(10.0, 10.0);
        let mut buck = component_template("buck", 10, "U1".into(), at).ok_or("buck")?;
        if let Some(pn) = buck.pins.iter_mut().find(|p| p.number == "1") {
            pn.net = Some(1);
            pn.electrical_type = "power_in".into();
        }
        if let Some(pn) = buck.pins.iter_mut().find(|p| p.number == "2") {
            pn.net = Some(2);
            pn.electrical_type = "power_out".into();
            pn.name = "SW".into();
        }
        buck.pins.push(pcbcraft_doc::Pin {
            number: "3".into(),
            name: "GND".into(),
            offset: Point::default(),
            net: Some(3),
            electrical_type: "passive".into(),
            direction: None,
            unit: 1,
            appearances: vec![],
        });
        p.components.push(buck);
        p.board.footprints.push(Footprint {
            id: 60,
            component: 10,
            position: at,
            rotation: 0.0,
            locked: None,
            side: None,
            pads: vec![
                Pad {
                    number: "1".into(),
                    offset: Point::new(-1.0, 0.0),
                    diameter: 1.0,
                    net: Some(1),
                    castellated: None,
                    geometry: None,
                },
                Pad {
                    number: "2".into(),
                    offset: Point::new(1.0, 0.0),
                    diameter: 1.0,
                    net: Some(2),
                    castellated: None,
                    geometry: None,
                },
                Pad {
                    number: "3".into(),
                    offset: Point::new(0.0, -1.0),
                    diameter: 1.0,
                    net: Some(3),
                    castellated: None,
                    geometry: None,
                },
            ],
            preserved: Default::default(),
        });
        for (id, net, y) in [(101, 1, 0.0), (102, 2, 25.0)] {
            p.board.tracks.push(Track {
                id,
                net,
                start: Point::new(0.0, y),
                end: Point::new(30.0, y),
                width: 0.3,
                layer: Layer::Front,
                arc: None,
                preserved: Default::default(),
            });
        }
        p.board.tracks.push(Track {
            id: 103,
            net: 3,
            start: Point::new(30.0, 0.0),
            end: Point::new(30.0, 25.0),
            width: 0.3,
            layer: Layer::Front,
            arc: None,
            preserved: Default::default(),
        });
        p.validate().map_err(|e| e.to_string())?;
        Ok(p)
    }

    fn app_with_board() -> Result<App, String> {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        shared
            .lock()
            .map_err(|_| "the session is busy".to_string())?
            .project = buck_board()?;
        let mut app = App::create(shared, Preferences::default(), None, None);
        app.refresh();
        Ok(app)
    }

    #[test]
    fn risk_list_is_cached_by_project_revision() -> Result<(), String> {
        let mut app = app_with_board()?;
        assert!(app.analyze.emc.revision.is_none());
        let _ = app.emc_risks_cached();
        assert_eq!(app.analyze.emc.revision, Some(app.revision));
        assert!(!app.analyze.emc.risks.is_empty());
        Ok(())
    }

    #[test]
    fn repeated_frames_without_project_change_do_not_rerun_checks() -> Result<(), String> {
        let mut app = app_with_board()?;
        let first = app.emc_risks_cached().as_ptr();
        let again = app.emc_risks_cached().as_ptr();
        assert_eq!(
            first, again,
            "unchanged revision must reuse the stored list"
        );
        Ok(())
    }

    #[test]
    fn centre_column_and_properties_panel_share_the_same_cached_list() -> Result<(), String> {
        let mut app = app_with_board()?;
        let centre = app.emc_risks_cached().as_ptr();
        let props = app.emc_risks_cached().as_ptr();
        assert_eq!(centre, props, "both panels must read one cache");
        Ok(())
    }

    #[test]
    fn project_edit_refreshes_the_risk_list() -> Result<(), String> {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        shared
            .lock()
            .map_err(|_| "the session is busy".to_string())?
            .project = buck_board()?;
        let mut app = App::create(shared.clone(), Preferences::default(), None, None);
        app.refresh();
        let stored = app.emc_risks_cached().as_ptr();
        let revision = app.revision;
        shared
            .lock()
            .map_err(|_| "the session is busy".to_string())?
            .execute(
                "track.add",
                serde_json::json!({"net":1,"start":[0.0,5.0],"end":[20.0,5.0],"width":0.3,"layer":"F.Cu"}),
                None,
            )
            .map_err(|e| e.to_string())?;
        app.refresh();
        assert_ne!(app.revision, revision, "the edit must bump revision");
        let refreshed = app.emc_risks_cached().as_ptr();
        assert_ne!(
            app.analyze.emc.revision,
            Some(revision),
            "stale revision must not satisfy the cache"
        );
        assert_eq!(app.analyze.emc.revision, Some(app.revision));
        assert_ne!(
            stored, refreshed,
            "a new revision must allocate a fresh list"
        );
        Ok(())
    }
}
