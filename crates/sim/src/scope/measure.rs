//! Amplitude measurement identifiers and placeholders.
//!
//! # Rules
//! - Measurements are explicit enum values.
//! - Fill-in methods return `not built yet: SIM-3-07`.

/// Supported amplitude measurements for one waveform.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Measurement {
    /// Peak to peak.
    Vpp,
    /// Maximum voltage.
    Vmax,
    /// Minimum voltage.
    Vmin,
    /// Mean of the high state.
    Vtop,
    /// Mean of the low state.
    Vbase,
    /// Arithmetic mean.
    Mean,
    /// Root-mean-square value.
    Rms,
}

/// Peak-to-peak amplitude of one waveform.
pub fn vpp(samples: &[f64]) -> Result<f64, String> {
    let _ = samples;
    Err("not built yet: SIM-3-07".to_string())
}

/// Maximum sample value.
pub fn vmax(samples: &[f64]) -> Result<f64, String> {
    let _ = samples;
    Err("not built yet: SIM-3-07".to_string())
}

/// Minimum sample value.
pub fn vmin(samples: &[f64]) -> Result<f64, String> {
    let _ = samples;
    Err("not built yet: SIM-3-07".to_string())
}

/// Top-level mean value.
pub fn vtop(samples: &[f64]) -> Result<f64, String> {
    let _ = samples;
    Err("not built yet: SIM-3-07".to_string())
}

/// Base-level mean value.
pub fn vbase(samples: &[f64]) -> Result<f64, String> {
    let _ = samples;
    Err("not built yet: SIM-3-07".to_string())
}

/// Arithmetic mean value.
pub fn mean(samples: &[f64]) -> Result<f64, String> {
    let _ = samples;
    Err("not built yet: SIM-3-07".to_string())
}

/// Root-mean-square value.
pub fn rms(samples: &[f64]) -> Result<f64, String> {
    let _ = samples;
    Err("not built yet: SIM-3-07".to_string())
}
