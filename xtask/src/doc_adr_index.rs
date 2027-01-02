//! Docs index links for every `docs/adr-*.md` decision record.
//!
//! # Rules
//! - Discovery scans `docs/` on disk; checks are pure over index text and ADR path lists.
//! - `check` is the only place that reads the repository root.
//!
//! # Dependencies
//! - docs/README.md
//! - docs/adr-0001-simulation.md
//! - docs/adr-0002-co-simulation-protocol.md
//! - docs/adr-0002-hitl-serial-usb.md
//! - docs/adr-0002-transient-simulation.md
//! - docs/adr-0003-cosim-interface.md
//! - docs/adr-0004-firmware-execution.md
//!
//! # Do not
//! - Keep a hand-edited list of ADR paths; glob the directory instead.
use std::collections::BTreeSet;
use std::path::Path;

const DOCS_DIR: &str = "docs";
const DOCS_INDEX: &str = "docs/README.md";

/// Fails when `docs/README.md` lacks a Markdown link for any `docs/adr-*.md` file.
pub fn check(root: &Path) -> Result<(), String> {
    let index = read(root, DOCS_INDEX)?;
    let adrs = discover_adr_paths(root)?;
    let errors = check_index_links(&index, &adrs);
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}

fn read(root: &Path, rel: &str) -> Result<String, String> {
    std::fs::read_to_string(root.join(rel)).map_err(|e| format!("{rel}: {e}"))
}

/// Every `docs/adr-*.md` path relative to the repo root, sorted.
pub fn discover_adr_paths(root: &Path) -> Result<Vec<String>, String> {
    let docs = root.join(DOCS_DIR);
    let mut paths = Vec::new();
    for entry in std::fs::read_dir(&docs).map_err(|e| format!("{DOCS_DIR}: {e}"))? {
        let entry = entry.map_err(|e| format!("{DOCS_DIR}: {e}"))?;
        let name = entry.file_name();
        let s = name.to_string_lossy();
        if s.starts_with("adr-") && s.ends_with(".md") {
            paths.push(format!("{DOCS_DIR}/{s}"));
        }
    }
    paths.sort();
    Ok(paths)
}

/// Basenames of Markdown link targets in `index` (prose mentions do not count).
pub fn linked_adr_basenames(index: &str) -> BTreeSet<String> {
    markdown_link_targets(index)
        .into_iter()
        .filter_map(|target| {
            let path = link_target_path(&target);
            Path::new(&path)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
        })
        .collect()
}

fn check_index_links(index: &str, adr_paths: &[String]) -> Vec<String> {
    let linked = linked_adr_basenames(index);
    let mut errors = Vec::new();
    for adr in adr_paths {
        let Some(base) = Path::new(adr)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
        else {
            errors.push(format!("{DOCS_INDEX}: invalid ADR path {adr}"));
            continue;
        };
        if !linked.contains(&base) {
            errors.push(format!(
                "{DOCS_INDEX}: does not link {adr} (add a markdown link whose target ends with {base})"
            ));
        }
    }
    errors
}

fn link_target_skipped(target: &str) -> bool {
    let t = target.trim();
    t.is_empty()
        || t.starts_with('#')
        || t.starts_with("http://")
        || t.starts_with("https://")
        || t.starts_with("mailto:")
}

fn link_target_path(target: &str) -> String {
    let t = target.trim().trim_matches('<').trim_matches('>');
    t.split('#').next().unwrap_or("").to_string()
}

fn markdown_link_targets(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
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
                        out.push(target);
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    fn temp_repo(case: &str, adrs: &[&str], index_body: &str) -> Result<PathBuf, String> {
        let dir = std::env::temp_dir().join(format!(
            "pcbcraft-doc-adr-index-{case}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join(DOCS_DIR)).map_err(|e| e.to_string())?;
        for adr in adrs {
            fs::write(dir.join(adr), "# stub\n").map_err(|e| e.to_string())?;
        }
        fs::write(dir.join(DOCS_INDEX), index_body).map_err(|e| e.to_string())?;
        Ok(dir)
    }

    #[test]
    fn discovers_all_adr_files_without_a_hand_kept_list() -> Result<(), String> {
        let root = temp_repo(
            "discovers_all",
            &["docs/adr-0001-a.md", "docs/adr-0002-b.md"],
            "| [a](adr-0001-a.md) |\n| [b](adr-0002-b.md) |\n",
        )?;
        let paths = discover_adr_paths(&root)?;
        if paths == ["docs/adr-0001-a.md", "docs/adr-0002-b.md"] {
            Ok(())
        } else {
            Err(format!("unexpected ADR list: {paths:?}"))
        }
    }

    #[test]
    fn fails_and_names_adr_missing_from_readme_index() -> Result<(), String> {
        let root = temp_repo(
            "fails_missing",
            &["docs/adr-0001-a.md", "docs/adr-0002-b.md"],
            "| [a](adr-0001-a.md) |\n",
        )?;
        match check(&root) {
            Err(err) if err.contains("docs/adr-0002-b.md") => Ok(()),
            Err(err) => Err(format!("expected missing ADR name, got {err}")),
            Ok(()) => Err("expected check to fail".into()),
        }
    }

    #[test]
    fn adr_filename_in_prose_does_not_satisfy_index() -> Result<(), String> {
        let errs = check_index_links(
            "see adr-0002-b.md in prose only",
            &["docs/adr-0002-b.md".into()],
        );
        if errs.iter().any(|e| e.contains("docs/adr-0002-b.md")) {
            Ok(())
        } else {
            Err(format!("expected prose-only failure, got {errs:?}"))
        }
    }

    #[test]
    fn readme_with_every_adr_linked_passes() -> Result<(), String> {
        let root = temp_repo(
            "readme_passes",
            &["docs/adr-0001-a.md", "docs/adr-0002-b.md"],
            "| [a](adr-0001-a.md) |\n| [b](adr-0002-b.md) |\n",
        )?;
        check(&root)
    }

    #[test]
    fn repository_docs_index_lists_every_adr() -> Result<(), String> {
        check(&crate::root()?)
    }

    #[test]
    fn general_adr_index_check_replaces_doc_cosim_interface() -> Result<(), String> {
        let root = crate::root()?;
        let index = read(&root, DOCS_INDEX)?;
        let errs = check_index_links(&index, &["docs/adr-0003-cosim-interface.md".into()]);
        if errs.is_empty() {
            Ok(())
        } else {
            Err(errs.join("\n"))
        }
    }
}
