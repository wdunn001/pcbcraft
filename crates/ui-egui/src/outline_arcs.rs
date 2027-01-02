//! Draw and edit circular arcs on the board outline: canvas handles, drags,
//! and the edge inspector. Every change uses the typed `board.outline_*`
//! engine commands.

use super::*;
use pcbcraft_doc::segment_arc;
use pcbcraft_geom::Point;

/// What on the outline the pointer is over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OutlineHit {
    Vertex(usize),
    ArcMid(usize),
    Segment(usize),
}

/// In-flight drag of a vertex, an arc midpoint or a whole side.
#[derive(Clone, Copy, Debug)]
enum OutlineDrag {
    Vertex(usize),
    ArcMid(usize),
    /// The side and where it was grabbed.
    Side(usize, Point),
}

/// Selection, inspector drafts and drag state for outline editing.
#[derive(Default)]
pub(crate) struct OutlineUi {
    pub(crate) segment: Option<usize>,
    pub(crate) radius: f64,
    pub(crate) convex: bool,
    loaded: Option<usize>,
    /// The "Start from a rectangle" window is open.
    pub(crate) rect_open: bool,
    /// Width typed in that window, in millimetres.
    pub(crate) rect_w: f64,
    /// Height typed in that window, in millimetres.
    pub(crate) rect_h: f64,
    /// The part last clicked or grabbed.
    part: Option<OutlineHit>,
    /// Typed distance for moving the picked side.
    offset: f64,
    drag: Option<OutlineDrag>,
    drag_preview: Option<Point>,
}

impl OutlineUi {
    pub(crate) fn clear_pick(&mut self) {
        self.segment = None;
        self.loaded = None;
        self.part = None;
    }

    /// The picked corner, when a corner was picked.
    pub(crate) fn corner(&self) -> Option<usize> {
        match self.part {
            Some(OutlineHit::Vertex(i)) if self.segment.is_some() => Some(i),
            _ => None,
        }
    }

    /// The picked side, when a side was picked.
    pub(crate) fn side(&self) -> Option<usize> {
        match self.part {
            Some(OutlineHit::Segment(i)) if self.segment.is_some() => Some(i),
            _ => None,
        }
    }

    /// The side picked by its curve marker, when that marker was picked.
    pub(crate) fn curve(&self) -> Option<usize> {
        match self.part {
            Some(OutlineHit::ArcMid(i)) if self.segment.is_some() => Some(i),
            _ => None,
        }
    }

    /// Segment for side offset and arrow nudge when a side or curve marker is picked.
    pub(crate) fn side_move_segment(&self) -> Option<usize> {
        match self.part {
            Some(OutlineHit::Segment(i) | OutlineHit::ArcMid(i)) if self.segment.is_some() => {
                Some(i)
            }
            _ => None,
        }
    }

    pub(crate) fn cancel_drag(&mut self) {
        self.drag = None;
        self.drag_preview = None;
    }

    pub(crate) fn pick(&mut self, hit: OutlineHit, points: &[Point], arcs: &[Option<Point>]) {
        self.part = Some(hit);
        self.segment = Some(match hit {
            OutlineHit::Vertex(i) | OutlineHit::ArcMid(i) | OutlineHit::Segment(i) => i,
        });
        if self.loaded != self.segment {
            self.loaded = self.segment;
            self.radius = 5.0;
            self.convex = true;
            if let Some(seg) = self.segment
                && let Some(arc) = segment_arc(points, arcs, seg)
            {
                self.radius = arc.radius;
            }
        }
    }

    pub(crate) fn drag_active(&self) -> bool {
        self.drag.is_some()
    }

    fn sync_radius_from_shape(&mut self, points: &[Point], arcs: &[Option<Point>]) {
        let Some(seg) = self.segment else {
            return;
        };
        if let Some(arc) = segment_arc(points, arcs, seg) {
            self.radius = arc.radius;
        }
    }
}

fn near(zoom: f32, dist: f64, px: f64) -> bool {
    dist * zoom as f64 <= px
}

fn segment_distance(point: Point, from: Point, to: Point) -> f64 {
    let dx = to.x - from.x;
    let dy = to.y - from.y;
    let span = dx * dx + dy * dy;
    if span < 1e-12 {
        return point.distance(from);
    }
    let along = ((point.x - from.x) * dx + (point.y - from.y) * dy) / span;
    let along = along.clamp(0.0, 1.0);
    point.distance(Point::new(from.x + dx * along, from.y + dy * along))
}

fn distance_to_segment(points: &[Point], arcs: &[Option<Point>], i: usize, pos: Point) -> f64 {
    let n = points.len();
    let from = points[i];
    let to = points[(i + 1) % n];
    if let Some(arc) = segment_arc(points, arcs, i) {
        let steps = 24;
        (0..steps)
            .map(|k| {
                let t0 = k as f64 / steps as f64;
                let t1 = (k + 1) as f64 / steps as f64;
                segment_distance(pos, arc.point_at(t0), arc.point_at(t1))
            })
            .fold(f64::INFINITY, f64::min)
    } else {
        segment_distance(pos, from, to)
    }
}

fn arc_mid_display(points: &[Point], arcs: &[Option<Point>], i: usize) -> Point {
    if let Some(mid) = arcs.get(i).and_then(|m| *m) {
        return mid;
    }
    let n = points.len();
    let a = points[i];
    let b = points[(i + 1) % n];
    Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0)
}

/// Closest outline feature under `pos`, if any.
pub(crate) fn pick_at(
    points: &[Point],
    arcs: &[Option<Point>],
    pos: Point,
    zoom: f32,
) -> Option<OutlineHit> {
    if points.len() < 3 {
        return None;
    }
    let n = points.len();
    for (i, p) in points.iter().enumerate() {
        if near(zoom, p.distance(pos), 8.0) {
            return Some(OutlineHit::Vertex(i));
        }
    }
    // Match cut-out hit order: straight edges before curve markers, then arced edges.
    for i in 0..n {
        if arcs.get(i).and_then(|m| *m).is_none()
            && near(zoom, distance_to_segment(points, arcs, i, pos), 6.0)
        {
            return Some(OutlineHit::Segment(i));
        }
    }
    for i in 0..n {
        let mid = arc_mid_display(points, arcs, i);
        if near(zoom, mid.distance(pos), 7.0) {
            return Some(OutlineHit::ArcMid(i));
        }
    }
    for i in 0..n {
        if arcs.get(i).and_then(|m| *m).is_some()
            && near(zoom, distance_to_segment(points, arcs, i, pos), 6.0)
        {
            return Some(OutlineHit::Segment(i));
        }
    }
    None
}

/// Screen polyline for one outline edge (straight or sampled arc).
pub(super) fn edge_screen_points(
    points: &[Point],
    arcs: &[Option<Point>],
    i: usize,
    camera: Camera,
    rect: Rect,
) -> Vec<egui::Pos2> {
    let n = points.len();
    let mut out = vec![camera.screen(points[i], rect)];
    if let Some(arc) = segment_arc(points, arcs, i) {
        let steps = 24;
        for k in 1..steps {
            out.push(camera.screen(arc.point_at(k as f64 / steps as f64), rect));
        }
    }
    out.push(camera.screen(points[(i + 1) % n], rect));
    out
}

impl App {
    pub(super) fn paint_outline_handles(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        camera: Camera,
        cursor: Option<Point>,
    ) {
        // The handles are board geometry. The sheet shares this canvas, so they must not show there.
        if self.tab != Tab::Pcb || !self.board_edge_shown() {
            return;
        }
        let (points, arcs) = self.editing_shape();
        if points.len() < 3 || !matches!(self.tool, Tool::Select) {
            return;
        }
        let (points, arcs) = (points.as_slice(), arcs.as_slice());
        let n = points.len();
        let accent = self.accent();
        let stroke = Stroke::new(1.5, accent);
        let hovered = cursor.and_then(|at| {
            pick_at(points, arcs, at, camera.zoom).and_then(|hit| match hit {
                OutlineHit::Segment(i) => Some(i),
                _ => None,
            })
        });
        let lit = [hovered, self.outline_ui.side(), self.outline_ui.curve()];
        for side in lit.into_iter().flatten() {
            let edge = edge_screen_points(points, arcs, side, camera, rect);
            painter.add(egui::Shape::line(edge, Stroke::new(3.0, accent)));
        }
        // Corners are squares; curve markers are round, filled once curved.
        #[allow(clippy::needless_range_loop)]
        for i in 0..n {
            let at = camera.screen(points[i], rect);
            let size = if self.outline_ui.corner() == Some(i) {
                11.0
            } else {
                8.0
            };
            let square = egui::Rect::from_center_size(at, egui::vec2(size, size));
            painter.rect_filled(square, 1.0, accent);
        }
        for i in 0..n {
            let mid = arc_mid_display(points, arcs, i);
            let at = camera.screen(mid, rect);
            let size = if self.outline_ui.curve() == Some(i)
                || self.outline_ui.side() == Some(i)
                || self.outline_ui.corner() == Some(i)
            {
                6.0
            } else {
                5.0
            };
            if arcs.get(i).and_then(|m| *m).is_some() {
                painter.circle_filled(at, size, accent);
            } else {
                painter.circle_stroke(at, size, stroke);
            }
        }
        if let Some(OutlineDrag::Side(i, from)) = self.outline_ui.drag
            && let Some(to) = self.outline_ui.drag_preview
            && let Ok((moved, bent)) =
                pcbcraft_doc::move_side(points, arcs, i, Point::new(to.x - from.x, to.y - from.y))
        {
            for side in 0..moved.len() {
                let edge = edge_screen_points(&moved, &bent, side, camera, rect);
                painter.add(egui::Shape::dashed_line(&edge, stroke, 4.0, 3.0));
            }
        }
        if let Some(OutlineDrag::Vertex(i)) = self.outline_ui.drag {
            if let Some(preview) = self.outline_ui.drag_preview {
                let at = camera.screen(preview, rect);
                painter.circle_stroke(at, 6.0, Stroke::new(2.0, accent));
            } else {
                let at = camera.screen(points[i], rect);
                painter.circle_stroke(at, 6.0, Stroke::new(2.0, accent));
            }
        }
        if let Some(OutlineDrag::ArcMid(i)) = self.outline_ui.drag {
            let preview = self
                .outline_ui
                .drag_preview
                .unwrap_or_else(|| arc_mid_display(points, arcs, i));
            let edge = edge_screen_points(points, arcs, i, camera, rect);
            painter.add(egui::Shape::dashed_line(
                &edge,
                Stroke::new(1.0, accent.gamma_multiply(0.6)),
                4.0,
                3.0,
            ));
            let at = camera.screen(preview, rect);
            painter.circle_stroke(at, 6.0, Stroke::new(2.0, accent));
        }
    }

    pub(crate) fn outline_canvas_drag(
        &mut self,
        response: &egui::Response,
        cursor: Option<Point>,
        press: Option<Point>,
        zoom: f32,
    ) {
        if !matches!(self.tool, Tool::Select) || self.tab != Tab::Pcb {
            self.outline_ui.drag = None;
            self.outline_ui.drag_preview = None;
            return;
        }
        let Some(pos) = cursor else {
            return;
        };
        let (points, arcs) = self.editing_shape();
        // The drag starts a few pixels after the press; the corner is where the press landed.
        let grabbed = press.unwrap_or(pos);
        if response.drag_started_by(egui::PointerButton::Primary)
            && let Some(hit) = pick_at(&points, &arcs, grabbed, zoom)
        {
            self.edit.press = None;
            self.select(None);
            self.outline_ui.pick(hit, &points, &arcs);
            self.outline_ui.drag = Some(match hit {
                OutlineHit::Vertex(i) => OutlineDrag::Vertex(i),
                OutlineHit::ArcMid(i) => OutlineDrag::ArcMid(i),
                OutlineHit::Segment(i) => OutlineDrag::Side(i, crate::canvas::snap(grabbed)),
            });
            self.outline_ui.drag_preview = Some(crate::canvas::snap(pos));
        }
        if response.dragged_by(egui::PointerButton::Primary) && self.outline_ui.drag.is_some() {
            self.outline_ui.drag_preview = Some(crate::canvas::snap(pos));
        }
        if response.drag_stopped_by(egui::PointerButton::Primary) {
            let Some(drag) = self.outline_ui.drag.take() else {
                return;
            };
            let at = crate::canvas::snap(self.outline_ui.drag_preview.take().unwrap_or(pos));
            match drag {
                OutlineDrag::Vertex(i) => self.shape_move_corner(i, at),
                OutlineDrag::ArcMid(i) => self.shape_bend_edge(i, at),
                OutlineDrag::Side(i, from) => {
                    if from != at {
                        self.outline_move_side(i, Point::new(at.x - from.x, at.y - from.y));
                    }
                }
            }
            let (points, arcs) = self.editing_shape();
            self.outline_ui.sync_radius_from_shape(&points, &arcs);
        }
    }

    /// The part of the outline under the pointer, for its cursor and tooltip.
    pub(crate) fn outline_part_at(
        &self,
        pos: Point,
        zoom: f32,
    ) -> Option<crate::cutout_edit::CutoutHandle> {
        use crate::cutout_edit::CutoutHandle;
        let (points, arcs) = self.editing_shape();
        pick_at(&points, &arcs, pos, zoom).map(|hit| match hit {
            OutlineHit::Vertex(i) => CutoutHandle::Corner(i),
            OutlineHit::ArcMid(i) => CutoutHandle::Curve(i),
            OutlineHit::Segment(i) => CutoutHandle::Side(i),
        })
    }

    pub(crate) fn try_pick_outline(&mut self, pos: Point, zoom: f32) -> bool {
        if self.tab != Tab::Pcb || !matches!(self.tool, Tool::Select) || !self.board_edge_shown() {
            return false;
        }
        let (points, arcs) = self.editing_shape();
        let Some(hit) = pick_at(&points, &arcs, pos, zoom) else {
            return false;
        };
        self.select(None);
        self.outline_ui.pick(hit, &points, &arcs);
        true
    }

    pub(crate) fn outline_inspector(&mut self, ui: &mut egui::Ui) {
        let own = self.active_own_shape();
        self.shape_summary_section(ui, own);
        let Some(seg) = self.outline_ui.segment else {
            ui.label(crate::fonts::caption(t!("board.outline.select_hint")).color(self.muted()));
            return;
        };
        let (points, arcs) = self.editing_shape();
        let n = points.len();
        if seg >= n {
            return;
        }
        let curved = arcs.get(seg).and_then(|m| *m).is_some();
        ui.label(crate::fonts::caption(t!("cutout.handles_hint")).color(self.muted()));
        if self.outline_ui.side_move_segment().is_some() {
            ui.horizontal(|ui| {
                ui.label(t!("shape.side.offset"));
                ui.add(crate::number_entry::localized_active(
                    egui::DragValue::new(&mut self.outline_ui.offset)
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
                        pcbcraft_doc::side_offset(&points, seg, self.outline_ui.offset)
                {
                    self.outline_move_side(seg, delta);
                }
            });
        }
        ui_kit::section::section(
            ui,
            "board-edge",
            &t!("board.outline.section"),
            &t!("board.outline.section.tip"),
            |ui| {
                ui.label(t!(
                    "board.outline.segment_label",
                    index = seg + 1,
                    count = n
                ));
                ui.horizontal(|ui| {
                    ui.label(t!("board.outline.radius"));
                    ui.add(crate::number_entry::localized_active(
                        egui::DragValue::new(&mut self.outline_ui.radius)
                            .speed(0.5)
                            .range(0.1..=10_000.0)
                            .suffix(format!(" {}", t!("unit.mm"))),
                        3,
                    ))
                    .named(&t!("a11y.board_edge_corner_radius"))
                    .on_hover_text(t!("board.outline.radius.tip"));
                });
                ui.horizontal(|ui| {
                    ui.selectable_value(
                        &mut self.outline_ui.convex,
                        true,
                        t!("board.outline.side_convex"),
                    )
                    .on_hover_text(t!("board.outline.side_convex.tip"));
                    ui.selectable_value(
                        &mut self.outline_ui.convex,
                        false,
                        t!("board.outline.side_concave"),
                    )
                    .on_hover_text(t!("board.outline.side_concave.tip"));
                });
                if ui
                    .button(t!("board.outline.apply_radius"))
                    .on_hover_text(t!("board.outline.apply_radius.tip"))
                    .clicked()
                {
                    self.shape_round_edge(seg, self.outline_ui.radius, self.outline_ui.convex);
                    let (points, arcs) = self.editing_shape();
                    self.outline_ui.sync_radius_from_shape(&points, &arcs);
                }
                if ui
                    .add_enabled(curved, egui::Button::new(t!("board.outline.straighten")))
                    .on_hover_text(if curved {
                        t!("board.outline.straighten.tip")
                    } else {
                        t!("board.outline.straighten_already")
                    })
                    .clicked()
                {
                    self.shape_straighten_edge(seg);
                }
                if ui
                    .add_enabled(
                        n < crate::layer_shape_edit::MAX_CORNERS,
                        egui::Button::new(t!("shape.corner.add")),
                    )
                    .on_hover_text(t!("shape.corner.add.tip"))
                    .clicked()
                {
                    self.shape_add_corner(seg);
                }
                if let Some(corner) = self.outline_ui.corner()
                    && ui
                        .button(t!("shape.corner.remove"))
                        .on_hover_text(if n == 3 {
                            t!("shape.corner.too_few")
                        } else {
                            t!("shape.corner.remove.tip")
                        })
                        .clicked()
                    && self.shape_remove_corner(corner)
                {
                    self.outline_ui.clear_pick();
                }
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pick_finds_a_vertex_before_the_open_edge() -> Result<(), String> {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = App::create(shared, Preferences::default(), None, None);
        app.refresh();
        app.run(
            "board.set_outline",
            json!({"points": [
                {"x":0.0,"y":0.0},
                {"x":40.0,"y":0.0},
                {"x":40.0,"y":30.0},
                {"x":0.0,"y":30.0}
            ]}),
        );
        let (points, arcs) = app.editing_shape();
        let hit = pick_at(&points, &arcs, Point::new(40.0, 0.0), 15.0).ok_or_else(|| {
            format!(
                "corner vertex: {} {:?}",
                app.message, app.project.board.outline
            )
        })?;
        assert_eq!(hit, OutlineHit::Vertex(1));
        Ok(())
    }

    #[test]
    fn pick_treats_a_straight_edge_midpoint_as_a_side() -> Result<(), String> {
        let points = vec![
            Point::new(0.0, 0.0),
            Point::new(40.0, 0.0),
            Point::new(40.0, 30.0),
            Point::new(0.0, 30.0),
        ];
        let arcs = vec![None; 4];
        let hit = pick_at(&points, &arcs, Point::new(20.0, 0.0), 10.0).ok_or("no hit")?;
        assert_eq!(hit, OutlineHit::Segment(0));
        Ok(())
    }

    #[test]
    fn pick_finds_the_arc_marker_on_a_curved_side() -> Result<(), String> {
        let points = vec![
            Point::new(0.0, 0.0),
            Point::new(40.0, 0.0),
            Point::new(40.0, 30.0),
            Point::new(0.0, 30.0),
        ];
        let arcs = vec![Some(Point::new(20.0, -3.0)), None, None, None];
        let hit = pick_at(&points, &arcs, Point::new(20.0, -3.0), 10.0).ok_or("no hit")?;
        assert_eq!(hit, OutlineHit::ArcMid(0));
        Ok(())
    }

    #[test]
    fn pick_finds_the_curve_marker_beside_a_straight_side() -> Result<(), String> {
        let points = vec![
            Point::new(10.0, 10.0),
            Point::new(30.0, 10.0),
            Point::new(30.0, 22.0),
            Point::new(10.0, 22.0),
        ];
        let arcs = vec![None; 4];
        let hit = pick_at(&points, &arcs, Point::new(30.7, 16.0), 10.0).ok_or("no hit")?;
        assert_eq!(hit, OutlineHit::ArcMid(1));
        Ok(())
    }

    #[test]
    fn picked_curve_marker_gets_side_nudge_and_offset_in_inspector() -> Result<(), String> {
        use crate::a11y::audit;
        use crate::ui_kit::testing::{self, frame};

        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = App::create(shared, Preferences::default(), None, None);
        app.refresh();
        app.change_tab(Tab::Pcb);
        app.run(
            "board.set_outline",
            json!({"points": [
                {"x":10.0,"y":10.0},
                {"x":30.0,"y":10.0},
                {"x":30.0,"y":22.0},
                {"x":10.0,"y":22.0}
            ], "keep_position": true}),
        );
        assert!(
            app.try_pick_outline(Point::new(30.7, 16.0), 10.0),
            "the curve marker beside a straight side should be picked: {}",
            app.message
        );
        let before = app.project.board.outline.clone();
        let keys = egui::Context::default();
        keys.input_mut(|i| {
            i.events.push(egui::Event::Key {
                key: egui::Key::ArrowRight,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            });
        });
        app.shape_keys(&keys);
        assert_ne!(
            app.project.board.outline, before,
            "arrow nudge should move the outline when a curve marker is picked: {}",
            app.message
        );

        let ctx = testing::context(false);
        let out = frame(&ctx, vec![], |ui| app.outline_inspector(ui));
        let offset_name = t!("a11y.side_offset");
        assert!(
            audit::interactive_nodes(&out)
                .into_iter()
                .any(|(_, name)| name == offset_name),
            "the inspector should show the side offset control for a picked curve marker"
        );
        Ok(())
    }

    #[test]
    fn pick_misses_when_the_probe_is_too_far_from_edge_and_marker() -> Result<(), String> {
        let points = vec![
            Point::new(10.0, 10.0),
            Point::new(30.0, 10.0),
            Point::new(30.0, 22.0),
            Point::new(10.0, 22.0),
        ];
        let arcs = vec![None; 4];
        assert_eq!(pick_at(&points, &arcs, Point::new(31.0, 13.5), 10.0), None);
        Ok(())
    }
}
