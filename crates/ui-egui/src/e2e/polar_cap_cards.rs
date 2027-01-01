//! Stories for electrolytic and tantalum capacitor generator cards (issue #975).

use super::super::*;
use super::support::*;
use pcbcraft_library::{PolarCapKind, generate_electrolytic, generate_tantalum};

const PASSIVE_CHIP: &str =
    "Show only resistors, capacitors, inductors, diodes and similar parts. Click again to clear.";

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
    let chip = format!("button:{}", super::audit::fold_label(PASSIVE_CHIP));
    tap_id(ctx, app, &chip)?;
    let steady = waits_until(ctx, app, |app| {
        app.dock.requests_sent > 0 && app.dock.applied == app.dock.requests_sent
    });
    assert!(steady, "the dock finished reading passive parts");
    settle(ctx, app);
    tap_id(ctx, app, &format!("button:{card}"))?;
    settle(ctx, app);
    Ok(())
}

fn press(ctx: &egui::Context, app: &mut App, name: &str) -> Result<(), String> {
    tap_named_holding(ctx, app, name, egui::Modifiers::NONE)?;
    settle(ctx, app);
    Ok(())
}

#[test]
fn a_newcomer_makes_a_ten_microfarad_electrolytic_from_its_card_and_places_it() -> Result<(), String>
{
    let (ctx, mut app) = dock();
    open_card(&ctx, &mut app, "Electrolytic capacitor generator")?;
    press(&ctx, &mut app, "Button 1 uF")?;
    press(&ctx, &mut app, "Button 10 uF")?;
    let made = generate_electrolytic(10e-6, "16 V", "P2.5", "positive_pad_1")?;
    let value_label = app.dock.polar_cap.value_label();
    assert!(
        paints_text_tall(
            &ctx,
            &mut app,
            &format!(
                "Makes {}, {}, {}",
                made.generic_name, value_label, made.voltage_rating
            )
        )?,
        "the form shows the generic name, value and voltage"
    );
    let before = app.project.components.len();
    tap_id(&ctx, &mut app, "button:Place on schematic")?;
    settle(&ctx, &mut app);
    assert_eq!(app.project.components.len(), before + 1, "{}", app.message);
    assert_eq!(
        app.dock.polar_cap.open_for_test(),
        Some(PolarCapKind::Electrolytic)
    );
    Ok(())
}

#[test]
fn a_newcomer_makes_a_chip_tantalum_from_its_card_and_places_it() -> Result<(), String> {
    let (ctx, mut app) = dock();
    open_card(&ctx, &mut app, "Tantalum capacitor generator")?;
    press(&ctx, &mut app, "Button 2.2 uF")?;
    let made = generate_tantalum(2.2e-6, "16 V", "B", "positive_pad_1")?;
    let value_label = app.dock.polar_cap.value_label();
    assert!(
        paints_text_tall(
            &ctx,
            &mut app,
            &format!(
                "Makes {}, {}, {}",
                made.generic_name, value_label, made.voltage_rating
            )
        )?,
        "the form shows the generic name, value and voltage"
    );
    let before = app.project.components.len();
    tap_id(&ctx, &mut app, "button:Place on schematic")?;
    settle(&ctx, &mut app);
    assert_eq!(app.project.components.len(), before + 1, "{}", app.message);
    assert_eq!(
        app.dock.polar_cap.open_for_test(),
        Some(PolarCapKind::Tantalum)
    );
    Ok(())
}

#[test]
fn a_newcomer_makes_a_1000_microfarad_electrolytic_from_its_card_and_places_it()
-> Result<(), String> {
    let (ctx, mut app) = dock();
    open_card(&ctx, &mut app, "Electrolytic capacitor generator")?;
    press(&ctx, &mut app, "Button 1000 uF")?;
    let made = generate_electrolytic(1000e-6, "16 V", "P2.5", "positive_pad_1")?;
    let value_label = app.dock.polar_cap.value_label();
    assert!(
        paints_text_tall(
            &ctx,
            &mut app,
            &format!(
                "Makes {}, {}, {}",
                made.generic_name, value_label, made.voltage_rating
            )
        )?,
        "the form shows the generic name, value and voltage"
    );
    let before = app.project.components.len();
    tap_id(&ctx, &mut app, "button:Place on schematic")?;
    settle(&ctx, &mut app);
    assert_eq!(app.project.components.len(), before + 1, "{}", app.message);
    Ok(())
}

#[test]
fn a_newcomer_sees_electrolytic_body_size_before_placing() -> Result<(), String> {
    let (ctx, mut app) = dock();
    open_card(&ctx, &mut app, "Electrolytic capacitor generator")?;
    press(&ctx, &mut app, "Button 1000 uF")?;
    let (_, body_l, body_w) = pcbcraft_library::electrolytic_land_dims(1000e-6, "16 V", "P2.5")?;
    let length = if (body_l.fract()).abs() < 1e-6 {
        format!("{body_l:.0}")
    } else {
        format!("{body_l:.1}")
    };
    let width = if (body_w.fract()).abs() < 1e-6 {
        format!("{body_w:.0}")
    } else {
        format!("{body_w:.1}")
    };
    assert!(
        paints_text_tall(&ctx, &mut app, &format!("Body {length} x {width} mm"),)?,
        "the form shows land body size before Place"
    );
    Ok(())
}
