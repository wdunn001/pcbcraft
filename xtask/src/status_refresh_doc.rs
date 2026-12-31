//! Keeps the Status data section of `docs/ci.md` aligned with `fetch_snapshot`.
//!
//! # Rules
//! - Every GitHub list path on a cold refresh must be named in `docs/ci.md`.
//! - The doc must say issues and pulls are paged separately.
//!
//! # Dependencies
//! - docs/ci.md
//! - xtask/src/status_data.rs
//!
//! # Do not
//! - Count warm-cache `since=` requests as separate kinds; the doc covers them as issue pages.
use std::path::Path;

const CI_DOC: &str = "docs/ci.md";
const STATUS_DATA_HEADING: &str = "## Status data (`cargo xtask status-data`)";
const STATUS_DATA_RS: &str = "xtask/src/status_data.rs";

/// Path fragments that must appear in `fetch_snapshot` (repo prefix omitted).
pub const REFRESH_PATH_NEEDLES: [&str; 5] = [
    "issues?state=all",
    "pulls?state=closed",
    "actions/workflows/ci.yml/runs",
    "releases?per_page=30",
    "branches/main",
];

/// Fails when the Status data section omits a refresh request kind.
pub fn run(root: &Path) -> Result<(), String> {
    let docs = read(root, CI_DOC)?;
    let status_data = read(root, STATUS_DATA_RS)?;
    let mut problems = check_all(&docs);
    problems.extend(fetch_snapshot_covers_documented_paths(&status_data));
    if problems.is_empty() {
        println!("status refresh docs check passed");
        Ok(())
    } else {
        Err(problems.join("\n"))
    }
}

fn read(root: &Path, rel: &str) -> Result<String, String> {
    let path = root.join(rel);
    std::fs::read_to_string(&path).map_err(|e| format!("{rel}: {e}"))
}

/// Collects every problem so unit tests can call the logic without disk I/O.
pub fn check_all(ci: &str) -> Vec<String> {
    let mut out = Vec::new();
    let section = match status_data_section(ci) {
        Some(s) => s,
        None => {
            out.push(format!("{CI_DOC} missing section `{STATUS_DATA_HEADING}`"));
            return out;
        }
    };
    let phrases: [(&str, &str); 6] = [
        ("issues", "the issues list"),
        ("pulls", "the closed pulls list"),
        (
            "paged separately",
            "that issues and pulls are paged separately",
        ),
        ("workflow runs", "workflow runs"),
        ("releases", "releases"),
        ("`main` branch", "the main branch tip"),
    ];
    for (needle, label) in phrases {
        if !section.contains(needle) {
            out.push(format!(
                "{CI_DOC} Status data section must mention {label} (`{needle}`)"
            ));
        }
    }
    out
}

/// The `## Status data` section through the next top-level `##` heading.
fn status_data_section(ci: &str) -> Option<&str> {
    let start = ci.find(STATUS_DATA_HEADING)?;
    let rest = &ci[start + STATUS_DATA_HEADING.len()..];
    let end = rest.find("\n## ").unwrap_or(rest.len());
    Some(&rest[..end])
}

/// True when `status_data.rs` still references every path the doc must list.
pub fn fetch_snapshot_covers_documented_paths(status_data_rs: &str) -> Vec<String> {
    let mut out = Vec::new();
    for needle in REFRESH_PATH_NEEDLES {
        if !status_data_rs.contains(needle) {
            out.push(format!(
                "{STATUS_DATA_RS} no longer references `{needle}`; update {CI_DOC} and this check"
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    const SAMPLE_SECTION: &str = r#"
- Offline by default. `--refresh` rewrites the snapshot with one GitHub API request per 100
  issues and pulls on a cold cache (issues and pulls are paged separately, so each list
  needs at least one request), plus one request each for workflow runs, releases and the
  `main` branch.
"#;

    #[test]
    fn a_complete_status_data_section_passes() {
        let ci = format!("{STATUS_DATA_HEADING}\n{SAMPLE_SECTION}\n## Other\n");
        assert!(check_all(&ci).is_empty());
    }

    #[test]
    fn a_missing_main_branch_phrase_fails() {
        let bad = SAMPLE_SECTION.replace("`main` branch", "");
        let ci = format!("{STATUS_DATA_HEADING}\n{bad}\n");
        let problems = check_all(&ci);
        assert!(
            problems.iter().any(|p| p.contains("main branch")),
            "{problems:?}"
        );
    }

    #[test]
    fn fetch_snapshot_still_uses_every_documented_path() -> Result<(), String> {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let src = std::fs::read_to_string(root.join("src/status_data.rs"))
            .map_err(|e| format!("status_data.rs: {e}"))?;
        let problems = fetch_snapshot_covers_documented_paths(&src);
        if problems.is_empty() {
            Ok(())
        } else {
            Err(problems.join("\n"))
        }
    }
}
