//! Scope frame types and placeholders for channels, triggering, measurements, math and FFT.
//!
//! # Rules
//! - Public bounds match SIM-3-F1 owner decisions: at most 4 channels and 4_194_304 samples.
//! - Fill-in functions return `not built yet: SIM-3-xx` until their issue lands.
//! - This module stays pure and deterministic with no I/O.
//!
//! # Dependencies
//! - crates/sim/tests/scope_vectors.rs

pub mod channel;
pub mod cursor;
pub mod fft;
pub mod math;
pub mod measure;
pub mod measure_time;
pub mod persist;
pub mod spectrum;
pub mod timebase;
pub mod trigger;
pub mod window;

pub use channel::{MAX_SCOPE_CHANNELS, ScopeChannel, ac_couple};
pub use cursor::{Cursor, CursorDelta, cursor_delta};
pub use fft::{FftBin, fft};
pub use math::{MathExpr, math_channel};
pub use measure::{Measurement, mean, rms, vbase, vmax, vmin, vpp, vtop};
pub use measure_time::{duty, fall_time, frequency, overshoot, period, pulse_width, rise_time};
pub use persist::{Persistence, PersistenceHit};
pub use spectrum::spectrum_dbv;
pub use timebase::{MAX_SCOPE_SAMPLES, MAX_VISIBLE_COLUMNS, Timebase, decimate};
pub use trigger::{
    Trigger, TriggerHit, TriggerMode, TriggerSlope, find_pulse_width_triggers, find_triggers,
};
pub use window::{Window, WindowGain, window_coeffs, window_gain};
