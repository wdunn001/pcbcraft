//! Read-only fabrication plot viewer: load a folder or zip, overlay layers, measure.
//!
//! # Rules
//! - Load reads a folder through `load_plot_folder` or a zip through `load_plot_zip`.
//! - A failed load clears the package.
//! - Hidden layers stay in the package; drawing and the visible count skip them.
//! - Measure keeps at most two world points; Esc leaves measure mode.
//!
//! # Dependencies
//! - crates/io/src/plot_read.rs
//! - crates/geom/src/lib.rs
//! - crates/text/src/lib.rs
//! - crates/ui-egui/src/a11y.rs
//! - crates/ui-egui/src/workspace.rs

use crate::a11y::Named;
use egui::{Color32, Pos2, Rect, Stroke, Vec2};
use pcbcraft_geom::Point;
use pcbcraft_io::{
    PlotPackage, distance_mm, layer_bounds, load_plot_folder, load_plot_zip, read_bytes,
};
use pcbcraft_text::{Catalog, plural_format, t};

/// Maximum width of the plot folder path field so Load and Clear stay on one row.
const PATH_FIELD_MAX: f32 = 220.0;
/// Layer list column width cap in the loaded-package layout.
const SIDE_LIST_MAX: f32 = 180.0;
/// Aperture list column width cap in the loaded-package layout.
const APERTURE_LIST_MAX: f32 = 200.0;
/// Minimum aperture column width in the side-by-side layout so rows stay readable.
const APERTURE_LIST_MIN: f32 = 130.0;
/// Minimum plot canvas height when a package is loaded.
const CANVAS_MIN_HEIGHT: f32 = 180.0;
/// Load row, optional metadata hint, measure row and spacing above the canvas in the scroll viewport.
const LOADED_CANVAS_CHROME_ABOVE: f32 = 140.0;
/// Maximum plot canvas height in the stacked layout so apertures stay reachable.
const CANVAS_STACK_MAX_HEIGHT: f32 = 280.0;
/// Below this panel width the layer list, canvas and aperture list stack vertically.
const LOADED_STACK_BELOW: f32 = 520.0;
/// Smallest canvas width in the side-by-side layout; must not borrow from the aperture column reserve.
const CANVAS_MIN_WIDTH: f32 = 80.0;

/// Returns the stable egui id for the loaded-package area, as wide as the panel content.
fn plot_panel_id() -> egui::Id {
    egui::Id::new(("manufacture", "plot-panel"))
}

/// Returns the stable egui id for the plot canvas widget.
fn plot_canvas_id() -> egui::Id {
    egui::Id::new(("manufacture", "plot-canvas"))
}

/// Returns the stable egui id for the apertures column layout widget.
fn plot_apertures_column_id() -> egui::Id {
    egui::Id::new(("manufacture", "plot-apertures-column"))
}

/// Horizontal space to leave after the canvas: item gap, separator, item gap, aperture column.
fn aperture_column_reserve_x(ui: &egui::Ui) -> f32 {
    let separator = ui
        .style()
        .separator_style(
            &egui::widget_style::Classes::default(),
            egui::widget_style::WidgetState::default(),
        )
        .spacing;
    APERTURE_LIST_MIN + 2.0 * ui.spacing().item_spacing.x + separator
}

/// Width for the path field from the space left on the load row.
fn path_field_desired_width(available: f32) -> f32 {
    available.clamp(80.0, PATH_FIELD_MAX)
}

/// Width for the plot canvas on a side-by-side row after reserving the aperture column.
fn side_by_side_canvas_width(row_left: f32, aperture_reserve: f32) -> f32 {
    (row_left - aperture_reserve).max(CANVAS_MIN_WIDTH)
}

/// Height for the side-by-side plot canvas from the manufacture centre scroll viewport.
///
/// # Rules
/// - Uses [`egui::Ui::clip_rect`] height minus [`LOADED_CANVAS_CHROME_ABOVE`], not the page cursor.
/// - At least [`CANVAS_MIN_HEIGHT`]; does not grow when the page scrolls.
fn loaded_canvas_height(ui: &egui::Ui) -> f32 {
    (ui.clip_rect().height() - LOADED_CANVAS_CHROME_ABOVE).max(CANVAS_MIN_HEIGHT)
}

/// Canvas height in the stacked layout from space left after the layer list.
fn stacked_canvas_height(available: f32) -> f32 {
    available.clamp(CANVAS_MIN_HEIGHT, CANVAS_STACK_MAX_HEIGHT)
}

/// Camera for the plot canvas: a world centre in millimetres and a zoom.
///
/// # Rules
/// - `screen` and `world` are inverses at the current zoom.
/// - The camera centre maps to the centre of the canvas rect.
#[derive(Clone, Copy)]
struct Camera {
    center: Point,
    zoom: f32,
}

impl Camera {
    /// Maps a board point (millimetres) to a screen position inside `rect`.
    ///
    /// # Rules
    /// - Pure; the camera centre maps to the centre of `rect` at the current zoom.
    /// - Y is not flipped: a larger world y moves down the canvas.
    ///
    /// # Dependencies
    /// - crates/geom/src/lib.rs
    fn screen(self, p: Point, rect: Rect) -> Pos2 {
        rect.center()
            + Vec2::new(
                (p.x - self.center.x) as f32 * self.zoom,
                (p.y - self.center.y) as f32 * self.zoom,
            )
    }

    /// Maps a screen position inside `rect` back to a board point in millimetres.
    ///
    /// # Rules
    /// - Pure inverse of `screen` at the current zoom.
    ///
    /// # Dependencies
    /// - crates/geom/src/lib.rs
    fn world(self, p: Pos2, rect: Rect) -> Point {
        Point::new(
            self.center.x + (p.x - rect.center().x) as f64 / self.zoom as f64,
            self.center.y + (p.y - rect.center().y) as f64 / self.zoom as f64,
        )
    }
}

/// Viewer state: loaded files, camera and measure mode.
pub struct State {
    /// Folder path typed in the load field.
    pub folder_path: String,
    package: Option<PlotPackage>,
    hidden_layers: Vec<String>,
    measure_mode: bool,
    measure_pts: Vec<Point>,
    /// Set by `ui` when the viewer is drawn, cleared by `end_frame`.
    shown: bool,
    camera: Camera,
    needs_fit: bool,
    /// Canvas size in pixels after the last auto-fit; cleared when the user pans or zooms.
    auto_fit_canvas: Option<(i32, i32)>,
    hint_banner: Option<String>,
    /// When false the Manufacture centre hides the plot viewer card.
    pub(crate) show_preview: bool,
    /// Last canvas rect from `paint_canvas`; set for end-to-end measure clicks.
    #[cfg(test)]
    test_canvas_rect: Option<Rect>,
}

impl Default for State {
    /// Empty viewer: no package, default camera, fit pending.
    fn default() -> Self {
        Self {
            folder_path: String::new(),
            package: None,
            hidden_layers: Vec::new(),
            measure_mode: false,
            measure_pts: Vec::new(),
            shown: false,
            camera: Camera {
                center: Point::new(30.0, 20.0),
                zoom: 8.0,
            },
            needs_fit: true,
            auto_fit_canvas: None,
            hint_banner: None,
            show_preview: true,
            #[cfg(test)]
            test_canvas_rect: None,
        }
    }
}

/// Read plot files from a folder or a zip path on disk.
fn load_plot_path(path: &std::path::Path) -> Result<PlotPackage, String> {
    let zip = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("zip"));
    if zip {
        let bytes = read_bytes(path).map_err(|e| format!("could not read zip: {e}"))?;
        load_plot_zip(&bytes)
    } else {
        load_plot_folder(path)
    }
}

impl State {
    /// Close the frame: a viewer that was not drawn leaves measure mode and
    /// drops its marks. True when that dismissed something.
    pub(crate) fn end_frame(&mut self) -> bool {
        if std::mem::take(&mut self.shown) {
            return false;
        }
        let dropped = self.measure_mode || !self.measure_pts.is_empty();
        self.measure_mode = false;
        self.measure_pts.clear();
        dropped
    }

    /// True when `id` is not in the hidden-layer list.
    pub fn layer_visible(&self, id: &str) -> bool {
        !self.hidden_layers.iter().any(|h| h == id)
    }

    /// Replace the loaded package, as after a successful folder load.
    pub(crate) fn load_package(&mut self, pkg: PlotPackage) {
        self.hidden_layers.clear();
        self.measure_pts.clear();
        self.needs_fit = true;
        self.auto_fit_canvas = None;
        self.hint_banner = pkg.hints.first().map(|h| h.message.clone()).or_else(|| {
            pkg.layers
                .iter()
                .find_map(|l| l.hints.first().map(|h| h.message.clone()))
        });
        self.package = Some(pkg);
    }

    /// Count of loaded layers that `layer_visible` still shows. Tests only.
    #[cfg(test)]
    pub fn visible_layer_count(&self) -> usize {
        self.package
            .as_ref()
            .map(|p| {
                p.layers
                    .iter()
                    .filter(|l| self.layer_visible(&l.id))
                    .count()
            })
            .unwrap_or(0)
    }

    /// Canvas rect after the last `ui` pass; end-to-end tests only.
    #[cfg(test)]
    pub(crate) fn test_canvas_rect(&self) -> Option<Rect> {
        self.test_canvas_rect
    }

    /// Map a board point to screen space for the last canvas rect.
    #[cfg(test)]
    pub(crate) fn screen_at(&self, world: Point, rect: Rect) -> Pos2 {
        self.camera.screen(world, rect)
    }

    /// Whether measure mode is active; end-to-end tests only.
    #[cfg(test)]
    pub(crate) fn measure_active(&self) -> bool {
        self.measure_mode
    }

    /// Plot canvas zoom after the last `ui` pass; end-to-end tests only.
    #[cfg(test)]
    pub(crate) fn test_camera_zoom(&self) -> f32 {
        self.camera.zoom
    }

    /// Plot canvas centre in board millimetres after the last `ui` pass; end-to-end tests only.
    #[cfg(test)]
    pub(crate) fn test_camera_center(&self) -> Point {
        self.camera.center
    }
}

/// Colours used by the plot viewer.
pub struct Theme {
    /// Canvas fill behind the plotted layers.
    pub surface: Color32,
    /// Secondary labels and hints.
    pub muted: Color32,
    /// Measure marks and the measure line.
    pub accent: Color32,
}

/// Status text after a folder load, with the right plural for `layer_count`.
pub fn loaded_layers_message(catalog: &Catalog, layer_count: u64, folder: &str) -> String {
    let count = layer_count.to_string();
    plural_format(
        catalog,
        "manufacture.plot_viewer.loaded",
        layer_count,
        &[("count", &count), ("folder", folder)],
    )
}

/// One drill-tool row in the aperture list for `hit_count` hits.
pub fn drill_tool_message(
    catalog: &Catalog,
    tool_number: u32,
    diameter_mm: f64,
    hit_count: u64,
) -> String {
    let count = hit_count.to_string();
    let diameter = format!("{diameter_mm:.3}");
    let tool = tool_number.to_string();
    plural_format(
        catalog,
        "manufacture.plot_viewer.drill_tool",
        hit_count,
        &[("tool", &tool), ("diameter", &diameter), ("count", &count)],
    )
}

/// Build the plot viewer UI: load button, layer list and canvas.
///
/// # Rules
/// - Load and Clear write `state` and `message` only; they do not edit the project.
/// - With no package loaded the canvas is not drawn.
///
/// # Dependencies
/// - crates/io/src/plot_read.rs
/// - crates/ui-egui/src/workspace.rs
pub fn ui(
    state: &mut State,
    ui: &mut egui::Ui,
    theme: Theme,
    catalog: &Catalog,
    message: &mut String,
    make_dir: &str,
) {
    state.shown = true;
    ui.ctx().input(|i| {
        if i.key_pressed(egui::Key::Escape) && state.measure_mode {
            state.measure_mode = false;
            state.measure_pts.clear();
        }
    });

    ui.horizontal_wrapped(|ui| {
        ui.label(crate::fonts::caption(t!("manufacture.plot_viewer.folder")).color(theme.muted));
        let field_w = path_field_desired_width(ui.available_width());
        let path_response = ui
            .add(
                crate::targets::text_field(&mut state.folder_path)
                    .desired_width(field_w)
                    .hint_text(t!("a11y.path_to_copper_and_drill_files")),
            )
            .named(&t!("a11y.path_to_copper_and_drill_files"))
            .on_hover_text(t!("manufacture.plot_viewer.folder.tip"));
        if path_response.changed() && state.folder_path.trim().is_empty() && !make_dir.is_empty() {
            state.folder_path = make_dir.to_owned();
        }
        if ui
            .button(t!("manufacture.plot_viewer.load"))
            .on_hover_text(t!("manufacture.plot_viewer.load.tip"))
            .clicked()
        {
            let path = std::path::Path::new(state.folder_path.trim());
            match load_plot_path(path) {
                Ok(pkg) => {
                    let count = pkg.layers.len() as u64;
                    *message = loaded_layers_message(catalog, count, state.folder_path.trim());
                    state.load_package(pkg);
                }
                Err(e) => {
                    state.package = None;
                    *message = catalog.format(
                        "manufacture.plot_viewer.load_failed",
                        &[("reason", &e.to_string())],
                    );
                }
            }
        }
        if ui
            .button(t!("manufacture.plot_viewer.clear"))
            .on_hover_text(t!("manufacture.plot_viewer.clear.tip"))
            .clicked()
        {
            state.package = None;
            state.hidden_layers.clear();
            state.measure_pts.clear();
            state.hint_banner = None;
            *message = t!("manufacture.plot_viewer.cleared");
        }
    });

    if let Some(hint) = &state.hint_banner {
        ui.add(egui::Label::new(crate::fonts::caption(hint).color(theme.muted)).wrap());
    }

    ui.horizontal_wrapped(|ui| {
        let measure_label = if state.measure_mode {
            t!("manufacture.plot_viewer.measure.on")
        } else {
            t!("manufacture.plot_viewer.measure")
        };
        if ui
            .selectable_label(state.measure_mode, measure_label)
            .on_hover_text(t!("manufacture.plot_viewer.measure.tip"))
            .clicked()
        {
            state.measure_mode = !state.measure_mode;
            state.measure_pts.clear();
        }
        if ui
            .button(t!("manufacture.plot_viewer.fit_view"))
            .on_hover_text(t!("manufacture.plot_viewer.fit_view.tip"))
            .clicked()
        {
            state.needs_fit = true;
        }
        ui.add(
            egui::Label::new(
                crate::fonts::caption(t!("manufacture.plot_viewer.canvas_hint")).color(theme.muted),
            )
            .wrap(),
        );
    });

    if state.measure_pts.len() == 2 {
        let d = distance_mm(state.measure_pts[0], state.measure_pts[1]);
        let distance = format!("{d:.3}");
        ui.label(catalog.format(
            "manufacture.plot_viewer.distance",
            &[("distance", &distance)],
        ));
    }

    let Some(package) = state.package.clone() else {
        ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
            ui.add(
                egui::Label::new(
                    crate::fonts::caption(t!("manufacture.plot_viewer.empty")).color(theme.muted),
                )
                .wrap(),
            );
        });
        return;
    };

    let panel_w = ui.available_width();
    let stack = panel_w < LOADED_STACK_BELOW;
    if stack {
        let panel_min = ui.cursor().min;
        let block = ui.vertical(|ui| {
            layers_column(ui, state, &package, catalog, theme.muted);
            ui.separator();
            let canvas_h = stacked_canvas_height(ui.available_height());
            canvas_block(ui, state, &package, &theme, panel_w, canvas_h);
            ui.separator();
            apertures_column(ui, state, &package, catalog, theme.muted);
        });
        let panel_rect = Rect::from_min_max(panel_min, block.response.rect.max);
        ui.interact(panel_rect, plot_panel_id(), egui::Sense::hover());
    } else {
        let canvas_h = loaded_canvas_height(ui);
        let panel_rect = Rect::from_min_size(
            ui.available_rect_before_wrap().min,
            egui::vec2(panel_w, canvas_h),
        );
        ui.interact(panel_rect, plot_panel_id(), egui::Sense::hover());
        ui.horizontal_wrapped(|ui| {
            layers_column(ui, state, &package, catalog, theme.muted);
            ui.separator();
            // In a wrapping row `available_width` is the width of a whole new row, not what is
            // left beside the layers column.
            let row_left = ui.available_size_before_wrap().x;
            let canvas_w = side_by_side_canvas_width(row_left, aperture_column_reserve_x(ui));
            canvas_block(ui, state, &package, &theme, canvas_w, canvas_h);
            ui.separator();
            apertures_column(ui, state, &package, catalog, theme.muted);
        });
    }
}

/// Draw the layer checkbox column for a loaded plot package.
///
/// # Rules
/// - Caps width at [`SIDE_LIST_MAX`] so wrapped layouts keep other columns on screen.
fn layers_column(
    ui: &mut egui::Ui,
    state: &mut State,
    package: &PlotPackage,
    catalog: &Catalog,
    muted: Color32,
) {
    ui.vertical(|ui| {
        ui.set_max_width(SIDE_LIST_MAX);
        ui.label(crate::fonts::caption(t!("manufacture.plot_viewer.layers")).color(muted))
            .on_hover_text(t!("manufacture.plot_viewer.layers.tip"));
        for layer in &package.layers {
            let visible = state.layer_visible(&layer.id);
            let label = if visible {
                layer.id.clone()
            } else {
                catalog.format(
                    "manufacture.plot_viewer.layer.hidden",
                    &[("name", &layer.id)],
                )
            };
            let mut show = visible;
            if ui
                .checkbox(&mut show, &label)
                .on_hover_text(t!("manufacture.plot_viewer.layer.tip"))
                .changed()
            {
                if show {
                    state.hidden_layers.retain(|h| h != &layer.id);
                } else if !state.hidden_layers.iter().any(|h| h == &layer.id) {
                    state.hidden_layers.push(layer.id.clone());
                }
            }
        }
    });
}

/// Draw the aperture scroll list and drill-tool table for a loaded package.
///
/// # Rules
/// - Keeps width between [`APERTURE_LIST_MIN`] and [`APERTURE_LIST_MAX`], but never wider than the space left in the row.
fn apertures_column(
    ui: &mut egui::Ui,
    state: &mut State,
    package: &PlotPackage,
    catalog: &Catalog,
    muted: Color32,
) {
    let column = ui.vertical(|ui| {
        let width = ui.available_width().min(APERTURE_LIST_MAX);
        ui.set_max_width(width);
        ui.set_min_width(width.min(APERTURE_LIST_MIN));
        ui.label(crate::fonts::caption(t!("manufacture.plot_viewer.apertures")).color(muted))
            .on_hover_text(t!("manufacture.plot_viewer.apertures.tip"));
        egui::ScrollArea::vertical()
            .max_height(200.0)
            .show(ui, |ui| {
                for layer in &package.layers {
                    if !state.layer_visible(&layer.id) || layer.apertures.is_empty() {
                        continue;
                    }
                    ui.label(egui::RichText::new(&layer.id).weak());
                    for ap in &layer.apertures {
                        let func = ap.function.as_deref().unwrap_or("—");
                        ui.label(t!(
                            "manufacture.plot_viewer.aperture_line",
                            code = ap.code,
                            template = ap.template.as_str(),
                            width = format!("{:.3}", ap.width_mm),
                            height = format!("{:.3}", ap.height_mm),
                            func = func
                        ));
                    }
                }
            });
        ui.add_space(8.0);
        ui.label(crate::fonts::caption(t!("manufacture.plot_viewer.drill_tools")).color(muted))
            .on_hover_text(t!("manufacture.plot_viewer.drill_tools.tip"));
        for tool in &package.drill_tools {
            ui.label(drill_tool_message(
                catalog,
                tool.number,
                tool.diameter_mm,
                tool.hit_count as u64,
            ));
        }
    });
    ui.interact(
        column.response.rect,
        plot_apertures_column_id(),
        egui::Sense::hover(),
    );
}

/// Allocate a fixed-size rect and paint the plot canvas inside it.
///
/// # Rules
/// - Does not use `available_rect_before_wrap`, so side columns are not pushed off screen.
fn canvas_block(
    ui: &mut egui::Ui,
    state: &mut State,
    package: &PlotPackage,
    theme: &Theme,
    width: f32,
    height: f32,
) {
    ui.vertical(|ui| {
        ui.set_min_height(height);
        let w = width.max(80.0);
        let h = height.max(CANVAS_MIN_HEIGHT);
        let (rect, _) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::hover());
        let response = ui.interact(rect, plot_canvas_id(), egui::Sense::click_and_drag());
        response.clone().named(&t!("a11y.plot_viewer_canvas"));
        paint_canvas(ui, state, package, rect, theme, response);
    });
}

/// Draw visible plot layers, pan and zoom, and measure marks on `rect`.
///
/// # Rules
/// - Reads `state` camera, hidden layers and measure points; writes pan, zoom and measure.
/// - Fit uses `layer_bounds` once, then clears `needs_fit` and records the canvas size.
/// - While `auto_fit_canvas` matches the last fit, a canvas resize sets `needs_fit` again.
/// - Middle pan and hover zoom clear `auto_fit_canvas` so resize does not refit.
/// - Hover zoom clears vertical `smooth_scroll_delta` so an outer scroll area does not move.
///
/// # Dependencies
/// - crates/io/src/plot_read.rs
/// - crates/geom/src/lib.rs
fn paint_canvas(
    ui: &mut egui::Ui,
    state: &mut State,
    package: &PlotPackage,
    rect: Rect,
    theme: &Theme,
    response: egui::Response,
) {
    #[cfg(test)]
    {
        state.test_canvas_rect = Some(rect);
    }
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, theme.surface);

    let canvas_size = (rect.width().round() as i32, rect.height().round() as i32);
    if state
        .auto_fit_canvas
        .is_some_and(|last| last != canvas_size)
    {
        state.needs_fit = true;
    }

    if state.needs_fit {
        if let Some((min_x, min_y, max_x, max_y)) = layer_bounds(package) {
            let w = (max_x - min_x).max(1.0);
            let h = (max_y - min_y).max(1.0);
            state.camera.center = Point::new((min_x + max_x) / 2.0, (min_y + max_y) / 2.0);
            let zx = (rect.width() * 0.85) as f64 / w;
            let zy = (rect.height() * 0.85) as f64 / h;
            state.camera.zoom = zx.min(zy) as f32;
        }
        state.needs_fit = false;
        state.auto_fit_canvas = Some(canvas_size);
    }

    if response.dragged_by(egui::PointerButton::Middle) {
        let delta = response.drag_delta();
        state.auto_fit_canvas = None;
        state.camera.center = Point::new(
            state.camera.center.x - delta.x as f64 / state.camera.zoom as f64,
            state.camera.center.y - delta.y as f64 / state.camera.zoom as f64,
        );
    }
    if response.hovered() {
        let scroll = ui.ctx().input(|i| i.smooth_scroll_delta.y);
        if scroll != 0.0 {
            state.auto_fit_canvas = None;
            let factor = (1.0 + scroll * 0.002).clamp(0.2, 5.0);
            state.camera.zoom = (state.camera.zoom * factor).clamp(0.5, 120.0);
            ui.ctx().input_mut(|i| {
                i.smooth_scroll_delta.y = 0.0;
            });
        }
    }

    for layer in &package.layers {
        if !state.layer_visible(&layer.id) {
            continue;
        }
        let color = Color32::from_rgb(layer.color[0], layer.color[1], layer.color[2]);
        let stroke_w = (0.08 * state.camera.zoom).clamp(0.5, 3.0);
        for stroke in &layer.strokes {
            if stroke.points.len() < 2 {
                continue;
            }
            let pts: Vec<Pos2> = stroke
                .points
                .iter()
                .map(|(x, y)| state.camera.screen(Point::new(*x, *y), rect))
                .collect();
            for pair in pts.windows(2) {
                painter.line_segment([pair[0], pair[1]], Stroke::new(stroke_w, color));
            }
        }
        for region in &layer.regions {
            if region.len() < 2 {
                continue;
            }
            let pts: Vec<Pos2> = region
                .iter()
                .map(|(x, y)| state.camera.screen(Point::new(*x, *y), rect))
                .collect();
            for pair in pts.windows(2) {
                painter.line_segment(
                    [pair[0], pair[1]],
                    Stroke::new(stroke_w, color.gamma_multiply(0.7)),
                );
            }
        }
        for flash in &layer.flashes {
            let center = state
                .camera
                .screen(Point::new(flash.x_mm, flash.y_mm), rect);
            let r = (0.15 * state.camera.zoom).clamp(2.0, 12.0);
            if layer.id == "Drill hits" {
                painter.circle_stroke(center, r, Stroke::new(1.5, color));
            } else {
                painter.circle_filled(center, r, color);
            }
        }
    }

    if state.measure_mode
        && response.clicked()
        && let Some(pos) = response.interact_pointer_pos()
    {
        let world = state.camera.world(pos, rect);
        state.measure_pts.push(world);
        if state.measure_pts.len() > 2 {
            state.measure_pts.remove(0);
        }
    }
    if !state.measure_pts.is_empty() {
        for pt in &state.measure_pts {
            let sp = state.camera.screen(*pt, rect);
            painter.circle_filled(sp, 4.0, theme.accent);
        }
        if state.measure_pts.len() == 2 {
            let a = state.camera.screen(state.measure_pts[0], rect);
            let b = state.camera.screen(state.measure_pts[1], rect);
            painter.line_segment([a, b], Stroke::new(1.5, theme.accent));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        APERTURE_LIST_MIN, CANVAS_MIN_HEIGHT, CANVAS_MIN_WIDTH, CANVAS_STACK_MAX_HEIGHT,
        path_field_desired_width, side_by_side_canvas_width, stacked_canvas_height,
    };

    #[test]
    fn side_by_side_canvas_width_leaves_room_for_the_aperture_column_reserve() {
        let cases = [
            (318.0_f32, 152.0),
            (334.0, APERTURE_LIST_MIN + 24.0),
            (360.0, APERTURE_LIST_MIN + 24.0),
            (480.0, APERTURE_LIST_MIN + 24.0),
        ];
        for (row_left, reserve) in cases {
            let canvas = side_by_side_canvas_width(row_left, reserve);
            assert!(
                canvas + reserve <= row_left + 0.01,
                "canvas {canvas} plus reserve {reserve} should fit in row_left {row_left}"
            );
        }
    }

    #[test]
    fn side_by_side_canvas_width_never_drops_below_its_minimum() {
        assert_eq!(side_by_side_canvas_width(150.0, 130.0), CANVAS_MIN_WIDTH);
    }

    #[test]
    fn side_by_side_canvas_width_grows_past_the_old_five_hundred_sixty_cap() {
        let reserve = APERTURE_LIST_MIN + 40.0;
        let wide_row = 1000.0;
        assert!(
            side_by_side_canvas_width(wide_row, reserve) > 560.0,
            "a wide row should let the canvas use the space after the side columns"
        );
    }

    #[test]
    fn the_path_field_width_stays_capped_at_two_hundred_twenty_points() {
        assert_eq!(path_field_desired_width(600.0), 220.0);
        assert_eq!(path_field_desired_width(220.0), 220.0);
        assert_eq!(path_field_desired_width(150.0), 150.0);
        assert_eq!(path_field_desired_width(40.0), 80.0);
    }

    #[test]
    fn stacked_layout_canvas_respects_one_eighty_point_minimum() {
        assert_eq!(stacked_canvas_height(50.0), CANVAS_MIN_HEIGHT);
        assert_eq!(stacked_canvas_height(180.0), CANVAS_MIN_HEIGHT);
    }

    #[test]
    fn stacked_layout_canvas_caps_at_two_eighty_points() {
        assert_eq!(stacked_canvas_height(400.0), CANVAS_STACK_MAX_HEIGHT);
        assert_eq!(stacked_canvas_height(1200.0), CANVAS_STACK_MAX_HEIGHT);
    }
}

#[cfg(test)]
mod plural_tests {
    use super::*;
    use pcbcraft_text::Catalog;

    #[test]
    fn converted_ui_plurals_show_one_and_two_items_in_english() {
        let english = Catalog::english();
        assert_eq!(english.plural("library.browser.set_len.parts", 1), "1 part");
        assert_eq!(
            english.plural("library.browser.set_len.parts", 2),
            "2 parts"
        );
        assert_eq!(
            loaded_layers_message(&english, 1, "tmp"),
            "Loaded 1 layer file from tmp"
        );
        assert_eq!(
            loaded_layers_message(&english, 2, "tmp"),
            "Loaded 2 layer files from tmp"
        );
        assert_eq!(
            drill_tool_message(&english, 1, 0.5, 1),
            "T1 · 0.500 mm · 1 hit"
        );
        assert_eq!(
            drill_tool_message(&english, 1, 0.5, 2),
            "T1 · 0.500 mm · 2 hits"
        );
        assert_eq!(
            crate::reference_panel::traced_outline_message(&english, 1, "Front silk"),
            "Traced 1 outline to Front silk"
        );
        assert_eq!(
            crate::reference_panel::traced_outline_message(&english, 2, "Front silk"),
            "Traced 2 outlines to Front silk"
        );
    }
}
