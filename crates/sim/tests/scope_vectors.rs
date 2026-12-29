//! Recomputes the second method behind every row of `fixtures/scope_vectors.txt`.
//! This keeps the frame vectors independent from future implementations.

use std::collections::BTreeMap;
use std::f64::consts::PI;

const FIXTURE: &str = include_str!("fixtures/scope_vectors.txt");

fn square_wave(level: f64, duty: f64, count: usize) -> Vec<f64> {
    let high = ((count as f64) * duty).round() as usize;
    (0..count)
        .map(|k| if k < high { level } else { 0.0 })
        .collect()
}

fn mean(values: &[f64]) -> f64 {
    values.iter().sum::<f64>() / values.len() as f64
}

fn rms(values: &[f64]) -> f64 {
    (values.iter().map(|v| v * v).sum::<f64>() / values.len() as f64).sqrt()
}

fn rise_time_rc_tau() -> f64 {
    let tau = 1.0;
    let value_at = |t: f64| 1.0 - (-t / tau).exp();
    let mut t10 = None;
    let mut t90 = None;
    let step = 1e-4;
    let mut t = 0.0;
    while t <= 10.0 * tau {
        let v0 = value_at(t);
        let v1 = value_at(t + step);
        if t10.is_none() && v0 <= 0.1 && v1 >= 0.1 {
            let frac = (0.1 - v0) / (v1 - v0);
            t10 = Some(t + frac * step);
        }
        if t90.is_none() && v0 <= 0.9 && v1 >= 0.9 {
            let frac = (0.9 - v0) / (v1 - v0);
            t90 = Some(t + frac * step);
        }
        if t10.is_some() && t90.is_some() {
            break;
        }
        t += step;
    }
    t90.unwrap_or(0.0) - t10.unwrap_or(0.0)
}

fn rising_zero_crossings_1khz() -> Result<[f64; 3], String> {
    let frequency_hz = 1_000.0;
    let sample_rate_hz = 250_000.0;
    let dt = 1.0 / sample_rate_hz;
    let mut hits = Vec::new();
    let duration_s = 0.0032;
    let mut t = 0.0;
    let mut prev = (2.0 * PI * frequency_hz * t).sin();
    while t <= duration_s && hits.len() < 3 {
        let next_t = t + dt;
        let next = (2.0 * PI * frequency_hz * next_t).sin();
        if prev <= 0.0 && next > 0.0 {
            let frac = (0.0 - prev) / (next - prev);
            hits.push(t + frac * dt);
        }
        t = next_t;
        prev = next;
    }
    if hits.len() != 3 {
        return Err(format!("found {} trigger hits, wanted 3", hits.len()));
    }
    let expected = [0.0, 1e-3, 2e-3];
    let max_error = hits
        .iter()
        .zip(expected)
        .map(|(got, want)| (got - want).abs())
        .fold(0.0, f64::max);
    if max_error > 1e-6 {
        return Err(format!("trigger interpolation error is {max_error}"));
    }
    Ok([hits[0], hits[1], hits[2]])
}

fn dft_real(samples: &[f64]) -> Vec<(f64, f64)> {
    let n = samples.len() as f64;
    (0..samples.len())
        .map(|k| {
            let mut re = 0.0;
            let mut im = 0.0;
            for (index, sample) in samples.iter().enumerate() {
                let angle = 2.0 * PI * k as f64 * index as f64 / n;
                re += sample * angle.cos();
                im -= sample * angle.sin();
            }
            (re, im)
        })
        .collect()
}

fn radix2_fft_real(samples: &[f64]) -> Result<Vec<(f64, f64)>, String> {
    let n = samples.len();
    if n == 0 || (n & (n - 1)) != 0 {
        return Err("fft length must be a non-zero power of two".to_string());
    }
    if n == 1 {
        return Ok(vec![(samples[0], 0.0)]);
    }
    let even = radix2_fft_real(&samples.iter().step_by(2).copied().collect::<Vec<_>>())?;
    let odd = radix2_fft_real(
        &samples
            .iter()
            .skip(1)
            .step_by(2)
            .copied()
            .collect::<Vec<_>>(),
    )?;
    let mut out = vec![(0.0, 0.0); n];
    for k in 0..(n / 2) {
        let angle = -2.0 * PI * k as f64 / n as f64;
        let twiddle = (angle.cos(), angle.sin());
        let (or, oi) = odd[k];
        let odd_twiddled = (
            twiddle.0 * or - twiddle.1 * oi,
            twiddle.1 * or + twiddle.0 * oi,
        );
        let (er, ei) = even[k];
        out[k] = (er + odd_twiddled.0, ei + odd_twiddled.1);
        out[k + n / 2] = (er - odd_twiddled.0, ei - odd_twiddled.1);
    }
    Ok(out)
}

fn fft_cross_check() -> Result<(), String> {
    let n = 64usize;
    let k = 5.0;
    let samples: Vec<f64> = (0..n)
        .map(|index| (2.0 * PI * k * index as f64 / n as f64).sin())
        .collect();
    let direct = dft_real(&samples);
    let fast = radix2_fft_real(&samples)?;
    let max_error = direct
        .iter()
        .zip(&fast)
        .map(|((dr, di), (fr, fi))| ((dr - fr).powi(2) + (di - fi).powi(2)).sqrt())
        .fold(0.0, f64::max);
    if max_error > 1e-9 {
        return Err(format!("FFT cross-check error is {max_error}"));
    }
    Ok(())
}

fn window_coeffs(kind: &str, points: usize) -> Result<Vec<f64>, String> {
    let denom = (points - 1) as f64;
    Ok(match kind {
        "hann" => (0..points)
            .map(|n| 0.5 * (1.0 - (2.0 * PI * n as f64 / denom).cos()))
            .collect(),
        "hamming" => (0..points)
            .map(|n| 0.54 - 0.46 * (2.0 * PI * n as f64 / denom).cos())
            .collect(),
        "blackman" => (0..points)
            .map(|n| {
                0.42 - 0.5 * (2.0 * PI * n as f64 / denom).cos()
                    + 0.08 * (4.0 * PI * n as f64 / denom).cos()
            })
            .collect(),
        _ => return Err(format!("unknown window {kind}")),
    })
}

fn window_gain(kind: &str) -> Result<(f64, f64), String> {
    let coeffs = window_coeffs(kind, 4096)?;
    let n = coeffs.len() as f64;
    let sum = coeffs.iter().sum::<f64>();
    let coherent_gain = sum / n;
    let enbw_bins = n * coeffs.iter().map(|v| v * v).sum::<f64>() / (sum * sum);
    Ok((coherent_gain, enbw_bins))
}

fn second_method(name: &str) -> Result<f64, String> {
    Ok(match name {
        "vertical_divisions_500mv_1p5v" => (1.5 + 0.0) / 0.5,
        "math_diff_3p5_1p5" => 3.5 - 1.5,
        "square_vpp_3p3" => {
            let s = square_wave(3.3, 0.5, 1000);
            s.iter().copied().fold(f64::NEG_INFINITY, f64::max)
                - s.iter().copied().fold(f64::INFINITY, f64::min)
        }
        "square_mean_3p3_50" => mean(&square_wave(3.3, 0.5, 1000)),
        "square_rms_3p3_50" => rms(&square_wave(3.3, 0.5, 1000)),
        "sine_rms_1v_peak" => {
            let samples: Vec<f64> = (0..100_000)
                .map(|n| (2.0 * PI * n as f64 / 100_000.0).sin())
                .collect();
            rms(&samples)
        }
        "sine_vpp_1v_peak" => 2.0,
        "rise_time_rc_ln9_tau" => rise_time_rc_tau(),
        "trigger_edge_1khz_t0" => rising_zero_crossings_1khz()?[0],
        "trigger_edge_1khz_t1" => rising_zero_crossings_1khz()?[1],
        "trigger_edge_1khz_t2" => rising_zero_crossings_1khz()?[2],
        "fft_df_1024_1mhz" => 1_000_000.0 / 1024.0,
        "fft_bin_gain_center" => {
            fft_cross_check()?;
            let n = 1024usize;
            let k = 37.0;
            let samples: Vec<f64> = (0..n)
                .map(|index| (2.0 * PI * k * index as f64 / n as f64).sin())
                .collect();
            let spectrum = radix2_fft_real(&samples)?;
            let (re, im) = spectrum[k as usize];
            (re * re + im * im).sqrt()
        }
        "hann_cg" => window_gain("hann")?.0,
        "hann_enbw" => window_gain("hann")?.1,
        "hamming_cg" => window_gain("hamming")?.0,
        "hamming_enbw" => window_gain("hamming")?.1,
        "blackman_cg" => window_gain("blackman")?.0,
        "blackman_enbw" => window_gain("blackman")?.1,
        "dbv_1v_peak" => 20.0 * 1.0f64.log10(),
        "dbv_0p1v_peak" => 20.0 * (0.1f64 / 1.0).log10(),
        other => return Err(format!("no second method for {other}")),
    })
}

fn rows() -> Result<BTreeMap<String, [f64; 3]>, String> {
    let mut rows = BTreeMap::new();
    for line in FIXTURE.lines() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split('|').map(str::trim).collect();
        let [name, planner, second, tolerance] = parts.as_slice() else {
            return Err(format!("bad row: {line}"));
        };
        let number = |text: &str| text.parse::<f64>().map_err(|e| format!("{line}: {e}"));
        rows.insert(
            (*name).to_string(),
            [number(planner)?, number(second)?, number(tolerance)?],
        );
    }
    Ok(rows)
}

#[test]
fn every_scope_reference_value_agrees_with_its_second_method() -> Result<(), String> {
    let rows = rows()?;
    if rows.len() != 21 {
        return Err(format!("the fixture has {} rows, wanted 21", rows.len()));
    }
    for (name, [planner, recorded, tolerance]) in rows {
        let computed = second_method(&name)?;
        if (computed - recorded).abs() > 1e-9 * recorded.abs().max(1.0) {
            return Err(format!("{name}: recorded {recorded}, computed {computed}"));
        }
        if (planner - recorded).abs() > tolerance {
            return Err(format!(
                "{name}: planner {planner} and second method {recorded} differ by more than {tolerance}"
            ));
        }
    }
    Ok(())
}
