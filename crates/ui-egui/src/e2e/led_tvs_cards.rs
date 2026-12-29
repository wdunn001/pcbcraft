//! Stories for the LED and TVS generator cards in the Library dock (issue #971).

use super::super::*;
use super::support::*;
use pcbcraft_library::{LedTvsKind, TvsTopology, generate_led, generate_tvs};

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

#[test]
fn a_newcomer_makes_a_green_led_from_its_card_and_places_it_on_the_schematic() -> Result<(), String>
{
    let (ctx, mut app) = dock();
    open_card(&ctx, &mut app, "LED generator")?;
    let made = generate_led("Green", "0603", "cathode_pad_2")?;
    assert!(
        paints_text_tall(
            &ctx,
            &mut app,
            &format!("Makes {}, Green", made.generic_name)
        )?,
        "the form shows the generic name and colour"
    );
    let before = app.project.components.len();
    tap_id(&ctx, &mut app, "button:Place on schematic")?;
    settle(&ctx, &mut app);
    assert_eq!(app.project.components.len(), before + 1, "{}", app.message);
    let placed = app.project.components.last().ok_or("a part was placed")?;
    assert_eq!(placed.value, "Green");
    assert_eq!(app.dock.led_tvs.open_for_test(), Some(LedTvsKind::Led));
    Ok(())
}

#[test]
fn a_newcomer_opens_the_tvs_generator_card_and_reads_what_it_makes() -> Result<(), String> {
    let (ctx, mut app) = dock();
    open_card(&ctx, &mut app, "TVS generator")?;
    let made = generate_tvs(5.0, TvsTopology::OneWay, "SOD-323", "cathode_pad_2")?;
    assert!(
        paints_text_tall(
            &ctx,
            &mut app,
            &format!("Makes {}, {}", made.generic_name, made.value)
        )?,
        "the form shows the generic name and standoff rating"
    );
    assert_eq!(app.dock.led_tvs.open_for_test(), Some(LedTvsKind::Tvs));
    Ok(())
}
