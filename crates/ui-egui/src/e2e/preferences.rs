//! Stories for Edit > Preferences: one story per page, each opening the dialog from the
//! menu like a first-time user and changing a setting with the real controls.
//!
//! Context: issue #1690. The dialog is `crates/ui-egui/src/preferences/`. Every story
//! presses controls by their names and then reads the stored `Preferences`, so the control,
//! the stored value and what the rest of the app does with it are all in the path.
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

/// Edit > Preferences > Libraries with the sources list loaded.
fn libraries_open(name: &str) -> Result<(std::path::PathBuf, App, egui::Context), String> {
    let (config, folder) = private_config(name)?;
    let shared = session_with(&config);
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    open_tab(&ctx, &mut app, "Libraries")?;
    let ready = waits_until(&ctx, &mut app, |app| {
        app.library.sources.is_some() && app.library.pending.is_none()
    });
    if !ready {
        let _ = std::fs::remove_dir_all(&folder);
        return Err("the sources list never arrived".into());
    }
    Ok((folder, app, ctx))
}

/// Edit > Preferences, then the page named `tab` unless it is the first one.
fn open_tab(ctx: &egui::Context, app: &mut App, tab: &str) -> Result<(), String> {
    authoring::tests::tap(ctx, app, "Edit")?;
    authoring::tests::tap(ctx, app, "Preferences")?;
    for _ in 0..3 {
        frame(ctx, app, vec![], egui::Modifiers::NONE);
    }
    if tab != "Appearance" {
        tap_id(ctx, app, &format!("tab:{tab}"))?;
    }
    Ok(())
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

/// Press choice `slot` of `count` in the segmented control named `group`.
fn segment(
    ctx: &egui::Context,
    app: &mut App,
    group: &str,
    slot: usize,
    count: usize,
) -> Result<(), String> {
    tap_dialog_segment(ctx, app, group, slot, count)
}

/// Press every enabled control whose gate id starts with `prefix`, once, and close what it opens.
/// Returns how many there were.
fn touch_all(ctx: &egui::Context, app: &mut App, prefix: &str) -> Result<usize, String> {
    let ids: std::collections::BTreeSet<String> = controls_tall(ctx, app)
        .into_iter()
        .filter(|id| id.starts_with(prefix))
        .collect();
    for id in &ids {
        tap_id(ctx, app, id)?;
        if prefix.starts_with("combobox") {
            tap_id(ctx, app, id)?;
        }
    }
    Ok(ids.len())
}

/// Click a field and replace its text without leaving the field.
fn replace_field_text(
    ctx: &egui::Context,
    app: &mut App,
    id: &str,
    text: &str,
) -> Result<(), String> {
    tap_id(ctx, app, id)?;
    let select_all = egui::Event::Key {
        key: egui::Key::A,
        physical_key: Some(egui::Key::A),
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::COMMAND,
    };
    frame(ctx, app, vec![select_all], egui::Modifiers::COMMAND);
    frame(
        ctx,
        app,
        vec![egui::Event::Text(text.to_owned())],
        egui::Modifiers::NONE,
    );
    Ok(())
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

#[test]
fn a_newcomer_finds_preferences_in_the_edit_menu_and_sees_every_page() -> Result<(), String> {
    let (ctx, mut app) = board();
    open_tab(&ctx, &mut app, "Appearance")?;
    assert!(app.prefs_ui.open, "Edit > Preferences opens the dialog");
    for words in [
        "Preferences",
        "Appearance",
        "Language and units",
        "Libraries",
        "Keys",
        "Assistant",
        "Look",
        "Changes apply at once.",
    ] {
        assert!(
            paints_text_tall(&ctx, &mut app, words)?,
            "{words} is on screen"
        );
    }
    for tab in [
        "Language and units",
        "Libraries",
        "Keys",
        "Assistant",
        "Appearance",
    ] {
        tap_id(&ctx, &mut app, &format!("tab:{tab}"))?;
        assert!(paints_text_tall(&ctx, &mut app, tab)?, "{tab} page opens");
    }
    tap_id(&ctx, &mut app, "button:Done")?;
    for _ in 0..2 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(!app.prefs_ui.open, "Done closes the dialog");
    assert!(
        !paints_text_tall(&ctx, &mut app, "Changes apply at once.")?,
        "nothing of the dialog stays on screen"
    );
    Ok(())
}

#[test]
fn a_newcomer_switches_the_theme_and_the_whole_app_changes_colour() -> Result<(), String> {
    let (ctx, mut app) = board();
    open_tab(&ctx, &mut app, "Appearance")?;
    assert!(theme::tokens(&ctx).is_dark(), "the app starts dark");
    let dark_panel = theme::tokens(&ctx).panel;
    segment(&ctx, &mut app, "Theme", 1, 3)?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(!app.preferences.dark, "Light is stored");
    assert!(!theme::tokens(&ctx).is_dark(), "the window colours follow");
    assert_ne!(
        theme::tokens(&ctx).panel,
        dark_panel,
        "the panel colour changed"
    );
    segment(&ctx, &mut app, "Theme", 2, 3)?;
    assert!(app.preferences.theme_system, "System is stored");
    segment(&ctx, &mut app, "Theme", 0, 3)?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(app.preferences.dark && !app.preferences.theme_system);
    assert!(
        theme::tokens(&ctx).is_dark(),
        "Dark brings the dark colours back"
    );
    Ok(())
}

#[test]
fn a_newcomer_turns_on_high_contrast_in_preferences() -> Result<(), String> {
    let (ctx, mut app) = board();
    open_tab(&ctx, &mut app, "Appearance")?;
    assert!(
        !app.preferences.high_contrast,
        "high contrast is off until the person asks"
    );
    tap_id(&ctx, &mut app, "checkbox:High contrast")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(app.preferences.high_contrast, "High contrast is stored");
    assert_eq!(
        theme::tokens(&ctx),
        theme::Tokens::DARK_HIGH_CONTRAST,
        "the window takes the stronger colours"
    );
    tap_id(&ctx, &mut app, "checkbox:High contrast")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(
        theme::tokens(&ctx),
        theme::Tokens::DARK,
        "clearing the box brings the normal colours back"
    );
    Ok(())
}

#[test]
fn a_newcomer_picks_an_accent_colour_and_sets_size_motion_grid_and_pad_labels() -> Result<(), String>
{
    let (ctx, mut app) = board();
    open_tab(&ctx, &mut app, "Appearance")?;
    let before = app.accent();
    for colour in ["Copper", "Blue", "Gold", "Purple"] {
        tap_id(&ctx, &mut app, &format!("radiobutton:{colour}"))?;
    }
    tap_id(&ctx, &mut app, "radiobutton:Green")?;
    assert_eq!(app.preferences.accent, [79, 203, 140], "Green is stored");
    assert_ne!(
        app.accent(),
        before,
        "the accent the app draws with changed"
    );
    assert!(!app.preferences.reduced_motion);
    tap_id(&ctx, &mut app, "checkbox:Reduce motion")?;
    assert!(app.preferences.reduced_motion, "Reduce motion is stored");
    assert!(app.preferences.offer_tours);
    tap_id(&ctx, &mut app, "checkbox:Offer tours")?;
    assert!(!app.preferences.offer_tours, "Offer tours is stored");
    assert!(app.preferences.grid);
    tap_id(&ctx, &mut app, "checkbox:Show grid")?;
    assert!(!app.preferences.grid, "Show grid is stored");
    segment(&ctx, &mut app, "Pad labels", 1, 3)?;
    assert_eq!(app.preferences.pad_labels, PadLabels::Net, "Net is stored");
    segment(&ctx, &mut app, "Pad labels", 2, 3)?;
    assert_eq!(app.preferences.pad_labels, PadLabels::Off, "Off is stored");
    // Last, because a new size moves every control.
    type_into(&ctx, &mut app, "spinbutton:Interface size", "125")?;
    assert!(
        (app.preferences.ui_scale - 1.25).abs() < 0.001,
        "interface size is {}",
        app.preferences.ui_scale
    );
    Ok(())
}

#[test]
fn a_newcomer_pins_the_minimap_and_sets_its_size_and_opacity() -> Result<(), String> {
    let (ctx, mut app) = board();
    open_tab(&ctx, &mut app, "Appearance")?;
    tap_id(&ctx, &mut app, "checkbox:Pin the minimap")?;
    type_into(&ctx, &mut app, "spinbutton:Size", "320")?;
    type_into(&ctx, &mut app, "spinbutton:Opacity", "80")?;
    for tab in ["layout", "schematic"] {
        let look = app
            .preferences
            .minimap
            .get(tab)
            .ok_or_else(|| format!("no minimap look stored for {tab}"))?;
        assert!(look.pinned, "{tab} map is pinned");
        assert_eq!(look.width, 320.0, "{tab} map width");
        assert!((look.opacity - 0.8).abs() < 0.001, "{tab} map opacity");
    }
    assert!(app.minimap_visible(), "a pinned map is on screen");
    Ok(())
}

#[test]
fn a_newcomer_sees_the_language_follow_the_system_and_can_change_it() -> Result<(), String> {
    let _hint = pcbcraft_text::system_language_hint_scope("de-DE");
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared.clone(), Preferences::default(), None, None);
    app.refresh();
    let ctx = egui::Context::default();
    for _ in 0..2 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert_eq!(
        app.preferences.language, "system",
        "Language starts on system"
    );
    assert!(
        paints_text_tall(&ctx, &mut app, "Datei")?,
        "system German shows in the shell before Preferences"
    );
    app.open_preferences(crate::preferences::TAB_LANGUAGE);
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        controls_tall(&ctx, &mut app)
            .iter()
            .any(|id| id == "combobox:Sprache"),
        "the language list has a German name for keyboard access"
    );
    pick(&ctx, &mut app, "Sprache", "English")?;
    for _ in 0..2 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert_eq!(app.preferences.language, "en", "English is stored");
    assert!(
        paints_text_tall(&ctx, &mut app, "File")?,
        "the shell switches to English at once"
    );
    assert!(
        controls_tall(&ctx, &mut app)
            .iter()
            .any(|id| id == "combobox:Language"),
        "the language list takes its English name at once"
    );
    let saved = prefs_round_trip(&app)?;
    let mut again = App::create(shared, saved, None, None);
    again.refresh();
    for _ in 0..2 {
        frame(&ctx, &mut again, vec![], egui::Modifiers::NONE);
    }
    assert!(
        paints_text_tall(&ctx, &mut again, "File")?,
        "English survives a preferences save and reload"
    );
    again.open_preferences(crate::preferences::TAB_LANGUAGE);
    for _ in 0..3 {
        frame(&ctx, &mut again, vec![], egui::Modifiers::NONE);
    }
    pick(&ctx, &mut again, "Language", "System default")?;
    for _ in 0..2 {
        frame(&ctx, &mut again, vec![], egui::Modifiers::NONE);
    }
    assert_eq!(
        again.preferences.language, "system",
        "System default is stored"
    );
    assert!(
        paints_text_tall(&ctx, &mut again, "Datei")?,
        "system German returns when the person picks System default"
    );
    Ok(())
}

fn prefs_round_trip(app: &App) -> Result<Preferences, String> {
    let text = serde_json::to_string(&app.preferences).map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

#[test]
fn a_newcomer_changes_the_language_and_the_units() -> Result<(), String> {
    let (ctx, mut app) = board();
    open_tab(&ctx, &mut app, "Language and units")?;
    assert_eq!(app.preferences.language, "system");
    pick(&ctx, &mut app, "Language", "Deutsch")?;
    assert_eq!(app.preferences.language, "de", "German is stored");
    assert!(
        paints_text_tall(&ctx, &mut app, "Datei")?,
        "the dialog now speaks German"
    );
    app.set_language(&ctx, "system");
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    segment(&ctx, &mut app, "Default units", 1, 3)?;
    assert_eq!(app.preferences.default_units, "mil", "mil is stored");
    type_into(&ctx, &mut app, "spinbutton:Default grid", "2.54")?;
    assert_eq!(app.preferences.default_grid_mm, 2.54, "default grid");
    type_into(&ctx, &mut app, "spinbutton:Board grid", "0.25")?;
    assert_eq!(app.preferences.board_grid_mm, 0.25, "board grid");
    segment(&ctx, &mut app, "Number format", 1, 3)?;
    assert_eq!(app.preferences.number_format, 1, "number format");
    Ok(())
}

#[test]
fn a_newcomer_searches_the_shortcuts_and_rebinds_the_route_tool() -> Result<(), String> {
    let (ctx, mut app) = board();
    open_tab(&ctx, &mut app, "Keys")?;
    assert!(
        paints_text_tall(&ctx, &mut app, "Route tool")?,
        "the Route row is listed"
    );
    assert!(
        paints_text_tall(&ctx, &mut app, "Zoom the view")?,
        "the View rows are listed"
    );
    type_into(&ctx, &mut app, "textinput:Search shortcuts", "Route tool")?;
    assert!(
        paints_text_tall(&ctx, &mut app, "Route tool")?,
        "the search keeps Route"
    );
    assert!(
        !paints_text_tall(&ctx, &mut app, "Zoom the view")?,
        "the search drops the rows that do not match"
    );
    tap_id(&ctx, &mut app, "button:Change")?;
    assert_eq!(
        app.binding_capture,
        Some(crate::keymap::KeyAction::RouteTool)
    );
    assert!(
        paints_text_tall(&ctx, &mut app, "Press a key")?,
        "the row waits for a key"
    );
    press_key(&ctx, &mut app, egui::Key::U);
    assert!(app.binding_capture.is_none(), "the key ends the capture");
    let chord = app
        .preferences
        .active_keymap()
        .chord_for(crate::keymap::KeyAction::RouteTool)
        .ok_or("Route has no key")?;
    assert_eq!(
        crate::keymap::format_chord(chord),
        "U",
        "the new key is stored"
    );
    assert!(
        paints_text_tall(&ctx, &mut app, "U")?,
        "the new key is listed"
    );
    tap_id(&ctx, &mut app, "button:Reset all")?;
    let chord = app
        .preferences
        .active_keymap()
        .chord_for(crate::keymap::KeyAction::RouteTool)
        .ok_or("Route has no key")?;
    assert_ne!(
        crate::keymap::format_chord(chord),
        "U",
        "Reset all restores the key"
    );
    tap_id(&ctx, &mut app, "combobox:Key set")?;
    tap_id(&ctx, &mut app, "combobox:Key set")?;
    Ok(())
}

#[test]
fn a_newcomer_cannot_give_one_key_to_two_actions() -> Result<(), String> {
    let (ctx, mut app) = board();
    open_tab(&ctx, &mut app, "Keys")?;
    type_into(&ctx, &mut app, "textinput:Search shortcuts", "Route tool")?;
    tap_id(&ctx, &mut app, "button:Change")?;
    // R belongs to Rotate.
    press_key(&ctx, &mut app, egui::Key::R);
    let chord = app
        .preferences
        .active_keymap()
        .chord_for(crate::keymap::KeyAction::RouteTool)
        .ok_or("Route has no key")?;
    assert_ne!(
        crate::keymap::format_chord(chord),
        "R",
        "a key in use is refused: {}",
        app.keymap_notice
    );
    assert!(!app.keymap_notice.is_empty(), "the refusal is explained");
    Ok(())
}

#[test]
fn a_newcomer_filters_shortcuts_by_area_and_keeps_a_key_set() -> Result<(), String> {
    let (ctx, mut app) = board();
    open_tab(&ctx, &mut app, "Keys")?;
    segment(&ctx, &mut app, "Area", 2, 4)?;
    assert_eq!(app.prefs_ui.keys_area, 2, "the Layers filter is chosen");
    assert!(paints_text_tall(&ctx, &mut app, "Layers")?);
    assert!(
        !paints_text_tall(&ctx, &mut app, "Route tool: click")?,
        "the Layers filter hides the Tools rows"
    );
    segment(&ctx, &mut app, "Area", 0, 4)?;
    type_into(&ctx, &mut app, "textinput:Save as", "Mine")?;
    tap_id(&ctx, &mut app, "button:Save")?;
    assert!(
        app.preferences.keymap_profiles.contains_key("Mine"),
        "the key set is stored: {}",
        app.keymap_notice
    );
    tap_id(&ctx, &mut app, "button:Export")?;
    assert!(
        app.profile_import_text.contains("Mine"),
        "the key set is exported as text"
    );
    tap_id(&ctx, &mut app, "multilinetextinput:Key set text")?;
    tap_id(&ctx, &mut app, "button:Import")?;
    assert!(app.keymap_notice.contains("Mine"), "{}", app.keymap_notice);
    tap_id(&ctx, &mut app, "button:Delete set")?;
    assert!(
        !app.preferences.keymap_profiles.contains_key("Mine"),
        "Delete set removes it"
    );
    Ok(())
}

#[test]
fn a_newcomer_changes_a_tool_key_and_a_modifier() -> Result<(), String> {
    let (ctx, mut app) = board();
    open_tab(&ctx, &mut app, "Keys")?;
    let before = app.preferences.modifiers.clone();
    let listed = touch_all(&ctx, &mut app, "combobox:")?;
    assert!(
        listed >= 6,
        "the tool keys and modifiers are listed: {listed}"
    );
    pick(&ctx, &mut app, "Wire tool", "B")?;
    assert_ne!(app.preferences.modifiers, before, "a tool key changed");
    tap_id(&ctx, &mut app, "button:Reset keys")?;
    assert_eq!(
        app.preferences.modifiers, before,
        "Reset keys restores them"
    );
    Ok(())
}

#[test]
fn a_newcomer_sets_what_the_assistant_may_do() -> Result<(), String> {
    let (ctx, mut app) = board();
    open_tab(&ctx, &mut app, "Appearance")?;
    app.open_preferences(crate::preferences::TAB_ASSISTANT);
    assert!(paints_text_tall(&ctx, &mut app, "Connections")?);
    assert!(paints_text_tall(&ctx, &mut app, "Behaviour")?);
    tap_id(&ctx, &mut app, "button:Add connection")?;
    assert!(
        paints_text_tall(&ctx, &mut app, "Start from")?,
        "the form opens in the tab"
    );
    tap_id(&ctx, &mut app, "button:Cancel")?;
    assert!(app.assistant.dialog.is_none(), "Cancel closes the form");
    segment(&ctx, &mut app, "What it may do without asking", 1, 3)?;
    assert_eq!(
        app.preferences.assistant_mode,
        pcbcraft_assistant::Mode::Edits
    );
    type_into(&ctx, &mut app, "spinbutton:Changes per message", "40")?;
    assert_eq!(app.preferences.assistant_turn_limit, 40);
    tap_id(&ctx, &mut app, "checkbox:Show assistant")?;
    assert!(
        !app.preferences.assistant_enabled,
        "the assistant switches off"
    );
    Ok(())
}

#[test]
fn a_newcomer_resets_a_page_to_its_defaults() -> Result<(), String> {
    let (ctx, mut app) = board();
    open_tab(&ctx, &mut app, "Appearance")?;
    segment(&ctx, &mut app, "Theme", 1, 3)?;
    tap_id(&ctx, &mut app, "checkbox:Show grid")?;
    tap_id(&ctx, &mut app, "button:Reset to defaults")?;
    assert!(app.preferences.dark, "Dark is back");
    assert!(app.preferences.grid, "Show grid is back");
    Ok(())
}

#[test]
fn a_newcomer_resets_library_sources_in_preferences() -> Result<(), String> {
    let shelf = std::fs::canonicalize(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../library/tests/fixtures"),
    )
    .map(|p| p.to_string_lossy().into_owned())
    .map_err(|e| format!("fixture shelf missing: {e}"))?;
    let (folder, mut app, ctx) = libraries_open("prefs-reset")?;
    tap_id(&ctx, &mut app, "button:Choose folder")?;
    type_into(&ctx, &mut app, "textinput:Folder path", &shelf)?;
    tap_id(&ctx, &mut app, "button:Go")?;
    tap_id(&ctx, &mut app, "button:Add this folder")?;
    let linked = waits_until(&ctx, &mut app, |app| {
        app.library.pending.is_none()
            && app
                .library_source_rows()
                .iter()
                .any(|r| r.folder.as_deref().is_some_and(|f| f.starts_with(&shelf)))
    });
    if !linked {
        let _ = std::fs::remove_dir_all(&folder);
        return Err("the folder never joined the table".into());
    }
    let folder_row = app
        .library_source_rows()
        .into_iter()
        .find(|r| r.folder.is_some())
        .ok_or_else(|| "no linked folder row".to_string())?;
    let folder_switch = format!("checkbox:{} on", folder_row.name);
    tap_id(&ctx, &mut app, &folder_switch)?;
    assert!(
        app.library_source_is_off(&folder_row.key),
        "the linked folder is off"
    );
    tap_id(&ctx, &mut app, "checkbox:Installed libraries on")?;
    assert!(app.dock.hide_installed, "Installed libraries is off");
    tap_id(&ctx, &mut app, "checkbox:Fetch #D models")?;
    assert!(
        app.preferences.fetch_open_library_3d,
        "Fetch 3D models is on"
    );
    tap_id(&ctx, &mut app, "button:Reset to defaults")?;
    assert!(
        !app.dock.hide_installed,
        "Installed libraries is on again after reset"
    );
    assert!(
        !app.preferences.fetch_open_library_3d,
        "Fetch 3D models is off again after reset"
    );
    assert!(
        !app.library_source_is_off(&folder_row.key),
        "the linked folder is on again after reset"
    );
    assert!(
        app.library_source_rows()
            .iter()
            .any(|r| r.folder.as_deref().is_some_and(|f| f.starts_with(&shelf))),
        "reset leaves the linked folder in the table"
    );
    let _ = std::fs::remove_dir_all(folder);
    Ok(())
}

#[test]
fn a_newcomer_turns_a_library_source_off_in_preferences() -> Result<(), String> {
    let (folder, mut app, ctx) = libraries_open("prefs-switch")?;
    tap_id(&ctx, &mut app, "checkbox:Built in parts on")?;
    assert!(app.dock.hide_built_in, "Built in parts is off");
    assert!(
        app.library_source_is_off("built_in"),
        "the switch is saved in preferences"
    );
    tap_id(&ctx, &mut app, "checkbox:Fetch #D models")?;
    assert!(
        app.preferences.fetch_open_library_3d,
        "Fetch 3D models can be switched in Preferences"
    );
    let _ = std::fs::remove_dir_all(folder);
    Ok(())
}

#[test]
fn a_newcomer_removes_a_linked_folder_from_preferences() -> Result<(), String> {
    let shelf = std::fs::canonicalize(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../library/tests/fixtures"),
    )
    .map(|p| p.to_string_lossy().into_owned())
    .map_err(|e| format!("fixture shelf missing: {e}"))?;
    let (folder, mut app, ctx) = libraries_open("prefs-remove")?;
    tap_id(&ctx, &mut app, "button:Choose folder")?;
    type_into(&ctx, &mut app, "textinput:Folder path", &shelf)?;
    tap_id(&ctx, &mut app, "button:Go")?;
    tap_id(&ctx, &mut app, "button:Add this folder")?;
    let listed = waits_until(&ctx, &mut app, |app| {
        app.library.pending.is_none()
            && app
                .library_source_rows()
                .iter()
                .any(|r| r.folder.as_deref().is_some_and(|f| f.starts_with(&shelf)))
    });
    if !listed {
        let _ = std::fs::remove_dir_all(folder);
        return Err("the folder never joined the table".into());
    }
    tap_id(&ctx, &mut app, "button:Remove")?;
    let gone = waits_until(&ctx, &mut app, |app| {
        app.library_source_rows()
            .iter()
            .all(|r| r.folder.as_deref().is_none_or(|f| !f.starts_with(&shelf)))
    });
    let _ = std::fs::remove_dir_all(folder);
    if gone {
        Ok(())
    } else {
        Err("Remove did not take the folder out of Preferences".into())
    }
}

#[test]
fn a_newcomer_adds_a_library_source_in_preferences() -> Result<(), String> {
    let shelf = std::fs::canonicalize(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../library/tests/fixtures"),
    )
    .map(|p| p.to_string_lossy().into_owned())
    .map_err(|e| format!("fixture shelf missing: {e}"))?;
    let (config, folder) = private_config("prefs-add-source")?;
    let shared = session_with(&config);
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    open_tab(&ctx, &mut app, "Libraries")?;
    let ready = waits_until(&ctx, &mut app, |app| {
        app.library.sources.is_some() && app.library.pending.is_none()
    });
    if !ready {
        let _ = std::fs::remove_dir_all(&folder);
        return Err("the sources list never arrived".into());
    }
    tap_id(&ctx, &mut app, "button:Choose folder")?;
    assert!(app.chooser_open(), "Choose folder opens the chooser");
    type_into(&ctx, &mut app, "textinput:Folder path", &shelf)?;
    tap_id(&ctx, &mut app, "button:Go")?;
    tap_id(&ctx, &mut app, "checkbox:Fetch #D models")?;
    assert!(
        app.preferences.fetch_open_library_3d,
        "Fetch 3D models is on before the chooser layering check"
    );
    assert!(
        app.chooser_open(),
        "the folder chooser stays open during the reset check"
    );
    assert!(
        !on_screen(&ctx, &mut app, "button:Reset to defaults"),
        "Reset to defaults is not pressable while the folder chooser is open"
    );
    tap_id(&ctx, &mut app, "button:Add this folder")?;
    let listed = waits_until(&ctx, &mut app, |app| {
        app.library.pending.is_none()
            && app
                .library_source_rows()
                .iter()
                .any(|r| r.folder.as_deref().is_some_and(|f| f.starts_with(&shelf)))
    });
    let _ = std::fs::remove_dir_all(folder);
    if listed {
        Ok(())
    } else {
        Err(format!(
            "the folder never joined the table: notice={:?} error={}",
            app.library.notice, app.library.error
        ))
    }
}

#[test]
fn a_newcomer_finishes_linking_a_folder_after_closing_preferences() -> Result<(), String> {
    let shelf = std::fs::canonicalize(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../library/tests/fixtures"),
    )
    .map(|p| p.to_string_lossy().into_owned())
    .map_err(|e| format!("fixture shelf missing: {e}"))?;
    let (folder, mut app, ctx) = libraries_open("prefs-link-after-close")?;
    let (release_send, release_wait) = std::sync::mpsc::channel();
    app.library.worker_send_hold = Some(release_wait);
    tap_id(&ctx, &mut app, "button:Choose folder")?;
    type_into(&ctx, &mut app, "textinput:Folder path", &shelf)?;
    tap_id(&ctx, &mut app, "button:Go")?;
    tap_id(&ctx, &mut app, "button:Add this folder")?;
    let folder_visible = |app: &App| {
        app.library_source_rows()
            .iter()
            .any(|r| r.folder.as_deref().is_some_and(|f| f.starts_with(&shelf)))
    };
    if app.library.pending.is_none() {
        let _ = std::fs::remove_dir_all(&folder);
        return Err("Add this folder did not start a library request".into());
    }
    if folder_visible(&app) {
        let _ = std::fs::remove_dir_all(&folder);
        return Err(
            "the folder appeared before Preferences closed, so the reply was not held for the poll story"
                .into(),
        );
    }
    tap_id(&ctx, &mut app, "button:Done")?;
    assert!(!app.prefs_ui.open, "Done closes Preferences");
    release_send
        .send(())
        .map_err(|_| "the test gate to release the worker reply was dropped".to_owned())?;
    let linked = waits_until(&ctx, &mut app, |app| {
        app.library.pending.is_none() && folder_visible(app)
    });
    let _ = std::fs::remove_dir_all(folder);
    if linked {
        Ok(())
    } else {
        Err(
            "after Preferences closed, the linked folder never appeared once library work finished"
                .into(),
        )
    }
}

#[test]
fn a_newcomer_sees_source_kind_beside_location_in_narrow_preferences() -> Result<(), String> {
    let (folder, mut app, ctx) = libraries_open("prefs-narrow-kind")?;
    let size = egui::vec2(720.0, 800.0);
    let needle = "Ships with the app · Part of the app";
    let mut found = false;
    for _ in 0..3 {
        let output = frame_at(&ctx, &mut app, size, vec![], egui::Modifiers::NONE);
        found = output.shapes.iter().any(|shape| {
            if let egui::Shape::Text(text) = &shape.shape {
                return text.galley.text().contains(needle);
            }
            false
        });
        if found {
            break;
        }
    }
    let _ = std::fs::remove_dir_all(folder);
    if found {
        Ok(())
    } else {
        Err(
            "at a narrow width Preferences prints each kind before its location under the source name"
                .into(),
        )
    }
}

#[test]
fn a_newcomer_keeps_preferences_open_while_the_folder_chooser_handles_keys() -> Result<(), String> {
    let shelf = std::fs::canonicalize(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../library/tests/fixtures"),
    )
    .map(|p| p.to_string_lossy().into_owned())
    .map_err(|e| format!("fixture shelf missing: {e}"))?;
    let (folder, mut app, ctx) = libraries_open("prefs-chooser-keys")?;
    tap_id(&ctx, &mut app, "button:Choose folder")?;
    type_into(&ctx, &mut app, "textinput:Folder path", &shelf)?;
    tap_id(&ctx, &mut app, "button:Go")?;
    press_key(&ctx, &mut app, egui::Key::Enter);
    assert!(
        app.prefs_ui.open,
        "Enter with focus off the path field keeps Preferences open"
    );
    assert!(
        app.chooser_open(),
        "Enter does not dismiss the folder chooser while focus is on Go"
    );
    press_key(&ctx, &mut app, egui::Key::Escape);
    assert!(
        app.prefs_ui.open,
        "Escape with the chooser open keeps Preferences open"
    );
    assert!(!app.chooser_open(), "Escape closes the folder chooser");
    let _ = std::fs::remove_dir_all(folder);
    Ok(())
}

#[test]
fn a_newcomer_closes_the_folder_chooser_with_escape_while_typing_the_path() -> Result<(), String> {
    let shelf = std::fs::canonicalize(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../library/tests/fixtures"),
    )
    .map(|p| p.to_string_lossy().into_owned())
    .map_err(|e| format!("fixture shelf missing: {e}"))?;
    let (folder, mut app, ctx) = libraries_open("prefs-chooser-escape-path")?;
    tap_id(&ctx, &mut app, "button:Choose folder")?;
    replace_field_text(&ctx, &mut app, "textinput:Folder path", &shelf)?;
    press_key(&ctx, &mut app, egui::Key::Escape);
    assert!(
        app.prefs_ui.open,
        "Escape with the path field focused keeps Preferences open"
    );
    assert!(
        !app.chooser_open(),
        "Escape closes the folder chooser while the path field has focus"
    );
    let _ = std::fs::remove_dir_all(folder);
    Ok(())
}

/// Shared checks for Preferences > Libraries when add-folder and load must stay off.
fn assert_preferences_libraries_readonly(ctx: &egui::Context, app: &mut App) -> Result<(), String> {
    assert!(
        paints_text_tall(ctx, app, "Built in parts")?,
        "the library sources table is drawn"
    );
    assert!(
        paints_text_tall(ctx, app, "Sources page")?,
        "Preferences tells where to load a collection file"
    );
    assert!(
        !paints_text_tall(ctx, app, "Load collection file")?,
        "Preferences does not load a collection into the project"
    );
    assert!(
        !paints_text_tall(ctx, app, "Add source")?,
        "Preferences does not open the folder chooser from its toolbar"
    );
    assert!(
        !paints_text_tall(ctx, app, "Choose folder")?,
        "Preferences does not offer add folder on this host"
    );
    Ok(())
}

/// Opens Preferences > Libraries and waits for the sources list.
fn preferences_libraries_ready(app: &mut App, ctx: &egui::Context) -> Result<(), String> {
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    open_tab(ctx, app, "Libraries")?;
    let ready = waits_until(ctx, app, |app| {
        app.library.sources.is_some() && app.library.pending.is_none()
    });
    if !ready {
        return Err("the sources list never arrived".into());
    }
    for _ in 0..2 {
        frame(ctx, app, vec![], egui::Modifiers::NONE);
    }
    Ok(())
}

#[test]
fn a_newcomer_on_the_web_sees_read_only_library_controls_in_preferences() -> Result<(), String> {
    let (config, folder) = private_config("prefs-web-readonly")?;
    let shared = session_with(&config);
    let mut app = App::create(shared, Preferences::default(), None, None)
        .with_project_host(Box::new(pcbcraft_mcp::NativeHost));
    app.browser = true;
    app.refresh();
    let ctx = egui::Context::default();
    let result = (|| {
        preferences_libraries_ready(&mut app, &ctx)?;
        assert_preferences_libraries_readonly(&ctx, &mut app)
    })();
    let _ = std::fs::remove_dir_all(folder);
    result
}

#[test]
fn a_newcomer_with_a_byte_host_sees_read_only_library_controls_in_preferences() -> Result<(), String>
{
    let (config, folder) = private_config("prefs-byte-readonly")?;
    let shared = session_with(&config);
    let mut app = App::create(shared, Preferences::default(), None, None)
        .with_project_host(Box::new(pcbcraft_mcp::MemHost::default()));
    app.refresh();
    let ctx = egui::Context::default();
    let result = (|| {
        preferences_libraries_ready(&mut app, &ctx)?;
        assert_preferences_libraries_readonly(&ctx, &mut app)
    })();
    let _ = std::fs::remove_dir_all(folder);
    result
}

#[test]
fn a_newcomer_closes_preferences_with_escape() -> Result<(), String> {
    let (ctx, mut app) = board();
    open_tab(&ctx, &mut app, "Appearance")?;
    press_key(&ctx, &mut app, egui::Key::Escape);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(!app.prefs_ui.open, "Escape closes the dialog");
    Ok(())
}
