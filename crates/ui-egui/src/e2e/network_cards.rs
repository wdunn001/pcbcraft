//! Stories for resistor network and bridge generator cards in the Library dock (issue #983).
use super::super::*;
use super::support::*;
use pcbcraft_library::{NetworkRatings, generate_isolated_network, isolated_pinouts};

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

/// Filter to passive parts, let the list finish loading so rows stop moving, then open the card.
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
fn a_newcomer_makes_a_resistor_network_from_its_card_and_places_it_on_the_schematic()
-> Result<(), String> {
    let (ctx, mut app) = dock();
    open_card(&ctx, &mut app, "Resistor network generator")?;
    let ratings = NetworkRatings {
        resistance_ohms: 10_000.0,
        tolerance_pct: 5,
        power_w: 0.125,
    };
    let pinout = isolated_pinouts()[0];
    let made = generate_isolated_network(pinout, &ratings)?;
    assert!(
        paints_text_tall(&ctx, &mut app, &format!("Makes {},", made.catalog_name))?,
        "the form shows the generic name it makes"
    );
    let before = app.project.components.len();
    tap_id(&ctx, &mut app, "button:Place on schematic")?;
    settle(&ctx, &mut app);
    assert_eq!(app.project.components.len(), before + 1, "{}", app.message);
    let placed = app.project.components.last().ok_or("a part was placed")?;
    assert!(
        placed.value.contains("isolated"),
        "value shows the network style: {}",
        placed.value
    );
    assert!(
        placed.library_footprint.is_some(),
        "the part carries a footprint for layout"
    );
    Ok(())
}

#[test]
fn a_newcomer_places_two_resistor_network_values_as_two_library_symbols() -> Result<(), String> {
    let (ctx, mut app) = dock();
    open_card(&ctx, &mut app, "Resistor network generator")?;
    let before_symbols = app.project.library.symbols.len();
    tap_id(&ctx, &mut app, "button:Place on schematic")?;
    settle(&ctx, &mut app);
    app.dock.network.resistor.resistance_ohms = 1_000.0;
    settle(&ctx, &mut app);
    tap_id(&ctx, &mut app, "button:Place on schematic")?;
    settle(&ctx, &mut app);
    let names: Vec<String> = app
        .project
        .library
        .symbols
        .iter()
        .map(|s| s.name.clone())
        .collect();
    assert_eq!(
        app.project.library.symbols.len(),
        before_symbols + 2,
        "each rating should add its own symbol: {:?}",
        names
    );
    assert_ne!(
        names[names.len() - 2],
        names[names.len() - 1],
        "the two symbols must differ: {:?}",
        names
    );
    Ok(())
}

/// Press the pad chip spoken as `name`.
fn tap_pad(ctx: &egui::Context, app: &mut App, name: &str) -> Result<(), String> {
    tap_named_holding(ctx, app, &format!("Button {name}"), egui::Modifiers::NONE)?;
    settle(ctx, app);
    Ok(())
}

/// Pin names, by pin number, of each library symbol whose name starts with `prefix`.
fn wirings(app: &App, prefix: &str) -> Vec<Vec<(String, String)>> {
    app.project
        .library
        .symbols
        .iter()
        .filter(|s| s.name.starts_with(prefix))
        .map(|s| {
            let mut pins: Vec<_> = s
                .pins
                .iter()
                .map(|p| (p.number.clone(), p.name.clone()))
                .collect();
            pins.sort();
            pins
        })
        .collect()
}

fn names(wiring: &[(String, String)]) -> Vec<&str> {
    wiring.iter().map(|(_, name)| name.as_str()).collect()
}

#[test]
fn a_newcomer_places_a_bridge_card_and_its_ratings_are_kept() -> Result<(), String> {
    let (ctx, mut app) = dock();
    open_card(&ctx, &mut app, "Bridge rectifier generator")?;
    tap_id(&ctx, &mut app, "button:Place on schematic")?;
    settle(&ctx, &mut app);
    let placed = app.project.components.last().ok_or("a part was placed")?;
    assert_eq!(
        placed.field("Vrrm"),
        Some("600"),
        "Vrrm from the card should stay on the placed part"
    );
    assert_eq!(
        placed.field("If"),
        Some("1.5"),
        "If from the card should stay on the placed part"
    );
    Ok(())
}

#[test]
fn a_newcomer_changes_a_bridge_pin_and_keeps_both_bridges_in_the_library() -> Result<(), String> {
    let (ctx, mut app) = dock();
    open_card(&ctx, &mut app, "Bridge rectifier generator")?;
    let before = app.project.components.len();
    tap_id(&ctx, &mut app, "button:Place on schematic")?;
    settle(&ctx, &mut app);
    assert_eq!(app.project.components.len(), before + 1, "{}", app.message);
    tap_pad(&ctx, &mut app, "~1 on pad 4")?;
    tap_pad(&ctx, &mut app, "~2 on pad 3")?;
    tap_id(&ctx, &mut app, "button:Place on schematic")?;
    settle(&ctx, &mut app);
    let made = wirings(&app, "GEN-BRIDGE-");
    assert_eq!(made.len(), 2, "{made:?}");
    let mut found: Vec<Vec<&str>> = made.iter().map(|w| names(w)).collect();
    found.sort();
    assert_eq!(
        found,
        vec![vec!["+", "-", "~1", "~2"], vec!["+", "-", "~2", "~1"]]
    );
    Ok(())
}

#[test]
fn a_newcomer_changes_network_pins_and_keeps_both_networks_in_the_library() -> Result<(), String> {
    let (ctx, mut app) = dock();
    open_card(&ctx, &mut app, "Resistor network generator")?;
    tap_pad(&ctx, &mut app, "R1A on pad 2")?;
    tap_pad(&ctx, &mut app, "R1B on pad 1")?;
    tap_id(&ctx, &mut app, "button:Place on schematic")?;
    settle(&ctx, &mut app);
    tap_pad(&ctx, &mut app, "R2A on pad 4")?;
    tap_pad(&ctx, &mut app, "R2B on pad 3")?;
    tap_id(&ctx, &mut app, "button:Place on schematic")?;
    settle(&ctx, &mut app);
    let made = wirings(&app, "GEN-RNET-");
    assert_eq!(made.len(), 2, "{made:?}");
    assert_ne!(made[0], made[1], "each keeps its own wiring");
    Ok(())
}
