//! Issue #2580: `docs/layout.md` agrees that `pad.edit` and `pad.remove` hit every pad of a number.

const LAYOUT_MD: &str = include_str!("../../../docs/layout.md");

fn section_body(heading: &str) -> Result<&str, String> {
    let marker = format!("## {heading}");
    let start = LAYOUT_MD
        .find(&marker)
        .ok_or_else(|| format!("docs/layout.md has no {heading} section"))?;
    let after = &LAYOUT_MD[start + marker.len()..];
    let end = after.find("\n## ").unwrap_or(after.len());
    Ok(&after[..end])
}

fn shared_number_section() -> Result<&'static str, String> {
    section_body("Pads that share a number")
}

fn pad_command_section() -> Result<&'static str, String> {
    section_body("pad.add, pad.edit and pad.remove")
}

#[test]
fn pad_edit_and_pad_remove_docs_target_every_pad_of_the_number() -> Result<(), String> {
    let body = pad_command_section()?;
    if !body.contains("`pad.edit` changes every pad of that number") {
        return Err(
            "pad.add section must say pad.edit changes every pad of that number on a placed part"
                .into(),
        );
    }
    if !body.contains("`pad.remove` removes every pad of that number") {
        return Err("pad.add section must say pad.remove removes every pad of that number".into());
    }
    if body.contains("changes one pad") {
        return Err("pad.add section must not say pad.edit changes one pad".into());
    }
    Ok(())
}

#[test]
fn pad_edit_docs_say_offset_is_blocked_when_pads_share_the_number() -> Result<(), String> {
    let body = pad_command_section()?;
    if !body.contains("several pads share the number") || !body.contains("`offset` is refused") {
        return Err(
            "pad.add section must say offset is refused when several pads share the number".into(),
        );
    }
    Ok(())
}

#[test]
fn shared_number_section_and_command_section_agree_on_pad_edit() -> Result<(), String> {
    let shared = shared_number_section()?;
    let commands = pad_command_section()?;
    let shared_line = "`pad.edit` and `pad.remove` act on every pad of the number. Moving one of them is done in the footprint.";
    if !shared.contains(shared_line) {
        return Err(
            "Pads that share a number must say pad.edit and pad.remove act on every pad of the number"
                .into(),
        );
    }
    if !commands.contains("every pad of that number") {
        return Err("command section must use the same every-pad rule for pad.edit".into());
    }
    if !commands.contains("every pad of that number and its pin") {
        return Err("command section must use the same every-pad rule for pad.remove".into());
    }
    if commands.contains("act on every pad of the number") {
        return Err(
            "command section should describe pad.edit in its own words, not copy the shared-number heading"
                .into(),
        );
    }
    Ok(())
}
