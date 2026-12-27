//! A thin adapter over the two engines under trial. Both read the same netlist
//! text, so one test body drives both.

use std::collections::BTreeMap;

/// Accepted timepoints of a transient.
#[derive(Clone, Debug, Default)]
pub struct Trace {
    pub time: Vec<f64>,
    pub volts: Vec<f64>,
}

impl Trace {
    /// The value at `t`, linear between timepoints.
    pub fn at(&self, t: f64) -> f64 {
        let k = self.time.partition_point(|&x| x < t);
        if k == 0 {
            return self.volts.first().copied().unwrap_or(f64::NAN);
        }
        if k >= self.time.len() {
            return self.volts.last().copied().unwrap_or(f64::NAN);
        }
        let (t0, t1) = (self.time[k - 1], self.time[k]);
        let (v0, v1) = (self.volts[k - 1], self.volts[k]);
        v0 + (v1 - v0) * (t - t0) / (t1 - t0)
    }
}

/// A transient held open. Times are picoseconds.
pub trait Stepping {
    fn advance_to(&mut self, ps: u64) -> Result<(), String>;
    fn set_source(&mut self, name: &str, value: f64) -> Result<(), String>;
    fn volts(&self, net: &str) -> Option<f64>;
    /// The time reached, in seconds.
    fn time(&self) -> f64;
}

pub trait Engine {
    const NAME: &'static str;
    /// Net voltages of the operating point.
    fn op(deck: &str) -> Result<BTreeMap<String, f64>, String>;
    /// Trapezoidal, from the operating point, no step longer than `step`.
    fn tran(deck: &str, step: f64, stop: f64, net: &str) -> Result<Trace, String>;
    fn session(deck: &str, step: f64, stop: f64) -> Result<Box<dyn Stepping>, String>;
}

pub fn seconds(ps: u64) -> f64 {
    ps as f64 * 1e-12
}

#[cfg(feature = "dune")]
pub mod dune {
    use super::{BTreeMap, Engine, Stepping, Trace, seconds};
    use dune_core::{Circuit, Options, TranSession};
    use dune_netlist::deck::IncludeLoader;
    use std::path::Path;

    pub struct Dune;

    /// Include files held in memory, as a file provider would hand them over.
    pub struct Memory<'a>(pub &'a [(&'a str, &'a str)]);

    impl IncludeLoader for Memory<'_> {
        fn load(&mut self, path: &Path, _limit: u64) -> Result<String, String> {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            self.0
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, text)| (*text).to_string())
                .ok_or_else(|| format!("no file {name}"))
        }
    }

    pub fn load(deck: &str, files: &[(&str, &str)]) -> Result<Circuit, String> {
        let parsed = dune_netlist::parse_with_loader(
            Path::new("deck.cir"),
            deck.to_string(),
            &mut Memory(files),
        );
        if !parsed.is_clean() {
            return Err(format!("{:?}", parsed.diags));
        }
        let (circuit, _notes) =
            Circuit::from_netlist(&parsed.netlist).map_err(|e| e.to_string())?;
        Ok(circuit)
    }

    impl Engine for Dune {
        const NAME: &'static str = "dune";

        fn op(deck: &str) -> Result<BTreeMap<String, f64>, String> {
            let op = load(deck, &[])?
                .op(&Options::default())
                .map_err(|e| e.to_string())?;
            let mut volts = BTreeMap::new();
            for (name, _) in &op.solution.variables {
                let net = name.strip_prefix("v(").and_then(|n| n.strip_suffix(')'));
                if let (Some(net), Some(v)) = (net, op.solution.column(name)) {
                    volts.insert(net.to_string(), v[0]);
                }
            }
            Ok(volts)
        }

        fn tran(deck: &str, step: f64, stop: f64, net: &str) -> Result<Trace, String> {
            let run = load(deck, &[])?
                .tran(&Options::default(), step, stop, 0.0, Some(step), false)
                .map_err(|e| e.to_string())?;
            let column = |name: &str| {
                run.solution
                    .column(name)
                    .map(<[f64]>::to_vec)
                    .ok_or_else(|| format!("no column {name}"))
            };
            Ok(Trace {
                time: column("time")?,
                volts: column(&format!("v({net})"))?,
            })
        }

        fn session(deck: &str, step: f64, stop: f64) -> Result<Box<dyn Stepping>, String> {
            let session = load(deck, &[])?
                .tran_session(&Options::default(), step, stop, Some(step))
                .map_err(|e| e.to_string())?;
            Ok(Box::new(Session(session)))
        }
    }

    pub struct Session(pub TranSession);

    impl Stepping for Session {
        fn advance_to(&mut self, ps: u64) -> Result<(), String> {
            self.0.advance_to(seconds(ps)).map_err(|e| e.to_string())
        }
        fn set_source(&mut self, name: &str, value: f64) -> Result<(), String> {
            self.0.set_source(name, value).map_err(|e| e.to_string())
        }
        fn volts(&self, net: &str) -> Option<f64> {
            self.0.voltage(net)
        }
        fn time(&self) -> f64 {
            self.0.time()
        }
    }
}

#[cfg(feature = "sindr")]
pub mod sindr_engine {
    use super::{BTreeMap, Engine, Stepping, Trace, seconds};
    use sindr::spice::{ParseOptions, ParsedNetlist, parse_str_with_options};
    use sindr::{IntegrationMethod, TransientConfig, TransientSession, TransientStart};

    pub struct Sindr;

    pub fn load(deck: &str, strict: bool) -> Result<ParsedNetlist, String> {
        parse_str_with_options(deck, ParseOptions::default().with_strict(strict))
            .map_err(|e| format!("{e}"))
    }

    fn config(step: f64, stop: f64) -> TransientConfig {
        TransientConfig::new(stop, step)
            .with_method(IntegrationMethod::Trapezoidal)
            .with_start(TransientStart::OperatingPoint)
    }

    impl Engine for Sindr {
        const NAME: &'static str = "sindr";

        fn op(deck: &str) -> Result<BTreeMap<String, f64>, String> {
            let parsed = load(deck, true)?;
            let op = parsed
                .solver()
                .op(&parsed.circuit)
                .map_err(|e| e.to_string())?;
            Ok(op.node_voltages.into_iter().collect())
        }

        fn tran(deck: &str, step: f64, stop: f64, net: &str) -> Result<Trace, String> {
            let parsed = load(deck, true)?;
            let run = sindr::solve_transient(&parsed.circuit, &config(step, stop))
                .map_err(|e| e.to_string())?;
            let mut trace = Trace::default();
            for point in run.transient.ok_or("no transient")?.timesteps {
                trace.time.push(point.time);
                trace
                    .volts
                    .push(*point.node_voltages.get(net).ok_or("no net")?);
            }
            Ok(trace)
        }

        fn session(deck: &str, step: f64, stop: f64) -> Result<Box<dyn Stepping>, String> {
            let parsed = load(deck, true)?;
            let session = TransientSession::new(&parsed.circuit, &config(step, stop))
                .map_err(|e| e.to_string())?;
            Ok(Box::new(Session(session)))
        }
    }

    pub struct Session(pub TransientSession);

    impl Stepping for Session {
        fn advance_to(&mut self, ps: u64) -> Result<(), String> {
            self.0.advance_to(seconds(ps)).map_err(|e| e.to_string())
        }
        fn set_source(&mut self, name: &str, value: f64) -> Result<(), String> {
            // The netlist reader lower cases names; the session does not.
            self.0
                .set_source(&name.to_ascii_lowercase(), value)
                .map_err(|e| e.to_string())
        }
        fn volts(&self, net: &str) -> Option<f64> {
            self.0.voltage(net)
        }
        fn time(&self) -> f64 {
            self.0.time()
        }
    }
}
