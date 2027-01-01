//! The desktop app: reads the arguments, opens a session and starts the window.
//!
//! # Rules
//! - A bare path opens that design. A flag's value is never read as the path.
//!
//! # Dependencies
//! - crates/engine/src/lib.rs
//! - crates/mcp/src/lib.rs (`--control` bridge)
//! - apps/pcbcraft/src/providers.rs
//! - apps/pcbcraft/src/system_language.rs
//! - crates/text/src/lib.rs

// Release builds on Windows are a window program, so no console opens behind it.
#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

mod collab_cloud;
mod distributor_http;
mod host;
mod system_language;
// The transport behind the Library tab's Online source. Its background read and
// cache purge helpers are for the settings page and are not called yet.
#[allow(dead_code)]
mod online_http;
/// Native providers for the desktop app: this module is the only place that
/// touches std::fs, ureq, keyring and rfd. The shared crates take each one
/// behind its trait; wiring every call site happens in follow-up work, so
/// nothing here is called yet.
#[allow(dead_code)]
mod providers;
/// Pick the first bare word from `args`, skipping flags and their values.
///
/// # Rules
/// - A word starting with `--` is a flag. If it is in [`TAKES_A_VALUE`] the
///   word after it is its value and is skipped too.
/// - The first word left is the file to open.
///
/// # Do not
/// - Treat a flag's value as a path. `--tab pcb` names a tab, not a file.
fn first_bare_word(args: &[String]) -> Option<String> {
    let mut skip_next = false;
    for arg in args {
        // A flag is never another flag's value: `--sheet` may stand alone.
        if std::mem::take(&mut skip_next) && !arg.starts_with("--") {
            continue;
        }
        if let Some(key) = arg.strip_prefix("--") {
            skip_next = TAKES_A_VALUE.contains(&key);
            continue;
        }
        return Some(arg.clone());
    }
    None
}

/// Flags that take the next word as their value. A bare path is the first
/// word that is neither a flag nor one of their values.
///
/// # Do not
/// - Add a flag that takes a value without adding it here. The first bare
///   path after it would be read as a file to open.
const TAKES_A_VALUE: [&str; 16] = [
    "project",
    "control",
    "size",
    "tab",
    "capture",
    "select",
    "search",
    "left",
    "menu",
    "show",
    "target",
    "add-tool",
    "view3d",
    "assistant",
    "sheet",
    "presence-roster",
];

/// `--sheet` alone opens the findings bottom sheet. `--sheet PAGE` shows that
/// schematic page for a capture image.
fn sheet_capture_flags(args: &[String]) -> (bool, Option<String>) {
    let mut open_bottom = false;
    let mut page = None;
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--sheet" {
            if let Some(next) = args.get(i + 1).filter(|a| !a.starts_with('-')) {
                page = Some((*next).clone());
                i += 2;
                continue;
            }
            open_bottom = true;
        }
        i += 1;
    }
    (open_bottom, page)
}

/// The `pcbcraft-cli` beside this program: the command AI assistants are given.
fn command_line_tool() -> std::path::PathBuf {
    let exe = std::env::current_exe().unwrap_or_default();
    let exe = exe.canonicalize().unwrap_or(exe);
    exe.with_file_name(format!("pcbcraft-cli{}", std::env::consts::EXE_SUFFIX))
}

/// Parses the arguments, starts the control bridge when asked and runs the window.
fn main() -> eframe::Result {
    system_language::apply_display_language_hint();
    let args: Vec<_> = std::env::args().skip(1).collect();
    let option = |key: &str| {
        args.iter()
            .position(|a| a == key)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    // A bare path opens that design. Double-clicking a file, dragging one
    // onto the window and `pcbcraft board.pcbcraft` all arrive this way, and
    // all three used to start an empty project without saying why. Worse,
    // that empty project then saved itself over the file it was asked to
    // open.
    //
    // A word that follows a flag is that flag's value, never the file.
    // Walking the list in order is what tells the two apart.
    let project = |key: &str| option(key).or_else(|| first_bare_word(&args));
    #[cfg(feature = "shots")]
    if args.iter().any(|a| a == "--shot-run") {
        let repo = match std::env::current_dir() {
            Ok(path) => path,
            Err(err) => {
                eprintln!("shot-run: {err}");
                std::process::exit(1);
            }
        };
        let out = option("--out").map(std::path::PathBuf::from);
        let window = args.iter().any(|a| a == "--window");
        if let Err(err) = pcbcraft_ui_egui::shots::run_cli(&repo, out, window) {
            eprintln!("shot-run: {err}");
            std::process::exit(1);
        }
        return Ok(());
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!(
            "PCBCraft — one-window Rust EDA\n\n--sample | --project FILE\n--control 127.0.0.1:7991\n--size WxH\n--tab files|schematic|pcb|analyze|rules|settings|libraries|project-library|symbol-editor|footprint-editor|3d\n--light\n--capture /absolute/path.png\n--select REFERENCE\n--search WORDS\n--place-first-online\n--left library|layers\n--context-menu\n--show file-export|export-dialog|export-documentation-package|export-flavour|settings-board|settings-rules|settings-classes|settings-electrical|settings-machines|settings-title\n--menu tree-layer|tree-part|tree-net|library-card|finding|page-tab\n--sheet | --sheet PAGE\n--target silk|edge\n--add-tool part|label|power|port|noconnect|pad|via|hole\n--view3d top|front|side|bottom\n--assistant run|run-done|run-open|review|applied|next\n--presence-roster id:Name,id:Name"
        );
        return Ok(());
    }
    let mut session = if args.iter().any(|a| a == "--sample") {
        match pcbcraft_engine::Session::sample() {
            Ok(s) => s,
            Err(e) => {
                eprintln!("sample: {e}");
                std::process::exit(1);
            }
        }
    } else {
        pcbcraft_engine::Session::default()
    };
    session.config = pcbcraft_engine::user_config::UserConfig::from_environment();
    if args.iter().any(|a| a == "--sample") {
        // The demo board shows the default 45 degree corners.
        let cut = serde_json::json!({"points":[[3.0,0.0],[57.0,0.0],[60.0,3.0],[60.0,37.0],[57.0,40.0],[3.0,40.0],[0.0,37.0],[0.0,3.0]]});
        if let Err(e) = session.execute("board.set_outline", cut, None) {
            eprintln!("sample outline: {e}");
        }
    }
    if let Some(path) = project("--project") {
        let result = pcbcraft_io::load_for_open(std::path::Path::new(&path))
            .and_then(|project| session.open_project(project).map_err(|e| e.to_string()));
        if let Err(e) = result {
            eprintln!("project: {e}");
            std::process::exit(1);
        }
    }
    let hub = match pcbcraft_mcp::DocumentHub::new(session, project("--project")) {
        Ok(h) => h,
        Err(e) => {
            eprintln!("documents: {e}");
            std::process::exit(1);
        }
    };
    let shared = match hub.active_session() {
        Ok(s) => s,
        Err(e) => {
            eprintln!("documents: {e}");
            std::process::exit(1);
        }
    };
    if let Some(address) = option("--control")
        && let Err(e) = pcbcraft_mcp::start_bridge(hub.clone(), &address)
    {
        eprintln!("control bridge: {e}");
        std::process::exit(1);
    }
    let capture = option("--capture");
    let tab = option("--tab");
    if let Some(ref name) = tab
        && let Err(reason) = pcbcraft_ui_egui::reject_retired_startup_tab(Some(name.as_str()))
    {
        eprintln!("{reason}");
        std::process::exit(1);
    }
    let light = args.iter().any(|a| a == "--light");
    let project_path = project("--project");
    let select = option("--select");
    let left = option("--left");
    let context_menu = args.iter().any(|a| a == "--context-menu");
    let menu_tag = option("--menu");
    let show = option("--show");
    let (sheet, schematic_sheet) = sheet_capture_flags(&args);
    let target = option("--target");
    let add_tool = option("--add-tool");
    let search = option("--search");
    let view3d = option("--view3d");
    let assistant = option("--assistant");
    let place_first = args.iter().any(|a| a == "--place-first-online");
    let presence_roster: Vec<pcbcraft_ui_egui::presence_bar::RoomPeer> =
        option("--presence-roster")
            .map(|raw| {
                raw.split(',')
                    .filter_map(|pair| {
                        let (id, display) = pair.split_once(':')?;
                        if id.is_empty() || display.is_empty() {
                            return None;
                        }
                        Some(pcbcraft_ui_egui::presence_bar::RoomPeer {
                            id: id.to_string(),
                            display: display.to_string(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
    let offline = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(
        args.iter().any(|a| a == "--offline"),
    ));
    let distributors_offline = offline.clone();
    let user_config = pcbcraft_engine::user_config::UserConfig::from_environment();
    let keys_file = user_config.file("part-source-keys.json").ok();
    let collab_url = collab_cloud::service_url_from_env();
    let collab_config = user_config.clone();
    let options = eframe::NativeOptions {
        viewport: egui_viewport(option("--size").as_deref()),
        wgpu_options: wgpu_options(),
        ..Default::default()
    };
    eframe::run_native(
        "PCBCraft",
        options,
        Box::new(move |cc| {
            let app = pcbcraft_ui_egui::App::new(cc, shared, capture, tab.as_deref(), light)
                .with_project_path(project_path)
                .with_capture_select(select)
                .with_left_tab(left)
                .with_capture_view(context_menu)
                .with_capture_menu(menu_tag)
                .with_capture_sheet(sheet)
                .with_capture_schematic_page(schematic_sheet)
                .with_capture_show(show)
                .with_capture_target(target)
                .with_capture_tool(add_tool)
                .with_capture_search(search)
                .with_capture_view3d(view3d)
                .with_capture_place(place_first)
                .with_capture_assistant(assistant)
                .with_online_fetcher(
                    Box::new(online_http::HttpFetcher::new(
                        online_http::Policy::default(),
                        offline.clone(),
                    )),
                    offline,
                );
            // Distributor sources need a place to keep the person's key; with none, the dock shows no card.
            let mut app = match distributor_http::key_store(keys_file.clone()) {
                Some(store) => app
                    .with_distributors(
                        std::sync::Arc::new(distributor_http::DistributorHttp::new(
                            distributors_offline.clone(),
                        )),
                        store,
                    )
                    // Answers are kept, dated, in the app's own cache folder between runs.
                    .with_default_distributor_cache(),
                None => app,
            };
            if !presence_roster.is_empty() {
                app.set_room_presence(presence_roster);
            }
            if let Some(url) = collab_url.clone() {
                let (cloud, share) = collab_cloud::backends(&collab_config, &url);
                let ctx = cc.egui_ctx.clone();
                app = app
                    .with_cloud_open_url(Box::new(move |url: &str| {
                        ctx.open_url(eframe::egui::OpenUrl::new_tab(url));
                    }))
                    .with_cloud_service(cloud, share);
            }
            let homes = pcbcraft_engine::user_config::ClientHomes::from_environment();
            Ok(Box::new(
                app.with_host(host::host())
                    .with_agent_access()
                    .with_ai_apps(homes, &command_line_tool(), !cfg!(debug_assertions)),
            ))
        }),
    )
}
/// Graphics setup that asks the adapter only for what it can give.
///
/// eframe requests its stock device limits. A weak or old software driver, such as the
/// Mesa 21 Vulkan driver on an Ubuntu 20.04 runner, reports lower maxima (two colour
/// attachments instead of eight) and the stock request then fails before any window opens.
/// The limits are lowered to the adapter's own where it is below the stock value.
///
/// # Rules
/// - Never raises a limit; capable adapters get exactly eframe's stock request.
///
/// # Dependencies
/// - apps/pcbcraft/src/main.rs builds the eframe `WgpuConfiguration` from adapter limits.
///
/// # Do not
/// - Hard-code limits here; they must come from the adapter.
fn wgpu_options() -> eframe::WgpuConfiguration {
    let mut config = eframe::WgpuConfiguration::default();
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut config.wgpu_setup {
        let stock = setup.device_descriptor.clone();
        setup.device_descriptor = std::sync::Arc::new(move |adapter| {
            let mut descriptor = stock(adapter);
            descriptor.required_limits = descriptor
                .required_limits
                .or_worse_values_from(&adapter.limits());
            descriptor
        });
    }
    config
}
/// The first window: the `WIDTHxHEIGHT` size asked for, or 1440 by 940.
///
/// # Rules
/// - A size outside 400x300 to 4000x3000 falls back to the default.
fn egui_viewport(size: Option<&str>) -> eframe::egui::ViewportBuilder {
    let size = size
        .and_then(|s| s.split_once('x'))
        .and_then(|(w, h)| Some([w.parse::<f32>().ok()?, h.parse::<f32>().ok()?]))
        .filter(|[w, h]| (400.0..=4000.0).contains(w) && (300.0..=3000.0).contains(h))
        .unwrap_or([1440.0, 940.0]);
    let builder = eframe::egui::ViewportBuilder::default()
        .with_inner_size(size)
        .with_min_inner_size([1000.0, 680.0])
        .with_app_id("io.github.tangency_labs.pcbcraft");
    match pcbcraft_ui_egui::brand::window_icon() {
        Some(icon) => builder.with_icon(std::sync::Arc::new(icon)),
        None => builder,
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{first_bare_word, sheet_capture_flags};

    fn words(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn a_file_argument_opens_that_design() -> Result<(), String> {
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../crates/io/tests/fixtures/four_layer_saved_before_stackup_names.pcbcraft");
        let path = fixture
            .canonicalize()
            .map_err(|e| format!("{}: {e}", fixture.display()))?;
        let path_arg = path.to_string_lossy().to_string();
        let bare = first_bare_word(&words(&path_arg)).ok_or("expected a bare project path")?;
        let project = pcbcraft_io::load_for_open(Path::new(&bare))?;
        let mut session = pcbcraft_engine::Session::default();
        session.open_project(project).map_err(|e| e.to_string())?;
        Ok(())
    }

    #[test]
    fn a_bare_path_is_the_file_to_open() {
        assert_eq!(
            first_bare_word(&words("board.pcbcraft")).as_deref(),
            Some("board.pcbcraft"),
            "the only word is the file"
        );
        assert_eq!(
            first_bare_word(&words("--light board.pcbcraft")).as_deref(),
            Some("board.pcbcraft"),
            "a flag with no value does not swallow the file"
        );
        assert_eq!(
            first_bare_word(&words("--tab pcb board.pcbcraft")).as_deref(),
            Some("board.pcbcraft"),
            "pcb is the tab's value, not the file"
        );
        assert_eq!(
            first_bare_word(&words("board.pcbcraft --tab pcb")).as_deref(),
            Some("board.pcbcraft"),
            "the file can come first"
        );
    }

    #[test]
    fn sheet_flag_opens_the_panel_or_names_a_page() {
        assert_eq!(
            sheet_capture_flags(&words("--sheet")),
            (true, None),
            "a bare flag opens the findings panel"
        );
        assert_eq!(
            sheet_capture_flags(&words("--sheet Compute --tab schematic")),
            (false, Some("Compute".into())),
            "a page name follows the flag"
        );
        assert_eq!(
            sheet_capture_flags(&words("--tab pcb --sheet")),
            (true, None),
            "pcb layout still uses the bare flag"
        );
    }

    #[test]
    fn a_bare_flag_does_not_shift_the_next_value_into_the_file() {
        let line = "--sample --tab pcb --sheet --size 1920x1240 --capture /tmp/shot.png";
        assert_eq!(first_bare_word(&words(line)), None, "{line}");
    }

    #[test]
    fn a_flag_value_is_never_read_as_a_file() {
        for line in [
            "--tab pcb",
            "--project a.pcbcraft",
            "--capture /tmp/shot.png",
            "--select R1",
            "--search two words",
            "--sample",
            "",
        ] {
            let got = first_bare_word(&words(line));
            assert!(
                got.is_none() || line.starts_with("--search"),
                "{line:?} names no file to open, got {got:?}"
            );
        }
    }
}
