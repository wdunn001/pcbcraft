//! Finds repeated `part.place` parameter keys in JSON text.
//!
//! Why: a [`Value`] keeps only the last of two equal keys, so a repeat can only be seen in the
//! text the value was read from.
//!
//! # Rules
//! - Only a repeated key inside `parameters` is refused here. Every other fault is left to the
//!   usual checks, which answer it in their own words.
//! - The text is read as JSON, so key order, spacing and escapes make no difference.
//! - Of two equal members the last one counts, as it does in a [`Value`].
//!
//! # Dependencies
//! - crates/engine/src/authoring.rs (`part.place`)
use crate::Error;
use serde::de::{Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_json::Value;
use std::collections::BTreeSet;

const PART_PLACE: &str = "part.place";

/// Parse the parameters of `command` from JSON text, refusing a repeated `part.place` parameter.
///
/// # Rules
/// - Call this on the text, then pass the returned [`Value`] to `Session::execute`, which checks
///   everything else.
pub fn command_params_from_json(command: &str, text: &str) -> Result<Value, Error> {
    let invalid = |e: serde_json::Error| Error::Invalid(e.to_string());
    let params = serde_json::from_str(text).map_err(invalid)?;
    if command == PART_PLACE {
        let args: Json = serde_json::from_str(text).map_err(invalid)?;
        refuse(repeats_in_place(&args))?;
    }
    Ok(params)
}

/// Refuse a `tools/call` message that repeats a `part.place` parameter key.
///
/// # Rules
/// - Looks at the call itself, at `execute`, `batch` and `dry_run`, and through `call_command`.
/// - Text that is not JSON passes; whoever parses the message reports that.
pub fn check_call_keys(message: &str) -> Result<(), Error> {
    let Ok(message) = serde_json::from_str::<Json>(message) else {
        return Ok(());
    };
    refuse(
        message
            .get("params")
            .is_some_and(|call| repeats_in_call(call.get("name"), call.get("arguments"))),
    )
}

fn refuse(repeated: bool) -> Result<(), Error> {
    if repeated {
        return Err(Error::Invalid("part parameter keys must be unique".into()));
    }
    Ok(())
}

fn repeats_in_place(args: &Json) -> bool {
    args.get("parameters").is_some_and(Json::repeats_a_key)
}

/// Whether running `tool` with `args` places a part with a repeated parameter key.
fn repeats_in_call(tool: Option<&Json>, args: Option<&Json>) -> bool {
    let (Some(Json::Text(tool)), Some(args)) = (tool, args) else {
        return false;
    };
    match tool.as_str() {
        PART_PLACE => repeats_in_place(args),
        "execute" => repeats_in_call(args.get("command"), args.get("params")),
        "call_command" => repeats_in_call(args.get("name"), args.get("params")),
        "batch" | "dry_run" => match args.get("commands") {
            Some(Json::List(commands)) => commands
                .iter()
                .any(|c| repeats_in_call(c.get("command"), c.get("params"))),
            _ => false,
        },
        _ => false,
    }
}

/// JSON that keeps every member of an object, repeated keys included.
enum Json {
    Object(Vec<(String, Json)>),
    List(Vec<Json>),
    Text(String),
    /// A number, a boolean or null; none of them matters here.
    Other,
}

impl Json {
    /// The last member named `key`, when this is an object that has one.
    fn get(&self, key: &str) -> Option<&Json> {
        let Json::Object(members) = self else {
            return None;
        };
        members
            .iter()
            .rev()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value)
    }

    fn repeats_a_key(&self) -> bool {
        let Json::Object(members) = self else {
            return false;
        };
        let mut seen = BTreeSet::new();
        members.iter().any(|(name, _)| !seen.insert(name.as_str()))
    }
}

impl<'de> Deserialize<'de> for Json {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(JsonVisitor)
    }
}

struct JsonVisitor;

impl<'de> Visitor<'de> for JsonVisitor {
    type Value = Json;

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("a JSON value")
    }

    fn visit_bool<E>(self, _: bool) -> Result<Json, E> {
        Ok(Json::Other)
    }

    fn visit_i64<E>(self, _: i64) -> Result<Json, E> {
        Ok(Json::Other)
    }

    fn visit_u64<E>(self, _: u64) -> Result<Json, E> {
        Ok(Json::Other)
    }

    fn visit_f64<E>(self, _: f64) -> Result<Json, E> {
        Ok(Json::Other)
    }

    fn visit_unit<E>(self) -> Result<Json, E> {
        Ok(Json::Other)
    }

    fn visit_str<E>(self, text: &str) -> Result<Json, E> {
        Ok(Json::Text(text.to_owned()))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<Json, A::Error> {
        let mut list = Vec::new();
        while let Some(item) = items.next_element()? {
            list.push(item);
        }
        Ok(Json::List(list))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut entries: A) -> Result<Json, A::Error> {
        let mut members = Vec::new();
        while let Some(member) = entries.next_entry()? {
            members.push(member);
        }
        Ok(Json::Object(members))
    }
}
