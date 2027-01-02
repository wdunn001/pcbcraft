//! List, tree and finding rows: the repeating rows of lists, trees and checks.
//!
//! Context: design system 5.7 and 5.8. Rows paint their own background, a 55
//! percent `line` divider, and lay content out through closures or fixed cells.
//! Local rules: state shows by shape and text as well as colour. Row heights are
//! 36, 28 and 48.
//!
//! # Dependencies
//! - crates/text/src/lib.rs
//! - crates/ui-egui/src/theme.rs
//! - crates/ui-egui/src/ui_kit/button.rs
//! - crates/ui-egui/src/ui_kit/chip.rs
//! - crates/ui-egui/src/ui_kit/icons.rs
//!
//! # Do not
//! - Draw a row's selected state anywhere but here.
use super::button::{self, Size};
use super::chip;
use super::icons::{self, ICON_SIZE, Icon};
use crate::fonts::{self, Role};
use crate::theme::{self, Tokens};
use egui::{
    Color32, CornerRadius, Id, Layout, Rect, Response, Sense, Stroke, Ui, Vec2, WidgetInfo,
    WidgetType, pos2,
};

/// Height of a list row.
pub const LIST_ROW_HEIGHT: f32 = 36.0;
/// Height of a tree row.
pub const TREE_ROW_HEIGHT: f32 = 28.0;
/// Height of a finding row.
pub const FINDING_ROW_HEIGHT: f32 = 48.0;
/// Height of a compact finding row.
pub const FINDING_COMPACT_HEIGHT: f32 = 36.0;
/// Height of an Output tab log line.
pub const OUTPUT_LOG_ROW_HEIGHT: f32 = 36.0;
/// Extra height when Show, Hide and Mute sit on their own line under the text.
const FINDING_ACTIONS_BAND: f32 = 32.0;
/// Indent per tree level.
pub const TREE_INDENT: f32 = 16.0;
/// Width of the lock cell and the eye cell.
pub const CELL: f32 = 24.0;

fn paint_row_background(ui: &Ui, rect: Rect, selected: bool, hovered: bool, t: &Tokens) {
    let painter = ui.painter();
    if selected {
        painter.rect_filled(rect, 0.0, t.copper_tint);
        painter.rect_filled(
            Rect::from_min_size(rect.min, Vec2::new(3.0, rect.height())),
            0.0,
            t.copper,
        );
    } else if hovered {
        painter.rect_filled(rect, 0.0, t.raised);
    }
}

fn divider(ui: &Ui, rect: Rect, t: &Tokens) {
    ui.painter().hline(
        rect.x_range(),
        rect.max.y - 0.5,
        Stroke::new(theme::BORDER, t.line.gamma_multiply(0.55)),
    );
}

/// A 36 high list row with free content.
///
/// Why: lists of parts, files and outputs share hover, selection and divider.
///
/// # Rules
/// - `name` is the accessible name; `selected` draws the copper tint and bar.
/// - Content runs left to right, vertically centred, inset 12 on both sides.
///
/// # Do not
/// - Put a primary button in a row.
pub fn list_row(
    ui: &mut Ui,
    selected: bool,
    name: &str,
    tip: &str,
    content: impl FnOnce(&mut Ui),
) -> Response {
    list_row_high(ui, LIST_ROW_HEIGHT, selected, name, tip, content)
}

/// A list row of any height that is one of the design's row heights (36 or 48).
///
/// Why: a row with a name and a line of detail under it needs 48 where a plain row
/// needs 36; both share hover, selection and divider.
///
/// # Rules
/// - Same rules as [`list_row`].
///
/// # Do not
/// - Pass a height the design system does not name.
pub fn list_row_high(
    ui: &mut Ui,
    height: f32,
    selected: bool,
    name: &str,
    tip: &str,
    content: impl FnOnce(&mut Ui),
) -> Response {
    let (rect, response) = row_frame(ui, height, selected, name);
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(Vec2::new(12.0, 0.0)))
            .layout(Layout::left_to_right(egui::Align::Center)),
    );
    content(&mut child);
    super::focus::focus_ring(ui, &response, 0);
    response.on_hover_text(tip)
}

/// Allocate a row, name it for screen readers and paint its background and divider.
fn row_frame(ui: &mut Ui, height: f32, selected: bool, name: &str) -> (Rect, Response) {
    let t = theme::tokens(ui.ctx());
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::click());
    response
        .widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, true, selected, name));
    paint_row_background(ui, rect, selected, response.hovered(), &t);
    divider(ui, rect, &t);
    (rect, response)
}

/// Height of a table header row.
pub const TABLE_HEAD_HEIGHT: f32 = 32.0;

/// Split `total` points into columns in the proportion of `weights`.
///
/// Why: a table header and its rows must cut the width the same way.
pub fn column_widths(total: f32, weights: &[f32]) -> Vec<f32> {
    let sum: f32 = weights.iter().sum();
    if sum <= 0.0 {
        return vec![0.0; weights.len()];
    }
    weights.iter().map(|w| total * w / sum).collect()
}

/// The header row of a table: caption text over each column and a rule under it.
///
/// Why: file lists and rule lists read as tables with the same head.
///
/// # Rules
/// - `labels` and `weights` have one entry per column; the columns match [`table_row`].
///
/// # Do not
/// - Make the head clickable; sorting is not part of the design.
pub fn table_head(ui: &mut Ui, weights: &[f32], labels: &[&str]) {
    let t = theme::tokens(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), TABLE_HEAD_HEIGHT),
        Sense::hover(),
    );
    let inner = rect.shrink2(Vec2::new(12.0, 0.0));
    let widths = column_widths(inner.width(), weights);
    let mut x = inner.min.x;
    for (label, width) in labels.iter().zip(widths) {
        let galley =
            ui.painter()
                .layout_no_wrap(label.to_uppercase(), fonts::Role::Caption.font(), t.muted);
        ui.painter().galley(
            pos2(x, rect.center().y - galley.size().y / 2.0),
            galley,
            t.muted,
        );
        x += width;
    }
    ui.painter().hline(
        rect.x_range(),
        rect.max.y - 0.5,
        Stroke::new(theme::BORDER, t.line),
    );
}

/// A 36 high table row: the cells of `content` sit in the columns of `weights`.
///
/// Why: the Project files table and any later table share the row look of lists.
///
/// # Rules
/// - `content` runs once per column with the cell's ui and the column index; the cell is
///   left to right and vertically centred.
/// - `name` is the accessible name of the row.
///
/// # Do not
/// - Put a primary button in a row.
pub fn table_row(
    ui: &mut Ui,
    selected: bool,
    name: &str,
    tip: &str,
    weights: &[f32],
    mut content: impl FnMut(&mut Ui, usize),
) -> Response {
    let (rect, response) = row_frame(ui, LIST_ROW_HEIGHT, selected, name);
    let widths = column_widths(rect.width() - 24.0, weights);
    let mut x = rect.min.x + 12.0;
    for (index, width) in widths.into_iter().enumerate() {
        let cell = Rect::from_min_size(
            pos2(x, rect.min.y),
            Vec2::new((width - 8.0).max(0.0), LIST_ROW_HEIGHT),
        );
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(cell)
                .layout(Layout::left_to_right(egui::Align::Center)),
        );
        content(&mut child, index);
        x += width;
    }
    super::focus::focus_ring(ui, &response, 0);
    response.on_hover_text(tip)
}

/// What a tree row shows.
#[derive(Clone, Debug)]
pub struct TreeRow<'a> {
    /// Indent level, 0 for a top row.
    pub depth: usize,
    /// `Some(open)` for a row with children, `None` for a leaf.
    pub expanded: Option<bool>,
    /// Colour swatch before the name (layer and net colours).
    pub swatch: Option<Color32>,
    /// Kind icon before the name, used when there is no swatch.
    pub icon: Option<Icon>,
    /// The name.
    pub name: &'a str,
    /// Count at the right, drawn in Mono.
    pub count: Option<String>,
    /// `Some(locked)` shows the lock cell.
    pub locked: Option<bool>,
    /// `Some(visible)` shows the eye cell.
    pub visible: Option<bool>,
    /// The row is the current selection.
    pub selected: bool,
    /// Draw the name and swatch at 45 percent (hidden or empty layer).
    pub dimmed: bool,
}

/// What happened in a tree row this frame.
#[derive(Clone, Debug)]
pub struct TreeRowResponse {
    /// The row itself; `clicked()` selects it.
    pub row: Response,
    /// The chevron was pressed.
    pub toggled: bool,
    /// The lock cell was pressed.
    pub lock_pressed: bool,
    /// The eye cell was pressed.
    pub eye_pressed: bool,
}

/// A 28 high tree row: indent, chevron, swatch or icon, name, count, lock cell, eye cell.
///
/// Why: the Layers tree and the nets list are the centre of the Layout page.
///
/// # Rules
/// - Indent is 16 per level; the chevron cell is 16 wide.
/// - Lock and eye cells are 24 wide and each has its own accessible name and tooltip.
/// - Hidden rows show the crossed eye; dimmed rows draw the name at 45 percent.
///
/// # Dependencies
/// - crates/ui-egui/src/ui_kit/icons.rs
///
/// # Do not
/// - Mutate state; the caller acts on the returned flags.
pub fn tree_row(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    row: &TreeRow<'_>,
) -> TreeRowResponse {
    let t = theme::tokens(ui.ctx());
    let base = Id::new(id_salt);
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), TREE_ROW_HEIGHT),
        Sense::click(),
    );
    response.widget_info(|| {
        WidgetInfo::selected(WidgetType::SelectableLabel, true, row.selected, row.name)
    });
    paint_row_background(ui, rect, row.selected, response.hovered(), &t);
    let fade = if row.dimmed { 0.45 } else { 1.0 };
    let ink = Tokens::faded(t.text, fade);
    let cy = rect.center().y;
    let mut x = rect.min.x + 8.0 + TREE_INDENT * row.depth as f32;
    let mut toggled = false;
    if let Some(open) = row.expanded {
        let cell = Rect::from_min_size(pos2(x, cy - 8.0), Vec2::splat(ICON_SIZE));
        let r = ui.interact(cell, base.with("toggle"), Sense::click());
        r.widget_info(|| {
            WidgetInfo::labeled(
                WidgetType::Button,
                true,
                format!("{} {}", if open { "Collapse" } else { "Expand" }, row.name),
            )
        });
        let icon = if open {
            icons::CHEVRON_DOWN
        } else {
            icons::CHEVRON_RIGHT
        };
        (icon.0)(
            ui.painter(),
            cell,
            if r.hovered() { t.text } else { t.muted },
        );
        toggled = r.clicked();
        r.on_hover_text(if open { "Collapse" } else { "Expand" });
    }
    x += ICON_SIZE + 4.0;
    if let Some(swatch) = row.swatch {
        let s = Rect::from_min_size(pos2(x, cy - 6.0), Vec2::splat(12.0));
        ui.painter()
            .rect_filled(s, CornerRadius::same(3), Tokens::faded(swatch, fade));
        x += 12.0 + 8.0;
    } else if let Some(icon) = row.icon {
        let r = Rect::from_min_size(pos2(x, cy - 8.0), Vec2::splat(ICON_SIZE));
        (icon.0)(ui.painter(), r, Tokens::faded(t.muted, fade));
        x += ICON_SIZE + 8.0;
    }
    let mut right = rect.max.x - 4.0;
    let mut eye_pressed = false;
    if let Some(visible) = row.visible {
        let cell = Rect::from_min_size(
            pos2(right - CELL, rect.min.y),
            Vec2::new(CELL, TREE_ROW_HEIGHT),
        );
        let r = ui.interact(cell, base.with("eye"), Sense::click());
        let label = format!("{} {}", if visible { "Hide" } else { "Show" }, row.name);
        r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label.clone()));
        let icon = if visible { icons::EYE } else { icons::EYE_OFF };
        let c = if r.hovered() { t.text } else { t.muted };
        (icon.0)(
            ui.painter(),
            Rect::from_center_size(cell.center(), Vec2::splat(ICON_SIZE)),
            c,
        );
        eye_pressed = r.clicked();
        r.on_hover_text(if visible {
            "Hide this item"
        } else {
            "Show this item"
        });
        right -= CELL;
    }
    let mut lock_pressed = false;
    if let Some(locked) = row.locked {
        let cell = Rect::from_min_size(
            pos2(right - CELL, rect.min.y),
            Vec2::new(CELL, TREE_ROW_HEIGHT),
        );
        let r = ui.interact(cell, base.with("lock"), Sense::click());
        let label = format!("{} {}", if locked { "Unlock" } else { "Lock" }, row.name);
        r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label.clone()));
        let icon = if locked {
            icons::LOCK
        } else {
            icons::LOCK_OPEN
        };
        let base_colour = if locked { t.text } else { t.muted };
        let c = if r.hovered() {
            t.text
        } else {
            Tokens::faded(base_colour, if locked { 1.0 } else { 0.7 })
        };
        (icon.0)(
            ui.painter(),
            Rect::from_center_size(cell.center(), Vec2::splat(ICON_SIZE)),
            c,
        );
        lock_pressed = r.clicked();
        r.on_hover_text(if locked {
            "Unlock this item"
        } else {
            "Lock this item"
        });
        right -= CELL;
    }
    if let Some(count) = &row.count {
        let galley = ui
            .painter()
            .layout_no_wrap(count.clone(), Role::Mono.font(), t.muted);
        let w = galley.size().x;
        ui.painter().galley(
            pos2(right - 8.0 - w, cy - galley.size().y / 2.0),
            galley,
            t.muted,
        );
        right -= w + 12.0;
    }
    let galley = ui.painter().layout_no_wrap(
        row.name.to_owned(),
        if row.selected {
            Role::Strong.font()
        } else {
            Role::Body.font()
        },
        ink,
    );
    // Clip the name so a long one never runs under the count or cells.
    let clip = Rect::from_min_max(pos2(x, rect.min.y), pos2(right, rect.max.y));
    ui.painter()
        .with_clip_rect(clip.intersect(ui.clip_rect()))
        .galley(pos2(x, cy - galley.size().y / 2.0), galley, ink);
    super::focus::focus_ring(ui, &response, 0);
    TreeRowResponse {
        row: response,
        toggled,
        lock_pressed,
        eye_pressed,
    }
}

/// How serious a finding is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    /// A warning: gold triangle.
    Warning,
    /// An error: red circle.
    Error,
    /// Nothing wrong: green tick.
    Ok,
}

/// Status of one line on the Output tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputLineStatus {
    /// Nothing wrong: green tick.
    Ok,
    /// A warning: gold triangle.
    Warning,
    /// An error: red circle.
    Error,
}

/// One completed run line for [`output_log_row`].
#[derive(Clone, Copy, Debug)]
pub struct OutputLogLine<'a> {
    /// Whole UTC seconds when the run finished.
    pub at_secs: u64,
    /// Row status icon and colour.
    pub status: OutputLineStatus,
    /// Run message shown after the time stamp.
    pub text: &'a str,
}

/// Localized status word for an Output log row icon.
///
/// Why: screen readers need the same status the icon shows, not colour alone.
pub fn output_line_status_label(status: OutputLineStatus) -> String {
    match status {
        OutputLineStatus::Ok => pcbcraft_text::t!("checks.pin_matrix.level.ok"),
        OutputLineStatus::Warning => pcbcraft_text::t!("rules.dialog.word.warning"),
        OutputLineStatus::Error => pcbcraft_text::t!("rules.dialog.word.error"),
    }
}

/// Accessible name for an Output log row: status, time, then message.
///
/// Why: the painted stamp and icon must be announced together with the run text.
pub fn output_log_line_accessible_name(line: &OutputLogLine<'_>) -> String {
    let status = output_line_status_label(line.status);
    let time = output_line_time_hhmm(line.at_secs);
    format!("{status} {time} {}", line.text)
}

/// Format whole UTC seconds as `HH:MM` for an Output log stamp.
///
/// Why: the sheet shows a short clock time without pulling in a calendar library.
pub fn output_line_time_hhmm(secs: u64) -> String {
    let in_day = secs % 86_400;
    let hour = in_day / 3600;
    let minute = (in_day % 3600) / 60;
    format!("{hour:02}:{minute:02}")
}

/// An Output tab log line: status icon, `HH:MM` stamp and muted message.
///
/// Why: fabrication runs read like check rows, not plain labels.
///
/// # Rules
/// - 36 high, 12 side padding, icon then Mono time then caption text.
/// - A message wider than the row ends with an ellipsis at the right edge.
/// - Status is shown by icon shape, not colour alone.
///
/// # Do not
/// - Omit the time or the icon; every line has both.
pub fn output_log_row(ui: &mut Ui, line: &OutputLogLine<'_>) -> Response {
    let t = theme::tokens(ui.ctx());
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), OUTPUT_LOG_ROW_HEIGHT),
        Sense::hover(),
    );
    let accessible_name = output_log_line_accessible_name(line);
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &accessible_name));
    divider(ui, rect, &t);
    let (icon, colour) = match line.status {
        OutputLineStatus::Warning => (icons::WARNING, t.gold),
        OutputLineStatus::Error => (icons::ERROR, t.red),
        OutputLineStatus::Ok => (icons::OK, t.mask),
    };
    let icon_rect = Rect::from_min_size(
        pos2(rect.min.x + 12.0, rect.center().y - ICON_SIZE / 2.0),
        Vec2::splat(ICON_SIZE),
    );
    (icon.0)(ui.painter(), icon_rect, colour);
    let time = output_line_time_hhmm(line.at_secs);
    let time_galley = ui
        .painter()
        .layout_no_wrap(time, Role::Mono.font(), t.muted);
    let time_x = icon_rect.max.x + 8.0;
    ui.painter().galley(
        pos2(time_x, rect.center().y - time_galley.size().y / 2.0),
        time_galley,
        t.muted,
    );
    let text_x = time_x + 44.0;
    let text_right = rect.max.x - 12.0;
    let room = (text_right - text_x).max(0.0);
    let mut job = egui::text::LayoutJob::simple_singleline(
        line.text.to_owned(),
        Role::Caption.font(),
        t.muted,
    );
    if room > 0.0 {
        job.wrap = egui::text::TextWrapping::truncate_at_width(room);
    }
    let text_galley = ui.painter().layout_job(job);
    let message_clip = Rect::from_min_max(pos2(text_x, rect.min.y), pos2(text_right, rect.max.y));
    ui.painter()
        .with_clip_rect(message_clip.intersect(ui.clip_rect()))
        .galley(
            pos2(text_x, rect.center().y - text_galley.size().y / 2.0),
            text_galley,
            t.muted,
        );
    response.on_hover_text(line.text)
}

/// What a finding row shows.
#[derive(Clone, Debug)]
pub struct Finding<'a> {
    /// How serious it is.
    pub severity: Severity,
    /// One strong line ("VCC is not fully routed").
    pub title: &'a str,
    /// Muted detail (where, which layer); drawn on the same line in the compact variant.
    pub detail: &'a str,
    /// Mono chip for the net or part.
    pub chip: Option<&'a str>,
    /// The row is the current selection.
    pub selected: bool,
    /// The 36 high one-line variant used in the bottom sheet.
    pub compact: bool,
    /// Show, Hide and Mute on a second line when the row is too narrow for one.
    pub stack_actions: bool,
}

/// What happened in a finding row this frame.
#[derive(Clone, Debug)]
pub struct FindingResponse {
    /// The row; `clicked()` selects it.
    pub row: Response,
    /// Show was pressed.
    pub show: bool,
    /// Hide was pressed.
    pub hide: bool,
    /// Mute was pressed.
    pub mute: bool,
}

/// A finding row: severity icon, strong title, muted detail, chip, Show, Hide, Mute.
///
/// Why: check results read the same in the sheet and on a page.
///
/// # Rules
/// - 48 high, or 36 compact with one line, or the same plus 32 points when
///   [`Finding::stack_actions`] is set.
/// - Severity is shown by icon shape and by the title text, never by colour alone.
///
/// # Dependencies
/// - crates/ui-egui/src/ui_kit/button.rs
/// - crates/ui-egui/src/ui_kit/chip.rs
///
/// # Do not
/// - Hide the Show, Hide and Mute actions; every finding has all three.
pub fn finding_row(ui: &mut Ui, finding: &Finding<'_>) -> FindingResponse {
    let t = theme::tokens(ui.ctx());
    let text_height = if finding.compact {
        FINDING_COMPACT_HEIGHT
    } else {
        FINDING_ROW_HEIGHT
    };
    let height = if finding.stack_actions {
        text_height + FINDING_ACTIONS_BAND
    } else {
        text_height
    };
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::click());
    response.widget_info(|| {
        WidgetInfo::selected(
            WidgetType::SelectableLabel,
            true,
            finding.selected,
            finding.title,
        )
    });
    paint_row_background(ui, rect, finding.selected, response.hovered(), &t);
    divider(ui, rect, &t);
    let (icon, colour) = match finding.severity {
        Severity::Warning => (icons::WARNING, t.gold),
        Severity::Error => (icons::ERROR, t.red),
        Severity::Ok => (icons::OK, t.mask),
    };
    let text_band = if finding.stack_actions {
        Rect::from_min_max(rect.min, pos2(rect.max.x, rect.min.y + text_height))
    } else {
        rect
    };
    let icon_rect = Rect::from_min_size(
        pos2(
            text_band.min.x + 12.0,
            text_band.center().y - ICON_SIZE / 2.0,
        ),
        Vec2::splat(ICON_SIZE),
    );
    (icon.0)(ui.painter(), icon_rect, colour);
    let draw_actions = |actions_ui: &mut Ui, include_chip: bool, left_to_right: bool| {
        actions_ui.spacing_mut().item_spacing.x = 4.0;
        let mut press_show = false;
        let mut press_hide = false;
        let mut press_mute = false;
        let mut add = |actions_ui: &mut Ui, left_to_right: bool| {
            if left_to_right {
                press_show = button::secondary_button(
                    actions_ui,
                    None,
                    "Show",
                    "Select the item on the board",
                    Size::Small,
                    true,
                )
                .clicked();
                press_hide = button::ghost_button(
                    actions_ui,
                    None,
                    "Hide",
                    "Take this finding out of the list",
                    Size::Small,
                    true,
                )
                .clicked();
                press_mute = button::ghost_button(
                    actions_ui,
                    None,
                    "Mute",
                    "Stop reporting this finding until the next run",
                    Size::Small,
                    true,
                )
                .clicked();
            } else {
                press_mute = button::ghost_button(
                    actions_ui,
                    None,
                    "Mute",
                    "Stop reporting this finding until the next run",
                    Size::Small,
                    true,
                )
                .clicked();
                press_hide = button::ghost_button(
                    actions_ui,
                    None,
                    "Hide",
                    "Take this finding out of the list",
                    Size::Small,
                    true,
                )
                .clicked();
                press_show = button::secondary_button(
                    actions_ui,
                    None,
                    "Show",
                    "Select the item on the board",
                    Size::Small,
                    true,
                )
                .clicked();
            }
        };
        add(actions_ui, left_to_right);
        if include_chip && let Some(text) = finding.chip {
            actions_ui.add_space(8.0);
            chip::chip(actions_ui, text, "The net or part this finding is about");
        }
        (press_show, press_hide, press_mute)
    };
    let (show, hide, mute, used) = if finding.stack_actions {
        let action_rect = Rect::from_min_max(pos2(rect.min.x, text_band.max.y), rect.max);
        let mut actions = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(action_rect.shrink2(Vec2::new(12.0, 0.0)))
                .layout(Layout::left_to_right(egui::Align::Center)),
        );
        let acts = draw_actions(&mut actions, false, true);
        (acts.0, acts.1, acts.2, 0.0)
    } else {
        let mut actions = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect.shrink2(Vec2::new(12.0, 0.0)))
                .layout(Layout::right_to_left(egui::Align::Center)),
        );
        let acts = draw_actions(&mut actions, true, false);
        (acts.0, acts.1, acts.2, actions.min_rect().width())
    };
    let text_rect = Rect::from_min_max(
        pos2(text_band.min.x + 12.0 + ICON_SIZE + 8.0, text_band.min.y),
        pos2(text_band.max.x - 12.0 - used - 8.0, text_band.max.y),
    );
    let mut text_ui = ui.new_child(egui::UiBuilder::new().max_rect(text_rect).layout(
        if finding.compact {
            Layout::left_to_right(egui::Align::Center)
        } else {
            Layout::top_down(egui::Align::Min)
        },
    ));
    text_ui.set_clip_rect(text_rect.intersect(ui.clip_rect()));
    if !finding.compact {
        text_ui.add_space(5.0);
    }
    text_ui.spacing_mut().item_spacing = Vec2::new(8.0, 0.0);
    text_ui.add(egui::Label::new(fonts::strong(finding.title).color(t.text)).truncate());
    // Before the detail, which takes the rest of a narrow line.
    if finding.stack_actions
        && let Some(text) = finding.chip
    {
        chip::chip(&mut text_ui, text, "The net or part this finding is about");
    }
    text_ui
        .add(egui::Label::new(fonts::text(Role::Body, finding.detail).color(t.muted)).truncate());
    FindingResponse {
        row: response,
        show,
        hide,
        mute,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_kit::testing::{context, frame};

    /// List rows are 36 high, tree rows 28, finding rows 48 and 36 compact.
    #[test]
    fn row_heights() {
        let ctx = context(true);
        let mut got = Vec::new();
        frame(&ctx, vec![], |ui| {
            got.push(
                list_row(ui, false, "R1", "Select R1", |ui| {
                    ui.label("R1");
                })
                .rect
                .height(),
            );
            let row = TreeRow {
                depth: 0,
                expanded: None,
                swatch: None,
                icon: None,
                name: "Pads",
                count: None,
                locked: None,
                visible: None,
                selected: false,
                dimmed: false,
            };
            got.push(tree_row(ui, "t", &row).row.rect.height());
            let f = Finding {
                severity: Severity::Warning,
                title: "VCC is not routed",
                detail: "Top copper",
                chip: Some("VCC"),
                selected: false,
                compact: false,
                stack_actions: false,
            };
            got.push(finding_row(ui, &f).row.rect.height());
            got.push(
                finding_row(ui, &Finding { compact: true, ..f })
                    .row
                    .rect
                    .height(),
            );
            got.push(
                finding_row(
                    ui,
                    &Finding {
                        compact: true,
                        stack_actions: true,
                        ..f
                    },
                )
                .row
                .rect
                .height(),
            );
        });
        assert_eq!(got, vec![36.0, 28.0, 48.0, 36.0, 68.0]);
    }

    /// Output log stamps use whole UTC seconds modulo a day.
    #[test]
    fn output_line_time_formats_as_hhmm() {
        assert_eq!(output_line_time_hhmm(0), "00:00");
        assert_eq!(output_line_time_hhmm(36_600), "10:10");
    }

    fn output_log_accessible_labels(out: &egui::FullOutput) -> Vec<String> {
        out.platform_output
            .accesskit_update
            .iter()
            .flat_map(|u| u.nodes.iter())
            .filter_map(|(_, n)| n.label().or_else(|| n.value()).map(str::to_owned))
            .collect()
    }

    fn assert_output_log_accessible_name(
        status: OutputLineStatus,
        at_secs: u64,
        text: &str,
    ) -> Result<(), String> {
        use pcbcraft_text::{Catalog, activate};
        use std::sync::Arc;

        let english = Arc::new(Catalog::english());
        activate(&english);
        let line = OutputLogLine {
            at_secs,
            status,
            text,
        };
        let expected = output_log_line_accessible_name(&line);
        let ctx = context(true);
        let out = frame(&ctx, vec![], |ui| {
            output_log_row(ui, &line);
        });
        let names = output_log_accessible_labels(&out);
        let got = names
            .iter()
            .find(|n| n.as_str() == expected)
            .cloned()
            .ok_or_else(|| format!("expected accessible name {expected:?}, got {names:?}"))?;
        let status_word = output_line_status_label(status);
        let time = output_line_time_hhmm(at_secs);
        if !got.contains(&status_word) {
            return Err(format!("name should contain status {status_word:?}: {got}"));
        }
        if !got.contains(&time) {
            return Err(format!("name should contain time {time:?}: {got}"));
        }
        if !got.contains(text) {
            return Err(format!("name should contain message {text:?}: {got}"));
        }
        Ok(())
    }

    /// The ok Output log row names status, time and message for screen readers.
    #[test]
    fn output_log_row_accessible_name_includes_status_time_and_message_for_ok() -> Result<(), String>
    {
        assert_output_log_accessible_name(OutputLineStatus::Ok, 36_600, "Wrote 2 files to /tmp/out")
    }

    /// The warning Output log row names status, time and message for screen readers.
    #[test]
    fn output_log_row_accessible_name_includes_status_time_and_message_for_warning()
    -> Result<(), String> {
        assert_output_log_accessible_name(OutputLineStatus::Warning, 3_600, "Run stopped early")
    }

    /// The error Output log row names status, time and message for screen readers.
    #[test]
    fn output_log_row_accessible_name_includes_status_time_and_message_for_error()
    -> Result<(), String> {
        assert_output_log_accessible_name(OutputLineStatus::Error, 0, "Export failed")
    }

    /// Output status words in accessible names follow the active text catalog.
    #[test]
    fn output_log_row_status_labels_are_localized() -> Result<(), String> {
        use pcbcraft_text::{Catalog, activate};
        use std::sync::Arc;

        let english = Arc::new(Catalog::english());
        activate(&english);
        let warning_en = output_line_status_label(OutputLineStatus::Warning);
        let german = Arc::new(Catalog::for_language("de"));
        activate(&german);
        let warning_de = output_line_status_label(OutputLineStatus::Warning);
        let error_de = output_line_status_label(OutputLineStatus::Error);
        activate(&english);
        if warning_en == warning_de {
            return Err(format!(
                "German warning label should differ from English: {warning_en:?}"
            ));
        }
        if error_de != "Fehler" {
            return Err(format!("German error label should be Fehler: {error_de:?}"));
        }
        Ok(())
    }

    /// An Output log line is 36 high.
    #[test]
    fn output_log_row_height() {
        let ctx = context(true);
        let mut height = 0.0;
        frame(&ctx, vec![], |ui| {
            height = output_log_row(
                ui,
                &OutputLogLine {
                    at_secs: 0,
                    status: OutputLineStatus::Ok,
                    text: "Wrote 2 files to /tmp/out",
                },
            )
            .rect
            .height();
        });
        assert!((height - OUTPUT_LOG_ROW_HEIGHT).abs() <= 0.6);
    }

    /// Eye and lock cells are named for the row and reported when pressed.
    #[test]
    fn tree_cells_have_names_and_report_presses() {
        use crate::ui_kit::testing::click;
        let ctx = context(true);
        let row = TreeRow {
            depth: 1,
            expanded: Some(true),
            swatch: Some(Color32::from_rgb(232, 131, 74)),
            icon: None,
            name: "Top copper",
            count: Some("6".into()),
            locked: Some(false),
            visible: Some(true),
            selected: false,
            dimmed: false,
        };
        let mut rect = Rect::NOTHING;
        let out = frame(&ctx, vec![], |ui| {
            rect = tree_row(ui, "t", &row).row.rect;
        });
        let names: Vec<String> = out
            .platform_output
            .accesskit_update
            .map(|u| {
                u.nodes
                    .iter()
                    .filter_map(|(_, n)| n.label().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        for expected in ["Collapse Top copper", "Hide Top copper", "Lock Top copper"] {
            assert!(
                names.iter().any(|n| n == expected),
                "missing {expected}: {names:?}"
            );
        }
        let eye = pos2(rect.max.x - 4.0 - CELL / 2.0, rect.center().y);
        let mut pressed = false;
        frame(&ctx, click(eye), |ui| {
            pressed = tree_row(ui, "t", &row).eye_pressed;
        });
        assert!(pressed);
    }

    /// Indent grows 16 per level.
    #[test]
    fn indent_is_16_per_level() {
        assert_eq!(TREE_INDENT, 16.0);
    }

    /// A 48 high list row and a table row keep the heights the design names.
    #[test]
    fn tall_and_table_rows_keep_their_heights() {
        let ctx = context(true);
        let mut got = Vec::new();
        frame(&ctx, vec![], |ui| {
            got.push(
                list_row_high(ui, 48.0, false, "a", "tip", |_| {})
                    .rect
                    .height(),
            );
            got.push(
                table_row(ui, false, "b", "tip", &[2.0, 1.0], |ui, i| {
                    ui.label(i.to_string());
                })
                .rect
                .height(),
            );
        });
        assert_eq!(got, vec![48.0, LIST_ROW_HEIGHT]);
    }

    /// Column widths follow the weights and add up to the whole width.
    #[test]
    fn column_widths_split_the_width_by_weight() {
        let widths = column_widths(300.0, &[2.0, 1.0]);
        assert_eq!(widths, vec![200.0, 100.0]);
        assert_eq!(column_widths(100.0, &[0.0]), vec![0.0]);
    }
}
