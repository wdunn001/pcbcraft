//! Source waveform values, built in SIM-0-09.

use pcbcraft_sim::{MAX_PWL_POINTS, Pwl, SourceWave};

fn near(got: f64, want: f64) -> Result<(), String> {
    if (got - want).abs() <= 1e-12 {
        Ok(())
    } else {
        Err(format!("got {got}, wanted {want}"))
    }
}

#[test]
#[ignore = "built in SIM-0-09, #479"]
fn sine_quarter_period_is_peak() -> Result<(), String> {
    let sine = SourceWave::parse("sine 0 1 1k")?;
    near(sine.eval(250e-6)?, 1.0)?;
    near(sine.eval(500e-6)?, 0.0)?;
    let late = SourceWave::parse("sine 2 1 1k 1m")?;
    near(late.eval(0.5e-3)?, 2.0)?;
    near(late.eval(1.25e-3)?, 3.0)
}

#[test]
#[ignore = "built in SIM-0-09, #479"]
fn pulse_midrise_is_half() -> Result<(), String> {
    let once = SourceWave::parse("pulse 0 3.3 0 10n 10n 500n 0")?;
    near(once.eval(5e-9)?, 1.65)?;
    near(once.eval(100e-9)?, 3.3)?;
    near(once.eval(515e-9)?, 1.65)?;
    near(once.eval(2e-6)?, 0.0)?;
    let train = SourceWave::parse("pulse 0 3.3 1u 10n 10n 500n 1u")?;
    near(train.eval(0.5e-6)?, 0.0)?;
    near(train.eval(3.005e-6)?, 1.65)
}

#[test]
#[ignore = "built in SIM-0-09, #479"]
fn pwl_refuses_257_points() -> Result<(), String> {
    let points = |n: usize| (0..n).map(|k| (k as f64, k as f64)).collect::<Vec<_>>();
    if Pwl::new(points(MAX_PWL_POINTS + 1)).is_ok() {
        return Err("257 points were accepted".to_string());
    }
    let full = SourceWave::Pwl(Pwl::new(points(MAX_PWL_POINTS))?);
    near(full.eval(10.5)?, 10.5)?;
    near(full.eval(1e3)?, 255.0)
}
