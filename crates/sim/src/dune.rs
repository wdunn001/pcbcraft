//! The [`Simulator`] built on the dune engine.
//!
//! # Rules
//! - Elements get generated names in the engine, so no part name is read as engine syntax.
//! - The engine solves some impossible circuits silently, so `check` runs first.
//! - A jump in a source takes a thousandth of the longest step.
//!
//! # Dependencies
//! - crates/sim/src/simulator.rs (Contract: `Simulator`, `Transient`)
//! - vendor/dune-core/pause-resume.patch
//!
//! # Do not
//! - Do not let an engine type appear in a public signature.

use crate::check::check;
use crate::net::{Element, Netlist};
use crate::simulator::{CANCEL_CHECK_STEPS, Point, SimError, Simulator, Transient};
use crate::solve::{Solution, SourceCurrent};
use crate::source::SourceWave;
use crate::tran::{MAX_STEPS, plan};
use crate::wave::MAX_SAMPLES;
use dune_core::{
    Capacitor, Circuit, Inductor, Isource, Options, Resistor, TranSession, Vsource, Wave,
};

/// Picoseconds in seconds.
const PICO: f64 = 1e-12;
/// A jump's duration as a part of the longest step: well above the engine's time resolution.
const EDGE_PART: f64 = 1e-3;

/// The dune simulation engine.
#[derive(Clone, Copy, Debug, Default)]
pub struct Dune;

/// Contract: crates/sim/src/simulator.rs
impl Simulator for Dune {
    fn operating_point(&self, net: &Netlist) -> Result<Solution, SimError> {
        check(net).map_err(SimError::Circuit)?;
        let solved = circuit(net, None)?
            .op(&Options::default())
            .map_err(failed)?;
        let read = |name: String| {
            solved
                .solution
                .column(&name)
                .and_then(|column| column.first().copied())
                .filter(|v| v.is_finite())
                .ok_or_else(|| SimError::Engine(format!("no value for {name}")))
        };
        let mut node_volts = vec![0.0];
        for node in 1..net.nodes() {
            node_volts.push(read(format!("v({node})"))?);
        }
        let mut source_currents = Vec::new();
        for (index, element) in net.elements().iter().enumerate() {
            if matches!(
                element,
                Element::VoltageSource { .. } | Element::Inductor { .. }
            ) {
                source_currents.push(SourceCurrent {
                    name: element.name().to_string(),
                    amps: read(format!("i({})", engine_name(element, index)))?,
                });
            }
        }
        Ok(Solution {
            node_volts,
            source_currents,
        })
    }

    fn transient(
        &self,
        net: &Netlist,
        step_ps: u64,
        end_ps: u64,
    ) -> Result<Box<dyn Transient>, SimError> {
        check(net).map_err(SimError::Circuit)?;
        let (step, end) = (step_ps as f64 * PICO, end_ps as f64 * PICO);
        for element in net.elements() {
            if let Some(wave) = net.wave(element.name()) {
                wave.breakpoints(end).map_err(SimError::Circuit)?;
            }
        }
        plan(net, step, end).map_err(SimError::Circuit)?;
        let options = Options {
            max_tran_steps: Some(MAX_STEPS),
            ..Options::default()
        };
        let session = circuit(net, Some(step * EDGE_PART))?
            .tran_session(&options, step, end, Some(step))
            .map_err(failed)?;
        let sources = net
            .elements()
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                matches!(
                    e,
                    Element::VoltageSource { .. } | Element::CurrentSource { .. }
                )
            })
            .map(|(index, e)| (e.name().to_string(), engine_name(e, index)))
            .collect();
        Ok(Box::new(Run {
            session,
            nodes: (0..net.nodes()).map(|n| n.to_string()).collect(),
            sources,
            slice: step * (f64::from(CANCEL_CHECK_STEPS) - SLICE_TRIM),
            end_ps,
            asked_ps: 0,
            points: Vec::new(),
            stored: 0,
            too_long: false,
            cancelled: false,
        }))
    }
}

fn failed(error: dune_core::Error) -> SimError {
    SimError::Engine(error.to_string())
}

/// The name of an element inside the engine: its kind letter and its position.
fn engine_name(element: &Element, index: usize) -> String {
    let letter = match element {
        Element::Resistor { .. } => 'r',
        Element::VoltageSource { .. } => 'v',
        Element::CurrentSource { .. } => 'i',
        Element::Capacitor { .. } => 'c',
        Element::Inductor { .. } => 'l',
    };
    format!("{letter}{index}")
}

/// The engine's circuit. `edge` is the duration of a jump; `None` asks for the DC circuit,
/// where waveforms play no part.
fn circuit(net: &Netlist, edge: Option<f64>) -> Result<Circuit, SimError> {
    let mut circuit = Circuit::new("pcbcraft");
    for (index, element) in net.elements().iter().enumerate() {
        let name = engine_name(element, index);
        let (p, q) = element.nodes();
        let nodes = [p.to_string(), q.to_string()];
        let drive = |level: f64| match edge.zip(net.wave(element.name())) {
            Some((edge, wave)) => engine_wave(wave, edge),
            None => (Some(level), None),
        };
        match element {
            Element::Resistor { ohms, .. } => circuit.add(Resistor {
                name,
                nodes,
                value: *ohms,
            }),
            Element::Capacitor { farads, .. } => circuit.add(Capacitor {
                name,
                nodes,
                value: *farads,
                ic: None,
            }),
            Element::Inductor { henries, .. } => circuit.add(Inductor {
                name,
                nodes,
                value: *henries,
                ic: None,
            }),
            Element::VoltageSource { volts, .. } => {
                let (dc, wave) = drive(*volts);
                circuit.add(Vsource {
                    name,
                    nodes,
                    dc,
                    wave,
                    ac: None,
                    distof1: None,
                    distof2: None,
                    port: None,
                })
            }
            Element::CurrentSource { amps, .. } => {
                let (dc, wave) = drive(*amps);
                circuit.add(Isource {
                    name,
                    nodes,
                    dc,
                    wave,
                    ac: None,
                    distof1: None,
                    distof2: None,
                })
            }
        }
        .map_err(failed)?;
    }
    Ok(circuit)
}

/// A waveform as the engine's DC value and time function.
///
/// # Rules
/// - The engine reads a zero pulse time as "use the default", so a zero becomes `edge`.
fn engine_wave(wave: &SourceWave, edge: f64) -> (Option<f64>, Option<Wave>) {
    let wave = match wave {
        SourceWave::Dc(level) => return (Some(*level), None),
        SourceWave::Step { before, after, at } => Wave::Pwl(vec![*at, *before, *at + edge, *after]),
        SourceWave::Pulse(p) => Wave::Pulse(vec![
            p.v1,
            p.v2,
            p.delay,
            p.rise.max(edge),
            p.fall.max(edge),
            p.width.max(edge),
            p.period,
        ]),
        SourceWave::Sine(s) => Wave::Sin(vec![s.offset, s.amplitude, s.hertz, s.delay]),
        SourceWave::Pwl(p) => Wave::Pwl(p.points().iter().flat_map(|(t, v)| [*t, *v]).collect()),
    };
    (None, Some(wave))
}

/// How much shorter than [`CANCEL_CHECK_STEPS`] steps a slice is, in steps. The engine splits its
/// last step in two when a pause is a whole step away; a pause just short of it costs no step.
const SLICE_TRIM: f64 = 1e-3;

/// A transient of the dune engine.
struct Run {
    session: TranSession,
    /// The engine's node names by node number.
    nodes: Vec<String>,
    /// Each source's name in the netlist and in the engine.
    sources: Vec<(String, String)>,
    /// Seconds run between two questions whether to stop.
    slice: f64,
    end_ps: u64,
    /// The latest time asked for.
    asked_ps: u64,
    points: Vec<Point>,
    /// Points accepted over the whole run, taken or not.
    stored: usize,
    too_long: bool,
    cancelled: bool,
}

/// Contract: crates/sim/src/simulator.rs
impl Transient for Run {
    fn time_ps(&self) -> u64 {
        (self.session.time() / PICO).round() as u64
    }

    fn advance_to_unless(
        &mut self,
        ps: u64,
        should_stop: &mut dyn FnMut() -> bool,
    ) -> Result<(), SimError> {
        if self.cancelled {
            return Err(SimError::Cancelled);
        }
        if self.too_long {
            return Err(SimError::TooLong);
        }
        if ps < self.asked_ps || ps > self.end_ps {
            return Err(SimError::Time {
                asked: ps,
                at: self.asked_ps,
                end: self.end_ps,
            });
        }
        let target = ps as f64 * PICO;
        loop {
            if should_stop() {
                self.cancelled = true;
                return Err(SimError::Cancelled);
            }
            let next = self.session.time() + self.slice;
            if next >= target {
                break;
            }
            self.advance_slice(next)?;
        }
        self.advance_slice(target)?;
        self.asked_ps = ps;
        Ok(())
    }

    fn cancel(&mut self) {
        self.cancelled = true;
    }

    fn set_source(&mut self, name: &str, level: f64) -> Result<(), SimError> {
        if self.cancelled {
            return Err(SimError::Cancelled);
        }
        if !level.is_finite() {
            return Err(SimError::Level(name.to_string()));
        }
        let engine = self
            .sources
            .iter()
            .find(|(ours, _)| ours == name)
            .map(|(_, engine)| engine.as_str())
            .ok_or_else(|| SimError::NotASource(name.to_string()))?;
        self.session.set_source(engine, level).map_err(failed)
    }

    fn node_volts(&self, node: usize) -> Option<f64> {
        self.session.voltage(self.nodes.get(node)?)
    }

    fn take_points(&mut self) -> Vec<Point> {
        std::mem::take(&mut self.points)
    }
}

impl Run {
    /// Runs the engine to `seconds` and keeps the points it accepted.
    fn advance_slice(&mut self, seconds: f64) -> Result<(), SimError> {
        self.session.advance_to(seconds).map_err(failed)?;
        let nets: Vec<&str> = self.nodes.iter().map(String::as_str).collect();
        let rows = self.session.take_points(&nets);
        self.stored = self.stored.saturating_add(rows.len());
        if self.stored > MAX_STEPS + 1 || self.stored.saturating_mul(self.nodes.len()) > MAX_SAMPLES
        {
            self.too_long = true;
            return Err(SimError::TooLong);
        }
        self.points
            .extend(rows.into_iter().map(|(seconds, node_volts)| Point {
                seconds,
                node_volts,
            }));
        Ok(())
    }
}
