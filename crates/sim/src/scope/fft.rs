//! Fast Fourier transform placeholder and output bin type.
//!
//! # Rules
//! - Output bins carry frequency and calibrated amplitude.
//! - Fill-in method returns `not built yet: SIM-3-10`.

/// One frequency-domain output bin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FftBin {
    /// Bin frequency in hertz.
    pub frequency_hz: f64,
    /// Calibrated bin amplitude in volts.
    pub amplitude_v: f64,
}

/// Compute the FFT bins for one sampled waveform.
pub fn fft(samples: &[f64], sample_rate_hz: f64) -> Result<Vec<FftBin>, String> {
    let _ = (samples, sample_rate_hz);
    Err("not built yet: SIM-3-10".to_string())
}
