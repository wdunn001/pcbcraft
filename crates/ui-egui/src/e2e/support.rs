//! Helpers shared by every headless UI story and by the unit tests in `lib.rs`.

use super::super::*;
use pcbcraft_library::open_library::{FetchError, Fetcher};
use std::collections::BTreeMap;

/// Answers the open library from the recordings kept beside the library
/// crate's own tests, so a story can search real part names with no network.
///
/// Contract: crates/library/src/open_library.rs
pub(crate) struct RecordedLibrary {
    index: BTreeMap<String, String>,
}

impl RecordedLibrary {
    fn folder() -> std::path::PathBuf {
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../library/tests/fixtures/open_library")
    }

    /// Load the recorded index of URLs and answer files.
    pub(crate) fn load() -> Result<Self, String> {
        let text = std::fs::read_to_string(Self::folder().join("index.json"))
            .map_err(|e| e.to_string())?;
        let index = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        Ok(Self { index })
    }
}

/// Contract: crates/library/src/open_library.rs
impl Fetcher for RecordedLibrary {
    fn get(&self, url: &str) -> Result<Vec<u8>, FetchError> {
        let file = self
            .index
            .get(url)
            .ok_or_else(|| FetchError::Failed(format!("not recorded: {url}")))?;
        std::fs::read(Self::folder().join(file)).map_err(|e| FetchError::Failed(e.to_string()))
    }
}

/// Switch the open library on over the recordings and keep its files in a
/// folder of its own, as pressing "Turn on Open library" does with a live
/// connection.
pub(crate) fn use_recorded_library(app: &mut App, name: &str) -> Result<(), String> {
    let dir = std::env::temp_dir().join(format!("pcbcraft-open-{}-{name}", std::process::id()));
    app.use_open_source(Box::new(RecordedLibrary::load()?), Some(dir));
    Ok(())
}

/// How long a story gives the library worker thread to answer before it
/// gives up. A loaded runner can starve that thread for minutes, so the limit is three minutes.
pub(crate) const WORKER_ANSWER_LIMIT: std::time::Duration = std::time::Duration::from_secs(180);

fn worker_answer_limit() -> std::time::Duration {
    WORKER_ANSWER_LIMIT_OVERRIDE.with(|o| o.get().unwrap_or(WORKER_ANSWER_LIMIT))
}

/// Runs `run` with a shorter library-worker wait so audit tests can time out without waiting minutes.
pub(crate) fn with_worker_answer_limit<R>(
    limit: std::time::Duration,
    run: impl FnOnce() -> R,
) -> R {
    WORKER_ANSWER_LIMIT_OVERRIDE.with(|o| {
        o.set(Some(limit));
        let out = run();
        o.set(None);
        out
    })
}

/// Draw frames until `done` holds or the answer limit passes. Returns whether
/// `done` held.
///
/// The library browser answers on a worker thread, so a story that acts and
/// then looks at the next frame races that thread whenever the machine is
/// busy. This waits for the app state itself instead of counting frames. The
/// limit is a clock deadline, so slow frames do not stretch it.
///
/// # Rules
/// - Draws at least one frame before it first asks `done`.
/// - Never sleeps; each try is another frame.
///
/// # Dependencies
/// - crates/ui-egui/src/e2e/support.rs (frame, the one frame driver)
/// - crates/clock/src/lib.rs (instant_now, the deadline clock)
///
/// # Do not
/// - Use it to hide a result that never arrives; the caller still asserts.
pub(crate) fn waits_until(
    ctx: &egui::Context,
    app: &mut App,
    mut done: impl FnMut(&mut App) -> bool,
) -> bool {
    let started = pcbcraft_clock::instant_now();
    loop {
        frame(ctx, app, vec![], egui::Modifiers::NONE);
        if done(app) {
            return true;
        }
        if started.elapsed() > worker_answer_limit() {
            return false;
        }
    }
}

/// Draw frames until `needle` is on screen, giving a worker thread up to
/// a minute to answer.
pub(crate) fn waits_for_text(
    ctx: &egui::Context,
    app: &mut App,
    needle: &str,
) -> Result<bool, String> {
    let started = pcbcraft_clock::instant_now();
    loop {
        if paints_text(ctx, app, needle)? {
            return Ok(true);
        }
        if started.elapsed() > WORKER_ANSWER_LIMIT {
            return Ok(false);
        }
    }
}

/// Draw frames until the control called `id` is painted and switched on, so
/// a story never presses or types into a control the worker has not yet
/// let the page draw. Fails with the control's name after a minute.
pub(crate) fn waits_for_control(
    ctx: &egui::Context,
    app: &mut App,
    id: &str,
) -> Result<(), String> {
    if waits_until(ctx, app, |app| on_screen(ctx, app, id)) {
        Ok(())
    } else {
        Err(format!("{id} never appeared on screen"))
    }
}

/// True when one library card paints both `first` and `second`.
///
/// A card clips its own words to its row, so two texts with the same clip are on the same card
/// and words on the card above or below never count.
/// True when `needle` is painted and fully visible on the library card row that shows `card_label`.
pub(crate) fn library_card_shows_text(
    ctx: &egui::Context,
    app: &mut App,
    card_label: &str,
    needle: &str,
) -> bool {
    for _ in 0..3 {
        let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
        let clips_for = |word: &str| -> Vec<Rect> {
            output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text() == word => Some(shape.clip_rect),
                    _ => None,
                })
                .collect()
        };
        let card_clips = clips_for(card_label);
        for shape in &output.shapes {
            if let egui::Shape::Text(text) = &shape.shape
                && text.galley.text() == needle
                && card_clips.contains(&shape.clip_rect)
            {
                let badge = egui::Rect::from_min_size(text.pos, text.galley.size());
                let center = text.pos + text.galley.size() / 2.0;
                if shape.clip_rect.contains(center) && shape.clip_rect.contains_rect(badge) {
                    return true;
                }
            }
        }
    }
    false
}

/// Top-left of `needle` on the library card row that also paints `card_label` exactly.
/// Bounding box of the first text on `card_label`'s row whose galley starts with `prefix`.
pub(crate) fn library_card_text_rect_starting_with(
    ctx: &egui::Context,
    app: &mut App,
    card_label: &str,
    prefix: &str,
) -> Option<egui::Rect> {
    for _ in 0..3 {
        let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
        let clips_for = |word: &str| -> Vec<Rect> {
            output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text() == word => Some(shape.clip_rect),
                    _ => None,
                })
                .collect()
        };
        let card_clips = clips_for(card_label);
        for shape in &output.shapes {
            if let egui::Shape::Text(text) = &shape.shape
                && card_clips.contains(&shape.clip_rect)
                && text.galley.text().starts_with(prefix)
            {
                return Some(egui::Rect::from_min_size(text.pos, text.galley.size()));
            }
        }
    }
    None
}

pub(crate) fn painted_text_at_on_library_card(
    ctx: &egui::Context,
    app: &mut App,
    card_label: &str,
    needle: &str,
) -> Result<Option<egui::Pos2>, String> {
    for _ in 0..3 {
        let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
        let clips_for = |word: &str| -> Vec<Rect> {
            output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text() == word => Some(shape.clip_rect),
                    _ => None,
                })
                .collect()
        };
        let card_clips = clips_for(card_label);
        for shape in &output.shapes {
            if let egui::Shape::Text(text) = &shape.shape
                && text.galley.text() == needle
                && card_clips.contains(&shape.clip_rect)
            {
                return Ok(Some(text.pos));
            }
        }
    }
    Ok(None)
}

pub(crate) fn one_card_paints(
    ctx: &egui::Context,
    app: &mut App,
    first: &str,
    second: &str,
) -> bool {
    for _ in 0..3 {
        let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
        let rows_with = |needle: &str| -> Vec<Rect> {
            output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text().contains(needle) => {
                        Some(shape.clip_rect)
                    }
                    _ => None,
                })
                .filter(|row| row.is_positive())
                .collect()
        };
        let rows = rows_with(second);
        if rows_with(first).iter().any(|row| rows.contains(row)) {
            return true;
        }
    }
    false
}

/// True when the named words appear anywhere on screen this frame or the
/// next two, so tests can assert what a person actually sees.
pub(crate) fn paints_text(
    ctx: &egui::Context,
    app: &mut App,
    needle: &str,
) -> Result<bool, String> {
    for _ in 0..3 {
        let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
        if output.shapes.iter().any(|shape| {
            if let egui::Shape::Text(text) = &shape.shape {
                return text.galley.text().contains(needle);
            }
            false
        }) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Screen position of the first text shape whose label matches `word`, or
/// None if no such shape appears in three frames. Uses the same shape walk
/// as [`paints_text`] but returns the top-left corner of the matching text.
///
/// Contract: crates/ui-egui/src/e2e/support.rs
pub(crate) fn painted_text_at(
    ctx: &egui::Context,
    app: &mut App,
    word: &str,
) -> Result<Option<egui::Pos2>, String> {
    for _ in 0..3 {
        let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
        for shape in &output.shapes {
            if let egui::Shape::Text(text) = &shape.shape
                && text.galley.text() == word
            {
                return Ok(Some(text.pos));
            }
        }
    }
    Ok(None)
}

/// Board outline in screen points, matching [`board_line_segment_count`].
pub(crate) fn layout_board_rect(app: &App) -> egui::Rect {
    let canvas = app.canvas_rect;
    let corner = |x: f64, y: f64| app.pcb.screen(pcbcraft_geom::Point::new(x, y), canvas);
    egui::Rect::from_two_pos(
        corner(0.0, 0.0),
        corner(app.project.board.width, app.project.board.height),
    )
}

/// True when `needle` is painted as text exactly on the layout board.
pub(crate) fn paints_exact_text_on_board(
    app: &App,
    output: &egui::FullOutput,
    needle: &str,
) -> bool {
    let board = layout_board_rect(app);
    output.shapes.iter().any(|clipped| {
        if let egui::Shape::Text(text) = &clipped.shape {
            text.galley.text() == needle && board.contains(text.pos)
        } else {
            false
        }
    })
}

/// True when `cue` is painted on the colour swatch beside the tree row labelled
/// `row_label` (exact text match).
pub(crate) fn tree_swatch_cue_painted(
    ctx: &egui::Context,
    app: &mut App,
    row_label: &str,
    cue: &str,
) -> Result<bool, String> {
    let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
    let mut label_top: Option<(f32, f32)> = None;
    for shape in &output.shapes {
        if let egui::Shape::Text(text) = &shape.shape
            && text.galley.text() == row_label
        {
            let mid_y = text.pos.y + text.galley.size().y * 0.5;
            label_top = Some((text.pos.x, mid_y));
            break;
        }
    }
    let Some((label_x, mid_y)) = label_top else {
        return Ok(false);
    };
    let swatch = egui::pos2(label_x - 14.0, mid_y);
    let tol = 10.0f32;
    Ok(output.shapes.iter().any(|clipped| {
        if let egui::Shape::Text(text) = &clipped.shape {
            text.galley.text() == cue && (text.pos.x - swatch.x).hypot(text.pos.y - swatch.y) <= tol
        } else {
            false
        }
    }))
}

/// The egui area of an open modal dialog registered with `dialog::show`.
pub(crate) fn dialog_area_rect(ctx: &egui::Context, id: &str) -> Option<egui::Rect> {
    ctx.memory(|m| m.area_rect(egui::Id::new(("pcbcraft-dialog", id))))
}

/// Center of the painted letters of the leftmost on-screen text shape whose label is
/// exactly `word` and whose centre passes `keep`. A link that follows other words in a
/// wrapped row starts indented inside its own galley, so the galley's middle can lie on
/// the link before it.
///
/// Contract: crates/ui-egui/src/e2e/support.rs
pub(crate) fn leftmost_painted_text_center_filtered(
    ctx: &egui::Context,
    app: &mut App,
    word: &str,
    keep: impl Fn(egui::Pos2) -> bool,
) -> Result<Option<egui::Pos2>, String> {
    let mut best: Option<(f32, egui::Pos2)> = None;
    for _ in 0..3 {
        let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
        for shape in &output.shapes {
            if let egui::Shape::Text(text) = &shape.shape
                && text.galley.text() == word
            {
                let ink = text.galley.mesh_bounds.translate(text.pos.to_vec2());
                let center = ink.center();
                if !shape.clip_rect.contains(center) || !keep(center) {
                    continue;
                }
                match best {
                    Some((x, _)) if ink.left() >= x => {}
                    _ => best = Some((ink.left(), center)),
                }
            }
        }
    }
    Ok(best.map(|(_, center)| center))
}

/// Like [`leftmost_painted_text_center_filtered`], but `keep` requires the
/// centre to lie inside `dialog_id`.
pub(crate) fn leftmost_painted_text_center_in_dialog(
    ctx: &egui::Context,
    app: &mut App,
    word: &str,
    dialog_id: &str,
) -> Result<Option<egui::Pos2>, String> {
    for _ in 0..2 {
        frame(ctx, app, vec![], egui::Modifiers::NONE);
    }
    let area = dialog_area_rect(ctx, dialog_id)
        .ok_or_else(|| format!("the {dialog_id} dialog is not open"))?;
    leftmost_painted_text_center_filtered(ctx, app, word, |c| area.contains(c))
}

/// Screen position of the library footprint quality badge when its label is
/// a whole-number error count plus `{errors} to fix` in the catalog.
pub(crate) fn painted_quality_errors_badge_at(
    ctx: &egui::Context,
    app: &mut App,
) -> Result<Option<egui::Pos2>, String> {
    for _ in 0..3 {
        let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
        for shape in &output.shapes {
            if let egui::Shape::Text(text) = &shape.shape {
                let label = text.galley.text();
                if let Some((digits, rest)) = label.split_once(' ')
                    && rest == "to fix"
                    && !digits.is_empty()
                    && digits.chars().all(|c| c.is_ascii_digit())
                {
                    let bounds = shape.shape.visual_bounding_rect();
                    let centre = bounds.center();
                    if shape.clip_rect.contains(centre)
                        && bounds.width() >= 1.0
                        && bounds.height() >= 1.0
                    {
                        // The collections scroll clip is wide; aim at the badge glyphs,
                        // not the clip rect centre.
                        return Ok(Some(centre));
                    }
                }
            }
        }
    }
    Ok(None)
}

/// Make tooltips show on the next frame, for stories that assert hover help.
pub(crate) fn show_tooltips_immediately(ctx: &egui::Context) {
    ctx.all_styles_mut(|style| {
        style.interaction.tooltip_delay = 0.0;
        style.interaction.tooltip_grace_time = 0.0;
        style.interaction.show_tooltips_only_when_still = false;
    });
}

fn output_paints_needle(output: &egui::FullOutput, needle: &str) -> bool {
    output.shapes.iter().any(|shape| {
        if let egui::Shape::Text(text) = &shape.shape {
            text.galley.text().contains(needle)
        } else {
            false
        }
    })
}

/// True when `needle` is painted after the pointer rests on `at` long enough
/// for an immediate tooltip.
pub(crate) fn paints_while_hovering(
    ctx: &egui::Context,
    app: &mut App,
    at: egui::Pos2,
    needle: &str,
) -> Result<bool, String> {
    show_tooltips_immediately(ctx);
    for _ in 0..2 {
        frame(
            ctx,
            app,
            vec![egui::Event::PointerGone],
            egui::Modifiers::NONE,
        );
    }
    for _ in 0..12 {
        let output = frame(
            ctx,
            app,
            vec![egui::Event::PointerMoved(at)],
            egui::Modifiers::NONE,
        );
        if output_paints_needle(&output, needle) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Default width of the left aside (`browser` panel) in the 1440 point test window.
pub(crate) fn left_aside() -> f32 {
    aside::aside_widths(1440.0, false).left_default
}

/// Default width of the right aside in the 1440 point test window.
pub(crate) fn right_aside() -> f32 {
    aside::aside_widths(1440.0, false).right_default
}

/// Scroll the side docks until `needle` appears: the layers tree on the
/// left first, then the Properties column on the right.
pub(crate) fn scrolled_to(
    ctx: &egui::Context,
    app: &mut App,
    needle: &str,
) -> Result<bool, String> {
    if scrolled_to_at(ctx, app, needle, 150.0)? {
        return Ok(true);
    }
    scrolled_to_at(ctx, app, needle, 1170.0)
}

/// Scroll the left aside (Layers tree or Library tab) until `needle` is visible.
pub(crate) fn scrolled_to_left(
    ctx: &egui::Context,
    app: &mut App,
    needle: &str,
) -> Result<bool, String> {
    scrolled_to_at(ctx, app, needle, left_aside() / 2.0)
}

/// Where the gate calls `id` in the library left aside. Several generator cards
/// share the same label, so the lowest match is the open card's button.
fn control_center_in_library_dock(
    ctx: &egui::Context,
    app: &mut App,
    id: &str,
) -> Result<egui::Pos2, String> {
    for _ in 0..3 {
        frame(
            ctx,
            app,
            vec![egui::Event::PointerGone],
            egui::Modifiers::NONE,
        );
    }
    let max_x = left_aside();
    super::audit::controls(ctx, app)
        .into_iter()
        .filter(|c| {
            c.enabled
                && c.rect.height() >= 1.0
                && c.rect.center().x < max_x
                && c.id.as_deref() == Some(id)
        })
        .max_by(|a, b| a.rect.center().y.total_cmp(&b.rect.center().y))
        .map(|c| c.rect.center())
        .ok_or_else(|| format!("{id} is not on screen in the library dock, or is switched off"))
}

/// Scroll the library dock until `button_id` can be tapped.
///
/// Painted card titles can appear in the accessibility walk before the row
/// button is on screen, so this scrolls on the gate id, not on visible text.
pub(crate) fn tap_id_in_left_dock(
    ctx: &egui::Context,
    app: &mut App,
    button_id: &str,
    scroll_label: &str,
) -> Result<(), String> {
    let _tall = TallScope::enter();
    if let Some(pos) = scroll_left_dock_until_on_screen(ctx, app, button_id)? {
        return tap_at(ctx, app, pos);
    }
    Err(format!("{scroll_label} never scrolled into view"))
}

fn scroll_left_dock_until_on_screen(
    ctx: &egui::Context,
    app: &mut App,
    button_id: &str,
) -> Result<Option<egui::Pos2>, String> {
    let x = left_aside() / 2.0;
    let lanes = [(x, 500.0), (x, 300.0), (x, 700.0), (x, 880.0)];
    for step in 0..300 {
        if let Ok(pos) = control_center_in_library_dock(ctx, app, button_id) {
            return Ok(Some(pos));
        }
        let (lane_x, lane_y) = lanes[step % lanes.len()];
        let direction = if step < 150 { -60.0 } else { 60.0 };
        let wheel = egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, direction),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
        };
        frame(
            ctx,
            app,
            vec![egui::Event::PointerMoved(egui::pos2(lane_x, lane_y)), wheel],
            egui::Modifiers::NONE,
        );
    }
    Ok(control_center_in_library_dock(ctx, app, button_id).ok())
}

fn control_visible_in_properties(
    ctx: &egui::Context,
    app: &mut App,
    control_id: &str,
) -> Result<Option<egui::Pos2>, String> {
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    Ok(super::audit::controls(ctx, app)
        .into_iter()
        .filter(|c| {
            c.enabled
                && c.rect.height() >= 1.0
                && c.rect.center().x >= PROPERTIES_LEFT
                && c.id.as_deref() == Some(control_id)
        })
        .find(|c| {
            let y = c.rect.center().y;
            (40.0..920.0).contains(&y)
        })
        .map(|c| c.rect.center()))
}

fn scroll_properties_until_on_screen(
    ctx: &egui::Context,
    app: &mut App,
    control_id: &str,
) -> Result<Option<egui::Pos2>, String> {
    let x = 1440.0 - right_aside() / 2.0;
    let lanes = [(x, 500.0), (x, 300.0), (x, 700.0), (x, 880.0)];
    for step in 0..300 {
        if let Some(pos) = control_visible_in_properties(ctx, app, control_id)? {
            return Ok(Some(pos));
        }
        let (lane_x, lane_y) = lanes[step % lanes.len()];
        let direction = if step < 150 { -60.0 } else { 60.0 };
        let wheel = egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, direction),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
        };
        frame(
            ctx,
            app,
            vec![egui::Event::PointerMoved(egui::pos2(lane_x, lane_y)), wheel],
            egui::Modifiers::NONE,
        );
    }
    control_visible_in_properties(ctx, app, control_id)
}

/// Scroll the Properties column until `control_id` sits in the viewport.
pub(crate) fn scroll_properties_until_control(
    ctx: &egui::Context,
    app: &mut App,
    control_id: &str,
) -> Result<(), String> {
    if scroll_properties_until_on_screen(ctx, app, control_id)?.is_some() {
        Ok(())
    } else {
        Err(format!(
            "{control_id} never scrolled into view in Properties"
        ))
    }
}

/// Scroll the Properties column until `needle` appears in visible text.
pub(crate) fn scroll_properties_until_text(
    ctx: &egui::Context,
    app: &mut App,
    needle: &str,
) -> Result<bool, String> {
    let x = 1440.0 - right_aside() / 2.0;
    scrolled_to_at(ctx, app, needle, x)
}

/// Scroll one panel until `needle` matches a visible label exactly.
///
/// Contract: crates/ui-egui/src/e2e/support.rs
pub(crate) fn scrolled_to_exact_at(
    ctx: &egui::Context,
    app: &mut App,
    needle: &str,
    x: f32,
) -> Result<bool, String> {
    scroll_panel_until_text(ctx, app, x, None, |label| label == needle)
}

/// Scroll one panel until `needle` appears as a substring in visible text.
///
/// `x` is the panel horizontal centre: 150 is the left dock, 700 the Rules page.
/// For an exact label match, use `scrolled_to_exact_at`.
pub(crate) fn scrolled_to_at(
    ctx: &egui::Context,
    app: &mut App,
    needle: &str,
    x: f32,
) -> Result<bool, String> {
    scroll_panel_until_text(ctx, app, x, None, |label| label.contains(needle))
}

/// Scroll one panel at a fixed window size until `needle` appears in visible text.
///
/// Use this when spill or reflow tests must search at 320 points instead of the default desktop size.
pub(crate) fn scrolled_to_at_size(
    ctx: &egui::Context,
    app: &mut App,
    needle: &str,
    x: f32,
    size: egui::Vec2,
) -> Result<bool, String> {
    scroll_panel_until_text(ctx, app, x, Some(size), |label| label.contains(needle))
}

fn scroll_panel_until_text(
    ctx: &egui::Context,
    app: &mut App,
    x: f32,
    screen: Option<egui::Vec2>,
    matches: impl Fn(&str) -> bool,
) -> Result<bool, String> {
    // One fixed pointer can land on a text field, which swallows the
    // wheel; step down the same column so the scroll always finds a gap.
    let lanes = [(x, 500.0), (x, 300.0), (x, 700.0), (x, 880.0)];
    // Down first, then back up, in case the label sits above where an earlier
    // search left the scroll.
    for step in 0..300 {
        let (lane_x, lane_y) = lanes[step % lanes.len()];
        let direction = if step < 150 { -60.0 } else { 60.0 };
        // Small point-sized steps: a line-sized jump can sail a short
        // button clean past the viewport between two polls.
        let wheel = egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, direction),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
        };
        let output = frame_sized(ctx, app, vec![], egui::Modifiers::NONE, screen);
        let clickable = output.shapes.iter().any(|shape| {
            if let egui::Shape::Text(text) = &shape.shape
                && matches(text.galley.text())
            {
                let center = text.pos + text.galley.size() / 2.0;
                return shape.clip_rect.contains(center);
            }
            false
        });
        if clickable {
            return Ok(true);
        }
        frame_sized(
            ctx,
            app,
            vec![egui::Event::PointerMoved(egui::pos2(lane_x, lane_y)), wheel],
            egui::Modifiers::NONE,
            screen,
        );
    }
    Ok(false)
}

fn frame_sized(
    ctx: &egui::Context,
    app: &mut App,
    events: Vec<egui::Event>,
    modifiers: egui::Modifiers,
    screen: Option<egui::Vec2>,
) -> egui::FullOutput {
    match screen {
        Some(size) => frame_at(ctx, app, size, events, modifiers),
        None => frame(ctx, app, events, modifiers),
    }
}

pub(crate) fn self_names(app: &App) -> Vec<String> {
    app.project
        .board
        .layer_records
        .iter()
        .map(|r| r.name.clone())
        .collect()
}
thread_local! {
    /// When set, [`waits_until`] and helpers that call it use this limit instead of [`WORKER_ANSWER_LIMIT`].
    static WORKER_ANSWER_LIMIT_OVERRIDE: std::cell::Cell<Option<std::time::Duration>> =
        const { std::cell::Cell::new(None) };
    /// When set, `frame` paints on a screen tall enough to show a whole page,
    /// so the tooltip walk can hover controls that sit below the usual fold.
    pub(crate) static TALL_SCREEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// When set, `frame` uses this width and height for tour replay (#774).
    pub(crate) static REPLAY_SCREEN: std::cell::Cell<Option<(f32, f32)>> =
        const { std::cell::Cell::new(None) };
}
pub(crate) fn frame(
    ctx: &egui::Context,
    app: &mut App,
    mut events: Vec<egui::Event>,
    modifiers: egui::Modifiers,
) -> egui::FullOutput {
    ctx.enable_accesskit();
    // The first pass on a fresh context only installs the fonts and is
    // discarded; spend it on an empty input so the caller's events land.
    if !ctx.data(|d| {
        d.get_temp::<bool>(egui::Id::new("design-fonts-installed"))
            .unwrap_or(false)
    }) {
        let mut warm = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(1440.0, 940.0),
                )),
                ..Default::default()
            },
            |ui| app.show(ui),
        );
        warm.textures_delta.clear();
    }
    super::audit::record_touches(ctx, app, &events);
    events.insert(0, egui::Event::ModifiersChanged(modifiers));
    let (width, height) = REPLAY_SCREEN.with(|cell| cell.get()).unwrap_or((
        1440.0,
        if TALL_SCREEN.with(std::cell::Cell::get) {
            6000.0
        } else {
            940.0
        },
    ));
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(width, height),
            )),
            events,
            ..Default::default()
        },
        |ui| app.show(ui),
    );
    super::audit::remember_labels(&output);
    // This input test has no GPU renderer; intentionally discard texture uploads.
    output.textures_delta.clear();
    output
}

/// Stop the board canvas from auto-fitting so a test can keep a chosen zoom and pan.
pub(crate) fn pin_board_view(app: &mut App, ctx: &egui::Context) {
    app.needs_fit = false;
    let fit_key = egui::Id::new(("auto-fit", true));
    let rect = app.canvas_rect;
    ctx.data_mut(|d| {
        if rect.width() > 40.0 && rect.height() > 40.0 {
            d.insert_temp(
                fit_key,
                (rect.width().round() as i32, rect.height().round() as i32),
            );
        } else {
            d.remove_temp::<(i32, i32)>(fit_key);
        }
    });
}

/// Stop the schematic from auto-fitting so a story can keep a chosen zoom and centre.
///
/// Why: until a person moves the view, the canvas fits the whole sheet again each time its
/// size changes. A story that sets the camera itself has to count as having moved it.
pub(crate) fn pin_schematic_view(app: &mut App, ctx: &egui::Context) {
    app.needs_fit = false;
    ctx.data_mut(|d| d.remove_temp::<(i32, i32)>(egui::Id::new(("auto-fit", false))));
}

/// One frame at an explicit window size. [`frame`] keeps 1440 by 940 unless
/// [`REPLAY_SCREEN`] is set; this helper sets it for one call.
pub(crate) fn frame_at(
    ctx: &egui::Context,
    app: &mut App,
    size: Vec2,
    events: Vec<egui::Event>,
    modifiers: egui::Modifiers,
) -> egui::FullOutput {
    REPLAY_SCREEN.with(|cell| cell.set(Some((size.x, size.y))));
    let output = frame(ctx, app, events, modifiers);
    REPLAY_SCREEN.with(|cell| cell.set(None));
    output
}

/// One frame at a tour replay size, then optional extra painting on top.
pub(crate) fn replay_frame(
    ctx: &egui::Context,
    app: &mut App,
    width: f32,
    height: f32,
    paint: impl FnOnce(&mut egui::Ui),
) -> egui::FullOutput {
    let mut paint = Some(paint);
    REPLAY_SCREEN.with(|cell| cell.set(Some((width, height))));
    ctx.enable_accesskit();
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(width, height),
            )),
            ..Default::default()
        },
        |ui| {
            app.show(ui);
            if let Some(paint) = paint.take() {
                paint(ui);
            }
        },
    );
    REPLAY_SCREEN.with(|cell| cell.set(None));
    output.textures_delta.clear();
    output
}

/// Grab and Grabbing cursors from a Space-held canvas drag story.
pub(crate) struct SpacePanCursors {
    pub hover: egui::CursorIcon,
    pub drag: egui::CursorIcon,
}

/// Drag the primary button from `from` to `to` over the canvas.
///
/// With `space` true, also records the cursor while Space is held over the canvas
/// and while the drag is in progress.
pub(crate) fn drag_on_canvas(
    ctx: &egui::Context,
    app: &mut App,
    from: egui::Pos2,
    to: egui::Pos2,
    space: bool,
) -> Option<SpacePanCursors> {
    let key = |pressed: bool| egui::Event::Key {
        key: egui::Key::Space,
        physical_key: Some(egui::Key::Space),
        pressed,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    let button = |pos: egui::Pos2, pressed: bool| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let mut cursors = None;
    if space {
        frame(ctx, app, vec![key(true)], egui::Modifiers::NONE);
        let out = frame(
            ctx,
            app,
            vec![egui::Event::PointerMoved(from)],
            egui::Modifiers::NONE,
        );
        cursors = Some(SpacePanCursors {
            hover: out.platform_output.cursor_icon,
            drag: egui::CursorIcon::Default,
        });
    }
    frame(
        ctx,
        app,
        vec![egui::Event::PointerMoved(from)],
        egui::Modifiers::NONE,
    );
    frame(
        ctx,
        app,
        vec![egui::Event::PointerMoved(from), button(from, true)],
        egui::Modifiers::NONE,
    );
    for step in 1..=6 {
        let at = from + (to - from) * (step as f32 / 6.0);
        let out = frame(
            ctx,
            app,
            vec![egui::Event::PointerMoved(at)],
            egui::Modifiers::NONE,
        );
        if let Some(probe) = cursors.as_mut()
            && step == 3
        {
            probe.drag = out.platform_output.cursor_icon;
        }
    }
    frame(
        ctx,
        app,
        vec![egui::Event::PointerMoved(to), button(to, false)],
        egui::Modifiers::NONE,
    );
    if space {
        frame(ctx, app, vec![key(false)], egui::Modifiers::NONE);
    }
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    cursors
}

/// Interactive nodes from the AccessKit tree the frame published.
///
/// Why: name gates read `platform_output.accesskit_update` after
/// `frame` so every story uses the same role filter.
///
/// # Rules
/// - The output must come from a frame run with accesskit enabled.
///
/// # Dependencies
/// - crates/ui-egui/src/a11y.rs (`audit::nodes`, role filter)
///
/// # Do not
/// - Walk nodes by hand in a story; call this instead.
pub(crate) fn accesskit_nodes(
    output: &egui::FullOutput,
) -> Vec<(u64, egui::accesskit::Role, String)> {
    a11y::audit::nodes(output)
}

/// Fail when any interactive AccessKit node in this frame has an empty name.
pub(crate) fn assert_named_accesskit_nodes(output: &egui::FullOutput) -> Result<(), String> {
    let mut unnamed = Vec::new();
    for (id, role, name) in accesskit_nodes(output) {
        if name.is_empty() {
            unnamed.push(format!("{id} | {role:?}"));
        }
    }
    if unnamed.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "a control has no accessible name; name it with a11y::name_combo or label it: {unnamed:?}"
        ))
    }
}

/// Select a via on the board so inspector combo boxes are on screen.
pub(crate) fn select_first_via(app: &mut App) -> Result<(), String> {
    if app.project.board.vias.is_empty() {
        let net = app
            .project
            .nets
            .first()
            .map(|n| n.id)
            .ok_or_else(|| "the board has no net for a via".to_owned())?;
        app.run(
            "via.place",
            serde_json::json!({
                "net": net,
                "position": {"x": 10.0, "y": 10.0},
                "diameter": 0.6,
                "drill": 0.3
            }),
        );
        app.refresh();
    }
    let id = app
        .project
        .board
        .vias
        .first()
        .ok_or_else(|| "could not place a via to inspect".to_owned())?
        .id;
    app.select(Some(id));
    Ok(())
}

/// Two saved assistant connections so the connection picker is on screen.
pub(crate) fn seed_assistant_connection_picker(app: &mut App) {
    use pcbcraft_assistant::{Connection, Protocol};
    app.preferences.assistant_connections = vec![
        Connection {
            id: "conn-a".into(),
            name: "First server".into(),
            protocol: Protocol::OpenAi,
            base_url: "http://localhost:11434/v1".into(),
            model: "m".into(),
            has_key: false,
            images: false,
        },
        Connection {
            id: "conn-b".into(),
            name: "Second server".into(),
            protocol: Protocol::OpenAi,
            base_url: "http://localhost:8080/v1".into(),
            model: "m".into(),
            has_key: false,
            images: false,
        },
    ];
    app.preferences.assistant_default = "conn-a".into();
}

/// Every interactive control the last frame published to assistive
/// technology, as `(Role label, screen rectangle)`.
///
/// Why: the target-size walk must see all widgets, including ones no test
/// knows by name, and the accessibility tree is the one place egui lists them.
///
/// # Rules
/// - Runs two frames so the tree is complete; only roles a pointer can press.
///
/// # Dependencies
/// - `crates/ui-egui/src/target_size.rs` consumes the result.
///
/// # Do not
/// - Use it to find text; it returns controls only.
pub(crate) fn interactive_rects(ctx: &egui::Context, app: &mut App) -> Vec<(String, Rect)> {
    use egui::accesskit::Role;
    ctx.enable_accesskit();
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
    let mut out = Vec::new();
    if let Some(update) = output.platform_output.accesskit_update {
        for (_, node) in update.nodes {
            let pressable = matches!(
                node.role(),
                Role::Button
                    | Role::CheckBox
                    | Role::RadioButton
                    | Role::ComboBox
                    | Role::TextInput
                    | Role::MultilineTextInput
                    | Role::Slider
                    | Role::SpinButton
                    | Role::Link
                    | Role::Tab
                    | Role::MenuItem
                    | Role::Switch
                    | Role::ColorWell
                    | Role::TreeItem
            );
            if let (true, Some(b)) = (pressable, node.bounds()) {
                // A tree row is pressed like a button, and the stories name it as one.
                let role = match node.role() {
                    Role::TreeItem => Role::Button,
                    other => other,
                };
                let name = format!("{role:?} {}", node.label().unwrap_or(""));
                out.push((
                    name.trim().to_string(),
                    Rect::from_min_max(
                        egui::pos2(b.x0 as f32, b.y0 as f32),
                        egui::pos2(b.x1 as f32, b.y1 as f32),
                    ),
                ));
            }
        }
    }
    out
}

/// Turn tall-screen mode on for one scope and put the previous flag back on drop.
///
/// Nested scopes stack: dropping an inner scope leaves tall mode on when an outer
/// scope is still active.
pub(crate) struct TallScope {
    restore: bool,
}
impl TallScope {
    pub(crate) fn enter() -> Self {
        let restore = TALL_SCREEN.with(|tall| {
            let was = tall.get();
            tall.set(true);
            was
        });
        Self { restore }
    }
}
impl Drop for TallScope {
    fn drop(&mut self) {
        TALL_SCREEN.with(|tall| tall.set(self.restore));
    }
}

/// Where the control the gate calls `id` (for example `spinbutton:Board
/// width`) sits right now, found on a screen tall enough for the whole page
/// so a control below the fold needs no scrolling.
pub(crate) fn control_center(
    ctx: &egui::Context,
    app: &mut App,
    id: &str,
) -> Result<egui::Pos2, String> {
    control_center_within(ctx, app, id, 0.0, f32::INFINITY)
}

/// Same, but only a control whose middle sits right of `min_x` and above
/// `max_y` counts.
pub(crate) fn control_center_within(
    ctx: &egui::Context,
    app: &mut App,
    id: &str,
    min_x: f32,
    max_y: f32,
) -> Result<egui::Pos2, String> {
    // A tooltip left by the last control must not cover this one.
    for _ in 0..3 {
        frame(
            ctx,
            app,
            vec![egui::Event::PointerGone],
            egui::Modifiers::NONE,
        );
    }
    let found: Vec<_> = super::audit::controls(ctx, app)
        .into_iter()
        .filter(|c| {
            c.enabled
                && c.rect.height() >= 1.0
                && c.rect.center().x >= min_x
                && c.rect.center().y < max_y
                && c.id.as_deref() == Some(id)
        })
        .collect();
    found
        .into_iter()
        .next_back()
        .map(|c| c.rect.center())
        .ok_or_else(|| format!("{id} is not on screen, or is switched off"))
}

/// Find the button whose label reads exactly `label`, scrolling the page
/// down and then up if needed, and click it like a person would.
pub(crate) fn tap(ctx: &egui::Context, app: &mut App, label: &str) -> Result<(), String> {
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    let lanes = [
        egui::pos2(720.0, 750.0),
        egui::pos2(720.0, 400.0),
        egui::pos2(300.0, 500.0),
        egui::pos2(150.0, 500.0),
        egui::pos2(1180.0, 400.0),
    ];
    let find = |output: &egui::FullOutput| -> Option<egui::Pos2> {
        let mut found = None;
        for shape in &output.shapes {
            if let egui::Shape::Text(text) = &shape.shape
                && text.galley.text() == label
            {
                let center = text.pos + text.galley.size() / 2.0;
                if shape.clip_rect.contains(center) {
                    found = Some(center);
                }
            }
        }
        found
    };
    let witness = |output: &egui::FullOutput| -> Vec<(i32, i32)> {
        let mut marks: Vec<(i32, i32)> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => {
                    Some((text.pos.x.round() as i32, text.pos.y.round() as i32))
                }
                _ => None,
            })
            .collect();
        marks.sort_unstable();
        marks.truncate(40);
        marks
    };
    for lane in lanes {
        for direction in [-60.0, 90.0] {
            let mut stills = 0;
            while stills < 2 {
                let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
                if let Some(seen) = find(&output) {
                    let pos = find(&frame(ctx, app, vec![], egui::Modifiers::NONE)).unwrap_or(seen);
                    for pressed in [true, false] {
                        frame(
                            ctx,
                            app,
                            vec![
                                egui::Event::PointerMoved(pos),
                                egui::Event::PointerButton {
                                    pos,
                                    button: egui::PointerButton::Primary,
                                    pressed,
                                    modifiers: egui::Modifiers::NONE,
                                },
                            ],
                            egui::Modifiers::NONE,
                        );
                    }
                    return Ok(());
                }
                let before = witness(&output);
                let wheel = egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, direction),
                    phase: egui::TouchPhase::Move,
                    modifiers: egui::Modifiers::NONE,
                };
                let after = frame(
                    ctx,
                    app,
                    vec![egui::Event::PointerMoved(lane), wheel],
                    egui::Modifiers::NONE,
                );
                if witness(&after) == before {
                    stills += 1;
                } else {
                    stills = 0;
                }
                frame(ctx, app, vec![], egui::Modifiers::NONE);
            }
        }
    }
    Err(format!("{label} never appeared on screen"))
}

/// Click a tool-strip icon registered under `id` on the last painted frame.
pub(crate) fn tap_icon(ctx: &egui::Context, app: &mut App, id: &str) -> Result<(), String> {
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    let pos = app
        .icon_rects()
        .get(id)
        .map(|rect| rect.center())
        .ok_or_else(|| format!("icon {id} was not published"))?;
    for pressed in [true, false] {
        frame(
            ctx,
            app,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            egui::Modifiers::NONE,
        );
    }
    Ok(())
}

/// Screen row below which nothing belongs to the tool bar.
pub(crate) const TOOL_BAR_BOTTOM: f32 = 120.0;

/// Click a tool in the tool bar under the tabs. A tool that does not fit the
/// row lives in the "More" menu, so a person opens More and picks it by name.
pub(crate) fn tap_strip(ctx: &egui::Context, app: &mut App, id: &str) -> Result<(), String> {
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    if let Ok(pos) = control_center_within(ctx, app, id, 0.0, TOOL_BAR_BOTTOM) {
        return tap_at(ctx, app, pos);
    }
    let label = match id.strip_prefix("icon:") {
        Some(icon) => match icon {
            "tool-select" => "Select",
            "tool-move" => "Move",
            "tool-bus" => "Bus",
            "tool-busentry" => "Bus entry",
            "tool-label" => "Label",
            "tool-power" => "Power symbol",
            "tool-noconnect" => "No connect",
            "tool-port" => "Port",
            "tool-route" => "Route",
            "tool-via" => "Via",
            "tool-keepout" => "Keepout",
            "tool-wire" => "Wire",
            "tool-line" => "Line",
            "tool-box" => "Box",
            "tool-arc" => "Arc",
            "tool-circle" => "Circle",
            "tool-outline" => "Outline",
            "tool-dimension" => "Dimension",
            "tool-part-table" => "Part table",
            "tool-words" => "Text",
            "tool-draw" => "Draw",
            "tool-draw-shape" => "Draw shape",
            "tool-cutout" => "Cutout",
            "tool-hole" => "Mounting hole",
            "tool-fiducial" => "Assembly mark",
            "tool-pad" => "Pad",
            "tool-text" => "Text",
            "tool-measure" => "Measure",
            "tool-probe" => "Probe",
            "tool-arrange" => "Arrange",
            "tool-shorten-routes" => "Shorten routes",
            other => return Err(format!("{other} has no known name")),
        }
        .to_owned(),
        None => id.split_once(':').map_or(id, |(_, label)| label).to_owned(),
    };
    let in_add_menu = matches!(
        id,
        "icon:tool-label"
            | "icon:tool-power"
            | "icon:tool-bus"
            | "icon:tool-busentry"
            | "icon:tool-port"
            | "icon:tool-probe"
            | "icon:tool-pad"
            | "icon:tool-part-table"
    );
    if in_add_menu && app.tab == Tab::Schematic {
        // The schematic keeps these under the Add menu, opened by its button.
        tap_strip(ctx, app, "icon:tool-add")?;
        frame(ctx, app, vec![], egui::Modifiers::NONE);
        return tap(ctx, app, &label);
    }
    let in_draw_menu = matches!(
        id,
        "icon:tool-line"
            | "icon:tool-box"
            | "icon:tool-circle"
            | "icon:tool-arc"
            | "icon:tool-outline"
            | "icon:tool-dimension"
    );
    if in_draw_menu && app.tab == Tab::Schematic {
        tap_strip(ctx, app, "icon:tool-draw")?;
        frame(ctx, app, vec![], egui::Modifiers::NONE);
        return tap(ctx, app, &label);
    }
    tap(ctx, app, "More")?;
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    tap(ctx, app, &label)
}

/// Click a control in the Properties column on the right of the window,
/// like `tap_id` but ignoring a control of the same name elsewhere.
pub(crate) fn tap_properties(ctx: &egui::Context, app: &mut App, id: &str) -> Result<(), String> {
    let _tall = TallScope::enter();
    let pos = control_center_within(ctx, app, id, PROPERTIES_LEFT, f32::INFINITY)?;
    tap_at(ctx, app, pos)
}

/// Press the Fix button on the same line as the Properties text `row`.
pub(crate) fn tap_properties_fix(
    ctx: &egui::Context,
    app: &mut App,
    row: &str,
    fix: &str,
) -> Result<(), String> {
    let _tall = TallScope::enter();
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
    let centres = |word: &str| -> Vec<egui::Pos2> {
        output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(t) if t.galley.text() == word => {
                    let c = t.pos + t.galley.size() / 2.0;
                    (c.x > PROPERTIES_LEFT && shape.clip_rect.contains(c)).then_some(c)
                }
                _ => None,
            })
            .collect()
    };
    let buttons = centres(fix);
    let at = centres(row)
        .into_iter()
        .find_map(|r| buttons.iter().copied().find(|b| (b.y - r.y).abs() < 8.0))
        .ok_or_else(|| format!("no {fix} button beside {row}"))?;
    tap_at(ctx, app, at)
}

/// Press choice `slot` (counting from 0) of the `count`-choice segmented
/// control named `group`.
/// A segmented control is one radio group on the accessibility tree, so the
/// choice is picked by its place in the strip, like the hand does.
pub(crate) fn tap_segment(
    ctx: &egui::Context,
    app: &mut App,
    group: &str,
    min_x: f32,
    max_y: f32,
    slot: usize,
    count: usize,
) -> Result<(), String> {
    let prefix = format!("radiobutton:{}", super::audit::fold_label(group));
    let all = super::audit::controls(ctx, app);
    let strip = all
        .iter()
        .rfind(|c| {
            c.enabled
                && c.rect.center().x >= min_x
                && c.rect.center().y < max_y
                && c.id.as_deref().is_some_and(|id| id.starts_with(&prefix))
        })
        .ok_or_else(|| {
            let radios: Vec<_> = all
                .iter()
                .filter(|c| c.rect.center().y < max_y)
                .map(|c| (c.id.clone(), c.rect))
                .collect();
            format!("the {group} switch is not on screen; radio groups: {radios:?}")
        })?;
    const TRACK_PADDING: f32 = 2.0;
    let x = ctx
        .data(|d| d.get_temp::<Vec<f32>>(strip.widget.with("seg_widths")))
        .filter(|widths| widths.len() == count)
        .map(|widths| {
            let mut edge = strip.rect.min.x + TRACK_PADDING;
            for (i, width) in widths.iter().enumerate() {
                if i == slot {
                    return edge + width * 0.5;
                }
                edge += width;
            }
            strip.rect.center().x
        })
        .unwrap_or_else(|| {
            let part = strip.rect.width() / count as f32;
            strip.rect.min.x + part * (slot as f32 + 0.5)
        });
    tap_at(ctx, app, egui::pos2(x, strip.rect.center().y))
}

/// Press choice `slot` of the segmented control `group` in Properties.
pub(crate) fn tap_properties_segment(
    ctx: &egui::Context,
    app: &mut App,
    group: &str,
    slot: usize,
    count: usize,
) -> Result<(), String> {
    let _tall = TallScope::enter();
    // Lay the tall screen out first: the strip is measured from the last frame.
    for _ in 0..3 {
        frame(
            ctx,
            app,
            vec![egui::Event::PointerGone],
            egui::Modifiers::NONE,
        );
    }
    tap_segment(ctx, app, group, PROPERTIES_LEFT, f32::INFINITY, slot, count)
}

/// The gate ids of every enabled control on a screen tall enough for the whole dialog.
pub(crate) fn controls_tall(ctx: &egui::Context, app: &mut App) -> Vec<String> {
    let _tall = TallScope::enter();
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    super::audit::controls(ctx, app)
        .into_iter()
        .filter(|c| c.enabled)
        .filter_map(|c| c.id)
        .collect()
}

/// Like `paints_text`, on a screen tall enough for the whole dialog.
pub(crate) fn paints_text_tall(
    ctx: &egui::Context,
    app: &mut App,
    needle: &str,
) -> Result<bool, String> {
    let _tall = TallScope::enter();
    paints_text(ctx, app, needle)
}

/// Like [`paints_text_tall`], but only counts text whose centre lies inside the
/// `dialog_id` area and inside the shape clip rectangle.
/// Matching is by position, not paint layer: background text in the same rectangle also matches.
/// Callers should pass a `needle` that background content behind the dialog cannot also paint there.
pub(crate) fn paints_text_in_dialog(
    ctx: &egui::Context,
    app: &mut App,
    needle: &str,
    dialog_id: &str,
) -> Result<bool, String> {
    let _tall = TallScope::enter();
    let mut saw_dialog = false;
    for _ in 0..3 {
        frame(ctx, app, vec![], egui::Modifiers::NONE);
        let Some(area) = dialog_area_rect(ctx, dialog_id) else {
            continue;
        };
        saw_dialog = true;
        let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
        if output.shapes.iter().any(|shape| {
            if let egui::Shape::Text(text) = &shape.shape {
                let center = text.pos + text.galley.size() / 2.0;
                text.galley.text().contains(needle)
                    && shape.clip_rect.contains(center)
                    && area.contains(center)
            } else {
                false
            }
        }) {
            return Ok(true);
        }
    }
    if saw_dialog {
        Ok(false)
    } else {
        Err(format!("the {dialog_id} dialog is not open"))
    }
}

/// Press choice `slot` of the segmented control `group` in a dialog.
pub(crate) fn tap_dialog_segment(
    ctx: &egui::Context,
    app: &mut App,
    group: &str,
    slot: usize,
    count: usize,
) -> Result<(), String> {
    let _tall = TallScope::enter();
    for _ in 0..4 {
        frame(
            ctx,
            app,
            vec![egui::Event::PointerGone],
            egui::Modifiers::NONE,
        );
    }
    tap_segment(ctx, app, group, 0.0, f32::INFINITY, slot, count)
}

/// Press the word `label` in the Properties panel, where the segments of a strip differ in width
/// and so cannot be told apart by their place alone.
pub(crate) fn tap_properties_text(
    ctx: &egui::Context,
    app: &mut App,
    label: &str,
) -> Result<(), String> {
    let _tall = TallScope::enter();
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
    let at = output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let c = t.pos + t.galley.size() / 2.0;
                (c.x >= PROPERTIES_LEFT && shape.clip_rect.contains(c)).then_some(c)
            }
            _ => None,
        })
        .next_back()
        .ok_or_else(|| format!("{label} is not in the Properties panel"))?;
    tap_at(ctx, app, at)
}

/// True when the control the gate calls `id` is on screen and switched on.
pub(crate) fn on_screen(ctx: &egui::Context, app: &mut App, id: &str) -> bool {
    let _tall = TallScope::enter();
    control_center(ctx, app, id).is_ok()
}

/// Press each control in turn, like a person working down a list, and
/// return the ones that were not there to press.
pub(crate) fn press_each(ctx: &egui::Context, app: &mut App, ids: &[&str]) -> Vec<String> {
    ids.iter()
        .filter(|id| tap_id(ctx, app, id).is_err())
        .map(|id| (*id).to_owned())
        .collect()
}

/// Press `from`, then check that `to` is what the same control reads now.
pub(crate) fn flips_to(
    ctx: &egui::Context,
    app: &mut App,
    from: &str,
    to: &str,
) -> Result<(), String> {
    tap_id(ctx, app, from)?;
    if on_screen(ctx, app, to) {
        Ok(())
    } else {
        Err(format!("after {from} the control should read {to}"))
    }
}

/// Screen column right of which the Properties dock sits.
pub(crate) const PROPERTIES_LEFT: f32 = 1000.0;

/// Click Import in the Library tab part header, not on a dock card.
pub(crate) fn tap_library_workspace_import(
    ctx: &egui::Context,
    app: &mut App,
) -> Result<(), String> {
    // Right of the dock cards; the Library tab header Import sits in the centre.
    const MIN_X: f32 = 520.0;
    let pos = control_center_within(ctx, app, "button:Import", MIN_X, f32::INFINITY)?;
    tap_at(ctx, app, pos)
}

/// Centre of the top visible row in an open combo popup and that row's clip
/// rect, used to aim wheel scrolling at the list instead of the page behind it.
fn combo_popup_wheel_site(
    output: &egui::FullOutput,
    combo_center: egui::Pos2,
) -> Option<(egui::Pos2, egui::Rect)> {
    let below = combo_center.y + 8.0;
    let mut top: Option<(f32, egui::Pos2, egui::Rect)> = None;
    for shape in &output.shapes {
        if let egui::Shape::Text(text) = &shape.shape {
            let center = text.pos + text.galley.size() * 0.5;
            let clip = shape.clip_rect;
            if clip.contains(center) && center.y > below {
                match &top {
                    None => top = Some((center.y, center, clip)),
                    Some((best_y, ..)) if center.y < *best_y => {
                        top = Some((center.y, center, clip));
                    }
                    _ => {}
                }
            }
        }
    }
    top.map(|(_, pos, clip)| (pos, clip))
}

/// Pick a labeled row in a drop-down, scrolling the list when the option
/// sits below the visible fold of the popup.
pub(crate) fn choose_combo_option(
    ctx: &egui::Context,
    app: &mut App,
    combo_id: &str,
    option: &str,
) -> Result<(), String> {
    tap_id(ctx, app, combo_id)?;
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    let combo_center = control_center(ctx, app, combo_id)?;
    let find = |output: &egui::FullOutput| -> Option<egui::Pos2> {
        let mut found = None;
        for shape in &output.shapes {
            if let egui::Shape::Text(text) = &shape.shape
                && text.galley.text() == option
            {
                let center = text.pos + text.galley.size() / 2.0;
                if shape.clip_rect.contains(center) {
                    found = Some(center);
                }
            }
        }
        found
    };
    let witness = |output: &egui::FullOutput, list_clip: egui::Rect| -> Vec<(i32, i32)> {
        let mut marks: Vec<(i32, i32)> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => {
                    let center = text.pos + text.galley.size() * 0.5;
                    list_clip
                        .contains(center)
                        .then_some((text.pos.x.round() as i32, text.pos.y.round() as i32))
                }
                _ => None,
            })
            .collect();
        marks.sort_unstable();
        marks.truncate(40);
        marks
    };
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    for direction in [-50.0f32, 60.0] {
        let mut stills = 0;
        while stills < 2 {
            let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
            if let Some(pos) = find(&output) {
                tap_at(ctx, app, pos)?;
                frame(ctx, app, vec![], egui::Modifiers::NONE);
                return Ok(());
            }
            let wheel_at;
            let list_clip;
            if let Some((at, clip)) = combo_popup_wheel_site(&output, combo_center) {
                wheel_at = at;
                list_clip = clip;
            } else {
                wheel_at = combo_center + egui::vec2(0.0, 40.0);
                list_clip = egui::Rect::from_center_size(wheel_at, egui::vec2(240.0, 200.0));
            }
            let before = witness(&output, list_clip);
            let wheel = egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, direction),
                phase: egui::TouchPhase::Move,
                modifiers: egui::Modifiers::NONE,
            };
            let after = frame(
                ctx,
                app,
                vec![egui::Event::PointerMoved(wheel_at), wheel],
                egui::Modifiers::NONE,
            );
            if witness(&after, list_clip) == before {
                stills += 1;
            } else {
                stills = 0;
            }
            frame(ctx, app, vec![], egui::Modifiers::NONE);
        }
    }
    Err(format!("{option} never appeared in {combo_id}"))
}

/// Click the control the gate calls `id`, like a person pressing it.
pub(crate) fn tap_id(ctx: &egui::Context, app: &mut App, id: &str) -> Result<(), String> {
    let _tall = TallScope::enter();
    let pos = control_center(ctx, app, id)?;
    tap_at(ctx, app, pos)
}

/// Click the topmost `id` below the tool bar when several match (the Add connection form and the
/// Knowledge card under it both have Test).
pub(crate) fn tap_id_below_toolbar(
    ctx: &egui::Context,
    app: &mut App,
    id: &str,
) -> Result<(), String> {
    let _tall = TallScope::enter();
    for _ in 0..3 {
        frame(
            ctx,
            app,
            vec![egui::Event::PointerGone],
            egui::Modifiers::NONE,
        );
    }
    let pos = super::audit::controls(ctx, app)
        .into_iter()
        .filter(|c| {
            c.enabled
                && c.rect.height() >= 1.0
                && c.rect.center().y >= TOOL_BAR_BOTTOM
                && c.id.as_deref() == Some(id)
        })
        .min_by(|a, b| a.rect.center().y.total_cmp(&b.rect.center().y))
        .map(|c| c.rect.center())
        .ok_or_else(|| format!("{id} is not on screen below the tool bar, or is switched off"))?;
    tap_at(ctx, app, pos)
}

/// Click the control whose spoken name is exactly `name` (role first, digits kept, for
/// example `CheckBox Pick R2`) while the given keys are held, like a hand holding Shift.
/// Use it where several rows share one folded gate id.
pub(crate) fn tap_named_holding(
    ctx: &egui::Context,
    app: &mut App,
    name: &str,
    modifiers: egui::Modifiers,
) -> Result<(), String> {
    let _tall = TallScope::enter();
    let pos = interactive_rects(ctx, app)
        .into_iter()
        .find(|(n, _)| n == name)
        .map(|(_, r)| r.center())
        .ok_or_else(|| format!("{name} is not on screen"))?;
    frame(ctx, app, vec![egui::Event::PointerMoved(pos)], modifiers);
    for pressed in [true, false] {
        frame(
            ctx,
            app,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers,
                },
            ],
            modifiers,
        );
    }
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    Ok(())
}

/// Two quick presses at `pos`, like a double click.
pub(crate) fn double_click_at(
    ctx: &egui::Context,
    app: &mut App,
    pos: egui::Pos2,
) -> Result<(), String> {
    for _ in 0..2 {
        frame(
            ctx,
            app,
            vec![egui::Event::PointerMoved(pos)],
            egui::Modifiers::NONE,
        );
        for pressed in [true, false] {
            frame(
                ctx,
                app,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                egui::Modifiers::NONE,
            );
        }
    }
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    Ok(())
}

/// Press and release at `pos`, like a hand.
pub(crate) fn tap_at(ctx: &egui::Context, app: &mut App, pos: egui::Pos2) -> Result<(), String> {
    // Rest the pointer on it first, as a hand does, before pressing.
    frame(
        ctx,
        app,
        vec![egui::Event::PointerMoved(pos)],
        egui::Modifiers::NONE,
    );
    for pressed in [true, false] {
        frame(
            ctx,
            app,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            egui::Modifiers::NONE,
        );
    }
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    Ok(())
}

/// Click into a field, replace what it holds with `text` and press Enter.
/// Works for number fields and text boxes alike.
pub(crate) fn type_into(
    ctx: &egui::Context,
    app: &mut App,
    id: &str,
    text: &str,
) -> Result<(), String> {
    tap_id(ctx, app, id)?;
    let _tall = TallScope::enter();
    let key = |key: egui::Key, modifiers: egui::Modifiers| egui::Event::Key {
        key,
        physical_key: Some(key),
        pressed: true,
        repeat: false,
        modifiers,
    };
    frame(
        ctx,
        app,
        vec![key(egui::Key::A, egui::Modifiers::COMMAND)],
        egui::Modifiers::COMMAND,
    );
    frame(
        ctx,
        app,
        vec![egui::Event::Text(text.to_owned())],
        egui::Modifiers::NONE,
    );
    frame(
        ctx,
        app,
        vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
        egui::Modifiers::NONE,
    );
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    Ok(())
}

/// Select a row of the left aside's Layers tree that is not one object, so
/// Properties shows it: `root` for the board settings, `nets`
/// for the connections editor.
pub(crate) fn open_tree_row(ctx: &egui::Context, app: &mut App, key: &str) {
    // The board's settings are edited on the layout page.
    if key == "root" && app.tab != Tab::Pcb {
        app.change_tab(Tab::Pcb);
    }
    app.region().left_tab = "layers".to_owned();
    app.select(None);
    app.tree.selected_key = Some(key.to_owned());
    frame(ctx, app, vec![], egui::Modifiers::NONE);
}

pub(crate) fn key(ctx: &egui::Context, app: &mut App, key: egui::Key) {
    for pressed in [true, false] {
        frame(
            ctx,
            app,
            vec![egui::Event::Key {
                key,
                physical_key: Some(key),
                pressed,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            egui::Modifiers::NONE,
        );
    }
}

/// Reach a tree row with the keyboard cursor, then press one key on it.
pub(crate) fn press_on(ctx: &egui::Context, app: &mut App, row: &str, k: egui::Key) {
    app.tree.focus_row(row);
    for _ in 0..4 {
        frame(ctx, app, vec![], egui::Modifiers::NONE);
    }
    key(ctx, app, k);
}

/// Click painted text that reads exactly `label`, anywhere on screen.
pub(crate) fn tap_label(ctx: &egui::Context, app: &mut App, label: &str) -> Result<(), String> {
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
    let at = output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let c = t.pos + t.galley.size() / 2.0;
                shape.clip_rect.contains(c).then_some(c)
            }
            _ => None,
        })
        .next_back()
        .ok_or_else(|| format!("{label} is not on screen"))?;
    tap_at(ctx, app, at)
}

/// Click the row of the left aside whose words read exactly `label`, ignoring
/// the same words painted on the drawing (net names and part references
/// appear in both places).
pub(crate) fn tap_left(ctx: &egui::Context, app: &mut App, label: &str) -> Result<(), String> {
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
    let at = output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let c = t.pos + t.galley.size() / 2.0;
                (c.x < 320.0 && shape.clip_rect.contains(c)).then_some(c)
            }
            _ => None,
        })
        .next_back()
        .ok_or_else(|| format!("{label} is not in the left aside"))?;
    frame(
        ctx,
        app,
        vec![egui::Event::PointerMoved(at)],
        egui::Modifiers::NONE,
    );
    for pressed in [true, false] {
        frame(
            ctx,
            app,
            vec![
                egui::Event::PointerMoved(at),
                egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            egui::Modifiers::NONE,
        );
    }
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    Ok(())
}

/// Row keys the Layout layers tree would list for `app` right now.
///
/// Builds the same `layers_tree::Env` as the live tree with no hidden rows,
/// no layer focus, and `show_empty` off. Stories use this to walk rows by
/// keyboard without scraping the accessibility tree.
///
/// # Rules
/// - Call after `refresh` when artifacts or visibility changed the tree.
///
/// # Dependencies
/// - crates/ui-egui/src/layers_tree.rs
/// - crates/ui-egui/src/selection.rs (`relations`)
pub(crate) fn layout_tree_row_keys(app: &App) -> Vec<String> {
    let hidden: Vec<String> = vec![];
    let rel = crate::selection::relations(&app.project, &app.subject);
    let mut view = app.tree.clone();
    let stale = view.stale_ids(&app.project, app.revision);
    let env = layers_tree::Env {
        project: &app.project,
        tab: layers_tree::TreeTab::Layout,
        colours: app.colours(),
        hidden: &hidden,
        focus: None,
        selected: app.selected,
        subject: Some(&app.subject),
        relations: Some(&rel),
        target: app.current_target(),
        revision: app.revision,
        parts_selected: 0,
        show_empty: false,
        stale: Some(&stale),
    };
    layers_tree::rows(&env, &mut view)
        .iter()
        .map(|r| r.key.clone())
        .collect()
}

#[cfg(test)]
pub(crate) use crate::e2e_session::{private_config, session_with};

/// Draw frames until the collection browser has finished reading its folders
/// on its worker thread: the catalog and the source list are both in, nothing
/// is pending, and that holds for a few frames in a row (the browser asks for
/// the source list only after the catalog arrives, and switches its controls
/// off while any read is pending).
pub(crate) fn waits_for_library_read(ctx: &egui::Context, app: &mut App) -> Result<(), String> {
    let mut steady = 0;
    let settled = waits_until(ctx, app, |app| {
        let done = app.library.catalog.is_some()
            && app.library.sources.is_some()
            && app.library.pending.is_none();
        steady = if done { steady + 1 } else { 0 };
        steady >= 3
    });
    if settled {
        Ok(())
    } else {
        Err("the collection browser never finished reading".into())
    }
}

/// Where a world point sits on screen on the active tab canvas.
pub(crate) fn canvas_screen(app: &App, world: pcbcraft_geom::Point) -> egui::Pos2 {
    if app.tab == Tab::Pcb {
        app.pcb.screen(world, app.canvas_rect)
    } else {
        app.schematic.screen(world, app.canvas_rect)
    }
}

/// Drag a selection box on the canvas so it covers the world rectangle from `lo` to `hi`.
pub(crate) fn box_select_by_drag(
    ctx: &egui::Context,
    app: &mut App,
    lo: pcbcraft_geom::Point,
    hi: pcbcraft_geom::Point,
) -> Result<(), String> {
    use crate::canvas::gestures::Hit;
    let zoom = if app.tab == Tab::Pcb {
        app.pcb.zoom
    } else {
        app.schematic.zoom
    };
    let empty = |app: &App, p: pcbcraft_geom::Point| matches!(app.hit_at(p, zoom), Hit::Empty);
    let mut from_world = lo;
    if !empty(app, from_world) {
        // Start northwest of the target rect so the drag diagonal covers lo..hi.
        from_world = (0..24)
            .find_map(|i| {
                let d = i as f64 * 1.5;
                let p = pcbcraft_geom::Point::new(lo.x - d, lo.y - d);
                empty(app, p).then_some(p)
            })
            .ok_or("no empty canvas spot to start a selection box")?;
    }
    let from = canvas_screen(app, from_world);
    let to = canvas_screen(app, hi);
    if !app.canvas_rect.contains(from) || !app.canvas_rect.contains(to) {
        return Err("the selection box corners must sit on the canvas".into());
    }
    for _ in 0..2 {
        frame(
            ctx,
            app,
            vec![egui::Event::PointerMoved(from)],
            egui::Modifiers::NONE,
        );
    }
    frame(
        ctx,
        app,
        vec![
            egui::Event::PointerMoved(from),
            egui::Event::PointerButton {
                pos: from,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ],
        egui::Modifiers::NONE,
    );
    for step in 1..=6 {
        let at = from + (to - from) * (step as f32 / 8.0);
        frame(
            ctx,
            app,
            vec![egui::Event::PointerMoved(at)],
            egui::Modifiers::NONE,
        );
    }
    frame(
        ctx,
        app,
        vec![
            egui::Event::PointerMoved(to),
            egui::Event::PointerButton {
                pos: to,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ],
        egui::Modifiers::NONE,
    );
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    Ok(())
}

/// Count line segments on the board canvas in one colour. Dashed copper draws
/// many segments; solid copper draws one per run.
pub(crate) fn board_line_segment_count(
    app: &App,
    output: &egui::FullOutput,
    rgb: [u8; 3],
) -> usize {
    fn near(c: egui::Color32, rgb: [u8; 3]) -> bool {
        let [r, g, b, a] = c.to_srgba_unmultiplied();
        let close = |x: u8, y: u8| x.abs_diff(y) <= 3;
        a > 0 && close(r, rgb[0]) && close(g, rgb[1]) && close(b, rgb[2])
    }
    let canvas = app.canvas_rect;
    let corner = |x: f64, y: f64| app.pcb.screen(pcbcraft_geom::Point::new(x, y), canvas);
    let board = Rect::from_two_pos(
        corner(0.0, 0.0),
        corner(app.project.board.width, app.project.board.height),
    );
    output
        .shapes
        .iter()
        .filter(|clipped| {
            if let egui::Shape::LineSegment { stroke, points } = &clipped.shape {
                board.contains(points[0]) && near(stroke.color, rgb)
            } else {
                false
            }
        })
        .count()
}

/// Filled circles on the Manufacture plot canvas in one colour (RGB within three steps).
///
/// Stories only: the plot viewer records its canvas rectangle in test builds alone.
#[cfg(test)]
pub(crate) fn plot_canvas_filled_circles(
    ctx: &egui::Context,
    app: &mut App,
    rgb: [u8; 3],
) -> Result<usize, String> {
    // Paint first: the canvas rect must belong to the frame whose shapes are counted.
    let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
    let rect = app
        .plot_viewer
        .test_canvas_rect()
        .ok_or_else(|| "the plot canvas should have a size".to_string())?;
    fn near(c: egui::Color32, rgb: [u8; 3]) -> bool {
        let [r, g, b, a] = c.to_srgba_unmultiplied();
        let close = |x: u8, y: u8| x.abs_diff(y) <= 3;
        a > 0 && close(r, rgb[0]) && close(g, rgb[1]) && close(b, rgb[2])
    }
    fn walk(shape: &egui::Shape, rect: Rect, rgb: [u8; 3], n: &mut usize) {
        match shape {
            egui::Shape::Vec(inner) => inner.iter().for_each(|s| walk(s, rect, rgb, n)),
            egui::Shape::Circle(c) if near(c.fill, rgb) && rect.contains(c.center) => *n += 1,
            _ => {}
        }
    }
    let mut n = 0;
    for clipped in &output.shapes {
        walk(&clipped.shape, rect, rgb, &mut n);
    }
    Ok(n)
}

/// Alpha of every line, outline or text painted inside the board on the Layout canvas in one
/// colour (red, green and blue within three steps of `rgb`). Each entry is one
/// painted mark, so a story can count what a person would see and how strongly.
pub(crate) fn canvas_marks_of(app: &App, output: &egui::FullOutput, rgb: [u8; 3]) -> Vec<u8> {
    fn near(c: egui::Color32, rgb: [u8; 3]) -> Option<u8> {
        let [r, g, b, a] = c.to_srgba_unmultiplied();
        let close = |x: u8, y: u8| x.abs_diff(y) <= 3;
        (a > 0 && close(r, rgb[0]) && close(g, rgb[1]) && close(b, rgb[2])).then_some(a)
    }
    fn walk(shape: &egui::Shape, board: Rect, rgb: [u8; 3], out: &mut Vec<u8>) {
        match shape {
            egui::Shape::Vec(inner) => inner.iter().for_each(|s| walk(s, board, rgb, out)),
            egui::Shape::Path(path) => {
                if let egui::epaint::ColorMode::Solid(c) = path.stroke.color
                    && path.points.first().is_some_and(|p| board.contains(*p))
                {
                    out.extend(near(c, rgb));
                }
            }
            egui::Shape::LineSegment { stroke, points } if board.contains(points[0]) => {
                out.extend(near(stroke.color, rgb));
            }
            egui::Shape::Text(text) if board.contains(text.pos) => {
                out.extend(near(text.fallback_color, rgb));
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    let canvas = app.canvas_rect;
    let corner = |x: f64, y: f64| app.pcb.screen(pcbcraft_geom::Point::new(x, y), canvas);
    let board = Rect::from_two_pos(
        corner(0.0, 0.0),
        corner(app.project.board.width, app.project.board.height),
    );
    for clipped in &output.shapes {
        walk(&clipped.shape, board, rgb, &mut out);
    }
    out
}

/// Runs one engine command on the shared session without refreshing the app view.
///
/// Stories use this to mimic another client changing the design while the UI
/// still holds an older revision.
pub(crate) fn edit_session_without_refresh(
    app: &App,
    command: &str,
    params: serde_json::Value,
) -> Result<(), String> {
    app.session
        .lock()
        .map_err(|_| "session is busy".to_owned())?
        .execute(command, params, None)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Sorted entry names in the real settings folder when the environment names one.
pub(crate) fn real_settings_names() -> Result<Option<Vec<String>>, String> {
    let folder = match pcbcraft_engine::user_config::UserConfig::from_environment().folder() {
        Some(folder) => folder.to_path_buf(),
        None => return Ok(None),
    };
    let entries = match std::fs::read_dir(&folder) {
        Ok(entries) => entries,
        Err(_) => return Ok(None),
    };
    let mut names: Vec<String> = Vec::new();
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(_) => continue,
        };
        names.push(entry.file_name().to_string_lossy().into_owned());
    }
    names.sort();
    Ok(Some(names))
}

#[test]
fn nested_tall_scopes_restore_outer_mode_after_inner_drop() {
    TALL_SCREEN.with(|t| t.set(false));
    let _outer = TallScope::enter();
    {
        let _inner = TallScope::enter();
        assert!(TALL_SCREEN.with(std::cell::Cell::get));
    }
    assert!(
        TALL_SCREEN.with(std::cell::Cell::get),
        "dropping the inner scope should leave tall mode on for the outer scope"
    );
}

#[test]
fn nested_tall_scopes_turn_tall_off_after_outer_drop() {
    TALL_SCREEN.with(|t| t.set(false));
    {
        let outer = TallScope::enter();
        {
            let _inner = TallScope::enter();
        }
        assert!(TALL_SCREEN.with(std::cell::Cell::get));
        drop(outer);
    }
    assert!(
        !TALL_SCREEN.with(std::cell::Cell::get),
        "dropping the outer scope should turn tall mode off"
    );
}

#[cfg(test)]
mod paints_text_in_dialog_doc {
    fn rustdoc() -> Result<String, String> {
        let source = include_str!("support.rs");
        let marker = "pub(crate) fn paints_text_in_dialog";
        let fn_pos = source
            .find(marker)
            .ok_or_else(|| format!("missing {marker}"))?;
        let before_fn = &source[..fn_pos];
        let mut lines: Vec<&str> = Vec::new();
        for line in before_fn.lines().rev() {
            let trimmed = line.trim();
            if trimmed.starts_with("///") {
                lines.push(trimmed);
            } else if trimmed.is_empty() {
                continue;
            } else {
                break;
            }
        }
        if lines.is_empty() {
            return Err("paints_text_in_dialog should have a rustdoc block".into());
        }
        lines.reverse();
        Ok(lines.join("\n"))
    }

    #[test]
    fn doc_says_match_is_by_position_not_paint_layer() -> Result<(), String> {
        let doc = rustdoc()?;
        assert!(
            doc.contains("position")
                && doc.contains("paint layer")
                && doc.contains("not paint layer"),
            "the rustdoc should say matching is by position, not paint layer: {doc}"
        );
        Ok(())
    }

    #[test]
    fn doc_says_callers_pass_text_background_cannot_also_show() -> Result<(), String> {
        let doc = rustdoc()?;
        assert!(
            doc.contains("Callers") && doc.contains("background"),
            "the rustdoc should tell callers to pass text the background cannot also paint: {doc}"
        );
        Ok(())
    }
}

fn e2e_story_source(name: &str) -> Result<String, String> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src/e2e")
        .join(name);
    std::fs::read_to_string(path).map_err(|e| e.to_string())
}

#[test]
fn one_shared_helper_returns_visible_layout_tree_row_keys() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    assert!(
        app.tool_call("sample_design", json!({})),
        "sample_design should load"
    );
    app.change_tab(Tab::Pcb);
    app.refresh();
    let keys = layout_tree_row_keys(&app);
    assert!(!keys.is_empty(), "the layout tree lists rows");
    assert!(
        keys.iter().any(|k| k == "root"),
        "the board row is visible: {keys:?}"
    );
    assert!(
        keys.iter().any(|k| k.starts_with("side:top")),
        "a top side row is visible: {keys:?}"
    );
    Ok(())
}

#[test]
fn layers_story_uses_shared_helper_not_local_copy() -> Result<(), String> {
    let source = e2e_story_source("layers.rs")?;
    assert!(
        !source.contains("fn layout_tree_row_keys("),
        "layers.rs should not define its own layout_tree_row_keys"
    );
    assert!(
        source.contains("layout_tree_row_keys(&app)"),
        "layers.rs should call the shared layout_tree_row_keys helper"
    );
    Ok(())
}

#[test]
fn artifact_rows_story_uses_shared_helper_not_local_copy() -> Result<(), String> {
    let source = e2e_story_source("artifact_rows.rs")?;
    assert!(
        !source.contains("fn tree_rows("),
        "artifact_rows.rs should not define a local tree_rows helper"
    );
    assert!(
        source.contains("layout_tree_row_keys(&app)"),
        "artifact_rows.rs should call the shared layout_tree_row_keys helper"
    );
    Ok(())
}

/// Recents and other host files stay in each test's own folder and never touch
/// the machine's real settings directory.
#[test]
fn test_run_does_not_touch_the_real_config_dir() -> Result<(), String> {
    let before = real_settings_names()?;
    let (config, _folder) = private_config("config-dir-sentinel")?;
    pcbcraft_engine::recents::record_recent_path(&config, "/tmp/example.pcbcraft");
    assert_eq!(
        real_settings_names()?,
        before,
        "the real settings folder gained nothing while a test used its own config"
    );
    Ok(())
}
