//! Guards wording in `docs/mcp.md` for the screenshot tool and the open window.
//!
//! # Dependencies
//! - `docs/mcp.md`
//!
//! # Do not
//! Do not use `unwrap`, `expect` or `panic!`; return `Result<(), String>`.
const MCP_MD: &str = include_str!("../../../docs/mcp.md");

fn section_after(heading: &str) -> Result<&str, String> {
    let needle = format!("## {heading}");
    let start = MCP_MD
        .find(&needle)
        .ok_or_else(|| format!("docs/mcp.md has no {needle}"))?;
    let rest = &MCP_MD[start + needle.len()..];
    let end = match rest.find("\n## ") {
        Some(index) => index,
        None => rest.len(),
    };
    Ok(&rest[..end])
}

fn step_six_line() -> Result<&'static str, String> {
    let flow = section_after("Recommended agent flow")?;
    flow.lines()
        .find(|line| line.starts_with("6. `screenshot`"))
        .ok_or_else(|| "step 6 screenshot line is missing".into())
}

fn batch_screenshot_paragraph() -> Result<String, String> {
    let flow = section_after("Recommended agent flow")?;
    let marker = "unchanged. New/open/sample replacements are undoable.";
    let after = flow
        .split_once(marker)
        .ok_or_else(|| "batch undo paragraph marker is missing".to_string())?
        .1
        .trim();
    let paragraph = after
        .lines()
        .take_while(|line| !line.starts_with("## "))
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string();
    if paragraph.is_empty() {
        return Err("screenshot paragraph after the batch example is empty".into());
    }
    Ok(paragraph)
}

fn open_window_screenshot_bullet() -> Result<&'static str, String> {
    let open = section_after("The open window")?;
    open.lines()
        .find(|line| line.contains("`screenshot`") && line.contains("view: \"window\""))
        .ok_or_else(|| "open window screenshot bullet is missing".into())
}

#[test]
fn step_six_lists_window_schematic_and_pcb() -> Result<(), String> {
    let line = step_six_line()?;
    for view in ["`window`", "`schematic`", "`pcb`"] {
        if !line.contains(view) {
            return Err(format!("step 6 must list {view}: {line}"));
        }
    }
    Ok(())
}

#[test]
fn batch_paragraph_headless_only_schematic_and_pcb() -> Result<(), String> {
    let text = batch_screenshot_paragraph()?;
    if !text.contains("`schematic`") || !text.contains("`pcb`") {
        return Err("batch paragraph must name schematic and pcb".into());
    }
    if !text.contains("headless design preview") {
        return Err("batch paragraph must call schematic and pcb headless previews".into());
    }
    if text.contains("does not capture") {
        return Err("batch paragraph must not deny window capture through screenshot".into());
    }
    Ok(())
}

#[test]
fn batch_paragraph_window_view_needs_visible_window() -> Result<(), String> {
    let text = batch_screenshot_paragraph()?;
    if !text.contains("view: \"window\"") {
        return Err("batch paragraph must document view window".into());
    }
    if !text.contains("minimised") {
        return Err("batch paragraph must say the window must not be minimised".into());
    }
    Ok(())
}

#[test]
fn capture_not_presented_as_only_ui_capture() -> Result<(), String> {
    let text = batch_screenshot_paragraph()?;
    if text.contains("To capture the actual UI") {
        return Err("--capture must not be the only UI capture path".into());
    }
    if !text.contains("another way") {
        return Err("batch paragraph must present --capture as an additional path".into());
    }
    Ok(())
}

#[test]
fn recommended_flow_matches_the_open_window_section() -> Result<(), String> {
    let open = open_window_screenshot_bullet()?;
    let flow = batch_screenshot_paragraph()?;
    if !open.contains("as the person sees it") || !flow.contains("as the person sees it") {
        return Err("both sections must describe the window PNG the same way".into());
    }
    if !open.contains("`schematic`") || !open.contains("`pcb`") {
        return Err("open window section must name schematic and pcb".into());
    }
    if !flow.contains("without a window") {
        return Err("recommended flow must say schematic and pcb need no window".into());
    }
    Ok(())
}
