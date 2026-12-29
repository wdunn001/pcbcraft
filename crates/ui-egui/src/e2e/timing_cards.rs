//! Stories for crystal and oscillator generator cards in the Library dock (issue #981).
use super::super::*;
use super::support::*;
use pcbcraft_library::timing_generator::{TimingKind, TimingPackage, generate_timing_part};
use pcbcraft_library::{CrystalPinout, OscillatorPinout};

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
    open_timing_card(ctx, app, card)
}

/// Opens a timing card with no kind filter. The passive-only chip hides oscillators.
fn open_timing_card(ctx: &egui::Context, app: &mut App, card: &str) -> Result<(), String> {
    tap_id(ctx, app, &format!("button:{card}"))?;
    let opened = waits_until(ctx, app, |app| app.dock.timing.open_for_test().is_some());
    assert!(opened, "the timing generator card opened");
    settle(ctx, app);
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
    let before = app.project.components.len();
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
    tap_id(&ctx, &mut app, "button:Place on schematic")?;
    settle(&ctx, &mut app);
    assert_eq!(
        app.project.components.len(),
        before + 2,
        "a second pinout must place without replacing the first symbol"
    );
    Ok(())
}

#[test]
fn a_newcomer_makes_a_sixteen_megahertz_oscillator_from_its_card_and_places_it_on_the_schematic()
-> Result<(), String> {
    let (ctx, mut app) = dock();
    open_timing_card(&ctx, &mut app, "Oscillator generator")?;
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
