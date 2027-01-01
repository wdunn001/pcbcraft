//! Stories for cited built-in parts in the Library dock (issue #994).
use super::super::*;
use super::support::*;

const IC_CHIP: &str = "button:Show only integrated circuits and transistors. Click again t";

fn library_open() -> (egui::Context, App) {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.region().left_tab = "library".to_owned();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    settle(&ctx, &mut app);
    (ctx, app)
}

fn settle(ctx: &egui::Context, app: &mut App) {
    for _ in 0..6 {
        frame(ctx, app, vec![], egui::Modifiers::NONE);
    }
}

#[test]
fn a_newcomer_places_rp2040_from_its_cited_card_on_the_schematic() -> Result<(), String> {
    let (ctx, mut app) = library_open();
    tap_id(&ctx, &mut app, IC_CHIP)?;
    let steady = waits_until(&ctx, &mut app, |app| {
        app.dock.requests_sent > 0 && app.dock.applied == app.dock.requests_sent
    });
    assert!(
        steady,
        "the dock finished reading parts for the integrated circuit filter"
    );
    settle(&ctx, &mut app);
    tap_id(&ctx, &mut app, "button:RP#, Raspberry Pi")?;
    settle(&ctx, &mut app);
    assert_eq!(
        app.dock.builtin_part.open_for_test(),
        Some("rp2040"),
        "tapping the RP2040 card opens it"
    );
    // The card sits far down the list, so look on a screen tall enough to paint it.
    assert!(
        paints_text_tall(&ctx, &mut app, "RP2040 as QFN-56 7x7mm")?,
        "the built-in part card opens its package choice"
    );
    let before = app.project.components.len();
    let spoken = t!("library.dock.part.place_at", mpn = "RP2040");
    tap_id(
        &ctx,
        &mut app,
        &format!("button:{}", super::audit::fold_label(&spoken)),
    )?;
    settle(&ctx, &mut app);
    assert_eq!(
        app.project.components.len(),
        before + 1,
        "one part is placed: {}",
        app.message
    );
    let placed = app.project.components.last().ok_or("a part was placed")?;
    assert_eq!(placed.value, "RP2040");
    let assigned = placed
        .library_footprint
        .as_ref()
        .ok_or("the placed part has its footprint")?;
    assert_eq!(assigned.definition.pads.len(), 57);
    assert!(
        app.project
            .library
            .symbols
            .iter()
            .any(|s| s.name.contains("RP2040")),
        "its symbol joined the project library"
    );
    assert!(
        app.project
            .library
            .footprints
            .iter()
            .any(|f| f.name.contains("RP2040")),
        "its footprint joined the project library"
    );
    Ok(())
}
