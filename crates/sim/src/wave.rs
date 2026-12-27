//! Sampled waveforms: the one sample container the scope, decoders and export share.
//!
//! # Rules
//! - Times are `f64` seconds. Values are `f64` in the unit the waveform names.
//! - A uniform series stores a start and a step; a listed series stores every time.
//! - Samples are finite and time never decreases; one series holds at most `MAX_SAMPLES`.
//!
//! # Dependencies
//! - docs/adr-0002-transient-simulation.md
//!
//! # Do not
//! - Do not invent samples outside the recorded time span.

/// Most samples one waveform, or one whole [`WaveSet`], may hold.
pub const MAX_SAMPLES: usize = 4_194_304;
/// Most waveforms one [`WaveSet`] may hold: every node and every element.
pub const MAX_WAVES: usize = crate::net::MAX_NODES + crate::net::MAX_ELEMENTS;

/// Where the samples of a waveform sit in time.
#[derive(Clone, Debug, PartialEq)]
pub enum Times {
    /// Sample `k` is at `start + k * step`.
    Uniform {
        /// Time of the first sample in seconds.
        start: f64,
        /// Seconds between samples, above zero.
        step: f64,
    },
    /// One stored time per sample, never decreasing.
    Listed(Vec<f64>),
}

/// A named series of samples in one unit.
#[derive(Clone, Debug, PartialEq)]
pub struct Waveform {
    name: String,
    unit: String,
    times: Times,
    values: Vec<f64>,
}

fn over_bound(name: &str) -> String {
    format!("waveform {name} would hold more than {MAX_SAMPLES} samples (MAX_SAMPLES)")
}

fn check_value(name: &str, index: usize, value: f64) -> Result<(), String> {
    if value.is_finite() {
        Ok(())
    } else {
        Err(format!(
            "waveform {name} has a value that is not a finite number at index {index}"
        ))
    }
}

/// Refuses a time that is not finite or is earlier than the one before it.
fn check_time(name: &str, index: usize, time: f64, before: Option<f64>) -> Result<(), String> {
    if !time.is_finite() {
        return Err(format!(
            "waveform {name} has a time that is not a finite number at index {index}"
        ));
    }
    if before.is_some_and(|t| time < t) {
        return Err(format!(
            "waveform {name} goes back in time at index {index}"
        ));
    }
    Ok(())
}

impl Waveform {
    /// Makes a uniform series whose first sample is at `start`.
    ///
    /// # Rules
    /// - Refuses a step that is not above zero, non finite numbers and over `MAX_SAMPLES` values.
    pub fn uniform(
        name: &str,
        unit: &str,
        start: f64,
        step: f64,
        values: Vec<f64>,
    ) -> Result<Self, String> {
        if !start.is_finite() || !step.is_finite() || step <= 0.0 {
            return Err(format!(
                "waveform {name} needs a finite start and a step above zero"
            ));
        }
        if values.len() > MAX_SAMPLES {
            return Err(over_bound(name));
        }
        for (i, v) in values.iter().enumerate() {
            check_value(name, i, *v)?;
        }
        Ok(Self {
            name: name.to_string(),
            unit: unit.to_string(),
            times: Times::Uniform { start, step },
            values,
        })
    }

    /// Makes a series with one stored time per value.
    ///
    /// # Rules
    /// - Refuses unequal lengths, non finite numbers, decreasing time and over `MAX_SAMPLES` values.
    pub fn listed(
        name: &str,
        unit: &str,
        times: Vec<f64>,
        values: Vec<f64>,
    ) -> Result<Self, String> {
        if times.len() != values.len() {
            return Err(format!(
                "waveform {name} has {} times and {} values",
                times.len(),
                values.len()
            ));
        }
        if values.len() > MAX_SAMPLES {
            return Err(over_bound(name));
        }
        let mut before = None;
        for (i, (t, v)) in times.iter().zip(&values).enumerate() {
            check_time(name, i, *t, before)?;
            check_value(name, i, *v)?;
            before = Some(*t);
        }
        Ok(Self {
            name: name.to_string(),
            unit: unit.to_string(),
            times: Times::Listed(times),
            values,
        })
    }

    /// Appends the next sample of a uniform series.
    pub fn push(&mut self, value: f64) -> Result<(), String> {
        if !matches!(self.times, Times::Uniform { .. }) {
            return Err(format!(
                "waveform {} needs a time for each value",
                self.name
            ));
        }
        if self.values.len() >= MAX_SAMPLES {
            return Err(over_bound(&self.name));
        }
        check_value(&self.name, self.values.len(), value)?;
        self.values.push(value);
        Ok(())
    }

    /// Appends one timed sample to a listed series.
    pub fn push_at(&mut self, time: f64, value: f64) -> Result<(), String> {
        let index = self.values.len();
        let Times::Listed(times) = &mut self.times else {
            return Err(format!(
                "waveform {} is uniform and takes no times",
                self.name
            ));
        };
        if index >= MAX_SAMPLES {
            return Err(over_bound(&self.name));
        }
        check_time(&self.name, index, time, times.last().copied())?;
        check_value(&self.name, index, value)?;
        times.push(time);
        self.values.push(value);
        Ok(())
    }

    /// The waveform's name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The unit of the values, such as `V` or `A`.
    pub fn unit(&self) -> &str {
        &self.unit
    }

    /// How the samples are placed in time.
    pub fn times(&self) -> &Times {
        &self.times
    }

    /// The samples in time order.
    pub fn values(&self) -> &[f64] {
        &self.values
    }

    /// The time of sample `index`, or `None` past the end.
    pub fn time(&self, index: usize) -> Option<f64> {
        if index >= self.values.len() {
            return None;
        }
        match &self.times {
            Times::Uniform { start, step } => Some(start + index as f64 * step),
            Times::Listed(times) => times.get(index).copied(),
        }
    }

    /// The value at time `t`, linear between the two samples around it.
    ///
    /// # Rules
    /// - A time on a sample returns that sample; where two samples share a time, the later one.
    /// - A time before the first or after the last sample is an error. A miss of at most
    ///   1e-9 of the whole span counts as the end sample, so rounding cannot refuse an end.
    /// - An empty waveform is an error.
    pub fn value_at(&self, t: f64) -> Result<f64, String> {
        let _ = (self, t);
        Err("not built yet: SIM-0-02 (#473)".to_string())
    }

    /// A uniform copy of `n` samples at `t0`, `t0 + dt` and so on, each read with
    /// [`Waveform::value_at`].
    ///
    /// # Rules
    /// - Keeps the name and unit.
    /// - Refuses `dt` not above zero, `n` over `MAX_SAMPLES` and any time `value_at` refuses.
    pub fn resample(&self, t0: f64, dt: f64, n: usize) -> Result<Waveform, String> {
        let _ = (self, t0, dt, n);
        Err("not built yet: SIM-0-02 (#473)".to_string())
    }
}

/// The waveforms of one run, in a fixed order, with unique names.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WaveSet {
    waves: Vec<Waveform>,
}

impl WaveSet {
    /// Adds a waveform.
    ///
    /// # Rules
    /// - Refuses a repeated name, over `MAX_WAVES` series and over `MAX_SAMPLES` samples in all.
    pub fn push(&mut self, wave: Waveform) -> Result<(), String> {
        if self.waves.len() >= MAX_WAVES {
            return Err(format!("a run holds at most {MAX_WAVES} waveforms"));
        }
        if self.get(wave.name()).is_some() {
            return Err(format!("there are two waveforms named {}", wave.name()));
        }
        let held: usize = self.waves.iter().map(|w| w.values.len()).sum();
        if held + wave.values.len() > MAX_SAMPLES {
            return Err(format!(
                "a run holds at most {MAX_SAMPLES} samples (MAX_SAMPLES)"
            ));
        }
        self.waves.push(wave);
        Ok(())
    }

    /// The waveforms in the order they were added.
    pub fn waves(&self) -> &[Waveform] {
        &self.waves
    }

    /// The waveform called `name`.
    pub fn get(&self, name: &str) -> Option<&Waveform> {
        self.waves.iter().find(|w| w.name == name)
    }
}
