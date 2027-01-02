//! Replays story modules against sentinel configuration folders on disk.
//!
//! Each test spawns a child that runs only its filters, so hosted CI stays under
//! half of its nextest slow timeout. The three suite tests and the three library tests
//! cover the story modules the old single test named.
//!
//! # Rules
//! - A test session has no folder. Stories must not write the real config, cache or data folders.
//! - A child sets [`INNER`] so it does not spawn again.
//! - A filter matches any test path that contains it. End it with `::` when another module
//!   name starts with the same words.
//! - The frame budget measurement of `settings_freeze` stays out: it runs the full board checks
//!   for every project setting, uses a session without a folder, and runs on its own in the
//!   unit job. `e2e::settings_freeze::a_` replays the other stories of that module.
//!
//! # Do not
//! - Add a story that writes on disk without listing its module in one of the tests here.
const INNER: &str = "PCBCRAFT_CONFIG_PROOF_INNER";

/// Library editor stories replayed in [`the_library_editor_stories_leave_the_real_configuration_folder_untouched`].
pub(super) const LIBRARY_EDITOR_STORIES: &[&str] = &[
    "e2e::library::a_newcomer_draws_a_two_pin_symbol_with_the_mouse",
    "e2e::library::a_newcomer_drags_a_pad_into_place",
    "e2e::library::a_newcomer_confirms_the_drawing_view_of_a_footprint",
    "e2e::library::a_newcomer_gives_a_footprint_a_3d_box_body",
    "e2e::library::a_newcomer_drags_a_drawing_shape_and_its_handle",
    "e2e::library::a_newcomer_selects_a_pad_on_the_canvas_and_sees_its_fields",
    "e2e::library::a_newcomer_draws_library_shapes_with_rubber_band_preview",
    "e2e::library::a_newcomer_rotates_and_deletes_pins_and_pads_from_the_canvas",
    "e2e::library::a_newcomer_pans_zooms_and_fits_the_library_editor_canvas",
    "e2e::library::library_editor_canvas_and_form_show_the_same_pin_position_after_drag",
    "e2e::library::a_newcomer_makes_a_qfn_from_its_datasheet_numbers",
    "e2e::library::a_newcomer_makes_an_msop_from_its_datasheet_numbers",
    "e2e::library::a_newcomer_types_the_lead_span_of_an_soic",
    "e2e::library::a_newcomer_sees_why_impossible_numbers_cannot_make_a_footprint",
    "e2e::library::a_newcomer_makes_a_chamfered_pad_and_then_a_custom_pad",
    "e2e::library::a_newcomer_reads_short_labels_in_the_symbol_editor",
    "e2e::library::a_newcomer_describes_a_new_symbol_in_every_box",
    "e2e::library::a_newcomer_adds_pins_and_shapes_to_a_symbol_and_makes_a_second_unit",
    "e2e::library::a_newcomer_hides_a_symbol_pin_from_the_schematic",
    "e2e::library::a_newcomer_picks_how_a_symbol_pin_is_drawn",
    "e2e::library::a_newcomer_marks_a_pin_as_a_clock",
    "e2e::library::a_newcomer_picks_a_drawing_tool_in_the_symbol_editor",
    "e2e::library::a_newcomer_lays_out_a_footprint_with_pads_and_a_drawing",
    "e2e::library::a_newcomer_exports_their_edited_part_to_a_file",
    "e2e::library::a_newcomer_exports_a_part_with_unknown_nodes_and_loses_none_of_them",
    "e2e::library::a_newcomer_exports_a_footprint_and_keeps_its_pad_details_and_extra_nodes",
    "e2e::library::a_newcomer_cancels_a_symbol_export_chooser_without_writing",
    "e2e::library::a_newcomer_exports_a_symbol_without_typing_a_path",
];

fn files_below(folder: &std::path::Path, found: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            files_below(&path, found);
        } else {
            found.push(path.display().to_string());
        }
    }
}

/// Runs `covered` story filters with sentinel folders and checks they stay empty.
fn stories_leave_the_real_folders_untouched(
    part: &str,
    covered: &[&str],
    skipped: &[&str],
    min_stories: u32,
) -> Result<(), String> {
    if std::env::var_os(INNER).is_some() {
        return Ok(());
    }
    let root =
        std::env::temp_dir().join(format!("pcbcraft-sentinel-{}-{part}", std::process::id()));
    let sentinel = |name: &str| -> Result<std::path::PathBuf, String> {
        let folder = root.join(name);
        std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        Ok(folder)
    };
    let (home, config, appdata, cache) = (
        sentinel("home")?,
        sentinel("config")?,
        sentinel("appdata")?,
        sentinel("cache")?,
    );
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut cmd = std::process::Command::new(exe);
    cmd.args(["--test-threads=8"])
        .args(covered)
        .args(["--skip", "configuration_folder_untouched"])
        .args(["--skip", "config_proof"]);
    for name in skipped {
        cmd.args(["--skip", name]);
    }
    let run = cmd
        .env(INNER, "1")
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", &config)
        .env("APPDATA", &appdata)
        .env("XDG_CACHE_HOME", &cache)
        .env("LOCALAPPDATA", &cache)
        .output()
        .map_err(|e| e.to_string())?;
    let mut found = Vec::new();
    for folder in [&home, &config, &appdata, &cache] {
        files_below(folder, &mut found);
    }
    let _ = std::fs::remove_dir_all(&root);
    let log = String::from_utf8_lossy(&run.stdout);
    let tail: Vec<&str> = log.lines().rev().take(40).collect();
    assert!(
        found.is_empty(),
        "the suite wrote into the real configuration folders: {found:?}"
    );
    let ran = log
        .lines()
        .find_map(|l| {
            l.strip_prefix("running ")?
                .split(' ')
                .next()?
                .parse::<u32>()
                .ok()
        })
        .unwrap_or_default();
    assert!(
        ran >= min_stories,
        "the sentinel run ran only {ran} stories (wanted at least {min_stories})"
    );
    assert!(
        run.status.success(),
        "the suite failed in the sentinel run:\n{}",
        tail.into_iter().rev().collect::<Vec<_>>().join("\n")
    );
    Ok(())
}

/// Board 3D stories alone. Target under 120 s on hosted runners.
#[test]
fn the_ui_suite_leaves_the_real_configuration_folder_untouched_board3d() -> Result<(), String> {
    stories_leave_the_real_folders_untouched("board3d", &["e2e::board3d"], &[], 20)
}

/// Files and settings stories. Target under 90 s on hosted runners.
#[test]
fn the_ui_suite_leaves_the_real_configuration_folder_untouched_files_settings() -> Result<(), String>
{
    stories_leave_the_real_folders_untouched(
        "files-settings",
        &[
            "e2e::files_home::",
            "e2e::settings::",
            "e2e::settings_freeze::a_",
        ],
        &[],
        12,
    )
}

/// Datasheet, online and tour stories. Target under 90 s on hosted runners.
#[test]
fn the_ui_suite_leaves_the_real_configuration_folder_untouched_datasheet_online_tours()
-> Result<(), String> {
    stories_leave_the_real_folders_untouched(
        "suite-b",
        &["e2e::datasheet", "e2e::online", "e2e::tours_progress"],
        &[],
        8,
    )
}

/// Library tab stories except the editor subset. Target under 120 s on hosted runners.
#[test]
fn the_library_stories_leave_the_real_configuration_folder_untouched() -> Result<(), String> {
    stories_leave_the_real_folders_untouched(
        "library",
        &["e2e::library::"],
        LIBRARY_EDITOR_STORIES,
        30,
    )
}

/// Library editor stories alone. Target under 90 s on hosted runners.
#[test]
fn the_library_editor_stories_leave_the_real_configuration_folder_untouched() -> Result<(), String>
{
    stories_leave_the_real_folders_untouched("library-editor", LIBRARY_EDITOR_STORIES, &[], 28)
}

/// Library dock stories alone. Target under 90 s on hosted runners.
#[test]
fn the_library_dock_stories_leave_the_real_configuration_folder_untouched() -> Result<(), String> {
    stories_leave_the_real_folders_untouched("library-dock", &["e2e::library_dock::"], &[], 20)
}
