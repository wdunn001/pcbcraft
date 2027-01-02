//! Keeps test point command, field and check documentation in `docs/layout.md`.
//!
//! # Rules
//! - `check` reads `docs/layout.md` and requires one section with the command, field and check ids.
//! - Acceptance follows issue #2358.
//!
//! # Dependencies
//! - docs/layout.md
//!
//! # Do not
//! - Duplicate the user guide; this file only guards the maintainer reference.

use std::path::Path;

const LAYOUT_MD: &str = "docs/layout.md";
const SECTION_HEADING: &str = "## rules.testpoint_ground_distance_mm and the test point checks";

/// Strings that must appear inside the test point section.
const SECTION_NEEDLES: &[&str] = &[
    "rules.testpoint_ground_distance_mm",
    "Expected reading",
    "`testpoint_coverage`",
    "`testpoint_ground`",
    "`testpoint_expected_reading`",
    "`testpoint_reading`",
];

/// Fails when `docs/layout.md` omits the test point reference section.
pub fn check(root: &Path) -> Result<(), String> {
    let problems = check_text(&read(root, LAYOUT_MD)?);
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems.join("\n"))
    }
}

fn read(root: &Path, rel: &str) -> Result<String, String> {
    let path = root.join(rel);
    std::fs::read_to_string(&path).map_err(|e| format!("{rel}: {e}"))
}

/// Collects problems so unit tests can call the logic without disk I/O.
pub fn check_text(layout: &str) -> Vec<String> {
    let Some(section) = testpoint_section(layout) else {
        return vec![format!("{LAYOUT_MD} missing section `{SECTION_HEADING}`")];
    };
    let mut out = Vec::new();
    for needle in SECTION_NEEDLES {
        if !section.contains(needle) {
            out.push(format!(
                "{LAYOUT_MD} test point section must mention `{needle}`"
            ));
        }
    }
    out
}

fn testpoint_section(layout: &str) -> Option<&str> {
    let start = layout.find(SECTION_HEADING)?;
    let rest = &layout[start + SECTION_HEADING.len()..];
    let end = rest.find("\n## ").unwrap_or(rest.len());
    Some(&rest[..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_layout_reference_documents_testpoint_command_field_and_checks() -> Result<(), String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        check(&root)
    }

    #[test]
    fn a_missing_testpoint_section_is_one_clear_error() {
        let bad = check_text("# Layout commands\n\n## Scope\n");
        assert_eq!(bad.len(), 1);
        assert!(bad[0].contains("missing section"));
    }
}
