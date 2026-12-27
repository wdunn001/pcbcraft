//! Stories for a part's Sourcing section and the bill of materials that reads it.
//!
//! Context: issues #227 and #804. A newcomer opens a part's Properties, types the maker's
//! part number and a supplier's number, and finds both in the exported bill.
use super::super::*;
use super::support::*;

/// The sample board on the Layout tab with a fresh make folder.
fn board(dir: &std::path::Path) -> (egui::Context, App) {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.change_tab(Tab::Pcb);
    app.needs_fit = true;
    app.make_dir = dir.to_string_lossy().into_owned();
    let ctx = egui::Context::default();
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    (ctx, app)
}

/// Choose the first part, as a click on it does, and show its Properties.
fn open_first_part_properties(ctx: &egui::Context, app: &mut App) -> Result<Id, String> {
    let fp = app
        .project
        .board
        .footprints
        .first()
        .ok_or("the sample board has no part")?;
    let (footprint, component) = (fp.id, fp.component);
    app.select(Some(footprint));
    app.refresh();
    for _ in 0..4 {
        frame(ctx, app, vec![], egui::Modifiers::NONE);
    }
    Ok(component)
}

/// Every line of text painted this frame, for failure messages.
fn painted(ctx: &egui::Context, app: &mut App) -> String {
    let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
    output
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_owned()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join(" | ")
}

#[test]
fn a_newcomer_adds_a_manufacturer_part_number_in_properties() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let (ctx, mut app) = board(dir.path());
    let id = open_first_part_properties(&ctx, &mut app)?;
    assert!(
        scrolled_to(&ctx, &mut app, "SOURCING")?,
        "the part's Properties has a Sourcing section: {}",
        painted(&ctx, &mut app)
    );
    assert!(
        scrolled_to(&ctx, &mut app, "Part number")?,
        "with a row for the part number: {}",
        painted(&ctx, &mut app)
    );
    type_into(
        &ctx,
        &mut app,
        "textinput:Manufacturer part number",
        "RC0603FR-0710KL",
    )?;
    type_into(&ctx, &mut app, "textinput:Manufacturer", "Yageo")?;
    app.refresh();
    let sourcing = app
        .project
        .component(id)
        .map(|c| c.sourcing.clone())
        .ok_or("part missing")?;
    assert_eq!(sourcing.mpn, "RC0603FR-0710KL", "{}", app.message);
    assert_eq!(sourcing.manufacturer, "Yageo", "{}", app.message);
    // One Undo takes the maker back off; the part number stays.
    app.tool_call("undo", json!({}));
    app.refresh();
    assert!(
        app.project
            .component(id)
            .is_some_and(|c| c.sourcing.manufacturer.is_empty() && !c.sourcing.mpn.is_empty()),
        "each edit is its own undo step"
    );
    Ok(())
}

#[test]
fn a_newcomer_exports_a_bom_with_supplier_part_numbers() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let (ctx, mut app) = board(dir.path());
    let id = open_first_part_properties(&ctx, &mut app)?;
    assert!(
        scrolled_to(&ctx, &mut app, "Add supplier")?,
        "the Sourcing section has a button to add a supplier: {}",
        painted(&ctx, &mut app)
    );
    type_into(&ctx, &mut app, "textinput:Supplier name", "Digi-Key")?;
    type_into(
        &ctx,
        &mut app,
        "textinput:Supplier part number",
        "311-10.0KHRCT-ND",
    )?;
    tap_properties(&ctx, &mut app, "button:Add supplier")?;
    app.refresh();
    assert_eq!(
        app.project
            .component(id)
            .and_then(|c| c.sourcing.supplier_number("Digi-Key").map(str::to_owned))
            .as_deref(),
        Some("311-10.0KHRCT-ND"),
        "the supplier is on the part: {}",
        app.message
    );
    authoring::tests::tap(&ctx, &mut app, "File")?;
    authoring::tests::tap(&ctx, &mut app, "Export")?;
    authoring::tests::tap(&ctx, &mut app, "Bill of materials")?;
    assert!(
        paints_text(&ctx, &mut app, "Supplier part numbers")?,
        "the dialog offers the supplier column"
    );
    authoring::tests::tap(&ctx, &mut app, "Export")?;
    let text = std::fs::read_to_string(dir.path().join("bom.csv")).map_err(|e| e.to_string())?;
    let header = text.lines().next().unwrap_or("");
    assert!(
        header.contains("Supplier part numbers"),
        "the file has the column: {header}"
    );
    assert!(
        text.contains("Digi-Key: 311-10.0KHRCT-ND"),
        "and the number: {text}"
    );
    Ok(())
}

#[test]
fn a_newcomer_leaves_a_part_out_of_the_parts_list() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let (ctx, mut app) = board(dir.path());
    let id = open_first_part_properties(&ctx, &mut app)?;
    let reference = app
        .project
        .component(id)
        .map(|c| c.reference.clone())
        .ok_or("part missing")?;
    let listed = |app: &App| -> Result<(bool, bool), String> {
        let bill = pcbcraft_io::bom_references(&app.project, None)?;
        let placed = pcbcraft_io::placement_rows(&app.project)?;
        Ok((
            bill.contains(&reference),
            placed.iter().any(|row| row.reference == reference),
        ))
    };
    assert_eq!(listed(&app)?, (true, true), "the part starts in both files");

    tap_properties(&ctx, &mut app, "checkbox:Include in parts list")?;
    app.refresh();
    assert_eq!(
        listed(&app)?,
        (false, true),
        "unticking the parts list leaves the placement file alone: {}",
        app.message
    );
    tap_properties(&ctx, &mut app, "checkbox:Include in placement file")?;
    app.refresh();
    assert_eq!(listed(&app)?, (false, false), "{}", app.message);

    tap_properties(&ctx, &mut app, "checkbox:Include in parts list")?;
    app.refresh();
    assert_eq!(
        listed(&app)?,
        (true, false),
        "ticking it again brings the part back: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_uses_save_actions_at_the_end_of_the_sourcing_section() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let (ctx, mut app) = board(dir.path());
    let mut fp = authoring::new_footprint();
    fp.name = "SourcingSave_FP".into();
    app.tool_call("library.footprint.upsert", json!({"definition": fp}));
    let mut sym = authoring::new_symbol();
    sym.name = "SourcingSave".into();
    sym.footprint = "SourcingSave_FP".into();
    app.tool_call("library.symbol.upsert", json!({"definition": sym}));
    app.tool_call(
        "component.place_custom",
        json!({
            "name": "SourcingSave",
            "position": {"x": 12.0, "y": 12.0},
            "reference": "U9"
        }),
    );
    app.refresh();
    let component = app
        .project
        .components
        .last()
        .ok_or("the savable part was placed")?
        .id;
    app.tool_call(
        "footprint.assign_custom",
        json!({"id": component, "name": "SourcingSave_FP"}),
    );
    let footprint = app
        .project
        .board
        .footprints
        .last()
        .ok_or("the footprint was placed")?
        .id;
    app.select(Some(footprint));
    app.refresh();
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        scrolled_to(&ctx, &mut app, "Save to project library")?,
        "the Sourcing section ends with save targets: {}",
        painted(&ctx, &mut app)
    );
    assert!(
        scrolled_to(&ctx, &mut app, "Copy to personal library")?,
        "copy to personal is offered for a project part: {}",
        painted(&ctx, &mut app)
    );
    tap_properties(&ctx, &mut app, "button:Save to project library")?;
    app.refresh();
    assert!(
        app.project
            .library
            .part_sidecars
            .iter()
            .any(|p| p.symbol == "SourcingSave"),
        "save to project library ran from the part editor: {}",
        app.message
    );
    Ok(())
}
