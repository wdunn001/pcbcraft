//! Stories for the bottom sheet: a person drags its top edge to the height they want.

use super::super::bottom_sheet::SheetTab;
use super::super::*;
use super::layers::pcb_app;
use super::support::*;
use crate::ui_kit::rows::{self, OutputLineStatus, OutputLogLine};
use pcbcraft_assistant::Item;
use pcbcraft_doc::Id;

/// The window the stories draw in (`frame` uses 1440 by 940).
const WINDOW_HEIGHT: f32 = 940.0;

fn sheet_rect(ctx: &egui::Context, id: &str) -> Result<Rect, String> {
    egui::containers::panel::PanelState::load(ctx, egui::Id::new(id))
        .map(|s| s.outer_rect)
        .ok_or_else(|| format!("the sheet panel {id} never showed"))
}

fn settle(ctx: &egui::Context, app: &mut App) {
    for _ in 0..4 {
        frame(ctx, app, vec![], egui::Modifiers::NONE);
    }
}

/// Presses on the top edge of the sheet, drags it by `dy` (negative is up) and lets go.
fn drag_top_edge(ctx: &egui::Context, app: &mut App, id: &str, dy: f32) -> Result<(), String> {
    let rect = sheet_rect(ctx, id)?;
    // Just inside the edge: the canvas above shares the outer pixel of the grab strip.
    let start = egui::pos2(rect.center().x, rect.min.y + 2.0);
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    frame(
        ctx,
        app,
        vec![egui::Event::PointerMoved(start)],
        egui::Modifiers::NONE,
    );
    frame(ctx, app, vec![button(start, true)], egui::Modifiers::NONE);
    let mut at = start;
    for step in 1..=4 {
        at = egui::pos2(start.x, start.y + dy * (step as f32) / 4.0);
        frame(
            ctx,
            app,
            vec![egui::Event::PointerMoved(at)],
            egui::Modifiers::NONE,
        );
    }
    frame(ctx, app, vec![button(at, false)], egui::Modifiers::NONE);
    settle(ctx, app);
    Ok(())
}

fn open_findings() -> Result<(egui::Context, App), String> {
    let (ctx, mut app) = pcb_app();
    app.change_tab(Tab::Pcb);
    app.open_sheet(SheetTab::Findings);
    settle(&ctx, &mut app);
    Ok((ctx, app))
}

#[test]
fn a_newcomer_drags_the_bottom_sheet_taller_and_shorter() -> Result<(), String> {
    let (ctx, mut app) = open_findings()?;
    let id = "bottom-sheet-open";
    let before = sheet_rect(&ctx, id)?.height();
    drag_top_edge(&ctx, &mut app, id, -80.0)?;
    let taller = sheet_rect(&ctx, id)?.height();
    assert!(
        (taller - (before + 80.0)).abs() < 3.0,
        "dragging the edge up 80 grows the sheet from {before} to about {}, got {taller}",
        before + 80.0
    );
    drag_top_edge(&ctx, &mut app, id, 50.0)?;
    let shorter = sheet_rect(&ctx, id)?.height();
    assert!(
        (shorter - (taller - 50.0)).abs() < 3.0,
        "dragging the edge down 50 shrinks the sheet from {taller} to about {}, got {shorter}",
        taller - 50.0
    );
    Ok(())
}

#[test]
fn a_newcomer_cannot_drag_the_bottom_sheet_over_the_whole_canvas() -> Result<(), String> {
    let (ctx, mut app) = open_findings()?;
    let id = "bottom-sheet-open";
    drag_top_edge(&ctx, &mut app, id, -2000.0)?;
    let tallest = sheet_rect(&ctx, id)?.height();
    assert!(
        (tallest - WINDOW_HEIGHT * 0.7).abs() < 2.0,
        "the sheet stops at 70 percent of the window, got {tallest} of {WINDOW_HEIGHT}"
    );
    drag_top_edge(&ctx, &mut app, id, 2000.0)?;
    let shortest = sheet_rect(&ctx, id)?.height();
    assert!(
        (shortest - 120.0).abs() < 5.0,
        "the sheet keeps its tab strip and a few rows (about 120, plus its border), got {shortest}"
    );
    Ok(())
}

#[test]
fn a_newcomer_gets_the_dragged_height_back_after_folding_the_sheet() -> Result<(), String> {
    let (ctx, mut app) = open_findings()?;
    let id = "bottom-sheet-open";
    let before = sheet_rect(&ctx, id)?.height();
    drag_top_edge(&ctx, &mut app, id, -60.0)?;
    let dragged = sheet_rect(&ctx, id)?.height();
    assert!(
        dragged > before + 50.0,
        "the drag grew the sheet: {before} to {dragged}"
    );
    app.region().bottom_open = false;
    settle(&ctx, &mut app);
    let strip = sheet_rect(&ctx, "bottom-sheet")?.height();
    assert!(
        strip < 60.0,
        "folded, the sheet is only the tab strip, got {strip}"
    );
    app.region().bottom_open = true;
    settle(&ctx, &mut app);
    let again = sheet_rect(&ctx, id)?.height();
    assert!(
        (again - dragged).abs() < 1.0,
        "opened again, the sheet is {again} high, not the {dragged} it was dragged to"
    );
    Ok(())
}

fn prefs_round_trip(app: &App) -> Result<Preferences, String> {
    let text = serde_json::to_string(&app.preferences).map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

fn frame_paints(output: &egui::FullOutput, needle: &str) -> bool {
    output.shapes.iter().any(|shape| {
        if let egui::Shape::Text(text) = &shape.shape {
            text.galley.text().contains(needle)
        } else {
            false
        }
    })
}

/// One `HH:MM` stamp from the Output log row, with where it was painted.
struct OutputLogStamp {
    clip: egui::Rect,
    screen: egui::Rect,
    center: egui::Pos2,
}

fn looks_like_output_line_stamp(text: &str) -> bool {
    let b = text.as_bytes();
    b.len() == 5
        && b[2] == b':'
        && b[0].is_ascii_digit()
        && b[1].is_ascii_digit()
        && b[3].is_ascii_digit()
        && b[4].is_ascii_digit()
}

fn output_log_stamps(output: &egui::FullOutput) -> Vec<OutputLogStamp> {
    output
        .shapes
        .iter()
        .filter_map(|clipped| {
            let egui::Shape::Text(text) = &clipped.shape else {
                return None;
            };
            if !looks_like_output_line_stamp(text.galley.text()) {
                return None;
            }
            let screen = text.galley.rect.translate(text.pos.to_vec2());
            Some(OutputLogStamp {
                clip: clipped.clip_rect,
                center: screen.center(),
                screen,
            })
        })
        .collect()
}

fn log_row_rect(stamp: &OutputLogStamp) -> egui::Rect {
    let half = rows::OUTPUT_LOG_ROW_HEIGHT / 2.0;
    egui::Rect::from_min_max(
        egui::pos2(stamp.clip.min.x, stamp.center.y - half),
        egui::pos2(stamp.clip.max.x, stamp.center.y + half),
    )
}

/// Icon column to the left of the mono time, matching [`rows::output_log_row`].
fn status_icon_zone(stamp: &OutputLogStamp) -> egui::Rect {
    let time_left = stamp.screen.min.x;
    let row = log_row_rect(stamp);
    egui::Rect::from_min_max(
        egui::pos2(
            time_left - 8.0 - crate::ui_kit::icons::ICON_SIZE - 4.0,
            row.min.y - 2.0,
        ),
        egui::pos2(time_left - 4.0, row.max.y + 2.0),
    )
}

fn qualifies_status_icon_circle(c: &egui::epaint::CircleShape) -> bool {
    c.stroke.width > 0.0 && c.radius >= 3.0
}

fn circle_counts_for_output_status_icon(center: egui::Pos2, stamp: &OutputLogStamp) -> bool {
    status_icon_zone(stamp).contains(center)
}

fn frame_paints_status_icon(output: &egui::FullOutput) -> bool {
    let stamps = output_log_stamps(output);
    if stamps.is_empty() {
        return false;
    }
    output.shapes.iter().any(|clipped| {
        let egui::Shape::Circle(c) = &clipped.shape else {
            return false;
        };
        if !qualifies_status_icon_circle(c) {
            return false;
        }
        stamps
            .iter()
            .any(|stamp| circle_counts_for_output_status_icon(c.center, stamp))
    })
}

/// Stale artifacts and a folder unique to `tag` for parallel sheet output stories.
/// `copper_count` gerber plots are queued before a placement file written last.
fn sheet_output_run_fixtures(
    app: &mut App,
    tag: &str,
    copper_count: usize,
) -> Result<(Vec<Id>, String), String> {
    let folder = std::env::temp_dir().join(format!("pcbcraft-sheet-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    app.make_dir = folder.to_string_lossy().into_owned();
    for i in 0..copper_count {
        app.run(
            "artifact.add",
            json!({
                "name": format!("Copper plot {i}"),
                "kind": "copper_plot",
                "path": format!("copper-{i}.gbr"),
                "layers": ["F.Cu"]
            }),
        );
    }
    app.run(
        "artifact.add",
        json!({"name": "Bottom placement", "kind": "placement", "path": "placement.txt", "settings": {"side": "bottom"}}),
    );
    app.refresh();
    let expected = copper_count + 1;
    let ids: Vec<Id> = app.project.artifacts.iter().map(|a| a.id).collect();
    if ids.len() != expected {
        return Err(format!("expected {expected} artifacts, got {}", ids.len()));
    }
    let dir = app.make_directory();
    Ok((ids, dir))
}

#[test]
fn a_newcomer_keeps_the_bottom_sheet_collapsed_after_reopening_the_app() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared.clone(), Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let ctx = egui::Context::default();
    app.change_tab(Tab::Pcb);
    settle(&ctx, &mut app);
    tap_id(&ctx, &mut app, "button:Expand")?;
    tap_id(&ctx, &mut app, "tab:Console")?;
    settle(&ctx, &mut app);
    let saved = prefs_round_trip(&app)?;
    let mut reopened = App::create(shared.clone(), saved, None, None);
    reopened.refresh();
    reopened.change_tab(Tab::Pcb);
    settle(&ctx, &mut reopened);
    assert!(
        reopened.region().bottom_open,
        "an expanded sheet should survive preferences save and reload"
    );
    assert_eq!(
        reopened.region().bottom_tab,
        "console",
        "the active tab should survive too"
    );
    tap_id(&ctx, &mut reopened, "button:Collapse")?;
    settle(&ctx, &mut reopened);
    let saved_collapsed = prefs_round_trip(&reopened)?;
    let mut again = App::create(shared, saved_collapsed, None, None);
    again.refresh();
    again.change_tab(Tab::Pcb);
    settle(&ctx, &mut again);
    assert!(
        !again.region().bottom_open,
        "collapse choice in layout prefs should survive a new session"
    );
    assert_eq!(
        again.region().bottom_tab,
        "console",
        "the tab choice should stay when the sheet is folded"
    );
    Ok(())
}

#[test]
fn a_newcomer_sees_a_time_and_status_on_each_output_line() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    let (ids, dir) = sheet_output_run_fixtures(&mut app, "log-stamp", 1)?;
    app.begin_sheet_output_run(ids, dir.clone());
    assert!(
        waits_until(&ctx, &mut app, |a| {
            a.sheet.output_run.is_none() && !a.sheet.output_lines.is_empty()
        }),
        "the run finishes and leaves one log line"
    );
    let (at_secs, status, line_text) = {
        let line = app.sheet.output_lines.last().ok_or("no output line")?;
        (line.at_secs, line.status, line.text.to_string())
    };
    assert_eq!(status, OutputLineStatus::Ok, "a finished run is marked ok");
    let stamp = rows::output_line_time_hhmm(at_secs);
    app.open_sheet(SheetTab::Output);
    settle(&ctx, &mut app);
    let output = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        frame_paints(&output, &stamp),
        "the Output tab paints the line time {stamp}"
    );
    assert!(
        frame_paints(&output, &line_text),
        "the Output tab paints the run message"
    );
    assert!(
        frame_paints_status_icon(&output),
        "the Output tab paints a status icon on the log line"
    );
    Ok(())
}

#[test]
fn status_icon_counts_only_inside_log_row_or_beside_timestamp() -> Result<(), String> {
    let ctx = crate::ui_kit::testing::context(true);
    let line = OutputLogLine {
        at_secs: 45_000,
        status: OutputLineStatus::Ok,
        text: "Wrote six files",
    };
    let out = crate::ui_kit::testing::frame(&ctx, vec![], |ui| {
        rows::output_log_row(ui, &line);
    });
    assert!(
        frame_paints_status_icon(&out),
        "a real output row paints its status icon beside the stamp"
    );
    Ok(())
}

#[test]
fn status_icon_check_fails_when_row_icon_not_painted() -> Result<(), String> {
    use crate::fonts::Role;
    use egui::Color32;
    let ctx = crate::ui_kit::testing::context(true);
    let out = crate::ui_kit::testing::frame(&ctx, vec![], |ui| {
        let galley =
            ui.painter()
                .layout_no_wrap("12:34".to_owned(), Role::Mono.font(), Color32::WHITE);
        ui.painter()
            .galley(egui::pos2(120.0, 300.0), galley, Color32::WHITE);
    });
    assert!(
        !frame_paints_status_icon(&out),
        "a stamp alone must not count as a status icon"
    );
    Ok(())
}

#[test]
fn status_icon_check_fails_when_decoy_circle_elsewhere_in_window() -> Result<(), String> {
    use crate::fonts::Role;
    use egui::{Color32, Stroke};
    let ctx = crate::ui_kit::testing::context(true);
    let out = crate::ui_kit::testing::frame(&ctx, vec![], |ui| {
        let galley =
            ui.painter()
                .layout_no_wrap("08:00".to_owned(), Role::Mono.font(), Color32::WHITE);
        ui.painter()
            .galley(egui::pos2(120.0, 500.0), galley, Color32::WHITE);
        ui.painter().circle_stroke(
            egui::pos2(40.0, 40.0),
            6.0,
            Stroke::new(1.4, Color32::WHITE),
        );
    });
    assert!(
        !frame_paints_status_icon(&out),
        "a decoy circle away from the log row must not satisfy the check"
    );
    Ok(())
}

#[test]
fn a_newcomer_sees_output_progress_while_fabrication_files_are_written() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    let (ids, dir) = sheet_output_run_fixtures(&mut app, "progress", 5)?;
    app.begin_sheet_output_run(ids, dir);
    let output = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        frame_paints(&output, "Writing fabrication files"),
        "the Output tab names the job on the frame right after the run starts"
    );
    assert!(
        frame_paints(&output, "1 of 6"),
        "the sheet counts files on that same frame"
    );
    Ok(())
}

#[test]
fn a_newcomer_keeps_the_first_fabrication_run_when_they_start_again() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    let (first_ids, dir) = sheet_output_run_fixtures(&mut app, "keep-first", 8)?;
    app.begin_sheet_output_run(first_ids.clone(), dir.clone());
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let run = app
        .sheet
        .output_run
        .as_ref()
        .ok_or("the first run should be active")?;
    assert_eq!(
        run.total(),
        9,
        "the first batch counts every stale artifact"
    );
    assert_eq!(
        run.done(),
        1,
        "one file should have been written on the first frame"
    );
    app.begin_sheet_output_run(vec![first_ids[0]], app.make_directory());
    let output = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        frame_paints(&output, "still being written"),
        "the Output tab names the first run after a refused second start"
    );
    let run = app
        .sheet
        .output_run
        .as_ref()
        .ok_or("the first run should still be active")?;
    assert_eq!(
        run.total(),
        9,
        "the second start must not replace the batch size"
    );
    assert_eq!(
        run.done(),
        2,
        "the first run should keep writing after a refused second start"
    );
    assert_eq!(
        run.ids(),
        first_ids.as_slice(),
        "the second start must not swap artifact ids"
    );
    assert_eq!(
        run.directory(),
        dir.as_str(),
        "the second start must not change the folder"
    );
    Ok(())
}

#[test]
fn a_newcomer_cancels_fabrication_output_from_the_sheet() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    let (ids, dir) = sheet_output_run_fixtures(&mut app, "cancel", 11)?;
    app.begin_sheet_output_run(ids, dir.clone());
    authoring::tests::tap(&ctx, &mut app, "Cancel")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        app.sheet.output_run.is_none(),
        "Cancel clears the in-flight job"
    );
    assert!(
        app.message.contains("Stopped"),
        "the status line says the run stopped: {}",
        app.message
    );
    let placement = std::path::Path::new(&dir).join("placement.txt");
    assert!(
        !placement.exists(),
        "Cancel stops before later files are written"
    );
    Ok(())
}

#[test]
fn a_newcomer_drops_the_output_run_when_closing_or_switching_projects() -> Result<(), String> {
    let (_ctx, mut app) = pcb_app();
    let (ids, _dir) = sheet_output_run_fixtures(&mut app, "close", 11)?;
    app.begin_sheet_output_run(ids, _dir);
    assert!(
        app.sheet.output_run.is_some(),
        "the story starts with fabrication output still running"
    );
    assert!(
        app.tool_call("new_design", json!({})),
        "new_design opens a blank project: {}",
        app.message
    );
    assert!(
        app.sheet.output_run.is_none(),
        "closing drops any in-flight output run"
    );

    assert!(
        app.tool_call("sample_design", json!({})),
        "sample_design opens the practice board: {}",
        app.message
    );
    let (ids, _dir) = sheet_output_run_fixtures(&mut app, "switch", 11)?;
    app.begin_sheet_output_run(ids, _dir);
    assert!(
        app.sheet.output_run.is_some(),
        "a second run is in flight before the swap"
    );
    assert!(
        app.tool_call("sample_design", json!({})),
        "sample_design can replace the open project: {}",
        app.message
    );
    assert!(
        app.sheet.output_run.is_none(),
        "switching projects drops any in-flight output run"
    );
    Ok(())
}

#[test]
fn a_newcomer_reads_the_assistant_tail_in_the_console_tab() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    app.assistant.transcript.items.push(Item::User {
        text: "What changed on the board?".into(),
    });
    app.assistant.transcript.items.push(Item::Assistant {
        text: "The pour grew on GND.".into(),
    });
    app.open_sheet(SheetTab::Console);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text(&ctx, &mut app, "What changed on the board?")?,
        "the console shows recent assistant messages"
    );
    app.assistant.transcript.items.push(Item::Step {
        id: 1,
        title: "Pour".into(),
        state: pcbcraft_assistant::StepState::Done,
        ms: 3,
        result: "ok".into(),
        commands: vec!["board.pour".into()],
    });
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        !paints_text(&ctx, &mut app, "board.pour")?,
        "commands stay hidden until developer detail is on"
    );
    tap_id(&ctx, &mut app, "checkbox:Developer detail")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text(&ctx, &mut app, "board.pour")?,
        "developer detail shows tool commands"
    );
    Ok(())
}

#[test]
fn a_newcomer_clicks_a_finding_row_and_selects_its_copper() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let ctx = egui::Context::default();
    app.open_sheet(SheetTab::Findings);
    app.selected = None;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "GND has disconnected copper islands")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(app.tab, Tab::Pcb, "the finding opens the board");
    assert!(app.selected.is_some(), "the row picks copper on the canvas");
    Ok(())
}

#[test]
fn a_newcomer_sees_the_make_folder_path_when_open_folder_finds_no_directory() -> Result<(), String>
{
    let (_ctx, mut app) = pcb_app();
    let missing = std::env::temp_dir().join(format!(
        "pcbcraft-open-folder-missing-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&missing);
    app.make_dir = missing.to_string_lossy().into_owned();
    app.open_sheet(SheetTab::Output);
    app.open_make_folder();
    assert!(
        app.message.contains(&app.make_dir),
        "Open folder should name the configured path, got {}",
        app.message
    );
    assert!(
        !app.message.contains("Project settings"),
        "Open folder should not ask for settings when a path is set, got {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_opens_the_make_folder_without_freezing_the_window() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    let folder = std::env::temp_dir().join(format!("pcbcraft-open-folder-{}", std::process::id()));
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    app.make_dir = folder.to_string_lossy().into_owned();
    app.open_sheet(SheetTab::Output);
    settle(&ctx, &mut app);
    let start = pcbcraft_clock::instant_now();
    authoring::tests::tap(&ctx, &mut app, "Open folder")?;
    pcbcraft_clock::time_limit(
        "Open folder on the UI thread",
        start.elapsed(),
        std::time::Duration::from_secs(2),
    );
    settle(&ctx, &mut app);
    assert!(
        app.message.contains("Opened the make folder"),
        "the status line says the folder opened: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_opens_the_simulation_tab() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    app.change_tab(Tab::Pcb);
    settle(&ctx, &mut app);
    tap_id(&ctx, &mut app, "tab:Simulation")?;
    settle(&ctx, &mut app);
    assert_eq!(
        app.region().bottom_tab,
        "simulation",
        "tapping the Simulation tab opens the Simulation page in the bottom sheet"
    );
    assert!(
        scrolled_to_at(&ctx, &mut app, "Traces: 0", 700.0)?,
        "the plot counts the traces it has, not the most it can hold"
    );
    Ok(())
}
