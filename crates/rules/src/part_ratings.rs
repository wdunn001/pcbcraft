//! Supply totals and logic high warnings from cited built-in part limits.
//!
//! # Rules
//! - Ratings come only from embedded cited part files matched by MPN or id.
//! - Parts without a cited supply current are named unknown and add nothing to the sum.
//! - Logic checks use the load supply pin voltage and the driver IO supply voltage.
//!
//! # Dependencies
//! - crates/library/src/builtin_part (`load_builtin`, `PartLimitsToml`)
//! - crates/rules/src/lib.rs (`Finding`, `is_ground_name`)
use crate::{Finding, FindingMarkers};
use pcbcraft_doc::{Component, Id, Pin, Project};
use pcbcraft_library::builtin_part::parse::PartFile;
use pcbcraft_library::{builtin_ids, load_builtin};
use std::collections::BTreeSet;

fn push(
    project: &Project,
    out: &mut Vec<Finding>,
    code: &'static str,
    default: &str,
    message: String,
    objects: Vec<Id>,
) {
    if project.rule_disabled(code) {
        return;
    }
    if project.rule_excluded(code, &objects) || project.rule_region_excluded(code, &objects) {
        return;
    }
    out.push(Finding {
        code,
        severity: project.rule_severity(code, default),
        message,
        objects,
        hint: None,
        markers: FindingMarkers::default(),
    });
}

fn cited_part(component: &Component) -> Option<PartFile> {
    let mut keys = Vec::new();
    if !component.value.is_empty() {
        keys.push(component.value.as_str());
    }
    if let Some(mpn) = component.field("MPN") {
        keys.push(mpn);
    }
    if !component.sourcing.mpn.is_empty() {
        keys.push(component.sourcing.mpn.as_str());
    }
    for id in builtin_ids() {
        let Ok(file) = load_builtin(id) else {
            continue;
        };
        for key in &keys {
            if key.eq_ignore_ascii_case(&file.part.mpn) || key.eq_ignore_ascii_case(&file.part.id) {
                return Some(file);
            }
        }
    }
    None
}

fn parse_voltage_volts(text: &str) -> Option<f64> {
    let upper = text.trim().to_ascii_uppercase();
    if upper.is_empty() || upper.contains("VDD") {
        return None;
    }
    let trimmed = upper.trim_end_matches('V').trim();
    trimmed
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && *v > 0.0)
}

fn parse_vdd_fraction(text: &str) -> Option<f64> {
    let mut s = text.trim().to_ascii_uppercase();
    s.retain(|c| !c.is_whitespace());
    if !s.ends_with("VDD") {
        return None;
    }
    let num = s.strip_suffix("VDD")?;
    let f = num.parse::<f64>().ok()?;
    if f.is_finite() && f > 0.0 && f < 1.5 {
        Some(f)
    } else {
        None
    }
}

fn parse_current_amps(text: &str) -> Option<f64> {
    let s = text.trim().to_ascii_lowercase().replace(' ', "");
    if s.is_empty() {
        return None;
    }
    let (num, scale) = if let Some(stripped) = s.strip_suffix("ma") {
        (stripped, 1e-3)
    } else if let Some(stripped) = s.strip_suffix('a') {
        (stripped, 1.0)
    } else {
        return None;
    };
    let v = num.parse::<f64>().ok()?;
    if v.is_finite() && v > 0.0 {
        Some(v * scale)
    } else {
        None
    }
}

fn nominal_volts_from_net_name(name: &str) -> Option<f64> {
    let upper = name.trim().to_ascii_uppercase();
    if upper.contains("GND")
        || upper.contains("VSS")
        || upper.contains("AGND")
        || upper.contains("DGND")
        || upper == "0V"
    {
        return None;
    }
    let mut s = upper;
    if let Some(rest) = s.strip_prefix('+') {
        s = rest.to_string();
    }
    if let Some(idx) = s.find('V') {
        let digits = &s[..idx];
        if digits.contains('.') {
            return parse_voltage_volts(digits);
        }
        if digits.len() == 2 && digits.chars().all(|c| c.is_ascii_digit()) {
            let tens = digits.chars().next()? as u8 - b'0';
            let ones = digits.chars().nth(1)? as u8 - b'0';
            return Some(f64::from(tens) + f64::from(ones) / 10.0);
        }
        if digits.len() == 1 {
            return parse_voltage_volts(digits);
        }
    }
    None
}

fn net_nominal_volts(project: &Project, net: Id) -> Option<f64> {
    nominal_volts_from_net_name(&project.net_name(net))
}

fn supply_consumer_kind(kind: &str) -> bool {
    !matches!(
        kind,
        "capacitor" | "resistor" | "inductor" | "fuse" | "jumper" | "testpoint"
    )
}

fn pin_kind_str(pin: &Pin) -> &str {
    pin.electrical_type.as_str()
}

fn driver_high_volts(project: &Project, component: &Component) -> Option<f64> {
    let mut rails = Vec::new();
    for pin in &component.pins {
        if pin_kind_str(pin) != "power_in" && pin_kind_str(pin) != "power_out" {
            continue;
        }
        let Some(net) = pin.net else {
            continue;
        };
        if is_ground_pin_net(project, net) {
            continue;
        }
        if let Some(v) = net_nominal_volts(project, net) {
            rails.push(v);
        }
    }
    rails.into_iter().reduce(f64::max)
}

fn is_ground_pin_net(project: &Project, net: Id) -> bool {
    crate::is_ground_name(&project.net_name(net))
}

fn input_threshold_volts(
    limits: &pcbcraft_library::builtin_part::parse::PartLimitsToml,
    vdd: f64,
) -> Option<f64> {
    if let Some(f) = parse_vdd_fraction(&limits.vih_min) {
        return Some(f * vdd);
    }
    parse_voltage_volts(&limits.vih_min)
}

fn is_power_supply_net(project: &Project, net: Id) -> bool {
    if is_ground_pin_net(project, net) {
        return false;
    }
    let name = project.net_name(net);
    if Project::is_power_net_name(&name) {
        return !is_ground_pin_net(project, net);
    }
    project.components.iter().any(|c| {
        c.pins.iter().any(|p| {
            p.net == Some(net)
                && (p.electrical_type == "power_in" || p.electrical_type == "power_out")
        })
    })
}

fn components_on_net<'a>(project: &'a Project, net: Id) -> Vec<&'a Component> {
    project
        .components
        .iter()
        .filter(|c| c.pins.iter().any(|p| p.net == Some(net)))
        .collect()
}

fn format_amps(amps: f64) -> String {
    if amps >= 1.0 {
        format!("{amps:.2} A")
    } else {
        format!("{:.0} mA", amps * 1000.0)
    }
}

fn supply_current_findings(project: &Project) -> Vec<Finding> {
    let mut out = Vec::new();
    for net in &project.nets {
        if !is_power_supply_net(project, net.id) || is_ground_pin_net(project, net.id) {
            continue;
        }
        let mut sum = 0.0;
        let mut led_count = 0u32;
        let mut unknown = BTreeSet::new();
        let mut objects = vec![net.id];
        for component in components_on_net(project, net.id) {
            if !component
                .pins
                .iter()
                .any(|p| p.net == Some(net.id) && p.electrical_type == "power_in")
            {
                continue;
            }
            if !supply_consumer_kind(&component.kind) {
                continue;
            }
            let Some(part) = cited_part(component) else {
                unknown.insert(component.reference.clone());
                objects.push(component.id);
                continue;
            };
            if let Some(amps) = parse_current_amps(&part.limits.idd_white_max) {
                sum += amps;
                led_count += 1;
                objects.push(component.id);
            } else if part.part.dock_category == "led" || part.limits.idd_white_max.is_empty() {
                unknown.insert(component.reference.clone());
                objects.push(component.id);
            }
        }
        if led_count == 0 && unknown.is_empty() {
            continue;
        }
        let mut parts = Vec::new();
        if led_count > 0 {
            parts.push(format!(
                "{} addressable LED(s) cited at {} each ({})",
                led_count,
                format_amps(sum / f64::from(led_count.max(1))),
                format_amps(sum)
            ));
        }
        if !unknown.is_empty() {
            parts.push(format!(
                "unknown load: {}",
                unknown.iter().cloned().collect::<Vec<_>>().join(", ")
            ));
        }
        let message = format!("{}: {}", project.net_name(net.id), parts.join("; "));
        push(
            project,
            &mut out,
            "supply_current_total",
            "info",
            message,
            objects,
        );
    }
    out
}

fn logic_level_findings(project: &Project) -> Vec<Finding> {
    let mut out = Vec::new();
    for net in &project.nets {
        if is_power_supply_net(project, net.id) || is_ground_pin_net(project, net.id) {
            continue;
        }
        let on_net: Vec<_> = project
            .components
            .iter()
            .flat_map(|c| {
                c.pins
                    .iter()
                    .filter(|p| p.net == Some(net.id))
                    .map(move |p| (c, p))
            })
            .collect();
        let drivers: Vec<_> = on_net
            .iter()
            .filter(|(_, p)| {
                matches!(
                    p.electrical_type.as_str(),
                    "output" | "bidirectional" | "tri_state"
                )
            })
            .collect();
        let inputs: Vec<_> = on_net
            .iter()
            .filter(|(_, p)| p.electrical_type == "input")
            .collect();
        if drivers.is_empty() || inputs.is_empty() {
            continue;
        }
        for (load, load_pin) in inputs {
            let Some(part) = cited_part(load) else {
                continue;
            };
            let Some(vdd_net) = load_supply_net(load) else {
                continue;
            };
            let Some(load_vdd) = net_nominal_volts(project, vdd_net) else {
                continue;
            };
            let Some(vih) = input_threshold_volts(&part.limits, load_vdd) else {
                continue;
            };
            for (driver, driver_pin) in &drivers {
                let Some(driver_voh) = driver_high_volts(project, driver) else {
                    continue;
                };
                if driver_voh + 1e-6 >= vih {
                    continue;
                }
                let message = format!(
                    "{} pin {} ({:.2} V IO) into {} pin {} needs {:.2} V high on a {:.2} V supply",
                    driver.reference,
                    driver_pin.number,
                    driver_voh,
                    load.reference,
                    load_pin.number,
                    vih,
                    load_vdd
                );
                push(
                    project,
                    &mut out,
                    "logic_level_high",
                    "warning",
                    message,
                    vec![driver.id, load.id, net.id],
                );
            }
        }
    }
    out
}

fn load_supply_net(component: &Component) -> Option<Id> {
    component
        .pins
        .iter()
        .find(|p| {
            p.electrical_type == "power_in"
                && (p.name.to_ascii_uppercase().contains("VDD")
                    || p.name.to_ascii_uppercase().starts_with("VCC"))
        })
        .and_then(|p| p.net)
        .or_else(|| {
            component
                .pins
                .iter()
                .find(|p| p.electrical_type == "power_in")
                .and_then(|p| p.net)
        })
}

/// Cited supply totals per rail and logic high warnings on data nets.
pub(crate) fn part_ratings(project: &Project) -> Vec<Finding> {
    let mut out = Vec::new();
    out.extend(supply_current_findings(project));
    out.extend(logic_level_findings(project));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use pcbcraft_doc::{Net, Point};

    fn ws2812(reference: &str, id: Id, vdd: Id, din: Id) -> Component {
        Component {
            id,
            reference: reference.into(),
            value: "WS2812B".into(),
            kind: "led".into(),
            pins: vec![
                Pin {
                    number: "1".into(),
                    name: "VDD".into(),
                    offset: Point::default(),
                    net: Some(vdd),
                    electrical_type: "power_in".into(),
                    direction: Some(270.0),
                    unit: 1,
                    appearances: Default::default(),
                },
                Pin {
                    number: "4".into(),
                    name: "DIN".into(),
                    offset: Point::default(),
                    net: Some(din),
                    electrical_type: "input".into(),
                    direction: Some(90.0),
                    unit: 1,
                    appearances: Default::default(),
                },
                Pin {
                    number: "3".into(),
                    name: "VSS".into(),
                    offset: Point::default(),
                    net: Some(99),
                    electrical_type: "power_in".into(),
                    direction: Some(90.0),
                    unit: 1,
                    appearances: Default::default(),
                },
            ],
            ..Default::default()
        }
    }

    fn gpio_mcu(reference: &str, id: Id, vdd: Id, data: Id) -> Component {
        Component {
            id,
            reference: reference.into(),
            value: "ATtiny85".into(),
            kind: "ic".into(),
            pins: vec![
                Pin {
                    number: "8".into(),
                    name: "VCC".into(),
                    offset: Point::default(),
                    net: Some(vdd),
                    electrical_type: "power_in".into(),
                    direction: Some(270.0),
                    unit: 1,
                    appearances: Default::default(),
                },
                Pin {
                    number: "5".into(),
                    name: "PB0".into(),
                    offset: Point::default(),
                    net: Some(data),
                    electrical_type: "output".into(),
                    direction: Some(0.0),
                    unit: 1,
                    appearances: Default::default(),
                },
            ],
            ..Default::default()
        }
    }

    fn lm358_load(id: Id, vcc: Id) -> Component {
        Component {
            id,
            reference: "U2".into(),
            value: "LM358".into(),
            kind: "ic".into(),
            pins: vec![Pin {
                number: "8".into(),
                name: "VCC".into(),
                offset: Point::default(),
                net: Some(vcc),
                electrical_type: "power_in".into(),
                direction: Some(270.0),
                unit: 1,
                appearances: Default::default(),
            }],
            ..Default::default()
        }
    }

    fn rail_project() -> Result<Project, String> {
        let mut p = Project::default();
        for (id, name) in [(1, "+5V"), (2, "+3V3"), (3, "DIN"), (99, "GND")] {
            p.nets.push(Net {
                id,
                name: name.into(),
                ..Default::default()
            });
        }
        Ok(p)
    }

    #[test]
    fn a_power_net_sums_addressable_led_white_current() -> Result<(), String> {
        let mut p = rail_project()?;
        for i in 0..3 {
            p.components
                .push(ws2812(&format!("D{}", i + 1), 10 + i, 1, 3));
        }
        p.validate().map_err(|e| e.to_string())?;
        let hits: Vec<_> = part_ratings(&p)
            .into_iter()
            .filter(|f| f.code == "supply_current_total")
            .collect();
        assert_eq!(hits.len(), 1, "one rail report");
        let msg = &hits[0].message;
        assert!(msg.contains("3 addressable LED"), "{msg}");
        assert!(msg.contains("180 mA") || msg.contains("0.18 A"), "{msg}");
        Ok(())
    }

    #[test]
    fn a_3v3_driver_into_a_5v_ws2812_warns() -> Result<(), String> {
        let mut p = rail_project()?;
        p.components.push(gpio_mcu("U1", 20, 2, 3));
        p.components.push(ws2812("D1", 10, 1, 3));
        p.validate().map_err(|e| e.to_string())?;
        assert!(
            part_ratings(&p)
                .iter()
                .any(|f| f.code == "logic_level_high"),
            "expect a logic level warning"
        );
        Ok(())
    }

    #[test]
    fn a_5v_driver_into_the_same_ws2812_is_clean() -> Result<(), String> {
        let mut p = rail_project()?;
        p.components.push(gpio_mcu("U1", 20, 1, 3));
        p.components.push(ws2812("D1", 10, 1, 3));
        p.validate().map_err(|e| e.to_string())?;
        assert!(
            !part_ratings(&p)
                .iter()
                .any(|f| f.code == "logic_level_high"),
            "level shifted or same-rail drive should stay quiet"
        );
        Ok(())
    }

    #[test]
    fn a_part_without_a_cited_load_current_is_named_unknown() -> Result<(), String> {
        let mut p = rail_project()?;
        p.components.push(lm358_load(30, 1));
        p.validate().map_err(|e| e.to_string())?;
        let hits: Vec<_> = part_ratings(&p)
            .into_iter()
            .filter(|f| f.code == "supply_current_total")
            .collect();
        assert_eq!(hits.len(), 1);
        assert!(
            hits[0].message.contains("U2") && hits[0].message.contains("unknown"),
            "{}",
            hits[0].message
        );
        Ok(())
    }
}
