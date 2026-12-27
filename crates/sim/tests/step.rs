//! The adaptive step controller, built in SIM-0-11.
//!
//! Both solutions are equal here, so only the breakpoint and bound rules decide the steps.

use pcbcraft_sim::StepController;

const H_MIN: f64 = 1e-12;
const H_MAX: f64 = 1e-5;
/// A 1 ns edge starting at 1 us in a 1 ms run.
const CORNERS: [f64; 3] = [1e-6, 1.001e-6, 1e-3];

/// Drives the controller to the end and returns every accepted time, zero included.
fn drive(control: &StepController) -> Result<Vec<f64>, String> {
    let mut times = vec![0.0];
    let mut now = 0.0;
    let mut step = control.first_step();
    for _ in 0..30_000 {
        let decision = control.next(now, step, &[1.0], &[1.0])?;
        if !decision.accepted {
            return Err("an exact step was rejected".to_string());
        }
        now = decision.time;
        step = decision.next;
        times.push(now);
        if now >= 1e-3 {
            return Ok(times);
        }
    }
    Err("the run did not reach its end".to_string())
}

#[test]
#[ignore = "built in SIM-0-11, #481"]
fn adaptive_hits_breakpoints() -> Result<(), String> {
    let times = drive(&StepController::new(H_MIN, H_MAX, CORNERS.to_vec())?)?;
    for corner in CORNERS {
        if !times.contains(&corner) {
            return Err(format!("no step lands on {corner:e}"));
        }
    }
    for pair in times.windows(2) {
        let step = pair[1] - pair[0];
        let inside = pair[0] >= CORNERS[0] && pair[1] <= CORNERS[1];
        if step > H_MAX * 1.000_001 || (inside && step > 1.000_001e-10) {
            return Err(format!("a step of {step:e} at {:e}", pair[0]));
        }
    }
    Ok(())
}

#[test]
#[ignore = "built in SIM-0-11, #481"]
fn adaptive_uses_fewer_steps_than_fixed() -> Result<(), String> {
    let times = drive(&StepController::new(H_MIN, H_MAX, CORNERS.to_vec())?)?;
    // A fixed step fine enough for the edge would need ten million steps.
    if times.len() < 20_000 {
        Ok(())
    } else {
        Err(format!("{} steps", times.len()))
    }
}

#[test]
#[ignore = "built in SIM-0-11, #481"]
fn adaptive_refuses_below_hmin() -> Result<(), String> {
    let control = StepController::new(H_MIN, H_MAX, Vec::new())?;
    let halved = control.next(0.0, 1e-6, &[1.0], &[0.0])?;
    if halved.accepted || halved.time != 0.0 || halved.next != 5e-7 {
        return Err(format!("a bad step gave {halved:?}"));
    }
    let why = control
        .next(0.0, H_MIN, &[1.0], &[0.0])
        .err()
        .ok_or("a step below h_min was offered")?;
    if why.contains("h_min") {
        Ok(())
    } else {
        Err(why)
    }
}
