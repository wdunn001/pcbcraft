//! Content checks for simulation decision choices in docs/adr-0001-simulation.md.
//!
//! # Rules
//! - Checks are pure over file text; `check` is the only place that reads the repo root.
//! - Each #1121 choice is matched only inside section 10, with phrases long enough to avoid false passes.
//!
//! # Dependencies
//! - docs/adr-0001-simulation.md
//!
//! # Do not
//! - Call the network from CI; match on fixed substrings from the decision record.
use std::path::Path;

const ADR: &str = "docs/adr-0001-simulation.md";

/// Validates that #1121 records all six simulation decisions in the ADR.
pub fn check(root: &Path) -> Result<(), String> {
    let text = read(root, ADR)?;
    let errors = check_text(&text);
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}

fn read(root: &Path, rel: &str) -> Result<String, String> {
    std::fs::read_to_string(root.join(rel)).map_err(|e| format!("{rel}: {e}"))
}

fn section_body<'a>(text: &'a str, heading: &str) -> Option<&'a str> {
    let start = text.find(heading)?;
    let after = &text[start + heading.len()..];
    let end = after.find("\n## ").unwrap_or(after.len());
    Some(&after[..end])
}

fn section_ten(text: &str) -> Option<&str> {
    section_body(text, "## 10. The engine")
}

fn check_text(text: &str) -> Vec<String> {
    let mut errors = Vec::new();
    let need = |errors: &mut Vec<String>, ok: bool, msg: &str| {
        if !ok {
            errors.push(format!("{ADR}: {msg}"));
        }
    };

    let sec1 = section_body(text, "## 1. Decision");
    need(
        &mut errors,
        sec1.is_some_and(|s| s.contains("Superseded by section 10")),
        "section 1 must note it is superseded by section 10",
    );
    let sec7 = section_body(text, "## 7. Out of version one");
    need(
        &mut errors,
        sec7.is_some_and(|s| s.contains("Superseded by section 10")),
        "section 7 must note it is superseded by section 10",
    );

    let Some(s10) = section_ten(text) else {
        errors.push(format!("{ADR}: missing section 10 (The engine)"));
        return errors;
    };

    need(
        &mut errors,
        s10.contains("Decided in #1121")
            && s10.contains("the app takes the `dune-core` engine, with pause and resume added"),
        "expected choice 1: dune-core engine with pause and resume (#1121)",
    );
    need(
        &mut errors,
        s10.contains("accepts ECL-2.0 for its BSIM4 files as a licence exception"),
        "expected choice 2: ECL-2.0 BSIM4 licence exception (#1121)",
    );
    need(
        &mut errors,
        s10.contains("accepts the UC Berkeley terms of use of BSIM3"),
        "expected UC Berkeley BSIM3 terms acceptance (#1121)",
    );
    need(
        &mut errors,
        s10.contains("Levels 1 to 3")
            && s10.contains("published list")
            && s10.contains("refused")
            && s10.contains("transient and AC in the app"),
        "expected choice 3: levels 1 to 3 with a published refusal list (#1121)",
    );
    need(
        &mut errors,
        s10.contains("fingerprint")
            && s10.contains("shared or published project")
            && s10.contains("author's own saved project"),
        "expected choice 4: fingerprint in shared projects, file text allowed locally (#1121)",
    );
    need(
        &mut errors,
        s10.contains("never shipped")
            && s10.contains("outside the product")
            && s10.contains("reference numbers")
            && s10.contains("test tooling"),
        "expected choice 5: reference simulator outside the product for test numbers only (#1121)",
    );
    need(
        &mut errors,
        s10.contains("pinned copy under `vendor/dune-core`") && s10.contains("#1161"),
        "expected choice 6: vendored engine under vendor/dune-core with long run open (#1161)",
    );
    need(
        &mut errors,
        !text.contains("Still open in #1121"),
        "must not list #1121 choices as still open",
    );
    need(
        &mut errors,
        text.contains("no longer holds"),
        "expected section 8 update that a dependency option exists",
    );
    errors
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_section_ten_pins() -> &'static str {
        "Decided in #1121: the app takes the `dune-core` engine, with pause and resume added\n\
         accepts ECL-2.0 for its BSIM4 files as a licence exception\n\
         accepts the UC Berkeley terms of use of BSIM3\n\
         Levels 1 to 3 published list refused transient and AC in the app\n\
         fingerprint shared or published project author's own saved project\n\
         never shipped outside the product reference numbers test tooling\n\
         pinned copy under `vendor/dune-core` #1161\n"
    }

    fn sample_adr_with_section_ten(section_ten_body: &str) -> String {
        format!(
            "## 1. Decision\n\nSuperseded by section 10.\n\n\
             ## 7. Out of version one\n\nSuperseded by section 10.\n\n\
             no longer holds\n\
             ## 10. The engine\n\n{section_ten_body}"
        )
    }

    #[test]
    fn docs_check_simulation_decision_reads_adr_from_disk() -> Result<(), String> {
        check(&crate::root()?)
    }

    #[test]
    fn a_newcomer_is_told_when_each_choice_is_removed_from_section_ten() -> Result<(), String> {
        let removals: [(&str, &str); 6] = [
            ("pause and resume added", "choice 1"),
            (
                "accepts ECL-2.0 for its BSIM4 files as a licence exception",
                "choice 2",
            ),
            ("Levels 1 to 3", "choice 3"),
            ("fingerprint", "choice 4"),
            ("never shipped", "choice 5"),
            ("pinned copy under `vendor/dune-core`", "choice 6"),
        ];
        for (needle, label) in removals {
            let body = sample_section_ten_pins().replace(needle, "");
            let text = sample_adr_with_section_ten(&body);
            let errs = check_text(&text);
            if errs.iter().any(|e| e.contains(label)) {
                continue;
            }
            return Err(format!(
                "expected error mentioning {label} after removing {needle:?}, got {errs:?}"
            ));
        }
        Ok(())
    }

    #[test]
    fn a_newcomer_is_told_when_a_choice_appears_only_outside_section_ten() -> Result<(), String> {
        let outside = sample_section_ten_pins();
        let text = format!(
            "## 1. Decision\n\nSuperseded by section 10.\n\n\
             ## 7. Out of version one\n\nSuperseded by section 10.\n\n\
             ## 8. Licence notes\n\n{outside}no longer holds\n\
             ## 10. The engine\n\n(empty)\n"
        );
        let errs = check_text(&text);
        if errs.len() >= 4 {
            Ok(())
        } else {
            Err(format!(
                "expected multiple choice errors when pins live only outside section 10, got {errs:?}"
            ))
        }
    }

    #[test]
    fn a_newcomer_is_told_when_the_supersession_note_is_missing() -> Result<(), String> {
        let text = sample_adr_with_section_ten(sample_section_ten_pins()).replace(
            "## 1. Decision\n\nSuperseded by section 10.",
            "## 1. Decision\n\n",
        );
        let errs = check_text(&text);
        if errs.iter().any(|e| e.contains("section 1 must note")) {
            Ok(())
        } else {
            Err(format!(
                "expected section 1 supersession error, got {errs:?}"
            ))
        }
    }

    #[test]
    fn missing_full_support_levels_fails() -> Result<(), String> {
        let body = sample_section_ten_pins().replace("Levels 1 to 3", "");
        let text = sample_adr_with_section_ten(&body);
        let errs = check_text(&text);
        if errs.iter().any(|e| e.contains("choice 3")) {
            Ok(())
        } else {
            Err(format!("expected choice 3 error, got {errs:?}"))
        }
    }

    #[test]
    fn still_open_wording_fails() -> Result<(), String> {
        let mut text = sample_adr_with_section_ten(sample_section_ten_pins());
        text.push_str("\nStill open in #1121\n");
        let errs = check_text(&text);
        if errs.iter().any(|e| e.contains("still open")) {
            Ok(())
        } else {
            Err(format!("expected still open error, got {errs:?}"))
        }
    }

    #[test]
    fn missing_vendor_path_fails() -> Result<(), String> {
        let body = sample_section_ten_pins().replace("pinned copy under `vendor/dune-core`", "");
        let text = sample_adr_with_section_ten(&body);
        let errs = check_text(&text);
        if errs.iter().any(|e| e.contains("choice 6")) {
            Ok(())
        } else {
            Err(format!("expected choice 6 error, got {errs:?}"))
        }
    }
}
