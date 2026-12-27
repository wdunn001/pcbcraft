//! Transient analysis: the run bounds, the plan of a fixed step run and its driver.
//!
//! # Rules
//! - The run starts from the DC operating point with every source at its value at time zero
//!   (`solve_at`); capacitor current and inductor voltage start at zero.
//! - Step `k` ends at `t = k * h` and takes each source at that time.
//! - A linear circuit at a fixed step is factored once and reused.
//! - Trapezoidal takes its first step, and every step that holds a source breakpoint in
//!   `[t, t + h)`, as two backward Euler steps of `h / 2`, which use the same matrix.
//!
//! # Dependencies
//! - docs/adr-0002-transient-simulation.md
//! - crates/sim/src/companion.rs
//! - crates/sim/src/solve.rs
//! - crates/sim/src/wave.rs
//!
//! # Do not
//! - Do not factor inside the step loop.

use crate::net::{Element, Netlist};
use crate::wave::{MAX_SAMPLES, WaveSet};

/// Most time steps one run may take.
pub const MAX_STEPS: usize = 200_000;
/// Above this many unknowns a long run has its cost estimated.
pub const SPARSE_UNKNOWNS: usize = 128;
/// Above this many steps a large run has its cost estimated.
pub const SPARSE_STEPS: usize = 10_000;
/// Estimated operations above which a large, long run needs a sparse solver.
pub const SPARSE_OPERATIONS: f64 = 1e9;
/// Rounding allowance when the run length is divided by the step: `5 ms / 10 us` is 500.
const STEP_SLACK: f64 = 1e-9;

/// The integration rule.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Method {
    /// First order, stable for stiff circuits, damps ringing.
    #[default]
    BackwardEuler,
    /// Second order, keeps ringing.
    Trapezoidal,
}

/// The result of one transient run.
#[derive(Clone, Debug, PartialEq)]
pub struct TranResult {
    /// Uniform series from time zero: `v(k)` in `V` for node `k` above zero, then
    /// `i(name)` in `A` for each voltage source and inductor in netlist order.
    pub waves: WaveSet,
    /// Steps taken; each series holds `steps + 1` samples.
    pub steps: usize,
    /// How many times the run matrix was factored; the operating point solve is not counted.
    pub factorizations: usize,
    /// The rule used.
    pub method: Method,
}

/// The size of a run that is within every bound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TranPlan {
    /// Steps to take.
    pub steps: usize,
    /// Unknowns in the matrix: nodes above ground and branch currents.
    pub unknowns: usize,
}

/// Dense LU cost of one factorization of `n` unknowns and `steps` solves.
pub fn dense_operations(n: usize, steps: usize) -> f64 {
    let n = n as f64;
    2.0 / 3.0 * n * n * n + steps as f64 * 2.0 * n * n
}

/// Sizes a fixed step run and refuses one that breaks a bound, before any work.
///
/// # Rules
/// - `h` and `t_end` are finite and above zero, and `h` is at most `t_end`.
/// - Steps are `ceil(t_end / h)`, at most `MAX_STEPS`.
/// - Stored samples are at most `MAX_SAMPLES`.
/// - A large and long run above `SPARSE_OPERATIONS` is refused.
/// - `h` is at most a tenth of the fastest sloped source edge.
///
/// # Dependencies
/// - docs/adr-0002-transient-simulation.md
pub fn plan(net: &Netlist, h: f64, t_end: f64) -> Result<TranPlan, String> {
    if !h.is_finite() || !t_end.is_finite() || h <= 0.0 || t_end <= 0.0 || h > t_end {
        return Err("the time step must be above zero and at most the run length".to_string());
    }
    let count = (t_end / h - STEP_SLACK).ceil().max(1.0);
    if count > MAX_STEPS as f64 {
        return Err(format!(
            "the run needs {count} steps and MAX_STEPS is {MAX_STEPS}; use a longer step or a shorter run"
        ));
    }
    let steps = count as usize;
    let count_of =
        |wanted: fn(&Element) -> bool| net.elements().iter().filter(|e| wanted(e)).count();
    let sources = count_of(|e| matches!(e, Element::VoltageSource { .. }));
    let inductors = count_of(|e| matches!(e, Element::Inductor { .. }));
    let waves = net.nodes() - 1 + sources + inductors;
    let samples = (steps + 1).saturating_mul(waves);
    if samples > MAX_SAMPLES {
        return Err(format!(
            "the run would store {samples} samples and MAX_SAMPLES is {MAX_SAMPLES}"
        ));
    }
    // During the run an inductor is a conductance, so only voltage sources add rows.
    let unknowns = net.nodes() - 1 + sources;
    if unknowns > SPARSE_UNKNOWNS
        && steps > SPARSE_STEPS
        && dense_operations(unknowns, steps) > SPARSE_OPERATIONS
    {
        return Err(format!(
            "{unknowns} unknowns over {steps} steps is too much for the dense solver; a sparse solver is needed"
        ));
    }
    for element in net.elements() {
        let edge = net.wave(element.name()).and_then(|w| w.fastest_edge());
        if let Some(edge) = edge
            && h > edge / 10.0 * (1.0 + STEP_SLACK)
        {
            return Err(format!(
                "the step must be at most a tenth of the {edge:e} s edge of {}",
                element.name()
            ));
        }
    }
    Ok(TranPlan { steps, unknowns })
}

/// Runs a fixed step transient.
///
/// # Rules
/// - Calls [`plan`] first and returns its message.
/// - Follows the start, step and factoring rules in the file header.
///
/// # Do not
/// - Do not return a non-finite sample; turn it into an error.
pub fn solve_tran(net: &Netlist, h: f64, t_end: f64, method: Method) -> Result<TranResult, String> {
    let _ = (net, h, t_end, method);
    Err("not built yet: SIM-0-08 (#478)".to_string())
}
