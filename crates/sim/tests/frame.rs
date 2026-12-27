//! The parts of the transient frame that already work: bounds, the factor once solver,
//! the companion sign convention, source text and source corners.

use pcbcraft_sim::{
    Companion, Element, Lu, MAX_SAMPLES, MAX_STEPS, Netlist, Pulse, Pwl, SourceWave, WaveSet,
    Waveform, plan, solve_at, solve_dc,
};

fn near(got: f64, want: f64) -> Result<(), String> {
    if (got - want).abs() <= 1e-9 * want.abs().max(1.0) {
        Ok(())
    } else {
        Err(format!("got {got}, wanted {want}"))
    }
}

fn refusal<T: std::fmt::Debug>(result: Result<T, String>, word: &str) -> Result<(), String> {
    match result {
        Err(message) if message.contains(word) => Ok(()),
        other => Err(format!("wanted a refusal naming {word}, got {other:?}")),
    }
}

fn source_and_resistor() -> Result<Netlist, String> {
    let mut net = Netlist::new(2)?;
    net.add(Element::VoltageSource {
        name: "V1".to_string(),
        plus: 1,
        minus: 0,
        volts: 9.0,
    })?;
    net.add(Element::Resistor {
        name: "R1".to_string(),
        a: 1,
        b: 0,
        ohms: 1000.0,
    })?;
    Ok(net)
}

#[test]
fn a_run_over_a_bound_is_refused_before_any_work() -> Result<(), String> {
    let net = source_and_resistor()?;
    let ok = plan(&net, 1e-5, 5e-3)?;
    if ok.steps != 500 || ok.unknowns != 2 {
        return Err(format!("5 ms in 10 us steps planned as {ok:?}"));
    }
    if plan(&net, 1e-6, MAX_STEPS as f64 * 1e-6)?.steps != MAX_STEPS {
        return Err("a run of exactly MAX_STEPS must pass".to_string());
    }
    refusal(plan(&net, 1e-6, (MAX_STEPS + 1) as f64 * 1e-6), "MAX_STEPS")?;
    refusal(plan(&net, 0.0, 1.0), "time step")?;
    refusal(plan(&net, 2.0, 1.0), "time step")?;
    let mut wide = Netlist::new(30)?;
    for node in 1..30 {
        wide.add(Element::Resistor {
            name: format!("R{node}"),
            a: node,
            b: 0,
            ohms: 1.0,
        })?;
    }
    refusal(plan(&wide, 1e-6, 0.2), "MAX_SAMPLES")
}

#[test]
fn a_large_long_run_asks_for_a_sparse_solver() -> Result<(), String> {
    let mut net = Netlist::new(200)?;
    for node in 1..200 {
        net.add(Element::Resistor {
            name: format!("R{node}"),
            a: node,
            b: 0,
            ohms: 1.0,
        })?;
    }
    refusal(plan(&net, 1e-6, 0.015), "sparse")?;
    plan(&net, 1e-6, 0.01)?;
    Ok(())
}

#[test]
fn the_step_must_resolve_a_sloped_source_edge() -> Result<(), String> {
    let mut net = source_and_resistor()?;
    net.set_wave("V1", SourceWave::parse("pulse 0 3.3 0 10n 10n 500n 0")?)?;
    plan(&net, 1e-9, 1e-6)?;
    refusal(plan(&net, 2e-9, 1e-6), "V1")?;
    refusal(net.set_wave("R1", SourceWave::Dc(1.0)), "not a source")
}

#[test]
fn the_operating_point_takes_each_source_at_the_asked_time() -> Result<(), String> {
    let mut net = source_and_resistor()?;
    net.set_wave("V1", SourceWave::parse("step 0 5 0")?)?;
    near(solve_at(&net, 0.0)?.node_volts[1], 0.0)?;
    near(solve_at(&net, 1e-9)?.node_volts[1], 5.0)?;
    near(solve_dc(&net)?.node_volts[1], 9.0)
}

#[test]
fn one_factorization_solves_many_right_hand_sides() -> Result<(), String> {
    // The first column forces a row swap.
    let lu = Lu::factor(vec![0.0, 2.0, 4.0, 1.0], 2).map_err(|c| format!("column {c}"))?;
    let mut z = vec![2.0, 9.0];
    lu.solve(&mut z)?;
    near(z[0], 2.0)?;
    near(z[1], 1.0)?;
    let mut z = vec![4.0, 6.0];
    lu.solve(&mut z)?;
    near(z[0], 1.0)?;
    near(z[1], 2.0)?;
    if Lu::factor(vec![1.0, 1.0, 1.0, 1.0], 2).err() != Some(1) {
        return Err("a singular matrix must name column 1".to_string());
    }
    refusal(lu.solve(&mut [1.0]), "rows")
}

#[test]
fn history_current_enters_the_right_node_for_each_element() -> Result<(), String> {
    let cap = Companion::capacitor(0.5, 2.0);
    let ind = Companion::inductor(0.5, 2.0);
    near(cap.injection(), 2.0)?;
    near(ind.injection(), -2.0)?;
    near(cap.current(10.0), 3.0)?;
    near(ind.current(10.0), 7.0)?;
    let (mut a, mut z) = (vec![0.0; 4], vec![0.0; 2]);
    cap.stamp(&mut a, &mut z, 2, 1, 2);
    if a != [0.5, -0.5, -0.5, 0.5] || z != [2.0, -2.0] {
        return Err(format!("stamped {a:?} and {z:?}"));
    }
    Ok(())
}

#[test]
fn source_text_reads_each_form_and_refuses_the_rest() -> Result<(), String> {
    let pulse = SourceWave::Pulse(Pulse {
        v1: -1.0,
        v2: 1.0,
        delay: 0.0,
        rise: 10.0 * 1e-9,
        fall: 10.0 * 1e-9,
        width: 500.0 * 1e-9,
        period: 1e-6,
    });
    if SourceWave::parse("pulse -1 1 0 10n 10n 500n 1u")? != pulse {
        return Err("pulse text was read wrongly".to_string());
    }
    let pwl = SourceWave::Pwl(Pwl::new(vec![(0.0, 0.0), (1e-3, 5.0)])?);
    if SourceWave::parse("PWL 0 0 1m 5")? != pwl {
        return Err("pwl text was read wrongly".to_string());
    }
    SourceWave::parse("sine 0 1 1k")?;
    SourceWave::parse("dc 5")?;
    for bad in [
        "",
        "square 1 2",
        "step 1 2",
        "sine 0 1 0",
        "pwl 0 1 0 2",
        "pwl 0",
        "pulse 0 1 0 1u 1u 1u 2u",
        "dc 1M",
    ] {
        refusal(SourceWave::parse(bad), "cannot read")?;
    }
    Ok(())
}

#[test]
fn a_pulse_train_reports_its_corners_inside_the_run() -> Result<(), String> {
    let wave = SourceWave::parse("pulse 0 1 1u 1u 1u 1u 10u")?;
    let corners = wave.breakpoints(12.5e-6)?;
    let want = [1e-6, 2e-6, 3e-6, 4e-6, 11e-6, 12e-6];
    if corners.len() != want.len() {
        return Err(format!("corners {corners:?}"));
    }
    for (got, want) in corners.iter().zip(want) {
        near(*got, want)?;
    }
    let endless = SourceWave::parse("pulse 0 1 0 0 0 1p 2p")?;
    refusal(endless.breakpoints(1.0), "corners")
}

#[test]
fn waveforms_refuse_bad_samples_and_repeated_names() -> Result<(), String> {
    let mut wave = Waveform::listed("a", "V", vec![0.0, 1.0], vec![0.0, 1.0])?;
    refusal(wave.push_at(0.5, 0.0), "index 2")?;
    refusal(wave.push_at(2.0, f64::NAN), "index 2")?;
    wave.push_at(2.0, 2.0)?;
    refusal(
        Waveform::uniform("b", "V", 0.0, 1.0, vec![0.0; MAX_SAMPLES + 1]),
        "MAX_SAMPLES",
    )?;
    let mut set = WaveSet::default();
    set.push(wave.clone())?;
    refusal(set.push(wave), "two waveforms")
}
