//! One scope input channel and its basic transforms.
//!
//! # Rules
//! - A scope frame holds at most `MAX_SCOPE_CHANNELS` channels.
//! - `volts_per_div` must stay finite and positive.
//! - Fill-in methods return `not built yet: SIM-3-02`.

/// Owner-approved channel cap for scope frames.
pub const MAX_SCOPE_CHANNELS: usize = 4;
/// Smallest accepted volts-per-division value.
pub const MIN_VOLTS_PER_DIV: f64 = 1e-6;
/// Largest accepted volts-per-division value.
pub const MAX_VOLTS_PER_DIV: f64 = 1e6;

/// The coupling mode of one scope channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Coupling {
    /// The trace carries the full signal.
    Dc,
    /// The trace removes the direct-current component.
    Ac,
}

/// One configured input channel in the scope frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScopeChannel {
    /// Zero-based channel index.
    pub index: u8,
    /// True when the channel is active.
    pub enabled: bool,
    /// Vertical scale in volts per division.
    pub volts_per_div: f64,
    /// Vertical offset in volts.
    pub offset_volts: f64,
    /// Coupling mode.
    pub coupling: Coupling,
}

impl ScopeChannel {
    /// Bounds-check this channel record.
    pub fn validate(&self) -> Result<(), String> {
        if usize::from(self.index) >= MAX_SCOPE_CHANNELS {
            return Err(format!("channel index must be below {MAX_SCOPE_CHANNELS}"));
        }
        if !self.volts_per_div.is_finite()
            || !(MIN_VOLTS_PER_DIV..=MAX_VOLTS_PER_DIV).contains(&self.volts_per_div)
        {
            return Err(format!(
                "volts_per_div must be finite and between {MIN_VOLTS_PER_DIV} and {MAX_VOLTS_PER_DIV}"
            ));
        }
        if !self.offset_volts.is_finite() {
            return Err("offset_volts must be finite".to_string());
        }
        Ok(())
    }

    /// Convert one sample in volts to vertical divisions.
    pub fn to_screen(&self, volts: f64) -> Result<f64, String> {
        let _ = volts;
        Err("not built yet: SIM-3-02".to_string())
    }
}

/// Remove the direct-current component from one sample stream.
pub fn ac_couple(samples: &[f64]) -> Result<Vec<f64>, String> {
    let _ = samples;
    Err("not built yet: SIM-3-02".to_string())
}
