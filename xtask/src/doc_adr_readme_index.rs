//! Docs index rows for hardware-in-the-loop serial/USB and firmware execution ADRs.
//!
//! # Rules
//! - Checks are pure over file text; `check` is the only place that reads the repo root.
//! - Status in `docs/README.md` must match the `Status:` line in each ADR file.
//!
//! # Dependencies
//! - docs/adr-0002-hitl-serial-usb.md
//! - docs/adr-0004-firmware-execution.md
//! - docs/README.md
//!
//! # Do not
//! - Call the network from CI; match markdown link targets and status labels only.
use std::path::Path;

const DOCS_INDEX: &str = "docs/README.md";

struct AdrIndexRule {
    adr_rel: &'static str,
    link_target: &'static str,
}

const RULES: [AdrIndexRule; 2] = [
    AdrIndexRule {
        adr_rel: "docs/adr-0002-hitl-serial-usb.md",
        link_target: "(adr-0002-hitl-serial-usb.md)",
    },
    AdrIndexRule {
        adr_rel: "docs/adr-0004-firmware-execution.md",
        link_target: "(adr-0004-firmware-execution.md)",
    },
];

/// Fails when `docs/README.md` omits an ADR row or its status does not match the record.
pub fn check(root: &Path) -> Result<(), String> {
    let index = read(root, DOCS_INDEX)?;
    let mut errors = Vec::new();
    for rule in &RULES {
        let adr = read(root, rule.adr_rel)?;
        errors.extend(check_one(&index, rule, &adr));
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}

fn read(root: &Path, rel: &str) -> Result<String, String> {
    std::fs::read_to_string(root.join(rel)).map_err(|e| format!("{rel}: {e}"))
}

fn adr_status_word(text: &str) -> Option<&str> {
    let line = text
        .lines()
        .find(|line| line.trim_start().starts_with("Status:"))?;
    let after = line.trim().strip_prefix("Status:")?.trim();
    let word = after
        .split(|c: char| c == '.' || c.is_whitespace())
        .next()?;
    if word.is_empty() { None } else { Some(word) }
}

fn index_row_line<'a>(index: &'a str, link_target: &str) -> Option<&'a str> {
    index.lines().find(|line| line.contains(link_target))
}

fn check_one(index: &str, rule: &AdrIndexRule, adr: &str) -> Vec<String> {
    let mut errors = Vec::new();
    if !index.contains(rule.link_target) {
        errors.push(format!(
            "{DOCS_INDEX}: does not link {} (expected markdown target {})",
            rule.adr_rel, rule.link_target
        ));
        return errors;
    }
    let Some(status) = adr_status_word(adr) else {
        errors.push(format!("{}: missing Status: line", rule.adr_rel));
        return errors;
    };
    let status_in_row = format!("({status})");
    let Some(row) = index_row_line(index, rule.link_target) else {
        return errors;
    };
    if !row.contains(&status_in_row) {
        errors.push(format!(
            "{DOCS_INDEX}: row for {} must show status {status_in_row} from {}",
            rule.adr_rel, rule.adr_rel
        ));
    }
    let decision_prefix = "Decision record";
    if !row.contains(decision_prefix) {
        errors.push(format!(
            "{DOCS_INDEX}: row for {} must describe the record (expected `{decision_prefix}`)",
            rule.adr_rel
        ));
    } else if let Some(tail) = row.split(decision_prefix).nth(1) {
        let description = tail
            .split_once(": ")
            .map(|(_, rest)| rest.trim())
            .unwrap_or("");
        if description.len() < 8 {
            errors.push(format!(
                "{DOCS_INDEX}: row for {} needs a short description of the decision",
                rule.adr_rel
            ));
        }
    }
    errors
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_index() -> &'static str {
        "| [adr-0002-hitl-serial-usb.md](adr-0002-hitl-serial-usb.md) | Decision record (Proposed): serial and USB providers for hardware in the loop |\n\
         | [adr-0004-firmware-execution.md](adr-0004-firmware-execution.md) | Decision record (Proposed): firmware execution routes |\n"
    }

    fn sample_adr_status() -> &'static str {
        "Status: Proposed. Epic follow-up.\n"
    }

    #[test]
    fn readme_links_adr_0002_hitl_serial_usb() -> Result<(), String> {
        let index = sample_index();
        let errs = check_one(index, &RULES[0], sample_adr_status());
        if errs.is_empty() {
            Ok(())
        } else {
            Err(format!("expected hitl index row ok, got {errs:?}"))
        }
    }

    #[test]
    fn readme_links_adr_0004_firmware_execution() -> Result<(), String> {
        let index = sample_index();
        let errs = check_one(index, &RULES[1], sample_adr_status());
        if errs.is_empty() {
            Ok(())
        } else {
            Err(format!("expected firmware index row ok, got {errs:?}"))
        }
    }

    #[test]
    fn readme_adr_rows_match_record_status() -> Result<(), String> {
        let index = sample_index().replace("(Proposed)", "(Accepted)");
        let errs_hitl = check_one(&index, &RULES[0], sample_adr_status());
        let errs_fw = check_one(&index, &RULES[1], sample_adr_status());
        if errs_hitl.iter().any(|e| e.contains("Proposed"))
            && errs_fw.iter().any(|e| e.contains("Proposed"))
        {
            Ok(())
        } else {
            Err(format!(
                "expected status mismatch errors, got hitl={errs_hitl:?} fw={errs_fw:?}"
            ))
        }
    }

    #[test]
    fn missing_hitl_link_fails() -> Result<(), String> {
        let index = "| [adr-0004-firmware-execution.md](adr-0004-firmware-execution.md) | Decision record (Proposed): firmware |\n";
        let errs = check_one(index, &RULES[0], sample_adr_status());
        if errs.iter().any(|e| e.contains("adr-0002-hitl-serial-usb")) {
            Ok(())
        } else {
            Err(format!("expected missing link error, got {errs:?}"))
        }
    }

    #[test]
    fn docs_index_adr_rows_from_disk() -> Result<(), String> {
        check(&crate::root()?)
    }
}
