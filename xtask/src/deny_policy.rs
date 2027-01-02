//! Keeps `deny.toml` advisory-ignore comments aligned with `Cargo.lock` for zbus 5.
//!
//! # Rules
//! - Checks are pure over file text; `run` and tests read `deny.toml` and `Cargo.lock`.
//!
//! # Dependencies
//! - deny.toml
//! - Cargo.lock
//!
//! # Do not
//! - Change which advisories are ignored; only validate the comment and the ignore set.
use std::path::Path;

const DENY_TOML: &str = "deny.toml";
const CARGO_LOCK: &str = "Cargo.lock";

/// Advisory ids that must stay in `[advisories].ignore` for this policy baseline.
pub const BASELINE_IGNORED_ADVISORIES: [&str; 4] = [
    "RUSTSEC-2026-0724",
    "RUSTSEC-2026-0740",
    "RUSTSEC-2026-0741",
    "RUSTSEC-2026-0752",
];

/// First ignore entry that shares the zbus 5 comment block.
const ZBUS5_COMMENT_ANCHOR: &str = "RUSTSEC-2026-0740";

fn read(root: &Path, rel: &str) -> Result<String, String> {
    std::fs::read_to_string(root.join(rel)).map_err(|e| format!("{rel}: {e}"))
}

/// Validates advisory ignores and the zbus 5 comment block against the lockfile.
pub fn run(root: &Path) -> Result<(), String> {
    let deny = read(root, DENY_TOML)?;
    let lock = read(root, CARGO_LOCK)?;
    rustsec_ignore_list_unchanged(&deny)?;
    zbus_comment_matches_lock_or_omits_exact_version(&deny, &lock)
}

/// Resolved `zbus` crate version whose major component is 5.
pub fn zbus5_version_from_lock(lock_text: &str) -> Result<String, String> {
    let mut lines = lock_text.lines();
    while let Some(line) = lines.next() {
        let trimmed = line.trim();
        if trimmed != "name = \"zbus\"" {
            continue;
        }
        let version_line = lines
            .next()
            .ok_or("Cargo.lock: zbus package missing version line")?;
        let version = version_line
            .trim()
            .strip_prefix("version = \"")
            .and_then(|rest| rest.strip_suffix('"'))
            .ok_or("Cargo.lock: could not parse zbus version line")?;
        if version.starts_with("5.") {
            return Ok(version.to_owned());
        }
    }
    Err("Cargo.lock: no zbus 5 package entry found".into())
}

/// Every `5.M.m` substring in text (zbus 5 lockfile version mentions).
pub fn zbus5_versions_named_in_text(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (idx, _) in text.match_indices('5') {
        if let Some(version) = parse_zbus5_version_prefix(&text[idx..]) {
            found.push(version);
        }
    }
    found
}

fn parse_zbus5_version_prefix(s: &str) -> Option<String> {
    if !s.starts_with('5') {
        return None;
    }
    let after_five = s.get(1..)?;
    if !after_five.starts_with('.') {
        return None;
    }
    let rest = &after_five[1..];
    let minor_len = rest.chars().take_while(|c| c.is_ascii_digit()).count();
    if minor_len == 0 {
        return None;
    }
    let rest = &rest[minor_len..];
    if !rest.starts_with('.') {
        return None;
    }
    let patch_rest = &rest[1..];
    let patch_len = patch_rest
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .count();
    if patch_len == 0 {
        return None;
    }
    let end = 1 + 1 + minor_len + 1 + patch_len;
    Some(s[..end].to_owned())
}

/// Comment lines immediately above `anchor` inside the advisory ignore list.
pub fn comment_lines_above_ignore(deny_text: &str, anchor: &str) -> Result<Vec<String>, String> {
    let mut in_ignore = false;
    let mut pending_comments: Vec<String> = Vec::new();
    for line in deny_text.lines() {
        let trimmed = line.trim();
        if !in_ignore {
            if trimmed.starts_with("ignore = [") {
                in_ignore = true;
            }
            continue;
        }
        if trimmed == "]" {
            break;
        }
        if let Some(rest) = trimmed.strip_prefix('#') {
            pending_comments.push(rest.trim_start().to_owned());
            continue;
        }
        if trimmed.contains(anchor) {
            return Ok(pending_comments);
        }
        pending_comments.clear();
    }
    Err(format!(
        "{DENY_TOML}: no comment block found above {anchor}"
    ))
}

/// Quoted advisory ids listed under `[advisories].ignore`.
pub fn ignored_advisories(deny_text: &str) -> Result<Vec<String>, String> {
    let mut in_ignore = false;
    let mut ids = Vec::new();
    for line in deny_text.lines() {
        let trimmed = line.trim();
        if !in_ignore {
            if trimmed.starts_with("ignore = [") {
                in_ignore = true;
            }
            continue;
        }
        if trimmed == "]" {
            break;
        }
        if let Some(id) = trimmed
            .strip_prefix('"')
            .and_then(|rest| rest.split('"').next())
            .filter(|s| !s.is_empty())
        {
            ids.push(id.to_owned());
        }
    }
    if ids.is_empty() {
        return Err(format!("{DENY_TOML}: advisory ignore list is empty"));
    }
    Ok(ids)
}

/// The zbus 5 comment matches the lockfile version, or it does not name a zbus 5 version.
pub fn zbus_comment_matches_lock_or_omits_exact_version(
    deny_text: &str,
    lock_text: &str,
) -> Result<(), String> {
    let lock_v5 = zbus5_version_from_lock(lock_text)?;
    let comment_lines = comment_lines_above_ignore(deny_text, ZBUS5_COMMENT_ANCHOR)?;
    let joined = comment_lines.join(" ");
    let named = zbus5_versions_named_in_text(&joined);
    if named.is_empty() {
        return Ok(());
    }
    for v in &named {
        if v != &lock_v5 {
            return Err(format!(
                "{DENY_TOML}: comment names zbus 5 version {v} but Cargo.lock has zbus {lock_v5}"
            ));
        }
    }
    Ok(())
}

/// Advisory ignore list is exactly the baseline set.
pub fn rustsec_ignore_list_unchanged(deny_text: &str) -> Result<(), String> {
    let ids = ignored_advisories(deny_text)?;
    let expected: Vec<String> = BASELINE_IGNORED_ADVISORIES
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    if ids == expected {
        Ok(())
    } else {
        Err(format!(
            "{DENY_TOML}: advisory ignore list changed (expected {expected:?}, got {ids:?})"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo_root() -> Result<std::path::PathBuf, String> {
        crate::root()
    }

    fn zbus4_version_from_lock(lock_text: &str) -> Result<String, String> {
        let mut lines = lock_text.lines();
        while let Some(line) = lines.next() {
            let trimmed = line.trim();
            if trimmed != "name = \"zbus\"" {
                continue;
            }
            let version_line = lines
                .next()
                .ok_or("Cargo.lock: zbus package missing version line")?;
            let version = version_line
                .trim()
                .strip_prefix("version = \"")
                .and_then(|rest| rest.strip_suffix('"'))
                .ok_or("Cargo.lock: could not parse zbus version line")?;
            if version.starts_with("4.") {
                return Ok(version.to_owned());
            }
        }
        Err("Cargo.lock: no zbus 4 package entry found".into())
    }

    #[test]
    fn deny_zbus_comment_matches_lock_or_omits_exact_version() -> Result<(), String> {
        let root = repo_root()?;
        let deny = read(&root, DENY_TOML)?;
        let lock = read(&root, CARGO_LOCK)?;
        zbus_comment_matches_lock_or_omits_exact_version(&deny, &lock)?;
        let v4 = zbus4_version_from_lock(&lock)?;
        let v5 = zbus5_version_from_lock(&lock)?;
        if v4 != "4.4.0" {
            return Err(format!("expected zbus 4.4.0 in lock, got {v4}"));
        }
        if !v5.starts_with("5.") {
            return Err(format!("expected zbus 5 in lock, got {v5}"));
        }
        Ok(())
    }

    #[test]
    fn deny_rustsec_ignore_list_unchanged() -> Result<(), String> {
        let root = repo_root()?;
        let deny = read(&root, DENY_TOML)?;
        rustsec_ignore_list_unchanged(&deny)
    }

    #[test]
    fn stale_zbus5_version_in_comment_is_refused() -> Result<(), String> {
        let deny = read(&repo_root()?, DENY_TOML)?;
        let lock = read(&repo_root()?, CARGO_LOCK)?;
        let v5 = zbus5_version_from_lock(&lock)?;
        let stale = deny.replace(&v5, "5.0.0");
        let Err(err) = zbus_comment_matches_lock_or_omits_exact_version(&stale, &lock) else {
            return Err("expected stale comment to fail".into());
        };
        if err.contains("5.0.0") {
            Ok(())
        } else {
            Err(format!("unexpected error: {err}"))
        }
    }

    #[test]
    fn comment_without_exact_zbus5_version_passes() -> Result<(), String> {
        let deny = read(&repo_root()?, DENY_TOML)?;
        let lock = read(&repo_root()?, CARGO_LOCK)?;
        let v5 = zbus5_version_from_lock(&lock)?;
        let old_line = format!(
            "# keyring still pulls zbus 4.x with no patched release; lockfile carries {v5} elsewhere."
        );
        let new_line = "# keyring still pulls zbus 4.x with no patched release; lockfile carries the resolved zbus 5 crate elsewhere.";
        let vague = deny.replace(&old_line, new_line);
        let comments = comment_lines_above_ignore(&vague, ZBUS5_COMMENT_ANCHOR)?;
        let joined = comments.join(" ");
        if !zbus5_versions_named_in_text(&joined).is_empty() {
            return Err("fixture still names an exact zbus 5 version".into());
        }
        zbus_comment_matches_lock_or_omits_exact_version(&vague, &lock)
    }
}
