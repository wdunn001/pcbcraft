//! Scope capture writers: CSV and deterministic PNG placeholders.
//!
//! # Rules
//! - Writers are pure functions over input samples and options.
//! - Fill-in methods return `not built yet: SIM-3-14`.
//! - Callers own all file I/O and paths.

/// Rendering options for scope PNG output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScopePngOptions {
    /// Output width in pixels.
    pub width_px: u32,
    /// Output height in pixels.
    pub height_px: u32,
}

/// Write one scope capture as CSV text.
pub fn write_scope_csv(header: &[&str], rows: &[Vec<f64>]) -> Result<String, String> {
    let _ = (header, rows);
    Err("not built yet: SIM-3-14".to_string())
}

/// Render one scope capture as deterministic PNG bytes.
pub fn render_scope_png(
    header: &[&str],
    rows: &[Vec<f64>],
    options: ScopePngOptions,
) -> Result<Vec<u8>, String> {
    let _ = (header, rows, options);
    Err("not built yet: SIM-3-14".to_string())
}
