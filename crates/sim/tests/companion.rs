//! Companion formulas, built in SIM-0-05, SIM-0-06 and SIM-0-07.
//!
//! The RC runs iterate the one node recurrence here, so they need no transient driver.

use pcbcraft_sim::{Companion, stamp_cap_be, stamp_cap_trap, stamp_ind_be, stamp_ind_trap};

const R: f64 = 1e3;
const C: f64 = 1e-6;
const V: f64 = 5.0;
const H: f64 = 1e-5;

fn near(got: f64, want: f64, tolerance: f64) -> Result<(), String> {
    if (got - want).abs() <= tolerance {
        Ok(())
    } else {
        Err(format!("got {got}, wanted {want}"))
    }
}

/// The capacitor node of the RC circuit for one companion.
fn node(cap: &Companion) -> f64 {
    (V / R + cap.injection()) / (1.0 / R + cap.siemens())
}

fn exact() -> f64 {
    V * (1.0 - (-1.0f64).exp())
}

fn rc_backward_euler() -> Result<f64, String> {
    let mut v = 0.0;
    for _ in 0..100 {
        v = node(&stamp_cap_be(C, H, v)?);
    }
    Ok(v)
}

/// Trapezoidal from rest, the first step as two backward Euler half steps.
fn rc_trapezoidal() -> Result<f64, String> {
    let (mut v, mut i) = (0.0, 0.0);
    for _ in 0..2 {
        let cap = stamp_cap_be(C, H / 2.0, v)?;
        v = node(&cap);
        i = cap.current(v);
    }
    for _ in 1..100 {
        let cap = stamp_cap_trap(C, H, v, i)?;
        v = node(&cap);
        i = cap.current(v);
    }
    Ok(v)
}

#[test]
#[ignore = "built in SIM-0-05, #475"]
fn be_cap_geq_is_c_over_h() -> Result<(), String> {
    near(stamp_cap_be(1e-6, 1e-3, 0.0)?.siemens(), 1e-3, 1e-15)
}

#[test]
#[ignore = "built in SIM-0-05, #475"]
fn be_cap_history_current() -> Result<(), String> {
    let cap = stamp_cap_be(1e-6, 1e-3, 2.0)?;
    near(cap.history_amps(), 2e-3, 1e-15)?;
    near(cap.injection(), 2e-3, 1e-15)?;
    near(cap.current(2.0), 0.0, 1e-15)
}

#[test]
#[ignore = "built in SIM-0-06, #476"]
fn be_ind_geq_is_h_over_l() -> Result<(), String> {
    near(stamp_ind_be(1e-3, 1e-6, 0.0)?.siemens(), 1e-3, 1e-15)
}

#[test]
#[ignore = "built in SIM-0-06, #476"]
fn be_ind_history_current() -> Result<(), String> {
    let ind = stamp_ind_be(1e-3, 1e-6, 0.5)?;
    near(ind.history_amps(), 0.5, 1e-15)?;
    near(ind.injection(), -0.5, 1e-15)?;
    near(ind.current(0.0), 0.5, 1e-15)
}

#[test]
#[ignore = "built in SIM-0-07, #477"]
fn trap_ind_geq_is_h_over_2l() -> Result<(), String> {
    let ind = stamp_ind_trap(1e-3, 1e-6, 2.0, 0.5)?;
    near(ind.siemens(), 5e-4, 1e-15)?;
    near(ind.history_amps(), 0.501, 1e-15)?;
    near(stamp_cap_trap(1e-6, 1e-3, 1.0, 0.0)?.siemens(), 2e-3, 1e-15)
}

#[test]
#[ignore = "built in SIM-0-07, #477"]
fn rc_step_be_matches_hand_value() -> Result<(), String> {
    near(rc_backward_euler()?, 3.151_443_938_354, 1e-9)
}

#[test]
#[ignore = "built in SIM-0-07, #477"]
fn rc_step_trap_matches_hand_value() -> Result<(), String> {
    near(rc_trapezoidal()?, 3.160_572_136_922, 1e-9)
}

#[test]
#[ignore = "built in SIM-0-07, #477"]
fn trap_error_smaller_than_be() -> Result<(), String> {
    let be = (rc_backward_euler()? - exact()).abs();
    let trap = (rc_trapezoidal()? - exact()).abs();
    if trap * 10.0 < be {
        Ok(())
    } else {
        Err(format!("trapezoidal error {trap}, backward Euler {be}"))
    }
}
