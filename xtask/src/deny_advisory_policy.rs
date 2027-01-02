//! Keeps zbus 4 deadlock advisory ignores in `deny.toml` aligned with `Cargo.lock`.
//!
//! # Rules
//! - When `Cargo.lock` lists zbus 4.x, `deny.toml` must ignore RUSTSEC-2026-0740 and 0741.
//! - When no zbus 4.x remains in the lockfile, those two ignores must be removed.
//! - While the ignores stay, `deny.toml` must carry the removal note for those advisories.
//!
//! # Dependencies
//! - Cargo.lock
//! - deny.toml
//!
//! # Do not
//! - Parse TOML with a crate; keep the same line-based style as `ci_contract.rs`.
use std::collections::BTreeSet;
use std::path::Path;

pub const ZBUS4_DEADLOCK_ADVISORIES: [&str; 2] = ["RUSTSEC-2026-0740", "RUSTSEC-2026-0741"];

/// Text that must stay in `deny.toml` while the two zbus 4 deadlock ignores remain.
pub const ZBUS4_DEADLOCK_REMOVAL_NOTE: &str =
    "Remove RUSTSEC-2026-0740 and RUSTSEC-2026-0741 when Cargo.lock no longer lists zbus 4.";

/// Runs the zbus 4 advisory ignore policy against the repository root.
pub fn check(root: &Path) -> Result<(), String> {
    let lock = read(root, "Cargo.lock")?;
    let deny = read(root, "deny.toml")?;
    zbus4_deadlock_policy(&lock, &deny)?;
    println!("deny-advisory-policy: zbus 4 deadlock ignores match Cargo.lock");
    Ok(())
}

fn read(root: &Path, relative: &str) -> Result<String, String> {
    std::fs::read_to_string(root.join(relative)).map_err(|error| format!("{relative}: {error}"))
}

/// True when the lockfile lists at least one zbus package with a 4.x version.
pub fn lockfile_lists_zbus4(lock: &str) -> bool {
    let mut name = String::new();
    for line in lock.lines() {
        let trimmed = line.trim();
        if trimmed == "[[package]]" {
            name.clear();
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("name = ") {
            name = rest.trim_matches('"').to_string();
        } else if let Some(rest) = trimmed.strip_prefix("version = ") {
            let version = rest.trim_matches('"');
            if name == "zbus" && version.starts_with('4') {
                return true;
            }
        }
    }
    false
}

/// The advisory ids listed under `[advisories] ignore` in `deny.toml`.
pub fn advisory_ignores(deny: &str) -> BTreeSet<String> {
    let mut in_advisories = false;
    let mut in_ignore_list = false;
    let mut out = BTreeSet::new();
    for line in deny.lines() {
        let trimmed = line.trim();
        if trimmed == "[advisories]" {
            in_advisories = true;
            continue;
        }
        if in_advisories && trimmed.starts_with('[') {
            break;
        }
        if !in_advisories {
            continue;
        }
        if trimmed.starts_with("ignore =") {
            in_ignore_list = true;
        }
        if !in_ignore_list {
            continue;
        }
        if trimmed == "]" {
            break;
        }
        if let (Some(start), Some(end)) = (trimmed.find('"'), trimmed.rfind('"'))
            && end > start
        {
            let id = &trimmed[start + 1..end];
            if id.starts_with("RUSTSEC-") {
                out.insert(id.to_owned());
            }
        }
    }
    out
}

fn zbus4_deadlock_policy(lock: &str, deny: &str) -> Result<(), String> {
    let has_zbus4 = lockfile_lists_zbus4(lock);
    let ignores = advisory_ignores(deny);
    let ignores_both = ZBUS4_DEADLOCK_ADVISORIES
        .iter()
        .all(|id| ignores.contains(*id));
    if has_zbus4 {
        if !ignores_both {
            return Err(
                "deny.toml must ignore RUSTSEC-2026-0740 and RUSTSEC-2026-0741 while Cargo.lock lists zbus 4.x".into(),
            );
        }
        if !deny.contains(ZBUS4_DEADLOCK_REMOVAL_NOTE) {
            return Err(format!(
                "deny.toml must contain the removal note: {ZBUS4_DEADLOCK_REMOVAL_NOTE}"
            ));
        }
        Ok(())
    } else if ignores_both {
        Err(
            "deny.toml must not ignore RUSTSEC-2026-0740 and RUSTSEC-2026-0741 once Cargo.lock has no zbus 4.x".into(),
        )
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn repo_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
    }

    #[test]
    fn repository_lockfile_still_lists_zbus4() -> Result<(), String> {
        let lock =
            std::fs::read_to_string(repo_root().join("Cargo.lock")).map_err(|e| e.to_string())?;
        assert!(lockfile_lists_zbus4(&lock));
        Ok(())
    }

    #[test]
    fn zbus4_deadlock_policy_holds_on_this_repository() -> Result<(), String> {
        let root = repo_root();
        let lock = std::fs::read_to_string(root.join("Cargo.lock")).map_err(|e| e.to_string())?;
        let deny = std::fs::read_to_string(root.join("deny.toml")).map_err(|e| e.to_string())?;
        zbus4_deadlock_policy(&lock, &deny)
    }

    #[test]
    fn lockfile_detects_zbus4_version_only() {
        let sample = "[[package]]\nname = \"zbus\"\nversion = \"4.4.0\"\n";
        assert!(lockfile_lists_zbus4(sample));
        let zbus5 = "[[package]]\nname = \"zbus\"\nversion = \"5.19.3\"\n";
        assert!(!lockfile_lists_zbus4(zbus5));
    }

    #[test]
    fn refuses_missing_ignores_while_zbus4_stays() -> Result<(), String> {
        let lock = "[[package]]\nname = \"zbus\"\nversion = \"4.0.0\"\n";
        let deny = "[advisories]\nignore = [\n    \"RUSTSEC-2026-0724\",\n]\n";
        let Err(message) = zbus4_deadlock_policy(lock, deny) else {
            return Err("expected a refusal".into());
        };
        assert!(message.contains("0740"), "{message}");
        Ok(())
    }

    #[test]
    fn refuses_stale_ignores_after_zbus4_is_gone() -> Result<(), String> {
        let lock = "[[package]]\nname = \"zbus\"\nversion = \"5.0.0\"\n";
        let deny = format!(
            "[advisories]\nignore = [\n    \"{}\",\n    \"{}\",\n]\n",
            ZBUS4_DEADLOCK_ADVISORIES[0], ZBUS4_DEADLOCK_ADVISORIES[1],
        );
        let Err(message) = zbus4_deadlock_policy(lock, &deny) else {
            return Err("expected a refusal".into());
        };
        assert!(message.contains("must not ignore"), "{message}");
        Ok(())
    }

    #[test]
    fn refuses_missing_removal_note_while_zbus4_stays() -> Result<(), String> {
        let lock = "[[package]]\nname = \"zbus\"\nversion = \"4.0.0\"\n";
        let deny = format!(
            "[advisories]\nignore = [\n    \"{}\",\n    \"{}\",\n]\n",
            ZBUS4_DEADLOCK_ADVISORIES[0], ZBUS4_DEADLOCK_ADVISORIES[1],
        );
        let Err(message) = zbus4_deadlock_policy(lock, &deny) else {
            return Err("expected a refusal".into());
        };
        assert!(message.contains("removal note"), "{message}");
        Ok(())
    }
}
