//! Keeps the Status data section of `docs/ci.md` aligned with `fetch_snapshot`.
//!
//! # Rules
//! - `check_all` requires prose phrases in the Status data section of `docs/ci.md`.
//! - `fetch_snapshot_covers_documented_paths` requires each `REFRESH_PATH_NEEDLES` fragment inside `fetch_snapshot` in `xtask/src/status_data.rs`.
//! - The doc must say issues and pulls are paged separately.
//! - The Status data workflow bullet must say non-push deploy decisions query CI runs
//!   outside `cargo xtask status-data --refresh`.
//! - Every `repos/{repo}/` path template in `fetch_snapshot` must match a `REFRESH_PATH_NEEDLES` entry.
//! - A path matches an entry only when it is equal or adds query parameters; a sub-path is a new request.
//!
//! # Dependencies
//! - docs/ci.md
//! - xtask/src/status_data.rs
//!
//! # Do not
//! - Count warm-cache `since=` requests as separate kinds; the doc covers them as issue pages.
use std::collections::BTreeSet;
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
    problems.extend(fetch_snapshot_requests_are_documented(&status_data));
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
    out.extend(check_deploy_decision_phrases(section));
    out
}

/// Phrases that document the status workflow deploy step CI runs query (not `--refresh`).
fn check_deploy_decision_phrases(section: &str) -> Vec<String> {
    let phrases: [(&str, &str); 3] = [
        ("non-push", "non-push events"),
        (
            "queries completed CI workflow runs",
            "querying CI workflow runs for deploy",
        ),
        (
            "outside `cargo xtask status-data --refresh`",
            "that the deploy CI query is outside `--refresh`",
        ),
    ];
    let mut out = Vec::new();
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

/// Fails when `fetch_snapshot` introduces a GitHub path with no `REFRESH_PATH_NEEDLES` entry.
pub fn fetch_snapshot_requests_are_documented(status_data_rs: &str) -> Vec<String> {
    let body = match fetch_snapshot_body_for_path_check(status_data_rs) {
        Ok(b) => b,
        Err(msg) => return vec![msg],
    };
    let kinds = request_kinds_in_fetch_snapshot(&body);
    let mut out = Vec::new();
    for kind in kinds {
        if !REFRESH_PATH_NEEDLES
            .iter()
            .any(|needle| is_same_request(kind, needle))
        {
            out.push(format!(
                "{STATUS_DATA_RS} `fetch_snapshot` uses `{kind}` with no entry in REFRESH_PATH_NEEDLES; update {CI_DOC} and this module"
            ));
        }
    }
    out
}

/// True when `path` is `needle` itself or `needle` with more query parameters.
///
/// A longer path such as `branches/main/protection` is another endpoint, so it does not match.
fn is_same_request(path: &str, needle: &str) -> bool {
    let separator = if needle.contains('?') { '&' } else { '?' };
    path.strip_prefix(needle)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(separator))
}

/// Distinct path templates after `repos/{repo}/` inside `fetch_snapshot`, placeholders included.
fn request_kinds_in_fetch_snapshot(body: &str) -> BTreeSet<&str> {
    const PREFIX: &str = "repos/{repo}/";
    let mut kinds = BTreeSet::new();
    let mut search = body;
    while let Some(idx) = search.find(PREFIX) {
        let tail = &search[idx + PREFIX.len()..];
        let end = tail.find('"').unwrap_or(tail.len());
        kinds.insert(&tail[..end]);
        search = &tail[end..];
    }
    kinds
}

const FETCH_SNAPSHOT_FN: &str = "fn fetch_snapshot";

/// True when `byte` starts `fn fetch_snapshot` as a function item name, not a longer identifier.
fn is_exact_fetch_snapshot_fn_at(src: &str, byte: usize) -> bool {
    if !src[byte..].starts_with(FETCH_SNAPSHOT_FN) {
        return false;
    }
    let after_name = byte + FETCH_SNAPSHOT_FN.len();
    if let Some(next) = src.as_bytes().get(after_name) {
        let c = *next as char;
        if c == '_' || c.is_ascii_alphanumeric() {
            return false;
        }
    }
    !is_in_comment_or_string_at(src, byte)
}

/// True when `byte` lies inside a line or block comment or a string or character literal.
fn is_in_comment_or_string_at(src: &str, target: usize) -> bool {
    let bytes = src.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if i >= target {
            return false;
        }
        if bytes.get(i) == Some(&b'/') && bytes.get(i + 1) == Some(&b'/') {
            let end = src[i..].find('\n').map(|n| i + n).unwrap_or(src.len());
            if target < end {
                return true;
            }
            i = if end < src.len() { end + 1 } else { end };
            continue;
        }
        if bytes.get(i) == Some(&b'/') && bytes.get(i + 1) == Some(&b'*') {
            let close = src[i + 2..]
                .find("*/")
                .map(|p| i + 2 + p + 2)
                .unwrap_or(src.len());
            if target < close {
                return true;
            }
            i = close;
            continue;
        }
        if bytes[i] == b'"' {
            let end = string_literal_end(src, i);
            if target < end && target > i {
                return true;
            }
            i = end;
            continue;
        }
        if bytes[i] == b'\'' {
            let end = char_literal_end(src, i);
            if target < end && target > i {
                return true;
            }
            i = end;
            continue;
        }
        i += 1;
    }
    false
}

fn string_literal_end(src: &str, start: usize) -> usize {
    let bytes = src.as_bytes();
    let mut i = start + 1;
    let mut escape = false;
    while i < bytes.len() {
        if escape {
            escape = false;
            i += 1;
            continue;
        }
        if bytes[i] == b'\\' {
            escape = true;
            i += 1;
            continue;
        }
        if bytes[i] == b'"' {
            return i + 1;
        }
        i += 1;
    }
    src.len()
}

fn char_literal_end(src: &str, start: usize) -> usize {
    let bytes = src.as_bytes();
    let mut i = start + 1;
    if bytes.get(i) == Some(&b'\\') {
        i += 2;
    } else {
        i += 1;
    }
    if bytes.get(i) == Some(&b'\'') {
        i += 1;
    }
    i
}

fn fetch_snapshot_body_for_path_check(status_data_rs: &str) -> Result<String, String> {
    let mut search = 0usize;
    let fn_byte = loop {
        let Some(rel) = status_data_rs[search..].find(FETCH_SNAPSHOT_FN) else {
            break None;
        };
        let candidate = search + rel;
        if is_exact_fetch_snapshot_fn_at(status_data_rs, candidate) {
            break Some(candidate);
        }
        search = candidate + 1;
    }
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

    fn module_header_rules_text() -> String {
        let src = include_str!("status_refresh_doc.rs");
        let mut in_rules = false;
        let mut lines = Vec::new();
        for line in src.lines() {
            let t = line.trim();
            if t == "//! # Rules" {
                in_rules = true;
                continue;
            }
            if in_rules {
                if t.starts_with("//! # ") {
                    break;
                }
                if let Some(rest) = t.strip_prefix("//! ") {
                    lines.push(rest.to_string());
                }
            }
        }
        lines.join("\n")
    }

    #[test]
    fn header_rules_say_doc_is_checked_for_phrases() {
        let rules = module_header_rules_text();
        assert!(
            rules.contains("docs/ci.md") && rules.contains("prose phrases"),
            "{rules}"
        );
        assert!(
            rules.contains("check_all"),
            "header must name the function that checks the doc: {rules}"
        );
    }

    #[test]
    fn header_rules_say_source_is_checked_for_path_fragments() {
        let rules = module_header_rules_text();
        assert!(
            rules.contains("xtask/src/status_data.rs")
                && rules.contains("path")
                && rules.contains("REFRESH_PATH_NEEDLES"),
            "{rules}"
        );
        assert!(
            rules.contains("fetch_snapshot"),
            "header must say fetch_snapshot holds the path fragments: {rules}"
        );
    }

    #[test]
    fn header_matches_what_run_enforces() {
        let rules = module_header_rules_text();
        assert!(
            !rules.contains("Every GitHub list path"),
            "header must not claim every API path is named in the doc: {rules}"
        );
        let src = include_str!("status_refresh_doc.rs");
        assert!(
            src.contains("check_all(&docs)")
                && src.contains("fetch_snapshot_covers_documented_paths"),
            "run must call both checks the header describes"
        );
        assert!(
            rules.contains("fetch_snapshot_covers_documented_paths"),
            "header must name the source path check: {rules}"
        );
    }

    const SAMPLE_SECTION: &str = r#"
- Offline by default. `--refresh` rewrites the snapshot with one GitHub API request per 100
  issues and pulls on a cold cache (issues and pulls are paged separately, so each list
  needs at least one request), plus one request each for workflow runs, releases and the
  `main` branch.
- On non-push events deploy queries completed CI workflow runs; that query is outside `cargo xtask status-data --refresh`.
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
    fn each_documented_fragment_still_matches_fetch_snapshot() -> Result<(), String> {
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

    #[test]
    fn adding_a_fetch_snapshot_request_without_updating_the_check_fails() {
        let snippet = r#"
fn fetch_snapshot(
    client: &mut dyn ApiClient,
    repo: &str,
    fetched_at: &str,
    root: &Path,
) -> Result<(Value, RequestStats), String> {
    let _ = format!("repos/{repo}/issues?state=all");
    let _ = format!("repos/{repo}/pulls?state=closed");
    let _ = format!("repos/{repo}/milestones?per_page=30");
    Ok((json!({}), RequestStats::default()))
}
"#;
        let problems = fetch_snapshot_requests_are_documented(snippet);
        assert!(
            problems
                .iter()
                .any(|p| p.contains("milestones") && p.contains(CI_DOC)),
            "{problems:?}"
        );
    }

    #[test]
    fn a_request_below_a_listed_path_fails() {
        for path in [
            "branches/main/protection",
            "branches/main{suffix}",
            "actions/workflows/ci.yml/runs/{id}/jobs",
        ] {
            let snippet =
                format!("fn fetch_snapshot() {{ let _ = format!(\"repos/{{repo}}/{path}\"); }}");
            let problems = fetch_snapshot_requests_are_documented(&snippet);
            assert!(
                problems.len() == 1 && problems.iter().all(|p| p.contains(path)),
                "{path}: {problems:?}"
            );
        }
    }

    #[test]
    fn more_query_parameters_on_a_listed_path_pass() {
        for path in [
            "branches/main",
            "issues?state=all&since={since_ts}",
            "actions/workflows/ci.yml/runs?branch=main&per_page=100",
        ] {
            let snippet =
                format!("fn fetch_snapshot() {{ let _ = format!(\"repos/{{repo}}/{path}\"); }}");
            let problems = fetch_snapshot_requests_are_documented(&snippet);
            assert!(problems.is_empty(), "{path}: {problems:?}");
        }
    }

    #[test]
    fn an_unlisted_path_only_in_a_comment_is_not_a_request() {
        for comment in [
            "// repos/{repo}/milestones",
            "/* repos/{repo}/milestones */",
        ] {
            let src = minimal_fetch_snapshot_fixture(comment, "");
            let problems = fetch_snapshot_requests_are_documented(&src);
            assert!(problems.is_empty(), "{comment}: {problems:?}");
        }
    }

    #[test]
    fn current_status_data_and_ci_md_pass_the_refresh_doc_check() -> Result<(), String> {
        let xtask = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let repo = xtask
            .parent()
            .ok_or_else(|| "xtask manifest has no parent".to_string())?;
        run(repo)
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
    fn prefixed_fetch_snapshot_name_before_real_one_is_not_selected() {
        let src = format!(
            r#"
fn fetch_snapshot_page() {{
    let _ = format!("repos/{{repo}}/milestones?per_page=30");
}}

{fixture}
"#,
            fixture = minimal_fetch_snapshot_fixture("", "").trim()
        );
        let problems = fetch_snapshot_covers_documented_paths(&src);
        assert!(problems.is_empty(), "{problems:?}");
    }

    #[test]
    fn comment_containing_fn_fetch_snapshot_before_real_one_is_not_selected() {
        let src = format!(
            r#"
// {FETCH_SNAPSHOT_FN} decoy path repos/{{repo}}/milestones
{fixture}
"#,
            fixture = minimal_fetch_snapshot_fixture("", "").trim()
        );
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

    fn repo_ci_doc() -> Result<String, String> {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
        read(&root, CI_DOC)
    }

    fn repo_status_data_section() -> Result<String, String> {
        let ci = repo_ci_doc()?;
        status_data_section(&ci)
            .map(str::to_owned)
            .ok_or_else(|| format!("{CI_DOC} missing section `{STATUS_DATA_HEADING}`"))
    }

    #[test]
    fn workflow_bullet_says_non_push_queries_ci_runs_for_deploy() -> Result<(), String> {
        let section = repo_status_data_section()?;
        assert!(
            section.contains("non-push") && section.contains("queries completed CI workflow runs"),
            "Status data section must describe the non-push CI runs query for deploy"
        );
        Ok(())
    }

    #[test]
    fn text_says_ci_query_is_not_part_of_refresh() -> Result<(), String> {
        let section = repo_status_data_section()?;
        assert!(
            section.contains("outside `cargo xtask status-data --refresh`"),
            "Status data section must say the deploy CI query is outside --refresh"
        );
        Ok(())
    }

    #[test]
    fn status_refresh_docs_check_still_passes() -> Result<(), String> {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
        run(&root)
    }
}
