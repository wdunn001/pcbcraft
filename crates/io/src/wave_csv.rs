//! Waveforms as CSV text, written and read.
//!
//! # Rules
//! - The header is `time (s)` then `name (unit)` per waveform; one row per sample.
//! - All waveforms of a file share one time axis; a writer refuses a set that does not.
//! - Numbers have 9 significant digits in exponent form (`1.00000000e-3`) with a dot.
//! - A header cell with a comma, quote or line break is quoted as RFC 4180 states.
//! - Lines end with LF. A reader makes listed waveforms and names a bad row by its
//!   number, counting the header as row 1.
//! - The golden file is crates/io/tests/fixtures/sim/two_waves.csv.
//!
//! # Dependencies
//! - crates/sim/src/wave.rs
//!
//! # Do not
//! - Do not read or write a file here; the caller owns the bytes.
use pcbcraft_sim::WaveSet;

/// Writes the waveforms as CSV text.
pub fn write_wave_csv(waves: &WaveSet) -> Result<String, String> {
    let _ = waves;
    Err("not built yet: SIM-0-15 (#485)".to_string())
}

/// Reads CSV text written by [`write_wave_csv`].
///
/// # Rules
/// - Bounded by `MAX_SAMPLES` and `MAX_WAVES`; a ragged row or a bad number is refused.
pub fn read_wave_csv(text: &str) -> Result<WaveSet, String> {
    let _ = text;
    Err("not built yet: SIM-0-15 (#485)".to_string())
}
