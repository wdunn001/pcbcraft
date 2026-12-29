//! Our own interface to a circuit simulation engine, so the engine can be replaced.
//!
//! # Rules
//! - The input is a [`Netlist`], so its node and element bounds always apply.
//! - An implementation runs the topology checks and the run bounds before the engine sees anything.
//! - Times asked for are picoseconds. A source changed at a pause holds its value from there on.
//!
//! # Implementations
//! - crates/sim/src/dune.rs
//!
//! # Dependencies
//! - docs/adr-0001-simulation.md section 10

use crate::net::Netlist;
use crate::solve::Solution;

/// A running advance asks whether to stop at least once in this many of its longest steps.
pub const CANCEL_CHECK_STEPS: u32 = 16;

/// Why a simulation was refused or failed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SimError {
    /// The circuit or the run breaks a topology rule or a bound.
    #[error("{0}")]
    Circuit(String),
    /// The name is not a voltage or current source of the circuit.
    #[error("{0} is not a source in this circuit")]
    NotASource(String),
    /// A source was given a level that is not a finite number.
    #[error("{0} needs a finite level")]
    Level(String),
    /// The time asked for is before the time reached or past the end of the run.
    #[error("cannot advance to {asked} ps: the run is at {at} ps and ends at {end} ps")]
    Time {
        /// Picoseconds asked for.
        asked: u64,
        /// Picoseconds reached.
        at: u64,
        /// Picoseconds the run ends at.
        end: u64,
    },
    /// The run needs more time points than may be stored.
    #[error("the run needs more time points than MAX_STEPS or MAX_SAMPLES allow")]
    TooLong,
    /// The engine could not solve the circuit.
    #[error("the simulation could not be solved: {0}")]
    Engine(String),
    /// A cancel request stopped the run before the asked time.
    #[error("the run was cancelled")]
    Cancelled,
}

/// One accepted time point of a transient run.
#[derive(Clone, Debug, PartialEq)]
pub struct Point {
    /// Seconds from the start.
    pub seconds: f64,
    /// Volts at each node; index 0 is ground.
    pub node_volts: Vec<f64>,
}

/// Solves circuits.
///
/// # Implementations
/// - crates/sim/src/dune.rs
pub trait Simulator {
    /// The DC operating point with every source at its DC value.
    fn operating_point(&self, net: &Netlist) -> Result<Solution, SimError>;

    /// Starts a transient from the operating point, to be advanced up to `end_ps`.
    ///
    /// # Rules
    /// - No step is longer than `step_ps`; the bounds are those of [`crate::plan`].
    fn transient(
        &self,
        net: &Netlist,
        step_ps: u64,
        end_ps: u64,
    ) -> Result<Box<dyn Transient>, SimError>;
}

/// A transient held open between calls.
///
/// # Implementations
/// - crates/sim/src/dune.rs
pub trait Transient {
    /// Picoseconds reached.
    fn time_ps(&self) -> u64;

    /// Runs until `ps`.
    ///
    /// # Rules
    /// - Times closer together than a ten thousandth of the step may be one time point.
    fn advance_to(&mut self, ps: u64) -> Result<(), SimError> {
        self.advance_to_unless(ps, &mut || false)
    }

    /// Runs until `ps`, or until `should_stop` answers true.
    ///
    /// # Rules
    /// - `should_stop` is asked before the run moves and then at least every
    ///   [`CANCEL_CHECK_STEPS`] steps of the longest length.
    /// - A stopped run answers [`SimError::Cancelled`] now and to every later advance or
    ///   source change. What it reached stays readable.
    fn advance_to_unless(
        &mut self,
        ps: u64,
        should_stop: &mut dyn FnMut() -> bool,
    ) -> Result<(), SimError>;

    /// Cancels the run between advances, as a true `should_stop` does during one.
    fn cancel(&mut self);

    /// Holds the source called `name` at `level` volts or amps from the time reached.
    fn set_source(&mut self, name: &str, level: f64) -> Result<(), SimError>;

    /// Volts at `node` at the time reached.
    fn node_volts(&self, node: usize) -> Option<f64>;

    /// The time points accepted since the last call.
    fn take_points(&mut self) -> Vec<Point>;
}
