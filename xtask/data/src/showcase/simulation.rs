//! DC simulation setup of the showcase: which parts stand for sources, and the saved probes.
//!
//! # Rules
//! - Only `component.field` and `probe.add` are used; no part, net or copper changes.
//! - A source voltage is a model input. The regulator is an ideal source, not a regulator model.
//! - Probes are added last so they take no id from anything else in the design.
//!
//! # Dependencies
//! - crates/engine/src/sim.rs
//! - crates/engine/src/probe.rs
//!
//! # Do not
//! - Store a reading; the app solves each time.
use super::{Gen, Res};
use serde_json::json;

/// Part, `sim.model`, `sim.value` and, for a part with more than two pins, `sim.pins`.
const MODELS: &[(&str, &str, &str, Option<&str>)] = &[
    // The USB connector supplies 5 V between VBUS_RAW (pin 2) and ground (pin 1).
    ("J1", "V", "5", Some("2,1")),
    ("F1", "R", "0.5", None),
    ("J2", "V", "3.7", None),
    // The regulator output, held at 3.3 V.
    ("U2", "V", "3.3", Some("5,2")),
    // The load switch, closed.
    ("U7", "R", "0.1", Some("1,5")),
    // The charger draws 100 mA from the USB supply, through the fuse.
    ("U1", "I", "0.1", Some("1,2")),
    // The microcontroller draws 50 mA from the 3V3 rail, the load the
    // regulator's thermal figures assume.
    ("U3", "R", "66", Some("1,16")),
    ("R5", "R", "10k", None),
    ("R8", "R", "4.7k", None),
    ("R9", "R", "4.7k", None),
];

/// Probed net, label, and the voltage it should read with its tolerance in percent.
/// Thermal inputs for the showcase LDO: a light load so ERC reports no regulator warning.
const REGULATOR_THERMAL: &[(&str, &str)] = &[
    ("reg.vin", "4.0"),
    ("reg.vout", "3.3"),
    ("reg.iload", "0.05"),
    ("reg.iq", "0.00005"),
    ("reg.ambient", "25"),
    ("reg.theta_ja", "65"),
    ("reg.tj_max", "125"),
    ("reg.iout_max", "0.15"),
];

const PROBES: &[(&str, &str, f64, f64)] = &[
    ("VBUS", "USB supply", 4.95, 5.0),
    ("VBAT", "Battery", 3.7, 15.0),
    ("3V3", "3V3 rail", 3.3, 5.0),
    ("3V3S", "Sensor rail", 3.3, 5.0),
    ("I2C_SCL", "I2C clock idle", 3.3, 10.0),
    ("NRST", "Reset line", 3.3, 10.0),
];

/// Mark the simulated parts and place the probes.
pub fn add(g: &mut Gen) -> Res<()> {
    for (reference, model, value, pins) in MODELS {
        let fields = [
            ("sim.model", Some(*model)),
            ("sim.value", Some(*value)),
            ("sim.pins", *pins),
        ];
        for (key, value) in fields {
            if let Some(value) = value {
                g.cmd(
                    "component.field",
                    json!({"reference": reference, "key": key, "value": value}),
                )?;
            }
        }
    }
    for (key, value) in REGULATOR_THERMAL {
        g.cmd(
            "component.field",
            json!({"reference": "U2", "key": key, "value": value}),
        )?;
    }
    for (net, label, target, tolerance) in PROBES {
        let net = g
            .nets
            .get(*net)
            .copied()
            .ok_or_else(|| format!("unknown net {net}"))?;
        g.cmd(
            "probe.add",
            json!({"net": net, "label": label, "expect": {"target": target, "tolerance_percent": tolerance}}),
        )?;
    }
    Ok(())
}
