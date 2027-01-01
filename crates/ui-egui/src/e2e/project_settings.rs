//! Stories for File > Project settings: one story per tab, each opening the tab by its
//! label like a first-time user.
//!
//! Context: issue #775 (fork #617). The dialog is `crates/ui-egui/src/project_settings/`.
//! Every story edits through the real controls and then reads the project, so the typed
//! engine commands, the undo step and the re-run checks are all in the path.
use super::super::bottom_sheet::SeverityFilter;
use super::super::*;
use super::support::*;

/// The sample board on the Layout tab, a few frames drawn.
fn board() -> (egui::Context, App) {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.change_tab(Tab::Pcb);
    app.needs_fit = true;
    let ctx = egui::Context::default();
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    (ctx, app)
}

/// File > Project settings…, then the tab named `tab` unless it is the first one.
fn open_tab(ctx: &egui::Context, app: &mut App, tab: &str) -> Result<(), String> {
    authoring::tests::tap(ctx, app, "File")?;
    authoring::tests::tap(ctx, app, "Project settings…")?;
    for _ in 0..3 {
        frame(ctx, app, vec![], egui::Modifiers::NONE);
    }
    if tab != "Board" {
        tap_id(ctx, app, &format!("tab:{tab}"))?;
    }
    Ok(())
}

/// Press a button of the dialog by its label.
fn press(ctx: &egui::Context, app: &mut App, label: &str) -> Result<(), String> {
    tap_id(ctx, app, &format!("button:{label}"))
}

/// A key going down and up, as a hand does.
fn press_key(ctx: &egui::Context, app: &mut App, key: egui::Key) {
    for pressed in [true, false] {
        frame(
            ctx,
            app,
            vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            egui::Modifiers::NONE,
        );
    }
}

/// Open a dropdown of the dialog and pick one entry by its words.
fn pick(ctx: &egui::Context, app: &mut App, dropdown: &str, entry: &str) -> Result<(), String> {
    tap_id(ctx, app, &format!("combobox:{dropdown}"))?;
    for _ in 0..3 {
        frame(ctx, app, vec![], egui::Modifiers::NONE);
    }
    let found = ["button", "radiobutton", "menuitem", "selectable"]
        .iter()
        .any(|role| tap_id(ctx, app, &format!("{role}:{entry}")).is_ok());
    if found {
        return Ok(());
    }
    authoring::tests::tap(ctx, app, entry)
}

/// Place two LM358 parts on a net named FIGHT, ready to connect pin 1 of each.
fn place_two_lm358_on_fight_net(app: &mut App) -> Result<(u64, u64, u64), String> {
    let sym = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../library/tests/fixtures/lm358.kicad_sym");
    let sym = sym.to_string_lossy();
    app.run("net.create", json!({"name": "FIGHT"}));
    if app.message.contains("refused") {
        return Err(format!("the net was refused: {}", app.message));
    }
    let net = app
        .project
        .nets
        .iter()
        .find(|n| n.name == "FIGHT")
        .map(|n| n.id)
        .ok_or("the net exists on the project")?;
    for (reference, x) in [("U1", 0.0), ("U2", 20.0)] {
        app.run(
            "component.place_library",
            json!({
                "path": sym,
                "symbol": "LM358",
                "reference": reference,
                "position": {"x": x, "y": 0.0}
            }),
        );
        if app.message.contains("refused") {
            return Err(format!("{reference} was refused: {}", app.message));
        }
    }
    let u1 = app
        .project
        .components
        .iter()
        .find(|c| c.reference == "U1")
        .map(|c| c.id)
        .ok_or("U1 is on the sheet")?;
    let u2 = app
        .project
        .components
        .iter()
        .find(|c| c.reference == "U2")
        .map(|c| c.id)
        .ok_or("U2 is on the sheet")?;
    Ok((net, u1, u2))
}

/// Tie both parts' output pins to the fight net and refresh checks.
fn connect_lm358_outputs_on_fight(app: &mut App, net: u64, u1: u64, u2: u64) -> Result<(), String> {
    app.run(
        "net.connect",
        json!({"net": net, "pins": [{"component": u1, "pin": "1"}, {"component": u2, "pin": "1"}]}),
    );
    if app.message.contains("refused") {
        return Err(format!("the connect was refused: {}", app.message));
    }
    app.refresh();
    Ok(())
}

/// Two output pins on one net: place LM358 op-amps from the test library and connect
/// pin 1 of each on a shared net (outputs on that symbol).
fn two_outputs_on_one_net(app: &mut App) -> Result<(u64, u64), String> {
    let (net, u1, u2) = place_two_lm358_on_fight_net(app)?;
    connect_lm358_outputs_on_fight(app, net, u1, u2)?;
    Ok((u1, u2))
}

fn pin_conflict_message(app: &App) -> Result<String, String> {
    app.checks
        .get("erc")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .find(|f| f.get("code").and_then(serde_json::Value::as_str) == Some("pin_conflict"))
        .and_then(|f| f.get("message"))
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| format!("a pin conflict is listed: {:?}", app.checks))
}

/// Undo the last engine edit, as Edit > Undo does.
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
fn a_newcomer_finds_project_settings_in_the_file_menu() -> Result<(), String> {
    let (ctx, mut app) = board();
    open_tab(&ctx, &mut app, "Board")?;
    for words in [
        "Project settings",
        "Board",
        "Design rules",
        "Net classes",
        "Electrical rules",
        "Machines",
        "Title block",
        "Applies to this project and is saved with it.",
    ] {
        assert!(
            paints_text(&ctx, &mut app, words)?,
            "the dialog shows {words}"
        );
    }
    Ok(())
}

/// Every control on screen, by its stable name.
fn control_names(ctx: &egui::Context, app: &App) -> Vec<String> {
    super::audit::controls(ctx, app)
        .into_iter()
        .filter_map(|c| c.id)
        .collect()
}

/// An empty project on the Layout tab with an L shaped outline of six corners.
fn l_board() -> Result<(egui::Context, App), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.change_tab(Tab::Pcb);
    let ctx = egui::Context::default();
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    app.run(
        "board.set_shape",
        json!({"kind": "l_shape", "width": 50.0, "height": 30.0,
            "notch_width": 20.0, "notch_height": 10.0}),
    );
    if app.project.board.outline.as_ref().map(Vec::len) != Some(6) {
        return Err(format!("the L shape was refused: {}", app.message));
    }
    Ok((ctx, app))
}

#[test]
fn the_board_tab_has_no_width_height_or_board_size_control() -> Result<(), String> {
    let (ctx, mut app) = board();
    open_tab(&ctx, &mut app, "Board")?;
    let names = control_names(&ctx, &app);
    for old in ["Width", "Height", "Board size", "Corner size"] {
        assert!(
            !names.iter().any(|n| n.contains(&format!(":{old}"))),
            "the Board tab still has a control named {old}: {names:?}"
        );
    }
    for words in ["Board shape", "Shape of each layer", "Reaches", "Outline"] {
        assert!(paints_text(&ctx, &mut app, words)?, "the tab shows {words}");
    }
    Ok(())
}

#[test]
fn the_shape_card_counts_the_corners_of_an_l_shaped_board() -> Result<(), String> {
    let (ctx, mut app) = l_board()?;
    open_tab(&ctx, &mut app, "Board")?;
    assert!(
        paints_text(&ctx, &mut app, "Free-form")?,
        "an L shape is free-form"
    );
    assert!(
        painted_text_at(&ctx, &mut app, "6")?.is_some(),
        "the Corners row says 6"
    );
    assert!(
        paints_text(&ctx, &mut app, "50.0 × 30.0 mm")?,
        "Reaches is the box around the L"
    );
    Ok(())
}

#[test]
fn reaches_is_read_only() -> Result<(), String> {
    let (ctx, mut app) = board();
    open_tab(&ctx, &mut app, "Board")?;
    let names = control_names(&ctx, &app);
    assert!(
        !names
            .iter()
            .any(|n| n.starts_with("spinbutton:") && n.to_lowercase().contains("reach")),
        "Reaches has no number box: {names:?}"
    );
    let rects = interactive_rects(&ctx, &mut app);
    assert!(
        !rects
            .iter()
            .any(|(n, _)| n.to_lowercase().contains("reach")),
        "Reaches is not a control: {rects:?}"
    );
    Ok(())
}

#[test]
fn a_newcomer_starts_from_a_rectangle_and_one_undo_brings_the_shape_back() -> Result<(), String> {
    let (ctx, mut app) = l_board()?;
    let l_points = app.project.board.outline.clone();
    open_tab(&ctx, &mut app, "Board")?;
    press(&ctx, &mut app, "Start from a rectangle")?;
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        app.project_settings.rectangle_open(),
        "the small window opened"
    );
    type_into(&ctx, &mut app, "spinbutton:Rectangle width", "77")?;
    type_into(&ctx, &mut app, "spinbutton:Rectangle height", "44")?;
    assert_eq!(
        app.project.board.outline.as_ref().map(Vec::len),
        Some(6),
        "typing alone changes nothing"
    );
    let revision = app.revision;
    press(&ctx, &mut app, "Replace the shape")?;
    assert_eq!(app.project.board.width, 77.0, "width: {}", app.message);
    assert_eq!(app.project.board.height, 44.0, "height: {}", app.message);
    assert_eq!(
        app.project.board.outline.as_ref().map(Vec::len),
        Some(4),
        "the shape has four corners"
    );
    assert_eq!(app.revision, revision + 1, "one command");
    assert!(
        paints_text(&ctx, &mut app, "Rectangle, 4 corners")?,
        "the outline is named a rectangle"
    );
    undo(&mut app)?;
    assert_eq!(
        app.project.board.outline, l_points,
        "one Undo puts the L shape back"
    );
    Ok(())
}

#[test]
fn cancelling_the_rectangle_window_leaves_the_shape_alone() -> Result<(), String> {
    let (ctx, mut app) = l_board()?;
    let before = app.project.board.outline.clone();
    open_tab(&ctx, &mut app, "Board")?;
    press(&ctx, &mut app, "Start from a rectangle")?;
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    press(&ctx, &mut app, "Keep the shape")?;
    assert!(
        !app.project_settings.rectangle_open(),
        "the small window closed"
    );
    assert!(app.project_settings.open, "Project settings stays open");
    assert_eq!(app.project.board.outline, before, "the shape is unchanged");
    Ok(())
}

#[test]
fn edit_in_layout_goes_to_the_layout_tab() -> Result<(), String> {
    let (ctx, mut app) = board();
    app.change_tab(Tab::Schematic);
    open_tab(&ctx, &mut app, "Board")?;
    press(&ctx, &mut app, "Edit in Layout")?;
    assert!(!app.project_settings.open, "the dialog closed");
    assert!(matches!(app.tab, Tab::Pcb), "Layout is showing");
    Ok(())
}

#[test]
fn replace_from_svg_or_dxf_opens_the_import_window_on_a_drawing() -> Result<(), String> {
    let (ctx, mut app) = board();
    open_tab(&ctx, &mut app, "Board")?;
    press(&ctx, &mut app, "Replace from SVG or DXF")?;
    assert!(app.edit.dialog.open, "the import window opened");
    assert_eq!(app.edit.dialog.format, "svg_drawing");
    Ok(())
}

#[test]
fn the_layer_table_lists_copper_layers_that_follow_the_board() -> Result<(), String> {
    let (ctx, mut app) = board();
    open_tab(&ctx, &mut app, "Board")?;
    for words in ["Top copper", "Bottom copper", "Follows the board"] {
        assert!(
            paints_text(&ctx, &mut app, words)?,
            "the table shows {words}"
        );
    }
    Ok(())
}

#[test]
fn a_newcomer_builds_a_four_layer_stackup() -> Result<(), String> {
    let (ctx, mut app) = board();
    open_tab(&ctx, &mut app, "Board")?;
    pick(&ctx, &mut app, "Start from", "Four layers")?;
    let copper = |app: &App| {
        app.project
            .board
            .layer_records
            .iter()
            .filter(|r| r.kind == "copper")
            .count()
    };
    assert_eq!(copper(&app), 4, "four copper layers: {}", app.message);
    type_into(&ctx, &mut app, "spinbutton:Core Thickness", "0.7")?;
    let core = app
        .project
        .board
        .layer_records
        .iter()
        .find(|r| r.name == "Core")
        .ok_or("the core row")?;
    assert_eq!(
        core.thickness, 0.7,
        "the core thickness took: {}",
        app.message
    );
    press(&ctx, &mut app, "Remove inner pair")?;
    assert_eq!(copper(&app), 2, "the inner pair is gone: {}", app.message);
    press(&ctx, &mut app, "Add inner pair")?;
    assert_eq!(copper(&app), 4, "the inner pair is back: {}", app.message);
    Ok(())
}

#[test]
fn a_newcomer_picks_a_fab_preset_and_changes_one_limit() -> Result<(), String> {
    let (ctx, mut app) = board();
    open_tab(&ctx, &mut app, "Design rules")?;
    let preset = pcbcraft_doc::fab_preset_list()
        .first()
        .copied()
        .ok_or("no presets")?;
    pick(&ctx, &mut app, "Board maker", preset)?;
    let rules = app
        .project
        .board
        .rules
        .clone()
        .ok_or("the preset wrote no rules")?;
    assert_eq!(
        rules.preset.as_deref(),
        Some(preset),
        "the preset is recorded"
    );
    assert!(
        paints_text(&ctx, &mut app, &format!("preset {preset}"))?,
        "each number says it came from the preset"
    );
    type_into(&ctx, &mut app, "spinbutton:Narrowest track", "0.31")?;
    let rules = app.project.board.rules.clone().ok_or("rules")?;
    assert_eq!(
        rules.min_track,
        Some(0.31),
        "the hand edit is stored: {}",
        app.message
    );
    assert!(
        paints_text(&ctx, &mut app, "set by you")?,
        "an edited number says set by you"
    );
    undo(&mut app)?;
    let rules = app.project.board.rules.clone().ok_or("rules")?;
    assert_ne!(rules.min_track, Some(0.31), "one Undo puts the number back");
    Ok(())
}

#[test]
fn a_newcomer_raises_the_clearance_and_the_checks_run_again() -> Result<(), String> {
    let (ctx, mut app) = board();
    let before = app.checks.clone();
    let revision = app.revision;
    open_tab(&ctx, &mut app, "Design rules")?;
    type_into(&ctx, &mut app, "spinbutton:Clearance", "9")?;
    assert_eq!(
        app.project.board.clearance,
        9.0,
        "clearance stored: {} {:?} open={}",
        app.message,
        app.project_settings_error(),
        app.project_settings.open
    );
    assert!(app.revision > revision, "the edit is a committed command");
    app.finish_board_check();
    assert_ne!(app.checks, before, "the checks were run on the new rule");
    Ok(())
}

#[test]
fn a_newcomer_makes_a_net_class_and_puts_a_net_in_it() -> Result<(), String> {
    let (ctx, mut app) = board();
    open_tab(&ctx, &mut app, "Net classes")?;
    press(&ctx, &mut app, "New class")?;
    assert_eq!(
        app.project.net_classes.len(),
        1,
        "a class was added: {}",
        app.message
    );
    type_into(&ctx, &mut app, "spinbutton:Clearance", "0.45")?;
    assert_eq!(
        app.project.net_classes[0].clearance, 0.45,
        "class clearance: {}",
        app.message
    );
    press(&ctx, &mut app, "Add net")?;
    assert_eq!(
        app.project.net_classes[0].nets.len(),
        1,
        "a net joined: {}",
        app.message
    );
    assert!(
        paints_text(&ctx, &mut app, "Nets: 1")?,
        "the class card counts its nets"
    );
    Ok(())
}

#[test]
fn a_newcomer_sees_two_outputs_fighting() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared.clone(), Preferences::default(), None, None);
    app.refresh();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let (net, u1, u2) = place_two_lm358_on_fight_net(&mut app)?;
    app.refresh();
    let before = app.findings().counts().errors;
    connect_lm358_outputs_on_fight(&mut app, net, u1, u2)?;
    let set = app.findings();
    let errors = set.counts().errors;
    assert_eq!(
        errors,
        before + 1,
        "connecting the two output pins adds one error (before {before}, after {errors})"
    );
    let conflict = set
        .visible(SeverityFilter::All)
        .find(|row| row.code == "pin_conflict")
        .ok_or_else(|| format!("a pin conflict row is listed: {:?}", app.checks))?;
    assert_eq!(
        conflict.loudness,
        finding_set::Loudness::Error,
        "the pin conflict counts as an error, not a warning"
    );
    let strip = app.catalog.plural("board.footer.errors", errors as u64);
    assert!(
        paints_text(&ctx, &mut app, &strip)?,
        "the status strip says {strip}"
    );
    let message = pin_conflict_message(&app)?;
    assert!(
        message.contains("U1 pin 1") && message.contains("U2 pin 1"),
        "the finding names both pins: {message}"
    );
    authoring::tests::open_page(&ctx, &mut app, "Checks")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text(&ctx, &mut app, &message)?,
        "the findings list shows the pin conflict"
    );
    Ok(())
}

#[test]
fn a_newcomer_lets_two_outputs_share_a_net() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared.clone(), Preferences::default(), None, None);
    app.refresh();
    two_outputs_on_one_net(&mut app)?;
    pin_conflict_message(&app)?;
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    open_tab(&ctx, &mut app, "Electrical rules")?;
    tap_id(&ctx, &mut app, "button:Output with Output: Error")?;
    assert_eq!(
        app.project.pin_matrix_level("output", "output"),
        "ok",
        "the output pair is set to OK: {} {:?}",
        app.message,
        app.project.pin_matrix
    );
    assert!(
        paints_text(&ctx, &mut app, "OK *")?,
        "a changed cell carries a star"
    );
    app.refresh();
    assert!(
        app.findings()
            .visible(SeverityFilter::All)
            .all(|row| row.code != "pin_conflict"),
        "the output conflict finding is gone"
    );
    press(&ctx, &mut app, "Reset to default")?;
    app.refresh();
    assert!(
        app.project.pin_matrix.is_empty(),
        "the grid is back to the built-in table"
    );
    let back = pin_conflict_message(&app)?;
    assert!(
        back.contains("U1 pin 1") && back.contains("U2 pin 1"),
        "reset brings the finding back: {back}"
    );
    let _tall = TallScope::enter();
    const DIALOG: &str = "project-settings";
    let column = leftmost_painted_text_center_in_dialog(&ctx, &mut app, "Out", DIALOG)?
        .ok_or("the output column header is on screen")?;
    assert!(
        paints_while_hovering(&ctx, &mut app, column, "fight each other")?,
        "hovering the column header explains the pin type"
    );
    let dialog = dialog_area_rect(&ctx, DIALOG)
        .ok_or("the project settings dialog is open for the pin matrix")?;
    let row = leftmost_painted_text_center_filtered(&ctx, &mut app, "Output", |c| {
        dialog.contains(c) && c.x < column.x - 4.0
    })?
    .ok_or("the output row header is on screen")?;
    assert!(
        paints_while_hovering(&ctx, &mut app, row, "drives a signal")?,
        "hovering the row header explains the pin type"
    );
    Ok(())
}

#[test]
fn a_newcomer_adds_a_machine_to_the_project() -> Result<(), String> {
    let (ctx, mut app) = board();
    open_tab(&ctx, &mut app, "Machines")?;
    assert!(
        paints_text(&ctx, &mut app, "No machines on this project yet")?,
        "an empty project says so"
    );
    press(&ctx, &mut app, "Add machine")?;
    assert_eq!(
        app.project.machine_profiles.len(),
        1,
        "a machine was added: {}",
        app.message
    );
    waits_for_control(&ctx, &mut app, "button:Remove")?;
    for _ in 0..5 {
        if app.project_settings.machine_open() {
            break;
        }
        press(&ctx, &mut app, "Edit machine")?;
        for _ in 0..3 {
            frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        }
    }
    assert!(
        app.project_settings.machine_open(),
        "Edit opens the machine fields: {}",
        app.message
    );
    type_into(&ctx, &mut app, "textinput:Name", "Bench mill")?;
    assert_eq!(
        app.project.machine_profiles[0].name, "Bench mill",
        "renamed: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_fills_the_title_block_and_sees_it_on_the_sheet() -> Result<(), String> {
    let (ctx, mut app) = board();
    open_tab(&ctx, &mut app, "Title block")?;
    type_into(&ctx, &mut app, "textinput:Title", "Sensor Board")?;
    type_into(&ctx, &mut app, "textinput:Revision", "B")?;
    assert_eq!(
        app.project.meta.get("title").map(String::as_str),
        Some("Sensor Board")
    );
    assert_eq!(
        app.project.meta.get("revision").map(String::as_str),
        Some("B")
    );
    press(&ctx, &mut app, "Save")?;
    assert!(!app.project_settings.open, "Save closed the dialog");
    app.change_tab(Tab::Schematic);
    // The title block has a REV cell: the caption above, the typed revision below.
    assert!(
        paints_text(&ctx, &mut app, "REV")?,
        "the sheet has a REV cell"
    );
    let output = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        output.shapes.iter().any(|shape| matches!(
            &shape.shape,
            egui::Shape::Text(text) if text.galley.text() == "B"
        )),
        "the revision shows on the sheet"
    );
    assert!(
        paints_text(&ctx, &mut app, "Sensor Board")?,
        "the title shows on the sheet"
    );
    Ok(())
}

#[test]
fn a_newcomer_sets_revision_and_sees_it_on_the_schematic_title_block() -> Result<(), String> {
    let (ctx, mut app) = board();
    open_tab(&ctx, &mut app, "Title block")?;
    type_into(&ctx, &mut app, "textinput:Revision", "C")?;
    assert_eq!(
        app.project.meta.get("revision").map(String::as_str),
        Some("C"),
        "the revision is stored"
    );
    press(&ctx, &mut app, "Save")?;
    assert!(!app.project_settings.open, "Save closed the dialog");
    app.change_tab(Tab::Schematic);
    // The title block has a REV cell: the caption above, the typed revision below.
    assert!(
        paints_text(&ctx, &mut app, "REV")?,
        "the sheet has a REV cell"
    );
    let output = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        output.shapes.iter().any(|shape| matches!(
            &shape.shape,
            egui::Shape::Text(text) if text.galley.text() == "C"
        )),
        "the revision shows on the title block"
    );
    Ok(())
}

#[test]
fn a_newcomer_keeps_project_settings_open_while_the_folder_chooser_handles_keys()
-> Result<(), String> {
    let (ctx, mut app) = board();
    open_tab(&ctx, &mut app, "Title block")?;
    type_into(&ctx, &mut app, "textinput:Title", "Chooser test")?;
    assert_eq!(
        app.project.meta.get("title").map(String::as_str),
        Some("Chooser test"),
        "the title is stored before the chooser opens"
    );
    app.open_chooser(crate::path_chooser::Purpose::AddSource);
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(app.chooser_open(), "the folder chooser is open");
    press_key(&ctx, &mut app, egui::Key::Escape);
    assert!(
        app.project_settings.open,
        "Escape with the chooser open keeps Project settings open"
    );
    assert!(!app.chooser_open(), "Escape closes the folder chooser");
    assert_eq!(
        app.project.meta.get("title").map(String::as_str),
        Some("Chooser test"),
        "Escape did not cancel Project settings and revert the title"
    );
    app.open_chooser(crate::path_chooser::Purpose::AddSource);
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    press_key(&ctx, &mut app, egui::Key::Enter);
    assert!(
        app.project_settings.open,
        "Enter with the chooser open keeps Project settings open"
    );
    Ok(())
}

#[test]
fn a_newcomer_keeps_rivet_sizes_after_switching_the_layer_connection_method() -> Result<(), String>
{
    let (ctx, mut app) = board();
    open_tab(&ctx, &mut app, "Design rules")?;
    pick(&ctx, &mut app, "Connection method", "Hollow rivets")?;
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    press(&ctx, &mut app, "Add rivet size")?;
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert_eq!(
        app.project.board.layer_connection.rivet.len(),
        1,
        "one rivet size was added: {}",
        app.message
    );
    let name = app.project.board.layer_connection.rivet[0].name.clone();
    pick(&ctx, &mut app, "Connection method", "Plated holes")?;
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert_eq!(
        app.project.board.layer_connection.rivet.len(),
        1,
        "plated holes still keeps the rivet list: {}",
        app.message
    );
    pick(&ctx, &mut app, "Connection method", "Hollow rivets")?;
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert_eq!(
        app.project.board.layer_connection.rivet[0].name, name,
        "switching back shows the same rivet size: {}",
        app.message
    );
    Ok(())
}
