//! Stories for the NPN and PNP bipolar generator cards in the Library dock (issue #974).
use super::super::*;
use super::support::*;
use pcbcraft_library::{
    BipolarPackage, BipolarPolarity, BipolarRatings, GeneratedBipolar, bipolar_value_text,
    bjt_pinouts_for_package, generate_bipolar,
};

const IC_CHIP: &str = "Show only integrated circuits and transistors. Click again to clear.";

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

fn open_bipolar_card(
    ctx: &egui::Context,
    app: &mut App,
    polarity: BipolarPolarity,
) -> Result<(), String> {
    let chip = format!("button:{}", super::audit::fold_label(IC_CHIP));
    tap_id(ctx, app, &chip)?;
    let steady = waits_until(ctx, app, |app| {
        app.dock.requests_sent > 0 && app.dock.applied == app.dock.requests_sent
    });
    assert!(
        steady,
        "the dock finished reading parts for the integrated circuit filter"
    );
    settle(ctx, app);
    let row = match polarity {
        BipolarPolarity::Npn => "NPN transistor generator",
        BipolarPolarity::Pnp => "PNP transistor generator",
    };
    tap_id(ctx, app, &format!("button:{row}"))?;
    settle(ctx, app);
    Ok(())
}

fn preview_line(made: &GeneratedBipolar) -> String {
    format!(
        "Makes {}, {}",
        made.catalog_name,
        bipolar_value_text(made.polarity, &made.ratings)
    )
}

fn press(ctx: &egui::Context, app: &mut App, name: &str) -> Result<(), String> {
    tap_named_holding(ctx, app, name, egui::Modifiers::NONE)?;
    settle(ctx, app);
    Ok(())
}

#[test]
fn a_newcomer_makes_an_npn_transistor_from_its_card_and_places_it_on_the_schematic()
-> Result<(), String> {
    let (ctx, mut app) = dock();
    open_bipolar_card(&ctx, &mut app, BipolarPolarity::Npn)?;
    let ratings = BipolarRatings {
        vceo_v: 40.0,
        ic_a: 0.2,
        gain: 100.0,
    };
    let pinout = bjt_pinouts_for_package(BipolarPackage::Sot23)[0];
    let made = generate_bipolar(
        BipolarPolarity::Npn,
        BipolarPackage::Sot23,
        pinout,
        &ratings,
    )?;
    assert!(
        paints_text_tall(&ctx, &mut app, &preview_line(&made))?,
        "the form shows the generic name it makes"
    );
    let before = app.project.components.len();
    tap_id(&ctx, &mut app, "button:Place on schematic")?;
    settle(&ctx, &mut app);
    assert_eq!(app.project.components.len(), before + 1, "{}", app.message);
    let placed = app.project.components.last().ok_or("a part was placed")?;
    assert!(
        placed.value.contains("NPN"),
        "value shows polarity: {}",
        placed.value
    );
    assert!(
        placed.library_footprint.is_some(),
        "the part carries a footprint for layout"
    );
    assert_eq!(placed.field("Vceo"), Some("40"));
    assert_eq!(placed.field("Ic"), Some("0.2"));
    assert_eq!(placed.field("hFE"), Some("100"));
    Ok(())
}

#[test]
fn a_newcomer_makes_a_pnp_transistor_from_its_card_and_places_it_on_the_schematic()
-> Result<(), String> {
    let (ctx, mut app) = dock();
    open_bipolar_card(&ctx, &mut app, BipolarPolarity::Pnp)?;
    let ratings = BipolarRatings {
        vceo_v: 40.0,
        ic_a: 0.2,
        gain: 100.0,
    };
    let pinout = bjt_pinouts_for_package(BipolarPackage::Sot23)[0];
    let made = generate_bipolar(
        BipolarPolarity::Pnp,
        BipolarPackage::Sot23,
        pinout,
        &ratings,
    )?;
    assert!(
        paints_text_tall(&ctx, &mut app, &preview_line(&made))?,
        "the form shows the generic name it makes"
    );
    let before = app.project.components.len();
    tap_id(&ctx, &mut app, "button:Place on schematic")?;
    settle(&ctx, &mut app);
    assert_eq!(app.project.components.len(), before + 1, "{}", app.message);
    let placed = app.project.components.last().ok_or("a part was placed")?;
    assert!(
        placed.value.contains("PNP"),
        "value shows polarity: {}",
        placed.value
    );
    assert!(
        placed.library_footprint.is_some(),
        "the part carries a footprint for layout"
    );
    Ok(())
}

#[test]
fn a_newcomer_picks_to92_and_places_a_through_hole_transistor() -> Result<(), String> {
    let (ctx, mut app) = dock();
    open_bipolar_card(&ctx, &mut app, BipolarPolarity::Npn)?;
    press(&ctx, &mut app, "Button TO-92")?;
    let ratings = BipolarRatings {
        vceo_v: 40.0,
        ic_a: 0.2,
        gain: 100.0,
    };
    let pinout = bjt_pinouts_for_package(BipolarPackage::To92)[0];
    let made = generate_bipolar(BipolarPolarity::Npn, BipolarPackage::To92, pinout, &ratings)?;
    assert!(
        paints_text_tall(&ctx, &mut app, &preview_line(&made))?,
        "the form shows the TO-92 catalog name"
    );
    let before = app.project.components.len();
    tap_id(&ctx, &mut app, "button:Place on schematic")?;
    settle(&ctx, &mut app);
    assert_eq!(app.project.components.len(), before + 1, "{}", app.message);
    let placed = app.project.components.last().ok_or("a part was placed")?;
    let footprint = placed
        .library_footprint
        .as_ref()
        .ok_or("footprint was stored on the part")?;
    assert!(
        footprint
            .definition
            .pads
            .iter()
            .all(|p| p.pad_type == "thru_hole"),
        "TO-92 uses plated through holes"
    );
    Ok(())
}

#[test]
fn a_newcomer_switches_a_to92_pinout_preset_before_placing() -> Result<(), String> {
    let (ctx, mut app) = dock();
    open_bipolar_card(&ctx, &mut app, BipolarPolarity::Npn)?;
    press(&ctx, &mut app, "Button TO-92")?;
    press(&ctx, &mut app, "Button TO-92 C B E")?;
    let ratings = BipolarRatings {
        vceo_v: 40.0,
        ic_a: 0.2,
        gain: 100.0,
    };
    let preset = bjt_pinouts_for_package(BipolarPackage::To92)[1];
    let made = generate_bipolar(BipolarPolarity::Npn, BipolarPackage::To92, preset, &ratings)?;
    assert!(
        paints_text_tall(&ctx, &mut app, &preview_line(&made))?,
        "the form shows the alternate preset name"
    );
    assert!(
        made.symbol.description.contains(preset.label),
        "description keeps the preset label"
    );
    Ok(())
}

#[test]
fn a_newcomer_edits_pad_mapping_and_gets_a_second_library_symbol() -> Result<(), String> {
    let (ctx, mut app) = dock();
    open_bipolar_card(&ctx, &mut app, BipolarPolarity::Npn)?;
    let symbols_before = app.project.library.symbols.len();
    tap_id(&ctx, &mut app, "button:Place on schematic")?;
    settle(&ctx, &mut app);
    press(
        &ctx,
        &mut app,
        "Button Connect terminal E to footprint pad 1.",
    )?;
    press(
        &ctx,
        &mut app,
        "Button Connect terminal B to footprint pad 2.",
    )?;
    tap_id(&ctx, &mut app, "button:Place on schematic")?;
    settle(&ctx, &mut app);
    assert_eq!(
        app.project.library.symbols.len(),
        symbols_before + 2,
        "each pad map should add its own symbol: {}",
        app.message
    );
    let names: Vec<String> = app
        .project
        .library
        .symbols
        .iter()
        .map(|s| s.name.clone())
        .collect();
    assert_ne!(
        names[names.len() - 2],
        names[names.len() - 1],
        "custom pad maps must not share one symbol"
    );
    Ok(())
}
