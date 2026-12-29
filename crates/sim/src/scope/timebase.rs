//! Timebase bounds and decimation placeholder.
//!
//! # Rules
//! - Visible columns are 1 to `MAX_VISIBLE_COLUMNS`.
//! - A captured scope window holds at most `MAX_SCOPE_SAMPLES` samples.
//! - Fill-in methods return `not built yet: SIM-3-03`.

/// Owner-approved visible column cap.
pub const MAX_VISIBLE_COLUMNS: usize = 1000;
/// Owner-approved sample cap per scope window.
pub const MAX_SCOPE_SAMPLES: usize = 4_194_304;

/// Timebase settings for one scope frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timebase {
    /// Horizontal scale in seconds per division.
    pub seconds_per_div: f64,
    /// Number of plotted columns.
    pub visible_columns: usize,
    /// Number of samples in the captured window.
    pub sample_count: usize,
}

impl Timebase {
    /// Validate this timebase record.
    pub fn validate(&self) -> Result<(), String> {
        let _ = self;
        Err("not built yet: SIM-3-03".to_string())
    }
}

/// Decimate a sample stream to the requested output length.
pub fn decimate(samples: &[f64], output_len: usize) -> Result<Vec<f64>, String> {
    let _ = (samples, output_len);
    Err("not built yet: SIM-3-03".to_string())
}
