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
use pcbcraft_text::{active_number_tag, lookup, plural_category};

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

/// Draws the simulation plot frame.
pub(crate) fn draw_plot(ui: &mut Ui, state: &mut PlotState) -> Result<(), String> {
    ui.label(egui::RichText::new(state.x_axis.range_caption()).weak());
    let trace_count = state.legend.entry_count();
    ui.label(egui::RichText::new(trace_count_caption(trace_count)).weak());
    let _ = map_log_axis(1_000_000.0, state.x_axis.min, state.x_axis.max);
    let _ = log_ticks(state.x_axis.min, state.x_axis.max);
    Err(NOT_BUILT.to_owned())
}

fn trace_count_caption(count: usize) -> String {
    let count = count as u64;
    let suffix = plural_category(&active_number_tag(), count).suffix();
    let key = format!("sheet.sim.plot.traces.{suffix}");
    lookup(&key, &[("count", &count.to_string())])
}

/// Maps a value onto the normalized log axis range.
pub(crate) fn map_log_axis(_value: f64, _start: f64, _end: f64) -> Result<f64, String> {
    Err(NOT_BUILT.to_owned())
}

/// Builds the major tick values for a log axis.
pub(crate) fn log_ticks(_start: f64, _end: f64) -> Result<Vec<f64>, String> {
    Err(NOT_BUILT.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use pcbcraft_text::{active_number_tag, lookup, plural_category};

    /// An empty legend must not borrow the trace limit for the caption count.
    #[test]
    fn default_plot_trace_caption_uses_legend_entry_count() -> Result<(), String> {
        let state = PlotState::default();
        let count = state.legend.entry_count();
        if count != 0 {
            return Err(format!("expected empty legend, got {count} entries"));
        }
        let caption = trace_count_caption(count);
        let suffix = plural_category(&active_number_tag(), 0).suffix();
        let key = format!("sheet.sim.plot.traces.{suffix}");
        let expected = lookup(&key, &[("count", "0")]);
        if caption != expected {
            return Err(format!(
                "caption should match zero legend entries, got {caption:?}, expected {expected:?}"
            ));
        }
        let inflated = trace_count_caption(state.trace_limit.max(count));
        if caption == inflated {
            return Err(
                "caption must not use trace_limit when the legend has no entries".to_owned(),
            );
        }
        Ok(())
    }
}
