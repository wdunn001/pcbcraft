//! Waveform CSV, built in SIM-0-15.

use pcbcraft_io::{read_wave_csv, write_wave_csv};
use pcbcraft_sim::{MAX_SAMPLES, WaveSet, Waveform};
use std::fmt::Write;

/// Matches the writer: ten significant digits bound round-trip error below this factor.
const ROUNDTRIP_REL_EPS: f64 = 1e-9;

fn set(times: &[f64], volts: &[f64], amps: &[f64]) -> Result<WaveSet, String> {
    let mut waves = WaveSet::default();
    waves.push(Waveform::listed(
        "v(1)",
        "V",
        times.to_vec(),
        volts.to_vec(),
    )?)?;
    waves.push(Waveform::listed(
        "i(V1)",
        "A",
        times.to_vec(),
        amps.to_vec(),
    )?)?;
    Ok(waves)
}

fn assert_waves_match(want: &WaveSet, got: &WaveSet) -> Result<(), String> {
    if want.waves().len() != got.waves().len() {
        return Err(format!(
            "expected {} waveforms, got {}",
            want.waves().len(),
            got.waves().len()
        ));
    }
    for (before, after) in want.waves().iter().zip(got.waves()) {
        if before.name() != after.name() || before.unit() != after.unit() {
            return Err(format!(
                "{} ({}) came back as {} ({})",
                before.name(),
                before.unit(),
                after.name(),
                after.unit()
            ));
        }
        if after.values().len() != before.values().len() {
            return Err(format!("{} rows", after.values().len()));
        }
        for (k, (want_val, got_val)) in before.values().iter().zip(after.values()).enumerate() {
            let time = after.time(k).unwrap_or(f64::NAN);
            let want_time = before.time(k).unwrap_or(f64::NAN);
            if (got_val - want_val).abs() > ROUNDTRIP_REL_EPS * want_val.abs()
                || (time - want_time).abs() > ROUNDTRIP_REL_EPS * want_time.abs()
            {
                return Err(format!("row {k}: {time} {got_val}"));
            }
        }
    }
    Ok(())
}

#[test]
fn csv_golden_two_series() -> Result<(), String> {
    let waves = set(&[0.0, 1e-3], &[0.0, 5.0], &[0.0, -5e-3])?;
    assert_eq!(
        write_wave_csv(&waves)?,
        include_str!("fixtures/sim/two_waves.csv")
    );
    Ok(())
}

#[test]
fn csv_roundtrip_1000_rows() -> Result<(), String> {
    let times: Vec<f64> = (0..1000).map(|k| f64::from(k) * 1e-6).collect();
    let volts: Vec<f64> = times.iter().map(|t| (t * 1e4).sin() * 3.3).collect();
    let amps: Vec<f64> = volts.iter().map(|v| v / -7.0).collect();
    let waves = set(&times, &volts, &amps)?;
    let read = read_wave_csv(&write_wave_csv(&waves)?)?;
    if read.waves().len() != 2 {
        return Err("two series were written".to_string());
    }
    for (before, after) in waves.waves().iter().zip(read.waves()) {
        if before.name() != after.name() || before.unit() != after.unit() {
            return Err(format!("{} came back as {}", before.name(), after.name()));
        }
        if after.values().len() != 1000 {
            return Err(format!("{} rows", after.values().len()));
        }
        for (k, (want, got)) in before.values().iter().zip(after.values()).enumerate() {
            let time = after.time(k).unwrap_or(f64::NAN);
            let want_time = before.time(k).unwrap_or(f64::NAN);
            if (got - want).abs() > ROUNDTRIP_REL_EPS * want.abs()
                || (time - want_time).abs() > ROUNDTRIP_REL_EPS * want_time.abs()
            {
                return Err(format!("row {k}: {time} {got}"));
            }
        }
    }
    Ok(())
}

#[test]
fn crlf_line_endings_preserve_names_units_and_samples() -> Result<(), String> {
    let waves = set(&[0.0, 1e-3], &[0.0, 5.0], &[0.0, -5e-3])?;
    let lf = write_wave_csv(&waves)?;
    let crlf = lf.replace('\n', "\r\n");
    assert_waves_match(&waves, &read_wave_csv(&crlf)?)
}

#[test]
fn lone_cr_line_endings_preserve_names_units_and_samples() -> Result<(), String> {
    let waves = set(&[0.0, 1e-3], &[0.0, 5.0], &[0.0, -5e-3])?;
    let lf = write_wave_csv(&waves)?;
    let lone_cr = lf.replace('\n', "\r");
    assert_waves_match(&waves, &read_wave_csv(&lone_cr)?)
}

#[test]
fn round_trip_name_with_quote_and_line_break_is_unchanged() -> Result<(), String> {
    let name = "ch\"annel\nrow";
    let mut waves = WaveSet::default();
    waves.push(Waveform::listed(
        name,
        "V",
        vec![0.0, 1e-3],
        vec![0.0, 2.5],
    )?)?;
    let read = read_wave_csv(&write_wave_csv(&waves)?)?;
    let got = read.waves().first().ok_or("one waveform was written")?;
    if got.name() != name {
        return Err(format!("name came back as {}", got.name()));
    }
    Ok(())
}

#[test]
fn csv_roundtrip_empty_unit() -> Result<(), String> {
    let mut waves = WaveSet::default();
    waves.push(Waveform::listed("x", "", vec![0.0], vec![1.0])?)?;
    let text = write_wave_csv(&waves)?;
    let back = read_wave_csv(&text)?;
    let wave = back.waves().first().ok_or("one waveform was written")?;
    if wave.name() != "x" || !wave.unit().is_empty() {
        return Err(format!("{} ({})", wave.name(), wave.unit()));
    }
    Ok(())
}

#[test]
fn csv_roundtrip_unit_with_space_before_paren() -> Result<(), String> {
    let mut waves = WaveSet::default();
    waves.push(Waveform::listed(
        "sig",
        "V (RMS)",
        vec![0.0, 1.0],
        vec![0.0, 3.3],
    )?)?;
    let text = write_wave_csv(&waves)?;
    let back = read_wave_csv(&text)?;
    let wave = back.waves().first().ok_or("one waveform was written")?;
    if wave.unit() != "V (RMS)" {
        return Err(wave.unit().to_string());
    }
    Ok(())
}

#[test]
fn csv_roundtrip_name_with_space_before_paren() -> Result<(), String> {
    let mut waves = WaveSet::default();
    waves.push(Waveform::listed("foo (bar)", "V", vec![0.0], vec![1.0])?)?;
    let text = write_wave_csv(&waves)?;
    let back = read_wave_csv(&text)?;
    let wave = back.waves().first().ok_or("one waveform was written")?;
    if wave.name() != "foo (bar)" || wave.unit() != "V" {
        return Err(format!("{} ({})", wave.name(), wave.unit()));
    }
    Ok(())
}

#[test]
fn csv_roundtrip_unit_with_quote() -> Result<(), String> {
    let mut waves = WaveSet::default();
    waves.push(Waveform::listed("len", "in\"", vec![0.0], vec![1.0])?)?;
    let back = read_wave_csv(&write_wave_csv(&waves)?)?;
    let wave = back.waves().first().ok_or("one waveform was written")?;
    if wave.unit() != "in\"" {
        return Err(wave.unit().to_string());
    }
    Ok(())
}

#[test]
fn csv_reads_main_style_header_with_paren_in_name() -> Result<(), String> {
    let back = read_wave_csv("time (s),foo (bar) (V)\n0,1\n")?;
    let wave = back
        .waves()
        .first()
        .ok_or("one waveform was in the header")?;
    if wave.name() != "foo (bar)" || wave.unit() != "V" {
        return Err(format!("{} ({})", wave.name(), wave.unit()));
    }
    Ok(())
}

#[test]
fn csv_roundtrip_name_with_line_break() -> Result<(), String> {
    let mut waves = WaveSet::default();
    waves.push(Waveform::listed(
        "probe\nline",
        "V",
        vec![0.0, 1e-3],
        vec![0.0, 1.0],
    )?)?;
    let text = write_wave_csv(&waves)?;
    let read = read_wave_csv(&text)?;
    let got = read.waves().first().ok_or("one waveform was written")?;
    if got.name() != "probe\nline" || got.unit() != "V" {
        return Err(format!(
            "name {} ({}) came back as {} ({})",
            "probe\\nline",
            "V",
            got.name(),
            got.unit()
        ));
    }
    Ok(())
}

fn wave_csv_with_data_rows(rows: usize) -> Result<String, String> {
    let mut text = String::from("time (s),a (V)\n");
    text.reserve(rows.saturating_mul(34));
    for i in 0..rows {
        writeln!(&mut text, "{:.9e},1.000000000e0", (i as f64) * 1e-9)
            .map_err(|e| e.to_string())?;
    }
    Ok(text)
}

#[test]
fn more_than_max_samples_data_rows_is_refused_with_first_over_limit_row() -> Result<(), String> {
    let mut text = wave_csv_with_data_rows(MAX_SAMPLES)?;
    text.push('x');
    let why = read_wave_csv(&text)
        .err()
        .ok_or("too many rows were accepted")?;
    let want = format!("row {}: at most {MAX_SAMPLES} samples", MAX_SAMPLES + 2);
    if why != want {
        return Err(format!("got {why}, want {want}"));
    }
    Ok(())
}

#[test]
fn records_are_not_all_copied_before_sample_limit() -> Result<(), String> {
    let mut text = wave_csv_with_data_rows(MAX_SAMPLES)?;
    text.push_str("\"open");
    const TAIL_LEN: usize = 4 * 1024 * 1024;
    text.reserve(TAIL_LEN);
    for _ in 0..TAIL_LEN {
        text.push('y');
    }
    let why = read_wave_csv(&text)
        .err()
        .ok_or("expected a sample limit refusal")?;
    let want = format!("row {}: at most {MAX_SAMPLES} samples", MAX_SAMPLES + 2);
    if why != want {
        return Err(format!("got {why}, want {want}"));
    }
    Ok(())
}

#[test]
fn quoted_header_names_with_line_breaks_read_correctly() -> Result<(), String> {
    csv_roundtrip_name_with_line_break()
}

#[test]
fn f64_max_and_neg_max_round_trip_within_relative_tolerance() -> Result<(), String> {
    let mut waves = WaveSet::default();
    waves.push(Waveform::listed(
        "edge",
        "V",
        vec![0.0, 1e-3],
        vec![f64::MAX, -f64::MAX],
    )?)?;
    let read = read_wave_csv(&write_wave_csv(&waves)?)?;
    let got = read
        .waves()
        .first()
        .ok_or("one waveform was written")?
        .values();
    let want = waves
        .waves()
        .first()
        .ok_or("one waveform was written")?
        .values();
    for (k, (original, back)) in want.iter().zip(got).enumerate() {
        if !back.is_finite() || !original.is_finite() {
            return Err(format!("row {k}: sample is not finite"));
        }
        let denom = original.abs().max(1.0);
        if (back - original).abs() > ROUNDTRIP_REL_EPS * denom {
            return Err(format!("row {k}: {back} vs {original}"));
        }
    }
    Ok(())
}

#[test]
fn read_wave_csv_still_rejects_infinity() -> Result<(), String> {
    let why = read_wave_csv("time (s),a (V)\n0,inf\n")
        .err()
        .ok_or("infinity was read")?;
    if why.contains("not a finite number") {
        Ok(())
    } else {
        Err(why)
    }
}

#[test]
fn read_wave_csv_still_rejects_nan() -> Result<(), String> {
    let why = read_wave_csv("time (s),a (V)\n0,nan\n")
        .err()
        .ok_or("NaN was read")?;
    if why.contains("not a finite number") {
        Ok(())
    } else {
        Err(why)
    }
}

#[test]
fn duplicate_header_names_name_row_and_column() -> Result<(), String> {
    let why = read_wave_csv("time (s),a (V),a (A)\n0.000000000e0,1.000000000e0,2.000000000e0\n")
        .err()
        .ok_or("duplicate waveform names were accepted")?;
    let want = "row 1: column 3: duplicate name a (also column 2)";
    if why != want {
        return Err(format!("got {why}, want {want}"));
    }
    Ok(())
}

#[test]
fn decreasing_time_names_the_csv_row() -> Result<(), String> {
    let why = read_wave_csv(
        "time (s),sig (V)\n0.000000000e0,1.000000000e0\n2.000000000e0,2.000000000e0\n1.000000000e0,3.000000000e0\n",
    )
    .err()
    .ok_or("decreasing time was accepted")?;
    if why != "row 4: time decreases" {
        return Err(format!("got {why}, want row 4: time decreases"));
    }
    Ok(())
}

#[test]
fn csv_refuses_ragged_row() -> Result<(), String> {
    let why = read_wave_csv("time (s),a (V)\n0,1\n1\n")
        .err()
        .ok_or("a ragged row was read")?;
    if why.contains("row 3") {
        Ok(())
    } else {
        Err(why)
    }
}
