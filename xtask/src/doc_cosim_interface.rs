//! Docs index link for docs/adr-0003-cosim-interface.md.
//!
//! # Rules
//! - Checks are pure over file text; `check` is the only place that reads the repo root.
//!
//! # Dependencies
//! - docs/adr-0003-cosim-interface.md
//! - docs/README.md
//!
//! # Do not
//! - Call the network from CI; match the markdown link target only.
use std::path::Path;

const ADR: &str = "docs/adr-0003-cosim-interface.md";
const DOCS_INDEX: &str = "docs/README.md";
const LINK_TARGET: &str = "(adr-0003-cosim-interface.md)";

/// Fails when `docs/README.md` does not link the co-simulation interface ADR.
pub fn check(root: &Path) -> Result<(), String> {
    let index = read(root, DOCS_INDEX)?;
    let errors = check_index_link(&index);
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}

fn read(root: &Path, rel: &str) -> Result<String, String> {
    std::fs::read_to_string(root.join(rel)).map_err(|e| format!("{rel}: {e}"))
}

fn check_index_link(index: &str) -> Vec<String> {
    let mut errors = Vec::new();
    if !index.contains(LINK_TARGET) {
        errors.push(format!(
            "{DOCS_INDEX}: does not link {ADR} (expected markdown target {LINK_TARGET})"
        ));
    }
    errors
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn docs_index_links_cosim_interface_adr_from_disk() -> Result<(), String> {
        check(&crate::root()?)
    }

    #[test]
    fn missing_index_link_fails() -> Result<(), String> {
        let errs = check_index_link("| [other](other.md) | x |");
        if errs.iter().any(|e| e.contains(ADR)) {
            Ok(())
        } else {
            Err(format!("expected index link error, got {errs:?}"))
        }
    }

    #[test]
    fn bare_filename_without_markdown_link_fails() -> Result<(), String> {
        let errs = check_index_link("see adr-0003-cosim-interface.md in prose");
        if !errs.is_empty() {
            Ok(())
        } else {
            Err("expected failure when ADR is named but not linked".into())
        }
    }
}
