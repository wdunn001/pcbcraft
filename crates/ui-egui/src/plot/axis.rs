//! Axis settings for the simulation plot frame.
//!
//! # Rules
//! - Stores only display settings for now; no derived values are cached.
//! - The x axis defaults to frequency in hertz with logarithmic scaling.
//!
//! # Dependencies
//! - crates/text/strings/en.json

use pcbcraft_text::t;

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
            label: t!("unit.hz"),
            min: 1_000.0,
            max: 100_000_000.0,
            logarithmic: true,
        }
    }

    /// Human label of the axis range.
    pub(crate) fn range_caption(&self) -> String {
        t!(
            "sheet.sim.plot.axis_range",
            min = format!("{:.0}", self.min),
            max = format!("{:.0}", self.max),
            unit = self.label.as_str()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    struct ResetCatalog;

    impl Drop for ResetCatalog {
        fn drop(&mut self) {
            pcbcraft_text::activate(&Arc::new(pcbcraft_text::Catalog::english()));
        }
    }

    #[test]
    fn plot_axis_caption_comes_from_string_catalog() {
        let _reset = ResetCatalog;
        let english = pcbcraft_text::Catalog::english();
        pcbcraft_text::activate(&Arc::new(english));
        let axis = AxisConfig::log_frequency();
        assert_eq!(axis.range_caption(), "1000 to 100000000 Hz");

        let custom = pcbcraft_text::Catalog::english().with_language(
            "fr",
            "sheet.sim.plot.axis_range = {min} à {max} {unit}\nunit.hz = Hz\n",
        );
        pcbcraft_text::activate(&Arc::new(custom));
        let custom_axis = AxisConfig::log_frequency();
        assert_eq!(custom_axis.range_caption(), "1000 à 100000000 Hz");
    }
}
