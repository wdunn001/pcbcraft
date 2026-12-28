//! A transient that runs as far as it is told, takes a changed source
//! at the time reached, and continues.

use crate::circuit::Circuit;
use crate::engine::{Engine, TranLoop, TranParams};
use crate::error::Error;
use crate::options::Options;

/// A transient held open between calls.
pub struct TranSession {
    engine: Engine,
    opts: Options,
    lp: TranLoop,
    tstop: f64,
    rows: Vec<(f64, Vec<f64>)>,
    failed: bool,
}

impl Circuit {
    /// Start a transient from the operating point, to be advanced in
    /// slices up to the horizon `tstop`.
    pub fn tran_session(
        &self,
        opts: &Options,
        tstep: f64,
        tstop: f64,
        tmax: Option<f64>,
    ) -> Result<TranSession, Error> {
        if !(tstep > 0.0 && tstep.is_finite() && tstop > 0.0 && tstop.is_finite()) {
            return Err(Error::Build("session times are inconsistent".into()));
        }
        let mut engine = Engine::new(self.build(opts)?);
        let lp = engine.tran_begin(
            opts,
            &TranParams {
                tstep,
                tstop,
                tstart: 0.0,
                tmax,
                uic: false,
            },
        )?;
        Ok(TranSession {
            engine,
            opts: opts.clone(),
            lp,
            tstop,
            rows: Vec::new(),
            failed: false,
        })
    }
}

impl TranSession {
    /// The time reached, in seconds.
    pub fn time(&self) -> f64 {
        self.engine.now()
    }

    /// Times closer together than this are one timepoint.
    pub fn resolution(&self) -> f64 {
        self.engine.time_resolution()
    }

    fn check(&self) -> Result<(), Error> {
        if self.failed {
            return Err(Error::Build("the session failed earlier".into()));
        }
        Ok(())
    }

    /// Run until `t`, which may not be past the horizon.
    pub fn advance_to(&mut self, t: f64) -> Result<(), Error> {
        self.check()?;
        let slack = self.engine.time_resolution();
        if !t.is_finite() || t < self.time() - slack || t > self.tstop + slack {
            return Err(Error::Build(format!(
                "cannot advance to {t}: the session is at {} of {}",
                self.time(),
                self.tstop
            )));
        }
        if t - self.time() <= slack {
            return Ok(());
        }
        let run = if t >= self.tstop - slack {
            self.engine.tran_loop(&self.opts, &self.lp, None)
        } else {
            self.engine.tran_until(&self.opts, &self.lp, t)
        };
        match run {
            Ok(rows) => {
                self.rows.extend(rows);
                Ok(())
            }
            Err(e) => {
                self.failed = true;
                Err(e)
            }
        }
    }

    /// Hold the voltage or current source `name` at `value` from the
    /// time reached.
    pub fn set_source(&mut self, name: &str, value: f64) -> Result<(), Error> {
        self.check()?;
        if !value.is_finite() {
            return Err(Error::Build(format!("`{name}`: the value must be finite")));
        }
        if self.engine.hold_source(&name.to_ascii_lowercase(), value)? {
            Ok(())
        } else {
            Err(Error::Build(format!(
                "`{name}` is not an independent source"
            )))
        }
    }

    /// The voltage of a net at the time reached.
    pub fn voltage(&self, net: &str) -> Option<f64> {
        let net = net.to_ascii_lowercase();
        if net == "0" || net == "gnd" {
            return Some(0.0);
        }
        let i = self.engine.vars.names.iter().position(|n| *n == net)?;
        self.engine.sol.get(i).copied()
    }

    /// The accepted timepoints since the last call: each time with the
    /// voltage of every net in `nets`. Ground reads zero, and a net the
    /// circuit does not have reads NaN.
    pub fn take_points(&mut self, nets: &[&str]) -> Vec<(f64, Vec<f64>)> {
        let columns: Vec<Option<usize>> = nets
            .iter()
            .map(|net| {
                let net = net.to_ascii_lowercase();
                if net == "0" || net == "gnd" {
                    return Some(usize::MAX);
                }
                self.engine.vars.names.iter().position(|n| *n == net)
            })
            .collect();
        std::mem::take(&mut self.rows)
            .into_iter()
            .map(|(t, x)| {
                let values = columns
                    .iter()
                    .map(|column| match column {
                        Some(usize::MAX) => 0.0,
                        Some(i) => x.get(*i).copied().unwrap_or(f64::NAN),
                        None => f64::NAN,
                    })
                    .collect();
                (t, values)
            })
            .collect()
    }
}
