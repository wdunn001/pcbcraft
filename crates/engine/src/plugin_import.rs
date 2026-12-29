//! Applies proposed changes from default import plugins as one engine batch.
//!
//! # Rules
//! - Only command ids on the allow list may run; one refusal applies nothing.
//! - Params are parsed as JSON objects and bounded like any other command batch.
//!
//! # Dependencies
//! - crates/engine/src/lib.rs (`Session::batch`, `Command`)
//! - crates/plugin-sdk/src/lib.rs (`ProposedChange`)
use crate::{Command, Error, Session};
use pcbcraft_plugin_sdk::{MAX_PROPOSED_CHANGES, ProposedChange};
use serde_json::Value;

/// Commands a default import plugin may propose today.
const ALLOWED_COMMANDS: &[&str] = &["net.create"];

/// Turns validated proposed changes into bounded engine commands.
pub fn proposed_changes_to_commands(changes: &[ProposedChange]) -> Result<Vec<Command>, Error> {
    if changes.is_empty() || changes.len() > MAX_PROPOSED_CHANGES {
        return Err(Error::Invalid(format!(
            "proposed changes must be 1 to {MAX_PROPOSED_CHANGES} commands"
        )));
    }
    let mut commands = Vec::with_capacity(changes.len());
    for change in changes {
        change.check().map_err(Error::Invalid)?;
        if !ALLOWED_COMMANDS.contains(&change.command.as_str()) {
            return Err(Error::Invalid(format!(
                "plugin import command {} is not allowed",
                change.command
            )));
        }
        let params: Value = serde_json::from_str(&change.params_json)
            .map_err(|error| Error::Invalid(error.to_string()))?;
        if !params.is_object() {
            return Err(Error::Invalid(
                "plugin import params must be a JSON object".into(),
            ));
        }
        commands.push(Command {
            command: change.command.clone(),
            params,
        });
    }
    Ok(commands)
}

/// Applies `changes` as one undo step on `session`, or leaves the design untouched on refusal.
pub fn apply_proposed_changes(
    session: &mut Session,
    changes: &[ProposedChange],
    expected: Option<u64>,
) -> Result<Value, Error> {
    let commands = proposed_changes_to_commands(changes)?;
    session.batch(&commands, expected)
}
