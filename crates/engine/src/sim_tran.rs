//! The `sim.tran` command: its parameters, their bounds and the shape of its answer.
//!
//! # Rules
//! - Read-only: `sim.tran` never changes the project or revision.
//! - Parts use the `sim.model` and `sim.value` fields of `sim.dc`; `C` and `L` are modelled
//!   here. A source may carry `sim.wave`, read by `SourceWave::parse`.
//! - The answer is `method`, `steps` and `waves`, one entry per probed net and per source or
//!   inductor current: `id` (`v:<net name>` or `i:<reference>`), `unit`, `samples`, `min`,
//!   `max` and `final`. No probes means every net. Samples stay out of the answer.
//!
//! # Dependencies
//! - docs/adr-0002-transient-simulation.md
//! - crates/engine/src/sim.rs
//! - crates/sim/src/tran.rs
//! - crates/sim/src/source.rs
//!
//! # Do not
//! - Do not run an external program or touch the UI.
use super::*;
use pcbcraft_sim::Method;

/// Shortest and longest run, in seconds.
const T_END: (f64, f64) = (1e-9, 10.0);
/// Shortest time step, in seconds. The longest is the run length.
const STEP_MIN: f64 = 1e-12;
/// Most nets one call may probe.
const MAX_PROBES: usize = 64;
/// Longest probed net name, in bytes.
const MAX_PROBE_NAME: usize = 256;

pub(super) fn commands() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: "sim.tran",
        description: "Transient (time domain) simulation of the schematic. Not built yet (#482): every call returns an error. It will use each part's sim.model, sim.value and sim.wave fields, run for t_end seconds in steps of step seconds, and summarise the voltage of each probed net. Read only",
        input_schema: schema(
            json!({
                "t_end": {"type": "number", "minimum": T_END.0, "maximum": T_END.1, "description": "run length in seconds"},
                "step": {"type": "number", "minimum": STEP_MIN, "maximum": T_END.1, "description": "time step in seconds, at most t_end"},
                "method": {"type": "string", "enum": ["backward_euler", "trapezoidal"], "default": "backward_euler"},
                "probes": {"type": "array", "maxItems": MAX_PROBES, "items": {"type": "string", "minLength": 1, "maxLength": MAX_PROBE_NAME}, "description": "net names; none means every net"}
            }),
            &["t_end", "step"],
        ),
    }]
}

/// The checked parameters of one call.
struct TranParams {
    t_end: f64,
    step: f64,
    method: Method,
    probes: Vec<String>,
}

/// Reads and bounds the parameters; every refusal names the field.
fn parse(params: &Value) -> Result<TranParams, String> {
    let map = params
        .as_object()
        .ok_or("sim.tran takes an object with t_end and step")?;
    if let Some(key) = map
        .keys()
        .find(|k| !matches!(k.as_str(), "t_end" | "step" | "method" | "probes"))
    {
        return Err(format!("sim.tran has no parameter {key}"));
    }
    let number = |key: &str, low: f64, high: f64| {
        map.get(key)
            .and_then(Value::as_f64)
            .filter(|v| (low..=high).contains(v))
            .ok_or_else(|| format!("{key} must be a number from {low:e} to {high:e} seconds"))
    };
    let t_end = number("t_end", T_END.0, T_END.1)?;
    let step = number("step", STEP_MIN, t_end)?;
    let method = match map.get("method").map(Value::as_str) {
        None | Some(Some("backward_euler")) => Method::BackwardEuler,
        Some(Some("trapezoidal")) => Method::Trapezoidal,
        _ => return Err("method must be backward_euler or trapezoidal".to_string()),
    };
    let wrong =
        || format!("probes must be at most {MAX_PROBES} net names of 1 to {MAX_PROBE_NAME} bytes");
    let mut probes = Vec::new();
    if let Some(list) = map.get("probes") {
        let list = list.as_array().ok_or_else(wrong)?;
        if list.len() > MAX_PROBES {
            return Err(wrong());
        }
        for item in list {
            let name = item
                .as_str()
                .filter(|n| !n.is_empty() && n.len() <= MAX_PROBE_NAME)
                .ok_or_else(wrong)?;
            probes.push(name.to_string());
        }
    }
    Ok(TranParams {
        t_end,
        step,
        method,
        probes,
    })
}

/// Runs the command.
pub(super) fn run_read(p: &Project, params: &Value) -> Result<Value, Error> {
    let TranParams {
        t_end,
        step,
        method,
        probes,
    } = parse(params).map_err(Error::Invalid)?;
    let _ = (p, t_end, step, method, probes);
    Err(Error::Invalid("not built yet: SIM-0-12 (#482)".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parameters_inside_the_bounds_are_read() -> Result<(), String> {
        let read = parse(&json!({"t_end": 5e-3, "step": 1e-5}))?;
        if read.method != Method::BackwardEuler || !read.probes.is_empty() {
            return Err("the defaults are wrong".into());
        }
        let read =
            parse(&json!({"t_end": 1.0, "step": 1.0, "method": "trapezoidal", "probes": ["OUT"]}))?;
        if read.method == Method::Trapezoidal && read.probes == ["OUT"] && read.step == read.t_end {
            Ok(())
        } else {
            Err("the given values were not kept".into())
        }
    }

    #[test]
    fn each_refusal_names_the_field() -> Result<(), String> {
        let many: Vec<&str> = vec!["n"; MAX_PROBES + 1];
        let table = [
            ("t_end", json!({"t_end": 0, "step": 1e-5})),
            ("t_end", json!({"t_end": 11, "step": 1e-5})),
            ("step", json!({"t_end": 1e-3, "step": 2e-3})),
            ("step", json!({"t_end": 1e-3})),
            ("method", json!({"t_end": 1e-3, "step": 1e-5, "method": 1})),
            (
                "probes",
                json!({"t_end": 1e-3, "step": 1e-5, "probes": many}),
            ),
            ("speed", json!({"t_end": 1e-3, "step": 1e-5, "speed": 2})),
        ];
        for (field, params) in table {
            match parse(&params) {
                Err(why) if why.contains(field) => {}
                Err(why) => return Err(format!("{field}: {why}")),
                Ok(_) => return Err(format!("{params} was accepted")),
            }
        }
        Ok(())
    }
}
