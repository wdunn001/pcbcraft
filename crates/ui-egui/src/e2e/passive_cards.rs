//! Stories for the Resistor, Capacitor and Inductor generator cards in the Library dock: a
//! card opens a form with the series, the size, a range and a value, the form says the part it
//! makes, and Place puts that part with its symbol and footprint in the project as one undo step.
use super::super::*;
use super::support::*;
use pcbcraft_library::InductorPinout;
use pcbcraft_library::generate_inductor;
use pcbcraft_library::generate_passive;
use pcbcraft_library::passive_series::{ESeries, PassiveKind};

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

fn press(ctx: &egui::Context, app: &mut App, name: &str) -> Result<(), String> {
    tap_named_holding(ctx, app, name, egui::Modifiers::NONE)?;
    settle(ctx, app);
    Ok(())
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
fn a_newcomer_makes_a_4k7_resistor_from_its_card_and_places_it_on_the_schematic()
-> Result<(), String> {
    let (ctx, mut app) = dock();
    open_card(&ctx, &mut app, "Resistor generator")?;
    assert!(
        paints_text(&ctx, &mut app, "Makes RES-0603-10K-10, 10 kohm")?,
        "the card opens on the common choice"
    );
    press(&ctx, &mut app, "Button E24")?;
    press(&ctx, &mut app, "Button 0805")?;
    press(&ctx, &mut app, "Button 1 kohm")?;
    press(&ctx, &mut app, "Button 4.7 kohm")?;
    let made = generate_passive(PassiveKind::Resistor, 4700.0, "0805", 5)?;
    assert!((app.dock.passive.value_for_test() - 4700.0).abs() < 1e-6);
    assert!(
        paints_text_tall(&ctx, &mut app, &format!("Makes {}, 4.7 kohm", made.mpn))?,
        "the form shows the part number and the value it makes"
    );
    let before = app.project.components.len();
    tap_id(&ctx, &mut app, "button:Place on schematic")?;
    settle(&ctx, &mut app);
    assert_eq!(app.project.components.len(), before + 1, "{}", app.message);
    let placed = app.project.components.last().ok_or("a part was placed")?;
    assert_eq!(placed.value, "4.7 kohm");
    let footprint = app
        .project
        .library
        .footprints
        .iter()
        .find(|f| f.name == made.footprint.name)
        .ok_or("the generated footprint joined the project library")?;
    assert_eq!(footprint.pads.len(), 2);
    assert!(
        placed.library_footprint.is_some(),
        "the part carries the footprint so the Layout can show it"
    );
    undo(&mut app)?;
    assert_eq!(app.project.components.len(), before, "one undo removes it");
    assert!(
        !app.project
            .library
            .footprints
            .iter()
            .any(|f| f.name == made.footprint.name),
        "the footprint goes with it"
    );
    Ok(())
}

#[test]
fn a_newcomer_places_a_100_nanofarad_capacitor_on_the_board_in_one_undo_step() -> Result<(), String>
{
    let (ctx, mut app) = dock();
    app.change_tab(Tab::Pcb);
    app.region().left_tab = "library".to_owned();
    settle(&ctx, &mut app);
    open_card(&ctx, &mut app, "Capacitor generator")?;
    let made = generate_passive(PassiveKind::Capacitor, 1e-7, "0603", 10)?;
    assert!(
        paints_text(&ctx, &mut app, &format!("Makes {}, 100 nF", made.mpn))?,
        "the card opens on 100 nF"
    );
    let parts = app.project.components.len();
    let feet = app.project.board.footprints.len();
    tap_id(&ctx, &mut app, "button:Place on board")?;
    settle(&ctx, &mut app);
    assert_eq!(app.project.components.len(), parts + 1, "{}", app.message);
    assert_eq!(app.project.board.footprints.len(), feet + 1);
    undo(&mut app)?;
    assert_eq!(app.project.components.len(), parts);
    assert_eq!(app.project.board.footprints.len(), feet);
    Ok(())
}

#[test]
fn a_newcomer_opens_the_resistor_form_after_the_inductor_when_both_match_generator()
-> Result<(), String> {
    let (ctx, mut app) = dock();
    let chip = format!("button:{}", super::audit::fold_label(PASSIVE_CHIP));
    tap_id(&ctx, &mut app, &chip)?;
    let steady = waits_until(&ctx, &mut app, |app| {
        app.dock.requests_sent > 0 && app.dock.applied == app.dock.requests_sent
    });
    assert!(steady, "the dock finished reading passive parts");
    settle(&ctx, &mut app);
    type_into(
        &ctx,
        &mut app,
        "textinput:Keyword or part number",
        "generator",
    )?;
    let ranked = waits_until(&ctx, &mut app, |app| {
        app.dock.requests_sent > 0 && app.dock.applied == app.dock.requests_sent
    });
    assert!(ranked, "the dock finished reading after the search");
    settle(&ctx, &mut app);
    tap_id_in_left_dock(
        &ctx,
        &mut app,
        "button:Inductor generator",
        "Inductor generator",
    )?;
    settle(&ctx, &mut app);
    assert!(
        scrolled_to_left(&ctx, &mut app, "Pin 1 goes to pad 1")?,
        "the inductor form is open"
    );
    tap_id_in_left_dock(
        &ctx,
        &mut app,
        "button:Resistor generator",
        "Resistor generator",
    )?;
    settle(&ctx, &mut app);
    assert!(
        scrolled_to_left(&ctx, &mut app, "Makes RES-0603-10K-10, 10 kohm")?,
        "the resistor form appears after switching from the inductor"
    );
    Ok(())
}

#[test]
fn a_newcomer_makes_a_chip_inductor_from_its_card_and_places_it_on_the_schematic()
-> Result<(), String> {
    let (ctx, mut app) = dock();
    open_card(&ctx, &mut app, "Inductor generator")?;
    assert!(
        paints_text(&ctx, &mut app, "Pin 1 goes to pad 1")?,
        "the pin map is visible before place"
    );
    press(&ctx, &mut app, "Button E24")?;
    press(&ctx, &mut app, "Button 10 uH")?;
    let made = generate_inductor(
        ESeries::E24,
        10e-6,
        "0603",
        5,
        "1 A",
        InductorPinout::Pin1AtPad1,
    )?;
    assert!(
        paints_text_tall(&ctx, &mut app, &format!("Makes {}, 10 uH, 1 A", made.mpn))?,
        "the form shows the generic part number, value and current rating"
    );
    let before = app.project.components.len();
    tap_id(&ctx, &mut app, "button:Place on schematic")?;
    settle(&ctx, &mut app);
    assert_eq!(app.project.components.len(), before + 1, "{}", app.message);
    let placed = app.project.components.last().ok_or("a part was placed")?;
    assert_eq!(placed.value, "10 uH");
    let field = placed
        .fields
        .iter()
        .find(|f| f.key == "Current rating")
        .ok_or("current rating field was stored")?;
    assert_eq!(field.value, "1 A");
    Ok(())
}

#[test]
fn a_newcomer_places_both_inductor_pinouts_as_separate_library_symbols() -> Result<(), String> {
    let (ctx, mut app) = dock();
    open_card(&ctx, &mut app, "Inductor generator")?;
    let direct = generate_inductor(
        ESeries::E12,
        10e-6,
        "0603",
        10,
        "1 A",
        InductorPinout::Pin1AtPad1,
    )?;
    assert!(
        paints_text(&ctx, &mut app, "Pin 1 goes to pad 1")?,
        "the card starts on the default pinout"
    );
    let symbols_before = app.project.library.symbols.len();
    tap_id(&ctx, &mut app, "button:Place on schematic")?;
    settle(&ctx, &mut app);
    assert_eq!(
        app.project.library.symbols.len(),
        symbols_before + 1,
        "the first pinout adds one library symbol: {}",
        app.message
    );
    let sym_direct = app
        .project
        .library
        .symbols
        .iter()
        .find(|s| s.name == direct.mpn)
        .ok_or("the default pinout symbol is in the project library")?;
    let pin1_direct = sym_direct
        .pins
        .iter()
        .find(|p| p.name == "1")
        .ok_or("the symbol has logical pin 1")?;
    assert_eq!(pin1_direct.number, "1", "logical pin 1 reaches pad 1");
    press(&ctx, &mut app, "Button Pin 1 at pad 2")?;
    let swapped = generate_inductor(
        ESeries::E12,
        10e-6,
        "0603",
        10,
        "1 A",
        InductorPinout::Pin1AtPad2,
    )?;
    assert!(
        paints_text_tall(
            &ctx,
            &mut app,
            &format!("Makes {}, 10 uH, 1 A", swapped.mpn)
        )?,
        "the form shows the swapped pinout part number"
    );
    tap_id(&ctx, &mut app, "button:Place on schematic")?;
    settle(&ctx, &mut app);
    assert_eq!(
        app.project.library.symbols.len(),
        symbols_before + 2,
        "the second pinout adds another symbol instead of replacing the first: {}",
        app.message
    );
    let sym_swapped = app
        .project
        .library
        .symbols
        .iter()
        .find(|s| s.name == swapped.mpn)
        .ok_or("the swapped pinout symbol is in the project library")?;
    let pin1_swapped = sym_swapped
        .pins
        .iter()
        .find(|p| p.name == "1")
        .ok_or("the swapped symbol has logical pin 1")?;
    assert_eq!(
        pin1_swapped.number, "2",
        "logical pin 1 reaches pad 2 on the swapped symbol"
    );
    Ok(())
}

#[test]
fn a_newcomer_types_an_inductor_rating_picks_package_and_decade_places_on_the_board_and_undoes()
-> Result<(), String> {
    let (ctx, mut app) = dock();
    app.change_tab(Tab::Pcb);
    app.region().left_tab = "library".to_owned();
    settle(&ctx, &mut app);
    open_card(&ctx, &mut app, "Inductor generator")?;
    press(&ctx, &mut app, "Button E24")?;
    press(&ctx, &mut app, "Button 0805")?;
    press(&ctx, &mut app, "Button 1 uH")?;
    press(&ctx, &mut app, "Button 2.2 uH")?;
    type_into(&ctx, &mut app, "textinput:# A", "2 A")?;
    settle(&ctx, &mut app);
    let made = generate_inductor(
        ESeries::E24,
        2.2e-6,
        "0805",
        5,
        "2 A",
        InductorPinout::Pin1AtPad1,
    )?;
    assert!(
        paints_text_tall(&ctx, &mut app, &format!("Makes {}, 2.2 uH, 2 A", made.mpn))?,
        "the form shows the part number, value and typed current rating"
    );
    let parts = app.project.components.len();
    let feet = app.project.board.footprints.len();
    tap_id(&ctx, &mut app, "button:Place on board")?;
    settle(&ctx, &mut app);
    assert_eq!(app.project.components.len(), parts + 1, "{}", app.message);
    assert_eq!(app.project.board.footprints.len(), feet + 1);
    let placed = app.project.components.last().ok_or("a part was placed")?;
    assert_eq!(placed.value, "2.2 uH");
    let field = placed
        .fields
        .iter()
        .find(|f| f.key == "Current rating")
        .ok_or("current rating field was stored")?;
    assert_eq!(field.value, "2 A");
    let linked = placed
        .library_footprint
        .as_ref()
        .ok_or("the placed part keeps its library footprint")?;
    assert_eq!(
        linked.definition.name, made.footprint.name,
        "the board placement uses the generated 0805 footprint from the form"
    );
    assert!(
        app.project
            .library
            .footprints
            .iter()
            .any(|f| f.name == made.footprint.name),
        "the generated footprint joined the project library"
    );
    assert!(
        app.project
            .board
            .footprints
            .iter()
            .any(|f| f.component == placed.id),
        "the placed part has a footprint instance on the board"
    );
    undo(&mut app)?;
    assert_eq!(app.project.components.len(), parts);
    assert_eq!(app.project.board.footprints.len(), feet);
    Ok(())
}

#[test]
fn inductor_board_story_rejects_a_footprint_name_from_another_package_size() -> Result<(), String> {
    let made_0805 = generate_inductor(
        ESeries::E24,
        2.2e-6,
        "0805",
        5,
        "2 A",
        InductorPinout::Pin1AtPad1,
    )?;
    let made_0603 = generate_inductor(
        ESeries::E24,
        2.2e-6,
        "0603",
        5,
        "2 A",
        InductorPinout::Pin1AtPad1,
    )?;
    assert_ne!(
        made_0805.footprint.name, made_0603.footprint.name,
        "the board story name check would fail if another package size were placed"
    );
    Ok(())
}
