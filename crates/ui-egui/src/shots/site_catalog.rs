//! Renders every screen listed in a shot catalog to PNG files with the shot harness.
//!
//! # Rules
//! - The catalog is data: `site/shots.json` lists each image as a name, the desktop app's
//!   capture flags and optional steps (click, hover, key, hold, type, zoom, command, wait).
//! - Each shot gets its own settings folder and a fresh session; nothing is read from the user.
//! - The working folder is the repository root, so no local path shows on screen.
//! - A step whose target is missing fails that shot with its name.
//!
//! # Dependencies
//! - site/shots.json
//! - crates/ui-egui/src/shots/mod.rs (`render_shot` is not used; this harness settles inline)
//! - crates/ui-egui/src/e2e_session.rs (`private_config`)
//! - crates/engine/src/lib.rs (`Session::sample`)
//! - crates/io/src/lib.rs (`load_for_open`)
//!
//! # Do not
//! - Retouch or composite an image here; change the catalog and render again.

use super::super::{App, Preferences};
use egui::{Modifiers, PointerButton, Pos2, Vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use image::RgbaImage;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Frames drawn before a shot may be taken, so capture flags and dialog fades have run.
const LEAD_FRAMES: usize = 45;
/// Frames after a step before the next one.
const STEP_FRAMES: usize = 8;
/// The most frames to wait for two equal renders.
const SETTLE_FRAMES: usize = 200;
/// Window size in points when the catalog names none; the site crops are cut from it.
const DEFAULT_SIZE: [f32; 2] = [1920.0, 1240.0];

fn text<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

/// The value after `flag`, when the next word is not another flag.
fn option(args: &[String], flag: &str) -> Option<String> {
    args.iter()
        .position(|a| a == flag)
        .and_then(|i| args.get(i + 1))
        .filter(|v| !v.starts_with("--"))
        .cloned()
}

/// Build the app the way the desktop entry point does for a `--capture` run.
fn app_for(args: &[String]) -> Result<App, String> {
    let has = |flag: &str| args.iter().any(|a| a == flag);
    let (config, _folder) = crate::e2e_session::private_config("site-shot")?;
    let mut session = if has("--sample") {
        let mut sample = pcbcraft_engine::Session::sample().map_err(|e| e.to_string())?;
        let cut = serde_json::json!({"points":[[3.0,0.0],[57.0,0.0],[60.0,3.0],[60.0,37.0],[57.0,40.0],[3.0,40.0],[0.0,37.0],[0.0,3.0]]});
        sample
            .execute("board.set_outline", cut, None)
            .map_err(|e| e.to_string())?;
        sample
    } else {
        pcbcraft_engine::Session::default()
    };
    session.config = config;
    let project = option(args, "--project");
    if let Some(path) = &project {
        let loaded = pcbcraft_io::load_for_open(Path::new(path))?;
        session.open_project(loaded).map_err(|e| e.to_string())?;
    }
    let mut preferences = Preferences {
        offer_tours: false,
        ..Preferences::default()
    };
    if has("--light") {
        preferences.dark = false;
    }
    let tab = option(args, "--tab");
    // A capture path switches the app into capture mode; the harness renders the
    // picture itself, so nothing is ever written to it.
    let app = App::create_with_recovery(
        pcbcraft_mcp::shared(session),
        preferences,
        Some("target/site-shots/.unused.png".into()),
        tab.as_deref(),
        None,
    );
    let sheet = option(args, "--sheet");
    let mut app = app
        .with_project_path(project)
        .with_capture_select(option(args, "--select"))
        .with_left_tab(option(args, "--left"))
        .with_capture_view(has("--context-menu"))
        .with_capture_menu(option(args, "--menu"))
        .with_capture_sheet(has("--sheet") && sheet.is_none())
        .with_capture_schematic_page(sheet)
        .with_capture_show(option(args, "--show"))
        .with_capture_target(option(args, "--target"))
        .with_capture_tool(option(args, "--add-tool"))
        .with_capture_search(option(args, "--search"))
        .with_capture_view3d(option(args, "--view3d"))
        .with_capture_assistant(option(args, "--assistant"));
    app.recent_designs.clear();
    app.tour.set_unprompted_offers(false);
    app.refresh();
    Ok(app)
}

fn point(value: &Value) -> Result<Pos2, String> {
    let number = |i: usize| {
        value
            .get(i)
            .and_then(Value::as_f64)
            .ok_or_else(|| format!("not a point: {value}"))
    };
    Ok(Pos2::new(number(0)? as f32, number(1)? as f32))
}

fn frames(harness: &mut Harness<'_, App>, count: usize) {
    for _ in 0..count {
        harness.step();
    }
}

fn button(harness: &mut Harness<'_, App>, pos: Pos2, button: PointerButton, pressed: bool) {
    harness.event(egui::Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: Modifiers::NONE,
    });
    harness.step();
}

fn click(harness: &mut Harness<'_, App>, pos: Pos2, which: PointerButton) {
    harness.event(egui::Event::PointerMoved(pos));
    harness.step();
    button(harness, pos, which, true);
    button(harness, pos, which, false);
}

/// The middle of the `nth` control whose accessible name is `label`.
fn named(harness: &Harness<'_, App>, label: &str, nth: usize) -> Result<Pos2, String> {
    harness
        .query_all_by_label(label)
        .nth(nth)
        .map(|node| node.rect().center())
        .ok_or_else(|| format!("no control named {label:?} (number {nth})"))
}

fn run_step(harness: &mut Harness<'_, App>, step: &Value) -> Result<(), String> {
    let nth = step.get("nth").and_then(Value::as_u64).unwrap_or(0) as usize;
    if let Some(label) = text(step, "click") {
        let at = named(harness, label, nth)?;
        click(harness, at, PointerButton::Primary);
    } else if let Some(label) = text(step, "hover") {
        let at = named(harness, label, nth)?;
        harness.event(egui::Event::PointerMoved(at));
    } else if let Some(at) = step.get("click_at") {
        click(harness, point(at)?, PointerButton::Primary);
    } else if let Some(at) = step.get("right_click_at") {
        click(harness, point(at)?, PointerButton::Secondary);
    } else if let Some(at) = step.get("move_to") {
        harness.event(egui::Event::PointerMoved(point(at)?));
    } else if let Some(name) = text(step, "key").or_else(|| text(step, "hold")) {
        let key = egui::Key::from_name(name).ok_or_else(|| format!("unknown key {name:?}"))?;
        let modifiers = if step.get("command").and_then(Value::as_bool) == Some(true) {
            Modifiers::COMMAND
        } else {
            Modifiers::NONE
        };
        harness.event(egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers,
        });
        harness.step();
        // A held key stays down for the picture.
        if step.get("key").is_some() {
            harness.event(egui::Event::Key {
                key,
                physical_key: Some(key),
                pressed: false,
                repeat: false,
                modifiers,
            });
        }
    } else if let Some(name) = text(step, "command") {
        let args = step.get("with").cloned().unwrap_or(Value::Null);
        if !harness.state_mut().tool_call(name, args) {
            return Err(format!("command {name} was refused"));
        }
    } else if let Some(factor) = step.get("zoom").and_then(Value::as_f64) {
        let at = point(step.get("at").ok_or("zoom needs an \"at\" point")?)?;
        harness.event(egui::Event::PointerMoved(at));
        harness.step();
        harness.event(egui::Event::Zoom(factor as f32));
    } else if let Some(words) = text(step, "type") {
        harness.event(egui::Event::Text(words.to_owned()));
    } else if let Some(count) = step.get("wait").and_then(Value::as_u64) {
        frames(harness, count as usize);
    } else {
        return Err(format!("unknown step: {step}"));
    }
    frames(harness, STEP_FRAMES);
    Ok(())
}

/// Draw until library reads are done and two renders match.
fn settled(harness: &mut Harness<'_, App>) -> Result<RgbaImage, String> {
    // No pointer in the picture; menus and held keys stay as they are.
    harness.event(egui::Event::PointerGone);
    let mut previous: Option<RgbaImage> = None;
    for _ in 0..SETTLE_FRAMES {
        std::thread::sleep(Duration::from_millis(15));
        harness.step();
        if harness.state().library.pending.is_some() {
            previous = None;
            continue;
        }
        let image = harness.render()?;
        if previous
            .as_ref()
            .is_some_and(|prev| prev.as_raw() == image.as_raw())
        {
            return Ok(image);
        }
        previous = Some(image);
    }
    previous.ok_or_else(|| "nothing was drawn".to_owned())
}

/// Render one catalog entry.
fn render(entry: &Value) -> Result<RgbaImage, String> {
    let args: Vec<String> = entry
        .get("args")
        .and_then(Value::as_array)
        .ok_or("no args")?
        .iter()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect();
    let size = match entry.get("size") {
        Some(size) => point(size)?.to_vec2(),
        None => Vec2::from(DEFAULT_SIZE),
    };
    let app = app_for(&args)?;
    let mut harness = Harness::builder()
        .wgpu()
        .with_size(size)
        .with_pixels_per_point(1.0)
        .with_step_dt(1.0 / 60.0)
        .with_os(egui::os::OperatingSystem::Nix)
        .build_ui_state(|ui, app: &mut App| app.show(ui), app);
    frames(&mut harness, LEAD_FRAMES);
    if let Some(steps) = entry.get("steps").and_then(Value::as_array) {
        for step in steps {
            run_step(&mut harness, step)?;
        }
    }
    settled(&mut harness)
}

#[test]
#[ignore = "writes screenshots; run it with site/scripts/reshoot.sh"]
fn render_the_shot_catalog() -> Result<(), String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    std::env::set_current_dir(&root).map_err(|e| e.to_string())?;
    let catalog = std::env::var("PCBCRAFT_SHOT_CATALOG").unwrap_or("site/shots.json".into());
    let out =
        PathBuf::from(std::env::var("PCBCRAFT_SHOT_OUT").unwrap_or("target/site-shots".into()));
    let only = std::env::var("PCBCRAFT_SHOT_ONLY").unwrap_or_default();
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let data = std::fs::read_to_string(&catalog).map_err(|e| format!("{catalog}: {e}"))?;
    let data: Value = serde_json::from_str(&data).map_err(|e| format!("{catalog}: {e}"))?;
    let shots = data
        .get("shots")
        .and_then(Value::as_array)
        .ok_or("the catalog has no shots list")?;
    let mut failed = Vec::new();
    for entry in shots {
        let name = text(entry, "name").ok_or("a shot has no name")?;
        if !only.is_empty() && !only.split(',').any(|wanted| wanted == name) {
            continue;
        }
        let saved = render(entry).and_then(|image| {
            image
                .save(out.join(format!("{name}.png")))
                .map_err(|e| e.to_string())
        });
        match saved {
            Ok(()) => println!("shot {name}"),
            Err(e) => failed.push(format!("{name}: {e}")),
        }
    }
    if failed.is_empty() {
        Ok(())
    } else {
        Err(failed.join("\n"))
    }
}
