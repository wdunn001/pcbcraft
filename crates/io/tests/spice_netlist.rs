//! Golden tests for the SPICE netlist writer: RC, waveforms, inductors and current sources.

use pcbcraft_io::{TranCard, spice_number, write_spice_netlist};
use pcbcraft_sim::{Element, Netlist, Pulse, SourceWave};

fn rc(farads: f64) -> Result<(Netlist, Vec<String>), String> {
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
        farads,
    })?;
    net.set_wave("V1", SourceWave::parse("step 0 5 0")?)?;
    let names = ["GND", "IN", "OUT"].map(str::to_string).to_vec();
    Ok((net, names))
}

fn two_node_voltage_with_wave(wave: SourceWave) -> Result<(Netlist, Vec<String>), String> {
    let mut net = Netlist::new(2)?;
    net.add(Element::VoltageSource {
        name: "V1".to_string(),
        plus: 1,
        minus: 0,
        volts: 0.0,
    })?;
    net.set_wave("V1", wave)?;
    let names = ["GND", "IN"].map(str::to_string).to_vec();
    Ok((net, names))
}

fn rl_with_inductor() -> Result<(Netlist, Vec<String>), String> {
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
        ohms: 100.0,
    })?;
    net.add(Element::Inductor {
        name: "L1".to_string(),
        a: 2,
        b: 0,
        henries: 1e-3,
    })?;
    let names = ["GND", "IN", "OUT"].map(str::to_string).to_vec();
    Ok((net, names))
}

fn dc_current_source() -> Result<(Netlist, Vec<String>), String> {
    let mut net = Netlist::new(2)?;
    net.add(Element::CurrentSource {
        name: "I1".to_string(),
        from: 0,
        to: 1,
        amps: 2.5e-3,
    })?;
    let names = ["GND", "IN"].map(str::to_string).to_vec();
    Ok((net, names))
}

const CARD: TranCard = TranCard {
    step: 1e-5,
    stop: 5e-3,
};

#[test]
fn numbers_are_written_without_scale_letters() -> Result<(), String> {
    for (value, want) in [
        (1.0, "1e+00"),
        (1e-7, "1e-07"),
        (4700.0, "4.7e+03"),
        (0.0, "0e+00"),
        (-2.5e-12, "-2.5e-12"),
        (1e100, "1e+100"),
    ] {
        assert_eq!(spice_number(value), want, "{value}");
    }
    Ok(())
}

#[test]
fn written_numbers_read_back_exactly_over_the_finite_range() -> Result<(), String> {
    for value in [
        f64::MAX,
        f64::MIN,
        f64::MIN_POSITIVE,
        1e-300,
        1e-3,
        1e-3_f64.next_up(),
    ] {
        let text = spice_number(value);
        let read = text.parse::<f64>().map_err(|e| format!("{text}: {e}"))?;
        assert_eq!(read.to_bits(), value.to_bits(), "{text}");
    }
    Ok(())
}

#[test]
#[expect(
    non_snake_case,
    reason = "the farad unit letter is the point of the test"
)]
fn one_farad_is_not_written_as_1F() -> Result<(), String> {
    let (net, names) = rc(1.0)?;
    let text = write_spice_netlist("one farad", &net, &names, None)?;
    if text.contains("C1 2 0 1e+00\n") && !text.contains("1F") && !text.contains(".tran") {
        Ok(())
    } else {
        Err(text)
    }
}

#[test]
fn rc_fixture_netlist_golden() -> Result<(), String> {
    ordinary_reference_output_is_unchanged_for_write_spice_netlist()
}

#[test]
fn ordinary_reference_output_is_unchanged_for_write_spice_netlist() -> Result<(), String> {
    let (net, names) = rc(1e-6)?;
    let text = write_spice_netlist("rc step", &net, &names, Some(CARD))?;
    assert_eq!(text, include_str!("fixtures/sim/rc_step.cir"));
    Ok(())
}

#[test]
fn a_pulse_waveform_netlist_matches_its_golden_fixture() -> Result<(), String> {
    // Exponent form reads to the nearest number; `50u` multiplies by a scale and can miss it.
    let wave = SourceWave::parse("pulse 0 5 1e-6 10e-9 10e-9 50e-6 100e-6")?;
    let (net, names) = two_node_voltage_with_wave(wave)?;
    let text = write_spice_netlist("pulse", &net, &names, Some(CARD))?;
    assert_eq!(text, include_str!("fixtures/sim/wave_pulse.cir"));
    Ok(())
}

#[test]
fn a_sine_waveform_netlist_matches_its_golden_fixture() -> Result<(), String> {
    let (net, names) = two_node_voltage_with_wave(SourceWave::parse("sine 0 1 1k")?)?;
    let text = write_spice_netlist("sine", &net, &names, Some(CARD))?;
    assert_eq!(text, include_str!("fixtures/sim/wave_sin.cir"));
    Ok(())
}

#[test]
fn a_pwl_waveform_netlist_matches_its_golden_fixture() -> Result<(), String> {
    let (net, names) = two_node_voltage_with_wave(SourceWave::parse("pwl 0 0 1m 1 2m 0")?)?;
    let text = write_spice_netlist("pwl", &net, &names, Some(CARD))?;
    assert_eq!(text, include_str!("fixtures/sim/wave_pwl.cir"));
    Ok(())
}

#[test]
fn an_inductor_in_an_rl_circuit_matches_its_golden_fixture() -> Result<(), String> {
    let (net, names) = rl_with_inductor()?;
    let text = write_spice_netlist("rl", &net, &names, Some(CARD))?;
    assert_eq!(text, include_str!("fixtures/sim/rl_inductor.cir"));
    Ok(())
}

#[test]
fn a_dc_current_source_matches_its_golden_fixture() -> Result<(), String> {
    let (net, names) = dc_current_source()?;
    let text = write_spice_netlist("current", &net, &names, None)?;
    assert_eq!(text, include_str!("fixtures/sim/current_dc.cir"));
    Ok(())
}

#[test]
fn a_single_pulse_is_written_with_explicit_edges() -> Result<(), String> {
    let mut net = Netlist::new(2)?;
    net.add(Element::VoltageSource {
        name: "V1".to_string(),
        plus: 1,
        minus: 0,
        volts: 0.0,
    })?;
    net.set_wave("V1", SourceWave::parse("pulse 0 3.3 0 0 0 0 0")?)?;
    let names = ["0", "in"].map(str::to_string).to_vec();
    let text = write_spice_netlist("pulse", &net, &names, Some(CARD))?;
    let line = text
        .lines()
        .find(|line| line.starts_with("V1 "))
        .ok_or_else(|| text.clone())?;
    if !line.contains("PULSE(0e+00 3.3e+00 0e+00 1e-12 1e-12 1e-12 ") {
        return Err(line.to_string());
    }
    let period: f64 = line
        .trim_end_matches(')')
        .rsplit_once(' ')
        .and_then(|(_, p)| p.parse().ok())
        .ok_or_else(|| line.to_string())?;
    if period <= CARD.stop {
        return Err(format!("period {period} is not above the stop time"));
    }
    Ok(())
}

#[test]
fn a_pulse_with_zero_period_is_refused_without_tran_card() -> Result<(), String> {
    let mut net = Netlist::new(2)?;
    net.add(Element::VoltageSource {
        name: "V1".to_string(),
        plus: 1,
        minus: 0,
        volts: 0.0,
    })?;
    net.set_wave("V1", SourceWave::parse("pulse 0 1 0 1n 1n 1n 0")?)?;
    let names = ["0", "in"].map(str::to_string).to_vec();
    let err = write_spice_netlist("pulse", &net, &names, None).err();
    if err.as_ref().is_some_and(|why| why.contains("zero period")) {
        Ok(())
    } else {
        Err(format!("expected refusal, got {err:?}"))
    }
}

#[test]
fn a_late_step_source_writes_two_distinct_pwl_times() -> Result<(), String> {
    let mut net = Netlist::new(2)?;
    net.add(Element::VoltageSource {
        name: "V1".to_string(),
        plus: 1,
        minus: 0,
        volts: 0.0,
    })?;
    net.set_wave(
        "V1",
        SourceWave::Step {
            before: 0.0,
            after: 1.0,
            at: 1e20,
        },
    )?;
    let names = ["GND", "IN"].map(str::to_string).to_vec();
    let text = write_spice_netlist("late step", &net, &names, None)?;
    let line = text
        .lines()
        .find(|l| l.starts_with("V1 "))
        .ok_or_else(|| format!("no V1 line in {text}"))?;
    let rest = line
        .strip_prefix("V1 1 0 PWL(")
        .ok_or_else(|| line.to_string())?;
    let inner = rest
        .strip_suffix(')')
        .ok_or_else(|| format!("bad PWL in {line}"))?;
    let parts: Vec<&str> = inner.split_whitespace().collect();
    if parts.len() == 4 && parts[0] != parts[2] {
        Ok(())
    } else {
        Err(format!(
            "expected four PWL tokens with two times; got {line}"
        ))
    }
}

#[test]
fn a_written_single_pulse_matches_the_builtin_wave() -> Result<(), String> {
    let wave = SourceWave::parse("pulse 0 3.3 0 0 0 0 0")?;
    let mut net = Netlist::new(2)?;
    net.add(Element::VoltageSource {
        name: "V1".to_string(),
        plus: 1,
        minus: 0,
        volts: 0.0,
    })?;
    net.set_wave("V1", wave.clone())?;
    let names = ["0", "in"].map(str::to_string).to_vec();
    let text = write_spice_netlist("pulse", &net, &names, Some(CARD))?;
    let line = text
        .lines()
        .find(|line| line.starts_with("V1 "))
        .ok_or_else(|| text.clone())?;
    let args = line
        .trim_start_matches("V1 1 0 PULSE(")
        .trim_end_matches(')')
        .split_whitespace()
        .map(|token| token.parse::<f64>())
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| line.to_string())?;
    if args.len() != 7 {
        return Err(line.to_string());
    }
    for (label, value) in [
        ("rise", args[3]),
        ("fall", args[4]),
        ("width", args[5]),
        ("period", args[6]),
    ] {
        if value <= 0.0 {
            return Err(format!(
                "written {label} is {value}, expected a positive time"
            ));
        }
    }
    let written = SourceWave::Pulse(Pulse {
        v1: args[0],
        v2: args[1],
        delay: args[2],
        rise: args[3],
        fall: args[4],
        width: args[5],
        period: args[6],
    });
    for t in [0.0, 100e-9, 400e-9, 600e-9, 2e-6] {
        let want = wave.eval(t)?;
        let got = written.eval(t)?;
        let diff = (want - got).abs();
        if diff > 1e-6 {
            return Err(format!("at {t}s want {want} got {got} (diff {diff})"));
        }
    }
    Ok(())
}

#[test]
fn sources_with_a_line_feed_in_the_name_keep_their_pulse_on_one_line() -> Result<(), String> {
    let mut net = Netlist::new(2)?;
    net.add(Element::VoltageSource {
        name: "V\x0a1".to_string(),
        plus: 1,
        minus: 0,
        volts: 0.0,
    })?;
    net.add(Element::CurrentSource {
        name: "I\x0a1".to_string(),
        from: 1,
        to: 0,
        amps: 0.0,
    })?;
    for name in ["V\x0a1", "I\x0a1"] {
        net.set_wave(name, SourceWave::parse("pulse 0 1 0 0 0 0 1")?)?;
    }
    let names = ["GND", "IN"].map(str::to_string).to_vec();
    let text = write_spice_netlist("pulse", &net, &names, None)?;
    for start in ["V_u000a_1", "I_u000a_1"] {
        let want = format!("{start} 1 0 PULSE(0e+00 1e+00 0e+00 1e-12 1e-12 1e-12 1e+00)\n");
        if !text.contains(&want) {
            return Err(text);
        }
    }
    Ok(())
}

#[test]
fn title_and_net_names_replace_control_characters() -> Result<(), String> {
    let (net, mut names) = rc(1e-6)?;
    names[2] = "O\x0aUT".to_string();
    let text = write_spice_netlist("rc\x0dextra", &net, &names, None)?;
    if !text.starts_with("* SPICE netlist for rc extra\n") {
        return Err(text.clone());
    }
    if !text.contains("* net O UT is SPICE node 2\n") {
        return Err(text.clone());
    }
    for line in text.lines() {
        if line == "extra" || line.starts_with(".tran") {
            return Err(format!("control text became a card: {line}"));
        }
    }
    Ok(())
}

fn assert_element_lines_are_whole(text: &str) -> Result<(), String> {
    for line in text.lines() {
        if line.starts_with('*') || line == ".END" || line.starts_with(".tran") {
            continue;
        }
        if line.split_whitespace().count() < 4 {
            return Err(format!(
                "element line looks split, perhaps from a reference line break: {line:?}"
            ));
        }
    }
    Ok(())
}

#[test]
fn reference_with_line_feed_does_not_inject_a_line_in_write_spice_netlist_output()
-> Result<(), String> {
    let mut net = Netlist::new(3)?;
    net.add(Element::Resistor {
        name: "R\x0a1".to_string(),
        a: 1,
        b: 2,
        ohms: 1000.0,
    })?;
    let names = ["GND", "IN", "OUT"].map(str::to_string).to_vec();
    let text = write_spice_netlist("rc", &net, &names, None)?;
    assert_element_lines_are_whole(&text)?;
    if !text.contains("R_u000a_1 1 2 ") {
        return Err(text);
    }
    Ok(())
}

#[test]
fn reference_with_carriage_return_does_not_inject_a_line_in_write_spice_netlist_output()
-> Result<(), String> {
    let mut net = Netlist::new(3)?;
    net.add(Element::Resistor {
        name: "R\x0d1".to_string(),
        a: 1,
        b: 2,
        ohms: 1000.0,
    })?;
    let names = ["GND", "IN", "OUT"].map(str::to_string).to_vec();
    let text = write_spice_netlist("rc", &net, &names, None)?;
    assert_element_lines_are_whole(&text)?;
    if !text.contains("R_u000d_1 1 2 ") {
        return Err(text);
    }
    Ok(())
}

#[test]
fn two_references_that_differ_only_by_control_chars_do_not_collide_as_element_names()
-> Result<(), String> {
    let mut net = Netlist::new(3)?;
    net.add(Element::Resistor {
        name: "R\x0a1".to_string(),
        a: 1,
        b: 2,
        ohms: 1000.0,
    })?;
    net.add(Element::Resistor {
        name: "R\x0d1".to_string(),
        a: 1,
        b: 0,
        ohms: 2000.0,
    })?;
    let names = ["GND", "IN", "OUT"].map(str::to_string).to_vec();
    let text = write_spice_netlist("rc", &net, &names, None)?;
    if !text.contains("R_u000a_1 1 2 ") || !text.contains("R_u000d_1 1 0 ") {
        return Err(text);
    }
    Ok(())
}

#[test]
fn net_names_mapped_in_comments() -> Result<(), String> {
    let (net, names) = rc(1e-6)?;
    let text = write_spice_netlist("rc", &net, &names, Some(CARD))?;
    if !text.contains("* net OUT is SPICE node 2\n") {
        return Err(text);
    }
    if write_spice_netlist("rc", &net, &names[..2], None).is_ok() {
        return Err("a missing node name was accepted".to_string());
    }
    Ok(())
}
