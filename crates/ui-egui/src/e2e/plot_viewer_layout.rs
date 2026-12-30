//! Plot viewer layout at wide and reflow widths (issue #1363).

use super::super::*;
use super::support::{create_app, frame, frame_at, paints_text, scrolled_to_at_size};

const REFLOW: egui::Vec2 = egui::Vec2::new(320.0, 640.0);
const REFLOW_SCROLL_X: f32 = REFLOW.x / 2.0;
const WIDE: egui::Vec2 = egui::Vec2::new(1280.0, 800.0);
const LOAD_ROW_Y_TOL: f32 = 5.0;

/// Gerber without layer metadata so the viewer shows the filename guess hint.
const GUESS_HINT_GERBER: &str =
    "%FSLAX24Y24*%\n%MOMM*%\n%ADD10C,0.2*%\nG01*\nD10*\nX100000Y100000D03*\nM02*\n";

fn fresh_plot_tab() -> (egui::Context, App) {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = create_app(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.change_tab(Tab::PlotFiles);
    let ctx = egui::Context::default();
    (ctx, app)
}

fn settled_at(ctx: &egui::Context, app: &mut App, size: egui::Vec2) -> egui::FullOutput {
    let mut out = frame_at(ctx, app, size, vec![], egui::Modifiers::NONE);
    for _ in 0..2 {
        out = frame_at(ctx, app, size, vec![], egui::Modifiers::NONE);
    }
    out
}

fn text_top(output: &egui::FullOutput, exact: &str) -> Option<f32> {
    output.shapes.iter().find_map(|shape| {
        let egui::Shape::Text(t) = &shape.shape else {
            return None;
        };
        (t.galley.text() == exact && shape.clip_rect.contains(t.pos)).then_some(t.pos.y)
    })
}

fn spilled_text(output: &egui::FullOutput, width: f32) -> Vec<String> {
    let mut spilled = Vec::new();
    for clipped in &output.shapes {
        let egui::Shape::Text(text) = &clipped.shape else {
            continue;
        };
        let rect = text.galley.rect.translate(text.pos.to_vec2());
        let edge = width.min(clipped.clip_rect.max.x);
        if rect.max.x > edge + 1.0 && rect.min.x < width {
            let words: String = text.galley.text().chars().take(40).collect();
            spilled.push(format!("\"{words}\" ends past {edge:.0}"));
        }
    }
    spilled.sort();
    spilled.dedup();
    spilled
}

fn horizontal_centre_delta(output: &egui::FullOutput, needle: &str) -> Option<f32> {
    output.shapes.iter().find_map(|shape| {
        let egui::Shape::Text(t) = &shape.shape else {
            return None;
        };
        if !t.galley.text().contains(needle) {
            return None;
        }
        let text_mid = t.galley.rect.translate(t.pos.to_vec2()).center().x;
        let clip_mid = (shape.clip_rect.min.x + shape.clip_rect.max.x) / 2.0;
        Some((text_mid - clip_mid).abs())
    })
}

fn write_hint_plot(dir: &std::path::Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("layer.gbr"), GUESS_HINT_GERBER).map_err(|e| e.to_string())
}

fn load_plot_folder(
    ctx: &egui::Context,
    app: &mut App,
    dir: &std::path::Path,
) -> Result<(), String> {
    app.plot_viewer.folder_path = dir.to_string_lossy().into_owned();
    authoring::tests::tap(ctx, app, "Load")?;
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    Ok(())
}

/// A newcomer at a wide window keeps Load and Clear on the same row as the path field.
#[test]
fn a_newcomer_keeps_load_and_clear_on_one_row_at_a_wide_window() -> Result<(), String> {
    let (ctx, mut app) = fresh_plot_tab();
    let out = settled_at(&ctx, &mut app, WIDE);
    let folder_y = text_top(&out, "Plot folder or zip")
        .ok_or("Plot folder or zip should be visible on the plot viewer")?;
    let load_y = text_top(&out, "Load").ok_or("Load should be visible on the plot viewer")?;
    let clear_y = text_top(&out, "Clear").ok_or("Clear should be visible on the plot viewer")?;
    assert!(
        (load_y - folder_y).abs() < LOAD_ROW_Y_TOL,
        "Load should sit on the same row as the path label: label at {folder_y}, Load at {load_y}"
    );
    assert!(
        (clear_y - folder_y).abs() < LOAD_ROW_Y_TOL,
        "Clear should sit on the same row as the path label: label at {folder_y}, Clear at {clear_y}"
    );
    Ok(())
}

/// A newcomer sees the empty plot viewer message centred in the dock.
#[test]
fn a_newcomer_sees_the_empty_plot_viewer_message_centred() -> Result<(), String> {
    let (ctx, mut app) = fresh_plot_tab();
    let out = settled_at(&ctx, &mut app, WIDE);
    let delta = horizontal_centre_delta(
        &out,
        "Load a folder or zip of plot files to inspect layers here.",
    )
    .ok_or("the empty plot viewer message should be on screen")?;
    assert!(
        delta < 24.0,
        "the empty state text should sit near the horizontal centre of its panel: offset {delta}"
    );
    Ok(())
}

/// A newcomer at 320 points sees no spilled text on the empty plot viewer.
#[test]
fn a_newcomer_fits_the_empty_plot_viewer_at_three_hundred_twenty_points() -> Result<(), String> {
    let (ctx, mut app) = fresh_plot_tab();
    let out = settled_at(&ctx, &mut app, REFLOW);
    let spills = spilled_text(&out, REFLOW.x);
    assert!(
        spills.is_empty(),
        "the empty plot viewer should not spill past a 320 point window: {spills:?}"
    );
    Ok(())
}

/// A newcomer with a loaded package still fits the plot viewer at 320 points.
#[test]
fn a_newcomer_fits_a_loaded_plot_viewer_at_three_hundred_twenty_points() -> Result<(), String> {
    let (ctx, mut app) = fresh_plot_tab();
    let dir = std::env::temp_dir().join(format!("pcbcraft-plot-layout-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    write_hint_plot(&dir)?;
    load_plot_folder(&ctx, &mut app, &dir)?;
    assert!(
        paints_text(&ctx, &mut app, "Layers")?,
        "a loaded package should show the layer list: {}",
        app.message
    );
    let out = settled_at(&ctx, &mut app, REFLOW);
    let spills = spilled_text(&out, REFLOW.x);
    assert!(
        spills.is_empty(),
        "the loaded plot viewer should not spill past 320 points: {spills:?}"
    );
    assert!(
        scrolled_to_at_size(&ctx, &mut app, "Layers", REFLOW_SCROLL_X, REFLOW)?,
        "the layer list heading should be visible at 320 points"
    );
    assert!(
        scrolled_to_at_size(&ctx, &mut app, "Apertures", REFLOW_SCROLL_X, REFLOW)?,
        "the apertures heading should be visible at 320 points"
    );
    assert!(
        scrolled_to_at_size(&ctx, &mut app, "Drill tools", REFLOW_SCROLL_X, REFLOW)?,
        "the drill tools heading should be visible at 320 points"
    );
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

/// A newcomer sees the load hint wrap instead of spilling at 320 points.
#[test]
fn a_newcomer_sees_the_plot_load_hint_wrap_at_three_hundred_twenty_points() -> Result<(), String> {
    let (ctx, mut app) = fresh_plot_tab();
    let dir = std::env::temp_dir().join(format!("pcbcraft-plot-hint-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    write_hint_plot(&dir)?;
    load_plot_folder(&ctx, &mut app, &dir)?;
    let hint = "This file set does not describe itself with layer metadata; names were guessed from filenames.";
    assert!(
        scrolled_to_at_size(&ctx, &mut app, hint, REFLOW_SCROLL_X, REFLOW)?,
        "the plot load hint should be visible at 320 points"
    );
    let out = settled_at(&ctx, &mut app, REFLOW);
    let spills = spilled_text(&out, REFLOW.x);
    assert!(
        spills.is_empty(),
        "the load hint should wrap inside 320 points: {spills:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}
