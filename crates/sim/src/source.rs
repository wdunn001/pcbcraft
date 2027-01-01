//! Time varying stimulus for voltage and current sources.
//!
//! # Rules
//! - A source without a waveform keeps its DC value at every time.
//! - `Step` holds `before` up to and including `at`, so a step at time zero leaves the
//!   operating point at `before`.
//! - Every waveform is checked by [`SourceWave::validate`] before a netlist takes it.
//!
//! # Dependencies
//! - docs/adr-0002-transient-simulation.md
//! - crates/sim/src/value.rs
//!
//! # Do not
//! - Do not read a clock; time is the argument.

use crate::value::parse_value;

/// Most points a piecewise linear source may have.
pub const MAX_PWL_POINTS: usize = 256;
/// Most breakpoints one source may report for one run.
pub const MAX_BREAKPOINTS: usize = 100_000;
/// Longest source text [`SourceWave::parse`] reads, in bytes: 256 points of two numbers.
const MAX_TEXT: usize = 16_384;

/// Seconds used for a zero pulse rise or fall so evaluation matches explicit SPICE export.
pub const PULSE_ZERO_EDGE_S: f64 = 1e-12;

/// A trapezoidal pulse train between two levels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pulse {
    /// Resting level.
    pub v1: f64,
    /// Pulsed level.
    pub v2: f64,
    /// Seconds before the first rising edge starts.
    pub delay: f64,
    /// Seconds from `v1` to `v2`; zero uses [`PULSE_ZERO_EDGE_S`] in [`SourceWave::eval`].
    pub rise: f64,
    /// Seconds from `v2` back to `v1`; zero uses [`PULSE_ZERO_EDGE_S`] in [`SourceWave::eval`].
    pub fall: f64,
    /// Seconds held at `v2`.
    pub width: f64,
    /// Seconds from one rising edge to the next; zero makes a single pulse.
    pub period: f64,
}

/// `offset + amplitude * sin(2 pi hertz (t - delay))`, holding `offset` before `delay`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sine {
    /// Centre level.
    pub offset: f64,
    /// Peak distance from the centre.
    pub amplitude: f64,
    /// Cycles per second, above zero.
    pub hertz: f64,
    /// Seconds before the sine starts.
    pub delay: f64,
}

/// Piecewise linear points: linear between them, flat before the first and after the last.
#[derive(Clone, Debug, PartialEq)]
pub struct Pwl(Vec<(f64, f64)>);

impl Pwl {
    /// Makes a source from `(seconds, level)` points.
    ///
    /// # Rules
    /// - 1 to `MAX_PWL_POINTS` finite points; time strictly increases and is never negative.
    pub fn new(points: Vec<(f64, f64)>) -> Result<Self, String> {
        if points.is_empty() || points.len() > MAX_PWL_POINTS {
            return Err(format!(
                "a piecewise linear source needs 1 to {MAX_PWL_POINTS} points; {} were given",
                points.len()
            ));
        }
        let mut before = None;
        for (i, (t, v)) in points.iter().enumerate() {
            if !t.is_finite() || !v.is_finite() || *t < 0.0 {
                return Err(format!(
                    "piecewise linear point {i} needs a finite time from zero and a finite level"
                ));
            }
            if before.is_some_and(|b| *t <= b) {
                return Err(format!(
                    "piecewise linear point {i} is not later than the one before"
                ));
            }
            before = Some(*t);
        }
        Ok(Self(points))
    }

    /// The points in time order.
    pub fn points(&self) -> &[(f64, f64)] {
        &self.0
    }
}

/// What a source does over time.
#[derive(Clone, Debug, PartialEq)]
pub enum SourceWave {
    /// One level at every time.
    Dc(f64),
    /// `before` for `t <= at`, then `after`.
    Step {
        /// Level up to and including `at`.
        before: f64,
        /// Level after `at`.
        after: f64,
        /// Seconds at which the level changes.
        at: f64,
    },
    /// A pulse train.
    Pulse(Pulse),
    /// A sine.
    Sine(Sine),
    /// Piecewise linear points.
    Pwl(Pwl),
}

impl SourceWave {
    /// The level at time `t` in seconds.
    ///
    /// # Rules
    /// - `Pulse`: `v1` up to `delay`, then with `tau = t - delay` (modulo `period` when it is
    ///   above zero) a linear ramp over `rise` (or [`PULSE_ZERO_EDGE_S`] when `rise` is zero),
    ///   `v2` for `width`, a linear ramp over `fall`, then `v1`.
    /// - `Sine` and `Pwl`: as their types state.
    pub fn eval(&self, t: f64) -> Result<f64, String> {
        match self {
            SourceWave::Dc(v) => Ok(*v),
            SourceWave::Step { before, after, at } => Ok(if t <= *at { *before } else { *after }),
            SourceWave::Sine(s) => {
                if t < s.delay {
                    Ok(s.offset)
                } else {
                    let phase = 2.0 * std::f64::consts::PI * s.hertz * (t - s.delay);
                    Ok(s.offset + s.amplitude * phase.sin())
                }
            }
            SourceWave::Pulse(p) => {
                if t < p.delay {
                    return Ok(p.v1);
                }
                let rise = if p.rise == 0.0 {
                    PULSE_ZERO_EDGE_S
                } else {
                    p.rise
                };
                let fall = if p.fall == 0.0 {
                    PULSE_ZERO_EDGE_S
                } else {
                    p.fall
                };
                let mut tau = t - p.delay;
                if p.period > 0.0 {
                    tau -= (tau / p.period).floor() * p.period;
                }
                let edge = |start: f64, span: f64, v_start: f64, v_end: f64| -> f64 {
                    v_start + (v_end - v_start) * ((tau - start) / span)
                };
                if tau < rise {
                    Ok(edge(0.0, rise, p.v1, p.v2))
                } else if tau < rise + p.width {
                    Ok(p.v2)
                } else if tau < rise + p.width + fall {
                    Ok(edge(rise + p.width, fall, p.v2, p.v1))
                } else {
                    Ok(p.v1)
                }
            }
            SourceWave::Pwl(p) => {
                let pts = p.points();
                if pts.is_empty() {
                    return Err("a piecewise linear source has no points".to_string());
                }
                if t <= pts[0].0 {
                    return Ok(pts[0].1);
                }
                let last = pts.len() - 1;
                if t >= pts[last].0 {
                    return Ok(pts[last].1);
                }
                for w in pts.windows(2) {
                    let (t0, v0) = w[0];
                    let (t1, v1) = w[1];
                    if t >= t0 && t <= t1 {
                        let span = t1 - t0;
                        if span <= 0.0 {
                            return Ok(v1);
                        }
                        let u = (t - t0) / span;
                        return Ok(v0 + (v1 - v0) * u);
                    }
                }
                Err("could not locate a piecewise linear segment".to_string())
            }
        }
    }

    /// Refuses numbers that are not finite and timings that make no waveform.
    pub fn validate(&self) -> Result<(), String> {
        let finite = |list: &[f64]| list.iter().all(|v| v.is_finite());
        match self {
            SourceWave::Dc(v) if finite(&[*v]) => Ok(()),
            SourceWave::Step { before, after, at } if finite(&[*before, *after, *at]) => {
                if *at >= 0.0 {
                    Ok(())
                } else {
                    Err("a step time cannot be negative".to_string())
                }
            }
            SourceWave::Pulse(p)
                if finite(&[p.v1, p.v2, p.delay, p.rise, p.fall, p.width, p.period]) =>
            {
                if [p.delay, p.rise, p.fall, p.width, p.period]
                    .iter()
                    .any(|t| *t < 0.0)
                {
                    return Err("pulse times cannot be negative".to_string());
                }
                if p.period > 0.0 && p.rise + p.width + p.fall > p.period {
                    return Err("a pulse does not fit in its period".to_string());
                }
                Ok(())
            }
            SourceWave::Sine(s) if finite(&[s.offset, s.amplitude, s.hertz, s.delay]) => {
                if s.hertz > 0.0 && s.delay >= 0.0 {
                    Ok(())
                } else {
                    Err("a sine needs a frequency above zero and a delay from zero".to_string())
                }
            }
            SourceWave::Pwl(_) => Ok(()),
            _ => Err("a source waveform has a number that is not finite".to_string()),
        }
    }

    /// The times strictly between zero and `t_end` where the slope or level changes, in order.
    ///
    /// # Rules
    /// - Refuses a run that would have more than `MAX_BREAKPOINTS`.
    pub fn breakpoints(&self, t_end: f64) -> Result<Vec<f64>, String> {
        let too_many =
            || format!("a source has more than {MAX_BREAKPOINTS} corners in this run; shorten it");
        let mut times = Vec::new();
        match self {
            SourceWave::Dc(_) => {}
            SourceWave::Step { at, .. } => times.push(*at),
            SourceWave::Sine(s) => times.push(s.delay),
            SourceWave::Pwl(p) => times.extend(p.points().iter().map(|(t, _)| *t)),
            SourceWave::Pulse(p) => {
                let corners = [0.0, p.rise, p.rise + p.width, p.rise + p.width + p.fall];
                let cycles = if p.period > 0.0 {
                    ((t_end - p.delay).max(0.0) / p.period).floor() + 1.0
                } else {
                    1.0
                };
                if cycles * corners.len() as f64 > MAX_BREAKPOINTS as f64 {
                    return Err(too_many());
                }
                for k in 0..cycles as usize {
                    let start = p.delay + k as f64 * p.period;
                    times.extend(corners.iter().map(|c| start + c));
                }
            }
        }
        times.retain(|t| *t > 0.0 && *t < t_end);
        times.sort_by(f64::total_cmp);
        times.dedup();
        Ok(times)
    }

    /// The duration of the fastest sloped edge of a pulse or piecewise linear source.
    ///
    /// An ideal step or a jump has no duration and returns nothing.
    pub fn fastest_edge(&self) -> Option<f64> {
        match self {
            SourceWave::Pulse(p) => [p.rise, p.fall]
                .into_iter()
                .filter(|t| *t > 0.0)
                .min_by(f64::total_cmp),
            SourceWave::Pwl(p) => p
                .points()
                .windows(2)
                .filter(|w| w[0].1 != w[1].1)
                .map(|w| w[1].0 - w[0].0)
                .min_by(f64::total_cmp),
            SourceWave::Dc(_) | SourceWave::Step { .. } | SourceWave::Sine(_) => None,
        }
    }

    /// Reads the text of a part's `sim.wave` field.
    ///
    /// # Rules
    /// - Forms: `dc v`, `step before after at`, `pulse v1 v2 delay rise fall width period`,
    ///   `sine offset amplitude hertz [delay]`, `pwl t1 v1 t2 v2 ...`.
    /// - Numbers are component values (see `parse_value`) with an optional leading minus,
    ///   so `10n` is ten nanoseconds. The units `s` and `Hz` are not written.
    ///
    /// # Dependencies
    /// - crates/sim/src/value.rs
    pub fn parse(text: &str) -> Result<SourceWave, String> {
        let fail = |why: &str| format!("cannot read the source waveform \"{text}\": {why}");
        if text.len() > MAX_TEXT {
            return Err("cannot read a source waveform: it is too long".to_string());
        }
        let mut words = text.split_whitespace();
        let kind = words.next().unwrap_or_default().to_ascii_lowercase();
        let mut n = Vec::new();
        for word in words {
            let (sign, digits) = match word.strip_prefix('-') {
                Some(rest) => (-1.0, rest),
                None => (1.0, word),
            };
            n.push(sign * parse_value(digits).map_err(|e| fail(&e))?);
        }
        let wave = match (kind.as_str(), n.as_slice()) {
            ("dc", [v]) => SourceWave::Dc(*v),
            ("step", [before, after, at]) => SourceWave::Step {
                before: *before,
                after: *after,
                at: *at,
            },
            ("pulse", [v1, v2, delay, rise, fall, width, period]) => SourceWave::Pulse(Pulse {
                v1: *v1,
                v2: *v2,
                delay: *delay,
                rise: *rise,
                fall: *fall,
                width: *width,
                period: *period,
            }),
            ("sine", [offset, amplitude, hertz, rest @ ..]) if rest.len() <= 1 => {
                SourceWave::Sine(Sine {
                    offset: *offset,
                    amplitude: *amplitude,
                    hertz: *hertz,
                    delay: rest.first().copied().unwrap_or(0.0),
                })
            }
            ("pwl", pairs) if pairs.len().is_multiple_of(2) => {
                let times = pairs.iter().step_by(2).copied();
                let levels = pairs.iter().skip(1).step_by(2).copied();
                SourceWave::Pwl(Pwl::new(times.zip(levels).collect()).map_err(|e| fail(&e))?)
            }
            _ => {
                return Err(fail(
                    "write dc, step, pulse, sine or pwl followed by its numbers",
                ));
            }
        };
        wave.validate().map_err(|e| fail(&e))?;
        Ok(wave)
    }
}
