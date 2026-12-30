//! Simulation tab frame in the bottom sheet: ids, labels and staged controls.
//!
//! # Rules
//! - The frame is UI-only and does not run a solver.
//! - Fill-in entry points return `not built yet` errors until their issues land.
//!
//! # Dependencies
//! - crates/ui-egui/src/bottom_sheet.rs
//! - crates/ui-egui/src/plot/mod.rs

use super::plot;
use crate::ui_kit::{
    button::{Size, secondary_button},
    card::card,
    empty_state::empty_state,
    icons::BOLT,
};
use pcbcraft_text::{Catalog, t};

const NOT_BUILT_SIM_20: &str = "not built yet: SIM-1-20";
const NOT_BUILT_SIM_21: &str = "not built yet: SIM-1-21";
const RUNS_CARD_ID: &str = "sheet-sim-runs-card";
const RUN_ALL_ID: &str = "sheet-sim-run-all";
const RUN_SELECTED_ID: &str = "sheet-sim-run-selected";
const IMPEDANCE_CARD_ID: &str = "sheet-sim-impedance-card";
const PLOT_LOG_ID: &str = "sheet-sim-plot-log-axis";
const PLOT_LEGEND_ID: &str = "sheet-sim-plot-legend";
const RAIL_CARD_ID: &str = "sheet-sim-rail-card";
const RAIL_ADD_CAP_ID: &str = "sheet-sim-rail-add-capacitor";

/// Bottom-sheet state of the simulation tab frame.
#[derive(Clone, Debug, Default)]
pub(crate) struct SimulationTabState {
    /// Plot widget state.
    pub(crate) plot: plot::PlotState,
    /// Run rows listed in the Runs card.
    pub(crate) runs: Vec<SimulationRunRow>,
    /// Selected rail name, when one is active.
    pub(crate) selected_rail: Option<String>,
}

/// One row of the run list.
#[derive(Clone, Debug)]
pub(crate) struct SimulationRunRow {
    /// Run title in the list.
    pub(crate) title: String,
    /// State text shown beside the title.
    pub(crate) state: RunState,
}

/// Run-state labels the frame will show once wired.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum RunState {
    /// The run waits in the queue.
    #[default]
    Queued,
    /// The run is in progress.
    Running,
    /// The run has completed.
    Complete,
    /// The run failed.
    Failed,
}
const ALL_RUN_STATES: [RunState; 4] = [
    RunState::Queued,
    RunState::Running,
    RunState::Complete,
    RunState::Failed,
];

/// Draws the simulation tab frame with stable control ids and catalog keys.
pub(crate) fn simulation_tab_frame_ui(
    ui: &mut egui::Ui,
    state: &mut SimulationTabState,
    muted: egui::Color32,
    catalog: &Catalog,
) {
    let _ = simulation_tab_ui(ui, state, muted);
    ui.push_id(RUNS_CARD_ID, |ui| {
        card(
            ui,
            &t!("sheet.sim.runs"),
            Some(&t!("sheet.sim.runs.caption")),
            |_| {},
            |ui| {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let run_all = t!("sheet.sim.run_all");
                    let run_all_tip = t!("sheet.sim.run_all.tip");
                    ui.push_id(RUN_ALL_ID, |ui| {
                        secondary_button(ui, None, &run_all, &run_all_tip, Size::Normal, false);
                    });
                    ui.add_space(4.0);
                    let run_sel = t!("sheet.sim.run_selected");
                    let run_sel_tip = t!("sheet.sim.run_selected.tip");
                    ui.push_id(RUN_SELECTED_ID, |ui| {
                        secondary_button(ui, None, &run_sel, &run_sel_tip, Size::Normal, false);
                    });
                });
                ui.add_space(8.0);
                ui.separator();
                ui.add_space(8.0);
                if state.runs.is_empty() {
                    let pending = run_state_text(ALL_RUN_STATES[0])
                        .unwrap_or_else(|_| t!("sheet.sim.state.pending"));
                    ui.label(egui::RichText::new(t!("sheet.sim.no_runs")).color(muted));
                    ui.label(
                        egui::RichText::new(t!(
                            "sheet.sim.run_state.header",
                            state = pending.as_str()
                        ))
                        .color(muted),
                    );
                } else {
                    for row in &state.runs {
                        let status = run_state_text(row.state)
                            .unwrap_or_else(|_| t!("sheet.sim.state.pending"));
                        ui.label(format!("{} - {}", row.title, status));
                    }
                }
                ui.add_space(8.0);
            },
        );
    });
    ui.add_space(12.0);

    ui.push_id(IMPEDANCE_CARD_ID, |ui| {
        card(
            ui,
            &t!("sheet.sim.impedance"),
            Some(&t!("sheet.sim.impedance.caption")),
            |_| {},
            |ui| {
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    let log_key = t!("sheet.sim.plot.log_axis");
                    let log_tip = t!("sheet.sim.plot.log_axis.tip");
                    ui.push_id(PLOT_LOG_ID, |ui| {
                        ui.checkbox(&mut state.plot.x_axis.logarithmic, &log_key)
                            .on_hover_text(log_tip);
                    });
                    let legend_key = t!("sheet.sim.plot.legend");
                    let legend_tip = t!("sheet.sim.plot.legend.tip");
                    ui.push_id(PLOT_LEGEND_ID, |ui| {
                        ui.checkbox(&mut state.plot.legend.shown, &legend_key)
                            .on_hover_text(legend_tip);
                    });
                    ui.label(
                        egui::RichText::new(t!(
                            "sheet.sim.plot.trace_limit",
                            limit = state.plot.trace_limit
                        ))
                        .color(muted),
                    );
                });
                ui.add_space(8.0);
                let pdn_ready = pdn_panel_ui(ui, state).is_ok();
                let plot_ready = plot::draw_plot(ui, &mut state.plot, catalog).is_ok();
                if !(pdn_ready && plot_ready) {
                    empty_state(
                        ui,
                        BOLT,
                        &t!("sheet.sim.plot.empty"),
                        &t!("sheet.sim.plot.message"),
                        &t!("sheet.sim.run_all"),
                        &t!("sheet.sim.run_all.tip"),
                    );
                }
                ui.add_space(8.0);
            },
        );
    });
    ui.add_space(12.0);

    ui.push_id(RAIL_CARD_ID, |ui| {
        card(
            ui,
            &t!("sheet.sim.rail"),
            Some(&t!("sheet.sim.rail.caption")),
            |_| {},
            |ui| {
                ui.add_space(8.0);
                let rail = state
                    .selected_rail
                    .clone()
                    .unwrap_or_else(|| t!("sheet.sim.rail.not_set"));
                ui.label(egui::RichText::new(rail).color(muted));
                let add_cap = t!("sheet.sim.rail.add_capacitor");
                let add_cap_tip = t!("sheet.sim.rail.add_capacitor.tip");
                ui.push_id(RAIL_ADD_CAP_ID, |ui| {
                    if secondary_button(ui, None, &add_cap, &add_cap_tip, Size::Normal, false)
                        .clicked()
                    {
                        let _ = add_capacitor_action(state);
                    }
                });
                ui.add_space(8.0);
            },
        );
    });
}

/// Placeholder for the fill-in that wires the run list and run-state text.
pub(crate) fn simulation_tab_ui(
    _ui: &mut egui::Ui,
    _state: &mut SimulationTabState,
    _muted: egui::Color32,
) -> Result<(), String> {
    Err(NOT_BUILT_SIM_20.to_owned())
}

/// Maps a run state enum to user text.
pub(crate) fn run_state_text(_state: RunState) -> Result<String, String> {
    Err(NOT_BUILT_SIM_20.to_owned())
}

/// Draws the PDN panel that will sit beside the run list.
pub(crate) fn pdn_panel_ui(
    _ui: &mut egui::Ui,
    _state: &mut SimulationTabState,
) -> Result<(), String> {
    Err(NOT_BUILT_SIM_21.to_owned())
}

/// Adds a capacitor action to the selected rail.
pub(crate) fn add_capacitor_action(_state: &mut SimulationTabState) -> Result<(), String> {
    Err(NOT_BUILT_SIM_21.to_owned())
}
