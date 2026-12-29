//! Cursor model and delta placeholder.
//!
//! # Rules
//! - Cursor coordinates are finite values.
//! - Cursor delta computations return `not built yet: SIM-3-06`.

/// Two vertical and two horizontal cursor positions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cursor {
    /// First time cursor position in seconds.
    pub t0_s: f64,
    /// Second time cursor position in seconds.
    pub t1_s: f64,
    /// First voltage cursor position in volts.
    pub v0: f64,
    /// Second voltage cursor position in volts.
    pub v1: f64,
}

impl Cursor {
    /// Validate this cursor state.
    pub fn validate(&self) -> Result<(), String> {
        for value in [self.t0_s, self.t1_s, self.v0, self.v1] {
            if !value.is_finite() {
                return Err("cursor values must be finite".to_string());
            }
        }
        Ok(())
    }
}

/// Delta metrics derived from two cursors.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CursorDelta {
    /// Time difference in seconds.
    pub dt_s: f64,
    /// Voltage difference in volts.
    pub dv: f64,
    /// Frequency from the time delta in hertz.
    pub frequency_hz: f64,
}

/// Derive delta metrics from one cursor pair.
pub fn cursor_delta(cursor: Cursor) -> Result<CursorDelta, String> {
    let _ = cursor;
    Err("not built yet: SIM-3-06".to_string())
}
