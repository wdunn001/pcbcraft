//! The documentation standard check behind `cargo xtask docs check`.
//! Seven checks: paths named in doc blocks exist, trait implementation lists
//! match the code, AGENTS.md stays small and carries test-run and failure-path
//! workflow guidance, relative links in root docs resolve,
//! missing-docs warnings only fall, and docs/doc-standard.md links plus Contracts
//! paths stay aligned with `PartSource` and `ChatBackend` trait blocks.
//!
//! # Rules
//! - Every check is a pure function over text and an existence closure; only `run` touches the disk.
//! - Failures print `docs-check: <file>:<line>: <message>` on stderr.
//!
//! # Dependencies
//! - AGENTS.md
//! - .cursor/rules/pcbcraft-tests.mdc
//! - docs/doc-standard.md
//! - xtask/doc-ratchet.toml
//! - xtask/src/doc_cosim_interface.rs
//! - xtask/src/doc_cosim_protocol.rs
//! - xtask/src/doc_hitl_serial_usb.rs
//! - xtask/src/doc_simulation_decision.rs
//! - xtask/src/doc_issue_refs.rs
//! - xtask/src/wcag_doc.rs
//! - xtask/src/lib.rs
//! - xtask/src/main.rs
//!
//! # Do not
//! - Add a dependency; the ratchet file is read by hand.
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;

const AGENTS_MAX_LINES: usize = 60;
const AGENTS_MIN_PRE_EDIT: usize = 3;
const LONG_BLOCK_LINES: usize = 15;
const RATCHET_FILE: &str = "xtask/doc-ratchet.toml";
const ENGINE_LIB: &str = "crates/engine/src/lib.rs";
const DOC_STANDARD_MD: &str = "docs/doc-standard.md";
const README_MD: &str = "README.md";
const DOCS_README_MD: &str = "docs/README.md";
const SOURCES_RS: &str = "crates/library/src/sources.rs";
const BACKEND_RS: &str = "crates/assistant/src/backend.rs";
const SHOT_CATALOG_RS: &str = "crates/ui-egui/src/shots/site_catalog.rs";
const E2E_SESSION_RS: &str = "crates/ui-egui/src/e2e_session.rs";
const USER_CONFIG_RS: &str = "crates/engine/src/user_config.rs";
const ROOT_DOC_LINK_FILES: [&str; 3] = ["CONTRIBUTING.md", "README.md", "AGENTS.md"];

/// A run of consecutive lines with the same doc prefix (`///` or `//!`), prefix removed.
struct Block {
    start: usize,
    lines: Vec<String>,
    after_line: usize,
}

/// A named section of a block and its list items as (line number, text).
struct Section {
    name: String,
    items: Vec<(usize, String)>,
}

/// A public trait, or the engine command registry, and the doc block above it.
struct TraitDef {
    file: String,
    line: usize,
    name: String,
    block: Option<Block>,
}

/// One `impl Trait for X` line and the doc block above it.
struct ImplSite {
    file: String,
    line: usize,
    trait_name: String,
    block: Option<Block>,
}

/// The parsed ratchet file; `lines` is kept so it can be written back unchanged.
pub struct Ratchet {
    lines: Vec<String>,
    missing_docs: BTreeMap<String, u64>,
    pending: BTreeSet<String>,
}

/// True when `line` is an inner (`//!`) or outer (`///`) doc comment.
fn doc_prefix_inner(line: &str) -> Option<bool> {
    let t = line.trim_start();
    if t.starts_with("//!") {
        Some(true)
    } else if t.starts_with("///") {
        Some(false)
    } else {
        None
    }
}

/// Strips the `///` or `//!` prefix and one optional space from one doc line.
fn doc_line_body(line: &str) -> String {
    let t = line.trim_start();
    let rest = t.get(3..).unwrap_or("");
    rest.strip_prefix(' ').unwrap_or(rest).to_string()
}

/// Collects the doc blocks of one file in order.
fn parse_blocks(text: &str) -> Vec<Block> {
    let all: Vec<&str> = text.lines().collect();
    let mut blocks = Vec::new();
    let mut i = 0;
    while i < all.len() {
        let Some(inner) = all.get(i).and_then(|s| doc_prefix_inner(s)) else {
            i += 1;
            continue;
        };
        let start = i;
        let mut lines = Vec::new();
        while all
            .get(i)
            .and_then(|s| doc_prefix_inner(s))
            .is_some_and(|same| same == inner)
        {
            lines.push(doc_line_body(all[i]));
            i += 1;
        }
        let mut j = i;
        while all.get(j).is_some_and(|s| s.trim_start().starts_with("#[")) {
            j += 1;
        }
        blocks.push(Block {
            start: start + 1,
            lines,
            after_line: j + 1,
        });
    }
    blocks
}

/// True when `line` continues the previous `- ` item on the next doc line.
fn list_item_continuation(line: &str) -> bool {
    let t = line.trim();
    !t.is_empty() && !t.starts_with("# ") && !t.starts_with("- ")
}

/// True when `line` continues a list item after a blank line (indented body text).
fn list_item_indented_continuation(line: &str) -> bool {
    line.starts_with(char::is_whitespace) && list_item_continuation(line)
}

/// Splits a block into `# Name` sections with their `- ` items.
fn sections(block: &Block) -> Vec<Section> {
    let mut out: Vec<Section> = Vec::new();
    let mut list_item_open = false;
    let mut after_blank = false;
    for (offset, line) in block.lines.iter().enumerate() {
        let t = line.trim();
        if t.is_empty() {
            after_blank = true;
            continue;
        }
        if let Some(name) = t.strip_prefix("# ") {
            list_item_open = false;
            after_blank = false;
            out.push(Section {
                name: name.trim().to_string(),
                items: Vec::new(),
            });
        } else if let (Some(item), Some(section)) = (t.strip_prefix("- "), out.last_mut()) {
            list_item_open = true;
            after_blank = false;
            section
                .items
                .push((block.start + offset, item.trim().to_string()));
        } else if let Some(section) = out.last_mut()
            && list_item_open
            && list_item_continuation(line)
            && (!after_blank || list_item_indented_continuation(line))
            && let Some((_, item)) = section.items.last_mut()
        {
            after_blank = false;
            item.push(' ');
            item.push_str(t);
        } else {
            list_item_open = false;
            after_blank = false;
        }
    }
    out
}

/// The path token of a list item: up to the first space or `(`, without backticks or anchor.
fn item_path(item: &str) -> String {
    let token: String = item
        .trim()
        .trim_start_matches('`')
        .chars()
        .take_while(|c| !c.is_whitespace() && *c != '(')
        .collect();
    let token = token.trim_matches('`').trim_end_matches(',');
    token.split('#').next().unwrap_or("").to_string()
}

/// Every engine command id from `crates/engine/src/lib.rs` (`commands()`).
fn engine_command_ids() -> BTreeSet<String> {
    pcbcraft_engine::commands()
        .into_iter()
        .map(|spec| spec.id.to_string())
        .collect()
}

/// Top-level folders that mark a word without a file extension as a directory path, not prose like `I/O`.
const REPO_PATH_PREFIXES: &[&str] = &[
    ".cargo/",
    ".changes/",
    ".cursor/",
    ".github/",
    "apps/",
    "assets/",
    "crates/",
    "docs/",
    "examples/",
    "packaging/",
    "site/",
    "vendor/",
    "xtask/",
];

/// Trailing punctuation stripped before classifying a dependency token.
fn normalized_path_token(token: &str) -> String {
    token
        .trim()
        .trim_matches('`')
        .trim_end_matches(['.', ',', ';', ':'])
        .split('#')
        .next()
        .unwrap_or("")
        .to_string()
}

/// True when `ext` is a normal repo file suffix, not an engine command segment like `add`.
pub(crate) fn repo_file_extension(ext: &str) -> bool {
    matches!(
        ext,
        "rs" | "md"
            | "toml"
            | "json"
            | "yaml"
            | "yml"
            | "lock"
            | "svg"
            | "html"
            | "sh"
            | "py"
            | "txt"
            | "png"
    )
}

/// True when `token` is a listed engine command id (`track.add`), not a repo path.
fn command_name_token(token: &str, command_ids: &BTreeSet<String>) -> bool {
    let t = token.trim().trim_matches('`');
    let t = t.trim_end_matches(['.', '!', '?', ':', ';', ',']);
    if !t.contains('.') || t.contains('/') || t.starts_with('.') {
        return false;
    }
    if !t
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '.')
    {
        return false;
    }
    command_ids.contains(t)
}

/// True when `token` has a file extension, with or without a directory in front, and is not a command id.
fn file_path_token(token: &str, command_ids: &BTreeSet<String>) -> bool {
    let t = normalized_path_token(token);
    !command_name_token(&t, command_ids)
        && Path::new(&t).extension().is_some_and(|ext| !ext.is_empty())
}

/// True when a word in prose or parentheses is a file, or a path under a known top-level folder.
fn prose_path_token(token: &str, command_ids: &BTreeSet<String>) -> bool {
    let t = normalized_path_token(token);
    file_path_token(&t, command_ids)
        || REPO_PATH_PREFIXES
            .iter()
            .any(|prefix| t.starts_with(prefix))
}

/// True when the first token of a clause is a path: any file, or anything with a `/`.
fn dependency_path_token(token: &str, command_ids: &BTreeSet<String>) -> bool {
    file_path_token(token, command_ids) || token.contains('/')
}

/// Splits a list item on commas and ` and ` not inside parentheses.
fn depth_zero_clauses(item: &str) -> Vec<String> {
    let mut depth = 0i32;
    let mut parts: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut byte_i = 0usize;
    while byte_i < item.len() {
        if depth == 0 && item[byte_i..].starts_with(" and ") {
            parts.push(current.clone());
            current.clear();
            byte_i += 5;
            continue;
        }
        let Some(ch) = item[byte_i..].chars().next() else {
            break;
        };
        let ch_len = ch.len_utf8();
        match ch {
            '(' => {
                depth += 1;
                current.push(ch);
            }
            ')' => {
                depth = depth.saturating_sub(1);
                current.push(ch);
            }
            ',' if depth == 0 => {
                parts.push(current.clone());
                current.clear();
            }
            _ => current.push(ch),
        }
        byte_i += ch_len;
    }
    parts.push(current);
    parts
        .into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// Paths named inside `(...)` on a dependency list item, for example `also a.rs, crates/b`.
fn parenthetical_path_tokens(item: &str, command_ids: &BTreeSet<String>) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut inner = String::new();
    for c in item.chars() {
        match c {
            '(' => {
                if depth == 0 {
                    inner.clear();
                } else {
                    inner.push(c);
                }
                depth += 1;
            }
            ')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    for fragment in inner.split(',') {
                        for word in fragment.split_whitespace() {
                            let word = word.trim_end_matches(',');
                            let token = list_item_word_token(word);
                            if prose_path_token(&token, command_ids) {
                                out.push(token);
                                break;
                            }
                        }
                    }
                    inner.clear();
                } else {
                    inner.push(c);
                }
            }
            _ if depth > 0 => inner.push(c),
            _ => {}
        }
    }
    out
}

/// One whitespace token from a dependency list item, without backticks or trailing punctuation.
fn list_item_word_token(word: &str) -> String {
    word.trim_matches('`')
        .trim_matches(|c: char| c == '(' || c == ')' || c == ',')
        .trim_end_matches(['.', '!', '?', ':', ';'])
        .split('#')
        .next()
        .unwrap_or("")
        .to_string()
}

/// Files with a `/` and known repo directories, anywhere in the item text.
fn slash_path_tokens(item: &str, command_ids: &BTreeSet<String>) -> Vec<String> {
    let mut out = Vec::new();
    for word in item.split_whitespace() {
        let token = list_item_word_token(word);
        if token.contains('/') && prose_path_token(&token, command_ids) {
            out.push(token);
        }
    }
    out
}

/// The first token of a list item, then every other path on it, so a path after a command id is found.
fn dependency_list_path_tokens(item: &str, command_ids: &BTreeSet<String>) -> Vec<String> {
    let primary = item_path(item);
    let mut seen = BTreeSet::from([normalized_path_token(&primary)]);
    let mut paths = vec![primary];
    for token in slash_path_tokens(item, command_ids)
        .into_iter()
        .chain(parenthetical_path_tokens(item, command_ids))
    {
        let path = normalized_path_token(&token);
        if seen.insert(path.clone()) {
            paths.push(path);
        }
    }
    paths
}

/// True when the item names more than one path on one line.
fn item_lists_multiple_paths(item: &str, command_ids: &BTreeSet<String>) -> bool {
    let mut path_count = 0usize;
    for clause in depth_zero_clauses(item) {
        let p = item_path(&clause);
        if dependency_path_token(&p, command_ids) {
            path_count += 1;
        }
    }
    path_count += parenthetical_path_tokens(item, command_ids).len();
    path_count = path_count.max(slash_path_tokens(item, command_ids).len());
    path_count > 1
}

fn push_path_existence_error(
    errors: &mut Vec<String>,
    file: &str,
    line: usize,
    path: &str,
    exists: &dyn Fn(&str) -> bool,
    command_ids: &BTreeSet<String>,
) {
    if command_name_token(path, command_ids) {
        return;
    }
    if !path.contains('/') && Path::new(path).extension().is_none() {
        errors.push(format!(
            "{file}:{line}: `{path}` is not a repo-root relative path"
        ));
    } else if !exists(path) {
        errors.push(format!("{file}:{line}: path does not exist: {path}"));
    }
}

/// Check (a): `Contract:` paths and `# Dependencies` and `# Implementations` items exist.
fn check_paths(
    file: &str,
    blocks: &[Block],
    exists: &dyn Fn(&str) -> bool,
    command_ids: &BTreeSet<String>,
) -> Vec<String> {
    let mut errors = Vec::new();
    for block in blocks {
        for (offset, text) in block.lines.iter().enumerate() {
            if let Some(rest) = text.trim().strip_prefix("Contract:") {
                let token = rest.split_whitespace().next().unwrap_or("");
                push_path_existence_error(
                    &mut errors,
                    file,
                    block.start + offset,
                    token.trim_matches('`').trim_end_matches(','),
                    exists,
                    command_ids,
                );
            }
        }
        for section in sections(block) {
            if section.name == "Dependencies" || section.name == "Implementations" {
                for (line, item) in section.items {
                    if item != "none yet" {
                        if item_lists_multiple_paths(&item, command_ids) {
                            errors.push(format!(
                                "{file}:{line}: use one path per line; split the list item"
                            ));
                        } else {
                            for path in dependency_list_path_tokens(&item, command_ids) {
                                push_path_existence_error(
                                    &mut errors,
                                    file,
                                    line,
                                    &path,
                                    exists,
                                    command_ids,
                                );
                            }
                        }
                    }
                }
            }
        }
    }
    errors
}

/// The trait name of an `impl ... Trait for X` line, if the line is one.
fn impl_trait_name(line: &str) -> Option<String> {
    let t = line.trim();
    let t = t.strip_prefix("unsafe ").unwrap_or(t);
    let rest = t.strip_prefix("impl")?;
    let mut rest = rest;
    if rest.starts_with('<') {
        let mut depth = 0usize;
        let mut end = None;
        for (i, c) in rest.char_indices() {
            match c {
                '<' => depth += 1,
                '>' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        end = Some(i + 1);
                        break;
                    }
                }
                _ => {}
            }
        }
        rest = rest.get(end?..)?;
    } else if !rest.starts_with(' ') {
        return None;
    }
    let (left, _) = rest.split_once(" for ")?;
    let left = left.trim().trim_start_matches('!');
    let last = left.rsplit("::").next().unwrap_or(left);
    let name: String = last
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .collect();
    (!name.is_empty()).then_some(name)
}

/// Finds public traits, plus `pub fn commands` in the engine lib, in one file.
fn find_traits(file: &str, text: &str) -> Vec<TraitDef> {
    let mut blocks = parse_blocks(text);
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let t = line.trim_start();
        let name = t
            .strip_prefix("pub trait ")
            .or_else(|| t.strip_prefix("pub unsafe trait "))
            .map(|rest| {
                rest.chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '_')
                    .collect::<String>()
            })
            .or_else(|| {
                (file == ENGINE_LIB && t.starts_with("pub fn commands(")).then(|| "commands".into())
            });
        if let Some(name) = name {
            let pos = blocks.iter().position(|b| b.after_line == i + 1);
            out.push(TraitDef {
                file: file.to_string(),
                line: i + 1,
                name,
                block: pos.map(|p| blocks.swap_remove(p)),
            });
        }
    }
    out
}

/// Finds every `impl Trait for X` in one file.
fn find_impls(file: &str, text: &str) -> Vec<ImplSite> {
    let mut blocks = parse_blocks(text);
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        if let Some(trait_name) = impl_trait_name(line) {
            let pos = blocks.iter().position(|b| b.after_line == i + 1);
            out.push(ImplSite {
                file: file.to_string(),
                line: i + 1,
                trait_name,
                block: pos.map(|p| blocks.swap_remove(p)),
            });
        }
    }
    out
}

/// Whether a path sits under a `tests/` directory.
fn is_test_path(path: &str) -> bool {
    path.starts_with("tests/") || path.contains("/tests/")
}

/// Check (b): trait implementation lists, `Contract:` lines and the registry list.
fn check_traits(defs: &[TraitDef], impls: &[ImplSite], pending: &BTreeSet<String>) -> Vec<String> {
    let mut errors = Vec::new();
    for def in defs.iter().filter(|d| !pending.contains(&d.name)) {
        let here = format!("{}:{}", def.file, def.line);
        let section = def
            .block
            .as_ref()
            .map(sections)
            .and_then(|s| s.into_iter().find(|s| s.name == "Implementations"));
        let Some(section) = section else {
            errors.push(format!(
                "{here}: `{}` has no # Implementations section",
                def.name
            ));
            continue;
        };
        if def.name == "commands" {
            continue;
        }
        let none_yet = section.items.iter().any(|(_, t)| t == "none yet");
        let listed: BTreeSet<String> = section
            .items
            .iter()
            .filter(|(_, t)| t != "none yet")
            .map(|(_, t)| item_path(t))
            .filter(|p| !is_test_path(p))
            .collect();
        let actual: BTreeSet<String> = impls
            .iter()
            .filter(|i| i.trait_name == def.name && !is_test_path(&i.file))
            .map(|i| i.file.clone())
            .collect();
        if none_yet && !actual.is_empty() {
            errors.push(format!(
                "{here}: `{}` says none yet but is implemented in {}",
                def.name,
                actual.iter().cloned().collect::<Vec<_>>().join(", ")
            ));
        }
        if !none_yet && actual.is_empty() && listed.is_empty() {
            errors.push(format!(
                "{here}: `{}` has no implementations; the list must be `none yet`",
                def.name
            ));
        }
        for path in listed.difference(&actual) {
            errors.push(format!(
                "{here}: `{}` lists {path} but no `impl {} for` is there",
                def.name, def.name
            ));
        }
        if !none_yet {
            for path in actual.difference(&listed) {
                errors.push(format!(
                    "{here}: `{}` is implemented in {path} but not listed",
                    def.name
                ));
            }
        }
        for site in impls
            .iter()
            .filter(|i| i.trait_name == def.name && !is_test_path(&i.file))
        {
            let wanted = format!("Contract: {}", def.file);
            let ok = site
                .block
                .as_ref()
                .is_some_and(|b| b.lines.iter().any(|l| l.trim().trim_matches('`') == wanted));
            if !ok {
                errors.push(format!(
                    "{}:{}: impl of `{}` needs a doc line `{wanted}`",
                    site.file, site.line, def.name
                ));
            }
        }
    }
    errors
}

/// Whether a markdown link target is external or non-file (skip resolution).
fn link_target_skipped(target: &str) -> bool {
    let t = target.trim();
    t.is_empty()
        || t.starts_with('#')
        || t.starts_with("http://")
        || t.starts_with("https://")
        || t.starts_with("mailto:")
}

/// Repo-root path from a relative markdown link target, without a `#anchor` suffix.
fn link_target_path(target: &str) -> String {
    let t = target.trim().trim_matches('<').trim_matches('>');
    t.split('#').next().unwrap_or("").to_string()
}

/// Every `(line, target)` for `](relative)` markdown links in `text`.
fn relative_markdown_link_targets(text: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let line_no = i + 1;
        let bytes = line.as_bytes();
        let mut j = 0usize;
        while j + 2 < bytes.len() {
            if bytes[j] == b']' && bytes[j + 1] == b'(' {
                let start = j + 2;
                let mut k = start;
                while k < bytes.len() && bytes[k] != b')' {
                    k += 1;
                }
                if k < bytes.len() {
                    let target = line.get(start..k).unwrap_or("").to_string();
                    if !link_target_skipped(&target) {
                        out.push((line_no, target));
                    }
                }
                j = k.saturating_add(1);
            } else {
                j += 1;
            }
        }
    }
    out
}

/// Check (c): relative links in CONTRIBUTING.md, README.md and AGENTS.md exist.
fn check_root_doc_links(root: &Path) -> Vec<String> {
    let mut errors = Vec::new();
    for file in ROOT_DOC_LINK_FILES {
        let path = root.join(file);
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => {
                errors.push(format!("{file}: {e}"));
                continue;
            }
        };
        for (line, target) in relative_markdown_link_targets(&text) {
            let rel = link_target_path(&target);
            if rel.is_empty() {
                continue;
            }
            if !root.join(&rel).exists() {
                errors.push(format!("{file}:{line}: link target does not exist: {rel}"));
            }
        }
    }
    errors
}

/// AGENTS.md size, banned headings and the pre-edit lines.
fn check_agents(text: &str) -> Vec<String> {
    let mut errors = Vec::new();
    let count = text.lines().count();
    if count > AGENTS_MAX_LINES {
        errors.push(format!(
            "AGENTS.md:1: {count} lines, the limit is {AGENTS_MAX_LINES}"
        ));
    }
    for (i, line) in text.lines().enumerate() {
        if !line.starts_with('#') {
            continue;
        }
        let head = line.trim_start_matches('#').trim().to_lowercase();
        let banned = ["business rules", "rules"].iter().any(|b| {
            head.strip_prefix(b)
                .is_some_and(|rest| !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_'))
        });
        if banned {
            errors.push(format!(
                "AGENTS.md:{}: business rules belong in the file or contract docs, not here",
                i + 1
            ));
        }
    }
    let pre = text.lines().filter(|l| l.contains("Pre-edit:")).count();
    if pre < AGENTS_MIN_PRE_EDIT {
        errors.push(format!(
            "AGENTS.md:1: needs {AGENTS_MIN_PRE_EDIT} `Pre-edit:` lines, found {pre}"
        ));
    }
    errors
}

/// Markers for test-run stopping rules in AGENTS.md.
const AGENTS_TEST_RUN_MARKERS: &[&str] = &[
    "question it answers",
    "stopping condition",
    "Do not repeat expensive runs",
    "output looks clean",
];

/// Markers for failure-path review rules in AGENTS.md.
const AGENTS_FAILURE_PATH_MARKERS: &[&str] = &[
    "blocking I/O",
    "concurrency",
    "shared state",
    "stalls",
    "full queues",
    "disconnects",
    "overlapping operations",
    "covered by tests",
    "only read in review",
];

/// Full sentences from `pcbcraft-tests.mdc` that must not be copied into AGENTS.md.
const AGENTS_BANNED_TEST_RULE_COPIES: &[&str] = &[
    "Anything a user does gets an end-to-end test",
    "Tests never touch the network",
    "Every generated output (Gerber, drill, placement, BOM)",
];

fn agents_missing_markers(text: &str, markers: &[&str], topic: &str) -> Vec<String> {
    let lower = text.to_lowercase();
    markers
        .iter()
        .filter(|m| !lower.contains(&m.to_lowercase()))
        .map(|m| format!("AGENTS.md:1: missing {topic} guidance: `{m}`"))
        .collect()
}

/// Test-run question, stopping condition, and no cosmetic reruns.
fn check_agents_test_run_guidance(text: &str) -> Vec<String> {
    agents_missing_markers(text, AGENTS_TEST_RUN_MARKERS, "test-run")
}

/// Failure-path review for blocking I/O, concurrency and shared state.
fn check_agents_failure_path_guidance(text: &str) -> Vec<String> {
    agents_missing_markers(text, AGENTS_FAILURE_PATH_MARKERS, "failure-path")
}

/// AGENTS.md must not repeat long guidance already in the tests rule file.
fn check_agents_not_duplicating_test_rules(agents: &str, tests_mdc: &str) -> Vec<String> {
    let mut errors = Vec::new();
    for phrase in AGENTS_BANNED_TEST_RULE_COPIES {
        if agents.contains(phrase) {
            errors.push(format!(
                "AGENTS.md:1: duplicates pcbcraft-tests.mdc guidance: `{phrase}`"
            ));
        }
    }
    let mut seen = BTreeSet::new();
    for line in agents.lines() {
        let t = line.trim();
        if t.len() < 40 || !t.starts_with('-') {
            continue;
        }
        if !seen.insert(t.to_string()) {
            errors.push(format!("AGENTS.md:1: duplicate bullet: `{t}`"));
        }
    }
    if tests_mdc.contains("Known flaky tests") && agents.contains("Known flaky tests") {
        errors.push(
            "AGENTS.md:1: flaky-test rerun guidance belongs in pcbcraft-tests.mdc, not here".into(),
        );
    }
    errors
}

fn check_agents_workflow_guidance(agents: &str, tests_mdc: &str) -> Vec<String> {
    let mut errors = check_agents_test_run_guidance(agents);
    errors.extend(check_agents_failure_path_guidance(agents));
    errors.extend(check_agents_not_duplicating_test_rules(agents, tests_mdc));
    errors
}

/// Lines in a block that count toward the soft length limit.
/// List items under `# Implementations` are omitted; a command registry may list many files.
fn block_lines_for_length_warning(block: &Block) -> usize {
    let mut in_implementations = false;
    let mut skipping_impl_item = false;
    let mut count = 0usize;
    for line in &block.lines {
        let t = line.trim();
        if t.is_empty() {
            skipping_impl_item = false;
            count += 1;
            continue;
        }
        if let Some(name) = t.strip_prefix("# ") {
            in_implementations = name.trim().eq_ignore_ascii_case("Implementations");
            skipping_impl_item = false;
            count += 1;
            continue;
        }
        if in_implementations && t.starts_with("- ") {
            skipping_impl_item = true;
            continue;
        }
        if in_implementations && skipping_impl_item && list_item_continuation(line) {
            continue;
        }
        skipping_impl_item = false;
        count += 1;
    }
    count
}

/// Warnings for doc blocks longer than the soft limit; these never fail the check.
fn long_block_warnings(file: &str, blocks: &[Block]) -> Vec<String> {
    blocks
        .iter()
        .filter(|b| block_lines_for_length_warning(b) > LONG_BLOCK_LINES)
        .map(|b| {
            let n = block_lines_for_length_warning(b);
            format!(
                "docs-check: warning: {file}:{} block has {} lines",
                b.start, n
            )
        })
        .collect()
}

impl Ratchet {
    /// Parses the ratchet file line by line: `[section]`, `name = value` and `#` comments.
    pub fn parse(text: &str) -> Result<Ratchet, String> {
        let mut section = String::new();
        let mut missing_docs = BTreeMap::new();
        let mut pending = BTreeSet::new();
        let mut guide_unmentioned = false;
        for (i, line) in text.lines().enumerate() {
            let t = line.trim();
            if t.is_empty() || t.starts_with('#') {
                continue;
            }
            if let Some(name) = t.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
                section = name.trim().to_string();
                continue;
            }
            let (key, value) = t
                .split_once('=')
                .ok_or_else(|| format!("{RATCHET_FILE}:{}: expected name = value", i + 1))?;
            let (key, value) = (key.trim().to_string(), value.trim());
            match section.as_str() {
                "missing_docs" => {
                    let n = value
                        .parse::<u64>()
                        .map_err(|_| format!("{RATCHET_FILE}:{}: not a number: {value}", i + 1))?;
                    missing_docs.insert(key, n);
                }
                "pending_traits" => {
                    if value == "true" {
                        pending.insert(key);
                    }
                }
                "guide_coverage" => {
                    if key == "unmentioned" {
                        guide_unmentioned = true;
                    }
                    value
                        .parse::<u64>()
                        .map_err(|_| format!("{RATCHET_FILE}:{}: not a number: {value}", i + 1))?;
                }
                _ => return Err(format!("{RATCHET_FILE}:{}: unknown section", i + 1)),
            }
        }
        if !guide_unmentioned {
            return Err(format!(
                "{RATCHET_FILE}: [guide_coverage] needs unmentioned = <number>"
            ));
        }
        Ok(Ratchet {
            lines: text.lines().map(str::to_string).collect(),
            missing_docs,
            pending,
        })
    }

    /// The file text, identical to what was parsed unless counts were set.
    pub fn render(&self) -> String {
        let mut out = self.lines.join("\n");
        out.push('\n');
        out
    }

    /// Rewrites the `[missing_docs]` numbers from a fresh count, adding crates that are new.
    pub fn set_counts(&mut self, counts: &BTreeMap<String, u64>) {
        let mut in_section = false;
        let mut last_entry = None;
        for (i, line) in self.lines.iter_mut().enumerate() {
            let t = line.trim().to_string();
            if t.starts_with('[') {
                in_section = t == "[missing_docs]";
            } else if let (true, Some((key, _))) = (in_section, t.split_once('=')) {
                let key = key.trim().to_string();
                *line = format!("{key} = {}", counts.get(&key).copied().unwrap_or(0));
                last_entry = Some(i);
            }
        }
        let known: BTreeSet<String> = self.missing_docs.keys().cloned().collect();
        let at = last_entry.map_or(self.lines.len(), |i| i + 1);
        let added: Vec<String> = counts
            .iter()
            .filter(|(k, _)| !known.contains(*k))
            .map(|(name, n)| format!("{name} = {n}"))
            .collect();
        self.lines.splice(at..at, added);
        for (name, n) in counts {
            self.missing_docs.insert(name.clone(), *n);
        }
        for (name, n) in self.missing_docs.iter_mut() {
            if !counts.contains_key(name) {
                *n = 0;
            }
        }
    }
}

/// Check (d), pure part: compares fresh counts with the ratchet. Returns (errors, notices).
fn check_ratchet(
    counts: &BTreeMap<String, u64>,
    ratchet: &BTreeMap<String, u64>,
) -> (Vec<String>, Vec<String>) {
    let mut errors = Vec::new();
    let mut notices = Vec::new();
    for (name, n) in counts {
        match ratchet.get(name) {
            None => errors.push(format!(
                "{RATCHET_FILE}: {name} has {n} missing-docs warnings and no ratchet entry"
            )),
            Some(max) if n > max => errors.push(format!(
                "{RATCHET_FILE}: {name} has {n} missing-docs warnings, the ratchet allows {max}"
            )),
            _ => {}
        }
    }
    for (name, max) in ratchet {
        let n = counts.get(name).copied().unwrap_or(0);
        if n < *max {
            notices.push(format!(
                "docs-check: {name} is down to {n}, lower the ratchet"
            ));
        }
    }
    (errors, notices)
}

/// The crate name from a cargo `package_id`, in the old or the new format.
fn crate_from_package_id(id: &str) -> Option<String> {
    if let Some((_, tail)) = id.split_once('#') {
        if let Some((name, _)) = tail.split_once('@') {
            return Some(name.to_string());
        }
        let dir = id.split('#').next()?.rsplit('/').next()?;
        return Some(dir.to_string());
    }
    id.split_whitespace().next().map(str::to_string)
}

/// Counts `missing_docs` compiler messages per crate in cargo's JSON output.
fn parse_missing_docs(stdout: &str) -> BTreeMap<String, u64> {
    let mut counts = BTreeMap::new();
    for line in stdout.lines() {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        let code = value
            .pointer("/message/code/code")
            .and_then(serde_json::Value::as_str);
        if value.get("reason").and_then(serde_json::Value::as_str) != Some("compiler-message")
            || code != Some("missing_docs")
        {
            continue;
        }
        // A patched copy of a third-party crate under vendor/ is not ours to document.
        if value
            .get("package_id")
            .and_then(serde_json::Value::as_str)
            .is_some_and(|id| id.contains("/vendor/"))
        {
            continue;
        }
        let name = value
            .get("package_id")
            .and_then(serde_json::Value::as_str)
            .and_then(crate_from_package_id);
        if let Some(name) = name {
            *counts.entry(name).or_insert(0) += 1;
        }
    }
    counts
}

/// Runs cargo check with `-W missing_docs` in its own target dir and counts the warnings.
fn count_missing_docs(root: &Path) -> Result<BTreeMap<String, u64>, String> {
    let existing = std::env::var("RUSTFLAGS").unwrap_or_default();
    let flags = format!("{existing} -W missing_docs");
    let args = [
        "check",
        "--workspace",
        "--lib",
        "--locked",
        "--message-format",
        "json",
    ];
    println!("+ cargo {} (RUSTFLAGS={flags})", args.join(" "));
    let output = Command::new("cargo")
        .args(args)
        .env("RUSTFLAGS", flags.trim())
        .env("CARGO_TARGET_DIR", root.join("target").join("doc-check"))
        .current_dir(root)
        .output()
        .map_err(|e| format!("cargo check: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "cargo check failed:\n{}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    Ok(parse_missing_docs(&String::from_utf8_lossy(&output.stdout)))
}

/// Paths under `# Implementations` on one named trait, excluding `none yet` and test-only paths.
fn trait_listed_impl_paths(text: &str, file: &str, trait_name: &str) -> Vec<String> {
    let Some(def) = find_traits(file, text)
        .into_iter()
        .find(|d| d.name == trait_name)
    else {
        return Vec::new();
    };
    let Some(block) = def.block else {
        return Vec::new();
    };
    let Some(section) = sections(&block)
        .into_iter()
        .find(|s| s.name == "Implementations")
    else {
        return Vec::new();
    };
    section
        .items
        .iter()
        .filter(|(_, t)| t.as_str() != "none yet")
        .map(|(_, t)| item_path(t))
        .filter(|p| !p.is_empty() && !is_test_path(p))
        .collect()
}

const CONTRACTS_HEADING: &str = "## Contracts in PCBCraft";

/// Body of docs/doc-standard.md under `## Contracts in PCBCraft`, up to the next `## ` heading.
fn doc_standard_contracts_section(standard: &str) -> &str {
    let Some(idx) = standard.find(CONTRACTS_HEADING) else {
        return "";
    };
    let rest = &standard[idx + CONTRACTS_HEADING.len()..];
    match rest.find("\n## ") {
        Some(end) => &rest[..end],
        None => rest,
    }
}

/// README and docs index link the standard; its Contracts section names every path
/// listed on `PartSource` and `ChatBackend` in the trait doc blocks.
pub fn check_doc_standard_markdown(
    readme: &str,
    docs_index: &str,
    standard: &str,
    sources_rs: &str,
    backend_rs: &str,
) -> Vec<String> {
    let mut errors = Vec::new();
    if !readme.contains(DOC_STANDARD_MD) {
        errors.push(format!("{README_MD}: does not link {DOC_STANDARD_MD}"));
    }
    if !docs_index.contains("doc-standard.md") {
        errors.push(format!("{DOCS_README_MD}: does not link doc-standard.md"));
    }
    let contracts = doc_standard_contracts_section(standard);
    if contracts.is_empty() {
        errors.push(format!(
            "{DOC_STANDARD_MD}: missing `{CONTRACTS_HEADING}` section"
        ));
    }
    for (name, text, file) in [
        ("PartSource", sources_rs, SOURCES_RS),
        ("ChatBackend", backend_rs, BACKEND_RS),
    ] {
        for path in trait_listed_impl_paths(text, file, name) {
            if !contracts.contains(&path) {
                errors.push(format!(
                    "{DOC_STANDARD_MD}: Contracts section missing {path} listed under `{name}` # Implementations in {file}"
                ));
            }
        }
    }
    errors
}

/// True when the shot catalog calls into `e2e_session` via a crate path or a `use` import.
fn shot_catalog_text_uses_e2e_session(text: &str) -> bool {
    if text.contains("crate::e2e_session::") {
        return true;
    }
    text.contains("use crate::e2e_session") && text.contains("e2e_session::")
}

/// True when a Rust file imports another in-repo crate module (not `std`, `core`, or `alloc`).
fn module_uses_other_repo_crates(text: &str) -> bool {
    text.lines().any(|line| {
        let t = line.trim();
        let Some(rest) = t.strip_prefix("use ") else {
            return false;
        };
        let head = rest.split([',', '{', ':']).next().unwrap_or(rest).trim();
        head.starts_with("crate::") || head.starts_with("super::") || head.starts_with("pcbcraft_")
    })
}

/// The user config module documents importers, not upstream files; its header stays without `# Dependencies` until it gains crate imports.
fn check_user_config_dependencies(rel: &str, text: &str) -> Vec<String> {
    if rel != USER_CONFIG_RS {
        return Vec::new();
    }
    if module_uses_other_repo_crates(text) {
        return Vec::new();
    }
    let blocks = parse_blocks(text);
    let Some(header) = blocks.first() else {
        return Vec::new();
    };
    let deps = sections(header)
        .into_iter()
        .find(|s| s.name == "Dependencies");
    let Some(section) = deps else {
        return Vec::new();
    };
    if section.items.is_empty() {
        return Vec::new();
    }
    let line_no = section.items[0].0;
    vec![format!(
        "docs-check: {rel}:{line_no}: file header # Dependencies must list only upstream files or be absent when this module has no crate imports"
    )]
}

/// The shot catalog file header must list `e2e_session.rs` when `app_for` calls `private_config`.
fn check_shot_catalog_e2e_session_dependency(rel: &str, text: &str) -> Vec<String> {
    if rel != SHOT_CATALOG_RS {
        return Vec::new();
    }
    if !shot_catalog_text_uses_e2e_session(text) {
        return Vec::new();
    }
    let blocks = parse_blocks(text);
    let deps_section = blocks.iter().find_map(|block| {
        sections(block)
            .into_iter()
            .find(|s| s.name == "Dependencies")
    });
    let deps_text: String = deps_section
        .as_ref()
        .map(|s| {
            s.items
                .iter()
                .map(|(_, t)| t.as_str())
                .collect::<Vec<_>>()
                .join(" ")
        })
        .unwrap_or_default();
    let line_no = deps_section
        .and_then(|s| s.items.first().map(|(n, _)| *n))
        .unwrap_or(1);
    if deps_text.contains(E2E_SESSION_RS) {
        return Vec::new();
    }
    vec![format!(
        "docs-check: {rel}:{line_no}: file header # Dependencies must list {E2E_SESSION_RS} (`private_config`)"
    )]
}

/// Path and shot-catalog dependency checks for one Rust source file.
fn per_file_doc_check_errors(
    rel: &str,
    text: &str,
    exists: &dyn Fn(&str) -> bool,
    command_ids: &BTreeSet<String>,
) -> Vec<String> {
    let blocks = parse_blocks(text);
    let mut errors = Vec::new();
    errors.extend(check_paths(rel, &blocks, exists, command_ids));
    errors.extend(check_user_config_dependencies(rel, text));
    errors.extend(check_shot_catalog_e2e_session_dependency(rel, text));
    errors
}

/// Entry point: runs the six checks; `--static` skips (5), `--write-ratchet` rewrites the counts.
pub fn run(args: &[String]) -> Result<(), String> {
    let root = crate::root()?;
    let mut paths = Vec::new();
    for dir in ["crates", "apps", "xtask"] {
        crate::rust_files(&root.join(dir), &mut paths)?;
    }
    paths.sort();
    let mut files = Vec::new();
    for path in paths {
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let rel = path
            .strip_prefix(&root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        files.push((rel, text));
    }
    let ratchet_path = root.join(RATCHET_FILE);
    let mut ratchet = Ratchet::parse(
        &std::fs::read_to_string(&ratchet_path)
            .map_err(|e| format!("{}: {e}", ratchet_path.display()))?,
    )?;
    let exists = |p: &str| root.join(p).exists();
    let command_ids = engine_command_ids();
    let mut errors = Vec::new();
    let (mut defs, mut impls) = (Vec::new(), Vec::new());
    for (rel, text) in &files {
        let blocks = parse_blocks(text);
        errors.extend(per_file_doc_check_errors(rel, text, &exists, &command_ids));
        for warning in long_block_warnings(rel, &blocks) {
            eprintln!("{warning}");
        }
        defs.extend(find_traits(rel, text));
        impls.extend(find_impls(rel, text));
    }
    errors.extend(check_traits(&defs, &impls, &ratchet.pending));
    if let Err(message) = crate::doc_issue_refs::check(&root) {
        errors.push(message);
    }
    if let Err(message) = crate::wcag_doc::check(&root) {
        errors.push(message);
    }
    if let Err(message) = crate::doc_cosim_interface::check(&root) {
        errors.push(message);
    }
    if let Err(message) = crate::doc_cosim_protocol::check(&root) {
        errors.push(message);
    }
    if let Err(message) = crate::doc_hitl_serial_usb::check(&root) {
        errors.push(message);
    }
    if let Err(message) = crate::doc_simulation_decision::check(&root) {
        errors.push(message);
    }
    let readme =
        std::fs::read_to_string(root.join(README_MD)).map_err(|e| format!("{README_MD}: {e}"))?;
    let docs_index = std::fs::read_to_string(root.join(DOCS_README_MD))
        .map_err(|e| format!("{DOCS_README_MD}: {e}"))?;
    let standard = std::fs::read_to_string(root.join(DOC_STANDARD_MD))
        .map_err(|e| format!("{DOC_STANDARD_MD}: {e}"))?;
    let sources_rs = files
        .iter()
        .find(|(rel, _)| rel == SOURCES_RS)
        .map(|(_, t)| t.as_str())
        .unwrap_or("");
    let backend_rs = files
        .iter()
        .find(|(rel, _)| rel == BACKEND_RS)
        .map(|(_, t)| t.as_str())
        .unwrap_or("");
    errors.extend(check_doc_standard_markdown(
        &readme,
        &docs_index,
        &standard,
        sources_rs,
        backend_rs,
    ));
    errors.extend(check_root_doc_links(&root));
    let agents = std::fs::read_to_string(root.join("AGENTS.md")).map_err(|e| e.to_string())?;
    let tests_rules = std::fs::read_to_string(root.join(".cursor/rules/pcbcraft-tests.mdc"))
        .map_err(|e| e.to_string())?;
    errors.extend(check_agents(&agents));
    errors.extend(check_agents_workflow_guidance(&agents, &tests_rules));
    if !args.iter().any(|a| a == "--static") || args.iter().any(|a| a == "--write-ratchet") {
        let counts = count_missing_docs(&root)?;
        if args.iter().any(|a| a == "--write-ratchet") {
            ratchet.set_counts(&counts);
            std::fs::write(&ratchet_path, ratchet.render())
                .map_err(|e| format!("{}: {e}", ratchet_path.display()))?;
            println!("wrote {RATCHET_FILE}: {counts:?}");
        } else {
            let (bad, notices) = check_ratchet(&counts, &ratchet.missing_docs);
            errors.extend(bad);
            for notice in notices {
                println!("{notice}");
            }
        }
    }
    if errors.is_empty() {
        println!("documentation standard passed");
        Ok(())
    } else {
        for e in &errors {
            eprintln!("docs-check: {e}");
        }
        Err(format!("docs-check: {} problem(s)", errors.len()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHEET_TEXT_TOOL_RS: &str = "crates/ui-egui/src/sheet_text_tool.rs";

    /// Strips the `|` margin that keeps fixture lines from looking like real doc comments.
    fn fx(text: &str) -> String {
        text.lines()
            .map(|l| l.trim_start().strip_prefix('|').unwrap_or(l))
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn exists_in(known: &'static [&'static str]) -> impl Fn(&str) -> bool {
        move |p| known.contains(&p)
    }

    fn ids() -> BTreeSet<String> {
        engine_command_ids()
    }

    #[test]
    fn adjacent_inner_and_outer_doc_lines_are_two_blocks() {
        let text = fx("|//! Module header.\n\
             |//! # Dependencies\n\
             |//! - crates/geom/src/view.rs\n\
             |/// Transmission-line impedance models for printed traces.\n\
             |pub mod impedance {}");
        let blocks = parse_blocks(&text);
        assert_eq!(blocks.len(), 2);
        assert!(blocks[0].lines.iter().any(|l| l.contains("view.rs")));
        assert!(
            blocks[1]
                .lines
                .iter()
                .any(|l| l.contains("Transmission-line"))
        );
    }

    #[test]
    fn last_dependency_item_excludes_following_outer_doc_text() -> Result<(), String> {
        let text = fx("|//! # Dependencies\n\
             |//! - crates/geom/src/view.rs\n\
             |/// Transmission-line impedance models for printed traces.\n\
             |pub mod impedance {}");
        let inner = parse_blocks(&text)
            .into_iter()
            .find(|b| b.lines.iter().any(|l| l.starts_with("# Dependencies")))
            .ok_or("expected inner dependency block")?;
        let deps = sections(&inner);
        let section = deps
            .iter()
            .find(|s| s.name == "Dependencies")
            .ok_or("expected Dependencies section")?;
        if section.items.len() != 1 {
            return Err(format!(
                "expected one dependency item, got {}",
                section.items.len()
            ));
        }
        let (_, item) = &section.items[0];
        if !item.contains("view.rs") || item.contains("Transmission-line") {
            return Err(format!(
                "dependency item must not include outer doc text: {item:?}"
            ));
        }
        Ok(())
    }

    #[test]
    fn following_item_retains_its_own_doc_block() -> Result<(), String> {
        let text = fx("|//! # Dependencies\n\
             |//! - crates/geom/src/view.rs\n\
             |/// Transmission-line impedance models for printed traces.\n\
             |pub mod impedance {}");
        let blocks = parse_blocks(&text);
        let outer = blocks
            .iter()
            .find(|b| b.lines.iter().any(|l| l.contains("Transmission-line")))
            .ok_or("expected outer doc block after dependency list")?;
        if outer.lines.len() != 1 || outer.lines[0].contains("view.rs") {
            return Err("outer block should only contain the mod doc line".into());
        }
        Ok(())
    }

    fn traits_of(file: &str, text: &str) -> Vec<TraitDef> {
        find_traits(file, &fx(text))
    }

    const TRAIT_OK: &str = "
        |/// One catalogue.
        |///
        |/// # Implementations
        |/// - crates/a/src/lib.rs (`Fixture`)
        |/// - crates/a/tests/t.rs (`Counting`, test only)
        |pub trait Source {}";

    const IMPL_OK: &str = "
        |/// Contract: crates/a/src/lib.rs
        |impl Source for Fixture {}";

    #[test]
    fn path_check_flags_missing_contract_path() {
        let text = fx("|/// Contract: crates/a/src/gone.rs\n|impl X for Y {}");
        let bad = check_paths("f.rs", &parse_blocks(&text), &exists_in(&[]), &ids());
        assert_eq!(bad.len(), 1);
        assert!(
            bad.iter()
                .all(|m| m.contains("f.rs:1") && m.contains("does not exist"))
        );
        let ok = check_paths(
            "f.rs",
            &parse_blocks(&text),
            &exists_in(&["crates/a/src/gone.rs"]),
            &ids(),
        );
        assert!(ok.is_empty());
    }

    #[test]
    fn path_check_accepts_existing_dependency_and_anchor() {
        let text =
            fx("|//! Head.\n|//!\n|//! # Dependencies\n|//! - crates/a/src/lib.rs#item and more\n");
        let ok = check_paths(
            "f.rs",
            &parse_blocks(&text),
            &exists_in(&["crates/a/src/lib.rs"]),
            &ids(),
        );
        assert!(ok.is_empty());
        let bad = check_paths("f.rs", &parse_blocks(&text), &exists_in(&[]), &ids());
        assert_eq!(bad.len(), 1);
    }

    #[test]
    fn path_check_flags_dependency_without_slash() {
        let text = fx("|//! # Dependencies\n|//! - lib\n");
        let bad = check_paths("f.rs", &parse_blocks(&text), &exists_in(&["lib"]), &ids());
        assert_eq!(bad.len(), 1);
        assert!(
            bad.iter()
                .all(|m| m.contains("not a repo-root relative path"))
        );
        let text = fx("|//! # Dependencies\n|//! - Cargo.toml\n");
        assert!(
            check_paths(
                "f.rs",
                &parse_blocks(&text),
                &exists_in(&["Cargo.toml"]),
                &ids()
            )
            .is_empty()
        );
    }

    #[test]
    fn sections_joins_wrapped_list_item_lines() {
        let text = fx(
            "|//! # Dependencies\n|//! - crates/a/src/one.rs matches\n|//!   the board (`crates/a/src/two.rs`).\n",
        );
        let blocks = parse_blocks(&text);
        assert_eq!(blocks.len(), 1);
        let mut deps_items = Vec::new();
        for section in sections(&blocks[0]) {
            if section.name == "Dependencies" {
                deps_items = section.items;
                break;
            }
        }
        assert_eq!(deps_items.len(), 1);
        assert!(deps_items[0].1.contains("crates/a/src/two.rs"));
    }

    #[test]
    fn unindented_paragraph_after_blank_stays_outside_list_item() {
        let text = fx(
            "|//! # Dependencies\n|//! - crates/a/src/one.rs\n|//!\n|//! See also crates/a/src/two.rs.\n",
        );
        let blocks = parse_blocks(&text);
        let deps_items = sections(&blocks[0])
            .into_iter()
            .find(|s| s.name == "Dependencies")
            .map(|s| s.items)
            .unwrap_or_default();
        assert_eq!(deps_items.len(), 1);
        assert!(!deps_items[0].1.contains("crates/a/src/two.rs"));
        assert_eq!(deps_items[0].1, "crates/a/src/one.rs");
    }

    #[test]
    fn indented_second_paragraph_reports_missing_path() {
        let text = fx(
            "|//! # Dependencies\n|//! - crates/a/src/one.rs\n|//!\n|//!   also crates/a/src/gone.rs.\n",
        );
        let blocks = parse_blocks(&text);
        let deps_items = sections(&blocks[0])
            .into_iter()
            .find(|s| s.name == "Dependencies")
            .map(|s| s.items)
            .unwrap_or_default();
        assert_eq!(deps_items.len(), 1);
        assert!(deps_items[0].1.contains("crates/a/src/gone.rs"));
        let bad = check_paths(
            "f.rs",
            &blocks,
            &exists_in(&["crates/a/src/one.rs"]),
            &ids(),
        );
        assert_eq!(bad.len(), 1);
        assert!(bad[0].contains("one path per line") || bad[0].contains("does not exist"));
    }

    #[test]
    fn dependency_item_blank_line_then_paragraph_with_path_reports_no_error() {
        let text = fx(
            "|//! # Dependencies\n|//! - crates/a/src/one.rs\n|//!\n|//! See also crates/a/src/two.rs for wiring.\n",
        );
        let bad = check_paths(
            "f.rs",
            &parse_blocks(&text),
            &exists_in(&["crates/a/src/one.rs", "crates/a/src/two.rs"]),
            &ids(),
        );
        assert!(
            bad.is_empty(),
            "paragraph after a blank line must not merge into the dependency item: {bad:?}"
        );
    }

    #[test]
    fn wrapped_list_lines_without_blank_line_stay_joined_and_checked() {
        let text = fx(
            "|//! # Dependencies\n|//! - crates/a/src/one.rs matches\n|//!   crates/a/src/two.rs in prose.\n",
        );
        let blocks = parse_blocks(&text);
        let deps_items = sections(&blocks[0])
            .into_iter()
            .find(|s| s.name == "Dependencies")
            .map(|s| s.items)
            .unwrap_or_default();
        assert_eq!(deps_items.len(), 1);
        assert!(deps_items[0].1.contains("crates/a/src/two.rs"));
        let bad = check_paths(
            "f.rs",
            &blocks,
            &exists_in(&["crates/a/src/one.rs"]),
            &ids(),
        );
        assert_eq!(bad.len(), 1);
        assert!(bad[0].contains("one path per line"));
    }

    #[test]
    fn a_path_on_a_wrapped_dependency_line_is_checked() {
        let text = fx(
            "|//! # Dependencies\n|//! - crates/a/src/one.rs matches the board\n|//!   (`crates/a/src/gone.rs`, y up).\n",
        );
        let bad = check_paths(
            "f.rs",
            &parse_blocks(&text),
            &exists_in(&["crates/a/src/one.rs"]),
            &ids(),
        );
        assert_eq!(bad.len(), 1);
        assert!(bad[0].contains("one path per line"));
        let bad = check_paths(
            "f.rs",
            &parse_blocks(&text),
            &exists_in(&["crates/a/src/one.rs", "crates/a/src/gone.rs"]),
            &ids(),
        );
        assert_eq!(bad.len(), 1);
        assert!(bad[0].contains("one path per line"));
    }

    #[test]
    fn a_second_path_on_a_dependency_line_is_reported() {
        let text =
            fx("|//!\n|//! # Dependencies\n|//! - crates/a/src/one.rs, crates/a/src/two.rs\n");
        let bad = check_paths(
            "f.rs",
            &parse_blocks(&text),
            &exists_in(&["crates/a/src/one.rs", "crates/a/src/two.rs"]),
            &ids(),
        );
        assert_eq!(bad.len(), 1);
        assert!(
            bad.iter()
                .all(|m| m.contains("f.rs:3") && m.contains("one path per line"))
        );
    }

    #[test]
    fn prose_after_one_path_is_accepted() {
        let text = fx("|//! # Dependencies\n|//! - crates/a/src/lib.rs#item and more\n");
        let bad = check_paths(
            "f.rs",
            &parse_blocks(&text),
            &exists_in(&["crates/a/src/lib.rs"]),
            &ids(),
        );
        assert!(bad.is_empty());
    }

    #[test]
    fn prose_ending_in_a_period_after_one_path_is_accepted() {
        let text = fx("|//! # Dependencies\n|//! - crates/io/src/lib.rs for the file writes.\n");
        let bad = check_paths(
            "f.rs",
            &parse_blocks(&text),
            &exists_in(&["crates/io/src/lib.rs"]),
            &ids(),
        );
        assert!(bad.is_empty());
    }

    #[test]
    fn a_missing_second_path_on_one_line_is_not_skipped() {
        let text = fx("|//! # Dependencies\n|//! - crates/a/src/one.rs, crates/a/src/gone.rs\n");
        let bad = check_paths(
            "f.rs",
            &parse_blocks(&text),
            &exists_in(&["crates/a/src/one.rs"]),
            &ids(),
        );
        assert_eq!(bad.len(), 1);
        assert!(bad[0].contains("one path per line"));
    }

    #[test]
    fn a_bare_rs_name_after_and_on_a_dependency_line_is_reported() {
        let text = fx(
            "|//!\n|//! # Dependencies\n|//! - crates/ui-egui/src/library.rs and authoring.rs (callers)\n",
        );
        let bad = check_paths(
            "f.rs",
            &parse_blocks(&text),
            &exists_in(&[
                "crates/ui-egui/src/library.rs",
                "crates/ui-egui/src/authoring.rs",
            ]),
            &ids(),
        );
        assert_eq!(bad.len(), 1);
        assert!(
            bad.iter()
                .all(|m| m.contains("f.rs:3") && m.contains("one path per line"))
        );
    }

    #[test]
    fn command_names_in_a_parenthetical_are_not_reported_as_paths() {
        let text = fx(
            "|//!\n|//! # Dependencies\n|//! - crates/engine/src/lib.rs commands (`track.add`, `zone.place`, `graphic.add`)\n",
        );
        let bad = check_paths(
            "f.rs",
            &parse_blocks(&text),
            &exists_in(&["crates/engine/src/lib.rs"]),
            &ids(),
        );
        assert!(
            bad.is_empty(),
            "engine command ids in parentheses must not count as extra paths: {bad:?}"
        );
    }

    #[test]
    fn comma_separated_command_names_on_a_dependency_line_are_not_paths() {
        let text = fx("|//!\n|//! # Dependencies\n|//! - `track.add`, `zone.place`\n");
        let bad = check_paths("f.rs", &parse_blocks(&text), &exists_in(&[]), &ids());
        assert!(
            bad.is_empty(),
            "command names must not be treated as file paths: {bad:?}"
        );
    }

    #[test]
    fn comma_form_fails_when_crates_gone_rs_missing() {
        let text = fx("|//!\n|//! # Dependencies\n|//! - `track.add`, `crates/gone.rs`\n");
        let bad = check_paths("f.rs", &parse_blocks(&text), &exists_in(&[]), &ids());
        assert_eq!(bad.len(), 1);
        assert!(
            bad[0].contains("one path per line") || bad[0].contains("crates/gone.rs"),
            "expected path or split message: {bad:?}"
        );
    }

    #[test]
    fn missing_build_sh_on_dependency_line_is_reported() {
        let text = fx("|//! # Dependencies\n|//! - build.sh\n");
        let bad = check_paths("f.rs", &parse_blocks(&text), &exists_in(&[]), &ids());
        assert_eq!(bad.len(), 1);
        assert!(
            bad.iter()
                .all(|m| m.contains("build.sh") && m.contains("does not exist"))
        );
    }

    #[test]
    fn in_form_fails_when_crates_gone_rs_missing() {
        let text = fx("|//!\n|//! # Dependencies\n|//! - `track.add` in crates/gone.rs\n");
        let bad = check_paths("f.rs", &parse_blocks(&text), &exists_in(&[]), &ids());
        assert_eq!(bad.len(), 1);
        assert!(
            bad[0].contains("one path per line") || bad[0].contains("crates/gone.rs"),
            "expected path or split message: {bad:?}"
        );
    }

    #[test]
    fn an_existing_path_after_a_command_name_is_accepted() {
        for item in [
            "`track.add`, `crates/a.rs`",
            "`track.add` in crates/a.rs.",
            "`track.add` (`crates/a.rs`)",
        ] {
            let text = fx(&format!("|//! # Dependencies\n|//! - {item}\n"));
            let blocks = parse_blocks(&text);
            let ok = check_paths("f.rs", &blocks, &exists_in(&["crates/a.rs"]), &ids());
            assert!(ok.is_empty(), "{item}: {ok:?}");
            let bad = check_paths("f.rs", &blocks, &exists_in(&[]), &ids());
            assert_eq!(bad, ["f.rs:2: path does not exist: crates/a.rs"], "{item}");
        }
    }

    #[test]
    fn command_names_only_line_still_passes() {
        let text = fx("|//!\n|//! # Dependencies\n|//! - `track.add`, `zone.place`\n");
        assert!(check_paths("f.rs", &parse_blocks(&text), &exists_in(&[]), &ids()).is_empty());
    }

    #[test]
    fn existing_file_with_command_names_in_parens_still_passes() {
        let text = fx(
            "|//!\n|//! # Dependencies\n|//! - crates/engine/src/lib.rs commands (`track.add`, `zone.place`)\n",
        );
        assert!(
            check_paths(
                "f.rs",
                &parse_blocks(&text),
                &exists_in(&["crates/engine/src/lib.rs"]),
                &ids(),
            )
            .is_empty()
        );
    }

    #[test]
    fn missing_gen_py_notes_txt_and_logo_png_on_dependency_lines_are_reported() {
        for name in ["gen.py", "notes.txt", "logo.png"] {
            let text = fx(&format!("|//! # Dependencies\n|//! - {name}\n"));
            let bad = check_paths("f.rs", &parse_blocks(&text), &exists_in(&[]), &ids());
            assert_eq!(bad.len(), 1, "{name}: {bad:?}");
            assert!(
                bad[0].contains(name) && bad[0].contains("does not exist"),
                "{name}: {:?}",
                bad[0]
            );
        }
    }

    #[test]
    fn existing_build_sh_gen_py_notes_txt_logo_png_on_dependency_lines_pass() {
        const CASES: &[(&str, &[&str])] = &[
            ("build.sh", &["build.sh"]),
            ("gen.py", &["gen.py"]),
            ("notes.txt", &["notes.txt"]),
            ("logo.png", &["logo.png"]),
        ];
        for (name, known) in CASES {
            let text = fx(&format!("|//! # Dependencies\n|//! - {name}\n"));
            let ok = check_paths("f.rs", &parse_blocks(&text), &exists_in(known), &ids());
            assert!(ok.is_empty(), "{name}: {ok:?}");
        }
    }

    #[test]
    fn missing_bare_js_on_dependencies_is_reported() {
        let text = fx("|//! # Dependencies\n|//! - gen.js\n");
        let bad = check_paths("f.rs", &parse_blocks(&text), &exists_in(&[]), &ids());
        assert_eq!(bad.len(), 1);
        assert!(
            bad[0].contains("gen.js") && bad[0].contains("does not exist"),
            "{:?}",
            bad[0]
        );
    }

    #[test]
    fn missing_bare_ts_jpg_csv_and_c_on_dependencies_are_reported() {
        for name in ["app.ts", "photo.jpg", "data.csv", "glue.c"] {
            let text = fx(&format!("|//! # Dependencies\n|//! - {name}\n"));
            let bad = check_paths("f.rs", &parse_blocks(&text), &exists_in(&[]), &ids());
            assert_eq!(bad.len(), 1, "{name}: {bad:?}");
            assert!(
                bad[0].contains(name) && bad[0].contains("does not exist"),
                "{name}: {:?}",
                bad[0]
            );
        }
    }

    #[test]
    fn existing_bare_js_ts_jpg_csv_and_c_on_dependencies_pass() {
        const CASES: &[(&str, &[&str])] = &[
            ("gen.js", &["gen.js"]),
            ("app.ts", &["app.ts"]),
            ("photo.jpg", &["photo.jpg"]),
            ("data.csv", &["data.csv"]),
            ("glue.c", &["glue.c"]),
        ];
        for (name, known) in CASES {
            let text = fx(&format!("|//! # Dependencies\n|//! - {name}\n"));
            let ok = check_paths("f.rs", &parse_blocks(&text), &exists_in(known), &ids());
            assert!(ok.is_empty(), "{name}: {ok:?}");
        }
    }

    #[test]
    fn track_add_is_not_reported_as_missing_path() {
        assert!(command_name_token("track.add", &ids()));
        let text = fx("|//! # Dependencies\n|//! - track.add\n");
        let bad = check_paths("f.rs", &parse_blocks(&text), &exists_in(&[]), &ids());
        assert!(
            bad.is_empty(),
            "bare command id on a dependency line must not be a missing path: {bad:?}"
        );
    }

    #[test]
    fn zone_place_is_not_reported_as_missing_path() {
        assert!(command_name_token("zone.place", &ids()));
        let text = fx("|//! # Dependencies\n|//! - zone.place\n");
        let bad = check_paths("f.rs", &parse_blocks(&text), &exists_in(&[]), &ids());
        assert!(
            bad.is_empty(),
            "bare command id on a dependency line must not be a missing path: {bad:?}"
        );
    }

    #[test]
    fn paths_inside_parentheses_on_a_dependency_line_are_reported() {
        let text = fx(
            "|//!\n|//! # Dependencies\n|//! - crates/ui-egui/src/ui_kit/section.rs (also form_row.rs, button.rs)\n",
        );
        let bad = check_paths(
            "f.rs",
            &parse_blocks(&text),
            &exists_in(&[
                "crates/ui-egui/src/ui_kit/section.rs",
                "crates/ui-egui/src/ui_kit/form_row.rs",
                "crates/ui-egui/src/ui_kit/button.rs",
            ]),
            &ids(),
        );
        assert_eq!(bad.len(), 1);
        assert!(
            bad.iter()
                .all(|m| m.contains("f.rs:3") && m.contains("one path per line"))
        );
    }

    #[test]
    fn two_directory_paths_joined_with_and_on_a_dependency_line_are_reported() {
        let text =
            fx("|//!\n|//! # Dependencies\n|//! - crates/doc (model) and crates/library (pads)\n");
        let bad = check_paths(
            "f.rs",
            &parse_blocks(&text),
            &exists_in(&["crates/doc", "crates/library"]),
            &ids(),
        );
        assert_eq!(bad.len(), 1);
        assert!(
            bad.iter()
                .all(|m| m.contains("f.rs:3") && m.contains("one path per line"))
        );
    }

    #[test]
    fn a_second_slash_path_in_prose_on_a_dependency_line_is_reported() {
        let text =
            fx("|//! # Dependencies\n|//! - crates/a/src/one.rs with crates/a/src/gone.rs\n");
        let bad = check_paths(
            "f.rs",
            &parse_blocks(&text),
            &exists_in(&["crates/a/src/one.rs"]),
            &ids(),
        );
        assert_eq!(bad.len(), 1);
        assert!(bad[0].contains("one path per line"));
    }

    #[test]
    fn a_directory_and_file_joined_in_prose_on_a_dependency_line_are_reported() {
        let text = fx("|//! # Dependencies\n|//! - crates/doc with crates/doc/model.rs\n");
        let bad = check_paths(
            "f.rs",
            &parse_blocks(&text),
            &exists_in(&["crates/doc", "crates/doc/model.rs"]),
            &ids(),
        );
        assert_eq!(bad.len(), 1);
        assert!(
            bad.iter()
                .all(|m| m.contains("f.rs:2") && m.contains("one path per line"))
        );
    }

    #[test]
    fn a_directory_inside_parentheses_on_a_dependency_line_is_reported() {
        let text = fx("|//! # Dependencies\n|//! - crates/foo/src/main.rs (also crates/bar)\n");
        let bad = check_paths(
            "f.rs",
            &parse_blocks(&text),
            &exists_in(&["crates/foo/src/main.rs", "crates/bar"]),
            &ids(),
        );
        assert_eq!(bad.len(), 1);
        assert!(
            bad.iter()
                .all(|m| m.contains("f.rs:2") && m.contains("one path per line"))
        );
    }

    #[test]
    fn prose_after_one_path_with_a_sentence_period_is_accepted() {
        let text = fx(
            "|//! # Dependencies\n|//! - crates/geom/src/lib.rs Point type for all position calculations.\n",
        );
        let bad = check_paths(
            "f.rs",
            &parse_blocks(&text),
            &exists_in(&["crates/geom/src/lib.rs"]),
            &ids(),
        );
        assert!(bad.is_empty());
    }

    #[test]
    fn a_command_name_in_prose_after_one_path_is_accepted() {
        let text = fx(
            "|//! # Dependencies\n|//! - crates/ui-egui/src/layers_tree.rs uses net.rename in the panel.\n",
        );
        let bad = check_paths(
            "f.rs",
            &parse_blocks(&text),
            &exists_in(&["crates/ui-egui/src/layers_tree.rs"]),
            &ids(),
        );
        assert!(bad.is_empty());
    }

    #[test]
    fn slashed_prose_such_as_i_o_after_one_path_is_accepted() {
        let text =
            fx("|//! # Dependencies\n|//! - crates/io/src/lib.rs buffers for I/O and streaming.\n");
        let bad = check_paths(
            "f.rs",
            &parse_blocks(&text),
            &exists_in(&["crates/io/src/lib.rs"]),
            &ids(),
        );
        assert!(bad.is_empty());
    }

    #[test]
    fn two_non_crates_paths_on_one_dependency_line_are_reported() {
        let text = fx(
            "|//!\n|//! # Dependencies\n|//! - .github/workflows/ci.yml, .github/workflows/nightly.yml\n",
        );
        let bad = check_paths(
            "f.rs",
            &parse_blocks(&text),
            &exists_in(&[".github/workflows/ci.yml", ".github/workflows/nightly.yml"]),
            &ids(),
        );
        assert_eq!(bad.len(), 1);
        assert!(
            bad.iter()
                .all(|m| m.contains("f.rs:3") && m.contains("one path per line"))
        );
    }

    #[test]
    fn two_changes_paths_on_one_dependency_line_are_reported() {
        let text =
            fx("|//!\n|//! # Dependencies\n|//! - .changes/README.md, .changes/TEMPLATE.md\n");
        let bad = check_paths(
            "f.rs",
            &parse_blocks(&text),
            &exists_in(&[".changes/README.md", ".changes/TEMPLATE.md"]),
            &ids(),
        );
        assert_eq!(bad.len(), 1);
        assert!(
            bad.iter()
                .all(|m| m.contains("f.rs:3") && m.contains("one path per line"))
        );
    }

    #[test]
    fn two_ci_paths_on_one_dependency_line_are_reported() {
        for item in [
            "ci/coverage.json, ci/coverage-baseline.json",
            "ci/coverage.json and ci/coverage-baseline.json",
            "ci/coverage.json with ci/coverage-baseline.json",
            "ci/coverage.json (also ci/coverage-baseline.json)",
        ] {
            let text = fx(&format!("|//! # Dependencies\n|//! - {item}\n"));
            let bad = check_paths(
                "f.rs",
                &parse_blocks(&text),
                &exists_in(&["ci/coverage.json"]),
                &ids(),
            );
            assert_eq!(bad.len(), 1, "{item}");
            assert!(bad[0].contains("one path per line"), "{item}");
        }
    }

    #[test]
    fn a_second_path_not_written_from_the_repo_root_is_reported() {
        let text = fx(
            "|//! # Dependencies\n|//! - crates/ui-egui/src/library.rs (also ui_kit/button.rs)\n",
        );
        let bad = check_paths(
            "f.rs",
            &parse_blocks(&text),
            &exists_in(&["crates/ui-egui/src/library.rs"]),
            &ids(),
        );
        assert_eq!(bad.len(), 1);
        assert!(bad[0].contains("one path per line"));
    }

    #[test]
    fn two_directories_under_an_unlisted_folder_are_reported() {
        let text = fx("|//! # Dependencies\n|//! - research/sources, research/notes\n");
        let bad = check_paths(
            "f.rs",
            &parse_blocks(&text),
            &exists_in(&["research/sources"]),
            &ids(),
        );
        assert_eq!(bad.len(), 1);
        assert!(bad[0].contains("one path per line"));
    }

    #[test]
    fn a_crate_path_and_site_path_on_one_dependency_line_are_reported() {
        let text =
            fx("|//! # Dependencies\n|//! - crates/a/src/one.rs, site/src/data/features.yaml\n");
        let bad = check_paths(
            "f.rs",
            &parse_blocks(&text),
            &exists_in(&["crates/a/src/one.rs", "site/src/data/features.yaml"]),
            &ids(),
        );
        assert_eq!(bad.len(), 1);
        assert!(bad[0].contains("one path per line"));
    }

    #[test]
    fn a_site_directory_inside_parentheses_on_a_dependency_line_is_reported() {
        let text = fx("|//! # Dependencies\n|//! - crates/foo/src/main.rs (also site/src/data)\n");
        let bad = check_paths(
            "f.rs",
            &parse_blocks(&text),
            &exists_in(&["crates/foo/src/main.rs", "site/src/data"]),
            &ids(),
        );
        assert_eq!(bad.len(), 1);
        assert!(
            bad.iter()
                .all(|m| m.contains("f.rs:2") && m.contains("one path per line"))
        );
    }

    #[test]
    fn trait_without_implementations_section_fails() {
        let bare = traits_of(
            "crates/a/src/lib.rs",
            "|/// One catalogue.\n|pub trait Source {}",
        );
        let bad = check_traits(&bare, &[], &BTreeSet::new());
        assert_eq!(bad.len(), 1);
        assert!(bad.iter().all(|m| m.contains("no # Implementations")));
        let undocumented = traits_of("crates/a/src/lib.rs", "|pub trait Source {}");
        assert_eq!(check_traits(&undocumented, &[], &BTreeSet::new()).len(), 1);
    }

    #[test]
    fn trait_list_missing_a_real_impl_fails() {
        let defs = traits_of("crates/a/src/lib.rs", TRAIT_OK);
        let mut impls = find_impls("crates/a/src/lib.rs", &fx(IMPL_OK));
        assert!(check_traits(&defs, &impls, &BTreeSet::new()).is_empty());
        impls.extend(find_impls("crates/b/src/lib.rs", &fx(IMPL_OK)));
        let bad = check_traits(&defs, &impls, &BTreeSet::new());
        assert!(
            bad.iter()
                .any(|m| m.contains("crates/b/src/lib.rs but not listed"))
        );
    }

    #[test]
    fn trait_list_naming_a_file_without_impl_fails() {
        let defs = traits_of("crates/a/src/lib.rs", TRAIT_OK);
        let bad = check_traits(&defs, &[], &BTreeSet::new());
        assert!(bad.iter().any(|m| m.contains("lists crates/a/src/lib.rs")));
        let impls = find_impls("crates/a/src/lib.rs", &fx(IMPL_OK));
        assert!(check_traits(&defs, &impls, &BTreeSet::new()).is_empty());
    }

    #[test]
    fn trait_with_no_impls_requires_none_yet() {
        let none = traits_of(
            "crates/a/src/lib.rs",
            "|/// Keys.\n|///\n|/// # Implementations\n|/// - none yet\n|pub trait Secrets {}",
        );
        assert!(check_traits(&none, &[], &BTreeSet::new()).is_empty());
        let impls = find_impls("crates/a/src/lib.rs", "impl Secrets for Vault {}");
        assert!(!check_traits(&none, &impls, &BTreeSet::new()).is_empty());
    }

    #[test]
    fn pending_trait_is_skipped() {
        let defs = traits_of("crates/a/src/lib.rs", "|pub trait Source {}");
        assert_eq!(check_traits(&defs, &[], &BTreeSet::new()).len(), 1);
        let pending = BTreeSet::from(["Source".to_string()]);
        assert!(check_traits(&defs, &[], &pending).is_empty());
    }

    #[test]
    fn impl_without_contract_line_fails() {
        let defs = traits_of("crates/a/src/lib.rs", TRAIT_OK);
        let bare = find_impls(
            "crates/a/src/lib.rs",
            "impl<T: Send> Source for Fixture<T> {}",
        );
        assert_eq!(bare.len(), 1);
        let bad = check_traits(&defs, &bare, &BTreeSet::new());
        assert!(
            bad.iter()
                .any(|m| m.contains("needs a doc line `Contract: crates/a/src/lib.rs`"))
        );
        let good = find_impls("crates/a/src/lib.rs", &fx(IMPL_OK));
        assert!(check_traits(&defs, &good, &BTreeSet::new()).is_empty());
    }

    /// An AGENTS.md of the right shape, with `extra` appended.
    fn agents_text(extra: &str) -> String {
        format!(
            "# Agents\n\n## Before editing\n\n- **Pre-edit:** one\n- **Pre-edit:** two\n- **Pre-edit:** three\n{extra}"
        )
    }

    #[test]
    fn agents_over_60_lines_fails() {
        let long = agents_text(&"filler\n".repeat(60));
        assert!(
            check_agents(&long)
                .iter()
                .any(|m| m.contains("the limit is 60"))
        );
        assert!(check_agents(&agents_text(&"filler\n".repeat(50))).is_empty());
    }

    #[test]
    fn agents_with_rules_heading_fails() {
        let bad = check_agents(&agents_text("\n## Business rules\n"));
        assert!(bad.iter().any(|m| m.contains("business rules")));
        assert!(!check_agents(&agents_text("\n### Rules\n")).is_empty());
        assert!(check_agents(&agents_text("\n## Rulebook of crates\n")).is_empty());
    }

    #[test]
    fn agents_needs_three_pre_edit_lines() {
        let two = "# Agents\n- Pre-edit: a\n- Pre-edit: b\n";
        assert!(check_agents(two).iter().any(|m| m.contains("found 2")));
        assert!(check_agents(&agents_text("")).is_empty());
    }

    #[test]
    fn agents_passes_the_real_shape() {
        let text = "# PCBCraft agent instructions\n\n## Before coding\n\nRead.\n\n## Before editing a file (docs/doc-standard.md)\n\n- **Pre-edit:** a\n- **Pre-edit:** b\n- **Pre-edit:** c\n- Never shorten a `# Do not` section.\n\n## Parallel agents\n\n- One clone.\n\n## Architecture invariants\n\n- Layering.\n";
        assert!(check_agents(text).is_empty());
    }

    fn repo_root() -> std::path::PathBuf {
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
    }

    fn read_agents_and_tests_rules() -> Result<(String, String), String> {
        let root = repo_root();
        let agents = std::fs::read_to_string(root.join("AGENTS.md"))
            .map_err(|e| format!("AGENTS.md: {e}"))?;
        let tests = std::fs::read_to_string(root.join(".cursor/rules/pcbcraft-tests.mdc"))
            .map_err(|e| format!("pcbcraft-tests.mdc: {e}"))?;
        Ok((agents, tests))
    }

    #[test]
    fn agents_md_states_test_run_question_and_stopping_condition() -> Result<(), String> {
        let (agents, _) = read_agents_and_tests_rules()?;
        let bad = check_agents_test_run_guidance(&agents);
        if bad.is_empty() {
            Ok(())
        } else {
            Err(format!("{bad:?}"))
        }
    }

    #[test]
    fn agents_md_states_failure_path_review_for_io_concurrency_and_shared_state()
    -> Result<(), String> {
        let (agents, _) = read_agents_and_tests_rules()?;
        let bad = check_agents_failure_path_guidance(&agents);
        if bad.is_empty() {
            Ok(())
        } else {
            Err(format!("{bad:?}"))
        }
    }

    #[test]
    fn agents_md_rules_agree_with_existing_and_are_not_duplicated() -> Result<(), String> {
        let (agents, tests) = read_agents_and_tests_rules()?;
        let bad = check_agents(&agents);
        if !bad.is_empty() {
            return Err(format!("{bad:?}"));
        }
        let dup = check_agents_not_duplicating_test_rules(&agents, &tests);
        if dup.is_empty() {
            Ok(())
        } else {
            Err(format!("{dup:?}"))
        }
    }

    fn map(entries: &[(&str, u64)]) -> BTreeMap<String, u64> {
        entries.iter().map(|(k, v)| (k.to_string(), *v)).collect()
    }

    #[test]
    fn ratchet_rise_fails() {
        let (bad, _) = check_ratchet(&map(&[("a", 6)]), &map(&[("a", 5)]));
        assert_eq!(bad.len(), 1);
        assert!(
            bad.iter()
                .all(|m| m.contains("a has 6") && m.contains("allows 5"))
        );
        let (ok, _) = check_ratchet(&map(&[("a", 5)]), &map(&[("a", 5)]));
        assert!(ok.is_empty());
    }

    #[test]
    fn ratchet_equal_passes() {
        let (bad, notices) =
            check_ratchet(&map(&[("a", 5), ("b", 0)]), &map(&[("a", 5), ("b", 0)]));
        assert!(bad.is_empty() && notices.is_empty());
    }

    #[test]
    fn ratchet_drop_prints_notice() {
        let (bad, notices) = check_ratchet(&map(&[("a", 3)]), &map(&[("a", 5), ("b", 2)]));
        assert!(bad.is_empty());
        assert_eq!(notices.len(), 2);
        assert!(
            notices
                .iter()
                .any(|m| m == "docs-check: a is down to 3, lower the ratchet")
        );
        assert!(notices.iter().any(|m| m.contains("b is down to 0")));
    }

    #[test]
    fn ratchet_missing_crate_fails() {
        let (bad, _) = check_ratchet(&map(&[("new", 1)]), &map(&[("a", 5)]));
        assert_eq!(bad.len(), 1);
        assert!(
            bad.iter()
                .all(|m| m.contains("new has 1") && m.contains("no ratchet entry"))
        );
        let (ok, _) = check_ratchet(&map(&[("new", 1)]), &map(&[("new", 1)]));
        assert!(ok.is_empty());
    }

    #[test]
    fn long_block_warns_but_passes() {
        let long = format!("{}|pub fn f() {{}}", "|/// line\n".repeat(16));
        let text = fx(&long);
        let warnings = long_block_warnings("f.rs", &parse_blocks(&text));
        assert_eq!(warnings.len(), 1);
        assert!(warnings.iter().all(|w| w.contains("block has 16 lines")));
        let short = fx("|/// line\n|pub fn f() {}");
        assert!(long_block_warnings("f.rs", &parse_blocks(&short)).is_empty());
        assert!(check_paths("f.rs", &parse_blocks(&text), &exists_in(&[]), &ids()).is_empty());
    }

    #[test]
    fn a_newcomer_with_a_long_implementations_list_gets_no_length_warning() {
        let mut body = String::from("|/// Registry.\n|///\n|/// # Implementations\n");
        for i in 0..30 {
            body.push_str(&format!("|/// - crates/a/src/f{i}.rs\n"));
        }
        body.push_str("|pub fn commands() {}");
        let text = fx(&body);
        assert!(long_block_warnings("f.rs", &parse_blocks(&text)).is_empty());
    }

    #[test]
    fn a_long_implementations_list_with_wrapped_items_has_no_length_warning() {
        let mut body = String::from("|/// Registry.\n|///\n|/// # Implementations\n");
        for i in 0..25 {
            body.push_str(&format!(
                "|/// - crates/a/src/f{i}.rs (`Impl{i}`)\n|///   in the same file as the trait\n"
            ));
        }
        body.push_str("|pub fn commands() {}");
        let text = fx(&body);
        assert!(long_block_warnings("f.rs", &parse_blocks(&text)).is_empty());
    }

    #[test]
    fn a_long_implementations_list_followed_by_long_prose_warns_with_expected_line_count() {
        let mut body = String::from("|/// Registry.\n|///\n|/// # Implementations\n");
        for i in 0..20 {
            body.push_str(&format!("|/// - crates/a/src/f{i}.rs\n"));
        }
        body.push_str("|///\n");
        for i in 0..16 {
            body.push_str(&format!("|/// Detail line {i} about behaviour.\n"));
        }
        body.push_str("|pub fn commands() {}");
        let text = fx(&body);
        let blocks = parse_blocks(&text);
        let warnings = long_block_warnings("f.rs", &blocks);
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("block has 20 lines"));
    }

    #[test]
    fn a_long_implementations_list_followed_by_another_section_counts_that_sections_lines() {
        let mut body = String::from("|/// Registry.\n|///\n|/// # Implementations\n");
        for i in 0..25 {
            body.push_str(&format!("|/// - crates/a/src/f{i}.rs\n"));
        }
        body.push_str("|///\n|/// # Do not\n");
        for i in 0..14 {
            body.push_str(&format!("|/// - rule {i}\n"));
        }
        body.push_str("|pub fn commands() {}");
        let text = fx(&body);
        let blocks = parse_blocks(&text);
        let warnings = long_block_warnings("f.rs", &blocks);
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("block has 19 lines"));

        let mut short = String::from("|/// Registry.\n|///\n|/// # Implementations\n");
        for i in 0..25 {
            short.push_str(&format!("|/// - crates/a/src/f{i}.rs\n"));
        }
        short.push_str("|pub fn commands() {}");
        assert!(long_block_warnings("f.rs", &parse_blocks(&fx(&short))).is_empty());
    }

    #[test]
    fn a_newcomer_with_long_prose_still_gets_the_warning() {
        let long = format!(
            "|/// Summary.\n{}\n|pub fn f() {{}}",
            (0..16)
                .map(|n| format!("|/// prose line {n}"))
                .collect::<Vec<_>>()
                .join("\n")
        );
        let warnings = long_block_warnings("f.rs", &parse_blocks(&fx(&long)));
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("block has 17 lines"));
    }

    #[test]
    fn a_newcomer_with_a_missing_path_in_that_list_still_fails_the_check() {
        let body = "|/// Registry.\n|///\n|/// # Implementations\n\
            |/// - crates/a/src/good.rs\n|/// - crates/a/src/missing.rs\n|pub fn commands() {}";
        let text = fx(body);
        assert!(long_block_warnings("f.rs", &parse_blocks(&text)).is_empty());
        let bad = check_paths(
            "f.rs",
            &parse_blocks(&text),
            &exists_in(&["crates/a/src/good.rs"]),
            &ids(),
        );
        assert_eq!(bad.len(), 1);
        assert!(bad[0].contains("crates/a/src/missing.rs"));
    }

    #[test]
    fn user_config_dependencies_list_only_upstream_or_absent() -> Result<(), String> {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
        let text = std::fs::read_to_string(root.join(USER_CONFIG_RS))
            .map_err(|e| format!("{USER_CONFIG_RS}: {e}"))?;
        let bad = check_user_config_dependencies(USER_CONFIG_RS, &text);
        if bad.is_empty() {
            Ok(())
        } else {
            Err(bad.join("\n"))
        }
    }

    #[test]
    fn user_config_header_lists_callers_as_dependencies() {
        let body = "|//! Host settings.\n|//!\n|//! # Dependencies\n|//! - crates/mcp/src/agent_setup.rs\n\
            |use std::path::PathBuf;\n";
        let bad = check_user_config_dependencies(USER_CONFIG_RS, &fx(body));
        assert_eq!(bad.len(), 1);
        assert!(bad[0].contains(USER_CONFIG_RS));
    }

    #[test]
    fn cargo_xtask_docs_check_passes() -> Result<(), String> {
        run(&[])
    }

    #[test]
    fn a_newcomer_sees_e2e_session_in_the_shot_catalog_header() -> Result<(), String> {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
        let text = std::fs::read_to_string(root.join(SHOT_CATALOG_RS))
            .map_err(|e| format!("{SHOT_CATALOG_RS}: {e}"))?;
        let bad = check_shot_catalog_e2e_session_dependency(SHOT_CATALOG_RS, &text);
        if bad.is_empty() {
            Ok(())
        } else {
            Err(bad.join("\n"))
        }
    }

    #[test]
    fn shot_catalog_missing_e2e_session_dep_with_crate_path_still_reports_error() {
        let body = "|//! Headless renders.\n|//!\n|//! # Dependencies\n|//! - crates/ui-egui/src/shots/mod.rs\n\
            |fn app_for() { let _ = crate::e2e_session::private_config(\"x\"); }\n";
        let bad = check_shot_catalog_e2e_session_dependency(SHOT_CATALOG_RS, &fx(body));
        assert_eq!(bad.len(), 1);
        assert!(bad[0].contains(E2E_SESSION_RS));
    }

    #[test]
    fn shot_catalog_missing_e2e_session_dep_with_use_import_reports_error() {
        let body = "|//! Headless renders.\n|//!\n|//! # Dependencies\n|//! - crates/ui-egui/src/shots/mod.rs\n\
            |use crate::e2e_session;\n|fn app_for() { let _ = e2e_session::private_config(\"x\"); }\n";
        let bad = check_shot_catalog_e2e_session_dependency(SHOT_CATALOG_RS, &fx(body));
        assert_eq!(bad.len(), 1);
        assert!(bad[0].contains(E2E_SESSION_RS));
    }

    #[test]
    fn shot_catalog_e2e_session_dependency_both_import_styles() {
        let dep = format!("|//! - {E2E_SESSION_RS}\n");
        for body in [
            "|//! Headless.\n|//!\n|//! # Dependencies\n|//! - crates/ui-egui/src/shots/mod.rs\n\
                |fn app_for() { let _ = crate::e2e_session::private_config(\"x\"); }\n",
            "|//! Headless.\n|//!\n|//! # Dependencies\n|//! - crates/ui-egui/src/shots/mod.rs\n\
                |use crate::e2e_session;\n|fn app_for() { let _ = e2e_session::private_config(\"x\"); }\n",
        ] {
            let bad = check_shot_catalog_e2e_session_dependency(SHOT_CATALOG_RS, &fx(body));
            assert_eq!(bad.len(), 1, "{body}");
            assert!(bad[0].contains(E2E_SESSION_RS));
        }
        for body in [
            format!(
                "|//! Headless.\n|//!\n|//! # Dependencies\n|//! - crates/ui-egui/src/shots/mod.rs\n{dep}\
                |fn app_for() {{ let _ = crate::e2e_session::private_config(\"x\"); }}\n"
            ),
            format!(
                "|//! Headless.\n|//!\n|//! # Dependencies\n|//! - crates/ui-egui/src/shots/mod.rs\n{dep}\
                |use crate::e2e_session;\n|fn app_for() {{ let _ = e2e_session::private_config(\"x\"); }}\n"
            ),
        ] {
            let bad = check_shot_catalog_e2e_session_dependency(SHOT_CATALOG_RS, &fx(&body));
            assert!(bad.is_empty(), "{body}");
        }
    }

    /// The `fn` identifier on a line, if the line declares a function.
    fn declared_function_name(line: &str) -> Option<String> {
        let rest = line.trim().split_once("fn ")?;
        let name: String = rest
            .1
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        (!name.is_empty()).then_some(name)
    }

    /// Problems with the `submit_sheet_text` dependency note in one file (unit-test guard).
    fn submit_sheet_text_dependency_note_problems(rel: &str, text: &str) -> Vec<String> {
        if rel != SHEET_TEXT_TOOL_RS {
            return Vec::new();
        }
        let source_lines: Vec<&str> = text.lines().collect();
        for block in parse_blocks(text) {
            let idx = block.after_line.saturating_sub(1);
            let Some(line) = source_lines.get(idx) else {
                continue;
            };
            if declared_function_name(line).as_deref() != Some("submit_sheet_text") {
                continue;
            }
            let deps_section = sections(&block)
                .into_iter()
                .find(|s| s.name == "Dependencies");
            let deps_text: String = deps_section
                .as_ref()
                .map(|s| {
                    s.items
                        .iter()
                        .map(|(_, t)| t.as_str())
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .unwrap_or_default();
            let line_no = deps_section
                .and_then(|s| s.items.first().map(|(n, _)| *n))
                .unwrap_or(block.start);
            let prefix = format!("docs-check: {rel}:{line_no}:");
            let mut errors = Vec::new();
            if !deps_text.contains("graphic.add") {
                errors.push(format!(
                    "{prefix} submit_sheet_text dependency note must name `graphic.add`"
                ));
            }
            if !deps_text.contains("one point") {
                errors.push(format!(
                    "{prefix} submit_sheet_text dependency note must say a text graphic has one point"
                ));
            }
            return errors;
        }
        vec![format!(
            "docs-check: {rel}: submit_sheet_text doc block not found"
        )]
    }

    #[test]
    fn general_docs_check_ignores_submit_sheet_text_note() {
        let body = "|/// Place the typed note at the stored spot.\n|///\n|/// # Dependencies\n\
            |/// - crates/engine/src/lib.rs\n|pub(crate) fn submit_sheet_text() {}";
        let bad = per_file_doc_check_errors(
            SHEET_TEXT_TOOL_RS,
            &fx(body),
            &exists_in(&["crates/engine/src/lib.rs"]),
            &ids(),
        );
        assert!(
            bad.iter().all(|m| !m.contains("submit_sheet_text")),
            "general docs check must not enforce submit_sheet_text note: {bad:?}"
        );
    }

    #[test]
    fn submit_sheet_text_real_file_dependency_note_is_valid() -> Result<(), String> {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
        let text = std::fs::read_to_string(root.join(SHEET_TEXT_TOOL_RS))
            .map_err(|e| format!("{SHEET_TEXT_TOOL_RS}: {e}"))?;
        let bad = submit_sheet_text_dependency_note_problems(SHEET_TEXT_TOOL_RS, &text);
        if bad.is_empty() {
            Ok(())
        } else {
            Err(bad.join("\n"))
        }
    }

    #[test]
    fn missing_submit_sheet_text_doc_block_returns_exactly_one_error() {
        let body = "|//! Sheet text placement.\n|pub(crate) fn place_sheet_text() {}\n";
        let bad = submit_sheet_text_dependency_note_problems(SHEET_TEXT_TOOL_RS, &fx(body));
        assert_eq!(bad.len(), 1);
    }

    #[test]
    fn missing_submit_sheet_text_doc_block_error_says_not_found() {
        let body = "|//! Sheet text placement.\n|pub(crate) fn place_sheet_text() {}\n";
        let bad = submit_sheet_text_dependency_note_problems(SHEET_TEXT_TOOL_RS, &fx(body));
        assert!(bad[0].contains("submit_sheet_text doc block not found"));
    }

    #[test]
    fn only_exact_submit_sheet_text_matches_not_submit_sheet_text_now() {
        let body = "|/// Place text now.\n|///\n|/// # Dependencies\n\
            |/// - crates/engine/src/lib.rs (`graphic.add`)\n|pub(crate) fn submit_sheet_text_now() {}";
        let bad = submit_sheet_text_dependency_note_problems(SHEET_TEXT_TOOL_RS, &fx(body));
        assert_eq!(bad.len(), 1);
        assert!(bad[0].contains("submit_sheet_text doc block not found"));
    }

    #[test]
    fn a_newcomer_is_told_when_the_sheet_text_dependency_note_is_incomplete() {
        let body = "|/// Place the typed note at the stored spot.\n|///\n|/// # Dependencies\n\
            |/// - crates/engine/src/lib.rs\n|pub(crate) fn submit_sheet_text() {}";
        let bad = submit_sheet_text_dependency_note_problems(SHEET_TEXT_TOOL_RS, &fx(body));
        assert_eq!(bad.len(), 2);
        assert!(bad.iter().all(|m| m.contains("submit_sheet_text")));
    }

    #[test]
    fn doc_standard_readme_and_trait_impl_paths() -> Result<(), String> {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
        let read =
            |rel: &str| std::fs::read_to_string(root.join(rel)).map_err(|e| format!("{rel}: {e}"));
        let errors = check_doc_standard_markdown(
            &read(README_MD)?,
            &read(DOCS_README_MD)?,
            &read(DOC_STANDARD_MD)?,
            &read(SOURCES_RS)?,
            &read(BACKEND_RS)?,
        );
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors.join("\n"))
        }
    }

    #[test]
    fn doc_standard_markdown_flags_missing_readme_link() {
        let sources = fx(
            "|/// Trait.\n|///\n|/// # Implementations\n|/// - crates/a/src/lib.rs (`X`)\n|pub trait PartSource {}",
        );
        let standard = "## Contracts in PCBCraft\n\n- `PartSource` crates/a/src/lib.rs\n";
        let docs_index = "[doc-standard.md](doc-standard.md)";
        let bad = check_doc_standard_markdown("no link here", docs_index, standard, &sources, "");
        assert_eq!(bad.len(), 1);
        assert!(bad[0].contains(README_MD));
        let ok = check_doc_standard_markdown(DOC_STANDARD_MD, docs_index, standard, &sources, "");
        assert!(ok.is_empty());
    }

    #[test]
    fn doc_standard_markdown_flags_missing_contracts_path() {
        let sources = fx(
            "|/// Trait.\n|///\n|/// # Implementations\n|/// - crates/a/src/lib.rs (`X`)\n|/// - crates/a/src/digikey.rs (`Y`)\n|pub trait PartSource {}",
        );
        let standard = "\
Contract layer example with crates/a/src/digikey.rs in a fenced block only.

## Contracts in PCBCraft

- `PartSource`, crates/a/src/lib.rs. Implementations: `X` (same file).
";
        let bad =
            check_doc_standard_markdown(DOC_STANDARD_MD, "doc-standard.md", standard, &sources, "");
        assert_eq!(bad.len(), 1);
        assert!(bad[0].contains("Contracts section missing crates/a/src/digikey.rs"));
        let fixed = "\
## Contracts in PCBCraft

- `PartSource`, crates/a/src/lib.rs. Implementations: `X` (same file), `Y` in crates/a/src/digikey.rs.
";
        assert!(
            check_doc_standard_markdown(DOC_STANDARD_MD, "doc-standard.md", fixed, &sources, "",)
                .is_empty()
        );
    }

    #[test]
    fn doc_standard_markdown_flags_missing_docs_index_link() {
        let sources = fx(
            "|/// Trait.\n|///\n|/// # Implementations\n|/// - crates/a/src/lib.rs (`X`)\n|pub trait PartSource {}",
        );
        let bad = check_doc_standard_markdown(
            DOC_STANDARD_MD,
            "no doc-standard link",
            "## Contracts in PCBCraft\n- `PartSource` crates/a/src/lib.rs\n",
            &sources,
            "",
        );
        assert_eq!(bad.len(), 1);
        assert!(bad[0].contains(DOCS_README_MD));
        assert!(
            check_doc_standard_markdown(
                DOC_STANDARD_MD,
                "[doc-standard.md](doc-standard.md)",
                "## Contracts in PCBCraft\n- crates/a/src/lib.rs\n",
                &sources,
                "",
            )
            .is_empty()
        );
    }

    #[test]
    fn root_doc_link_skips_external_and_anchor_only() {
        let text = "see [a](https://x/y) [b](#frag) [c](mailto:a@b.c)\n";
        assert!(relative_markdown_link_targets(text).is_empty());
    }

    #[test]
    fn root_doc_link_collects_relative_targets_with_line_numbers() {
        let text = "line1\nsee [g](docs/a.md#x) and [h](ROADMAP.md).\n";
        let got = relative_markdown_link_targets(text);
        assert_eq!(got.len(), 2);
        assert_eq!(got[0], (2, "docs/a.md#x".to_string()));
        assert_eq!(got[1], (2, "ROADMAP.md".to_string()));
        assert_eq!(link_target_path("docs/a.md#x"), "docs/a.md");
    }

    #[test]
    fn root_doc_link_check_flags_missing_file() -> Result<(), String> {
        let dir = std::env::temp_dir().join(format!("pcbcraft-doc-link-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("docs")).map_err(|e| e.to_string())?;
        std::fs::write(dir.join("README.md"), "[x](gone.md)\n").map_err(|e| e.to_string())?;
        std::fs::write(dir.join("CONTRIBUTING.md"), "ok\n").map_err(|e| e.to_string())?;
        std::fs::write(dir.join("AGENTS.md"), "ok\n").map_err(|e| e.to_string())?;
        let bad = check_root_doc_links(&dir);
        if bad.len() != 1
            || !bad
                .iter()
                .all(|m| m.contains("README.md:1") && m.contains("gone.md"))
        {
            return Err(format!("expected one missing-link error, got {bad:?}"));
        }
        std::fs::write(dir.join("gone.md"), "").map_err(|e| e.to_string())?;
        if !check_root_doc_links(&dir).is_empty() {
            return Err("expected no errors after creating gone.md".into());
        }
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn ratchet_file_round_trips() -> Result<(), String> {
        let text = "# Missing-docs warnings per crate.\n[missing_docs]\npcbcraft-geom = 29\npcbcraft-doc = 169\n\n[guide_coverage]\nunmentioned = 0\n\n# Pending.\n[pending_traits]\nSecrets = true\n";
        let mut ratchet = Ratchet::parse(text)?;
        assert_eq!(ratchet.render(), text);
        assert_eq!(ratchet.missing_docs.get("pcbcraft-doc"), Some(&169));
        assert!(ratchet.pending.contains("Secrets"));
        ratchet.set_counts(&map(&[("pcbcraft-geom", 3), ("pcbcraft-new", 7)]));
        let again = Ratchet::parse(&ratchet.render())?;
        assert_eq!(again.missing_docs.get("pcbcraft-geom"), Some(&3));
        assert_eq!(again.missing_docs.get("pcbcraft-doc"), Some(&0));
        assert_eq!(again.missing_docs.get("pcbcraft-new"), Some(&7));
        assert!(Ratchet::parse("[missing_docs]\nx = many\n").is_err());
        Ok(())
    }
}
