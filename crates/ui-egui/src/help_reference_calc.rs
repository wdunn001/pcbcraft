//! Read-only calculator runs for the Help Reference panel.
//!
//! # Rules
//! - Calls `pcbcraft_calc` directly; no engine commands and no project mutation.
//! - Input parsing mirrors `crates/calc/tests/golden.rs`.
//!
//! # Dependencies
//! - crates/calc/src/lib.rs

use pcbcraft_calc::basic;
use pcbcraft_calc::components;
use pcbcraft_calc::copper;
use pcbcraft_calc::impedance;
use pcbcraft_calc::meta::{CalculatorMeta, InputMeta};
use pcbcraft_calc::spacing;
use pcbcraft_calc::utilities;
use pcbcraft_text::t;
use std::collections::BTreeMap;

/// Format one output line for the panel.
pub(crate) fn fmt_num(name: &str, v: f64) -> (String, String) {
    (name.to_string(), format!("{v:.4}"))
}

/// Seeds inputs from catalog metadata when a calculator opens.
pub(crate) fn seed_inputs(meta: &CalculatorMeta) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for input in meta.inputs {
        if input.optional {
            continue;
        }
        out.insert(input.name.to_string(), seed_one(input));
    }
    if meta.id == "series_parallel" {
        out.insert("kind".into(), "resistor".into());
        out.insert("values".into(), "100,200".into());
    }
    if meta.id == "ohms_law" {
        out.insert("voltage".into(), "5".into());
        out.insert("current".into(), "0.1".into());
    }
    out
}

fn seed_one(input: &InputMeta) -> String {
    if !input.values.is_empty() {
        return input.values[0].to_string();
    }
    match (input.min, input.max) {
        (Some(a), Some(b)) => {
            let mid = (a + b) / 2.0;
            if mid.fract() == 0.0 {
                format!("{}", mid as i64)
            } else {
                format!("{mid:.4}")
            }
        }
        _ => String::new(),
    }
}

fn field_err(key: &str, catalog_key: &str) -> String {
    pcbcraft_text::lookup(catalog_key, &[("field", key)])
}

fn need(inputs: &BTreeMap<String, String>, key: &str) -> Result<f64, String> {
    let raw = inputs
        .get(key)
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| field_err(key, "help.reference.calc.missing_number"))?;
    raw.parse()
        .map_err(|_| field_err(key, "help.reference.calc.missing_number"))
}

fn need_or(inputs: &BTreeMap<String, String>, key: &str, default: f64) -> Result<f64, String> {
    match inputs.get(key).map(|s| s.trim()).filter(|s| !s.is_empty()) {
        None => Ok(default),
        Some(_) => need(inputs, key),
    }
}

fn maybe(inputs: &BTreeMap<String, String>, key: &str) -> Result<Option<f64>, String> {
    match inputs.get(key).map(|s| s.trim()).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(raw) => raw
            .parse()
            .map(Some)
            .map_err(|_| field_err(key, "help.reference.calc.not_number")),
    }
}

fn maybe_i64(inputs: &BTreeMap<String, String>, key: &str) -> Result<Option<i64>, String> {
    match inputs.get(key).map(|s| s.trim()).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(raw) => {
            let n: f64 = raw
                .parse()
                .map_err(|_| field_err(key, "help.reference.calc.not_integer"))?;
            if n.fract() != 0.0 {
                return Err(field_err(key, "help.reference.calc.not_integer"));
            }
            Ok(Some(n as i64))
        }
    }
}

fn flag(inputs: &BTreeMap<String, String>, key: &str) -> Result<bool, String> {
    match inputs.get(key).map(|s| s.trim()).filter(|s| !s.is_empty()) {
        None => Ok(false),
        Some("true") => Ok(true),
        Some("false") => Ok(false),
        Some(_) => Err(field_err(key, "help.reference.calc.not_boolean")),
    }
}

fn text(inputs: &BTreeMap<String, String>, key: &str) -> Result<String, String> {
    inputs
        .get(key)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| field_err(key, "help.reference.calc.missing_text"))
}

fn text_or(inputs: &BTreeMap<String, String>, key: &str, default: &str) -> Result<String, String> {
    match inputs.get(key).map(|s| s.trim()).filter(|s| !s.is_empty()) {
        None => Ok(default.to_string()),
        Some(_) => text(inputs, key),
    }
}

fn maybe_text(inputs: &BTreeMap<String, String>, key: &str) -> Result<Option<String>, String> {
    match inputs.get(key).map(|s| s.trim()).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(s) => Ok(Some(s.to_string())),
    }
}

fn list(inputs: &BTreeMap<String, String>, key: &str) -> Result<Vec<f64>, String> {
    let raw = inputs
        .get(key)
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| field_err(key, "help.reference.calc.missing_array"))?;
    let nums: Result<Vec<f64>, _> = raw.split(',').map(|s| s.trim().parse()).collect();
    nums.map_err(|_| field_err(key, "help.reference.calc.array_non_numeric"))
}

fn unknown_choice(field: &str, value: &str) -> String {
    pcbcraft_text::lookup(
        "help.reference.calc.unknown_choice",
        &[("field", field), ("value", value)],
    )
}

fn parse_component_kind(inputs: &BTreeMap<String, String>) -> Result<basic::ComponentKind, String> {
    match text(inputs, "kind")?.as_str() {
        "resistor" => Ok(basic::ComponentKind::Resistor),
        "capacitor" => Ok(basic::ComponentKind::Capacitor),
        "inductor" => Ok(basic::ComponentKind::Inductor),
        other => Err(unknown_choice("kind", other)),
    }
}

fn parse_rc_rl_kind(inputs: &BTreeMap<String, String>) -> Result<basic::RcRlKind, String> {
    match text(inputs, "kind")?.as_str() {
        "rc" => Ok(basic::RcRlKind::Rc),
        "rl" => Ok(basic::RcRlKind::Rl),
        other => Err(unknown_choice("kind", other)),
    }
}

fn parse_decibel_mode(inputs: &BTreeMap<String, String>) -> Result<basic::DecibelMode, String> {
    match text(inputs, "mode")?.as_str() {
        "power_ratio" => Ok(basic::DecibelMode::PowerRatio),
        "voltage_ratio" => Ok(basic::DecibelMode::VoltageRatio),
        "dbm_to_w" => Ok(basic::DecibelMode::DbmToW),
        "w_to_dbm" => Ok(basic::DecibelMode::WToDbm),
        other => Err(unknown_choice("mode", other)),
    }
}

fn parse_layer(inputs: &BTreeMap<String, String>) -> Result<copper::CopperLayer, String> {
    match text(inputs, "layer")?.as_str() {
        "external" => Ok(copper::CopperLayer::External),
        "internal" => Ok(copper::CopperLayer::Internal),
        other => Err(unknown_choice("layer", other)),
    }
}

fn parse_method(inputs: &BTreeMap<String, String>) -> Result<copper::TraceMethod, String> {
    match text(inputs, "method")?.as_str() {
        "auto" => Ok(copper::TraceMethod::Auto),
        "ipc2152" => Ok(copper::TraceMethod::Ipc2152),
        "ipc2221" => Ok(copper::TraceMethod::Ipc2221),
        other => Err(unknown_choice("method", other)),
    }
}

fn parse_location(inputs: &BTreeMap<String, String>) -> Result<spacing::SpacingLocation, String> {
    match text(inputs, "location")?.as_str() {
        "B1" => Ok(spacing::SpacingLocation::B1),
        "B2" => Ok(spacing::SpacingLocation::B2),
        "B3" => Ok(spacing::SpacingLocation::B3),
        "B4" => Ok(spacing::SpacingLocation::B4),
        "A5" => Ok(spacing::SpacingLocation::A5),
        "A6" => Ok(spacing::SpacingLocation::A6),
        "A7" => Ok(spacing::SpacingLocation::A7),
        other => Err(unknown_choice("location", other)),
    }
}

fn parse_ovc(inputs: &BTreeMap<String, String>) -> Result<spacing::OvervoltageCategory, String> {
    match text(inputs, "overvoltage_category")?.as_str() {
        "I" => Ok(spacing::OvervoltageCategory::I),
        "II" => Ok(spacing::OvervoltageCategory::II),
        "III" => Ok(spacing::OvervoltageCategory::III),
        "IV" => Ok(spacing::OvervoltageCategory::IV),
        other => Err(unknown_choice("overvoltage_category", other)),
    }
}

fn parse_pollution(inputs: &BTreeMap<String, String>) -> Result<spacing::PollutionDegree, String> {
    match text(inputs, "pollution_degree")?.as_str() {
        "1" => Ok(spacing::PollutionDegree::D1),
        "2" => Ok(spacing::PollutionDegree::D2),
        "3" => Ok(spacing::PollutionDegree::D3),
        other => Err(unknown_choice("pollution_degree", other)),
    }
}

fn parse_material(inputs: &BTreeMap<String, String>) -> Result<spacing::MaterialGroup, String> {
    match text(inputs, "material_group")?.as_str() {
        "I" => Ok(spacing::MaterialGroup::G1),
        "II" => Ok(spacing::MaterialGroup::G2),
        "IIIa" => Ok(spacing::MaterialGroup::G3A),
        "IIIb" => Ok(spacing::MaterialGroup::G3B),
        other => Err(unknown_choice("material_group", other)),
    }
}

fn parse_insulation(inputs: &BTreeMap<String, String>) -> Result<spacing::Insulation, String> {
    match text(inputs, "insulation")?.as_str() {
        "functional" => Ok(spacing::Insulation::Functional),
        "basic" => Ok(spacing::Insulation::Basic),
        "reinforced" => Ok(spacing::Insulation::Reinforced),
        other => Err(unknown_choice("insulation", other)),
    }
}

fn parse_timer_mode(inputs: &BTreeMap<String, String>) -> Result<components::Timer555Mode, String> {
    match text(inputs, "mode")?.as_str() {
        "astable" => Ok(components::Timer555Mode::Astable),
        "monostable" => Ok(components::Timer555Mode::Monostable),
        other => Err(unknown_choice("mode", other)),
    }
}

fn parse_topology(inputs: &BTreeMap<String, String>) -> Result<components::OpampTopology, String> {
    match text(inputs, "topology")?.as_str() {
        "inverting" => Ok(components::OpampTopology::Inverting),
        "non_inverting" => Ok(components::OpampTopology::NonInverting),
        other => Err(unknown_choice("topology", other)),
    }
}

fn parse_rating(inputs: &BTreeMap<String, String>) -> Result<components::InsulationRating, String> {
    match text_or(inputs, "insulation_rating", "75C")?.as_str() {
        "60C" => Ok(components::InsulationRating::C60),
        "75C" => Ok(components::InsulationRating::C75),
        "90C" => Ok(components::InsulationRating::C90),
        other => Err(unknown_choice("insulation_rating", other)),
    }
}

/// Run one calculator and return labelled result rows for display.
pub(crate) fn evaluate(
    id: &str,
    inputs: &BTreeMap<String, String>,
) -> Result<Vec<(String, String)>, String> {
    let mut rows = Vec::new();
    match id {
        "ohms_law" => {
            let out = basic::ohms_law(basic::OhmsLaw {
                voltage: maybe(inputs, "voltage")?,
                current: maybe(inputs, "current")?,
                resistance: maybe(inputs, "resistance")?,
            })
            .map_err(|e| e.to_string())?;
            rows.push(fmt_num("voltage", out.voltage));
            rows.push(fmt_num("current", out.current));
            rows.push(fmt_num("resistance", out.resistance));
            rows.push(fmt_num("power", out.power));
        }
        "series_parallel" => {
            let out = basic::series_parallel(basic::SeriesParallel {
                kind: parse_component_kind(inputs)?,
                values: list(inputs, "values")?,
            })
            .map_err(|e| e.to_string())?;
            rows.push(fmt_num("series", out.series));
            rows.push(fmt_num("parallel", out.parallel));
        }
        "voltage_divider" => {
            let out = basic::voltage_divider(basic::VoltageDivider {
                vin: need(inputs, "vin")?,
                r1: need(inputs, "r1")?,
                r2: need(inputs, "r2")?,
                load: maybe(inputs, "load")?,
            })
            .map_err(|e| e.to_string())?;
            rows.push(fmt_num("vout", out.vout));
            rows.push(fmt_num("current", out.current));
        }
        "led_resistor" => {
            let out = basic::led_resistor(basic::LedResistor {
                supply: need(inputs, "supply")?,
                forward_voltage: need(inputs, "forward_voltage")?,
                current: need(inputs, "current")?,
                series: basic::ESeries::E24,
            })
            .map_err(|e| e.to_string())?;
            rows.push(fmt_num("resistance", out.resistance));
            rows.push(fmt_num("power", out.power));
            rows.push(fmt_num("nearest_standard", out.nearest_standard));
        }
        "rc_rl_time_constant" => {
            let out = basic::rc_rl_time_constant(basic::RcRl {
                kind: parse_rc_rl_kind(inputs)?,
                resistance: need(inputs, "resistance")?,
                capacitance: maybe(inputs, "capacitance")?,
                inductance: maybe(inputs, "inductance")?,
            })
            .map_err(|e| e.to_string())?;
            rows.push(fmt_num("tau", out.tau));
            rows.push(fmt_num("cutoff", out.cutoff));
        }
        "lc_resonance" => {
            let out = basic::lc_resonance(basic::LcResonance {
                inductance: maybe(inputs, "inductance")?,
                capacitance: maybe(inputs, "capacitance")?,
                frequency: maybe(inputs, "frequency")?,
            })
            .map_err(|e| e.to_string())?;
            rows.push(fmt_num("frequency", out.frequency));
        }
        "reactance" => {
            let out = basic::reactance(basic::Reactance {
                frequency: need(inputs, "frequency")?,
                capacitance: maybe(inputs, "capacitance")?,
                inductance: maybe(inputs, "inductance")?,
            })
            .map_err(|e| e.to_string())?;
            if let Some(x) = out.xc {
                rows.push(fmt_num("xc", x));
            }
            if let Some(x) = out.xl {
                rows.push(fmt_num("xl", x));
            }
        }
        "decibel" => {
            let out = basic::decibel(basic::Decibel {
                mode: parse_decibel_mode(inputs)?,
                value: need(inputs, "value")?,
            })
            .map_err(|e| e.to_string())?;
            if let Some(v) = out.db {
                rows.push(fmt_num("db", v));
            }
            if let Some(v) = out.dbm {
                rows.push(fmt_num("dbm", v));
            }
            if let Some(v) = out.watts {
                rows.push(fmt_num("watts", v));
            }
        }
        "trace_width" => {
            let out = copper::trace_width(copper::TraceWidth {
                current: need(inputs, "current")?,
                temperature_rise: need_or(inputs, "temperature_rise", 10.0)?,
                copper_weight: need_or(inputs, "copper_weight", 1.0)?,
                layer: parse_layer(inputs)?,
                method: parse_method(inputs)?,
            })
            .map_err(|e| e.to_string())?;
            rows.push(fmt_num("width_mm", out.width_mm));
            rows.push(fmt_num("width_mil", out.width_mil));
            rows.push(("method_used".into(), out.method_used.to_string()));
        }
        "via_current_resistance" => {
            let out = copper::via_current_resistance(copper::ViaCurrent {
                drill: need(inputs, "drill")?,
                plating: need_or(inputs, "plating", 25.0)?,
                length: need_or(inputs, "length", 1.6)?,
                temperature_rise: need_or(inputs, "temperature_rise", 10.0)?,
                target_current: maybe(inputs, "target_current")?,
            })
            .map_err(|e| e.to_string())?;
            rows.push(fmt_num("barrel_area", out.barrel_area));
            rows.push(fmt_num("current", out.current));
            rows.push(fmt_num("resistance", out.resistance));
            if let Some(c) = out.count {
                rows.push(fmt_num("count", c));
            }
        }
        "trace_resistance_drop" => {
            let out = copper::trace_resistance_drop(copper::TraceResistance {
                width: need(inputs, "width")?,
                copper_weight: need(inputs, "copper_weight")?,
                length: need(inputs, "length")?,
                current: need(inputs, "current")?,
                temperature: need(inputs, "temperature")?,
            })
            .map_err(|e| e.to_string())?;
            rows.push(fmt_num("resistance", out.resistance));
            rows.push(fmt_num("voltage_drop", out.voltage_drop));
            rows.push(fmt_num("power", out.power));
        }
        "microstrip" => {
            let out = impedance::microstrip(impedance::Microstrip {
                width: maybe(inputs, "width")?,
                height: need(inputs, "height")?,
                er: need(inputs, "er")?,
                thickness: need(inputs, "thickness")?,
                target: maybe(inputs, "target")?,
            })
            .map_err(|e| e.to_string())?;
            if let Some(z) = out.z0 {
                rows.push(fmt_num("z0", z));
            }
            if let Some(w) = out.width_for_target {
                rows.push(fmt_num("width_for_target", w));
            }
        }
        "embedded_microstrip" => {
            let out = impedance::embedded_microstrip(impedance::EmbeddedMicrostrip {
                width: need(inputs, "width")?,
                height: need(inputs, "height")?,
                cover: need(inputs, "cover")?,
                er: need(inputs, "er")?,
                thickness: need(inputs, "thickness")?,
            })
            .map_err(|e| e.to_string())?;
            rows.push(fmt_num("z0", out.z0));
            rows.push(fmt_num("eeff", out.eeff));
        }
        "stripline" => {
            let out = impedance::stripline(impedance::Stripline {
                width: need(inputs, "width")?,
                spacing: need(inputs, "spacing")?,
                er: need(inputs, "er")?,
                thickness: need(inputs, "thickness")?,
            })
            .map_err(|e| e.to_string())?;
            rows.push(fmt_num("z0", out.z0));
        }
        "coplanar_waveguide" => {
            let out = impedance::coplanar_waveguide(impedance::CoplanarWaveguide {
                width: need(inputs, "width")?,
                gap: need(inputs, "gap")?,
                height: need(inputs, "height")?,
                er: need(inputs, "er")?,
                ground_backed: flag(inputs, "ground_backed")?,
            })
            .map_err(|e| e.to_string())?;
            rows.push(fmt_num("z0", out.z0));
            rows.push(fmt_num("eeff", out.eeff));
        }
        "differential_pair" => {
            let out = impedance::differential_pair(impedance::DifferentialPair {
                width: need(inputs, "width")?,
                gap: need(inputs, "gap")?,
                height: need(inputs, "height")?,
                er: need(inputs, "er")?,
                thickness: need(inputs, "thickness")?,
                target: maybe(inputs, "target")?,
            })
            .map_err(|e| e.to_string())?;
            rows.push(fmt_num("zdiff", out.zdiff));
            rows.push(fmt_num("z0_single", out.z0_single));
        }
        "propagation_delay" => {
            let out = impedance::propagation_delay(impedance::PropagationDelay {
                eeff: need(inputs, "eeff")?,
                length: maybe(inputs, "length")?,
                skew_budget: maybe(inputs, "skew_budget")?,
            })
            .map_err(|e| e.to_string())?;
            rows.push(fmt_num("delay", out.delay));
            rows.push(fmt_num("delay_inch", out.delay_inch));
        }
        "crosstalk" => {
            let out = impedance::crosstalk(impedance::Crosstalk {
                gap: need(inputs, "gap")?,
                height: need(inputs, "height")?,
                width: need(inputs, "width")?,
            })
            .map_err(|e| e.to_string())?;
            rows.push(fmt_num("coupling", out.coupling));
            rows.push(fmt_num("coupling_db", out.coupling_db));
        }
        "conductor_spacing_ipc2221" => {
            let out = spacing::conductor_spacing_ipc2221(spacing::ConductorSpacing {
                voltage: need(inputs, "voltage")?,
                location: parse_location(inputs)?,
            })
            .map_err(|e| e.to_string())?;
            rows.push(fmt_num("spacing", out.spacing));
        }
        "creepage_clearance_iec60664" => {
            let out = spacing::creepage_clearance_iec60664(spacing::CreepageClearance {
                working_voltage: need(inputs, "working_voltage")?,
                mains_voltage: need(inputs, "mains_voltage")?,
                overvoltage_category: parse_ovc(inputs)?,
                pollution_degree: parse_pollution(inputs)?,
                material_group: parse_material(inputs)?,
                insulation: parse_insulation(inputs)?,
                altitude: 0.0,
            })
            .map_err(|e| e.to_string())?;
            rows.push(fmt_num("clearance", out.clearance));
            rows.push(fmt_num("creepage", out.creepage));
        }
        "decoupling_capacitor" => {
            let out = components::decoupling_capacitor(components::Decoupling {
                current_step: need(inputs, "current_step")?,
                step_time: need(inputs, "step_time")?,
                ripple: need(inputs, "ripple")?,
                esl: need_or(inputs, "esl", 1.0e-9)?,
                capacitance: maybe(inputs, "capacitance")?,
            })
            .map_err(|e| e.to_string())?;
            rows.push(fmt_num("capacitance_needed", out.capacitance_needed));
            rows.push(fmt_num("impedance_target", out.impedance_target));
        }
        "i2c_pullup" => {
            let out = components::i2c_pullup(components::I2cPullup {
                vcc: need(inputs, "vcc")?,
                vol_max: need(inputs, "vol_max")?,
                iol: need(inputs, "iol")?,
                rise_time: need(inputs, "rise_time")?,
                bus_capacitance: need(inputs, "bus_capacitance")?,
            })
            .map_err(|e| e.to_string())?;
            rows.push(fmt_num("rp_min", out.rp_min));
            rows.push(fmt_num("rp_max", out.rp_max));
        }
        "crystal_load_capacitors" => {
            let out = components::crystal_load_capacitors(components::CrystalCaps {
                load_capacitance: need(inputs, "load_capacitance")?,
                stray_capacitance: need(inputs, "stray_capacitance")?,
                c1: maybe(inputs, "c1")?,
                c2: maybe(inputs, "c2")?,
            })
            .map_err(|e| e.to_string())?;
            if let Some(v) = out.c1_c2 {
                rows.push(fmt_num("c1_c2", v));
            }
        }
        "timer_555" => {
            let out = components::timer_555(components::Timer555 {
                mode: parse_timer_mode(inputs)?,
                r1: need(inputs, "r1")?,
                r2: maybe(inputs, "r2")?,
                c: need(inputs, "c")?,
            })
            .map_err(|e| e.to_string())?;
            if let Some(v) = out.frequency {
                rows.push(fmt_num("frequency", v));
            }
        }
        "opamp_gain" => {
            let out = components::opamp_gain(components::OpampGain {
                topology: parse_topology(inputs)?,
                rf: need(inputs, "rf")?,
                rin: need(inputs, "rin")?,
            })
            .map_err(|e| e.to_string())?;
            rows.push(fmt_num("gain", out.gain));
            rows.push(fmt_num("gain_db", out.gain_db));
        }
        "ldo_thermal" => {
            let out = components::ldo_thermal(components::LdoThermal {
                vin: need(inputs, "vin")?,
                vout: need(inputs, "vout")?,
                iout: need(inputs, "iout")?,
                iq: need(inputs, "iq")?,
                theta_ja: need(inputs, "theta_ja")?,
                ambient: need(inputs, "ambient")?,
                tj_max: 125.0,
            })
            .map_err(|e| e.to_string())?;
            rows.push(fmt_num("tj", out.tj));
            rows.push(fmt_num("power", out.power));
        }
        "battery_life" => {
            let out = components::battery_life(components::BatteryLife {
                capacity: need(inputs, "capacity")?,
                active_current: need(inputs, "active_current")?,
                sleep_current: need_or(inputs, "sleep_current", 0.0)?,
                active_fraction: need(inputs, "active_fraction")?,
                usable_fraction: need(inputs, "usable_fraction")?,
            })
            .map_err(|e| e.to_string())?;
            rows.push(fmt_num("hours", out.hours));
            rows.push(fmt_num("days", out.days));
        }
        "wire_gauge" => {
            let out = components::wire_gauge(components::WireGauge {
                awg: maybe_i64(inputs, "awg")?,
                current: maybe(inputs, "current")?,
                insulation_rating: parse_rating(inputs)?,
            })
            .map_err(|e| e.to_string())?;
            if let Some(v) = out.ampacity {
                rows.push(fmt_num("ampacity", v));
            }
        }
        "resistor_code" => {
            let bands: Vec<String> = inputs
                .get("bands")
                .map(|s| {
                    s.split(',')
                        .map(|b| b.trim().to_string())
                        .filter(|b| !b.is_empty())
                        .collect()
                })
                .unwrap_or_default();
            let out = components::resistor_code(components::ResistorCode {
                bands,
                smd_code: maybe_text(inputs, "smd_code")?,
                value: maybe(inputs, "value")?,
            })
            .map_err(|e| e.to_string())?;
            if let Some(v) = out.resistance {
                rows.push(fmt_num("resistance", v));
            }
        }
        "e_series" => {
            let series = components::Series::parse(&text(inputs, "series")?)
                .ok_or_else(|| t!("help.reference.calc.unknown_series"))?;
            let out = components::e_series(components::ESeriesInput {
                value: need(inputs, "value")?,
                series,
            })
            .map_err(|e| e.to_string())?;
            rows.push(fmt_num("nearest", out.nearest));
        }
        "unit_converter" => {
            let from = utilities::LengthUnit::parse(&text(inputs, "from")?)
                .ok_or_else(|| field_err("from", "help.reference.calc.unknown_unit"))?;
            let to = utilities::LengthUnit::parse(&text(inputs, "to")?)
                .ok_or_else(|| field_err("to", "help.reference.calc.unknown_unit"))?;
            let out = utilities::unit_converter(utilities::UnitConvert {
                value: need(inputs, "value")?,
                from,
                to,
            })
            .map_err(|e| e.to_string())?;
            rows.push(fmt_num("value", out.value));
        }
        "thermal_via_count" => {
            let out = utilities::thermal_via_count(utilities::ThermalVias {
                drill: need(inputs, "drill")?,
                plating: need(inputs, "plating")?,
                length: need(inputs, "length")?,
                target_rth: need(inputs, "target_rth")?,
                filled: flag(inputs, "filled")?,
            })
            .map_err(|e| e.to_string())?;
            rows.push(fmt_num("rth_one_via", out.rth_one_via));
            rows.push(("count".into(), out.count.to_string()));
        }
        "rlgc" => {
            let out = impedance::rlgc(impedance::Rlgc {
                width: need(inputs, "width")?,
                height: need(inputs, "height")?,
                er: need(inputs, "er")?,
                df: need(inputs, "df")?,
                copper_weight: need(inputs, "copper_weight")?,
                frequency: need(inputs, "frequency")?,
            })
            .map_err(|e| e.to_string())?;
            rows.push(fmt_num("z0", out.z0));
            rows.push(fmt_num("loss_db_per_m", out.loss_db_per_m));
        }
        other => return Err(t!("help.reference.unknown_calculator", id = other)),
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pcbcraft_calc::meta;

    #[test]
    fn calculator_groups_match_catalog_categories() -> Result<(), String> {
        let mut groups = std::collections::BTreeSet::new();
        for c in meta::CALCULATORS.iter() {
            groups.insert(c.group);
        }
        let expected = [
            "basic",
            "copper",
            "impedance",
            "spacing",
            "components",
            "utilities",
        ];
        for g in expected {
            if !groups.contains(g) {
                return Err(format!("missing calculator group {g}"));
            }
        }
        Ok(())
    }

    #[test]
    fn via_calculator_returns_current_for_default_inputs() -> Result<(), String> {
        let meta = meta::calculator("via_current_resistance").ok_or("meta")?;
        let inputs = seed_inputs(meta);
        let rows = evaluate("via_current_resistance", &inputs)?;
        assert!(rows.iter().any(|(k, _)| k == "current"), "current is shown");
        Ok(())
    }
}
