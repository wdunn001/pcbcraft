//! Issue #3195: simulation module headers state that DC accepts a zero value inductor.

const SCHEMATIC_SIM: &str = include_str!("../src/schematic_sim.rs");
const ENGINE_SIM: &str = include_str!("../../engine/src/sim.rs");

fn module_header_doc(src: &str) -> Result<String, String> {
    let lines: Vec<&str> = src
        .lines()
        .take_while(|line| line.starts_with("//!"))
        .collect();
    if lines.is_empty() {
        return Err("source has no //! module header".into());
    }
    Ok(lines.join("\n"))
}

fn assert_dc_header_mentions_zero_and_unreadable_inductors(
    header: &str,
    label: &str,
) -> Result<(), String> {
    if !header.contains("0R") {
        return Err(format!(
            "{label} must mention a zero value inductor such as 0R"
        ));
    }
    if !header.contains("unreadable") {
        return Err(format!(
            "{label} must mention an inductor with unreadable inductance at DC"
        ));
    }
    if !header.contains("short") {
        return Err(format!("{label} must say an inductor is a short at DC"));
    }
    Ok(())
}

#[test]
fn newcomer_reads_schematic_sim_header_and_sees_zero_value_inductor_for_dc() -> Result<(), String> {
    let header = module_header_doc(SCHEMATIC_SIM)?;
    assert_dc_header_mentions_zero_and_unreadable_inductors(
        &header,
        "schematic_sim.rs module header",
    )
}

#[test]
fn newcomer_reads_engine_sim_header_and_sees_zero_value_inductor_for_dc() -> Result<(), String> {
    let header = module_header_doc(ENGINE_SIM)?;
    assert_dc_header_mentions_zero_and_unreadable_inductors(&header, "engine sim.rs module header")
}

#[test]
fn dc_netlist_and_solve_behaviour_unchanged_after_header_only_edit() -> Result<(), String> {
    use pcbcraft_engine::{Error, Session};
    use serde_json::json;

    fn stamp(s: &mut Session, reference: &str, model: &str, value: &str) -> Result<(), Error> {
        s.execute(
            "component.field",
            json!({"reference": reference, "key": "sim.model", "value": model}),
            None,
        )?;
        if !value.is_empty() {
            s.execute(
                "component.field",
                json!({"reference": reference, "key": "sim.value", "value": value}),
                None,
            )?;
        }
        Ok(())
    }

    let mut s = Session::default();
    s.execute("net.create", json!({"name": "GND"}), None)
        .map_err(|e| e.to_string())?;
    s.execute("net.create", json!({"name": "VCC"}), None)
        .map_err(|e| e.to_string())?;
    s.execute("net.create", json!({"name": "MID"}), None)
        .map_err(|e| e.to_string())?;
    s.execute(
        "component.add",
        json!({"kind": "resistor", "reference": "V1", "position": {"x": 0.0, "y": 0.0}}),
        None,
    )
    .map_err(|e| e.to_string())?;
    s.execute(
        "component.add",
        json!({
            "kind": "inductor",
            "reference": "L1",
            "value": "0R",
            "position": {"x": 5.0, "y": 0.0}
        }),
        None,
    )
    .map_err(|e| e.to_string())?;
    s.execute(
        "component.add",
        json!({
            "kind": "resistor",
            "reference": "R1",
            "value": "1k",
            "position": {"x": 10.0, "y": 0.0}
        }),
        None,
    )
    .map_err(|e| e.to_string())?;
    s.execute(
        "netlist.import",
        json!({"nets": [
            {"name": "GND", "pins": [{"reference": "V1", "pin": "2"}, {"reference": "R1", "pin": "2"}]},
            {"name": "VCC", "pins": [{"reference": "V1", "pin": "1"}, {"reference": "L1", "pin": "1"}]},
            {"name": "MID", "pins": [{"reference": "L1", "pin": "2"}, {"reference": "R1", "pin": "1"}]},
        ]}),
        None,
    )
    .map_err(|e| e.to_string())?;
    stamp(&mut s, "V1", "V", "10").map_err(|e| e.to_string())?;
    stamp(&mut s, "L1", "L", "").map_err(|e| e.to_string())?;
    stamp(&mut s, "R1", "R", "").map_err(|e| e.to_string())?;
    let out = s
        .execute("sim.dc", json!({}), None)
        .map_err(|e| e.to_string())?;
    let nets = out["result"]["nets"]
        .as_array()
        .ok_or_else(|| "sim.dc result missing nets".to_string())?;
    let mid = nets
        .iter()
        .find(|n| n["name"] == "MID")
        .and_then(|n| n["volts"].as_f64())
        .ok_or_else(|| "wanted MID voltage in sim.dc output".to_string())?;
    if (mid - 10.0).abs() > 1e-9 {
        return Err(format!(
            "wanted 10 V on MID with zero inductor short at DC, got {mid} V"
        ));
    }
    Ok(())
}
