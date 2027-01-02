//! Verifies `THIRD-PARTY-LICENSES.txt` against `Cargo.lock` and can regenerate the file.
//!
//! # Rules
//! - Each dependency line is `name version  (SPDX)`.
//! - Every listed name and version must match a `[[package]]` entry in the lockfile.
//! - Every third-party `[[package]]` in the lockfile must appear in the listing, except workspace members.
//! - The header line counts the dependency lines and must match their number.
//! - Regeneration uses `cargo metadata --locked` for name, version and SPDX expressions.
//!
//! # Dependencies
//! - THIRD-PARTY-LICENSES.txt
//! - Cargo.lock
//! - Cargo.toml
//! - xtask/src/lib.rs
//!
//! # Do not
//! - Recompute SPDX expressions by hand; use `write` after a lockfile change.
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

/// One crate line from `THIRD-PARTY-LICENSES.txt`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct ListedCrate {
    name: String,
    version: String,
}

/// Runs the check from the repository root.
pub fn check(root: &Path) -> Result<(), String> {
    let listing = read_file(&root.join("THIRD-PARTY-LICENSES.txt"))?;
    let lock = read_file(&root.join("Cargo.lock"))?;
    let workspace = workspace_package_names(root)?;
    check_texts(&listing, &lock, &workspace)
}

/// Regenerates `THIRD-PARTY-LICENSES.txt` from `cargo metadata`.
pub fn write(root: &Path) -> Result<(), String> {
    let json = metadata_locked(root)?;
    let meta: serde_json::Value =
        serde_json::from_str(&json).map_err(|e| format!("cargo metadata json: {e}"))?;
    let text = format_listing(&meta)?;
    let path = root.join("THIRD-PARTY-LICENSES.txt");
    std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))
}

/// `check` or `write` from `cargo xtask third-party-licenses`.
pub fn run(root: &Path, args: &[String]) -> Result<(), String> {
    match args.first().map(String::as_str) {
        None | Some("check") => check(root),
        Some("write") => write(root),
        Some(other) => Err(format!(
            "third-party-licenses: unknown subcommand `{other}` (try check or write)"
        )),
    }
}

/// Parses dependency lines from the licence listing text.
fn parse_listing(text: &str) -> Result<Vec<ListedCrate>, String> {
    let mut out = Vec::new();
    for (line_no, line) in text.lines().enumerate() {
        if let Some((name, version)) = parse_line(line) {
            out.push(ListedCrate {
                name: name.to_owned(),
                version: version.to_owned(),
            });
        } else if line.contains("  (") {
            return Err(format!(
                "THIRD-PARTY-LICENSES.txt line {}: bad dependency line",
                line_no + 1
            ));
        }
    }
    Ok(out)
}

/// Returns `(name, version)` when `line` is a dependency entry.
fn parse_line(line: &str) -> Option<(&str, &str)> {
    let open = line.find("  (")?;
    let left = line.get(..open)?.trim_end();
    let (name, version) = left.rsplit_once(' ')?;
    if name.is_empty() || version.is_empty() {
        return None;
    }
    Some((name, version))
}

/// Reads every `[[package]]` name and version from a lockfile.
fn lock_packages(text: &str) -> Result<BTreeSet<(String, String)>, String> {
    let mut out = BTreeSet::new();
    let mut in_package = false;
    let mut name: Option<String> = None;
    for line in text.lines() {
        if line == "[[package]]" {
            in_package = true;
            name = None;
            continue;
        }
        if !in_package {
            continue;
        }
        if line.starts_with('[') {
            in_package = false;
            name = None;
            continue;
        }
        if let Some(rest) = line.strip_prefix("name = ") {
            let quoted = rest.trim().trim_matches('"');
            if !quoted.is_empty() {
                name = Some(quoted.to_owned());
            }
        } else if let Some(rest) = line.strip_prefix("version = ") {
            let quoted = rest.trim().trim_matches('"');
            if let Some(crate_name) = name.as_ref()
                && !quoted.is_empty()
            {
                out.insert((crate_name.clone(), quoted.to_owned()));
            }
        }
    }
    Ok(out)
}

fn read_file(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn declared_count(text: &str) -> Result<usize, String> {
    let needle = "PCBCraft is built from the ";
    for line in text.lines() {
        let Some(rest) = line.strip_prefix(needle) else {
            continue;
        };
        let Some(digits) = rest.split_whitespace().next() else {
            return Err("THIRD-PARTY-LICENSES.txt: missing crate count in header".into());
        };
        return digits
            .parse::<usize>()
            .map_err(|_| format!("THIRD-PARTY-LICENSES.txt: invalid crate count `{digits}`"));
    }
    Err("THIRD-PARTY-LICENSES.txt: missing crate count in header".into())
}

/// Package names for crates in the workspace `members` list.
fn workspace_package_names(root: &Path) -> Result<BTreeSet<String>, String> {
    let manifest = read_file(&root.join("Cargo.toml"))?;
    let mut names = BTreeSet::new();
    for path in workspace_member_manifests(root, &manifest)? {
        names.insert(package_name_from_manifest(&path)?);
    }
    Ok(names)
}

fn workspace_member_manifests(root: &Path, manifest: &str) -> Result<Vec<PathBuf>, String> {
    let members = parse_workspace_members(manifest)?;
    let mut out = Vec::new();
    for member in members {
        let path = root.join(&member);
        if path.join("Cargo.toml").is_file() {
            out.push(path.join("Cargo.toml"));
            continue;
        }
        let Some(parent) = path.parent() else {
            return Err(format!("Cargo.toml: bad workspace member `{member}`"));
        };
        let pattern = path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| format!("Cargo.toml: bad workspace member `{member}`"))?;
        let entries = std::fs::read_dir(parent)
            .map_err(|e| format!("{}: {e}", parent.display()))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("{}: {e}", parent.display()))?;
        for entry in entries {
            let entry_path = entry.path();
            if !entry_path.is_dir() {
                continue;
            }
            let name = entry_path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("");
            if !glob_matches(pattern, name) {
                continue;
            }
            let cargo = entry_path.join("Cargo.toml");
            if cargo.is_file() {
                out.push(cargo);
            }
        }
    }
    Ok(out)
}

fn glob_matches(pattern: &str, name: &str) -> bool {
    pattern == "*" || pattern == name
}

fn member_tokens_from_array_inner(inner: &str) -> Vec<String> {
    inner
        .split(',')
        .map(|part| part.trim().trim_matches('"').to_owned())
        .filter(|part| !part.is_empty())
        .collect()
}

fn parse_workspace_members(manifest: &str) -> Result<Vec<String>, String> {
    let mut in_members = false;
    let mut members = Vec::new();
    for line in manifest.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("members") && trimmed.contains('[') {
            in_members = true;
            if let Some(rest) = trimmed.split('[').nth(1) {
                if let Some((inner, _)) = rest.split_once(']') {
                    members.extend(member_tokens_from_array_inner(inner));
                    in_members = false;
                } else {
                    members.extend(member_tokens_from_array_inner(rest));
                }
            }
            continue;
        }
        if in_members {
            if let Some((inner, _)) = trimmed.split_once(']') {
                members.extend(member_tokens_from_array_inner(inner));
                in_members = false;
                continue;
            }
            members.extend(member_tokens_from_array_inner(trimmed));
        }
    }
    if members.is_empty() {
        return Err("Cargo.toml: missing workspace members".into());
    }
    Ok(members)
}

fn package_name_from_manifest(path: &Path) -> Result<String, String> {
    let text = read_file(path)?;
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("name = ") {
            let quoted = rest.trim().trim_matches('"');
            if !quoted.is_empty() {
                return Ok(quoted.to_owned());
            }
        }
    }
    Err(format!("{}: missing package name", path.display()))
}

fn metadata_locked(root: &Path) -> Result<String, String> {
    let output = Command::new("cargo")
        .args(["metadata", "--format-version", "1", "--locked"])
        .current_dir(root)
        .stderr(std::process::Stdio::inherit())
        .output()
        .map_err(|e| format!("cargo metadata: {e}"))?;
    if !output.status.success() {
        return Err("cargo metadata failed".into());
    }
    String::from_utf8(output.stdout).map_err(|e| e.to_string())
}

/// Builds the listing text from a metadata JSON value.
fn format_listing(meta: &serde_json::Value) -> Result<String, String> {
    let members = metadata_workspace_members(meta)?;
    let mut rows = Vec::new();
    let packages = meta
        .get("packages")
        .and_then(serde_json::Value::as_array)
        .ok_or("cargo metadata: no packages")?;
    for package in packages {
        let id = package
            .get("id")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        if members.contains(id) {
            continue;
        }
        let name = package
            .get("name")
            .and_then(serde_json::Value::as_str)
            .ok_or("cargo metadata: package without name")?;
        let version = package
            .get("version")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| format!("cargo metadata: package {name} without version"))?;
        let license = package
            .get("license")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("UNKNOWN");
        rows.push((name.to_owned(), version.to_owned(), license.to_owned()));
    }
    rows.sort();
    let count = rows.len();
    let mut lines = vec![
        "Third-party software in PCBCraft".to_owned(),
        String::new(),
        format!(
            "PCBCraft is built from the {count} crates below, resolved from Cargo.lock."
        ),
        "Generated from `cargo metadata` (crate name, version, SPDX licence expression). The full licence texts"
            .to_owned(),
        "ship with each crate's source. PCBCraft's own licence is in LICENSE-MIT and LICENSE-APACHE, and NOTICE."
            .to_owned(),
        "Other third-party material (fonts, icons, library fixtures) is listed in NOTICE and ATTRIBUTION.md."
            .to_owned(),
        String::new(),
    ];
    for (name, version, license) in rows {
        lines.push(format!("{name} {version}  ({license})"));
    }
    lines.push(String::new());
    Ok(lines.join("\n"))
}

fn metadata_workspace_members(meta: &serde_json::Value) -> Result<BTreeSet<String>, String> {
    let Some(array) = meta
        .get("workspace_members")
        .and_then(serde_json::Value::as_array)
    else {
        return Err("cargo metadata: missing workspace_members".into());
    };
    Ok(array
        .iter()
        .filter_map(|value| value.as_str().map(str::to_owned))
        .collect())
}

/// Compares a listing and lockfile already read into memory.
fn check_texts(
    listing: &str,
    lock: &str,
    workspace_names: &BTreeSet<String>,
) -> Result<(), String> {
    let crates = parse_listing(listing)?;
    let packages = lock_packages(lock)?;
    let mut problems = Vec::new();
    let expected = declared_count(listing)?;
    if crates.len() != expected {
        problems.push(format!(
            "THIRD-PARTY-LICENSES.txt: header lists {expected} crates but the file has {}",
            crates.len()
        ));
    }
    let mut seen = BTreeSet::new();
    let mut listed = BTreeSet::new();
    for entry in &crates {
        let key = (entry.name.as_str(), entry.version.as_str());
        if !seen.insert(key) {
            problems.push(format!(
                "THIRD-PARTY-LICENSES.txt: duplicate {} {}",
                entry.name, entry.version
            ));
        }
        listed.insert((entry.name.clone(), entry.version.clone()));
        if !packages.contains(&(entry.name.clone(), entry.version.clone())) {
            problems.push(format!(
                "THIRD-PARTY-LICENSES.txt: {} {} is not in Cargo.lock",
                entry.name, entry.version
            ));
        }
    }
    for (name, version) in &packages {
        if workspace_names.contains(name) {
            continue;
        }
        if !listed.contains(&(name.clone(), version.clone())) {
            problems.push(format!(
                "Cargo.lock: {name} {version} is not listed in THIRD-PARTY-LICENSES.txt"
            ));
        }
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems.join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    const SAMPLE_LOCK: &str = r#"
version = 4

[[package]]
name = "alpha"
version = "1.0.0"

[[package]]
name = "omega"
version = "0.1.0"

[[package]]
name = "zvariant_utils"
version = "2.1.0"

[[package]]
name = "zvariant_utils"
version = "4.2.1"
"#;

    const WORKSPACE: &[&str] = &["omega"];

    fn sample_workspace() -> BTreeSet<String> {
        WORKSPACE.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn listed_versions_must_appear_in_the_lockfile() -> Result<(), String> {
        let listing = "\
Third-party software\n\n\
PCBCraft is built from the 3 crates below, resolved from Cargo.lock.\n\
Generated.\n\n\
alpha 1.0.0  (MIT)\n\
zvariant_utils 2.1.0  (MIT)\n\
zvariant_utils 4.2.1  (MIT)\n";
        check_texts(listing, SAMPLE_LOCK, &sample_workspace())
    }

    #[test]
    fn a_listed_version_missing_from_the_lockfile_fails() -> Result<(), String> {
        let listing = "\
PCBCraft is built from the 1 crates below, resolved from Cargo.lock.\n\
zvariant_utils 4.2.0  (MIT)\n";
        assert!(
            check_texts(listing, SAMPLE_LOCK, &sample_workspace())
                .is_err_and(|err| { err.contains("zvariant_utils 4.2.0 is not in Cargo.lock") })
        );
        Ok(())
    }

    #[test]
    fn a_lock_crate_missing_from_the_listing_fails() -> Result<(), String> {
        let listing = "\
PCBCraft is built from the 2 crates below, resolved from Cargo.lock.\n\
zvariant_utils 2.1.0  (MIT)\n\
zvariant_utils 4.2.1  (MIT)\n";
        assert!(
            check_texts(listing, SAMPLE_LOCK, &sample_workspace()).is_err_and(|err| {
                err.contains("Cargo.lock: alpha 1.0.0 is not listed in THIRD-PARTY-LICENSES.txt")
            })
        );
        Ok(())
    }

    #[test]
    fn workspace_lock_crates_are_not_required_in_the_listing() -> Result<(), String> {
        let listing = "\
PCBCraft is built from the 3 crates below, resolved from Cargo.lock.\n\
alpha 1.0.0  (MIT)\n\
zvariant_utils 2.1.0  (MIT)\n\
zvariant_utils 4.2.1  (MIT)\n";
        check_texts(listing, SAMPLE_LOCK, &sample_workspace())
    }

    #[test]
    fn the_header_count_must_match_the_listed_lines() -> Result<(), String> {
        let listing = "\
PCBCraft is built from the 3 crates below, resolved from Cargo.lock.\n\
zvariant_utils 2.1.0  (MIT)\n\
zvariant_utils 4.2.1  (MIT)\n";
        assert!(
            check_texts(listing, SAMPLE_LOCK, &sample_workspace())
                .is_err_and(|err| { err.contains("header lists 3 crates but the file has 2") })
        );
        Ok(())
    }

    #[test]
    fn duplicate_listed_versions_fail() -> Result<(), String> {
        let listing = "\
PCBCraft is built from the 2 crates below, resolved from Cargo.lock.\n\
zvariant_utils 4.2.1  (MIT)\n\
zvariant_utils 4.2.1  (MIT)\n";
        assert!(
            check_texts(listing, SAMPLE_LOCK, &sample_workspace())
                .is_err_and(|err| { err.contains("duplicate zvariant_utils 4.2.1") })
        );
        Ok(())
    }

    #[test]
    fn workspace_members_on_one_line_are_split() -> Result<(), String> {
        let manifest = r#"
[workspace]
members = ["crates/*", "apps/*", "xtask", "xtask/data"]
"#;
        let parsed = parse_workspace_members(manifest)?;
        assert_eq!(
            parsed,
            vec![
                "crates/*".to_owned(),
                "apps/*".to_owned(),
                "xtask".to_owned(),
                "xtask/data".to_owned(),
            ]
        );
        Ok(())
    }

    #[test]
    fn the_committed_listing_matches_the_repository_lockfile() -> Result<(), String> {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
        check(&root)
    }
}
