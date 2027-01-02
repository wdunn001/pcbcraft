//! User guide checks behind `cargo xtask guide-check`.
//!
//! Validates pages under `docs/guide/en/`: catalog directives, shots, prose,
//! links, the index file, generated reference pages, and the coverage ratchet in `doc-ratchet.toml`.
//!
//! # Rules
//! - Pure checks take text and maps; only `run` reads the tree unless tests pass fixtures.
//! - Failures print `guide-check: <path>: <message>` on stderr.
//!
//! # Dependencies
//! - docs/guide/en/
//! - docs/shots/catalog.toml
//! - crates/text/strings/en.json
//! - xtask/doc-ratchet.toml
//! - xtask/src/guide_reference.rs
//! - xtask/src/main.rs
//!
//! # Do not
//! - Validate e2e stories or replay sequences; that belongs to a later issue.
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const GUIDE_ROOT: &str = "docs/guide/en";
const RATCHET_FILE: &str = "xtask/doc-ratchet.toml";
const SHOT_CATALOG: &str = "docs/shots/catalog.toml";
const ENGLISH: &str = "crates/text/strings/en.json";
const MAX_WORDS: usize = 20;
/// Longest number read as a list marker, so a four-digit year at a line start stays a word.
const MAX_LIST_DIGITS: usize = 3;
const COVERAGE_KEY: &str = "unmentioned";

const SECTIONS: [&str; 4] = ["start", "howto", "reference", "concepts"];

/// One guide page on disk.
#[derive(Debug, Clone)]
pub struct Page {
    pub rel: String,
    pub kind: String,
    pub body: String,
}

/// Inputs for the pure checks; tests build this without touching the repo tree.
pub struct CheckInput<'a> {
    pub pages: &'a [Page],
    pub catalog_keys: &'a BTreeSet<String>,
    pub shot_ids: Option<&'a BTreeSet<String>>,
    pub coverage_limit: Option<u64>,
    pub exists: &'a dyn Fn(&str) -> bool,
    pub read_text: &'a dyn Fn(&str) -> Option<String>,
}

impl std::fmt::Debug for CheckInput<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CheckInput")
            .field("pages", &self.pages)
            .field("catalog_keys", &self.catalog_keys)
            .field("shot_ids", &self.shot_ids)
            .field("coverage_limit", &self.coverage_limit)
            .finish_non_exhaustive()
    }
}

/// Parsed `docs/guide/en/index.toml`: section id to ordered page file names.
pub fn parse_index(text: &str) -> Result<BTreeMap<String, Vec<String>>, String> {
    let mut section = String::new();
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (i, line) in text.lines().enumerate() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        if let Some(name) = t.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
            section = name.trim().to_string();
            out.entry(section.clone()).or_default();
            continue;
        }
        if t.starts_with("title =") {
            continue;
        }
        if let Some(rest) = t.strip_prefix("pages =") {
            let list =
                parse_toml_string_list(rest).map_err(|e| format!("index.toml:{}: {e}", i + 1))?;
            out.insert(section.clone(), list);
        }
    }
    Ok(out)
}

fn parse_toml_string_list(rest: &str) -> Result<Vec<String>, String> {
    let rest = rest.trim();
    if rest == "[]" {
        return Ok(Vec::new());
    }
    let inner = rest
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .ok_or("expected [\"a.md\", ...]")?;
    let mut pages = Vec::new();
    for part in inner.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let quoted = part
            .strip_prefix('"')
            .and_then(|s| s.strip_suffix('"'))
            .ok_or("expected quoted page names")?;
        pages.push(quoted.to_string());
    }
    Ok(pages)
}

/// Splits YAML front matter from the markdown body.
pub fn split_front_matter(text: &str) -> Result<(BTreeMap<String, String>, String), String> {
    let mut lines = text.lines();
    let first = lines.next().ok_or("empty file")?;
    if first.trim() != "---" {
        return Err("page must start with ---".into());
    }
    let mut meta = BTreeMap::new();
    let mut body_lines = Vec::new();
    let mut in_body = false;
    for line in lines {
        if !in_body && line.trim() == "---" {
            in_body = true;
            continue;
        }
        if in_body {
            body_lines.push(line);
        } else if let Some((key, value)) = line.split_once(':') {
            meta.insert(key.trim().to_string(), value.trim().to_string());
        }
    }
    if !in_body {
        return Err("front matter not closed with ---".into());
    }
    Ok((meta, body_lines.join("\n")))
}

/// Reads shot ids from the catalog when present.
pub fn shot_ids_from_catalog(text: &str) -> BTreeSet<String> {
    let mut ids = BTreeSet::new();
    for line in text.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("id = ") {
            let id = rest.trim().trim_matches('"');
            if !id.is_empty() {
                ids.insert(id.to_string());
            }
        } else if t.starts_with("[shot.")
            && t.ends_with(']')
            && let Some(id) = t.strip_prefix("[shot.").and_then(|s| s.strip_suffix(']'))
        {
            ids.insert(id.to_string());
        }
    }
    ids
}

fn coverage_keys(catalog_keys: &BTreeSet<String>) -> Vec<String> {
    catalog_keys
        .iter()
        .filter(|k| {
            k.starts_with("menu.")
                || k.starts_with("board.tool_strip.")
                || k.starts_with("docks.workbench_tabs.")
        })
        .cloned()
        .collect()
}

fn page_mentions_key(body: &str, key: &str) -> bool {
    body.contains(&format!("{{{{ui:{key}}}}}"))
}

/// Count of menu, tool-strip and tab keys that no page mentions.
pub fn unmentioned_coverage_count(pages: &[Page], catalog_keys: &BTreeSet<String>) -> u64 {
    let bodies: String = pages.iter().map(|p| p.body.as_str()).collect();
    coverage_keys(catalog_keys)
        .iter()
        .filter(|k| !page_mentions_key(&bodies, k))
        .count() as u64
}

fn ui_directives(body: &str) -> Vec<(usize, String)> {
    const OPEN: &str = "{{ui:";
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(at) = body[from..].find(OPEN) {
        let start = from + at;
        let key_at = start + OPEN.len();
        let Some(close) = body[key_at..].find("}}") else {
            break;
        };
        let line = body[..start].matches('\n').count() + 1;
        out.push((line, body[key_at..key_at + close].to_string()));
        from = key_at + close + 2;
    }
    out
}

fn unclosed_ui_directive_errors(body: &str, rel: &str) -> Vec<String> {
    const OPEN: &str = "{{ui:";
    let mut from = 0;
    let mut errors = Vec::new();
    while let Some(at) = body[from..].find(OPEN) {
        let start = from + at;
        let key_at = start + OPEN.len();
        let Some(close) = body[key_at..].find("}}") else {
            let line = body[..start].matches('\n').count() + 1;
            errors.push(format!("{}:{line}: ui directive not closed with }}", rel));
            break;
        };
        from = key_at + close + 2;
    }
    errors
}

fn shot_directives(body: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = body;
    while let Some(at) = rest.find("shot:") {
        let tail = &rest[at + 5..];
        let end = tail
            .find(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_')
            .unwrap_or(tail.len());
        let id = &tail[..end];
        if !id.is_empty() {
            out.push(id.to_string());
        }
        rest = &tail[end.min(tail.len())..];
    }
    out
}

fn strip_fenced_code(body: &str) -> String {
    let mut out = String::new();
    let mut in_fence = false;
    for line in body.lines() {
        if line.trim().starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if !in_fence {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

fn bold_spans(body: &str) -> Vec<(usize, String)> {
    let plain = strip_fenced_code(body);
    let mut out = Vec::new();
    let mut rest = plain.as_str();
    while let Some(open) = rest.find("**") {
        let after = &rest[open + 2..];
        if let Some(close) = after.find("**") {
            let label = &after[..close];
            let line = plain[..plain.len() - rest.len() + open].lines().count();
            out.push((line + 1, label.to_string()));
            rest = &after[close + 2..];
        } else {
            break;
        }
    }
    out
}

fn fancy_dash_errors(body: &str, rel: &str) -> Vec<String> {
    body.char_indices()
        .filter(|(_, ch)| *ch == '\u{2013}' || *ch == '\u{2014}')
        .map(|(i, _)| format!("{rel}: byte {i}: fancy dash forbidden"))
        .collect()
}

fn sentence_length_errors(body: &str, rel: &str) -> Vec<String> {
    let plain = strip_fenced_code(body);
    let mut errors = Vec::new();
    for line in plain.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') || t.starts_with('!') || t.starts_with('|') {
            continue;
        }
        let content = strip_line_prefix(t);
        for sentence in split_sentences(content) {
            let words = sentence.split_whitespace().count();
            if words > MAX_WORDS {
                errors.push(format!(
                    "{rel}: sentence has {words} words (limit {MAX_WORDS}): {sentence}"
                ));
            }
        }
    }
    errors
}

/// Drops line-start markdown list, blockquote, and task-box markers before sentence splitting.
fn strip_line_prefix(text: &str) -> &str {
    let mut t = text.trim_start();
    loop {
        let mut stripped = false;
        if let Some(rest) = t.strip_prefix('>') {
            t = rest.trim_start();
            stripped = true;
        }
        let mut list_marker = false;
        if !stripped && let Some(rest) = strip_ordered_list_marker(t) {
            t = rest;
            stripped = true;
            list_marker = true;
        }
        if !stripped {
            for prefix in ["- ", "* ", "+ "] {
                if let Some(rest) = t.strip_prefix(prefix) {
                    t = rest;
                    stripped = true;
                    list_marker = true;
                    break;
                }
            }
        }
        if !stripped {
            break;
        }
        if list_marker {
            for prefix in ["[ ] ", "[x] ", "[X] "] {
                if let Some(rest) = t.strip_prefix(prefix) {
                    t = rest;
                    break;
                }
            }
        }
    }
    t
}

/// Drops a leading `1.` style marker; a longer number such as a year is prose and stays.
fn strip_ordered_list_marker(text: &str) -> Option<&str> {
    let digit_end = text
        .char_indices()
        .find(|(_, c)| !c.is_ascii_digit())
        .map(|(i, _)| i)
        .unwrap_or(text.len());
    if digit_end == 0 || digit_end > MAX_LIST_DIGITS {
        return None;
    }
    let rest = &text[digit_end..];
    let after_dot = rest.strip_prefix('.')?;
    if after_dot.is_empty() {
        return Some("");
    }
    if after_dot.chars().next().is_some_and(|c| c.is_whitespace()) {
        Some(after_dot.trim_start())
    } else {
        None
    }
}

/// Splits prose into sentences for the word-count rule.
///
/// Stops on `!` and `?`. Stops on `.` when `period_ends_sentence` agrees. Ordinals use only
/// digit-only text before the dot; `e.g.`/`i.e.` use the one-letter token before each dot.
/// After a closing `"`, `'`, `)` or `]`, splits when `.`/`!`/`?` sits under stacked closers and
/// the next word starts with an uppercase letter.
/// A `.` before `(` does not end the sentence when the parenthetical starts with a lowercase
/// label. Multi-letter abbrevs like `Dr.` can still split early.
fn split_sentences(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut start = 0;
    for (i, ch) in text.char_indices() {
        if ch == '!' || ch == '?' {
            push_sentence(text, start, i, &mut out);
            start = i + ch.len_utf8();
            continue;
        }
        if ch == '.' && period_ends_sentence(text, i) {
            push_sentence(text, start, i, &mut out);
            start = i + 1;
            continue;
        }
        if matches!(ch, '"' | '\'' | ')' | ']') && closing_delimiter_ends_sentence(text, i) {
            push_sentence(text, start, i, &mut out);
            start = i + ch.len_utf8();
        }
    }
    let tail = text[start..].trim();
    if !tail.is_empty() {
        out.push(tail.to_string());
    }
    if out.is_empty() && !text.trim().is_empty() {
        out.push(text.trim().to_string());
    }
    out
}

fn push_sentence(text: &str, start: usize, end_inclusive: usize, out: &mut Vec<String>) {
    let piece = text[start..=end_inclusive].trim();
    if !piece.is_empty() {
        out.push(piece.to_string());
    }
}

/// True when a `.` at `dot_index` ends a guide sentence for the word-count rule.
fn period_ends_sentence(text: &str, dot_index: usize) -> bool {
    let token = token_before_dot(text, dot_index);
    if is_ordinal_list_marker(text, dot_index) {
        return false;
    }
    if is_one_letter_abbrev_before_dot(text, dot_index, token) {
        return false;
    }
    match text[dot_index + 1..].chars().next() {
        None => true,
        Some(next) if next.is_whitespace() => {
            let rest = text[dot_index + 1..].trim_start();
            if let Some('(') = rest.chars().next() {
                let after_open = rest[1..].trim_start();
                after_open
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_uppercase())
            } else {
                true
            }
        }
        Some('"') | Some('\'') | Some(')') | Some(']') => false,
        _ => false,
    }
}

/// True when a list marker like `1.` ends at `dot_index` (digits only before the dot).
fn is_ordinal_list_marker(text: &str, dot_index: usize) -> bool {
    let before = &text[..dot_index];
    let trimmed = before.trim();
    !trimmed.is_empty() && trimmed.chars().all(|c| c.is_ascii_digit())
}

/// True when `e.` or the second dot of `e.g.` should not end a sentence.
fn is_one_letter_abbrev_before_dot(text: &str, dot_index: usize, token: &str) -> bool {
    if token.len() != 1 {
        return false;
    }
    let Some(letter) = token.chars().next() else {
        return false;
    };
    if !letter.is_ascii_alphabetic() {
        return false;
    }
    if text[..dot_index].trim_start() == token {
        return true;
    }
    is_letter_dot_letter_immediately_before_dot(text, dot_index)
}

fn is_letter_dot_letter_immediately_before_dot(text: &str, dot_index: usize) -> bool {
    let mut rev = text[..dot_index].chars().rev();
    let c = rev.next();
    let dot = rev.next();
    let a = rev.next();
    if !matches!(
        (a, dot, c),
        (Some(a), Some('.'), Some(c)) if a.is_ascii_alphabetic() && c.is_ascii_alphabetic()
    ) {
        return false;
    }
    rev.next()
        .is_none_or(|ch| !ch.is_ascii_alphanumeric() && ch != '\'')
}

fn token_before_dot(text: &str, dot_index: usize) -> &str {
    let before = &text[..dot_index];
    let start = before
        .char_indices()
        .rev()
        .find(|(_, c)| !c.is_ascii_alphanumeric() && *c != '\'')
        .map(|(i, c)| i + c.len_utf8())
        .unwrap_or(0);
    &before[start..]
}

/// True when prose after a closing quote or bracket starts a new sentence.
fn closing_delimiter_ends_sentence(text: &str, close_index: usize) -> bool {
    let ch = text[close_index..].chars().next().unwrap_or('\0');
    if ch == '"' && text[..close_index].chars().filter(|&c| c == '"').count() % 2 == 0 {
        return false;
    }
    if !sentence_punctuation_before_closer(text, close_index) {
        return false;
    }
    let after = text[close_index + ch.len_utf8()..].trim_start();
    after.chars().next().is_some_and(|c| c.is_ascii_uppercase())
}

/// True when `.`, `!` or `?` sits just before `close_index`, skipping stacked closers.
fn sentence_punctuation_before_closer(text: &str, close_index: usize) -> bool {
    let mut end = close_index;
    while end > 0 {
        let Some((i, ch)) = text[..end].char_indices().next_back() else {
            break;
        };
        if matches!(ch, '"' | '\'' | ')' | ']') {
            end = i;
            continue;
        }
        return matches!(ch, '.' | '!' | '?');
    }
    false
}

fn resolve_link(from_rel: &str, target: &str) -> String {
    if target.starts_with("http://") || target.starts_with("https://") || target.starts_with('#') {
        return String::new();
    }
    let base = Path::new(from_rel).parent().unwrap_or(Path::new(""));
    let joined = base.join(target);
    let mut norm = PathBuf::new();
    for component in joined.components() {
        match component {
            std::path::Component::ParentDir => {
                norm.pop();
            }
            std::path::Component::Normal(c) => norm.push(c),
            _ => {}
        }
    }
    norm.to_string_lossy().replace('\\', "/")
}

/// Every `[text](target)` link, with its line. Shot pictures are checked apart.
fn link_targets(body: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(at) = body[from..].find("](") {
        let start = from + at;
        let target_at = start + 2;
        let Some(close) = body[target_at..].find(')') else {
            break;
        };
        let target = &body[target_at..target_at + close];
        if !target.starts_with("shot:") {
            let line = body[..start].matches('\n').count() + 1;
            out.push((line, target.to_string()));
        }
        from = target_at + close + 1;
    }
    out
}

fn link_errors(
    page: &Page,
    exists: &dyn Fn(&str) -> bool,
    read_text: &dyn Fn(&str) -> Option<String>,
) -> Vec<String> {
    let mut errors = Vec::new();
    for (line, target) in link_targets(&page.body) {
        if target.starts_with("http://") || target.starts_with("https://") {
            continue;
        }
        if let Some(anchor) = target.strip_prefix('#') {
            if !page.body.contains(&format!("## {anchor}"))
                && !page.body.contains(&format!("#{anchor}"))
            {
                errors.push(format!(
                    "{}:{}: anchor `{anchor}` not found",
                    page.rel, line
                ));
            }
            continue;
        }
        let (path, anchor) = match target.split_once('#') {
            Some((p, a)) => (p, Some(a)),
            None => (target.as_str(), None),
        };
        let resolved = resolve_link(&page.rel, path);
        if resolved.is_empty() {
            continue;
        }
        if !exists(&resolved) {
            errors.push(format!(
                "{}:{}: link target `{resolved}` does not exist",
                page.rel, line
            ));
        }
        if let Some(anchor) = anchor
            && let Some(text) = read_text(&resolved)
            && !text.contains(&format!("## {anchor}"))
        {
            errors.push(format!(
                "{}:{}: anchor `{anchor}` missing in `{resolved}`",
                page.rel, line
            ));
        }
    }
    errors
}

/// Runs every guide rule and returns error lines.
pub fn problems(input: &CheckInput<'_>) -> Vec<String> {
    let mut errors = Vec::new();
    for page in input.pages {
        errors.extend(unclosed_ui_directive_errors(&page.body, &page.rel));
        for (_, key) in ui_directives(&page.body) {
            if !input.catalog_keys.contains(&key) {
                errors.push(format!("{}: unknown ui key `{key}`", page.rel));
            }
        }
        for (line, label) in bold_spans(&page.body) {
            errors.push(format!(
                "{}:{line}: bold label `{label}` must use a {{{{ui:key}}}} directive",
                page.rel
            ));
        }
        errors.extend(fancy_dash_errors(&page.body, &page.rel));
        if page.kind != "reference" {
            errors.extend(sentence_length_errors(&page.body, &page.rel));
        }
        let shots = shot_directives(&page.body);
        let generated = page.body.contains(crate::guide_reference::GENERATED_MARKER);
        if shots.is_empty() && !generated {
            errors.push(format!("{}: page needs at least one shot:", page.rel));
        }
        if let Some(catalog) = input.shot_ids {
            for id in shots {
                if !catalog.contains(&id) {
                    errors.push(format!("{}: unknown shot id `{id}`", page.rel));
                }
            }
        }
        errors.extend(link_errors(page, input.exists, input.read_text));
    }
    let count = unmentioned_coverage_count(input.pages, input.catalog_keys);
    if let Some(limit) = input.coverage_limit
        && count > limit
    {
        errors.push(format!(
            "{RATCHET_FILE}: {COVERAGE_KEY} is {count}, the ratchet allows {limit}"
        ));
    }
    errors
}

/// Page problems plus stale generated reference pages, same set `run` reports.
pub fn all_problems(input: &CheckInput<'_>, reference: &BTreeMap<String, String>) -> Vec<String> {
    let mut errors = problems(input);
    errors.extend(crate::guide_reference::staleness_errors(
        reference,
        input.read_text,
    ));
    errors
}

fn parse_coverage_limit(text: &str) -> Result<u64, String> {
    let mut section = String::new();
    for (i, line) in text.lines().enumerate() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        if let Some(name) = t.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
            section = name.trim().to_string();
            continue;
        }
        if section == "guide_coverage" {
            let (key, value) = t
                .split_once('=')
                .ok_or_else(|| format!("{RATCHET_FILE}:{}: expected name = value", i + 1))?;
            if key.trim() == COVERAGE_KEY {
                return value
                    .trim()
                    .parse::<u64>()
                    .map_err(|_| format!("{RATCHET_FILE}:{}: not a number", i + 1));
            }
        }
    }
    Err(format!(
        "{RATCHET_FILE}: [guide_coverage] needs {COVERAGE_KEY} = <number>"
    ))
}

fn load_pages(root: &Path, index: &BTreeMap<String, Vec<String>>) -> Result<Vec<Page>, String> {
    let mut pages = Vec::new();
    for section in SECTIONS {
        let Some(list) = index.get(section) else {
            return Err(format!("index.toml: missing section [{section}]"));
        };
        for file in list {
            let rel = format!("{GUIDE_ROOT}/{section}/{file}");
            let path = root.join(&rel);
            let text =
                std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let (meta, body) = split_front_matter(&text).map_err(|e| format!("{rel}: {e}"))?;
            let kind = meta
                .get("kind")
                .cloned()
                .ok_or_else(|| format!("{rel}: front matter needs kind"))?;
            pages.push(Page { rel, kind, body });
        }
    }
    Ok(pages)
}

fn disk_pages(root: &Path) -> Result<Vec<Page>, String> {
    let index_path = root.join(GUIDE_ROOT).join("index.toml");
    let index_text = std::fs::read_to_string(&index_path)
        .map_err(|e| format!("{}: {e}", index_path.display()))?;
    let index = parse_index(&index_text)?;
    for section in SECTIONS {
        if !index.contains_key(section) {
            return Err(format!("index.toml: missing section [{section}]"));
        }
    }
    let mut listed: BTreeSet<String> = BTreeSet::new();
    for section in SECTIONS {
        if let Some(files) = index.get(section) {
            for file in files {
                listed.insert(format!("{GUIDE_ROOT}/{section}/{file}"));
            }
        }
    }
    for section in SECTIONS {
        let dir = root.join(GUIDE_ROOT).join(section);
        let entries = std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        for entry in entries {
            let entry = entry.map_err(|e| format!("{}: {e}", dir.display()))?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("md") {
                continue;
            }
            let rel = path
                .strip_prefix(root)
                .map_err(|e| format!("{}: {e}", path.display()))?
                .to_string_lossy()
                .replace('\\', "/");
            if !listed.contains(&rel) {
                return Err(format!("{rel}: not listed in index.toml"));
            }
        }
    }
    load_pages(root, &index)
}

/// Entry point: scans `docs/guide/en/` and applies every rule.
pub fn run(args: &[String]) -> Result<(), String> {
    let root = crate::root()?;
    let catalog_path = root.join(ENGLISH);
    let catalog_text = std::fs::read_to_string(&catalog_path)
        .map_err(|e| format!("{}: {e}", catalog_path.display()))?;
    let (pairs, parse_errors) = pcbcraft_text::parse_json(&catalog_text);
    if !parse_errors.is_empty() {
        return Err(parse_errors
            .iter()
            .map(|e| format!("en.json {e}"))
            .collect::<Vec<_>>()
            .join("\n"));
    }
    let catalog_keys: BTreeSet<String> = pairs.iter().map(|(k, _)| k.clone()).collect();
    let reference =
        crate::guide_reference::generate(&pairs, &crate::guide_reference::load_commands(), &|p| {
            std::fs::read_to_string(root.join(p)).ok()
        });
    if args.iter().any(|a| a == "--write-reference") {
        for (path, text) in &reference {
            let path_buf = root.join(path);
            if let Some(parent) = path_buf.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("{}: {e}", parent.display()))?;
            }
            std::fs::write(&path_buf, text).map_err(|e| format!("{}: {e}", path_buf.display()))?;
        }
        println!("wrote {} reference page(s)", reference.len());
    }

    let catalog_file = root.join(SHOT_CATALOG);
    let shot_ids = if catalog_file.is_file() {
        let text = std::fs::read_to_string(&catalog_file)
            .map_err(|e| format!("{}: {e}", catalog_file.display()))?;
        Some(shot_ids_from_catalog(&text))
    } else {
        println!("guide-check: {SHOT_CATALOG} missing; shot id validation skipped");
        None
    };

    let ratchet_text = std::fs::read_to_string(root.join(RATCHET_FILE))
        .map_err(|e| format!("{}: {e}", root.join(RATCHET_FILE).display()))?;
    let coverage_limit = parse_coverage_limit(&ratchet_text)?;

    let pages = disk_pages(&root)?;
    let exists = |p: &str| root.join(p).exists();
    let read_text = |p: &str| {
        if exists(p) {
            std::fs::read_to_string(root.join(p)).ok()
        } else {
            None
        }
    };
    let input = CheckInput {
        pages: &pages,
        catalog_keys: &catalog_keys,
        shot_ids: shot_ids.as_ref(),
        coverage_limit: Some(coverage_limit),
        exists: &exists,
        read_text: &read_text,
    };
    let errors = all_problems(&input, &reference);
    let count = unmentioned_coverage_count(&pages, &catalog_keys);
    if count < coverage_limit && !args.iter().any(|a| a == "--write-ratchet") {
        println!(
            "guide-check: {COVERAGE_KEY} is down to {count}, lower the ratchet in {RATCHET_FILE}"
        );
    }
    if args.iter().any(|a| a == "--write-ratchet") {
        let updated = write_coverage_limit(&ratchet_text, count)?;
        std::fs::write(root.join(RATCHET_FILE), updated)
            .map_err(|e| format!("{}: {e}", root.join(RATCHET_FILE).display()))?;
        println!("wrote {RATCHET_FILE}: {COVERAGE_KEY} = {count}");
    }
    if errors.is_empty() {
        println!(
            "guide-check: {} page(s), {COVERAGE_KEY} = {count}",
            pages.len()
        );
        Ok(())
    } else {
        for e in &errors {
            eprintln!("guide-check: {e}");
        }
        Err(format!("guide-check: {} problem(s)", errors.len()))
    }
}

fn write_coverage_limit(text: &str, count: u64) -> Result<String, String> {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let mut in_section = false;
    let mut found = false;
    for line in lines.iter_mut() {
        let t = line.trim();
        if let Some(name) = t.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
            in_section = name == "guide_coverage";
        } else if in_section && t.starts_with(&format!("{COVERAGE_KEY} =")) {
            *line = format!("{COVERAGE_KEY} = {count}");
            found = true;
        }
    }
    if !found {
        if !lines.last().is_some_and(|l| l.is_empty()) {
            lines.push(String::new());
        }
        lines.push("[guide_coverage]".into());
        lines.push(format!("{COVERAGE_KEY} = {count}"));
    }
    let mut out = lines.join("\n");
    out.push('\n');
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(pairs: &[&str]) -> BTreeSet<String> {
        pairs.iter().map(|s| (*s).to_string()).collect()
    }

    fn page(rel: &str, kind: &str, body: &str) -> Page {
        Page {
            rel: rel.into(),
            kind: kind.into(),
            body: body.into(),
        }
    }

    #[test]
    fn an_unclosed_ui_directive_fails() {
        let pages = [page(
            "docs/guide/en/start/x.md",
            "tutorial",
            "Use {{ui:menu.file here.\n\n![](shot:start-tabs)\n",
        )];
        let catalog = keys(&["menu.file"]);
        let input = CheckInput {
            pages: &pages,
            catalog_keys: &catalog,
            shot_ids: None,
            coverage_limit: None,
            exists: &|_| true,
            read_text: &|_| None,
        };
        let bad = problems(&input);
        assert!(bad.iter().any(|m| m.contains("ui directive not closed")));
    }

    #[test]
    fn an_unknown_ui_key_fails() {
        let pages = [page(
            "docs/guide/en/start/x.md",
            "tutorial",
            "Use {{ui:not.a.real.key}} here.\n\n![](shot:start-tabs)\n",
        )];
        let catalog = keys(&["menu.file"]);
        let input = CheckInput {
            pages: &pages,
            catalog_keys: &catalog,
            shot_ids: None,
            coverage_limit: None,
            exists: &|_| true,
            read_text: &|_| None,
        };
        let bad = problems(&input);
        assert!(bad.iter().any(|m| m.contains("unknown ui key")));
    }

    #[test]
    fn a_bold_label_without_a_directive_fails() {
        let pages = [page(
            "docs/guide/en/start/x.md",
            "tutorial",
            "1. Open **File**.\n\n![](shot:start-tabs)\n",
        )];
        let catalog = keys(&["menu.file"]);
        let input = CheckInput {
            pages: &pages,
            catalog_keys: &catalog,
            shot_ids: None,
            coverage_limit: None,
            exists: &|_| true,
            read_text: &|_| None,
        };
        let bad = problems(&input);
        assert!(bad.iter().any(|m| m.contains("bold label")));
    }

    #[test]
    fn a_missing_shot_id_fails_once_the_catalog_exists() {
        let pages = [page(
            "docs/guide/en/start/x.md",
            "tutorial",
            "![](shot:missing-id)\n",
        )];
        let catalog = keys(&[]);
        let shots: BTreeSet<String> = ["start-tabs".into()].into_iter().collect();
        let input = CheckInput {
            pages: &pages,
            catalog_keys: &catalog,
            shot_ids: Some(&shots),
            coverage_limit: None,
            exists: &|_| true,
            read_text: &|_| None,
        };
        let bad = problems(&input);
        assert!(bad.iter().any(|m| m.contains("unknown shot id")));
    }

    #[test]
    fn a_long_sentence_fails() {
        let long = (0..22).map(|_| "word").collect::<Vec<_>>().join(" ");
        let pages = [page(
            "docs/guide/en/start/x.md",
            "tutorial",
            &format!("{long}.\n\n![](shot:start-tabs)\n"),
        )];
        let catalog = keys(&[]);
        let input = CheckInput {
            pages: &pages,
            catalog_keys: &catalog,
            shot_ids: None,
            coverage_limit: None,
            exists: &|_| true,
            read_text: &|_| None,
        };
        let bad = problems(&input);
        assert!(bad.iter().any(|m| m.contains("sentence has")));
    }

    #[test]
    fn a_broken_internal_link_fails() {
        let pages = [page(
            "docs/guide/en/start/x.md",
            "tutorial",
            "See [x](../../../no-such.md).\n\n![](shot:start-tabs)\n",
        )];
        let catalog = keys(&[]);
        let input = CheckInput {
            pages: &pages,
            catalog_keys: &catalog,
            shot_ids: None,
            coverage_limit: None,
            exists: &|_| false,
            read_text: &|_| None,
        };
        let bad = problems(&input);
        assert!(bad.iter().any(|m| m.contains("does not exist")));
    }

    #[test]
    fn a_shot_picture_is_not_read_as_a_link() {
        let found = link_targets("\u{e9} ![](shot:start-tabs) and [y](other.md) after.\n");
        assert_eq!(found, vec![(1, "other.md".to_string())]);
    }

    #[test]
    fn a_page_without_a_shot_picture_fails() {
        let pages = [page(
            "docs/guide/en/start/x.md",
            "tutorial",
            "No picture here.\n",
        )];
        let catalog = keys(&[]);
        let input = CheckInput {
            pages: &pages,
            catalog_keys: &catalog,
            shot_ids: None,
            coverage_limit: None,
            exists: &|_| true,
            read_text: &|_| None,
        };
        let bad = problems(&input);
        assert!(bad.iter().any(|m| m.contains("needs at least one shot:")));
    }

    #[test]
    fn a_reference_page_skips_sentence_length() {
        let long = (0..22).map(|_| "word").collect::<Vec<_>>().join(" ");
        let pages = [page(
            "docs/guide/en/reference/x.md",
            "reference",
            &format!("{long}.\n\n![](shot:start-tabs)\n"),
        )];
        let catalog = keys(&[]);
        let input = CheckInput {
            pages: &pages,
            catalog_keys: &catalog,
            shot_ids: None,
            coverage_limit: None,
            exists: &|_| true,
            read_text: &|_| None,
        };
        let bad = problems(&input);
        assert!(!bad.iter().any(|m| m.contains("sentence has")));
    }

    #[test]
    fn a_fancy_dash_in_prose_fails() {
        let pages = [page(
            "docs/guide/en/start/x.md",
            "tutorial",
            "A bad \u{2014} dash.\n\n![](shot:start-tabs)\n",
        )];
        let catalog = keys(&[]);
        let input = CheckInput {
            pages: &pages,
            catalog_keys: &catalog,
            shot_ids: None,
            coverage_limit: None,
            exists: &|_| true,
            read_text: &|_| None,
        };
        let bad = problems(&input);
        assert!(bad.iter().any(|m| m.contains("fancy dash forbidden")));
    }

    fn sample_words(count: usize) -> String {
        (0..count)
            .map(|n| format!("w{n}"))
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn a_twenty_word_open_task_box_line_passes() {
        let words = sample_words(20);
        let line = format!("- [ ] {words}.");
        assert!(sentence_length_errors(&format!("{line}\n"), "x.md").is_empty());
    }

    #[test]
    fn a_twenty_word_checked_task_box_line_passes() {
        let words = sample_words(20);
        let line = format!("- [x] {words}.");
        assert!(sentence_length_errors(&format!("{line}\n"), "x.md").is_empty());
    }

    #[test]
    fn a_twenty_word_quoted_list_line_passes() {
        let words = sample_words(20);
        let line = format!("> - {words}.");
        assert!(sentence_length_errors(&format!("{line}\n"), "x.md").is_empty());
    }

    #[test]
    fn a_twenty_word_plain_blockquote_line_passes() {
        let words = sample_words(20);
        let line = format!("> {words}.");
        assert!(sentence_length_errors(&format!("{line}\n"), "x.md").is_empty());
    }

    #[test]
    fn second_sentence_on_quoted_line_counts_gt() {
        let words = sample_words(20);
        let line = format!("> Ok. > {words}.");
        let errors = sentence_length_errors(&format!("{line}\n"), "x.md");
        assert!(errors.iter().any(|m| m.contains("sentence has")));
    }

    #[test]
    fn task_box_without_list_marker_is_counted() {
        let words = sample_words(20);
        let line = format!("[ ] {words}.");
        let errors = sentence_length_errors(&format!("{line}\n"), "x.md");
        assert!(errors.iter().any(|m| m.contains("sentence has")));
    }

    #[test]
    fn an_open_task_box_line_with_twenty_one_words_fails() {
        let words = sample_words(21);
        let line = format!("- [ ] {words}.");
        let errors = sentence_length_errors(&format!("{line}\n"), "x.md");
        assert!(errors.iter().any(|m| m.contains("sentence has")));
    }

    #[test]
    fn a_checked_task_box_line_with_twenty_one_words_fails() {
        let words = sample_words(21);
        let line = format!("- [x] {words}.");
        let errors = sentence_length_errors(&format!("{line}\n"), "x.md");
        assert!(errors.iter().any(|m| m.contains("sentence has")));
    }

    #[test]
    fn a_quoted_list_line_with_twenty_one_words_fails() {
        let words = sample_words(21);
        let line = format!("> - {words}.");
        let errors = sentence_length_errors(&format!("{line}\n"), "x.md");
        assert!(errors.iter().any(|m| m.contains("sentence has")));
    }

    #[test]
    fn a_list_marker_does_not_count_toward_the_word_limit() {
        let words: String = (0..20)
            .map(|n| format!("w{n}"))
            .collect::<Vec<_>>()
            .join(" ");
        let line = format!("1. {words}.");
        let errors = sentence_length_errors(&format!("{line}\n"), "x.md");
        assert!(errors.is_empty(), "{errors:?}");
        let long: String = (0..21)
            .map(|n| format!("w{n}"))
            .collect::<Vec<_>>()
            .join(" ");
        let over = format!("- {long}.");
        let errors = sentence_length_errors(&format!("{over}\n"), "x.md");
        assert!(errors.iter().any(|m| m.contains("sentence has")));
    }

    #[test]
    fn wrapped_line_starting_with_year_counts_the_number_as_a_word() {
        let tail: String = (0..20)
            .map(|n| format!("w{n}"))
            .collect::<Vec<_>>()
            .join(" ");
        let line = format!("2024. {tail}.");
        let errors = sentence_length_errors(&format!("{line}\n"), "x.md");
        assert!(
            errors.iter().any(|m| m.contains("sentence has 21 words")),
            "{errors:?}"
        );
    }

    #[test]
    fn later_sentence_starting_with_a_bullet_keeps_the_marker_in_the_count() {
        let tail: String = (0..20)
            .map(|n| format!("w{n}"))
            .collect::<Vec<_>>()
            .join(" ");
        let line = format!("Done. - {tail}.");
        let errors = sentence_length_errors(&format!("{line}\n"), "x.md");
        assert!(
            errors.iter().any(|m| m.contains("sentence has 21 words")),
            "{errors:?}"
        );
    }

    #[test]
    fn real_numbered_list_item_still_strips_its_marker_from_the_count() {
        let words: String = (0..20)
            .map(|n| format!("w{n}"))
            .collect::<Vec<_>>()
            .join(" ");
        let line = format!("2. {words}.");
        let errors = sentence_length_errors(&format!("{line}\n"), "x.md");
        assert!(errors.is_empty(), "{errors:?}");
    }

    #[test]
    fn a_numbered_step_is_one_sentence_for_length() {
        let words: String = (0..18)
            .map(|n| format!("word{n}"))
            .collect::<Vec<_>>()
            .join(" ");
        let line = format!("1. {words}.");
        let sentences = split_sentences(&line);
        assert_eq!(sentences.len(), 1);
        assert!(sentence_length_errors(&format!("{line}\n"), "x.md").is_empty());
    }

    #[test]
    fn a_dotted_filename_does_not_split_early() {
        let sentences = split_sentences("See file.md for details.");
        assert_eq!(sentences.len(), 1);
    }

    #[test]
    fn eg_abbreviation_mid_line_stays_one_sentence() {
        let sentences = split_sentences("Prefer tabs, e.g. when the guide names a shortcut.");
        assert_eq!(sentences.len(), 1, "{sentences:?}");
    }

    #[test]
    fn a_period_inside_a_quote_splits_at_the_closing_quote() {
        let sentences = split_sentences(r#"Say "stop." Then continue."#);
        assert_eq!(sentences.len(), 2, "{sentences:?}");
        assert_eq!(sentences[0], r#"Say "stop.""#);
        assert_eq!(sentences[1], "Then continue.");
    }

    #[test]
    fn a_period_inside_a_paren_splits_when_the_next_word_is_capitalized() {
        let sentences = split_sentences("See fig. (a.) Next step.");
        assert_eq!(sentences.len(), 2, "{sentences:?}");
        assert_eq!(sentences[0], "See fig. (a.)");
        assert_eq!(sentences[1], "Next step.");
    }

    #[test]
    fn a_period_inside_a_paren_stays_in_one_sentence_when_prose_continues() {
        let sentences = split_sentences("See note (fig.) for art.");
        assert_eq!(sentences.len(), 1, "{sentences:?}");
    }

    #[test]
    fn a_possessive_apostrophe_does_not_fake_a_one_letter_abbrev() {
        let sentences = split_sentences("Save the board's. Then close.");
        assert_eq!(sentences.len(), 2, "{sentences:?}");
    }

    #[test]
    fn a_contraction_apostrophe_does_not_fake_a_one_letter_abbrev() {
        let sentences = split_sentences("If you don't. Then save.");
        assert_eq!(sentences.len(), 2, "{sentences:?}");
    }

    #[test]
    fn a_sentence_ending_number_splits_mid_line() {
        let sentences = split_sentences("Needs WebGL 2. A recent browser works.");
        assert_eq!(sentences.len(), 2, "{sentences:?}");
    }

    #[test]
    fn a_single_letter_word_mid_line_ends_a_sentence() {
        let sentences = split_sentences("Press X. Then wait.");
        assert_eq!(sentences.len(), 2, "{sentences:?}");
    }

    #[test]
    fn a_quoted_ui_label_stays_one_sentence() {
        let sentences = split_sentences(r#"Click "Open" now."#);
        assert_eq!(sentences.len(), 1, "{sentences:?}");
    }

    #[test]
    fn a_real_sentence_before_a_paren_splits() {
        let sentences = split_sentences("Save the file. (This takes a moment.)");
        assert_eq!(sentences.len(), 2, "{sentences:?}");
        assert_eq!(sentences[0], "Save the file.");
        assert_eq!(sentences[1], "(This takes a moment.)");
    }

    #[test]
    fn a_curly_apostrophe_before_a_period_does_not_panic() {
        let sentences = split_sentences("Save the board\u{2019}s. Then close.");
        assert_eq!(sentences.len(), 2, "{sentences:?}");
    }

    #[test]
    fn a_stale_reference_page_fails_guide_check() {
        let pairs = [
            ("menu.file", "File"),
            ("menu.file.tip", "Start, open, save."),
            ("check.clearance", "Clearance"),
        ]
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect::<Vec<_>>();
        let disk = crate::guide_reference::generate(&pairs, &[], &|_| None);
        let read = |p: &str| disk.get(p).cloned();
        let catalog = keys(&["menu.file", "check.clearance"]);
        let input = CheckInput {
            pages: &[],
            catalog_keys: &catalog,
            shot_ids: None,
            coverage_limit: None,
            exists: &|_| true,
            read_text: &read,
        };
        assert!(all_problems(&input, &disk).is_empty());
        let commands = [crate::guide_reference::CommandRow {
            id: "new.command".into(),
            description: "A new one".into(),
            params: vec![],
        }];
        let fresh = crate::guide_reference::generate(&pairs, &commands, &read);
        let stale = all_problems(&input, &fresh);
        assert!(stale.iter().all(|e| e.contains("commands.md")), "{stale:?}");
        assert!(
            stale.iter().any(|e| e.contains("commands.md is stale")),
            "{stale:?}"
        );
        assert!(
            stale
                .iter()
                .any(|e| e.contains("missing line: | `new.command`")),
            "{stale:?}"
        );
    }

    #[test]
    fn the_coverage_ratchet_rejects_a_rise() {
        let pages = [page(
            "docs/guide/en/start/x.md",
            "tutorial",
            "![](shot:start-tabs)\n",
        )];
        let catalog = keys(&["menu.file", "menu.edit"]);
        let input = CheckInput {
            pages: &pages,
            catalog_keys: &catalog,
            shot_ids: None,
            coverage_limit: Some(0),
            exists: &|_| true,
            read_text: &|_| None,
        };
        let bad = problems(&input);
        assert!(bad.iter().any(|m| m.contains("ratchet allows 0")));
    }

    const WINDOW_GUIDE: &str = include_str!("../../docs/guide/en/start/window.md");

    #[test]
    fn manufacture_bottom_sheet_documents_findings_and_output_only() -> Result<(), String> {
        let line = WINDOW_GUIDE
            .lines()
            .find(|line| {
                line.contains("bottom sheet")
                    && line.contains("{{ui:docks.workbench_tabs.manufacture}}")
            })
            .ok_or("window guide should mention Manufacture on the bottom sheet line")?;
        let (manufacture_part, _) = line
            .split_once(';')
            .ok_or("bottom sheet line should separate Manufacture from other workspaces")?;
        assert!(
            manufacture_part.contains("{{ui:sheet.tab_findings}}")
                && manufacture_part.contains("{{ui:checks.pin_matrix.type.output}}"),
            "Manufacture bottom sheet should name Findings and Output only: {manufacture_part}"
        );
        assert!(
            !manufacture_part.contains("{{ui:analyze.fw.console}}")
                && !manufacture_part.contains("{{ui:machines.parts}}")
                && !manufacture_part.contains("{{ui:sheet.tab_simulation}}"),
            "Manufacture bottom sheet must not list Console, Parts or Simulation: {manufacture_part}"
        );
        Ok(())
    }

    #[test]
    fn window_guide_still_lists_full_bottom_tabs_for_other_workspaces() {
        assert!(
            WINDOW_GUIDE.contains("other workspaces"),
            "window guide should say which workspaces show the full bottom sheet"
        );
        for key in [
            "{{ui:sheet.tab_findings}}",
            "{{ui:checks.pin_matrix.type.output}}",
            "{{ui:analyze.fw.console}}",
            "{{ui:machines.parts}}",
            "{{ui:sheet.tab_simulation}}",
        ] {
            assert!(
                WINDOW_GUIDE.contains(key),
                "window guide missing bottom tab {key}"
            );
        }
    }
}
