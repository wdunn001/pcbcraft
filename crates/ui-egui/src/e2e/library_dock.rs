//! Stories for the filter chips, the kind switch and the cards of the Library
//! tab in the left aside, plus the Properties tab beside the drawing.
use super::super::*;
use super::audit;
use super::support::*;
use pcbcraft_library::passive_series::PassiveKind;

const PASSIVE_CHIP_LABEL: &str =
    "Show only resistors, capacitors, inductors, diodes and similar parts. Click again to clear.";
const RESISTOR_GENERATOR_KEY: &str = "generator/resistor";

fn library_tab_ctx() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.all_styles_mut(|style| {
        style.interaction.tooltip_delay = 0.0;
        style.interaction.tooltip_grace_time = 0.0;
        style.interaction.show_tooltips_only_when_still = false;
    });
    ctx
}

fn library_aside_sample(width: f32, main_tab: Tab) -> (egui::Context, App) {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    if main_tab != app.tab {
        app.change_tab(main_tab);
    }
    app.region().left_tab = "library".to_owned();
    let ctx = library_tab_ctx();
    set_library_aside_width(&ctx, width);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    (ctx, app)
}

/// Library in the left aside while the main tab stays Schematic (place parts, Properties).
fn library_aside_on_schematic() -> (egui::Context, App) {
    library_aside_sample(400.0, Tab::Schematic)
}

fn library_open_with_aside(width: f32) -> (egui::Context, App) {
    library_aside_sample(width, Tab::Library)
}

fn library_open() -> (egui::Context, App) {
    library_open_with_aside(400.0)
}

/// The gate id of the built-in part place button for one maker part number.
fn tap_builtin_place(ctx: &egui::Context, app: &mut App, mpn: &str) -> Result<(), String> {
    let spoken = t!("library.dock.part.place_at", mpn = mpn);
    let id = format!("button:{}", super::audit::fold_label(&spoken));
    tap_id(ctx, app, &id)
}

/// The gate id of a package choice on an open built-in part card.
fn tap_builtin_package(
    ctx: &egui::Context,
    app: &mut App,
    mpn: &str,
    label: &str,
) -> Result<(), String> {
    let spoken = t!("library.dock.part.package_at", mpn = mpn, label = label);
    let id = format!("button:{}", super::audit::fold_label(&spoken));
    tap_id(ctx, app, &id)
}

fn tap_builtin_place_board(ctx: &egui::Context, app: &mut App, mpn: &str) -> Result<(), String> {
    let spoken = t!("library.dock.part.place_board_at", mpn = mpn);
    let id = format!("button:{}", super::audit::fold_label(&spoken));
    tap_id(ctx, app, &id)
}

fn library_view_strip(ctx: &egui::Context, app: &App) -> Result<Rect, String> {
    let control = audit::controls(ctx, app)
        .into_iter()
        .find(|c| {
            c.id.as_deref()
                .is_some_and(|id| id.starts_with("radiobutton:Show"))
        })
        .ok_or("library view switch is not on screen")?;
    Ok(control.rect)
}

fn tap_library_view(ctx: &egui::Context, app: &mut App, slot: usize) -> Result<(), String> {
    let rect = library_view_strip(ctx, app)?;
    let third = rect.width() / 3.0;
    let x = rect.min.x + third * (slot as f32 + 0.5);
    tap_at(ctx, app, egui::pos2(x, rect.center().y))
}

fn hover_at(ctx: &egui::Context, app: &mut App, pos: egui::Pos2) {
    for _ in 0..6 {
        frame(
            ctx,
            app,
            vec![egui::Event::PointerMoved(pos)],
            egui::Modifiers::NONE,
        );
    }
}

fn library_card_icon_rect(app: &App, kind: &str, card_key: &str) -> Result<Rect, String> {
    let id = format!("library-card-{kind}-{card_key}");
    app.icon_rects()
        .get(&id)
        .copied()
        .ok_or_else(|| format!("{id} is not on screen"))
}

fn library_card_icon_id(kind: &str, card_key: &str) -> String {
    format!("library-card-{kind}-{card_key}")
}

/// The open and place affordances on a hovered card must use that card's key and stay on its row.
fn assert_hovered_card_icon(
    row: Rect,
    icon: Rect,
    id: &str,
    other_id: &str,
    kind: &str,
) -> Result<(), String> {
    assert!(
        row.contains(icon.center()),
        "the {kind} control sits on the hovered card, not a neighbour"
    );
    assert_ne!(
        id, other_id,
        "two cards must not record the same {kind} id ({id})"
    );
    Ok(())
}

/// Two installed symbols from the Device fixture, with other library sources hidden.
fn show_two_installed_device_symbols(
    ctx: &egui::Context,
    app: &mut App,
) -> Result<(String, String), String> {
    let text = std::fs::read_to_string(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../library/tests/fixtures/device.kicad_sym"),
    )
    .map_err(|e| e.to_string())?;
    let folder = std::env::temp_dir().join(format!("pcbcraft-card-icons-{}", std::process::id()));
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    std::fs::write(folder.join("Device.kicad_sym"), &text).map_err(|e| e.to_string())?;
    app.dock.roots = Some(vec![folder]);
    app.dock.hide_built_in = true;
    app.dock.hide_project = true;
    app.dock.hide_online = true;
    app.dock.hide_installed = false;
    app.part_search.clear();
    app.dock.kinds.insert("passive".to_owned());
    let listed = waits_until(ctx, app, |app| {
        app.dock.requests_sent > 0
            && app.dock.applied == app.dock.requests_sent
            && app.dock.items.iter().any(|i| i.name == "R")
            && app.dock.items.iter().any(|i| i.name == "LED")
    });
    assert!(listed, "the installed library lists R and LED");
    settle(ctx, app);
    let r = app
        .dock
        .items
        .iter()
        .find(|i| i.name == "R")
        .ok_or("R is listed from the installed library")?;
    let led = app
        .dock
        .items
        .iter()
        .find(|i| i.name == "LED")
        .ok_or("LED is listed from the installed library")?;
    Ok((
        format!("installed/{}/{}", r.path, r.name),
        format!("installed/{}/{}", led.path, led.name),
    ))
}

fn card_row_rect(ctx: &egui::Context, app: &App, label_needle: &str) -> Result<Rect, String> {
    audit::controls(ctx, app)
        .into_iter()
        .find(|c| {
            c.id.as_deref()
                .is_some_and(|id| id.starts_with("button:") && id.contains(label_needle))
        })
        .map(|c| c.rect)
        .ok_or_else(|| format!("no library card row matches {label_needle:?}"))
}

fn set_library_aside_width(ctx: &egui::Context, width: f32) {
    let saved = egui::containers::panel::PanelState {
        outer_rect: Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 900.0)),
    };
    ctx.data_mut(|d| d.insert_persisted(egui::Id::new("left-aside-library"), saved));
}

fn paints_count_on_symbols(ctx: &egui::Context, app: &mut App) -> Result<bool, String> {
    for _ in 0..3 {
        if let Ok(true) = paints_text(ctx, app, "Symbols (") {
            return Ok(true);
        }
    }
    Ok(false)
}

#[test]
fn a_newcomer_hovering_two_cards_gets_the_star_of_each_card() -> Result<(), String> {
    let (ctx, mut app) = library_open();
    let resistor_key = "built-in/resistor";
    let led_key = "built-in/led";
    app.preferences
        .library_favourites
        .push(resistor_key.to_owned());
    app.preferences.library_favourites.push(led_key.to_owned());
    settle(&ctx, &mut app);
    library_card_icon_rect(&app, "star", resistor_key)?;
    library_card_icon_rect(&app, "star", led_key)?;
    let resistor_row = card_row_rect(&ctx, &app, "Resistor,")?;
    let led_row = card_row_rect(&ctx, &app, "LED,")?;
    hover_at(&ctx, &mut app, resistor_row.center());
    let resistor_star = library_card_icon_rect(&app, "star", resistor_key)?;
    assert!(
        resistor_row.contains(resistor_star.center()),
        "the resistor star sits on the resistor card"
    );
    hover_at(&ctx, &mut app, led_row.center());
    let led_star = library_card_icon_rect(&app, "star", led_key)?;
    assert!(
        led_row.contains(led_star.center()),
        "the LED star sits on the LED card"
    );
    assert!(
        (resistor_star.center() - led_star.center()).length() > 10.0,
        "the two stars are not the same control"
    );
    Ok(())
}

#[test]
fn two_cards_outside_library_tab_have_distinct_open_ids_per_card_key() -> Result<(), String> {
    let (ctx, mut app) = library_aside_on_schematic();
    let resistor_key = "built-in/resistor";
    let led_key = "built-in/led";
    settle(&ctx, &mut app);
    let resistor_row = card_row_rect(&ctx, &app, "Resistor,")?;
    let led_row = card_row_rect(&ctx, &app, "LED,")?;
    hover_at(&ctx, &mut app, resistor_row.center());
    let resistor_open = library_card_icon_rect(&app, "open", resistor_key)?;
    let resistor_open_id = library_card_icon_id("open", resistor_key);
    hover_at(&ctx, &mut app, led_row.center());
    let led_open = library_card_icon_rect(&app, "open", led_key)?;
    let led_open_id = library_card_icon_id("open", led_key);
    assert_hovered_card_icon(
        resistor_row,
        resistor_open,
        &resistor_open_id,
        &led_open_id,
        "open",
    )?;
    assert_hovered_card_icon(led_row, led_open, &led_open_id, &resistor_open_id, "open")?;
    assert!(
        (resistor_open.center() - led_open.center()).length() > 10.0,
        "the two open controls are not the same widget"
    );
    Ok(())
}

#[test]
fn two_cards_outside_library_tab_have_distinct_place_ids_per_card_key() -> Result<(), String> {
    let (ctx, mut app) = library_aside_on_schematic();
    let resistor_key = "built-in/resistor";
    let led_key = "built-in/led";
    settle(&ctx, &mut app);
    let resistor_row = card_row_rect(&ctx, &app, "Resistor,")?;
    let led_row = card_row_rect(&ctx, &app, "LED,")?;
    hover_at(&ctx, &mut app, resistor_row.center());
    let resistor_place = library_card_icon_rect(&app, "place", resistor_key)?;
    let resistor_place_id = library_card_icon_id("place", resistor_key);
    hover_at(&ctx, &mut app, led_row.center());
    let led_place = library_card_icon_rect(&app, "place", led_key)?;
    let led_place_id = library_card_icon_id("place", led_key);
    assert_hovered_card_icon(
        resistor_row,
        resistor_place,
        &resistor_place_id,
        &led_place_id,
        "place",
    )?;
    assert_hovered_card_icon(
        led_row,
        led_place,
        &led_place_id,
        &resistor_place_id,
        "place",
    )?;
    assert!(
        (resistor_place.center() - led_place.center()).length() > 10.0,
        "the two place controls are not the same widget"
    );
    Ok(())
}

#[test]
fn open_and_place_button_ids_belong_to_the_hovered_card() -> Result<(), String> {
    let (ctx, mut app) = library_aside_on_schematic();
    let resistor_key = "built-in/resistor";
    settle(&ctx, &mut app);
    let resistor_row = card_row_rect(&ctx, &app, "Resistor,")?;
    hover_at(&ctx, &mut app, resistor_row.center());
    let open = library_card_icon_rect(&app, "open", resistor_key)?;
    let place = library_card_icon_rect(&app, "place", resistor_key)?;
    assert!(
        resistor_row.contains(open.center()),
        "the open control stays on the resistor card while it is hovered"
    );
    assert!(
        resistor_row.contains(place.center()),
        "the place control stays on the resistor card while it is hovered"
    );
    Ok(())
}

#[test]
fn two_installed_not_in_project_cards_have_distinct_add_ids_per_card_key() -> Result<(), String> {
    let (ctx, mut app) = library_aside_on_schematic();
    let (r_key, led_key) = show_two_installed_device_symbols(&ctx, &mut app)?;
    let r_row = card_row_rect(&ctx, &app, "R, Device")?;
    let led_row = card_row_rect(&ctx, &app, "LED, Device")?;
    hover_at(&ctx, &mut app, r_row.center());
    let r_add = library_card_icon_rect(&app, "add", &r_key)?;
    let r_add_id = library_card_icon_id("add", &r_key);
    hover_at(&ctx, &mut app, led_row.center());
    let led_add = library_card_icon_rect(&app, "add", &led_key)?;
    let led_add_id = library_card_icon_id("add", &led_key);
    assert_hovered_card_icon(r_row, r_add, &r_add_id, &led_add_id, "add")?;
    assert_hovered_card_icon(led_row, led_add, &led_add_id, &r_add_id, "add")?;
    assert!(
        (r_add.center() - led_add.center()).length() > 10.0,
        "the two add controls are not the same widget"
    );
    Ok(())
}

#[test]
fn add_button_id_belongs_to_the_hovered_installed_card() -> Result<(), String> {
    let (ctx, mut app) = library_aside_on_schematic();
    let (r_key, _) = show_two_installed_device_symbols(&ctx, &mut app)?;
    let r_row = card_row_rect(&ctx, &app, "R, Device")?;
    hover_at(&ctx, &mut app, r_row.center());
    let add = library_card_icon_rect(&app, "add", &r_key)?;
    assert!(
        r_row.contains(add.center()),
        "the add control stays on the hovered installed card"
    );
    Ok(())
}

#[test]
fn a_newcomer_switches_the_library_between_symbols_and_footprints() -> Result<(), String> {
    let (ctx, mut app) = library_open();

    // The segmented control is on screen with all three options.
    let strip = library_view_strip(&ctx, &app)?;
    assert!(
        strip.width() > 100.0,
        "the view switch is full width, got {:.0}",
        strip.width()
    );

    // The footprints icon is not in the filter chips row.
    let chips = audit::controls(&ctx, &app);
    let footprints_icon = chips.iter().find(|c| {
        c.id.as_deref()
            .is_some_and(|id| id.starts_with("icon:footprint"))
    });
    assert!(
        footprints_icon.is_none(),
        "the footprints icon should not be in the filter chips row"
    );

    // Click each option and assert the view changes.
    for (slot, view) in [
        (1, library_dock::ViewKind::Footprints),
        (2, library_dock::ViewKind::Both),
        (0, library_dock::ViewKind::Symbols),
    ] {
        tap_library_view(&ctx, &mut app, slot)?;
        assert_eq!(app.dock.view, view, "slot {slot} sets what the cards show");
    }

    // AccessKit: the group is one radio group named "Show".
    let controls = audit::controls(&ctx, &app);
    let radios = controls
        .iter()
        .filter(|c| {
            c.id.as_deref()
                .is_some_and(|id| id.starts_with("radiobutton:Show"))
        })
        .collect::<Vec<_>>();
    assert_eq!(radios.len(), 1, "the view switch is one radio group");

    assert!(
        paints_count_on_symbols(&ctx, &mut app)?,
        "the Symbols segment shows a live count"
    );
    tap_library_view(&ctx, &mut app, 1)?;
    settle(&ctx, &mut app);
    assert_eq!(app.dock.view, library_dock::ViewKind::Footprints);
    assert!(
        paints_text(&ctx, &mut app, "Footprints (")?,
        "the Footprints segment shows its count when selected"
    );
    Ok(())
}

#[test]
fn a_newcomer_reads_the_disabled_footprints_tooltip() -> Result<(), String> {
    let (ctx, mut app) = library_open();
    type_into(
        &ctx,
        &mut app,
        "textinput:Keyword or part number",
        "zzzznomatch",
    )?;
    settle(&ctx, &mut app);
    let rect = library_view_strip(&ctx, &app)?;
    let pos = egui::pos2(
        rect.min.x + rect.width() / 3.0 + rect.width() / 6.0,
        rect.center().y,
    );
    hover_at(&ctx, &mut app, pos);
    assert!(
        waits_for_text(&ctx, &mut app, "No part with a board footprint")?,
        "a Footprints segment with nothing to show explains itself in the tooltip"
    );
    tap_library_view(&ctx, &mut app, 1)?;
    settle(&ctx, &mut app);
    assert_eq!(
        app.dock.view,
        library_dock::ViewKind::Both,
        "Footprints stays off while the filter hides every footprint"
    );
    Ok(())
}

#[test]
fn a_newcomer_leaves_footprints_when_a_search_hides_every_footprint() -> Result<(), String> {
    let (ctx, mut app) = library_open();
    tap_library_view(&ctx, &mut app, 1)?;
    settle(&ctx, &mut app);
    assert_eq!(app.dock.view, library_dock::ViewKind::Footprints);
    type_into(
        &ctx,
        &mut app,
        "textinput:Keyword or part number",
        "zzzznomatch",
    )?;
    settle(&ctx, &mut app);
    assert_eq!(
        app.dock.view,
        library_dock::ViewKind::Symbols,
        "the switch moves to Symbols when the search leaves no part with a board footprint"
    );
    Ok(())
}

fn library_view_key(ctx: &egui::Context, app: &mut App, key: egui::Key) {
    frame(
        ctx,
        app,
        vec![egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
        egui::Modifiers::NONE,
    );
}

#[test]
fn a_newcomer_uses_the_arrow_keys_on_the_filter() -> Result<(), String> {
    let (ctx, mut app) = library_open();
    assert_eq!(
        app.dock.view,
        library_dock::ViewKind::Both,
        "the Library tab opens with Both selected"
    );
    ctx.memory_mut(|m| m.request_focus(egui::Id::new("library-view")));
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    library_view_key(&ctx, &mut app, egui::Key::ArrowRight);
    assert_eq!(
        app.dock.view,
        library_dock::ViewKind::Both,
        "Right cannot move past the last enabled segment"
    );
    library_view_key(&ctx, &mut app, egui::Key::Home);
    assert_eq!(
        app.dock.view,
        library_dock::ViewKind::Symbols,
        "Home should jump back to Symbols"
    );
    library_view_key(&ctx, &mut app, egui::Key::End);
    assert_eq!(
        app.dock.view,
        library_dock::ViewKind::Both,
        "End should jump to Both"
    );
    library_view_key(&ctx, &mut app, egui::Key::Home);
    library_view_key(&ctx, &mut app, egui::Key::ArrowRight);
    assert_eq!(
        app.dock.view,
        library_dock::ViewKind::Footprints,
        "Right should move to Footprints when it is enabled"
    );
    library_view_key(&ctx, &mut app, egui::Key::ArrowRight);
    assert_eq!(
        app.dock.view,
        library_dock::ViewKind::Both,
        "Right should move from Footprints to Both when every segment is enabled"
    );
    library_view_key(&ctx, &mut app, egui::Key::ArrowLeft);
    assert_eq!(
        app.dock.view,
        library_dock::ViewKind::Footprints,
        "Left should step back through enabled segments"
    );
    type_into(
        &ctx,
        &mut app,
        "textinput:Keyword or part number",
        "zzzznomatch",
    )?;
    settle(&ctx, &mut app);
    assert_eq!(
        app.dock.view,
        library_dock::ViewKind::Symbols,
        "empty footprints drop the filter off Footprints before the keys run"
    );
    ctx.memory_mut(|m| m.request_focus(egui::Id::new("library-view")));
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    library_view_key(&ctx, &mut app, egui::Key::ArrowRight);
    assert_eq!(
        app.dock.view,
        library_dock::ViewKind::Both,
        "Right should skip a disabled Footprints segment"
    );
    Ok(())
}

#[test]
fn a_newcomer_narrows_the_library_with_the_chips_and_clears_them() -> Result<(), String> {
    let (ctx, mut app) = library_open();
    let missing = press_each(
        &ctx,
        &mut app,
        &[
            "button:Show or hide the common parts that ship with the app.",
            "button:Show or hide the parts saved in this design's own library.",
            "button:Show or hide parts from the libraries installed on this comp",
            "button:Show or hide parts from online part sources. Results appear ",
            "button:Show only resistors, capacitors, inductors, diodes and simil",
            "button:Show only integrated circuits and transistors. Click again t",
            "button:Show only connectors and headers. Click again to clear.",
            "button:Show only the parts you starred. Click again to show every p",
        ],
    );
    assert!(missing.is_empty(), "chips not in the library: {missing:?}");
    assert!(
        app.dock.favourites_only,
        "the star chip keeps only starred parts"
    );
    tap_id(&ctx, &mut app, "button:More filters")?;
    Ok(())
}

#[test]
fn a_newcomer_places_from_the_library_at_the_view_centre_while_holding_shift() -> Result<(), String>
{
    use super::modifiers::{click, screen_of};
    const SHIFT: egui::Modifiers = egui::Modifiers {
        shift: true,
        ..egui::Modifiers::NONE
    };
    let (ctx, mut app) = library_aside_on_schematic();
    let pin = app
        .project
        .components
        .first()
        .and_then(|c| c.pin_position("1"))
        .ok_or("the sample has a part with pin 1")?;
    tap_strip(&ctx, &mut app, "icon:tool-wire")?;
    let pin_screen = screen_of(&app, pin);
    click(&ctx, &mut app, pin_screen, egui::Modifiers::NONE);
    let expected = canvas::snap(app.schematic.center);
    assert!(
        scrolled_to_left(&ctx, &mut app, "Resistor")?,
        "the Resistor card is visible"
    );
    let row = card_row_rect(&ctx, &app, "Resistor,")?;

    let before = app.project.components.len();
    let secondary = egui::PointerButton::Secondary;
    frame(
        &ctx,
        &mut app,
        vec![egui::Event::PointerMoved(row.center())],
        SHIFT,
    );
    assert!(
        matches!(&app.tool, Tool::Wire(Some(_))),
        "the wire tool stays armed before Place on schematic: {:?}",
        app.tool
    );
    assert!(
        !app.wire_route.is_empty(),
        "the wire route must still have an anchor for the angle constraint"
    );
    let constrained = app.constrained(expected);
    assert!(
        (constrained.x - expected.x).abs() > 1e-6 || (constrained.y - expected.y).abs() > 1e-6,
        "Shift with the wire anchor must move the point off the view centre alone: {:?} vs {:?}",
        constrained,
        expected
    );
    frame(
        &ctx,
        &mut app,
        vec![
            egui::Event::PointerButton {
                pos: row.center(),
                button: secondary,
                pressed: true,
                modifiers: SHIFT,
            },
            egui::Event::PointerButton {
                pos: row.center(),
                button: secondary,
                pressed: false,
                modifiers: SHIFT,
            },
        ],
        SHIFT,
    );
    tap_named_holding(&ctx, &mut app, "Button Place on schematic", SHIFT)?;
    assert_eq!(
        app.project.components.len(),
        before + 1,
        "Place on schematic adds one part: {}",
        app.message
    );
    let placed = app.project.components.last().ok_or("a part was placed")?;
    assert!(
        (placed.position.x - expected.x).abs() < 1e-6
            && (placed.position.y - expected.y).abs() < 1e-6,
        "Place leaves the part at the view centre with Shift held: {:?} vs {:?}",
        placed.position,
        expected
    );
    Ok(())
}

#[test]
fn a_newcomer_places_a_built_in_part_from_its_card() -> Result<(), String> {
    let (ctx, mut app) = library_aside_on_schematic();
    assert!(
        scrolled_to_left(&ctx, &mut app, "Light emitting diode")?,
        "the LED card says what the part is"
    );
    tap_id(
        &ctx,
        &mut app,
        "button:LED, Built in \u{b7} MIT OR Apache-#.#",
    )?;
    assert!(
        matches!(&app.tool, Tool::Place(kind) if kind.contains("led")),
        "pressing the LED card arms it for the sheet, got {:?}",
        app.tool
    );
    Ok(())
}

#[test]
fn a_newcomer_reads_the_properties_tab_beside_the_drawing() -> Result<(), String> {
    let (ctx, mut app) = library_aside_on_schematic();
    tap_id(&ctx, &mut app, "tab:Properties")?;
    assert!(
        paints_text(&ctx, &mut app, "Nothing selected")?,
        "with nothing chosen the Properties tab says so"
    );
    Ok(())
}

#[test]
fn the_library_view_switch_fits_a_narrow_aside() -> Result<(), String> {
    let (ctx, mut app) = library_open_with_aside(380.0);
    for width in [380.0_f32, 319.0_f32] {
        set_library_aside_width(&ctx, width);
        for _ in 0..5 {
            frame_at(
                &ctx,
                &mut app,
                egui::vec2(1200.0, 640.0),
                vec![],
                egui::Modifiers::NONE,
            );
        }
        let strip = library_view_strip(&ctx, &app)?;
        assert!(
            strip.max.x <= width + 1.0,
            "view switch should not spill past a {width} px library aside, got {:.0}",
            strip.max.x
        );
        if width < 320.0 {
            assert!(
                !paints_text(&ctx, &mut app, "Footprints")?,
                "below 320 px the segments show icons, not text labels"
            );
        } else {
            assert!(
                paints_text(&ctx, &mut app, "Footprints")?,
                "at 380 px the segments keep their text labels"
            );
        }
    }
    Ok(())
}

/// Frames so the dock settles after a toggle or a typed word.
fn settle(ctx: &egui::Context, app: &mut App) {
    for _ in 0..6 {
        frame(ctx, app, vec![], egui::Modifiers::NONE);
    }
}

const CONNECTOR_CHIP: &str = "button:Show only connectors and headers. Click again to clear.";

#[test]
fn a_newcomer_sees_the_samtec_series_at_once_and_with_connectors_on() -> Result<(), String> {
    let (ctx, mut app) = library_open();
    settle(&ctx, &mut app);
    assert!(
        paints_text_tall(&ctx, &mut app, "TSW series")?,
        "with no kind switch and no search the dock already lists the catalog series"
    );
    tap_id(&ctx, &mut app, CONNECTOR_CHIP)?;
    settle(&ctx, &mut app);
    assert!(
        !paints_text(&ctx, &mut app, "Samtec connector series")?
            && paints_text(&ctx, &mut app, "Samtec")?,
        "the maker is a field of each entry, with no heading"
    );
    for series in ["TSW series", "SSW series", "BTH series"] {
        assert!(
            paints_text(&ctx, &mut app, series)?,
            "the {series} row is listed from the catalog"
        );
    }
    assert!(
        paints_text(&ctx, &mut app, "1 to 80 positions")?,
        "the range of positions comes from the series table"
    );
    Ok(())
}

#[test]
fn a_newcomer_types_samtec_and_finds_the_series() -> Result<(), String> {
    let (ctx, mut app) = library_open();
    settle(&ctx, &mut app);
    type_into(&ctx, &mut app, "textinput:Keyword or part number", "samtec")?;
    settle(&ctx, &mut app);
    for series in ["TSW series", "SSW series", "BTH series"] {
        assert!(
            paints_text(&ctx, &mut app, series)?,
            "{series} matches the word samtec"
        );
    }
    Ok(())
}

#[test]
fn a_newcomer_who_turns_on_resistors_sees_no_connector_series() -> Result<(), String> {
    let (ctx, mut app) = library_open();
    settle(&ctx, &mut app);
    tap_id(
        &ctx,
        &mut app,
        "button:Show only resistors, capacitors, inductors, diodes and simil",
    )?;
    settle(&ctx, &mut app);
    assert!(
        !paints_text(&ctx, &mut app, "TSW series")?,
        "another kind switch keeps the connector series out"
    );
    Ok(())
}

/// Turn on Connectors, wait for the dock's read to finish so rows stop moving, then tap a series
/// row by its accessible name and check that it opens.
fn series_open(row_id: &str) -> Result<(egui::Context, App), String> {
    let (ctx, mut app) = library_open();
    settle(&ctx, &mut app);
    tap_id(&ctx, &mut app, CONNECTOR_CHIP)?;
    let steady = waits_until(&ctx, &mut app, |app| {
        app.dock.requests_sent > 0 && app.dock.applied == app.dock.requests_sent
    });
    assert!(steady, "the dock finished reading connectors");
    settle(&ctx, &mut app);
    tap_id(&ctx, &mut app, row_id)?;
    settle(&ctx, &mut app);
    assert!(
        app.dock.series.open_for_test().is_some(),
        "tapping {row_id} opens its choices"
    );
    Ok((ctx, app))
}

#[test]
fn a_newcomer_places_a_samtec_header_from_its_series_card() -> Result<(), String> {
    let (ctx, mut app) = series_open("button:TSW series, Samtec")?;
    assert!(
        paints_text(&ctx, &mut app, "Positions per row")?,
        "the series opens its choices"
    );
    tap_id(&ctx, &mut app, "button:# rows")?;
    tap_id(&ctx, &mut app, "button:More")?;
    settle(&ctx, &mut app);
    assert!(
        paints_text(&ctx, &mut app, "Makes TSW-005-07-G-D")?,
        "two rows of five make the part number the series table gives"
    );
    let before = app.project.components.len();
    tap_id_in_left_dock(
        &ctx,
        &mut app,
        "button:Place on schematic",
        "Place on schematic",
    )?;
    settle(&ctx, &mut app);
    assert_eq!(
        app.project.components.len(),
        before + 1,
        "one part is placed: {}",
        app.message
    );
    let placed = app.project.components.last().ok_or("a part was placed")?;
    assert_eq!(
        placed.value, "TSW-005-07-G-D",
        "the part carries the generated number"
    );
    assert!(
        app.project
            .library
            .footprints
            .iter()
            .any(|f| f.name.starts_with("TSW")),
        "its footprint joined the project library"
    );
    assert_eq!(
        app.project
            .library
            .footprints
            .iter()
            .find(|f| f.name.starts_with("TSW"))
            .map(|f| f.pads.len()),
        Some(10),
        "two rows of five make ten pads"
    );
    app.session
        .lock()
        .map_err(|_| "session is busy".to_owned())?
        .undo()
        .map_err(|e| e.to_string())?;
    app.refresh();
    assert_eq!(
        app.project.components.len(),
        before,
        "one undo takes the whole placement back"
    );
    assert!(
        !app.project
            .library
            .footprints
            .iter()
            .any(|f| f.name.starts_with("TSW")),
        "and the imported footprint goes with it"
    );
    Ok(())
}

#[test]
fn a_newcomer_picks_a_stack_height_for_a_board_to_board_series() -> Result<(), String> {
    let (ctx, mut app) = series_open("button:BTH series, Samtec")?;
    assert!(
        paints_text(&ctx, &mut app, "Stack height")?,
        "a board to board series asks for a stack code"
    );
    assert!(
        !paints_text(&ctx, &mut app, "Lead")?,
        "and not for a lead code, which that series does not have"
    );
    Ok(())
}

/// Search for the part in the search box, so its row is on screen, then open it.
/// `row_id` is the row's spoken name with each run of digits written as `#`.
fn builtin_part_open(
    main_tab: Tab,
    mpn: &str,
    row_id: &str,
) -> Result<(egui::Context, App), String> {
    let (ctx, mut app) = library_aside_sample(400.0, main_tab);
    settle(&ctx, &mut app);
    type_into(&ctx, &mut app, "textinput:Keyword or part number", mpn)?;
    let steady = waits_until(&ctx, &mut app, |app| {
        app.dock.requests_sent > 0 && app.dock.applied == app.dock.requests_sent
    });
    assert!(steady, "the dock finished searching for {mpn}");
    // The list draws only the rows in view, so the row can take a few frames to appear.
    let shown = (0..10).any(|_| controls_tall(&ctx, &mut app).iter().any(|c| c == row_id));
    assert!(shown, "the search lists {row_id}");
    tap_id(&ctx, &mut app, row_id)?;
    settle(&ctx, &mut app);
    assert!(
        app.dock.builtin_part.open_for_test().is_some(),
        "tapping {row_id} opens its package choices"
    );
    Ok((ctx, app))
}

/// How many project footprints carry `name` in their own name.
fn footprints_named(app: &App, name: &str) -> usize {
    app.project
        .library
        .footprints
        .iter()
        .filter(|f| f.name.contains(name))
        .count()
}

#[test]
fn a_newcomer_places_a_usb_type_c_connector_from_the_builtin_catalog() -> Result<(), String> {
    let (ctx, mut app) = builtin_part_open(Tab::Library, "USB4105", "button:USB#-GF-A, GCT")?;
    assert!(
        paints_text(&ctx, &mut app, "Package")?,
        "the connector opens its package choices"
    );
    let before = app.project.components.len();
    tap_builtin_place(&ctx, &mut app, "USB4105-GF-A")?;
    settle(&ctx, &mut app);
    assert_eq!(
        app.project.components.len(),
        before + 1,
        "one connector is placed: {}",
        app.message
    );
    let placed = app.project.components.last().ok_or("a part was placed")?;
    assert_eq!(
        placed.value, "USB4105-GF-A",
        "the part carries the maker part number"
    );
    assert!(
        app.project
            .library
            .footprints
            .iter()
            .any(|f| f.name.contains("USB4105")),
        "its footprint joined the project library"
    );
    Ok(())
}

#[test]
fn a_newcomer_places_the_usb_serial_bridges_from_their_cards() -> Result<(), String> {
    for (mpn, row_id, pads) in [
        (
            "CP2102N-A02-GQFN24",
            "button:CP#N-A#-GQFN#, Silicon Labs",
            25,
        ),
        ("FT232RL", "button:FT#RL, FTDI", 28),
        ("CH340G", "button:CH#G, WCH", 16),
    ] {
        let (ctx, mut app) = builtin_part_open(Tab::Library, mpn, row_id)?;
        let before = app.project.components.len();
        tap_builtin_place(&ctx, &mut app, mpn)?;
        settle(&ctx, &mut app);
        assert_eq!(
            app.project.components.len(),
            before + 1,
            "{mpn} is placed: {}",
            app.message
        );
        let placed = app.project.components.last().ok_or("a part was placed")?;
        assert_eq!(placed.value, mpn, "the part carries the maker part number");
        let joined: Vec<_> = app
            .project
            .library
            .footprints
            .iter()
            .filter(|f| f.name.contains(mpn))
            .collect();
        assert_eq!(
            joined.len(),
            1,
            "the footprint of {mpn} joined the project library"
        );
        assert_eq!(joined[0].pads.len(), pads, "{mpn} keeps every pad");
    }
    Ok(())
}

#[test]
fn a_newcomer_places_a_dual_op_amp_from_the_builtin_catalog() -> Result<(), String> {
    let (ctx, mut app) = builtin_part_open(Tab::Library, "LM358", "button:LM#, Texas Instruments")?;
    assert!(
        paints_text(&ctx, &mut app, "Package")?,
        "the op amp opens its package choices"
    );
    let before = app.project.components.len();
    tap_builtin_place(&ctx, &mut app, "LM358")?;
    settle(&ctx, &mut app);
    assert_eq!(
        app.project.components.len(),
        before + 1,
        "one part is placed: {}",
        app.message
    );
    let placed = app.project.components.last().ok_or("a part was placed")?;
    assert_eq!(
        placed.value, "LM358",
        "the part carries the maker part number"
    );
    assert!(
        app.project
            .library
            .footprints
            .iter()
            .any(|f| f.name.contains("LM358")),
        "its footprint joined the project library"
    );
    Ok(())
}

#[test]
fn a_newcomer_places_a_fixed_regulator_from_the_builtin_catalog() -> Result<(), String> {
    let (ctx, mut app) =
        builtin_part_open(Tab::Library, "LM7805", "button:LM#, Texas Instruments")?;
    assert!(
        paints_text(&ctx, &mut app, "Package")?,
        "the regulator opens its package choices"
    );
    let before = app.project.components.len();
    tap_builtin_place(&ctx, &mut app, "LM7805")?;
    settle(&ctx, &mut app);
    assert_eq!(
        app.project.components.len(),
        before + 1,
        "one part is placed: {}",
        app.message
    );
    let placed = app.project.components.last().ok_or("a part was placed")?;
    assert_eq!(
        placed.value, "LM7805",
        "the part carries the maker part number"
    );
    assert_eq!(
        footprints_named(&app, "LM7805"),
        1,
        "its footprint joined the project library"
    );
    Ok(())
}

#[test]
fn a_newcomer_places_an_attiny25_from_the_builtin_catalog() -> Result<(), String> {
    let (ctx, mut app) = builtin_part_open(
        Tab::Library,
        "ATtiny25",
        "button:ATtiny#, Microchip Technology",
    )?;
    assert!(
        paints_text(&ctx, &mut app, "ATtiny25 as PDIP-8")?,
        "the card starts on the first package"
    );
    let before = app.project.components.len();
    tap_builtin_place(&ctx, &mut app, "ATtiny25")?;
    settle(&ctx, &mut app);
    assert_eq!(
        app.project.components.len(),
        before + 1,
        "one part is placed: {}",
        app.message
    );
    let placed = app.project.components.last().ok_or("a part was placed")?;
    assert_eq!(placed.value, "ATtiny25", "the part carries the MPN");
    assert_eq!(
        footprints_named(&app, "ATtiny25_dip8"),
        1,
        "its footprint joined the project library"
    );
    Ok(())
}

#[test]
fn a_newcomer_places_an_attiny85_from_the_builtin_catalog() -> Result<(), String> {
    let (ctx, mut app) = builtin_part_open(
        Tab::Library,
        "ATtiny85",
        "button:ATtiny#, Microchip Technology",
    )?;
    assert!(
        paints_text(&ctx, &mut app, "ATtiny85 as PDIP-8")?,
        "the card starts on the first package"
    );
    tap_builtin_package(&ctx, &mut app, "ATtiny85", "SOIC-8 (208 mil)")?;
    settle(&ctx, &mut app);
    assert!(
        paints_text(&ctx, &mut app, "ATtiny85 as SOIC-8 (208 mil)")?,
        "choosing a package changes what will be placed"
    );
    let before = app.project.components.len();
    tap_builtin_place(&ctx, &mut app, "ATtiny85")?;
    settle(&ctx, &mut app);
    assert_eq!(
        app.project.components.len(),
        before + 1,
        "one part is placed: {}",
        app.message
    );
    let placed = app.project.components.last().ok_or("a part was placed")?;
    assert_eq!(placed.value, "ATtiny85", "the part carries the MPN");
    assert_eq!(
        footprints_named(&app, "ATtiny85_soic8_208"),
        1,
        "the footprint is the one for the chosen package"
    );
    Ok(())
}

#[test]
fn a_newcomer_places_esp32_c3_from_the_builtin_catalog() -> Result<(), String> {
    let (ctx, mut app) = builtin_part_open(Tab::Library, "ESP32-C3", "button:ESP#-C#, Espressif")?;
    let before = app.project.components.len();
    tap_builtin_place(&ctx, &mut app, "ESP32-C3")?;
    settle(&ctx, &mut app);
    assert_eq!(
        app.project.components.len(),
        before + 1,
        "ESP32-C3 is placed: {}",
        app.message
    );
    let placed = app.project.components.last().ok_or("a part was placed")?;
    assert_eq!(placed.value, "ESP32-C3", "the part carries the MPN");
    Ok(())
}

#[test]
fn a_newcomer_places_the_esp32_chips_and_the_module_from_their_cards() -> Result<(), String> {
    for (mpn, row_id, footprint, pads) in [
        ("ESP32", "button:ESP#, Espressif", "ESP32_qfn48_5mm", 49),
        (
            "ESP32-S3",
            "button:ESP#-S#, Espressif",
            "ESP32-S3_qfn56",
            57,
        ),
        (
            "ESP32-S3-WROOM-1",
            "button:ESP#-S#-WROOM-#, Espressif",
            "ESP32-S3-WROOM-1_module",
            41,
        ),
    ] {
        let (ctx, mut app) = builtin_part_open(Tab::Library, mpn, row_id)?;
        let before = app.project.components.len();
        tap_builtin_place(&ctx, &mut app, mpn)?;
        settle(&ctx, &mut app);
        assert_eq!(
            app.project.components.len(),
            before + 1,
            "{mpn} is placed: {}",
            app.message
        );
        let placed = app.project.components.last().ok_or("a part was placed")?;
        assert_eq!(placed.value, mpn, "the part carries the maker part number");
        let joined: Vec<_> = app
            .project
            .library
            .footprints
            .iter()
            .filter(|f| f.name.contains(footprint))
            .collect();
        assert_eq!(
            joined.len(),
            1,
            "the footprint of {mpn} joined the project library"
        );
        assert_eq!(
            joined[0].pads.len(),
            pads,
            "{mpn} keeps every pad, the ground pad under the body included"
        );
    }
    Ok(())
}

#[test]
fn a_newcomer_places_a_built_in_microcontroller_on_the_board() -> Result<(), String> {
    let (ctx, mut app) = builtin_part_open(
        Tab::Pcb,
        "ATmega328P",
        "button:ATmega#P, Microchip Technology",
    )?;
    let before = app.project.components.len();
    tap_builtin_place_board(&ctx, &mut app, "ATmega328P")?;
    settle(&ctx, &mut app);
    assert_eq!(
        app.project.components.len(),
        before + 1,
        "one part is placed: {}",
        app.message
    );
    assert_eq!(
        footprints_named(&app, "ATmega328P_dip28"),
        1,
        "the chosen footprint joined the project library"
    );
    Ok(())
}

#[test]
fn a_newcomer_places_an_atmega168pa_from_the_builtin_catalog() -> Result<(), String> {
    let (ctx, mut app) = builtin_part_open(
        Tab::Library,
        "ATmega168PA",
        "button:ATmega#PA, Microchip Technology",
    )?;
    let before = app.project.components.len();
    tap_builtin_place(&ctx, &mut app, "ATmega168PA")?;
    settle(&ctx, &mut app);
    assert_eq!(
        app.project.components.len(),
        before + 1,
        "one part is placed: {}",
        app.message
    );
    let placed = app.project.components.last().ok_or("a part was placed")?;
    assert_eq!(placed.value, "ATmega168PA", "the part carries the MPN");
    assert_eq!(
        footprints_named(&app, "ATmega168PA_dip28"),
        1,
        "its footprint joined the project library"
    );
    Ok(())
}

#[test]
fn a_newcomer_places_a_pic_microcontroller_from_the_builtin_catalog() -> Result<(), String> {
    let (ctx, mut app) =
        builtin_part_open(Tab::Library, "PIC16F628A", "button:PIC#F#A, Microchip")?;
    assert!(
        paints_text(&ctx, &mut app, "Package")?,
        "the microcontroller opens its package choices"
    );
    let before = app.project.components.len();
    tap_builtin_place(&ctx, &mut app, "PIC16F628A")?;
    settle(&ctx, &mut app);
    assert_eq!(
        app.project.components.len(),
        before + 1,
        "one part is placed: {}",
        app.message
    );
    let placed = app.project.components.last().ok_or("a part was placed")?;
    assert_eq!(
        placed.value, "PIC16F628A",
        "the part carries the maker part number"
    );
    assert_eq!(
        footprints_named(&app, "PIC16F628A"),
        1,
        "its footprint joined the project library"
    );
    Ok(())
}

#[test]
fn a_newcomer_places_the_other_built_in_parts_from_their_cards() -> Result<(), String> {
    for (mpn, row_id) in [
        ("AP2112K-3.3", "button:AP#K-#.#, Diodes Incorporated"),
        ("LM1117-3.3", "button:LM#-#.#, Texas Instruments"),
        ("PIC12F675", "button:PIC#F#, Microchip"),
    ] {
        let (ctx, mut app) = builtin_part_open(Tab::Library, mpn, row_id)?;
        let before = app.project.components.len();
        tap_builtin_place(&ctx, &mut app, mpn)?;
        settle(&ctx, &mut app);
        assert_eq!(
            app.project.components.len(),
            before + 1,
            "{mpn} is placed: {}",
            app.message
        );
        let placed = app.project.components.last().ok_or("a part was placed")?;
        assert_eq!(placed.value, mpn, "the part carries the maker part number");
    }
    Ok(())
}

#[test]
fn a_newcomer_still_finds_a_placed_chip_with_the_integrated_circuit_chip_on() -> Result<(), String>
{
    for (mpn, row_id, placed_card) in [
        (
            "PIC12F675",
            "button:PIC#F#, Microchip",
            "button:PIC#F#_dip#, From this project",
        ),
        (
            "PIC16F628A",
            "button:PIC#F#A, Microchip",
            "button:PIC#F#A_dip#, From this project",
        ),
        (
            "TL072",
            "button:TL#, Texas Instruments",
            "button:TL#_dip#, From this project",
        ),
    ] {
        let (ctx, mut app) = builtin_part_open(Tab::Library, mpn, row_id)?;
        tap_builtin_place(&ctx, &mut app, mpn)?;
        settle(&ctx, &mut app);
        // Hide the built in cards, so only the project's own copy can answer.
        tap_id(
            &ctx,
            &mut app,
            "button:Show or hide the common parts that ship with the app.",
        )?;
        tap_id(
            &ctx,
            &mut app,
            "button:Show only integrated circuits and transistors. Click again t",
        )?;
        settle(&ctx, &mut app);
        let shown = (0..10).any(|_| {
            controls_tall(&ctx, &mut app)
                .iter()
                .any(|c| c == placed_card)
        });
        assert!(
            shown,
            "{mpn} stays in the project list under the IC chip: {:?}",
            controls_tall(&ctx, &mut app)
        );
    }
    Ok(())
}

fn set_on_design(app: &App, symbol_name: &str) -> usize {
    app.project
        .components
        .iter()
        .filter(|c| {
            c.library_symbol
                .as_ref()
                .is_some_and(|s| s.definition.name == symbol_name)
        })
        .count()
}

fn shape_in_rect(shape: &egui::Shape, rect: Rect) -> bool {
    match shape {
        egui::Shape::Vec(inner) => inner.iter().any(|s| shape_in_rect(s, rect)),
        egui::Shape::Path(path) => path.points.iter().any(|p| rect.contains(*p)),
        egui::Shape::LineSegment { points, .. } => {
            rect.contains(points[0]) || rect.contains(points[1])
        }
        egui::Shape::Mesh(mesh) => mesh.vertices.iter().any(|v| rect.contains(v.pos)),
        _ => false,
    }
}

fn card_thumb_rect(ctx: &egui::Context, app: &App, needle: &str) -> Result<Rect, String> {
    let control = audit::controls(ctx, app)
        .into_iter()
        .find(|c| {
            c.id.as_deref()
                .is_some_and(|id| id.contains(needle) && id.starts_with("button:"))
        })
        .ok_or_else(|| format!("no library card matching {needle:?}"))?;
    Ok(Rect::from_min_size(
        control.rect.min,
        egui::Vec2::splat(crate::library_dock::THUMB),
    ))
}

fn paints_geometry_in_thumb(
    ctx: &egui::Context,
    app: &mut App,
    needle: &str,
) -> Result<bool, String> {
    let thumb = card_thumb_rect(ctx, app, needle)?;
    let out = frame(ctx, app, vec![], egui::Modifiers::NONE);
    Ok(out
        .shapes
        .iter()
        .any(|clipped| shape_in_rect(&clipped.shape, thumb)))
}

#[test]
fn a_newcomer_sees_how_often_a_part_is_already_on_the_design() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.region().left_tab = "library".to_owned();
    app.tool_call("sample_design", json!({}));
    app.tool_call(
        "library.symbol.upsert",
        json!({"definition": {
            "name": "UseCount",
            "reference": "R",
            "value": "1k",
            "description": "A deliberately long project part description so the library card wraps this text to two lines before the used count line",
            "keywords": "",
            "footprint": "Resistor_SMD:R_0805_2012Metric",
            "set": "",
            "pins": [{"number": "1", "name": "", "position": {"x": -5.0, "y": 0.0},
                "angle": 0.0, "length": 2.5, "electrical_type": "passive",
                "unit": 1, "body_style": 0},
                {"number": "2", "name": "", "position": {"x": 5.0, "y": 0.0},
                "angle": 0.0, "length": 2.5, "electrical_type": "passive",
                "unit": 1, "body_style": 0}],
            "graphics": [],
            "extends": null,
            "raw_source": "",
            "unsupported": []
        }}),
    );
    let ctx = library_tab_ctx();
    app.change_tab(Tab::Schematic);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let at = app.schematic.center;
    for dy in [0.0_f64, 18.0] {
        app.run(
            "part.place",
            json!({
                "target": "schematic",
                "position": {"x": at.x, "y": at.y + dy},
                "name": "UseCount"
            }),
        );
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert_eq!(set_on_design(&app, "UseCount"), 2);
    set_library_aside_width(&ctx, 240.0);
    for _ in 0..5 {
        frame_at(
            &ctx,
            &mut app,
            egui::vec2(1200.0, 640.0),
            vec![],
            egui::Modifiers::NONE,
        );
    }
    assert!(
        painted_text_at(&ctx, &mut app, "Used 2")?.is_some(),
        "the used count is its own text at the narrow library width even when the footprint name is long"
    );
    Ok(())
}

#[test]
fn a_newcomer_narrows_project_parts_with_a_keyword_chip() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.region().left_tab = "library".to_owned();
    app.tool_call("sample_design", json!({}));
    for (name, keywords) in [
        ("AlphaTag", "alpha_only shared"),
        ("BetaTag", "beta_only shared"),
    ] {
        app.tool_call(
            "library.symbol.upsert",
            json!({"definition": {
                "name": name,
                "reference": "R",
                "value": "",
                "description": name,
                "keywords": keywords,
                "footprint": "",
                "set": "",
                "pins": [{"number": "1", "name": "", "position": {"x": -5.0, "y": 0.0},
                    "angle": 0.0, "length": 2.5, "electrical_type": "passive",
                    "unit": 1, "body_style": 0}],
                "graphics": [],
                "extends": null,
                "raw_source": "",
                "unsupported": []
            }}),
        );
    }
    let ctx = library_tab_ctx();
    app.change_tab(Tab::Schematic);
    settle(&ctx, &mut app);
    assert!(
        paints_text(&ctx, &mut app, "AlphaTag")? && paints_text(&ctx, &mut app, "BetaTag")?,
        "both tagged parts start in the list"
    );
    authoring::tests::tap(&ctx, &mut app, "alpha_only")?;
    settle(&ctx, &mut app);
    assert!(
        paints_text(&ctx, &mut app, "AlphaTag")? && !paints_text(&ctx, &mut app, "BetaTag")?,
        "the alpha chip keeps only the matching card"
    );
    authoring::tests::tap(&ctx, &mut app, "alpha_only")?;
    settle(&ctx, &mut app);
    assert!(
        paints_text(&ctx, &mut app, "AlphaTag")? && paints_text(&ctx, &mut app, "BetaTag")?,
        "tapping the chip again brings every project part back"
    );
    Ok(())
}

#[test]
fn a_newcomer_sees_geometry_in_a_project_part_thumbnail() -> Result<(), String> {
    use pcbcraft_geom::Point;
    use pcbcraft_library::{
        FootprintDefinition, FootprintPad, Graphic, SymbolDefinition, SymbolPin, UnitGraphic,
    };
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.region().left_tab = "library".to_owned();
    app.tool_call("sample_design", json!({}));
    let symbol = SymbolDefinition {
        name: "ThumbDraw".into(),
        reference: "U".into(),
        value: String::new(),
        description: "drawn".into(),
        keywords: String::new(),
        footprint: "ThumbDraw_fp".into(),
        set: String::new(),
        pins: vec![SymbolPin {
            number: "1".into(),
            name: String::new(),
            position: Point::new(-5.0, 0.0),
            angle: 0.0,
            length: 2.5,
            electrical_type: "passive".into(),
            unit: 1,
            body_style: 0,
            graphical_style: "line".into(),
            visible: true,
        }],
        graphics: vec![UnitGraphic {
            unit: 1,
            body_style: 0,
            primitive: Graphic::Line {
                start: Point::new(-4.0, 0.0),
                end: Point::new(4.0, 0.0),
                width: 0.3,
                layer: "symbol".into(),
            },
        }],
        extends: None,
        raw_source: String::new(),
        unsupported: vec![],
        retained: vec![],
    };
    let footprint = FootprintDefinition {
        name: "ThumbDraw_fp".into(),
        description: String::new(),
        keywords: String::new(),
        pads: vec![FootprintPad {
            number: "1".into(),
            pad_type: "smd".into(),
            shape: "rect".into(),
            position: Point::new(0.0, 0.0),
            rotation: 0.0,
            size: Point::new(1.0, 1.0),
            layers: vec!["F.Cu".into()],
            drill: None,
            roundrect_ratio: None,
            chamfer: None,
            polygon: vec![],
            raw_source: String::new(),
        }],
        graphics: vec![Graphic::Rectangle {
            start: Point::new(-2.0, -1.5),
            end: Point::new(2.0, 1.5),
            width: 0.12,
            fill: String::new(),
            layer: "F.SilkS".into(),
        }],
        model: None,
        rules: None,
        box_body: None,
        source: None,
        raw_source: String::new(),
        unsupported: vec![],
        retained: vec![],
    };
    app.tool_call("library.footprint.upsert", json!({"definition": footprint}));
    app.tool_call("library.symbol.upsert", json!({"definition": symbol}));
    let ctx = library_tab_ctx();
    app.change_tab(Tab::Library);
    set_library_aside_width(&ctx, 400.0);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    settle(&ctx, &mut app);
    assert!(
        paints_geometry_in_thumb(&ctx, &mut app, "ThumbDraw")?,
        "the symbol view paints real geometry inside the card thumbnail"
    );
    tap_library_view(&ctx, &mut app, 1)?;
    settle(&ctx, &mut app);
    assert!(
        paints_geometry_in_thumb(&ctx, &mut app, "ThumbDraw")?,
        "the footprint view paints the package inside the card thumbnail"
    );
    Ok(())
}

#[test]
fn a_newcomer_opens_the_socket_strip_series_and_chooses_a_lead_code() -> Result<(), String> {
    let (ctx, mut app) = series_open("button:SSW series, Samtec")?;
    assert!(
        paints_text(&ctx, &mut app, "Lead")?,
        "a socket strip series asks for a lead code"
    );
    tap_id(&ctx, &mut app, "button:More")?;
    settle(&ctx, &mut app);
    assert!(
        paints_text(&ctx, &mut app, "Makes SSW-005-07-G-S")?,
        "one more position than the starting four makes the part number the series table gives"
    );
    Ok(())
}

fn show_passive_generators(ctx: &egui::Context, app: &mut App) -> Result<(), String> {
    let chip = format!("button:{}", audit::fold_label(PASSIVE_CHIP_LABEL));
    tap_id(ctx, app, &chip)?;
    let steady = waits_until(ctx, app, |app| {
        app.dock.requests_sent > 0 && app.dock.applied == app.dock.requests_sent
    });
    assert!(steady, "the dock finished reading passive parts");
    settle(ctx, app);
    Ok(())
}

fn focus_gate_control(ctx: &egui::Context, app: &mut App, id: &str) -> Result<(), String> {
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    let widget = audit::controls(ctx, app)
        .into_iter()
        .find(|c| c.enabled && c.id.as_deref() == Some(id))
        .ok_or_else(|| format!("{id} is not on screen, or is switched off"))?
        .widget;
    ctx.memory_mut(|m| m.request_focus(widget));
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    Ok(())
}

fn resistor_generator_star_while_hovering(
    ctx: &egui::Context,
    app: &mut App,
) -> Result<Rect, String> {
    let row = card_row_rect(ctx, app, "Resistor generator")?;
    hover_at(ctx, app, row.center());
    settle(ctx, app);
    library_card_icon_rect(app, "star", RESISTOR_GENERATOR_KEY)
}

/// Matches the star affordance in `star_button` on a generator or series row card.
fn generator_row_star_rect(row: Rect) -> Rect {
    Rect::from_min_size(
        egui::pos2(row.right() - 12.0 - 26.0, row.top() + 4.0),
        egui::Vec2::splat(26.0),
    )
}

/// Press on `press_at`, drag while held, and release on `release_at`.
fn press_drag_release(
    ctx: &egui::Context,
    app: &mut App,
    press_at: egui::Pos2,
    release_at: egui::Pos2,
) {
    frame(
        ctx,
        app,
        vec![egui::Event::PointerMoved(press_at)],
        egui::Modifiers::NONE,
    );
    frame(
        ctx,
        app,
        vec![
            egui::Event::PointerMoved(press_at),
            egui::Event::PointerButton {
                pos: press_at,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ],
        egui::Modifiers::NONE,
    );
    frame(
        ctx,
        app,
        vec![egui::Event::PointerMoved(release_at)],
        egui::Modifiers::NONE,
    );
    frame(
        ctx,
        app,
        vec![
            egui::Event::PointerMoved(release_at),
            egui::Event::PointerButton {
                pos: release_at,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ],
        egui::Modifiers::NONE,
    );
    frame(ctx, app, vec![], egui::Modifiers::NONE);
}

#[test]
fn a_newcomer_toggles_a_generator_row_with_enter_while_the_pointer_hovers_its_star()
-> Result<(), String> {
    let (ctx, mut app) = library_open();
    show_passive_generators(&ctx, &mut app)?;
    tap_id(&ctx, &mut app, "button:Resistor generator")?;
    settle(&ctx, &mut app);
    assert!(
        app.dock.passive.is_open(PassiveKind::Resistor),
        "the row opens from a first click"
    );
    let star = resistor_generator_star_while_hovering(&ctx, &mut app)?;
    hover_at(&ctx, &mut app, star.center());
    focus_gate_control(&ctx, &mut app, "button:Resistor generator")?;
    key(&ctx, &mut app, egui::Key::Enter);
    settle(&ctx, &mut app);
    assert!(
        !app.dock.passive.is_open(PassiveKind::Resistor),
        "Enter closes the row even when the pointer rests on the star"
    );
    key(&ctx, &mut app, egui::Key::Enter);
    settle(&ctx, &mut app);
    assert!(
        app.dock.passive.is_open(PassiveKind::Resistor),
        "Enter opens the row again with the pointer still on the star"
    );
    Ok(())
}

#[test]
fn a_newcomer_toggles_a_generator_row_with_space_while_the_pointer_hovers_its_star()
-> Result<(), String> {
    let (ctx, mut app) = library_open();
    show_passive_generators(&ctx, &mut app)?;
    tap_id(&ctx, &mut app, "button:Resistor generator")?;
    settle(&ctx, &mut app);
    let star = resistor_generator_star_while_hovering(&ctx, &mut app)?;
    hover_at(&ctx, &mut app, star.center());
    focus_gate_control(&ctx, &mut app, "button:Resistor generator")?;
    key(&ctx, &mut app, egui::Key::Space);
    settle(&ctx, &mut app);
    assert!(
        !app.dock.passive.is_open(PassiveKind::Resistor),
        "Space closes the row even when the pointer rests on the star"
    );
    key(&ctx, &mut app, egui::Key::Space);
    settle(&ctx, &mut app);
    assert!(
        app.dock.passive.is_open(PassiveKind::Resistor),
        "Space opens the row again with the pointer still on the star"
    );
    Ok(())
}

#[test]
fn a_newcomer_starring_a_generator_row_does_not_open_its_form() -> Result<(), String> {
    let (ctx, mut app) = library_open();
    show_passive_generators(&ctx, &mut app)?;
    assert!(
        !app.dock.passive.is_open(PassiveKind::Resistor),
        "the resistor generator starts closed"
    );
    let row = card_row_rect(&ctx, &app, "Resistor generator")?;
    let star_rect = generator_row_star_rect(row);
    let press_on_row = egui::pos2(row.min.x + 20.0, row.center().y);
    press_drag_release(&ctx, &mut app, press_on_row, star_rect.center());
    settle(&ctx, &mut app);
    assert!(
        !app.dock.passive.is_open(PassiveKind::Resistor),
        "a pointer release over the star must not open the generator form when the row owned the press"
    );
    let star = resistor_generator_star_while_hovering(&ctx, &mut app)?;
    let starred_before = app
        .preferences
        .library_favourites
        .contains(&RESISTOR_GENERATOR_KEY.to_owned());
    tap_at(&ctx, &mut app, star.center())?;
    settle(&ctx, &mut app);
    let starred_after = app
        .preferences
        .library_favourites
        .contains(&RESISTOR_GENERATOR_KEY.to_owned());
    assert_ne!(
        starred_before, starred_after,
        "a click on the star only changes favourite"
    );
    assert!(
        !app.dock.passive.is_open(PassiveKind::Resistor),
        "a click on the star does not open the generator form"
    );
    Ok(())
}
