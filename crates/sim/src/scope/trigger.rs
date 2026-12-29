//! Trigger model and trigger-finder placeholders.
//!
//! # Rules
//! - Trigger level and holdoff are finite and non-negative.
//! - Trigger mode states are explicit and typed.
//! - Fill-in methods return `not built yet: SIM-3-04` or `SIM-3-05`.

/// How the trigger runs once configured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TriggerMode {
    /// Sweep even when no trigger is seen.
    Auto,
    /// Wait for a trigger before updating.
    Normal,
    /// Stop after one trigger event.
    Single,
}

/// Edge slope selection for edge triggers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TriggerSlope {
    /// Rising edge crossings only.
    Rising,
    /// Falling edge crossings only.
    Falling,
    /// Either slope.
    Either,
}

/// One trigger configuration for a scope frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trigger {
    /// Trigger mode.
    pub mode: TriggerMode,
    /// Trigger voltage level.
    pub level_volts: f64,
    /// Trigger slope selection.
    pub slope: TriggerSlope,
    /// Holdoff after each trigger, in seconds.
    pub holdoff_s: f64,
}

impl Trigger {
    /// Bounds-check this trigger record.
    pub fn validate(&self) -> Result<(), String> {
        if !self.level_volts.is_finite() {
            return Err("level_volts must be finite".to_string());
        }
        if !self.holdoff_s.is_finite() || self.holdoff_s < 0.0 {
            return Err("holdoff_s must be finite and non-negative".to_string());
        }
        Ok(())
    }
}

/// One trigger event from a trigger finder.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TriggerHit {
    /// Sample index of the event.
    pub sample_index: usize,
    /// Interpolated event time in seconds.
    pub time_s: f64,
}

/// Find edge trigger events in one waveform.
pub fn find_triggers(
    samples: &[f64],
    sample_rate_hz: f64,
    trigger: Trigger,
) -> Result<Vec<TriggerHit>, String> {
    let _ = (samples, sample_rate_hz, trigger);
    Err("not built yet: SIM-3-04".to_string())
}

/// Find pulse-width trigger events in one waveform.
pub fn find_pulse_width_triggers(
    samples: &[f64],
    sample_rate_hz: f64,
    trigger: Trigger,
    width_s: f64,
    tolerance_s: f64,
) -> Result<Vec<TriggerHit>, String> {
    let _ = (samples, sample_rate_hz, trigger, width_s, tolerance_s);
    Err("not built yet: SIM-3-05".to_string())
}
