//! Changeset gate and changelog for `cargo xtask changeset` and `changelog`.
//! PRs add `.changes/<branch-slug>.md` per `.changes/README.md`. `check` diffs `origin/main...HEAD`; `changelog` compiles; `list` emits JSON.
//!
//! # Rules
//! - Frontmatter is `key: value` between `---`, split at the first colon.
//! - `check` is pure over changed files and a reader; only `run` uses git.
//!
//! # Dependencies
//! - .changes/README.md
//! - .changes/TEMPLATE.md
//! - xtask/src/main.rs
//!
//! # Do not
//! - Read the network, or accept a changeset under `.changes/released/` as new.
use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

/// Allowed `type` values, in the order the changelog lists them.
pub const TYPES: [&str; 7] = ["feature", "fix", "refactor", "docs", "test", "ci", "chore"];
/// Longest `summary` accepted, in characters.
const MAX_SUMMARY: usize = 200;
/// Shortest reason accepted after `docs: n/a:`.
const MIN_REASON: usize = 20;
/// Issue links in the changelog point here.
const ISSUE_URL: &str = "https://github.com/wdunn001/pcbcraft/issues";

/// The paste-ready template printed with every failure.
pub const TEMPLATE: &str = "---
type: fix
area: layout
issues: [123]
user_visible: true
docs: [docs/getting-started.md]
summary: One plain sentence a user could read.
---
";

/// One parsed `.changes/<slug>.md` file.
///
/// # Rules
/// - `docs` is `None` when the author wrote `n/a: <reason>`; the reason is in `docs_reason`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Changeset {
    /// Slug, the file name without `.md`.
    pub slug: String,
    /// One of [`TYPES`].
    pub kind: String,
    /// Tab or crate name.
    pub area: String,
    /// Fork issue numbers.
    pub issues: Vec<u32>,
    /// Whether a user can see the change.
    pub user_visible: bool,
    /// Documentation files the change updated.
    pub docs: Vec<String>,
    /// The reason when `docs` is `n/a`.
    pub docs_reason: Option<String>,
    /// One plain sentence.
    pub summary: String,
}

/// Parses the frontmatter of one changeset file.
///
/// # Rules
/// - Unknown keys, duplicate keys and missing keys are errors.
///
/// # Do not
/// - Add YAML features; the format is deliberately line-oriented.
pub fn parse(slug: &str, text: &str) -> Result<Changeset, String> {
    let mut lines = text.lines();
    if lines.next().map(str::trim) != Some("---") {
        return Err("the file must start with a line containing only ---".into());
    }
    let mut map: BTreeMap<String, String> = BTreeMap::new();
    let mut closed = false;
    for line in lines {
        if line.trim() == "---" {
            closed = true;
            break;
        }
        if line.trim().is_empty() {
            continue;
        }
        let (key, value) = line
            .split_once(':')
            .ok_or_else(|| format!("line without a colon: {line}"))?;
        let key = key.trim().to_string();
        if !["type", "area", "issues", "user_visible", "docs", "summary"].contains(&key.as_str()) {
            return Err(format!("unknown key `{key}`"));
        }
        if map.insert(key.clone(), value.trim().to_string()).is_some() {
            return Err(format!("duplicate key `{key}`"));
        }
    }
    if !closed {
        return Err("the frontmatter must end with a line containing only ---".into());
    }
    let get = |k: &str| -> Result<&String, String> {
        map.get(k).ok_or_else(|| format!("missing key `{k}`"))
    };
    let kind = get("type")?.clone();
    if !TYPES.contains(&kind.as_str()) {
        return Err(format!("type `{kind}` must be one of {}", TYPES.join(", ")));
    }
    let area = get("area")?.clone();
    if area.is_empty()
        || !area
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    {
        return Err(format!(
            "area `{area}` must be lowercase letters, digits and dashes (a tab or crate)"
        ));
    }
    let issues = parse_list(get("issues")?)?
        .iter()
        .map(|s| {
            s.trim_start_matches('#')
                .parse::<u32>()
                .ok()
                .filter(|n| *n > 0)
                .ok_or_else(|| format!("issue `{s}` is not a positive number"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let user_visible = match get("user_visible")?.as_str() {
        "true" => true,
        "false" => false,
        other => return Err(format!("user_visible `{other}` must be true or false")),
    };
    let docs_raw = get("docs")?;
    let (docs, docs_reason) = if let Some(reason) = docs_raw.strip_prefix("n/a:") {
        let reason = reason.trim();
        if reason.chars().count() < MIN_REASON {
            return Err(format!(
                "`docs: n/a:` needs a reason of at least {MIN_REASON} characters"
            ));
        }
        (Vec::new(), Some(reason.to_string()))
    } else {
        let list = parse_list(docs_raw)?;
        if list.is_empty() {
            return Err("docs must list the files you updated, or say `n/a: <reason>`".into());
        }
        (list, None)
    };
    let summary = get("summary")?.clone();
    if summary.chars().count() < 10 || summary.chars().count() > MAX_SUMMARY {
        return Err(format!(
            "summary must be one plain sentence of 10 to {MAX_SUMMARY} characters"
        ));
    }
    if summary.contains('\u{2014}') || summary.contains(" - ") || summary.contains('\u{2013}') {
        return Err("summary must not contain dashes used as punctuation".into());
    }
    Ok(Changeset {
        slug: slug.to_string(),
        kind,
        area,
        issues,
        user_visible,
        docs,
        docs_reason,
        summary,
    })
}

/// Parses `[a, b]` (brackets optional) into trimmed items.
fn parse_list(raw: &str) -> Result<Vec<String>, String> {
    let inner = raw.trim();
    let inner = match (inner.strip_prefix('['), inner.ends_with(']')) {
        (Some(rest), true) => rest.trim_end_matches(']'),
        (None, false) => inner,
        _ => return Err(format!("`{raw}` is not a [list]")),
    };
    Ok(inner
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect())
}

/// True for `.changes/<name>.md` that is a real changeset, not a doc or a released one.
fn is_changeset_path(path: &str) -> bool {
    path.strip_prefix(".changes/").is_some_and(|rest| {
        !rest.contains('/') && rest.ends_with(".md") && rest != "README.md" && rest != "TEMPLATE.md"
    })
}

/// True for the files that count as documentation.
fn is_doc_path(path: &str) -> bool {
    path.starts_with("docs/")
        || path.starts_with("site/src/content/docs/")
        || path == "site/src/data/features.yaml"
        || path == "README.md"
        || path == "CHANGELOG.md"
        || path.starts_with(".cursor/rules/")
}

/// True for the paths where a change is visible to users even if the author forgot to say so.
fn is_user_surface(path: &str) -> bool {
    let io_reader = ["read", "load", "trace"].iter().any(|w| path.contains(w));
    path.starts_with("crates/ui-egui/")
        || path.starts_with("crates/engine/src/")
        || (path.starts_with("crates/io/src/") && !io_reader)
        || path.starts_with("site/")
}

/// True when this file is the pull request's own note for fixing another unreleased one.
fn corrects_existing_release_note(set: &Changeset) -> bool {
    set.docs_reason.as_deref().is_some_and(|reason| {
        reason
            .to_ascii_lowercase()
            .contains("corrects an existing release note")
    })
}

/// Lists changed changeset paths and parses each file through `read`.
fn parsed_changesets<'a>(
    sets: &[&'a String],
    read: &dyn Fn(&str) -> Option<String>,
) -> Result<Vec<(&'a String, Changeset)>, String> {
    sets.iter()
        .map(|path| {
            let slug = path
                .trim_start_matches(".changes/")
                .trim_end_matches(".md")
                .to_string();
            let text = read(path).ok_or_else(|| format!("{path} cannot be read"))?;
            let set = parse(&slug, &text).map_err(|e| format!("{path}: {e}"))?;
            Ok((*path, set))
        })
        .collect()
}

/// Checks a pull request. `files` are the changed paths; `read` returns a file's text.
///
/// # Rules
/// - One changeset, or two when one says it corrects an existing release note.
/// - Docs needed when user visible or on a user surface.
/// - `doc_comments` are Rust files whose diff adds `//!` or `///` lines; outside
///   crates/ui-egui they count as documentation, so agents need no separate prose.
/// - Quality of the comments is `cargo xtask docs check`'s job, not this one's.
///
/// # Do not
/// - Touch git or the file system; callers pass both in.
pub fn check(
    files: &[String],
    doc_comments: &[String],
    read: &dyn Fn(&str) -> Option<String>,
) -> Result<(), String> {
    let sets: Vec<&String> = files.iter().filter(|f| is_changeset_path(f)).collect();
    if sets.is_empty() {
        return Err("this pull request has no changeset: add one file under .changes/".into());
    }
    let parsed = parsed_changesets(&sets, read)?;
    let (path, set) = match parsed.len() {
        1 => &parsed[0],
        2 => parsed
            .iter()
            .find(|(_, set)| corrects_existing_release_note(set))
            .ok_or_else(|| {
                format!(
                    "this pull request changes {} changesets ({}); it must have exactly one, \
                     or one that says it corrects an existing release note",
                    sets.len(),
                    sets.iter()
                        .map(|s| s.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            })?,
        n => {
            return Err(format!(
                "this pull request changes {n} changesets ({}); it must have exactly one",
                sets.iter()
                    .map(|s| s.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
    };
    let changed_docs: Vec<&String> = files
        .iter()
        .filter(|f| {
            is_doc_path(f) || (doc_comments.contains(f) && !f.starts_with("crates/ui-egui/"))
        })
        .collect();
    let surface = files.iter().find(|f| is_user_surface(f));
    let needs_docs = set.user_visible || surface.is_some();
    if needs_docs && set.docs_reason.is_none() && changed_docs.is_empty() {
        let why = if set.user_visible {
            "user_visible is true".to_string()
        } else {
            format!("it touches {}", surface.map(|s| s.as_str()).unwrap_or(""))
        };
        return Err(format!(
            "{path}: {why}, so a documentation file must change in this pull request \
             (docs/, site/src/content/docs/, README.md, CHANGELOG.md, .cursor/rules/, or new `//!` and `///` \
             comments in Rust code outside crates/ui-egui), \
             or the changeset must say `docs: n/a: <reason of at least {MIN_REASON} characters>`"
        ));
    }
    for d in &set.docs {
        if !changed_docs.contains(&d) {
            return Err(format!(
                "{path}: docs lists {d}, which this pull request does not change"
            ));
        }
    }
    Ok(())
}

/// True for a path that belongs to the app, the engine or the site and is not documentation.
///
/// # Rules
/// - `crates/`, `apps/` and `site/` count; Markdown files and the documentation paths do not.
/// - Tests under these folders count, because the same pull request still changes the product.
///
/// # Do not
/// - List a folder here without a reason; a missing change file hides a change from the changelog.
fn is_product_path(path: &str) -> bool {
    if path == "site/src/data/features.yaml" {
        return true;
    }
    let product =
        path.starts_with("crates/") || path.starts_with("apps/") || path.starts_with("site/");
    product && !is_doc_path(path) && !path.ends_with(".md")
}

/// Fails a pull request that changes the product and adds no change file.
///
/// # Rules
/// - A pull request labelled `docs-only` (or `docs only`), or one with no product path, passes.
/// - Any file `.changes/<slug>.md` in the changed list satisfies the check; `check` judges its content.
///
/// # Do not
/// - Look at git or the network; callers pass the changed files and the labels in.
pub fn require(files: &[String], labels: &[String]) -> Result<(), String> {
    if labels
        .iter()
        .any(|l| matches!(l.trim().to_lowercase().as_str(), "docs-only" | "docs only"))
    {
        return Ok(());
    }
    if files.iter().any(|f| is_changeset_path(f)) {
        return Ok(());
    }
    match files.iter().find(|f| is_product_path(f)) {
        Some(first) => Err(format!(
            "this pull request changes {first} but adds no change file under .changes/. \
             Add one, or label the pull request docs-only if it changes documentation only"
        )),
        None => Ok(()),
    }
}

/// Instructions printed under every failure.
fn help() -> String {
    format!(
        "\nAdd `.changes/<branch-slug>.md` with this content (edit every line):\n\n{TEMPLATE}\n\
         Rules: one file per pull request; docs is the list of doc files you changed, or\n\
         `docs: n/a: <reason of at least {MIN_REASON} characters>`. See .changes/README.md."
    )
}

/// Lists the files changed since the merge base with the base branch.
fn changed_files(base: &str) -> Result<Vec<String>, String> {
    let range = format!("{base}...HEAD");
    let out = Command::new("git")
        .args(["diff", "--name-only", "--diff-filter=ACMR", &range])
        .output()
        .map_err(|e| format!("git diff: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "git diff {range} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::to_string)
        .collect())
}

/// Rust files whose diff adds a `//!` or `///` line.
fn doc_comment_files(base: &str) -> Result<Vec<String>, String> {
    let range = format!("{base}...HEAD");
    let out = Command::new("git")
        .args(["diff", "-U0", "--diff-filter=ACMR", &range, "--", "*.rs"])
        .output()
        .map_err(|e| format!("git diff: {e}"))?;
    let mut found: Vec<String> = Vec::new();
    let mut current = String::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        if let Some(p) = line.strip_prefix("+++ b/") {
            current = p.to_string();
        } else if line.strip_prefix('+').is_some_and(|l| {
            let l = l.trim_start();
            l.starts_with("//!") || l.starts_with("///")
        }) && !current.is_empty()
            && !found.contains(&current)
        {
            found.push(current.clone());
        }
    }
    Ok(found)
}

/// Loads every unreleased changeset, sorted by slug.
pub fn load_dir(root: &Path) -> Result<Vec<Changeset>, String> {
    let dir = root.join(".changes");
    let mut sets = Vec::new();
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Ok(sets);
    };
    for entry in entries {
        let path = entry.map_err(|e| e.to_string())?.path();
        let Some(name) = path
            .file_name()
            .and_then(|n| n.to_str())
            .map(str::to_string)
        else {
            continue;
        };
        if !path.is_file() || !is_changeset_path(&format!(".changes/{name}")) {
            continue;
        }
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{name}: {e}"))?;
        sets.push(parse(name.trim_end_matches(".md"), &text).map_err(|e| format!("{name}: {e}"))?);
    }
    sets.sort_by(|a, b| a.slug.cmp(&b.slug));
    Ok(sets)
}

/// Renders the changelog section for `sets`, grouped by area then type.
pub fn render(version: &str, date: &str, sets: &[Changeset]) -> String {
    let mut out = format!("## {version} - {date}\n");
    let mut areas: Vec<&str> = sets.iter().map(|s| s.area.as_str()).collect();
    areas.sort_unstable();
    areas.dedup();
    for area in areas {
        out.push_str(&format!("\n### {area}\n"));
        for kind in TYPES {
            let group: Vec<&Changeset> = sets
                .iter()
                .filter(|s| s.area == area && s.kind == kind)
                .collect();
            if group.is_empty() {
                continue;
            }
            out.push_str(&format!("\n{kind}\n\n"));
            for s in group {
                let links: Vec<String> = s
                    .issues
                    .iter()
                    .map(|n| format!("[#{n}]({ISSUE_URL}/{n})"))
                    .collect();
                let tail = if links.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", links.join(", "))
                };
                out.push_str(&format!("- {}{tail}\n", s.summary));
            }
        }
    }
    out
}

/// Puts `section` above the first existing release in `existing`.
fn insert_section(existing: &str, section: &str) -> String {
    if existing.trim().is_empty() {
        return format!("# Changelog\n\n{section}");
    }
    match existing.find("\n## ") {
        Some(i) => format!("{}\n{section}{}", &existing[..i], &existing[i..]),
        None => format!("{}\n\n{section}", existing.trim_end()),
    }
}

/// Today's date as YYYY-MM-DD, from the system `date` command.
fn today() -> String {
    Command::new("date")
        .arg("+%F")
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "undated".into())
}

/// `cargo xtask changeset check | list`.
pub fn run_changeset(root: &Path, args: &[String]) -> Result<(), String> {
    match args.first().map(String::as_str) {
        Some("check") => {
            let base = std::env::var("CHANGESET_BASE").unwrap_or_else(|_| "origin/main".into());
            let files = changed_files(&base)?;
            let reader = |p: &str| std::fs::read_to_string(root.join(p)).ok();
            let comments = doc_comment_files(&base)?;
            check(&files, &comments, &reader).map_err(|e| format!("{e}\n{}", help()))?;
            println!("changeset ok ({} changed files)", files.len());
            Ok(())
        }
        Some("require") => {
            let base = std::env::var("CHANGESET_BASE").unwrap_or_else(|_| "origin/main".into());
            let labels: Vec<String> = std::env::var("PR_LABELS")
                .unwrap_or_default()
                .split(',')
                .map(str::to_string)
                .collect();
            let files = changed_files(&base)?;
            require(&files, &labels).map_err(|e| format!("{e}\n{}", help()))?;
            // A file the changelog cannot read is dropped from the page without a word, so every
            // change file this pull request adds must parse.
            for path in files.iter().filter(|f| is_changeset_path(f)) {
                let Some(text) = std::fs::read_to_string(root.join(path)).ok() else {
                    continue;
                };
                let slug = path.trim_start_matches(".changes/").trim_end_matches(".md");
                parse(slug, &text).map_err(|e| format!("{path}: {e}\n{}", help()))?;
            }
            println!(
                "change file present or not needed ({} changed files)",
                files.len()
            );
            Ok(())
        }
        Some("list") => {
            let sets = load_dir(root)?;
            let json: Vec<serde_json::Value> = sets
                .iter()
                .map(|s| {
                    serde_json::json!({
                        "slug": s.slug, "type": s.kind, "area": s.area, "issues": s.issues,
                        "user_visible": s.user_visible, "docs": s.docs,
                        "docs_reason": s.docs_reason, "summary": s.summary,
                    })
                })
                .collect();
            println!("{}", serde_json::Value::Array(json));
            Ok(())
        }
        _ => Err("usage: cargo xtask changeset check | require | list".into()),
    }
}

/// `cargo xtask changelog [--version X]`.
pub fn run_changelog(root: &Path, args: &[String]) -> Result<(), String> {
    let version = args
        .iter()
        .position(|a| a == "--version")
        .map(|i| {
            args.get(i + 1)
                .cloned()
                .ok_or_else(|| "--version needs a value".to_string())
        })
        .transpose()?;
    let sets = load_dir(root)?;
    if sets.is_empty() {
        println!("no unreleased changesets");
        return Ok(());
    }
    let label = version.clone().unwrap_or_else(|| "Unreleased".into());
    let section = render(&label, &today(), &sets);
    let Some(version) = version else {
        println!("{section}");
        return Ok(());
    };
    if version.is_empty() || version.contains('/') || version.contains("..") {
        return Err(format!("`{version}` is not a usable version label"));
    }
    let target = root.join(".changes/released").join(&version);
    if target.exists() {
        return Err(format!("{} already exists", target.display()));
    }
    let log = root.join("CHANGELOG.md");
    let existing = std::fs::read_to_string(&log).unwrap_or_default();
    std::fs::write(&log, insert_section(&existing, &section)).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
    for s in &sets {
        let name = format!("{}.md", s.slug);
        std::fs::rename(root.join(".changes").join(&name), target.join(&name))
            .map_err(|e| format!("{name}: {e}"))?;
    }
    println!(
        "CHANGELOG.md updated; {} files moved to {}",
        sets.len(),
        target.display()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = "---\ntype: fix\narea: layout\nissues: [12, 13]\nuser_visible: true\ndocs: [docs/ci.md]\nsummary: Tracks now snap to the grid when you drag them.\n---\n";

    fn files(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    fn reader(text: &'static str) -> impl Fn(&str) -> Option<String> {
        move |_| Some(text.to_string())
    }

    #[test]
    fn parses_a_good_file() -> Result<(), String> {
        let c = parse("x", GOOD).map_err(|e| format!("{}: {e:?}", "parses"))?;
        assert_eq!((c.kind.as_str(), c.issues.clone()), ("fix", vec![12, 13]));
        assert!(c.user_visible && c.docs == ["docs/ci.md"]);
        Ok(())
    }

    #[test]
    fn rejects_bad_fields() {
        for (from, to) in [
            ("type: fix", "type: bug"),
            ("area: layout", "area: Layout"),
            ("issues: [12, 13]", "issues: [abc]"),
            ("user_visible: true", "user_visible: yes"),
            ("docs: [docs/ci.md]", "docs: n/a: short"),
            ("summary: Tracks", "colour: red\nsummary: Tracks"),
        ] {
            assert!(parse("x", &GOOD.replace(from, to)).is_err(), "{to}");
        }
        assert!(parse("x", "no frontmatter").is_err());
        assert!(parse("x", &GOOD.replace("area: layout\n", "")).is_err());
        assert!(parse("x", &GOOD.replace("type: fix\n", "type: fix\ntype: fix\n")).is_err());
    }

    #[test]
    fn product_changes_need_a_change_file() {
        let none: Vec<String> = Vec::new();
        let docs_label = files(&["docs-only"]);
        for code in [
            "crates/engine/src/a.rs",
            "apps/pcbcraft-web/x.rs",
            "site/src/pages/a.astro",
        ] {
            assert!(require(&files(&[code]), &none).is_err(), "{code}");
            assert!(
                require(&files(&[code, ".changes/x.md"]), &none).is_ok(),
                "{code}"
            );
            assert!(require(&files(&[code]), &docs_label).is_ok(), "{code}");
        }
        assert!(
            require(
                &files(&["docs/a.md", "site/src/content/docs/b.md", "README.md"]),
                &none
            )
            .is_ok()
        );
        assert!(require(&files(&[".github/workflows/ci.yml"]), &none).is_ok());
        assert!(
            require(&files(&["site/src/data/features.yaml"]), &none).is_err(),
            "the public features list still needs a change file"
        );
        assert!(
            require(
                &files(&["site/src/data/features.yaml", ".changes/x.md"]),
                &none
            )
            .is_ok()
        );
    }

    #[test]
    fn a_spaced_hyphen_is_a_dash() {
        assert!(parse("x", &GOOD.replace("snap to", "snap - to")).is_err());
    }

    #[test]
    fn accepts_na_with_reason() -> Result<(), String> {
        let t = GOOD.replace(
            "docs: [docs/ci.md]",
            "docs: n/a: internal refactor with no behaviour change",
        );
        let c = parse("x", &t).map_err(|e| format!("{}: {e:?}", "parses"))?;
        assert!(c.docs.is_empty() && c.docs_reason.is_some());
        Ok(())
    }

    #[test]
    fn needs_exactly_one_changeset() {
        let r = reader(GOOD);
        assert!(check(&files(&["docs/ci.md"]), &[], &r).is_err());
        let two = files(&[".changes/a.md", ".changes/b.md", "docs/ci.md"]);
        assert!(check(&two, &[], &r).is_err());
        let released = files(&[".changes/released/1.0/a.md", "docs/ci.md"]);
        assert!(check(&released, &[], &r).is_err());
        assert!(check(&files(&[".changes/a.md", "docs/ci.md"]), &[], &r).is_ok());
        let readme = files(&[".changes/README.md", ".changes/a.md", "docs/ci.md"]);
        assert!(check(&readme, &[], &r).is_ok());
        let amended = "---\ntype: feature\narea: layout\nissues: [1]\nuser_visible: true\ndocs: [docs/ci.md]\nsummary: Routed pairs seed the channel until you store your own.\n---\n";
        let correction = "---\ntype: docs\narea: layout\nissues: [2]\nuser_visible: false\ndocs: n/a: corrects an existing release note summary only\nsummary: The release note now matches the shipped page behaviour.\n---\n";
        let read_two = |p: &str| match p {
            ".changes/a.md" => Some(correction.to_string()),
            ".changes/b.md" => Some(amended.to_string()),
            _ => None,
        };
        assert!(
            check(
                &files(&[".changes/a.md", ".changes/b.md", "xtask/src/changeset.rs"]),
                &[],
                &read_two
            )
            .is_ok()
        );
    }

    #[test]
    fn docs_required_when_visible_or_on_a_surface() {
        let r = reader(GOOD);
        assert!(check(&files(&[".changes/a.md", "crates/geom/src/x.rs"]), &[], &r).is_err());
        let hidden = reader(
            "---\ntype: chore\narea: ci\nissues: []\nuser_visible: false\ndocs: [docs/ci.md]\nsummary: Tidy the workflow file layout.\n---\n",
        );
        assert!(
            check(
                &files(&[".changes/a.md", "crates/geom/src/x.rs", "docs/ci.md"]),
                &[],
                &hidden
            )
            .is_ok()
        );
        let na = reader(
            "---\ntype: chore\narea: ci\nissues: []\nuser_visible: false\ndocs: n/a: workflow tidy with no user effect\nsummary: Tidy the workflow file layout.\n---\n",
        );
        for surface in [
            "crates/ui-egui/src/lib.rs",
            "crates/engine/src/lib.rs",
            "crates/io/src/gerber.rs",
            "site/src/x.astro",
        ] {
            assert!(
                check(&files(&[".changes/a.md", surface]), &[], &na).is_ok(),
                "{surface}"
            );
        }
        let no_n_a = reader(
            "---\ntype: chore\narea: ci\nissues: []\nuser_visible: false\ndocs: [docs/ci.md]\nsummary: Tidy the workflow file layout.\n---\n",
        );
        assert!(
            check(
                &files(&[".changes/a.md", "crates/ui-egui/src/lib.rs"]),
                &[],
                &no_n_a
            )
            .is_err()
        );
        assert!(
            check(
                &files(&[".changes/a.md", "crates/io/src/plot_read.rs"]),
                &[],
                &na
            )
            .is_ok()
        );
    }

    #[test]
    fn doc_comments_count_outside_the_ui() {
        let r = reader(
            GOOD.replace("docs: [docs/ci.md]", "docs: [crates/io/src/gerber.rs]")
                .leak(),
        );
        let f = files(&[".changes/a.md", "crates/io/src/gerber.rs"]);
        assert!(check(&f, &[], &r).is_err());
        assert!(check(&f, &files(&["crates/io/src/gerber.rs"]), &r).is_ok());
        let ui = files(&[".changes/a.md", "crates/ui-egui/src/lib.rs"]);
        assert!(check(&ui, &files(&["crates/ui-egui/src/lib.rs"]), &reader(GOOD)).is_err());
    }

    #[test]
    fn listed_docs_must_change() {
        let r = reader(GOOD);
        assert!(check(&files(&[".changes/a.md", "README.md"]), &[], &r).is_err());
    }

    #[test]
    fn a_change_file_that_lists_the_features_page_follows_the_stated_rule() -> Result<(), String> {
        const SLUG: &str = "cur-issue-1375";
        assert!(
            is_doc_path("site/src/data/features.yaml"),
            "the public features list counts as documentation"
        );
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let path = find_changeset_file(&root, SLUG)?;
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        let set = parse(SLUG, &text).map_err(|e| format!("parse changeset: {e}"))?;
        assert!(
            set.docs.iter().any(|p| p == "site/src/data/features.yaml"),
            "the features page is listed under docs"
        );
        let paths = files(&[
            &format!(".changes/{SLUG}.md"),
            "site/src/data/features.yaml",
        ]);
        check(&paths, &[], &|p| {
            if p == format!(".changes/{SLUG}.md") {
                Some(text.clone())
            } else {
                Some(String::new())
            }
        })
    }

    #[test]
    fn site_feature_changeset_passes_when_docs_are_na() -> Result<(), String> {
        const SLUG: &str = "cur-issue-1374";
        const CHANGESET: &str = ".changes/cur-issue-1374.md";
        const NA_DOCS: &str =
            "docs: n/a: site feature list and yaml gate only; no path under docs/";
        const OLD_DOCS: &str = "docs: [site/src/data/features.yaml, site/src/lib/features-core.js, .changes/docs-site-browser-statuses.md]";
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let path = find_changeset_file(&root, SLUG)?;
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        if !text.contains(NA_DOCS) {
            return Err(format!(
                "changeset at {} must keep {NA_DOCS:?}",
                path.display()
            ));
        }
        let pr = files(&[
            CHANGESET,
            "site/src/data/features.yaml",
            "site/src/lib/features-core.js",
        ]);
        let good = text.clone();
        let read_good = move |p: &str| (p == CHANGESET).then(|| good.clone());
        check(&pr, &[], &read_good)
            .map_err(|e| format!("on-disk {CHANGESET} should pass check: {e}"))?;
        let bad = text.replace(NA_DOCS, OLD_DOCS);
        let read_bad = move |p: &str| (p == CHANGESET).then(|| bad.clone());
        if check(&pr, &[], &read_bad).is_ok() {
            return Err(format!(
                "restored {OLD_DOCS:?} on {CHANGESET} should fail check"
            ));
        }
        Ok(())
    }

    #[test]
    fn changelog_groups_by_area_and_type() -> Result<(), String> {
        let a = parse("a", GOOD).map_err(|e| format!("{}: {e:?}", "a"))?;
        let mut b = a.clone();
        b.slug = "b".into();
        b.kind = "feature".into();
        b.area = "io".into();
        b.issues = vec![];
        let text = render("1.0.0", "2026-10-30", &[a, b]);
        assert!(text.starts_with("## 1.0.0 - 2026-10-30\n"));
        assert!(text.find("### io").ok_or("io")? < text.find("### layout").ok_or("layout")?);
        assert!(text.contains("[#12](https://github.com/wdunn001/pcbcraft/issues/12)"));
        let merged = insert_section("# Changelog\n\nintro\n\n## 0.1 - old\n- x\n", &text);
        assert!(merged.find("1.0.0").ok_or("new")? < merged.find("0.1 - old").ok_or("old")?);
        Ok(())
    }

    /// The #1799 library-tab note must not pick up Preferences Libraries tab wording (#1290).
    const LIBRARY_TAB_SLUG: &str = "library-sources-in-library-tab";
    const LIBRARY_TAB_SUMMARY: &str = "Library sources move to a Sources page in the Library tab; the old Libraries page is removed.";

    /// Resolves `.changes/<slug>.md`, or the same file under `.changes/released/*/` after a release.
    fn find_changeset_file(root: &Path, slug: &str) -> Result<std::path::PathBuf, String> {
        let name = format!("{slug}.md");
        let unreleased = root.join(".changes").join(&name);
        if unreleased.is_file() {
            return Ok(unreleased);
        }
        let released_root = root.join(".changes/released");
        if released_root.is_dir()
            && let Ok(entries) = std::fs::read_dir(&released_root)
        {
            for entry in entries.flatten() {
                let path = entry.path().join(&name);
                if path.is_file() {
                    return Ok(path);
                }
            }
        }
        Err(format!(
            "changeset {slug} not found at .changes/{slug}.md or .changes/released/*/{slug}.md"
        ))
    }

    /// Fails when `bytes` does not end with exactly one `\n` byte.
    fn assert_changeset_ends_with_exactly_one_newline(
        bytes: &[u8],
        label: &str,
        issue_note: &str,
    ) -> Result<(), String> {
        let trailing = bytes.iter().rev().take_while(|b| **b == b'\n').count();
        if trailing != 1 {
            return Err(format!("{label} must end with one newline ({issue_note})"));
        }
        Ok(())
    }

    #[test]
    fn changeset_file_with_two_trailing_newlines_fails() -> Result<(), String> {
        let err = assert_changeset_ends_with_exactly_one_newline(b"x\n\n", "sample", "check")
            .err()
            .ok_or("expected failure")?;
        if !err.contains("must end with one newline") {
            return Err(format!("unexpected error: {err}"));
        }
        Ok(())
    }

    #[test]
    fn changeset_file_with_no_trailing_newline_fails() -> Result<(), String> {
        assert_changeset_ends_with_exactly_one_newline(b"x", "sample", "check")
            .err()
            .ok_or("expected failure")?;
        Ok(())
    }

    #[test]
    fn changeset_file_with_exactly_one_trailing_newline_passes() -> Result<(), String> {
        assert_changeset_ends_with_exactly_one_newline(b"x\n", "sample", "check")?;
        Ok(())
    }

    #[test]
    fn cur_issue_1287_changeset_ends_with_one_newline() -> Result<(), String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let path = find_changeset_file(&root, "cur-issue-1287")?;
        let bytes = std::fs::read(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        assert_changeset_ends_with_exactly_one_newline(
            &bytes,
            &path.display().to_string(),
            "issue #1417",
        )
    }

    #[test]
    fn cur_issue_1603_changeset_ends_with_one_newline() -> Result<(), String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let path = find_changeset_file(&root, "cur-fix-main-52500571349")?;
        let bytes = std::fs::read(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        assert_changeset_ends_with_exactly_one_newline(
            &bytes,
            &path.display().to_string(),
            "issue #1603",
        )
    }

    const CUR_ISSUE_1417_SLUG: &str = "cur-issue-1417";
    const CUR_ISSUE_1417_BODY_BEFORE_NEWLINE: &str = "\
---
type: chore
area: ci
issues: [1417]
user_visible: false
docs: n/a: trailing newline only on an existing change file
summary: The library layout change file now ends with a newline.
---";

    #[test]
    fn cur_issue_1417_md_ends_with_exactly_one_newline() -> Result<(), String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let path = find_changeset_file(&root, CUR_ISSUE_1417_SLUG)?;
        let bytes = std::fs::read(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        assert_changeset_ends_with_exactly_one_newline(
            &bytes,
            &path.display().to_string(),
            "issue #2475",
        )
    }

    #[test]
    fn cur_issue_1417_md_text_is_otherwise_unchanged() -> Result<(), String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let path = find_changeset_file(&root, CUR_ISSUE_1417_SLUG)?;
        let bytes = std::fs::read(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        let body = bytes
            .strip_suffix(b"\n")
            .ok_or_else(|| format!("{} must end with newline (issue #2475)", path.display()))?;
        if body != CUR_ISSUE_1417_BODY_BEFORE_NEWLINE.as_bytes() {
            return Err(format!(
                "{} body changed besides the trailing newline (issue #2475)",
                path.display()
            ));
        }
        Ok(())
    }

    const LAYER_CHANGE_NOTE_SLUG: &str = "cur-issue-2182";
    const LAYER_CHANGE_NOTE_SUMMARY: &str = "The English layer change title is still Layer change; other languages can show a translated title from the check.layer_change catalog entry.";

    #[test]
    fn the_summary_says_the_english_title_is_unchanged() -> Result<(), String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let path = find_changeset_file(&root, LAYER_CHANGE_NOTE_SLUG)?;
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        let c = parse(LAYER_CHANGE_NOTE_SLUG, &text)
            .map_err(|e| format!("parse layer change note: {e}"))?;
        if c.summary != LAYER_CHANGE_NOTE_SUMMARY {
            return Err(format!(
                "expected summary {LAYER_CHANGE_NOTE_SUMMARY:?}, got {:?} (issue #2866)",
                c.summary
            ));
        }
        let lower = c.summary.to_ascii_lowercase();
        for needle in ["english", "still", "layer change"] {
            if !lower.contains(needle) {
                return Err(format!(
                    "layer change note summary must mention English unchanged ({needle:?}, issue #2866)"
                ));
            }
        }
        if c.summary.contains("fallback") {
            return Err(
                "layer change note must not imply fallback vs catalog changed English (issue #2866)"
                    .into(),
            );
        }
        Ok(())
    }

    #[test]
    fn the_summary_says_the_title_can_be_shown_translated_in_other_languages() -> Result<(), String>
    {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let path = find_changeset_file(&root, LAYER_CHANGE_NOTE_SLUG)?;
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        let c = parse(LAYER_CHANGE_NOTE_SLUG, &text)
            .map_err(|e| format!("parse layer change note: {e}"))?;
        let lower = c.summary.to_ascii_lowercase();
        for needle in ["other languages", "translated", "check.layer_change"] {
            if !lower.contains(needle) {
                return Err(format!(
                    "layer change note summary must say locales can translate ({needle:?}, issue #2866)"
                ));
            }
        }
        Ok(())
    }

    #[test]
    fn the_layer_change_note_links_issues_2182_and_2866() -> Result<(), String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let path = find_changeset_file(&root, LAYER_CHANGE_NOTE_SLUG)?;
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        let c = parse(LAYER_CHANGE_NOTE_SLUG, &text)
            .map_err(|e| format!("parse layer change note: {e}"))?;
        if c.issues != [2182, 2866] {
            return Err(format!(
                "layer change note must link issues 2182 and 2866, not {:?}",
                c.issues
            ));
        }
        Ok(())
    }

    const ISSUE_1330_TOOLTIP_DOC_SLUG: &str = "cur-issue-1330";
    const ISSUE_1330_TOOLTIP_DOC_SUMMARY: &str = "Tooltip doc examples must name catalog keys that exist in en.json and appear as t!(...) in the UI.";

    #[test]
    fn cur_issue_1330_tooltip_doc_changeset_summary_and_newline() -> Result<(), String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let path = find_changeset_file(&root, ISSUE_1330_TOOLTIP_DOC_SLUG)?;
        let bytes = std::fs::read(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        if !bytes.ends_with(b"\n") {
            return Err(format!(
                "{} must end with one newline (issue #2040)",
                path.display()
            ));
        }
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        let c = parse(ISSUE_1330_TOOLTIP_DOC_SLUG, &text)
            .map_err(|e| format!("parse tooltip doc changeset: {e}"))?;
        if c.summary != ISSUE_1330_TOOLTIP_DOC_SUMMARY {
            return Err(format!(
                "expected summary {ISSUE_1330_TOOLTIP_DOC_SUMMARY:?}, got {:?} (issue #2040)",
                c.summary
            ));
        }
        Ok(())
    }

    #[test]
    fn library_tab_changeset_keeps_its_original_summary() -> Result<(), String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let path = find_changeset_file(&root, LIBRARY_TAB_SLUG)?;
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        let c = parse(LIBRARY_TAB_SLUG, &text)
            .map_err(|e| format!("parse library tab changeset: {e}"))?;
        if c.summary != LIBRARY_TAB_SUMMARY {
            return Err(format!(
                "expected summary {LIBRARY_TAB_SUMMARY:?}, got {:?}",
                c.summary
            ));
        }
        if c.issues != [1799] {
            return Err(format!(
                "library tab changeset must stay on issue 1799, not {:?}",
                c.issues
            ));
        }
        for needle in [
            "Preferences",
            "regains",
            "replacing",
            "shared sources table",
        ] {
            if c.summary.contains(needle) {
                return Err(format!(
                    "library tab summary must not mention {needle:?} (issue #319 has its own note)"
                ));
            }
        }
        Ok(())
    }

    const MAIN_GUIDE_REFRESH_SLUG: &str = "cur-fix-main-52618517694";
    const MAIN_GUIDE_REFRESH_SUMMARY: &str = "Command and checks references cover interface rule profiles, assumptions, mounting hardware, layer connections, and fabrication limit parameters.";

    const PLUGIN_EXPORT_SLUG: &str = "cur-issue-1181";
    const PLUGIN_EXPORT_TOOLTIP_SLUG: &str = "cur-issue-2715";
    const REDUCED_MOTION_TEST_SLUG: &str = "cur-issue-1295";

    #[test]
    fn cur_issue_1295_reduced_motion_changeset_is_test_only() -> Result<(), String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let path = find_changeset_file(&root, REDUCED_MOTION_TEST_SLUG)?;
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        let c = parse(REDUCED_MOTION_TEST_SLUG, &text)
            .map_err(|e| format!("parse reduced motion test changeset: {e}"))?;
        if c.kind != "test" {
            return Err(format!(
                "reduced motion tour changeset must be type test, not {:?} (issue #1973)",
                c.kind
            ));
        }
        if c.user_visible {
            return Err(
                "reduced motion tour changeset must keep user_visible false (issue #1973)".into(),
            );
        }
        if c.issues != [1295] {
            return Err(format!(
                "reduced motion changeset must stay on issue 1295, not {:?}",
                c.issues
            ));
        }
        Ok(())
    }

    const PACKAGE_GERBER_DATE_SLUG: &str = "cur-issue-1968";
    const PACKAGE_GERBER_DATE_CHANGESET: &str = ".changes/cur-issue-1968.md";
    const PACKAGE_GERBER_DATE_SUMMARY: &str = "Fabrication package Gerber files use a fixed creation date; stencil paste Gerbers still carry the export time.";
    const PACKAGE_GERBER_DATE_NA_DOCS: &str =
        "behaviour already shipped; this pull request only corrects the release note";

    fn package_gerber_date_summary_mentions_gerbers(summary: &str) -> Result<(), String> {
        if !summary.to_ascii_lowercase().contains("gerber") {
            return Err(
                "package Gerber date summary must mention Gerber outputs (issue #1968)".into(),
            );
        }
        Ok(())
    }

    fn package_gerber_date_summary_clause_segments(summary: &str) -> (Option<&str>, Option<&str>) {
        let mut package_clause: Option<&str> = None;
        let mut paste_clause: Option<&str> = None;
        for segment in summary.split(';').map(str::trim).filter(|s| !s.is_empty()) {
            let lower = segment.to_ascii_lowercase();
            if lower.contains("paste") || lower.contains("stencil") {
                paste_clause = Some(segment);
            } else if lower.contains("gerber") {
                package_clause = Some(segment);
            }
        }
        (package_clause, paste_clause)
    }

    fn package_gerber_date_summary_clause_negates_fixed_creation(lower: &str) -> bool {
        if lower.contains("no longer") {
            return true;
        }
        if lower.contains("not use") && lower.contains("fixed") {
            return true;
        }
        if lower.contains("do not") && (lower.contains("fixed") || lower.contains("pinned")) {
            return true;
        }
        lower.contains("without")
            && (lower.contains("fixed") || lower.contains("pinned") || lower.contains("creation"))
    }

    fn package_gerber_date_summary_states_fixed_creation_date(summary: &str) -> Result<(), String> {
        let (package_clause, _) = package_gerber_date_summary_clause_segments(summary);
        let Some(clause) = package_clause else {
            return Err(
                "package Gerber date summary must state fabrication package Gerbers use a fixed date (issue #1968)".into(),
            );
        };
        let lower = clause.to_ascii_lowercase();
        if package_gerber_date_summary_clause_negates_fixed_creation(&lower) {
            return Err(
                "package Gerber date summary must state fabrication package Gerbers use a fixed date (issue #1968)".into(),
            );
        }
        let pinned_or_fixed = lower.contains("fixed") || lower.contains("pinned");
        let states_date = lower.contains("date") || lower.contains("creation");
        if !pinned_or_fixed || !states_date {
            return Err(
                "package Gerber date summary must state fabrication package Gerbers use a fixed date (issue #1968)".into(),
            );
        }
        Ok(())
    }

    fn package_gerber_date_summary_states_paste_export_time(summary: &str) -> Result<(), String> {
        let (_, paste_clause) = package_gerber_date_summary_clause_segments(summary);
        let Some(clause) = paste_clause else {
            return Err(
                "package Gerber date summary must note stencil paste Gerbers keep the export time (issue #1968)".into(),
            );
        };
        let lower = clause.to_ascii_lowercase();
        let paste = lower.contains("paste") || lower.contains("stencil");
        let export = lower.contains("export") || lower.contains("time");
        if !paste || !export {
            return Err(
                "package Gerber date summary must note stencil paste Gerbers keep the export time (issue #1968)".into(),
            );
        }
        Ok(())
    }

    fn package_gerber_date_changeset_summary_ok(summary: &str) -> Result<(), String> {
        package_gerber_date_summary_mentions_gerbers(summary)?;
        package_gerber_date_summary_states_fixed_creation_date(summary)?;
        package_gerber_date_summary_states_paste_export_time(summary)?;
        Ok(())
    }

    #[test]
    fn change_note_sets_user_visible_true() -> Result<(), String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let path = find_changeset_file(&root, PACKAGE_GERBER_DATE_SLUG)?;
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        let c = parse(PACKAGE_GERBER_DATE_SLUG, &text)
            .map_err(|e| format!("parse package Gerber date changeset: {e}"))?;
        if !c.user_visible {
            return Err("package Gerber date changeset must be user_visible (issue #3560)".into());
        }
        if c.issues != [1968] {
            return Err(format!(
                "package Gerber date changeset must list issue 1968, not {:?} (issue #3560)",
                c.issues
            ));
        }
        Ok(())
    }

    #[test]
    fn docs_field_meets_user_visible_rules() -> Result<(), String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let path = find_changeset_file(&root, PACKAGE_GERBER_DATE_SLUG)?;
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        let c = parse(PACKAGE_GERBER_DATE_SLUG, &text)
            .map_err(|e| format!("parse package Gerber date changeset: {e}"))?;
        if c.docs_reason.as_deref() != Some(PACKAGE_GERBER_DATE_NA_DOCS) {
            return Err(format!(
                "package Gerber date docs must be n/a with {PACKAGE_GERBER_DATE_NA_DOCS:?}, got {:?} (issue #3560)",
                c.docs_reason
            ));
        }
        if !text.contains(PACKAGE_GERBER_DATE_NA_DOCS) {
            return Err(format!(
                "changeset at {} must keep {PACKAGE_GERBER_DATE_NA_DOCS:?} (issue #3560)",
                path.display()
            ));
        }
        Ok(())
    }

    #[test]
    fn changeset_check_accepts_cur_issue_1968() -> Result<(), String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let path = find_changeset_file(&root, PACKAGE_GERBER_DATE_SLUG)?;
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        let pr = files(&[PACKAGE_GERBER_DATE_CHANGESET]);
        let read = |p: &str| (p == PACKAGE_GERBER_DATE_CHANGESET).then(|| text.clone());
        check(&pr, &[], &read)
            .map_err(|e| format!("{PACKAGE_GERBER_DATE_CHANGESET} should pass check: {e}"))?;
        Ok(())
    }

    #[test]
    fn released_changelog_still_states_fixed_package_date() -> Result<(), String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let path = find_changeset_file(&root, PACKAGE_GERBER_DATE_SLUG)?;
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        let c = parse(PACKAGE_GERBER_DATE_SLUG, &text)
            .map_err(|e| format!("parse package Gerber date changeset: {e}"))?;
        if c.summary != PACKAGE_GERBER_DATE_SUMMARY {
            return Err(format!(
                "expected summary {PACKAGE_GERBER_DATE_SUMMARY:?}, got {:?} (issue #3560)",
                c.summary
            ));
        }
        let lower = c.summary.to_ascii_lowercase();
        if !lower.contains("fixed") || !lower.contains("creation date") {
            return Err(
                "package Gerber date note must still describe the fixed creation date users see (issue #3560)".into(),
            );
        }
        let changelog = root.join("CHANGELOG.md");
        if changelog.is_file() {
            let body = std::fs::read_to_string(&changelog)
                .map_err(|e| format!("read {}: {e}", changelog.display()))?;
            if path.components().any(|c| c.as_os_str() == "released")
                && !body.to_ascii_lowercase().contains("fixed creation date")
            {
                return Err(
                    "released package Gerber date change must appear in CHANGELOG.md (issue #3560)"
                        .into(),
                );
            }
        }
        Ok(())
    }

    #[test]
    fn cur_issue_1968_changeset_states_package_gerbers_carry_a_fixed_date() -> Result<(), String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let path = find_changeset_file(&root, PACKAGE_GERBER_DATE_SLUG)?;
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        let c = parse(PACKAGE_GERBER_DATE_SLUG, &text)
            .map_err(|e| format!("parse package Gerber date changeset: {e}"))?;
        package_gerber_date_changeset_summary_ok(&c.summary)?;
        if c.issues != [1968] {
            return Err(format!(
                "package Gerber date changeset must list issue 1968, not {:?}",
                c.issues
            ));
        }
        Ok(())
    }

    #[test]
    fn package_gerber_reworded_summary_still_passes_meaning_checks() -> Result<(), String> {
        package_gerber_date_changeset_summary_ok(
            "Fabrication package Gerber outputs keep one pinned creation date; stencil paste layers still show when they were exported.",
        )?;
        package_gerber_date_changeset_summary_ok(
            "Fabrication package Gerber files use a fixed date; stencil paste Gerbers still carry the export time.",
        )
    }

    #[test]
    fn package_gerber_summary_without_fixed_creation_date_fails() -> Result<(), String> {
        let bad = "Fabrication package Gerber files follow export time; stencil paste Gerbers still carry the export time.";
        if package_gerber_date_summary_states_fixed_creation_date(bad).is_ok() {
            return Err(
                "summary without fixed creation date should fail the fixed-date check".into(),
            );
        }
        Ok(())
    }

    #[test]
    fn package_gerber_date_summary_checks_fail_independently() -> Result<(), String> {
        let no_gerber =
            "Stencil paste layers still carry the export time with a fixed creation stamp.";
        if package_gerber_date_summary_mentions_gerbers(no_gerber).is_ok() {
            return Err("summary without Gerber should fail the Gerber mention check".into());
        }
        let no_fixed = "Fabrication package Gerber files follow export time; stencil paste Gerbers still carry the export time.";
        if package_gerber_date_summary_states_fixed_creation_date(no_fixed).is_ok() {
            return Err("summary without fixed creation should fail the fixed-date check".into());
        }
        let no_paste = "Fabrication package Gerber files use a fixed creation date.";
        if package_gerber_date_summary_states_paste_export_time(no_paste).is_ok() {
            return Err("summary without paste export time should fail the paste check".into());
        }
        Ok(())
    }

    #[test]
    fn negated_fixed_creation_date_summary_fails_combined_check() -> Result<(), String> {
        let bad = "Fabrication package Gerber files no longer use a fixed creation date; stencil paste Gerbers still carry the export time.";
        if package_gerber_date_changeset_summary_ok(bad).is_ok() {
            return Err(
                "negated fixed creation date summary should fail the combined meaning check".into(),
            );
        }
        Ok(())
    }

    #[test]
    fn swapped_package_and_stencil_paste_summary_fails_combined_check() -> Result<(), String> {
        let bad = "Fabrication package Gerber files still carry the export time; stencil paste Gerbers use a fixed creation date.";
        if package_gerber_date_changeset_summary_ok(bad).is_ok() {
            return Err(
                "swapped package and stencil paste summary should fail the combined meaning check"
                    .into(),
            );
        }
        Ok(())
    }

    #[test]
    fn current_package_gerber_date_change_note_still_passes_combined_check() -> Result<(), String> {
        package_gerber_date_changeset_summary_ok(
            "Fabrication package Gerber files use a fixed creation date; stencil paste Gerbers still carry the export time.",
        )
    }

    #[test]
    fn cur_issue_1181_plugin_export_changeset_is_feature() -> Result<(), String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let path = find_changeset_file(&root, PLUGIN_EXPORT_SLUG)?;
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        let c = parse(PLUGIN_EXPORT_SLUG, &text)
            .map_err(|e| format!("parse plugin export changeset: {e}"))?;
        if c.kind != "feature" {
            return Err(format!(
                "plugin export templates changeset must be type feature, not {:?} (issue #1932)",
                c.kind
            ));
        }
        if c.issues != [1181] {
            return Err(format!(
                "plugin export changeset must stay on issue 1181, not {:?}",
                c.issues
            ));
        }
        Ok(())
    }

    #[test]
    fn plugin_export_tooltip_change_note_has_area_ui() -> Result<(), String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let path = find_changeset_file(&root, PLUGIN_EXPORT_TOOLTIP_SLUG)?;
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        let c = parse(PLUGIN_EXPORT_TOOLTIP_SLUG, &text)
            .map_err(|e| format!("parse plugin export tooltip changeset: {e}"))?;
        if c.area != "ui" {
            return Err(format!(
                "plugin export tooltip changeset must use area ui, not {:?} (issue #3111)",
                c.area
            ));
        }
        if c.issues != [2715] {
            return Err(format!(
                "plugin export tooltip changeset must stay on issue 2715, not {:?}",
                c.issues
            ));
        }
        Ok(())
    }

    const PIC_R2_SLUG: &str = "cur-issue-992-r2";
    const PIC_FEATURE_SLUG: &str = "cur-issue-992";
    const PIC_R2_CHANGESET: &str = ".changes/cur-issue-992-r2.md";
    const PIC_FEATURE_DOC_PATHS: &str = "[crates/library/data/parts/SCHEMA.md, crates/library/src/builtin_part/mod.rs, crates/ui-egui/src/library_dock_part.rs]";

    fn with_frontmatter_field(text: &str, key: &str, value: &str) -> String {
        let prefix = format!("{key}:");
        text.lines()
            .map(|line| {
                if line.starts_with(&prefix) {
                    format!("{key}: {value}")
                } else {
                    line.to_string()
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn read_pic_r2_and_feature_changesets() -> Result<(String, Changeset, Changeset), String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let r2_path = find_changeset_file(&root, PIC_R2_SLUG)?;
        let feature_path = find_changeset_file(&root, PIC_FEATURE_SLUG)?;
        let r2_text = std::fs::read_to_string(&r2_path)
            .map_err(|e| format!("read {}: {e}", r2_path.display()))?;
        let feature_text = std::fs::read_to_string(&feature_path)
            .map_err(|e| format!("read {}: {e}", feature_path.display()))?;
        let r2 = parse(PIC_R2_SLUG, &r2_text)
            .map_err(|e| format!("parse {PIC_R2_SLUG} changeset: {e}"))?;
        let feature = parse(PIC_FEATURE_SLUG, &feature_text)
            .map_err(|e| format!("parse {PIC_FEATURE_SLUG} changeset: {e}"))?;
        Ok((r2_text, r2, feature))
    }

    fn pic_r2_changeset_must_be_test_note(
        r2: &Changeset,
        feature: &Changeset,
    ) -> Result<(), String> {
        if r2.summary == feature.summary {
            return Err(
                "cur-issue-992-r2 must not repeat cur-issue-992 summary (issue #2105)".into(),
            );
        }
        if r2.kind != "test" {
            return Err(format!(
                "cur-issue-992-r2 must be type test, not {:?} (issue #2105)",
                r2.kind
            ));
        }
        if r2.user_visible {
            return Err("cur-issue-992-r2 must keep user_visible false (issue #2105)".into());
        }
        if !r2.docs.is_empty() || r2.docs_reason.is_none() {
            return Err(
                "cur-issue-992-r2 must use docs n/a with a reason, not a file list (issue #2105)"
                    .into(),
            );
        }
        Ok(())
    }

    fn pic_r2_check_passes_for_text(r2_text: &str) -> Result<(), String> {
        let pr = files(&[
            PIC_R2_CHANGESET,
            "crates/library/tests/builtin_part_pic.rs",
            "crates/ui-egui/src/library_dock_part.rs",
        ]);
        let good = r2_text.to_string();
        let read_good = move |p: &str| (p == PIC_R2_CHANGESET).then(|| good.clone());
        check(&pr, &[], &read_good)
    }

    #[test]
    fn cur_issue_992_r2_changeset_is_a_test_note_not_a_second_pic_feature() -> Result<(), String> {
        let (r2_text, r2, feature) = read_pic_r2_and_feature_changesets()?;
        pic_r2_changeset_must_be_test_note(&r2, &feature)?;
        pic_r2_check_passes_for_text(&r2_text)
            .map_err(|e| format!("on-disk {PIC_R2_CHANGESET} should pass check: {e}"))?;
        Ok(())
    }

    #[test]
    fn cur_issue_992_r2_fails_when_type_is_not_test() -> Result<(), String> {
        let (r2_text, _, feature) = read_pic_r2_and_feature_changesets()?;
        let bad = with_frontmatter_field(&r2_text, "type", "chore");
        let r2 = parse(PIC_R2_SLUG, &bad).map_err(|e| format!("parse mutated changeset: {e}"))?;
        if pic_r2_changeset_must_be_test_note(&r2, &feature).is_ok() {
            return Err("type chore should fail pic r2 structural rules".into());
        }
        Ok(())
    }

    #[test]
    fn cur_issue_992_r2_fails_when_user_visible_is_true() -> Result<(), String> {
        let (r2_text, _, feature) = read_pic_r2_and_feature_changesets()?;
        let bad = with_frontmatter_field(&r2_text, "user_visible", "true");
        let r2 = parse(PIC_R2_SLUG, &bad).map_err(|e| format!("parse mutated changeset: {e}"))?;
        if pic_r2_changeset_must_be_test_note(&r2, &feature).is_ok() {
            return Err("user_visible true should fail pic r2 structural rules".into());
        }
        Ok(())
    }

    #[test]
    fn cur_issue_992_r2_fails_when_summary_repeats_cur_issue_992() -> Result<(), String> {
        let (r2_text, _, feature) = read_pic_r2_and_feature_changesets()?;
        let bad = with_frontmatter_field(&r2_text, "summary", &feature.summary);
        let r2 = parse(PIC_R2_SLUG, &bad).map_err(|e| format!("parse mutated changeset: {e}"))?;
        if pic_r2_changeset_must_be_test_note(&r2, &feature).is_ok() {
            return Err("duplicate feature summary should fail pic r2 structural rules".into());
        }
        Ok(())
    }

    #[test]
    fn cur_issue_992_r2_fails_when_docs_lists_files_not_in_simulated_file_list()
    -> Result<(), String> {
        let (r2_text, r2, feature) = read_pic_r2_and_feature_changesets()?;
        pic_r2_changeset_must_be_test_note(&r2, &feature)?;
        let stale = with_frontmatter_field(&r2_text, "docs", PIC_FEATURE_DOC_PATHS);
        if pic_r2_check_passes_for_text(&stale).is_ok() {
            return Err(format!(
                "restored feature docs list on {PIC_R2_CHANGESET} should fail check (issue #2105)"
            ));
        }
        Ok(())
    }

    #[test]
    fn cur_issue_1781_main_guide_refresh_changeset_lists_both_reference_docs() -> Result<(), String>
    {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let path = find_changeset_file(&root, MAIN_GUIDE_REFRESH_SLUG)?;
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        let c = parse(MAIN_GUIDE_REFRESH_SLUG, &text)
            .map_err(|e| format!("parse main guide refresh changeset: {e}"))?;
        let cmds = "docs/guide/en/reference/commands.md";
        let checks = "docs/guide/en/reference/checks.md";
        if c.docs != vec![cmds.to_string(), checks.to_string()] {
            return Err(format!(
                "expected docs [{cmds}, {checks}], got {:?}",
                c.docs
            ));
        }
        if c.summary != MAIN_GUIDE_REFRESH_SUMMARY {
            return Err(format!(
                "expected summary {MAIN_GUIDE_REFRESH_SUMMARY:?}, got {:?}",
                c.summary
            ));
        }
        if c.summary.to_ascii_lowercase().contains("again") {
            return Err("main guide refresh summary must not say again (issue #1781)".into());
        }
        Ok(())
    }

    const CUR_ISSUE_2024_SLUG: &str = "cur-issue-2024";
    const CUR_ISSUE_2024_SUMMARY: &str = "After upgrade, part search reaches a distributor with a stored key even when the online switch was off before.";

    const CUR_ISSUE_1833_SLUG: &str = "cur-issue-1833";
    const CUR_ISSUE_1833_SUMMARY: &str =
        "Built-in library rows no longer claim Active lifecycle without a cited part field.";
    const CUR_ISSUE_1833_NA_DOCS: &str =
        "docs: n/a: listing field only, no user-facing copy change";

    const CUR_ISSUE_2574_SLUG: &str = "cur-issue-2574";
    const CUR_ISSUE_2574_CHANGESET: &str = ".changes/cur-issue-2574.md";

    #[test]
    fn user_visible_is_true_in_cur_issue_1833() -> Result<(), String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let path = find_changeset_file(&root, CUR_ISSUE_1833_SLUG)?;
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        let c = parse(CUR_ISSUE_1833_SLUG, &text)
            .map_err(|e| format!("parse issue 1833 changeset: {e}"))?;
        if !c.user_visible {
            return Err(
                "issue 1833 changeset must be user_visible for release notes (issue #2574)".into(),
            );
        }
        if c.summary != CUR_ISSUE_1833_SUMMARY {
            return Err(format!(
                "expected summary {CUR_ISSUE_1833_SUMMARY:?}, got {:?} (issue #2574)",
                c.summary
            ));
        }
        Ok(())
    }

    #[test]
    fn summary_and_docs_still_pass_change_file_checks() -> Result<(), String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let path = find_changeset_file(&root, CUR_ISSUE_1833_SLUG)?;
        let text_1833 =
            std::fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        if !text_1833.contains(CUR_ISSUE_1833_NA_DOCS) {
            return Err(format!(
                "changeset at {} must keep {CUR_ISSUE_1833_NA_DOCS:?} (issue #2574)",
                path.display()
            ));
        }
        parse(CUR_ISSUE_1833_SLUG, &text_1833)
            .map_err(|e| format!("parse issue 1833 changeset: {e}"))?;
        let path_2574 = find_changeset_file(&root, CUR_ISSUE_2574_SLUG)?;
        let text_2574 = std::fs::read_to_string(&path_2574)
            .map_err(|e| format!("read {}: {e}", path_2574.display()))?;
        let pr = files(&[CUR_ISSUE_2574_CHANGESET, "xtask/src/changeset.rs"]);
        let read_2574 = |p: &str| (p == CUR_ISSUE_2574_CHANGESET).then(|| text_2574.clone());
        check(&pr, &[], &read_2574)
            .map_err(|e| format!("issue 2574 changeset should pass check: {e}"))?;
        Ok(())
    }

    const CUR_ISSUE_2032_SLUG: &str = "cur-issue-2032";
    const CUR_ISSUE_2032_SUMMARY: &str =
        "The keyboard cursor cut-out story checks the cursor stays off until K is pressed.";

    #[test]
    fn change_note_summary_states_cursor_stays_off_until_k() -> Result<(), String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let path = find_changeset_file(&root, CUR_ISSUE_2032_SLUG)?;
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        let c = parse(CUR_ISSUE_2032_SLUG, &text)
            .map_err(|e| format!("parse issue 2032 changeset: {e}"))?;
        if c.summary != CUR_ISSUE_2032_SUMMARY {
            return Err(format!(
                "expected summary {CUR_ISSUE_2032_SUMMARY:?}, got {:?} (issue #3373)",
                c.summary
            ));
        }
        let lower = c.summary.to_ascii_lowercase();
        for needle in ["stays off", "until k"] {
            if !lower.contains(needle) {
                return Err(format!(
                    "issue 2032 summary must say the cursor stays off until K ({needle:?}, issue #3373)"
                ));
            }
        }
        Ok(())
    }

    #[test]
    fn change_note_does_not_describe_side_pick_as_new() -> Result<(), String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let path = find_changeset_file(&root, CUR_ISSUE_2032_SLUG)?;
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        let c = parse(CUR_ISSUE_2032_SLUG, &text)
            .map_err(|e| format!("parse issue 2032 changeset: {e}"))?;
        let lower = c.summary.to_ascii_lowercase();
        for needle in ["before arrow keys", "side pick before"] {
            if lower.contains(needle) {
                return Err(format!(
                    "issue 2032 summary must not describe side pick before arrows as the change ({needle:?}, issue #3373)"
                ));
            }
        }
        Ok(())
    }

    #[test]
    fn cur_issue_2024_changeset_notes_distributor_search_after_upgrade() -> Result<(), String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let path = find_changeset_file(&root, CUR_ISSUE_2024_SLUG)?;
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        let c = parse(CUR_ISSUE_2024_SLUG, &text)
            .map_err(|e| format!("parse issue 2024 changeset: {e}"))?;
        if !c.user_visible {
            return Err("issue 2024 changeset must be user_visible for release notes".into());
        }
        if c.issues != [2024] {
            return Err(format!(
                "issue 2024 changeset must list issue 2024, not {:?}",
                c.issues
            ));
        }
        if c.summary != CUR_ISSUE_2024_SUMMARY {
            return Err(format!(
                "expected summary {CUR_ISSUE_2024_SUMMARY:?}, got {:?}",
                c.summary
            ));
        }
        let pr = files(&[".changes/cur-issue-2024.md", "xtask/src/changeset.rs"]);
        let read = |p: &str| (p == ".changes/cur-issue-2024.md").then(|| text.clone());
        check(&pr, &[], &read)
            .map_err(|e| format!("issue 2024 changeset should pass check: {e}"))?;
        Ok(())
    }

    const CUR_ISSUE_1385_SLUG: &str = "cur-issue-1385";
    const CUR_ISSUE_1385_CHANGESET: &str = ".changes/cur-issue-1385.md";
    const CUR_ISSUE_1385_NA_DOCS: &str =
        "internal overlap lookup optimization with no separate doc update";
    const CUR_ISSUE_1385_SUMMARY: &str =
        "Placed label overlap checks query only nearby spatial grid buckets like pad checks.";

    #[test]
    fn a_newcomer_marks_internal_label_lookup_not_user_visible() -> Result<(), String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let path = find_changeset_file(&root, CUR_ISSUE_1385_SLUG)?;
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        let c = parse(CUR_ISSUE_1385_SLUG, &text)
            .map_err(|e| format!("parse issue 1385 changeset: {e}"))?;
        if c.user_visible {
            return Err("issue 1385 changeset must keep user_visible false (issue #2477)".into());
        }
        let lower = c.summary.to_ascii_lowercase();
        if !lower.contains("grid bucket") {
            return Err(
                "issue 1385 summary must describe nearby grid buckets (issue #2477)".into(),
            );
        }
        Ok(())
    }

    #[test]
    fn a_newcomer_uses_refactor_type_when_users_cannot_notice() -> Result<(), String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let path = find_changeset_file(&root, CUR_ISSUE_1385_SLUG)?;
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        let c = parse(CUR_ISSUE_1385_SLUG, &text)
            .map_err(|e| format!("parse issue 1385 changeset: {e}"))?;
        if c.kind != "refactor" {
            return Err(format!(
                "issue 1385 changeset must be type refactor, not {:?} (issue #2477)",
                c.kind
            ));
        }
        if c.issues != [1385] {
            return Err(format!(
                "issue 1385 changeset must list issue 1385, not {:?}",
                c.issues
            ));
        }
        if c.summary != CUR_ISSUE_1385_SUMMARY {
            return Err(format!(
                "expected summary {CUR_ISSUE_1385_SUMMARY:?}, got {:?} (issue #2477)",
                c.summary
            ));
        }
        Ok(())
    }

    #[test]
    fn a_newcomer_keeps_docs_valid_per_changes_readme() -> Result<(), String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let path = find_changeset_file(&root, CUR_ISSUE_1385_SLUG)?;
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        let c = parse(CUR_ISSUE_1385_SLUG, &text)
            .map_err(|e| format!("parse issue 1385 changeset: {e}"))?;
        if c.docs_reason.as_deref() != Some(CUR_ISSUE_1385_NA_DOCS) {
            return Err(format!(
                "issue 1385 docs must be n/a with {CUR_ISSUE_1385_NA_DOCS:?}, got {:?} (issue #2477)",
                c.docs_reason
            ));
        }
        if !text.contains(CUR_ISSUE_1385_NA_DOCS) {
            return Err(format!(
                "changeset at {} must keep {CUR_ISSUE_1385_NA_DOCS:?} (issue #2477)",
                path.display()
            ));
        }
        let pr = files(&[CUR_ISSUE_1385_CHANGESET]);
        let read = |p: &str| (p == CUR_ISSUE_1385_CHANGESET).then(|| text.clone());
        check(&pr, &[], &read)
            .map_err(|e| format!("on-disk {CUR_ISSUE_1385_CHANGESET} should pass check: {e}"))?;
        Ok(())
    }

    const CUR_ISSUE_1381_SLUG: &str = "cur-issue-1381";
    const CUR_ISSUE_1381_CHANGESET: &str = ".changes/cur-issue-1381.md";
    const CUR_ISSUE_1381_SUMMARY: &str = "Library card tooltips no longer show while the pointer is over the star, open, add, or place buttons.";
    const CUR_ISSUE_1381_NA_DOCS: &str =
        "behaviour already shipped; this pull request only corrects the release note";

    #[test]
    fn change_note_is_marked_user_visible() -> Result<(), String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let path = find_changeset_file(&root, CUR_ISSUE_1381_SLUG)?;
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        let c = parse(CUR_ISSUE_1381_SLUG, &text)
            .map_err(|e| format!("parse issue 1381 changeset: {e}"))?;
        if !c.user_visible {
            return Err("issue 1381 changeset must be user_visible (issue #2603)".into());
        }
        if c.issues != [1381] {
            return Err(format!(
                "issue 1381 changeset must list issue 1381, not {:?} (issue #2603)",
                c.issues
            ));
        }
        Ok(())
    }

    #[test]
    fn summary_says_tooltip_hidden_over_card_icon_buttons() -> Result<(), String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let path = find_changeset_file(&root, CUR_ISSUE_1381_SLUG)?;
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        let c = parse(CUR_ISSUE_1381_SLUG, &text)
            .map_err(|e| format!("parse issue 1381 changeset: {e}"))?;
        if c.summary != CUR_ISSUE_1381_SUMMARY {
            return Err(format!(
                "expected summary {CUR_ISSUE_1381_SUMMARY:?}, got {:?} (issue #2603)",
                c.summary
            ));
        }
        let lower = c.summary.to_ascii_lowercase();
        for needle in ["tooltip", "star", "open", "add", "place"] {
            if !lower.contains(needle) {
                return Err(format!(
                    "issue 1381 summary must mention card icon tooltip behaviour ({needle:?}, issue #2603)"
                ));
            }
        }
        Ok(())
    }

    #[test]
    fn change_note_checks_pass() -> Result<(), String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let path = find_changeset_file(&root, CUR_ISSUE_1381_SLUG)?;
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        let c = parse(CUR_ISSUE_1381_SLUG, &text)
            .map_err(|e| format!("parse issue 1381 changeset: {e}"))?;
        if c.docs_reason.as_deref() != Some(CUR_ISSUE_1381_NA_DOCS) {
            return Err(format!(
                "issue 1381 docs must be n/a with {CUR_ISSUE_1381_NA_DOCS:?}, got {:?} (issue #2603)",
                c.docs_reason
            ));
        }
        let pr = files(&[CUR_ISSUE_1381_CHANGESET, "xtask/src/changeset.rs"]);
        let read = |p: &str| {
            if p == CUR_ISSUE_1381_CHANGESET {
                Some(text.clone())
            } else {
                None
            }
        };
        check(&pr, &[], &read)
            .map_err(|e| format!("issue 1381 changeset should pass check: {e}"))?;
        Ok(())
    }

    const CUR_ISSUE_3255_SLUG: &str = "cur-issue-3255";
    const CUR_ISSUE_3255_CHANGESET: &str = ".changes/cur-issue-3255.md";
    const CUR_ISSUE_3255_NA_DOCS: &str = "behaviour fix in part draft JSON selection only";

    const CUR_ISSUE_3562_SLUG: &str = "cur-issue-3562";
    const CUR_ISSUE_3562_CHANGESET: &str = ".changes/cur-issue-3562.md";

    #[test]
    fn cur_issue_3255_marked_user_visible() -> Result<(), String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let path = find_changeset_file(&root, CUR_ISSUE_3255_SLUG)?;
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        let c = parse(CUR_ISSUE_3255_SLUG, &text)
            .map_err(|e| format!("parse issue 3255 changeset: {e}"))?;
        if !c.user_visible {
            return Err(
                "issue 3255 changeset must be user_visible for release notes (issue #3562)".into(),
            );
        }
        if c.issues != [3255] {
            return Err(format!(
                "issue 3255 changeset must list issue 3255, not {:?} (issue #3562)",
                c.issues
            ));
        }
        Ok(())
    }

    #[test]
    fn cur_issue_3255_docs_line_still_valid() -> Result<(), String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let path = find_changeset_file(&root, CUR_ISSUE_3255_SLUG)?;
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        let c = parse(CUR_ISSUE_3255_SLUG, &text)
            .map_err(|e| format!("parse issue 3255 changeset: {e}"))?;
        if c.docs_reason.as_deref() != Some(CUR_ISSUE_3255_NA_DOCS) {
            return Err(format!(
                "issue 3255 docs must be n/a with {CUR_ISSUE_3255_NA_DOCS:?}, got {:?} (issue #3562)",
                c.docs_reason
            ));
        }
        if !text.contains(CUR_ISSUE_3255_NA_DOCS) {
            return Err(format!(
                "changeset at {} must keep {CUR_ISSUE_3255_NA_DOCS:?} (issue #3562)",
                path.display()
            ));
        }
        let pr = files(&[CUR_ISSUE_3255_CHANGESET]);
        let read = |p: &str| (p == CUR_ISSUE_3255_CHANGESET).then(|| text.clone());
        check(&pr, &[], &read)
            .map_err(|e| format!("issue 3255 changeset should pass check: {e}"))?;
        Ok(())
    }

    #[test]
    fn cur_issue_3562_change_note_checks_pass() -> Result<(), String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let path = find_changeset_file(&root, CUR_ISSUE_3562_SLUG)?;
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        parse(CUR_ISSUE_3562_SLUG, &text)
            .map_err(|e| format!("parse issue 3562 changeset: {e}"))?;
        let pr = files(&[CUR_ISSUE_3562_CHANGESET, "xtask/src/changeset.rs"]);
        let read = |p: &str| (p == CUR_ISSUE_3562_CHANGESET).then(|| text.clone());
        check(&pr, &[], &read)
            .map_err(|e| format!("issue 3562 changeset should pass check: {e}"))?;
        Ok(())
    }

    const CUR_ISSUE_1891_SLUG: &str = "cur-issue-1891";
    const CUR_ISSUE_1891_SUMMARY: &str = "DC simulation docs and the topology check now document parallel and self connected inductor refusals that were already enforced.";

    fn load_cur_issue_1891_changeset(root: &Path) -> Result<Changeset, String> {
        let path = find_changeset_file(root, CUR_ISSUE_1891_SLUG)?;
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        parse(CUR_ISSUE_1891_SLUG, &text).map_err(|e| format!("parse issue 1891 changeset: {e}"))
    }

    #[test]
    fn change_summary_says_inductor_refusals_are_documented() -> Result<(), String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let c = load_cur_issue_1891_changeset(&root)?;
        if c.summary != CUR_ISSUE_1891_SUMMARY {
            return Err(format!(
                "expected summary {CUR_ISSUE_1891_SUMMARY:?}, got {:?} (issue #3597)",
                c.summary
            ));
        }
        let lower = c.summary.to_ascii_lowercase();
        for needle in ["document", "parallel", "self connected"] {
            if !lower.contains(needle) {
                return Err(format!(
                    "issue 1891 summary must say inductor refusals are documented ({needle:?}, issue #3597)"
                ));
            }
        }
        Ok(())
    }

    #[test]
    fn change_summary_does_not_suggest_topology_check_changed() -> Result<(), String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let c = load_cur_issue_1891_changeset(&root)?;
        let lower = c.summary.to_ascii_lowercase();
        for forbidden in ["now refuse", "newly", "added to the"] {
            if lower.contains(forbidden) {
                return Err(format!(
                    "issue 1891 summary must not imply the topology check changed ({forbidden:?}, issue #3597)"
                ));
            }
        }
        if !lower.contains("already enforced") {
            return Err(
                "issue 1891 summary must say refusal behavior was already enforced (issue #3597)"
                    .into(),
            );
        }
        Ok(())
    }

    const CUR_ISSUE_3492_SLUG: &str = "cur-issue-3492";
    const CUR_ISSUE_3492_CHANGESET: &str = ".changes/cur-issue-3492.md";

    const CUR_ISSUE_3760_SLUG: &str = "cur-issue-3760";
    const CUR_ISSUE_3760_CHANGESET: &str = ".changes/cur-issue-3760.md";

    fn load_cur_issue_3492_changeset(root: &Path) -> Result<Changeset, String> {
        let path = find_changeset_file(root, CUR_ISSUE_3492_SLUG)?;
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        parse(CUR_ISSUE_3492_SLUG, &text).map_err(|e| format!("parse issue 3492 changeset: {e}"))
    }

    #[test]
    fn change_note_says_auto_picked_pair_is_not_saved() -> Result<(), String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let c = load_cur_issue_3492_changeset(&root)?;
        let lower = c.summary.to_ascii_lowercase();
        for needle in ["auto picked", "not saved"] {
            if !lower.contains(needle) {
                return Err(format!(
                    "issue 3492 summary must say the auto picked pair is not saved ({needle:?}, issue #3760)"
                ));
            }
        }
        Ok(())
    }

    #[test]
    fn change_note_says_how_pair_can_be_stored() -> Result<(), String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let c = load_cur_issue_3492_changeset(&root)?;
        if !c.summary.contains("eye.set_settings") {
            return Err(
                "issue 3492 summary must name eye.set_settings as how to store a pair (issue #3760)"
                    .into(),
            );
        }
        Ok(())
    }

    #[test]
    fn change_note_wording_matches_eye_diagram_page_behavior() -> Result<(), String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let c = load_cur_issue_3492_changeset(&root)?;
        let lower = c.summary.to_ascii_lowercase();
        for forbidden in ["pair choice", "save only when you change"] {
            if lower.contains(forbidden) {
                return Err(format!(
                    "issue 3492 summary must not claim pair choice on the page ({forbidden:?}, issue #3760)"
                ));
            }
        }
        if !lower.contains("stored pair") {
            return Err(
                "issue 3492 summary must say bit rate keeps a stored pair id (issue #3760)".into(),
            );
        }
        Ok(())
    }

    #[test]
    fn cur_issue_3760_change_note_checks_pass() -> Result<(), String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let path = find_changeset_file(&root, CUR_ISSUE_3760_SLUG)?;
        let text_3760 =
            std::fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        parse(CUR_ISSUE_3760_SLUG, &text_3760)
            .map_err(|e| format!("parse issue 3760 changeset: {e}"))?;
        let path_3492 = find_changeset_file(&root, CUR_ISSUE_3492_SLUG)?;
        let text_3492 = std::fs::read_to_string(&path_3492)
            .map_err(|e| format!("read {}: {e}", path_3492.display()))?;
        let pr = files(&[
            CUR_ISSUE_3760_CHANGESET,
            CUR_ISSUE_3492_CHANGESET,
            "xtask/src/changeset.rs",
        ]);
        let read = |p: &str| match p {
            CUR_ISSUE_3760_CHANGESET => Some(text_3760.clone()),
            CUR_ISSUE_3492_CHANGESET => Some(text_3492.clone()),
            _ => None,
        };
        check(&pr, &[], &read)
            .map_err(|e| format!("issue 3760 changeset should pass check: {e}"))?;
        Ok(())
    }
}
