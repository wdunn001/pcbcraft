//! Direct-current simulation: build a netlist from the schematic and solve it.
//!
//! # Rules
//! - Read-only: `sim.dc` never changes the project or revision.
//! - Components need a `sim.model` field (`R`, `V`, `I`, `C`, `L`, `ignore`; `C` is open and `L` is a short at DC).
//! - Values come from `sim.value` when set, otherwise from `value`. At DC an inductor with a zero
//!   value such as `0R`, no value, or unreadable inductance still stamps because it is a short.
//! - A modelled part has pins 1 and 2, or names two of its pins in `sim.pins`.
//! - DC refuses an inductor with both pins on one net, and parallel inductors or ferrites modelled as `L` as a loop.
//!
//! # Dependencies
//! - docs/adr-0001-simulation.md
//! - crates/sim
//! - crates/io/src/schematic_sim.rs
//!
//! # Do not
//! - Do not run an external program or touch the UI.
use super::*;
use pcbcraft_io::build_schematic_netlist_for_dc;
use pcbcraft_sim::{Element, solve_dc};
use std::collections::BTreeMap;

pub(super) fn commands() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: "sim.dc",
        description: "Run a direct-current solve on the schematic using each part's sim.model field: R for resistors, V for voltage sources with pin 1 at the positive node and pin 2 at the negative node, I for current sources with pin 1 where current leaves and pin 2 where it enters; C is open and L is a short at DC; D and ignore are skipped. A part with more than two pins names the two it stands between in sim.pins, such as 5,2. Ground is the net named GND or 0, or the net named in sim.ground on any part. Refuses an inductor with both pins on one net, and parallel inductors or ferrites modelled as L as a DC loop. Returns node voltages by net name and current through each stamped element. Read only",
        input_schema: schema(json!({}), &[]),
    }]
}

pub(super) fn run_read(p: &Project, params: &Value) -> Result<Value, Error> {
    sim_dc(p, params)
}

fn sim_dc(p: &Project, params: &Value) -> Result<Value, Error> {
    if params.as_object().is_some_and(|o| !o.is_empty()) {
        return Err(Error::Invalid(
            "sim.dc takes no parameters; set sim.model and sim.value on the parts instead".into(),
        ));
    }
    let netlist = build_schematic_netlist_for_dc(p).map_err(Error::Invalid)?;
    let ground = netlist.ground;
    let solution = solve_dc(&netlist.net).map_err(Error::Invalid)?;
    let mut nets: Vec<Value> = vec![];
    for (id, node) in &netlist.node_by_net {
        if *id == ground {
            continue;
        }
        let volts = solution.node_volts[node.index];
        if !volts.is_finite() {
            return Err(Error::Invalid(format!(
                "net {} has a voltage that is not a finite number",
                node.name
            )));
        }
        nets.push(json!({
            "id": id,
            "name": node.name,
            "volts": r9(volts),
        }));
    }
    nets.sort_by(|a, b| {
        a["name"]
            .as_str()
            .unwrap_or_default()
            .cmp(b["name"].as_str().unwrap_or_default())
    });
    let mut currents: BTreeMap<String, f64> = BTreeMap::new();
    for sc in &solution.source_currents {
        currents.insert(sc.name.clone(), sc.amps);
    }
    let mut elements: Vec<Value> = vec![];
    for element in netlist.net.elements() {
        let name = element.name().to_string();
        let amps = match element {
            Element::VoltageSource { .. } | Element::Inductor { .. } => {
                currents.get(&name).copied()
            }
            Element::Capacitor { .. } => Some(0.0),
            Element::CurrentSource { amps, .. } => Some(*amps),
            Element::Resistor { a, b, ohms, .. } => {
                let va = solution.node_volts[*a];
                let vb = solution.node_volts[*b];
                Some((va - vb) / ohms)
            }
        };
        let Some(amps) = amps else {
            return Err(Error::Invalid(format!(
                "could not report current for {name}"
            )));
        };
        if !amps.is_finite() {
            return Err(Error::Invalid(format!(
                "{name} has a current that is not a finite number"
            )));
        }
        elements.push(json!({"name": name, "amps": r9(amps)}));
    }
    Ok(json!({
        "ground": {
            "id": ground,
            "name": netlist.ground_name,
        },
        "nets": nets,
        "elements": elements,
    }))
}

/// Node voltages of the solved circuit, for the probe reader.
pub(super) struct DcVolts {
    /// The net every voltage is measured from.
    pub ground: Id,
    /// The solved voltage of every net the circuit reaches, ground included at zero.
    pub volts: BTreeMap<Id, f64>,
}

/// Solve the design at DC and return each net's voltage, or the plain reason it cannot be solved.
pub(super) fn solve_volts(p: &Project) -> Result<DcVolts, String> {
    let netlist = build_schematic_netlist_for_dc(p)?;
    let solution = solve_dc(&netlist.net)?;
    let mut volts = BTreeMap::new();
    for (id, node) in &netlist.node_by_net {
        let v = if *id == netlist.ground {
            0.0
        } else {
            solution.node_volts[node.index]
        };
        if !v.is_finite() {
            return Err(format!(
                "net {} has a voltage that is not a finite number",
                node.name
            ));
        }
        volts.insert(*id, r9(v));
    }
    Ok(DcVolts {
        ground: netlist.ground,
        volts,
    })
}

fn r9(v: f64) -> f64 {
    (v * 1e9).round() / 1e9
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Session;

    fn missing() -> Error {
        Error::Invalid("missing field".into())
    }

    fn stamp(s: &mut Session, reference: &str, model: &str, value: &str) -> Result<(), Error> {
        s.execute(
            "component.field",
            json!({"reference":reference,"key":"sim.model","value":model}),
            None,
        )?;
        if !value.is_empty() {
            s.execute(
                "component.field",
                json!({"reference":reference,"key":"sim.value","value":value}),
                None,
            )?;
        }
        Ok(())
    }

    fn inductor_series_fixture() -> Result<Session, Error> {
        let mut s = Session::default();
        s.execute("net.create", json!({"name":"GND"}), None)?;
        s.execute("net.create", json!({"name":"VCC"}), None)?;
        s.execute("net.create", json!({"name":"MID"}), None)?;
        s.execute(
            "component.add",
            json!({"kind":"resistor","reference":"V1","position":{"x":0.0,"y":0.0}}),
            None,
        )?;
        s.execute(
            "component.add",
            json!({"kind":"inductor","reference":"L1","value":"1m","position":{"x":5.0,"y":0.0}}),
            None,
        )?;
        s.execute(
            "component.add",
            json!({"kind":"resistor","reference":"R1","value":"1k","position":{"x":10.0,"y":0.0}}),
            None,
        )?;
        s.execute(
            "netlist.import",
            json!({"nets":[
                {"name":"GND","pins":[{"reference":"V1","pin":"2"},{"reference":"R1","pin":"2"}]},
                {"name":"VCC","pins":[{"reference":"V1","pin":"1"},{"reference":"L1","pin":"1"}]},
                {"name":"MID","pins":[{"reference":"L1","pin":"2"},{"reference":"R1","pin":"1"}]},
            ]}),
            None,
        )?;
        stamp(&mut s, "V1", "V", "10")?;
        stamp(&mut s, "L1", "L", "1m")?;
        stamp(&mut s, "R1", "R", "")?;
        Ok(s)
    }

    #[test]
    fn divider_fixture_returns_five_volts_and_leaves_revision_alone() -> Result<(), Error> {
        let mut s = Session::default();
        s.execute("net.create", json!({"name":"GND"}), None)?;
        s.execute("net.create", json!({"name":"VCC"}), None)?;
        s.execute("net.create", json!({"name":"MID"}), None)?;
        s.execute(
            "component.add",
            json!({"kind":"resistor","reference":"V1","position":{"x":0.0,"y":0.0}}),
            None,
        )?;
        s.execute(
            "component.add",
            json!({"kind":"resistor","reference":"R1","value":"1k","position":{"x":5.0,"y":0.0}}),
            None,
        )?;
        s.execute(
            "component.add",
            json!({"kind":"resistor","reference":"R2","value":"1k","position":{"x":10.0,"y":0.0}}),
            None,
        )?;
        s.execute(
            "netlist.import",
            json!({"nets":[
                {"name":"GND","pins":[{"reference":"V1","pin":"2"},{"reference":"R2","pin":"2"}]},
                {"name":"VCC","pins":[{"reference":"V1","pin":"1"},{"reference":"R1","pin":"1"}]},
                {"name":"MID","pins":[{"reference":"R1","pin":"2"},{"reference":"R2","pin":"1"}]},
            ]}),
            None,
        )?;
        for (reference, model, value) in [("V1", "V", "10"), ("R1", "R", "1k"), ("R2", "R", "1k")] {
            stamp(
                &mut s,
                reference,
                model,
                if model == "V" { value } else { "" },
            )?;
        }
        let revision = s.revision;
        let out = s.execute("sim.dc", json!({}), None)?;
        assert_eq!(out["revision"], revision);
        let nets = out["result"]["nets"].as_array().ok_or_else(missing)?;
        let mid = nets
            .iter()
            .find(|n| n["name"] == "MID")
            .ok_or_else(missing)?;
        let volts = mid["volts"].as_f64().ok_or_else(missing)?;
        if (volts - 5.0).abs() > 1e-9 {
            return Err(Error::Invalid(format!("MID was {volts} V, wanted 5 V")));
        }
        Ok(())
    }

    #[test]
    fn a_capacitor_on_a_floating_net_does_not_break_dc_solve() -> Result<(), Error> {
        let mut s = Session::default();
        s.execute("net.create", json!({"name":"GND"}), None)?;
        s.execute("net.create", json!({"name":"VCC"}), None)?;
        s.execute("net.create", json!({"name":"MID"}), None)?;
        s.execute("net.create", json!({"name":"FLOAT"}), None)?;
        s.execute(
            "component.add",
            json!({"kind":"resistor","reference":"V1","position":{"x":0.0,"y":0.0}}),
            None,
        )?;
        s.execute(
            "component.add",
            json!({"kind":"resistor","reference":"R1","value":"1k","position":{"x":5.0,"y":0.0}}),
            None,
        )?;
        s.execute(
            "component.add",
            json!({"kind":"resistor","reference":"R2","value":"1k","position":{"x":10.0,"y":0.0}}),
            None,
        )?;
        s.execute(
            "component.add",
            json!({"kind":"capacitor","reference":"C1","value":"100n","position":{"x":15.0,"y":0.0}}),
            None,
        )?;
        s.execute(
            "netlist.import",
            json!({"nets":[
                {"name":"GND","pins":[{"reference":"V1","pin":"2"},{"reference":"R2","pin":"2"},{"reference":"C1","pin":"2"}]},
                {"name":"VCC","pins":[{"reference":"V1","pin":"1"},{"reference":"R1","pin":"1"}]},
                {"name":"MID","pins":[{"reference":"R1","pin":"2"},{"reference":"R2","pin":"1"}]},
                {"name":"FLOAT","pins":[{"reference":"C1","pin":"1"}]},
            ]}),
            None,
        )?;
        for (reference, model, value) in [
            ("V1", "V", "10"),
            ("R1", "R", "1k"),
            ("R2", "R", "1k"),
            ("C1", "C", "100n"),
        ] {
            stamp(
                &mut s,
                reference,
                model,
                if model == "V" || model == "C" {
                    value
                } else {
                    ""
                },
            )?;
        }
        let out = s.execute("sim.dc", json!({}), None)?;
        let nets = out["result"]["nets"].as_array().ok_or_else(missing)?;
        let mid = nets
            .iter()
            .find(|n| n["name"] == "MID")
            .ok_or_else(missing)?;
        let volts = mid["volts"].as_f64().ok_or_else(missing)?;
        if (volts - 5.0).abs() > 1e-9 {
            return Err(Error::Invalid(format!("MID was {volts} V, wanted 5 V")));
        }
        let spice = pcbcraft_io::spice_netlist(&s.project).map_err(Error::Invalid)?;
        if spice.contains("C1") {
            return Err(Error::Invalid(
                "floating capacitor must not appear in the DC netlist export".into(),
            ));
        }
        Ok(())
    }

    #[test]
    fn sim_pins_makes_a_part_with_more_pins_a_source() -> Result<(), Error> {
        let mut s = Session::default();
        s.execute(
            "component.add",
            json!({"kind":"resistor","reference":"R1","value":"1k","position":{"x":0.0,"y":0.0}}),
            None,
        )?;
        s.execute(
            "component.add",
            json!({"kind":"resistor","reference":"V1","position":{"x":5.0,"y":0.0}}),
            None,
        )?;
        s.execute(
            "netlist.import",
            json!({"nets":[
                {"name":"GND","pins":[{"reference":"V1","pin":"1"},{"reference":"R1","pin":"2"}]},
                {"name":"VCC","pins":[{"reference":"V1","pin":"2"},{"reference":"R1","pin":"1"}]},
            ]}),
            None,
        )?;
        for (reference, key, value) in [
            ("R1", "sim.model", "R"),
            ("V1", "sim.model", "V"),
            ("V1", "sim.value", "5"),
            ("V1", "sim.pins", "2,1"),
        ] {
            s.execute(
                "component.field",
                json!({"reference":reference,"key":key,"value":value}),
                None,
            )?;
        }
        let out = s.execute("sim.dc", json!({}), None)?;
        let vcc = out["result"]["nets"]
            .as_array()
            .and_then(|nets| nets.iter().find(|n| n["name"] == "VCC"))
            .and_then(|n| n["volts"].as_f64())
            .ok_or_else(missing)?;
        assert!((vcc - 5.0).abs() < 1e-9, "{vcc}");
        let spice = pcbcraft_io::spice_netlist(&s.project).map_err(Error::Invalid)?;
        assert!(spice.contains("V1 1 0 5.000000e0"), "{spice}");
        for bad in ["2", "2,2", "2,9"] {
            s.execute(
                "component.field",
                json!({"reference":"V1","key":"sim.pins","value":bad}),
                None,
            )?;
            let why = s
                .execute("sim.dc", json!({}), None)
                .err()
                .map(|e| e.to_string())
                .unwrap_or_default();
            assert!(why.contains("sim.pins"), "{bad}: {why}");
        }
        Ok(())
    }

    #[test]
    fn an_inductor_is_a_short_at_dc() -> Result<(), Error> {
        let mut s = inductor_series_fixture()?;
        let out = s.execute("sim.dc", json!({}), None)?;
        let elements = out["result"]["elements"].as_array().ok_or_else(missing)?;
        let l1 = elements
            .iter()
            .find(|e| e["name"] == "L1")
            .ok_or_else(missing)?;
        let amps = l1["amps"].as_f64().ok_or_else(missing)?;
        if (amps - 0.01).abs() > 1e-9 {
            return Err(Error::Invalid(format!("L1 was {amps} A, wanted 10 mA")));
        }
        let nets = out["result"]["nets"].as_array().ok_or_else(missing)?;
        let vcc = nets
            .iter()
            .find(|n| n["name"] == "VCC")
            .and_then(|n| n["volts"].as_f64())
            .ok_or_else(missing)?;
        let mid = nets
            .iter()
            .find(|n| n["name"] == "MID")
            .and_then(|n| n["volts"].as_f64())
            .ok_or_else(missing)?;
        if (vcc - mid).abs() > 1e-9 {
            return Err(Error::Invalid(format!(
                "0 V across L1 wanted equal VCC and MID, got {vcc} and {mid}"
            )));
        }
        Ok(())
    }

    #[test]
    fn an_inductor_across_a_source_is_refused_by_name() -> Result<(), Error> {
        let mut s = Session::default();
        s.execute("net.create", json!({"name":"GND"}), None)?;
        s.execute("net.create", json!({"name":"VCC"}), None)?;
        s.execute(
            "component.add",
            json!({"kind":"resistor","reference":"V1","position":{"x":0.0,"y":0.0}}),
            None,
        )?;
        s.execute(
            "component.add",
            json!({"kind":"inductor","reference":"L1","value":"1m","position":{"x":5.0,"y":0.0}}),
            None,
        )?;
        s.execute(
            "netlist.import",
            json!({"nets":[
                {"name":"GND","pins":[{"reference":"V1","pin":"2"},{"reference":"L1","pin":"2"}]},
                {"name":"VCC","pins":[{"reference":"V1","pin":"1"},{"reference":"L1","pin":"1"}]},
            ]}),
            None,
        )?;
        stamp(&mut s, "V1", "V", "10")?;
        stamp(&mut s, "L1", "L", "1m")?;
        let why = s
            .execute("sim.dc", json!({}), None)
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default();
        if !why.contains("V1") || !why.contains("L1") || !why.contains("loop") {
            return Err(Error::Invalid(format!(
                "wanted V1 and L1 named in a loop error, got: {why}"
            )));
        }
        Ok(())
    }

    #[test]
    fn two_inductors_in_parallel_are_refused_by_name() -> Result<(), Error> {
        let mut s = Session::default();
        s.execute("net.create", json!({"name":"GND"}), None)?;
        s.execute("net.create", json!({"name":"VCC"}), None)?;
        s.execute("net.create", json!({"name":"MID"}), None)?;
        s.execute(
            "component.add",
            json!({"kind":"resistor","reference":"V1","position":{"x":0.0,"y":0.0}}),
            None,
        )?;
        s.execute(
            "component.add",
            json!({"kind":"resistor","reference":"R1","value":"1k","position":{"x":5.0,"y":0.0}}),
            None,
        )?;
        s.execute(
            "component.add",
            json!({"kind":"inductor","reference":"L1","value":"1m","position":{"x":10.0,"y":0.0}}),
            None,
        )?;
        s.execute(
            "component.add",
            json!({"kind":"inductor","reference":"L2","value":"1m","position":{"x":15.0,"y":0.0}}),
            None,
        )?;
        s.execute(
            "netlist.import",
            json!({"nets":[
                {"name":"GND","pins":[{"reference":"V1","pin":"2"},{"reference":"L1","pin":"2"},{"reference":"L2","pin":"2"}]},
                {"name":"VCC","pins":[{"reference":"V1","pin":"1"},{"reference":"R1","pin":"1"}]},
                {"name":"MID","pins":[{"reference":"R1","pin":"2"},{"reference":"L1","pin":"1"},{"reference":"L2","pin":"1"}]},
            ]}),
            None,
        )?;
        stamp(&mut s, "V1", "V", "10")?;
        stamp(&mut s, "R1", "R", "")?;
        stamp(&mut s, "L1", "L", "1m")?;
        stamp(&mut s, "L2", "L", "1m")?;
        let why = s
            .execute("sim.dc", json!({}), None)
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default();
        if !why.contains("L1") || !why.contains("L2") || !why.contains("loop") {
            return Err(Error::Invalid(format!(
                "wanted L1 and L2 named in a loop error, got: {why}"
            )));
        }
        Ok(())
    }

    #[test]
    fn a_probe_reads_through_an_inductor() -> Result<(), Error> {
        let mut s = inductor_series_fixture()?;
        let mid = s
            .project
            .nets
            .iter()
            .find(|n| n.name == "MID")
            .map(|n| n.id)
            .ok_or_else(missing)?;
        let vcc = s
            .project
            .nets
            .iter()
            .find(|n| n.name == "VCC")
            .map(|n| n.id)
            .ok_or_else(missing)?;
        s.execute("probe.add", json!({"net": mid}), None)?;
        s.execute("probe.add", json!({"net": vcc}), None)?;
        let out = s.execute("probe.read", json!({}), None)?;
        assert_eq!(out["result"]["solved"], true);
        let probes = out["result"]["probes"].as_array().ok_or_else(missing)?;
        let mut volts = [0.0; 2];
        for (index, probe) in probes.iter().enumerate().take(2) {
            volts[index] = probe["volts"].as_f64().ok_or_else(missing)?;
        }
        if (volts[0] - volts[1]).abs() > 1e-9 {
            return Err(Error::Invalid(format!(
                "both sides of L1 wanted the same voltage, got {} and {}",
                volts[0], volts[1]
            )));
        }
        if (volts[0] - 10.0).abs() > 1e-9 {
            return Err(Error::Invalid(format!(
                "wanted 10 V after the short inductor, got {}",
                volts[0]
            )));
        }
        Ok(())
    }

    #[test]
    fn sim_dc_solves_zero_inductor_as_short() -> Result<(), Error> {
        let mut s = Session::default();
        s.execute("net.create", json!({"name":"GND"}), None)?;
        s.execute("net.create", json!({"name":"VCC"}), None)?;
        s.execute("net.create", json!({"name":"MID"}), None)?;
        s.execute(
            "component.add",
            json!({"kind":"resistor","reference":"V1","position":{"x":0.0,"y":0.0}}),
            None,
        )?;
        s.execute(
            "component.add",
            json!({"kind":"inductor","reference":"L1","value":"0R","position":{"x":5.0,"y":0.0}}),
            None,
        )?;
        s.execute(
            "component.add",
            json!({"kind":"resistor","reference":"R1","value":"1k","position":{"x":10.0,"y":0.0}}),
            None,
        )?;
        s.execute(
            "netlist.import",
            json!({"nets":[
                {"name":"GND","pins":[{"reference":"V1","pin":"2"},{"reference":"R1","pin":"2"}]},
                {"name":"VCC","pins":[{"reference":"V1","pin":"1"},{"reference":"L1","pin":"1"}]},
                {"name":"MID","pins":[{"reference":"L1","pin":"2"},{"reference":"R1","pin":"1"}]},
            ]}),
            None,
        )?;
        stamp(&mut s, "V1", "V", "10")?;
        stamp(&mut s, "L1", "L", "")?;
        stamp(&mut s, "R1", "R", "")?;
        let out = s.execute("sim.dc", json!({}), None)?;
        let nets = out["result"]["nets"].as_array().ok_or_else(missing)?;
        let vcc = nets
            .iter()
            .find(|n| n["name"] == "VCC")
            .and_then(|n| n["volts"].as_f64())
            .ok_or_else(missing)?;
        let mid = nets
            .iter()
            .find(|n| n["name"] == "MID")
            .and_then(|n| n["volts"].as_f64())
            .ok_or_else(missing)?;
        if (vcc - mid).abs() > 1e-9 {
            return Err(Error::Invalid(format!(
                "0 V across L1 wanted equal VCC and MID, got {vcc} and {mid}"
            )));
        }
        if (mid - 10.0).abs() > 1e-9 {
            return Err(Error::Invalid(format!(
                "wanted 10 V after the zero inductor short, got {mid} V on MID"
            )));
        }
        let why = pcbcraft_io::spice_netlist(&s.project)
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default();
        if !why.contains("L1") {
            return Err(Error::Invalid(format!(
                "spice export should still refuse zero L1, got: {why}"
            )));
        }
        Ok(())
    }

    #[test]
    fn sim_dc_solves_when_a_ferrite_has_no_readable_inductance() -> Result<(), Error> {
        let mut s = Session::default();
        s.execute("net.create", json!({"name":"GND"}), None)?;
        s.execute("net.create", json!({"name":"VCC"}), None)?;
        s.execute("net.create", json!({"name":"MID"}), None)?;
        s.execute(
            "component.add",
            json!({"kind":"resistor","reference":"V1","position":{"x":0.0,"y":0.0}}),
            None,
        )?;
        s.execute(
            "component.add",
            json!({"kind":"inductor","reference":"L1","value":"120R@100MHz","position":{"x":5.0,"y":0.0}}),
            None,
        )?;
        s.execute(
            "component.add",
            json!({"kind":"resistor","reference":"R1","value":"1k","position":{"x":10.0,"y":0.0}}),
            None,
        )?;
        s.execute(
            "netlist.import",
            json!({"nets":[
                {"name":"GND","pins":[{"reference":"V1","pin":"2"},{"reference":"R1","pin":"2"}]},
                {"name":"VCC","pins":[{"reference":"V1","pin":"1"},{"reference":"L1","pin":"1"}]},
                {"name":"MID","pins":[{"reference":"L1","pin":"2"},{"reference":"R1","pin":"1"}]},
            ]}),
            None,
        )?;
        stamp(&mut s, "V1", "V", "10")?;
        stamp(&mut s, "L1", "L", "")?;
        stamp(&mut s, "R1", "R", "")?;
        let out = s.execute("sim.dc", json!({}), None)?;
        let nets = out["result"]["nets"].as_array().ok_or_else(missing)?;
        let mid = nets
            .iter()
            .find(|n| n["name"] == "MID")
            .ok_or_else(missing)?;
        let volts = mid["volts"].as_f64().ok_or_else(missing)?;
        if (volts - 10.0).abs() > 1e-9 {
            return Err(Error::Invalid(format!(
                "wanted 10 V across the short ferrite, got {volts} V on MID"
            )));
        }
        let why = pcbcraft_io::spice_netlist(&s.project)
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default();
        if !why.contains("L1") {
            return Err(Error::Invalid(format!(
                "spice export should still refuse L1, got: {why}"
            )));
        }
        Ok(())
    }

    #[test]
    fn export_and_sim_dc_share_one_builder() -> Result<(), Error> {
        let mut s = inductor_series_fixture()?;
        let built = pcbcraft_io::build_schematic_netlist(&s.project).map_err(Error::Invalid)?;
        let spice = pcbcraft_io::spice_netlist(&s.project).map_err(Error::Invalid)?;
        if !spice.contains("L1") {
            return Err(Error::Invalid("export omitted the inductor".into()));
        }
        let out = s.execute("sim.dc", json!({}), None)?;
        let elements = out["result"]["elements"].as_array().ok_or_else(missing)?;
        let names: Vec<&str> = elements.iter().filter_map(|e| e["name"].as_str()).collect();
        let built_names: Vec<&str> = built.net.elements().iter().map(|e| e.name()).collect();
        if names != built_names {
            return Err(Error::Invalid(format!(
                "sim.dc names {names:?}, netlist builder names {built_names:?}"
            )));
        }
        Ok(())
    }
}
