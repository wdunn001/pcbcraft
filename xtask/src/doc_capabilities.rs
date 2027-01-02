//! Content checks for docs/capabilities.md.
//!
//! # Rules
//! - Checks are pure over file text; `check` is the only place that reads the repo root.
//!
//! # Dependencies
//! - docs/capabilities.md
//! - docs/doc-standard.md
//!
//! # Do not
//! - Call the network from CI; match on fixed substrings from the inventory page.
use std::path::Path;

const CAPABILITIES: &str = "docs/capabilities.md";
const LAYER_CONNECTION_CMD: &str = "board.layer_connection.set";

/// Fails when the capabilities page does not name the layer connection setting.
pub fn check(root: &Path) -> Result<(), String> {
    let text = read(root, CAPABILITIES)?;
    let errors = check_text(&text);
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}

fn read(root: &Path, rel: &str) -> Result<String, String> {
    std::fs::read_to_string(root.join(rel)).map_err(|e| format!("{rel}: {e}"))
}

fn check_text(text: &str) -> Vec<String> {
    let mut errors = Vec::new();
    if !text.contains(LAYER_CONNECTION_CMD) {
        errors.push(format!(
            "{CAPABILITIES}: must name `{LAYER_CONNECTION_CMD}` where vias and layer connection are described"
        ));
    }
    errors
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capabilities_page_names_the_layer_connection_setting_from_disk() -> Result<(), String> {
        check(&crate::root()?)
    }

    #[test]
    fn capabilities_without_layer_connection_command_fails() -> Result<(), String> {
        let errs =
            check_text("Vias follow plated holes, rivets or soldered wire from design rules.");
        if errs.iter().any(|e| e.contains(LAYER_CONNECTION_CMD)) {
            Ok(())
        } else {
            Err(format!(
                "expected layer connection command error, got {errs:?}"
            ))
        }
    }
}
