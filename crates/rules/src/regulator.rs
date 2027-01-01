//! Linear regulator thermal and load checks for parts of kind `ldo`.
//!
//! # Rules
//! - Codes: `regulator_overheat`, `regulator_overload`, `regulator_not_checked`.
//! - A missing or unreadable value is never zero; it is listed in `regulator_not_checked`.
//! - Range and `vin <= vout` errors from `ldo_thermal` are reported as not checked.
//!
//! # Dependencies
//! - crates/calc/src/components.rs (`ldo_thermal`)
//! - crates/doc/src/regulator.rs (field keys and parsing)
//! - crates/doc/src/component_kind.rs (`kind_matches`)

use super::{Finding, FindingMarkers};
use pcbcraft_calc::Error as CalcError;
use pcbcraft_calc::components::{self, LdoThermal};
use pcbcraft_doc::regulator::{
    FIELD_AMBIENT, FIELD_ILOAD, FIELD_IOUT_MAX, FIELD_IQ, FIELD_THETA_JA, FIELD_TJ_MAX, FIELD_VIN,
    FIELD_VOUT, FieldRead, RegulatorInputs,
};
use pcbcraft_doc::{Component, Project, kind_matches};

fn ok_value(read: &FieldRead) -> Option<f64> {
    match read {
        FieldRead::Ok(v) => Some(*v),
        _ => None,
    }
}

fn collect_missing(inputs: &RegulatorInputs) -> Vec<(String, String)> {
    let rows = [
        (FIELD_VIN, &inputs.vin),
        (FIELD_VOUT, &inputs.vout),
        (FIELD_ILOAD, &inputs.iload),
        (FIELD_IQ, &inputs.iq),
        (FIELD_AMBIENT, &inputs.ambient),
        (FIELD_THETA_JA, &inputs.theta_ja),
        (FIELD_TJ_MAX, &inputs.tj_max),
        (FIELD_IOUT_MAX, &inputs.iout_max),
    ];
    let mut out = vec![];
    for (key, read) in rows {
        match read {
            FieldRead::Missing => {
                out.push((RegulatorInputs::label(key).to_string(), "not set".into()))
            }
            FieldRead::Unreadable => out.push((
                RegulatorInputs::label(key).to_string(),
                "not a number".into(),
            )),
            FieldRead::Ok(_) => {}
        }
    }
    out
}

fn calc_problem(err: &CalcError) -> Option<String> {
    match err {
        CalcError::OutOfRange {
            input,
            min,
            max,
            given,
        } => Some(format!(
            "{} {:.4} is outside {:.4} to {:.4}",
            input, given, min, max
        )),
        CalcError::Invalid(message) => Some(message.clone()),
    }
}

fn thermal_args(inputs: &RegulatorInputs) -> Option<LdoThermal> {
    Some(LdoThermal {
        vin: ok_value(&inputs.vin)?,
        vout: ok_value(&inputs.vout)?,
        iout: ok_value(&inputs.iload)?,
        iq: ok_value(&inputs.iq)?,
        theta_ja: ok_value(&inputs.theta_ja)?,
        ambient: ok_value(&inputs.ambient)?,
        tj_max: ok_value(&inputs.tj_max)?,
    })
}

/// ERC findings for linear regulators on the schematic.
pub(crate) fn regulator_findings(project: &Project) -> Vec<Finding> {
    let mut out = vec![];
    for c in &project.components {
        if !kind_matches(&c.kind, "ldo") {
            continue;
        }
        out.extend(findings_for_part(project, c));
    }
    out
}

fn findings_for_part(project: &Project, c: &Component) -> Vec<Finding> {
    let inputs = RegulatorInputs::from_component(c);
    let mut problems = collect_missing(&inputs);

    if let Some(args) = thermal_args(&inputs)
        && let Err(err) = components::ldo_thermal(args)
        && let Some(reason) = calc_problem(&err)
    {
        problems.push(("thermal check".into(), reason));
    }

    if !problems.is_empty() {
        let parts: Vec<String> = problems
            .iter()
            .map(|(name, why)| format!("{name} ({why})"))
            .collect();
        return vec![Finding {
            code: "regulator_not_checked",
            severity: project.rule_severity("regulator_not_checked", "info"),
            message: format!(
                "{} regulator not checked: {}",
                c.reference,
                parts.join("; ")
            ),
            objects: vec![c.id],
            hint: None,
            markers: FindingMarkers::default(),
        }];
    }

    let Some(args) = thermal_args(&inputs) else {
        return vec![];
    };
    let Ok(out) = components::ldo_thermal(args) else {
        return vec![];
    };

    let mut findings = vec![];
    if out.headroom < 0.0 {
        let tj = out.tj;
        let limit = ok_value(&inputs.tj_max).unwrap_or(0.0);
        findings.push(Finding {
            code: "regulator_overheat",
            severity: project.rule_severity("regulator_overheat", "warning"),
            message: format!(
                "{} junction temperature is {:.1} C, above the {:.1} C rating",
                c.reference, tj, limit
            ),
            objects: vec![c.id],
            hint: Some(
                "Lower the drop, the load or the thermal resistance, or pick a part with a higher rating.".into(),
            ),
            markers: FindingMarkers::default(),
        });
    }

    if let (Some(load), Some(rating)) = (ok_value(&inputs.iload), ok_value(&inputs.iout_max))
        && load > rating
    {
        findings.push(Finding {
            code: "regulator_overload",
            severity: project.rule_severity("regulator_overload", "warning"),
            message: format!(
                "{} load is {:.3} A, above the {:.3} A rated output",
                c.reference, load, rating
            ),
            objects: vec![c.id],
            hint: Some(
                "Lower the load, raise the rating or use a part that can supply the current."
                    .into(),
            ),
            markers: FindingMarkers::default(),
        });
    }

    findings
}

#[cfg(test)]
mod tests {
    use super::*;
    use pcbcraft_doc::{Component, ComponentField, Pin};
    use pcbcraft_geom::Point;

    fn ldo_with_fields(fields: Vec<(&str, &str)>) -> Component {
        Component {
            id: 1,
            reference: "U1".into(),
            value: "LDO".into(),
            kind: "ldo".into(),
            position: Point::default(),
            rotation: 0.0,
            pins: vec![Pin {
                number: "1".into(),
                name: "IN".into(),
                offset: Point::default(),
                net: None,
                electrical_type: "power_in".into(),
                direction: None,
                unit: 1,
                appearances: Default::default(),
            }],
            units: vec![],
            library_symbol: None,
            library_footprint: None,
            fields: fields
                .into_iter()
                .map(|(key, value)| ComponentField {
                    key: key.into(),
                    value: value.into(),
                })
                .collect(),
            sheet: 0,
            compliance: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
            instance: Default::default(),
            part: None,
            prototype: Default::default(),
            sourcing: Default::default(),
        }
    }

    fn full_hot_fields() -> Vec<(&'static str, &'static str)> {
        vec![
            (FIELD_VIN, "12"),
            (FIELD_VOUT, "3.3"),
            (FIELD_ILOAD, "1"),
            (FIELD_IQ, "0.005"),
            (FIELD_AMBIENT, "25"),
            (FIELD_THETA_JA, "65"),
            (FIELD_TJ_MAX, "125"),
            (FIELD_IOUT_MAX, "1.5"),
        ]
    }

    #[test]
    fn a_hot_regulator_reports_its_junction_temperature() -> Result<(), String> {
        let project = Project {
            components: vec![ldo_with_fields(full_hot_fields())],
            ..Default::default()
        };
        let finding = regulator_findings(&project)
            .into_iter()
            .find(|f| f.code == "regulator_overheat")
            .ok_or("expected overheat finding")?;
        assert!(
            finding.message.contains("junction temperature"),
            "message names junction temperature: {}",
            finding.message
        );
        assert!(
            finding.message.contains('C'),
            "message gives a temperature in Celsius: {}",
            finding.message
        );
        Ok(())
    }

    #[test]
    fn a_light_load_reports_nothing() -> Result<(), String> {
        let mut fields = full_hot_fields();
        fields[2] = (FIELD_ILOAD, "0.01");
        let project = Project {
            components: vec![ldo_with_fields(fields)],
            ..Default::default()
        };
        assert!(
            regulator_findings(&project).is_empty(),
            "a light load should be clean"
        );
        Ok(())
    }

    #[test]
    fn a_missing_value_is_named_and_not_checked() -> Result<(), String> {
        let fields: Vec<(&str, &str)> = full_hot_fields()
            .into_iter()
            .filter(|(key, _)| *key != FIELD_VIN)
            .collect();
        let project = Project {
            components: vec![ldo_with_fields(fields)],
            ..Default::default()
        };
        let finding = regulator_findings(&project)
            .into_iter()
            .find(|f| f.code == "regulator_not_checked")
            .ok_or("expected not checked finding")?;
        assert!(
            finding.message.contains("input voltage"),
            "names the missing field: {}",
            finding.message
        );
        assert!(
            !regulator_findings(&project)
                .iter()
                .any(|f| f.code == "regulator_overheat"),
            "missing input is not treated as zero degrees"
        );
        Ok(())
    }

    #[test]
    fn load_above_the_rating_is_reported() -> Result<(), String> {
        let mut fields = full_hot_fields();
        fields[2] = (FIELD_ILOAD, "0.01");
        fields[7] = (FIELD_IOUT_MAX, "0.005");
        let project = Project {
            components: vec![ldo_with_fields(fields)],
            ..Default::default()
        };
        let finding = regulator_findings(&project)
            .into_iter()
            .find(|f| f.code == "regulator_overload")
            .ok_or("expected overload finding")?;
        assert!(
            finding.message.contains("rated output"),
            "message names the rating: {}",
            finding.message
        );
        Ok(())
    }
}
