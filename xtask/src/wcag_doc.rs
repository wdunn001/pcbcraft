//! Validates `docs/accessibility-wcag.md` against the issue #192 acceptance rules.
//!
//! # Rules
//! - Parsing is pure over file text; `check` is the only place that reads the repo root.
//! - Every table row uses one of the allowed status words.
//! - Every Gap row links to an open issue on the fork tracker.
//!
//! # Dependencies
//! - docs/accessibility-wcag.md
//!
//! # Do not
//! - Call the GitHub API from CI; only read the committed markdown.
use std::collections::BTreeSet;
use std::path::Path;

const WCAG_DOC: &str = "docs/accessibility-wcag.md";
const TABLE_START: &str = "## Success criteria";
const TABLE_END: &str = "## Desktop equivalents";

const ALLOWED_STATUS: [&str; 5] = [
    "Met",
    "Gap",
    "Audit",
    "Not applicable",
    "Accepted limitation",
];

/// One row of the success-criteria table.
#[derive(Debug, PartialEq, Eq)]
struct Row {
    sc: String,
    level: String,
    status: String,
    issue: String,
}

/// Entry point for the docs check.
pub fn check(root: &Path) -> Result<(), String> {
    let path = root.join(WCAG_DOC);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{WCAG_DOC}: {e}"))?;
    let errors = check_text(&text);
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}

fn check_text(text: &str) -> Vec<String> {
    let mut errors = Vec::new();
    let Some(table) = table_body(text) else {
        errors.push(format!(
            "{WCAG_DOC}: missing table between {TABLE_START} and {TABLE_END}"
        ));
        return errors;
    };
    let rows: Vec<Row> = table
        .lines()
        .filter(|line| line.starts_with('|') && !line.contains("---"))
        .filter_map(parse_row)
        .collect();
    if rows.is_empty() {
        errors.push(format!(
            "{WCAG_DOC}: success-criteria table has no data rows"
        ));
        return errors;
    }
    if rows.len() != 55 {
        errors.push(format!(
            "{WCAG_DOC}: expected 55 Level A and AA rows, found {}",
            rows.len()
        ));
    }
    let mut level_a = 0_u32;
    let mut level_aa = 0_u32;
    let mut seen = BTreeSet::new();
    for row in &rows {
        if !seen.insert(row.sc.clone()) {
            errors.push(format!("{WCAG_DOC}: duplicate row for SC {}", row.sc));
        }
        match row.level.as_str() {
            "A" => level_a += 1,
            "AA" => level_aa += 1,
            _ => errors.push(format!(
                "{WCAG_DOC}: SC {} has unknown level {}",
                row.sc, row.level
            )),
        }
        if !ALLOWED_STATUS.contains(&row.status.as_str()) {
            errors.push(format!(
                "{WCAG_DOC}: SC {} has status {:?}, expected one of {:?}",
                row.sc, row.status, ALLOWED_STATUS
            ));
        }
        if row.status == "Accepted limitation" && row.sc != "1.4.12" {
            errors.push(format!(
                "{WCAG_DOC}: SC {} uses Accepted limitation, which applies only to 1.4.12",
                row.sc
            ));
        }
        if row.status == "Gap" {
            if row.issue.trim().eq_ignore_ascii_case("none") {
                errors.push(format!(
                    "{WCAG_DOC}: SC {} is Gap but the Issue column is none",
                    row.sc
                ));
            } else if !row.issue.contains("github.com/wdunn001/pcbcraft/issues/") {
                errors.push(format!(
                    "{WCAG_DOC}: SC {} is Gap but Issue does not link the fork tracker",
                    row.sc
                ));
            }
        }
        if row.sc == "1.4.12" && row.status != "Accepted limitation" {
            errors.push(format!(
                "{WCAG_DOC}: SC 1.4.12 must be Accepted limitation, not {}",
                row.status
            ));
        }
    }
    if level_a != 31 {
        errors.push(format!(
            "{WCAG_DOC}: expected 31 Level A rows, found {level_a}"
        ));
    }
    if level_aa != 24 {
        errors.push(format!(
            "{WCAG_DOC}: expected 24 Level AA rows, found {level_aa}"
        ));
    }
    errors
}

fn table_body(text: &str) -> Option<&str> {
    let start = text.find(TABLE_START)?;
    let after = &text[start + TABLE_START.len()..];
    let end = after.find(TABLE_END)?;
    Some(after[..end].trim())
}

fn parse_row(line: &str) -> Option<Row> {
    if line.contains("Criterion | Level") {
        return None;
    }
    let cells: Vec<&str> = line.split('|').map(str::trim).collect();
    if cells.len() < 10 {
        return None;
    }
    let criterion = cells[1];
    if !criterion.chars().next()?.is_ascii_digit() {
        return None;
    }
    let sc = criterion.split_whitespace().next()?.to_string();
    Some(Row {
        sc,
        level: cells[2].to_string(),
        status: cells[3].to_string(),
        issue: cells[8].to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = r#"
## Success criteria

| Criterion | Level | Status | Applies | Where | How met today | Gap | Issue |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 1.1.1 Non-text Content | A | Gap | Yes | Canvas | names | miss | [#131](https://github.com/wdunn001/pcbcraft/issues/131) |
| 1.4.12 Text Spacing | AA | Accepted limitation | Yes | Desktop | spacing | toolkit | none |
| 2.3.1 Three Flashes or Below Threshold | A | Met | Yes | Desktop | none | none | none |

## Desktop equivalents
"#;

    #[test]
    fn gap_without_issue_fails() -> Result<(), String> {
        let bad = FIXTURE.replace(
            "[#131](https://github.com/wdunn001/pcbcraft/issues/131)",
            "none",
        );
        let errs = check_text(&bad);
        if errs
            .iter()
            .any(|e| e.contains("1.1.1") && e.contains("Gap"))
        {
            Ok(())
        } else {
            Err(format!("expected Gap issue error, got {errs:?}"))
        }
    }

    #[test]
    fn accepted_limitation_only_on_text_spacing() -> Result<(), String> {
        let bad = FIXTURE
            .replace(
                "| 1.1.1 Non-text Content | A | Gap |",
                "| 1.1.1 Non-text Content | A | Accepted limitation |",
            )
            .replace(
                "[#131](https://github.com/wdunn001/pcbcraft/issues/131)",
                "none",
            );
        let errs = check_text(&bad);
        if errs
            .iter()
            .any(|e| e.contains("1.1.1") && e.contains("Accepted limitation"))
        {
            Ok(())
        } else {
            Err(format!(
                "expected Accepted limitation exclusivity error, got {errs:?}"
            ))
        }
    }

    #[test]
    fn text_spacing_must_not_be_gap() -> Result<(), String> {
        let bad = FIXTURE.replace("Accepted limitation", "Gap");
        let errs = check_text(&bad);
        if errs.iter().any(|e| e.contains("1.4.12")) {
            Ok(())
        } else {
            Err(format!("expected 1.4.12 error, got {errs:?}"))
        }
    }

    #[test]
    fn fixture_passes_when_counts_are_ignored() -> Result<(), String> {
        let errs = check_text(FIXTURE);
        if errs.iter().any(|e| e.contains("expected 55")) {
            Ok(())
        } else if errs.is_empty() {
            Err("short fixture should fail the 55-row count".into())
        } else {
            Ok(())
        }
    }
}
