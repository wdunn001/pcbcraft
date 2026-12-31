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
    need(
        &mut errors,
        text.contains("WebSocket to a local address"),
        "expected transport WebSocket to a local address",
    );
    need(
        &mut errors,
        text.contains("JSON text frames")
            && text.contains("Chosen")
            && text.contains("Binary frames")
            && text.contains("Rejected")
            && text.contains("data channels")
            && text.contains("Rejected"),
        "expected frame format options with chosen and rejected reasons",
    );
    need(
        &mut errors,
        (text.contains("type") || text.contains("`type`"))
            && (text.contains("version") || text.contains("`version`"))
            && (text.contains("seq") || text.contains("sequence")),
        "expected JSON frame fields type, version and sequence number",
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
         WebSocket to a local address\n\
         JSON text frames Chosen Binary frames Rejected data channels Rejected\n\
         type version seq sequence\n\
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
    fn sample_adr_pins_passes_check() -> Result<(), String> {
        let errs = check_text(sample_adr_pins());
        if errs.is_empty() {
            Ok(())
        } else {
            Err(errs.join("\n"))
        }
    }

    #[test]
    fn missing_frame_format_options_fails() -> Result<(), String> {
        let sample = sample_adr_pins().replace(
            "JSON text frames Chosen Binary frames Rejected data channels Rejected",
            "",
        );
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("frame format")) {
            Ok(())
        } else {
            Err(format!("expected frame format error, got {errs:?}"))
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
    fn missing_websocket_transport_fails() -> Result<(), String> {
        let sample = sample_adr_pins().replace("WebSocket to a local address", "");
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("WebSocket")) {
            Ok(())
        } else {
            Err(format!("expected WebSocket error, got {errs:?}"))
        }
    }
}
