//! Issue numbers and assistant-backend table rows in scoped docs must match the fork tracker.
//!
//! # Rules
//! - Checks are pure over file text; `run` is the only place that reads the repo root.
//! - Stale numbers from before the tracker move fail the check.
//! - `docs/assistant-backends.md` rows are matched by protocol and feature columns, not feature alone.
//! - The `parallel_tool_calls` skip or filed state must appear on the same line as `parallel_tool_calls`.
//!
//! # Dependencies
//! - docs/assistant-backends.md
//! - CONTRIBUTING.md
//! - docs/doc-standard.md
//!
//! # Do not
//! - Call the GitHub API from CI; match on fixed stale numbers and required citations.
use std::path::Path;

const ASSISTANT_BACKENDS: &str = "docs/assistant-backends.md";
const CONTRIBUTING: &str = "CONTRIBUTING.md";
const REPORTER_HEADING: &str = "### Reporter";

/// Issue numbers that used to mean assistant wire work but now name unrelated issues.
const STALE_ASSISTANT_ISSUES: [u64; 5] = [472, 473, 474, 475, 633];

/// Every `#N` in text, in order, without duplicates.
fn issue_refs(text: &str) -> Vec<u64> {
    let mut out = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '#' {
            let mut j = i + 1;
            let mut n = String::new();
            while j < chars.len() && chars[j].is_ascii_digit() {
                n.push(chars[j]);
                j += 1;
            }
            if let Ok(v) = n.parse::<u64>()
                && v > 0
                && !out.contains(&v)
            {
                out.push(v);
            }
            i = j.max(i + 1);
        } else {
            i += 1;
        }
    }
    out
}

/// The Reporter subsection of CONTRIBUTING, up to the next `###` heading.
fn reporter_section(text: &str) -> Option<&str> {
    let start = text.find(REPORTER_HEADING)?;
    let after = &text[start + REPORTER_HEADING.len()..];
    let end = after.find("\n### ").unwrap_or(after.len());
    Some(&after[..end])
}

/// Validates cited issue numbers in the scoped docs.
pub fn check(root: &Path) -> Result<(), String> {
    let mut errors = Vec::new();
    errors.extend(check_assistant_backends(&read(root, ASSISTANT_BACKENDS)?));
    errors.extend(check_contributing_reporter(&read(root, CONTRIBUTING)?));
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}

fn read(root: &Path, rel: &str) -> Result<String, String> {
    let path = root.join(rel);
    std::fs::read_to_string(&path).map_err(|e| format!("{rel}: {e}"))
}

/// A markdown table row whose protocol and feature columns match.
fn table_row<'a>(text: &'a str, protocol: &str, feature: &str) -> Option<&'a str> {
    text.lines()
        .filter(|line| line.starts_with('|'))
        .find(|line| {
            let mut cols = line.split('|').skip(1);
            let protocol_col = cols.next().map(str::trim);
            let feature_col = cols.next().map(str::trim);
            protocol_col == Some(protocol) && feature_col == Some(feature)
        })
}

/// True when one line states whether `parallel_tool_calls` is filed or skipped.
fn parallel_tool_calls_documented(text: &str) -> bool {
    text.lines().any(|line| {
        line.contains("parallel_tool_calls")
            && (line.contains("decision 6") || line.contains("skipped, not filed"))
    })
}

fn row_must_contain(row: Option<&str>, needle: &str, label: &str, errors: &mut Vec<String>) {
    let Some(row) = row else {
        errors.push(format!(
            "{ASSISTANT_BACKENDS}: missing table row for {label}"
        ));
        return;
    };
    if !row.contains(needle) {
        errors.push(format!(
            "{ASSISTANT_BACKENDS}: {label} row must contain {needle:?}, got {row}"
        ));
    }
}

fn row_must_not_contain(row: Option<&str>, needle: &str, label: &str, errors: &mut Vec<String>) {
    let Some(row) = row else {
        errors.push(format!(
            "{ASSISTANT_BACKENDS}: missing table row for {label}"
        ));
        return;
    };
    if row.contains(needle) {
        errors.push(format!(
            "{ASSISTANT_BACKENDS}: {label} row must not contain {needle:?}, got {row}"
        ));
    }
}

fn check_assistant_backends(text: &str) -> Vec<String> {
    let refs = issue_refs(text);
    let mut errors = Vec::new();
    for stale in STALE_ASSISTANT_ISSUES {
        if refs.contains(&stale) {
            errors.push(format!(
                "{ASSISTANT_BACKENDS}: cites stale issue #{stale} from the old tracker"
            ));
        }
    }
    if !text.contains("#213") {
        errors.push(format!(
            "{ASSISTANT_BACKENDS}: expected a citation of issue #213 for local server presets"
        ));
    }
    if !text.contains("#378") {
        errors.push(format!(
            "{ASSISTANT_BACKENDS}: expected a citation of issue #378 for the wire-format audit"
        ));
    }
    row_must_contain(
        table_row(text, "OpenAI chat", "Streaming"),
        "| Yes |",
        "OpenAI chat streaming",
        &mut errors,
    );
    row_must_not_contain(
        table_row(text, "Anthropic Messages", "`stop_reason`"),
        "Partial",
        "Anthropic stop_reason",
        &mut errors,
    );
    row_must_contain(
        table_row(text, "Anthropic Messages", "`stop_reason`"),
        "`an_anthropic_reply_with_max_tokens_shows_a_note`",
        "Anthropic stop_reason test",
        &mut errors,
    );
    if !parallel_tool_calls_documented(text) {
        errors.push(format!(
            "{ASSISTANT_BACKENDS}: must state whether parallel_tool_calls is filed or skipped on the same line"
        ));
    }
    errors
}

fn check_contributing_reporter(text: &str) -> Vec<String> {
    let mut errors = Vec::new();
    let Some(section) = reporter_section(text) else {
        return vec![format!(
            "{CONTRIBUTING}: missing {REPORTER_HEADING} section"
        )];
    };
    if section.contains("status epic #95") || section.contains("program status epic #95") {
        errors.push(format!(
            "{CONTRIBUTING}: Reporter section still cites status epic #95; use #4"
        ));
    }
    if !section.contains("program status epic #4") {
        errors.push(format!(
            "{CONTRIBUTING}: Reporter section must cite the program status epic #4"
        ));
    }
    let refs = issue_refs(section);
    if refs.len() != 1 || refs[0] != 4 {
        errors.push(format!(
            "{CONTRIBUTING}: Reporter section must cite only issue #4, found {refs:?}"
        ));
    }
    errors
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reporter_section_stops_at_the_next_heading() -> Result<(), String> {
        let text = "### Reporter\nline #4\n\n### Worker\n#95\n";
        let section = reporter_section(text).ok_or("missing Reporter section")?;
        if !section.contains("#4") {
            return Err("section should cite #4".into());
        }
        if section.contains("#95") {
            return Err("section must not include the next heading's issue".into());
        }
        Ok(())
    }

    #[test]
    fn stale_assistant_numbers_fail() -> Result<(), String> {
        let bad = "| OpenAI | #472 |\n";
        let errs = check_assistant_backends(bad);
        if errs.iter().any(|e| e.contains("472")) {
            Ok(())
        } else {
            Err(format!("expected stale #472 error, got {errs:?}"))
        }
    }

    #[test]
    fn extra_child_issue_numbers_in_assistant_table_are_allowed() -> Result<(), String> {
        let ok = "| OpenAI chat | Streaming | spec | Yes | `chat_requests_ask_for_streaming_on_both_protocols` |\n\
                    | Anthropic Messages | `stop_reason` | spec | Yes | `an_anthropic_reply_with_max_tokens_shows_a_note` |\n\
                    | Follow-up | Tracking | spec | Yes | #1000 |\n\
                    Audit tracking issue: #378.\n\
                    6. `parallel_tool_calls` on llama.cpp is skipped, not filed.\n\
                    | Ollama | Context | spec | Yes | #213 |\n";
        let errs = check_assistant_backends(ok);
        if errs.is_empty() {
            Ok(())
        } else {
            Err(format!("child issue rows should pass: {errs:?}"))
        }
    }

    #[test]
    fn a_partial_stop_reason_row_fails() -> Result<(), String> {
        let bad = "| OpenAI chat | Streaming | spec | Yes | `chat_requests_ask_for_streaming_on_both_protocols` |\n\
                     | Anthropic Messages | `stop_reason` | spec | Yes | Partial `an_anthropic_reply_with_max_tokens_shows_a_note` |\n\
                     Audit tracking issue: #378.\n\
                     6. `parallel_tool_calls` on llama.cpp is skipped, not filed.\n\
                     | Ollama | Context | spec | Yes | #213 |\n";
        let errs = check_assistant_backends(bad);
        if errs
            .iter()
            .any(|e| e.contains("Anthropic stop_reason row must not contain"))
        {
            Ok(())
        } else {
            Err(format!(
                "expected Partial stop_reason row error, got {errs:?}"
            ))
        }
    }

    #[test]
    fn a_stop_reason_row_without_the_required_test_name_fails() -> Result<(), String> {
        let bad = "| OpenAI chat | Streaming | spec | Yes | `chat_requests_ask_for_streaming_on_both_protocols` |\n\
                     | Anthropic Messages | `stop_reason` | spec | Yes | none |\n\
                     Audit tracking issue: #378.\n\
                     6. `parallel_tool_calls` on llama.cpp is skipped, not filed.\n\
                     | Ollama | Context | spec | Yes | #213 |\n";
        let errs = check_assistant_backends(bad);
        if errs
            .iter()
            .any(|e| e.contains("Anthropic stop_reason test row must contain"))
        {
            Ok(())
        } else {
            Err(format!(
                "expected stop_reason test name error, got {errs:?}"
            ))
        }
    }

    #[test]
    fn a_missing_parallel_tool_calls_statement_fails() -> Result<(), String> {
        let bad = "| OpenAI chat | Streaming | spec | Yes | `chat_requests_ask_for_streaming_on_both_protocols` |\n\
                     | Anthropic Messages | `stop_reason` | spec | Yes | `an_anthropic_reply_with_max_tokens_shows_a_note` |\n\
                     Audit tracking issue: #378.\n\
                     6. `parallel_tool_calls` on llama.cpp still needs a filed or skipped line.\n\
                     unrelated decision 6 in another paragraph.\n\
                     | Ollama | Context | spec | Yes | #213 |\n";
        let errs = check_assistant_backends(bad);
        if errs
            .iter()
            .any(|e| e.contains("parallel_tool_calls") && e.contains("same line"))
        {
            Ok(())
        } else {
            Err(format!("expected parallel_tool_calls error, got {errs:?}"))
        }
    }

    #[test]
    fn another_protocols_streaming_row_does_not_satisfy_the_openai_rule() -> Result<(), String> {
        let bad = "| Anthropic Messages | Streaming | spec | Yes | streaming parse |\n\
                     | Anthropic Messages | `stop_reason` | spec | Yes | `an_anthropic_reply_with_max_tokens_shows_a_note` |\n\
                     Audit tracking issue: #378.\n\
                     6. `parallel_tool_calls` on llama.cpp is skipped, not filed.\n\
                     | Ollama | Context | spec | Yes | #213 |\n";
        let errs = check_assistant_backends(bad);
        if errs.iter().any(|e| e.contains("OpenAI chat streaming")) {
            Ok(())
        } else {
            Err(format!("expected OpenAI streaming row error, got {errs:?}"))
        }
    }

    #[test]
    fn assistant_backends_openai_streaming_no_fails() -> Result<(), String> {
        let bad = "| OpenAI chat | Streaming | spec | No | none |\n\
                     Audit tracking issue: #378.\n\
                     6. `parallel_tool_calls` on llama.cpp is skipped, not filed.\n\
                     | Ollama | Context | spec | Yes | #213 |\n\
                     | Anthropic Messages | `stop_reason` | spec | Yes | `an_anthropic_reply_with_max_tokens_shows_a_note` |\n";
        let errs = check_assistant_backends(bad);
        if errs.iter().any(|e| e.contains("OpenAI chat streaming")) {
            Ok(())
        } else {
            Err(format!("expected streaming row error, got {errs:?}"))
        }
    }

    #[test]
    fn reporter_must_use_status_epic_four() -> Result<(), String> {
        let bad = "4. Add the new issue to the program status epic #95.\n";
        if check_contributing_reporter(bad).is_empty() {
            return Err("expected error for status epic #95".into());
        }
        let ok = "### Reporter\n4. Add the new issue to the program status epic #4.\n### Worker\n";
        if check_contributing_reporter(ok).is_empty() {
            Ok(())
        } else {
            Err("expected ok for status epic #4".into())
        }
    }
}
