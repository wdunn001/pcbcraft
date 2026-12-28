//! Lossy-line eye estimate: PRBS excitation, folded opening and a teaching mask.
//!
//! Context: signal integrity work (#414). Builds on `prbs_generate` and `eye_fold`
//! with stackup loss from `rlgc`. Official interface mask polygons wait for #655;
//! until then a rectangular teaching mask sizes the pass test.
//!
//! Local rules:
//! - Bit rate sets the unit interval and the `rlgc` frequency at half the rate.
//! - Channel length scales attenuation only; reflections and ISI are not modelled.
//! - Swing is peak single-ended volts before loss; loss shrinks excursion around
//!   the mid level and adds a small Gaussian spread from the estimate error budget.
//! - The teaching mask is an axis-aligned rectangle in UI by volts, not a copy of
//!   any compliance template.
//!
//! # Dependencies
//! - crates/calc/src/prbs.rs (`prbs_generate`, `eye_fold`)
//! - crates/calc/src/impedance.rs (`rlgc`, `Rlgc`)
//! - crates/calc/src/lib.rs (`Error`, `finite`, `int_num`, `num`)
//!
//! # Do not
//! - Ship copyrighted mask template points; use `usb_high_speed_teaching_mask` only.
//! - Claim compliance with a standard; say teaching mask until #655 lands.

use crate::impedance::{Rlgc, rlgc};
use crate::prbs::{EyeFoldInput, PrbsGenerateInput, eye_fold, prbs_generate};
use crate::{Error, finite, int_num, num};

/// Most voltage bins in the density grid.
pub const MAX_VOLT_BINS: usize = 128;

/// Most phase bins (one UI).
pub const MAX_PHASE_BINS: usize = 256;

/// NRZ edge length in samples at each boundary, 2 to 16.
pub const MIN_EDGE_SAMPLES: usize = 2;

/// Input for `eye_estimate`.
#[derive(Debug, Clone, PartialEq)]
pub struct EyeEstimateInput {
    /// PRBS register length: 7, 15, 23 or 31.
    pub prbs_order: u8,
    /// Data rate in bits per second, 1e6 to 10e9.
    pub bit_rate_hz: f64,
    /// Trace length in millimetres, 1 to 2000.
    pub channel_length_mm: f64,
    /// Stackup used for loss; `frequency` is overwritten inside.
    pub trace: Rlgc,
    /// High level in volts before loss, 0.01 to 2.
    pub v_high: f64,
    /// Low level in volts before loss, -2 to -0.01.
    pub v_low: f64,
    /// Samples per unit interval, 8 to 128.
    pub samples_per_ui: usize,
    /// Unit intervals to simulate, 8 to 256.
    pub intervals: usize,
}

/// A rectangular teaching mask in UI and volts.
#[derive(Debug, Clone, PartialEq)]
pub struct EyeMask {
    /// Minimum eye width as a fraction of one UI.
    pub width_min_ui: f64,
    /// Minimum eye height in volts at the centre phase.
    pub height_min_v: f64,
    /// Centre phase where height is checked, as a fraction of one UI.
    pub phase_center: f64,
    /// Plain sentence naming the mask source.
    pub method: &'static str,
}

/// One cell of the folded density plot.
#[derive(Debug, Clone, PartialEq)]
pub struct EyeDensity {
    /// Phase bins across one UI.
    pub phases: usize,
    /// Voltage bins.
    pub volts: usize,
    /// Low edge of the voltage axis in volts.
    pub v_min: f64,
    /// High edge of the voltage axis in volts.
    pub v_max: f64,
    /// Hit counts, row-major `phase + volt * phases`.
    pub hits: Vec<u32>,
}

/// Output of `eye_estimate`.
#[derive(Debug, Clone, PartialEq)]
pub struct EyeEstimateOutput {
    /// Folded eye height in volts.
    pub eye_height_v: f64,
    /// Folded eye width as a fraction of one UI.
    pub eye_width_ui: f64,
    /// Decision threshold in volts.
    pub threshold_v: f64,
    /// Attenuation factor applied to swing from line loss.
    pub loss_scale: f64,
    /// Loss in decibels over the channel length.
    pub loss_db: f64,
    /// Mask used for pass or fail.
    pub mask: EyeMask,
    /// True when both openings meet the mask.
    pub passed: bool,
    /// `Pass` or `Fail` for screens.
    pub status_label: &'static str,
    /// How the waveform was produced.
    pub method_text: &'static str,
    /// What the estimate leaves out.
    pub uncertainty_text: &'static str,
    /// Density grid for drawing.
    pub density: EyeDensity,
}

/// Teaching mask sized for USB high speed before official polygons land in #655.
pub fn usb_high_speed_teaching_mask(full_swing_v: f64) -> Result<EyeMask, Error> {
    let swing = num("swing", full_swing_v, 0.05, 2.0)?;
    Ok(EyeMask {
        width_min_ui: 0.55,
        height_min_v: finite("height_min_v", swing * 0.35)?,
        phase_center: 0.5,
        method: "Teaching mask: rectangular opening for USB high speed practice, not a compliance template.",
    })
}

fn edge_samples(spu: usize) -> usize {
    (spu / 4).clamp(MIN_EDGE_SAMPLES, 16)
}

/// NRZ waveform with straight edges across each interval boundary.
fn nrz_waveform(levels: &[f64], spu: usize) -> Vec<f64> {
    let edge = edge_samples(spu);
    let mut out: Vec<f64> = levels
        .iter()
        .flat_map(|&level| std::iter::repeat_n(level, spu))
        .collect();
    for k in 1..levels.len() {
        let (from, to) = (levels[k - 1], levels[k]);
        if (from - to).abs() < 1e-15 {
            continue;
        }
        let b = k * spu;
        for j in 1..=edge {
            let frac = j as f64 / (edge as f64 + 1.0);
            let idx = b - edge + j - 1;
            if idx < out.len() {
                out[idx] = from + (to - from) * frac;
            }
        }
    }
    out
}

fn fold_density(
    wave: &[f64],
    spu: usize,
    phases: usize,
    volts: usize,
) -> Result<EyeDensity, Error> {
    let phases = int_num("phases", phases as i64, 8, MAX_PHASE_BINS as i64)? as usize;
    let volts = int_num("volts", volts as i64, 8, MAX_VOLT_BINS as i64)? as usize;
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for &v in wave {
        let v = num("sample", v, -10.0, 10.0)?;
        lo = lo.min(v);
        hi = hi.max(v);
    }
    let margin = (hi - lo) * 0.08 + 0.01;
    let v_min = lo - margin;
    let v_max = hi + margin;
    let mut hits = vec![0u32; phases * volts];
    let intervals = wave.len() / spu;
    for (i, &v) in wave.iter().enumerate() {
        let phase = ((i % spu) as f64 / spu as f64 * phases as f64).floor() as usize;
        let phase = phase.min(phases.saturating_sub(1));
        let row = if v_max > v_min {
            ((v - v_min) / (v_max - v_min) * volts as f64).floor() as usize
        } else {
            0
        };
        let row = row.min(volts.saturating_sub(1));
        let idx = phase + row * phases;
        if let Some(cell) = hits.get_mut(idx) {
            *cell = cell.saturating_add(1);
        }
    }
    let _ = intervals;
    Ok(EyeDensity {
        phases,
        volts,
        v_min,
        v_max,
        hits,
    })
}

fn apply_loss(wave: &mut [f64], threshold: f64, scale: f64, spread_v: f64) {
    let mut seed = 1u64;
    for v in wave.iter_mut() {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        let unit = (seed >> 33) as f64 / (1u64 << 31) as f64;
        let noise = (unit - 0.5) * 2.0 * spread_v;
        *v = threshold + (*v - threshold) * scale + noise;
    }
}

/// Estimate the eye of a serial data signal after a lossy microstrip using PRBS excitation.
pub fn eye_estimate(input: &EyeEstimateInput) -> Result<EyeEstimateOutput, Error> {
    let rate = num("bit_rate_hz", input.bit_rate_hz, 1.0e6, 10.0e9)?;
    let length_mm = num("channel_length_mm", input.channel_length_mm, 1.0, 2000.0)?;
    let v_high = num("v_high", input.v_high, 0.01, 2.0)?;
    let v_low = num("v_low", input.v_low, -2.0, -0.01)?;
    let spu = int_num("samples_per_ui", input.samples_per_ui as i64, 8, 128)? as usize;
    let intervals = int_num("intervals", input.intervals as i64, 8, 256)? as usize;
    if v_high <= v_low {
        return Err(Error::Invalid("v_high must be above v_low".to_string()));
    }
    let bit_count = intervals.saturating_mul(2).max(intervals + 8);
    let bits = prbs_generate(&PrbsGenerateInput {
        order: input.prbs_order,
        count: bit_count,
        seed: None,
    })?
    .bits;
    let mut levels: Vec<f64> = bits
        .iter()
        .map(|&b| if b == 1 { v_high } else { v_low })
        .collect();
    if levels.len() < intervals {
        return Err(Error::Invalid(
            "PRBS run produced too few bits for the requested intervals".to_string(),
        ));
    }
    levels.truncate(intervals);
    let mut trace = input.trace;
    trace.frequency = rate / 2.0;
    let rlgc_out = rlgc(trace)?;
    let loss_db = finite("loss_db", rlgc_out.loss_db_per_m * (length_mm * 1.0e-3))?;
    let loss_scale = finite("loss_scale", 10f64.powf(-loss_db / 20.0))?;
    let threshold = (v_high + v_low) / 2.0;
    let swing = v_high - v_low;
    let spread_v = finite("spread_v", (1.0 - loss_scale) * swing * 0.12)?;
    let mut wave = nrz_waveform(&levels, spu);
    apply_loss(&mut wave, threshold, loss_scale, spread_v);
    let fold = eye_fold(&EyeFoldInput {
        waveform: wave.clone(),
        samples_per_ui: spu,
    })?;
    // Sized from the transmitted swing: a limit must not shrink with the signal.
    let mask = usb_high_speed_teaching_mask(swing)?;
    let passed = fold.eye_height >= mask.height_min_v && fold.eye_width_ui >= mask.width_min_ui;
    let status_label = if passed { "Pass" } else { "Fail" };
    let density = fold_density(&wave, spu, spu, 48)?;
    Ok(EyeEstimateOutput {
        eye_height_v: fold.eye_height,
        eye_width_ui: fold.eye_width_ui,
        threshold_v: fold.threshold,
        loss_scale,
        loss_db,
        mask,
        passed,
        status_label,
        method_text: "Lossy microstrip estimate: PRBS excitation, Hammerstad-Jensen RLGC loss at half the bit rate, folded opening.",
        uncertainty_text: "No reflections, no dispersion, teaching mask only; margin is optimistic versus a field solve.",
        density,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::impedance::Rlgc;

    fn usb_input(length_mm: f64) -> EyeEstimateInput {
        EyeEstimateInput {
            prbs_order: 7,
            bit_rate_hz: 480.0e6,
            channel_length_mm: length_mm,
            trace: Rlgc {
                width: 0.2,
                height: 1.6,
                er: 4.5,
                df: 0.02,
                copper_weight: 1.0,
                frequency: 0.0,
            },
            v_high: 0.2,
            v_low: -0.2,
            samples_per_ui: 32,
            intervals: 32,
        }
    }

    #[test]
    fn eye_diagram_computes_height_and_width() -> Result<(), Error> {
        let out = eye_estimate(&usb_input(50.0))?;
        // The line only loses signal, so the opening stays inside the 0.4 V swing.
        assert!(
            out.eye_height_v > 0.0 && out.eye_height_v < 0.4,
            "height {}",
            out.eye_height_v
        );
        assert!(
            out.eye_width_ui > 0.0 && out.eye_width_ui <= 1.0,
            "width {}",
            out.eye_width_ui
        );
        assert!(out.loss_db > 0.0, "loss {}", out.loss_db);
        assert_eq!(
            out.density.hits.len(),
            out.density.phases * out.density.volts
        );
        // Every simulated sample lands in one cell.
        let samples: u32 = out.density.hits.iter().sum();
        assert_eq!(samples, 32 * 32);
        Ok(())
    }

    #[test]
    fn eye_pass_fail_with_uncertainty_text() -> Result<(), Error> {
        let short = eye_estimate(&usb_input(30.0))?;
        let mut lossy = usb_input(2000.0);
        lossy.bit_rate_hz = 10.0e9;
        let long = eye_estimate(&lossy)?;
        assert!(!short.uncertainty_text.is_empty());
        assert!(short.eye_height_v > long.eye_height_v);
        assert_eq!(short.mask.height_min_v, long.mask.height_min_v);
        assert!(short.passed, "height {}", short.eye_height_v);
        assert!(!long.passed, "height {}", long.eye_height_v);
        assert_eq!(short.status_label, "Pass");
        assert_eq!(long.status_label, "Fail");
        Ok(())
    }

    #[test]
    fn a_long_channel_shrinks_the_opening_versus_a_short_one() -> Result<(), Error> {
        let short = eye_estimate(&usb_input(10.0))?;
        let long = eye_estimate(&usb_input(2000.0))?;
        assert!(short.eye_height_v > long.eye_height_v);
        Ok(())
    }
}
