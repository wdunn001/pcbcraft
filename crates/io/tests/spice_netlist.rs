//! The netlist file with capacitors and waveforms, built in SIM-0-14.

use pcbcraft_io::{TranCard, spice_number, write_spice_netlist};
use pcbcraft_sim::{Element, Netlist, SourceWave};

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
