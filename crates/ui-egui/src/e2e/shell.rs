//! End-to-end stories for the app shell: status strip, menus, tab bar, tool strip, language,
//! accessibility names and help. Each `a_newcomer_*` test drives the real window like a
//! first-time user.
//!
//! # Rules
//! - Tests act through the helpers in `support` and the shared session; they assert on what
//!   the user would see.
//!
//! # Dependencies
//! - crates/ui-egui/src/e2e/support.rs
use super::super::*;
use super::support::*;

#[test]
fn a_newcomer_reads_the_status_strip() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    // The "Tool: Pick" text left the status strip with the developer wording.
    let pct = (app.schematic.zoom / 15.0 * 100.0).round() as i32;
    let zoom_label = format!("{pct}%");
    assert!(
        paints_text(&ctx, &mut app, &zoom_label)?,
        "the status strip should show the zoom level ({zoom_label}): {}",
        app.message
    );
    let mut mind = 0usize;
    for key in ["erc", "drc"] {
        if let Some(findings) = app.checks.get(key).and_then(serde_json::Value::as_array) {
            for finding in findings {
                let code = finding
                    .get("code")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("finding");
                if app.project.rule_severity(code, "warning") != "error" {
                    mind += 1;
                }
            }
        }
    }
    assert!(
        mind > 0,
        "the practice board should leave something to mind"
    );
    let mind_label = if mind == 1 {
        "1 warning".to_owned()
    } else {
        format!("{mind} warnings")
    };
    assert!(
        paints_text(&ctx, &mut app, &mind_label)?,
        "the status strip should count the warnings ({mind_label}): {}",
        app.message
    );
    authoring::tests::tap(&ctx, &mut app, &mind_label)?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        app.region().bottom_open,
        "tapping the warning count should open the findings sheet: {}",
        app.message
    );
    Ok(())
}
#[test]
fn a_newcomer_adds_assembly_marks_for_the_build_camera() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.tab = Tab::Pcb;
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    tap_strip(&ctx, &mut app, "button:Assembly mark")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.canvas_click(Point::new(-27.0, -17.0), 1.0);
    assert_eq!(
        app.project.board.fiducials.len(),
        1,
        "one click lays one mark: {}",
        app.message
    );
    app.canvas_click(Point::new(27.0, 17.0), 1.0);
    assert_eq!(
        app.project.board.fiducials.len(),
        2,
        "the tool stays ready for the next corner: {}",
        app.message
    );
    assert!(
        app.project
            .board
            .fiducials
            .iter()
            .all(|fid| (fid.diameter - 1.0).abs() < 1e-9),
        "both marks are the usual 1 mm disc: {}",
        app.message
    );
    app.tool = Tool::Select;
    app.tab = Tab::Schematic;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.change_tab(Tab::Pcb);
    open_tree_row(&ctx, &mut app, "root");
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        scrolled_to(&ctx, &mut app, "1.00 mm on Top")?,
        "the marks are listed with their size and side"
    );
    let last = app.project.board.fiducials[1].id;
    authoring::tests::tap(&ctx, &mut app, "Tune")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.fiducial_edit = Some((last, 1.2, false));
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "Apply")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        app.project.board.fiducials.iter().any(|fid| {
            fid.id == last
                && (fid.diameter - 1.2).abs() < 1e-9
                && fid.layer == pcbcraft_doc::Layer::Back
        }),
        "the mark is resized and moved to the bottom: {}",
        app.message
    );
    // "\u{d7}" also appears in sizes like "60 \u{d7} 40 mm", so press the button by id.
    // Applying a size selects the object; go back to the board's settings.
    open_tree_row(&ctx, &mut app, "root");
    tap_id(&ctx, &mut app, "button:\u{d7}")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(
        app.project.board.fiducials.len(),
        1,
        "the other mark comes off the board: {}",
        app.message
    );
    Ok(())
}
#[test]
fn a_newcomer_finds_everything_where_the_workbench_puts_it() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    // The top bar holds the brand and the menus, sitting above the 32 px bar.
    for needle in ["PCBCraft", "File", "Edit", "Help"] {
        let row =
            text_row(&ctx, &mut app, needle).ok_or_else(|| format!("{needle} is not on screen"))?;
        assert!(
            row < App::APP_BAR_HEIGHT,
            "{needle} sits in the 32 px bar, found at {row}"
        );
    }
    // The loaded design name appears in the footer, not in the bar itself.
    let project_name = app.footer_project_name();
    assert!(
        !project_name.is_empty(),
        "the project name is painted: {}",
        app.message
    );
    assert!(
        paints_text(&ctx, &mut app, "Library")?,
        "the left dock is the library browser: {}",
        app.message
    );
    assert!(
        paints_text(&ctx, &mut app, "Layers")?,
        "the left aside leads with the layers tree: {}",
        app.message
    );
    assert!(
        paints_text(&ctx, &mut app, "Properties")?,
        "object details sit in the lower right tab: {}",
        app.message
    );
    authoring::tests::tap(&ctx, &mut app, "Files")?;
    assert!(
        paints_text_tall(&ctx, &mut app, "Recent projects")?,
        "build outputs moved under Files: {}",
        app.message
    );
    authoring::tests::tap(&ctx, &mut app, "Layout")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    // The strip scrolls sideways, so reach the tool the way a hand does.
    tap_strip(&ctx, &mut app, "button:Mounting hole")
        .map_err(|e| format!("board tools sit in the strip under the tabs: {e}"))?;
    Ok(())
}

/// Every `.rs` file under `src`, as `(path relative to src, text)`.
fn ui_sources(dir: &std::path::Path, base: &std::path::Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            out.extend(ui_sources(&path, base));
        } else if path.extension().is_some_and(|x| x == "rs")
            && let (Ok(text), Ok(rel)) = (std::fs::read_to_string(&path), path.strip_prefix(base))
        {
            out.push((rel.to_string_lossy().replace('\\', "/"), text));
        }
    }
    out
}

/// Each listed function must appear in converted-fns.txt and carry no string
/// literals in UI text calls.
fn converted_fns_have_no_literals(fns: &[(&str, &str)]) -> Result<(), String> {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let listed = pcbcraft_text::scan::converted_fns();
    for (file, function) in fns {
        assert!(
            listed.contains(&(file.to_string(), function.to_string())),
            "{file} {function} is listed in converted-fns.txt"
        );
        let text = std::fs::read_to_string(src.join(file)).map_err(|e| e.to_string())?;
        let body = pcbcraft_text::scan::fn_body(&text, function)
            .ok_or_else(|| format!("{file}: no fn {function}"))?;
        let hits = pcbcraft_text::scan::literal_violations(body);
        if !hits.is_empty() {
            return Err(format!(
                "{file} {function}: literal text outside the catalog: {hits:?}"
            ));
        }
    }
    Ok(())
}

#[test]
fn no_user_visible_literal_outside_the_catalog() -> Result<(), String> {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let files = ui_sources(&src, &src);
    assert!(!files.is_empty(), "the ui sources were found");
    let catalog = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../text/strings/en.json");
    let english_json = std::fs::read_to_string(&catalog).map_err(|e| e.to_string())?;
    let problems = pcbcraft_text::scan::problems(&english_json, &files);
    assert!(
        problems.is_empty(),
        "text must come from the catalog (crates/text/strings/en.json):\n{}",
        problems.join("\n")
    );
    Ok(())
}

#[test]
fn board_layout_strings_are_all_catalog_keys() -> Result<(), String> {
    converted_fns_have_no_literals(&[
        ("lib.rs", "stackup_section"),
        ("lib.rs", "holes_section"),
        ("lib.rs", "fiducials_section"),
        ("lib.rs", "footer"),
        ("lib.rs", "tool_strip"),
        ("lib.rs", "draw_tool_options"),
        ("lib.rs", "tool_hint"),
        ("lib.rs", "inspector"),
        ("canvas.rs", "canvas"),
        ("canvas.rs", "paint_board"),
        ("canvas.rs", "canvas_click"),
        ("board3d.rs", "show"),
    ])
}

#[test]
fn schematic_strings_are_all_catalog_keys() -> Result<(), String> {
    converted_fns_have_no_literals(&[
        ("lib.rs", "nets_tab"),
        ("lib.rs", "object_detail_rows"),
        ("lib.rs", "type_note"),
        ("lib.rs", "empty_state"),
        ("canvas.rs", "paint_schematic"),
    ])
}

#[test]
fn library_strings_are_all_catalog_keys() -> Result<(), String> {
    converted_fns_have_no_literals(&[
        ("library.rs", "request"),
        ("library.rs", "search"),
        ("library.rs", "poll"),
        ("library.rs", "collection_browser"),
        ("library.rs", "library_preview"),
        ("authoring.rs", "library_editor"),
        ("authoring.rs", "project_library"),
        ("authoring.rs", "graphic"),
        ("authoring.rs", "add_graphic"),
        ("lib.rs", "browser"),
        ("lib.rs", "library_starter_symbols"),
        ("library_quality.rs", "quality_badge"),
        ("library_quality.rs", "refresh_footprint_quality"),
    ])
}

#[test]
fn rules_strings_are_all_catalog_keys() -> Result<(), String> {
    converted_fns_have_no_literals(&[
        ("analyze/rules.rs", "analyze_rule_sets_center"),
        ("rule_profiles.rs", "profile_list_ui"),
        ("lib.rs", "param_help"),
        ("lib.rs", "field_help"),
    ])
}

#[test]
fn checks_strings_are_all_catalog_keys() -> Result<(), String> {
    converted_fns_have_no_literals(&[
        ("lib.rs", "checks_view"),
        ("lib.rs", "human_code"),
        ("lib.rs", "custom_heading"),
        ("lib.rs", "custom_measure_line"),
        ("lib.rs", "empty_state"),
    ])
}

#[test]
fn settings_strings_are_all_catalog_keys() -> Result<(), String> {
    converted_fns_have_no_literals(&[("lib.rs", "settings_tab"), ("lib.rs", "shortcuts")])
}

#[test]
fn docks_strings_are_all_catalog_keys() -> Result<(), String> {
    converted_fns_have_no_literals(&[
        ("lib.rs", "dock_frame"),
        ("workbench_dock.rs", "doc_title"),
        ("workbench_dock.rs", "doc_tip"),
        ("lib.rs", "builds_tab"),
        ("lib.rs", "shortcut_rows"),
        ("lib.rs", "command_tip"),
    ])
}

#[test]
fn dialogs_strings_are_all_catalog_keys() -> Result<(), String> {
    converted_fns_have_no_literals(&[
        ("lib.rs", "start_home"),
        ("lib.rs", "execute_palette_params"),
        ("lib.rs", "params_template"),
        ("lib.rs", "run"),
        ("lib.rs", "run_and_keep"),
        ("lib.rs", "tool_call"),
        ("lib.rs", "refusal_text"),
        ("editing.rs", "shift_click"),
        ("editing.rs", "move_selection"),
        ("editing.rs", "delete_selection"),
        ("editing.rs", "duplicate_selection"),
        ("editing.rs", "copy_selection"),
        ("editing.rs", "paste_last_copy_at"),
        ("editing.rs", "paste_text_at"),
        ("editing.rs", "paste_last_copy"),
        ("editing.rs", "measure_click"),
        ("editing.rs", "cleanup_tracks"),
        ("lib.rs", "write_make_files"),
        ("lib.rs", "write_uv_print_files"),
        ("lib.rs", "write_job_file"),
        ("lib.rs", "capture"),
    ])
}

#[test]
fn a_newcomer_switches_the_app_to_their_language() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(
        shared.clone(),
        Preferences {
            language: "en".into(),
            ..Preferences::default()
        },
        None,
        None,
    );
    app.refresh();
    let ctx = egui::Context::default();
    assert!(
        paints_text(&ctx, &mut app, "Settings")?,
        "the app opens in English and the top bar says Settings"
    );
    assert!(
        !paints_text(&ctx, &mut app, "Paramètres")?,
        "no French shows yet"
    );
    // The person opens Preferences, goes to Language and units and picks a language.
    app.open_preferences(crate::preferences::TAB_LANGUAGE);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    tap_id(&ctx, &mut app, "combobox:Language")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "Français (test)")?;
    assert!(
        paints_text(&ctx, &mut app, "Fichier")?,
        "the File menu now reads Fichier at once, with no restart: {}",
        app.message
    );
    assert!(
        paints_text(&ctx, &mut app, "Aide")?,
        "the Help menu reads Aide"
    );
    assert_eq!(
        app.preferences.language, "qps-fr",
        "the choice is remembered"
    );
    // Closing and reopening the app keeps the saved choice.
    let saved = app.preferences.clone();
    let mut reopened = App::create(shared, saved, None, None);
    reopened.refresh();
    assert!(
        paints_text(&ctx, &mut reopened, "Fichier")?,
        "the reopened app still reads French"
    );
    // A language tag the app does not carry quietly shows English.
    reopened.set_language(&ctx, "zz");
    assert!(
        paints_text(&ctx, &mut reopened, "File")?,
        "an unknown language falls back to English"
    );
    Ok(())
}

#[test]
fn a_newcomer_reads_the_app_in_spanish() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(
        shared.clone(),
        Preferences {
            language: "en".into(),
            ..Preferences::default()
        },
        None,
        None,
    );
    app.refresh();
    let ctx = egui::Context::default();
    assert!(
        paints_text(&ctx, &mut app, "File")?,
        "the app opens in English and the menu bar says File"
    );
    assert!(
        !paints_text(&ctx, &mut app, "Archivo")?,
        "no Spanish shows yet"
    );
    // The person opens the Preferences and picks Español from the list.
    app.open_preferences(crate::preferences::TAB_LANGUAGE);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    tap_id(&ctx, &mut app, "combobox:Language")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "Español")?;
    assert_eq!(app.preferences.language, "es", "the choice is remembered");
    assert!(
        paints_text(&ctx, &mut app, "Archivo")?,
        "the File menu now reads Archivo at once, with no restart: {}",
        app.message
    );
    assert!(
        paints_text(&ctx, &mut app, "Edición")?,
        "the Edit menu reads Edición"
    );
    assert!(
        paints_text(&ctx, &mut app, "Ayuda")?,
        "the Help menu reads Ayuda"
    );
    // Closing and reopening the app keeps the saved language.
    let saved = app.preferences.clone();
    let mut reopened = App::create(shared, saved, None, None);
    reopened.refresh();
    assert!(
        paints_text(&ctx, &mut reopened, "Archivo")?,
        "the reopened app still reads Spanish"
    );
    Ok(())
}

#[test]
fn a_newcomer_reads_the_app_in_german() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(
        shared.clone(),
        Preferences {
            language: "en".into(),
            ..Preferences::default()
        },
        None,
        None,
    );
    app.refresh();
    let ctx = egui::Context::default();
    assert!(
        paints_text(&ctx, &mut app, "File")?,
        "the app opens in English and the menu bar says File"
    );
    assert!(
        !paints_text(&ctx, &mut app, "Datei")?,
        "no German shows yet"
    );
    // The person opens the Preferences and picks Deutsch from the list.
    app.open_preferences(crate::preferences::TAB_LANGUAGE);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    tap_id(&ctx, &mut app, "combobox:Language")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "Deutsch")?;
    assert_eq!(app.preferences.language, "de", "the choice is remembered");
    assert!(
        paints_text(&ctx, &mut app, "Datei")?,
        "the File menu now reads Datei at once, with no restart: {}",
        app.message
    );
    assert!(
        paints_text(&ctx, &mut app, "Bearbeiten")?,
        "the Edit menu reads Bearbeiten"
    );
    assert!(
        paints_text(&ctx, &mut app, "Hilfe")?,
        "the Help menu reads Hilfe"
    );
    assert!(app.tool_call("sample_design", json!({})), "{}", app.message);
    ctx.enable_accesskit();
    app.change_tab(Tab::Pcb);
    app.select(Some(app.project.components[0].id));
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let out = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let nodes = a11y::audit::interactive_nodes(&out);
    assert!(
        nodes.iter().any(|(role, label)| {
            *role == egui::accesskit::Role::Button && label == "Einpassen"
        }),
        "the layout Fit button should read Einpassen in German, not English Fit: {nodes:?}"
    );
    // Closing and reopening the app keeps the saved language.
    let saved = app.preferences.clone();
    let mut reopened = App::create(shared, saved, None, None);
    reopened.refresh();
    assert!(
        paints_text(&ctx, &mut reopened, "Datei")?,
        "the reopened app still reads German"
    );
    Ok(())
}

#[test]
fn a_newcomer_reads_the_app_in_french() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(
        shared.clone(),
        Preferences {
            language: "en".into(),
            ..Preferences::default()
        },
        None,
        None,
    );
    app.refresh();
    let ctx = egui::Context::default();
    assert!(
        paints_text(&ctx, &mut app, "File")?,
        "the app opens in English and the menu bar says File"
    );
    assert!(
        !paints_text(&ctx, &mut app, "Fichier")?,
        "no French shows yet"
    );
    // The person opens the Preferences and picks Français from the list.
    app.open_preferences(crate::preferences::TAB_LANGUAGE);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    tap_id(&ctx, &mut app, "combobox:Language")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "Français")?;
    assert_eq!(app.preferences.language, "fr", "the choice is remembered");
    assert!(
        paints_text(&ctx, &mut app, "Fichier")?,
        "the File menu now reads Fichier at once, with no restart: {}",
        app.message
    );
    assert!(
        paints_text(&ctx, &mut app, "Édition")?,
        "the Edit menu reads Édition"
    );
    assert!(
        paints_text(&ctx, &mut app, "Aide")?,
        "the Help menu reads Aide"
    );
    // Closing and reopening the app keeps the saved language.
    let saved = app.preferences.clone();
    let mut reopened = App::create(shared, saved, None, None);
    reopened.refresh();
    assert!(
        paints_text(&ctx, &mut reopened, "Fichier")?,
        "the reopened app still reads French"
    );
    Ok(())
}

#[test]
fn a_newcomer_reads_the_app_in_japanese() -> Result<(), String> {
    let labels = pcbcraft_text::Catalog::for_language("ja");
    let file_menu = labels.get("menu.file");
    let edit_menu = labels.get("menu.edit");
    let help_menu = labels.get("menu.help");
    let language_name = labels.get("language.name");
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(
        shared.clone(),
        Preferences {
            language: "en".into(),
            ..Preferences::default()
        },
        None,
        None,
    );
    app.refresh();
    let ctx = egui::Context::default();
    crate::fonts::install(&ctx);
    assert!(
        paints_text(&ctx, &mut app, "File")?,
        "the app opens in English and the menu bar says File"
    );
    assert!(
        !paints_text(&ctx, &mut app, &file_menu)?,
        "no Japanese menu labels show yet"
    );
    app.open_preferences(crate::preferences::TAB_LANGUAGE);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    tap_id(&ctx, &mut app, "combobox:Language")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, &language_name)?;
    assert_eq!(app.preferences.language, "ja", "the choice is remembered");
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text(&ctx, &mut app, &file_menu)?,
        "the File menu now reads in Japanese at once, with no restart: {}",
        app.message
    );
    assert!(
        paints_text(&ctx, &mut app, &edit_menu)?,
        "the Edit menu reads in Japanese"
    );
    assert!(
        paints_text(&ctx, &mut app, &help_menu)?,
        "the Help menu reads in Japanese"
    );
    let saved = app.preferences.clone();
    let mut reopened = App::create(shared, saved, None, None);
    reopened.refresh();
    assert!(
        paints_text(&ctx, &mut reopened, &file_menu)?,
        "the reopened app still reads Japanese"
    );
    Ok(())
}

#[test]
fn a_newcomer_picks_the_move_tool_from_the_strip_icons() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "Layout")?;
    tap_strip(&ctx, &mut app, "icon:tool-move")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        matches!(app.tool, Tool::Move),
        "tapping the Move icon selects the Move tool"
    );
    Ok(())
}

/// Where a text label is painted: its vertical centre, if it is on screen.
fn text_row(ctx: &egui::Context, app: &mut App, needle: &str) -> Option<f32> {
    for _ in 0..3 {
        let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
        for shape in &output.shapes {
            if let egui::Shape::Text(text) = &shape.shape
                && text.galley.text() == needle
            {
                return Some(text.pos.y + text.galley.size().y / 2.0);
            }
        }
    }
    None
}

#[test]
fn a_newcomer_sees_a_slim_bar_with_only_the_brand_and_the_menus() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    let ctx = egui::Context::default();
    for needle in ["PCBCraft", "File", "Edit", "Help"] {
        let row =
            text_row(&ctx, &mut app, needle).ok_or_else(|| format!("{needle} is not on screen"))?;
        assert!(
            row < App::APP_BAR_HEIGHT,
            "{needle} sits in the 32 px bar, found at {row}"
        );
    }
    for gone in [
        "Home",
        "Report a bug",
        "Save",
        "Undo",
        "Redo",
        env!("CARGO_PKG_VERSION"),
    ] {
        assert!(
            text_row(&ctx, &mut app, gone).is_none_or(|row| row > App::APP_BAR_HEIGHT),
            "{gone} no longer sits in the bar"
        );
    }
    authoring::tests::tap(&ctx, &mut app, "Help")?;
    for needle in ["Shortcuts", "Commands", "Report a bug"] {
        assert!(paints_text(&ctx, &mut app, needle)?, "Help lists {needle}");
    }
    authoring::tests::tap(&ctx, &mut app, "File")?;
    for needle in [
        "New",
        "Open",
        "Open recent",
        "Save",
        "Import",
        "Export",
        "Copy picture",
        "Generate fabrication files",
        "Project settings",
        "Close project",
    ] {
        assert!(paints_text(&ctx, &mut app, needle)?, "File lists {needle}");
    }
    Ok(())
}

fn menu_item_order(
    ctx: &egui::Context,
    app: &mut App,
    menu: &str,
    labels: &[&str],
) -> Result<Vec<String>, String> {
    authoring::tests::tap(ctx, app, menu)?;
    let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
    let mut seen: Vec<(String, egui::Pos2)> = Vec::new();
    for shape in &output.shapes {
        if let egui::Shape::Text(text) = &shape.shape {
            let word = text.galley.text().to_string();
            if labels.contains(&word.as_str()) {
                seen.push((word, text.pos));
            }
        }
    }
    // The open menu is the left edge most of the wanted words share; the same
    // words elsewhere in the window are not rows of it.
    let column = seen
        .iter()
        .map(|(_, at)| at.x)
        .max_by_key(|x| seen.iter().filter(|(_, o)| (o.x - x).abs() < 1.0).count())
        .ok_or_else(|| format!("{menu} did not open"))?;
    seen.retain(|(_, at)| (at.x - column).abs() < 1.0);
    seen.sort_by(|a, b| a.1.y.total_cmp(&b.1.y));
    Ok(seen.into_iter().map(|(word, _)| word).collect())
}

#[test]
fn a_newcomer_reads_the_final_file_menu_in_order() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let want = [
        "New",
        "Open…",
        "Open recent",
        "Save",
        "Save as…",
        "Compare with another design…",
        "Import",
        "Export",
        "Copy picture",
        "Generate fabrication files",
        "Project settings…",
        "Close project",
    ];
    let order = menu_item_order(&ctx, &mut app, "File", &want)?;
    assert_eq!(
        order,
        want.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
        "File menu order"
    );
    Ok(())
}

#[test]
fn a_newcomer_reads_the_final_edit_menu_in_order() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let want = [
        "Undo",
        "Redo",
        "Cut",
        "Copy",
        "Paste",
        "Delete",
        "Renumber parts",
        "Rules and checks…",
        "Update board from schematic",
        "Preferences",
    ];
    let order = menu_item_order(&ctx, &mut app, "Edit", &want)?;
    assert_eq!(
        order,
        want.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
        "Edit menu order"
    );
    Ok(())
}

#[test]
fn a_newcomer_reopens_a_recent_project_from_the_file_menu() -> Result<(), String> {
    struct IsolatedRecents {
        config: pcbcraft_engine::user_config::UserConfig,
        dir: tempfile::TempDir,
    }
    impl IsolatedRecents {
        fn new() -> Result<Self, String> {
            let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
            let config =
                pcbcraft_engine::user_config::UserConfig::in_folder(dir.path().join("config"));
            pcbcraft_engine::recents::clear_recent_paths(&config);
            Ok(Self { config, dir })
        }
        fn file(&self, name: &str) -> String {
            self.dir.path().join(name).to_string_lossy().into_owned()
        }
    }
    let recents = IsolatedRecents::new()?;
    let shared = super::support::session_with(&recents.config);
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let alpha = recents.file("alpha.pcbcraft");
    let beta = recents.file("beta.pcbcraft");
    for file in [&alpha, &beta] {
        app.path = file.clone();
        if !app.tool_call("save", json!({"path": file})) {
            return Err(format!("could not save {file}: {}", app.message));
        }
    }
    app.path = beta.clone();
    if !app.tool_call("open", json!({"path": &beta})) {
        return Err(format!("could not open beta: {}", app.message));
    }
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "File")?;
    authoring::tests::tap(&ctx, &mut app, "Open recent")?;
    authoring::tests::tap(&ctx, &mut app, &alpha)?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(app.path, alpha, "the recent path opened: {}", app.message);
    assert!(
        !app.project.components.is_empty(),
        "alpha loaded parts: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_cuts_and_deletes_from_the_edit_menu_and_undoes_both() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.change_tab(Tab::Schematic);
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let id = app.project.components[0].id;
    app.set_selection(vec![id]);
    let before = app.project.components.len();
    authoring::tests::tap(&ctx, &mut app, "Edit")?;
    authoring::tests::tap(&ctx, &mut app, "Cut")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(
        app.project.components.len(),
        before - 1,
        "cut removes the part: {}",
        app.message
    );
    assert!(app.edit.clip.is_some(), "cut copies to the clipboard");
    app.tool_call("undo", json!({}));
    assert_eq!(
        app.project.components.len(),
        before,
        "one undo restores the part"
    );
    app.set_selection(vec![id]);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "Edit")?;
    authoring::tests::tap(&ctx, &mut app, "Delete")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(
        app.project.components.len(),
        before - 1,
        "delete removes the part: {}",
        app.message
    );
    app.tool_call("undo", json!({}));
    assert_eq!(
        app.project.components.len(),
        before,
        "one undo after delete restores the part"
    );
    Ok(())
}

#[test]
fn a_newcomer_cuts_a_part_with_the_keyboard() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.change_tab(Tab::Schematic);
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let id = app.project.components[0].id;
    app.set_selection(vec![id]);
    let before = app.project.components.len();
    // Ctrl+X reaches the app as the platform's cut event.
    frame(
        &ctx,
        &mut app,
        vec![egui::Event::Cut],
        egui::Modifiers::NONE,
    );
    assert_eq!(
        app.project.components.len(),
        before - 1,
        "cut removes the part: {}",
        app.message
    );
    assert!(app.edit.clip.is_some(), "cut copies to the clipboard");
    Ok(())
}

#[test]
fn a_newcomer_generates_fabrication_files_from_the_file_menu() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.run(
        "artifact.add",
        json!({"name": "Top copper plot", "kind": "copper_plot", "path": "pcb-F.Cu.gbr", "layers": ["F.Cu"]}),
    );
    app.refresh();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "File")?;
    authoring::tests::tap(&ctx, &mut app, "Generate fabrication files")?;
    super::export::confirm_fabrication_export_if_blocked(&ctx, &mut app)?;
    assert!(
        app.project
            .artifacts
            .iter()
            .all(|a| a.generated_hash.is_some()),
        "every artifact is current: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_closes_the_project_and_lands_on_the_start_screen() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let path = dir
        .path()
        .join("close.pcbcraft")
        .to_string_lossy()
        .into_owned();
    app.path = path.clone();
    if !app.tool_call("save", json!({"path": &path})) {
        return Err(format!("could not save before close: {}", app.message));
    }
    app.home_open = false;
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "File")?;
    authoring::tests::tap(&ctx, &mut app, "Close project")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(app.home_open, "Close project shows the start screen");
    assert!(
        app.project.components.is_empty(),
        "the project is blank: {}",
        app.message
    );
    Ok(())
}

/// Walk the accesskit tree and check that no menu contains a text input.
fn menu_has_no_text_inputs(menu_name: &str, output: &egui::FullOutput) -> Result<(), String> {
    let Some(update) = &output.platform_output.accesskit_update else {
        return Err("no accesskit update".to_owned());
    };

    // Build parent map: child -> parent
    let mut parent: std::collections::HashMap<u64, u64> = std::collections::HashMap::new();
    for (id, node) in &update.nodes {
        for child in node.children() {
            parent.insert(child.0, id.0);
        }
    }

    // Find menu nodes (the open menu popup)
    let menu_ids: Vec<u64> = update
        .nodes
        .iter()
        .filter(|(_, node)| node.role() == egui::accesskit::Role::Menu)
        .map(|(id, _)| id.0)
        .collect();

    if menu_ids.is_empty() {
        // No open menu yet; nothing to check
        return Ok(());
    }

    // Check each text input node
    for (id, node) in &update.nodes {
        if node.role() != egui::accesskit::Role::TextInput
            && node.role() != egui::accesskit::Role::MultilineTextInput
        {
            continue;
        }

        // Walk up ancestors
        let mut current = Some(id.0);
        let name = node.label().unwrap_or_default().trim().to_owned();
        let mut in_menu = false;
        while let Some(node_id) = current {
            if menu_ids.contains(&node_id) {
                in_menu = true;
                break;
            }
            current = parent.get(&node_id).copied();
        }

        if in_menu {
            return Err(format!("menu {menu_name} contains a text input: {name}"));
        }
    }
    Ok(())
}

#[test]
fn a_newcomer_finds_no_text_input_in_the_menus() -> Result<(), String> {
    let (ctx, mut app) = practice_app();
    for menu in ["File", "Edit", "Help"] {
        authoring::tests::tap(&ctx, &mut app, menu)?;
        let out = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        menu_has_no_text_inputs(menu, &out)?;
        frame(
            &ctx,
            &mut app,
            vec![key(egui::Key::Escape)],
            egui::Modifiers::NONE,
        );
    }
    Ok(())
}

#[test]
fn a_newcomer_cannot_undo_before_the_first_edit() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    let ctx = egui::Context::default();
    authoring::tests::tap(&ctx, &mut app, "Edit")?;
    authoring::tests::tap(&ctx, &mut app, "Undo")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        !app.message.starts_with("Undid"),
        "Undo is greyed out with nothing to undo: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_reads_plain_tool_names_and_closes_and_reopens_a_view() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let ctx = egui::Context::default();
    authoring::tests::tap(&ctx, &mut app, "Layout")?;
    for word in ["Select", "Move", "Route", "Via", "Zone", "More"] {
        assert!(paints_text(&ctx, &mut app, word)?, "the strip says {word}");
    }
    // The tools of other work wait in the More menu, under their plain names.
    authoring::tests::tap(&ctx, &mut app, "More")?;
    for word in ["Outline", "Text"] {
        assert!(paints_text(&ctx, &mut app, word)?, "More lists {word}");
    }
    frame(
        &ctx,
        &mut app,
        vec![key(egui::Key::Escape)],
        egui::Modifiers::NONE,
    );
    tap_strip(&ctx, &mut app, "icon:tool-words")?;
    assert!(
        matches!(app.tool, Tool::DrawLayer) && app.art_shape == DrawShape::Words,
        "the strip offers the Text tool"
    );
    for cryptic in ["Sel", "Mv", "Rt", "Ln", "Bx", "Cr", "Pl", "Tx"] {
        assert!(text_row(&ctx, &mut app, cryptic).is_none(), "no {cryptic}");
    }
    authoring::tests::open_page(&ctx, &mut app, "Rules")?;
    assert!(
        matches!(app.tab, Tab::Analyze) && app.analyze.entry == analyze::Entry::RuleSets,
        "View > Rules opens Analyze > Rule sets"
    );
    authoring::tests::tap(&ctx, &mut app, "Files")?;
    assert!(
        !paints_text(&ctx, &mut app, "Library sources")?,
        "the Files page has no Library sources control"
    );
    Ok(())
}

#[test]
fn a_newcomer_draws_from_the_tool_strip() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "Layout")?;
    // Create a cut layer to draw on.
    app.tool_call("board.layer_add", json!({"name": "Cut", "kind": "cut"}));
    app.refresh();
    let layer = app
        .project
        .board
        .user_layers
        .iter()
        .find(|l| l.name == "Cut")
        .map(|l| l.id)
        .ok_or("the cut layer should be added")?;
    // Pick the layer in the Layers tree so drawing goes onto it.
    app.tree.expanded.insert("user".to_owned());
    press_on(
        &ctx,
        &mut app,
        &format!("user/art:{layer}"),
        egui::Key::Enter,
    );
    assert!(
        scrolled_to(&ctx, &mut app, "Cut")?,
        "the Cut layer row is highlighted: {}",
        app.message
    );
    tap_strip(&ctx, &mut app, "icon:tool-line")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        matches!(app.tool, Tool::DrawLayer) && app.art_shape == DrawShape::Line,
        "tapping Line in the strip arms the line tool"
    );
    assert!(
        scrolled_to(&ctx, &mut app, "Line")?,
        "shape options appear in Properties: {}",
        app.message
    );
    // Two clicks draw a line on the Cut layer.
    let before = app
        .project
        .board
        .user_layers
        .iter()
        .find(|l| l.id == layer)
        .map(|l| l.shapes.len())
        .ok_or("the cut layer should still exist")?;
    app.canvas_click(Point::new(10.0, 10.0), 10.0);
    app.canvas_click(Point::new(30.0, 14.0), 10.0);
    app.refresh();
    let after = app
        .project
        .board
        .user_layers
        .iter()
        .find(|l| l.id == layer)
        .map(|l| l.shapes.len())
        .ok_or("the cut layer should still exist")?;
    assert_eq!(
        after,
        before + 1,
        "one line shape was added to the Cut layer: {}",
        app.message
    );
    // The shape is a Line whose two ends are not the same.
    let layer_shapes = app
        .project
        .board
        .user_layers
        .iter()
        .find(|l| l.id == layer)
        .map(|l| l.shapes.as_slice())
        .ok_or("the cut layer should still exist")?;
    let shape = &layer_shapes[before];
    match shape {
        pcbcraft_doc::ArtShape::Line { start, end } => {
            let d = start.distance(*end);
            assert!(
                d > 5.0,
                "the drawn line has two different ends, about 10 mm apart: {d}"
            );
        }
        _ => {
            return Err("the shape added should be a Line".to_owned());
        }
    }
    Ok(())
}

// A newcomer opens the Schematic page, arms the line tool, clicks twice to
// draw a line, then arms the polygon tool, clicks four times to close a
// triangle, and sees both shapes on the sheet.
#[test]
fn a_newcomer_draws_a_schematic_line_and_polygon() -> Result<(), String> {
    use crate::sheet_shape_tool::SheetShapeKind;
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let ctx = egui::Context::default();
    app.tab = Tab::Schematic;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let before = app
        .project
        .graphics
        .iter()
        .filter(|g| g.layer == "schematic")
        .count();
    app.tool = Tool::SheetShape(SheetShapeKind::Line);
    app.sheet_shape_start = None;
    app.sheet_shape_points.clear();
    app.canvas_click(Point::new(10.0, 10.0), 10.0);
    app.canvas_click(Point::new(14.0, 10.0), 10.0);
    app.sheet_shape_points.clear();
    app.tool = Tool::SheetShape(SheetShapeKind::Polygon);
    app.canvas_click(Point::new(10.0, 20.0), 10.0);
    app.canvas_click(Point::new(14.0, 20.0), 10.0);
    app.canvas_click(Point::new(12.0, 24.0), 10.0);
    app.canvas_click(Point::new(10.0, 20.0), 10.0);
    app.refresh();
    assert_eq!(
        app.project
            .graphics
            .iter()
            .filter(|g| g.layer == "schematic")
            .count(),
        before + 2,
        "the newcomer sees a line and a closed polygon on the sheet: {}",
        app.message
    );
    assert!(
        app.project.graphics.iter().any(|g| g.layer == "schematic"
            && g.shape == "line"
            && g.outline().unwrap_or_default().len() == 2),
        "the line graphic is on the sheet with two ends: {}",
        app.message
    );
    assert!(
        app.project.graphics.iter().any(|g| g.layer == "schematic"
            && g.shape == "polygon"
            && g.outline().unwrap_or_default().len() >= 3),
        "the polygon graphic is on the sheet with at least three corners: {}",
        app.message
    );
    let png = pcbcraft_io::preview_png(&app.project, "schematic")
        .map_err(|e| format!("the schematic plot should succeed: {e}"))?;
    assert!(
        png.len() > 100
            && png.first().copied() == Some(0x89)
            && png.get(1).copied() == Some(b'P')
            && png.get(2).copied() == Some(b'N')
            && png.get(3).copied() == Some(b'G'),
        "the plot of the sheet is a picture that shows the new shapes"
    );
    Ok(())
}

#[test]
fn a_newcomer_boxes_a_block_of_the_schematic_and_names_it() -> Result<(), String> {
    use super::modifiers::{click, drag, screen_of};
    use super::support::{tap_strip, type_into};
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let ctx = egui::Context::default();
    app.change_tab(Tab::Schematic);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let parts: Vec<Point> = app
        .project
        .components
        .iter()
        .take(3)
        .map(|c| c.position)
        .collect();
    let (min_x, max_x) = parts
        .iter()
        .map(|p| p.x)
        .fold((f64::MAX, f64::MIN), |(lo, hi), x| (lo.min(x), hi.max(x)));
    let (min_y, max_y) = parts
        .iter()
        .map(|p| p.y)
        .fold((f64::MAX, f64::MIN), |(lo, hi), y| (lo.min(y), hi.max(y)));
    let margin = 6.0;
    let corner_a = Point::new(min_x - margin, min_y - margin);
    let corner_b = Point::new(max_x + margin, max_y + margin);
    let before = app
        .project
        .graphics
        .iter()
        .filter(|g| g.layer == "schematic")
        .count();
    tap_strip(&ctx, &mut app, "icon:tool-box")?;
    assert!(
        matches!(
            app.tool,
            Tool::SheetShape(crate::sheet_shape_tool::SheetShapeKind::Rect)
        ),
        "Box arms the sheet rectangle tool: {}",
        app.message
    );
    let (from_screen, to_screen) = (screen_of(&app, corner_a), screen_of(&app, corner_b));
    drag(
        &ctx,
        &mut app,
        from_screen,
        to_screen,
        egui::Modifiers::NONE,
    );
    let rect = app
        .project
        .graphics
        .iter()
        .find(|g| g.layer == "schematic" && g.shape == "rect")
        .ok_or_else(|| format!("a rectangle frames the parts: {}", app.message))?;
    let snapped_a = crate::canvas::snap(corner_a);
    let snapped_b = crate::canvas::snap(corner_b);
    let (lo_x, hi_x) = (snapped_a.x.min(snapped_b.x), snapped_a.x.max(snapped_b.x));
    let (lo_y, hi_y) = (snapped_a.y.min(snapped_b.y), snapped_a.y.max(snapped_b.y));
    assert_eq!(
        rect.points.as_slice(),
        &[snapped_a, snapped_b],
        "the box uses the dragged corners on the sheet"
    );
    for part in &parts {
        assert!(
            part.x >= lo_x && part.x <= hi_x && part.y >= lo_y && part.y <= hi_y,
            "each sample part sits inside the box"
        );
    }
    tap_strip(&ctx, &mut app, "icon:tool-text")?;
    let note_at = Point::new(corner_a.x, corner_a.y - 4.0);
    let screen = super::modifiers::screen_of(&app, note_at);
    click(&ctx, &mut app, screen, egui::Modifiers::NONE);
    type_into(&ctx, &mut app, "textinput:Sheet text", "Power block")?;
    assert!(
        app.project
            .graphics
            .iter()
            .any(|g| { g.layer == "schematic" && g.shape == "text" && g.text == "Power block" }),
        "the heading sits on the sheet: {}",
        app.message
    );
    assert!(
        app.project
            .graphics
            .iter()
            .filter(|g| g.layer == "schematic")
            .count()
            >= before + 2,
        "both shapes are on the sheet"
    );
    let svg = pcbcraft_io::svg(&app.project, "schematic")
        .map_err(|e| format!("the schematic plot should succeed: {e}"))?;
    assert!(
        svg.contains("Power block"),
        "the vector plot names the block"
    );
    assert!(
        svg.contains(&format!("{},{}", snapped_a.x, snapped_a.y))
            && svg.contains(&format!("{},{}", snapped_b.x, snapped_b.y)),
        "the vector plot draws the box at the dragged corners"
    );
    Ok(())
}

// A newcomer opens the Schematic page, arms the circle tool, clicks twice to
// draw a 2 mm circle, then arms the arc tool, clicks three times to draw an
// arc, and sees both shapes on the sheet.
#[test]
fn a_newcomer_draws_a_schematic_circle_and_arc() -> Result<(), String> {
    use crate::sheet_shape_tool::SheetShapeKind;
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let ctx = egui::Context::default();
    app.tab = Tab::Schematic;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.tool = Tool::SheetShape(SheetShapeKind::Circle);
    app.sheet_shape_start = None;
    app.sheet_shape_points.clear();
    app.canvas_click(Point::new(30.0, 10.0), 10.0);
    app.canvas_click(Point::new(32.0, 10.0), 10.0);
    app.sheet_shape_points.clear();
    app.tool = Tool::SheetShape(SheetShapeKind::Arc);
    app.canvas_click(Point::new(30.0, 20.0), 10.0);
    app.canvas_click(Point::new(31.0, 22.0), 10.0);
    app.canvas_click(Point::new(32.0, 20.0), 10.0);
    app.refresh();
    assert!(
        app.project
            .graphics
            .iter()
            .any(|g| g.layer == "schematic" && g.shape == "circle"),
        "the circle graphic is on the sheet: {}",
        app.message
    );
    assert!(
        app.project.graphics.iter().any(|g| g.layer == "schematic"
            && g.shape == "arc"
            && g.outline().unwrap_or_default().len() >= 2),
        "the arc graphic is on the sheet with at least two ends: {}",
        app.message
    );
    let png = pcbcraft_io::preview_png(&app.project, "schematic")
        .map_err(|e| format!("the schematic plot should succeed: {e}"))?;
    assert!(
        png.len() > 100
            && png.first().copied() == Some(0x89)
            && png.get(1).copied() == Some(b'P')
            && png.get(2).copied() == Some(b'N')
            && png.get(3).copied() == Some(b'G'),
        "the plot of the sheet is a picture that shows the new shapes"
    );
    Ok(())
}

#[test]
fn a_newcomer_narrows_the_window_and_the_canvas_buttons_stay_inside() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.select(Some(app.project.components[0].id));
    for width in [1440.0_f32, 1000.0] {
        let ctx = egui::Context::default();
        for _ in 0..4 {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        egui::Pos2::ZERO,
                        Vec2::new(width, 940.0),
                    )),
                    ..Default::default()
                },
                |ui| app.show(ui),
            );
            output.textures_delta.clear();
        }
        let ids: &[&str] = if width >= 1440.0 {
            &["canvas-fit", "handle-rotate"]
        } else {
            &["canvas-fit"]
        };
        for id in ids.iter().copied() {
            let rect = app
                .icon_rects()
                .get(id)
                .copied()
                .ok_or_else(|| format!("{id} was not drawn at width {width}"))?;
            let aside = if width >= 1440.0 { 280.0 } else { 0.0 };
            assert!(
                rect.min.x >= 0.0 && rect.max.x <= width - aside,
                "{id} stays on the canvas at width {width}: {rect:?}"
            );
        }
    }
    Ok(())
}

#[test]
fn a_newcomer_widens_the_right_dock_and_the_canvas_buttons_move_with_it() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.select(Some(app.project.components[0].id));

    let width = 1440.0_f32;
    let height = 940.0_f32;
    let ctx = egui::Context::default();
    let rule = crate::aside::aside_widths(width, false);

    let settle = |ctx: &egui::Context, app: &mut App| {
        for _ in 0..5 {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        egui::Pos2::ZERO,
                        Vec2::new(width, height),
                    )),
                    ..Default::default()
                },
                |ui| app.show(ui),
            );
            output.textures_delta.clear();
        }
    };
    // A dock width the person dragged to is saved with the panel, as the drag does.
    let drag_to = |ctx: &egui::Context, dock: f32| {
        let saved = egui::containers::panel::PanelState {
            outer_rect: Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(dock, height)),
        };
        ctx.data_mut(|d| d.insert_persisted(egui::Id::new("inspector"), saved));
    };
    let fit = |app: &App, what: &str| {
        app.icon_rects()
            .get("canvas-fit")
            .copied()
            .ok_or(format!("canvas-fit was not drawn at {what} dock width"))
    };
    let icons_inside_canvas = |app: &App, label: &str| -> Result<(), String> {
        let canvas = app.canvas_rect;
        for id in ["canvas-fit", "handle-move", "handle-rotate"] {
            let icon = app
                .icon_rects()
                .get(id)
                .copied()
                .ok_or_else(|| format!("{id} was not drawn at {label} dock width"))?;
            assert!(
                canvas.min.x <= icon.min.x
                    && canvas.min.y <= icon.min.y
                    && icon.max.x <= canvas.max.x
                    && icon.max.y <= canvas.max.y,
                "{id} lies fully inside the canvas at {label}: icon {icon:?} canvas {canvas:?}"
            );
        }
        Ok(())
    };

    settle(&ctx, &mut app);
    let fit_default = fit(&app, "default")?;

    drag_to(&ctx, rule.right_max);
    settle(&ctx, &mut app);
    let fit_wide = fit(&app, "widened")?;
    assert!(
        fit_wide.max.x <= fit_default.max.x - 30.0,
        "canvas-fit moved left when the right dock widened: default {fit_default:?} vs wide {fit_wide:?}"
    );
    icons_inside_canvas(&app, "widened to the maximum")?;

    drag_to(&ctx, rule.right_min);
    settle(&ctx, &mut app);
    let fit_min = fit(&app, "minimum")?;
    icons_inside_canvas(&app, "narrowed to the minimum")?;
    assert!(
        fit_min.max.x > fit_wide.max.x,
        "canvas-fit moved back right when the dock narrowed: wide {fit_wide:?} vs min {fit_min:?}"
    );
    Ok(())
}

/// Space-drag on the canvas, matching the pan gesture in `canvas.rs`.
fn pan_canvas_drag(ctx: &egui::Context, app: &mut App, from: egui::Pos2, to: egui::Pos2) {
    let space = |pressed: bool| egui::Event::Key {
        key: egui::Key::Space,
        physical_key: Some(egui::Key::Space),
        pressed,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    let button = |pos: egui::Pos2, pressed: bool| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    frame(ctx, app, vec![space(true)], egui::Modifiers::NONE);
    frame(
        ctx,
        app,
        vec![egui::Event::PointerMoved(from), button(from, true)],
        egui::Modifiers::NONE,
    );
    frame(
        ctx,
        app,
        vec![egui::Event::PointerMoved(to), button(to, false)],
        egui::Modifiers::NONE,
    );
    frame(ctx, app, vec![space(false)], egui::Modifiers::NONE);
    frame(ctx, app, vec![], egui::Modifiers::NONE);
}

#[test]
fn a_newcomer_opens_appearance_without_changing_saved_dock_widths() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));

    let width = 1440.0_f32;
    let height = 940.0_f32;
    let ctx = egui::Context::default();
    let rule = crate::aside::aside_widths(width, false);
    let dock = (rule.right_default + 48.0).min(rule.right_max);
    let library_left = (rule.left_default + 52.0).min(rule.left_max);
    let panel = |width: f32| egui::containers::panel::PanelState {
        outer_rect: Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(width, height)),
    };
    ctx.data_mut(|d| {
        d.insert_persisted(egui::Id::new(crate::aside::INSPECTOR_ID), panel(dock));
        d.insert_persisted(
            egui::Id::new(crate::aside::LEFT_LIBRARY_ID),
            panel(library_left),
        );
    });

    for _ in 0..5 {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(width, height),
                )),
                ..Default::default()
            },
            |ui| app.show(ui),
        );
        output.textures_delta.clear();
    }
    let before_right = crate::aside::loaded_panel_width(&ctx, crate::aside::INSPECTOR_ID)
        .ok_or("the right aside should have a saved width")?;
    let before_library_left = crate::aside::loaded_panel_width(&ctx, crate::aside::LEFT_LIBRARY_ID)
        .ok_or("the library left aside should have a saved width")?;

    app.open_preferences(crate::preferences::TAB_APPEARANCE);
    for _ in 0..8 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    app.prefs_ui.open = false;

    for _ in 0..3 {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(width, height),
                )),
                ..Default::default()
            },
            |ui| app.show(ui),
        );
        output.textures_delta.clear();
    }
    let after_right = crate::aside::loaded_panel_width(&ctx, crate::aside::INSPECTOR_ID)
        .ok_or("the right aside should still have a saved width")?;
    let after_library_left = crate::aside::loaded_panel_width(&ctx, crate::aside::LEFT_LIBRARY_ID)
        .ok_or("the library left aside should still have a saved width")?;
    assert!(
        (after_right - before_right).abs() < 0.5,
        "opening Appearance must not change the right dock width: before {before_right}, after {after_right}"
    );
    assert!(
        (after_library_left - before_library_left).abs() < 0.5,
        "opening Appearance on the schematic must not copy the drawing left width onto the library aside: before {before_library_left}, after {after_library_left}"
    );
    Ok(())
}

#[test]
fn a_newcomer_widens_the_right_dock_without_dragging() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));

    let width = 1440.0_f32;
    let height = 940.0_f32;
    let ctx = egui::Context::default();
    for _ in 0..5 {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(width, height),
                )),
                ..Default::default()
            },
            |ui| app.show(ui),
        );
        output.textures_delta.clear();
    }
    let before = crate::aside::loaded_panel_width(&ctx, crate::aside::INSPECTOR_ID)
        .unwrap_or_else(|| crate::aside::aside_widths(width, false).right_default);

    app.open_preferences(crate::preferences::TAB_APPEARANCE);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "Wider right")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.prefs_ui.open = false;

    for _ in 0..5 {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(width, height),
                )),
                ..Default::default()
            },
            |ui| app.show(ui),
        );
        output.textures_delta.clear();
    }
    let after = crate::aside::loaded_panel_width(&ctx, crate::aside::INSPECTOR_ID)
        .ok_or("the right aside should have a saved width")?;
    assert!(
        after >= before + crate::aside::DOCK_WIDTH_STEP - 1.0,
        "Preferences widened the right dock from {before} to {after} without a drag"
    );
    Ok(())
}

#[test]
fn a_newcomer_tunes_both_side_docks_from_appearance() -> Result<(), String> {
    let _tall = TallScope::enter();
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));

    let width = 1440.0_f32;
    let height = 940.0_f32;
    let ctx = egui::Context::default();
    let rule = crate::aside::aside_widths(width, false);
    for _ in 0..5 {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(width, height),
                )),
                ..Default::default()
            },
            |ui| app.show(ui),
        );
        output.textures_delta.clear();
    }

    app.open_preferences(crate::preferences::TAB_APPEARANCE);
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }

    let typed_right = (rule.right_default + 32.0).round() as i32;
    type_into(
        &ctx,
        &mut app,
        "spinbutton:Right aside width",
        &typed_right.to_string(),
    )?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let after_type = crate::aside::loaded_panel_width(&ctx, crate::aside::INSPECTOR_ID)
        .ok_or("the right aside should have a saved width after typing")?;
    assert!(
        (after_type - typed_right as f32).abs() < 1.0,
        "typing the right width should persist: wanted {typed_right}, got {after_type}"
    );

    authoring::tests::tap(&ctx, &mut app, "Narrower right")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let after_narrow_right = crate::aside::loaded_panel_width(&ctx, crate::aside::INSPECTOR_ID)
        .ok_or("the right aside should still have a saved width")?;
    assert!(
        after_narrow_right <= after_type - crate::aside::DOCK_WIDTH_STEP + 1.0,
        "Narrower right should shrink the dock: {after_type} to {after_narrow_right}"
    );

    let typed_left = (rule.left_default + 28.0).round() as i32;
    type_into(
        &ctx,
        &mut app,
        "spinbutton:Left aside width",
        &typed_left.to_string(),
    )?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let after_type_left = crate::aside::loaded_panel_width(&ctx, crate::aside::LEFT_ASIDE_ID)
        .ok_or("the drawing left aside should have a saved width after typing")?;
    assert!(
        (after_type_left - typed_left as f32).abs() < 1.0,
        "typing the left width should persist: wanted {typed_left}, got {after_type_left}"
    );

    authoring::tests::tap(&ctx, &mut app, "Wider left")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let after_wider_left = crate::aside::loaded_panel_width(&ctx, crate::aside::LEFT_ASIDE_ID)
        .ok_or("the drawing left aside should have a saved width after Wider left")?;
    assert!(
        after_wider_left >= after_type_left + crate::aside::DOCK_WIDTH_STEP - 1.0,
        "Wider left should grow the dock: {after_type_left} to {after_wider_left}"
    );

    authoring::tests::tap(&ctx, &mut app, "Narrower left")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let after_narrow_left = crate::aside::loaded_panel_width(&ctx, crate::aside::LEFT_ASIDE_ID)
        .ok_or("the drawing left aside should have a saved width after Narrower left")?;
    assert!(
        after_narrow_left <= after_wider_left - crate::aside::DOCK_WIDTH_STEP + 1.0,
        "Narrower left should shrink the dock: {after_wider_left} to {after_narrow_left}"
    );

    app.prefs_ui.open = false;
    for _ in 0..5 {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(width, height),
                )),
                ..Default::default()
            },
            |ui| app.show(ui),
        );
        output.textures_delta.clear();
    }
    let after_left = crate::aside::loaded_panel_width(&ctx, crate::aside::LEFT_ASIDE_ID)
        .ok_or("the drawing left aside should have a saved width")?;
    assert!(
        (after_left - typed_left as f32).abs() < 1.5,
        "the left dock width should match what was typed after the step buttons: wanted {typed_left}, got {after_left}"
    );
    Ok(())
}

#[test]
fn a_newcomer_pans_near_the_right_edge_and_the_selection_handles_flip_left() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.select(Some(app.project.components[0].id));
    let ctx = egui::Context::default();
    for _ in 0..5 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let part = app.project.components[0].position;
    let screen = app.schematic.screen(part, app.canvas_rect);
    let move_default = app
        .icon_rects()
        .get("handle-move")
        .copied()
        .ok_or("handle-move was not drawn before the pan")?;
    assert!(
        move_default.min.x > screen.x,
        "handles sit to the right of the part before the pan: part {screen:?} move {move_default:?}"
    );

    let canvas = app.canvas_rect;
    let center = canvas.center();
    for _ in 0..24 {
        let at = app.schematic.screen(part, app.canvas_rect);
        if at.x > canvas.right() - 72.0 && canvas.contains(at) {
            break;
        }
        pan_canvas_drag(&ctx, &mut app, center, center - Vec2::new(90.0, 0.0));
    }
    let screen = app.schematic.screen(part, app.canvas_rect);
    assert!(
        screen.x > canvas.right() - 72.0 && canvas.contains(screen),
        "the selected part sits near the right edge inside the canvas: {screen:?} in {canvas:?}"
    );
    let move_left = app
        .icon_rects()
        .get("handle-move")
        .copied()
        .ok_or("handle-move was not drawn after the pan")?;
    let rotate_left = app
        .icon_rects()
        .get("handle-rotate")
        .copied()
        .ok_or("handle-rotate was not drawn after the pan")?;
    assert!(
        move_left.max.x <= screen.x && rotate_left.max.x <= screen.x,
        "both handles flipped to the left of the part: part {screen:?} move {move_left:?} rotate {rotate_left:?}"
    );
    for (id, icon) in [("handle-move", move_left), ("handle-rotate", rotate_left)] {
        assert!(
            canvas.min.x <= icon.min.x
                && canvas.min.y <= icon.min.y
                && icon.max.x <= canvas.max.x
                && icon.max.y <= canvas.max.y,
            "{id} stays fully inside the canvas after the pan: icon {icon:?} canvas {canvas:?}"
        );
    }
    Ok(())
}

fn key(key: egui::Key) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: Some(key),
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }
}
fn practice_app() -> (egui::Context, App) {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    (ctx, app)
}
/// Press Tab until the named control holds focus; the order it took is
/// returned so a story can say what a keyboard user walks past.
fn tab_to(ctx: &egui::Context, app: &mut App, name: &str) -> Result<Vec<String>, String> {
    let mut seen = Vec::new();
    for _ in 0..250 {
        let out = frame(ctx, app, vec![key(egui::Key::Tab)], egui::Modifiers::NONE);
        if let Some(label) = a11y::audit::focused_name(ctx, &out) {
            seen.push(label.clone());
            if label == name {
                return Ok(seen);
            }
        }
    }
    Err(format!("Tab never reached {name}; it passed {seen:?}"))
}

#[test]
fn a_newcomer_opens_settings_from_the_app_bar_with_the_keyboard_only() -> Result<(), String> {
    let (ctx, mut app) = practice_app();
    let seen = tab_to(&ctx, &mut app, "Edit")?;
    assert_eq!(
        seen.first().map(String::as_str),
        Some("PCBCraft start screen"),
        "the first stop is the app name: {seen:?}"
    );
    assert!(
        seen.iter().any(|n| n == "File") && seen.iter().any(|n| n == "Edit"),
        "the app bar menus come in reading order: {seen:?}"
    );
    let shown = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        shown.shapes.iter().any(|s| matches!(&s.shape,
            egui::Shape::Rect(r) if r.stroke.width >= 2.0 && r.stroke.color == app.accent())),
        "the focused control wears a visible ring"
    );
    frame(
        &ctx,
        &mut app,
        vec![key(egui::Key::Enter)],
        egui::Modifiers::NONE,
    );
    let more = tab_to(&ctx, &mut app, "Preferences")?;
    assert!(
        more.iter().any(|n| n == "Preferences"),
        "the Edit menu items are reachable: {more:?}"
    );
    frame(
        &ctx,
        &mut app,
        vec![key(egui::Key::Enter)],
        egui::Modifiers::NONE,
    );
    assert!(app.prefs_ui.open, "Enter presses it: {}", app.message);
    Ok(())
}

#[test]
fn no_checks_tab_remains() -> Result<(), String> {
    use super::super::theme;
    use super::super::tour::anchor;
    let (ctx, mut app) = practice_app();
    for id in [
        "shell.tab.files",
        "shell.tab.schematic",
        "shell.tab.layout",
        "shell.tab.analyze",
        "shell.tab.manufacture",
        "shell.tab.library",
    ] {
        anchor::lookup(&ctx, id).ok_or_else(|| format!("the tab row is missing {id}"))?;
    }
    assert!(
        anchor::lookup(&ctx, "shell.tab.checks").is_none(),
        "there must be no Checks workbench tab anchor"
    );
    assert!(
        reject_retired_startup_tab(Some("checks")).is_err(),
        "--tab checks is no longer accepted"
    );
    let tab_row_top = App::APP_BAR_HEIGHT;
    let tab_row_bottom = tab_row_top + theme::BAR_HEIGHT;
    let checks = t!("docks.workbench_tabs.checks");
    let row = text_row(&ctx, &mut app, &checks);
    assert!(
        row.is_none_or(|y| y < tab_row_top || y > tab_row_bottom),
        "the workbench tab row must not paint {checks}"
    );
    let _ = ctx;
    Ok(())
}

#[test]
fn a_newcomer_sees_library_after_manufacture_in_the_tab_bar() -> Result<(), String> {
    use super::super::tour::anchor;
    let (ctx, mut app) = practice_app();
    let order = [
        ("shell.tab.files", Tab::Files),
        ("shell.tab.schematic", Tab::Schematic),
        ("shell.tab.layout", Tab::Pcb),
        ("shell.tab.analyze", Tab::Analyze),
        ("shell.tab.manufacture", Tab::PlotFiles),
        ("shell.tab.library", Tab::Library),
    ];
    let mut row: Vec<(&str, f32)> = Vec::new();
    for (id, _) in order {
        let rect = anchor::lookup(&ctx, id).ok_or_else(|| format!("no tab `{id}` in the row"))?;
        row.push((id, rect.center().x));
    }
    let mut left_to_right = row.clone();
    left_to_right.sort_by(|a, b| a.1.total_cmp(&b.1));
    let read: Vec<&str> = left_to_right.iter().map(|(id, _)| *id).collect();
    let want: Vec<&str> = order.iter().map(|(id, _)| *id).collect();
    assert_eq!(
        read, want,
        "the tab row reads Files, Schematic, Layout, Analyze, Manufacture, Library"
    );
    // Click each tab from the far end back, so every click is a real change.
    for (id, tab) in order.iter().rev() {
        let at = anchor::lookup(&ctx, id).ok_or_else(|| format!("no tab `{id}`"))?;
        tap_at(&ctx, &mut app, at.center())?;
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        assert_eq!(
            app.tab, *tab,
            "clicking `{id}` opens its page: {}",
            app.message
        );
    }
    Ok(())
}

#[test]
fn a_newcomer_cycles_the_tabs_with_the_keyboard_and_wraps_library_to_files() -> Result<(), String> {
    let (ctx, mut app) = practice_app();
    tab_to(&ctx, &mut app, "Manufacture")?;
    frame(
        &ctx,
        &mut app,
        vec![key(egui::Key::Space)],
        egui::Modifiers::NONE,
    );
    assert_eq!(
        app.tab,
        Tab::PlotFiles,
        "Space opens Manufacture: {}",
        app.message
    );
    let steps = [
        (egui::Key::ArrowRight, Tab::Library),
        (egui::Key::ArrowRight, Tab::Files),
        (egui::Key::ArrowRight, Tab::Schematic),
        (egui::Key::ArrowLeft, Tab::Files),
        (egui::Key::ArrowLeft, Tab::Library),
        (egui::Key::ArrowLeft, Tab::PlotFiles),
    ];
    for (arrow, want) in steps {
        frame(&ctx, &mut app, vec![key(arrow)], egui::Modifiers::NONE);
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        assert_eq!(
            app.tab, want,
            "{arrow:?} moves to {want:?}: {}",
            app.message
        );
    }
    Ok(())
}

#[test]
fn a_newcomer_reaches_the_view_tabs_with_a_few_tab_presses() -> Result<(), String> {
    let (ctx, mut app) = practice_app();
    app.change_tab(Tab::Pcb);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let view_tabs = [
        "Files",
        "Schematic",
        "Layout",
        "Analyze",
        "Manufacture",
        "Library",
    ];
    let mut presses = 0usize;
    for _ in 0..15 {
        let out = frame(
            &ctx,
            &mut app,
            vec![key(egui::Key::Tab)],
            egui::Modifiers::NONE,
        );
        presses += 1;
        if let Some(label) = a11y::audit::focused_name(&ctx, &out)
            && view_tabs.contains(&label.as_str())
        {
            assert!(
                presses <= 15,
                "the workbench tabs should come early in Tab order; took {presses} presses, path so far included {label}"
            );
            return Ok(());
        }
    }
    Err("Tab did not reach a workbench tab in 15 presses on the Layout page".to_owned())
}

#[test]
fn a_newcomer_switches_view_with_the_keyboard_only() -> Result<(), String> {
    let (ctx, mut app) = practice_app();
    tab_to(&ctx, &mut app, "Layout")?;
    frame(
        &ctx,
        &mut app,
        vec![key(egui::Key::Space)],
        egui::Modifiers::NONE,
    );
    assert_eq!(app.tab, Tab::Pcb, "Space opens the layout: {}", app.message);
    // Tool buttons are reachable too and say what they do, not "tool-route".
    let seen = tab_to(&ctx, &mut app, "Route")?;
    assert!(
        seen.iter().any(|n| n == "Select"),
        "tool names are spoken: {seen:?}"
    );
    Ok(())
}

/// Known unnamed controls, as a count per role: `role | count | #issue | reason`.
const EXEMPTIONS: &str = include_str!("accessible-name-exemptions.txt");

fn prepare_library_sources(ctx: &egui::Context, app: &mut App) -> Result<(), String> {
    TALL_SCREEN.with(|tall| tall.set(true));
    app.change_tab(Tab::Library);
    app.libws.page = library_workspace::Page::Sources;
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    Ok(())
}

fn footprint_editor_with_expanded_pad(ctx: &egui::Context, app: &mut App) -> Result<(), String> {
    prepare_library_sources(ctx, app)?;
    tap_id(ctx, app, "button:New footprint")?;
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(ctx, app, "Pad 1 · Plated through-hole")?;
    Ok(())
}

fn footprint_generate_wizard(ctx: &egui::Context, app: &mut App) -> Result<(), String> {
    prepare_library_sources(ctx, app)?;
    authoring::tests::tap(ctx, app, "Generate footprint")?;
    Ok(())
}

fn layout_with_selected_datum_screen(_ctx: &egui::Context, app: &mut App) -> Result<(), String> {
    app.change_tab(Tab::Pcb);
    let revision = app.revision;
    app.run(
        "board.hole_place",
        json!({"position":{"x":20.0,"y":15.0},"diameter":3.2}),
    );
    if app.revision == revision {
        return Err(format!("board.hole_place: {}", app.message));
    }
    let hole_id = app
        .project
        .board
        .holes
        .first()
        .map(|hole| hole.id)
        .ok_or_else(|| "board.hole_place left no hole".to_owned())?;
    let revision = app.revision;
    app.run("board.datum_add", json!({"name":"MH1","hole":hole_id}));
    if app.revision == revision {
        return Err(format!("board.datum_add: {}", app.message));
    }
    let datum_id = app
        .project
        .board
        .datums
        .first()
        .map(|datum| datum.id)
        .ok_or_else(|| "board.datum_add left no datum".to_owned())?;
    app.select(Some(datum_id));
    Ok(())
}

fn push_named_walk_screen(
    nodes: &mut Vec<(u64, egui::accesskit::Role, String)>,
    label: &str,
    prepare: impl FnOnce(&egui::Context, &mut App) -> Result<(), String>,
) -> Result<(), String> {
    let (ctx, mut app) = practice_app();
    prepare(&ctx, &mut app)?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let out = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let screen_nodes = accesskit_nodes(&out);
    if screen_nodes.is_empty() {
        return Err(format!("{label} exposes no controls to a screen reader"));
    }
    nodes.extend(screen_nodes);
    TALL_SCREEN.with(|tall| tall.set(false));
    Ok(())
}

/// Every screen a person can reach without typing: each main tab, the start
/// page, the library footprint editor and wizard, and a selected layout datum.
///
/// Why: combo boxes in those screens were already named but never drawn in the
/// walk, so a regression would not fail CI.
///
/// # Rules
/// - Each screen gets two frames; an empty node list is an error.
///
/// # Dependencies
/// - crates/ui-egui/src/e2e/support.rs (`practice_app`, `frame`, `accesskit_nodes`)
///
/// # Do not
/// - Add a screen that only appears after typing in a text field.
fn named_walk_nodes() -> Result<Vec<(u64, egui::accesskit::Role, String)>, String> {
    let mut nodes = Vec::new();
    for lower in [0u8, 1u8] {
        for tab in [
            Tab::Files,
            Tab::Schematic,
            Tab::Pcb,
            Tab::Board3d,
            Tab::Analyze,
            Tab::Settings,
        ] {
            let (ctx, mut app) = practice_app();
            app.preferences.aside_lower_tab = lower;
            app.analyze.entry = analyze::Entry::RuleSets;
            app.change_tab(tab);
            frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
            let out = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
            let screen_nodes = accesskit_nodes(&out);
            if screen_nodes.is_empty() {
                return Err(format!("{tab:?} exposes no controls to a screen reader"));
            }
            nodes.extend(screen_nodes);
        }
    }
    let (ctx, mut app) = practice_app();
    app.home_open = true;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let out = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let screen_nodes = accesskit_nodes(&out);
    if screen_nodes.is_empty() {
        return Err("the start page exposes no controls to a screen reader".to_owned());
    }
    nodes.extend(screen_nodes);
    push_named_walk_screen(
        &mut nodes,
        "footprint editor",
        footprint_editor_with_expanded_pad,
    )?;
    push_named_walk_screen(
        &mut nodes,
        "generate footprint wizard",
        footprint_generate_wizard,
    )?;
    push_named_walk_screen(
        &mut nodes,
        "selected datum",
        layout_with_selected_datum_screen,
    )?;
    Ok(nodes)
}

/// Every screen a person can reach without typing: the start page, each tab,
/// and both pages of the lower right dock. Returns one line per unnamed
/// interactive control in the form the exemption file uses (without the
/// issue and reason), and fails if a screen exposes no controls at all.
fn unnamed_controls() -> Result<Vec<String>, String> {
    let mut found = Vec::new();
    for (id, role, name) in named_walk_nodes()? {
        if name.is_empty() {
            found.push(format!("{id} | {role:?}"));
        }
    }
    found.sort();
    found.dedup();
    Ok(found)
}

/// Unnamed controls counted per role, from the lines of the exemption file
/// (`role | count | #issue | reason`).
fn budget() -> Vec<(String, usize, String)> {
    EXEMPTIONS
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| {
            let parts: Vec<&str> = l.splitn(4, '|').map(str::trim).collect();
            (
                parts.first().copied().unwrap_or_default().to_owned(),
                parts.get(1).and_then(|n| n.parse().ok()).unwrap_or(0),
                l.to_owned(),
            )
        })
        .collect()
}

/// How many distinct unnamed controls each role has right now.
fn unnamed_by_role() -> Result<Vec<(String, usize)>, String> {
    let mut counts: Vec<(String, usize)> = Vec::new();
    for line in unnamed_controls()? {
        let role = line.split('|').nth(1).unwrap_or_default().trim().to_owned();
        match counts.iter_mut().find(|(r, _)| *r == role) {
            Some((_, n)) => *n += 1,
            None => counts.push((role, 1)),
        }
    }
    Ok(counts)
}

#[test]
fn every_interactive_accesskit_node_has_a_name_on_each_tab() -> Result<(), String> {
    for lower in [0u8, 1u8] {
        for tab in [
            Tab::Files,
            Tab::Schematic,
            Tab::Pcb,
            Tab::Board3d,
            Tab::Analyze,
            Tab::Settings,
        ] {
            let (ctx, mut app) = practice_app();
            app.preferences.aside_lower_tab = lower;
            if lower == 1 {
                seed_assistant_connection_picker(&mut app);
            }
            app.analyze.entry = analyze::Entry::RuleSets;
            app.change_tab(tab);
            if tab == Tab::Pcb {
                select_first_via(&mut app)?;
            }
            frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
            let out = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
            if super::support::accesskit_nodes(&out).is_empty() {
                return Err(format!("{tab:?} exposes no controls to a screen reader"));
            }
            assert_named_accesskit_nodes(&out)?;
        }
    }
    let (ctx, mut app) = practice_app();
    app.home_open = true;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let out = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_named_accesskit_nodes(&out)?;

    let (_shared, mut app, ctx) = authoring::tests::editor("footprint-editor")?;
    authoring::tests::tap(&ctx, &mut app, "Pad 1 · Plated through-hole")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let out = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_named_accesskit_nodes(&out)?;
    TALL_SCREEN.with(|tall| tall.set(false));

    let (ctx, mut app) = practice_app();
    app.open_dialog(file_dialogs::Mode::Export, Some("bom"), None, vec![]);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let out = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_named_accesskit_nodes(&out)?;
    Ok(())
}

#[test]
fn every_interactive_control_has_an_accessible_name() -> Result<(), String> {
    let allowed = budget();
    let mut worse = Vec::new();
    for (role, now) in unnamed_by_role()? {
        let limit = allowed
            .iter()
            .find(|(r, _, _)| *r == role)
            .map_or(0, |(_, n, _)| *n);
        if now > limit {
            worse.push(format!("{role}: {now} unnamed, {limit} allowed"));
        }
    }
    assert!(
        worse.is_empty(),
        "a new control has no accessible name; name it with a11y::name_control \
         or label it, and only as a last resort raise its count in \
         accessible-name-exemptions.txt with an issue number: {worse:?}\nunnamed now: {:?}",
        unnamed_controls()?
    );
    Ok(())
}

#[test]
fn the_exemption_file_has_no_entry_for_a_control_that_is_now_named() -> Result<(), String> {
    let now = unnamed_by_role()?;
    let mut stale = Vec::new();
    for (role, limit, line) in budget() {
        let have = now.iter().find(|(r, _)| *r == role).map_or(0, |(_, n)| *n);
        if have < limit {
            stale.push(format!("{line} (only {have} unnamed now; lower the count)"));
        }
    }
    assert!(
        stale.is_empty(),
        "controls got names; shrink the list: {stale:?}"
    );
    Ok(())
}

/// The accessible names every reachable screen gives its controls, sorted and
/// deduplicated.
///
/// Why: the same walk the accessible-name budget already makes, read the other
/// way round, so the wording of the names can be checked as well as their count.
///
/// # Rules
/// - A screen that exposes no nodes at all is an error, not an empty list.
///
/// # Dependencies
/// - crates/ui-egui/src/e2e/shell.rs (`named_walk_nodes`)
///
/// # Do not
/// - Add a screen that only appears after typing.
fn reachable_names() -> Result<Vec<String>, String> {
    let mut found = Vec::new();
    for (_, _, name) in named_walk_nodes()? {
        if !name.is_empty() {
            found.push(name);
        }
    }
    found.sort();
    found.dedup();
    Ok(found)
}

/// The acceptance story for the accessibility gates: a newcomer hears a plain,
/// spoken name for every control they can reach, and never hears debug output.
///
/// Why: an unlabelled icon button or a label carrying a revision counter is a
/// cost paid by the person using a screen reader, so CI goes red on the first one.
///
/// # Rules
/// - Zero unnamed interactive nodes; accessible-name-exemptions.txt stays empty.
/// - Every name is plain language, judged by the detector the catalog gate uses.
///
/// # Dependencies
/// - crates/ui-egui/src/e2e/accessible-name-exemptions.txt is the list kept empty.
/// - crates/ui-egui/src/ui_kit/gates.rs supplies `developer_wording`.
///
/// # Do not
/// - Exempt a name to make the story pass; rename the control.
#[test]
fn a_newcomer_hears_a_plain_name_for_every_control() -> Result<(), String> {
    let unnamed = unnamed_controls()?;
    assert!(
        unnamed.is_empty(),
        "a control has no accessible name; name it with a11y::name_control or label it, \
         and only as a last resort give it a line in accessible-name-exemptions.txt: {unnamed:?}"
    );
    let names = reachable_names()?;
    for needle in ["Pad type", "Package family", "Follow hole"] {
        assert!(
            names.iter().any(|name| name == needle),
            "the accessible name walk should reach {needle}; got names that include only what \
             the main tabs expose"
        );
    }
    let mut developer = Vec::new();
    for name in names {
        if let Some(why) = crate::ui_kit::gates::developer_wording(&name) {
            developer.push(format!("{name} ({why})"));
        }
    }
    assert!(
        developer.is_empty(),
        "control labels that read like debug output:\n{}",
        developer.join("\n")
    );
    Ok(())
}

#[test]
fn each_exemption_names_an_issue_number() -> Result<(), String> {
    for (_, _, line) in budget() {
        let fields: Vec<&str> = line.splitn(4, '|').map(str::trim).collect();
        let count_ok = fields.get(1).is_some_and(|n| n.parse::<usize>().is_ok());
        let issue_ok = fields.get(2).is_some_and(|f| {
            f.strip_prefix('#')
                .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
        });
        let reason_ok = fields.get(3).is_some_and(|r| !r.is_empty());
        assert!(
            count_ok && issue_ok && reason_ok,
            "needs `role | count | #issue | reason`: {line}"
        );
    }
    Ok(())
}

#[test]
fn preferences_ui_scale_clamps_and_persists() -> Result<(), String> {
    assert_eq!(a11y::clamp_ui_scale(9.0), a11y::MAX_UI_SCALE);
    assert_eq!(a11y::clamp_ui_scale(0.1), a11y::MIN_UI_SCALE);
    assert_eq!(a11y::clamp_ui_scale(f32::NAN), a11y::DEFAULT_UI_SCALE);
    let prefs = Preferences {
        ui_scale: 1.5,
        ..Preferences::default()
    };
    let text = serde_json::to_string(&prefs).map_err(|e| e.to_string())?;
    let back: Preferences = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    assert_eq!(back.ui_scale, 1.5, "the scale survives a restart");
    let mut old = serde_json::to_value(Preferences::default()).map_err(|e| e.to_string())?;
    if let Some(map) = old.as_object_mut() {
        map.remove("ui_scale");
    }
    let legacy: Preferences = serde_json::from_value(old).map_err(|e| e.to_string())?;
    assert_eq!(
        legacy.ui_scale, 1.0,
        "older saved settings load at normal size"
    );
    let (ctx, mut app) = practice_app();
    app.preferences.ui_scale = 1.5;
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        (ctx.zoom_factor() - 1.5).abs() < 1e-3,
        "the window rescales"
    );
    app.preferences.ui_scale = 40.0;
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert_eq!(
        ctx.zoom_factor(),
        a11y::MAX_UI_SCALE,
        "absurd values are held in range"
    );
    Ok(())
}

/// Painted glyph edge inside a 28 point canvas control (`canvas.rs`).
const CANVAS_GLYPH_PT: f32 = 16.0;

struct PaintedIcon {
    painted: egui::Rect,
    texture: egui::TextureId,
}

fn canvas_glyphs_in_button(output: &egui::FullOutput, inner: Rect) -> Vec<PaintedIcon> {
    let mut out = Vec::new();
    for shape in &output.shapes {
        let (rect, texture) = match &shape.shape {
            egui::Shape::Rect(rect)
                if !matches!(rect.fill_texture_id(), egui::TextureId::Managed(0)) =>
            {
                (rect.visual_bounding_rect(), rect.fill_texture_id())
            }
            egui::Shape::Mesh(mesh) if !matches!(mesh.texture_id, egui::TextureId::Managed(0)) => {
                (mesh.calc_bounds(), mesh.texture_id)
            }
            _ => continue,
        };
        if inner.contains_rect(rect) && rect.width() >= 8.0 && rect.width() <= 20.0 {
            out.push(PaintedIcon {
                painted: rect,
                texture,
            });
        }
    }
    out
}

fn canvas_glyph_matches_scale(
    ctx: &egui::Context,
    glyphs: &[PaintedIcon],
    ppp: f32,
    id: &str,
) -> Result<(), String> {
    let need_pt = CANVAS_GLYPH_PT;
    let lo_pt = need_pt * 0.75;
    let hi_pt = need_pt * 1.25;
    let Some(glyph) = glyphs.iter().max_by(|a, b| {
        match (a.painted.width() * a.painted.height())
            .partial_cmp(&(b.painted.width() * b.painted.height()))
        {
            Some(order) => order,
            None => std::cmp::Ordering::Equal,
        }
    }) else {
        return Err(format!(
            "{id} should show a textured glyph inside its button at {ppp} pixels per point"
        ));
    };
    let painted = glyph.painted.width().max(glyph.painted.height());
    if painted < lo_pt || painted > hi_pt {
        return Err(format!(
            "{id} painted glyph should be near {need_pt} points, not {painted:.1}"
        ));
    }
    let need_px = painted * ppp;
    let lo_px = need_px * 0.85;
    let size = ctx
        .tex_manager()
        .read()
        .meta(glyph.texture)
        .map(|meta| meta.size)
        .ok_or_else(|| format!("{id} glyph texture is missing from the atlas"))?;
    let tex_px = size[0].max(size[1]) as f32;
    if tex_px < lo_px {
        return Err(format!(
            "{id} texture is {tex_px:.0} px at {ppp} pixels per point; need at least {lo_px:.0} for a sharp {need_pt} point glyph"
        ));
    }
    Ok(())
}

#[test]
fn the_six_canvas_icon_buttons_render_crisp_at_125_and_200_percent() -> Result<(), String> {
    let (ctx, mut app) = practice_app();
    app.change_tab(Tab::Pcb);
    app.select(Some(app.project.components[0].id));
    for ppp in [1.25_f32, 2.0] {
        ctx.set_pixels_per_point(ppp);
        // The selection handles are a new area, and its first frame only sizes it.
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        let out = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        for id in [
            "canvas-fit",
            "canvas-zoom-in",
            "canvas-zoom-out",
            "canvas-map",
            "handle-move",
            "handle-rotate",
        ] {
            let rect = app
                .icon_rects
                .get(id)
                .copied()
                .ok_or_else(|| format!("{id} was not published at {ppp} pixels per point"))?;
            let inner = rect.shrink(4.0);
            let glyphs = canvas_glyphs_in_button(&out, inner);
            canvas_glyph_matches_scale(&ctx, &glyphs, ppp, id)?;
        }
    }
    Ok(())
}

#[test]
fn a_newcomer_hovers_the_fit_button_and_reads_what_it_does() -> Result<(), String> {
    let (ctx, mut app) = practice_app();
    ctx.all_styles_mut(|style| {
        style.interaction.tooltip_delay = 0.0;
        style.interaction.tooltip_grace_time = 0.0;
        style.interaction.show_tooltips_only_when_still = false;
    });
    app.change_tab(Tab::Pcb);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let rect = app
        .icon_rects
        .get("canvas-fit")
        .copied()
        .ok_or("the Fit button sits on the board canvas")?;
    let center = rect.center();
    for _ in 0..2 {
        frame(
            &ctx,
            &mut app,
            vec![egui::Event::PointerGone],
            egui::Modifiers::NONE,
        );
    }
    let mut tip = None;
    for _ in 0..2 {
        let out = frame(
            &ctx,
            &mut app,
            vec![egui::Event::PointerMoved(center)],
            egui::Modifiers::NONE,
        );
        tip = out.shapes.iter().find_map(|shape| {
            if let egui::Shape::Text(text) = &shape.shape {
                let painted = text.galley.text();
                painted
                    .contains("whole design fits")
                    .then(|| painted.to_owned())
            } else {
                None
            }
        });
    }
    assert_eq!(
        tip.as_deref(),
        Some("Fit: zoom the view so the whole design fits."),
        "hovering Fit should show the long tooltip that explains the view command"
    );
    Ok(())
}

#[test]
fn a_newcomer_with_a_screen_reader_finds_the_fit_move_and_rotate_buttons_by_name()
-> Result<(), String> {
    let (ctx, mut app) = practice_app();
    app.change_tab(Tab::Pcb);
    // Move and Rotate appear beside a selected part.
    app.select(Some(app.project.components[0].id));
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let out = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let nodes = a11y::audit::interactive_nodes(&out);
    for name in ["Fit", "Move", "Rotate"] {
        assert!(
            nodes
                .iter()
                .any(|(role, label)| *role == egui::accesskit::Role::Button && label == name),
            "a screen reader should find a button named {name}: {nodes:?}"
        );
    }
    Ok(())
}

#[test]
fn the_accessibility_tree_is_empty_until_the_screen_reader_is_switched_on() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let ctx = egui::Context::default();
    // `frame` switches the tree on, so run the first pass by hand.
    let mut off = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(1440.0, 940.0),
            )),
            ..Default::default()
        },
        |ui| app.show(ui),
    );
    off.textures_delta.clear();
    assert!(
        off.platform_output.accesskit_update.is_none(),
        "nothing is built for a person who has no screen reader"
    );
    ctx.enable_accesskit();
    let on = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        on.platform_output.accesskit_update.is_some(),
        "switching a screen reader on starts the tree"
    );
    Ok(())
}

/// Text of every polite live region in this frame's accessibility tree.
fn polite_messages(out: &egui::FullOutput) -> Vec<String> {
    let Some(update) = &out.platform_output.accesskit_update else {
        return Vec::new();
    };
    update
        .nodes
        .iter()
        .filter(|(_, node)| node.live() == Some(egui::accesskit::Live::Polite))
        .filter_map(|(_, node)| node.label().map(str::to_owned))
        .collect()
}

#[test]
fn a_newcomer_with_a_screen_reader_hears_the_status_after_a_command() -> Result<(), String> {
    let (ctx, mut app) = practice_app();
    app.tool_call("sample_design", json!({}));
    assert!(!app.message.is_empty(), "the command reports itself");
    let out = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let heard = polite_messages(&out);
    assert!(
        heard.contains(&app.message),
        "the screen reader is told '{}' without focus moving: {heard:?}",
        app.message
    );
    Ok(())
}

#[test]
fn an_unchanged_message_is_not_announced_twice() -> Result<(), String> {
    let (ctx, mut app) = practice_app();
    app.message = "net.create · committed".into();
    let first = polite_messages(&frame(&ctx, &mut app, vec![], egui::Modifiers::NONE));
    let again = polite_messages(&frame(&ctx, &mut app, vec![], egui::Modifiers::NONE));
    assert_eq!(
        first, again,
        "same words, same node text, so nothing new is read"
    );
    assert!(first.iter().any(|m| m == "net.create · committed"));
    app.message = "undo · reverted".into();
    let next = polite_messages(&frame(&ctx, &mut app, vec![], egui::Modifiers::NONE));
    assert!(
        next.iter().any(|m| m == "undo · reverted")
            && !next.iter().any(|m| m == "net.create · committed"),
        "a new message replaces the old text: {next:?}"
    );
    Ok(())
}

#[test]
fn a_newcomer_never_meets_a_control_too_small_to_hit() -> Result<(), String> {
    use crate::target_size::{exemptions, undersized_targets};
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let ctx = egui::Context::default();
    let mut too_small = Vec::new();
    let mut seen = 0;
    for tab in [
        Tab::Files,
        Tab::Schematic,
        Tab::Pcb,
        Tab::Board3d,
        Tab::Analyze,
        Tab::Settings,
        Tab::PlotFiles,
        Tab::Library,
    ] {
        app.analyze.entry = analyze::Entry::RuleSets;
        app.change_tab(tab);
        let rects = interactive_rects(&ctx, &mut app);
        seen += rects.len();
        for line in undersized_targets(&rects, App::MIN_TARGET) {
            too_small.push(format!("{tab:?}: {line}"));
        }
    }
    // Selecting a part opens the properties panel and the canvas handles.
    let first = app.project.components.first().map(|c| c.id);
    app.select(first);
    for tab in [Tab::Pcb, Tab::Schematic] {
        app.change_tab(tab);
        let rects = interactive_rects(&ctx, &mut app);
        seen += rects.len();
        for line in undersized_targets(&rects, App::MIN_TARGET) {
            too_small.push(format!("{tab:?} with a part selected: {line}"));
        }
    }
    assert!(
        seen > 20,
        "the walk should find real controls, found {seen}"
    );
    let exempt = exemptions()?;
    let (allowed, failing): (Vec<_>, Vec<_>) = too_small
        .iter()
        .partition(|l| exempt.iter().any(|(e, _)| l.contains(e.as_str())));
    assert!(
        failing.is_empty(),
        "controls under 24 by 24:\n{}",
        failing
            .iter()
            .map(|s| s.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    );
    for (name, reason) in &exempt {
        assert!(
            allowed.iter().any(|l| l.contains(name.as_str())),
            "exemption {name} ({reason}) is no longer undersized; remove it"
        );
    }
    Ok(())
}

/// Bounds of every painted image: a rectangle filled from a texture other
/// than the font atlas (the first managed texture).
fn image_rects(output: &egui::FullOutput) -> Vec<egui::Rect> {
    output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Rect(rect)
                if !matches!(rect.fill_texture_id(), egui::TextureId::Managed(0)) =>
            {
                Some(rect.visual_bounding_rect())
            }
            egui::Shape::Mesh(mesh) if !matches!(mesh.texture_id, egui::TextureId::Managed(0)) => {
                Some(mesh.calc_bounds())
            }
            _ => None,
        })
        .collect()
}

#[test]
fn a_newcomer_sees_the_brand_mark_in_the_app_bar() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let output = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        image_rects(&output).iter().any(|r| r.min.y < 40.0),
        "the app bar should show the mark beside the name"
    );
    assert!(
        paints_text(&ctx, &mut app, "PCBCraft")?,
        "the app bar still says the name: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_reads_about_pcbcraft_from_the_help_menu() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "Help")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "About")?;
    assert!(app.about_open, "About should open from the Help menu");
    assert!(
        paints_text(&ctx, &mut app, "About PCBCraft")?,
        "the window has a plain title: {}",
        app.message
    );
    let version = format!("Version {}", env!("CARGO_PKG_VERSION"));
    assert!(
        paints_text(&ctx, &mut app, &version)?,
        "the window says which version this is"
    );
    authoring::tests::tap(&ctx, &mut app, "Close")?;
    assert!(!app.about_open, "Close puts the window away");
    Ok(())
}

#[test]
fn a_newcomer_sees_the_mark_on_the_start_page() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.home_open = true;
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let output = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let large = image_rects(&output)
        .iter()
        .filter(|r| r.width() > 80.0)
        .count();
    assert!(large >= 1, "the start page should show the large mark");
    assert!(
        paints_text(&ctx, &mut app, "Welcome to PCBCraft")?,
        "the welcome line is still there: {}",
        app.message
    );
    Ok(())
}

fn send_text(ctx: &egui::Context, app: &mut App, text: &str) {
    for ch in text.chars() {
        frame(
            ctx,
            app,
            vec![egui::Event::Text(ch.to_string())],
            egui::Modifiers::NONE,
        );
    }
}

fn key_event(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: Some(key),
        pressed: true,
        repeat: false,
        modifiers,
    }
}

#[test]
fn a_newcomer_places_a_part_with_the_keyboard_only() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared.clone(), Preferences::default(), None, None);
    app.refresh();
    app.tool_call("new_design", json!({}));
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let before = shared
        .lock()
        .map_err(|_| "session unavailable")?
        .project
        .components
        .len();
    let ctrl = egui::Modifiers {
        ctrl: true,
        command: true,
        ..Default::default()
    };
    frame(&ctx, &mut app, vec![key_event(egui::Key::K, ctrl)], ctrl);
    assert!(app.command_open, "Ctrl+K opens the command console");
    send_text(&ctx, &mut app, "component.add");
    frame(
        &ctx,
        &mut app,
        vec![key_event(egui::Key::Enter, egui::Modifiers::NONE)],
        egui::Modifiers::NONE,
    );
    assert_eq!(
        app.command, "component.add",
        "Enter loads the command that was typed"
    );
    let params =
        r#"{"kind":"resistor","reference":"R1","value":"1k","position":{"x":50.0,"y":40.0}}"#;
    frame(&ctx, &mut app, vec![key_event(egui::Key::A, ctrl)], ctrl);
    send_text(&ctx, &mut app, params);
    frame(
        &ctx,
        &mut app,
        vec![key_event(egui::Key::Enter, ctrl)],
        ctrl,
    );
    let after = shared
        .lock()
        .map_err(|_| "session unavailable")?
        .project
        .components
        .len();
    assert_eq!(
        after,
        before + 1,
        "the command console places one part without the pointer: {}",
        app.message
    );
    Ok(())
}

#[test]
fn high_contrast_preference_persists_and_applies() -> Result<(), String> {
    let prefs = Preferences {
        high_contrast: true,
        ..Preferences::default()
    };
    let text = serde_json::to_string(&prefs).map_err(|e| e.to_string())?;
    let back: Preferences = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    assert!(back.high_contrast, "high contrast survives a restart");
    let (ctx, mut app) = practice_app();
    app.preferences.high_contrast = true;
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let ring = app.focus_ring_colour();
    let accent = app.accent();
    assert_ne!(
        ring, accent,
        "high contrast moves the focus ring off the accent colour"
    );
    assert!(
        crate::contrast::contrast_ratio(ring, theme::Tokens::for_appearance(true, true).panel)
            >= 3.0,
        "focus ring meets non-text contrast on panels"
    );
    Ok(())
}

#[test]
fn layer_and_net_colours_carry_a_second_cue_on_canvas_and_in_the_tree() -> Result<(), String> {
    let (ctx, mut app) = practice_app();
    app.change_tab(Tab::Pcb);
    app.region().left_tab = "layers".to_owned();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let top_row = t!("tree.layer.top", n = 1);
    let bottom_row = t!("tree.layer.bottom", n = 2);
    assert!(
        tree_swatch_cue_painted(&ctx, &mut app, &top_row, &t!("tree.layer.cue.top"))?,
        "the top copper row shows T on its swatch"
    );
    assert!(
        tree_swatch_cue_painted(&ctx, &mut app, &bottom_row, &t!("tree.layer.cue.bottom"))?,
        "the bottom copper row shows B on its swatch"
    );
    let gnd_id = app
        .project
        .nets
        .iter()
        .find(|n| n.name == "GND")
        .ok_or("the sample board names a GND net")?
        .id;
    let net_cue = theme::colour_digit_cue(gnd_id);
    app.run(
        "track.add",
        json!({
            "net": gnd_id,
            "start": {"x": 15.0, "y": 25.0},
            "end": {"x": 45.0, "y": 25.0},
            "width": 0.25,
            "layer": "B.Cu"
        }),
    );
    app.refresh();
    assert!(
        tree_swatch_cue_painted(&ctx, &mut app, "GND", &net_cue)?,
        "the GND net row shows its digit on the swatch"
    );
    app.selected = None;
    let output = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let back = app.colours().canvas.back;
    let rgb = [back.r(), back.g(), back.b()];
    let segments = board_line_segment_count(&app, &output, rgb);
    assert!(
        segments > 4,
        "bottom copper tracks are dashed so layer is not colour alone: {segments} segments"
    );
    assert!(
        paints_exact_text_on_board(&app, &output, &net_cue),
        "the layout canvas paints a net digit on the board besides track colour"
    );
    let board = layout_board_rect(&app);
    let ink = app.colours().ink;
    let mut digit_alpha = None;
    for clipped in &output.shapes {
        if let egui::Shape::Text(text) = &clipped.shape
            && text.galley.text() == net_cue
            && board.contains(text.pos)
        {
            let [r, g, b, a] = text.fallback_color.to_srgba_unmultiplied();
            let [ir, ig, ib, _] = ink.to_srgba_unmultiplied();
            assert!(
                r.abs_diff(ir) > 3 || g.abs_diff(ig) > 3 || b.abs_diff(ib) > 3,
                "the net digit is not painted in silkscreen ink"
            );
            digit_alpha = Some(a);
        }
    }
    let _ = digit_alpha.ok_or("the net digit should be painted on the board")?;
    app.run(
        "via.place",
        json!({
            "net": gnd_id,
            "position": {"x": 30.0, "y": 25.0},
            "diameter": 0.6,
            "drill": 0.3
        }),
    );
    app.refresh();
    let output = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let via_at = canvas_screen(&app, pcbcraft_geom::Point::new(30.0, 25.0));
    let mut via_idx = None;
    let mut text_idx = None;
    for (i, clipped) in output.shapes.iter().enumerate() {
        if let egui::Shape::Text(text) = &clipped.shape
            && text.galley.text() == net_cue
            && board.contains(text.pos)
        {
            text_idx = Some(i);
        }
        if let egui::Shape::Circle(c) = &clipped.shape
            && board.contains(c.center)
            && c.center.distance(via_at) <= 4.0
        {
            via_idx = Some(i);
        }
    }
    let via_idx = via_idx.ok_or("a via circle should be painted on the board")?;
    let text_idx = text_idx.ok_or("the net digit should be painted on the board")?;
    assert!(
        text_idx > via_idx,
        "the net digit is painted above the via, not under it"
    );
    let bottom_longest = longest_copper_dash_near_y(&app, &output, rgb, 25.0)?;
    press_on(&ctx, &mut app, "side:top/copper", egui::Key::F);
    let output = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let marks = canvas_marks_of(&app, &output, rgb);
    let ghosted: Vec<u8> = marks.iter().copied().filter(|a| *a < 255).collect();
    assert!(
        !ghosted.is_empty(),
        "bottom copper ghosts when another layer is focused"
    );
    let dash_alpha = ghosted[0];
    let digit_alpha = output
        .shapes
        .iter()
        .find_map(|clipped| {
            if let egui::Shape::Text(text) = &clipped.shape
                && text.galley.text() == net_cue
                && board.contains(text.pos)
            {
                Some(text.fallback_color.to_srgba_unmultiplied()[3])
            } else {
                None
            }
        })
        .ok_or("the net digit should still be visible when the layer is ghosted")?;
    assert_eq!(
        digit_alpha, dash_alpha,
        "the net digit fades with its ghosted track"
    );
    press_on(&ctx, &mut app, "side:top/copper", egui::Key::F);
    assert_eq!(
        app.focus_layer, None,
        "F again brings every layer back to full strength"
    );
    app.run("board.stackup_add_pair", json!({"after": "F.Cu"}));
    app.refresh();
    app.run(
        "track.add",
        json!({
            "net": gnd_id,
            "start": {"x": 15.0, "y": 10.0},
            "end": {"x": 45.0, "y": 10.0},
            "width": 0.25,
            "layer": "In1.Cu"
        }),
    );
    app.refresh();
    app.selected = None;
    let output = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    // Inner copper has its own colour, not the bottom one.
    let inner = app.copper_layer_base(pcbcraft_doc::Layer::from_index(1)?);
    let inner_rgb = [inner.r(), inner.g(), inner.b()];
    let inner_longest = longest_copper_dash_near_y(&app, &output, inner_rgb, 10.0)?;
    assert!(
        inner_longest < bottom_longest,
        "inner copper dashes are shorter than bottom dashes: inner {inner_longest}, bottom {bottom_longest}"
    );
    Ok(())
}

/// Longest on-screen dash segment painted in one copper colour near a world y.
fn longest_copper_dash_near_y(
    app: &App,
    output: &egui::FullOutput,
    rgb: [u8; 3],
    world_y: f64,
) -> Result<f32, String> {
    fn near(c: egui::Color32, rgb: [u8; 3]) -> bool {
        let [r, g, b, a] = c.to_srgba_unmultiplied();
        let close = |x: u8, y: u8| x.abs_diff(y) <= 3;
        a > 0 && close(r, rgb[0]) && close(g, rgb[1]) && close(b, rgb[2])
    }
    let canvas = app.canvas_rect;
    let mut best = 0.0f32;
    for clipped in &output.shapes {
        if let egui::Shape::LineSegment { stroke, points } = &clipped.shape {
            if !near(stroke.color, rgb) {
                continue;
            }
            let mid = app.pcb.world(
                egui::pos2(
                    (points[0].x + points[1].x) * 0.5,
                    (points[0].y + points[1].y) * 0.5,
                ),
                canvas,
            );
            if (mid.y - world_y).abs() > 1.0 {
                continue;
            }
            let len = points[0].distance(points[1]);
            if len > best {
                best = len;
            }
        }
    }
    if best > 0.0 {
        Ok(best)
    } else {
        Err(format!("no copper dash segments near y={world_y}"))
    }
}

#[test]
fn a_newcomer_in_the_browser_is_told_when_export_is_not_available_yet() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.browser = true;
    app.refresh();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    {
        let tool = "export";
        app.tool_call(tool, json!({"path": "design.pcbcraft"}));
        assert!(
            paints_text(&ctx, &mut app, "cannot be used in the browser yet")?,
            "{tool} should say it is not available in the browser: {}",
            app.message
        );
        assert!(
            !paints_text(&ctx, &mut app, "desktop app")?,
            "the refusal does not send people to the desktop app"
        );
        assert!(
            !std::path::Path::new("design.pcbcraft").exists(),
            "{tool} must not write a file in the browser"
        );
    }
    Ok(())
}

#[test]
fn a_newcomer_sees_inspector_lengths_in_mils() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    assert!(
        app.tool_call(
            "track.route",
            json!({"from":{"footprint":10,"pad":"1"},"to":{"footprint":11,"pad":"1"},"layer":"F.Cu"}),
        ),
        "route a track to inspect: {}",
        app.message
    );
    app.change_tab(Tab::Files);
    let ctx = egui::Context::default();
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    authoring::tests::tap(&ctx, &mut app, "mil")?;
    assert_eq!(app.project.unit, "mil", "the units are stored");
    let (track, width) = app
        .project
        .board
        .tracks
        .first()
        .map(|t| (t.id, t.width))
        .ok_or_else(|| {
            format!(
                "the practice board should have a track to inspect: {}",
                app.message
            )
        })?;
    app.change_tab(Tab::Pcb);
    app.select(Some(track));
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let formatted = pcbcraft_text::format_length_mm(width, "mil");
    assert!(
        formatted.contains("mil"),
        "the formatted width should name mils: {formatted}"
    );
    let width_note = object_detail_rows(&app.project, track)
        .into_iter()
        .find(|(name, _)| name == &t!("schematic.object_detail_rows.width"))
        .map(|(_, value)| value)
        .ok_or("the properties should have a width row")?;
    assert!(
        width_note.starts_with(&formatted),
        "the width row should start with {formatted}: {width_note}"
    );
    assert!(
        paints_text_tall(&ctx, &mut app, &width_note)?,
        "the properties panel should show the track width in mils ({width_note}): {}",
        app.message
    );
    Ok(())
}

const FRAME_SIZE: Vec2 = Vec2::new(1920.0, 1240.0);

fn panel_rect(ctx: &egui::Context, id: &str) -> Result<Rect, String> {
    egui::containers::panel::PanelState::load(ctx, egui::Id::new(id))
        .map(|state| state.outer_rect)
        .ok_or_else(|| format!("the {id} panel never showed"))
}

fn sample_frame_app(dark: bool) -> (egui::Context, App) {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(
        shared,
        Preferences {
            dark,
            offer_tours: false,
            ..Preferences::default()
        },
        None,
        None,
    );
    app.tour.set_unprompted_offers(false);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.change_tab(Tab::Pcb);
    let ctx = egui::Context::default();
    for _ in 0..4 {
        frame_at(&ctx, &mut app, FRAME_SIZE, vec![], egui::Modifiers::NONE);
    }
    (ctx, app)
}

fn approx_eq(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.5
}

fn paints_text_sized(
    ctx: &egui::Context,
    app: &mut App,
    size: Vec2,
    needle: &str,
) -> Result<bool, String> {
    for _ in 0..3 {
        let output = frame_at(ctx, app, size, vec![], egui::Modifiers::NONE);
        if output.shapes.iter().any(|shape| {
            if let egui::Shape::Text(text) = &shape.shape {
                text.galley.text().contains(needle)
            } else {
                false
            }
        }) {
            return Ok(true);
        }
    }
    Ok(false)
}

#[test]
fn frame_has_slim_menu_bar() -> Result<(), String> {
    let (ctx, _app) = sample_frame_app(true);
    let bar = panel_rect(&ctx, "app-bar")?;
    assert!(
        approx_eq(bar.height(), 32.0),
        "the menu bar should be 32 px high, measured {}",
        bar.height()
    );
    assert!(approx_eq(bar.min.y, 0.0), "the menu bar sits at the top");
    Ok(())
}

#[test]
fn menu_bar_has_correct_items() -> Result<(), String> {
    let (ctx, mut app) = sample_frame_app(true);
    frame_at(&ctx, &mut app, FRAME_SIZE, vec![], egui::Modifiers::NONE);
    for needle in ["PCBCraft", "File", "Edit", "View", "Help"] {
        let row =
            text_row(&ctx, &mut app, needle).ok_or_else(|| format!("{needle} is not on screen"))?;
        assert!(
            row < App::APP_BAR_HEIGHT,
            "{needle} should sit in the menu bar"
        );
    }
    authoring::tests::tap(&ctx, &mut app, "File")?;
    for needle in [
        "New",
        "Open",
        "Save",
        "Import",
        "Export",
        "Project settings",
    ] {
        assert!(
            paints_text_sized(&ctx, &mut app, FRAME_SIZE, needle)?,
            "File should list {needle}"
        );
    }
    Ok(())
}

#[test]
fn tab_nav_has_six_work_areas() -> Result<(), String> {
    use super::super::theme;
    use super::super::tour::anchor;
    let (ctx, _app) = sample_frame_app(true);
    let tabs = panel_rect(&ctx, "tab-nav")?;
    assert!(
        approx_eq(tabs.height(), theme::BAR_HEIGHT),
        "the tab row should be {} px high",
        theme::BAR_HEIGHT
    );
    for id in [
        "shell.tab.files",
        "shell.tab.schematic",
        "shell.tab.layout",
        "shell.tab.analyze",
        "shell.tab.manufacture",
        "shell.tab.library",
    ] {
        anchor::lookup(&ctx, id).ok_or_else(|| format!("the tab row is missing {id}"))?;
    }
    Ok(())
}

#[test]
fn tab_nav_has_no_extra_tabs() -> Result<(), String> {
    use super::super::theme;
    use super::super::tour::anchor;
    let (ctx, mut app) = sample_frame_app(true);
    assert!(
        anchor::lookup(&ctx, "shell.tab.checks").is_none(),
        "Checks must not be a workbench tab"
    );
    assert!(
        anchor::lookup(&ctx, "shell.tab.rules").is_none(),
        "Rules must not be a workbench tab"
    );
    let tab_row_top = theme::MENU_BAR_HEIGHT;
    let tab_row_bottom = tab_row_top + theme::BAR_HEIGHT;
    for retired in [
        t!("docks.workbench_tabs.checks"),
        t!("docks.workbench_tabs.rules"),
        t!("docks.workbench_tabs.settings"),
    ] {
        let row = text_row(&ctx, &mut app, &retired);
        assert!(
            row.is_none_or(|y| y < tab_row_top || y > tab_row_bottom),
            "{retired} must not appear in the tab row"
        );
    }
    Ok(())
}

#[test]
fn status_bar_shows_document_state() -> Result<(), String> {
    use super::super::theme;
    let (ctx, mut app) = sample_frame_app(true);
    let name = app.footer_project_name();
    assert!(!name.is_empty(), "the open project should have a name");
    assert!(
        paints_text_sized(&ctx, &mut app, FRAME_SIZE, &name)?,
        "the status bar should show the project name"
    );
    let bar = panel_rect(&ctx, "status")?;
    assert!(
        approx_eq(bar.height(), theme::STATUS_HEIGHT),
        "the status bar should be {} px high",
        theme::STATUS_HEIGHT
    );
    Ok(())
}

#[test]
fn status_bar_shows_error_warning_counts() -> Result<(), String> {
    let (ctx, mut app) = sample_frame_app(true);
    let (_, mind) = app.findings().counts().strip();
    assert!(
        mind > 0,
        "the practice board should leave warnings to count"
    );
    let label = if mind == 1 {
        "1 warning".to_owned()
    } else {
        format!("{mind} warnings")
    };
    assert!(
        paints_text_sized(&ctx, &mut app, FRAME_SIZE, &label)?,
        "the status bar should count warnings"
    );
    authoring::tests::tap(&ctx, &mut app, &label)?;
    frame_at(&ctx, &mut app, FRAME_SIZE, vec![], egui::Modifiers::NONE);
    assert!(
        app.region().bottom_open,
        "tapping the warning count should open Findings"
    );
    Ok(())
}

#[test]
fn status_bar_shows_xy_units_zoom() -> Result<(), String> {
    let (ctx, mut app) = sample_frame_app(true);
    frame_at(&ctx, &mut app, FRAME_SIZE, vec![], egui::Modifiers::NONE);
    let at = app.canvas_rect.center();
    frame_at(
        &ctx,
        &mut app,
        FRAME_SIZE,
        vec![egui::Event::PointerMoved(at)],
        egui::Modifiers::NONE,
    );
    let pct = (app.pcb.zoom / 11.0 * 100.0).round() as i32;
    let zoom = format!("{pct}%");
    assert!(
        paints_text_sized(&ctx, &mut app, FRAME_SIZE, &zoom)?,
        "the status bar should show zoom {zoom}"
    );
    let world = app
        .cursor
        .ok_or("the pointer should be over the layout canvas")?;
    let x = format!("{:.2}", world.x);
    assert!(
        paints_text_sized(&ctx, &mut app, FRAME_SIZE, &x)?,
        "the status bar should show the cursor X readout"
    );
    Ok(())
}

#[test]
fn no_left_navigation_rail() -> Result<(), String> {
    let (ctx, _app) = sample_frame_app(true);
    let left = panel_rect(&ctx, "left-aside")?;
    assert!(
        approx_eq(left.min.x, 0.0),
        "the left aside should start at the window edge, not after a rail: {}",
        left.min.x
    );
    assert!(
        left.width() >= 280.0,
        "the left aside should be a full panel, not a slim rail: {}",
        left.width()
    );
    Ok(())
}

#[test]
fn frame_panels_have_approved_geometry() -> Result<(), String> {
    use super::super::theme;
    for dark in [false, true] {
        let (ctx, _app) = sample_frame_app(dark);
        let menu = panel_rect(&ctx, "app-bar")?;
        let tabs = panel_rect(&ctx, "tab-nav")?;
        let status = panel_rect(&ctx, "status")?;
        let toolbar = panel_rect(&ctx, "tool-bar")?;
        assert!(approx_eq(menu.height(), theme::MENU_BAR_HEIGHT));
        assert!(approx_eq(tabs.height(), theme::BAR_HEIGHT));
        assert!(approx_eq(status.height(), theme::STATUS_HEIGHT));
        assert!(approx_eq(toolbar.height(), theme::BAR_HEIGHT));
        assert!(approx_eq(tabs.min.y, menu.max.y));
        assert!(
            approx_eq(status.max.y, FRAME_SIZE.y),
            "the status bar ends at the window edge, not at {}",
            status.max.y
        );
        assert!(approx_eq(status.width(), FRAME_SIZE.x));
        assert!(approx_eq(menu.width(), FRAME_SIZE.x));
    }
    Ok(())
}
