//! Waveform reading and resampling, built in SIM-0-02.

use pcbcraft_sim::{MAX_SAMPLES, Waveform};

fn three() -> Result<Waveform, String> {
    Waveform::listed("v", "V", vec![0.0, 1e-3, 2e-3], vec![0.0, 1.0, 2.0])
}

fn near(got: f64, want: f64) -> Result<(), String> {
    if (got - want).abs() <= 1e-12 {
        Ok(())
    } else {
        Err(format!("got {got}, wanted {want}"))
    }
}

#[test]
fn wave_roundtrips_three_samples() -> Result<(), String> {
    let wave = three()?;
    for (t, v) in [(0.0, 0.0), (1e-3, 1.0), (2e-3, 2.0), (0.5e-3, 0.5)] {
        near(wave.value_at(t)?, v)?;
    }
    let again = wave.resample(0.0, 1e-3, 3)?;
    if again.values() != [0.0, 1.0, 2.0] || again.name() != "v" || again.unit() != "V" {
        return Err(format!("resampled to {again:?}"));
    }
    if wave.value_at(3e-3).is_ok() || wave.value_at(-1e-3).is_ok() {
        return Err("a time outside the record must be refused".to_string());
    }
    Ok(())
}

#[test]
fn wave_refuses_decreasing_time() -> Result<(), String> {
    let why = Waveform::listed("v", "V", vec![0.0, 2.0, 1.0], vec![0.0; 3])
        .err()
        .ok_or("decreasing time was accepted")?;
    if !why.contains("index 2") {
        return Err(why);
    }
    if three()?.resample(0.0, -1e-3, 2).is_ok() {
        return Err("a backwards resample was accepted".to_string());
    }
    Ok(())
}

#[test]
fn wave_refuses_nan() -> Result<(), String> {
    let why = Waveform::listed("v", "V", vec![0.0, 1.0], vec![0.0, f64::NAN])
        .err()
        .ok_or("NaN was accepted")?;
    if !why.contains("index 1") {
        return Err(why);
    }
    if three()?.value_at(f64::NAN).is_ok() {
        return Err("a NaN time was accepted".to_string());
    }
    Ok(())
}

#[test]
fn wave_resamples_a_large_listed_waveform() -> Result<(), String> {
    const N: usize = 262_144;
    const OUT: usize = 65_536;
    let times: Vec<f64> = (0..N).map(|i| i as f64 * 1e-6).collect();
    let values: Vec<f64> = times.clone();
    let wave = Waveform::listed("v", "V", times, values)?;
    let out = wave.resample(0.0, 1e-6, OUT)?;
    if out.values().len() != OUT {
        return Err(format!(
            "expected {OUT} samples, got {}",
            out.values().len()
        ));
    }
    near(out.value_at(0.0)?, 0.0)?;
    let end_t = (OUT - 1) as f64 * 1e-6;
    near(out.value_at(end_t)?, end_t)?;
    Ok(())
}

#[test]
fn wave_refuses_over_bound() -> Result<(), String> {
    let mut wave = Waveform::uniform("v", "V", 0.0, 1.0, vec![0.0; MAX_SAMPLES])?;
    let why = wave
        .push(0.0)
        .err()
        .ok_or("sample over the bound accepted")?;
    if !why.contains("4194304") {
        return Err(why);
    }
    if three()?.resample(0.0, 1e-12, MAX_SAMPLES + 1).is_ok() {
        return Err("a resample over the bound was accepted".to_string());
    }
    Ok(())
}
