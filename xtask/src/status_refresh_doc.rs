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

use crate::coverage::block_end;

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

/// Reports when `fetch_snapshot` no longer references a path the doc must list.
pub fn fetch_snapshot_covers_documented_paths(status_data_rs: &str) -> Vec<String> {
    let body = match fetch_snapshot_body_for_path_check(status_data_rs) {
        Ok(b) => b,
        Err(msg) => return vec![msg],
    };
    let mut out = Vec::new();
    for needle in REFRESH_PATH_NEEDLES {
        if !body.contains(needle) {
            out.push(format!(
                "{STATUS_DATA_RS} no longer references `{needle}` in `fetch_snapshot`; update {CI_DOC} and this check"
            ));
        }
    }
    out
}

const FETCH_SNAPSHOT_FN: &str = "fn fetch_snapshot";

fn fetch_snapshot_body_for_path_check(status_data_rs: &str) -> Result<String, String> {
    let fn_byte = status_data_rs
        .find(FETCH_SNAPSHOT_FN)
        .ok_or_else(|| format!("{STATUS_DATA_RS}: missing `{FETCH_SNAPSHOT_FN}`"))?;
    let fn_line = status_data_rs[..fn_byte].matches('\n').count();
    let lines: Vec<&str> = status_data_rs.lines().collect();
    let brace_line = (fn_line..lines.len())
        .find(|&i| lines[i].contains('{'))
        .ok_or_else(|| format!("{STATUS_DATA_RS}: `{FETCH_SNAPSHOT_FN}` has no body"))?;
    let end_line = block_end(&lines, brace_line)
        .ok_or_else(|| format!("{STATUS_DATA_RS}: unclosed `{FETCH_SNAPSHOT_FN}` body"))?;
    let body = lines[brace_line..=end_line].join("\n");
    Ok(strip_comments(&body))
}

/// Returns the index just past the block comment that opens at `start`.
///
/// Block comments nest in Rust. An unclosed one runs to the end of the text.
fn block_comment_end(chars: &[char], start: usize) -> usize {
    let mut depth = 0usize;
    let mut i = start;
    while i < chars.len() {
        match (chars[i], chars.get(i + 1)) {
            ('/', Some('*')) => {
                depth += 1;
                i += 2;
            }
            ('*', Some('/')) => {
                depth = depth.saturating_sub(1);
                i += 2;
                if depth == 0 {
                    return i;
                }
            }
            _ => i += 1,
        }
    }
    chars.len()
}

/// Drops line and block comments outside string and character literals.
///
/// A block comment becomes one space, so the code on either side stays apart.
fn strip_comments(text: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '/' && chars.get(i + 1) == Some(&'/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if chars[i] == '/' && chars.get(i + 1) == Some(&'*') {
            out.push(' ');
            i = block_comment_end(&chars, i);
            continue;
        }
        if chars[i] == '"' {
            let hashes = chars[..i].iter().rev().take_while(|h| **h == '#').count();
            let raw = i > hashes && chars[i - hashes - 1] == 'r';
            out.push(chars[i]);
            i += 1;
            if raw {
                while i < chars.len() {
                    out.push(chars[i]);
                    if chars[i] == '"' && (1..=hashes).all(|h| chars.get(i + h) == Some(&'#')) {
                        for h in 0..hashes {
                            out.push(chars[i + h]);
                        }
                        i += hashes + 1;
                        break;
                    }
                    i += 1;
                }
            } else {
                let mut escape = false;
                while i < chars.len() {
                    out.push(chars[i]);
                    if escape {
                        escape = false;
                    } else if chars[i] == '\\' {
                        escape = true;
                    } else if chars[i] == '"' {
                        i += 1;
                        break;
                    }
                    i += 1;
                }
            }
            continue;
        }
        if chars[i] == '\'' {
            out.push(chars[i]);
            i += 1;
            if chars.get(i) == Some(&'\\') {
                for _ in 0..2 {
                    if i < chars.len() {
                        out.push(chars[i]);
                        i += 1;
                    }
                }
            } else if let Some(c) = chars.get(i) {
                out.push(*c);
                i += 1;
            }
            if chars.get(i) == Some(&'\'') {
                out.push(chars[i]);
                i += 1;
            }
            continue;
        }
        out.push(chars[i]);
        i += 1;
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

    fn minimal_fetch_snapshot_fixture(extra_inside: &str, extra_outside: &str) -> String {
        format!(
            r#"
fn other_helper() {{
    {extra_outside}
}}

{FETCH_SNAPSHOT_FN}(
    _client: &mut dyn ApiClient,
    repo: &str,
    _fetched_at: &str,
    _root: &Path,
) -> Result<(), String> {{
    let _ = format!("repos/{{repo}}/issues?state=all");
    let _ = format!("repos/{{repo}}/pulls?state=closed");
    let _ = format!("repos/{{repo}}/actions/workflows/ci.yml/runs");
    let _ = format!("repos/{{repo}}/releases?per_page=30");
    let _ = format!("repos/{{repo}}/branches/main");
    {extra_inside}
    Ok(())
}}
"#
        )
    }

    #[test]
    fn documented_path_in_fetch_snapshot_body_passes() {
        let src = minimal_fetch_snapshot_fixture("", "");
        let problems = fetch_snapshot_covers_documented_paths(&src);
        assert!(problems.is_empty(), "{problems:?}");
    }

    #[test]
    fn documented_path_only_in_comment_fails_check() {
        let src = minimal_fetch_snapshot_fixture("", "");
        let src = src.replace(
            r#"let _ = format!("repos/{repo}/issues?state=all");"#,
            "// issues?state=all",
        );
        let problems = fetch_snapshot_covers_documented_paths(&src);
        assert!(
            problems.iter().any(|p| p.contains("issues?state=all")),
            "{problems:?}"
        );
    }

    #[test]
    fn documented_path_only_in_block_comment_fails_check() {
        let comments = [
            "/* issues?state=all */",
            "/* first line\n    issues?state=all\n    last line */",
            "/* outer /* inner */ issues?state=all */",
        ];
        for comment in comments {
            let src = minimal_fetch_snapshot_fixture("", "").replace(
                r#"let _ = format!("repos/{repo}/issues?state=all");"#,
                comment,
            );
            let problems = fetch_snapshot_covers_documented_paths(&src);
            // Exactly one problem: the code after the comment must still count.
            assert_eq!(problems.len(), 1, "{comment}: {problems:?}");
            assert!(
                problems[0].contains("issues?state=all"),
                "{comment}: {problems:?}"
            );
        }
    }

    #[test]
    fn block_comment_opener_in_a_string_does_not_hide_later_paths() {
        let src = minimal_fetch_snapshot_fixture("", "").replace(
            r#"let _ = format!("repos/{repo}/issues?state=all");"#,
            r#"let _ = ("/*", "issues?state=all");"#,
        );
        let problems = fetch_snapshot_covers_documented_paths(&src);
        assert!(problems.is_empty(), "{problems:?}");
    }

    #[test]
    fn documented_path_only_outside_fetch_snapshot_fails_check() {
        let src = minimal_fetch_snapshot_fixture("", r#"let _ = "issues?state=all";"#);
        let src = src.replace(r#"let _ = format!("repos/{repo}/issues?state=all");"#, "");
        let problems = fetch_snapshot_covers_documented_paths(&src);
        assert!(
            problems.iter().any(|p| p.contains("issues?state=all")),
            "{problems:?}"
        );
    }
}
