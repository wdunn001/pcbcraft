//! Waveform CSV, built in SIM-0-15.

use pcbcraft_io::{read_wave_csv, write_wave_csv};
use pcbcraft_sim::{WaveSet, Waveform};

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

#[test]
#[ignore = "built in SIM-0-15, #485"]
fn csv_golden_two_series() -> Result<(), String> {
    let waves = set(&[0.0, 1e-3], &[0.0, 5.0], &[0.0, -5e-3])?;
    assert_eq!(
        write_wave_csv(&waves)?,
        include_str!("fixtures/sim/two_waves.csv")
    );
    Ok(())
}

#[test]
#[ignore = "built in SIM-0-15, #485"]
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
            if (got - want).abs() > 1e-8 * want.abs()
                || (time - want_time).abs() > 1e-8 * want_time.abs()
            {
                return Err(format!("row {k}: {time} {got}"));
            }
        }
    }
    Ok(())
}

#[test]
#[ignore = "built in SIM-0-15, #485"]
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
