//! Replays story modules against sentinel configuration folders on disk.
//!
//! Each test spawns a child that runs only its filters, so hosted CI stays under
//! half of its nextest slow timeout. The three suite tests and the two library tests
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
    let run = std::process::Command::new(exe)
        .args(["--test-threads=8"])
        .args(covered)
        .args(["--skip", "configuration_folder_untouched"])
        .args(["--skip", "config_proof"])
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
    stories_leave_the_real_folders_untouched("board3d", &["e2e::board3d"], 20)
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
        8,
    )
}

/// Library tab stories alone. Target under 120 s on hosted runners.
#[test]
fn the_library_stories_leave_the_real_configuration_folder_untouched() -> Result<(), String> {
    stories_leave_the_real_folders_untouched("library", &["e2e::library::"], 20)
}

/// Library dock stories alone. Target under 90 s on hosted runners.
#[test]
fn the_library_dock_stories_leave_the_real_configuration_folder_untouched() -> Result<(), String> {
    stories_leave_the_real_folders_untouched("library-dock", &["e2e::library_dock::"], 20)
}
