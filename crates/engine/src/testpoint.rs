//! Test point expected readings compared to the DC solution.
//!
//! # Rules
//! - A test point with `Expected reading` set raises `testpoint_reading` when the solved voltage
//!   on its net is outside the same band as a probe target at that voltage with one percent
//!   tolerance (including the absolute floor at 0 V).
//! - When the pin has no net, or the net has no solved voltage, the same code says the reading
//!   was not checked.
//! - When the solve cannot run, the check stays quiet.
//!
//! # Dependencies
//! - crates/doc/src/test_point.rs
//! - crates/engine/src/sim.rs
//! - crates/io/src/schematic_sim.rs
//!
//! # Do not
//! - Invent a voltage when the solve fails.

use super::*;
use pcbcraft_doc::{
    EXPECTED_READING_FIELD, ProbeExpect, component_is_test_point, parse_expected_reading_volts,
    plain_volts,
};
const CODE: &str = "testpoint_reading";
const TOLERANCE_PERCENT: f64 = 1.0;

/// `testpoint_reading` findings for test points whose reading mismatches or cannot be checked.
pub(super) fn findings(p: &Project) -> Vec<Value> {
    if p.rule_disabled(CODE) {
        return Vec::new();
    }
    let Ok(dc) = super::sim::solve_volts(p) else {
        return Vec::new();
    };
    let severity = p.rule_severity(CODE, "warning");
    let mut out = Vec::new();
    for c in &p.components {
        if !component_is_test_point(c) {
            continue;
        }
        let Some(text) = c.field(EXPECTED_READING_FIELD) else {
            continue;
        };
        let Ok(expected) = parse_expected_reading_volts(text) else {
            continue;
        };
        let Ok(range) = ProbeExpect::from_target(expected, TOLERANCE_PERCENT) else {
            continue;
        };
        let Some(net) = c.pins.iter().find_map(|pin| pin.net.filter(|n| *n != 0)) else {
            let objects = vec![c.id];
            if !p.rule_excluded(CODE, &objects) && !p.rule_region_excluded(CODE, &objects) {
                out.push(super::check_finding_json(
                    CODE,
                    &severity,
                    &format!(
                        "{} reading not checked: the pin is not on a net.",
                        c.reference,
                    ),
                    objects,
                    Some("Connect the test point pin to a net in the schematic."),
                ));
            }
            continue;
        };
        let Some(volts) = dc.volts.get(&net).copied() else {
            let objects = vec![c.id];
            if !p.rule_excluded(CODE, &objects) && !p.rule_region_excluded(CODE, &objects) {
                out.push(super::check_finding_json(
                    CODE,
                    &severity,
                    &format!(
                        "{} reading not checked: Net {} is not part of the solved circuit; connect it to a source or a resistor.",
                        c.reference,
                        p.net_name(net),
                    ),
                    objects,
                    Some(
                        "Extend the net into the simulated circuit, or change the Expected reading field.",
                    ),
                ));
            }
            continue;
        };
        if range.contains(volts) {
            continue;
        }
        let objects = vec![c.id];
        if p.rule_excluded(CODE, &objects) || p.rule_region_excluded(CODE, &objects) {
            continue;
        }
        out.push(super::check_finding_json(
            CODE,
            &severity,
            &format!(
                "{} should read near {} V but the DC solution has {} V on {}",
                c.reference,
                plain_volts(expected),
                plain_volts(volts),
                p.net_name(net),
            ),
            objects,
            Some("Check the circuit or change the Expected reading field on this test point."),
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Session;

    fn divider_with_test_point() -> Result<Session, Error> {
        let mut s = Session::default();
        s.project.auto_sync = false;
        for name in ["GND", "VCC", "MID"] {
            s.execute("net.create", json!({"name": name}), None)?;
        }
        for (reference, value, x, kind) in [
            ("V1", "", 0.0, "resistor"),
            ("R1", "1k", 5.0, "resistor"),
            ("R2", "1k", 10.0, "resistor"),
            ("TP1", "TP", 15.0, "test_point"),
        ] {
            let mut params =
                json!({"kind": kind, "reference": reference, "position": {"x": x, "y": 0.0}});
            if !value.is_empty() {
                params["value"] = json!(value);
            }
            s.execute("component.add", params, None)?;
        }
        s.execute(
            "netlist.import",
            json!({"nets":[
                {"name":"GND","pins":[{"reference":"V1","pin":"2"},{"reference":"R2","pin":"2"}]},
                {"name":"VCC","pins":[{"reference":"V1","pin":"1"},{"reference":"R1","pin":"1"}]},
                {"name":"MID","pins":[{"reference":"R1","pin":"2"},{"reference":"R2","pin":"1"}]},
            ]}),
            None,
        )?;
        for (reference, model) in [("V1", "V"), ("R1", "R"), ("R2", "R")] {
            s.execute(
                "component.field",
                json!({"reference":reference,"key":"sim.model","value":model}),
                None,
            )?;
        }
        s.execute(
            "component.field",
            json!({"reference":"V1","key":"sim.value","value":"10"}),
            None,
        )?;
        Ok(s)
    }

    fn reading_findings(s: &Session) -> Vec<Value> {
        s.checks()["drc"]
            .as_array()
            .map(|all| all.iter().filter(|f| f["code"] == CODE).cloned().collect())
            .unwrap_or_default()
    }

    fn net_id(s: &Session, name: &str) -> Result<Id, Error> {
        s.project
            .nets
            .iter()
            .find(|n| n.name == name)
            .map(|n| n.id)
            .ok_or_else(|| Error::Invalid(format!("net {name} missing")))
    }

    fn component_id(s: &Session, reference: &str) -> Result<Id, Error> {
        s.project
            .components
            .iter()
            .find(|c| c.reference == reference)
            .map(|c| c.id)
            .ok_or_else(|| Error::Invalid(format!("component {reference} missing")))
    }

    #[test]
    fn test_point_with_expected_reading_validates_against_the_dc_solution() -> Result<(), Error> {
        let mut s = divider_with_test_point()?;
        s.execute(
            "net.connect",
            json!({"net": net_id(&s, "MID")?, "pins":[{"component": component_id(&s, "TP1")?, "pin":"1"}]}),
            None,
        )?;
        s.execute(
            "component.field",
            json!({"reference":"TP1","key": EXPECTED_READING_FIELD,"value":"5"}),
            None,
        )?;
        assert!(reading_findings(&s).is_empty(), "5 V matches the mid rail");
        s.execute(
            "component.field",
            json!({"reference":"TP1","key": EXPECTED_READING_FIELD,"value":"3"}),
            None,
        )?;
        assert_eq!(reading_findings(&s).len(), 1);
        Ok(())
    }

    #[test]
    fn a_zero_volt_expected_reading_uses_the_absolute_floor_on_a_live_net() -> Result<(), Error> {
        let mut s = divider_with_test_point()?;
        s.execute(
            "net.connect",
            json!({"net": net_id(&s, "MID")?, "pins":[{"component": component_id(&s, "TP1")?, "pin":"1"}]}),
            None,
        )?;
        s.execute(
            "component.field",
            json!({"reference":"TP1","key": EXPECTED_READING_FIELD,"value":"0"}),
            None,
        )?;
        s.execute(
            "component.field",
            json!({"reference":"V1","key":"sim.value","value":"0.08"}),
            None,
        )?;
        assert!(
            reading_findings(&s).is_empty(),
            "0.04 V on MID should sit inside the absolute floor band around 0 V"
        );
        s.execute(
            "component.field",
            json!({"reference":"V1","key":"sim.value","value":"0.12"}),
            None,
        )?;
        assert_eq!(
            reading_findings(&s).len(),
            1,
            "0.06 V on MID should be outside the absolute floor band around 0 V"
        );
        Ok(())
    }

    #[test]
    fn a_test_point_with_no_connected_pin_is_told_the_reading_was_not_checked() -> Result<(), Error>
    {
        let mut s = divider_with_test_point()?;
        s.execute(
            "component.field",
            json!({"reference":"TP1","key": EXPECTED_READING_FIELD,"value":"5"}),
            None,
        )?;
        let findings = reading_findings(&s);
        assert_eq!(findings.len(), 1);
        let message = findings[0]["message"]
            .as_str()
            .ok_or_else(|| Error::Invalid("finding message missing".into()))?;
        assert!(message.contains("TP1"), "{message}");
        assert!(message.contains("not checked"), "{message}");
        assert!(message.contains("not on a net"), "{message}");
        Ok(())
    }

    #[test]
    fn a_test_point_on_an_unsolved_net_is_told_the_reading_was_not_checked() -> Result<(), Error> {
        let mut s = divider_with_test_point()?;
        s.execute("net.create", json!({"name": "FLOAT"}), None)?;
        s.execute(
            "net.connect",
            json!({"net": net_id(&s, "FLOAT")?, "pins":[{"component": component_id(&s, "TP1")?, "pin":"1"}]}),
            None,
        )?;
        s.execute(
            "component.field",
            json!({"reference":"TP1","key": EXPECTED_READING_FIELD,"value":"5"}),
            None,
        )?;
        let findings = reading_findings(&s);
        assert_eq!(findings.len(), 1);
        let message = findings[0]["message"]
            .as_str()
            .ok_or_else(|| Error::Invalid("finding message missing".into()))?;
        assert!(message.contains("TP1"), "{message}");
        assert!(message.contains("not checked"), "{message}");
        assert!(message.contains("FLOAT"), "{message}");
        assert!(message.contains("solved circuit"), "{message}");
        Ok(())
    }

    #[test]
    fn bad_expected_reading_text_is_refused_on_a_test_point() -> Result<(), Error> {
        let mut s = divider_with_test_point()?;
        assert!(
            s.execute(
                "component.field",
                json!({"reference":"TP1","key": EXPECTED_READING_FIELD,"value":"not-a-voltage"}),
                None,
            )
            .is_err()
        );
        Ok(())
    }

    #[test]
    fn components_update_refuses_non_voltage_expected_reading_on_a_test_point_and_leaves_project_unchanged()
    -> Result<(), Error> {
        let mut s = divider_with_test_point()?;
        let id = s
            .project
            .components
            .iter()
            .find(|c| c.reference == "TP1")
            .map(|c| c.id)
            .ok_or_else(missing)?;
        let before = s.inspect()["project"].clone();
        assert!(
            s.execute(
                "components.update",
                json!({"updates":[{"id":id,"field":{"key":EXPECTED_READING_FIELD,"value":"high"}}]}),
                None,
            )
            .is_err()
        );
        assert_eq!(s.inspect()["project"], before);
        Ok(())
    }
}
