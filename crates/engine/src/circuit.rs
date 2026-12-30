//! `library.add_circuit`: put the parts a chip's datasheet asks for around it, connected and sized.
//!
//! Context: issue #1774. The part record of a chip made from its datasheet can carry the
//! application circuit. Placing the chip offers this command, so a current-sense amplifier
//! arrives with its shunt and bypass capacitor.
//!
//! # Rules
//! - A support part that is already there is not added again; `resize` gives it the new value.
//! - A pin that is on a net keeps it. Nothing already drawn is moved or removed.
//! - The chosen inputs are kept on the chip as fields, so the checks size with the same numbers.
//!
//! # Dependencies
//! - crates/library/src/circuit.rs
//! - crates/rules/src/circuit.rs (which support parts are already there)
//!
//! # Do not
//! - Add a part whose size cannot be worked out.
use super::{CommandSpec, Error, allocate, assign, missing, parse, schema, set_component_field};
use pcbcraft_doc::{Id, Net, PinRef, Project, Wire, component_template};
use pcbcraft_geom::Point;
use pcbcraft_library::circuit::{Circuit, INPUT_FIELD, Inputs, POWER_FIELD, rating};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// Room given to one support part on the schematic, in mm.
const STEP: f64 = 20.0;
/// Support parts in one row.
const PER_ROW: usize = 5;

pub(super) fn commands() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: "library.add_circuit",
        description: "Add the support parts the datasheet circuit of a placed part asks for, sized from the given inputs and connected to its pins; parts that are already there are kept",
        input_schema: schema(
            json!({
                "component": {"type": "integer", "minimum": 1},
                "inputs": {"type": "object", "additionalProperties": {"type": "number"}},
                "parts": {"type": "array", "maxItems": 64, "items": {"type": "string"}},
                "resize": {"type": "boolean"}
            }),
            &["component"],
        ),
    }]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AddParams {
    component: Id,
    /// Input values by name; the circuit's own values stand for the rest.
    #[serde(default)]
    inputs: Inputs,
    /// Support parts to add by their id; all of them when absent.
    #[serde(default)]
    parts: Option<Vec<String>>,
    /// Give support parts that are already there the worked-out value.
    #[serde(default)]
    resize: bool,
}

pub(super) fn run(
    p: &mut Project,
    next: &mut Id,
    command: &str,
    params: &Value,
) -> Option<Result<Value, Error>> {
    (command == "library.add_circuit").then(|| add(p, next, params))
}

fn circuit_of(p: &Project, chip: Id) -> Result<Circuit, Error> {
    let record = p
        .component(chip)
        .ok_or_else(missing)?
        .part
        .and_then(|id| p.library.parts.iter().find(|x| x.id == id));
    record
        .and_then(|r| r.circuit.clone())
        .ok_or_else(|| Error::Invalid("this part has no datasheet circuit".into()))
}

/// The net of a chip pin, or a new one when the pin is free. Every pin of that name joins it.
fn pin_net(p: &mut Project, next: &mut Id, chip: Id, name: &str) -> Result<(Id, PinRef), Error> {
    let part = p.component(chip).ok_or_else(missing)?;
    let pins: Vec<(String, Option<Id>)> = part
        .pins
        .iter()
        .filter(|x| x.number == name || x.name.eq_ignore_ascii_case(name))
        .map(|x| (x.number.clone(), x.net))
        .collect();
    let (first, _) = pins
        .first()
        .cloned()
        .ok_or_else(|| Error::Invalid(format!("the part has no pin {name}")))?;
    let net = match pins.iter().find_map(|(_, net)| *net) {
        Some(net) => net,
        None => {
            // Grounds are one net in a design; every other pin gets its own.
            let wanted = if name.eq_ignore_ascii_case("GND") {
                "GND".to_owned()
            } else {
                format!("{}_{name}", part.reference)
            };
            named_net(p, next, &wanted, name.eq_ignore_ascii_case("GND"))?
        }
    };
    let free: Vec<PinRef> = pins
        .iter()
        .filter(|(_, has)| has.is_none())
        .map(|(number, _)| PinRef {
            component: chip,
            pin: number.clone(),
            unit: None,
        })
        .collect();
    if !free.is_empty() {
        assign(p, net, &free)?;
    }
    let at = pins
        .into_iter()
        .find(|(_, has)| *has == Some(net))
        .map_or(first, |(number, _)| number);
    Ok((
        net,
        PinRef {
            component: chip,
            pin: at,
            unit: None,
        },
    ))
}

fn named_net(p: &mut Project, next: &mut Id, wanted: &str, share: bool) -> Result<Id, Error> {
    if let (true, Some(net)) = (share, p.nets.iter().find(|n| n.name == wanted)) {
        return Ok(net.id);
    }
    let mut name = wanted.to_owned();
    let mut n = 2;
    while p.nets.iter().any(|x| x.name == name) {
        name = format!("{wanted}_{n}");
        n += 1;
    }
    let id = allocate(next)?;
    p.nets.push(Net {
        id,
        name,
        ..Default::default()
    });
    Ok(id)
}

fn add(p: &mut Project, next: &mut Id, params: &Value) -> Result<Value, Error> {
    let a: AddParams = parse(params)?;
    let circuit = circuit_of(p, a.component)?;
    for (id, value) in &a.inputs {
        if !circuit.inputs.iter().any(|i| &i.id == id) || !value.is_finite() {
            return Err(Error::Invalid(format!(
                "{id} is not an input of this circuit, or has no usable value"
            )));
        }
    }
    if let Some(id) = a
        .parts
        .iter()
        .flatten()
        .find(|id| !circuit.parts.iter().any(|x| &x.id == *id))
    {
        return Err(Error::Invalid(format!("the circuit has no part {id}")));
    }
    let sizes = circuit.sizes(&a.inputs).map_err(Error::Invalid)?;
    let there: BTreeMap<String, Id> = pcbcraft_rules::fitted_support(p, a.component)
        .into_iter()
        .collect();
    let chip = p.component(a.component).ok_or_else(missing)?.clone();
    let start = below(p, chip.sheet, chip.position);
    let mut inside: BTreeMap<String, (Id, PinRef)> = BTreeMap::new();
    let (mut added, mut resized) = (Vec::new(), 0usize);
    for (support, size) in circuit.parts.iter().zip(&sizes) {
        let value = support.kind.text(size.value);
        let power = size.power.map(|heat| format!("{}W", rating(heat)));
        if let Some(id) = there.get(&support.id) {
            if a.resize {
                let part = p
                    .components
                    .iter_mut()
                    .find(|c| c.id == *id)
                    .ok_or_else(missing)?;
                part.value = value;
                if let Some(power) = &power {
                    set_component_field(part, POWER_FIELD, Some(power))?;
                }
                resized += 1;
            }
            continue;
        }
        if a.parts
            .as_ref()
            .is_some_and(|only| !only.contains(&support.id))
        {
            continue;
        }
        let (kind, prefix) = support.kind.id();
        let mut n = 1;
        while p
            .components
            .iter()
            .any(|c| c.reference == format!("{prefix}{n}"))
        {
            n += 1;
        }
        let id = allocate(next)?;
        let column = (added.len() % PER_ROW) as f64;
        let row = (added.len() / PER_ROW) as f64;
        let at = Point::new(start.x + column * STEP, start.y + row * STEP);
        let mut part =
            component_template(kind, id, format!("{prefix}{n}"), at).ok_or_else(missing)?;
        part.value = value;
        part.sheet = chip.sheet;
        set_component_field(&mut part, "Purpose", Some(&support.label))?;
        set_component_field(
            &mut part,
            "Source",
            Some(&format!("{} datasheet page {}", chip.value, support.page)),
        )?;
        if let Some(power) = &power {
            set_component_field(&mut part, POWER_FIELD, Some(power))?;
        }
        p.components.push(part);
        for (end, pin) in [(&support.from, "1"), (&support.to, "2")] {
            let own = PinRef {
                component: id,
                pin: pin.into(),
                unit: None,
            };
            let (net, from) = match end.strip_prefix('#') {
                None => pin_net(p, next, a.component, end)?,
                Some(name) => match inside.get(name) {
                    Some(known) => known.clone(),
                    None => {
                        let wanted = format!("{}_{name}", chip.reference);
                        let net = named_net(p, next, &wanted, false)?;
                        inside.insert(name.to_owned(), (net, own.clone()));
                        (net, own.clone())
                    }
                },
            };
            assign(p, net, std::slice::from_ref(&own))?;
            if from != own {
                let wire = allocate(next)?;
                p.wires.push(Wire {
                    id: wire,
                    net,
                    from,
                    to: own,
                });
            }
        }
        added.push(json!({"id": id, "part": support.id}));
    }
    let chip = p
        .components
        .iter_mut()
        .find(|c| c.id == a.component)
        .ok_or_else(missing)?;
    for (id, value) in &a.inputs {
        set_component_field(
            chip,
            &format!("{INPUT_FIELD}{id}"),
            Some(&value.to_string()),
        )?;
    }
    if added.is_empty() && resized == 0 && a.inputs.is_empty() {
        return Err(Error::Invalid(
            "every part of this circuit is already there".into(),
        ));
    }
    Ok(json!({"added": added, "resized": resized}))
}

/// A free row under everything on the chip's page, starting at the chip's column.
fn below(p: &Project, sheet: Id, chip: Point) -> Point {
    let lowest = p
        .components
        .iter()
        .filter(|c| c.sheet == sheet)
        .flat_map(|c| {
            c.pins
                .iter()
                .map(move |pin| c.position.y + pin.offset.y.abs().max(pin.offset.x.abs()))
        })
        .fold(chip.y, f64::max);
    Point::new(chip.x - STEP, lowest + STEP)
}

#[cfg(test)]
mod tests;
