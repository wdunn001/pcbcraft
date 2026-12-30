//! Stories for pin header and socket generator cards in the Library dock (issue #976).
use super::super::*;
use super::support::*;
use pcbcraft_library::{HeaderConnectorKind, HeaderGeneratorInput, HeaderPinout, generate_header};

const CONNECTOR_CHIP: &str = "Show only connectors and headers. Click again to clear.";

fn dock() -> (egui::Context, App) {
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

fn open_card(ctx: &egui::Context, app: &mut App, card: &str) -> Result<(), String> {
    let chip = format!("button:{}", super::audit::fold_label(CONNECTOR_CHIP));
    tap_id(ctx, app, &chip)?;
    let steady = waits_until(ctx, app, |app| {
        app.dock.requests_sent > 0 && app.dock.applied == app.dock.requests_sent
    });
    assert!(steady, "the dock finished listing connector parts");
    settle(ctx, app);
    tap_id(ctx, app, &format!("button:{card}"))?;
    settle(ctx, app);
    Ok(())
}

fn undo(app: &mut App) -> Result<(), String> {
    app.session
        .lock()
        .map_err(|_| "session is busy".to_owned())?
        .undo()
        .map_err(|e| e.to_string())?;
    app.refresh();
    Ok(())
}

#[test]
fn a_newcomer_makes_a_dual_row_pin_header_from_its_card_and_places_it_on_the_schematic()
-> Result<(), String> {
    let (ctx, mut app) = dock();
    open_card(&ctx, &mut app, "Pin header generator")?;
    assert!(
        paints_text(
            &ctx,
            &mut app,
            "Makes GEN-HDR-254-1x10-linear, pinout Linear 1 to N"
        )?,
        "the card opens on the common single-row choice"
    );
    press_named(&ctx, &mut app, "Button 2 rows")?;
    press_named(&ctx, &mut app, "Button Dual interleaved")?;
    let made = generate_header(&HeaderGeneratorInput {
        kind: HeaderConnectorKind::PinHeader,
        pitch_mm: 2.54,
        rows: 2,
        positions_per_row: 10,
        pinout: HeaderPinout::DualInterleaved,
        voltage_rating: None,
        current_rating: None,
        pin_pad_map: None,
    })?;
    assert!(
        paints_text_tall(
            &ctx,
            &mut app,
            &format!("Makes {}, pinout Dual interleaved", made.name)
        )?,
        "the form shows the generic name and pinout"
    );
    let before = app.project.components.len();
    tap_id(&ctx, &mut app, "button:Place on schematic")?;
    settle(&ctx, &mut app);
    assert_eq!(app.project.components.len(), before + 1, "{}", app.message);
    let placed = app.project.components.last().ok_or("a part was placed")?;
    assert_eq!(placed.value, "Generic pin header");
    assert!(
        app.project
            .library
            .footprints
            .iter()
            .any(|f| f.name == made.footprint.name),
        "the footprint joined the project library"
    );
    undo(&mut app)?;
    assert_eq!(app.project.components.len(), before, "one undo removes it");
    Ok(())
}

#[test]
fn a_newcomer_makes_a_socket_from_its_card_and_places_it_on_the_schematic() -> Result<(), String> {
    let (ctx, mut app) = dock();
    open_card(&ctx, &mut app, "Socket generator")?;
    assert!(
        paints_text(
            &ctx,
            &mut app,
            "Makes GEN-SKT-254-1x10-linear, pinout Linear 1 to N"
        )?,
        "the card opens on the common single-row choice"
    );
    let made = generate_header(&HeaderGeneratorInput {
        kind: HeaderConnectorKind::Socket,
        pitch_mm: 2.54,
        rows: 1,
        positions_per_row: 10,
        pinout: HeaderPinout::Linear,
        voltage_rating: None,
        current_rating: None,
        pin_pad_map: None,
    })?;
    assert!(
        paints_text_tall(
            &ctx,
            &mut app,
            &format!("Makes {}, pinout Linear 1 to N", made.name)
        )?,
        "the form shows the generic name and pinout"
    );
    let before = app.project.components.len();
    tap_id(&ctx, &mut app, "button:Place on schematic")?;
    settle(&ctx, &mut app);
    assert_eq!(app.project.components.len(), before + 1, "{}", app.message);
    let placed = app.project.components.last().ok_or("a part was placed")?;
    assert_eq!(placed.value, "Generic socket");
    assert!(
        app.project
            .library
            .footprints
            .iter()
            .any(|f| f.name == made.footprint.name),
        "the footprint joined the project library"
    );
    undo(&mut app)?;
    assert_eq!(app.project.components.len(), before, "one undo removes it");
    Ok(())
}

fn press_named(ctx: &egui::Context, app: &mut App, name: &str) -> Result<(), String> {
    tap_named_holding(ctx, app, name, egui::Modifiers::NONE)?;
    settle(ctx, app);
    Ok(())
}
