//! Content checks for docs/adr-0002-co-simulation-protocol.md.
//!
//! # Rules
//! - Checks are pure over file text; `check` is the only place that reads the repo root.
//!
//! # Dependencies
//! - docs/adr-0002-co-simulation-protocol.md
//! - docs/doc-standard.md
//!
//! # Do not
//! - Call the network from CI; match on fixed substrings from the decision record.
use std::path::Path;

const ADR: &str = "docs/adr-0002-co-simulation-protocol.md";
const FRAME_FIELDS_SENTENCE: &str =
    "JSON objects carry a `type`, `version` and `seq` field for identification and ordering";

/// Each pin is a transport or frame option line with its verdict, not a loose word elsewhere in the ADR.
const OPTION_BULLETS: &[(&str, &str)] = &[
    (
        "**WebSocket to a local address.** Chosen.",
        "expected transport WebSocket option marked Chosen",
    ),
    (
        "**Named pipe (Unix domain socket / Windows named pipe).** Rejected.",
        "expected transport named pipe option marked Rejected",
    ),
    (
        "**Standard input/output stream.** Rejected.",
        "expected transport stdio option marked Rejected",
    ),
    (
        "**JSON text frames.** Chosen.",
        "expected frame JSON text option marked Chosen",
    ),
    (
        "**Binary frames (protobuf or flat buffers).** Rejected.",
        "expected frame binary protobuf option marked Rejected",
    ),
    (
        "**WebSocket data channels with structured messages.** Rejected.",
        "expected frame WebSocket data channels option marked Rejected",
    ),
];

/// Validates the co-simulation protocol ADR against the SIM-8-01 acceptance list.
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

fn check_text(text: &str) -> Vec<String> {
    let mut errors = Vec::new();
    let need = |errors: &mut Vec<String>, ok: bool, msg: &str| {
        if !ok {
            errors.push(format!("{ADR}: {msg}"));
        }
    };
    need(
        &mut errors,
        text.contains("Status: Accepted")
            && text.contains("Part of #470")
            && text.contains("SIM-8-01")
            && text.contains("Depends on: #562"),
        "expected Accepted status tying SIM-8-01 to epic #470 and dependency #562",
    );
    for (pin, msg) in OPTION_BULLETS {
        need(&mut errors, text.contains(pin), msg);
    }
    need(
        &mut errors,
        text.contains(FRAME_FIELDS_SENTENCE),
        "expected JSON frame fields sentence naming type, version and seq",
    );
    need(
        &mut errors,
        text.contains("semantic versioning")
            && text.contains("major version")
            && text.contains("minor version"),
        "expected semantic versioning rules in the handshake section",
    );
    need(
        &mut errors,
        text.contains("never ships or starts") && text.contains("separate small program"),
        "expected IDE side as a separate program not shipped by PCBCraft",
    );
    need(
        &mut errors,
        text.contains("No code editing happens in PCBCraft"),
        "expected statement that no code editing happens in PCBCraft",
    );
    need(
        &mut errors,
        text.contains("Agent Client Protocol")
            && text.contains("#200")
            && text.contains("simulation data only"),
        "expected distinction from issue 200 Agent Client Protocol",
    );
    need(
        &mut errors,
        text.contains("Binary frames are used only for image chunks")
            || text.contains("binary frames are still used for large payload chunks"),
        "expected binary frames limited to image or large payload chunks",
    );
    errors
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_adr_pins() -> &'static str {
        "Status: Accepted Part of #470 SIM-8-01 Depends on: #562\n\
         - **WebSocket to a local address.** Chosen.\n\
         - **Named pipe (Unix domain socket / Windows named pipe).** Rejected.\n\
         - **Standard input/output stream.** Rejected.\n\
         - **JSON text frames.** Chosen.\n\
         - **Binary frames (protobuf or flat buffers).** Rejected.\n\
         - **WebSocket data channels with structured messages.** Rejected.\n\
         JSON objects carry a `type`, `version` and `seq` field for identification and ordering\n\
         semantic versioning major version minor version\n\
         never ships or starts separate small program\n\
         No code editing happens in PCBCraft\n\
         Agent Client Protocol #200 simulation data only\n\
         Binary frames are used only for image chunks\n"
    }

    #[test]
    fn docs_check_cosim_protocol_reads_adr_from_disk() -> Result<(), String> {
        check(&crate::root()?)
    }

    #[test]
    fn sample_adr_pins_returns_no_errors() -> Result<(), String> {
        let errs = check_text(sample_adr_pins());
        if errs.is_empty() {
            Ok(())
        } else {
            Err(format!(
                "expected no errors for sample_adr_pins, got {errs:?}"
            ))
        }
    }

    #[test]
    fn each_missing_option_bullet_fails() -> Result<(), String> {
        for (pin, msg) in OPTION_BULLETS {
            let sample = sample_adr_pins().replace(pin, "");
            let errs = check_text(&sample);
            if errs.iter().any(|e| e.contains(msg)) {
                continue;
            }
            return Err(format!(
                "expected error containing {msg:?} after removing {pin:?}, got {errs:?}"
            ));
        }
        Ok(())
    }

    #[test]
    fn swapped_frame_json_verdict_fails() -> Result<(), String> {
        let sample = sample_adr_pins().replace(
            "**JSON text frames.** Chosen.",
            "**JSON text frames.** Rejected.",
        );
        let errs = check_text(&sample);
        if errs
            .iter()
            .any(|e| e.contains("frame JSON text option marked Chosen"))
        {
            Ok(())
        } else {
            Err(format!("expected JSON verdict error, got {errs:?}"))
        }
    }

    #[test]
    fn rejected_frame_options_marked_chosen_fail() -> Result<(), String> {
        for (rejected, chosen, expected_msg) in [
            (
                "**Binary frames (protobuf or flat buffers).** Rejected.",
                "**Binary frames (protobuf or flat buffers).** Chosen.",
                "frame binary protobuf option marked Rejected",
            ),
            (
                "**WebSocket data channels with structured messages.** Rejected.",
                "**WebSocket data channels with structured messages.** Chosen.",
                "frame WebSocket data channels option marked Rejected",
            ),
        ] {
            let sample = sample_adr_pins().replace(rejected, chosen);
            let errs = check_text(&sample);
            if !errs.iter().any(|e| e.contains(expected_msg)) {
                return Err(format!(
                    "expected error containing {expected_msg:?} when swapping {rejected:?}, got {errs:?}"
                ));
            }
        }
        Ok(())
    }

    #[test]
    fn swapped_transport_websocket_verdict_fails() -> Result<(), String> {
        let sample = sample_adr_pins().replace(
            "**WebSocket to a local address.** Chosen.",
            "**WebSocket to a local address.** Rejected.",
        );
        let errs = check_text(&sample);
        if errs
            .iter()
            .any(|e| e.contains("transport WebSocket option marked Chosen"))
        {
            Ok(())
        } else {
            Err(format!("expected WebSocket verdict error, got {errs:?}"))
        }
    }

    #[test]
    fn missing_no_code_editing_fails() -> Result<(), String> {
        let sample = sample_adr_pins().replace("No code editing happens in PCBCraft", "");
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("no code editing")) {
            Ok(())
        } else {
            Err(format!("expected no code editing error, got {errs:?}"))
        }
    }

    #[test]
    fn proposed_status_fails() -> Result<(), String> {
        let sample = sample_adr_pins().replace("Accepted", "Proposed");
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("Accepted status")) {
            Ok(())
        } else {
            Err(format!("expected Accepted status error, got {errs:?}"))
        }
    }

    #[test]
    fn prose_type_version_without_field_sentence_fails() -> Result<(), String> {
        let mut sample = sample_adr_pins().replace(FRAME_FIELDS_SENTENCE, "");
        sample
            .push_str("Text frames carry JSON objects with a type, version and sequence number.\n");
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("type, version and seq")) {
            Ok(())
        } else {
            Err(format!(
                "expected frame fields sentence error for prose-only mention, got {errs:?}"
            ))
        }
    }
}
