//! Stories for pin header and socket generator cards in the Library dock (issue #976).
//!
//! Context: issue #1858 adds stories for optional voltage and current ratings and for the pin
//! to pad picker before Place.
use super::super::*;
use super::support::*;
use pcbcraft_library::{
    HeaderConnectorKind, HeaderGeneratorInput, HeaderPinout, generate_header,
    header_physical_pad_labels,
};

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

#[test]
fn a_newcomer_makes_short_pin_header_strips_from_the_position_chips_and_places_them_on_the_schematic()
-> Result<(), String> {
    let (ctx, mut app) = dock();
    open_card(&ctx, &mut app, "Pin header generator")?;
    for positions in [2u32, 3, 5] {
        press_named(&ctx, &mut app, &format!("Button {positions}"))?;
        assert!(
            paints_text_tall(
                &ctx,
                &mut app,
                &format!("Makes GEN-HDR-254-1x{positions}-linear, pinout Linear 1 to N")
            )?,
            "the form shows the row count chosen on the chip row"
        );
        let before = app.project.components.len();
        tap_id(&ctx, &mut app, "button:Place on schematic")?;
        settle(&ctx, &mut app);
        assert_eq!(app.project.components.len(), before + 1, "{}", app.message);
        undo(&mut app)?;
    }
    Ok(())
}

fn press_named(ctx: &egui::Context, app: &mut App, name: &str) -> Result<(), String> {
    tap_named_holding(ctx, app, name, egui::Modifiers::NONE)?;
    settle(ctx, app);
    Ok(())
}

/// Open a pin to pad picker and choose one footprint pad label.
fn pick_pad_for_pin(
    ctx: &egui::Context,
    app: &mut App,
    pin: &str,
    pad: &str,
) -> Result<(), String> {
    let picker = format!("ComboBox Pad driven by pin {pin}");
    tap_named_holding(ctx, app, &picker, egui::Modifiers::NONE)?;
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(ctx, app, &format!("Pad {pad}"))?;
    settle(ctx, app);
    Ok(())
}

#[test]
fn a_newcomer_editing_header_pin_map_sees_custom_summary_not_preset_pinout() -> Result<(), String> {
    let (ctx, mut app) = dock();
    open_card(&ctx, &mut app, "Pin header generator")?;
    press_named(&ctx, &mut app, "Button 4")?;
    // Pressing a chip resets the dock scroll, so the summary can sit below the usual fold.
    assert!(
        paints_text_tall(
            &ctx,
            &mut app,
            "Makes GEN-HDR-254-1x4-linear, pinout Linear 1 to N"
        )?,
        "the form starts on the preset pinout"
    );
    pick_pad_for_pin(&ctx, &mut app, "1", "4")?;
    assert!(
        paints_text_tall(&ctx, &mut app, "pin to pad map edited")?,
        "the summary names the edited map"
    );
    assert!(
        paints_text_tall(&ctx, &mut app, "Custom map")?,
        "the pinout row shows a custom map chip"
    );
    assert!(
        !paints_text_tall(&ctx, &mut app, "Pin 1 is")?,
        "the form should not state a preset pin 1 position"
    );
    assert!(
        !paints_text_tall(&ctx, &mut app, "pinout Linear 1 to N")?,
        "the summary line should not name a preset pinout"
    );
    Ok(())
}

#[test]
fn a_newcomer_types_header_ratings_and_places_the_part_on_the_schematic() -> Result<(), String> {
    let (ctx, mut app) = dock();
    open_card(&ctx, &mut app, "Pin header generator")?;
    type_into(&ctx, &mut app, "textinput:Voltage rating", "30 V")?;
    type_into(&ctx, &mut app, "textinput:Current rating", "2 A")?;
    let made = generate_header(&HeaderGeneratorInput {
        kind: HeaderConnectorKind::PinHeader,
        pitch_mm: 2.54,
        rows: 1,
        positions_per_row: 10,
        pinout: HeaderPinout::Linear,
        voltage_rating: Some("30 V".into()),
        current_rating: Some("2 A".into()),
        pin_pad_map: None,
    })?;
    assert!(
        made.name.contains("-V30-V"),
        "rated parts include a voltage token in the library name"
    );
    assert!(
        made.name.contains("-A2-A"),
        "rated parts include a current token in the library name"
    );
    assert!(
        paints_text_tall(
            &ctx,
            &mut app,
            &format!("Makes {}, pinout Linear 1 to N", made.name)
        )?,
        "the form shows the rated generic name"
    );
    let before = app.project.components.len();
    tap_id(&ctx, &mut app, "button:Place on schematic")?;
    settle(&ctx, &mut app);
    assert_eq!(app.project.components.len(), before + 1, "{}", app.message);
    let placed = app.project.components.last().ok_or("a part was placed")?;
    assert!(
        app.project
            .library
            .footprints
            .iter()
            .any(|f| f.name == made.footprint.name),
        "the rated footprint joined the project library"
    );
    assert_eq!(
        placed
            .library_footprint
            .as_ref()
            .map(|f| f.definition.name.as_str()),
        Some(made.footprint.name.as_str()),
        "placement keeps the rated footprint on the part"
    );
    assert!(
        made.footprint.description.contains("30 V") && made.footprint.description.contains("2 A"),
        "ratings are stored on the generated footprint description"
    );
    Ok(())
}

#[test]
fn a_newcomer_swaps_a_header_pin_pad_map_in_the_picker_and_places_it() -> Result<(), String> {
    let (ctx, mut app) = dock();
    open_card(&ctx, &mut app, "Pin header generator")?;
    press_named(&ctx, &mut app, "Button 4")?;
    let base = generate_header(&HeaderGeneratorInput {
        kind: HeaderConnectorKind::PinHeader,
        pitch_mm: 2.54,
        rows: 1,
        positions_per_row: 4,
        pinout: HeaderPinout::Linear,
        voltage_rating: None,
        current_rating: None,
        pin_pad_map: None,
    })?;
    let physical = header_physical_pad_labels(base.pinout, base.positions_per_row, base.rows);
    let pad_for_pin_one = physical
        .get(3)
        .ok_or("the strip has a fourth pad label")?
        .as_str();
    pick_pad_for_pin(&ctx, &mut app, "1", pad_for_pin_one)?;
    let made = app.dock.header.make(HeaderConnectorKind::PinHeader)?;
    assert!(
        made.name.contains("-m"),
        "remapping a pin to pad should change the generic name"
    );
    assert!(
        paints_text_tall(
            &ctx,
            &mut app,
            &format!("Makes {}, pin to pad map edited", made.name)
        )?,
        "the form shows the remapped generic name"
    );
    let before = app.project.components.len();
    tap_id(&ctx, &mut app, "button:Place on schematic")?;
    settle(&ctx, &mut app);
    assert_eq!(app.project.components.len(), before + 1, "{}", app.message);
    let placed = app
        .project
        .components
        .last()
        .ok_or("a part was placed")?
        .clone();
    let linked = placed
        .library_footprint
        .as_ref()
        .ok_or("the placed part keeps its library footprint")?;
    assert_eq!(
        linked.definition.name, made.footprint.name,
        "placement must attach the remapped footprint to the part"
    );
    assert!(
        placed.pins.iter().any(|p| p.number == "1"),
        "the placed symbol still exposes pin 1"
    );
    let pin_one_pad = made
        .pin_pad_map
        .pads_for_pin("1")
        .and_then(|pads| pads.first().cloned())
        .ok_or("pin 1 has a pad in the generated map")?;
    assert_eq!(
        pin_one_pad, "4",
        "the picker should map pin 1 to pad 4 on this four-position strip"
    );
    let placed_numbers: Vec<_> = linked
        .definition
        .pads
        .iter()
        .map(|p| p.number.as_str())
        .collect();
    let made_numbers: Vec<_> = made
        .footprint
        .pads
        .iter()
        .map(|p| p.number.as_str())
        .collect();
    assert_eq!(
        placed_numbers, made_numbers,
        "placed pads should match the remapped footprint pad numbers"
    );
    Ok(())
}
