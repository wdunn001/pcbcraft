//! Native circuit simulation: a component value parser and a direct-current solver for
//! resistors, voltage sources and current sources on a plain netlist, the frame of the
//! transient engine, and an adapter to a full simulation engine.
//!
//! # Rules
//! - Pure Rust. Nothing here knows about the project, the engine or the UI.
//! - Only `dune.rs` names the simulation engine; callers use the `Simulator` trait.
//! - Every size is bounded (`MAX_NODES`, `MAX_ELEMENTS`, `MAX_STEPS`, `MAX_SAMPLES`); every
//!   loop is bounded; no recursion.
//! - A bad input or a singular circuit is a plain error sentence naming the element or node, never NaN.
//!
//! # Dependencies
//! - docs/adr-0001-simulation.md the decision record this crate is written against
//! - docs/adr-0002-transient-simulation.md transient scope and bounds
//!
//! # Do not
//! - Do not import egui, the engine or the document crate; the layer check in xtask enforces it.
//! - Do not run an external program; netlist files are the hand-off (see the decision record).
pub mod check;
pub mod companion;
mod dune;
pub mod net;
pub mod scope;
pub mod simulator;
pub mod solve;
pub mod source;
pub mod step;
pub mod tran;
pub mod value;
pub mod wave;

pub use check::check;
pub use companion::{Companion, stamp_cap_be, stamp_cap_trap, stamp_ind_be, stamp_ind_trap};
pub use dune::Dune;
pub use net::{DcRule, Element, MAX_ELEMENTS, MAX_NODES, Netlist};
pub use scope::{
    Cursor, CursorDelta, FftBin, MAX_SCOPE_CHANNELS, MAX_SCOPE_SAMPLES, MAX_VISIBLE_COLUMNS,
    MathExpr, Measurement, Persistence, PersistenceHit, ScopeChannel, Timebase, Trigger,
    TriggerHit, TriggerMode, TriggerSlope, Window, WindowGain, ac_couple, cursor_delta, decimate,
    duty, fall_time, fft, find_pulse_width_triggers, find_triggers, frequency, math_channel, mean,
    overshoot, period, pulse_width, rise_time, rms, spectrum_dbv, vbase, vmax, vmin, vpp, vtop,
    window_coeffs, window_gain,
};
pub use simulator::{CANCEL_CHECK_STEPS, Point, SimError, Simulator, Transient};
pub use solve::{Lu, Solution, SourceCurrent, solve_at, solve_dc};
pub use source::{
    MAX_BREAKPOINTS, MAX_PWL_POINTS, PULSE_ZERO_EDGE_S, Pulse, Pwl, Sine, SourceWave,
};
pub use step::{Decision, StepController};
pub use tran::{MAX_STEPS, Method, TranPlan, TranResult, dense_operations, plan, solve_tran};
pub use value::{parse_inductor_value, parse_value};
pub use wave::{MAX_SAMPLES, MAX_WAVES, Times, WaveSet, Waveform};
