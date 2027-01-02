//! Stories for crystal and oscillator generator cards in the Library dock (issue #981).
use super::super::*;
use super::support::*;
use pcbcraft_library::timing_generator::{TimingKind, TimingPackage, generate_timing_part};
use pcbcraft_library::{CrystalPinout, OscillatorPinout};

const PASSIVE_CHIP: &str =
    "Show only resistors, capacitors, inductors, diodes and similar parts. Click again to clear.";
const IC_CHIP: &str = "Show only integrated circuits and transistors. Click again to clear.";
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

fn press(ctx: &egui::Context, app: &mut App, name: &str) -> Result<(), String> {
    tap_named_holding(ctx, app, name, egui::Modifiers::NONE)?;
    settle(ctx, app);
    Ok(())
}

fn open_card(ctx: &egui::Context, app: &mut App, card: &str) -> Result<(), String> {
    let chip = format!("button:{}", super::audit::fold_label(PASSIVE_CHIP));
    let before = app.dock.requests_sent;
    tap_id(ctx, app, &chip)?;
    wait_listing_without_error(ctx, app, before);
    tap_id(ctx, app, &format!("button:{card}"))?;
    let opened = waits_until(ctx, app, |app| app.dock.timing.open_for_test().is_some());
    assert!(opened, "the timing generator card opened");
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

fn pin_map_line(pin: &str, pad: &str) -> String {
    format!("Pin {pin} goes to pad {pad}.")
}

fn assert_crystal_pin_map_visible(
    ctx: &egui::Context,
    app: &mut App,
    pinout: CrystalPinout,
) -> Result<(), String> {
    let x1_pad = pinout
        .pad_for_logical("X1")
        .ok_or_else(|| "unknown logical pin X1".to_owned())?;
    assert!(
        scrolled_to_left(ctx, app, &pin_map_line("X1", x1_pad))?,
        "the crystal pin map scrolls into view"
    );
    for logical in ["X1", "X2", "CASE1", "CASE2"] {
        let pad = pinout
            .pad_for_logical(logical)
            .ok_or_else(|| format!("unknown logical pin {logical}"))?;
        assert!(
            paints_text(ctx, app, &pin_map_line(logical, pad))?,
            "the pin map shows where {logical} reaches"
        );
    }
    Ok(())
}

fn assert_crystal_pins_on_symbol(
    app: &App,
    mpn: &str,
    pinout: CrystalPinout,
) -> Result<(), String> {
    let sym = app
        .project
        .library
        .symbols
        .iter()
        .find(|s| s.name == mpn)
        .ok_or("the generated symbol is in the project library")?;
    for logical in ["X1", "X2", "CASE1", "CASE2"] {
        let pad = pinout
            .pad_for_logical(logical)
            .ok_or_else(|| format!("unknown logical pin {logical}"))?;
        let pin = sym
            .pins
            .iter()
            .find(|p| p.name == logical)
            .ok_or_else(|| format!("the symbol has logical pin {logical}"))?;
        assert_eq!(
            pin.number, pad,
            "logical {logical} reaches pad {pad} on the library symbol"
        );
    }
    Ok(())
}

fn assert_crystal_placed_part(
    app: &App,
    mpn: &str,
    footprint_name: &str,
    pinout: CrystalPinout,
) -> Result<(), String> {
    let placed = app
        .project
        .components
        .iter()
        .find(|c| {
            c.library_symbol
                .as_ref()
                .is_some_and(|s| s.definition.name == mpn)
        })
        .ok_or_else(|| format!("the schematic has a placed part for {mpn}"))?;
    let linked = placed
        .library_footprint
        .as_ref()
        .ok_or("the placed part has its generated footprint assigned")?;
    assert_eq!(
        linked.definition.name, footprint_name,
        "placement must attach the generated footprint to the part"
    );
    for logical in ["X1", "X2", "CASE1", "CASE2"] {
        let pad = pinout
            .pad_for_logical(logical)
            .ok_or_else(|| format!("unknown logical pin {logical}"))?;
        let pin = placed
            .pins
            .iter()
            .find(|p| p.name == logical)
            .ok_or_else(|| format!("the placed part has logical pin {logical}"))?;
        assert_eq!(
            pin.number, pad,
            "logical {logical} reaches pad {pad} on the placed part"
        );
    }
    Ok(())
}

#[test]
fn a_newcomer_makes_a_sixteen_megahertz_crystal_from_its_card_and_places_it_on_the_schematic()
-> Result<(), String> {
    let (ctx, mut app) = dock();
    open_card(&ctx, &mut app, "Crystal generator")?;
    let defaults = generate_timing_part(
        TimingKind::Crystal,
        16e6,
        TimingPackage::Chip3225,
        "18 pF",
        "",
        CrystalPinout::CaseOn24,
        OscillatorPinout::VddOnPin4,
    )?;
    assert!(
        paints_text_tall(&ctx, &mut app, &format!("Makes {}", defaults.mpn))?,
        "the card opens on the common sixteen megahertz choice"
    );
    press(&ctx, &mut app, "Button 12 MHz")?;
    press(&ctx, &mut app, "Button 16 MHz")?;
    let made = generate_timing_part(
        TimingKind::Crystal,
        16e6,
        TimingPackage::Chip3225,
        "18 pF",
        "",
        CrystalPinout::CaseOn24,
        OscillatorPinout::VddOnPin4,
    )?;
    assert!(
        paints_text_tall(
            &ctx,
            &mut app,
            &format!("Makes {}, 16 MHz, load {}", made.mpn, made.load_capacitance)
        )?,
        "the form shows the part number and frequency it makes"
    );
    assert_crystal_pin_map_visible(&ctx, &mut app, CrystalPinout::CaseOn24)?;
    let before = app.project.components.len();
    tap_id(&ctx, &mut app, "button:Place on schematic")?;
    settle(&ctx, &mut app);
    assert_eq!(app.project.components.len(), before + 1);
    assert_crystal_pins_on_symbol(&app, &made.mpn, CrystalPinout::CaseOn24)?;
    assert_crystal_placed_part(
        &app,
        &made.mpn,
        &made.footprint.name,
        CrystalPinout::CaseOn24,
    )?;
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
    tap_id(&ctx, &mut app, "button:Place on schematic")?;
    settle(&ctx, &mut app);
    assert_eq!(app.project.components.len(), before + 1);
    assert!(
        scrolled_to(&ctx, &mut app, "Case on pads 1 and 3")?,
        "the alternate crystal pinout choice is scrolled into view"
    );
    press(&ctx, &mut app, "Button Case on pads 1 and 3")?;
    let second = generate_timing_part(
        TimingKind::Crystal,
        16e6,
        TimingPackage::Chip3225,
        "18 pF",
        "",
        CrystalPinout::CaseOn13,
        OscillatorPinout::VddOnPin4,
    )?;
    assert_ne!(made.mpn, second.mpn);
    assert_crystal_pin_map_visible(&ctx, &mut app, CrystalPinout::CaseOn13)?;
    tap_id(&ctx, &mut app, "button:Place on schematic")?;
    settle(&ctx, &mut app);
    assert_eq!(
        app.project.components.len(),
        before + 2,
        "a second pinout must place without replacing the first symbol"
    );
    assert_crystal_pins_on_symbol(&app, &second.mpn, CrystalPinout::CaseOn13)?;
    assert_crystal_placed_part(
        &app,
        &second.mpn,
        &second.footprint.name,
        CrystalPinout::CaseOn13,
    )?;
    Ok(())
}

#[test]
fn a_newcomer_makes_a_sixteen_megahertz_oscillator_from_its_card_and_places_it_on_the_schematic()
-> Result<(), String> {
    let (ctx, mut app) = dock();
    open_card(&ctx, &mut app, "Oscillator generator")?;
    let made = generate_timing_part(
        TimingKind::Oscillator,
        16e6,
        TimingPackage::Chip3225,
        "",
        "3.3 V",
        CrystalPinout::CaseOn24,
        OscillatorPinout::VddOnPin4,
    )?;
    assert!(
        paints_text_tall(
            &ctx,
            &mut app,
            &format!("Makes {}, 16 MHz, supply {}", made.mpn, made.supply_voltage)
        )?,
        "the form shows the part number, frequency and supply it makes"
    );
    let before = app.project.components.len();
    tap_id(&ctx, &mut app, "button:Place on schematic")?;
    settle(&ctx, &mut app);
    assert_eq!(app.project.components.len(), before + 1);
    Ok(())
}

/// Wait for the answer to a request sent after `before` were counted, and check it is no error.
fn wait_listing_without_error(ctx: &egui::Context, app: &mut App, before: u64) {
    let steady = waits_until(ctx, app, |app| {
        app.dock.requests_sent > before && app.dock.applied == app.dock.requests_sent
    });
    assert!(steady, "the dock finished reading installed parts");
    assert!(
        app.dock.error.is_empty(),
        "the library listing must not fail: {}",
        app.dock.error
    );
    settle(ctx, app);
}

#[test]
fn a_newcomer_sees_no_listing_error_when_every_kind_chip_is_on() -> Result<(), String> {
    let (ctx, mut app) = dock();
    app.dock.roots = Some(Vec::new());
    // Each tap sends its request in the same frame, so the last request is the four-chip one.
    app.dock.debounce = 0.0;
    for chip in [
        super::audit::fold_label(PASSIVE_CHIP),
        super::audit::fold_label(IC_CHIP),
        super::audit::fold_label(CONNECTOR_CHIP),
    ] {
        tap_id(&ctx, &mut app, &format!("button:{chip}"))?;
    }
    tap_id(&ctx, &mut app, "button:More filters")?;
    settle(&ctx, &mut app);
    let before = app.dock.requests_sent;
    tap_named_holding(&ctx, &mut app, "Button Mechanical", egui::Modifiers::NONE)?;
    assert_eq!(app.dock.kinds.len(), 4, "all four kind chips are on");
    wait_listing_without_error(&ctx, &mut app, before);
    Ok(())
}

#[test]
fn a_newcomer_makes_an_hc49_crystal_from_its_card_and_checks_the_pin_map() -> Result<(), String> {
    let (ctx, mut app) = dock();
    open_card(&ctx, &mut app, "Crystal generator")?;
    press(&ctx, &mut app, "Button HC-49 can")?;
    let made = generate_timing_part(
        TimingKind::Crystal,
        16e6,
        TimingPackage::Hc49Can,
        "18 pF",
        "",
        CrystalPinout::CaseOn24,
        OscillatorPinout::VddOnPin4,
    )?;
    assert!(
        paints_text_tall(
            &ctx,
            &mut app,
            &format!("Makes {}, 16 MHz, load {}", made.mpn, made.load_capacitance)
        )?,
        "the form shows the HC-49 part number, frequency and load it makes"
    );
    assert!(
        paints_text_tall(&ctx, &mut app, "Pin X1 goes to pad 1.")?,
        "the form shows which pad the X1 pin reaches"
    );
    assert!(
        paints_text_tall(&ctx, &mut app, "Pin X2 goes to pad 2.")?,
        "the form shows which pad the X2 pin reaches"
    );
    let before = app.project.components.len();
    tap_id(&ctx, &mut app, "button:Place on schematic")?;
    settle(&ctx, &mut app);
    assert_eq!(
        app.project.components.len(),
        before + 1,
        "the HC-49 crystal was placed on the schematic"
    );
    Ok(())
}
