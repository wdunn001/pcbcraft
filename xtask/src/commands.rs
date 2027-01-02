//! Keeps `USAGE` and workflow steps aligned with the dispatcher in `lib.rs`.
//!
//! # Rules
//! - `DISPATCHED` is the set of first-argument names `run` accepts.
//! - `docs` with a second argument `check` is one command, not `check` on its own.
//!
//! # Dependencies
//! - xtask/src/lib.rs
//!
//! # Do not
//! - List a name in `USAGE` that is missing from `DISPATCHED`.
//! - Let `DISPATCHED` drift from the `match action` arms in `run`.

/// First-argument names handled by `run` in `lib.rs`.
pub const DISPATCHED: &[&str] = &[
    "a11y",
    "bench",
    "bless-parity",
    "board3d-bench",
    "changelog",
    "changeset",
    "ci",
    "ci-select",
    "clippy",
    "coverage",
    "datasheet-spike",
    "deny",
    "docs",
    "e2e",
    "fmt",
    "guide-check",
    "help",
    "--help",
    "-h",
    "i18n",
    "layers",
    "lint",
    "msrv",
    "policy",
    "screenshots",
    "showcase",
    "sim-wasm",
    "status-data",
    "strings",
    "test",
    "test-standards",
    "third-party-licenses",
    "time-limits",
    "tooltips",
    "wasm",
    "wasm-bundle",
    "wasm-check",
    "wasm-deps",
];

/// Parses the command name from one line of the help text.
pub fn command_from_usage_line(line: &str) -> Option<String> {
    if !line.starts_with("  ") {
        return None;
    }
    let trimmed = line.trim_start();
    if trimmed.is_empty() {
        return None;
    }
    let mut words = trimmed.split_whitespace();
    let first = words.next()?;
    if first == "docs" && words.next() == Some("check") {
        return Some("docs".into());
    }
    Some(first.to_string())
}

/// Every command named in `usage`, in file order, including duplicates.
pub fn commands_in_usage(usage: &str) -> Vec<String> {
    usage.lines().filter_map(command_from_usage_line).collect()
}

/// Errors when help names a command the dispatcher does not handle.
pub fn verify_usage(usage: &str) -> Result<(), String> {
    let wired: std::collections::BTreeSet<&str> = DISPATCHED.iter().copied().collect();
    let from_help = commands_in_usage(usage);
    let mut errors = Vec::new();
    for name in &from_help {
        if !wired.contains(name.as_str()) {
            errors.push(format!(
                "help lists `{name}` but the dispatcher has no arm for it"
            ));
        }
    }
    let listed: std::collections::BTreeSet<&str> = from_help.iter().map(String::as_str).collect();
    for name in DISPATCHED {
        if matches!(*name, "help" | "--help" | "-h") {
            continue;
        }
        if !listed.contains(name) {
            errors.push(format!(
                "dispatcher handles `{name}` but help does not list it"
            ));
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}

/// Reads `cargo xtask <name>` from a workflow or script fragment.
pub fn xtask_commands(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (idx, _) in text.match_indices("cargo xtask ") {
        let rest = &text[idx + "cargo xtask ".len()..];
        let mut words = rest.split_whitespace();
        let Some(first) = words.next() else {
            continue;
        };
        let name = if first == "docs" && words.next() == Some("check") {
            "docs"
        } else {
            first
        };
        if !out.contains(&name.to_string()) {
            out.push(name.to_string());
        }
    }
    out
}

/// Errors when a workflow file invokes an unknown subcommand.
pub fn verify_workflow_xtask(text: &str, path: &str) -> Result<(), String> {
    let wired: std::collections::BTreeSet<&str> = DISPATCHED.iter().copied().collect();
    let mut errors = Vec::new();
    for name in xtask_commands(text) {
        if !wired.contains(name.as_str()) {
            errors.push(format!(
                "{path}: `cargo xtask {name}` has no dispatcher arm"
            ));
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}

/// Collects quoted first-argument names from one `match action` arm line in `run`.
fn command_names_from_match_arm(line: &str) -> Vec<String> {
    let Some(before_action) = line.split("=>").next() else {
        return Vec::new();
    };
    let Some(pattern) = before_action.split(" if ").next() else {
        return Vec::new();
    };
    if !pattern.trim_start().starts_with('"') {
        return Vec::new();
    }
    let mut names = Vec::new();
    for part in pattern.split('|') {
        let token = part.trim();
        let Some(inner) = token
            .strip_prefix('"')
            .and_then(|rest| rest.strip_suffix('"'))
        else {
            continue;
        };
        names.push(inner.to_string());
    }
    names
}

/// Reads the `match action` block inside `run` and returns each dispatched name.
pub fn dispatched_from_main_rs(source: &str) -> Result<Vec<String>, String> {
    let run_idx = source
        .find("fn run() -> Result<(), String>")
        .ok_or_else(|| "xtask/src/lib.rs: missing fn run".to_string())?;
    let match_needle = "match action {";
    let match_rel = source[run_idx..]
        .find(match_needle)
        .ok_or_else(|| "xtask/src/lib.rs: missing match action in run".to_string())?;
    let brace_idx = run_idx + match_rel + match_needle.len() - 1;
    let body = source[brace_idx..].chars();
    let mut depth = 0usize;
    let mut end = 0usize;
    for (offset, ch) in body.enumerate() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    end = offset;
                    break;
                }
            }
            _ => {}
        }
    }
    if end == 0 {
        return Err("xtask/src/lib.rs: unclosed match action in run".to_string());
    }
    let block = &source[brace_idx + 1..brace_idx + end];
    let mut names = Vec::new();
    for line in block.lines() {
        for name in command_names_from_match_arm(line) {
            if name == "_" {
                continue;
            }
            if !names.iter().any(|existing| existing == &name) {
                names.push(name);
            }
        }
    }
    if names.is_empty() {
        return Err("xtask/src/lib.rs: no dispatch arms in run".to_string());
    }
    Ok(names)
}

/// Errors when `DISPATCHED` and the `run` match arms name different sets.
pub fn verify_dispatched_matches_main(source: &str) -> Result<(), String> {
    let from_run: std::collections::BTreeSet<String> =
        dispatched_from_main_rs(source)?.into_iter().collect();
    let from_list: std::collections::BTreeSet<&str> = DISPATCHED.iter().copied().collect();
    let mut errors = Vec::new();
    for name in &from_list {
        if !from_run.contains(*name) {
            errors.push(format!(
                "DISPATCHED lists `{name}` but run has no matching arm"
            ));
        }
    }
    for name in &from_run {
        if !from_list.contains(name.as_str()) {
            errors.push(format!("run handles `{name}` but DISPATCHED omits it"));
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn docs_check_is_one_command_in_help() -> Result<(), String> {
        let line = "  docs check   paths and ratchet";
        let parsed = command_from_usage_line(line);
        let got = parsed.as_deref();
        if got != Some("docs") {
            return Err(format!("expected Some(\"docs\"), got {got:?}"));
        }
        Ok(())
    }

    #[test]
    fn help_and_dispatch_agree_on_the_repo_usage_text() -> Result<(), String> {
        verify_usage(crate::USAGE)?;
        Ok(())
    }

    #[test]
    fn dispatched_matches_run_in_lib_rs() -> Result<(), String> {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
        let lib_rs =
            std::fs::read_to_string(manifest.join("src/lib.rs")).map_err(|e| e.to_string())?;
        verify_dispatched_matches_main(&lib_rs)?;
        Ok(())
    }

    #[test]
    fn nightly_workflow_test_standards_is_dispatched() -> Result<(), String> {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
        let root = manifest
            .parent()
            .ok_or_else(|| "xtask manifest directory has no parent".to_string())?;
        let nightly = std::fs::read_to_string(root.join(".github/workflows/nightly.yml"))
            .map_err(|e| e.to_string())?;
        verify_workflow_xtask(&nightly, ".github/workflows/nightly.yml")?;
        if !xtask_commands(&nightly)
            .iter()
            .any(|c| c == "test-standards")
        {
            return Err("nightly must run the test standards gate".into());
        }
        Ok(())
    }
}
