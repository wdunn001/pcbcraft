//! Scope command frame: configure and measurement command specs.
//!
//! # Rules
//! - `scope.configure` and `scope.measure` are scaffolded for SIM-3-16.
//! - Bounds are expressed in the JSON schema for both command inputs.
//! - Handlers return `not built yet: SIM-3-16`.

use super::*;
use serde::Deserialize;

const MAX_CHANNELS: usize = pcbcraft_sim::MAX_SCOPE_CHANNELS;
const MAX_COLUMNS: usize = pcbcraft_sim::MAX_VISIBLE_COLUMNS;
const MAX_SAMPLES: usize = pcbcraft_sim::MAX_SCOPE_SAMPLES;
const MAX_MEASUREMENTS: usize = 16;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ScopeConfigureParams {
    channels: Vec<ChannelConfig>,
    timebase: TimebaseConfig,
    #[serde(default)]
    trigger: Option<TriggerConfig>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChannelConfig {
    index: u8,
    enabled: bool,
    volts_per_div: f64,
    offset_volts: f64,
    coupling: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TimebaseConfig {
    seconds_per_div: f64,
    visible_columns: usize,
    sample_count: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TriggerConfig {
    mode: String,
    level_volts: f64,
    slope: String,
    holdoff_s: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ScopeMeasureParams {
    channel: u8,
    measurements: Vec<String>,
}

pub(super) fn commands() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: "scope.configure",
            description: "Configure the scope frame channels, timebase and trigger bounds. Not built yet",
            input_schema: schema(
                json!({
                    "channels": {
                        "type": "array",
                        "minItems": 1,
                        "maxItems": MAX_CHANNELS,
                        "items": {
                            "type": "object",
                            "properties": {
                                "index": {"type":"integer","minimum":0,"maximum":MAX_CHANNELS - 1},
                                "enabled": {"type":"boolean","default":true},
                                "volts_per_div": {"type":"number","exclusiveMinimum":0,"maximum":1e6},
                                "offset_volts": {"type":"number","minimum":-1e6,"maximum":1e6},
                                "coupling": {"type":"string","enum":["dc","ac"]},
                            },
                            "required": ["index", "enabled", "volts_per_div", "offset_volts", "coupling"],
                            "additionalProperties": false
                        }
                    },
                    "timebase": {
                        "type": "object",
                        "properties": {
                            "seconds_per_div": {"type":"number","exclusiveMinimum":0,"maximum":10},
                            "visible_columns": {"type":"integer","minimum":1,"maximum":MAX_COLUMNS},
                            "sample_count": {"type":"integer","minimum":1,"maximum":MAX_SAMPLES}
                        },
                        "required": ["seconds_per_div", "visible_columns", "sample_count"],
                        "additionalProperties": false
                    },
                    "trigger": {
                        "type": "object",
                        "properties": {
                            "mode": {"type":"string","enum":["auto","normal","single"]},
                            "level_volts": {"type":"number","minimum":-1e6,"maximum":1e6},
                            "slope": {"type":"string","enum":["rising","falling","either"]},
                            "holdoff_s": {"type":"number","minimum":0,"maximum":10}
                        },
                        "required": ["mode", "level_volts", "slope", "holdoff_s"],
                        "additionalProperties": false
                    }
                }),
                &["channels", "timebase"],
            ),
        },
        CommandSpec {
            id: "scope.measure",
            description: "Measure one scope channel by named metrics. Not built yet",
            input_schema: schema(
                json!({
                    "channel": {"type":"integer","minimum":0,"maximum":MAX_CHANNELS - 1},
                    "measurements": {
                        "type":"array",
                        "minItems":1,
                        "maxItems":MAX_MEASUREMENTS,
                        "items":{"type":"string","enum":["vpp","vmax","vmin","vtop","vbase","mean","rms","frequency","period","duty","pulse_width","rise_time","fall_time","overshoot"]}
                    }
                }),
                &["channel", "measurements"],
            ),
        },
    ]
}

/// True for `scope.measure`, the read-only scope command.
pub(super) fn handles_read(command: &str) -> bool {
    command == "scope.measure"
}

pub(super) fn run(_p: &mut Project, command: &str, params: &Value) -> Option<Result<Value, Error>> {
    Some(match command {
        "scope.configure" => configure(params),
        _ => return None,
    })
}

pub(super) fn run_read(_p: &Project, command: &str, params: &Value) -> Result<Value, Error> {
    match command {
        "scope.measure" => measure(params),
        _ => Err(Error::Invalid(format!(
            "unknown read-only command: {command}"
        ))),
    }
}

fn configure(params: &Value) -> Result<Value, Error> {
    let parsed: ScopeConfigureParams = parse(params)?;
    let _ = (
        &parsed.channels,
        &parsed.timebase,
        &parsed.trigger,
        parsed
            .channels
            .iter()
            .map(|ch| {
                (
                    ch.index,
                    ch.enabled,
                    ch.volts_per_div,
                    ch.offset_volts,
                    ch.coupling.as_str(),
                )
            })
            .collect::<Vec<_>>(),
        parsed.timebase.seconds_per_div,
        parsed.timebase.visible_columns,
        parsed.timebase.sample_count,
    );
    if let Some(trigger) = &parsed.trigger {
        let _ = (
            trigger.mode.as_str(),
            trigger.level_volts,
            trigger.slope.as_str(),
            trigger.holdoff_s,
        );
    }
    Err(Error::Invalid("not built yet: SIM-3-16".into()))
}

fn measure(params: &Value) -> Result<Value, Error> {
    let parsed: ScopeMeasureParams = parse(params)?;
    let _ = (parsed.channel, parsed.measurements);
    Err(Error::Invalid("not built yet: SIM-3-16".into()))
}
