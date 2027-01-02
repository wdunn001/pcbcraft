//! Issue #3634: `docs/design-system.md` section 8 describes the grouped Layout More menu.

const DESIGN_SYSTEM_MD: &str = include_str!("../../../docs/design-system.md");

fn subsection_5_14() -> Result<&'static str, String> {
    let marker = "### 5.14 Tool bar button (secondary toolbar)";
    let start = DESIGN_SYSTEM_MD
        .find(marker)
        .ok_or_else(|| "design-system.md has no section 5.14".to_string())?;
    let after = &DESIGN_SYSTEM_MD[start..];
    let end = after
        .find("\n### 5.15")
        .ok_or_else(|| "design-system.md section 5.14 has no end".to_string())?;
    Ok(&after[..end])
}

fn layout_more_menu_paragraph() -> Result<&'static str, String> {
    let marker = "**Layout tool bar More menu:**";
    let start = DESIGN_SYSTEM_MD
        .find(marker)
        .ok_or_else(|| "design-system.md section 8 names the Layout More menu".to_string())?;
    let after = &DESIGN_SYSTEM_MD[start + marker.len()..];
    let end = after
        .find("\n\n")
        .ok_or_else(|| "Layout More menu paragraph has no end".to_string())?;
    Ok(after[..end].trim())
}

#[test]
fn more_menu_documents_grouped_headings() -> Result<(), String> {
    let body = layout_more_menu_paragraph()?;
    if !body.contains("do not fit on the Layout tool bar row") {
        return Err("Layout More menu must say it holds tools that do not fit on the row".into());
    }
    for heading in ["Copper", "Drawing", "Board", "Placement"] {
        if !body.contains(heading) {
            return Err(format!(
                "Layout More menu must name the {heading} group heading"
            ));
        }
    }
    Ok(())
}

#[test]
fn section_8_does_not_imply_exhaustive_flat_list() -> Result<(), String> {
    let body = layout_more_menu_paragraph()?;
    if !body.contains("Examples include") || !body.contains("not exhaustive") {
        return Err(
            "Layout More menu must give examples and say the list is not exhaustive".into(),
        );
    }
    let old_flat = "Clean up tracks, Array, Round corners, Clear wiring on the lit connection (when one is lit), Clear all wiring.";
    if body.trim() == old_flat {
        return Err("Layout More menu must not be only the old flat tool list".into());
    }
    Ok(())
}

#[test]
fn sections_5_14_and_8_agree_on_more_menu() -> Result<(), String> {
    let five_fourteen = subsection_5_14()?;
    let more = layout_more_menu_paragraph()?;
    if !five_fourteen.contains("wait in More under Copper, Drawing, Board, or Placement headings") {
        return Err("section 5.14 must name the same More menu headings as section 8".into());
    }
    if !more.contains("Copper, Drawing, Board, and Placement headings") {
        return Err("section 8 must describe the grouped More menu headings".into());
    }
    if !five_fourteen.contains("do not fit") && !more.contains("do not fit") {
        return Err("section 8 must say overflow tools do not fit on the row".into());
    }
    Ok(())
}
