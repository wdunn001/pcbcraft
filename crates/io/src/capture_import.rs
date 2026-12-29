//! Scope capture import placeholder.
//!
//! # Rules
//! - Import is pure and deterministic from text input.
//! - Fill-in method returns `not built yet: SIM-3-15`.

/// One imported scope channel.
#[derive(Clone, Debug, PartialEq)]
pub struct CaptureChannel {
    /// Channel label from the source file.
    pub name: String,
    /// Unit label from the source file.
    pub unit: String,
    /// Channel samples.
    pub samples: Vec<f64>,
}

/// Imported scope capture data.
#[derive(Clone, Debug, PartialEq)]
pub struct ImportedCapture {
    /// Sample times in seconds.
    pub times_s: Vec<f64>,
    /// Imported channels.
    pub channels: Vec<CaptureChannel>,
}

/// Parse one capture text payload into typed scope samples.
pub fn import_capture(text: &str) -> Result<ImportedCapture, String> {
    let _ = text;
    Err("not built yet: SIM-3-15".to_string())
}
