//! The user guide, run against the app.
//!
//! `docs/shots/guide.scenes` drives the window and takes the guide's pictures. The test then
//! fails on a control, menu path or shortcut in `docs/guide/en/` that the app does not show.
//!
//! # Rules
//! - A name that is not on screen fails the run, so a script or page cannot drift from the app.
//! - `{{ui:key}}` and `{{seen:Label}}` in a page must each be seen in some scene.
//! - `{{ui:menu.a}}, then {{ui:menu.b}}` is a menu path and is clicked in order.
//!
//! # Dependencies
//! - docs/shots/guide.scenes
//! - docs/shots/catalog.toml
//! - docs/guide/en/
//! - crates/ui-egui/src/shots/mod.rs
//! - crates/ui-egui/src/keymap.rs

use super::super::analyze::Entry;
use super::super::keymap::{Keymap, action_label, format_chord, rebindable_actions};
use super::super::{App, Tab};
use super::shot_app;
use egui_kittest::Harness;
use egui_kittest::kittest::NodeT as _;
use serde_json::json;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

const SIZE: egui::Vec2 = egui::Vec2::new(1440.0, 900.0);

type Shot<'a> = Harness<'a, App>;

fn settle(h: &mut Shot<'_>) {
    for _ in 0..12 {
        h.step();
    }
}

fn point(h: &mut Shot<'_>, pos: egui::Pos2) {
    h.event(egui::Event::PointerMoved(pos));
    h.step();
}

fn press(h: &mut Shot<'_>, pos: egui::Pos2, button: egui::PointerButton) {
    point(h, pos);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        h.step();
    }
    settle(h);
}

/// Every node with a label, as `role|label|x|y`.
fn names(h: &Shot<'_>) -> Vec<(String, String, egui::Rect)> {
    h.root()
        .children_recursive()
        .filter_map(|n| {
            let node = n.accesskit_node();
            let label = node.label().or_else(|| node.value())?;
            node.raw_bounds()?;
            Some((format!("{:?}", node.role()), label, n.rect()))
        })
        .collect()
}

fn find(h: &Shot<'_>, text: &str, nth: usize) -> Result<egui::Pos2, String> {
    if let Some(icon) = text.strip_prefix("icon:") {
        return h
            .state()
            .icon_rects()
            .get(icon)
            .map(egui::Rect::center)
            .ok_or_else(|| {
                let have: Vec<_> = h.state().icon_rects().keys().cloned().collect();
                format!("no icon `{icon}`; have {}", have.join(" "))
            });
    }
    let all = names(h);
    let hit = |exact: bool| {
        all.iter()
            .filter(|(role, label, _)| {
                role != "Window"
                    && if exact {
                        label == text
                    } else {
                        label.starts_with(text)
                    }
            })
            .nth(nth)
            .map(|(_, _, r)| r.center())
    };
    hit(true)
        .or_else(|| hit(false))
        .ok_or_else(|| format!("`{text}` is not on screen"))
}

fn numbers(text: &str) -> Result<egui::Pos2, String> {
    let mut parts = text.split_whitespace().map(str::parse::<f32>);
    match (parts.next(), parts.next()) {
        (Some(Ok(x)), Some(Ok(y))) => Ok(egui::pos2(x, y)),
        _ => Err(format!("`{text}` is not two numbers")),
    }
}

fn key_named(text: &str) -> Result<(egui::Key, egui::Modifiers), String> {
    let mut mods = egui::Modifiers::NONE;
    let mut rest = text;
    if let Some(r) = rest.strip_prefix("Ctrl+") {
        mods = egui::Modifiers::COMMAND;
        rest = r;
    }
    egui::Key::from_name(rest)
        .map(|k| (k, mods))
        .ok_or_else(|| format!("unknown key `{text}`"))
}

struct Run {
    root: PathBuf,
    /// Scratch folder for files the scenes save, and for pictures of a failed step.
    tmp: PathBuf,
    out: Option<PathBuf>,
    seen: BTreeSet<String>,
    shots: BTreeSet<String>,
}

fn harness<'a>(app: App) -> Shot<'a> {
    let mut h = Harness::builder()
        .wgpu()
        .with_size(SIZE)
        .with_pixels_per_point(1.0)
        .with_step_dt(1.0 / 60.0)
        .with_os(egui::os::OperatingSystem::Nix)
        .build_ui_state(|ui, app: &mut App| app.show(ui), app);
    settle(&mut h);
    h
}

fn save_picture(h: &mut Shot<'_>, path: &Path) -> Result<(), String> {
    let image = h.render()?;
    // The harness draws an 8 point margin around the window.
    let (w, h_px) = image.dimensions();
    image::imageops::crop_imm(&image, 8, 8, w - 16, h_px - 16)
        .to_image()
        .save(path)
        .map_err(|e| e.to_string())
}

fn run_line(h: &mut Shot<'_>, line: &str, run: &mut Run) -> Result<(), String> {
    let line = line.replace("{tmp}", &run.tmp.to_string_lossy());
    let (verb, rest) = line.split_once(' ').unwrap_or((&line, ""));
    let rest = rest.trim();
    match verb {
        "open" => {
            let app = h.state_mut();
            let ok = if rest == "sample" {
                app.tool_call("sample_design", json!({}))
            } else if rest == "new" {
                app.tool_call("new_design", json!({}))
            } else {
                let path = run.root.join(rest);
                app.tool_call("open", json!({"path": path.to_string_lossy()}))
            };
            app.home_open = false;
            app.select(None);
            if !ok {
                return Err(format!("could not open {rest}: {}", app.message));
            }
            settle(h);
        }
        "tab" => {
            if rest == "rules" {
                let app = h.state_mut();
                app.analyze.entry = Entry::RuleSets;
                app.change_tab(Tab::Analyze);
            } else {
                let tab = match rest {
                    "files" => Tab::Files,
                    "schematic" => Tab::Schematic,
                    "layout" => Tab::Pcb,
                    "analyze" => Tab::Analyze,
                    "library" => Tab::Library,
                    "manufacture" => Tab::PlotFiles,
                    "3d" => Tab::Board3d,
                    "settings" => Tab::Settings,
                    _ => return Err(format!("unknown tab {rest}")),
                };
                h.state_mut().change_tab(tab);
            }
            settle(h);
        }
        "click" | "rclick" | "hover" => {
            let (nth, text) = match rest.strip_prefix('#').and_then(|r| r.split_once(' ')) {
                Some((n, t)) => (n.parse().map_err(|e| format!("{e}"))?, t),
                None => (0, rest),
            };
            let pos = find(h, text, nth)?;
            match verb {
                "click" => press(h, pos, egui::PointerButton::Primary),
                "rclick" => press(h, pos, egui::PointerButton::Secondary),
                _ => {
                    point(h, pos);
                    for _ in 0..90 {
                        h.step();
                    }
                }
            }
        }
        "at" => press(h, numbers(rest)?, egui::PointerButton::Primary),
        "rat" => press(h, numbers(rest)?, egui::PointerButton::Secondary),
        "drag" => {
            let mut n = rest.split_whitespace();
            let mut next = || n.next().map(str::to_owned).unwrap_or_default();
            let from = numbers(&format!("{} {}", next(), next()))?;
            let to = numbers(&format!("{} {}", next(), next()))?;
            let button = |pos, pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            point(h, from);
            h.event(button(from, true));
            h.step();
            for i in 1..=8 {
                point(h, from + (to - from) * (i as f32 / 8.0));
            }
            h.event(button(to, false));
            settle(h);
        }
        "move" => {
            point(h, numbers(rest)?);
            settle(h);
        }
        "wheel" => {
            h.event(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, rest.parse().map_err(|e| format!("{e}"))?),
                modifiers: egui::Modifiers::NONE,
                phase: egui::TouchPhase::Move,
            });
            for _ in 0..40 {
                h.step();
            }
        }
        "key" => {
            let (key, modifiers) = key_named(rest)?;
            for pressed in [true, false] {
                h.event(egui::Event::Key {
                    key,
                    physical_key: Some(key),
                    pressed,
                    repeat: false,
                    modifiers,
                });
                h.step();
            }
            settle(h);
        }
        "type" => {
            h.event(egui::Event::Text(rest.to_owned()));
            settle(h);
        }
        "see" => {
            if !names(h).iter().any(|(_, label, _)| label.contains(rest)) {
                return Err(format!("`{rest}` is not on screen"));
            }
        }
        "shot" => {
            settle(h);
            if !run.shots.insert(rest.to_owned()) {
                return Err(format!("shot `{rest}` is taken twice"));
            }
            if let Some(out) = &run.out {
                save_picture(h, &out.join(format!("{rest}.png")))?;
            }
        }
        _ => return Err(format!("unknown command {verb}")),
    }
    run.seen
        .extend(names(h).into_iter().map(|(_, label, _)| label));
    Ok(())
}

/// Splits the script into `scene` blocks of numbered lines.
fn scenes(script: &str) -> Vec<Vec<(usize, &str)>> {
    let mut all: Vec<Vec<(usize, &str)>> = Vec::new();
    for (i, line) in script.lines().enumerate() {
        let line = line.trim();
        if line.starts_with("scene") {
            all.push(Vec::new());
        } else if !line.is_empty()
            && !line.starts_with('#')
            && let Some(scene) = all.last_mut()
        {
            scene.push((i + 1, line));
        }
    }
    all
}

/// The guide pages as `(path, text)`.
fn guide_pages(root: &Path) -> Result<Vec<(String, String)>, String> {
    let mut pages = Vec::new();
    for section in ["start", "howto", "reference", "concepts"] {
        let dir = root.join("docs/guide/en").join(section);
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries {
            let path = entry.map_err(|e| e.to_string())?.path();
            if path.extension().is_some_and(|e| e == "md") {
                let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                pages.push((format!("{section}/{name}"), text));
            }
        }
    }
    pages.sort();
    Ok(pages)
}

/// Each `{{ui:key}}` or `{{seen:Label}}` as `(start, end, label)`.
fn directives(
    text: &str,
    english: &HashMap<String, String>,
) -> Result<Vec<(usize, usize, String)>, String> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(at) = text[from..].find("{{") {
        let start = from + at;
        let Some(close) = text[start..].find("}}") else {
            return Err("a directive is not closed".into());
        };
        let body = &text[start + 2..start + close];
        let label = match body.split_once(':') {
            Some(("ui", key)) => english
                .get(key)
                .ok_or_else(|| format!("unknown ui key `{key}`"))?
                .clone(),
            Some(("seen", label)) => label.to_owned(),
            _ => return Err(format!("unknown directive `{body}`")),
        };
        from = start + close + 2;
        found.push((start, from, label));
    }
    Ok(found)
}

/// Runs of directives joined by ", then " that start at a menu in the top bar.
fn menu_paths(text: &str, found: &[(usize, usize, String)]) -> Vec<Vec<String>> {
    let mut paths = Vec::new();
    let mut i = 0;
    while i < found.len() {
        let mut path = vec![found[i].2.clone()];
        while i + 1 < found.len() && &text[found[i].1..found[i + 1].0] == ", then " {
            i += 1;
            path.push(found[i].2.clone());
        }
        if path.len() > 1 && ["File", "Edit", "View", "Help"].contains(&path[0].as_str()) {
            paths.push(path);
        }
        i += 1;
    }
    paths
}

/// True when some node is named `label`, alone or followed by more words.
fn was_seen(seen: &BTreeSet<String>, label: &str) -> bool {
    seen.iter().any(|s| {
        s.strip_prefix(label)
            .is_some_and(|rest| !rest.starts_with(char::is_alphanumeric))
    })
}

/// Opens each menu path on the sample design.
fn walk_menu_path(path: &[String], run: &mut Run) -> Result<(), String> {
    let (app, _folder) = shot_app()?;
    let mut h = harness(app);
    run_line(&mut h, "open sample", run)?;
    for (i, label) in path.iter().enumerate() {
        if i + 1 == path.len() {
            find(&h, label, 0)?;
        } else {
            run_line(&mut h, &format!("click {label}"), run)?;
        }
    }
    Ok(())
}

/// The keyboard page lists every action, each with a key the app binds to it.
fn shortcut_problems(page: &str) -> Vec<String> {
    let keys = Keymap::default_bindings();
    let mut problems = Vec::new();
    let mut listed = Vec::new();
    for row in page.lines().filter(|l| l.starts_with("| ")) {
        let mut cells = row.trim_matches('|').split('|').map(str::trim);
        let (Some(chord), Some(what)) = (cells.next(), cells.next()) else {
            continue;
        };
        if chord == "Key" || chord == "---" {
            continue;
        }
        let action = rebindable_actions().find(|a| action_label(*a) == what);
        match action {
            Some(a) if keys.chords_for(a).iter().any(|c| format_chord(*c) == chord) => {
                listed.push(a);
            }
            _ => problems.push(format!("shortcut `{chord}` does not do `{what}`")),
        }
    }
    for action in rebindable_actions().filter(|a| !listed.contains(a)) {
        problems.push(format!("shortcut page misses `{}`", action_label(action)));
    }
    problems
}

#[test]
fn the_user_guide_matches_the_app() -> Result<(), String> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let read = |p: &str| std::fs::read_to_string(root.join(p)).map_err(|e| format!("{p}: {e}"));
    let script = read("docs/shots/guide.scenes")?;
    let english: HashMap<String, String> =
        pcbcraft_text::parse_json(&read("crates/text/strings/en.json")?)
            .0
            .into_iter()
            .collect();
    let out = std::env::var_os("PCBCRAFT_DOC_OUT").map(PathBuf::from);
    if let Some(out) = &out {
        std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    }
    let tmp = std::env::temp_dir().join(format!("pcbcraft-guide-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let mut run = Run {
        root: root.clone(),
        tmp,
        out,
        seen: BTreeSet::new(),
        shots: BTreeSet::new(),
    };
    let mut problems = Vec::new();
    for scene in scenes(&script) {
        let (app, _folder) = shot_app()?;
        let mut h = harness(app);
        for (number, line) in scene {
            if let Err(e) = run_line(&mut h, line, &mut run) {
                let picture = run.tmp.join(format!("failed-{number}.png"));
                let _ = save_picture(&mut h, &picture);
                problems.push(format!(
                    "guide.scenes:{number}: {line}: {e} (picture: {})",
                    picture.display()
                ));
                break;
            }
        }
    }
    let catalog: BTreeSet<String> = read("docs/shots/catalog.toml")?
        .lines()
        .filter_map(|l| l.strip_prefix("id = "))
        .map(|id| id.trim_matches('"').to_owned())
        .collect();
    for id in catalog.symmetric_difference(&run.shots) {
        problems.push(format!(
            "shot `{id}` is in only one of the catalog and the scenes"
        ));
    }
    for (name, text) in guide_pages(&root)? {
        let found = directives(&text, &english).map_err(|e| format!("{name}: {e}"))?;
        for (_, _, label) in &found {
            if !was_seen(&run.seen, label) {
                problems.push(format!("{name}: no scene shows `{label}`"));
            }
        }
        for path in menu_paths(&text, &found) {
            if let Err(e) = walk_menu_path(&path, &mut run) {
                problems.push(format!("{name}: menu path {}: {e}", path.join(" > ")));
            }
        }
        if name == "reference/shortcuts.md" {
            problems.extend(shortcut_problems(&text));
        }
    }
    if problems.is_empty() {
        let _ = std::fs::remove_dir_all(&run.tmp);
        Ok(())
    } else {
        Err(problems.join("\n"))
    }
}
