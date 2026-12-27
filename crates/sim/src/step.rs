//! Adaptive time step control by local error and source breakpoints.
//!
//! # Rules
//! - The error of a step is `|v_trap - v_be| / 2` per node; it is accepted when that is
//!   below `reltol * |v_trap| + abstol` for every node.
//! - Time lands exactly on every breakpoint.
//! - A step is at most a tenth of the gap between the breakpoints around it, so a short
//!   edge gets short steps. Time zero counts as the first breakpoint. The caller passes the
//!   end time as the last one.
//!
//! # Dependencies
//! - docs/adr-0002-transient-simulation.md
//!
//! # Do not
//! - Do not exceed `h_max` or go below `h_min`, except to land on a breakpoint.

/// Default relative error bound.
pub const RELTOL: f64 = 1e-3;
/// Default absolute error bound in volts.
pub const ABSTOL: f64 = 1e-6;

/// What to do after a tried step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Decision {
    /// Whether to keep the tried step.
    pub accepted: bool,
    /// The time reached: unchanged when rejected, the breakpoint itself when landing on one.
    pub time: f64,
    /// The step to try next.
    pub next: f64,
}

/// Picks time steps between `h_min` and `h_max`.
#[derive(Clone, Debug, PartialEq)]
pub struct StepController {
    h_min: f64,
    h_max: f64,
    reltol: f64,
    abstol: f64,
    breakpoints: Vec<f64>,
}

impl StepController {
    /// Makes a controller with the default tolerances.
    ///
    /// # Rules
    /// - `0 < h_min <= h_max`, all finite. Breakpoints are sorted and repeats dropped;
    ///   those at or before zero are ignored.
    pub fn new(h_min: f64, h_max: f64, mut breakpoints: Vec<f64>) -> Result<Self, String> {
        let ordered = h_min > 0.0 && h_min <= h_max && h_max.is_finite();
        if !ordered {
            return Err("the step bounds need 0 < h_min <= h_max".to_string());
        }
        if breakpoints.iter().any(|t| !t.is_finite()) {
            return Err("a breakpoint is not a finite number".to_string());
        }
        breakpoints.retain(|t| *t > 0.0);
        breakpoints.sort_by(f64::total_cmp);
        breakpoints.dedup();
        Ok(Self {
            h_min,
            h_max,
            reltol: RELTOL,
            abstol: ABSTOL,
            breakpoints,
        })
    }

    /// The first step to try: `h_max`, held to a tenth of the time to the first breakpoint.
    pub fn first_step(&self) -> f64 {
        self.breakpoints
            .first()
            .map_or(self.h_max, |b| (b / 10.0).min(self.h_max))
            .max(self.h_min)
    }

    /// Judges the step of length `tried` taken from `now`, given both solutions.
    ///
    /// # Rules
    /// - Rejected: `next = tried / 2`; an error naming `h_min` when that is below it.
    /// - Accepted: `time = now + tried`, set to the breakpoint itself when within
    ///   `1e-9 * tried` of it; `next = min(2 * tried, h_max)`, then at most a tenth of the
    ///   gap around `time`, at least `h_min`, then cut to end on the following breakpoint
    ///   when it would pass it.
    /// - `trap` and `be` have the same length.
    pub fn next(&self, now: f64, tried: f64, trap: &[f64], be: &[f64]) -> Result<Decision, String> {
        let _ = (self.reltol, self.abstol, now, tried, trap, be);
        Err("not built yet: SIM-0-11 (#481)".to_string())
    }
}
