//! Grid-step keyboard cursor on the board tab: move, click, route and nudge parts.
//!
//! # Rules
//! - Enter calls `canvas_click` at the cursor so route tools reuse the pointer path.
//! - Arrow keys nudge the selected footprint only when the keyboard cursor is off.
//! - Keys act only while the board surface owns the keyboard (see `layout_board_owns_keyboard`).
//! - Keys are ignored while a text field holds focus; the caller checks that first.
//! - `K` and `L` follow the single-key shortcuts preference.
//!
//! # Dependencies
//! - crates/ui-egui/src/canvas.rs (`snap`, `canvas_click`)
//! - crates/ui-egui/src/lib.rs (`App`, `Tab`, `Tool`)
//!
//! # Do not
//! - Add a second routing path beside `track.route` and `track.add`.

use super::*;
use crate::canvas::snap;
use pcbcraft_doc::Layer;

/// One grid step on the board, in millimetres (see `canvas::snap`).
const GRID: f64 = 0.5;

impl App {
    /// Handle board-only keys for the keyboard cursor and footprint nudge.
    pub(super) fn keyboard_cursor_input(&mut self, ctx: &egui::Context) {
        if !matches!(self.tab, Tab::Pcb) {
            return;
        }
        if self.command_open || self.prefs_ui.open || ui_kit::menu::any_open(ctx) {
            return;
        }
        if !self.layout_board_owns_keyboard(ctx) {
            return;
        }
        let platform = crate::tool_modifiers::Platform::of(ctx);
        let step = ctx.input(|i| self.keyboard_cursor_key_step(i, platform));
        let Some(step) = step else {
            return;
        };
        ctx.input_mut(|i| {
            let none = egui::Modifiers::NONE;
            match &step {
                KeyStep::Toggle => {
                    i.consume_key(none, egui::Key::K);
                }
                KeyStep::Layer => {
                    i.consume_key(none, egui::Key::L);
                }
                KeyStep::Click => {
                    i.consume_key(none, egui::Key::Enter);
                }
                KeyStep::CancelRoute => {
                    i.consume_key(none, egui::Key::Escape);
                }
                KeyStep::Move(dx, dy) => {
                    if *dx < 0 {
                        i.consume_key(none, egui::Key::ArrowLeft);
                    }
                    if *dx > 0 {
                        i.consume_key(none, egui::Key::ArrowRight);
                    }
                    if *dy > 0 {
                        i.consume_key(none, egui::Key::ArrowUp);
                    }
                    if *dy < 0 {
                        i.consume_key(none, egui::Key::ArrowDown);
                    }
                }
            }
        });
        match step {
            KeyStep::Toggle => self.toggle_keyboard_cursor(),
            KeyStep::Layer => self.toggle_keyboard_route_layer(),
            KeyStep::Click => self.keyboard_cursor_click(),
            KeyStep::CancelRoute => self.cancel_keyboard_route(),
            KeyStep::Move(dx, dy) => self.keyboard_cursor_move(dx, dy),
        }
    }

    /// True when a text field or another control holds the keyboard.
    ///
    /// egui counts any focused widget as wanting keys, the clicked board included, so
    /// shortcuts, copy and paste, layer keys and Space panning ask here instead.
    pub(super) fn field_has_keyboard(&self, ctx: &egui::Context) -> bool {
        ctx.egui_wants_keyboard_input()
            && !self
                .layout_board_key_id
                .is_some_and(|board| ctx.memory(|m| m.has_focus(board)))
    }

    /// True when Layout-tab board keys may run (not the Layers tree or another control).
    pub(super) fn layout_board_owns_keyboard(&self, ctx: &egui::Context) -> bool {
        if self.tree.keyboard_focused() {
            return false;
        }
        let minimap = egui::Id::new("minimap-surface");
        ctx.memory(|m| {
            if m.has_focus(minimap) {
                return false;
            }
            match m.focused() {
                None => true,
                Some(id) => self.layout_board_key_id.is_some_and(|board| board == id),
            }
        })
    }

    fn keyboard_cursor_key_step(
        &self,
        i: &egui::InputState,
        platform: crate::tool_modifiers::Platform,
    ) -> Option<KeyStep> {
        let held = crate::tool_modifiers::Held::new(i.modifiers, platform);
        if held.primary || held.alt || held.other {
            return None;
        }
        let steps = if held.shift { 10 } else { 1 };
        if self.single_key_shortcuts_enabled() && i.key_pressed(egui::Key::K) {
            return Some(KeyStep::Toggle);
        }
        if self.single_key_shortcuts_enabled() && i.key_pressed(egui::Key::L) {
            return Some(KeyStep::Layer);
        }
        if i.key_pressed(egui::Key::Enter) && self.key_cursor.is_some() {
            return Some(KeyStep::Click);
        }
        if i.key_pressed(egui::Key::Escape) && matches!(self.tool, Tool::Route(_)) {
            return Some(KeyStep::CancelRoute);
        }
        let mut dx = 0i32;
        let mut dy = 0i32;
        if i.key_pressed(egui::Key::ArrowLeft) {
            dx -= steps;
        }
        if i.key_pressed(egui::Key::ArrowRight) {
            dx += steps;
        }
        if i.key_pressed(egui::Key::ArrowUp) {
            dy += steps;
        }
        if i.key_pressed(egui::Key::ArrowDown) {
            dy -= steps;
        }
        if dx == 0 && dy == 0 {
            return None;
        }
        if self.key_cursor.is_some() {
            return Some(KeyStep::Move(dx, dy));
        }
        // A part never moves while a route is being drawn.
        if !matches!(self.tool, Tool::Route(_)) && self.selected_footprint_for_nudge().is_some() {
            return Some(KeyStep::Move(dx, dy));
        }
        None
    }

    fn selected_footprint_for_nudge(&self) -> Option<Id> {
        let id = self.selected?;
        let fp = self.project.footprint(id)?;
        if fp.locked == Some(true) {
            return None;
        }
        Some(id)
    }

    /// Turn the keyboard cursor on or off.
    pub(crate) fn toggle_keyboard_cursor(&mut self) {
        if self.key_cursor.is_some() {
            self.key_cursor = None;
            return;
        }
        self.key_cursor = Some(self.keyboard_cursor_seed());
    }

    fn keyboard_cursor_seed(&self) -> Point {
        if let Some(id) = self.selected
            && let Some(fp) = self.project.footprint(id)
        {
            return snap(fp.position);
        }
        snap(self.pcb.center)
    }

    /// Move the keyboard cursor by whole grid steps, or nudge the selection.
    pub(crate) fn keyboard_cursor_move(&mut self, dx_steps: i32, dy_steps: i32) {
        if self.key_cursor.is_some() {
            let Some(at) = self.key_cursor else {
                return;
            };
            let next = snap(Point::new(
                at.x + dx_steps as f64 * GRID,
                at.y + dy_steps as f64 * GRID,
            ));
            self.key_cursor = Some(next);
            return;
        }
        self.nudge_selected_footprint(dx_steps as f64 * GRID, dy_steps as f64 * GRID);
    }

    fn nudge_selected_footprint(&mut self, dx: f64, dy: f64) {
        let Some(id) = self.selected_footprint_for_nudge() else {
            return;
        };
        let Some(fp) = self.project.footprint(id) else {
            return;
        };
        let at = snap(Point::new(fp.position.x + dx, fp.position.y + dy));
        self.run(
            "footprint.move",
            json!({"id": id, "position": {"x": at.x, "y": at.y}}),
        );
    }

    fn toggle_keyboard_route_layer(&mut self) {
        self.route_layer = if self.route_layer == Layer::Front {
            Layer::Back
        } else {
            Layer::Front
        };
    }

    /// Act as a primary click at the keyboard cursor.
    pub(crate) fn keyboard_cursor_click(&mut self) {
        let Some(at) = self.key_cursor else {
            return;
        };
        let zoom = self.pcb.zoom;
        self.canvas_click(at, zoom);
    }

    /// Drop a half-made route and return to Select.
    pub(crate) fn cancel_keyboard_route(&mut self) {
        self.route_drag = super::route_drag::State::default();
        self.tool = Tool::Select;
    }

    /// Status text for the footer while the keyboard cursor is on.
    pub(crate) fn keyboard_cursor_status(&self) -> Option<String> {
        if !matches!(self.tab, Tab::Pcb) {
            return None;
        }
        let at = self.key_cursor?;
        Some(t!(
            "board.footer.key_cursor_xy_mm",
            x = format!("{:.2}", at.x),
            y = format!("{:.2}", at.y)
        ))
    }

    /// Paint the keyboard cursor on the board.
    pub(crate) fn paint_keyboard_cursor(
        &self,
        painter: &egui::Painter,
        rect: egui::Rect,
        camera: Camera,
    ) {
        let Some(at) = self.key_cursor else {
            return;
        };
        let c = camera.screen(at, rect);
        let len = 10.0_f32;
        let stroke = egui::Stroke::new(2.0, self.ink());
        painter.line_segment(
            [c + egui::vec2(-len, 0.0), c + egui::vec2(len, 0.0)],
            stroke,
        );
        painter.line_segment(
            [c + egui::vec2(0.0, -len), c + egui::vec2(0.0, len)],
            stroke,
        );
        let side = 4.0;
        painter.rect_stroke(
            egui::Rect::from_center_size(c, egui::vec2(side, side)),
            0.0,
            stroke,
            egui::StrokeKind::Inside,
        );
    }
}

enum KeyStep {
    Toggle,
    Layer,
    Click,
    CancelRoute,
    Move(i32, i32),
}
