//! Rules, net class and check severity edits need approval with an old and new preview.
//!
//! # Dependencies
//! - crates/rules/src/edit_preview.rs
//! - crates/engine/src/profiles.rs (`profile_apply_approval_lines`)
//! - crates/assistant/src/gate.rs (`engine_commands`)

use crate::gate::engine_commands;
use pcbcraft_engine::profiles::profile_apply_approval_lines;
use pcbcraft_engine::{Command, Error, Session};
use pcbcraft_rules::{is_rules_edit_command, preview_lines};
use serde_json::Value;

/// True when a tool call would change board rules, a net class or a check severity.
pub fn tool_touches_rules_edit(tool: &str, args: &Value) -> bool {
    engine_commands(tool, args).iter().any(|c| {
        c.get("command")
            .and_then(Value::as_str)
            .is_some_and(is_rules_edit_command)
    })
}

/// What the profile apply at `at` changes, run on a copy after the commands before it: a batch
/// may create the nets the profile needs.
fn profile_lines(session: &Session, commands: &[Command], at: usize) -> Result<Vec<String>, Error> {
    let before = session.preview(commands.get(..at).unwrap_or_default())?;
    let after = session.preview(commands.get(..=at).unwrap_or_default())?;
    Ok(profile_apply_approval_lines(
        &before,
        &after,
        &session.config,
    ))
}

/// Old and new values for every rules-related command in `tool` and `args`.
pub fn tool_rules_edit_detail(tool: &str, args: &Value, session: &Session) -> Option<String> {
    let commands: Vec<Command> = engine_commands(tool, args)
        .iter()
        .map(|c| Command {
            command: c
                .get("command")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            params: c.get("params").cloned().unwrap_or(Value::Null),
        })
        .collect();
    let mut lines: Vec<String> = Vec::new();
    for (at, command) in commands.iter().enumerate() {
        if command.command == "rules.profile_apply" {
            match profile_lines(session, &commands, at) {
                Ok(found) => lines.extend(found),
                Err(e) => lines.push(format!("interface profile: no preview, {e}")),
            }
        } else if is_rules_edit_command(&command.command) {
            let project = match session.preview(commands.get(..at).unwrap_or_default()) {
                Ok(project) => project,
                Err(error) => {
                    lines.push(format!("{}: no preview, {error}", command.command));
                    continue;
                }
            };
            lines.extend(preview_lines(&project, &command.command, &command.params));
        }
    }
    if lines.is_empty() {
        None
    } else {
        Some(lines.join("\n"))
    }
}
