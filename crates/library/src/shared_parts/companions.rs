//! Turns the open positions of a shared part into a [`Circuit`] that can be placed and checked.
//!
//! # Rules
//! - Only a position whose value is one plain size between two ends becomes a support part. A
//!   range, a sentence or a choice stays text for the person; no size is guessed.
//! - The shunt of an amplifier with a stated gain is sized from the person's own current, heat
//!   and output voltage, because its datasheet gives the formula and not a value.
//! - Content that is already inside the part never becomes a support part.
//!
//! # Dependencies
//! - crates/library/src/circuit.rs
use super::{list, number, words};
use crate::SymbolDefinition;
use crate::circuit::{Circuit, CircuitInput, Fit, LayoutRule, Support, SupportKind};
use serde_json::Value;

/// Largest gap for a rule that says close and gives no number.
const CLOSE_MM: f64 = 5.0;
/// Largest difference for sense tracks when the rule gives no number.
const ALIKE_MM: f64 = 1.0;

/// A name formulas can use, made from the record's id or role.
fn id(text: &str, taken: &[Support]) -> String {
    let mut name: String = text
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .take(24)
        .collect();
    if !name.starts_with(|c: char| c.is_ascii_lowercase()) {
        name.insert_str(0, "p_");
    }
    let mut unique = name.clone();
    let mut n = 2;
    while taken.iter().any(|p| p.id == unique) || INPUTS.contains(&unique.as_str()) {
        unique = format!("{name}_{n}");
        n += 1;
    }
    unique
}

const INPUTS: [&str; 4] = ["i_max", "p_max", "out_max", "gain"];

fn kind(row: &Value) -> Option<SupportKind> {
    let class = words(&row["requirement"]["class"]);
    match class.split('.').next()? {
        "resistor" => Some(SupportKind::Resistor),
        "capacitor" => Some(SupportKind::Capacitor),
        "inductor" => Some(SupportKind::Inductor),
        _ => None,
    }
}

fn page(row: &Value) -> Option<u32> {
    row["page"]
        .as_u64()
        .and_then(|p| u32::try_from(p).ok())
        .filter(|p| *p > 0)
}

/// The two ends of a position, when both are pins of the part or nets of the circuit.
fn ends(row: &Value, symbol: &SymbolDefinition) -> Option<(String, String)> {
    let pins: Vec<String> = list(&row["pins"]).map(words).collect();
    let [from, to] = pins.as_slice() else {
        return None;
    };
    let known = |end: &String| {
        end.len() > 1 && end.starts_with('#')
            || symbol
                .pins
                .iter()
                .any(|p| p.number == *end || p.name.eq_ignore_ascii_case(end))
    };
    (known(from) && known(to) && from != to).then(|| (from.clone(), to.clone()))
}

fn input(id: &str, label: &str, unit: &str, value: f64) -> CircuitInput {
    CircuitInput {
        id: id.into(),
        label: label.into(),
        unit: unit.into(),
        value,
        page: None,
    }
}

/// The circuit of a record, `None` when nothing in it can be placed or checked.
pub(super) fn circuit(record: &Value, symbol: &SymbolDefinition) -> Option<Circuit> {
    let mut out = Circuit {
        name: words(&record["description"]),
        ..Circuit::default()
    };
    let gain = number(&record["characteristics"]["gain"]);
    for row in list(&record["structure"]["positions"]) {
        let (Some(kind), Some(page), Some((from, to))) = (kind(row), page(row), ends(row, symbol))
        else {
            continue;
        };
        let class = words(&row["requirement"]["class"]);
        let size = kind.read(&words(&row["value"]));
        let (value, power) = match (size, gain) {
            (Some(size), _) => (kind.stored_literal(size), String::new()),
            (None, Some(gain))
                if class == "resistor.shunt" && !out.inputs.iter().any(|i| i.id == "gain") =>
            {
                out.inputs.extend([
                    input("i_max", "Largest current", "A", 1.0),
                    input("p_max", "Heat allowed in the shunt", "W", 0.25),
                    input("out_max", "Output voltage at that current", "V", 3.0),
                    input("gain", "Gain", "V/V", gain),
                ]);
                (
                    "shunt_down(min(p_max / i_max^2, out_max / (gain * i_max)))".to_owned(),
                    String::new(),
                )
            }
            _ => continue,
        };
        let limits = &row["requirement"]["limits"];
        let bound = |side: &str| {
            ["capacitance", "resistance", "inductance"]
                .iter()
                .any(|key| number(&limits[*key][side]).is_some())
        };
        let fit = match (bound("min"), bound("max")) {
            (true, false) => Fit::AtLeast,
            (false, true) => Fit::AtMost,
            _ => Fit::About,
        };
        let count = row["quantity"].as_u64().unwrap_or(1);
        // Two resistors are seldom in parallel, so only capacitors are repeated as drawn.
        if count == 0 || count > 8 || (count > 1 && kind != SupportKind::Capacitor) {
            continue;
        }
        let name = Some(words(&row["id"]))
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| words(&row["role"]));
        for _ in 0..count {
            let id = id(&name, &out.parts);
            let power = if size.is_none() {
                format!("i_max^2 * {id}")
            } else {
                power.clone()
            };
            out.parts.push(Support {
                id,
                label: words(&row["role"]),
                kind,
                from: from.clone(),
                to: to.clone(),
                value: value.clone(),
                power,
                fit,
                required: row["required"].as_bool().unwrap_or(true),
                page,
                quote: String::new(),
            });
        }
    }
    let rules: Vec<LayoutRule> = list(&record["design"]["rules"])
        .filter_map(|rule| layout(rule, &out.parts))
        .collect();
    out.layout = rules;
    let useful = !out.parts.is_empty() || !out.layout.is_empty();
    // A record that does not work out as a circuit still shows as text.
    (useful && out.validate().is_ok()).then_some(out)
}

fn layout(rule: &Value, parts: &[Support]) -> Option<LayoutRule> {
    let page = page(rule)?;
    let pins: Vec<String> = list(&rule["pins"]).map(words).collect();
    let names = |end: &String| pins.iter().any(|p| p.eq_ignore_ascii_case(end));
    let between = parts.iter().find(|p| names(&p.from) && names(&p.to));
    let most = number(&rule["value_mm"]);
    let pair = || -> Option<[String; 2]> { pins.clone().try_into().ok() };
    match rule["kind"].as_str()? {
        "near" => {
            // The first pin is the one to be close to; the other is usually ground.
            let part = between.or_else(|| {
                let first = pins.first()?;
                parts.iter().find(|p| {
                    [&p.from, &p.to]
                        .iter()
                        .any(|e| e.eq_ignore_ascii_case(first))
                })
            })?;
            (!part.from.starts_with('#')).then(|| LayoutRule::Near {
                part: part.id.clone(),
                pin: part.from.clone(),
                max_mm: most.unwrap_or(CLOSE_MM),
                page,
            })
        }
        "kelvin" => Some(LayoutRule::Kelvin {
            part: between?.id.clone(),
            pins: pair()?,
            page,
        }),
        "matched" => Some(LayoutRule::Matched {
            part: between?.id.clone(),
            pins: pair()?,
            max_mm: most.unwrap_or(ALIKE_MM),
            page,
        }),
        "keep_out" => {
            let area: Vec<f64> = list(&rule["area"]).filter_map(Value::as_f64).collect();
            let [x1, y1, x2, y2] = area.as_slice() else {
                return None;
            };
            Some(LayoutRule::KeepClear {
                min: [x1.min(*x2), y1.min(*y2)],
                max: [x1.max(*x2), y1.max(*y2)],
                page,
            })
        }
        _ => None,
    }
}
