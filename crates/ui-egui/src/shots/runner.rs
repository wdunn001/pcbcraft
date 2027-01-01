//! Runs one catalog shot through the headless harness.
//!
//! # Rules
//! - Steps are thin wrappers over `e2e::support`.
//! - Each shot gets a fresh app; targets resolve through audit ids, not pixels.
//!
//! # Dependencies
//! - crates/ui-egui/src/shots/mod.rs (`render_shot`)
//! - crates/ui-egui/src/e2e/support.rs
//!
//! # Do not
//! - Read the host settings folder.

use super::catalog::Shot;
use super::{RendererId, last_renderer_id, render_shot};
use crate::Tab;
use crate::analyze::Entry;
use crate::e2e::audit;
use crate::e2e::support::{self, scrolled_to, tap_icon, tap_id, type_into};
use egui::Vec2;
use image::RgbaImage;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

const DUMMY_CAPTURE: &str = "target/shots/.unused.png";

/// Build the app for one catalog entry.
pub fn app_for_shot(shot: &Shot, repo: &Path) -> Result<crate::App, String> {
    let (config, _folder) = crate::e2e_session::private_config(&format!("shot-{}", shot.id))?;
    let mut session = if shot.sample || shot.project.as_deref() == Some("sample") {
        pcbcraft_engine::Session::sample().map_err(|e| e.to_string())?
    } else if let Some(path) = shot.project.as_deref() {
        let mut session = pcbcraft_engine::Session::default();
        let loaded = pcbcraft_io::load_for_open(repo.join(path).as_path())?;
        session.open_project(loaded).map_err(|e| e.to_string())?;
        session
    } else {
        pcbcraft_engine::Session::sample().map_err(|e| e.to_string())?
    };
    session.config = config;
    let mut preferences = crate::Preferences {
        offer_tours: false,
        dark: shot.theme != "light",
        ..crate::Preferences::default()
    };
    preferences.normalize_keymaps();
    let tab = tab_name(&shot.tab);
    let mut app = crate::App::create_with_recovery(
        pcbcraft_mcp::shared(session),
        preferences,
        Some(DUMMY_CAPTURE.into()),
        tab,
        None,
    );
    app.recent_designs.clear();
    app.tour.set_unprompted_offers(false);
    app = apply_capture_options(app, shot);
    app = apply_setup_steps(app, shot);
    app.refresh();
    Ok(app)
}

fn tab_name(tab: &str) -> Option<&str> {
    if tab.trim().is_empty() {
        None
    } else {
        Some(tab)
    }
}

fn apply_capture_options(mut app: crate::App, shot: &Shot) -> crate::App {
    if let Some(reference) = shot.select.clone() {
        app = app.with_capture_select(Some(reference));
    }
    if shot.context_menu {
        app = app.with_capture_view(true);
    }
    if let Some(tag) = shot.menu.clone() {
        app = app.with_capture_menu(Some(tag));
    }
    if let Some(scene) = shot.show.clone() {
        app = app.with_capture_show(Some(scene));
    }
    if let Some(name) = shot.target.clone() {
        app = app.with_capture_target(Some(name));
    }
    if let Some(angle) = shot.view3d.clone() {
        app = app.with_capture_view3d(Some(angle));
    }
    app
}

fn apply_setup_steps(mut app: crate::App, shot: &Shot) -> crate::App {
    for step in &shot.steps {
        if let Some(toml::Value::String(which)) = step.get("left") {
            app = app.with_left_tab(Some(which.clone()));
        }
        if let Some(toml::Value::String(query)) = step.get("search") {
            app = app.with_capture_search(Some(query.clone()));
        }
        if let Some(value) = step.get("sheet") {
            match value {
                toml::Value::Boolean(open) => {
                    app = app.with_capture_sheet(*open);
                }
                toml::Value::String(page) => {
                    app = app.with_capture_schematic_page(Some(page.clone()));
                }
                _ => {}
            }
        }
    }
    app
}

/// Map a catalog key to the audit control id used by `tap_id`.
///
/// A control the app does not show and one it shows past the edge of the screen are told
/// apart in the error, so a renamed key does not read like a layout problem.
pub fn audit_id_for_key(
    ctx: &egui::Context,
    app: &mut crate::App,
    shot_id: &str,
    key: &str,
) -> Result<String, String> {
    let painted = pcbcraft_text::lookup_known(key)
        .ok_or_else(|| format!("{shot_id}: missing catalog key `{key}`"))?;
    support::frame(ctx, app, vec![], egui::Modifiers::NONE);
    let controls = audit::controls(ctx, app);
    for control in controls {
        let Some(id) = control.id.as_ref() else {
            continue;
        };
        let Some((_, label)) = id.split_once(':') else {
            continue;
        };
        if label == painted || audit::fold_label(label) == audit::fold_label(&painted) {
            let screen = ctx.content_rect();
            let rect = control.rect;
            if !screen.intersects(rect) || rect.width() <= 0.0 {
                return Err(format!("{shot_id}: `{key}` is not on screen"));
            }
            return Ok(id.clone());
        }
    }
    Err(format!("{shot_id}: no control named by `{key}` is shown"))
}

/// Run every interactive step; fails with the shot id and key when a target is missing.
pub fn run_steps(ctx: &egui::Context, app: &mut crate::App, shot: &Shot) -> Result<(), String> {
    for step in &shot.steps {
        if step.contains_key("left") || step.contains_key("search") || step.contains_key("sheet") {
            continue;
        }
        run_one_step(ctx, app, shot, step)?;
    }
    Ok(())
}

fn run_one_step(
    ctx: &egui::Context,
    app: &mut crate::App,
    shot: &Shot,
    step: &BTreeMap<String, toml::Value>,
) -> Result<(), String> {
    if let Some(toml::Value::String(name)) = step.get("tab") {
        let (tab, entry) = parse_tab(name)?;
        if let Some(entry) = entry {
            app.analyze.entry = entry;
        }
        app.change_tab(tab);
        support::frame(ctx, app, vec![], egui::Modifiers::NONE);
        return Ok(());
    }
    if let Some(toml::Value::String(key)) = step.get("tap_key") {
        let id = audit_id_for_key(ctx, app, &shot.id, key)?;
        tap_id(ctx, app, &id)?;
        return Ok(());
    }
    if let Some(toml::Value::String(icon)) = step.get("tap_icon") {
        tap_icon(ctx, app, icon)?;
        return Ok(());
    }
    if let Some(toml::Value::String(key)) = step.get("type_key") {
        let id = audit_id_for_key(ctx, app, &shot.id, key)?;
        let text = step
            .get("text")
            .and_then(toml::Value::as_str)
            .ok_or_else(|| format!("{}: type_key needs text", shot.id))?;
        type_into(ctx, app, &id, text)?;
        return Ok(());
    }
    if let Some(toml::Value::String(name)) = step.get("key") {
        let key =
            egui::Key::from_name(name).ok_or_else(|| format!("{}: unknown key {name}", shot.id))?;
        support::frame(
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
        support::frame(
            ctx,
            app,
            vec![egui::Event::Key {
                key,
                physical_key: Some(key),
                pressed: false,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            egui::Modifiers::NONE,
        );
        return Ok(());
    }
    if let Some(toml::Value::String(key)) = step.get("hover_key") {
        let id = audit_id_for_key(ctx, app, &shot.id, key)?;
        let center = audit::controls(ctx, app)
            .into_iter()
            .find(|c| c.id.as_deref() == Some(id.as_str()))
            .map(|c| c.rect.center())
            .ok_or_else(|| format!("{}: `{key}` is not on screen", shot.id))?;
        support::frame(
            ctx,
            app,
            vec![egui::Event::PointerMoved(center)],
            egui::Modifiers::NONE,
        );
        return Ok(());
    }
    if let Some(toml::Value::String(key)) = step.get("scroll_to_key") {
        let painted = pcbcraft_text::lookup(key, &[]);
        scrolled_to(ctx, app, &painted)?;
        return Ok(());
    }
    if let Some(toml::Value::Integer(frames)) = step.get("wait_frames") {
        let n = usize::try_from(*frames)
            .map_err(|_| format!("{}: wait_frames out of range", shot.id))?;
        for _ in 0..n {
            support::frame(ctx, app, vec![], egui::Modifiers::NONE);
        }
        return Ok(());
    }
    if let Some(toml::Value::Table(call)) = step.get("tool_call") {
        let name = call
            .get("name")
            .and_then(toml::Value::as_str)
            .ok_or_else(|| format!("{}: tool_call needs name", shot.id))?;
        let json = match call.get("json") {
            None => Value::Null,
            Some(value) => toml_to_json(value.clone())?,
        };
        if !app.tool_call(name, json) {
            return Err(format!("{}: tool_call {name} failed", shot.id));
        }
        return Ok(());
    }
    if step.contains_key("open_dialog")
        || step.contains_key("click_pad")
        || step.contains_key("click_point")
    {
        return Err(format!("{}: step kind is not wired yet", shot.id));
    }
    Err(format!("{}: empty or unknown step", shot.id))
}

fn toml_to_json(value: toml::Value) -> Result<Value, String> {
    Ok(match value {
        toml::Value::String(s) => Value::String(s),
        toml::Value::Integer(i) => Value::Number(i.into()),
        toml::Value::Float(f) => serde_json::Number::from_f64(f)
            .map(Value::Number)
            .ok_or_else(|| format!("json number out of range: {f}"))?,
        toml::Value::Boolean(b) => Value::Bool(b),
        toml::Value::Array(items) => Value::Array(
            items
                .into_iter()
                .map(toml_to_json)
                .collect::<Result<Vec<_>, _>>()?,
        ),
        toml::Value::Table(map) => {
            let mut object = serde_json::Map::new();
            for (key, item) in map {
                object.insert(key, toml_to_json(item)?);
            }
            Value::Object(object)
        }
        toml::Value::Datetime(_) => Value::Null,
    })
}

/// The main tab a step names, and the Analyze entry to open on it when the name is one.
fn parse_tab(name: &str) -> Result<(Tab, Option<Entry>), String> {
    let tab = match name {
        "files" => Tab::Files,
        "schematic" => Tab::Schematic,
        "pcb" | "layout" => Tab::Pcb,
        "analyze" => Tab::Analyze,
        "rules" => return Ok((Tab::Analyze, Some(Entry::RuleSets))),
        "library" | "libraries" | "symbol-editor" | "footprint-editor" => Tab::Library,
        "plots" => Tab::PlotFiles,
        "3d" => Tab::Board3d,
        "settings" => Tab::Settings,
        other => return Err(format!("unknown tab {other}")),
    };
    Ok((tab, None))
}

/// Fails when two settled images are not byte-identical.
pub(crate) fn same_shot_bytes(first: &RgbaImage, second: &RgbaImage) -> Result<(), String> {
    if first.as_raw() != second.as_raw() {
        return Err("two renders of the same shot differ".into());
    }
    Ok(())
}

/// Render twice; fails when the settled frames differ.
pub fn render_twice_stable(
    app: &mut crate::App,
    size: Vec2,
    scale: f32,
) -> Result<RgbaImage, String> {
    let first = render_shot(app, size, scale)?;
    let second = render_shot(app, size, scale)?;
    same_shot_bytes(&first, &second)?;
    Ok(first)
}

/// Run one shot end to end and return the settled image plus renderer id.
pub fn run_shot(shot: &Shot, repo: &Path) -> Result<(RgbaImage, RendererId), String> {
    let mut app = app_for_shot(shot, repo)?;
    let ctx = egui::Context::default();
    for _ in 0..45 {
        support::frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    run_steps(&ctx, &mut app, shot)?;
    let size = Vec2::new(shot.size[0], shot.size[1]);
    let image = render_twice_stable(&mut app, size, shot.scale)?;
    let renderer = last_renderer_id().ok_or("renderer id was not recorded")?;
    Ok((image, renderer))
}
