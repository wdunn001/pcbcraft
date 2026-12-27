//! Transient runs against closed forms, switched on in SIM-0-10.

use pcbcraft_sim::{Element, Method, Netlist, SourceWave, solve_tran};

/// 1 V applied at time zero into `ohms` (none when zero), 1 mH and 1 uF in series.
/// Returns the circuit and the capacitor's node.
fn series(ohms: f64) -> Result<(Netlist, usize), String> {
    let lossy = ohms > 0.0;
    let mut net = Netlist::new(if lossy { 4 } else { 3 })?;
    net.add(Element::VoltageSource {
        name: "V1".to_string(),
        plus: 1,
        minus: 0,
        volts: 1.0,
    })?;
    let start = if lossy {
        net.add(Element::Resistor {
            name: "R1".to_string(),
            a: 1,
            b: 2,
            ohms,
        })?;
        2
    } else {
        1
    };
    net.add(Element::Inductor {
        name: "L1".to_string(),
        a: start,
        b: start + 1,
        henries: 1e-3,
    })?;
    net.add(Element::Capacitor {
        name: "C1".to_string(),
        a: start + 1,
        b: 0,
        farads: 1e-6,
    })?;
    net.set_wave("V1", SourceWave::parse("step 0 1 0")?)?;
    Ok((net, start + 1))
}

/// The capacitor voltage in 1 us steps, less its resting value of 1 V.
fn swing(ohms: f64, t_end: f64, method: Method) -> Result<Vec<f64>, String> {
    let (net, node) = series(ohms)?;
    let run = solve_tran(&net, 1e-6, t_end, method)?;
    let wave = run
        .waves
        .get(&format!("v({node})"))
        .ok_or("no capacitor waveform")?;
    Ok(wave.values().iter().map(|v| v - 1.0).collect())
}

/// Largest distance from rest between two sample numbers.
fn peak(swing: &[f64], from: usize, to: usize) -> Result<f64, String> {
    let window = swing.get(from..=to).ok_or("the run is too short")?;
    Ok(window.iter().fold(0.0_f64, |m, v| m.max(v.abs())))
}

#[test]
#[ignore = "built in SIM-0-10, #480"]
fn lc_period_within_one_percent() -> Result<(), String> {
    let v = swing(0.0, 1e-3, Method::Trapezoidal)?;
    let rising: Vec<f64> = v
        .windows(2)
        .enumerate()
        .filter(|(_, w)| w[0] < 0.0 && w[1] >= 0.0)
        .map(|(k, w)| (k as f64 + w[0] / (w[0] - w[1])) * 1e-6)
        .collect();
    let (first, second) = (
        rising.first().ok_or("no crossing")?,
        rising.get(1).ok_or("one crossing")?,
    );
    let period = second - first;
    if (period / 198.69e-6 - 1.0).abs() < 0.01 {
        Ok(())
    } else {
        Err(format!("period {period}"))
    }
}

#[test]
#[ignore = "built in SIM-0-10, #480"]
fn rlc_envelope_decay() -> Result<(), String> {
    let v = swing(1.0, 2.1e-3, Method::Trapezoidal)?;
    let left = peak(&v, 1950, 2050)?;
    if (left / (-1.0f64).exp() - 1.0).abs() < 0.03 {
        Ok(())
    } else {
        Err(format!("envelope at 2 ms is {left}"))
    }
}

#[test]
#[ignore = "built in SIM-0-10, #480"]
fn be_damps_more_than_trap() -> Result<(), String> {
    let be = peak(&swing(0.0, 1e-3, Method::BackwardEuler)?, 800, 1000)?;
    let trap = peak(&swing(0.0, 1e-3, Method::Trapezoidal)?, 800, 1000)?;
    if be < 0.7 && trap > 0.99 {
        Ok(())
    } else {
        Err(format!("backward Euler {be}, trapezoidal {trap}"))
    }
}
