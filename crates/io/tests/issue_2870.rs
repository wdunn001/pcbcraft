//! Regression checks for issue #2870: waveform CSV line endings outside quotes.

use pcbcraft_io::{read_wave_csv, write_wave_csv};
use pcbcraft_sim::{WaveSet, Waveform};

const SELF_SOURCE: &str = include_str!("issue_2870.rs");

/// Built with `concat!` so this file does not contain the forbidden `include_str!` text.
const FORBIDDEN_WAVE_CSV_SOURCE_READ: &str =
    concat!("include_str!(", "\"", "../src/wave_csv.rs", "\"", ")");

fn one_wave_set() -> Result<WaveSet, String> {
    let mut waves = WaveSet::default();
    waves.push(Waveform::listed(
        "v(1)",
        "V",
        vec![0.0, 1e-3],
        vec![0.0, 5.0],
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
            let time = after
                .time(k)
                .ok_or_else(|| format!("row {k}: missing time"))?;
            let want_time = before
                .time(k)
                .ok_or_else(|| format!("row {k}: missing time"))?;
            if *got_val != *want_val || time != want_time {
                return Err(format!("row {k}: time {time} value {got_val}"));
            }
        }
    }
    Ok(())
}

#[test]
fn rewording_or_rewrap_of_module_rules_comment_does_not_fail_tests() -> Result<(), String> {
    if SELF_SOURCE.contains(FORBIDDEN_WAVE_CSV_SOURCE_READ) {
        return Err("issue #2870 tests must not read wave_csv.rs source".into());
    }
    Ok(())
}

#[test]
fn writer_ends_each_line_with_lf() -> Result<(), String> {
    let text = write_wave_csv(&one_wave_set()?)?;
    if text.contains('\r') {
        return Err("writer must not emit CR as a line ending".into());
    }
    if !text.ends_with('\n') {
        return Err("writer must end the file with LF".into());
    }
    Ok(())
}

#[test]
fn reader_accepts_lf_crlf_and_lone_cr_as_record_end_outside_quotes() -> Result<(), String> {
    let want = one_wave_set()?;
    let lf = write_wave_csv(&want)?;
    let crlf = lf.replace('\n', "\r\n");
    let lone_cr = lf.replace('\n', "\r");
    assert_waves_match(&want, &read_wave_csv(&lf)?)?;
    assert_waves_match(&want, &read_wave_csv(&crlf)?)?;
    assert_waves_match(&want, &read_wave_csv(&lone_cr)?)
}

#[test]
fn line_break_inside_quoted_cell_stays_part_of_that_cell() -> Result<(), String> {
    let name = "probe\nline";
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
