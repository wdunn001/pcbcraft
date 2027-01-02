//! Plot viewer layout at reflow, medium and wide widths (issues #1363, #1545, #2062).

use super::super::*;
use super::support::{frame, frame_at, paints_text, replay_frame, scrolled_to_at_size};

const REFLOW: egui::Vec2 = egui::Vec2::new(320.0, 640.0);
/// Narrow width with extra height: stacked layout used to grow the canvas with the window.
const NARROW_TALL: egui::Vec2 = egui::Vec2::new(320.0, 1200.0);
const REFLOW_SCROLL_X: f32 = REFLOW.x / 2.0;
/// Half of the 28 point side margin of the page (see `App::page_margins`).
const PAGE_MARGIN_MIDDLE: f32 = 14.0;
/// Stacked layout caps the canvas at this height (see `plot_viewer.rs`).
const STACKED_CANVAS_MAX_HEIGHT: f32 = 280.0;
/// Apertures should sit just below the canvas, not far down the scroll area.
const APERTURES_BELOW_CANVAS_TOL: f32 = 48.0;
const WIDE: egui::Vec2 = egui::Vec2::new(1280.0, 800.0);
/// A full desktop monitor: the centre between the asides is wider than the readable text column.
const LARGE: egui::Vec2 = egui::Vec2::new(1920.0, 1080.0);
/// Tall enough that the headings of every column are on screen without scrolling.
const MEDIUM: egui::Vec2 = egui::Vec2::new(680.0, 1200.0);
const LOAD_ROW_Y_TOL: f32 = 5.0;
const COLUMN_HEADING_Y_TOL: f32 = 8.0;
/// Headings in one column share a left edge, give or take rounding.
const COLUMN_LEFT_TOL: f32 = 1.0;
/// Side-by-side layout capped the canvas at this width before issue #1545.
const OLD_CANVAS_MAX_WIDTH: f32 = 560.0;
/// Side-by-side layout used a fixed canvas height before issue #1545.
const OLD_CANVAS_HEIGHT: f32 = 180.0;
const APERTURE_COLUMN_MIN: f32 = 120.0;
/// Below this plot panel width the loaded viewer stacks vertically (`plot_viewer.rs`).
const LOADED_STACK_BELOW: f32 = 520.0;
/// Side-by-side layout stories target a plot panel only a few points wider than the stack breakpoint.
const LOADED_STACK_UPPER: f32 = LOADED_STACK_BELOW + 10.0;
/// Window size that keeps the plot panel between [`LOADED_STACK_BELOW`] and [`LOADED_STACK_UPPER`].
/// The side docks are hidden at this width and the page margins take 28 points on each side.
const JUST_ABOVE_STACK: egui::Vec2 = egui::Vec2::new(580.0, 1000.0);
/// The canvas never went below this width before issue #2062, even when the apertures column
/// needed the space.
const OLD_CANVAS_FLOOR: f32 = 180.0;
/// Minimum aperture column width in the side-by-side layout (`plot_viewer.rs`).
const APERTURE_LIST_MIN: f32 = 130.0;
/// Narrow reserved-column layout kept the canvas below this width at 1280 points (issue #1545).
const REGRESSION_CANVAS_MAX: f32 = 320.0;
/// Short enough that the Manufacture centre scrolls with a loaded plot package.
const SCROLL_TEST: egui::Vec2 = egui::Vec2::new(900.0, 420.0);
const SCROLL_MARKER_Y_TOL: f32 = 0.5;
const SCROLL_SETTLE_STABLE_FRAMES: usize = 4;
const SCROLL_SETTLE_MAX_FRAMES: usize = 120;
const ZOOM_CHANGE_TOL: f32 = 0.01;
/// Height at which the pointer turns the wheel beside the canvas.
const SCROLL_LANE_Y: f32 = 240.0;
/// Canvas height that must be on screen before the pointer goes to it.
const CANVAS_VISIBLE_MIN: f32 = 40.0;
const CANVAS_REVEAL_MAX_STEPS: usize = 80;

/// Gerber without layer metadata so the viewer shows the filename guess hint.
const GUESS_HINT_GERBER: &str =
    "%FSLAX24Y24*%\n%MOMM*%\n%ADD10C,0.2*%\nG01*\nD10*\nX100000Y100000D03*\nM02*\n";
/// Layer filename long enough to fill the layer list column up to its 180-point cap
/// (`plot_viewer.rs`). It has no underscores or dashes, where the label would wrap early and leave
/// the column narrower.
const BREAKPOINT_LAYER_FILE: &str = "toplayerforthecontrollerboardrevisionthreeprototype.gbr";

/// Two flashes far apart so fit zoom stays inside the wheel clamp (0.5-120).
const WHEEL_SCROLL_GERBER: &str = concat!(
    "%FSLAX24Y24*%\n",
    "%MOMM*%\n",
    "%ADD10C,0.2*%\n",
    "G01*\n",
    "D10*\n",
    "X000000Y000000D03*\n",
    "X100000Y100000D03*\n",
    "M02*\n",
);

fn fresh_plot_tab() -> (egui::Context, App) {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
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

fn heading_clip(output: &egui::FullOutput, exact: &str) -> Option<egui::Rect> {
    output.shapes.iter().find_map(|shape| {
        let egui::Shape::Text(t) = &shape.shape else {
            return None;
        };
        (t.galley.text() == exact && shape.clip_rect.contains(t.pos)).then_some(shape.clip_rect)
    })
}

fn text_pos(output: &egui::FullOutput, exact: &str) -> Option<egui::Pos2> {
    output.shapes.iter().find_map(|shape| {
        let egui::Shape::Text(t) = &shape.shape else {
            return None;
        };
        (t.galley.text() == exact && shape.clip_rect.contains(t.pos)).then_some(t.pos)
    })
}

fn text_top(output: &egui::FullOutput, exact: &str) -> Option<f32> {
    text_pos(output, exact).map(|pos| pos.y)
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

fn widget_rect(ctx: &egui::Context, id: egui::Id) -> Option<egui::Rect> {
    ctx.read_response(id)
        .and_then(|response| response.rect.is_finite().then_some(response.rect))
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

fn write_breakpoint_plot(dir: &std::path::Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(BREAKPOINT_LAYER_FILE), GUESS_HINT_GERBER).map_err(|e| e.to_string())
}

fn write_wheel_scroll_plot(dir: &std::path::Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("layer.gbr"), WHEEL_SCROLL_GERBER).map_err(|e| e.to_string())
}

/// Top edge of the plot canvas after the last frame. It moves with the page, also while the
/// canvas is scrolled out of view.
fn plot_scroll_marker(app: &App) -> Result<f32, String> {
    app.plot_viewer
        .test_canvas_rect()
        .map(|rect| rect.min.y)
        .ok_or_else(|| "the plot canvas should have a place on the page".to_string())
}

/// Scroll the page down until a usable part of the plot canvas is on screen, and return that part.
fn scroll_canvas_into_view(
    ctx: &egui::Context,
    app: &mut App,
    lane_x: f32,
) -> Result<egui::Rect, String> {
    let canvas_id = egui::Id::new(("manufacture", "plot-canvas"));
    for _ in 0..CANVAS_REVEAL_MAX_STEPS {
        // `interact_rect` is the canvas cut to the visible part of the page.
        if let Some(visible) = ctx.read_response(canvas_id).map(|r| r.interact_rect)
            && visible.height() >= CANVAS_VISIBLE_MIN
        {
            return Ok(visible);
        }
        wheel_at(
            ctx,
            app,
            SCROLL_TEST,
            egui::pos2(lane_x, SCROLL_LANE_Y),
            -CANVAS_VISIBLE_MIN,
        );
        wait_plot_scroll_settled(ctx, app)?;
    }
    Err("scrolling the Manufacture page should bring the plot canvas on screen".to_string())
}

fn wheel_at(
    ctx: &egui::Context,
    app: &mut App,
    size: egui::Vec2,
    at: egui::Pos2,
    delta_y: f32,
) -> egui::FullOutput {
    frame_at(
        ctx,
        app,
        size,
        vec![
            egui::Event::PointerMoved(at),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, delta_y),
                phase: egui::TouchPhase::Move,
                modifiers: egui::Modifiers::NONE,
            },
        ],
        egui::Modifiers::NONE,
    )
}

fn settled_wheel_plot_scroll_test(ctx: &egui::Context, app: &mut App) -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    write_wheel_scroll_plot(dir.path())?;
    load_plot_folder(ctx, app, dir.path())?;
    for _ in 0..2 {
        settled_at(ctx, app, SCROLL_TEST);
    }
    Ok(())
}

/// Empty frames until the Manufacture scroll marker stops moving (egui smooth scroll).
fn wait_plot_scroll_settled(ctx: &egui::Context, app: &mut App) -> Result<f32, String> {
    let mut stable = 0_usize;
    settled_at(ctx, app, SCROLL_TEST);
    let mut last = plot_scroll_marker(app)?;
    for _ in 0..SCROLL_SETTLE_MAX_FRAMES {
        frame_at(ctx, app, SCROLL_TEST, vec![], egui::Modifiers::NONE);
        let next = plot_scroll_marker(app)?;
        if (next - last).abs() <= SCROLL_MARKER_Y_TOL {
            stable += 1;
            if stable >= SCROLL_SETTLE_STABLE_FRAMES {
                return Ok(next);
            }
        } else {
            stable = 0;
            last = next;
        }
    }
    Err("the plot viewer page scroll should settle after wheel input".to_string())
}

fn scroll_page_outside_canvas(
    ctx: &egui::Context,
    app: &mut App,
    lane_x: f32,
    steps: usize,
) -> Result<f32, String> {
    settled_at(ctx, app, SCROLL_TEST);
    let mut marker = plot_scroll_marker(app)?;
    for _ in 0..steps {
        wheel_at(
            ctx,
            app,
            SCROLL_TEST,
            egui::pos2(lane_x, SCROLL_LANE_Y),
            -80.0,
        );
        let next = plot_scroll_marker(app)?;
        if (next - marker).abs() > SCROLL_MARKER_Y_TOL {
            return wait_plot_scroll_settled(ctx, app);
        }
        marker = next;
    }
    Err("wheel outside the plot canvas should scroll the Manufacture page".to_string())
}

/// A plot folder without layer metadata for stories that load from disk.
///
/// The returned guard owns the directory and deletes it on drop, including when
/// a story returns an error or fails an assertion.
fn hint_plot_tempdir() -> Result<tempfile::TempDir, String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    write_hint_plot(dir.path())?;
    Ok(dir)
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
    let dir = hint_plot_tempdir()?;
    load_plot_folder(&ctx, &mut app, dir.path())?;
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
    // The stacked canvas is as wide as the page content and keeps the wheel for zoom, so the
    // page scrolls past it with the pointer in the margin beside it.
    let canvas = app
        .plot_viewer
        .test_canvas_rect()
        .ok_or("the plot canvas should have a place on the page at 320 points")?;
    let margin_x = canvas.min.x - PAGE_MARGIN_MIDDLE;
    assert!(
        scrolled_to_at_size(&ctx, &mut app, "Layers", margin_x, REFLOW)?,
        "the layer list heading should be visible at 320 points"
    );
    assert!(
        scrolled_to_at_size(&ctx, &mut app, "Apertures", margin_x, REFLOW)?,
        "the apertures heading should be visible at 320 points"
    );
    assert!(
        scrolled_to_at_size(&ctx, &mut app, "Drill tools", margin_x, REFLOW)?,
        "the drill tools heading should be visible at 320 points"
    );
    Ok(())
}

/// A newcomer reads the apertures beside the plot at a medium window width.
#[test]
fn a_newcomer_reads_the_apertures_beside_the_plot_at_a_medium_width() -> Result<(), String> {
    let (ctx, mut app) = fresh_plot_tab();
    let dir = hint_plot_tempdir()?;
    load_plot_folder(&ctx, &mut app, dir.path())?;
    let out = settled_at(&ctx, &mut app, MEDIUM);
    let layers_y = text_top(&out, "Layers")
        .ok_or("the layer list heading should be visible at a medium width")?;
    let apertures = text_pos(&out, "Apertures")
        .ok_or("the apertures heading should be visible at a medium width")?;
    let drill_tools = text_pos(&out, "Drill tools")
        .ok_or("the drill tools heading should be visible at a medium width")?;
    assert!(
        (layers_y - apertures.y).abs() < COLUMN_HEADING_Y_TOL,
        "Layers and Apertures should sit on one row at a medium width: Layers at {layers_y}, Apertures at {}",
        apertures.y
    );
    assert!(
        drill_tools.y > apertures.y + COLUMN_HEADING_Y_TOL
            && (drill_tools.x - apertures.x).abs() <= COLUMN_LEFT_TOL,
        "Drill tools should sit below Apertures in the same column: Apertures at {apertures:?}, Drill tools at {drill_tools:?}"
    );
    let clip = heading_clip(&out, "Apertures")
        .ok_or("the apertures heading should sit inside the plot panel clip at a medium width")?;
    let panel = widget_rect(&ctx, egui::Id::new(("manufacture", "plot-panel")))
        .ok_or("the loaded plot panel should register a layout rect at a medium width")?;
    let canvas = widget_rect(&ctx, egui::Id::new(("manufacture", "plot-canvas")))
        .ok_or("the plot canvas should register a layout rect at a medium width")?;
    let column = widget_rect(
        &ctx,
        egui::Id::new(("manufacture", "plot-apertures-column")),
    )
    .ok_or("the apertures column should register a layout rect at a medium width")?;
    assert!(
        column.min.x >= canvas.max.x - 1.0,
        "the apertures column should start beside the canvas, not under it: canvas right {}, column left {}",
        canvas.max.x,
        column.min.x
    );
    assert!(
        column.max.x <= panel.max.x.min(clip.max.x) + 1.0,
        "the apertures column should stay inside the plot panel: column right {}, panel content right {}, visible right {}",
        column.max.x,
        panel.max.x,
        clip.max.x
    );
    assert!(
        column.width() >= APERTURE_COLUMN_MIN,
        "the apertures column should stay wide enough to read: width {}",
        column.width()
    );
    Ok(())
}

/// A newcomer keeps a readable apertures column just above the stack breakpoint.
#[test]
fn a_newcomer_keeps_the_apertures_column_wide_just_above_the_stack_breakpoint() -> Result<(), String>
{
    let (ctx, mut app) = fresh_plot_tab();
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    replay_frame(
        &ctx,
        &mut app,
        JUST_ABOVE_STACK.x,
        JUST_ABOVE_STACK.y,
        |_| {},
    );
    write_breakpoint_plot(dir.path())?;
    load_plot_folder(&ctx, &mut app, dir.path())?;
    let out = settled_at(&ctx, &mut app, JUST_ABOVE_STACK);
    let layers_y = text_top(&out, "Layers")
        .ok_or("the layer list heading should be visible just above the stack breakpoint")?;
    let apertures_y = text_top(&out, "Apertures")
        .ok_or("the apertures heading should be visible just above the stack breakpoint")?;
    assert!(
        (layers_y - apertures_y).abs() < COLUMN_HEADING_Y_TOL,
        "Layers and Apertures should stay side by side just above the stack breakpoint: Layers at {layers_y}, Apertures at {apertures_y}"
    );
    let panel = widget_rect(&ctx, egui::Id::new(("manufacture", "plot-panel"))).ok_or(
        "the loaded plot panel should register a layout rect just above the stack breakpoint",
    )?;
    assert!(
        panel.width() >= LOADED_STACK_BELOW,
        "the plot panel should sit in side-by-side layout: width {}",
        panel.width()
    );
    assert!(
        panel.width() <= LOADED_STACK_UPPER,
        "this story should stay within ten points above the stack breakpoint, not a medium window: width {}",
        panel.width()
    );
    let clip = heading_clip(&out, "Apertures").ok_or(
        "the apertures heading should sit inside the plot panel clip just above the stack breakpoint",
    )?;
    let canvas = widget_rect(&ctx, egui::Id::new(("manufacture", "plot-canvas")))
        .ok_or("the plot canvas should register a layout rect just above the stack breakpoint")?;
    let column = widget_rect(
        &ctx,
        egui::Id::new(("manufacture", "plot-apertures-column")),
    )
    .ok_or("the apertures column should register a layout rect just above the stack breakpoint")?;
    assert!(
        canvas.width() < OLD_CANVAS_FLOOR,
        "the canvas should give way to the apertures column beside a full layers column: canvas width {}",
        canvas.width()
    );
    assert!(
        column.min.x >= canvas.max.x - 1.0,
        "the apertures column should stay beside the canvas: canvas right {}, column left {}",
        canvas.max.x,
        column.min.x
    );
    assert!(
        column.max.x <= panel.max.x.min(clip.max.x) + 1.0,
        "the apertures column should stay inside the plot panel: column right {}, panel content right {}, visible right {}",
        column.max.x,
        panel.max.x,
        clip.max.x
    );
    assert!(
        column.width() >= APERTURE_LIST_MIN,
        "the apertures column should keep its reserved width: width {}",
        column.width()
    );
    Ok(())
}

/// A newcomer at a narrow, tall window keeps the apertures heading near the plot canvas.
#[test]
fn narrow_tall_window_places_apertures_heading_for_layout_test() -> Result<(), String> {
    let (ctx, mut app) = fresh_plot_tab();
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    write_hint_plot(dir.path())?;
    load_plot_folder(&ctx, &mut app, dir.path())?;
    let out = settled_at(&ctx, &mut app, NARROW_TALL);
    let canvas = widget_rect(&ctx, egui::Id::new(("manufacture", "plot-canvas")))
        .ok_or("the stacked plot canvas should register a layout rect at a narrow, tall window")?;
    let apertures_y = text_top(&out, "Apertures")
        .ok_or("the apertures heading should be on screen at a narrow, tall window")?;
    assert!(
        canvas.height() >= OLD_CANVAS_HEIGHT,
        "the stacked canvas should respect the 180 point minimum: height {}",
        canvas.height()
    );
    assert!(
        canvas.height() <= STACKED_CANVAS_MAX_HEIGHT + 1.0,
        "the stacked canvas should not grow past its cap on a tall window: height {}",
        canvas.height()
    );
    assert!(
        apertures_y <= canvas.max.y + APERTURES_BELOW_CANVAS_TOL,
        "the apertures heading should sit just below the canvas, not far down the page: canvas bottom {:.0}, apertures at {apertures_y:.0}",
        canvas.max.y
    );
    Ok(())
}

/// A newcomer sees a larger plot canvas on a large window.
#[test]
fn a_newcomer_sees_a_larger_plot_on_a_large_window() -> Result<(), String> {
    let wide = loaded_canvas_at(WIDE)?;
    assert!(
        wide.width() > REGRESSION_CANVAS_MAX,
        "the plot canvas should use the width left after the layers column on a wide window: width {}",
        wide.width()
    );
    assert!(
        wide.height() > OLD_CANVAS_HEIGHT,
        "the plot canvas should grow taller than the old fixed height on a wide window: height {}",
        wide.height()
    );
    let large = loaded_canvas_at(LARGE)?;
    assert!(
        large.width() > OLD_CANVAS_MAX_WIDTH,
        "the plot canvas should grow past the old width cap on a large window: width {}",
        large.width()
    );
    assert!(
        large.height() > wide.height(),
        "the plot canvas should be taller on a large window than on a wide one: large {}, wide {}",
        large.height(),
        wide.height()
    );
    Ok(())
}

/// The plot canvas rect after a fresh app opens at `size` and loads a plot folder.
fn loaded_canvas_at(size: egui::Vec2) -> Result<egui::Rect, String> {
    let (ctx, mut app) = fresh_plot_tab();
    let dir = hint_plot_tempdir()?;
    // Open at the size under test first: the asides remember the width of the window they first
    // showed in, and loading runs in a window of another size that would leave them wrong for
    // this one. `replay_frame` keeps this size for the font pass too; `frame_at` does not.
    replay_frame(&ctx, &mut app, size.x, size.y, |_| {});
    load_plot_folder(&ctx, &mut app, dir.path())?;
    settled_at(&ctx, &mut app, size);
    widget_rect(&ctx, egui::Id::new(("manufacture", "plot-canvas"))).ok_or_else(|| {
        format!(
            "a loaded plot viewer should register the plot canvas rect at {} by {} points",
            size.x, size.y
        )
    })
}

fn scroll_manufacture_page(
    ctx: &egui::Context,
    app: &mut App,
    size: egui::Vec2,
    direction: f32,
    steps: usize,
) {
    let x = size.x / 2.0;
    let lanes = [(x, size.y * 0.35), (x, size.y * 0.5), (x, size.y * 0.65)];
    for step in 0..steps {
        let (lane_x, lane_y) = lanes[step % lanes.len()];
        let wheel = egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, direction),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
        };
        frame_at(
            ctx,
            app,
            size,
            vec![egui::Event::PointerMoved(egui::pos2(lane_x, lane_y)), wheel],
            egui::Modifiers::NONE,
        );
    }
}

/// A newcomer scrolling the plot page sees a stable canvas height and a scroll end.
#[test]
fn a_newcomer_keeps_plot_canvas_height_stable_when_scrolling_the_page() -> Result<(), String> {
    let (ctx, mut app) = fresh_plot_tab();
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    write_hint_plot(dir.path())?;
    replay_frame(&ctx, &mut app, WIDE.x, WIDE.y, |_| {});
    load_plot_folder(&ctx, &mut app, dir.path())?;
    settled_at(&ctx, &mut app, WIDE);
    let canvas_id = egui::Id::new(("manufacture", "plot-canvas"));
    let height_at_start = widget_rect(&ctx, canvas_id)
        .ok_or("a loaded plot viewer should register the plot canvas rect on a large window")?
        .height();
    scroll_manufacture_page(&ctx, &mut app, WIDE, -60.0, 280);
    let height_after_scroll = widget_rect(&ctx, canvas_id)
        .ok_or("the plot canvas should keep a layout rect while the page scrolls")?
        .height();
    scroll_manufacture_page(&ctx, &mut app, WIDE, -60.0, 80);
    let height_at_end = widget_rect(&ctx, canvas_id)
        .ok_or("the plot canvas should keep a layout rect after more scrolling")?
        .height();
    assert!(
        (height_at_start - height_after_scroll).abs() < 0.5,
        "page scroll should not change the plot canvas height: before {}, after {}",
        height_at_start,
        height_after_scroll
    );
    assert!(
        (height_after_scroll - height_at_end).abs() < 0.5,
        "extra page scroll at the end should not grow the plot canvas: mid {}, end {}",
        height_after_scroll,
        height_at_end
    );
    Ok(())
}

/// A newcomer sees the load hint wrap instead of spilling at 320 points.
#[test]
fn a_newcomer_sees_the_plot_load_hint_wrap_at_three_hundred_twenty_points() -> Result<(), String> {
    let (ctx, mut app) = fresh_plot_tab();
    let dir = hint_plot_tempdir()?;
    load_plot_folder(&ctx, &mut app, dir.path())?;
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
    Ok(())
}

/// Wheel over the plot canvas changes zoom without shifting Manufacture page scroll.
#[test]
fn wheel_over_plot_canvas_zooms_without_scrolling_page() -> Result<(), String> {
    let (ctx, mut app) = fresh_plot_tab();
    settled_wheel_plot_scroll_test(&ctx, &mut app)?;
    let canvas = app
        .plot_viewer
        .test_canvas_rect()
        .ok_or_else(|| "the plot canvas should have a size".to_string())?;
    let outside_x = (canvas.min.x - 24.0).max(80.0);
    scroll_page_outside_canvas(&ctx, &mut app, outside_x, 80)?;
    // The canvas starts below the visible page in this short window, so its centre may be off
    // screen; the pointer has to go to the part that shows.
    let visible = scroll_canvas_into_view(&ctx, &mut app, outside_x)?;
    let marker = wait_plot_scroll_settled(&ctx, &mut app)?;
    let zoom_before = app.plot_viewer.test_camera_zoom();
    wheel_at(&ctx, &mut app, SCROLL_TEST, visible.center(), 72.0);
    let zoom_after = app.plot_viewer.test_camera_zoom();
    assert!(
        zoom_after > zoom_before + ZOOM_CHANGE_TOL,
        "the wheel over the canvas should zoom in: {zoom_before} to {zoom_after} with the pointer in {visible:?}"
    );
    let marker_after = wait_plot_scroll_settled(&ctx, &mut app)?;
    assert!(
        (marker_after - marker).abs() <= SCROLL_MARKER_Y_TOL,
        "wheel zoom should not move the page: canvas top at {marker}, then {marker_after}"
    );
    Ok(())
}

/// Wheel outside the plot canvas still scrolls the Manufacture page.
#[test]
fn wheel_outside_plot_canvas_scrolls_page() -> Result<(), String> {
    let (ctx, mut app) = fresh_plot_tab();
    settled_wheel_plot_scroll_test(&ctx, &mut app)?;
    let canvas = app
        .plot_viewer
        .test_canvas_rect()
        .ok_or_else(|| "the plot canvas should have a size".to_string())?;
    let outside_x = (canvas.min.x - 24.0).max(80.0);
    settled_at(&ctx, &mut app, SCROLL_TEST);
    let before = plot_scroll_marker(&app)?;
    let after = scroll_page_outside_canvas(&ctx, &mut app, outside_x, 80)?;
    assert!(
        (after - before).abs() > SCROLL_MARKER_Y_TOL,
        "wheel outside the canvas should scroll the page: canvas top at {before}, then {after}"
    );
    Ok(())
}

fn wheel_scroll_plot_loaded_at(
    ctx: &egui::Context,
    app: &mut App,
    size: egui::Vec2,
) -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    write_wheel_scroll_plot(dir.path())?;
    load_plot_folder(ctx, app, dir.path())?;
    settled_at(ctx, app, size);
    Ok(())
}

fn plot_canvas_middle_drag_at(
    ctx: &egui::Context,
    app: &mut App,
    size: egui::Vec2,
    from: egui::Pos2,
    to: egui::Pos2,
) {
    frame_at(
        ctx,
        app,
        size,
        vec![egui::Event::PointerMoved(from)],
        egui::Modifiers::NONE,
    );
    frame_at(
        ctx,
        app,
        size,
        vec![egui::Event::PointerButton {
            pos: from,
            button: egui::PointerButton::Middle,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }],
        egui::Modifiers::NONE,
    );
    for step in [
        from,
        egui::pos2((from.x + to.x) / 2.0, (from.y + to.y) / 2.0),
        to,
    ] {
        frame_at(
            ctx,
            app,
            size,
            vec![egui::Event::PointerMoved(step)],
            egui::Modifiers::NONE,
        );
    }
    frame_at(
        ctx,
        app,
        size,
        vec![egui::Event::PointerButton {
            pos: to,
            button: egui::PointerButton::Middle,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
        egui::Modifiers::NONE,
    );
}

/// A newcomer still sees a fitted board when the plot canvas grows with the window.
#[test]
fn a_fitted_board_refits_when_canvas_size_changes() -> Result<(), String> {
    let (ctx, mut app) = fresh_plot_tab();
    wheel_scroll_plot_loaded_at(&ctx, &mut app, WIDE)?;
    let canvas_before = widget_rect(&ctx, egui::Id::new(("manufacture", "plot-canvas")))
        .ok_or("the plot canvas should register a rect on a wide window")?;
    let zoom_before = app.plot_viewer.test_camera_zoom();
    settled_at(&ctx, &mut app, LARGE);
    let canvas_after = widget_rect(&ctx, egui::Id::new(("manufacture", "plot-canvas")))
        .ok_or("the plot canvas should register a rect on a large window")?;
    let zoom_after = app.plot_viewer.test_camera_zoom();
    assert!(
        canvas_after.width() > canvas_before.width() + 1.0
            && canvas_after.height() > canvas_before.height() + 1.0,
        "this story should grow the canvas: before {:?}, after {:?}",
        canvas_before,
        canvas_after
    );
    assert!(
        zoom_after > zoom_before + ZOOM_CHANGE_TOL,
        "a fitted board should gain zoom when the canvas grows: {zoom_before} to {zoom_after}"
    );
    let scale = (canvas_after.width() / canvas_before.width())
        .min(canvas_after.height() / canvas_before.height());
    let expected = zoom_before * scale;
    assert!(
        (zoom_after - expected).abs() < 0.5,
        "fit zoom should track the smaller canvas dimension: expected about {expected}, got {zoom_after}"
    );
    Ok(())
}

/// A newcomer who panned the plot canvas keeps the same centre when the window resizes.
#[test]
fn a_panned_or_zoomed_view_is_not_reset_on_resize() -> Result<(), String> {
    let (ctx, mut app) = fresh_plot_tab();
    wheel_scroll_plot_loaded_at(&ctx, &mut app, WIDE)?;
    let canvas = widget_rect(&ctx, egui::Id::new(("manufacture", "plot-canvas")))
        .ok_or("the plot canvas should register a rect before panning")?;
    let from = canvas.center();
    let to = egui::pos2(from.x + 48.0, from.y + 32.0);
    plot_canvas_middle_drag_at(&ctx, &mut app, WIDE, from, to);
    let center_before = app.plot_viewer.test_camera_center();
    let zoom_before = app.plot_viewer.test_camera_zoom();
    settled_at(&ctx, &mut app, LARGE);
    let center_after = app.plot_viewer.test_camera_center();
    let zoom_after = app.plot_viewer.test_camera_zoom();
    assert!(
        (center_after.x - center_before.x).abs() < 0.01
            && (center_after.y - center_before.y).abs() < 0.01,
        "resize should not move the board centre after a pan: before {center_before:?}, after {center_after:?}"
    );
    assert!(
        (zoom_after - zoom_before).abs() < ZOOM_CHANGE_TOL,
        "resize should not change zoom after a pan: {zoom_before} to {zoom_after}"
    );

    let (ctx, mut app) = fresh_plot_tab();
    wheel_scroll_plot_loaded_at(&ctx, &mut app, WIDE)?;
    let canvas = widget_rect(&ctx, egui::Id::new(("manufacture", "plot-canvas")))
        .ok_or("the plot canvas should register a rect before wheel zoom")?;
    for _ in 0..8 {
        wheel_at(&ctx, &mut app, WIDE, canvas.center(), 64.0);
    }
    let zoom_wheel = app.plot_viewer.test_camera_zoom();
    let center_wheel = app.plot_viewer.test_camera_center();
    settled_at(&ctx, &mut app, LARGE);
    assert!(
        (app.plot_viewer.test_camera_center().x - center_wheel.x).abs() < 0.01
            && (app.plot_viewer.test_camera_center().y - center_wheel.y).abs() < 0.01,
        "resize should not move the board centre after wheel zoom"
    );
    assert!(
        (app.plot_viewer.test_camera_zoom() - zoom_wheel).abs() < ZOOM_CHANGE_TOL,
        "resize should not change zoom after wheel zoom: {zoom_wheel} to {}",
        app.plot_viewer.test_camera_zoom()
    );
    Ok(())
}

/// Fit view reframes the board, then resize refits to the new canvas.
#[test]
fn fit_view_still_fits_board_to_current_canvas() -> Result<(), String> {
    let (ctx, mut app) = fresh_plot_tab();
    wheel_scroll_plot_loaded_at(&ctx, &mut app, WIDE)?;
    let canvas = widget_rect(&ctx, egui::Id::new(("manufacture", "plot-canvas")))
        .ok_or("the plot canvas should register a rect before zooming")?;
    for _ in 0..6 {
        wheel_at(&ctx, &mut app, WIDE, canvas.center(), 72.0);
    }
    authoring::tests::tap(&ctx, &mut app, "Fit view")?;
    settled_at(&ctx, &mut app, WIDE);
    let zoom_fitted_wide = app.plot_viewer.test_camera_zoom();
    settled_at(&ctx, &mut app, LARGE);
    let zoom_after_resize = app.plot_viewer.test_camera_zoom();
    assert!(
        zoom_after_resize > zoom_fitted_wide + ZOOM_CHANGE_TOL,
        "Fit view should allow a later resize to refit: {zoom_fitted_wide} to {zoom_after_resize}"
    );
    Ok(())
}

/// Loading a package and growing the window updates plot zoom for the new canvas.
#[test]
fn loading_a_package_and_resizing_window_updates_zoom_for_new_canvas() -> Result<(), String> {
    let (ctx, mut app) = fresh_plot_tab();
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    write_wheel_scroll_plot(dir.path())?;
    load_plot_folder(&ctx, &mut app, dir.path())?;
    settled_at(&ctx, &mut app, WIDE);
    let zoom_at_wide = app.plot_viewer.test_camera_zoom();
    settled_at(&ctx, &mut app, LARGE);
    let zoom_at_large = app.plot_viewer.test_camera_zoom();
    assert!(
        zoom_at_large > zoom_at_wide + ZOOM_CHANGE_TOL,
        "zoom after resize should follow the larger canvas: wide {zoom_at_wide}, large {zoom_at_large}"
    );
    Ok(())
}
