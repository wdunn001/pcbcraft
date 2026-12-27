//! Issue #59 acceptance: the assistant shared-core design note stays complete.

use std::path::PathBuf;

fn design_note_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/design/assistant-shared-core.md")
}

fn read_design_note() -> Result<String, String> {
    let path = design_note_path();
    std::fs::read_to_string(&path).map_err(|e| format!("could not read {}: {e}", path.display()))
}

fn must_contain(text: &str, needle: &str) -> Result<(), String> {
    if text.contains(needle) {
        Ok(())
    } else {
        Err(format!("design note is missing required text: {needle}"))
    }
}

#[test]
fn the_assistant_shared_core_note_lists_three_options_and_a_recommendation() -> Result<(), String> {
    let text = read_design_note()?;
    for heading in [
        "## 3. Option A:",
        "## 4. Option B:",
        "## 5. Option C:",
        "## 6. Recommendation",
        "## 7. Decision",
    ] {
        must_contain(&text, heading)?;
    }
    must_contain(&text, "Option B: new `craft-assistant`")?;
    must_contain(&text, "craft-ai-core")?;
    must_contain(&text, "#59")?;
    must_contain(&text, "#52")?;
    Ok(())
}

#[test]
fn the_assistant_shared_core_note_uses_plain_dashes_only() -> Result<(), String> {
    let text = read_design_note()?;
    for (i, ch) in text.char_indices() {
        if ch == '\u{2014}' || ch == '\u{2013}' {
            return Err(format!(
                "design note must not use fancy dashes (found at byte {i})"
            ));
        }
    }
    Ok(())
}
