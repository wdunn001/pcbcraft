//! `cargo xtask tooltips` enforces docs/tooltips.md on hover text in the UI crate.
//!
//! # Rules
//! - Findings are `file:line`, rule name and text.
//! - Exemptions need a reason in tooltip-exemptions.txt.
//! - Doc link, quoted examples, and example catalog keys are checked on every [`run`].
//! - Scan and exit behaviour are on [`run`].
//!
//! # Dependencies
//! - AGENTS.md
//! - docs/tooltips.md
//! - crates/text/strings/en.json
//! - crates/ui-egui/tooltip-exemptions.txt
//! - crates/ui-egui/src
//!
//! # Do not
//! - Add an exemption without a reason, or make the default run fatal before #631.
use std::path::{Path, PathBuf};

/// Tips with fewer words than this say too little to be a sentence.
const MIN_WORDS: usize = 4;
/// Two short lines at the width of a tooltip.
const MAX_CHARS: usize = 220;
/// Where the exemption list lives, relative to the repo root.
const EXEMPTIONS: &str = "crates/ui-egui/tooltip-exemptions.txt";
/// Rust sources scanned for tooltip literals.
const SOURCE_DIR: &str = "crates/ui-egui/src";
/// The text catalog, read when present.
const CATALOG: &str = "crates/text/strings/en.json";
const AGENTS: &str = "AGENTS.md";
const TOOLTIP_DOC: &str = "docs/tooltips.md";

/// Live English strings quoted as examples in docs/tooltips.md.
const DOC_LIVE_EXAMPLES: &[&str] = &[
    "Write the design to its file on disk. Ctrl+S does the same.",
    "Search the parts you can place.",
    "Type any part name; the list below narrows as you type.",
    "3D board. Drag to turn it, right-drag or Shift-drag to move it, scroll to zoom, click a part to select it.",
    "Step back one action; every edit here is one undoable step. Ctrl+Z does the same.",
    "Nothing to undo yet: make an edit first.",
];

/// Words that say a tooltip names a limit.
const LIMIT_WORDS: [&str; 16] = [
    "between",
    "at least",
    "at most",
    "up to",
    "no more",
    "minimum",
    "maximum",
    "largest",
    "smallest",
    "larger than",
    "smaller than",
    "must",
    "only",
    "within",
    "range",
    "refuses",
];
/// Words that say a disabled tooltip tells the user how to enable the control.
const WAY_FORWARD: [&str; 12] = [
    "first", "select", "pick", "choose", "add ", "open", "need", "make", "after", "once", "until",
    "start",
];
/// Words ignored when comparing a tooltip with its label.
const FILLER: [&str; 12] = [
    "the", "a", "an", "this", "your", "to", "of", "on", "in", "it", "for", "and",
];

/// One tooltip found in the source or the catalog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tip {
    /// Repo-relative file the text came from.
    pub file: String,
    /// One-based line of the call or catalog entry.
    pub line: usize,
    /// The literal text, escapes resolved for the common cases.
    pub text: String,
    /// Label of the control, when one sits just before the call.
    pub label: Option<String>,
    /// True for `on_disabled_hover_text`.
    pub disabled: bool,
    /// True when the control just before the call has bounds (a range or a slider).
    pub bounded: bool,
}

/// One rule failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// Rule name, also the second column of an exemption line.
    pub rule: &'static str,
    /// The tip that failed.
    pub tip: Tip,
}

/// Run the `tooltips` subcommand from the repo root.
///
/// # Rules
/// - Checks that AGENTS.md links docs/tooltips.md and its quoted examples live in sources.
/// - Scans `.on_hover_text(`, `.on_disabled_hover_text(` and `key.tip =` literals.
/// - Runtime-built tips are not scanned.
/// - Default run lists findings and exits zero.
/// - `--strict` fails on findings or stale exemptions.
pub fn run(args: &[String]) -> Result<(), String> {
    let root = Path::new(".");
    check_tooltip_standard_doc(root)?;
    run_at(root, args)
}

/// Run the tooltip lint from `root` instead of the process working directory.
pub fn run_at(root: &Path, args: &[String]) -> Result<(), String> {
    let strict = args.iter().any(|a| a == "--strict");
    let report = scan_at(root)?;
    for f in &report.findings {
        eprintln!("{}:{}: {}: {}", f.tip.file, f.tip.line, f.rule, f.tip.text);
    }
    for e in &report.stale {
        eprintln!(
            "{EXEMPTIONS}: exemption matches nothing: {} | {} | {}",
            e.file, e.rule, e.text
        );
    }
    eprintln!(
        "tooltips: {} checked, {} failing, {} exempt, {} stale exemptions",
        report.checked,
        report.findings.len(),
        report.exempt,
        report.stale.len()
    );
    if strict && (!report.findings.is_empty() || !report.stale.is_empty()) {
        return Err("tooltip lint failed (see docs/tooltips.md)".into());
    }
    Ok(())
}

/// Scan result after exemptions are applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanReport {
    /// Tips that were checked.
    pub checked: usize,
    /// Rule failures that are not exempted.
    pub findings: Vec<Finding>,
    /// Exemptions that matched no finding.
    pub stale: Vec<Exemption>,
    /// Exemptions that hid a finding.
    pub exempt: usize,
}

/// Collect tips under `root`, run rules and drop exempt findings.
pub fn scan_at(root: &Path) -> Result<ScanReport, String> {
    let mut tips = Vec::new();
    let mut files = Vec::new();
    collect_rs(&root.join(SOURCE_DIR), &mut files)?;
    files.sort();
    for path in files {
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let name = repo_relative(root, &path);
        tips.extend(scan_source(&name, &text));
    }
    let catalog = root.join(CATALOG);
    if let Ok(text) = std::fs::read_to_string(&catalog) {
        tips.extend(scan_catalog(CATALOG, &text));
    }
    let exemption_text = std::fs::read_to_string(root.join(EXEMPTIONS)).unwrap_or_default();
    let exemptions = parse_exemptions(&exemption_text)?;
    let (findings, stale) = apply_exemptions(check(&tips), &exemptions);
    let stale_len = stale.len();
    Ok(ScanReport {
        checked: tips.len(),
        findings,
        stale,
        exempt: exemptions.len().saturating_sub(stale_len),
    })
}

fn repo_relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .trim_start_matches("./")
        .replace('\\', "/")
}

fn collect_rs(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for entry in entries {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.is_dir() {
            // Story files under e2e/ hold test text, not shipped tooltips.
            if path.file_name().is_some_and(|n| n == "e2e") {
                continue;
            }
            collect_rs(&path, out)?;
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
    Ok(())
}

/// Find every tooltip literal in one Rust source file.
pub fn scan_source(file: &str, text: &str) -> Vec<Tip> {
    let mut tips = Vec::new();
    for (marker, disabled) in [
        (".on_hover_text(", false),
        (".on_disabled_hover_text(", true),
    ] {
        let mut from = 0;
        while let Some(pos) = text[from..].find(marker) {
            let at = from + pos;
            from = at + marker.len();
            let line_start = text[..at].rfind('\n').map_or(0, |i| i + 1);
            if text[line_start..at].trim_start().starts_with("//") {
                continue;
            }
            let arg = &text[from..];
            let Some(literal) = leading_literals(arg) else {
                continue;
            };
            let before = &text[at.saturating_sub(700)..at];
            let window = last_lines(before, 8);
            // Only the statement that ends in this call counts, not the buttons before it.
            let window = window.rfind(";\n").map_or(window, |i| &window[i..]);
            tips.push(Tip {
                file: file.to_string(),
                line: text[..at].matches('\n').count() + 1,
                text: literal,
                label: last_label(window),
                disabled,
                bounded: ["DragValue", "Slider", ".range(", ".clamp_range("]
                    .iter()
                    .any(|m| window.contains(m)),
            });
        }
    }
    tips.sort_by_key(|t| t.line);
    tips
}

/// One `"key": "value"` line from the JSON catalog.
fn parse_json_catalog_line(line: &str) -> Option<(String, String)> {
    let line = line.trim().trim_end_matches(',');
    let rest = line.strip_prefix('"')?;
    let key_end = rest.find('"')?;
    let key = rest[..key_end].to_string();
    let after_key = rest[key_end + 1..].trim_start();
    let after_key = after_key.strip_prefix(':')?.trim_start();
    let (value, _) = take_string(after_key)?;
    Some((key, value))
}

/// Read `key.tip` entries from the catalog; the label is the sibling `key` entry.
pub fn scan_catalog(file: &str, text: &str) -> Vec<Tip> {
    let mut entries = std::collections::BTreeMap::new();
    if file.ends_with(".json") || text.trim_start().starts_with('{') {
        for (n, line) in text.lines().enumerate() {
            if let Some((k, v)) = parse_json_catalog_line(line) {
                entries.insert(k, (n + 1, v));
            }
        }
    } else {
        for (n, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                entries.insert(k.trim().to_string(), (n + 1, v.trim().to_string()));
            }
        }
    }
    entries
        .iter()
        .filter_map(|(key, (line, value))| {
            let base = key.strip_suffix(".tip")?;
            Some(Tip {
                file: file.to_string(),
                line: *line,
                text: value.clone(),
                label: entries.get(base).map(|(_, v)| v.clone()),
                disabled: base.ends_with(".disabled"),
                bounded: false,
            })
        })
        .collect()
}

/// The string literal (or adjacent literals joined) at the start of a call argument.
fn leading_literals(arg: &str) -> Option<String> {
    let mut rest = arg.trim_start();
    if rest.starts_with("format!") || rest.starts_with("if ") || rest.starts_with("match ") {
        return None;
    }
    let mut out = String::new();
    while rest.starts_with('"') {
        let (piece, after) = take_string(rest)?;
        out.push_str(&piece);
        rest = after.trim_start();
        if !rest.starts_with('"') {
            break;
        }
    }
    // A `)` must close the call; anything else (`.to_string()`, `+`) means it is built.
    if out.is_empty() || !rest.starts_with(')') {
        return None;
    }
    Some(out)
}

/// Read one quoted literal, returning its text and what follows it.
fn take_string(s: &str) -> Option<(String, &str)> {
    let mut out = String::new();
    let mut chars = s.char_indices().skip(1);
    while let Some((i, c)) = chars.next() {
        match c {
            '"' => return Some((out, &s[i + 1..])),
            '\\' => match chars.next()?.1 {
                'n' => out.push(' '),
                'u' => {
                    // \u{2212} style escapes: skip to the closing brace.
                    for (_, d) in chars.by_ref() {
                        if d == '}' {
                            break;
                        }
                    }
                    out.push('?');
                }
                // A trailing backslash continues the literal on the next line.
                '\n' => {
                    while let Some(&(_, w)) = chars.clone().peekable().peek() {
                        if w.is_whitespace() {
                            chars.next();
                        } else {
                            break;
                        }
                    }
                }
                other => out.push(other),
            },
            c => out.push(c),
        }
    }
    None
}

fn last_lines(s: &str, n: usize) -> &str {
    let mut idx = s.len();
    for _ in 0..n {
        match s[..idx].rfind('\n') {
            Some(i) => idx = i,
            None => return s,
        }
    }
    &s[idx..]
}

/// The label literal of the control built just before a tooltip call.
fn last_label(window: &str) -> Option<String> {
    let mut best: Option<(usize, String)> = None;
    for marker in [
        ".button(",
        ".small_button(",
        "Button::new(",
        ".checkbox(",
        ".selectable_label(",
        ".selectable_value(",
        ".radio_value(",
        ".label(",
        ".text(",
    ] {
        let mut from = 0;
        while let Some(pos) = window[from..].find(marker) {
            let at = from + pos;
            from = at + marker.len();
            let args = &window[from..];
            let end = args
                .find(")\n")
                .or_else(|| args.find(')'))
                .unwrap_or(args.len());
            let call = &args[..end];
            if let Some(lit) = call.split('"').nth(1)
                && best.as_ref().is_none_or(|(p, _)| at >= *p)
            {
                best = Some((at, lit.to_string()));
            }
        }
    }
    best.map(|(_, label)| label)
}

fn words(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// Run every rule over the tips.
pub fn check(tips: &[Tip]) -> Vec<Finding> {
    let mut found = Vec::new();
    for tip in tips {
        let mut fail = |rule: &'static str| {
            found.push(Finding {
                rule,
                tip: tip.clone(),
            });
        };
        let tip_words = words(&tip.text);
        if tip_words.len() < MIN_WORDS {
            fail("too-short");
        }
        if tip.text.chars().count() > MAX_CHARS {
            fail("too-long");
        }
        if tip.text.contains('\u{2014}') || tip.text.contains('\u{2013}') {
            fail("dash");
        }
        if let Some(label) = &tip.label {
            let label_words = words(label);
            let meaningful: Vec<&String> = tip_words
                .iter()
                .filter(|w| !FILLER.contains(&w.as_str()))
                .collect();
            if !label_words.is_empty()
                && !meaningful.is_empty()
                && meaningful.iter().all(|w| label_words.contains(w))
            {
                fail("repeats-label");
            }
        }
        let lower = tip.text.to_lowercase();
        if tip.bounded
            && !tip.disabled
            && !LIMIT_WORDS.iter().any(|w| lower.contains(w))
            && !lower.chars().any(|c| c.is_ascii_digit())
        {
            fail("missing-limit");
        }
        if tip.disabled && !WAY_FORWARD.iter().any(|w| lower.contains(w)) {
            fail("disabled-no-way-forward");
        }
    }
    found
}

/// One reviewed exemption: `file | rule | tip text | reason`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exemption {
    /// Repo-relative file of the tip.
    pub file: String,
    /// Rule name being waived.
    pub rule: String,
    /// Exact tip text.
    pub text: String,
}

/// Parse the exemption file. A line without a reason is an error.
pub fn parse_exemptions(text: &str) -> Result<Vec<Exemption>, String> {
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.splitn(4, '|').map(str::trim).collect();
        match parts.as_slice() {
            [file, rule, text, reason] if !reason.is_empty() && !text.is_empty() => {
                out.push(Exemption {
                    file: (*file).into(),
                    rule: (*rule).into(),
                    text: (*text).into(),
                });
            }
            _ => {
                return Err(format!(
                    "{EXEMPTIONS}:{}: expected `file | rule | tip text | reason` with a reason",
                    n + 1
                ));
            }
        }
    }
    Ok(out)
}

/// Drop exempt findings; return what is left and the exemptions that matched nothing.
pub fn apply_exemptions(
    findings: Vec<Finding>,
    exemptions: &[Exemption],
) -> (Vec<Finding>, Vec<Exemption>) {
    let matches = |e: &Exemption, f: &Finding| {
        e.file == f.tip.file && e.rule == f.rule && e.text == f.tip.text
    };
    let kept = findings
        .iter()
        .filter(|f| !exemptions.iter().any(|e| matches(e, f)))
        .cloned()
        .collect();
    let stale = exemptions
        .iter()
        .filter(|e| !findings.iter().any(|f| matches(e, f)))
        .cloned()
        .collect();
    (kept, stale)
}

/// True when a backtick segment is Rust code, not a catalog key or file name.
fn looks_like_code_segment(segment: &str) -> bool {
    segment.contains("::") || segment.contains('(') || segment.contains(')')
}

/// True when a backtick segment is a bare file name (`lib.rs`), not a path or catalog key.
fn looks_like_bare_filename(segment: &str) -> bool {
    use crate::doc_check::repo_file_extension;

    if segment.contains('/') || segment.contains('\\') || looks_like_code_segment(segment) {
        return false;
    }
    if segment.chars().filter(|&c| c == '.').count() != 1 {
        return false;
    }
    let path = Path::new(segment);
    path.file_stem().is_some_and(|s| !s.is_empty())
        && path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(repo_file_extension)
}

/// True when a backtick segment from the doc is a catalog key, not a file path.
fn is_catalog_key(segment: &str) -> bool {
    !looks_like_bare_filename(segment)
        && !looks_like_code_segment(segment)
        && segment.contains('.')
        && !segment.contains('/')
        && segment
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '.')
}

/// Catalog keys named on one Examples heading line (`**...**` with backticks).
fn example_heading_catalog_keys(line: &str) -> Vec<&str> {
    line.split('`')
        .skip(1)
        .step_by(2)
        .filter(|segment| is_catalog_key(segment))
        .collect()
}

/// Yields every backtick segment on bold lines in the Examples section of a tooltip doc.
///
/// Both [`doc_example_catalog_keys`] and [`doc_mistyped_catalog_keys`] walk this iterator
/// and differ only in how they filter segments.
fn doc_examples_backtick_segments<'a>(doc: &'a str) -> impl Iterator<Item = &'a str> + 'a {
    let segments: Vec<&str> = doc
        .lines()
        .scan(false, |in_examples, line| {
            if line.starts_with("## Examples") {
                *in_examples = true;
                return Some(Vec::new());
            }
            if line.starts_with("## Checklist") {
                *in_examples = false;
                return Some(Vec::new());
            }
            if *in_examples && line.starts_with("**") {
                Some(line.split('`').skip(1).step_by(2).collect())
            } else {
                Some(Vec::new())
            }
        })
        .flatten()
        .collect();
    segments.into_iter()
}

/// True when a segment looks like a catalog key name but uses invalid characters.
fn is_mistyped_catalog_key(segment: &str) -> bool {
    !looks_like_bare_filename(segment)
        && !looks_like_code_segment(segment)
        && segment.contains('.')
        && !segment.contains('/')
        && !is_catalog_key(segment)
}

/// Catalog keys named in the Examples section of `docs/tooltips.md`.
fn doc_example_catalog_keys(doc: &str) -> Vec<String> {
    let mut keys: Vec<String> = doc_examples_backtick_segments(doc)
        .filter(|segment| is_catalog_key(segment))
        .map(|segment| segment.to_string())
        .collect();
    keys.sort();
    keys.dedup();
    keys
}

/// Catalog-like segments in Examples that use uppercase, hyphens, or other invalid characters.
fn doc_mistyped_catalog_keys(doc: &str) -> Vec<String> {
    let mut keys: Vec<String> = doc_examples_backtick_segments(doc)
        .filter(|segment| is_mistyped_catalog_key(segment))
        .map(|segment| segment.to_string())
        .collect();
    keys.sort();
    keys.dedup();
    keys
}

/// Load every catalog key from `en.json`.
fn catalog_key_set(catalog_text: &str) -> Result<std::collections::HashSet<String>, String> {
    let value: serde_json::Value =
        serde_json::from_str(catalog_text).map_err(|e| format!("{CATALOG}: {e}"))?;
    let object = value
        .as_object()
        .ok_or_else(|| format!("{CATALOG} must be a JSON object"))?;
    Ok(object.keys().cloned().collect())
}

/// Concatenate scanned UI sources for substring checks.
fn ui_source_haystack(root: &Path) -> Result<String, String> {
    let mut hay = String::new();
    let mut files = Vec::new();
    collect_rs(&root.join(SOURCE_DIR), &mut files)?;
    files.sort();
    for path in files {
        hay.push_str(
            &std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?,
        );
    }
    Ok(hay)
}

/// True when UI sources pass `key` as the first argument to a `t!(...)` call.
fn sources_reference_t_key(sources: &str, key: &str) -> bool {
    let mut from = 0;
    while let Some(rel) = sources[from..].find("t!(") {
        let at = from + rel + 3;
        from = at.saturating_add(1);
        let rest = sources[at..].trim_start();
        let Some((lit, after)) = take_string(rest) else {
            continue;
        };
        if lit != key {
            continue;
        }
        let after = after.trim_start();
        if after.starts_with(')') || after.starts_with(',') {
            return true;
        }
    }
    false
}

/// Read the catalog and every scanned UI source into one haystack.
fn doc_example_haystack(root: &Path) -> Result<String, String> {
    let mut hay = String::new();
    hay.push_str(
        &std::fs::read_to_string(root.join(CATALOG)).map_err(|e| format!("{CATALOG}: {e}"))?,
    );
    let mut files = Vec::new();
    collect_rs(&root.join(SOURCE_DIR), &mut files)?;
    files.sort();
    for path in files {
        hay.push_str(
            &std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?,
        );
    }
    Ok(hay)
}

/// `docs/tooltips.md` is linked from AGENTS.md; its examples exist in the catalog, UI, and `t!(...)`.
pub fn check_tooltip_standard_doc(root: &Path) -> Result<(), String> {
    let agents =
        std::fs::read_to_string(root.join(AGENTS)).map_err(|e| format!("{AGENTS}: {e}"))?;
    if !agents.contains(TOOLTIP_DOC) {
        return Err(format!("{AGENTS} must link {TOOLTIP_DOC}"));
    }
    let doc = std::fs::read_to_string(root.join(TOOLTIP_DOC))
        .map_err(|e| format!("{TOOLTIP_DOC}: {e}"))?;
    for snippet in DOC_LIVE_EXAMPLES {
        if !doc.contains(snippet) {
            return Err(format!(
                "{TOOLTIP_DOC} must quote the live example: {snippet}"
            ));
        }
    }
    let hay = doc_example_haystack(root)?;
    for snippet in DOC_LIVE_EXAMPLES {
        if !hay.contains(snippet) {
            return Err(format!(
                "quoted tooltip example missing from {CATALOG} or {SOURCE_DIR}: {snippet}"
            ));
        }
    }
    if let Some(key) = doc_mistyped_catalog_keys(&doc).into_iter().next() {
        return Err(format!(
            "{TOOLTIP_DOC} names invalid catalog key (use lowercase letters, digits, underscores and dots only): {key}"
        ));
    }
    let catalog_text =
        std::fs::read_to_string(root.join(CATALOG)).map_err(|e| format!("{CATALOG}: {e}"))?;
    let catalog_keys = catalog_key_set(&catalog_text)?;
    let mut in_examples = false;
    for line in doc.lines() {
        if line.starts_with("## Examples") {
            in_examples = true;
            continue;
        }
        if line.starts_with("## Checklist") {
            break;
        }
        if in_examples && line.starts_with("**") && example_heading_catalog_keys(line).is_empty() {
            return Err(format!(
                "{TOOLTIP_DOC} Examples section must name at least one catalog key"
            ));
        }
    }
    let named_keys = doc_example_catalog_keys(&doc);
    let has_examples_section = doc.lines().any(|line| line.starts_with("## Examples"));
    if has_examples_section && named_keys.is_empty() {
        return Err(format!(
            "{TOOLTIP_DOC} Examples section must name at least one catalog key"
        ));
    }
    for key in &named_keys {
        if !catalog_keys.contains(key) {
            return Err(format!(
                "{TOOLTIP_DOC} names catalog key missing from {CATALOG}: {key}"
            ));
        }
    }
    let sources = ui_source_haystack(root)?;
    for key in &named_keys {
        if !sources_reference_t_key(&sources, key) {
            return Err(format!(
                "{TOOLTIP_DOC} catalog key not used as t!(...) in {SOURCE_DIR}: {key}"
            ));
        }
    }
    Ok(())
}

/// `lint_stage` must keep the strict tooltip gate that CI relies on.
#[cfg(test)]
pub fn lint_stage_includes_tooltips_strict(source: &str) -> Result<(), String> {
    const NEEDLE: &str =
        r#"lint::timed("tooltips", || tooltips::run(&[String::from("--strict")]))"#;
    if source.contains(NEEDLE) {
        Ok(())
    } else {
        Err("xtask/src/lib.rs lint_stage must run tooltips with --strict".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn tip(text: &str) -> Tip {
        Tip {
            file: "a.rs".into(),
            line: 1,
            text: text.into(),
            label: None,
            disabled: false,
            bounded: false,
        }
    }

    fn rules(tip: Tip) -> Vec<&'static str> {
        check(&[tip]).iter().map(|f| f.rule).collect()
    }

    #[test]
    fn tooltip_lint_rejects_a_tip_that_repeats_its_label() {
        let mut t = tip("Save the design file");
        t.label = Some("Save design file".into());
        assert_eq!(rules(t), ["repeats-label"]);
    }

    #[test]
    fn tooltip_lint_accepts_a_tip_that_adds_to_its_label() {
        let mut t = tip("Write the design to its file on disk.");
        t.label = Some("Save".into());
        assert!(rules(t).is_empty());
    }

    #[test]
    fn tooltip_lint_rejects_a_tip_under_the_word_floor() {
        assert_eq!(rules(tip("Zoom in")), ["too-short"]);
        assert!(rules(tip("Zoom in on the drawing.")).is_empty());
    }

    #[test]
    fn tooltip_lint_rejects_a_long_tip_and_a_dash() {
        assert_eq!(rules(tip(&"word ".repeat(60))), ["too-long"]);
        assert_eq!(rules(tip("Move it \u{2014} then drop it here.")), ["dash"]);
    }

    #[test]
    fn tooltip_lint_rejects_a_bounded_control_with_no_limit() {
        let mut t = tip("Set how wide the track is drawn.");
        t.bounded = true;
        assert_eq!(rules(t.clone()), ["missing-limit"]);
        t.text = "Set the track width, between 0.1 and 5 mm.".into();
        assert!(rules(t).is_empty());
    }

    #[test]
    fn tooltip_lint_rejects_a_disabled_control_with_no_way_forward() {
        let mut t = tip("This button is turned off right now.");
        t.disabled = true;
        assert_eq!(rules(t.clone()), ["disabled-no-way-forward"]);
        t.text = "Nothing to undo yet: make an edit first.".into();
        assert!(rules(t).is_empty());
    }

    #[test]
    fn source_scan_reads_literals_labels_and_bounds() {
        let src = "ui.button(\"Save\")\n    .on_hover_text(\"Write the design \\\n        to disk.\")\n    .clicked();\nui.add(egui::DragValue::new(&mut x))\n    .on_hover_text(command_tip(\"a\"));\nui.add_enabled(c, egui::Button::new(\"Undo\"))\n    .on_disabled_hover_text(\"Nothing to undo yet.\");\n";
        let tips = scan_source("a.rs", src);
        assert_eq!(tips.len(), 2);
        assert_eq!(tips[0].text, "Write the design to disk.");
        assert_eq!(tips[0].label.as_deref(), Some("Save"));
        assert!(tips[1].disabled);
        assert_eq!(tips[1].label.as_deref(), Some("Undo"));
    }

    #[test]
    fn catalog_scan_pairs_a_tip_with_its_label_and_file_line() {
        let text = "{\n  \"app.home\": \"Home\",\n  \"app.home.tip\": \"Home\"\n}";
        let tips = scan_catalog("en.json", text);
        assert_eq!(tips.len(), 1);
        assert_eq!(tips[0].line, 3);
        assert_eq!(tips[0].label.as_deref(), Some("Home"));
        assert_eq!(rules(tips[0].clone()), ["too-short", "repeats-label"]);
    }

    #[test]
    fn exemptions_need_a_reason_and_go_stale_when_unused() {
        assert!(parse_exemptions("a.rs | too-short | Zoom in |").is_err());
        let ex = parse_exemptions("a.rs | too-short | Zoom in | label is the whole idea")
            .unwrap_or_default();
        assert_eq!(ex.len(), 1);
        let (kept, stale) = apply_exemptions(check(&[tip("Zoom in")]), &ex);
        assert!(kept.is_empty() && stale.is_empty());
        let (kept, stale) = apply_exemptions(check(&[tip("Zoom out on the drawing.")]), &ex);
        assert!(kept.is_empty());
        assert_eq!(stale.len(), 1);
    }

    #[test]
    fn doc_example_catalog_keys_ignore_paths_and_skip_outside_examples() {
        let doc = "# Top\n## Examples\n\n**Save** (`menu.file.save.tip`, `crates/ui-egui/src/lib.rs`)\n\n## Checklist\n1. One\n";
        assert_eq!(
            doc_example_catalog_keys(doc),
            vec!["menu.file.save.tip".to_string()]
        );
    }

    #[test]
    fn doc_example_catalog_keys_collect_two_keys_on_one_line() {
        let doc = "## Examples\n\n**Undo** (`menu.edit.undo.tip` and `menu.edit.undo.none`, toolbar in `crates/ui-egui/src/lib.rs`)\n\n## Checklist\n";
        assert_eq!(
            doc_example_catalog_keys(doc),
            vec![
                "menu.edit.undo.none".to_string(),
                "menu.edit.undo.tip".to_string(),
            ]
        );
    }

    #[test]
    fn doc_mistyped_catalog_keys_collect_uppercase_and_hyphen_segments() {
        let doc = "## Examples\n\n**Save** (`Menu.File.Save`, `menu.file-save.tip`, `crates/ui-egui/src/lib.rs`)\n\n## Checklist\n";
        assert_eq!(
            doc_mistyped_catalog_keys(doc),
            vec![
                "Menu.File.Save".to_string(),
                "menu.file-save.tip".to_string(),
            ]
        );
        assert_eq!(doc_example_catalog_keys(doc), Vec::<String>::new());
    }

    #[test]
    fn two_part_catalog_keys_with_one_dot_are_still_checked() {
        assert!(is_catalog_key("app.home"));
        assert!(!is_mistyped_catalog_key("app.home"));
        let doc = "## Examples\n\n**Home** (`app.home`)\n\n## Checklist\n";
        assert_eq!(doc_example_catalog_keys(doc), vec!["app.home".to_string()]);
    }

    #[test]
    fn single_dot_key_with_uppercase_is_still_reported_as_mistyped() {
        assert!(is_mistyped_catalog_key("Menu.File"));
        assert!(!is_catalog_key("Menu.File"));
        let doc = "## Examples\n\n**File** (`Menu.File`)\n\n## Checklist\n";
        assert_eq!(
            doc_mistyped_catalog_keys(doc),
            vec!["Menu.File".to_string()]
        );
    }

    #[test]
    fn bare_lowercase_filename_is_not_a_catalog_key() {
        assert!(!is_catalog_key("lib.rs"));
        assert!(!is_mistyped_catalog_key("lib.rs"));
    }

    #[test]
    fn bare_filename_with_hyphen_or_uppercase_is_not_invalid_or_missing_key() {
        assert!(!is_catalog_key("Cargo-x.toml"));
        assert!(!is_mistyped_catalog_key("Cargo-x.toml"));
    }

    #[test]
    fn code_segment_with_method_call_and_dot_is_not_a_catalog_key() {
        assert!(!is_catalog_key("Button::on_hover_text(x.y)"));
        assert!(!is_mistyped_catalog_key("Button::on_hover_text(x.y)"));
    }

    #[test]
    fn dotted_key_with_uppercase_segments_is_still_a_catalog_key() {
        assert!(is_mistyped_catalog_key("Menu.File.Save"));
        assert!(!is_catalog_key("Menu.File.Save"));
    }

    #[test]
    fn dotted_key_with_hyphen_in_segment_is_still_a_catalog_key() {
        assert!(is_mistyped_catalog_key("menu.file-save.tip"));
        assert!(!is_catalog_key("menu.file-save.tip"));
    }

    #[test]
    fn doc_example_catalog_keys_ignore_bare_filenames_and_code() {
        let doc = "## Examples\n\n**Hover** (`lib.rs`, `Cargo-x.toml`, `Button::on_hover_text(x.y)`, `menu.file.save.tip`)\n\n## Checklist\n";
        assert_eq!(
            doc_example_catalog_keys(doc),
            vec!["menu.file.save.tip".to_string()]
        );
        assert!(doc_mistyped_catalog_keys(doc).is_empty());
    }

    #[test]
    fn tooltip_standard_doc_links_from_agents_and_examples_exist_in_sources() -> Result<(), String>
    {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
        check_tooltip_standard_doc(&root)?;
        Ok(())
    }

    #[test]
    fn lint_stage_runs_tooltips_with_strict_flag() -> Result<(), String> {
        let lib_rs = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/lib.rs");
        let source = std::fs::read_to_string(&lib_rs).map_err(|e| e.to_string())?;
        lint_stage_includes_tooltips_strict(&source)
    }

    const FIXTURE_DOC: &str = "\
# Tooltip standard

## Examples

**Save** (`menu.file.save.tip`, `crates/ui-egui/src/lib.rs`)

\"Write the design to its file on disk. Ctrl+S does the same.\"

**Library** (`library.browser.tab_library.tip`, `crates/ui-egui/src/workspace.rs`)

\"Search the parts you can place.\"

**Search** (`library.browser.search_parts_by_name.tip`, `crates/ui-egui/src/library_dock.rs`)

\"Type any part name; the list below narrows as you type.\"

**3D** (`board.board3d.3d_board_drag_to_turn.tip`, `crates/ui-egui/src/board3d.rs`)

\"3D board. Drag to turn it, right-drag or Shift-drag to move it, scroll to zoom, click a part to select it.\"

**Undo** (`menu.edit.undo.tip` and `menu.edit.undo.none`, `crates/ui-egui/src/lib.rs`)

Enabled: \"Step back one action; every edit here is one undoable step. Ctrl+Z does the same.\"
Disabled: \"Nothing to undo yet: make an edit first.\"

## Checklist

1. One
";

    const FIXTURE_CATALOG: &str = r#"{
  "menu.file.save.tip": "Write the design to its file on disk. Ctrl+S does the same.",
  "library.browser.tab_library.tip": "Search the parts you can place.",
  "library.browser.search_parts_by_name.tip": "Type any part name; the list below narrows as you type.",
  "board.board3d.3d_board_drag_to_turn.tip": "3D board. Drag to turn it, right-drag or Shift-drag to move it, scroll to zoom, click a part to select it.",
  "menu.edit.undo.tip": "Step back one action; every edit here is one undoable step. Ctrl+Z does the same.",
  "menu.edit.undo.none": "Nothing to undo yet: make an edit first."
}
"#;

    const FIXTURE_UI_TIPS: &str = "\
fn fixture_ui() {
    let _ = t!(\"menu.file.save.tip\");
    let _ = t!(\"library.browser.tab_library.tip\");
    let _ = t!(\"library.browser.search_parts_by_name.tip\");
    let _ = t!(\"board.board3d.3d_board_drag_to_turn.tip\");
    let _ = t!(\"menu.edit.undo.tip\");
    let _ = t!(\"menu.edit.undo.none\");
}
";

    fn write_tooltip_standard_doc_fixture(root: &Path) -> Result<(), String> {
        std::fs::create_dir_all(root.join("docs")).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(root.join("crates/ui-egui/src")).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(root.join("crates/text/strings")).map_err(|e| e.to_string())?;
        std::fs::write(
            root.join(AGENTS),
            format!("# Agents\n\nSee {TOOLTIP_DOC} for the tooltip standard.\n"),
        )
        .map_err(|e| e.to_string())?;
        std::fs::write(root.join(TOOLTIP_DOC), FIXTURE_DOC).map_err(|e| e.to_string())?;
        std::fs::write(root.join(CATALOG), FIXTURE_CATALOG).map_err(|e| e.to_string())?;
        std::fs::write(root.join(SOURCE_DIR).join("fixture_ui.rs"), FIXTURE_UI_TIPS)
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    fn fresh_tooltip_doc_fixture_dir(case: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "pcbcraft_tooltips_doc_{case}_{}",
            std::process::id()
        ))
    }

    #[test]
    fn tooltip_standard_doc_fixture_rejects_examples_without_catalog_keys() -> Result<(), String> {
        let root = fresh_tooltip_doc_fixture_dir("examples_no_keys");
        let _ = std::fs::remove_dir_all(&root);
        write_tooltip_standard_doc_fixture(&root)?;
        let doc_path = root.join(TOOLTIP_DOC);
        let doc = std::fs::read_to_string(&doc_path).map_err(|e| e.to_string())?;
        let stripped = doc.replace(
            "**Save** (`menu.file.save.tip`, `crates/ui-egui/src/lib.rs`)",
            "**Save** (`crates/ui-egui/src/lib.rs`)",
        );
        std::fs::write(&doc_path, stripped).map_err(|e| e.to_string())?;
        let err = check_tooltip_standard_doc(&root)
            .err()
            .ok_or_else(|| "expected check_tooltip_standard_doc to fail".to_string())?;
        assert!(
            err.contains("must name at least one catalog key"),
            "unexpected error: {err}"
        );
        let _ = std::fs::remove_dir_all(&root);
        Ok(())
    }

    const FIXTURE_DOC_NO_KEY_HEADINGS: &str = "\
# Tooltip standard

## Examples

### Save

\"Write the design to its file on disk. Ctrl+S does the same.\"

### Library

\"Search the parts you can place.\"

### Search

\"Type any part name; the list below narrows as you type.\"

### 3D

\"3D board. Drag to turn it, right-drag or Shift-drag to move it, scroll to zoom, click a part to select it.\"

### Undo

Enabled: \"Step back one action; every edit here is one undoable step. Ctrl+Z does the same.\"
Disabled: \"Nothing to undo yet: make an edit first.\"

## Checklist

1. One
";

    #[test]
    fn tooltip_standard_doc_fixture_rejects_examples_with_no_catalog_key_headings()
    -> Result<(), String> {
        let root = fresh_tooltip_doc_fixture_dir("examples_no_key_headings");
        let _ = std::fs::remove_dir_all(&root);
        write_tooltip_standard_doc_fixture(&root)?;
        std::fs::write(root.join(TOOLTIP_DOC), FIXTURE_DOC_NO_KEY_HEADINGS)
            .map_err(|e| e.to_string())?;
        let err = check_tooltip_standard_doc(&root)
            .err()
            .ok_or_else(|| "expected check_tooltip_standard_doc to fail".to_string())?;
        assert!(
            err.contains("must name at least one catalog key"),
            "unexpected error: {err}"
        );
        let _ = std::fs::remove_dir_all(&root);
        Ok(())
    }

    #[test]
    fn tooltip_standard_doc_fixture_rejects_an_example_key_missing_from_catalog()
    -> Result<(), String> {
        let root = fresh_tooltip_doc_fixture_dir("missing_catalog");
        let _ = std::fs::remove_dir_all(&root);
        write_tooltip_standard_doc_fixture(&root)?;
        let doc_path = root.join(TOOLTIP_DOC);
        let mut doc = std::fs::read_to_string(&doc_path).map_err(|e| e.to_string())?;
        doc = doc.replace(
            "**Save** (`menu.file.save.tip`,",
            "**Save** (`menu.file.save.tip`, `fixture.missing.tip`,",
        );
        std::fs::write(&doc_path, doc).map_err(|e| e.to_string())?;
        let err = check_tooltip_standard_doc(&root)
            .err()
            .ok_or_else(|| "expected check_tooltip_standard_doc to fail".to_string())?;
        assert!(
            err.contains("fixture.missing.tip") && err.contains(&format!("missing from {CATALOG}")),
            "unexpected error: {err}"
        );
        let _ = std::fs::remove_dir_all(&root);
        Ok(())
    }

    #[test]
    fn tooltip_standard_doc_fixture_accepts_multiline_t_and_args() -> Result<(), String> {
        let root = fresh_tooltip_doc_fixture_dir("multiline_t");
        let _ = std::fs::remove_dir_all(&root);
        write_tooltip_standard_doc_fixture(&root)?;
        let ui_path = root.join(SOURCE_DIR).join("fixture_ui.rs");
        let ui = r#"
fn fixture_ui() {
    let _ = t!(
        "menu.file.save.tip"
    );
    let _ = t!("library.browser.tab_library.tip");
    let _ = t!(
        "library.browser.search_parts_by_name.tip",
        extra = 1
    );
    let _ = t!("board.board3d.3d_board_drag_to_turn.tip");
    let _ = t!("menu.edit.undo.tip");
    let _ = t!("menu.edit.undo.none");
}
"#;
        std::fs::write(&ui_path, ui).map_err(|e| e.to_string())?;
        check_tooltip_standard_doc(&root)?;
        let _ = std::fs::remove_dir_all(&root);
        Ok(())
    }

    #[test]
    fn tooltip_standard_doc_fixture_rejects_a_mistyped_example_catalog_key() -> Result<(), String> {
        let root = fresh_tooltip_doc_fixture_dir("mistyped_key");
        let _ = std::fs::remove_dir_all(&root);
        write_tooltip_standard_doc_fixture(&root)?;
        let doc_path = root.join(TOOLTIP_DOC);
        let mut doc = std::fs::read_to_string(&doc_path).map_err(|e| e.to_string())?;
        doc = doc.replace("menu.file.save.tip", "menu.file-save.tip");
        std::fs::write(&doc_path, doc).map_err(|e| e.to_string())?;
        let err = check_tooltip_standard_doc(&root)
            .err()
            .ok_or_else(|| "expected check_tooltip_standard_doc to fail".to_string())?;
        assert!(
            err.contains("menu.file-save.tip") && err.contains("invalid catalog key"),
            "unexpected error: {err}"
        );
        let _ = std::fs::remove_dir_all(&root);
        Ok(())
    }

    #[test]
    fn tooltip_standard_doc_fixture_rejects_a_catalog_key_without_t_in_ui() -> Result<(), String> {
        let root = fresh_tooltip_doc_fixture_dir("catalog_without_t");
        let _ = std::fs::remove_dir_all(&root);
        write_tooltip_standard_doc_fixture(&root)?;
        let ui_path = root.join(SOURCE_DIR).join("fixture_ui.rs");
        let ui = std::fs::read_to_string(&ui_path)
            .map_err(|e| e.to_string())?
            .replace(
                r#"t!("menu.edit.undo.none")"#,
                r#"t!("menu.edit.undo.tip")"#,
            );
        std::fs::write(&ui_path, ui).map_err(|e| e.to_string())?;
        let err = check_tooltip_standard_doc(&root)
            .err()
            .ok_or_else(|| "expected check_tooltip_standard_doc to fail".to_string())?;
        assert!(
            err.contains("menu.edit.undo.none") && err.contains("not used as t!(...)"),
            "unexpected error: {err}"
        );
        let _ = std::fs::remove_dir_all(&root);
        Ok(())
    }

    #[test]
    fn tooltip_lint_scans_a_fixture_tree_and_strict_fails() -> Result<(), String> {
        let root =
            std::env::temp_dir().join(format!("pcbcraft_tooltips_lint_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let src = root.join("crates/ui-egui/src");
        std::fs::create_dir_all(&src).map_err(|e| e.to_string())?;
        let panel = src.join("panel.rs");
        std::fs::write(
            &panel,
            "ui.button(\"Zoom\")\n    .on_hover_text(\"Zoom the view in on the canvas.\")\n    .clicked();\nui.button(\"Pan\")\n    .on_hover_text(\"Pan view\")\n    .clicked();\n",
        )
        .map_err(|e| e.to_string())?;
        let strings = root.join("crates/text/strings");
        std::fs::create_dir_all(&strings).map_err(|e| e.to_string())?;
        std::fs::write(
            strings.join("en.json"),
            "{\n  \"fixture.label\": \"Fixture\",\n  \"fixture.label.tip\": \"Short\"\n}\n",
        )
        .map_err(|e| e.to_string())?;
        std::fs::write(
            root.join("crates/ui-egui/tooltip-exemptions.txt"),
            "# empty fixture tree\n",
        )
        .map_err(|e| e.to_string())?;
        let report = scan_at(&root)?;
        assert_eq!(report.checked, 3);
        assert_eq!(report.findings.len(), 2);
        let source_finding = report
            .findings
            .iter()
            .find(|f| f.tip.file == "crates/ui-egui/src/panel.rs")
            .ok_or_else(|| "expected a source finding".to_string())?;
        assert_eq!(source_finding.rule, "too-short");
        assert_eq!(source_finding.tip.line, 5);
        assert_eq!(source_finding.tip.text, "Pan view");
        let catalog_finding = report
            .findings
            .iter()
            .find(|f| f.tip.file == CATALOG)
            .ok_or_else(|| "expected a catalog finding".to_string())?;
        assert_eq!(catalog_finding.rule, "too-short");
        assert_eq!(catalog_finding.tip.line, 3);
        assert_eq!(catalog_finding.tip.text, "Short");
        run_at(&root, &[])?;
        assert!(run_at(&root, &[String::from("--strict")]).is_err());
        let _ = std::fs::remove_dir_all(&root);
        Ok(())
    }
}
