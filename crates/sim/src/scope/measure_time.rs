//! Timing measurement placeholders.
//!
//! # Rules
//! - Time-based measurements consume sampled waveforms and sample rate.
//! - Fill-in methods return `not built yet: SIM-3-08`.

/// Signal frequency in hertz.
pub fn frequency(samples: &[f64], sample_rate_hz: f64) -> Result<f64, String> {
    let _ = (samples, sample_rate_hz);
    Err("not built yet: SIM-3-08".to_string())
}

/// Signal period in seconds.
pub fn period(samples: &[f64], sample_rate_hz: f64) -> Result<f64, String> {
    let _ = (samples, sample_rate_hz);
    Err("not built yet: SIM-3-08".to_string())
}

/// Duty cycle as a ratio from 0 to 1.
pub fn duty(samples: &[f64], sample_rate_hz: f64) -> Result<f64, String> {
    let _ = (samples, sample_rate_hz);
    Err("not built yet: SIM-3-08".to_string())
}

/// Pulse width in seconds.
pub fn pulse_width(samples: &[f64], sample_rate_hz: f64) -> Result<f64, String> {
    let _ = (samples, sample_rate_hz);
    Err("not built yet: SIM-3-08".to_string())
}

/// Rise time from ten to ninety percent in seconds.
pub fn rise_time(samples: &[f64], sample_rate_hz: f64) -> Result<f64, String> {
    let _ = (samples, sample_rate_hz);
    Err("not built yet: SIM-3-08".to_string())
}

/// Fall time from ninety to ten percent in seconds.
pub fn fall_time(samples: &[f64], sample_rate_hz: f64) -> Result<f64, String> {
    let _ = (samples, sample_rate_hz);
    Err("not built yet: SIM-3-08".to_string())
}

/// Overshoot as a ratio against the final settled value.
pub fn overshoot(samples: &[f64]) -> Result<f64, String> {
    let _ = samples;
    Err("not built yet: SIM-3-08".to_string())
}
