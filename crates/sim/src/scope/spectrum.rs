//! Spectrum scaling placeholder.
//!
//! # Rules
//! - dBV conversion is calibrated from amplitude.
//! - Fill-in method returns `not built yet: SIM-3-12`.

/// Convert one calibrated amplitude in volts to dBV.
pub fn spectrum_dbv(amplitude_v: f64) -> Result<f64, String> {
    let _ = amplitude_v;
    Err("not built yet: SIM-3-12".to_string())
}
