//! Axis settings for the simulation plot frame.
//!
//! # Rules
//! - Stores only display settings for now; no derived values are cached.
//! - The x axis defaults to frequency in hertz with logarithmic scaling.

/// Axis settings for a simulation plot.
#[derive(Clone, Debug)]
pub(crate) struct AxisConfig {
    /// Short axis label shown in the frame.
    pub(crate) label: String,
    /// Minimum plotted value.
    pub(crate) min: f64,
    /// Maximum plotted value.
    pub(crate) max: f64,
    /// True when values map on a log scale.
    pub(crate) logarithmic: bool,
}

impl AxisConfig {
    /// The default frequency axis used by the simulation plot frame.
    pub(crate) fn log_frequency() -> Self {
        Self {
            label: "Hz".to_owned(),
            min: 1_000.0,
            max: 100_000_000.0,
            logarithmic: true,
        }
    }

    /// Human label of the axis range.
    pub(crate) fn range_caption(&self) -> String {
        format!("{:.0} to {:.0} {}", self.min, self.max, self.label)
    }
}
