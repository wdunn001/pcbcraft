//! Draw and edit board cut-outs on the Layout canvas: the shape picker of the
//! Cutout tool, the handles of a selected cut-out, its Properties section and
//! the button that turns drawn shapes into a cut-out. Every change is a
//! `board.cutout.*` engine command.
//!
//! # Dependencies
//! - crates/engine/src/cutout.rs
//! - crates/doc/src/cutout.rs
//!
//! # Do not
//! - Write `Board.cutouts` directly; run a command.

use super::*;
use crate::canvas::snap;
use pcbcraft_doc::Cutout;
use pcbcraft_geom::Point;

/// The shape the Cutout tool makes next.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum CutoutKind {
    #[default]
    Circle,
    Rectangle,
    Rounded,
    Ellipse,
    Polygon,
    Ell,
    Chamfered,
    Freehand,
}

/// User-visible text for a failed `move_side` from the doc layer.
pub(crate) fn side_move_message(err: &str) -> String {
    match err {
        pcbcraft_doc::MOVE_SIDE_CROSS => t!("shape.side.crosses"),
        pcbcraft_doc::MOVE_SIDE_BOUNDS => t!("shape.side.out_of_bounds"),
        pcbcraft_doc::MOVE_SIDE_INVALID => t!("shape.side.invalid"),
        other => other.to_owned(),
    }
}

/// User-visible text for a failed `remove_corner` from the doc layer.
pub(crate) fn corner_remove_message(err: &str) -> String {
    match err {
        "a shape needs at least three corners" => t!("shape.corner.too_few"),
        pcbcraft_doc::MOVE_SIDE_CROSS => t!("shape.side.crosses"),
        pcbcraft_doc::MOVE_SIDE_BOUNDS => t!("shape.side.out_of_bounds"),
        pcbcraft_doc::MOVE_SIDE_INVALID => t!("shape.side.invalid"),
        other => other.to_owned(),
    }
}

/// The part of a selected shape under the pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CutoutHandle {
    /// A corner between two sides.
    Corner(usize),
    /// The round marker on a side; dragging it bends the side into an arc.
    Curve(usize),
    /// A side itself; dragging it moves both its ends.
    Side(usize),
    /// The rim of a round cut-out; dragging it changes the radius.
    Radius,
}

/// Tool settings, the figure being drawn and the handle being worked on.
#[derive(Default)]
pub(crate) struct CutoutUi {
    pub(crate) kind: CutoutKind,
    /// Sides of the regular polygon; zero reads as six.
    pub(crate) sides: usize,
    start: Option<Point>,
    pub(crate) points: Vec<Point>,
    pub(crate) picked: Option<(Id, CutoutHandle)>,
    drag: Option<(Id, CutoutHandle)>,
    grab: Point,
    pub(crate) offset: f64,
    drag_to: Option<Point>,
    size_of: Option<Cutout>,
    width: f64,
    height: f64,
    radius: f64,
}

impl CutoutUi {
    pub(crate) fn drag_active(&self) -> bool {
        self.drag.is_some()
    }

    /// Forget a half drawn figure.
    pub(crate) fn clear(&mut self) {
        self.start = None;
        self.points.clear();
    }

    fn polygon_sides(&self) -> usize {
        if self.sides < 3 { 6 } else { self.sides }
    }
}

/// Where the curve marker of side `i` sits: on the arc, or halfway along.
fn curve_point(points: &[Point], arcs: &[Option<Point>], i: usize) -> Point {
    arcs.get(i).copied().flatten().unwrap_or_else(|| {
        let (a, b) = (points[i], points[(i + 1) % points.len()]);
        Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0)
    })
}

/// A selected shape whose corners and sides can be edited: a cut-out or a
/// drawn polygon.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct EditedShape {
    pub(crate) id: Id,
    /// A drawn polygon rather than a cut-out; it has no arcs.
    pub(crate) drawn: bool,
    /// Centre and radius of a round cut-out.
    pub(crate) circle: Option<(Point, f64)>,
    pub(crate) points: Vec<Point>,
    pub(crate) arcs: Vec<Option<Point>>,
}

/// The corner and curve markers and where they sit.
pub(crate) fn handles(shape: &EditedShape) -> Vec<(CutoutHandle, Point)> {
    if let Some((center, radius)) = shape.circle {
        return vec![(
            CutoutHandle::Radius,
            Point::new(center.x + radius, center.y),
        )];
    }
    let corners = shape
        .points
        .iter()
        .enumerate()
        .map(|(i, p)| (CutoutHandle::Corner(i), *p));
    let curves = (0..shape.points.len()).filter(|_| !shape.drawn).map(|i| {
        (
            CutoutHandle::Curve(i),
            curve_point(&shape.points, &shape.arcs, i),
        )
    });
    corners.chain(curves).collect()
}

/// The line or arc of side `i` as points to draw and to pick.
fn side_path(shape: &EditedShape, i: usize) -> Vec<Point> {
    let (points, arcs) = (&shape.points, &shape.arcs);
    match pcbcraft_doc::segment_arc(points, arcs, i) {
        Some(arc) => (0..=24)
            .map(|k| arc.point_at(f64::from(k) / 24.0))
            .collect(),
        None => vec![points[i], points[(i + 1) % points.len()]],
    }
}

/// What lies under `at`: a marker within eight screen points, else a side.
pub(crate) fn part_at(shape: &EditedShape, at: Point, zoom: f32) -> Option<CutoutHandle> {
    let zoom = f64::from(zoom);
    if shape.circle.is_some() {
        return handles(shape)
            .into_iter()
            .find(|(_, p)| p.distance(at) * zoom <= 8.0)
            .map(|(h, _)| h);
    }
    let n = shape.points.len();
    for (i, p) in shape.points.iter().enumerate() {
        if p.distance(at) * zoom <= 8.0 {
            return Some(CutoutHandle::Corner(i));
        }
    }
    for i in 0..n {
        if shape.arcs.get(i).and_then(|m| *m).is_none()
            && side_path(shape, i)
                .windows(2)
                .any(|w| pcbcraft_geom::point_segment(at, w[0], w[1]) * zoom <= 6.0)
        {
            return Some(CutoutHandle::Side(i));
        }
    }
    if !shape.drawn {
        for i in 0..n {
            let mid = curve_point(&shape.points, &shape.arcs, i);
            if mid.distance(at) * zoom <= 8.0 {
                return Some(CutoutHandle::Curve(i));
            }
        }
    }
    (0..n)
        .find(|i| {
            shape.arcs.get(*i).and_then(|m| *m).is_some()
                && side_path(shape, *i)
                    .windows(2)
                    .any(|w| pcbcraft_geom::point_segment(at, w[0], w[1]) * zoom <= 6.0)
        })
        .map(CutoutHandle::Side)
}

/// Pointer shape and help text for each part.
fn affordance(handle: CutoutHandle) -> (egui::CursorIcon, String) {
    match handle {
        CutoutHandle::Corner(_) => (egui::CursorIcon::Move, t!("shape.hover.corner")),
        CutoutHandle::Curve(_) => (egui::CursorIcon::Crosshair, t!("shape.hover.curve")),
        CutoutHandle::Side(_) => (egui::CursorIcon::Grab, t!("shape.hover.side")),
        CutoutHandle::Radius => (egui::CursorIcon::ResizeHorizontal, t!("shape.hover.radius")),
    }
}

fn point_json(p: Point) -> Value {
    json!({"x": p.x, "y": p.y})
}

/// The command parameters of a preset drawn between two clicks.
fn preset(kind: CutoutKind, sides: usize, from: Point, to: Point) -> Value {
    let (w, h) = ((to.x - from.x).abs(), (to.y - from.y).abs());
    let at = point_json(Point::new((from.x + to.x) / 2.0, (from.y + to.y) / 2.0));
    let small = w.min(h);
    match kind {
        CutoutKind::Rounded => {
            json!({"kind":"rounded_rectangle","at":at,"width":w,"height":h,"radius":small / 5.0})
        }
        CutoutKind::Ellipse => json!({"kind":"ellipse","at":at,"width":w,"height":h}),
        CutoutKind::Ell => {
            json!({"kind":"l_shape","at":at,"width":w,"height":h,"notch_width":w / 2.0,"notch_height":h / 2.0})
        }
        CutoutKind::Chamfered => {
            json!({"kind":"chamfered_rectangle","at":at,"width":w,"height":h,"chamfer":small / 5.0})
        }
        // A polygon is drawn from its centre out to a corner.
        CutoutKind::Polygon => {
            json!({"kind":"polygon","at":point_json(from),"diameter":2.0 * from.distance(to),"sides":sides})
        }
        _ => json!({"kind":"rectangle","at":at,"width":w,"height":h}),
    }
}

/// The closed outline a second click at `to` would cut, arcs flattened; empty
/// while the two points make no shape.
fn preview_ring(kind: CutoutKind, sides: usize, from: Point, to: Point) -> Vec<Point> {
    let Ok(shape) = pcbcraft_engine::cutout_shape(&preset(kind, sides, from, to)) else {
        return Vec::new();
    };
    let (points, arcs) = pcbcraft_doc::Cutout { id: 0, shape }.edges();
    let mut ring = pcbcraft_doc::flatten_outline(&points, &arcs, 0.02);
    if let Some(first) = ring.first().copied() {
        ring.push(first);
    }
    ring
}

impl App {
    /// The one selected cut-out or drawn polygon, while it can be edited.
    pub(crate) fn edited_shape(&self) -> Option<EditedShape> {
        if self.tab != Tab::Pcb || !matches!(self.tool, Tool::Select) {
            return None;
        }
        let id = self.selected?;
        if let Some(cut) = self.project.board.cutouts.iter().find(|c| c.id == id) {
            let (points, mut arcs) = cut.edges();
            arcs.resize(points.len(), None);
            return Some(EditedShape {
                id,
                drawn: false,
                circle: cut.as_circle(),
                points,
                arcs,
            });
        }
        let graphic = self
            .project
            .graphics
            .iter()
            .find(|g| g.id == id && g.layer == "board" && g.shape == "polygon")?;
        let mut points = graphic.points.clone();
        if points.len() > 3 && points.first() == points.last() {
            points.pop();
        }
        Some(EditedShape {
            id,
            drawn: true,
            circle: None,
            arcs: vec![None; points.len()],
            points,
        })
    }

    /// The picked corner or side, when it belongs to the edited shape.
    pub(crate) fn picked_part(&self) -> Option<(EditedShape, CutoutHandle)> {
        let shape = self.edited_shape()?;
        let (id, handle) = self.cutout_ui.picked?;
        let fits = match handle {
            CutoutHandle::Corner(i) | CutoutHandle::Curve(i) | CutoutHandle::Side(i) => {
                i < shape.points.len()
            }
            CutoutHandle::Radius => shape.circle.is_some(),
        };
        (id == shape.id && fits).then_some((shape, handle))
    }

    /// Write new corners and arcs to the shape in one command.
    fn store_shape(&mut self, shape: &EditedShape, points: &[Point], arcs: &[Option<Point>]) {
        let list: Vec<Value> = points.iter().map(|p| point_json(*p)).collect();
        if shape.drawn {
            self.run("graphic.set_points", json!({"id":shape.id,"points":list}));
        } else {
            let arcs: Vec<Value> = arcs
                .iter()
                .map(|m| m.map_or(Value::Null, point_json))
                .collect();
            self.run(
                "board.cutout.set_points",
                json!({"id":shape.id,"points":list,"arcs":arcs}),
            );
        }
    }

    fn cutout_path_check(&self, points: &[Point], arcs: &[Option<Point>]) -> Result<(), String> {
        let board = &self.project.board;
        Cutout::path(0, points.to_vec(), arcs.to_vec()).check(board.width, board.height)
    }

    fn move_shape_side(&mut self, shape: &EditedShape, side: usize, delta: Point) {
        let result = if shape.drawn {
            pcbcraft_doc::move_side_art(&shape.points, &shape.arcs, side, delta)
        } else {
            pcbcraft_doc::move_side(&shape.points, &shape.arcs, side, delta)
        };
        match result {
            Ok((points, arcs)) => {
                if !shape.drawn
                    && let Err(err) = self.cutout_path_check(&points, &arcs)
                {
                    self.message = err;
                    return;
                }
                self.store_shape(shape, &points, &arcs);
            }
            Err(err) => self.message = side_move_message(&err),
        }
    }

    /// Delete the picked corner of a cut-out, drawn polygon, layer shape or the
    /// board outline. False when no corner is picked, so Delete goes on to the
    /// selected object.
    pub(crate) fn remove_picked_corner(&mut self) -> bool {
        if let Some((shape, CutoutHandle::Corner(i))) = self.picked_part() {
            let removed = if shape.drawn {
                pcbcraft_doc::remove_corner_art(&shape.points, &shape.arcs, i)
            } else {
                pcbcraft_doc::remove_corner(&shape.points, &shape.arcs, i)
            };
            match removed {
                Ok((points, arcs)) => {
                    if !shape.drawn
                        && let Err(err) = self.cutout_path_check(&points, &arcs)
                    {
                        self.message = err;
                        return true;
                    }
                    self.cutout_ui.picked = None;
                    self.store_shape(&shape, &points, &arcs);
                }
                Err(err) => self.message = corner_remove_message(&err),
            }
            return true;
        }
        if self.tab == Tab::Pcb
            && let Some(i) = self.outline_ui.corner()
        {
            if self.shape_remove_corner(i) {
                self.outline_ui.clear_pick();
            }
            return true;
        }
        false
    }

    /// When the corner menu opens on a selected cut-out or drawn polygon, pick
    /// the corner under `pos` so Remove corner and Delete act on it.
    pub(crate) fn try_pick_edited_shape_corner(&mut self, pos: Point, zoom: f32) -> bool {
        if self.tab != Tab::Pcb || !matches!(self.tool, Tool::Select) {
            return false;
        }
        let Some(shape) = self.edited_shape() else {
            return false;
        };
        let Some(CutoutHandle::Corner(i)) = part_at(&shape, pos, zoom) else {
            return false;
        };
        self.cutout_ui.picked = Some((shape.id, CutoutHandle::Corner(i)));
        true
    }

    /// True when `pos` is on a corner of the shape being edited.
    pub(crate) fn corner_at(&self, pos: Point, zoom: f32) -> bool {
        if self.tab != Tab::Pcb || !matches!(self.tool, Tool::Select) {
            return false;
        }
        let part = match self.edited_shape() {
            Some(shape) => part_at(&shape, pos, zoom),
            None if self.board_edge_shown() => self.outline_part_at(pos, zoom),
            None => None,
        };
        matches!(part, Some(CutoutHandle::Corner(_)))
    }

    /// Arrow keys move the picked side when the keyboard cursor is off; Escape drops a drag.
    pub(crate) fn shape_keys(&mut self, ctx: &egui::Context) {
        if self.command_open || self.prefs_ui.open {
            return;
        }
        if ui_kit::menu::any_open(ctx) {
            return;
        }
        if self.field_has_keyboard(ctx) || !self.layout_board_owns_keyboard(ctx) {
            return;
        }
        let held = crate::tool_modifiers::held_now(ctx);
        let (escape, step) = ctx.input(|i| {
            let size = if held.shift { 5.0 } else { 0.5 };
            let x = i8::from(i.key_pressed(egui::Key::ArrowRight))
                - i8::from(i.key_pressed(egui::Key::ArrowLeft));
            let y = i8::from(i.key_pressed(egui::Key::ArrowDown))
                - i8::from(i.key_pressed(egui::Key::ArrowUp));
            (
                i.key_pressed(egui::Key::Escape),
                (f64::from(x) * size, f64::from(y) * size),
            )
        });
        if escape {
            self.cutout_ui.drag = None;
            self.cutout_ui.drag_to = None;
            self.outline_ui.cancel_drag();
        }
        if step == (0.0, 0.0) || self.tab != Tab::Pcb {
            return;
        }
        if self.key_cursor.is_some() {
            return;
        }
        let delta = Point::new(step.0, step.1);
        if let Some((shape, CutoutHandle::Side(i) | CutoutHandle::Curve(i))) = self.picked_part() {
            self.move_shape_side(&shape, i, delta);
        } else if let Some(i) = self.outline_ui.side_move_segment() {
            self.outline_move_side(i, delta);
        }
    }

    /// One click of the Cutout tool.
    pub(crate) fn cutout_click(&mut self, pos: Point, zoom: f32) {
        let at = snap(pos);
        match self.cutout_ui.kind {
            CutoutKind::Circle => self.run(
                "board.cutout.add",
                json!({"center":at,"radius":self.cutout_radius}),
            ),
            CutoutKind::Freehand => {
                let closing = self
                    .cutout_ui
                    .points
                    .first()
                    .is_some_and(|first| at.distance(*first) < 6.0 / f64::from(zoom));
                if closing && self.cutout_ui.points.len() >= 3 {
                    self.cutout_finish();
                } else if self.cutout_ui.points.len() >= pcbcraft_doc::MAX_CUTOUT_POINTS {
                    self.message = t!("cutout.freehand.point_cap");
                } else {
                    self.cutout_ui.points.push(at);
                }
            }
            kind => match self.cutout_ui.start.take() {
                None => self.cutout_ui.start = Some(at),
                Some(start) => {
                    let params = preset(kind, self.cutout_ui.polygon_sides(), start, at);
                    self.run("board.cutout.add", params);
                }
            },
        }
    }

    /// Cut the freehand outline drawn so far.
    pub(crate) fn cutout_finish(&mut self) {
        if self.cutout_ui.points.len() < 3 {
            return;
        }
        let points: Vec<Value> = std::mem::take(&mut self.cutout_ui.points)
            .into_iter()
            .map(point_json)
            .collect();
        self.run("board.cutout.add", json!({ "points": points }));
    }

    /// The figure under construction and the handles of the selected cut-out.
    pub(crate) fn paint_cutout_overlay(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        camera: Camera,
        cursor: Option<Point>,
    ) {
        if self.tab != Tab::Pcb {
            return;
        }
        let accent = self.accent();
        let stroke = Stroke::new(1.5, accent);
        if matches!(self.tool, Tool::Cutout) {
            let ui = &self.cutout_ui;
            let mut path = ui.points.clone();
            if let (Some(start), Some(end)) = (ui.start, cursor.map(snap)) {
                path = preview_ring(ui.kind, ui.polygon_sides(), start, end);
            } else if !path.is_empty() {
                path.extend(cursor.map(snap));
            }
            let screen: Vec<egui::Pos2> = path.iter().map(|p| camera.screen(*p, rect)).collect();
            painter.add(egui::Shape::line(screen, stroke));
        }
        let Some(shape) = self.edited_shape() else {
            return;
        };
        let hovered = cursor.and_then(|at| part_at(&shape, at, camera.zoom));
        let lit = [hovered, self.picked_part().map(|p| p.1)];
        for part in lit.into_iter().flatten() {
            if let CutoutHandle::Side(i) = part {
                let line = side_path(&shape, i)
                    .into_iter()
                    .map(|p| camera.screen(p, rect))
                    .collect();
                painter.add(egui::Shape::line(line, Stroke::new(3.0, accent)));
            }
        }
        for (handle, at) in handles(&shape) {
            let dragged = self.cutout_ui.drag.is_some_and(|(_, h)| h == handle);
            let at = match self.cutout_ui.drag_to {
                Some(to) if dragged => to,
                _ => at,
            };
            let at = camera.screen(at, rect);
            let on = lit.contains(&Some(handle));
            let size = if on { 6.0 } else { 4.0 };
            // Corners are squares; curve markers are round, filled once curved.
            match handle {
                CutoutHandle::Curve(i) if shape.arcs.get(i).copied().flatten().is_some() => {
                    painter.circle_filled(at, size + 1.0, accent);
                }
                CutoutHandle::Curve(_) => {
                    painter.circle_stroke(at, size + 1.0, stroke);
                }
                _ => {
                    painter.rect_filled(
                        egui::Rect::from_center_size(at, egui::vec2(size * 2.0, size * 2.0)),
                        1.0,
                        accent,
                    );
                }
            }
        }
    }

    /// Pointer shape and help text for the part of a shape under the pointer.
    pub(crate) fn shape_hover(&self, response: &egui::Response, cursor: Option<Point>, zoom: f32) {
        let Some(at) = cursor else {
            return;
        };
        if !matches!(self.tool, Tool::Select) || self.tab != Tab::Pcb {
            return;
        }
        let part = match self.edited_shape() {
            Some(shape) => part_at(&shape, at, zoom),
            None if self.board_edge_shown() => self.outline_part_at(at, zoom),
            None => None,
        };
        if let Some(part) = part {
            let (cursor, text) = affordance(part);
            response.ctx.set_cursor_icon(cursor);
            response.clone().on_hover_text_at_pointer(text);
        }
    }

    /// Drag a corner, a curve marker, a side or the rim of the selected shape.
    pub(crate) fn cutout_canvas_drag(
        &mut self,
        response: &egui::Response,
        cursor: Option<Point>,
        press: Option<Point>,
        zoom: f32,
    ) {
        let Some(pos) = cursor else {
            return;
        };
        if response.clicked()
            && let Some(shape) = self.edited_shape()
            && let Some(part) = part_at(&shape, pos, zoom)
        {
            self.cutout_ui.picked = Some((shape.id, part));
        }
        if response.drag_started_by(egui::PointerButton::Primary) {
            // The drag starts a few points after the press: the part is where
            // the press landed.
            let grabbed = press.unwrap_or(pos);
            let hit = self
                .edited_shape()
                .and_then(|s| part_at(&s, grabbed, zoom).map(|h| (s.id, h)))
                // A locked shape is not reshaped: the press goes on to the
                // move gesture, which says why it stays.
                .filter(|(id, _)| !self.project.is_locked(*id));
            if let Some((id, handle)) = hit {
                self.edit.press = None;
                self.cutout_ui.picked = Some((id, handle));
                self.cutout_ui.drag = Some((id, handle));
                self.cutout_ui.grab = snap(grabbed);
            }
        }
        if response.dragged_by(egui::PointerButton::Primary) && self.cutout_ui.drag_active() {
            self.cutout_ui.drag_to = Some(snap(pos));
        }
        if response.drag_stopped_by(egui::PointerButton::Primary) {
            let to = snap(self.cutout_ui.drag_to.take().unwrap_or(pos));
            let Some((id, handle)) = self.cutout_ui.drag.take() else {
                return;
            };
            self.cutout_move_handle(id, handle, to);
        }
    }

    fn cutout_move_handle(&mut self, id: Id, handle: CutoutHandle, to: Point) {
        let Some(shape) = self.edited_shape().filter(|s| s.id == id) else {
            return;
        };
        match handle {
            CutoutHandle::Corner(index) => {
                let mut points = shape.points.clone();
                let Some(slot) = points.get_mut(index) else {
                    return;
                };
                *slot = to;
                if shape.drawn {
                    self.store_shape(&shape, &points, &[]);
                } else {
                    self.run(
                        "board.cutout.set_point",
                        json!({"id":id,"index":index,"at":point_json(to)}),
                    );
                }
            }
            CutoutHandle::Curve(segment) => self.run(
                "board.cutout.set_arc",
                json!({"id":id,"segment":segment,"mid":point_json(to)}),
            ),
            CutoutHandle::Side(side) => {
                let from = self.cutout_ui.grab;
                if from != to {
                    self.move_shape_side(&shape, side, Point::new(to.x - from.x, to.y - from.y));
                }
            }
            CutoutHandle::Radius => {
                if let Some((centre, _)) = shape.circle {
                    self.run(
                        "board.cutout.resize",
                        json!({"id":id,"radius":centre.distance(to)}),
                    );
                }
            }
        }
    }

    /// Actions for the picked corner or side of a shape, in Properties.
    pub(crate) fn shape_part_controls(&mut self, ui: &mut egui::Ui) {
        ui.label(crate::fonts::caption(t!("cutout.handles_hint")).color(self.muted()));
        let Some((shape, part)) = self.picked_part() else {
            return;
        };
        match part {
            CutoutHandle::Corner(_) => {
                if ui
                    .button(t!("cutout.remove_corner"))
                    .on_hover_text(t!("cutout.remove_corner.tip"))
                    .clicked()
                {
                    self.remove_picked_corner();
                }
            }
            CutoutHandle::Side(side) | CutoutHandle::Curve(side) => {
                if ui
                    .button(t!("cutout.add_corner"))
                    .on_hover_text(t!("cutout.add_corner.tip"))
                    .clicked()
                {
                    let mut points = shape.points.clone();
                    let mut arcs = shape.arcs.clone();
                    let at = curve_point(&points, &arcs, side);
                    arcs[side] = None;
                    points.insert(side + 1, at);
                    arcs.insert(side + 1, None);
                    self.store_shape(&shape, &points, &arcs);
                }
                if shape.arcs.get(side).copied().flatten().is_some()
                    && ui
                        .button(t!("cutout.straighten"))
                        .on_hover_text(t!("cutout.straighten.tip"))
                        .clicked()
                {
                    let mut arcs = shape.arcs.clone();
                    arcs[side] = None;
                    self.store_shape(&shape, &shape.points, &arcs);
                }
                ui.horizontal(|ui| {
                    ui.label(t!("shape.side.offset"));
                    ui.add(crate::number_entry::localized_active(
                        egui::DragValue::new(&mut self.cutout_ui.offset)
                            .speed(0.1)
                            .range(-1000.0..=1000.0)
                            .suffix(format!(" {}", t!("unit.mm"))),
                        3,
                    ))
                    .on_hover_text(t!("shape.side.offset.tip"))
                    .named(&t!("a11y.side_offset"));
                    if ui
                        .button(t!("shape.side.move"))
                        .on_hover_text(t!("shape.side.move.tip"))
                        .named(&t!("shape.side.move"))
                        .clicked()
                        && let Some(delta) =
                            pcbcraft_doc::side_offset(&shape.points, side, self.cutout_ui.offset)
                    {
                        self.move_shape_side(&shape, side, delta);
                    }
                });
            }
            CutoutHandle::Radius => {}
        }
    }

    /// The shape picker shown while the Cutout tool is armed.
    pub(crate) fn cutout_tool_options(&mut self, ui: &mut egui::Ui) {
        ui.label(t!("cutout.shape"));
        ui.horizontal_wrapped(|ui| {
            for (kind, label, tip) in [
                (
                    CutoutKind::Circle,
                    t!("cutout.circle"),
                    t!("cutout.circle.tip"),
                ),
                (
                    CutoutKind::Rectangle,
                    t!("cutout.rectangle"),
                    t!("cutout.rectangle.tip"),
                ),
                (
                    CutoutKind::Rounded,
                    t!("cutout.rounded"),
                    t!("cutout.rounded.tip"),
                ),
                (
                    CutoutKind::Ellipse,
                    t!("cutout.ellipse"),
                    t!("cutout.ellipse.tip"),
                ),
                (
                    CutoutKind::Polygon,
                    t!("cutout.polygon"),
                    t!("cutout.polygon.tip"),
                ),
                (CutoutKind::Ell, t!("cutout.ell"), t!("cutout.ell.tip")),
                (
                    CutoutKind::Chamfered,
                    t!("cutout.chamfered"),
                    t!("cutout.chamfered.tip"),
                ),
                (
                    CutoutKind::Freehand,
                    t!("cutout.freehand"),
                    t!("cutout.freehand.tip"),
                ),
            ] {
                if ui
                    .selectable_label(self.cutout_ui.kind == kind, label)
                    .on_hover_text(tip)
                    .clicked()
                {
                    self.cutout_ui.kind = kind;
                    self.cutout_ui.clear();
                }
            }
        });
        if self.cutout_ui.kind == CutoutKind::Circle {
            ui.horizontal(|ui| {
                ui.label(t!("cutout.radius"));
                ui.add(crate::number_entry::localized_active(
                    egui::DragValue::new(&mut self.cutout_radius)
                        .speed(0.1)
                        .range(0.1..=1000.0)
                        .suffix(format!(" {}", t!("unit.mm"))),
                    3,
                ))
                .on_hover_text(t!("cutout.circle.tip"))
                .named(&t!("a11y.cutout_circle_radius"));
            });
        }
        if self.cutout_ui.kind == CutoutKind::Polygon {
            let mut sides = self.cutout_ui.polygon_sides();
            ui.horizontal(|ui| {
                ui.label(t!("cutout.sides"));
                ui.add(egui::DragValue::new(&mut sides).range(3..=60))
                    .on_hover_text(t!("cutout.sides.tip"))
                    .named(&t!("a11y.cutout_sides"));
            });
            self.cutout_ui.sides = sides;
        }
        ui.separator();
    }

    /// Size, side and corner actions of the selected cut-out.
    pub(crate) fn cutout_properties(&mut self, ui: &mut egui::Ui, id: Id) {
        let Some(cut) = self
            .project
            .board
            .cutouts
            .iter()
            .find(|c| c.id == id)
            .cloned()
        else {
            if self.edited_shape().is_some_and(|s| s.drawn && s.id == id) {
                self.shape_part_controls(ui);
            }
            return;
        };
        if self.cutout_ui.size_of.as_ref() != Some(&cut) {
            let (lo, hi) = cut.extent();
            self.cutout_ui.width = hi.x - lo.x;
            self.cutout_ui.height = hi.y - lo.y;
            self.cutout_ui.radius = cut.as_circle().map_or(0.0, |c| c.1);
            self.cutout_ui.size_of = Some(cut.clone());
        }
        ui_kit::section::section(
            ui,
            "cutout",
            &t!("cutout.section"),
            &t!("cutout.section.tip"),
            |ui| {
                let size =
                    |ui: &mut egui::Ui, label: String, tip: String, value: &mut f64, name: &str| {
                        ui.horizontal(|ui| {
                            ui.label(label);
                            ui.add(crate::number_entry::localized_active(
                                egui::DragValue::new(value)
                                    .speed(0.1)
                                    .range(0.1..=2000.0)
                                    .suffix(format!(" {}", t!("unit.mm"))),
                                3,
                            ))
                            .on_hover_text(tip)
                            .named(name);
                        });
                    };
                if cut.as_circle().is_some() {
                    size(
                        ui,
                        t!("cutout.radius"),
                        t!("cutout.radius.tip"),
                        &mut self.cutout_ui.radius,
                        "Selected cutout radius",
                    );
                } else {
                    size(
                        ui,
                        t!("cutout.width"),
                        t!("cutout.width.tip"),
                        &mut self.cutout_ui.width,
                        "Selected cutout width",
                    );
                    size(
                        ui,
                        t!("cutout.height"),
                        t!("cutout.height.tip"),
                        &mut self.cutout_ui.height,
                        "Selected cutout height",
                    );
                }
                if ui
                    .button(t!("cutout.resize"))
                    .on_hover_text(t!("cutout.resize.tip"))
                    .clicked()
                {
                    let params = if cut.as_circle().is_some() {
                        json!({"id":id,"radius":self.cutout_ui.radius})
                    } else {
                        json!({"id":id,"width":self.cutout_ui.width,"height":self.cutout_ui.height})
                    };
                    self.run("board.cutout.resize", params);
                }
                self.shape_part_controls(ui);
            },
        );
    }

    /// Offer to cut out the selected drawn board shapes.
    pub(crate) fn make_cutout_button(&mut self, ui: &mut egui::Ui, id: Id) {
        let drawn = |id: &Id| {
            self.project
                .graphics
                .iter()
                .any(|g| g.id == *id && g.layer == "board" && g.shape != "text")
        };
        if !drawn(&id) {
            return;
        }
        let mut ids: Vec<Id> = self.selection().into_iter().filter(drawn).collect();
        if !ids.contains(&id) {
            ids = vec![id];
        }
        if ui
            .button(t!("cutout.from_shape"))
            .on_hover_text(t!("cutout.from_shape.tip"))
            .clicked()
        {
            let before = self.project.board.cutouts.len();
            self.run("board.cutout.from_shape", json!({ "ids": ids }));
            let made = self.project.board.cutouts.get(before).map(|c| c.id);
            if let Some(made) = made {
                self.select(Some(made));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn box_shape() -> EditedShape {
        EditedShape {
            id: 1,
            drawn: false,
            circle: None,
            points: vec![
                Point::new(10.0, 10.0),
                Point::new(30.0, 10.0),
                Point::new(30.0, 22.0),
                Point::new(10.0, 22.0),
            ],
            arcs: vec![None; 4],
        }
    }

    #[test]
    fn part_at_picks_a_straight_side_at_its_midpoint() {
        let shape = box_shape();
        assert_eq!(
            part_at(&shape, Point::new(20.0, 10.0), 10.0),
            Some(CutoutHandle::Side(0))
        );
    }

    #[test]
    fn part_at_misses_when_the_probe_is_too_far_from_edge_and_marker() {
        let shape = box_shape();
        // Side 1 is x = 30; chord midpoint is (30, 16). At zoom 10 neither the 6 px
        // side band nor the 8 px curve band reaches here.
        assert_eq!(part_at(&shape, Point::new(31.0, 13.5), 10.0), None);
    }

    #[test]
    fn part_at_picks_the_curve_marker_beside_a_straight_side() {
        let shape = box_shape();
        assert_eq!(
            part_at(&shape, Point::new(30.7, 16.0), 10.0),
            Some(CutoutHandle::Curve(1))
        );
    }

    #[test]
    fn delete_on_a_three_corner_outline_keeps_the_corner_pick() -> Result<(), String> {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = App::create(shared, Preferences::default(), None, None);
        app.refresh();
        app.change_tab(Tab::Pcb);
        app.run(
            "board.set_outline",
            json!({"points": [
                {"x":0.0,"y":0.0},
                {"x":60.0,"y":0.0},
                {"x":0.0,"y":40.0}
            ]}),
        );
        assert!(
            app.try_pick_outline(Point::new(0.0, 0.0), 20.0),
            "a corner should be picked: {}",
            app.message
        );
        assert!(app.remove_picked_corner());
        assert!(
            app.outline_ui.corner().is_some(),
            "the corner pick stays when removal fails: {}",
            app.message
        );
        Ok(())
    }

    fn press_arrow(ctx: &egui::Context, key: egui::Key) {
        ctx.input_mut(|i| {
            i.events.push(egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            });
        });
    }

    #[test]
    fn shape_keys_nudge_a_picked_curve_marker() -> Result<(), String> {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = App::create(shared, Preferences::default(), None, None);
        app.refresh();
        app.change_tab(Tab::Pcb);
        app.run(
            "board.cutout.add",
            json!({"kind":"rectangle","at":{"x":20.0,"y":16.0},"width":20.0,"height":12.0}),
        );
        let id = app.project.board.cutouts.first().ok_or("a cut-out")?.id;
        app.tool = Tool::Select;
        app.select(Some(id));
        let shape = app.edited_shape().ok_or("the cut-out should be editable")?;
        let side = 1;
        assert_eq!(
            part_at(&shape, Point::new(30.7, 16.0), 10.0),
            Some(CutoutHandle::Curve(side)),
            "the curve marker beside a straight side should be hittable"
        );
        app.cutout_ui.picked = Some((shape.id, CutoutHandle::Curve(side)));
        let before = app
            .project
            .board
            .cutouts
            .first()
            .ok_or("a cut-out")?
            .clone();
        let ctx = egui::Context::default();
        press_arrow(&ctx, egui::Key::ArrowRight);
        app.shape_keys(&ctx);
        let after = app.project.board.cutouts.first().ok_or("a cut-out")?;
        assert_ne!(
            after.extent(),
            before.extent(),
            "arrow nudge should move the cut-out when a curve marker is picked: {}",
            app.message
        );
        Ok(())
    }

    #[test]
    fn shape_keys_ignore_arrows_while_the_keyboard_cursor_is_on() -> Result<(), String> {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = App::create(shared, Preferences::default(), None, None);
        app.refresh();
        app.change_tab(Tab::Pcb);
        app.run(
            "board.set_outline",
            json!({"points": [
                {"x":0.0,"y":0.0},
                {"x":60.0,"y":0.0},
                {"x":60.0,"y":40.0},
                {"x":0.0,"y":40.0}
            ]}),
        );
        assert!(
            app.try_pick_outline(Point::new(20.0, 0.0), 20.0),
            "a side should be picked: {}",
            app.message
        );
        let before = app.project.board.outline.clone();
        app.key_cursor = Some(Point::new(30.0, 15.0));
        let ctx = egui::Context::default();
        press_arrow(&ctx, egui::Key::ArrowRight);
        app.shape_keys(&ctx);
        assert_eq!(
            app.project.board.outline, before,
            "arrow nudge should wait for the keyboard cursor to finish: {}",
            app.message
        );
        Ok(())
    }
}

#[cfg(test)]
mod preview_tests {
    use super::*;
    use pcbcraft_engine::Session;

    const POLYGON_SIDES: usize = 6;
    const FLATTEN_MM: f64 = 0.02;

    const TWO_CLICK_KINDS: [CutoutKind; 6] = [
        CutoutKind::Rectangle,
        CutoutKind::Rounded,
        CutoutKind::Ellipse,
        CutoutKind::Polygon,
        CutoutKind::Ell,
        CutoutKind::Chamfered,
    ];
    /// Two clicks for preset tests. The polygon is centred on the first point
    /// with diameter twice the click distance, so both must leave margin on the
    /// 60 by 40 mm test board.
    fn preview_clicks() -> (Point, Point) {
        (Point::new(22.0, 20.0), Point::new(30.0, 26.0))
    }

    fn board_session() -> Result<Session, String> {
        let mut session = Session::default();
        session
            .execute(
                "board.set_outline",
                json!({"points":[
                    {"x":0.0,"y":0.0},
                    {"x":60.0,"y":0.0},
                    {"x":60.0,"y":40.0},
                    {"x":0.0,"y":40.0}
                ]}),
                None,
            )
            .map_err(|e| e.to_string())?;
        Ok(session)
    }

    fn closed_flat_ring(points: &[Point], arcs: &[Option<Point>]) -> Vec<Point> {
        let mut ring = pcbcraft_doc::flatten_outline(points, arcs, FLATTEN_MM);
        if let Some(first) = ring.first().copied() {
            ring.push(first);
        }
        ring
    }

    fn flattened_cut_ring(session: &Session, id: pcbcraft_doc::Id) -> Result<Vec<Point>, String> {
        let cut = session
            .project
            .board
            .cutouts
            .iter()
            .find(|c| c.id == id)
            .ok_or("the cut-out should exist".to_owned())?;
        let (points, arcs) = cut.edges();
        Ok(closed_flat_ring(&points, &arcs))
    }

    fn rings_match(kind: CutoutKind, preview: &[Point], cut: &[Point]) -> Result<(), String> {
        if preview.len() != cut.len() {
            return Err(format!(
                "{kind:?}: preview has {} points but the cut has {}",
                preview.len(),
                cut.len()
            ));
        }
        for (index, (a, b)) in preview.iter().zip(cut.iter()).enumerate() {
            let gap = (a.x - b.x).abs() + (a.y - b.y).abs();
            if gap > 1e-6 {
                return Err(format!(
                    "{kind:?}: point {index} differs, preview {a:?}, cut {b:?}"
                ));
            }
        }
        Ok(())
    }

    fn cutout_id_from_add(out: &serde_json::Value) -> Result<pcbcraft_doc::Id, String> {
        out["result"]["id"]
            .as_u64()
            .ok_or("board.cutout.add returned no id".to_owned())
    }

    fn preview_and_cut_rings(
        kind: CutoutKind,
        from: Point,
        to: Point,
    ) -> Result<(Vec<Point>, Vec<Point>), String> {
        let params = preset(kind, POLYGON_SIDES, from, to);
        let preview = preview_ring(kind, POLYGON_SIDES, from, to);
        if preview.is_empty() {
            return Err(format!("{kind:?}: the preview should not be empty"));
        }
        let mut session = board_session()?;
        let out = session
            .execute("board.cutout.add", params, None)
            .map_err(|e| e.to_string())?;
        let id = cutout_id_from_add(&out)?;
        let cut = flattened_cut_ring(&session, id)?;
        Ok((preview, cut))
    }

    #[test]
    fn each_two_click_shape_adds_cutout_via_board_cutout_add_with_same_two_points()
    -> Result<(), String> {
        let (from, to) = preview_clicks();
        for kind in TWO_CLICK_KINDS {
            let params = preset(kind, POLYGON_SIDES, from, to);
            let mut session = board_session()?;
            session
                .execute("board.cutout.add", params, None)
                .map_err(|e| e.to_string())?;
            assert_eq!(
                session.project.board.cutouts.len(),
                1,
                "{kind:?}: one cut-out should be added"
            );
        }
        Ok(())
    }

    #[test]
    fn preview_coordinates_match_flattened_outline_of_added_cutout() -> Result<(), String> {
        let (from, to) = preview_clicks();
        for kind in TWO_CLICK_KINDS {
            let (preview, cut) = preview_and_cut_rings(kind, from, to)?;
            rings_match(kind, &preview, &cut)?;
        }
        Ok(())
    }

    #[test]
    fn wrong_preview_position_or_scale_fails_despite_matching_vertex_count() -> Result<(), String> {
        let (from, to) = preview_clicks();
        let preview = preview_ring(CutoutKind::Rectangle, POLYGON_SIDES, from, to);
        let shifted: Vec<Point> = preview
            .iter()
            .map(|p| Point::new(p.x + 5.0, p.y + 3.0))
            .collect();
        assert_eq!(
            preview.len(),
            shifted.len(),
            "a shifted preview keeps the same vertex count"
        );
        assert!(
            rings_match(CutoutKind::Rectangle, &preview, &shifted).is_err(),
            "coordinate comparison must catch a moved preview"
        );
        Ok(())
    }

    #[test]
    fn the_preview_of_each_two_click_shape_is_the_shape_that_is_cut() -> Result<(), String> {
        let (from, to) = preview_clicks();
        let corners = |kind| preview_ring(kind, POLYGON_SIDES, from, to).len();
        assert_eq!(corners(CutoutKind::Rectangle), 5, "four corners, closed");
        assert_eq!(corners(CutoutKind::Ell), 7, "an L has six corners");
        assert_eq!(corners(CutoutKind::Chamfered), 9, "eight corners, closed");
        assert_eq!(corners(CutoutKind::Polygon), 7, "six sides, closed");
        assert!(corners(CutoutKind::Rounded) > 9, "the corners are round");
        assert!(corners(CutoutKind::Ellipse) > 30, "an ellipse is round");
        for kind in TWO_CLICK_KINDS {
            let (preview, cut) = preview_and_cut_rings(kind, from, to)?;
            rings_match(kind, &preview, &cut)?;
        }
        assert!(preview_ring(CutoutKind::Rectangle, POLYGON_SIDES, from, from).is_empty());
        Ok(())
    }
}
