//! Git evidence for `status-data`: first-parent merges, `v*` tags, ROADMAP timeline.
//!
//! # Rules
//! - Issue numbers: `Issues:` line, then `(#N)` in the subject.
//! - One timeline point per day, last ROADMAP.md commit of that day.
//!
//! # Dependencies
//! - xtask/src/status_data.rs
//! - ROADMAP.md
//!
//! # Do not
//! - Call the network, or tick a ROADMAP.md box.
use crate::status_data::parse_roadmap;
use serde_json::{Value, json};
use std::path::Path;
use std::process::Command;

/// One first-parent commit on main, with the issue numbers its message names.
#[derive(Clone, Debug)]
pub struct GitMerge {
    /// Commit sha.
    pub sha: String,
    /// Committer date in UTC, `YYYY-MM-DDTHH:MM:SSZ`.
    pub merged_at: String,
    /// Subject line.
    pub subject: String,
    /// Full commit body.
    pub body: String,
    /// Pull request number when the subject is a GitHub merge, else 0.
    pub pr: u64,
}

/// Runs `git` in `root` with UTC dates and returns stdout.
fn git(root: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .args(args)
        .current_dir(root)
        .env("TZ", "UTC")
        .output()
        .map_err(|e| format!("git: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("git {}: {}", args.join(" "), err.trim()));
    }
    String::from_utf8(out.stdout).map_err(|e| format!("git output: {e}"))
}

/// True when `root` is a git checkout.
pub fn is_git_repo(root: &Path) -> bool {
    git(root, &["rev-parse", "--is-inside-work-tree"])
        .map(|s| s.trim() == "true")
        .unwrap_or(false)
}

/// `git` date format for UTC stamps. `format-local` converts the committer's offset
/// into the `TZ` of the process, which `git` sets to UTC.
const UTC_FORMAT: &str = "format-local:%Y-%m-%dT%H:%M:%SZ";

/// Issue numbers named by a merge message.
///
/// # Rules
/// - An `Issues:` line in the body wins.
/// - Else `(#N)` in the subject.
/// - Else `(#N)` in the body, so a GitHub merge whose body is the pull title still names the issue.
pub fn issues_from_message(subject: &str, body: &str) -> Vec<u64> {
    if let Some(line) = body.lines().find(|l| l.trim_start().starts_with("Issues:")) {
        let nums = hash_refs(line);
        if !nums.is_empty() {
            return nums;
        }
    }
    let from_subject = paren_refs(subject);
    if !from_subject.is_empty() {
        return from_subject;
    }
    paren_refs(body)
}

/// Every `#N` in a text, in order, without duplicates.
fn hash_refs(text: &str) -> Vec<u64> {
    let mut out = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '#' {
            let mut j = i + 1;
            let mut n = String::new();
            while j < chars.len() && chars[j].is_ascii_digit() {
                n.push(chars[j]);
                j += 1;
            }
            if let Ok(v) = n.parse::<u64>()
                && v > 0
                && !out.contains(&v)
            {
                out.push(v);
            }
            i = j.max(i + 1);
        } else {
            i += 1;
        }
    }
    out
}

/// `(#N)` references only, so `Merge pull request #753` does not count as issue 753.
fn paren_refs(text: &str) -> Vec<u64> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find("(#") {
        let tail = &rest[open + 2..];
        let n: String = tail.chars().take_while(|c| c.is_ascii_digit()).collect();
        if let Ok(v) = n.parse::<u64>()
            && v > 0
            && tail[n.len()..].starts_with(')')
            && !out.contains(&v)
        {
            out.push(v);
        }
        rest = &rest[open + 2..];
    }
    out
}

/// Pull request number from `Merge pull request #N`.
fn pr_from_subject(subject: &str) -> u64 {
    let Some(rest) = subject.strip_prefix("Merge pull request #") else {
        return 0;
    };
    rest.chars()
        .take_while(|c| c.is_ascii_digit())
        .collect::<String>()
        .parse()
        .unwrap_or(0)
}

/// First-parent history of HEAD, oldest first.
pub fn first_parent_merges(root: &Path) -> Result<Vec<GitMerge>, String> {
    let text = git(
        root,
        &[
            "log",
            "--first-parent",
            "--reverse",
            &format!("--date={UTC_FORMAT}"),
            "--format=%H%x00%cd%x00%s%x00%b%x1e",
        ],
    )?;
    let mut out = Vec::new();
    for rec in text.split('\u{1e}') {
        let rec = rec.trim_start_matches('\n');
        if rec.trim().is_empty() {
            continue;
        }
        let mut parts = rec.splitn(4, '\0');
        let sha = parts.next().unwrap_or("").trim().to_string();
        let date = parts.next().unwrap_or("").trim().to_string();
        let subject = parts.next().unwrap_or("").to_string();
        let body = parts.next().unwrap_or("").to_string();
        if sha.is_empty() {
            continue;
        }
        let pr = pr_from_subject(&subject);
        out.push(GitMerge {
            sha,
            merged_at: date,
            subject,
            body,
            pr,
        });
    }
    Ok(out)
}

/// Snapshot-shaped pull records from first-parent history.
///
/// When a commit names no issue, a snapshot pull with the same `merge_sha` fills
/// the numbers, so older GitHub merges still match.
pub fn pulls_from_git(root: &Path, snapshot_pulls: &[Value]) -> Result<Vec<Value>, String> {
    let merges = first_parent_merges(root)?;
    let mut by_sha: std::collections::BTreeMap<String, &Value> = std::collections::BTreeMap::new();
    for p in snapshot_pulls {
        if let Some(sha) = p.get("merge_sha").and_then(Value::as_str) {
            by_sha.insert(sha.to_string(), p);
        }
    }
    let mut out = Vec::new();
    for m in merges {
        let named = issues_from_message(&m.subject, &m.body);
        let snap = by_sha.get(&m.sha).copied();
        let issues_line = if !named.is_empty() {
            let list: Vec<String> = named.iter().map(|n| format!("#{n}")).collect();
            format!("Issues: {}", list.join(", "))
        } else if let Some(p) = snap {
            p.get("issues_line")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string()
        } else {
            String::new()
        };
        let title = if let Some(p) = snap {
            p.get("title")
                .and_then(Value::as_str)
                .unwrap_or(&m.subject)
                .to_string()
        } else if m
            .body
            .lines()
            .next()
            .map(|l| !l.is_empty())
            .unwrap_or(false)
        {
            m.body.lines().next().unwrap_or(&m.subject).to_string()
        } else {
            m.subject.clone()
        };
        let number = if m.pr > 0 {
            m.pr
        } else {
            snap.and_then(|p| p.get("number").and_then(Value::as_u64))
                .unwrap_or(0)
        };
        // Schema requires pr >= 1. Commits with no pull request number get a
        // stable stand-in from the sha so two unnamed commits never share a key.
        let pr_key = if number > 0 {
            number
        } else {
            let hex: String = m
                .sha
                .chars()
                .filter(|c| c.is_ascii_hexdigit())
                .take(8)
                .collect();
            u64::from_str_radix(&hex, 16).unwrap_or(1).max(1)
        };
        let url = snap
            .and_then(|p| p.get("url").and_then(Value::as_str))
            .map(|s| s.to_string())
            .unwrap_or_else(|| {
                if number > 0 {
                    format!("https://github.com/wdunn001/pcbcraft/pull/{number}")
                } else {
                    format!("https://github.com/wdunn001/pcbcraft/commit/{}", m.sha)
                }
            });
        out.push(json!({
            "number": pr_key,
            "title": title,
            "url": url,
            "merged_at": m.merged_at,
            "merge_sha": m.sha,
            "issues_line": issues_line,
        }));
    }
    Ok(out)
}

/// `v*` tags with UTC dates. Empty when the repo has none.
pub fn release_tags(root: &Path) -> Result<Vec<Value>, String> {
    let text = git(
        root,
        &[
            "for-each-ref",
            &format!("--format=%(refname:short)%09%(creatordate:{UTC_FORMAT})"),
            "refs/tags/v*",
        ],
    )?;
    let mut out = Vec::new();
    for line in text.lines() {
        let Some((tag, date)) = line.split_once('\t') else {
            continue;
        };
        if tag.is_empty() {
            continue;
        }
        out.push(json!({"tag": tag, "published_at": date}));
    }
    Ok(out)
}

/// True when `ancestor` is an ancestor of `tag` (or the same commit).
pub fn tag_contains(root: &Path, ancestor: &str, tag: &str) -> bool {
    Command::new("git")
        .args(["merge-base", "--is-ancestor", ancestor, tag])
        .current_dir(root)
        .env("TZ", "UTC")
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Checklist counts for one ROADMAP.md text: in-scope lines and checked lines.
///
/// A line whose text contains `subset` is out of scope. Checked counts every
/// ticked checklist line, including subset lines.
pub fn roadmap_counts(text: &str) -> (u64, u64) {
    let lines = parse_roadmap(text);
    let in_scope = lines.iter().filter(|l| !l.subset).count() as u64;
    let checked = lines.iter().filter(|l| l.checked).count() as u64;
    (in_scope, checked)
}

/// ROADMAP.md history: one point per day, last commit of the day.
///
/// Uses `git log --format=%H%x09%cs -- ROADMAP.md` as the issue requires.
pub fn roadmap_timeline(root: &Path) -> Result<Value, String> {
    let text = git(root, &["log", "--format=%H%x09%cs", "--", "ROADMAP.md"])?;
    // git log is newest first, so the first sha we see for a date is the last commit of that day.
    let mut last_of_day: std::collections::BTreeMap<String, String> =
        std::collections::BTreeMap::new();
    for line in text.lines() {
        let Some((sha, date)) = line.split_once('\t') else {
            continue;
        };
        last_of_day
            .entry(date.to_string())
            .or_insert_with(|| sha.to_string());
    }
    let mut points = Vec::new();
    for (date, sha) in last_of_day {
        let body = git(root, &["show", &format!("{sha}:ROADMAP.md")]).unwrap_or_default();
        let (in_scope, checked) = roadmap_counts(&body);
        points.push(json!({
            "date": date,
            "sha": sha,
            "in_scope": in_scope,
            "checked": checked,
        }));
    }
    let point_count = points.len() as u64;
    Ok(json!({"point_count": point_count, "points": points}))
}

/// Empty timeline used when git history is not available.
pub fn empty_timeline() -> Value {
    json!({"point_count": 0, "points": []})
}
