//! Stories for the test point generator cards in the Library dock (issue #985).
use super::super::*;
use super::support::*;
use crate::library_dock_test_point::pin_map_line;
use pcbcraft_library::{TestPointPinout, TestPointStyle, generate_test_point};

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

fn press_pin(
    ctx: &egui::Context,
    app: &mut App,
    spoken: &str,
    chip_label: &str,
) -> Result<(), String> {
    assert!(
        scrolled_to_left(ctx, app, chip_label)?,
        "the pinout chip is visible in the library dock"
    );
    tap_named_holding(ctx, app, spoken, egui::Modifiers::NONE)?;
    settle(ctx, app);
    Ok(())
}

#[test]
fn a_newcomer_makes_a_round_test_pad_and_places_it_on_the_schematic() -> Result<(), String> {
    let (ctx, mut app) = dock();
    tap_id(&ctx, &mut app, "button:Round test pad")?;
    settle(&ctx, &mut app);
    let made = generate_test_point(TestPointStyle::RoundSmd, 1.0, TestPointPinout::Pin1)?;
    assert!(
        paints_text(
            &ctx,
            &mut app,
            &format!("Makes {}. Pin 1 maps to pad 1", made.id)
        )?,
        "the form shows the generic id and pin map it makes"
    );
    assert!(
        paints_text(&ctx, &mut app, "Pin 1 maps to pad 1")?,
        "the pin to pad map is visible before place"
    );
    let before = app.project.components.len();
    tap_id(&ctx, &mut app, "button:Place on schematic")?;
    settle(&ctx, &mut app);
    assert_eq!(app.project.components.len(), before + 1, "{}", app.message);
    let placed = app.project.components.last().ok_or("a part was placed")?;
    assert_eq!(placed.kind, "test_point");
    let linked = placed
        .library_footprint
        .as_ref()
        .ok_or("the placed part keeps its library footprint")?;
    assert_eq!(
        linked.definition.name, made.footprint.name,
        "placement must attach the generated footprint to the part"
    );
    let pad = linked
        .definition
        .pads
        .first()
        .ok_or("footprint needs one pad")?;
    assert_eq!(
        pad.number,
        TestPointPinout::Pin1.pad_number(),
        "the pad number must match the pinout chosen in the card"
    );
    Ok(())
}

#[test]
fn a_newcomer_makes_a_through_hole_test_pad_and_places_it_on_the_schematic() -> Result<(), String> {
    let (ctx, mut app) = dock();
    tap_id(&ctx, &mut app, "button:Through-hole test pad")?;
    settle(&ctx, &mut app);
    let made = generate_test_point(TestPointStyle::RoundThru, 1.0, TestPointPinout::Pin1)?;
    assert!(
        paints_text(
            &ctx,
            &mut app,
            &format!("Makes {}. Pin 1 maps to pad 1", made.id)
        )?,
        "the form shows the generic id and pin map it makes"
    );
    let before = app.project.components.len();
    tap_id(&ctx, &mut app, "button:Place on schematic")?;
    settle(&ctx, &mut app);
    assert_eq!(app.project.components.len(), before + 1, "{}", app.message);
    let placed = app.project.components.last().ok_or("a part was placed")?;
    assert_eq!(placed.kind, "test_point");
    let linked = placed
        .library_footprint
        .as_ref()
        .ok_or("the placed part keeps its library footprint")?;
    assert_eq!(
        linked.definition.name, made.footprint.name,
        "placement must attach the generated footprint to the part"
    );
    let pad = linked
        .definition
        .pads
        .first()
        .ok_or("footprint needs one pad")?;
    assert_eq!(
        pad.number,
        TestPointPinout::Pin1.pad_number(),
        "the pad number must match the pinout chosen in the card"
    );
    assert!(
        made.id.contains("GEN-TP-TH"),
        "through-hole parts use the TH generic id prefix"
    );
    Ok(())
}

#[test]
fn a_newcomer_picks_pin_a_for_a_round_test_pad_and_places_it_on_the_schematic() -> Result<(), String>
{
    let (ctx, mut app) = dock();
    tap_id(&ctx, &mut app, "button:Round test pad")?;
    settle(&ctx, &mut app);
    press_pin(&ctx, &mut app, "Button Pin A", "Pin A")?;
    let made = generate_test_point(TestPointStyle::RoundSmd, 1.0, TestPointPinout::PinA)?;
    assert!(
        paints_text_tall(
            &ctx,
            &mut app,
            &format!("Makes {}. {}", made.id, pin_map_line(TestPointPinout::PinA))
        )?,
        "the form shows the generic id and pin map for Pin A"
    );
    let before = app.project.components.len();
    tap_id(&ctx, &mut app, "button:Place on schematic")?;
    settle(&ctx, &mut app);
    assert_eq!(app.project.components.len(), before + 1, "{}", app.message);
    let placed = app.project.components.last().ok_or("a part was placed")?;
    let linked = placed
        .library_footprint
        .as_ref()
        .ok_or("the placed part keeps its library footprint")?;
    let pad = linked
        .definition
        .pads
        .first()
        .ok_or("footprint needs one pad")?;
    assert_eq!(
        pad.number,
        TestPointPinout::PinA.pad_number(),
        "the pad number must match the Pin A pinout chosen in the card"
    );
    Ok(())
}

#[test]
fn a_newcomer_picks_pin_tp_for_a_round_test_pad_and_places_it_on_the_schematic()
-> Result<(), String> {
    let (ctx, mut app) = dock();
    tap_id(&ctx, &mut app, "button:Round test pad")?;
    settle(&ctx, &mut app);
    press_pin(&ctx, &mut app, "Button Pin TP", "Pin TP")?;
    let made = generate_test_point(TestPointStyle::RoundSmd, 1.0, TestPointPinout::PinTp)?;
    assert!(
        paints_text_tall(
            &ctx,
            &mut app,
            &format!(
                "Makes {}. {}",
                made.id,
                pin_map_line(TestPointPinout::PinTp)
            )
        )?,
        "the form shows the generic id and pin map for Pin TP"
    );
    let before = app.project.components.len();
    tap_id(&ctx, &mut app, "button:Place on schematic")?;
    settle(&ctx, &mut app);
    assert_eq!(app.project.components.len(), before + 1, "{}", app.message);
    let placed = app.project.components.last().ok_or("a part was placed")?;
    let linked = placed
        .library_footprint
        .as_ref()
        .ok_or("the placed part keeps its library footprint")?;
    let pad = linked
        .definition
        .pads
        .first()
        .ok_or("footprint needs one pad")?;
    assert_eq!(
        pad.number,
        TestPointPinout::PinTp.pad_number(),
        "the pad number must match the Pin TP pinout chosen in the card"
    );
    Ok(())
}
