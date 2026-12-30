//! Simulation plot frame: state, controls and fill-in placeholders.
//!
//! # Rules
//! - Frame code is UI-only and does not call the engine.
//! - Fill-in functions return `not built yet` errors until SIM-1-19 lands.
//!
//! # Dependencies
//! - crates/ui-egui/src/plot/axis.rs
//! - crates/ui-egui/src/plot/legend.rs

use egui::Ui;
use pcbcraft_text::{Catalog, plural_format};

pub(crate) mod axis;
pub(crate) mod legend;

const NOT_BUILT: &str = "not built yet: SIM-1-19";

/// UI state for the simulation impedance plot frame.
#[derive(Clone, Debug)]
pub(crate) struct PlotState {
    /// X axis settings.
    pub(crate) x_axis: axis::AxisConfig,
    /// Legend visibility and labels.
    pub(crate) legend: legend::LegendState,
    /// Maximum number of traces the frame plans to draw.
    pub(crate) trace_limit: usize,
}

impl Default for PlotState {
    /// A fresh frame with a log-frequency axis and no traces.
    fn default() -> Self {
        Self {
            x_axis: axis::AxisConfig::log_frequency(),
            legend: legend::LegendState::default(),
            trace_limit: 16,
        }
    }
}

/// Trace count label for the plot frame header.
pub(crate) fn trace_count_label(catalog: &Catalog, count: u64) -> String {
    let count_text = count.to_string();
    plural_format(
        catalog,
        "sheet.sim.plot.traces",
        count,
        &[("count", &count_text)],
    )
}

/// Draws the simulation plot frame.
pub(crate) fn draw_plot(
    ui: &mut Ui,
    state: &mut PlotState,
    catalog: &Catalog,
) -> Result<(), String> {
    ui.label(egui::RichText::new(state.x_axis.range_caption()).weak());
    let trace_count = state.trace_limit.max(state.legend.entry_count()) as u64;
    ui.label(egui::RichText::new(trace_count_label(catalog, trace_count)).weak());
    let _ = map_log_axis(1_000_000.0, state.x_axis.min, state.x_axis.max);
    let _ = log_ticks(state.x_axis.min, state.x_axis.max);
    Err(NOT_BUILT.to_owned())
}

/// Maps a value onto the normalized log axis range.
pub(crate) fn map_log_axis(_value: f64, _start: f64, _end: f64) -> Result<f64, String> {
    Err(NOT_BUILT.to_owned())
}

/// Builds the major tick values for a log axis.
pub(crate) fn log_ticks(_start: f64, _end: f64) -> Result<Vec<f64>, String> {
    Err(NOT_BUILT.to_owned())
}
