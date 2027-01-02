//! Schematic netlist for simulation export and optional DC readouts in SI CSV.
//!
//! # Rules
//! - Parts need `sim.model` (`R`, `V`, `I`, `C`, `L`; `L` is a short at DC; `C` is open at DC and omitted; `D` and `ignore` are skipped).
//! - Values use `sim.value` or `value`. SPICE export needs a parse for every stamped part;
//!   [`build_schematic_netlist_for_dc`] allows unreadable inductance because DC treats `L` as a short.
//! - A modelled part has pins 1 and 2, or two pin numbers in `sim.pins`.
//! - Ground is the net in `sim.ground`, or a net named `GND` or `0`.
//! - DC refuses an inductor with both pins on one net, and parallel inductors or ferrites modelled as `L` as a loop.
//!
//! # Dependencies
//! - docs/adr-0001-simulation.md
//! - crates/sim
//!
//! # Do not
//! - Run an external program; the SPICE file is the hand-off.

use crate::spice_netlist::{check_spice_element_names, spice_comment_fragment, spice_element_name};
use pcbcraft_doc::{Component, Id, Project};
use pcbcraft_sim::{Element, Netlist, check, parse_inductor_value, parse_value};
use std::collections::BTreeMap;

const MAX_NETS: usize = pcbcraft_sim::MAX_NODES;
const MAX_ELEMENTS: usize = pcbcraft_sim::MAX_ELEMENTS;
/// Placeholder henries when an inductor has no readable value; only the DC short stamp uses it.
const DC_INDUCTOR_PLACEHOLDER_H: f64 = 1.0;

const NO_STAMPED_RLVI_MSG: &str =
    "no parts have sim.model set to R, L, V or I; mark the parts you want in the netlist first";

fn part_stamps_r_l_v_or_i(comp: &Component) -> bool {
    let Some(model) = comp.field("sim.model") else {
        return false;
    };
    matches!(
        model.trim().to_ascii_uppercase().as_str(),
        "R" | "L" | "V" | "I"
    )
}

/// One node in the solved schematic, with its SPICE index and net name.
#[derive(Clone, Debug)]
pub struct SimNode {
    /// SPICE node number (0 is ground).
    pub index: usize,
    /// Logical net name for comments and CSV columns.
    pub name: String,
}

/// A schematic netlist ready for SPICE export or a DC solve.
#[derive(Clone, Debug)]
pub struct SchematicNetlist {
    /// The circuit in solver form.
    pub net: Netlist,
    /// Ground net id in the project.
    pub ground: Id,
    /// Ground net name.
    pub ground_name: String,
    /// Every net that appears in the circuit, by project net id.
    pub node_by_net: BTreeMap<Id, SimNode>,
}

struct GroundChoice {
    id: Id,
    name: String,
}

/// The two pins a modelled part stands between, first pin first.
///
/// # Rules
/// - `sim.pins` is two different pin numbers of the part, written `plus,minus`.
/// - Without it the part must have exactly two pins, and they are 1 and 2.
pub fn sim_pins(comp: &Component) -> Result<(String, String), String> {
    let Some(text) = comp.field("sim.pins") else {
        if comp.pins.len() != 2 {
            return Err(format!(
                "{} has sim.model {} but {} pins; only two-pin parts are supported unless sim.pins names two of them",
                comp.reference,
                comp.field("sim.model").unwrap_or_default().trim(),
                comp.pins.len()
            ));
        }
        return Ok(("1".into(), "2".into()));
    };
    let has = |number: &str| comp.pins.iter().any(|p| p.number == number);
    match text.split_once(',').map(|(a, b)| (a.trim(), b.trim())) {
        Some((a, b)) if a != b && has(a) && has(b) => Ok((a.into(), b.into())),
        _ => Err(format!(
            "{} has sim.pins \"{text}\", which must be two different pin numbers of the part such as 1,2",
            comp.reference
        )),
    }
}

/// Builds the passive schematic netlist stamped by `sim.model` fields.
///
/// Every stamped part needs a value that [`parse_value`] accepts.
pub fn build_schematic_netlist(p: &Project) -> Result<SchematicNetlist, String> {
    build_schematic_netlist_inner(p, false)
}

/// Builds the same netlist as [`build_schematic_netlist`] for a DC solve.
///
/// An inductor with no value, a zero value such as `0R`, or a value that does not parse
/// as inductance, is stamped with a placeholder; the DC solver still treats it as a short.
pub fn build_schematic_netlist_for_dc(p: &Project) -> Result<SchematicNetlist, String> {
    build_schematic_netlist_inner(p, true)
}

fn sim_value(
    comp: &Component,
    model: &str,
    allow_inductor_without_value: bool,
) -> Result<f64, String> {
    let value_text = comp
        .field("sim.value")
        .or_else(|| Some(comp.value.as_str()).filter(|v| !v.is_empty()));
    let Some(value_text) = value_text else {
        if allow_inductor_without_value && model == "L" {
            return Ok(DC_INDUCTOR_PLACEHOLDER_H);
        }
        return Err(format!(
            "{} needs a value for sim.model {model}",
            comp.reference
        ));
    };
    let parsed = if model == "L" {
        parse_inductor_value(value_text)
    } else {
        parse_value(value_text)
    };
    match parsed {
        Ok(value) => {
            if allow_inductor_without_value && model == "L" && value == 0.0 {
                Ok(DC_INDUCTOR_PLACEHOLDER_H)
            } else {
                Ok(value)
            }
        }
        Err(e) => {
            if allow_inductor_without_value && model == "L" {
                Ok(DC_INDUCTOR_PLACEHOLDER_H)
            } else {
                Err(format!("{}: {e}", comp.reference))
            }
        }
    }
}

fn build_schematic_netlist_inner(
    p: &Project,
    allow_inductor_without_value: bool,
) -> Result<SchematicNetlist, String> {
    p.validate()?;
    // At least one R, L, V or I is required before any ground question; C, D and ignore alone are not enough.
    if !p.components.iter().any(part_stamps_r_l_v_or_i) {
        return Err(NO_STAMPED_RLVI_MSG.into());
    }
    let ground = pick_ground(p)?;
    let mut node_by_net: BTreeMap<Id, SimNode> = BTreeMap::new();
    node_by_net.insert(
        ground.id,
        SimNode {
            index: 0,
            name: ground.name.clone(),
        },
    );
    let mut pending: Vec<(Id, String)> = vec![];
    for comp in &p.components {
        let Some(model) = comp.field("sim.model") else {
            continue;
        };
        let model = model.trim();
        if model.is_empty()
            || model.eq_ignore_ascii_case("ignore")
            || model.eq_ignore_ascii_case("D")
            || model.eq_ignore_ascii_case("C")
        {
            continue;
        }
        if !matches!(
            model.to_ascii_uppercase().as_str(),
            "R" | "V" | "I" | "C" | "L"
        ) {
            return Err(format!(
                "{} has sim.model \"{model}\", which must be R, V, I, C, L, D or ignore",
                comp.reference
            ));
        }
        let (first, second) = sim_pins(comp)?;
        for pin in comp
            .pins
            .iter()
            .filter(|p| p.number == first || p.number == second)
        {
            let Some(net) = pin.net else {
                return Err(format!(
                    "{} pin {} is not on a net",
                    comp.reference, pin.number
                ));
            };
            if net == ground.id {
                continue;
            }
            if !node_by_net.contains_key(&net) {
                let name = p
                    .nets
                    .iter()
                    .find(|n| n.id == net)
                    .map(|n| n.name.clone())
                    .ok_or_else(|| {
                        format!("{} pin {} is on an unknown net", comp.reference, pin.number)
                    })?;
                pending.push((net, name));
            }
        }
    }
    pending.sort_by_key(|a| a.0);
    for (net, name) in pending {
        if node_by_net.contains_key(&net) {
            continue;
        }
        let index = node_by_net.len();
        if index >= MAX_NETS {
            return Err(format!(
                "the circuit has more than {MAX_NETS} nodes including ground; simplify the schematic"
            ));
        }
        node_by_net.insert(net, SimNode { index, name });
    }
    let node_count = node_by_net.len();
    let mut net = Netlist::new(node_count)?;
    let mut stamped = 0usize;
    for comp in &p.components {
        let Some(model) = comp.field("sim.model") else {
            continue;
        };
        let upper = model.trim().to_ascii_uppercase();
        if upper.is_empty() || upper == "IGNORE" || upper == "D" || upper == "C" {
            continue;
        }
        let value = sim_value(comp, &upper, allow_inductor_without_value)?;
        let (first, second) = sim_pins(comp)?;
        let node_a = node_index(p, &node_by_net, ground.id, comp, &first)?;
        let node_b = node_index(p, &node_by_net, ground.id, comp, &second)?;
        let element = match upper.as_str() {
            "R" => Element::Resistor {
                name: comp.reference.clone(),
                a: node_a,
                b: node_b,
                ohms: value,
            },
            "V" => Element::VoltageSource {
                name: comp.reference.clone(),
                plus: node_a,
                minus: node_b,
                volts: value,
            },
            "I" => Element::CurrentSource {
                name: comp.reference.clone(),
                from: node_a,
                to: node_b,
                amps: value,
            },
            "L" => Element::Inductor {
                name: comp.reference.clone(),
                a: node_a,
                b: node_b,
                henries: value,
            },
            _ => continue,
        };
        net.add(element)?;
        stamped += 1;
        if stamped > MAX_ELEMENTS {
            return Err(format!(
                "the circuit has more than {MAX_ELEMENTS} simulation elements"
            ));
        }
    }
    if stamped == 0 {
        return Err(NO_STAMPED_RLVI_MSG.into());
    }
    Ok(SchematicNetlist {
        net,
        ground: ground.id,
        ground_name: ground.name,
        node_by_net,
    })
}

fn pick_ground(p: &Project) -> Result<GroundChoice, String> {
    let mut named: Option<GroundChoice> = None;
    for comp in &p.components {
        let Some(net_name) = comp.field("sim.ground") else {
            continue;
        };
        let net_name = net_name.trim();
        if net_name.is_empty() {
            return Err(format!("{} has an empty sim.ground field", comp.reference));
        }
        let Some(net) = p.nets.iter().find(|n| n.name == net_name) else {
            return Err(format!(
                "{} sim.ground names \"{net_name}\", which is not a net in this design",
                comp.reference
            ));
        };
        let choice = GroundChoice {
            id: net.id,
            name: net.name.clone(),
        };
        if let Some(prev) = &named {
            if prev.id != choice.id {
                return Err(format!(
                    "sim.ground points to {} on one part and {} on another; pick one ground net",
                    prev.name, choice.name
                ));
            }
        } else {
            named = Some(choice);
        }
    }
    if let Some(choice) = named {
        return Ok(choice);
    }
    for label in ["GND", "0"] {
        if let Some(net) = p.nets.iter().find(|n| n.name == label) {
            return Ok(GroundChoice {
                id: net.id,
                name: net.name.clone(),
            });
        }
    }
    Err("no ground net: name one net GND or 0, or set sim.ground on a part".into())
}

fn node_index(
    p: &Project,
    map: &BTreeMap<Id, SimNode>,
    ground: Id,
    comp: &Component,
    pin: &str,
) -> Result<usize, String> {
    let pin = comp
        .pins
        .iter()
        .find(|q| q.number == pin)
        .ok_or_else(|| format!("{} has no pin {pin}", comp.reference))?;
    let Some(net) = pin.net else {
        return Err(format!(
            "{} pin {} is not on a net",
            comp.reference, pin.number
        ));
    };
    if net == ground {
        return Ok(0);
    }
    map.get(&net).map(|n| n.index).ok_or_else(|| {
        p.nets
            .iter()
            .find(|n| n.id == net)
            .map(|n| format!("net {} has no simulation node", n.name))
            .unwrap_or_else(|| {
                format!("{} pin {} is on an unknown net", comp.reference, pin.number)
            })
    })
}

fn spice_value(v: f64) -> String {
    format!("{v:.6e}")
}

/// Writes a SPICE netlist for hand-off to an outside solver.
///
/// # Rules
/// - The project name and net names in comments have control characters replaced before write.
/// - Element names use [`spice_element_name`] so a reference cannot start a new line.
pub fn spice_netlist(p: &Project) -> Result<String, String> {
    let built = build_schematic_netlist(p)?;
    check(&built.net)?;
    let title = spice_comment_fragment(if p.name.trim().is_empty() {
        "untitled design"
    } else {
        p.name.trim()
    });
    let mut out = format!(
        "* SPICE netlist for {title}\n* Generated by PCBCraft; values are parsed, not copied from fields.\n"
    );
    for node in built.node_by_net.values() {
        let net_name = spice_comment_fragment(&node.name);
        out.push_str(&format!("* net {net_name} is SPICE node {}\n", node.index));
    }
    check_spice_element_names(&built.net)?;
    for element in built.net.elements() {
        let line = match element {
            Element::Resistor { name, a, b, ohms } => {
                let name = spice_element_name(name);
                format!("{name} {a} {b} {}\n", spice_value(*ohms))
            }
            Element::VoltageSource {
                name,
                plus,
                minus,
                volts,
            } => {
                let name = spice_element_name(name);
                format!("{name} {plus} {minus} {}\n", spice_value(*volts))
            }
            Element::CurrentSource {
                name,
                from,
                to,
                amps,
            } => {
                let name = spice_element_name(name);
                format!("{name} {from} {to} {}\n", spice_value(*amps))
            }
            Element::Capacitor { name, a, b, farads } => {
                let name = spice_element_name(name);
                format!("{name} {a} {b} {}\n", spice_value(*farads))
            }
            Element::Inductor {
                name,
                a,
                b,
                henries,
            } => {
                let name = spice_element_name(name);
                format!("{name} {a} {b} {}\n", spice_value(*henries))
            }
        };
        out.push_str(&line);
    }
    out.push_str(".END\n");
    Ok(out)
}

/// Source, ferrite `120R@100MHz`, and load for DC versus SPICE netlist tests.
#[cfg(test)]
pub(crate) fn ferrite_divider_project() -> Project {
    use pcbcraft_doc::{ComponentField, Net, Pin};

    let mut p = Project {
        nets: vec![
            Net {
                id: 1,
                name: "GND".into(),
                private: false,
                current: Default::default(),
                impedance_target: Default::default(),
                impedance_tolerance_pct: Default::default(),
                instance: Default::default(),
                insulation: Default::default(),
                length_tolerance: Default::default(),
                line_structure: Default::default(),
                reference_layers: Default::default(),
                return_path_rule: Default::default(),
                target_length: Default::default(),
                temperature_rise: Default::default(),
                working_voltage: Default::default(),
                max_length: Default::default(),
            },
            Net {
                id: 2,
                name: "MID".into(),
                private: false,
                current: Default::default(),
                impedance_target: Default::default(),
                impedance_tolerance_pct: Default::default(),
                instance: Default::default(),
                insulation: Default::default(),
                length_tolerance: Default::default(),
                line_structure: Default::default(),
                reference_layers: Default::default(),
                return_path_rule: Default::default(),
                target_length: Default::default(),
                temperature_rise: Default::default(),
                working_voltage: Default::default(),
                max_length: Default::default(),
            },
            Net {
                id: 3,
                name: "VIN".into(),
                private: false,
                current: Default::default(),
                impedance_target: Default::default(),
                impedance_tolerance_pct: Default::default(),
                instance: Default::default(),
                insulation: Default::default(),
                length_tolerance: Default::default(),
                line_structure: Default::default(),
                reference_layers: Default::default(),
                return_path_rule: Default::default(),
                target_length: Default::default(),
                temperature_rise: Default::default(),
                working_voltage: Default::default(),
                max_length: Default::default(),
            },
        ],
        ..Project::default()
    };
    let two_pin = |id: u64, reference: &str, value: &str, net_a: u64, net_b: u64| Component {
        id,
        reference: reference.into(),
        value: value.into(),
        kind: "inductor".into(),
        position: pcbcraft_geom::Point { x: 0.0, y: 0.0 },
        rotation: 0.0,
        pins: vec![
            Pin {
                number: "1".into(),
                name: "1".into(),
                offset: pcbcraft_geom::Point { x: 0.0, y: 0.0 },
                net: Some(net_a),
                electrical_type: "passive".into(),
                direction: None,
                unit: 1,
                appearances: Default::default(),
            },
            Pin {
                number: "2".into(),
                name: "2".into(),
                offset: pcbcraft_geom::Point { x: 0.0, y: 0.0 },
                net: Some(net_b),
                electrical_type: "passive".into(),
                direction: None,
                unit: 1,
                appearances: Default::default(),
            },
        ],
        units: vec![],
        library_symbol: None,
        library_footprint: None,
        fields: vec![ComponentField {
            key: "sim.model".into(),
            value: "L".into(),
        }],
        sheet: 0,
        compliance: Default::default(),
        include_in_bom: true,
        include_in_placement: true,
        instance: Default::default(),
        part: None,
        prototype: Default::default(),
        sourcing: Default::default(),
    };
    p.components.push(Component {
        id: 10,
        reference: "V1".into(),
        value: "".into(),
        kind: "resistor".into(),
        position: pcbcraft_geom::Point { x: 0.0, y: 0.0 },
        rotation: 0.0,
        pins: vec![
            Pin {
                number: "1".into(),
                name: "1".into(),
                offset: pcbcraft_geom::Point { x: 0.0, y: 0.0 },
                net: Some(3),
                electrical_type: "passive".into(),
                direction: None,
                unit: 1,
                appearances: Default::default(),
            },
            Pin {
                number: "2".into(),
                name: "2".into(),
                offset: pcbcraft_geom::Point { x: 0.0, y: 0.0 },
                net: Some(1),
                electrical_type: "passive".into(),
                direction: None,
                unit: 1,
                appearances: Default::default(),
            },
        ],
        units: vec![],
        library_symbol: None,
        library_footprint: None,
        fields: vec![
            ComponentField {
                key: "sim.model".into(),
                value: "V".into(),
            },
            ComponentField {
                key: "sim.value".into(),
                value: "10".into(),
            },
        ],
        sheet: 0,
        compliance: Default::default(),
        include_in_bom: true,
        include_in_placement: true,
        instance: Default::default(),
        part: None,
        prototype: Default::default(),
        sourcing: Default::default(),
    });
    p.components.push(two_pin(11, "L1", "120R@100MHz", 3, 2));
    p.components.push(Component {
        id: 12,
        reference: "R1".into(),
        value: "1k".into(),
        kind: "resistor".into(),
        position: pcbcraft_geom::Point { x: 0.0, y: 0.0 },
        rotation: 0.0,
        pins: vec![
            Pin {
                number: "1".into(),
                name: "1".into(),
                offset: pcbcraft_geom::Point { x: 0.0, y: 0.0 },
                net: Some(2),
                electrical_type: "passive".into(),
                direction: None,
                unit: 1,
                appearances: Default::default(),
            },
            Pin {
                number: "2".into(),
                name: "2".into(),
                offset: pcbcraft_geom::Point { x: 0.0, y: 0.0 },
                net: Some(1),
                electrical_type: "passive".into(),
                direction: None,
                unit: 1,
                appearances: Default::default(),
            },
        ],
        units: vec![],
        library_symbol: None,
        library_footprint: None,
        fields: vec![ComponentField {
            key: "sim.model".into(),
            value: "R".into(),
        }],
        sheet: 0,
        compliance: Default::default(),
        include_in_bom: true,
        include_in_placement: true,
        instance: Default::default(),
        part: None,
        prototype: Default::default(),
        sourcing: Default::default(),
    });
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    use pcbcraft_doc::{Component, ComponentField, Net, Pin, Project};
    use pcbcraft_sim::solve_dc;

    fn error_lists_r_l_v_and_i(err: &str) {
        assert!(
            err.contains("sim.model"),
            "expected sim.model in refusal message: {err}"
        );
        for letter in ["R", "L", "V", "I"] {
            assert!(
                err.contains(letter),
                "expected {letter} in sim.model hint: {err}"
            );
        }
    }

    #[test]
    fn build_refuses_when_no_part_has_sim_model() {
        let p = Project::default();
        let err = build_schematic_netlist(&p).err().unwrap_or_default();
        error_lists_r_l_v_and_i(&err);
    }

    fn two_pin_capacitor_on_nets(net_a: u64, net_b: u64) -> Component {
        Component {
            id: 10,
            reference: "C1".into(),
            value: "1u".into(),
            kind: "capacitor".into(),
            position: pcbcraft_geom::Point::default(),
            rotation: 0.0,
            pins: vec![
                Pin {
                    number: "1".into(),
                    name: "1".into(),
                    offset: pcbcraft_geom::Point::default(),
                    net: Some(net_a),
                    electrical_type: "passive".into(),
                    direction: None,
                    unit: 1,
                    appearances: Default::default(),
                },
                Pin {
                    number: "2".into(),
                    name: "2".into(),
                    offset: pcbcraft_geom::Point::default(),
                    net: Some(net_b),
                    electrical_type: "passive".into(),
                    direction: None,
                    unit: 1,
                    appearances: Default::default(),
                },
            ],
            units: vec![],
            library_symbol: None,
            library_footprint: None,
            fields: vec![ComponentField {
                key: "sim.model".into(),
                value: "C".into(),
            }],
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

    #[test]
    fn capacitor_only_without_ground_asks_for_r_l_v_or_i() -> Result<(), String> {
        let mut p = Project {
            nets: vec![
                Net {
                    id: 1,
                    name: "N1".into(),
                    ..Default::default()
                },
                Net {
                    id: 2,
                    name: "N2".into(),
                    ..Default::default()
                },
            ],
            ..Project::default()
        };
        p.components.push(two_pin_capacitor_on_nets(1, 2));
        let err = build_schematic_netlist(&p)
            .err()
            .ok_or("expected an error for C-only design without ground")?;
        error_lists_r_l_v_and_i(&err);
        if err.contains("no ground net") {
            return Err(format!(
                "wanted R/L/V/I hint before ground error, got: {err}"
            ));
        }
        Ok(())
    }

    #[test]
    fn resistor_without_ground_still_reports_ground_error() -> Result<(), String> {
        let mut p = Project {
            nets: vec![
                Net {
                    id: 1,
                    name: "N1".into(),
                    ..Default::default()
                },
                Net {
                    id: 2,
                    name: "N2".into(),
                    ..Default::default()
                },
            ],
            ..Project::default()
        };
        p.components.push(Component {
            id: 11,
            reference: "R1".into(),
            value: "1k".into(),
            kind: "resistor".into(),
            position: pcbcraft_geom::Point::default(),
            rotation: 0.0,
            pins: vec![
                Pin {
                    number: "1".into(),
                    name: "1".into(),
                    offset: pcbcraft_geom::Point::default(),
                    net: Some(1),
                    electrical_type: "passive".into(),
                    direction: None,
                    unit: 1,
                    appearances: Default::default(),
                },
                Pin {
                    number: "2".into(),
                    name: "2".into(),
                    offset: pcbcraft_geom::Point::default(),
                    net: Some(2),
                    electrical_type: "passive".into(),
                    direction: None,
                    unit: 1,
                    appearances: Default::default(),
                },
            ],
            units: vec![],
            library_symbol: None,
            library_footprint: None,
            fields: vec![ComponentField {
                key: "sim.model".into(),
                value: "R".into(),
            }],
            sheet: 0,
            compliance: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
            instance: Default::default(),
            part: None,
            prototype: Default::default(),
            sourcing: Default::default(),
        });
        let err = build_schematic_netlist(&p)
            .err()
            .ok_or("expected a ground error for R without GND")?;
        if !err.contains("no ground net") {
            return Err(format!("wanted ground error, got: {err}"));
        }
        Ok(())
    }

    #[test]
    fn build_refuses_when_only_non_dc_models_are_set() -> Result<(), String> {
        let mut p = Project {
            nets: vec![
                Net {
                    id: 1,
                    name: "GND".into(),
                    ..Default::default()
                },
                Net {
                    id: 2,
                    name: "N1".into(),
                    ..Default::default()
                },
            ],
            ..Project::default()
        };
        p.components.push(Component {
            id: 10,
            reference: "C1".into(),
            value: "1u".into(),
            kind: "capacitor".into(),
            position: pcbcraft_geom::Point::default(),
            rotation: 0.0,
            pins: vec![
                Pin {
                    number: "1".into(),
                    name: "1".into(),
                    offset: pcbcraft_geom::Point::default(),
                    net: Some(2),
                    electrical_type: "passive".into(),
                    direction: None,
                    unit: 1,
                    appearances: Default::default(),
                },
                Pin {
                    number: "2".into(),
                    name: "2".into(),
                    offset: pcbcraft_geom::Point::default(),
                    net: Some(1),
                    electrical_type: "passive".into(),
                    direction: None,
                    unit: 1,
                    appearances: Default::default(),
                },
            ],
            units: vec![],
            library_symbol: None,
            library_footprint: None,
            fields: vec![ComponentField {
                key: "sim.model".into(),
                value: "C".into(),
            }],
            sheet: 0,
            compliance: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
            instance: Default::default(),
            part: None,
            prototype: Default::default(),
            sourcing: Default::default(),
        });
        let err = build_schematic_netlist(&p)
            .err()
            .ok_or("expected an error for C-only netlist")?;
        error_lists_r_l_v_and_i(&err);
        Ok(())
    }

    #[test]
    fn spice_netlist_refuses_without_stamped_parts() {
        let p = Project::default();
        let err = spice_netlist(&p).err().unwrap_or_default();
        error_lists_r_l_v_and_i(&err);
    }

    fn resistor_divider_with_ground() -> Project {
        let mut p = Project {
            nets: vec![
                Net {
                    id: 1,
                    name: "GND".into(),
                    ..Default::default()
                },
                Net {
                    id: 2,
                    name: "MID".into(),
                    ..Default::default()
                },
                Net {
                    id: 3,
                    name: "VIN".into(),
                    ..Default::default()
                },
            ],
            ..Project::default()
        };
        let two_resistor = |id: u64, reference: &str, net_a: u64, net_b: u64| Component {
            id,
            reference: reference.into(),
            value: "1k".into(),
            kind: "resistor".into(),
            position: pcbcraft_geom::Point::default(),
            rotation: 0.0,
            pins: vec![
                Pin {
                    number: "1".into(),
                    name: "1".into(),
                    offset: pcbcraft_geom::Point::default(),
                    net: Some(net_a),
                    electrical_type: "passive".into(),
                    direction: None,
                    unit: 1,
                    appearances: Default::default(),
                },
                Pin {
                    number: "2".into(),
                    name: "2".into(),
                    offset: pcbcraft_geom::Point::default(),
                    net: Some(net_b),
                    electrical_type: "passive".into(),
                    direction: None,
                    unit: 1,
                    appearances: Default::default(),
                },
            ],
            units: vec![],
            library_symbol: None,
            library_footprint: None,
            fields: vec![ComponentField {
                key: "sim.model".into(),
                value: "R".into(),
            }],
            sheet: 0,
            compliance: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
            instance: Default::default(),
            part: None,
            prototype: Default::default(),
            sourcing: Default::default(),
        };
        p.components.push(two_resistor(10, "R1", 3, 2));
        p.components.push(two_resistor(11, "R2", 2, 1));
        p
    }

    fn netlist_errors_must_not_say_not_in_circuit(
        result: Result<SchematicNetlist, String>,
    ) -> Result<(), String> {
        if let Err(err) = result
            && err.contains("not in the circuit")
        {
            return Err(format!(
                "build_schematic_netlist must not reach the removed advice, got: {err}"
            ));
        }
        Ok(())
    }

    #[test]
    fn build_schematic_netlist_never_emits_not_in_circuit_message() -> Result<(), String> {
        netlist_errors_must_not_say_not_in_circuit(build_schematic_netlist(&Project::default()))?;
        let mut cap_only = Project {
            nets: vec![
                Net {
                    id: 1,
                    name: "N1".into(),
                    ..Default::default()
                },
                Net {
                    id: 2,
                    name: "N2".into(),
                    ..Default::default()
                },
            ],
            ..Project::default()
        };
        cap_only.components.push(two_pin_capacitor_on_nets(1, 2));
        netlist_errors_must_not_say_not_in_circuit(build_schematic_netlist(&cap_only))?;
        netlist_errors_must_not_say_not_in_circuit(build_schematic_netlist_for_dc(&cap_only))?;
        let divider = resistor_divider_with_ground();
        netlist_errors_must_not_say_not_in_circuit(build_schematic_netlist(&divider))?;
        netlist_errors_must_not_say_not_in_circuit(build_schematic_netlist_for_dc(&divider))?;
        netlist_errors_must_not_say_not_in_circuit(build_schematic_netlist(
            &ferrite_divider_project(),
        ))?;
        netlist_errors_must_not_say_not_in_circuit(build_schematic_netlist_for_dc(
            &ferrite_divider_project(),
        ))?;
        Ok(())
    }

    #[test]
    fn node_index_missing_map_entry_returns_err() -> Result<(), String> {
        let p = resistor_divider_with_ground();
        let mut node_by_net: BTreeMap<Id, SimNode> = BTreeMap::new();
        node_by_net.insert(
            1,
            SimNode {
                index: 0,
                name: "GND".into(),
            },
        );
        let err = match node_index(&p, &node_by_net, 1, &p.components[0], "1") {
            Err(why) => why,
            Ok(_) => return Err("wanted node_index to fail for a missing net".into()),
        };
        if err.contains("not in the circuit") {
            return Err(format!("removed advice must not appear, got: {err}"));
        }
        if !err.contains("VIN") {
            return Err(format!("wanted the net name in the error, got: {err}"));
        }
        Ok(())
    }

    #[test]
    fn valid_schematic_netlist_output_unchanged_for_resistor_divider() -> Result<(), String> {
        let built = build_schematic_netlist(&resistor_divider_with_ground())?;
        if built.ground != 1 || built.ground_name != "GND" {
            return Err(format!(
                "unexpected ground {:?} {}",
                built.ground, built.ground_name
            ));
        }
        if built.node_by_net.len() != 3 {
            return Err(format!(
                "wanted three simulation nodes, got {}",
                built.node_by_net.len()
            ));
        }
        let gnd = built.node_by_net.get(&1).ok_or("missing GND node")?;
        let mid = built.node_by_net.get(&2).ok_or("missing MID node")?;
        let vin = built.node_by_net.get(&3).ok_or("missing VIN node")?;
        if gnd.index != 0 || mid.index != 1 || vin.index != 2 {
            return Err(format!(
                "unexpected node indices: {}, {}, {}",
                gnd.index, mid.index, vin.index
            ));
        }
        if built.net.elements().len() != 2 {
            return Err(format!(
                "wanted two elements, got {}",
                built.net.elements().len()
            ));
        }
        Ok(())
    }

    #[test]
    fn spice_netlist_writes_a_resistor_divider() -> Result<(), String> {
        let mut p = Project {
            nets: vec![
                Net {
                    id: 1,
                    name: "GND".into(),
                    private: false,
                    current: Default::default(),
                    impedance_target: Default::default(),
                    impedance_tolerance_pct: Default::default(),
                    instance: Default::default(),
                    insulation: Default::default(),
                    length_tolerance: Default::default(),
                    line_structure: Default::default(),
                    reference_layers: Default::default(),
                    return_path_rule: Default::default(),
                    target_length: Default::default(),
                    temperature_rise: Default::default(),
                    working_voltage: Default::default(),
                    max_length: Default::default(),
                },
                Net {
                    id: 2,
                    name: "MID".into(),
                    private: false,
                    current: Default::default(),
                    impedance_target: Default::default(),
                    impedance_tolerance_pct: Default::default(),
                    instance: Default::default(),
                    insulation: Default::default(),
                    length_tolerance: Default::default(),
                    line_structure: Default::default(),
                    reference_layers: Default::default(),
                    return_path_rule: Default::default(),
                    target_length: Default::default(),
                    temperature_rise: Default::default(),
                    working_voltage: Default::default(),
                    max_length: Default::default(),
                },
                Net {
                    id: 3,
                    name: "VIN".into(),
                    private: false,
                    current: Default::default(),
                    impedance_target: Default::default(),
                    impedance_tolerance_pct: Default::default(),
                    instance: Default::default(),
                    insulation: Default::default(),
                    length_tolerance: Default::default(),
                    line_structure: Default::default(),
                    reference_layers: Default::default(),
                    return_path_rule: Default::default(),
                    target_length: Default::default(),
                    temperature_rise: Default::default(),
                    working_voltage: Default::default(),
                    max_length: Default::default(),
                },
            ],
            ..Project::default()
        };
        p.components.push(Component {
            id: 10,
            reference: "R1".into(),
            value: "1k".into(),
            kind: "resistor".into(),
            position: pcbcraft_geom::Point { x: 0.0, y: 0.0 },
            rotation: 0.0,
            pins: vec![
                Pin {
                    number: "1".into(),
                    name: "1".into(),
                    offset: pcbcraft_geom::Point { x: 0.0, y: 0.0 },
                    net: Some(3),
                    electrical_type: "passive".into(),
                    direction: None,
                    unit: 1,
                    appearances: Default::default(),
                },
                Pin {
                    number: "2".into(),
                    name: "2".into(),
                    offset: pcbcraft_geom::Point { x: 0.0, y: 0.0 },
                    net: Some(2),
                    electrical_type: "passive".into(),
                    direction: None,
                    unit: 1,
                    appearances: Default::default(),
                },
            ],
            units: vec![],
            library_symbol: None,
            library_footprint: None,
            fields: vec![ComponentField {
                key: "sim.model".into(),
                value: "R".into(),
            }],
            sheet: 0,
            compliance: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
            instance: Default::default(),
            part: None,
            prototype: Default::default(),
            sourcing: Default::default(),
        });
        p.components.push(Component {
            id: 11,
            reference: "R2".into(),
            value: "1k".into(),
            kind: "resistor".into(),
            position: pcbcraft_geom::Point { x: 0.0, y: 0.0 },
            rotation: 0.0,
            pins: vec![
                Pin {
                    number: "1".into(),
                    name: "1".into(),
                    offset: pcbcraft_geom::Point { x: 0.0, y: 0.0 },
                    net: Some(2),
                    electrical_type: "passive".into(),
                    direction: None,
                    unit: 1,
                    appearances: Default::default(),
                },
                Pin {
                    number: "2".into(),
                    name: "2".into(),
                    offset: pcbcraft_geom::Point { x: 0.0, y: 0.0 },
                    net: Some(1),
                    electrical_type: "passive".into(),
                    direction: None,
                    unit: 1,
                    appearances: Default::default(),
                },
            ],
            units: vec![],
            library_symbol: None,
            library_footprint: None,
            fields: vec![ComponentField {
                key: "sim.model".into(),
                value: "R".into(),
            }],
            sheet: 0,
            compliance: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
            instance: Default::default(),
            part: None,
            prototype: Default::default(),
            sourcing: Default::default(),
        });
        let text = spice_netlist(&p)?;
        if !text.contains("R1") || !text.contains("R2") || !text.contains(".END") {
            return Err("divider netlist incomplete".into());
        }
        Ok(())
    }

    #[test]
    fn spice_netlist_replaces_control_characters_in_title_and_net_comments() -> Result<(), String> {
        let mut p = Project {
            name: "div\x0aider".into(),
            nets: vec![
                Net {
                    id: 1,
                    name: "G\x0aND".into(),
                    ..Default::default()
                },
                Net {
                    id: 2,
                    name: "MID".into(),
                    ..Default::default()
                },
                Net {
                    id: 3,
                    name: "VIN".into(),
                    ..Default::default()
                },
            ],
            ..Project::default()
        };
        p.components.push(Component {
            id: 10,
            reference: "R1".into(),
            value: "1k".into(),
            kind: "resistor".into(),
            position: pcbcraft_geom::Point::default(),
            rotation: 0.0,
            pins: vec![
                Pin {
                    number: "1".into(),
                    name: "1".into(),
                    offset: pcbcraft_geom::Point::default(),
                    net: Some(3),
                    electrical_type: "passive".into(),
                    direction: None,
                    unit: 1,
                    appearances: Default::default(),
                },
                Pin {
                    number: "2".into(),
                    name: "2".into(),
                    offset: pcbcraft_geom::Point::default(),
                    net: Some(1),
                    electrical_type: "passive".into(),
                    direction: None,
                    unit: 1,
                    appearances: Default::default(),
                },
            ],
            units: vec![],
            library_symbol: None,
            library_footprint: None,
            fields: vec![
                ComponentField {
                    key: "sim.model".into(),
                    value: "R".into(),
                },
                ComponentField {
                    key: "sim.ground".into(),
                    value: "G\x0aND".into(),
                },
            ],
            sheet: 0,
            compliance: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
            instance: Default::default(),
            part: None,
            prototype: Default::default(),
            sourcing: Default::default(),
        });
        let text = spice_netlist(&p)?;
        if !text.starts_with("* SPICE netlist for div ider\n") {
            return Err(text.clone());
        }
        if !text.contains("* net G ND is SPICE node") {
            return Err(text);
        }
        if text.lines().any(|line| line == "ider") {
            return Err("a control character started a new netlist line".into());
        }
        Ok(())
    }

    #[test]
    fn dc_netlist_builds_when_an_inductor_value_does_not_parse() -> Result<(), String> {
        let built = build_schematic_netlist_for_dc(&ferrite_divider_project())?;
        let names: Vec<&str> = built.net.elements().iter().map(|e| e.name()).collect();
        if names != ["V1", "L1", "R1"] {
            return Err(format!("unexpected elements: {names:?}"));
        }
        Ok(())
    }

    #[test]
    fn spice_export_still_refuses_ferrite_120r_at_100mhz() -> Result<(), String> {
        let err = spice_netlist(&ferrite_divider_project())
            .err()
            .unwrap_or_default();
        if !err.contains("L1") {
            return Err(format!("wanted L1 named in the error, got: {err}"));
        }
        Ok(())
    }

    fn vin_gnd_mid_with_inductor(value: &str) -> Project {
        let mut p = ferrite_divider_project();
        p.components.retain(|c| c.reference != "L1");
        p.components.push(Component {
            id: 11,
            reference: "L1".into(),
            value: value.into(),
            kind: "inductor".into(),
            position: pcbcraft_geom::Point::default(),
            rotation: 0.0,
            pins: vec![
                Pin {
                    number: "1".into(),
                    name: "1".into(),
                    offset: pcbcraft_geom::Point::default(),
                    net: Some(3),
                    electrical_type: "passive".into(),
                    direction: None,
                    unit: 1,
                    appearances: Default::default(),
                },
                Pin {
                    number: "2".into(),
                    name: "2".into(),
                    offset: pcbcraft_geom::Point::default(),
                    net: Some(2),
                    electrical_type: "passive".into(),
                    direction: None,
                    unit: 1,
                    appearances: Default::default(),
                },
            ],
            units: vec![],
            library_symbol: None,
            library_footprint: None,
            fields: vec![ComponentField {
                key: "sim.model".into(),
                value: "L".into(),
            }],
            sheet: 0,
            compliance: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
            instance: Default::default(),
            part: None,
            prototype: Default::default(),
            sourcing: Default::default(),
        });
        p
    }

    fn zero_inductor_divider_project() -> Result<Project, String> {
        let mut p = ferrite_divider_project();
        let l1 = p
            .components
            .iter_mut()
            .find(|c| c.reference == "L1")
            .ok_or_else(|| "ferrite divider fixture missing L1".to_string())?;
        l1.value = "0R".into();
        Ok(p)
    }

    #[test]
    fn spice_export_refuses_inductor_valued_600r_and_names_part_and_value() -> Result<(), String> {
        let err = spice_netlist(&vin_gnd_mid_with_inductor("600R"))
            .err()
            .ok_or("wanted spice export to refuse 600R on L1")?;
        if !err.contains("L1") || !err.contains("600R") {
            return Err(format!("wanted L1 and 600R in the error, got: {err}"));
        }
        Ok(())
    }

    #[test]
    fn dc_netlist_builds_when_an_inductor_value_reads_as_zero() -> Result<(), String> {
        let built = build_schematic_netlist_for_dc(&zero_inductor_divider_project()?)?;
        if built.net.elements().iter().all(|e| e.name() != "L1") {
            return Err("wanted L1 stamped for a zero-valued inductor at DC".into());
        }
        Ok(())
    }

    #[test]
    fn dc_netlist_builds_with_inductor_empty_value_and_no_sim_value() -> Result<(), String> {
        let built = build_schematic_netlist_for_dc(&vin_gnd_mid_with_inductor(""))?;
        let names: Vec<&str> = built.net.elements().iter().map(|e| e.name()).collect();
        if names != ["V1", "L1", "R1"] {
            return Err(format!("unexpected elements: {names:?}"));
        }
        Ok(())
    }

    #[test]
    fn spice_export_refuses_inductor_with_no_value_and_says_part_needs_value() -> Result<(), String>
    {
        let err = spice_netlist(&vin_gnd_mid_with_inductor(""))
            .err()
            .ok_or("wanted spice export to refuse an inductor with no value")?;
        if !err.contains("L1") || !err.contains("needs a value") {
            return Err(format!("wanted L1 and a needs-a-value message, got: {err}"));
        }
        Ok(())
    }

    #[test]
    fn spice_export_refuses_inductor_valued_600_ohm_and_names_part_and_value() -> Result<(), String>
    {
        let err = spice_netlist(&vin_gnd_mid_with_inductor("600Ω"))
            .err()
            .ok_or("wanted spice export to refuse 600Ω on L1")?;
        if !err.contains("L1") || !err.contains("600Ω") {
            return Err(format!("wanted L1 and 600Ω in the error, got: {err}"));
        }
        Ok(())
    }

    #[test]
    fn spice_export_accepts_inductor_10u_and_4_7_uh() -> Result<(), String> {
        for value in ["10u", "4.7uH"] {
            let text = spice_netlist(&vin_gnd_mid_with_inductor(value))?;
            if !text.contains("L1") || !text.contains(".END") {
                return Err(format!("incomplete netlist for inductor value {value}"));
            }
        }
        Ok(())
    }

    #[test]
    fn sim_dc_solves_and_treats_l_as_short_after_ohm_style_rejection_at_export()
    -> Result<(), String> {
        use pcbcraft_sim::solve_dc;

        let p = vin_gnd_mid_with_inductor("600R");
        let err = spice_netlist(&p)
            .err()
            .ok_or("wanted spice export to refuse 600R on L1")?;
        if !err.contains("L1") {
            return Err(format!("wanted L1 in spice refusal, got: {err}"));
        }
        let built = build_schematic_netlist_for_dc(&p)?;
        let mid = built
            .node_by_net
            .values()
            .find(|n| n.name == "MID")
            .ok_or("wanted MID node")?;
        let solution = solve_dc(&built.net)?;
        let volts = solution.node_volts[mid.index];
        if (volts - 10.0).abs() > 1e-9 {
            return Err(format!(
                "wanted 10 V on MID with the inductor shorted at DC, got {volts}"
            ));
        }
        Ok(())
    }

    #[test]
    fn spice_export_still_refuses_zero_inductance() -> Result<(), String> {
        let err = spice_netlist(&zero_inductor_divider_project()?)
            .err()
            .unwrap_or_default();
        if !err.contains("L1") || !err.contains("inductance") {
            return Err(format!(
                "wanted L1 and inductance in the zero-L spice refusal, got: {err}"
            ));
        }
        Ok(())
    }

    fn resistor_divider_project() -> Project {
        let mut p = Project {
            nets: vec![
                Net {
                    id: 1,
                    name: "GND".into(),
                    ..Default::default()
                },
                Net {
                    id: 2,
                    name: "MID".into(),
                    ..Default::default()
                },
                Net {
                    id: 3,
                    name: "VIN".into(),
                    ..Default::default()
                },
            ],
            ..Project::default()
        };
        let two_pin_resistor =
            |id: u64, reference: &str, value: &str, net_a: u64, net_b: u64| Component {
                id,
                reference: reference.into(),
                value: value.into(),
                kind: "resistor".into(),
                position: pcbcraft_geom::Point::default(),
                rotation: 0.0,
                pins: vec![
                    Pin {
                        number: "1".into(),
                        name: "1".into(),
                        offset: pcbcraft_geom::Point::default(),
                        net: Some(net_a),
                        electrical_type: "passive".into(),
                        direction: None,
                        unit: 1,
                        appearances: Default::default(),
                    },
                    Pin {
                        number: "2".into(),
                        name: "2".into(),
                        offset: pcbcraft_geom::Point::default(),
                        net: Some(net_b),
                        electrical_type: "passive".into(),
                        direction: None,
                        unit: 1,
                        appearances: Default::default(),
                    },
                ],
                units: vec![],
                library_symbol: None,
                library_footprint: None,
                fields: vec![ComponentField {
                    key: "sim.model".into(),
                    value: "R".into(),
                }],
                sheet: 0,
                compliance: Default::default(),
                include_in_bom: true,
                include_in_placement: true,
                instance: Default::default(),
                part: None,
                prototype: Default::default(),
                sourcing: Default::default(),
            };
        p.components.push(two_pin_resistor(10, "R1", "1k", 3, 2));
        p.components.push(two_pin_resistor(11, "R2", "1k", 2, 1));
        p
    }

    fn assert_export_element_lines_are_whole(text: &str) -> Result<(), String> {
        for line in text.lines() {
            if line.starts_with('*') || line == ".END" {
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
    fn reference_with_control_character_does_not_inject_a_line_in_spice_netlist_output()
    -> Result<(), String> {
        let mut p = resistor_divider_project();
        p.components[0].reference = "R\x0a1".into();
        let text = spice_netlist(&p)?;
        assert_export_element_lines_are_whole(&text)?;
        if !text.contains("R_u000a_1 ") {
            return Err(text);
        }
        Ok(())
    }

    #[test]
    fn ordinary_reference_output_is_unchanged_for_spice_netlist() -> Result<(), String> {
        let text = spice_netlist(&resistor_divider_project())?;
        if !text.contains("R1 ") || !text.contains("R2 ") || text.contains("_u") {
            return Err(text);
        }
        if !text.contains("R1 2 1 1.000000e3\n") || !text.contains("R2 1 0 1.000000e3\n") {
            return Err(text);
        }
        Ok(())
    }

    fn stamped_inductor_on_one_net_project() -> Project {
        use pcbcraft_doc::{ComponentField, Net, Pin};

        let net = |id: u64, name: &str| Net {
            id,
            name: name.into(),
            private: false,
            current: Default::default(),
            impedance_target: Default::default(),
            impedance_tolerance_pct: Default::default(),
            instance: Default::default(),
            insulation: Default::default(),
            length_tolerance: Default::default(),
            line_structure: Default::default(),
            reference_layers: Default::default(),
            return_path_rule: Default::default(),
            target_length: Default::default(),
            temperature_rise: Default::default(),
            working_voltage: Default::default(),
            max_length: Default::default(),
        };
        let mut p = Project {
            nets: vec![net(1, "GND"), net(2, "MID"), net(3, "VIN")],
            ..Project::default()
        };
        let stamp = |model: &str| {
            vec![ComponentField {
                key: "sim.model".into(),
                value: model.into(),
            }]
        };
        p.components.push(Component {
            id: 10,
            reference: "V1".into(),
            value: "10".into(),
            kind: "resistor".into(),
            position: pcbcraft_geom::Point::default(),
            rotation: 0.0,
            pins: vec![
                Pin {
                    number: "1".into(),
                    name: "1".into(),
                    offset: pcbcraft_geom::Point::default(),
                    net: Some(3),
                    electrical_type: "passive".into(),
                    direction: None,
                    unit: 1,
                    appearances: Default::default(),
                },
                Pin {
                    number: "2".into(),
                    name: "2".into(),
                    offset: pcbcraft_geom::Point::default(),
                    net: Some(1),
                    electrical_type: "passive".into(),
                    direction: None,
                    unit: 1,
                    appearances: Default::default(),
                },
            ],
            units: vec![],
            library_symbol: None,
            library_footprint: None,
            fields: stamp("V"),
            sheet: 0,
            compliance: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
            instance: Default::default(),
            part: None,
            prototype: Default::default(),
            sourcing: Default::default(),
        });
        p.components.push(Component {
            id: 11,
            reference: "L1".into(),
            value: "1m".into(),
            kind: "inductor".into(),
            position: pcbcraft_geom::Point::default(),
            rotation: 0.0,
            pins: vec![
                Pin {
                    number: "1".into(),
                    name: "1".into(),
                    offset: pcbcraft_geom::Point::default(),
                    net: Some(2),
                    electrical_type: "passive".into(),
                    direction: None,
                    unit: 1,
                    appearances: Default::default(),
                },
                Pin {
                    number: "2".into(),
                    name: "2".into(),
                    offset: pcbcraft_geom::Point::default(),
                    net: Some(2),
                    electrical_type: "passive".into(),
                    direction: None,
                    unit: 1,
                    appearances: Default::default(),
                },
            ],
            units: vec![],
            library_symbol: None,
            library_footprint: None,
            fields: stamp("L"),
            sheet: 0,
            compliance: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
            instance: Default::default(),
            part: None,
            prototype: Default::default(),
            sourcing: Default::default(),
        });
        p
    }

    #[test]
    fn an_inductor_with_both_pins_on_one_net_is_refused() -> Result<(), String> {
        let err = build_schematic_netlist_for_dc(&stamped_inductor_on_one_net_project())
            .err()
            .unwrap_or_default();
        if !err.contains("L1") || !err.contains("both ends on node") {
            return Err(format!(
                "wanted L1 named in a both-ends refusal, got: {err}"
            ));
        }
        Ok(())
    }

    fn parallel_inductors_project() -> Project {
        use pcbcraft_doc::{ComponentField, Net, Pin};

        let net = |id: u64, name: &str| Net {
            id,
            name: name.into(),
            private: false,
            current: Default::default(),
            impedance_target: Default::default(),
            impedance_tolerance_pct: Default::default(),
            instance: Default::default(),
            insulation: Default::default(),
            length_tolerance: Default::default(),
            line_structure: Default::default(),
            reference_layers: Default::default(),
            return_path_rule: Default::default(),
            target_length: Default::default(),
            temperature_rise: Default::default(),
            working_voltage: Default::default(),
            max_length: Default::default(),
        };
        let mut p = Project {
            nets: vec![net(1, "GND"), net(2, "MID"), net(3, "VIN")],
            ..Project::default()
        };
        let two_pin =
            |id: u64, reference: &str, value: &str, model: &str, kind: &str, a: u64, b: u64| {
                Component {
                    id,
                    reference: reference.into(),
                    value: value.into(),
                    kind: kind.into(),
                    position: pcbcraft_geom::Point::default(),
                    rotation: 0.0,
                    pins: vec![
                        Pin {
                            number: "1".into(),
                            name: "1".into(),
                            offset: pcbcraft_geom::Point::default(),
                            net: Some(a),
                            electrical_type: "passive".into(),
                            direction: None,
                            unit: 1,
                            appearances: Default::default(),
                        },
                        Pin {
                            number: "2".into(),
                            name: "2".into(),
                            offset: pcbcraft_geom::Point::default(),
                            net: Some(b),
                            electrical_type: "passive".into(),
                            direction: None,
                            unit: 1,
                            appearances: Default::default(),
                        },
                    ],
                    units: vec![],
                    library_symbol: None,
                    library_footprint: None,
                    fields: vec![ComponentField {
                        key: "sim.model".into(),
                        value: model.into(),
                    }],
                    sheet: 0,
                    compliance: Default::default(),
                    include_in_bom: true,
                    include_in_placement: true,
                    instance: Default::default(),
                    part: None,
                    prototype: Default::default(),
                    sourcing: Default::default(),
                }
            };
        p.components
            .push(two_pin(10, "V1", "10", "V", "resistor", 3, 1));
        p.components
            .push(two_pin(11, "R1", "1k", "R", "resistor", 3, 2));
        p.components
            .push(two_pin(12, "L1", "1m", "L", "inductor", 2, 1));
        p.components
            .push(two_pin(13, "L2", "1m", "L", "inductor", 2, 1));
        p
    }

    #[test]
    fn parallel_inductors_are_refused_as_a_loop() -> Result<(), String> {
        let built = build_schematic_netlist_for_dc(&parallel_inductors_project())?;
        let names: Vec<&str> = built.net.elements().iter().map(|e| e.name()).collect();
        if names != ["V1", "R1", "L1", "L2"] {
            return Err(format!("unexpected stamped elements: {names:?}"));
        }
        let err = solve_dc(&built.net)
            .err()
            .unwrap_or_else(|| "parallel inductors were solved".into());
        if !err.contains("L1") || !err.contains("L2") || !err.contains("loop") {
            return Err(format!(
                "wanted L1 and L2 named in a loop refusal, got: {err}"
            ));
        }
        Ok(())
    }
}
