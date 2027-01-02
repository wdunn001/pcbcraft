//! Content checks for simulation decision choices in docs/adr-0001-simulation.md.
//!
//! # Rules
//! - Checks are pure over file text; disk reads go only through `check_with`.
//! - Each #1121 choice is matched only inside section 10, with phrases long enough to avoid false passes.
//! - The section 8 update and the `Still open in #1121` guard use the full file.
//!
//! # Dependencies
//! - docs/adr-0001-simulation.md
//!
//! # Do not
//! - Call the network from CI; match on fixed substrings from the decision record.
//! - Match choice substrings outside section 10; earlier sections mention the same names.
use std::path::Path;

const ADR: &str = "docs/adr-0001-simulation.md";

/// Validates that #1121 records all six simulation decisions in the ADR.
pub fn check(root: &Path) -> Result<(), String> {
    check_with(&mut |rel| {
        std::fs::read_to_string(root.join(rel)).map_err(|e| format!("{rel}: {e}"))
    })
}

/// Same validation as [`check`], with all file reads routed through `read_file`.
pub fn check_with(
    read_file: &mut impl FnMut(&str) -> Result<String, String>,
) -> Result<(), String> {
    let text = read_file(ADR)?;
    let errors = check_text(&text);
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}

/// Text after `heading`, up to the next `##` heading or the end of the file.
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
    need(
        &mut errors,
        section_one_scope(text),
        "section 1 must point transient and AC scope to section 10, not an external engine only",
    );
    need(
        &mut errors,
        section_seven_superseded(text),
        "section 7 must mark transient and AC as superseded by section 10",
    );
    errors
}

fn section_one_scope(text: &str) -> bool {
    let Some(end) = text.find("## 2.") else {
        return false;
    };
    let head = &text[..end];
    head.contains("section 10")
        && head.contains("#1121")
        && !head.contains("leaves transient work to whichever engine the user already trusts")
}

fn section_seven_superseded(text: &str) -> bool {
    let Some(start) = text.find("## 7. Out of version one") else {
        return false;
    };
    let rest = &text[start..];
    let end = rest.find("## 8.").unwrap_or(rest.len());
    let body = &rest[..end];
    body.contains("Superseded")
        && body.contains("section 10")
        && body.contains("#1121")
        && body.contains("Level 2")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header_dependency_paths() -> Vec<String> {
        let src = include_str!("doc_simulation_decision.rs");
        let mut in_deps = false;
        let mut listed = Vec::new();
        for line in src.lines() {
            let t = line.trim();
            if t == "//! # Dependencies" {
                in_deps = true;
                continue;
            }
            if in_deps {
                if t.starts_with("//! # ") {
                    break;
                }
                if let Some(rest) = t.strip_prefix("//! - ") {
                    listed.push(rest.trim().to_string());
                }
            }
        }
        listed
    }

    fn sorted_path_strings(mut paths: Vec<String>) -> Vec<String> {
        paths.sort();
        paths
    }

    fn dependency_paths_match_read_paths(listed: &[String], reads: &[&str]) -> Result<(), String> {
        let listed = sorted_path_strings(listed.to_vec());
        let read = sorted_path_strings(reads.iter().map(|p| p.to_string()).collect());
        if listed == read {
            Ok(())
        } else {
            Err(format!(
                "header dependencies {listed:?} must match disk reads {read:?}"
            ))
        }
    }

    fn read_repo_file(root: &Path, rel: &str) -> Result<String, String> {
        std::fs::read_to_string(root.join(rel)).map_err(|e| format!("{rel}: {e}"))
    }

    /// Repo-relative paths `check_with` reads, in invocation order.
    fn paths_read_during_check(root: &Path) -> Result<Vec<String>, String> {
        let mut paths = Vec::new();
        let mut recording = |rel: &str| {
            paths.push(rel.to_string());
            read_repo_file(root, rel)
        };
        if let Err(err) = check_with(&mut recording)
            && paths.is_empty()
        {
            return Err(err);
        }
        Ok(paths)
    }

    #[test]
    fn file_header_lists_only_paths_the_check_reads() -> Result<(), String> {
        let root = crate::root()?;
        let paths = paths_read_during_check(&root)?;
        if paths.is_empty() {
            return Err("check must read at least one path".to_string());
        }
        let read_refs: Vec<&str> = paths.iter().map(|p| p.as_str()).collect();
        dependency_paths_match_read_paths(&header_dependency_paths(), &read_refs)
    }

    #[test]
    fn expected_paths_come_from_what_check_reads() -> Result<(), String> {
        let root = crate::root()?;
        let paths = paths_read_during_check(&root)?;
        if paths.is_empty() {
            return Err("check must read at least one path".to_string());
        }
        let read_refs: Vec<&str> = paths.iter().map(|p| p.as_str()).collect();
        dependency_paths_match_read_paths(&header_dependency_paths(), &read_refs)
    }

    /// Copies only header-listed files into a fresh directory so any extra `check` read fails.
    fn temp_root_with_header_files_only(repo_root: &Path) -> Result<std::path::PathBuf, String> {
        let dir = std::env::temp_dir().join(format!(
            "pcbcraft-sim-decision-header-only-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        for rel in header_dependency_paths() {
            let dst = dir.join(&rel);
            if let Some(parent) = dst.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let content = read_repo_file(repo_root, &rel)?;
            std::fs::write(&dst, content).map_err(|e| e.to_string())?;
        }
        Ok(dir)
    }

    #[test]
    fn extra_disk_read_in_check_fails_on_header_only_tree() -> Result<(), String> {
        let repo_root = crate::root()?;
        let temp = temp_root_with_header_files_only(&repo_root)?;
        let outcome = check(&temp);
        let _ = std::fs::remove_dir_all(&temp);
        outcome
    }

    #[test]
    fn header_lists_file_check_does_not_read_fails() -> Result<(), String> {
        let root = crate::root()?;
        let mut listed = header_dependency_paths();
        listed.push("docs/doc-standard.md".to_string());
        let paths = paths_read_during_check(&root)?;
        let read_refs: Vec<&str> = paths.iter().map(|p| p.as_str()).collect();
        if dependency_paths_match_read_paths(&listed, &read_refs).is_err() {
            Ok(())
        } else {
            Err("expected failure when the header lists a path check does not read".to_string())
        }
    }

    #[test]
    fn header_and_check_reads_match_passes() -> Result<(), String> {
        let root = crate::root()?;
        let paths = paths_read_during_check(&root)?;
        let read_refs: Vec<&str> = paths.iter().map(|p| p.as_str()).collect();
        dependency_paths_match_read_paths(&header_dependency_paths(), &read_refs)
    }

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
    fn missing_pause_and_resume_fails() -> Result<(), String> {
        let body = sample_section_ten_pins().replace("pause and resume", "");
        let text = sample_adr_with_section_ten(&body);
        let errs = check_text(&text);
        if errs.iter().any(|e| e.contains("choice 1")) {
            Ok(())
        } else {
            Err(format!("expected choice 1 error, got {errs:?}"))
        }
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
    fn missing_bsim4_licence_exception_fails() -> Result<(), String> {
        let body = sample_section_ten_pins().replace("licence exception", "");
        let text = sample_adr_with_section_ten(&body);
        let errs = check_text(&text);
        if errs.iter().any(|e| e.contains("choice 2")) {
            Ok(())
        } else {
            Err(format!("expected choice 2 error, got {errs:?}"))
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
    fn missing_fingerprint_policy_fails() -> Result<(), String> {
        let body = sample_section_ten_pins().replace("fingerprint", "");
        let text = sample_adr_with_section_ten(&body);
        let errs = check_text(&text);
        if errs.iter().any(|e| e.contains("choice 4")) {
            Ok(())
        } else {
            Err(format!("expected choice 4 error, got {errs:?}"))
        }
    }

    #[test]
    fn missing_reference_simulator_outside_product_fails() -> Result<(), String> {
        let body = sample_section_ten_pins().replace("never shipped", "");
        let text = sample_adr_with_section_ten(&body);
        let errs = check_text(&text);
        if errs.iter().any(|e| e.contains("choice 5")) {
            Ok(())
        } else {
            Err(format!("expected choice 5 error, got {errs:?}"))
        }
    }

    #[test]
    fn missing_section_eight_supersession_fails() -> Result<(), String> {
        let text =
            sample_adr_with_section_ten(sample_section_ten_pins()).replace("no longer holds", "");
        let errs = check_text(&text);
        if errs.iter().any(|e| e.contains("section 8")) {
            Ok(())
        } else {
            Err(format!("expected section 8 error, got {errs:?}"))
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

    #[test]
    fn choices_only_outside_section_10_fail() -> Result<(), String> {
        let choices = sample_section_ten_pins();
        let misplaced =
            format!("## 8. Licence\n{choices}\nno longer holds\n\n## 10. The engine\nTBD.\n");
        let errs = check_text(&misplaced);
        for number in 1..=6 {
            let label = format!("choice {number}");
            if !errs.iter().any(|e| e.contains(&label)) {
                return Err(format!(
                    "expected {label} error for misplaced text, got {errs:?}"
                ));
            }
        }
        Ok(())
    }

    #[test]
    fn section_10_stops_at_the_next_heading() -> Result<(), String> {
        let decision =
            "Decided in #1121: the app takes the `dune-core` engine, with pause and resume added\n";
        let without_decision = adr_with_scope_sections(
            "Superseded by section 10 (#1121) for transient and AC.",
            "Superseded by section 10. Level 2 covers transient and AC after #1121.",
        )
        .replace(decision, "");
        let sample = format!("{without_decision}\n## 11. Later\n{decision}");
        let errs = check_text(&sample);
        if errs.len() == 1 && errs.iter().any(|e| e.contains("choice 1")) {
            Ok(())
        } else {
            Err(format!(
                "expected only a choice 1 error when the decision moved to section 11, got {errs:?}"
            ))
        }
    }

    fn adr_with_scope_sections(section_one: &str, section_seven_body: &str) -> String {
        format!(
            "## 1. Decision\n\n{section_one}\n\n\
             ## 2. Method\n\n\
             ## 7. Out of version one\n\n{section_seven_body}\n\n\
             ## 8. Licence notes\n\nno longer holds\n\n\
             ## 10. The engine\n\n{}",
            sample_section_ten_pins()
        )
    }

    #[test]
    fn external_engine_transient_wording_in_section_one_fails() -> Result<(), String> {
        let sample = adr_with_scope_sections(
            "Superseded by section 10 (#1121). This leaves transient work to whichever engine the user already trusts.",
            "Superseded by section 10. Level 2 covers transient and AC after #1121.",
        );
        let errs = check_text(&sample);
        if errs.len() == 1 && errs.iter().all(|e| e.contains("section 1 must point")) {
            Ok(())
        } else {
            Err(format!("expected section 1 error, got {errs:?}"))
        }
    }

    #[test]
    fn section_seven_without_superseded_fails() -> Result<(), String> {
        let sample = adr_with_scope_sections(
            "Superseded by section 10 (#1121) for transient and AC.",
            "- Transient only SPICE hand-off",
        );
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("section 7 must mark")) {
            Ok(())
        } else {
            Err(format!("expected section 7 error, got {errs:?}"))
        }
    }
}
