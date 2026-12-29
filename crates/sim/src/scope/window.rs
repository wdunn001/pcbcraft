//! Window kinds and gain placeholders.
//!
//! # Rules
//! - Window kinds are explicit enum values.
//! - Fill-in methods return `not built yet: SIM-3-11`.

/// Supported FFT windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Window {
    /// No tapering.
    Rectangular,
    /// Raised cosine.
    Hann,
    /// Raised cosine with reduced first sidelobe.
    Hamming,
    /// Three-term cosine window.
    Blackman,
}

/// Gain values derived from one set of window coefficients.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowGain {
    /// Coherent gain as `mean(w)`.
    pub coherent_gain: f64,
    /// Equivalent noise bandwidth in bins.
    pub enbw_bins: f64,
}

/// Generate window coefficients for one length.
pub fn window_coeffs(kind: Window, points: usize) -> Result<Vec<f64>, String> {
    let _ = (kind, points);
    Err("not built yet: SIM-3-11".to_string())
}

/// Compute coherent gain and equivalent noise bandwidth.
pub fn window_gain(coeffs: &[f64]) -> Result<WindowGain, String> {
    let _ = coeffs;
    Err("not built yet: SIM-3-11".to_string())
}
