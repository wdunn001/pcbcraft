//! Stories for electrolytic and tantalum capacitor generator cards (issue #975).

use super::super::*;
use super::support::*;
use pcbcraft_library::{GeneratedPolarCap, PolarCapKind, generate_electrolytic, generate_tantalum};

const PASSIVE_CHIP: &str =
    "Show only resistors, capacitors, inductors, diodes and similar parts. Click again to clear.";

const POSITIVE_PAD_2_MAP: &str = "Pin - on pad 1, pin + on pad 2.";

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

fn press(ctx: &egui::Context, app: &mut App, spoken: &str, visible: &str) -> Result<(), String> {
    assert!(
        scrolled_to_left(ctx, app, visible)?,
        "the chip {visible} is visible in the library dock"
    );
    tap_named_holding(ctx, app, spoken, egui::Modifiers::NONE)?;
    settle(ctx, app);
    Ok(())
}

fn assert_makes_line(
    ctx: &egui::Context,
    app: &mut App,
    made: &GeneratedPolarCap,
    value_label: &str,
) -> Result<(), String> {
    assert!(
        paints_text_tall(
            ctx,
            app,
            &format!(
                "Makes {}, {}, {}",
                made.generic_name, value_label, made.voltage_rating
            )
        )?,
        "the form shows the generic name, value and voltage"
    );
    Ok(())
}

fn place_and_check_footprint_and_value(
    ctx: &egui::Context,
    app: &mut App,
    made: &GeneratedPolarCap,
    value_label: &str,
    kind: PolarCapKind,
) -> Result<(), String> {
    let before = app.project.components.len();
    tap_id(ctx, app, "button:Place on schematic")?;
    settle(ctx, app);
    assert_eq!(app.project.components.len(), before + 1, "{}", app.message);
    assert_eq!(app.dock.polar_cap.open_for_test(), Some(kind));
    let placed = app.project.components.last().ok_or("a part was placed")?;
    let expected = app.dock.polar_cap.make(kind)?;
    assert_eq!(
        placed.field("voltage_rating"),
        Some(made.voltage_rating.as_str())
    );
    assert_eq!(
        placed.field("package"),
        made.parameters.get("package").map(String::as_str)
    );
    assert_eq!(
        placed.field("value_f"),
        expected.parameters.get("value_f").map(String::as_str)
    );
    let expected_value = format!("{value_label} {}", made.voltage_rating);
    assert_eq!(
        placed.value, expected_value,
        "the part value must match the value and voltage chips"
    );
    let linked = placed
        .library_footprint
        .as_ref()
        .ok_or("the placed part keeps its library footprint")?;
    assert_eq!(
        linked.definition.name, made.footprint.name,
        "placement must attach the generated footprint to the part"
    );
    assert_eq!(
        linked.definition.pads.len(),
        2,
        "polar capacitors use a two pad footprint"
    );
    Ok(())
}

#[test]
fn a_newcomer_clicks_each_chip_on_the_electrolytic_card_and_places_the_part() -> Result<(), String>
{
    let (ctx, mut app) = dock();
    open_card(&ctx, &mut app, "Electrolytic capacitor generator")?;
    press(&ctx, &mut app, "Button E24", "E24")?;
    press(&ctx, &mut app, "Button 100 nF", "100 nF")?;
    press(&ctx, &mut app, "Button 220 nF", "220 nF")?;
    press(&ctx, &mut app, "Button 470 nF", "470 nF")?;
    press(&ctx, &mut app, "Button 25 V", "25 V")?;
    press(&ctx, &mut app, "Button P3.5", "P3.5")?;
    press(
        &ctx,
        &mut app,
        "Button Positive on pad 2",
        "Positive on pad 2",
    )?;
    assert!(
        scrolled_to_left(&ctx, &mut app, POSITIVE_PAD_2_MAP)?,
        "the electrolytic pin map scrolls into view"
    );
    assert!(
        paints_text(&ctx, &mut app, POSITIVE_PAD_2_MAP)?,
        "the pin map reflects the chosen pinout"
    );
    let made = generate_electrolytic(470e-9, "25 V", "P3.5", "positive_pad_2")?;
    let value_label = app.dock.polar_cap.value_label();
    assert_makes_line(&ctx, &mut app, &made, &value_label)?;
    place_and_check_footprint_and_value(
        &ctx,
        &mut app,
        &made,
        &value_label,
        PolarCapKind::Electrolytic,
    )?;
    Ok(())
}

#[test]
fn a_newcomer_makes_a_1000_microfarad_electrolytic_from_its_card_and_places_it()
-> Result<(), String> {
    let (ctx, mut app) = dock();
    open_card(&ctx, &mut app, "Electrolytic capacitor generator")?;
    press(&ctx, &mut app, "Button 1000 uF", "1000 uF")?;
    let made = generate_electrolytic(1000e-6, "16 V", "P2.5", "positive_pad_1")?;
    let value_label = app.dock.polar_cap.value_label();
    assert_makes_line(&ctx, &mut app, &made, &value_label)?;
    place_and_check_footprint_and_value(
        &ctx,
        &mut app,
        &made,
        &value_label,
        PolarCapKind::Electrolytic,
    )?;
    Ok(())
}

#[test]
fn a_newcomer_clicks_each_chip_on_the_tantalum_card_and_places_the_part() -> Result<(), String> {
    let (ctx, mut app) = dock();
    open_card(&ctx, &mut app, "Tantalum capacitor generator")?;
    press(&ctx, &mut app, "Button E24", "E24")?;
    press(&ctx, &mut app, "Button 100 nF", "100 nF")?;
    press(&ctx, &mut app, "Button 330 nF", "330 nF")?;
    press(&ctx, &mut app, "Button 470 nF", "470 nF")?;
    press(&ctx, &mut app, "Button 35 V", "35 V")?;
    press(&ctx, &mut app, "Button C", "C")?;
    press(
        &ctx,
        &mut app,
        "Button Positive on pad 2",
        "Positive on pad 2",
    )?;
    assert!(
        scrolled_to_left(&ctx, &mut app, POSITIVE_PAD_2_MAP)?,
        "the tantalum pin map scrolls into view"
    );
    assert!(
        paints_text(&ctx, &mut app, POSITIVE_PAD_2_MAP)?,
        "the pin map reflects the chosen pinout"
    );
    let made = generate_tantalum(470e-9, "35 V", "C", "positive_pad_2")?;
    let value_label = app.dock.polar_cap.value_label();
    assert_makes_line(&ctx, &mut app, &made, &value_label)?;
    place_and_check_footprint_and_value(
        &ctx,
        &mut app,
        &made,
        &value_label,
        PolarCapKind::Tantalum,
    )?;
    Ok(())
}

#[test]
fn a_newcomer_sees_electrolytic_body_size_before_placing() -> Result<(), String> {
    let (ctx, mut app) = dock();
    open_card(&ctx, &mut app, "Electrolytic capacitor generator")?;
    press(&ctx, &mut app, "Button 1000 uF", "1000 uF")?;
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
