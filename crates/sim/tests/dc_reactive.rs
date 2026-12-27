//! Capacitors and inductors at direct current, built in SIM-0-04.

use pcbcraft_sim::{Element, Netlist, solve_dc};

fn v(name: &str, plus: usize, minus: usize, volts: f64) -> Element {
    Element::VoltageSource {
        name: name.to_string(),
        plus,
        minus,
        volts,
    }
}

fn r(name: &str, a: usize, b: usize) -> Element {
    Element::Resistor {
        name: name.to_string(),
        a,
        b,
        ohms: 1000.0,
    }
}

fn cap(name: &str, a: usize, b: usize) -> Element {
    Element::Capacitor {
        name: name.to_string(),
        a,
        b,
        farads: 1e-6,
    }
}

fn ind(name: &str, a: usize, b: usize) -> Element {
    Element::Inductor {
        name: name.to_string(),
        a,
        b,
        henries: 1e-3,
    }
}

fn build(nodes: usize, elements: Vec<Element>) -> Result<Netlist, String> {
    let mut net = Netlist::new(nodes)?;
    for element in elements {
        net.add(element)?;
    }
    Ok(net)
}

fn near(got: f64, want: f64) -> Result<(), String> {
    if (got - want).abs() <= 1e-9 {
        Ok(())
    } else {
        Err(format!("got {got}, wanted {want}"))
    }
}

#[test]
#[ignore = "built in SIM-0-04, #474"]
fn dc_cap_is_open_divider_unchanged() -> Result<(), String> {
    let net = build(
        3,
        vec![
            v("V1", 1, 0, 10.0),
            r("R1", 1, 2),
            r("R2", 2, 0),
            cap("C1", 2, 0),
        ],
    )?;
    near(solve_dc(&net)?.node_volts[2], 5.0)?;
    let alone = build(3, vec![v("V1", 1, 0, 10.0), r("R1", 1, 0), cap("C2", 1, 2)])?;
    let why = solve_dc(&alone).err().ok_or("a floating node was solved")?;
    if why.contains("C2") && why.contains("node 2") {
        Ok(())
    } else {
        Err(why)
    }
}

#[test]
#[ignore = "built in SIM-0-04, #474"]
fn dc_inductor_is_short() -> Result<(), String> {
    let net = build(3, vec![v("V1", 1, 0, 10.0), ind("L1", 1, 2), r("R1", 2, 0)])?;
    let solution = solve_dc(&net)?;
    near(solution.node_volts[2], 10.0)?;
    let through = solution
        .source_currents
        .iter()
        .find(|s| s.name == "L1")
        .ok_or("no current for L1")?;
    near(through.amps, 0.01)
}

#[test]
#[ignore = "built in SIM-0-04, #474"]
fn vsource_inductor_loop_refused_naming_parts() -> Result<(), String> {
    let net = build(2, vec![v("V1", 1, 0, 1.0), ind("L1", 1, 0)])?;
    let why = solve_dc(&net).err().ok_or("the loop was solved")?;
    if why.contains("V1") && why.contains("L1") && why.contains("loop") {
        Ok(())
    } else {
        Err(why)
    }
}
