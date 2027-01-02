//! Engine commands for firmware loading and recovery notes.
//!
//! # Rules
//! - `programming.detail` is read-only.
//! - Recovery notes apply only to microcontroller components.
//!
//! # Dependencies
//! - crates/doc/src/programming.rs
//!
//! # Do not
//! - Mutate the project on `programming.detail`.

use crate::{CommandSpec, Error};
use pcbcraft_doc::{MAX_PROGRAMMING_RECOVERY_NOTE, ProgrammingDetail, Project, programming_detail};
use serde_json::{Value, json};

pub(super) fn commands() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: "programming.detail",
            description: "List boot pins, loading interfaces and the recovery note for the firmware microcontroller",
            input_schema: json!({
                "type":"object",
                "properties":{
                    "component":{"type":"integer","minimum":1}
                },
                "required":["component"],
                "additionalProperties":false
            }),
        },
        CommandSpec {
            id: "programming.recovery.set",
            description: "Record how to recover the microcontroller after a failed firmware update",
            input_schema: json!({
                "type":"object",
                "properties":{
                    "component":{"type":"integer","minimum":1},
                    "note":{"type":"string","maxLength": MAX_PROGRAMMING_RECOVERY_NOTE}
                },
                "required":["component","note"],
                "additionalProperties":false
            }),
        },
        CommandSpec {
            id: "programming.recovery.clear",
            description: "Clear the recovery note on a microcontroller",
            input_schema: json!({
                "type":"object",
                "properties":{
                    "component":{"type":"integer","minimum":1}
                },
                "required":["component"],
                "additionalProperties":false
            }),
        },
    ]
}

pub(super) fn handles(id: &str) -> bool {
    matches!(
        id,
        "programming.detail" | "programming.recovery.set" | "programming.recovery.clear"
    )
}

pub(super) fn handles_read(id: &str) -> bool {
    id == "programming.detail"
}

pub(super) fn run_read(p: &Project, params: &Value) -> Result<Value, Error> {
    let component = params
        .get("component")
        .and_then(Value::as_u64)
        .ok_or_else(|| Error::Invalid("component is required".into()))?;
    if component == 0 {
        return Err(Error::Invalid("component must be at least 1".into()));
    }
    let detail = programming_detail(p, component)?;
    detail_json(&detail)
}

pub(super) fn run_mutating(p: &mut Project, command: &str, params: &Value) -> Result<Value, Error> {
    let component = params
        .get("component")
        .and_then(Value::as_u64)
        .ok_or_else(|| Error::Invalid("component is required".into()))?;
    if component == 0 {
        return Err(Error::Invalid("component must be at least 1".into()));
    }
    match command {
        "programming.recovery.set" => {
            let note = params
                .get("note")
                .and_then(Value::as_str)
                .ok_or_else(|| Error::Invalid("note is required".into()))?;
            p.set_programming_recovery_note(component, note)
                .map_err(Error::Invalid)?;
            Ok(json!({"component": component, "set": true}))
        }
        "programming.recovery.clear" => {
            p.clear_programming_recovery_note(component)
                .map_err(Error::Invalid)?;
            Ok(json!({"component": component, "cleared": true}))
        }
        _ => Err(Error::Invalid(format!(
            "unknown programming command: {command}"
        ))),
    }
}

fn detail_json(detail: &ProgrammingDetail) -> Result<Value, Error> {
    serde_json::to_value(detail).map_err(|e| Error::Invalid(e.to_string()))
}
