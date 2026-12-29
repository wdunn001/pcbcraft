//! Scope probe command frame: set and clear probe points.
//!
//! # Rules
//! - `scope.probe_set` and `scope.probe_clear` are scaffolded for SIM-3-17.
//! - Bounds are expressed in the JSON schema for both command inputs.
//! - Handlers return `not built yet: SIM-3-17`.

use super::*;
use serde::Deserialize;

const MAX_CHANNELS: usize = pcbcraft_sim::MAX_SCOPE_CHANNELS;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ScopeProbeSetParams {
    channel: u8,
    net: Id,
    #[serde(default)]
    label: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ScopeProbeClearParams {
    channel: u8,
}

pub(super) fn commands() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: "scope.probe_set",
            description: "Set one scope probe on a net for one channel. Not built yet",
            input_schema: schema(
                json!({
                    "channel": {"type":"integer","minimum":0,"maximum":MAX_CHANNELS - 1},
                    "net": id_schema(),
                    "label": {"type":"string","maxLength":64}
                }),
                &["channel", "net"],
            ),
        },
        CommandSpec {
            id: "scope.probe_clear",
            description: "Clear one scope probe channel. Not built yet",
            input_schema: schema(
                json!({
                    "channel": {"type":"integer","minimum":0,"maximum":MAX_CHANNELS - 1}
                }),
                &["channel"],
            ),
        },
    ]
}

pub(super) fn run(_p: &mut Project, command: &str, params: &Value) -> Option<Result<Value, Error>> {
    Some(match command {
        "scope.probe_set" => probe_set(params),
        "scope.probe_clear" => probe_clear(params),
        _ => return None,
    })
}

fn probe_set(params: &Value) -> Result<Value, Error> {
    let parsed: ScopeProbeSetParams = parse(params)?;
    let _ = (parsed.channel, parsed.net, parsed.label);
    Err(Error::Invalid("not built yet: SIM-3-17".into()))
}

fn probe_clear(params: &Value) -> Result<Value, Error> {
    let parsed: ScopeProbeClearParams = parse(params)?;
    let _ = parsed.channel;
    Err(Error::Invalid("not built yet: SIM-3-17".into()))
}
