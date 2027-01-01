//! End-to-end stories for board placement: copy and freeze parts, edge docking, corner smoothing,
//! length matching and auto-arrange. Each `a_newcomer_*` test drives the real window like a
//! first-time user.
//!
//! # Rules
//! - Tests act through the helpers in `support` and the shared session; they assert on what
//!   the user would see.
//!
//! # Dependencies
//! - crates/ui-egui/src/e2e/support.rs
use std::collections::BTreeSet;

use super::super::*;
use super::support::*;
use crate::file_dialogs::{FileDialogLayoutProbe, Mode, file_dialog_probe_key};
use crate::preferences;
use crate::project_settings;

#[test]
fn a_newcomer_copies_a_part_with_one_click() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let resistor = app
        .project
        .components
        .iter()
        .find(|c| c.reference.starts_with('R'))
        .map(|c| c.id)
        .ok_or("the practice design should carry a resistor")?;
    app.select(Some(resistor));
    app.refresh();
    let refs: Vec<String> = app
        .project
        .components
        .iter()
        .map(|c| c.reference.clone())
        .collect();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        scrolled_to(&ctx, &mut app, "Duplicate")?,
        "a chosen part offers to be copied: {}",
        app.message
    );
    authoring::tests::tap(&ctx, &mut app, "Duplicate")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.refresh();
    let after: Vec<String> = app
        .project
        .components
        .iter()
        .map(|c| c.reference.clone())
        .collect();
    assert_eq!(
        after.len(),
        refs.len() + 1,
        "one more part sits on the board: {refs:?} -> {after:?}"
    );
    assert_eq!(
        after.iter().filter(|r| r.starts_with('R')).count(),
        refs.iter().filter(|r| r.starts_with('R')).count() + 1,
        "the copy got its own new reference: {after:?}"
    );
    Ok(())
}
#[test]
fn a_newcomer_freezes_a_part_so_nothing_moves_it() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.change_tab(Tab::Pcb);
    app.select(Some(10));
    app.refresh();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    // Lock is a Manufacturing toggle in the Properties of a chosen part.
    tap_properties(&ctx, &mut app, "checkbox:Lock in place")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.refresh();
    let frozen = |app: &App| {
        app.project
            .board
            .footprints
            .iter()
            .find(|f| f.id == 10)
            .and_then(|f| f.locked)
            == Some(true)
    };
    assert!(frozen(&app), "one click freezes the part: {}", app.message);
    assert!(
        !app.tool_call(
            "footprint.move",
            json!({"id":10,"position":{"x":20.0,"y":20.0}})
        ),
        "a frozen part refuses to be shoved: {}",
        app.message
    );
    tap_properties(&ctx, &mut app, "checkbox:Lock in place")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.refresh();
    assert!(
        !frozen(&app),
        "unlocking lets the part move freely again: {}",
        app.message
    );
    Ok(())
}
#[test]
fn a_newcomer_docks_a_part_flush_to_the_board_edge() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.select(Some(10));
    app.refresh();
    let before = app
        .project
        .board
        .footprints
        .iter()
        .find(|f| f.id == 10)
        .map(|f| f.position.x)
        .ok_or("the practice board should carry J1's footprint")?;
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        scrolled_to(&ctx, &mut app, "Dock left")?,
        "a chosen footprint offers to sit flush to an edge: {}",
        app.message
    );
    authoring::tests::tap(&ctx, &mut app, "Dock left")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.refresh();
    let after = app
        .project
        .board
        .footprints
        .iter()
        .find(|f| f.id == 10)
        .map(|f| f.position.x)
        .ok_or("the practice board should still carry J1's footprint")?;
    assert!(
        after < before && after > 0.0,
        "the part slid in to kiss the left edge: {before} -> {after}"
    );
    Ok(())
}
#[test]
fn a_newcomer_smooths_a_corner_for_the_etcher() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.tool_call(
        "track.route",
        json!({"from":{"footprint":10,"pad":"1"},"to":{"footprint":11,"pad":"1"},"layer":"F.Cu"}),
    );
    let (id, middle, before) = app
        .project
        .board
        .tracks
        .first()
        .map(|t| {
            (
                t.id,
                Point::new((t.start.x + t.end.x) / 2.0, (t.start.y + t.end.y) / 2.0),
                app.project.board.tracks.len(),
            )
        })
        .ok_or("routing should leave a corner to smooth")?;
    app.change_tab(Tab::Pcb);
    app.canvas_click(middle, 15.0);
    assert_eq!(
        app.selected,
        Some(id),
        "the first leg of the route is picked up: {}",
        app.message
    );
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        scrolled_to(&ctx, &mut app, "Cut corner")?,
        "a wire that meets another offers a corner cut: {}",
        app.message
    );
    authoring::tests::tap(&ctx, &mut app, "Cut corner")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.refresh();
    assert!(
        app.project.board.tracks.len() > before,
        "the cut adds a diagonal so the run turns gently: {}",
        app.message
    );
    Ok(())
}
#[test]
fn a_newcomer_lengthens_a_wire_to_match_its_partner() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.tool_call(
        "track.route",
        json!({"from":{"footprint":10,"pad":"1"},"to":{"footprint":11,"pad":"1"},"layer":"F.Cu"}),
    );
    app.refresh();
    let (id, middle) = app
        .project
        .board
        .tracks
        .first()
        .map(|t| {
            (
                t.id,
                Point::new((t.start.x + t.end.x) / 2.0, (t.start.y + t.end.y) / 2.0),
            )
        })
        .ok_or("routing should leave a wire to tune")?;
    app.change_tab(Tab::Pcb);
    app.canvas_click(middle, 15.0);
    assert_eq!(
        app.selected,
        Some(id),
        "the wire is picked up: {}",
        app.message
    );
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        scrolled_to_at(&ctx, &mut app, "Suggested width", 1280.0)?,
        "the side panel suggests a width for the target impedance: {}",
        app.message
    );
    assert!(
        scrolled_to_at(&ctx, &mut app, "Tune length", 1280.0)?,
        "the side panel offers Tune length: {}",
        app.message
    );
    let before: f64 = app.project.board.tracks.iter().map(track_length).sum();
    app.impedance_ui.tune_target = before + 6.0;
    scrolled_to_at(&ctx, &mut app, "Tune length", 1280.0)?;
    authoring::tests::tap(&ctx, &mut app, "Tune length")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.refresh();
    let after: f64 = app.project.board.tracks.iter().map(track_length).sum();
    assert!(
        after > before + 5.0,
        "the zigzag adds length: {before} -> {after}: {}",
        app.message
    );
    assert!(
        scrolled_to_at(&ctx, &mut app, "Before", 1280.0)?,
        "the panel reports the length before and after: {}",
        app.message
    );
    Ok(())
}

const REFLOW_SIZE: Vec2 = Vec2::new(320.0, 640.0);
/// Wider than the dialog cap so side by side layout cannot grow toward screen width.
const WIDE_REFLOW_SIZE: Vec2 = Vec2::new(1600.0, 640.0);
const SHORT_REFLOW_SIZE: Vec2 = Vec2::new(320.0, 256.0);

/// Wheel lanes over the stacked dialog body scroll, not the window chrome.
fn short_stacked_export_wheel_lanes(screen_height: f32) -> [(f32, f32); 3] {
    let body = (screen_height - 100.0).max(96.0);
    let y = (screen_height - body * 0.5).clamp(72.0, screen_height - 24.0);
    [(160.0, y), (160.0, y + 20.0), (160.0, y + 40.0)]
}

fn practice_at(size: Vec2) -> (egui::Context, App) {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.assistant.agent_detection = Some(super::a11y_gate::no_agent());
    app.tool_call("sample_design", json!({}));
    let ctx = egui::Context::default();
    frame_at(&ctx, &mut app, size, vec![], egui::Modifiers::NONE);
    (ctx, app)
}

fn practice() -> (egui::Context, App) {
    practice_at(REFLOW_SIZE)
}

/// A few frames at the given size so layout settles before measuring.
fn settled_at_size(ctx: &egui::Context, app: &mut App, size: Vec2) -> egui::FullOutput {
    let mut out = frame_at(ctx, app, size, vec![], egui::Modifiers::NONE);
    for _ in 0..2 {
        out = frame_at(ctx, app, size, vec![], egui::Modifiers::NONE);
    }
    out
}

/// A few frames at `REFLOW_SIZE` so layout settles before measuring spill.
fn settled_at(ctx: &egui::Context, app: &mut App) -> egui::FullOutput {
    settled_at_size(ctx, app, REFLOW_SIZE)
}

/// Words painted this frame that spill past the window's right edge or past
/// the clip that was meant to contain them, as `"words" right-edge`.
fn spilled_text(output: &egui::FullOutput, width: f32) -> Vec<String> {
    let mut spilled = Vec::new();
    for clipped in &output.shapes {
        if let egui::Shape::Text(text) = &clipped.shape {
            let rect = text.galley.rect.translate(text.pos.to_vec2());
            let edge = width.min(clipped.clip_rect.max.x);
            if rect.max.x > edge + 1.0 && rect.min.x < width {
                spilled.push(spill_line(text.galley.text(), rect.max.x));
            }
        }
    }
    spilled.sort();
    spilled.dedup();
    spilled
}

/// One spill as the line the baseline holds. The palette's match summary counts the
/// engine's commands, so its numbers and its end, which follows them, are left out.
fn spill_line(text: &str, end: f32) -> String {
    let summary = text.contains(" commands match");
    if summary {
        let words: Vec<&str> = text
            .split(' ')
            .map(|w| match w.parse::<usize>() {
                Ok(_) => "#",
                Err(_) => w,
            })
            .collect();
        let words: String = words.join(" ").chars().take(30).collect();
        format!("\"{words}\" spills")
    } else {
        let words: String = text.chars().take(30).collect();
        format!("\"{words}\" ends at {end:.0}")
    }
}

/// Text that spills past a 320 point window today (issue #217 audit). The walk fails on a
/// new spill and on a listed one that no longer happens, so the list shrinks as layouts are fixed.
const KNOWN_REFLOW_DEFECTS: &[&str] = &["Findings sheet: \"40\" ends at 327"];

fn spill_at(screen: &str, ctx: &egui::Context, app: &mut App) -> Vec<String> {
    let out = settled_at(ctx, app);
    spilled_text(&out, REFLOW_SIZE.x)
        .into_iter()
        .map(|line| format!("{screen}: {line}"))
        .collect()
}

/// Project settings body clip (tabs through footer), for reflow rect checks.
fn project_settings_body_rect(ctx: &egui::Context) -> Result<egui::Rect, String> {
    use crate::theme::BAR_HEIGHT;
    use crate::ui_kit::dialog::{self, BODY_PADDING, HEADER_HEIGHT};
    let dialog_id = egui::Id::new(("pcbcraft-dialog", "project-settings"));
    let dialog = ctx
        .memory(|m| m.area_rect(dialog_id))
        .ok_or("project settings should be open")?;
    let footer = dialog::take_footer_control_rects();
    let footer_top = footer
        .primary
        .ok_or("the save button should sit in the project settings footer")?
        .min
        .y;
    let pad = f32::from(BODY_PADDING);
    let top = dialog.min.y + HEADER_HEIGHT + BAR_HEIGHT;
    Ok(egui::Rect::from_min_max(
        egui::pos2(dialog.min.x + pad, top),
        egui::pos2(dialog.max.x - pad, footer_top),
    ))
}

fn control_rect(ctx: &egui::Context, app: &App, id: &str) -> Result<egui::Rect, String> {
    super::audit::controls(ctx, app)
        .into_iter()
        .find(|c| c.id.as_deref() == Some(id))
        .map(|c| c.rect)
        .ok_or_else(|| format!("{id} should be on screen after scrolling to the picker"))
}

fn scrolled_to_at_reflow(
    ctx: &egui::Context,
    app: &mut App,
    needle: &str,
    x: f32,
) -> Result<bool, String> {
    REPLAY_SCREEN.with(|cell| cell.set(Some((REFLOW_SIZE.x, REFLOW_SIZE.y))));
    let found = scrolled_to_at(ctx, app, needle, x)?;
    REPLAY_SCREEN.with(|cell| cell.set(None));
    Ok(found)
}

/// Visit every dock page and dialog at 320 points wide; `collect` gathers spill lines.
fn each_reflow_screen(
    collect: &mut dyn FnMut(&str, &egui::Context, &mut App),
) -> Result<(), String> {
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
        let (ctx, mut app) = practice();
        app.change_tab(tab);
        collect(&format!("{tab:?} dock"), &ctx, &mut app);
    }
    for (name, entry) in [
        ("Rule sets dock", analyze::Entry::RuleSets),
        ("Net classes dock", analyze::Entry::NetClasses),
    ] {
        let (ctx, mut app) = practice();
        app.analyze.entry = entry;
        app.change_tab(Tab::Analyze);
        collect(name, &ctx, &mut app);
    }
    let (ctx, mut app) = practice();
    app.change_tab(Tab::Pcb);
    app.open_sheet(crate::bottom_sheet::SheetTab::Findings);
    collect("Findings sheet", &ctx, &mut app);
    let (ctx, mut app) = practice();
    app.change_tab(Tab::Pcb);
    app.preferences.aside_lower_tab = 1;
    collect("Pcb, lower dock page 2", &ctx, &mut app);
    let (ctx, mut app) = practice();
    app.home_open = true;
    collect("Start page", &ctx, &mut app);
    let (ctx, mut app) = practice();
    app.about_open = true;
    collect("About dialog", &ctx, &mut app);
    let (ctx, mut app) = practice();
    app.shortcuts_open = true;
    collect("Shortcuts dialog", &ctx, &mut app);
    let (ctx, mut app) = practice();
    app.command_open = true;
    collect("Command palette", &ctx, &mut app);
    let (ctx, mut app) = practice();
    app.renumber_open = true;
    collect("Renumber dialog", &ctx, &mut app);
    let (ctx, mut app) = practice();
    app.compare_open = true;
    collect("Compare dialog", &ctx, &mut app);
    let (ctx, mut app) = practice();
    app.open_rules_dialog();
    collect("Rules and checks dialog", &ctx, &mut app);
    for (screen, tab) in [
        ("Preferences, Appearance", preferences::TAB_APPEARANCE),
        ("Preferences, Language and units", preferences::TAB_LANGUAGE),
        ("Preferences, Libraries", preferences::TAB_LIBRARIES),
        ("Preferences, Keys", preferences::TAB_KEYS),
        ("Preferences, Assistant", preferences::TAB_ASSISTANT),
    ] {
        let (ctx, mut app) = practice();
        app.open_preferences(tab);
        collect(screen, &ctx, &mut app);
    }
    for (screen, tab) in [
        ("Project settings, Board", project_settings::TAB_BOARD),
        (
            "Project settings, Design rules",
            project_settings::TAB_RULES,
        ),
        (
            "Project settings, Net classes",
            project_settings::TAB_CLASSES,
        ),
        (
            "Project settings, Electrical rules",
            project_settings::TAB_ELECTRICAL,
        ),
        ("Project settings, Machines", project_settings::TAB_MACHINES),
        ("Project settings, Title block", project_settings::TAB_TITLE),
        ("Project settings, Builds", project_settings::TAB_BUILDS),
    ] {
        let (ctx, mut app) = practice();
        app.open_project_settings(tab);
        collect(screen, &ctx, &mut app);
    }
    for (screen, mode) in [
        ("Export dialog", Mode::Export),
        ("Import dialog", Mode::Import),
        ("Save as dialog", Mode::SaveAs),
    ] {
        let (ctx, mut app) = practice();
        app.open_dialog(mode, None, None, vec![]);
        collect(screen, &ctx, &mut app);
    }
    Ok(())
}

#[test]
fn a_newcomer_keeps_the_reflow_baseline_when_commands_are_added() {
    let now = spill_line("539 of 538 commands match; click one", 479.0);
    let later = spill_line("1201 of 1200 commands match; click one", 488.0);
    assert_eq!(now, later);
    assert_eq!(spill_line("Load", 340.0), "\"Load\" ends at 340");
}

/// Narrowest detail column that still fits the path field and wrapped tips.
const FILE_DIALOG_MIN_DETAIL_WIDTH: f32 = 160.0;

/// At 320 points wide the format list must sit above the detail so both columns
/// stay wide enough for wrapped tips, the save path and the Save button.
#[test]
fn a_newcomer_uses_save_as_in_a_three_hundred_twenty_point_window() -> Result<(), String> {
    let (ctx, mut app) = practice();
    app.open_dialog(Mode::SaveAs, None, None, vec![]);
    settled_at(&ctx, &mut app);
    let screen = ctx.content_rect();
    let probe: FileDialogLayoutProbe = ctx
        .data(|d| d.get_temp(file_dialog_probe_key()))
        .unwrap_or_default();
    assert!(
        probe.stacked,
        "the format list stacks above the detail at 320 points wide"
    );
    assert!(
        probe.detail_width + 0.5 >= FILE_DIALOG_MIN_DETAIL_WIDTH,
        "the detail column is {:?} points wide; need at least {FILE_DIALOG_MIN_DETAIL_WIDTH}",
        probe.detail_width
    );
    let path = probe.path.ok_or("the Save to path row is not on screen")?;
    let save = probe.primary.ok_or("the Save button is not on screen")?;
    assert!(
        screen.contains_rect(path),
        "the path field stays inside the window: {path:?} vs {screen:?}"
    );
    assert!(
        screen.contains_rect(save),
        "Save stays inside the window: {save:?} vs {screen:?}"
    );
    Ok(())
}

/// Side by side Save as must not widen the dialog every frame when the window is wide.
#[test]
fn a_newcomer_keeps_save_as_dialog_width_stable_on_a_wide_window() -> Result<(), String> {
    let (ctx, mut app) = practice_at(WIDE_REFLOW_SIZE);
    app.open_dialog(Mode::SaveAs, None, None, vec![]);
    let mut widths = Vec::new();
    let mut stacked = false;
    for _ in 0..6 {
        settled_at_size(&ctx, &mut app, WIDE_REFLOW_SIZE);
        let probe: FileDialogLayoutProbe = ctx
            .data(|d| d.get_temp(file_dialog_probe_key()))
            .unwrap_or_default();
        stacked = probe.stacked;
        widths.push(probe.inner_width);
    }
    assert!(
        !stacked,
        "the format list stays beside the detail in a sixteen hundred point window"
    );
    let first = widths[0];
    for (frame, width) in widths.iter().enumerate() {
        assert!(
            (width - first).abs() < 0.5,
            "frame {frame} inner width {width} drifted from {first}"
        );
    }
    Ok(())
}

/// At 320 by 256 the stacked Export body scrolls so Export stays reachable.
#[test]
fn a_newcomer_reaches_export_in_a_short_three_hundred_twenty_point_window() -> Result<(), String> {
    let (ctx, mut app) = practice_at(SHORT_REFLOW_SIZE);
    app.open_dialog(Mode::Export, Some("bom"), None, vec![]);
    settled_at_size(&ctx, &mut app, SHORT_REFLOW_SIZE);
    let screen = ctx.content_rect();
    let probe: FileDialogLayoutProbe = ctx
        .data(|d| d.get_temp(file_dialog_probe_key()))
        .unwrap_or_default();
    assert!(
        probe.stacked,
        "the format list stacks above the detail at 320 points wide"
    );
    let mut reached = false;
    let lanes = short_stacked_export_wheel_lanes(screen.height());
    for step in 0..240 {
        let probe: FileDialogLayoutProbe = ctx
            .data(|d| d.get_temp(file_dialog_probe_key()))
            .unwrap_or_default();
        if let Some(export) = probe.primary
            && screen.contains_rect(export)
        {
            reached = true;
            break;
        }
        let direction = if step < 120 { -48.0 } else { 48.0 };
        let (lane_x, lane_y) = lanes[step % lanes.len()];
        let wheel = egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, direction),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
        };
        frame_at(
            &ctx,
            &mut app,
            SHORT_REFLOW_SIZE,
            vec![egui::Event::PointerMoved(egui::pos2(lane_x, lane_y)), wheel],
            egui::Modifiers::NONE,
        );
    }
    assert!(
        reached,
        "scroll the detail pane until Export sits inside the window"
    );
    Ok(())
}

/// At 320 by 256 a picked package export button must scroll into reach like a format Export.
#[test]
fn a_newcomer_reaches_package_export_in_a_short_three_hundred_twenty_point_window()
-> Result<(), String> {
    let (ctx, mut app) = practice_at(SHORT_REFLOW_SIZE);
    app.open_dialog(Mode::Export, None, None, vec![]);
    app.edit.dialog.package_pick = "documentation".into();
    settled_at_size(&ctx, &mut app, SHORT_REFLOW_SIZE);
    let screen = ctx.content_rect();
    let mut reached = false;
    let lanes = short_stacked_export_wheel_lanes(screen.height());
    for step in 0..240 {
        let probe: FileDialogLayoutProbe = ctx
            .data(|d| d.get_temp(file_dialog_probe_key()))
            .unwrap_or_default();
        if let Some(export) = probe.primary
            && screen.contains_rect(export)
        {
            reached = true;
            break;
        }
        let direction = if step < 120 { -48.0 } else { 48.0 };
        let (lane_x, lane_y) = lanes[step % lanes.len()];
        let wheel = egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, direction),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
        };
        frame_at(
            &ctx,
            &mut app,
            SHORT_REFLOW_SIZE,
            vec![egui::Event::PointerMoved(egui::pos2(lane_x, lane_y)), wheel],
            egui::Modifiers::NONE,
        );
    }
    assert!(
        reached,
        "scroll the detail pane until the package export button sits inside the window"
    );
    Ok(())
}

#[test]
fn a_newcomer_reads_the_shortcuts_dialog_without_spills_at_320_points() -> Result<(), String> {
    let (ctx, mut app) = practice();
    app.shortcuts_open = true;
    let spills = spill_at("Shortcuts dialog", &ctx, &mut app);
    assert!(
        spills.is_empty(),
        "keyboard shortcut help should wrap inside the dialog: {spills:?}"
    );
    Ok(())
}

fn painted_text_bounds(output: &egui::FullOutput, exact: &str) -> Option<egui::Rect> {
    output.shapes.iter().find_map(|shape| {
        let egui::Shape::Text(text) = &shape.shape else {
            return None;
        };
        if text.galley.text() != exact || !shape.clip_rect.contains(text.pos) {
            return None;
        }
        Some(text.galley.rect.translate(text.pos.to_vec2()))
    })
}

/// Reset all sits just above the shortcut table when the Keys tab stacks at 320 points.
#[test]
fn a_newcomer_sees_reset_all_directly_above_the_shortcut_list_in_a_narrow_window()
-> Result<(), String> {
    let (ctx, mut app) = practice();
    app.open_preferences(preferences::TAB_KEYS);
    let out = settled_at(&ctx, &mut app);
    let reset = painted_text_bounds(&out, "Reset all")
        .ok_or("Reset all should paint on the Keys tab at 320 points")?;
    // Table heads are painted in capitals.
    let action = painted_text_bounds(&out, "ACTION")
        .ok_or("the shortcut table should list actions at 320 points")?;
    let gap = action.min.y - reset.max.y;
    let max_gap = crate::theme::SPACE[3] + crate::theme::SPACE[1];
    assert!(
        gap >= 0.0 && gap <= max_gap,
        "Reset all should sit just above the shortcut list (gap {gap:.1}, max {max_gap:.1})"
    );
    Ok(())
}

fn exact_label_visible_in_clip(output: &egui::FullOutput, word: &str) -> bool {
    output.shapes.iter().any(|shape| {
        if let egui::Shape::Text(text) = &shape.shape
            && text.galley.text() == word
        {
            let center = text.pos + text.galley.size() / 2.0;
            return shape.clip_rect.contains(center);
        }
        false
    })
}

/// Appearance side-dock rows sit below the Look card; scroll there so spill checks see them.
#[test]
fn a_newcomer_scrolls_to_appearance_side_docks_without_spills_at_320_points() -> Result<(), String>
{
    let (ctx, mut app) = practice();
    app.open_preferences(preferences::TAB_APPEARANCE);
    for _ in 0..3 {
        frame_at(&ctx, &mut app, REFLOW_SIZE, vec![], egui::Modifiers::NONE);
    }
    let centre_x = REFLOW_SIZE.x / 2.0;
    assert!(
        scrolled_to_at_size(&ctx, &mut app, "Narrower right", centre_x, REFLOW_SIZE)?,
        "the side-dock step buttons should scroll into view in Appearance"
    );
    let out = settled_at(&ctx, &mut app);
    assert!(
        exact_label_visible_in_clip(&out, "Narrower right"),
        "\"Narrower right\" should paint inside its clip at 320 points"
    );
    assert!(
        scrolled_to_at_size(&ctx, &mut app, "Narrower left", centre_x, REFLOW_SIZE)?,
        "the left side-dock step buttons should scroll into view in Appearance"
    );
    let out = settled_at(&ctx, &mut app);
    assert!(
        exact_label_visible_in_clip(&out, "Narrower left"),
        "\"Narrower left\" should paint inside its clip at 320 points"
    );
    let spills = spill_at("Preferences, Appearance side docks", &ctx, &mut app);
    let dock_spills: Vec<_> = spills
        .iter()
        .filter(|line| {
            line.contains("Narrower") || line.contains("Wider") || line.contains("aside width")
        })
        .collect();
    assert!(
        dock_spills.is_empty(),
        "side-dock width controls should fit inside the dialog: {dock_spills:?}; all {spills:?}"
    );
    Ok(())
}

#[test]
fn a_newcomer_reads_project_settings_without_spills_at_320_points() -> Result<(), String> {
    let (ctx, mut app) = practice();
    app.open_project_settings(project_settings::TAB_BOARD);
    let spills = spill_at("Project settings", &ctx, &mut app);
    assert!(
        spills.is_empty(),
        "the project settings footer note and body should fit a 320 point window: {spills:?}"
    );
    Ok(())
}

#[test]
fn a_newcomer_reads_the_class_pair_picker_without_spills_at_320_points() -> Result<(), String> {
    let (ctx, mut app) = practice();
    app.tool_call(
        "netclass.add",
        json!({"name": "Signal", "clearance": 0.2, "width": 0.25}),
    );
    app.tool_call(
        "netclass.add",
        json!({"name": "Power", "clearance": 0.2, "width": 0.25}),
    );
    app.open_project_settings(project_settings::TAB_CLASSES);
    assert!(
        scrolled_to_at_reflow(&ctx, &mut app, "Add gap", REFLOW_SIZE.x * 0.5)?,
        "the picker sits below two class cards and must be scrolled into view"
    );
    let out = settled_at(&ctx, &mut app);
    let spills = spilled_text(&out, REFLOW_SIZE.x);
    assert!(
        spills.is_empty(),
        "the class pair picker row should stay inside the dialog body: {spills:?}"
    );
    frame_at(&ctx, &mut app, REFLOW_SIZE, vec![], egui::Modifiers::NONE);
    let body = project_settings_body_rect(&ctx)?;
    for id in [
        "combobox:First class",
        "combobox:Second class",
        "spinbutton:Gap",
        "button:Add gap",
    ] {
        let rect = control_rect(&ctx, &app, id)?;
        assert!(
            body.contains_rect(rect),
            "{id} should fit inside the scrolling body at 320 points (body {body:?}, control {rect:?})"
        );
    }
    Ok(())
}

#[test]
fn a_newcomer_zooms_to_four_hundred_percent_and_every_dock_still_fits() -> Result<(), String> {
    let mut walked = Vec::new();
    let mut defects = Vec::new();
    each_reflow_screen(&mut |screen, ctx, app| {
        walked.push(screen.to_owned());
        defects.extend(spill_at(screen, ctx, app));
    })?;
    let (new, fixed): (Vec<&String>, Vec<&str>) = (
        defects
            .iter()
            .filter(|d| !KNOWN_REFLOW_DEFECTS.contains(&d.as_str()))
            .collect(),
        KNOWN_REFLOW_DEFECTS
            .iter()
            .copied()
            .filter(|k| !defects.iter().any(|d| d == k))
            .collect(),
    );
    assert!(
        new.is_empty() && fixed.is_empty(),
        "walked {walked:?}; new spills: {new:?}; fixed, so delete from KNOWN_REFLOW_DEFECTS: {fixed:?}"
    );
    Ok(())
}

/// After zooming in on a wide window, narrowing to 320 points refits the sample
/// schematic so value labels such as the green LED stay inside the view.
#[test]
fn a_newcomer_narrows_the_window_and_still_sees_the_whole_sample_schematic() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.preferences.reduced_motion = true;
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.change_tab(Tab::Schematic);
    let ctx = egui::Context::default();
    let wide = Vec2::new(1280.0, 800.0);
    for _ in 0..3 {
        frame_at(&ctx, &mut app, wide, vec![], egui::Modifiers::NONE);
    }
    let zoom_before = app.schematic.zoom;
    let at = app.canvas_rect.center();
    for _ in 0..12 {
        frame_at(
            &ctx,
            &mut app,
            wide,
            vec![
                egui::Event::PointerMoved(at),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, 80.0),
                    phase: egui::TouchPhase::Move,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            egui::Modifiers::NONE,
        );
    }
    assert!(
        app.schematic.zoom > zoom_before * 1.8,
        "scrolling over the canvas zooms in before the window narrows: {} to {}",
        zoom_before,
        app.schematic.zoom
    );
    let narrow = Vec2::new(320.0, 640.0);
    let mut out = frame_at(&ctx, &mut app, narrow, vec![], egui::Modifiers::NONE);
    for _ in 0..2 {
        out = frame_at(&ctx, &mut app, narrow, vec![], egui::Modifiers::NONE);
    }
    let spills = spilled_text(&out, narrow.x);
    assert!(
        spills.is_empty(),
        "the fitted schematic keeps labels inside a 320 point window: {spills:?}"
    );
    let rect = app.canvas_rect;
    assert!(
        rect.width() > 40.0 && rect.height() > 40.0,
        "the schematic canvas has a drawable area at this width"
    );
    for c in &app.sheet_view().components {
        let spot = app.schematic.screen(c.position, rect);
        assert!(
            rect.contains(spot),
            "part {} stays inside the canvas after the window narrows",
            c.reference
        );
    }
    Ok(())
}

/// Every start screen tile keeps its title on one line and the tiles share one
/// width, in a huge browser window and in a small one, at every zoom.
///
/// Why: in a 2000 by 1100 browser window the tile titles wrapped one letter per
/// line because the description sat beside the title in the same button.
#[test]
fn a_newcomer_reads_every_start_tile_on_one_line_at_any_window_size() -> Result<(), String> {
    let titles = [
        "New design",
        "Design setup wizard",
        "Worked example",
        "Showcase board",
        "Open a design file",
    ];
    // Window size in physical pixels, then the zoom it is drawn at.
    let sizes = [
        (2000.0_f32, 1100.0_f32),
        (1280.0, 800.0),
        (800.0, 600.0),
        (480.0, 800.0),
    ];
    for (px_w, px_h) in sizes {
        for scale in [0.75_f32, 1.0, 1.5, 2.0, 3.0] {
            let (w, h) = (px_w / scale, px_h / scale);
            let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
            let mut app = App::create(shared, Preferences::default(), None, None);
            app.refresh();
            app.home_open = true;
            let ctx = egui::Context::default();
            ctx.set_pixels_per_point(scale);
            let size = Vec2::new(w, h);
            let mut out = frame_at(&ctx, &mut app, size, vec![], egui::Modifiers::NONE);
            for _ in 0..3 {
                out = frame_at(&ctx, &mut app, size, vec![], egui::Modifiers::NONE);
            }
            let at = format!("{px_w}x{px_h} at {scale}x");
            let rects: Vec<Rect> = ctx
                .data(|d| d.get_temp(start_tile_key()))
                .unwrap_or_default();
            assert_eq!(rects.len(), 5, "{at}: five start tiles are drawn");
            for (title, tile) in titles.into_iter().zip(&rects) {
                if tile.min.y >= h {
                    // Scrolled below the fold: the page scrolls to it.
                    continue;
                }
                let galley = out
                    .shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        egui::Shape::Text(t)
                            if t.galley.text().trim_end_matches(['.', '\u{2026}']) == title =>
                        {
                            Some(t.galley.clone())
                        }
                        _ => None,
                    })
                    .ok_or(format!("{at}: tile title {title:?} is not painted"))?;
                if galley.rows.len() != 1 {
                    // A genuinely narrow window may break between words, never
                    // inside one.
                    assert!(
                        title.split_whitespace().count() > 1,
                        "{at}: {title:?} wraps inside a word"
                    );
                    assert!(w < 420.0, "{at}: {title:?} wraps in a window this wide");
                }
            }
            for r in &rects {
                assert!(
                    (r.width() - rects[0].width()).abs() < 0.5,
                    "{at}: tiles differ in width: {rects:?}"
                );
                assert!(
                    r.min.x >= -0.5 && r.max.x <= w + 0.5,
                    "{at}: a tile leaves the {w} point window: {r:?}"
                );
                assert!(
                    (r.center().x - w / 2.0).abs() < 1.0,
                    "{at}: tiles are centred: {r:?}"
                );
            }
        }
    }
    Ok(())
}

/// R1 and R2 placed far left of a locked connector J1 they are wired to.
/// Returns the session and the footprint ids (r1, r2, j1).
fn arrange_session() -> Result<(pcbcraft_engine::Session, [u64; 3]), String> {
    let mut s = pcbcraft_engine::Session::default();
    s.project.auto_sync = false;
    let id = |v: Value| -> Result<u64, String> {
        v["result"]["id"].as_u64().ok_or_else(|| "no id".to_owned())
    };
    let mut add = |kind: &str, reference: &str| -> Result<u64, String> {
        let v = s
            .execute(
                "component.add",
                json!({"kind":kind,"reference":reference,"value":"v","position":{"x":10,"y":10}}),
                None,
            )
            .map_err(|e| e.to_string())?;
        id(v)
    };
    let (r1, r2, j1) = (
        add("resistor", "R1")?,
        add("resistor", "R2")?,
        add("connector", "J1")?,
    );
    for (name, a, ap, b, bp) in [
        ("N1", r1, "1", j1, "1"),
        ("N2", r2, "1", j1, "2"),
        ("N3", r1, "2", r2, "2"),
    ] {
        let net = s
            .execute("net.create", json!({"name":name}), None)
            .map_err(|e| e.to_string())
            .and_then(id)?;
        s.execute(
            "wire.connect",
            json!({"net":net,"from":{"component":a,"pin":ap},"to":{"component":b,"pin":bp}}),
            None,
        )
        .map_err(|e| e.to_string())?;
    }
    s.execute("board.sync", json!({}), None)
        .map_err(|e| e.to_string())?;
    let mut ids = [0_u64; 3];
    for (slot, component) in [r1, r2, j1].into_iter().enumerate() {
        ids[slot] = s
            .project
            .board
            .footprints
            .iter()
            .find(|f| f.component == component)
            .map(|f| f.id)
            .ok_or("a part has no footprint")?;
    }
    for (fp, x, y) in [
        (ids[0], 14.0, 14.0),
        (ids[1], 14.0, 28.0),
        (ids[2], 44.0, 21.0),
    ] {
        s.execute(
            "footprint.move",
            json!({"id":fp,"position":{"x":x,"y":y}}),
            None,
        )
        .map_err(|e| e.to_string())?;
    }
    s.execute(
        "footprint.set_locked",
        json!({"id":ids[2],"locked":true}),
        None,
    )
    .map_err(|e| e.to_string())?;
    Ok((s, ids))
}

#[test]
fn a_newcomer_lets_the_app_arrange_the_unlocked_parts() -> Result<(), String> {
    let (session, ids) = arrange_session()?;
    let shared = pcbcraft_mcp::shared(session);
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.change_tab(Tab::Pcb);
    let ctx = egui::Context::default();
    let places = |app: &App| -> Vec<(u64, f64, f64, f64)> {
        app.project
            .board
            .footprints
            .iter()
            .map(|f| (f.id, f.position.x, f.position.y, f.rotation))
            .collect()
    };
    let errors = |app: &App| -> usize {
        pcbcraft_rules::drc(&app.project)
            .iter()
            .filter(|f| f.severity == "error")
            .count()
    };
    let at = |list: &[(u64, f64, f64, f64)], id: u64| list.iter().copied().find(|p| p.0 == id);
    let before = places(&app);
    let errors_before = errors(&app);
    tap_strip(&ctx, &mut app, "icon:tool-arrange")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.refresh();
    let after = places(&app);
    assert_eq!(
        at(&before, ids[2]),
        at(&after, ids[2]),
        "the locked connector did not move: {}",
        app.message
    );
    let moved =
        at(&before, ids[0]) != at(&after, ids[0]) || at(&before, ids[1]) != at(&after, ids[1]);
    if moved {
        assert!(
            app.message.starts_with("Arranged"),
            "the status line says how many parts moved: {}",
            app.message
        );
    } else {
        assert!(
            app.message.contains("nothing moved") || app.message.contains("no unlocked"),
            "when nothing moves the status line says why: {}",
            app.message
        );
    }
    assert!(
        moved,
        "the resistors are far from their connector: {}",
        app.message
    );
    assert!(
        errors(&app) <= errors_before,
        "arranging added no new error: {} -> {}",
        errors_before,
        errors(&app)
    );
    assert!(
        app.tool_call("undo", json!({})),
        "one undo is available: {}",
        app.message
    );
    assert_eq!(
        places(&app),
        before,
        "undo puts every part back where it was"
    );
    Ok(())
}

fn decoupling_placement_session() -> Result<(pcbcraft_engine::Session, u64, u64), String> {
    let mut s = pcbcraft_engine::Session::default();
    s.project.auto_sync = false;
    let id = |v: &serde_json::Value| -> Result<u64, String> {
        v["result"]["id"]
            .as_u64()
            .ok_or_else(|| "command returned no id".into())
    };
    let u1 = id(&s
        .execute(
            "component.add",
            json!({"kind":"resistor","reference":"U1","value":"MCU","position":{"x":10,"y":10}}),
            None,
        )
        .map_err(|e| e.to_string())?)?;
    let c1 = id(&s
        .execute(
            "component.add",
            json!({"kind":"capacitor","reference":"C1","value":"100n","position":{"x":40,"y":10}}),
            None,
        )
        .map_err(|e| e.to_string())?)?;
    let vcc = id(&s
        .execute("net.create", json!({"name":"VCC"}), None)
        .map_err(|e| e.to_string())?)?;
    let gnd = id(&s
        .execute("net.create", json!({"name":"GND"}), None)
        .map_err(|e| e.to_string())?)?;
    for (net, a, ap, b, bp) in [(vcc, u1, "1", c1, "1"), (gnd, c1, "2", u1, "2")] {
        s.execute(
            "wire.connect",
            json!({"net":net,"from":{"component":a,"pin":ap},"to":{"component":b,"pin":bp}}),
            None,
        )
        .map_err(|e| e.to_string())?;
    }
    for c in &mut s.project.components {
        if c.id == u1 {
            for p in &mut c.pins {
                if p.number == "1" {
                    p.electrical_type = "power_in".into();
                }
            }
        }
    }
    s.execute("board.sync", json!({}), None)
        .map_err(|e| e.to_string())?;
    s.execute(
        "rules.decoupling_set",
        json!({"max_distance_mm": 5.0}),
        None,
    )
    .map_err(|e| e.to_string())?;
    let fp_c1 = s
        .project
        .board
        .footprints
        .iter()
        .find(|f| f.component == c1)
        .map(|f| f.id)
        .ok_or("C1 has no footprint")?;
    s.execute(
        "footprint.move",
        json!({"id":fp_c1,"position":{"x":40.0,"y":10.0}}),
        None,
    )
    .map_err(|e| e.to_string())?;
    let fp_u1 = s
        .project
        .board
        .footprints
        .iter()
        .find(|f| f.component == u1)
        .map(|f| f.id)
        .ok_or("U1 has no footprint")?;
    s.execute(
        "footprint.move",
        json!({"id":fp_u1,"position":{"x":10.0,"y":10.0}}),
        None,
    )
    .map_err(|e| e.to_string())?;
    Ok((s, fp_c1, u1))
}

#[test]
fn a_newcomer_lets_the_app_place_a_decoupling_capacitor_next_to_its_pin() -> Result<(), String> {
    let (session, c1_fp, u1) = decoupling_placement_session()?;
    let shared = pcbcraft_mcp::shared(session);
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.change_tab(Tab::Pcb);
    app.select(Some(c1_fp));
    app.refresh();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    tap_properties(&ctx, &mut app, "button:Place by rule")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.refresh();
    let u1_pad = app
        .project
        .board
        .footprints
        .iter()
        .find(|f| f.component == u1)
        .and_then(|f| f.pad_position("1"))
        .ok_or("U1 has no power pad")?;
    let c1_pad = app
        .project
        .board
        .footprints
        .iter()
        .find(|f| f.id == c1_fp)
        .and_then(|f| f.pad_position("1"))
        .ok_or("C1 has no supply pad")?;
    let dist = u1_pad.distance(c1_pad);
    assert!(
        dist <= app.project.decoupling.max_distance_mm + 1e-3,
        "the capacitor should sit beside the power pin, not at {dist} mm: {}",
        app.message
    );
    assert!(
        app.message.contains("decoupling"),
        "the status line names the rule: {}",
        app.message
    );
    Ok(())
}

fn shorten_routes_session() -> Result<(pcbcraft_engine::Session, u64, u64), String> {
    let mut s = pcbcraft_engine::Session::default();
    s.project.auto_sync = false;
    s.execute("board.resize", json!({"width":60,"height":40}), None)
        .map_err(|e| e.to_string())?;
    let id = |v: serde_json::Value| -> Result<u64, String> {
        v["result"]["id"].as_u64().ok_or_else(|| "no id".to_owned())
    };
    let n_long = s
        .execute("net.create", json!({"name":"N_LONG"}), None)
        .map_err(|e| e.to_string())
        .and_then(id)?;
    let n_block = s
        .execute("net.create", json!({"name":"N_BLOCK"}), None)
        .map_err(|e| e.to_string())
        .and_then(id)?;
    let mut add = |reference: &str, net: u64| -> Result<u64, String> {
        let v = s
            .execute(
                "component.add",
                json!({"kind":"resistor","reference":reference,"position":{"x":10,"y":10}}),
                None,
            )
            .map_err(|e| e.to_string())?;
        let part = id(v)?;
        s.execute(
            "net.connect",
            json!({"net":net,"pins":[{"component":part,"pin":"1"},{"component":part,"pin":"2"}]}),
            None,
        )
        .map_err(|e| e.to_string())?;
        Ok(part)
    };
    add("R1", n_long)?;
    add("R2", n_block)?;
    let r3 = s
        .execute(
            "component.add",
            json!({"kind":"resistor","reference":"R3","position":{"x":30,"y":26}}),
            None,
        )
        .map_err(|e| e.to_string())
        .and_then(id)?;
    s.execute(
        "net.connect",
        json!({"net":n_block,"pins":[{"component":r3,"pin":"1"},{"component":r3,"pin":"2"}]}),
        None,
    )
    .map_err(|e| e.to_string())?;
    s.execute("board.sync", json!({}), None)
        .map_err(|e| e.to_string())?;
    for f in s.project.board.footprints.iter_mut() {
        f.position = pcbcraft_geom::Point::new(0.0, 0.0);
        let reference = s
            .project
            .components
            .iter()
            .find(|c| c.id == f.component)
            .map(|c| c.reference.clone())
            .unwrap_or_default();
        for pad in &mut f.pads {
            match reference.as_str() {
                "R1" if pad.number == "1" => pad.offset = pcbcraft_geom::Point::new(8.0, -20.0),
                "R1" if pad.number == "2" => pad.offset = pcbcraft_geom::Point::new(52.0, -20.0),
                "R2" if pad.number == "1" => {
                    pad.offset = pcbcraft_geom::Point::new(30.0, -14.0);
                    pad.diameter = 2.5;
                }
                "R2" if pad.number == "2" => {
                    pad.offset = pcbcraft_geom::Point::new(30.0, -26.0);
                    pad.diameter = 2.5;
                }
                "R3" if pad.number == "1" => pad.offset = pcbcraft_geom::Point::new(42.0, -20.0),
                "R3" if pad.number == "2" => pad.offset = pcbcraft_geom::Point::new(48.0, -20.0),
                _ => {}
            }
        }
    }
    // A long way round drawn by hand, so there is always a detour to remove.
    for (from, to) in [
        ((8.0, 20.0), (8.0, 34.0)),
        ((8.0, 34.0), (52.0, 34.0)),
        ((52.0, 34.0), (52.0, 20.0)),
    ] {
        s.execute(
            "track.add",
            json!({
                "net":n_long,
                "start":{"x":from.0,"y":from.1},
                "end":{"x":to.0,"y":to.1},
                "width":0.25
            }),
            None,
        )
        .map_err(|e| e.to_string())?;
    }
    let long_net_track = s
        .project
        .board
        .tracks
        .iter()
        .find(|t| t.net == n_long)
        .map(|t| t.id)
        .ok_or_else(|| "expected a track on the long net".to_owned())?;
    Ok((s, long_net_track, n_long))
}

#[test]
fn a_newcomer_shortens_selected_tracks() -> Result<(), String> {
    let (session, track, n_long) = shorten_routes_session()?;
    let before_len: f64 = session
        .project
        .board
        .tracks
        .iter()
        .map(|t| t.length())
        .sum();
    let shared = pcbcraft_mcp::shared(session);
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.change_tab(Tab::Pcb);
    app.selected = Some(track);
    let ctx = egui::Context::default();
    tap_strip(&ctx, &mut app, "icon:tool-shorten-routes")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.refresh();
    let after_len: f64 = app.project.board.tracks.iter().map(|t| t.length()).sum();
    assert!(
        after_len + 0.5 < before_len,
        "shorten routes should reduce total length: {after_len} vs {before_len}: {}",
        app.message
    );
    assert!(
        pcbcraft_rules::airwires(&app.project)
            .iter()
            .all(|w| w.net != n_long),
        "the long net must stay connected after shorten: {}",
        app.message
    );
    assert!(
        app.tool_call("undo", json!({})),
        "one undo is available: {}",
        app.message
    );
    app.refresh();
    let undone_len: f64 = app.project.board.tracks.iter().map(|t| t.length()).sum();
    assert!(
        (undone_len - before_len).abs() < 0.01,
        "undo should restore the previous route length: {undone_len} vs {before_len}: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_polishes_a_layout_without_breaking_any_rule() -> Result<(), String> {
    let (session, ids) = arrange_session()?;
    let shared = pcbcraft_mcp::shared(session);
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.change_tab(Tab::Pcb);
    let ctx = egui::Context::default();
    let places = |app: &App| -> Vec<(u64, f64, f64, f64)> {
        app.project
            .board
            .footprints
            .iter()
            .map(|f| (f.id, f.position.x, f.position.y, f.rotation))
            .collect()
    };
    let error_count = |app: &App| -> usize {
        pcbcraft_rules::drc(&app.project)
            .iter()
            .filter(|f| f.severity == "error")
            .count()
    };
    let error_set = |app: &App| -> BTreeSet<(String, Vec<u64>)> {
        pcbcraft_rules::drc(&app.project)
            .into_iter()
            .filter(|f| f.severity == "error")
            .map(|f| {
                let mut o = f.objects;
                o.sort_unstable();
                (f.code.to_string(), o)
            })
            .collect()
    };
    let at = |list: &[(u64, f64, f64, f64)], id: u64| list.iter().copied().find(|p| p.0 == id);
    let (before, errors_before, count_before) = (places(&app), error_set(&app), error_count(&app));
    tap_strip(&ctx, &mut app, "icon:tool-arrange")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.refresh();
    let after = places(&app);
    assert!(
        at(&before, ids[0]) != at(&after, ids[0]) || at(&before, ids[1]) != at(&after, ids[1]),
        "Arrange moved at least one resistor: {}",
        app.message
    );
    let after_errors = error_set(&app);
    assert!(
        after_errors.is_subset(&errors_before),
        "polishing must not add a new error code or object: {:?} not subset of {:?}",
        after_errors,
        errors_before
    );
    assert!(
        error_count(&app) <= count_before,
        "polishing must not add another error: {} -> {}",
        count_before,
        error_count(&app)
    );
    assert_eq!(
        at(&before, ids[2]),
        at(&after, ids[2]),
        "the locked connector stayed put: {}",
        app.message
    );
    assert!(
        app.tool_call("undo", json!({})),
        "one undo is available: {}",
        app.message
    );
    assert_eq!(places(&app), before, "one undo puts every part back");
    Ok(())
}

#[test]
fn a_latin_net_name_inside_a_pseudo_rtl_sentence_stays_in_order() -> Result<(), String> {
    use crate::mixed_line;
    use pcbcraft_text::{Catalog, FIXTURE_RTL_TAG, activate};
    use std::sync::Arc;

    let catalog = Arc::new(Catalog::for_language(FIXTURE_RTL_TAG));
    activate(&catalog);
    let ctx = egui::Context::default();
    theme::apply(&ctx, &theme::Tokens::DARK);
    crate::fonts::install(&ctx);
    let mut pieces = Vec::new();
    for _ in 0..2 {
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(640.0, 120.0),
                )),
                ..Default::default()
            },
            |ui| {
                mixed_line::show_styled(
                    ui,
                    &catalog,
                    "mixed_line.net_sentence",
                    &[("name", "SCL_NET_1")],
                    |text| egui::RichText::new(text),
                );
            },
        );
        out.textures_delta.clear();
        for shape in &out.shapes {
            if let egui::Shape::Text(t) = &shape.shape {
                pieces.push((t.pos.x, t.galley.text().to_owned()));
            }
        }
        pieces.sort_by(|a, b| a.0.total_cmp(&b.0));
        if pieces.iter().any(|(_, text)| text == "SCL_NET_1") {
            break;
        }
        pieces.clear();
    }
    let net = pieces
        .iter()
        .find(|(_, text)| *text == "SCL_NET_1")
        .map(|(_, text)| text.as_str())
        .ok_or("the net name should appear as its own label")?;
    assert_eq!(net, "SCL_NET_1", "Latin characters stay in order");
    assert!(
        pieces.first().is_some_and(|(_, t)| t.contains("teN")),
        "pseudo RTL text anchors on the left while the sentence reads right to left: {pieces:?}"
    );
    Ok(())
}

fn layout_key(ctx: &egui::Context, app: &mut App, key: egui::Key) {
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

fn walk_keyboard_cursor_to(
    ctx: &egui::Context,
    app: &mut App,
    target: Point,
    limit: usize,
) -> Result<(), String> {
    for _ in 0..limit {
        let at = app
            .key_cursor
            .ok_or("the keyboard cursor should be on for walking")?;
        if (at.x - target.x).abs() < 0.01 && (at.y - target.y).abs() < 0.01 {
            return Ok(());
        }
        if at.x + 0.25 < target.x {
            layout_key(ctx, app, egui::Key::ArrowRight);
        } else if at.x > target.x + 0.25 {
            layout_key(ctx, app, egui::Key::ArrowLeft);
        } else if at.y + 0.25 < target.y {
            layout_key(ctx, app, egui::Key::ArrowUp);
        } else if at.y > target.y + 0.25 {
            layout_key(ctx, app, egui::Key::ArrowDown);
        } else {
            return Err(format!(
                "the cursor stopped one step from the target: {:?} wanted {:?}",
                at, target
            ));
        }
    }
    Err(format!(
        "the keyboard cursor did not reach {:?} after {limit} steps",
        target
    ))
}

#[test]
fn a_newcomer_routes_a_track_with_the_keyboard_only() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.change_tab(Tab::Pcb);
    let from = app
        .project
        .footprint(10)
        .and_then(|f| f.pad_position("1"))
        .ok_or("the sample should have footprint 10 pad 1")?;
    let to = app
        .project
        .footprint(11)
        .and_then(|f| f.pad_position("1"))
        .ok_or("the sample should have footprint 11 pad 1")?;
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let before = app.project.board.tracks.len();
    layout_key(&ctx, &mut app, egui::Key::K);
    assert!(
        app.key_cursor.is_some(),
        "K should turn the keyboard cursor on"
    );
    walk_keyboard_cursor_to(&ctx, &mut app, from, 120)?;
    layout_key(&ctx, &mut app, egui::Key::Enter);
    assert!(
        matches!(
            &app.tool,
            Tool::Route(Some(route_drag::RouteEnd::Pad(10, pad, _))) if pad == "1"
        ),
        "Enter on the first pad should start a route: {:?}",
        app.tool
    );
    walk_keyboard_cursor_to(&ctx, &mut app, to, 120)?;
    layout_key(&ctx, &mut app, egui::Key::Enter);
    assert!(
        app.project.board.tracks.len() > before,
        "Enter on the second pad should finish a track: {}",
        app.message
    );
    assert!(
        matches!(app.tool, Tool::Select),
        "a finished route returns to Select: {:?}",
        app.tool
    );
    assert!(
        app.tool_call("undo", json!({})),
        "the finished route should undo in one step: {}",
        app.message
    );
    assert_eq!(
        app.project.board.tracks.len(),
        before,
        "undo removes the keyboard route"
    );
    Ok(())
}

#[test]
fn a_newcomer_nudges_a_part_with_the_arrow_keys() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.change_tab(Tab::Pcb);
    app.select(Some(10));
    let before = app
        .project
        .footprint(10)
        .map(|f| f.position)
        .ok_or("footprint 10 should exist")?;
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        app.key_cursor.is_none(),
        "the keyboard cursor should stay off for nudging"
    );
    layout_key(&ctx, &mut app, egui::Key::ArrowRight);
    let after = app
        .project
        .footprint(10)
        .map(|f| f.position)
        .ok_or("footprint 10 should exist")?;
    assert!(
        (after.x - before.x - 0.5).abs() < 0.01,
        "one ArrowRight should move one grid step: {:?} -> {:?}",
        before,
        after
    );
    assert!(
        app.tool_call("undo", json!({})),
        "one undo should be available: {}",
        app.message
    );
    let back = app
        .project
        .footprint(10)
        .map(|f| f.position)
        .ok_or("footprint 10 should exist")?;
    assert!(
        (back.x - before.x).abs() < 0.01 && (back.y - before.y).abs() < 0.01,
        "undo should restore the old place: {:?} -> {:?} -> {:?}",
        before,
        after,
        back
    );
    Ok(())
}

#[test]
fn a_newcomer_nudges_a_part_after_clicking_the_board_with_two_arrows() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.change_tab(Tab::Pcb);
    app.select(Some(10));
    let before = app
        .project
        .footprint(10)
        .map(|f| f.position)
        .ok_or("footprint 10 should exist")?;
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    // A click on empty board lets go of the selection, so the click that gives
    // the board the keyboard lands on the part.
    let on_part = app.pcb.screen(before, app.canvas_rect);
    tap_at(&ctx, &mut app, on_part)?;
    assert_eq!(
        app.selected,
        Some(10),
        "the click keeps the part selected: {}",
        app.message
    );
    layout_key(&ctx, &mut app, egui::Key::ArrowRight);
    layout_key(&ctx, &mut app, egui::Key::ArrowRight);
    let after = app
        .project
        .footprint(10)
        .map(|f| f.position)
        .ok_or("footprint 10 should exist")?;
    assert!(
        (after.x - before.x - 1.0).abs() < 0.01,
        "two ArrowRight presses after focusing the board should move two grid steps: {:?} -> {:?}",
        before,
        after
    );
    let turned = |app: &App| app.project.footprint(10).map(|f| f.rotation);
    let upright = turned(&app);
    layout_key(&ctx, &mut app, egui::Key::R);
    assert!(
        turned(&app) != upright,
        "other shortcuts still work while the board holds the keyboard: {}",
        app.message
    );
    frame(
        &ctx,
        &mut app,
        vec![egui::Event::Copy],
        egui::Modifiers::NONE,
    );
    assert!(
        app.edit.clip.is_some(),
        "copy still works while the board holds the keyboard: {}",
        app.message
    );
    // With a route being drawn, the arrows leave the part where it is.
    app.tool = Tool::Route(None);
    let held = app.project.footprint(10).map(|f| f.position);
    layout_key(&ctx, &mut app, egui::Key::ArrowRight);
    assert_eq!(
        app.project.footprint(10).map(|f| f.position),
        held,
        "arrows must not move a part while routing"
    );
    Ok(())
}

fn aside_center_x(ctx: &egui::Context, id: &str) -> Result<f32, String> {
    let rect = egui::containers::panel::PanelState::load(ctx, egui::Id::new(id))
        .ok_or_else(|| format!("panel {id} never appeared"))?
        .outer_rect;
    Ok(rect.center().x)
}

fn menubar_marker_x(output: &egui::FullOutput, markers: &[&str]) -> Result<Vec<f32>, String> {
    let mut found: Vec<(String, f32)> = Vec::new();
    for shape in &output.shapes {
        if let egui::Shape::Text(text) = &shape.shape {
            let word = text.galley.text();
            if markers.iter().any(|m| word.contains(m)) {
                found.push((word.to_string(), text.pos.x));
            }
        }
    }
    found.sort_by(|a, b| a.1.total_cmp(&b.1));
    found.dedup_by(|a, b| (a.1 - b.1).abs() < 2.0 && a.0 == b.0);
    let xs: Vec<f32> = markers
        .iter()
        .filter_map(|want| {
            found
                .iter()
                .find(|(word, _)| word.contains(want))
                .map(|(_, x)| *x)
        })
        .collect();
    if xs.len() < 2 {
        return Err(format!(
            "expected menubar markers {markers:?}, saw {found:?}"
        ));
    }
    Ok(xs)
}

fn workbench_tab_x(
    output: &egui::FullOutput,
    labels: &[&str],
) -> Result<Vec<(String, f32)>, String> {
    let mut seen = Vec::new();
    for shape in &output.shapes {
        if let egui::Shape::Text(text) = &shape.shape {
            let word = text.galley.text().to_string();
            if labels.contains(&word.as_str()) {
                seen.push((word, text.pos.x));
            }
        }
    }
    seen.sort_by(|a, b| a.1.total_cmp(&b.1));
    if seen.len() < labels.len() {
        return Err(format!("wanted tab labels {labels:?}, saw {seen:?}"));
    }
    Ok(seen)
}

#[test]
fn a_newcomer_picks_the_pseudo_right_to_left_language_and_the_docks_flip() -> Result<(), String> {
    use pcbcraft_text::FIXTURE_RTL_TAG;

    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.change_tab(Tab::Library);
    let ctx = egui::Context::default();
    for _ in 0..4 {
        frame_at(
            &ctx,
            &mut app,
            Vec2::new(1280.0, 900.0),
            vec![],
            egui::Modifiers::NONE,
        );
    }
    let ltr_library = aside_center_x(&ctx, "left-aside-library")?;
    let ltr_inspector = aside_center_x(&ctx, "inspector")?;
    assert!(
        ltr_library < ltr_inspector,
        "in English the library dock sits left of the inspector: {ltr_library} vs {ltr_inspector}"
    );
    let ltr_tabs = workbench_tab_x(
        &frame_at(
            &ctx,
            &mut app,
            Vec2::new(1280.0, 900.0),
            vec![],
            egui::Modifiers::NONE,
        ),
        &[
            "Files",
            "Schematic",
            "Layout",
            "Analyze",
            "Manufacture",
            "Library",
        ],
    )?;
    let ltr_file = ltr_tabs
        .iter()
        .find(|(w, _)| w == "Files")
        .map(|(_, x)| *x)
        .ok_or("Files tab missing")?;
    let ltr_library_tab = ltr_tabs
        .iter()
        .find(|(w, _)| w == "Library")
        .map(|(_, x)| *x)
        .ok_or("Library tab missing")?;
    assert!(
        ltr_file < ltr_library_tab,
        "in English the Files tab is left of Library: {ltr_tabs:?}"
    );
    let ltr_menu = menubar_marker_x(
        &frame_at(
            &ctx,
            &mut app,
            Vec2::new(1280.0, 900.0),
            vec![],
            egui::Modifiers::NONE,
        ),
        &["File", "Help"],
    )?;
    assert!(
        ltr_menu[0] < ltr_menu[1],
        "in English File sits left of Help on the menu bar: {ltr_menu:?}"
    );

    app.set_language(&ctx, FIXTURE_RTL_TAG);
    for _ in 0..4 {
        frame_at(
            &ctx,
            &mut app,
            Vec2::new(1280.0, 900.0),
            vec![],
            egui::Modifiers::NONE,
        );
    }
    let rtl_library = aside_center_x(&ctx, "left-aside-library")?;
    let rtl_inspector = aside_center_x(&ctx, "inspector")?;
    assert!(
        rtl_library > rtl_inspector,
        "in pseudo RTL the library dock sits right of the inspector: {rtl_library} vs {rtl_inspector}"
    );
    let rtl_tabs = workbench_tab_x(
        &frame_at(
            &ctx,
            &mut app,
            Vec2::new(1280.0, 900.0),
            vec![],
            egui::Modifiers::NONE,
        ),
        &[
            "Files",
            "Schematic",
            "Layout",
            "Analyze",
            "Manufacture",
            "Library",
        ],
    )?;
    let rtl_file = rtl_tabs
        .iter()
        .find(|(w, _)| w == "Files")
        .map(|(_, x)| *x)
        .ok_or("Files tab missing after RTL")?;
    let rtl_library_tab = rtl_tabs
        .iter()
        .find(|(w, _)| w == "Library")
        .map(|(_, x)| *x)
        .ok_or("Library tab missing after RTL")?;
    assert!(
        rtl_file > rtl_library_tab,
        "in pseudo RTL the Files tab is right of Library: {rtl_tabs:?}"
    );
    let rtl_menu = menubar_marker_x(
        &frame_at(
            &ctx,
            &mut app,
            Vec2::new(1280.0, 900.0),
            vec![],
            egui::Modifiers::NONE,
        ),
        &["eliF", "pleH"],
    )?;
    assert!(
        rtl_menu[0] > rtl_menu[1],
        "in pseudo RTL the File menu sits right of Help: {rtl_menu:?}"
    );
    Ok(())
}

#[test]
fn the_board_and_schematic_canvases_keep_their_orientation_in_rtl() -> Result<(), String> {
    use pcbcraft_text::FIXTURE_RTL_TAG;

    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let ctx = egui::Context::default();
    let size = Vec2::new(1280.0, 900.0);

    let rel = |app: &App, world: pcbcraft_geom::Point| -> Result<(f32, f32), String> {
        let rect = app.canvas_rect;
        let spot = app.pcb.screen(world, rect);
        Ok((spot.x - rect.left(), spot.y - rect.top()))
    };

    app.change_tab(Tab::Pcb);
    for _ in 0..4 {
        frame_at(&ctx, &mut app, size, vec![], egui::Modifiers::NONE);
    }
    let board_world = app
        .project
        .footprint(10)
        .map(|f| f.position)
        .ok_or("sample board should include footprint 10")?;
    let board_ltr = rel(&app, board_world)?;

    app.change_tab(Tab::Schematic);
    for _ in 0..4 {
        frame_at(&ctx, &mut app, size, vec![], egui::Modifiers::NONE);
    }
    let sch_world = app
        .sheet_view()
        .components
        .first()
        .ok_or("sample schematic should include a part")?
        .position;
    let sch_ltr = {
        let rect = app.canvas_rect;
        let spot = app.schematic.screen(sch_world, rect);
        (spot.x - rect.left(), spot.y - rect.top())
    };

    app.set_language(&ctx, FIXTURE_RTL_TAG);

    app.change_tab(Tab::Pcb);
    for _ in 0..4 {
        frame_at(&ctx, &mut app, size, vec![], egui::Modifiers::NONE);
    }
    let board_rtl = rel(&app, board_world)?;
    assert!(
        (board_rtl.0 - board_ltr.0).abs() < 1.0 && (board_rtl.1 - board_ltr.1).abs() < 1.0,
        "board point keeps the same place inside the canvas: LTR {board_ltr:?} RTL {board_rtl:?}"
    );

    app.change_tab(Tab::Schematic);
    for _ in 0..4 {
        frame_at(&ctx, &mut app, size, vec![], egui::Modifiers::NONE);
    }
    let sch_rtl = {
        let rect = app.canvas_rect;
        let spot = app.schematic.screen(sch_world, rect);
        (spot.x - rect.left(), spot.y - rect.top())
    };
    assert!(
        (sch_rtl.0 - sch_ltr.0).abs() < 1.0 && (sch_rtl.1 - sch_ltr.1).abs() < 1.0,
        "schematic point keeps the same place inside the canvas: LTR {sch_ltr:?} RTL {sch_rtl:?}"
    );
    Ok(())
}
