//! Companion models: each step turns a capacitor or an inductor into one conductance and
//! one history current source.
//!
//! # Rules
//! - Voltage and current are measured from node `a` to node `b`.
//! - `i = siemens * v - injection`, where `injection` is the history current into node `a`.
//! - Backward Euler and trapezoidal at step `h` and `h / 2`: a trapezoidal step `h` and a
//!   backward Euler step `h / 2` have the same conductance.
//!
//! # Dependencies
//! - docs/adr-0002-transient-simulation.md
//!
//! # Do not
//! - Do not change the sign convention in one formula only.

/// Which way the history source in a formula points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Flow {
    /// Into node `a`, as a capacitor's formula writes it.
    IntoA,
    /// From node `a` to node `b`, as an inductor's formula writes it.
    AToB,
}

/// The stand-in for one reactive element during one step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Companion {
    siemens: f64,
    history: f64,
    flow: Flow,
}

impl Companion {
    /// A capacitor's companion; `history` is the source current into node `a`.
    pub fn capacitor(siemens: f64, history: f64) -> Self {
        Self {
            siemens,
            history,
            flow: Flow::IntoA,
        }
    }

    /// An inductor's companion; `history` is the source current from node `a` to node `b`.
    pub fn inductor(siemens: f64, history: f64) -> Self {
        Self {
            siemens,
            history,
            flow: Flow::AToB,
        }
    }

    /// The equivalent conductance in siemens.
    pub fn siemens(&self) -> f64 {
        self.siemens
    }

    /// The history source in amps, signed as the element's formula writes it.
    pub fn history_amps(&self) -> f64 {
        self.history
    }

    /// The history current into node `a` and out of node `b`.
    pub fn injection(&self) -> f64 {
        match self.flow {
            Flow::IntoA => self.history,
            Flow::AToB => -self.history,
        }
    }

    /// The element current from `a` to `b` once the step's voltage `v` is solved.
    pub fn current(&self, v: f64) -> f64 {
        self.siemens * v - self.injection()
    }

    /// Adds the conductance and the history current to the nodal equations.
    ///
    /// `matrix` is row major with `size` rows; node `k` above zero is row `k - 1`.
    pub fn stamp(&self, matrix: &mut [f64], rhs: &mut [f64], size: usize, a: usize, b: usize) {
        crate::solve::stamp_conductance(matrix, size, a, b, self.siemens);
        crate::solve::stamp_current(rhs, b, a, self.injection());
    }
}

/// Backward Euler for a capacitor: `siemens = C / h`, `history = (C / h) v_prev`.
pub fn stamp_cap_be(farads: f64, h: f64, v_prev: f64) -> Result<Companion, String> {
    let _ = (farads, h, v_prev);
    Err("not built yet: SIM-0-05 (#475)".to_string())
}

/// Backward Euler for an inductor: `siemens = h / L`, `history = i_prev`.
pub fn stamp_ind_be(henries: f64, h: f64, i_prev: f64) -> Result<Companion, String> {
    let _ = (henries, h, i_prev);
    Err("not built yet: SIM-0-06 (#476)".to_string())
}

/// Trapezoidal for a capacitor: `siemens = 2C / h`, `history = (2C / h) v_prev + i_prev`.
pub fn stamp_cap_trap(farads: f64, h: f64, v_prev: f64, i_prev: f64) -> Result<Companion, String> {
    let _ = (farads, h, v_prev, i_prev);
    Err("not built yet: SIM-0-07 (#477)".to_string())
}

/// Trapezoidal for an inductor: `siemens = h / 2L`, `history = i_prev + (h / 2L) v_prev`.
pub fn stamp_ind_trap(henries: f64, h: f64, v_prev: f64, i_prev: f64) -> Result<Companion, String> {
    let _ = (henries, h, v_prev, i_prev);
    Err("not built yet: SIM-0-07 (#477)".to_string())
}
