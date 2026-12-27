//! The fixed step transient driver, built in SIM-0-08.

use pcbcraft_sim::{Element, Method, Netlist, SourceWave, TranResult, solve_tran};

/// 5 V applied at time zero through 1k into 1 uF.
fn rc() -> Result<Netlist, String> {
    let mut net = Netlist::new(3)?;
    net.add(Element::VoltageSource {
        name: "V1".to_string(),
        plus: 1,
        minus: 0,
        volts: 5.0,
    })?;
    net.add(Element::Resistor {
        name: "R1".to_string(),
        a: 1,
        b: 2,
        ohms: 1000.0,
    })?;
    net.add(Element::Capacitor {
        name: "C1".to_string(),
        a: 2,
        b: 0,
        farads: 1e-6,
    })?;
    net.set_wave("V1", SourceWave::parse("step 0 5 0")?)?;
    Ok(net)
}

fn samples<'a>(run: &'a TranResult, name: &str) -> Result<&'a [f64], String> {
    run.waves
        .get(name)
        .map(|w| w.values())
        .ok_or_else(|| format!("no waveform {name}"))
}

fn near(samples: &[f64], at: usize, want: f64, tolerance: f64) -> Result<(), String> {
    let got = *samples.get(at).ok_or_else(|| format!("no sample {at}"))?;
    if (got - want).abs() <= tolerance {
        Ok(())
    } else {
        Err(format!("sample {at} is {got}, wanted {want}"))
    }
}

#[test]
#[ignore = "built in SIM-0-08, #478"]
fn rc_step_hand_checked() -> Result<(), String> {
    let net = rc()?;
    let run = solve_tran(&net, 1e-5, 5e-3, Method::BackwardEuler)?;
    let v = samples(&run, "v(2)")?;
    if run.steps != 500 || v.len() != 501 {
        return Err(format!("{} steps and {} samples", run.steps, v.len()));
    }
    near(v, 0, 0.0, 1e-12)?;
    near(v, 100, 3.151, 0.01)?;
    near(v, 500, 4.9663, 0.01)?;
    near(samples(&run, "v(1)")?, 500, 5.0, 1e-9)?;
    // The source delivers power, so its current is negative (see `SourceCurrent`).
    near(
        samples(&run, "i(V1)")?,
        1,
        -(5.0 - 0.049_504_950_5) / 1000.0,
        1e-9,
    )?;
    let trap = solve_tran(&net, 1e-5, 5e-3, Method::Trapezoidal)?;
    near(samples(&trap, "v(2)")?, 100, 3.160_572_136_922, 1e-9)
}

#[test]
#[ignore = "built in SIM-0-08, #478"]
fn tran_refuses_too_many_steps() -> Result<(), String> {
    let why = solve_tran(&rc()?, 1e-6, 0.200_001, Method::BackwardEuler)
        .err()
        .ok_or("200001 steps were accepted")?;
    if why.contains("MAX_STEPS") {
        Ok(())
    } else {
        Err(why)
    }
}

#[test]
#[ignore = "built in SIM-0-08, #478"]
fn tran_factors_once() -> Result<(), String> {
    for method in [Method::BackwardEuler, Method::Trapezoidal] {
        let run = solve_tran(&rc()?, 1e-5, 5e-3, method)?;
        if run.factorizations != 1 || run.method != method {
            return Err(format!("{method:?} factored {} times", run.factorizations));
        }
    }
    Ok(())
}

#[test]
#[ignore = "built in SIM-0-08, #478"]
fn tran_is_deterministic_bytes() -> Result<(), String> {
    let bytes = || -> Result<Vec<u64>, String> {
        let run = solve_tran(&rc()?, 1e-5, 1e-3, Method::Trapezoidal)?;
        Ok(run
            .waves
            .waves()
            .iter()
            .flat_map(|w| w.values().iter().map(|v| v.to_bits()))
            .collect())
    };
    let (first, second) = (bytes()?, bytes()?);
    if !first.is_empty() && first == second {
        Ok(())
    } else {
        Err("two runs differ".to_string())
    }
}
