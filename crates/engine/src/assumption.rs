//! Assumption register commands.
//!
//! # Rules
//! - `assumption.verify` and `assumption.remove` are refused for [`SessionActor::Agent`];
//!   other session actors are accepted.
//! - `assumption.add` sets author assistant when the actor is agent, otherwise person.
//! - `assumption.list` is read-only and never changes the design.
//!
//! # Dependencies
//! - crates/doc/src/assumption.rs
//!
//! # Do not
//! - Write verification from the agent actor.

use crate::{CommandSpec, Error};
use pcbcraft_doc::{
    AssumptionAuthor, AssumptionField, AssumptionObject, AssumptionRecord, AssumptionState,
    MAX_ASSUMPTION_NOTE, MAX_ASSUMPTION_SOURCE, MAX_ASSUMPTION_VALUE, MAX_ASSUMPTIONS, Project,
    field_value, validate_object_field,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Who is running engine commands through the session.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionActor {
    /// Ordinary UI and batch commands; assumption add counts as person.
    #[default]
    Default,
    /// App-person session actor; verify and remove accept this and the default actor.
    AppPerson,
    /// Assistant agent; assumption add counts as assistant.
    Agent,
}

fn object_schema() -> Value {
    json!({
        "type":"object",
        "properties":{
            "component":{"type":"integer","minimum":1},
            "symbol":{"type":"string","maxLength":128},
            "footprint":{"type":"string","maxLength":128}
        },
        "additionalProperties":false
    })
}

fn field_schema() -> Value {
    json!({
        "type":"object",
        "properties":{
            "kind":{"type":"string","enum":["value","footprint","pin_map","part","named"]},
            "key":{"type":"string","maxLength":64}
        },
        "required":["kind"],
        "additionalProperties":false
    })
}

pub(super) fn commands() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: "assumption.add",
            description: "Record an assumed value or choice on a component field or project-library part with source text and optional document page; replaces any record for the same object and field",
            input_schema: json!({
                "type":"object",
                "properties":{
                    "object": object_schema(),
                    "field": field_schema(),
                    "value":{"type":"string","maxLength": MAX_ASSUMPTION_VALUE},
                    "source":{"type":"string","maxLength": MAX_ASSUMPTION_SOURCE},
                    "page":{"type":"integer","minimum":1}
                },
                "required":["object","field","value","source"],
                "additionalProperties":false
            }),
        },
        CommandSpec {
            id: "assumption.verify",
            description: "Mark the current field value as verified with an optional note; refused for the agent actor, other callers accepted",
            input_schema: json!({
                "type":"object",
                "properties":{
                    "object": object_schema(),
                    "field": field_schema(),
                    "note":{"type":"string","maxLength": MAX_ASSUMPTION_NOTE}
                },
                "required":["object","field"],
                "additionalProperties":false
            }),
        },
        CommandSpec {
            id: "assumption.remove",
            description: "Remove one assumption record; refused for the agent actor",
            input_schema: json!({
                "type":"object",
                "properties":{
                    "object": object_schema(),
                    "field": field_schema()
                },
                "required":["object","field"],
                "additionalProperties":false
            }),
        },
        CommandSpec {
            id: "assumption.list",
            description: "List assumption records with computed verified or unverified state from the live field values",
            input_schema: json!({
                "type":"object",
                "additionalProperties":false
            }),
        },
    ]
}

pub(super) fn handles(id: &str) -> bool {
    matches!(
        id,
        "assumption.add" | "assumption.verify" | "assumption.remove" | "assumption.list"
    )
}

pub(super) fn handles_read(id: &str) -> bool {
    id == "assumption.list"
}

pub(super) fn run_read(p: &Project, params: &Value) -> Result<Value, Error> {
    if params.as_object().is_some_and(|o| !o.is_empty()) {
        return Err(Error::Invalid("assumption.list takes no parameters".into()));
    }
    Ok(list_records(p))
}

pub(super) fn run_mutating(
    p: &mut Project,
    command: &str,
    params: &Value,
    actor: SessionActor,
) -> Result<Value, Error> {
    match command {
        "assumption.add" => add(p, params, actor),
        "assumption.verify" => verify(p, params, actor),
        "assumption.remove" => remove(p, params, actor),
        _ => Err(Error::Invalid(format!(
            "unknown assumption command: {command}"
        ))),
    }
}

fn list_records(p: &Project) -> Value {
    let records: Vec<Value> = p
        .assumptions
        .iter()
        .map(|r| {
            let state = match r.state(p) {
                AssumptionState::Verified => "verified",
                AssumptionState::Unverified => "unverified",
            };
            json!({
                "object": r.object,
                "field": r.field,
                "value": r.value,
                "author": r.author,
                "source": r.source,
                "page": r.page,
                "verify_note": r.verify_note,
                "state": state,
                "current": field_value(p, &r.object, &r.field),
            })
        })
        .collect();
    json!({"count": records.len(), "records": records})
}

fn parse_object(v: &Value) -> Result<AssumptionObject, Error> {
    let count = ["component", "symbol", "footprint"]
        .iter()
        .filter(|k| v.get(**k).is_some())
        .count();
    if count != 1 {
        return Err(Error::Invalid(
            "object must name exactly one of component, symbol or footprint".into(),
        ));
    }
    if let Some(id) = v.get("component").and_then(Value::as_u64) {
        if id == 0 {
            return Err(Error::Invalid("component id must be positive".into()));
        }
        return Ok(AssumptionObject::Component { id });
    }
    if let Some(name) = v.get("symbol").and_then(Value::as_str) {
        if name.is_empty() || name.len() > 128 {
            return Err(Error::Invalid("symbol name must be 1 to 128 bytes".into()));
        }
        return Ok(AssumptionObject::Symbol {
            name: name.to_owned(),
        });
    }
    if let Some(name) = v.get("footprint").and_then(Value::as_str) {
        if name.is_empty() || name.len() > 128 {
            return Err(Error::Invalid(
                "footprint name must be 1 to 128 bytes".into(),
            ));
        }
        return Ok(AssumptionObject::Footprint {
            name: name.to_owned(),
        });
    }
    Err(Error::Invalid("object is required".into()))
}

fn parse_field(v: &Value) -> Result<AssumptionField, Error> {
    let kind = v
        .get("kind")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::Invalid("field kind is required".into()))?;
    match kind {
        "value" => Ok(AssumptionField::Value),
        "footprint" => Ok(AssumptionField::Footprint),
        "pin_map" => Ok(AssumptionField::PinMap),
        "part" => Ok(AssumptionField::Part),
        "named" => {
            let key = v
                .get("key")
                .and_then(Value::as_str)
                .ok_or_else(|| Error::Invalid("named field needs a key".into()))?;
            if key.is_empty() || key.len() > 64 {
                return Err(Error::Invalid("field key must be 1 to 64 bytes".into()));
            }
            Ok(AssumptionField::Named {
                key: key.to_owned(),
            })
        }
        _ => Err(Error::Invalid("unknown assumption field kind".into())),
    }
}

fn author_for(actor: SessionActor) -> AssumptionAuthor {
    if actor == SessionActor::Agent {
        AssumptionAuthor::Assistant
    } else {
        AssumptionAuthor::Person
    }
}

fn refuse_agent_actor(actor: SessionActor) -> Result<(), Error> {
    if actor == SessionActor::Agent {
        Err(Error::Invalid(
            "the assistant cannot verify or remove an assumption".into(),
        ))
    } else {
        Ok(())
    }
}

fn add(p: &mut Project, params: &Value, actor: SessionActor) -> Result<Value, Error> {
    let object = parse_object(
        params
            .get("object")
            .ok_or_else(|| Error::Invalid("object is required".into()))?,
    )?;
    let field = parse_field(
        params
            .get("field")
            .ok_or_else(|| Error::Invalid("field is required".into()))?,
    )?;
    validate_object_field(p, &object, &field).map_err(Error::Invalid)?;
    let value = params
        .get("value")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::Invalid("value is required".into()))?;
    if value.is_empty() || value.len() > MAX_ASSUMPTION_VALUE {
        return Err(Error::Invalid(format!(
            "value must be 1 to {MAX_ASSUMPTION_VALUE} bytes"
        )));
    }
    let source = params
        .get("source")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::Invalid("source is required".into()))?;
    if source.is_empty() || source.len() > MAX_ASSUMPTION_SOURCE {
        return Err(Error::Invalid(format!(
            "source must be 1 to {MAX_ASSUMPTION_SOURCE} bytes"
        )));
    }
    let page = params.get("page").and_then(Value::as_u64).map(|n| n as u32);
    if let Some(page) = page
        && page == 0
    {
        return Err(Error::Invalid("page must be positive when set".into()));
    }
    if p.assumptions.len() >= MAX_ASSUMPTIONS
        && !p
            .assumptions
            .iter()
            .any(|r| r.object == object && r.field == field)
    {
        return Err(Error::Invalid(format!(
            "the design holds at most {MAX_ASSUMPTIONS} assumption records"
        )));
    }
    let record = AssumptionRecord {
        object: object.clone(),
        field: field.clone(),
        value: value.to_owned(),
        author: author_for(actor),
        source: source.to_owned(),
        page,
        verify_note: String::new(),
        verified_value: None,
    };
    record.validate(p).map_err(Error::Invalid)?;
    if let Some(slot) = p
        .assumptions
        .iter_mut()
        .find(|r| r.object == object && r.field == field)
    {
        *slot = record;
    } else {
        p.assumptions.push(record);
    }
    p.validate().map_err(Error::Invalid)?;
    Ok(json!({"count": p.assumptions.len()}))
}

fn verify(p: &mut Project, params: &Value, actor: SessionActor) -> Result<Value, Error> {
    refuse_agent_actor(actor)?;
    let object = parse_object(
        params
            .get("object")
            .ok_or_else(|| Error::Invalid("object is required".into()))?,
    )?;
    let field = parse_field(
        params
            .get("field")
            .ok_or_else(|| Error::Invalid("field is required".into()))?,
    )?;
    let note = params
        .get("note")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if note.len() > MAX_ASSUMPTION_NOTE {
        return Err(Error::Invalid(format!(
            "note must be at most {MAX_ASSUMPTION_NOTE} bytes"
        )));
    }
    let current = field_value(p, &object, &field).ok_or_else(|| {
        Error::Invalid("assumption object or field is missing on the design".into())
    })?;
    let idx = p
        .assumptions
        .iter()
        .position(|r| r.object == object && r.field == field)
        .ok_or_else(|| Error::Invalid("no assumption record for that object and field".into()))?;
    {
        let record = &mut p.assumptions[idx];
        record.verify_note = note.to_owned();
        record.verified_value = Some(current);
    }
    p.assumptions[idx].validate(p).map_err(Error::Invalid)?;
    p.validate().map_err(Error::Invalid)?;
    Ok(json!({"state":"verified"}))
}

fn remove(p: &mut Project, params: &Value, actor: SessionActor) -> Result<Value, Error> {
    refuse_agent_actor(actor)?;
    let object = parse_object(
        params
            .get("object")
            .ok_or_else(|| Error::Invalid("object is required".into()))?,
    )?;
    let field = parse_field(
        params
            .get("field")
            .ok_or_else(|| Error::Invalid("field is required".into()))?,
    )?;
    let before = p.assumptions.len();
    p.assumptions
        .retain(|r| !(r.object == object && r.field == field));
    if p.assumptions.len() == before {
        return Err(Error::Invalid(
            "no assumption record for that object and field".into(),
        ));
    }
    p.validate().map_err(Error::Invalid)?;
    Ok(json!({"count": p.assumptions.len()}))
}
