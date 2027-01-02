//! Verifies `THIRD-PARTY-LICENSES.txt` lists only crate versions that appear in `Cargo.lock`.
//!
//! # Rules
//! - Each dependency line is `name version  (SPDX)`.
//! - Every listed name and version must match a `[[package]]` entry in the lockfile.
//! - The header line counts the dependency lines and must match their number.
//!
//! # Dependencies
//! - THIRD-PARTY-LICENSES.txt
//! - Cargo.lock
//! - xtask/src/lib.rs
//!
//! # Do not
//! - Recompute SPDX expressions from `Cargo.toml`; this check is name and version only.
use std::collections::BTreeSet;
use std::path::Path;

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
    check_texts(&listing, &lock)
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
            if let Some(crate_name) = name.as_ref() {
                if !quoted.is_empty() {
                    out.insert((crate_name.clone(), quoted.to_owned()));
                }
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

/// Compares a listing and lockfile already read into memory.
fn check_texts(listing: &str, lock: &str) -> Result<(), String> {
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
    for entry in &crates {
        let key = (entry.name.as_str(), entry.version.as_str());
        if !seen.insert(key) {
            problems.push(format!(
                "THIRD-PARTY-LICENSES.txt: duplicate {} {}",
                entry.name, entry.version
            ));
        }
        if !packages.contains(&(entry.name.clone(), entry.version.clone())) {
            problems.push(format!(
                "THIRD-PARTY-LICENSES.txt: {} {} is not in Cargo.lock",
                entry.name, entry.version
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

    const SAMPLE_LOCK: &str = r#"
version = 4

[[package]]
name = "alpha"
version = "1.0.0"

[[package]]
name = "zvariant_utils"
version = "2.1.0"

[[package]]
name = "zvariant_utils"
version = "4.2.1"
"#;

    #[test]
    fn listed_versions_must_appear_in_the_lockfile() -> Result<(), String> {
        let listing = "\
Third-party software\n\n\
PCBCraft is built from the 2 crates below, resolved from Cargo.lock.\n\
Generated.\n\n\
zvariant_utils 2.1.0  (MIT)\n\
zvariant_utils 4.2.1  (MIT)\n";
        check_texts(listing, SAMPLE_LOCK)
    }

    #[test]
    fn a_listed_version_missing_from_the_lockfile_fails() -> Result<(), String> {
        let listing = "\
PCBCraft is built from the 1 crates below, resolved from Cargo.lock.\n\
zvariant_utils 4.2.0  (MIT)\n";
        let err = check_texts(listing, SAMPLE_LOCK).expect_err("expected mismatch error");
        if !err.contains("zvariant_utils 4.2.0 is not in Cargo.lock") {
            return Err(format!("unexpected error: {err}"));
        }
        Ok(())
    }

    #[test]
    fn the_header_count_must_match_the_listed_lines() -> Result<(), String> {
        let listing = "\
PCBCraft is built from the 3 crates below, resolved from Cargo.lock.\n\
zvariant_utils 2.1.0  (MIT)\n\
zvariant_utils 4.2.1  (MIT)\n";
        let err = check_texts(listing, SAMPLE_LOCK).expect_err("expected count error");
        if !err.contains("header lists 3 crates but the file has 2") {
            return Err(format!("unexpected error: {err}"));
        }
        Ok(())
    }

    #[test]
    fn duplicate_listed_versions_fail() -> Result<(), String> {
        let listing = "\
PCBCraft is built from the 2 crates below, resolved from Cargo.lock.\n\
zvariant_utils 4.2.1  (MIT)\n\
zvariant_utils 4.2.1  (MIT)\n";
        let err = check_texts(listing, SAMPLE_LOCK).expect_err("expected duplicate error");
        if !err.contains("duplicate zvariant_utils 4.2.1") {
            return Err(format!("unexpected error: {err}"));
        }
        Ok(())
    }
}
