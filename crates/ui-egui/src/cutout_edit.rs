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

/// The handle of a selected cut-out under the pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CutoutHandle {
    /// A corner between two sides.
    Corner(usize),
    /// The middle of a side; dragging it bends the side into an arc.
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
    pub(crate) picked: Option<CutoutHandle>,
    drag: Option<(Id, CutoutHandle)>,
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

/// Where the handle of side `i` sits: on the arc, or halfway along the line.
fn side_point(points: &[Point], arcs: &[Option<Point>], i: usize) -> Point {
    arcs.get(i).copied().flatten().unwrap_or_else(|| {
        let (a, b) = (points[i], points[(i + 1) % points.len()]);
        Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0)
    })
}

/// Every handle of a cut-out and where it sits.
pub(crate) fn handles(cut: &Cutout) -> Vec<(CutoutHandle, Point)> {
    if let Some((center, radius)) = cut.as_circle() {
        return vec![(
            CutoutHandle::Radius,
            Point::new(center.x + radius, center.y),
        )];
    }
    let (points, arcs) = cut.edges();
    let corners = points
        .iter()
        .enumerate()
        .map(|(i, p)| (CutoutHandle::Corner(i), *p));
    let sides = (0..points.len()).map(|i| (CutoutHandle::Side(i), side_point(&points, &arcs, i)));
    corners.chain(sides).collect()
}

/// The handle within eight screen points of `at`, corners first.
fn handle_at(cut: &Cutout, at: Point, zoom: f32) -> Option<CutoutHandle> {
    handles(cut)
        .into_iter()
        .find(|(_, p)| p.distance(at) * f64::from(zoom) <= 8.0)
        .map(|(handle, _)| handle)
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

impl App {
    /// The one selected cut-out, while its handles can be used.
    pub(crate) fn edited_cutout(&self) -> Option<&Cutout> {
        if self.tab != Tab::Pcb || !matches!(self.tool, Tool::Select) {
            return None;
        }
        let id = self.selected?;
        self.project.board.cutouts.iter().find(|c| c.id == id)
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
                if ui.kind == CutoutKind::Polygon {
                    painter.circle_stroke(
                        camera.screen(start, rect),
                        start.distance(end) as f32 * camera.zoom,
                        stroke,
                    );
                } else {
                    path = vec![
                        start,
                        Point::new(end.x, start.y),
                        end,
                        Point::new(start.x, end.y),
                        start,
                    ];
                }
            } else if !path.is_empty() {
                path.extend(cursor.map(snap));
            }
            let screen: Vec<egui::Pos2> = path.iter().map(|p| camera.screen(*p, rect)).collect();
            painter.add(egui::Shape::line(screen, stroke));
        }
        let Some(cut) = self.edited_cutout() else {
            return;
        };
        for (handle, at) in handles(cut) {
            let dragged = self.cutout_ui.drag.is_some_and(|(_, h)| h == handle);
            let at = match self.cutout_ui.drag_to {
                Some(to) if dragged => to,
                _ => at,
            };
            let at = camera.screen(at, rect);
            let size = if self.cutout_ui.picked == Some(handle) {
                6.0
            } else {
                4.0
            };
            if matches!(handle, CutoutHandle::Side(_)) {
                painter.circle_stroke(at, size, stroke);
            } else {
                painter.rect_filled(
                    egui::Rect::from_center_size(at, egui::vec2(size * 2.0, size * 2.0)),
                    1.0,
                    accent,
                );
            }
        }
    }

    /// Drag a corner, a side or the rim of the selected cut-out.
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
            && let Some(handle) = self.edited_cutout().and_then(|c| handle_at(c, pos, zoom))
        {
            self.cutout_ui.picked = Some(handle);
        }
        if response.drag_started_by(egui::PointerButton::Primary) {
            // The drag starts a few points after the press: the handle is where
            // the press landed.
            let grabbed = press.unwrap_or(pos);
            let hit = self
                .edited_cutout()
                .and_then(|c| handle_at(c, grabbed, zoom).map(|h| (c.id, h)));
            if let Some((id, handle)) = hit {
                self.edit.press = None;
                self.cutout_ui.picked = Some(handle);
                self.cutout_ui.drag = Some((id, handle));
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
        match handle {
            CutoutHandle::Corner(index) => self.run(
                "board.cutout.set_point",
                json!({"id":id,"index":index,"at":point_json(to)}),
            ),
            CutoutHandle::Side(segment) => self.run(
                "board.cutout.set_arc",
                json!({"id":id,"segment":segment,"mid":point_json(to)}),
            ),
            CutoutHandle::Radius => {
                let centre = self
                    .project
                    .board
                    .cutouts
                    .iter()
                    .find(|c| c.id == id)
                    .map(Cutout::center);
                if let Some(centre) = centre {
                    self.run(
                        "board.cutout.resize",
                        json!({"id":id,"radius":centre.distance(to)}),
                    );
                }
            }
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
                .named("Cutout circle radius");
            });
        }
        if self.cutout_ui.kind == CutoutKind::Polygon {
            let mut sides = self.cutout_ui.polygon_sides();
            ui.horizontal(|ui| {
                ui.label(t!("cutout.sides"));
                ui.add(egui::DragValue::new(&mut sides).range(3..=60))
                    .on_hover_text(t!("cutout.sides.tip"))
                    .named("Cutout sides");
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
                match self.cutout_ui.picked {
                    Some(CutoutHandle::Corner(index)) => {
                        if ui
                            .button(t!("cutout.remove_corner"))
                            .on_hover_text(t!("cutout.remove_corner.tip"))
                            .clicked()
                        {
                            self.cutout_ui.picked = None;
                            self.run("board.cutout.remove_point", json!({"id":id,"index":index}));
                        }
                    }
                    Some(CutoutHandle::Side(segment)) => {
                        let (points, arcs) = cut.edges();
                        if segment < points.len() {
                            if ui
                                .button(t!("cutout.add_corner"))
                                .on_hover_text(t!("cutout.add_corner.tip"))
                                .clicked()
                            {
                                let at = side_point(&points, &arcs, segment);
                                self.run(
                                    "board.cutout.insert_point",
                                    json!({"id":id,"index":segment + 1,"at":point_json(at)}),
                                );
                            }
                            if arcs.get(segment).copied().flatten().is_some()
                                && ui
                                    .button(t!("cutout.straighten"))
                                    .on_hover_text(t!("cutout.straighten.tip"))
                                    .clicked()
                            {
                                self.run(
                                    "board.cutout.set_arc",
                                    json!({"id":id,"segment":segment}),
                                );
                            }
                        } else {
                            self.cutout_ui.picked = None;
                        }
                    }
                    Some(CutoutHandle::Radius) | None => {
                        ui.label(
                            crate::fonts::caption(t!("cutout.handles_hint")).color(self.muted()),
                        );
                    }
                }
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
