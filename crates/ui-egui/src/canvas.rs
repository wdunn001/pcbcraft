//! Canvas drawing and interaction for PCB and schematic tabs.
//!
//! Owns world-to-screen, selection, picking, view controls, and layer paint.
//! Commands go to the engine only. This module never mutates the project.
//!
//! # Rules
//! - Drawing uses mm world coordinates. Pixel conversion happens in one place.
//! - Selection and picking return ids, never raw geometry.
//!
//! # Dependencies
//! - crates/doc/src/lib.rs
//! - crates/geom/src/lib.rs
//! - crates/ui-egui/src/lib.rs
//! - crates/ui-egui/src/arrange.rs
//!
use super::*;
use egui::{Align2, Color32, Pos2, Sense};
use pcbcraft_doc::{Component, Id, Layer, PinRef, Project};
use text_style::{TextRole, font_mm, role_font};

#[cfg(test)]
thread_local! {
    /// Test-only: the selection outline of the last selected part painted on this
    /// thread, and the screen box of its drawn points, so a story can compare them.
    pub(crate) static LAST_OUTLINE: std::cell::Cell<Option<(Rect, Rect)>> =
        const { std::cell::Cell::new(None) };
}
/// Gap between a part's drawn box (with its labels) and its selection outline, in points.
pub(crate) const OUTLINE_MARGIN: f32 = 9.0;

/// Distance from a part's centre to its reference and value text, in points.
fn symbol_label_offset(c: &Component, zoom: f32) -> f32 {
    if c.library_symbol.is_some() {
        c.drawing_points()
            .iter()
            .map(|p| p.rotate(-c.rotation).y.abs())
            .fold(0.0, f64::max) as f32
            * zoom
            + 14.0
    } else {
        // Half extent of the built-in body across the pin axis, in millimetres.
        let half_height = match c.kind.as_str() {
            "connector" => 2.5,
            "capacitor" => 2.0,
            "led" => 4.0,
            _ => 1.0,
        };
        let (sine, cosine) = c.rotation.to_radians().sin_cos();
        (5.0 * sine.abs() + half_height * cosine.abs() + 1.5) as f32 * zoom
    }
}

/// Radius of the circle on each schematic pin, in points.
const PIN_RADIUS: f32 = 3.5;

/// Which of the sheet's text colours a symbol label takes.
#[derive(Clone, Copy)]
enum LabelInk {
    Text,
    Muted,
    Pin,
}

/// One piece of text a schematic part draws, placed on screen.
struct SymbolLabel {
    at: Pos2,
    anchor: Align2,
    text: String,
    role: TextRole,
    ink: LabelInk,
}

/// Every text a schematic part draws: pin names and numbers, reference and value.
///
/// # Rules
/// - The one place that places symbol text. `App::symbol` paints this list and
///   `symbol_outline` measures it, so the outline cannot miss a label.
fn symbol_labels(c: &Component, camera: Camera, rect: Rect, p: &Project) -> Vec<SymbolLabel> {
    let at = |local: Point| camera.screen(c.position.offset(local.rotate(-c.rotation)), rect);
    let center = camera.screen(c.position, rect);
    let mut labels = Vec::new();
    let mut add = |at: Pos2, anchor: Align2, text: &str, role: TextRole, ink: LabelInk| {
        labels.push(SymbolLabel {
            at,
            anchor,
            text: text.to_owned(),
            role,
            ink,
        });
    };
    if let Some(library) = &c.library_symbol {
        for pin in library.definition.pins.iter().filter(|p| {
            (p.unit == 0 && library.unit == 1 || p.unit == library.unit)
                && p.body_style <= 1
                && p.name != "~"
                && !p.name.is_empty()
        }) {
            let label_at = if pin.visible {
                pin.stem_end()
            } else {
                pin.position
            };
            // The name reads inside the body: right-aligned and left of the
            // stem end for a pin on the right, hung below it for a pin on top.
            let stem = at(pin.stem_end()) - at(pin.position);
            let (anchor, shift) = if stem.x.abs() >= stem.y.abs() {
                if stem.x < 0.0 {
                    (Align2::RIGHT_BOTTOM, Vec2::new(-3.0, -3.0))
                } else {
                    (Align2::LEFT_BOTTOM, Vec2::new(3.0, -3.0))
                }
            } else if stem.y > 0.0 {
                (Align2::LEFT_TOP, Vec2::new(3.0, 3.0))
            } else {
                (Align2::LEFT_BOTTOM, Vec2::new(3.0, -3.0))
            };
            add(
                at(label_at) + shift,
                anchor,
                &pin.name,
                TextRole::PinName,
                LabelInk::Muted,
            );
        }
    } else if c.kind == "led" {
        for (x, name) in [(-3.6, "A"), (3.6, "K")] {
            add(
                at(Point::new(x, 1.4)),
                Align2::CENTER_TOP,
                name,
                TextRole::PinName,
                LabelInk::Text,
            );
        }
    }
    let is_connector = c.library_symbol.is_none() && c.kind == "connector";
    for pin in &c.pins {
        let position = at(pin.offset);
        let toward = center - position;
        let spot = if toward.x.abs() >= toward.y.abs() {
            position + Vec2::new(toward.x.signum() * 7.0, -10.0)
        } else {
            position + Vec2::new(9.0, toward.y.signum() * 9.0)
        };
        add(
            spot,
            Align2::CENTER_CENTER,
            &pin.number,
            TextRole::PinNumber,
            LabelInk::Pin,
        );
        if is_connector {
            // A connector names each pin by the net it carries.
            let generic = pin.name.len() <= 1 || pin.name.starts_with("Pin");
            let name = match pin.net {
                Some(net) if generic => p.net_name(net).to_string(),
                _ => pin.name.clone(),
            };
            add(
                at(Point::new(pin.offset.x.signum() * 2.7, 0.0)),
                if toward.x.signum() > 0.0 {
                    Align2::LEFT_CENTER
                } else {
                    Align2::RIGHT_CENTER
                },
                &name,
                TextRole::PinName,
                LabelInk::Text,
            );
        }
    }
    let label_offset = symbol_label_offset(c, camera.zoom);
    add(
        center - Vec2::new(0.0, label_offset),
        Align2::CENTER_BOTTOM,
        &c.reference,
        TextRole::Reference,
        LabelInk::Text,
    );
    add(
        center + Vec2::new(0.0, label_offset),
        Align2::CENTER_TOP,
        &c.value,
        TextRole::Value,
        LabelInk::Text,
    );
    labels
}

/// Boxes around what a built-in symbol draws besides its pins, as left, top, right and
/// bottom in millimetres on the part's own axes. `App::symbol` draws these shapes.
fn builtin_body(kind: &str) -> &'static [[f64; 4]] {
    const LEADS: [f64; 4] = [-5.0, 0.0, 5.0, 0.0];
    match kind {
        "capacitor" => &[LEADS, [-0.7, -2.0, 0.7, 2.0]],
        // The body, then the emission arrows above it.
        "led" => &[LEADS, [-2.0, -2.0, 2.0, 2.0], [0.0, -3.9, 3.2, -2.4]],
        "test_point" => &[[-5.0, 0.0, 0.0, 0.0], [-1.6, -1.6, 1.6, 1.6]],
        "connector" => &[LEADS, [-3.5, -2.5, 3.5, 2.5]],
        _ => &[LEADS, [-3.0, -1.0, 3.0, 1.0]],
    }
}

/// Screen box of a drawn schematic part and its selection outline.
///
/// Returns `(drawn, outline)`. `drawn` is the symbol body and pins. `outline`
/// adds every text the part draws and a margin. `c` is the part at the sheet
/// position.
///
/// # Rules
/// - One place computes the outline. Painting and resize drags use the same box.
/// - Text is measured with the fonts of `ctx`, from the list `App::symbol` paints.
pub(crate) fn symbol_outline(
    c: &Component,
    camera: Camera,
    rect: Rect,
    p: &Project,
    ctx: &egui::Context,
) -> (Rect, Rect) {
    let at = |local: Point| camera.screen(c.position.offset(local.rotate(-c.rotation)), rect);
    let mut drawn = Rect::from_center_size(camera.screen(c.position, rect), Vec2::ZERO);
    if c.library_symbol.is_some() {
        for point in c.drawing_points() {
            drawn.extend_with(at(point));
        }
    } else {
        for [left, top, right, bottom] in builtin_body(&c.kind) {
            for (x, y) in [(left, top), (right, top), (right, bottom), (left, bottom)] {
                drawn.extend_with(at(Point::new(*x, *y)));
            }
        }
    }
    for pin in &c.pins {
        drawn = drawn.union(Rect::from_center_size(
            at(pin.offset),
            Vec2::splat(2.0 * PIN_RADIUS),
        ));
    }
    let bounds = symbol_labels(c, camera, rect, p)
        .into_iter()
        .filter(|label| !label.text.is_empty())
        .fold(drawn, |bounds, label| {
            let font = role_font(label.role, camera.zoom);
            let size = ctx.fonts_mut(|fonts| {
                fonts
                    .layout_no_wrap(label.text, font, Color32::PLACEHOLDER)
                    .size()
            });
            bounds.union(label.anchor.anchor_size(label.at, size))
        });
    (drawn, bounds.expand(OUTLINE_MARGIN))
}

/// Screen anchors for a footprint's reference above and value below the courtyard.
fn board_part_label_anchors(
    f: &pcbcraft_doc::Footprint,
    p: &Project,
    boxes: Option<&(Vec<Pos2>, Vec<Pos2>)>,
    camera: Camera,
    rect: Rect,
    gap: f32,
) -> (Pos2, Pos2) {
    if let Some((_, courtyard)) = boxes {
        let top = courtyard.iter().fold(f32::INFINITY, |m, q| m.min(q.y));
        let bottom = courtyard.iter().fold(f32::NEG_INFINITY, |m, q| m.max(q.y));
        let mid = courtyard.iter().map(|q| q.x).sum::<f32>() / courtyard.len().max(1) as f32;
        return (Pos2::new(mid, top - gap), Pos2::new(mid, bottom + gap));
    }
    let points = f
        .drawing_points(p)
        .into_iter()
        .map(|point| f.turn(point))
        .collect::<Vec<_>>();
    let min = points
        .iter()
        .fold(Point::new(f64::INFINITY, f64::INFINITY), |m, q| {
            Point::new(m.x.min(q.x), m.y.min(q.y))
        });
    let max = points
        .iter()
        .fold(Point::new(f64::NEG_INFINITY, f64::NEG_INFINITY), |m, q| {
            Point::new(m.x.max(q.x), m.y.max(q.y))
        });
    let label_x = (min.x + max.x) / 2.0;
    let (top_y, bottom_y) = if camera.up {
        (max.y, min.y)
    } else {
        (min.y, max.y)
    };
    let reference_at =
        camera.screen(f.position.offset(Point::new(label_x, top_y)), rect) - Vec2::new(0.0, gap);
    let value_at =
        camera.screen(f.position.offset(Point::new(label_x, bottom_y)), rect) + Vec2::new(0.0, gap);
    (reference_at, value_at)
}

/// Bounding rectangles of pads in screen space for label clearance.
fn footprint_pad_obstacles(
    f: &pcbcraft_doc::Footprint,
    camera: Camera,
    rect: Rect,
) -> Vec<board_labels::PadObstacle> {
    f.pads
        .iter()
        .filter_map(|pad| {
            let outline: Vec<Pos2> = pad
                .outline_points()
                .into_iter()
                .map(|q| camera.screen(f.place(q), rect))
                .collect();
            let mut bounds = Rect::NOTHING;
            for q in outline {
                bounds = bounds.union(Rect::from_center_size(q, Vec2::ZERO));
            }
            let through = pad.drill_capsule().is_some();
            (bounds.width() > 0.0 && bounds.height() > 0.0).then_some(board_labels::PadObstacle {
                rect: bounds.expand(board_labels::LABEL_CLEARANCE_PAD_PX),
                through,
            })
        })
        .collect()
}

fn courtyard_screen_bounds(boxes: &(Vec<Pos2>, Vec<Pos2>)) -> Rect {
    let mut bounds = Rect::NOTHING;
    for q in &boxes.1 {
        bounds = bounds.union(Rect::from_center_size(*q, Vec2::ZERO));
    }
    bounds
}

mod board_art;
pub(crate) mod context;
pub(crate) mod gestures;
pub(crate) mod ghost;
mod layer_shapes;
mod layout_art;
mod pick;

/// Side of the ruler strips at the canvas top and left, shared with the floating
/// view controls so they sit inside the margin the rulers leave.
pub(crate) const RULER_SIZE: f32 = 22.0;
mod board_labels;
pub(crate) use board_labels::edge_gap_px;
pub(crate) mod sheet;
pub(crate) mod text_style;
mod underlay;
mod wire_end_drag;

/// A `#rrggbb` stroke colour, or None for empty or malformed text.
pub(crate) fn hex_colour(text: &str) -> Option<Color32> {
    let digits = text.strip_prefix('#').filter(|d| d.len() == 6)?;
    let v = u32::from_str_radix(digits, 16).ok()?;
    Some(Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

/// Check whether a schematic object belongs to a given page.
///
/// Used to filter which objects appear when the user views a specific
/// schematic page, so the canvas only shows relevant geometry.
///
/// # Rules
/// - Returns false for objects on other pages or board objects.
///
/// # Dependencies
/// - crates/doc/src/lib.rs
///
/// # Do not
/// - Call from the board paint path; this is schematic-only.
fn on_page(p: &Project, page: Id, object: Id) -> bool {
    crate::page_scope::object_in_view(p, page, object)
}

/// Paints net names on wires, clear of every pin number on the page.
struct WireNames<'a> {
    painter: &'a egui::Painter,
    rect: Rect,
    camera: Camera,
    ink: Color32,
    /// Screen boxes of the pin numbers a name may not cover.
    numbers: Vec<Rect>,
}

impl<'a> WireNames<'a> {
    /// Measure the pin numbers of `page` as `symbol_labels` places them.
    fn new(
        painter: &'a egui::Painter,
        rect: Rect,
        camera: Camera,
        ink: Color32,
        p: &Project,
        page: Id,
    ) -> Self {
        let named = !p.wires.is_empty() || !p.drawn_wires.is_empty();
        let numbers = p
            .components
            .iter()
            .filter(|_| named)
            .flat_map(|c| c.schematic_views())
            .filter(|c| crate::page_scope::in_view(p, page, c.sheet))
            .flat_map(|c| symbol_labels(&c, camera, rect, p))
            .filter(|label| label.role == TextRole::PinNumber && !label.text.is_empty())
            .map(|label| {
                let font = role_font(label.role, camera.zoom);
                let size = painter.layout_no_wrap(label.text, font, ink).size();
                label.anchor.anchor_size(label.at, size)
            })
            .collect();
        Self {
            painter,
            rect,
            camera,
            ink,
            numbers,
        }
    }

    /// Paint `name` on `path`, or nothing when no run has room for it.
    fn paint(&self, path: &[Point], name: &str, fraction: f32) {
        let font = role_font(TextRole::NetName, self.camera.zoom);
        let galley = self.painter.layout_no_wrap(name.to_owned(), font, self.ink);
        if let Some(at) = sheet::wire_name_box(
            path,
            self.camera,
            self.rect,
            galley.size(),
            fraction,
            &self.numbers,
        ) {
            self.painter.galley(at.min, galley, self.ink);
        }
    }
}

/// Target of a right-click context menu on the canvas.
///
/// Identifies what object the user clicked so the menu can offer
/// relevant actions such as delete, edit, or inspect.
///
/// # Rules
/// - Carries only the minimum data needed to identify the target.
/// - The menu builder reads this and emits the appropriate commands.
///
/// # Dependencies
/// - crates/doc/src/lib.rs
///
/// # Do not
/// - Add fields beyond id and type; that data is in the project.
pub(super) enum CanvasMenuKind {
    Empty,
    Pin(PinRef),
    Pad(Id, String),
    Track(Id),
    Object(Id),
    /// A corner of the shape being edited.
    Corner,
}

/// World-space bounding box for a selected object.
///
/// # Rules
/// - Returns the tightest box. Works for components, tracks, vias, and schematic objects.
/// - Returns None when the id has no extent.
///
/// # Dependencies
/// - crates/doc/src/lib.rs
/// - crates/geom/src/lib.rs
///
/// # Do not
/// - Call repeatedly in the paint loop; cache the result per frame.
pub(crate) fn selection_bounds(project: &Project, id: Id) -> Option<(Point, Point)> {
    if let Some(c) = project.component(id) {
        let p = c.position;
        let pad = 3.0;
        return Some((
            Point::new(p.x - pad, p.y - pad),
            Point::new(p.x + pad, p.y + pad),
        ));
    }
    if let Some(f) = project.footprint(id) {
        let mut lo = f.position;
        let mut hi = f.position;
        for pad in &f.pads {
            let pos = f.pad_world_position(pad);
            lo = Point::new(lo.x.min(pos.x), lo.y.min(pos.y));
            hi = Point::new(hi.x.max(pos.x), hi.y.max(pos.y));
        }
        let pad = 1.0;
        return Some((
            Point::new(lo.x - pad, lo.y - pad),
            Point::new(hi.x + pad, hi.y + pad),
        ));
    }
    if let Some(track) = project.board.tracks.iter().find(|t| t.id == id) {
        let lo = Point::new(
            track.start.x.min(track.end.x),
            track.start.y.min(track.end.y),
        );
        let hi = Point::new(
            track.start.x.max(track.end.x),
            track.start.y.max(track.end.y),
        );
        return Some((lo, hi));
    }
    if let Some(via) = project.board.vias.iter().find(|v| v.id == id) {
        let r = via.diameter * 0.5;
        let p = via.position;
        return Some((Point::new(p.x - r, p.y - r), Point::new(p.x + r, p.y + r)));
    }
    None
}

fn merge_world_bounds(
    acc: Option<(Point, Point)>,
    add: Option<(Point, Point)>,
) -> Option<(Point, Point)> {
    match (acc, add) {
        (None, None) => None,
        (Some(b), None) | (None, Some(b)) => Some(b),
        (Some((l0, h0)), Some((l1, h1))) => Some((
            Point::new(l0.x.min(l1.x), l0.y.min(l1.y)),
            Point::new(h0.x.max(h1.x), h0.y.max(h1.y)),
        )),
    }
}

fn point_bounds(points: &[Point]) -> Option<(Point, Point)> {
    let first = *points.first()?;
    let mut lo = first;
    let mut hi = first;
    for p in points.iter().skip(1) {
        lo = Point::new(lo.x.min(p.x), lo.y.min(p.y));
        hi = Point::new(hi.x.max(p.x), hi.y.max(p.y));
    }
    Some((lo, hi))
}

fn pad_bounds(center: Point, reach: f64) -> (Point, Point) {
    (
        Point::new(center.x - reach, center.y - reach),
        Point::new(center.x + reach, center.y + reach),
    )
}

fn schematic_net_bounds(project: &Project, view: Id, net_id: Id) -> Option<(Point, Point)> {
    let mut acc = None;
    for w in &project.drawn_wires {
        if w.net != Some(net_id) {
            continue;
        }
        let page = project.schematic_drawn_wire_page(w);
        if !crate::page_scope::in_view(project, view, page) {
            continue;
        }
        if w.points.len() >= 2 {
            acc = merge_world_bounds(acc, point_bounds(&w.points));
        }
    }
    for c in &project.components {
        if !crate::page_scope::in_view(project, view, c.sheet) {
            continue;
        }
        for pin in &c.pins {
            if pin.net != Some(net_id) {
                continue;
            }
            if let Some(pos) = c.pin_position(&pin.number) {
                acc = merge_world_bounds(acc, Some(pad_bounds(pos, 1.0)));
            }
        }
    }
    acc
}

fn board_net_bounds(project: &Project, net_id: Id) -> Option<(Point, Point)> {
    let mut acc = None;
    for t in &project.board.tracks {
        if t.net != net_id {
            continue;
        }
        acc = merge_world_bounds(acc, point_bounds(&[t.start, t.end]));
    }
    for fp in &project.board.footprints {
        for pad in &fp.pads {
            if pad.net != Some(net_id) {
                continue;
            }
            let pos = fp.pad_world_position(pad);
            let reach = pad.diameter * 0.5;
            acc = merge_world_bounds(acc, Some(pad_bounds(pos, reach)));
        }
    }
    acc
}

fn world_bounds_to_screen(camera: Camera, canvas: Rect, lo: Point, hi: Point) -> Option<Rect> {
    let corners = [
        camera.screen(lo, canvas),
        camera.screen(Point::new(hi.x, lo.y), canvas),
        camera.screen(hi, canvas),
        camera.screen(Point::new(lo.x, hi.y), canvas),
    ];
    let mut min = corners[0];
    let mut max = corners[0];
    for c in corners.iter().skip(1) {
        min.x = min.x.min(c.x);
        min.y = min.y.min(c.y);
        max.x = max.x.max(c.x);
        max.y = max.y.max(c.y);
    }
    let rect = Rect::from_min_max(min, max).intersect(canvas);
    if rect.width() > 0.0 && rect.height() > 0.0 {
        Some(rect)
    } else {
        None
    }
}

/// The world rectangle each tab should show by default: the board outline on
/// the PCB tab, the whole drawing sheet on the schematic tab.
/// Track records that one stroke can stand for, with the segments themselves.
///
/// The key is what has to match: the layer, the net, and the width as bits so
/// it can be compared. Width is a float and is only ever tested for equality
/// here, never ordered or measured.
type CopperGroup = ((Layer, Id, u64), Vec<(Point, Point)>);

/// Points in from each canvas edge where a held drag starts scrolling.
pub(crate) const EDGE_BAND: f32 = 40.0;
/// Points per second the view scrolls with the pointer at the very edge.
pub(crate) const EDGE_SCROLL_SPEED: f32 = 900.0;

/// How far a pointer at `at` has pushed into the scroll band of `rect`.
///
/// Each axis runs from -1 at the near edge to 1 at the far edge, and is 0
/// through the middle of the canvas. The ramp is linear across the band, so a
/// small overshoot creeps and a firm one moves. A pointer dragged off the
/// panel reads as a full push rather than stopping.
///
/// # Do not
/// - Scale this by zoom. The band is a screen distance, same at every zoom.
pub(crate) fn edge_push(rect: Rect, at: Pos2) -> Vec2 {
    let ramp = |gap: f32| (1.0 - gap / EDGE_BAND).clamp(0.0, 1.0);
    Vec2::new(
        ramp(rect.right() - at.x) - ramp(at.x - rect.left()),
        ramp(rect.bottom() - at.y) - ramp(at.y - rect.top()),
    )
}

pub(crate) fn view_bounds(project: &Project, pcb: bool, page: Id) -> (Point, Point) {
    if !pcb {
        return sheet::sheet_bounds(project, page);
    }
    let mut pts: Vec<Point> = Vec::new();
    if let Some(ring) = &project.board.outline {
        pts.extend(ring.iter().copied());
    }
    if pts.is_empty() {
        pts.push(Point::new(0.0, 0.0));
        pts.push(Point::new(project.board.width, project.board.height));
    }
    let mut lo = pts[0];
    let mut hi = pts[0];
    for p in &pts {
        lo = Point::new(lo.x.min(p.x), lo.y.min(p.y));
        hi = Point::new(hi.x.max(p.x), hi.y.max(p.y));
    }
    // Symbols and their pins reach well past the centres the bounds use; on the
    // board view the dimension lines and rulers need room around the board.
    let pad = if pcb { 6.0 } else { 12.0 };
    (
        Point::new(lo.x - pad, lo.y - pad),
        Point::new(hi.x + pad, hi.y + pad),
    )
}

/// Zoom and centre that fit a world rectangle inside a panel, keeping the
/// whole design visible instead of a postage stamp at the minimum zoom.
pub(crate) fn fit_camera(lo: Point, hi: Point, panel: (f32, f32)) -> Camera {
    let w = (hi.x - lo.x).max(1.0);
    let h = (hi.y - lo.y).max(1.0);
    let zoom = ((panel.0 * 0.85) as f64 / w)
        .min((panel.1 * 0.85) as f64 / h)
        .clamp(0.02, 100.0) as f32;
    Camera {
        mirror: false,
        turns: 0,
        up: false,
        center: Point::new((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0),
        zoom,
    }
}

/// Net spotlight: copper on the spotlighted net takes the accent colour and
/// everything else fades, so one click can trace a net across the board.
fn spotlight(lit: Option<Id>, net: Option<Id>, base: Color32, hot: Color32) -> Color32 {
    match lit {
        None => base,
        Some(hot_net) => {
            if net == Some(hot_net) {
                hot
            } else {
                base.gamma_multiply(0.25)
            }
        }
    }
}

/// Snap a world position to the nearest grid point.
///
/// Used during interactive placement so the user can align objects
/// to the grid. Grid snap is always applied unless snap is
/// suspended by the user.
///
/// # Rules
/// - Snaps to a 0.5mm grid.
/// - Returns the snapped point.
///
/// # Dependencies
/// - crates/geom/src/lib.rs
///
/// # Do not
/// - Snap during paint; this is an interaction helper only.
pub(crate) fn snap(p: Point) -> Point {
    // Held keys that suspend snap (see tool_modifiers) leave the point as it is.
    if crate::tool_modifiers::snap_suspended() {
        return p;
    }
    Point::new((p.x * 2.0).round() / 2.0, (p.y * 2.0).round() / 2.0)
}
/// Fill a closed polygon on the canvas with a solid colour.
///
/// Used for copper pours, board outline fills, and schematic
/// fill regions. The polygon must be closed and non-self-intersecting.
///
/// # Rules
/// - Points are in screen space, not world space.
/// - The caller is responsible for transforming world coordinates.
///
/// # Dependencies
/// - crates/geom/src/lib.rs
///
/// # Do not
/// - Use for strokes; use `stroke` for line segments.
fn fill_polygon(painter: &egui::Painter, points: &[Pos2], color: Color32, clip: Rect) {
    let points = if points.first() == points.last() {
        &points[..points.len().saturating_sub(1)]
    } else {
        points
    };
    if points.len() < 3 {
        return;
    }
    let mut sign = 0.0_f32;
    let mut convex = true;
    for i in 0..points.len() {
        let a = points[i];
        let b = points[(i + 1) % points.len()];
        let c = points[(i + 2) % points.len()];
        let cross = (b.x - a.x) * (c.y - b.y) - (b.y - a.y) * (c.x - b.x);
        if cross.abs() > 1e-5 {
            if sign != 0.0 && sign.signum() != cross.signum() {
                convex = false;
                break;
            }
            sign = cross;
        }
    }
    if convex {
        painter.add(egui::Shape::convex_polygon(
            points.to_vec(),
            color,
            Stroke::NONE,
        ));
        return;
    }
    // epaint fills convex paths only. Concave library artwork uses a clipped
    // one-pixel scanline fill, preserving the polygon rather than a convex hull.
    let top = points
        .iter()
        .map(|p| p.y)
        .fold(f32::INFINITY, f32::min)
        .max(clip.top())
        .ceil();
    let bottom = points
        .iter()
        .map(|p| p.y)
        .fold(f32::NEG_INFINITY, f32::max)
        .min(clip.bottom())
        .floor();
    if !top.is_finite() || !bottom.is_finite() || bottom < top {
        return;
    }
    let mut intersections = Vec::new();
    for row in 0..=((bottom - top) as usize).min(8192) {
        let y = top + row as f32 + 0.5;
        intersections.clear();
        let mut previous = points[points.len() - 1];
        for current in points {
            if (current.y > y) != (previous.y > y) {
                intersections.push(
                    current.x
                        + (previous.x - current.x) * (y - current.y) / (previous.y - current.y),
                );
            }
            previous = *current;
        }
        intersections.sort_by(f32::total_cmp);
        for pair in intersections.as_chunks::<2>().0 {
            let left = pair[0].max(clip.left());
            let right = pair[1].min(clip.right());
            if right > left {
                painter.line_segment(
                    [Pos2::new(left, y), Pos2::new(right, y)],
                    Stroke::new(1.0, color),
                );
            }
        }
    }
}
/// Ray-cast point-in-polygon test for closed outlines (first vertex repeated).
pub(crate) fn polygon_contains(points: &[Point], pos: Point) -> bool {
    let mut inside = false;
    for edge in points.windows(2) {
        let (a, b) = (edge[0], edge[1]);
        if (a.y > pos.y) != (b.y > pos.y) && pos.x < (b.x - a.x) * (pos.y - a.y) / (b.y - a.y) + a.x
        {
            inside = !inside;
        }
    }
    inside
}
/// The small pictures drawn on the floating canvas controls.
#[derive(Clone, Copy)]
enum CanvasIcon {
    Fit,
    Map,
    Move,
    Rotate,
    ZoomIn,
    ZoomOut,
}
impl App {
    /// False when the selected schematic part is not on the canvas right now (its page is not
    /// in view or its Symbols row is hidden), so the move and rotate buttons never float over
    /// an empty spot. Every other selection counts as drawn.
    fn selected_part_is_drawn(&self, id: Id) -> bool {
        if self.tab != Tab::Schematic {
            return true;
        }
        let Some(c) = self.project.component(id) else {
            return true;
        };
        crate::page_scope::in_view(&self.project, self.schematic_page(), c.sheet)
            && !self.sheet_row_hidden(id)
    }
    /// One square icon button over the canvas. Its rectangle is published for
    /// the tests under `id`.
    fn canvas_icon(
        &mut self,
        ui: &mut egui::Ui,
        id: &str,
        icon: CanvasIcon,
        tip: &str,
    ) -> egui::Response {
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
        let response = response.on_hover_text(tip);
        let name = match icon {
            CanvasIcon::Fit => "Fit",
            CanvasIcon::Map => "Map",
            CanvasIcon::Move => "Move",
            CanvasIcon::Rotate => "Rotate",
            CanvasIcon::ZoomIn => "Zoom in",
            CanvasIcon::ZoomOut => "Zoom out",
        };
        crate::a11y::name_control(&response, name, None);
        self.record_icon(id, rect);
        let ink = if response.hovered() {
            self.accent()
        } else {
            self.ink()
        };
        let fill = self.colours().icon_fill;
        let painter = ui.painter();
        painter.rect_filled(rect, 6.0, fill);
        painter.rect_stroke(
            rect,
            6.0,
            Stroke::new(1.0, self.ink().gamma_multiply(0.35)),
            egui::StrokeKind::Inside,
        );
        let stroke = Stroke::new(1.6, ink);
        let c = rect.center();
        let at = |x: f32, y: f32| egui::pos2(c.x + x, c.y + y);
        match icon {
            CanvasIcon::Fit => {
                // A frame: four corner brackets.
                for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                    let corner = at(sx * 7.0, sy * 7.0);
                    painter.line_segment([corner, at(sx * 7.0, sy * 3.0)], stroke);
                    painter.line_segment([corner, at(sx * 3.0, sy * 7.0)], stroke);
                }
            }
            CanvasIcon::Map => {
                // A folded map: three panels with the creases showing.
                let top = [(-8.0, -5.0), (-3.0, -7.0), (3.0, -5.0), (8.0, -7.0)];
                let bottom = [(-8.0, 7.0), (-3.0, 5.0), (3.0, 7.0), (8.0, 5.0)];
                painter.add(egui::Shape::line(
                    top.iter().map(|p| at(p.0, p.1)).collect(),
                    stroke,
                ));
                painter.add(egui::Shape::line(
                    bottom.iter().map(|p| at(p.0, p.1)).collect(),
                    stroke,
                ));
                painter.line_segment([at(-8.0, -5.0), at(-8.0, 7.0)], stroke);
                painter.line_segment([at(8.0, -7.0), at(8.0, 5.0)], stroke);
                painter.line_segment([at(-3.0, -7.0), at(-3.0, 5.0)], stroke);
                painter.line_segment([at(3.0, -5.0), at(3.0, 7.0)], stroke);
            }
            CanvasIcon::ZoomIn | CanvasIcon::ZoomOut => {
                painter.circle_stroke(at(-1.5, -1.5), 5.5, stroke);
                painter.line_segment([at(2.5, 2.5), at(7.0, 7.0)], stroke);
                painter.line_segment([at(-4.0, -1.5), at(1.0, -1.5)], stroke);
                if matches!(icon, CanvasIcon::ZoomIn) {
                    painter.line_segment([at(-1.5, -4.0), at(-1.5, 1.0)], stroke);
                }
            }
            CanvasIcon::Move => {
                painter.line_segment([at(-7.0, 0.0), at(7.0, 0.0)], stroke);
                painter.line_segment([at(0.0, -7.0), at(0.0, 7.0)], stroke);
                for (dx, dy) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                    let tip = at(dx * 7.0, dy * 7.0);
                    let back =
                        |a: f32, b: f32| at(dx * (7.0 - a) + dy * b, dy * (7.0 - a) + dx * b);
                    painter.line_segment([tip, back(3.0, 2.5)], stroke);
                    painter.line_segment([tip, back(3.0, -2.5)], stroke);
                }
            }
            CanvasIcon::Rotate => {
                let mut points = Vec::new();
                for step in 0..=10 {
                    let a = -0.3 + step as f32 * 0.5;
                    points.push(at(7.0 * a.cos(), 7.0 * a.sin()));
                }
                painter.add(egui::Shape::line(points, stroke));
                let tip = at(7.0 * (-0.3_f32).cos(), 7.0 * (-0.3_f32).sin());
                painter.line_segment([tip, tip + Vec2::new(-4.0, -1.0)], stroke);
                painter.line_segment([tip, tip + Vec2::new(1.0, 4.5)], stroke);
            }
        }
        response
    }
}
impl App {
    /// Copper colour for one net under the current spotlight: the lit net
    /// glows in the accent colour, other copper fades away.
    fn copper(&self, net: Option<Id>, base: Color32) -> Color32 {
        spotlight(self.highlight_net, net, base, self.accent())
    }
}

impl App {
    pub(super) fn select_at(&mut self, pos: Point, zoom: f32) {
        let id = self.pick_filtered(pos, zoom);
        if id.is_none() && self.try_pick_outline(pos, zoom) {
            return;
        }
        self.select(id);
        let sheet = self.sheet_view();
        let unit = if self.tab == Tab::Schematic {
            id.and_then(|id| sheet.component(id))
                .and_then(|c| {
                    c.schematic_views()
                        .into_iter()
                        .filter(|view| {
                            crate::page_scope::in_view(
                                &self.project,
                                self.schematic_page(),
                                view.sheet,
                            )
                        })
                        .filter(|view| {
                            let local =
                                Point::new(pos.x - view.position.x, pos.y - view.position.y)
                                    .rotate(view.rotation);
                            let points = view.drawing_points();
                            let margin = 8.0 / zoom as f64;
                            let min = points
                                .iter()
                                .fold(Point::new(f64::INFINITY, f64::INFINITY), |m, p| {
                                    Point::new(m.x.min(p.x), m.y.min(p.y))
                                });
                            let max = points
                                .iter()
                                .fold(Point::new(f64::NEG_INFINITY, f64::NEG_INFINITY), |m, p| {
                                    Point::new(m.x.max(p.x), m.y.max(p.y))
                                });
                            local.x >= min.x - margin
                                && local.x <= max.x + margin
                                && local.y >= min.y - margin
                                && local.y <= max.y + margin
                        })
                        .min_by(|a, b| {
                            a.position
                                .distance(pos)
                                .total_cmp(&b.position.distance(pos))
                        })
                })
                .map(|view| view.library_symbol.as_ref().map(|s| s.unit).unwrap_or(1))
        } else {
            None
        };
        drop(sheet);
        if let Some(unit) = unit {
            self.selected_unit = unit;
            self.load_properties();
        }
    }
    pub(super) fn paint_graphic(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        camera: Camera,
        graphic: &pcbcraft_library::Graphic,
        transform: (Point, f64),
        color: Color32,
    ) {
        let (origin, rotation) = transform;
        // Only the board view is y up; symbols and footprint previews stay as authored.
        let (put, turn): (&dyn Fn(Point) -> Point, f64) = if camera.up {
            (
                &|local| pcbcraft_doc::place_local(origin, rotation, local),
                rotation,
            )
        } else {
            (&|local| origin.offset(local.rotate(-rotation)), -rotation)
        };
        if let pcbcraft_library::Graphic::Text {
            position,
            text,
            size,
            angle,
            ..
        } = graphic
        {
            let center = camera.screen(put(*position), rect);
            let galley = painter.layout_no_wrap(
                text.clone(),
                font_mm(size.y as f32, camera.zoom, false),
                color,
            );
            let top_left = Align2::CENTER_CENTER.anchor_size(center, galley.size()).min;
            painter.add(
                egui::epaint::TextShape::new(top_left, galley, color).with_angle_and_anchor(
                    camera.text_angle(
                        (if camera.up {
                            angle + turn
                        } else {
                            turn - angle
                        })
                        .to_radians(),
                    ),
                    Align2::CENTER_CENTER,
                ),
            );
        } else {
            let points = graphic.path_points();
            if points.len() > 1 {
                let (width, fill) = match graphic {
                    pcbcraft_library::Graphic::Line { width, .. }
                    | pcbcraft_library::Graphic::Arc { width, .. } => (*width, "none"),
                    pcbcraft_library::Graphic::Rectangle { width, fill, .. }
                    | pcbcraft_library::Graphic::Circle { width, fill, .. }
                    | pcbcraft_library::Graphic::Polyline { width, fill, .. } => {
                        (*width, fill.as_str())
                    }
                    _ => (0.15, "none"),
                };
                let points = points
                    .into_iter()
                    .map(|p| camera.screen(put(p), rect))
                    .collect::<Vec<_>>();
                if fill != "none" && fill != "no" && points.len() >= 3 {
                    fill_polygon(
                        painter,
                        &points,
                        if fill == "background" {
                            self.surface()
                        } else {
                            color
                        },
                        rect,
                    );
                }
                let stroke = Stroke::new(
                    ((if width > 0.0 { width } else { 0.15 }) as f32 * camera.zoom).max(0.7),
                    color,
                );
                painter.add(if fill != "none" && fill != "no" {
                    egui::Shape::closed_line(points, stroke)
                } else {
                    egui::Shape::line(points, stroke)
                });
            }
        }
    }
    pub(super) fn canvas(&mut self, ui: &mut egui::Ui) {
        self.dock_drag_clear_stale(ui.ctx());
        if self.tab == Tab::Schematic {
            self.page_switcher(ui);
        }
        // Holding Space turns a plain drag into a pan. The canvas then senses hover only, so no
        // tool, selection or route gesture sees the drag; the pan itself reads the raw pointer.
        let space_pan =
            ui.input(|i| i.key_down(egui::Key::Space)) && !self.field_has_keyboard(ui.ctx());
        let (response, painter) = ui.allocate_painter(
            ui.available_size(),
            if space_pan {
                Sense::hover()
            } else {
                Sense::click_and_drag().union(Sense::hover())
            },
        );
        let rect = response.rect;
        if self.tab == Tab::Pcb {
            self.layout_board_key_id = Some(response.id);
            if response.clicked() {
                response.request_focus();
            }
            if response.has_focus() {
                ui.memory_mut(|m| {
                    m.set_focus_lock_filter(
                        response.id,
                        egui::EventFilter {
                            horizontal_arrows: true,
                            vertical_arrows: true,
                            escape: true,
                            ..Default::default()
                        },
                    );
                });
            }
        } else {
            self.layout_board_key_id = None;
        }
        self.canvas_rect = rect;
        let mut camera = if self.tab == Tab::Pcb {
            self.pcb
        } else {
            self.schematic
        };
        // When side docks step aside for reflow, fit again so schematic labels stay inside.
        let reflow_key = egui::Id::new("reflow-window-width");
        let window_w = ui.ctx().content_rect().width().round() as i32;
        let last_window_w: Option<i32> = ui.ctx().data(|d| d.get_temp(reflow_key));
        if last_window_w.is_some_and(|last| {
            !crate::aside::is_narrow(last as f32) && crate::aside::is_narrow(window_w as f32)
        }) {
            self.needs_fit = true;
        }
        ui.ctx().data_mut(|d| d.insert_temp(reflow_key, window_w));
        // The window and the asides settle over the first frames, so an
        // automatic fit follows the canvas size until the user moves the view.
        let fit_key = egui::Id::new(("auto-fit", self.tab == Tab::Pcb));
        let size = (rect.width().round() as i32, rect.height().round() as i32);
        let fitted_at: Option<(i32, i32)> = ui.ctx().data(|d| d.get_temp(fit_key));
        let resized = fitted_at.is_some_and(|last| last != size);
        if (self.needs_fit || resized) && rect.width() > 40.0 && rect.height() > 40.0 {
            let sheet = self.sheet_view();
            let (lo, hi) = view_bounds(&sheet, self.tab == Tab::Pcb, self.schematic_page());
            drop(sheet);
            let (keep_mirror, keep_turns, keep_up) = (camera.mirror, camera.turns, camera.up);
            let panel = if keep_turns % 2 == 1 {
                (rect.height(), rect.width())
            } else {
                (rect.width(), rect.height())
            };
            camera = fit_camera(lo, hi, panel);
            camera.mirror = keep_mirror;
            camera.turns = keep_turns;
            camera.up = keep_up;
            self.needs_fit = false;
            ui.ctx().data_mut(|d| d.insert_temp(fit_key, size));
        }
        if self.needs_zoom_selection
            && rect.width() > 40.0
            && rect.height() > 40.0
            && let Some(id) = self.selected
            && let Some((lo, hi)) = selection_bounds(&self.sheet_view(), id)
        {
            let (keep_mirror, keep_turns, keep_up) = (camera.mirror, camera.turns, camera.up);
            let panel = if keep_turns % 2 == 1 {
                (rect.height(), rect.width())
            } else {
                (rect.width(), rect.height())
            };
            camera = fit_camera(lo, hi, panel);
            camera.mirror = keep_mirror;
            camera.turns = keep_turns;
            camera.up = keep_up;
            self.needs_zoom_selection = false;
        }
        let held = crate::tool_modifiers::held_now(ui.ctx());
        if response.hovered() {
            let (scroll, sideways, scale) = self.wheel_plan(ui, held);
            if sideways.abs() > 0.01 {
                camera.pan_screen(Vec2::new(sideways, 0.0));
            }
            if scroll.abs() > 0.01
                && let Some(mouse) = ui.input(|i| i.pointer.hover_pos())
            {
                let before = camera.world(mouse, rect);
                ui.ctx().data_mut(|d| d.remove_temp::<(i32, i32)>(fit_key));
                camera.zoom = (camera.zoom * (scroll * scale * 0.003).exp()).clamp(0.02, 100.0);
                let after = camera.world(mouse, rect);
                camera.center = camera
                    .center
                    .offset(Point::new(before.x - after.x, before.y - after.y));
            }
        }
        if response.dragged_by(egui::PointerButton::Middle) {
            let d = ui.input(|i| i.pointer.delta());
            ui.ctx().data_mut(|d| d.remove_temp::<(i32, i32)>(fit_key));
            camera.pan_screen(d);
        }
        // A primary-button drag held against an edge scrolls the view, so a
        // selection box, a part or a track end can be taken past what is
        // already on screen. This runs before `cursor` is read, so the gesture
        // below sees the pointer over the board the scroll just revealed.
        if response.dragged_by(egui::PointerButton::Primary)
            && let Some(at) = ui.input(|i| i.pointer.latest_pos())
        {
            let dt = ui.input(|i| i.stable_dt);
            if self.edge_scroll(&mut camera, rect, at, dt) {
                ui.ctx().data_mut(|d| d.remove_temp::<(i32, i32)>(fit_key));
                // The pointer may be held still, which sends no further
                // events, so the next frame has to be asked for.
                ui.ctx().request_repaint();
            }
        }
        let mut space_pan_cursor = None;
        if space_pan && response.contains_pointer() {
            let dragging = ui.input(|i| i.pointer.primary_down());
            space_pan_cursor = Some(if dragging {
                egui::CursorIcon::Grabbing
            } else {
                egui::CursorIcon::Grab
            });
            if dragging {
                let d = ui.input(|i| i.pointer.delta());
                ui.ctx().data_mut(|d| d.remove_temp::<(i32, i32)>(fit_key));
                camera.pan_screen(d);
            }
        }
        if self.tab == Tab::Pcb {
            self.pcb = camera;
            self.step_layers_by_key(ui);
            let focus = self.focus_target();
            self.stack = self.stack_view(ui.ctx(), focus);
        } else {
            self.schematic = camera;
        }
        let cursor = response.hover_pos().map(|p| camera.world(p, rect));
        self.cursor = cursor;
        self.gesture_frame(ui, held, response.hovered(), cursor, camera.zoom);
        self.hover_pin(ui, &response, cursor.map(|at| (at, camera.zoom)));
        if let Some(icon) = space_pan_cursor {
            ui.ctx().set_cursor_icon(icon);
        }
        if let Some(released) = response.dnd_release_payload::<Value>() {
            let world = response
                .hover_pos()
                .or_else(|| ui.input(|i| i.pointer.hover_pos()))
                .map(|p| camera.world(p, rect));
            if let Some(world) = world
                && !self.dock_drop(ui.ctx(), &released, world)
            {
                self.place_dropped_library(&released, world);
            }
        }
        let mut visible = self.drag_view().unwrap_or_else(|| self.project.clone());
        let mut page_parts = Vec::new();
        if self.tab == Tab::Schematic && self.schematic_page() == 0 {
            page_parts = crate::page_part::apply_main_view(&mut visible, &self.main_open);
        }
        self.press_preview(&mut visible);
        let focus = if self.tab == Tab::Pcb {
            self.focus_layer.clone()
        } else {
            None
        };
        painter.rect_filled(
            rect,
            0.0,
            if self.tab == Tab::Pcb {
                self.art().bg
            } else {
                self.surface()
            },
        );
        if self.tab == Tab::Pcb {
            if self.preferences.grid && self.layer_shown("Grid") {
                self.paint_layout_grid(&painter, rect, camera);
            }
        } else if self.tab != Tab::Schematic && self.preferences.grid && self.layer_shown("Grid") {
            let grid = if camera.zoom < 5.0 { 5.0 } else { 1.0 };
            let step = grid * camera.zoom;
            let zero = camera.screen(Point::default(), rect);
            let x0 = rect.left() + (zero.x - rect.left()).rem_euclid(step);
            let y0 = rect.top() + (zero.y - rect.top()).rem_euclid(step);
            let color = self.muted().gamma_multiply(0.13);
            for i in 0..((rect.width() / step) as usize + 1).min(1600) {
                for j in 0..((rect.height() / step) as usize + 1).min(1000) {
                    painter.circle_filled(
                        Pos2::new(x0 + i as f32 * step, y0 + j as f32 * step),
                        0.65,
                        color,
                    );
                }
            }
        }
        if self.tab == Tab::Schematic {
            self.paint_schematic(&painter, rect, camera, &visible);
            if self.schematic_page() == 0 {
                self.page_part_controls(ui, rect, camera, &page_parts);
            }
        } else {
            self.paint_board(&painter, rect, camera, &visible);
        }
        self.paint_edit_overlay(&painter, rect, camera);
        self.sync_si_focus_from_findings();
        self.paint_si_finding_overlay(&painter, rect, camera);
        self.refresh_artifact_preview();
        self.paint_artifact_preview_overlay(ui.ctx(), &painter, rect, camera);
        if matches!(self.tab, Tab::Schematic | Tab::Pcb) {
            self.probe_badges(ui, rect, camera);
        }
        self.paint_affordance(&painter, rect, camera);
        let text = match &self.tool {
            Tool::Select => t!("board.canvas.select"),
            Tool::Place(_) => t!("board.canvas.place_symbol_click_to_commit"),
            Tool::LibraryPlace(..) | Tool::CustomPlace(..) => {
                t!("board.canvas.place_symbol_package_click_to")
            }
            Tool::Wire(None) => t!("board.canvas.wire_pick_first_pin"),
            Tool::Wire(Some(_)) => "Wire: click for bends, pin or existing wire to finish".into(),
            Tool::SchematicLabel(wire_canvas::SchematicLabelKind::Local) => {
                t!("schematic.add.hint_label")
            }
            Tool::SchematicLabel(wire_canvas::SchematicLabelKind::Power) => {
                t!("schematic.add.hint_power")
            }
            Tool::Bus => t!("schematic.add.hint_bus"),
            Tool::BusEntry => t!("schematic.add.hint_bus_entry"),
            Tool::Route(None) => t!("board.canvas.route_pick_first_pad"),
            Tool::Route(Some(_)) => t!("board.canvas.route_pick_second_pad"),
            Tool::Move => t!("board.canvas.move_click_to_place_selection"),
            Tool::Cutout => t!("board.canvas.cutout_click_to_place"),
            Tool::Hole => t!("board.canvas.mounting_hole_click_to_drill"),
            Tool::Keepout => t!("board.canvas.keepout_pick_corner"),
            Tool::NoConnect => t!("schematic.add.hint_no_connect"),
            Tool::Fiducial => t!("board.canvas.assembly_mark_click_a_clear"),
            Tool::DrawLayer => t!("board.canvas.draw_shape_pick_the_layer"),
            Tool::Measure => t!("board.canvas.measure_click_two_points"),
            Tool::Probe if self.tab == Tab::Pcb => t!("probe.canvas_hint.layout"),
            Tool::Probe => t!("probe.canvas_hint"),
            Tool::Via => t!("board.canvas.via"),
            Tool::Port => t!("schematic.add.hint_port"),
            Tool::Pad => t!("board.canvas.pad_click_to_place"),
            Tool::SheetText => t!("board.canvas.click_to_place_text"),
            Tool::SheetShape(_) => t!("board.canvas.click_to_draw_shape"),
            Tool::SheetDimension => t!("board.canvas.click_to_place_dimension"),
            Tool::SheetPartTable => t!("board.canvas.click_to_place_part_table"),
        };
        if !matches!(self.tool, Tool::Select) {
            painter.text(
                rect.left_top() + Vec2::new(20.0, 20.0),
                Align2::LEFT_TOP,
                text,
                crate::fonts::Role::Mono.font(),
                self.muted(),
            );
        }
        if let Some(focus) = &focus {
            let label = match focus.as_str() {
                "copper:front" => "Top copper".to_owned(),
                "copper:back" => "Bottom copper".to_owned(),
                _ => focus.trim_start_matches("art:").to_owned(),
            };
            painter.text(
                rect.left_top() + Vec2::new(20.0, 40.0),
                Align2::LEFT_TOP,
                t!("board.canvas.focused_on_label_tap_the", label = label),
                crate::fonts::Role::Mono.font(),
                self.accent(),
            );
        }
        if let Some(hovered) = response.dnd_hover_payload::<Value>() {
            let name = hovered
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("part");
            painter.text(
                rect.left_top() + Vec2::new(20.0, 38.0),
                Align2::LEFT_TOP,
                t!("board.canvas.release_to_place_name_where", name = name),
                crate::fonts::Role::Mono.font(),
                self.accent(),
            );
        }
        let ghost_at = cursor.or_else(|| {
            self.capture_ghost
                .then(|| camera.world(rect.center() + Vec2::new(70.0, -30.0), rect))
        });
        self.refresh_placement_ghost(ghost_at);
        self.paint_placement_ghost(&painter, rect, camera);
        if self.tab == Tab::Schematic && Self::dock_part_dnd_active(ui.ctx()) {
            let dock_drag_world = response
                .hover_pos()
                .or_else(|| ui.input(|i| i.pointer.hover_pos()))
                .filter(|p| rect.contains(*p) || response.dnd_hover_payload::<Value>().is_some())
                .map(|p| camera.world(p, rect));
            if let (Some(card), Some(pos)) = (self.dock.dragged_card(), dock_drag_world) {
                let snapped = self.constrained(snap(pos));
                self.paint_library_dock_drag_ghost(&painter, rect, camera, card, snapped);
            }
        }
        if let Some(pos) = cursor {
            let snapped = self.constrained(snap(pos));
            match &self.tool {
                Tool::Wire(Some(_)) => {
                    let line: Vec<Pos2> = self
                        .wire_draft_preview(snapped)
                        .into_iter()
                        .map(|q| camera.screen(q, rect))
                        .collect();
                    if line.len() >= 2 {
                        painter.add(egui::Shape::line(line, Stroke::new(1.5, self.accent())));
                    }
                }
                Tool::Bus if !self.bus_draft.is_empty() => {
                    let mut line: Vec<Pos2> = self
                        .bus_draft
                        .iter()
                        .map(|q| camera.screen(*q, rect))
                        .collect();
                    line.push(camera.screen(snapped, rect));
                    if line.len() >= 2 {
                        painter.add(egui::Shape::line(line, Stroke::new(2.0, self.accent())));
                    }
                }
                Tool::Route(Some(from)) => {
                    if let Some(start) = from.position(&self.project) {
                        self.path(
                            &painter,
                            rect,
                            camera,
                            start,
                            snapped,
                            Stroke::new(3.0, self.colours().canvas.front),
                        );
                    }
                }
                Tool::DrawLayer => {
                    let stroke = Stroke::new(1.0, self.accent());
                    match self.draw_shape() {
                        DrawShape::Words => {
                            if !self.art_text.trim().is_empty() {
                                painter.text(
                                    camera.screen(snapped, rect),
                                    Align2::LEFT_TOP,
                                    &self.art_text,
                                    crate::fonts::Role::Caption.font(),
                                    self.accent(),
                                );
                            }
                        }
                        DrawShape::Poly => {
                            let mut pts: Vec<Pos2> = self
                                .art_points
                                .iter()
                                .map(|pt| camera.screen(*pt, rect))
                                .collect();
                            pts.push(camera.screen(snapped, rect));
                            if pts.len() >= 2 {
                                painter.add(egui::Shape::line(pts, stroke));
                            }
                        }
                        _ => {
                            if let Some(start) = self.art_start {
                                let a = camera.screen(start, rect);
                                let b = camera.screen(snapped, rect);
                                if let Some(reading) = self.draw_readout(snapped) {
                                    painter.text(
                                        b + Vec2::new(10.0, -14.0),
                                        Align2::LEFT_BOTTOM,
                                        reading,
                                        crate::fonts::Role::Mono.font(),
                                        self.accent(),
                                    );
                                }
                                match self.draw_shape() {
                                    DrawShape::Line => {
                                        painter.line_segment([a, b], stroke);
                                    }
                                    DrawShape::Rect => {
                                        painter.rect_stroke(
                                            egui::Rect::from_min_max(a, b),
                                            0.0,
                                            stroke,
                                            egui::StrokeKind::Inside,
                                        );
                                    }
                                    _ => {
                                        let radius = (b - a).length().max(1.0);
                                        painter.circle_stroke(a, radius, stroke);
                                    }
                                }
                            }
                        }
                    }
                }
                Tool::SheetDimension => {
                    if let Some(start) = self.sheet_shape_start {
                        let stroke = Stroke::new(1.0, self.accent());
                        let a = camera.screen(start, rect);
                        let b = camera.screen(snapped, rect);
                        painter.line_segment([a, b], stroke);
                    }
                }
                Tool::SheetShape(kind) => {
                    if let Some(start) = self.sheet_shape_start {
                        let stroke = Stroke::new(1.0, self.accent());
                        let a = camera.screen(start, rect);
                        let b = camera.screen(snapped, rect);
                        match kind {
                            sheet_shape_tool::SheetShapeKind::Line => {
                                painter.line_segment([a, b], stroke);
                            }
                            sheet_shape_tool::SheetShapeKind::Rect => {
                                painter.rect_stroke(
                                    egui::Rect::from_min_max(a, b),
                                    0.0,
                                    stroke,
                                    egui::StrokeKind::Inside,
                                );
                            }
                            sheet_shape_tool::SheetShapeKind::Circle => {
                                let radius = (b - a).length().max(1.0);
                                painter.circle_stroke(a, radius, stroke);
                            }
                            sheet_shape_tool::SheetShapeKind::Arc => {
                                let mut pts = vec![a];
                                pts.extend(
                                    self.sheet_shape_points
                                        .iter()
                                        .map(|pt| camera.screen(*pt, rect)),
                                );
                                pts.push(b);
                                for pair in pts.windows(2) {
                                    if let (Some(p), Some(q)) = (pair.first(), pair.get(1)) {
                                        painter.line_segment([*p, *q], stroke);
                                    }
                                }
                            }
                            sheet_shape_tool::SheetShapeKind::Polygon => {
                                let mut pts = vec![a];
                                pts.extend(
                                    self.sheet_shape_points
                                        .iter()
                                        .map(|pt| camera.screen(*pt, rect)),
                                );
                                pts.push(b);
                                for pair in pts.windows(2) {
                                    if let (Some(p), Some(q)) = (pair.first(), pair.get(1)) {
                                        painter.line_segment([*p, *q], stroke);
                                    }
                                }
                                if pts.len() >= 3
                                    && let (Some(p), Some(q)) = (pts.first(), pts.last())
                                {
                                    painter.line_segment([*p, *q], stroke);
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        self.paint_lit_pins(&painter, rect, camera);
        self.paint_route_drag(ui, &painter, rect, camera, cursor);
        self.paint_canvas_refusal(&painter, rect, camera, cursor);
        self.paint_layer_shapes(&painter, rect, camera, &self.project);
        self.paint_outline_handles(&painter, rect, camera, cursor);
        self.paint_cutout_overlay(&painter, rect, camera, cursor);
        self.shape_hover(&response, cursor, camera.zoom);
        self.shape_keys(ui.ctx());
        if response.drag_started_by(egui::PointerButton::Primary)
            && matches!(
                self.tool,
                Tool::SheetShape(sheet_shape_tool::SheetShapeKind::Line)
                    | Tool::SheetShape(sheet_shape_tool::SheetShapeKind::Rect)
                    | Tool::SheetShape(sheet_shape_tool::SheetShapeKind::Circle)
                    | Tool::SheetDimension
            )
            && let Some(p) = ui.input(|i| i.pointer.press_origin())
        {
            self.sheet_shape_start = Some(camera.world(p, rect));
        }
        if response.drag_started_by(egui::PointerButton::Primary) {
            let pos = ui
                .input(|i| i.pointer.press_origin())
                .map(|p| camera.world(p, rect))
                .or(cursor);
            if let Some(pos) = pos {
                self.begin_route_drag(pos, camera.zoom);
            }
        }
        if response.drag_stopped_by(egui::PointerButton::Primary)
            && self.route_drag.active()
            && let Some(pos) = cursor
        {
            self.end_route_drag(pos, camera.zoom);
        }
        if response.drag_stopped_by(egui::PointerButton::Primary)
            && let (Some(from), Some(to)) = (self.sheet_shape_start, cursor)
            && from.distance(to) >= 0.5 / f64::from(camera.zoom)
        {
            match self.tool {
                Tool::SheetShape(kind)
                    if matches!(
                        kind,
                        sheet_shape_tool::SheetShapeKind::Line
                            | sheet_shape_tool::SheetShapeKind::Rect
                            | sheet_shape_tool::SheetShapeKind::Circle
                    ) =>
                {
                    self.sheet_shape_place_two(kind, from, to);
                }
                Tool::SheetDimension => self.sheet_dimension_place_two(from, to),
                _ => {}
            }
        }
        let pressed_at = ui
            .input(|i| i.pointer.press_origin())
            .map(|p| camera.world(p, rect));
        self.cutout_canvas_drag(&response, cursor, pressed_at, camera.zoom);
        if !self.cutout_ui.drag_active() {
            self.outline_canvas_drag(&response, cursor, pressed_at, camera.zoom);
        }
        // A corner handle on a selected symbol resizes its body. This runs
        // before the move press below, so grabbing a corner resizes rather
        // than dragging the whole part somewhere else.
        self.symbol_resize_drag(&response, cursor, pressed_at, camera, rect);
        self.symbol_resize_hint(&response, camera, rect);
        if response.drag_started_by(egui::PointerButton::Primary)
            && matches!(self.tool, Tool::Select)
            && !self.route_drag.active()
            && !self.outline_ui.drag_active()
            && !self.cutout_ui.drag_active()
            && !self.symbol_resize_active()
            && let Some(pos) = ui
                .input(|i| i.pointer.press_origin())
                .map(|p| camera.world(p, rect))
                .or(cursor)
        {
            // The drag starts a few points after the press: decide by what the
            // pointer went down on, not by where it is now.
            self.press_start(pos, camera.zoom, held);
        }
        self.keepout_drag(&response, cursor);
        if response.dragged_by(egui::PointerButton::Primary)
            && let Some(pos) = cursor
        {
            self.press_move(pos, held);
        }
        if response.drag_stopped_by(egui::PointerButton::Primary) {
            self.press_end(cursor, camera.zoom, held);
        }
        if ui.input(|i| i.key_pressed(egui::Key::Enter))
            && matches!(self.tool, Tool::DrawLayer)
            && self.draw_can_finish()
        {
            match (self.current_target(), self.art_layer) {
                (crate::draw_target::Target::User(_), Some(layer)) => self.commit_poly(layer),
                (crate::draw_target::Target::User(_), None) => {}
                _ => self.draw_finish(),
            }
        }
        if ui.input(|i| i.key_pressed(egui::Key::Enter)) && matches!(self.tool, Tool::Cutout) {
            self.cutout_finish();
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) && matches!(self.tool, Tool::Cutout) {
            self.cutout_ui.clear();
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.cancel_canvas_pointer_drag();
        }
        if response.clicked() {
            self.canvas_menu = None;
            if let Some(pos) = cursor {
                self.click_dispatch(pos, camera.zoom, held);
                if ui.input(|i| i.modifiers.is_none()) {
                    self.focus_pin_at(pos, camera.zoom);
                }
            }
        }
        if response.double_clicked()
            && let Some(pos) = cursor
        {
            self.schematic_double_click(pos, camera.zoom, held);
        }
        self.keyboard_menu(ui, rect, camera, cursor);
        self.rename_prompt(ui.ctx());
        self.wire_place_prompt(ui.ctx());
        self.bus_name_prompt(ui.ctx());
        self.label_options(ui.ctx());
        self.sheet_text_prompt(ui.ctx());
        if response.secondary_clicked()
            && let Some(pos) = cursor
            && let Some(screen) = response.interact_pointer_pos()
        {
            if matches!(self.tool, Tool::Select)
                && matches!(
                    crate::tool_modifiers::resolve(
                        &self.preferences.modifiers,
                        crate::tool_modifiers::ToolKind::Select,
                        crate::tool_modifiers::Workspace::Board,
                        held,
                        crate::tool_modifiers::Target::Part,
                        crate::tool_modifiers::Gesture::Click,
                    ),
                    crate::tool_modifiers::ClickAction::Add
                        | crate::tool_modifiers::ClickAction::Toggle
                )
            {
                self.shift_click(pos, camera.zoom);
            } else {
                self.open_canvas_menu(screen, pos, camera.zoom);
            }
        }
        // Fit and zoom stay on the canvas; board/schematic tools live in the strip under the tabs.
        let card = egui::Area::new(egui::Id::new("fit-fab"))
            .pivot(Align2::RIGHT_BOTTOM)
            .fixed_pos(rect.right_bottom() + Vec2::new(-16.0, -16.0))
            .constrain_to(rect)
            .order(egui::Order::Background)
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style())
                    .inner_margin(egui::Margin::same(4))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let zoom_now = camera.zoom;
                            let step = |app: &mut App, factor: f32| {
                                let zoom = if app.tab == Tab::Pcb {
                                    &mut app.pcb.zoom
                                } else {
                                    &mut app.schematic.zoom
                                };
                                *zoom = (*zoom * factor).clamp(0.02, 100.0);
                            };
                            if self
                                .canvas_icon(
                                    ui,
                                    "canvas-zoom-out",
                                    CanvasIcon::ZoomOut,
                                    &t!("board.canvas.text2.tip"),
                                )
                                .clicked()
                            {
                                step(self, 1.0 / 1.15);
                            }
                            let base = if self.tab == Tab::Schematic {
                                15.0
                            } else {
                                11.0
                            };
                            ui.label(crate::fonts::mono(format!(
                                "{}%",
                                (zoom_now / base * 100.0).round() as i32
                            )))
                            .on_hover_text(t!("board.footer.zoom_pct.tip"));
                            if self
                                .canvas_icon(
                                    ui,
                                    "canvas-zoom-in",
                                    CanvasIcon::ZoomIn,
                                    &t!("board.canvas.text.tip"),
                                )
                                .clicked()
                            {
                                step(self, 1.15);
                            }
                            if self
                                .canvas_icon(
                                    ui,
                                    "canvas-fit",
                                    CanvasIcon::Fit,
                                    &t!("board.canvas.fit_zoom_the_view_so"),
                                )
                                .clicked()
                            {
                                self.needs_fit = true;
                            }
                            let map_resp = self.canvas_icon(
                                ui,
                                "canvas-map",
                                CanvasIcon::Map,
                                &t!("board.canvas.map.tip"),
                            );
                            // A dot on the Map button while the map is out of its window.
                            if self.minimap.ejected {
                                ui.painter().circle_filled(
                                    map_resp.rect.right_bottom() - Vec2::splat(3.0),
                                    2.5,
                                    self.colours().accent,
                                );
                            }
                            if map_resp.clicked() {
                                self.minimap_toggle();
                            }
                        });
                    });
            });
        self.minimap_show(ui.ctx(), rect, card.response.rect);
        if matches!(self.tab, Tab::Schematic | Tab::Pcb)
            && let Some(id) = self.selected
            && self.selected_part_is_drawn(id)
        {
            let world = self
                .project
                .component(id)
                .and_then(|c| c.unit_placement(self.selected_unit).map(|p| p.0))
                .or_else(|| self.project.footprint(id).map(|f| f.position));
            if let Some(at) = world {
                let screen = camera.screen(at, rect);
                if rect.contains(screen) {
                    let flip_left = screen.x > rect.right() - 72.0;
                    let (pivot, fixed) = if flip_left {
                        (Align2::RIGHT_BOTTOM, screen + Vec2::new(-12.0, -34.0))
                    } else {
                        (Align2::LEFT_BOTTOM, screen + Vec2::new(12.0, -34.0))
                    };
                    egui::Area::new(egui::Id::new("selection-handles"))
                        .pivot(pivot)
                        .fixed_pos(fixed)
                        .constrain_to(rect)
                        .order(egui::Order::Foreground)
                        .show(ui.ctx(), |ui| {
                            ui.horizontal(|ui| {
                                if self
                                    .canvas_icon(
                                        ui,
                                        "handle-move",
                                        CanvasIcon::Move,
                                        &t!("board.canvas.move_drop_the_selected_object"),
                                    )
                                    .clicked()
                                {
                                    self.tool = Tool::Move;
                                }
                                if self
                                    .canvas_icon(
                                        ui,
                                        "handle-rotate",
                                        CanvasIcon::Rotate,
                                        &command_tip("component.rotate"),
                                    )
                                    .clicked()
                                {
                                    self.rotate();
                                }
                            });
                        });
                }
            }
        }
        if let Some((screen, kind)) = self.canvas_menu.take() {
            self.show_canvas_menu(ui.ctx(), screen, kind);
        }
        if let Some(ws) = workspace::workspace_for(self.tab) {
            let id = ws.id();
            if matches!(id, "schematic" | "layout") {
                self.publish_tour_canvas_anchors(ui, id, camera, rect);
            }
        }
    }

    /// Register tour anchors for the drawing area and for the first part and net.
    fn publish_tour_canvas_anchors(
        &self,
        ui: &egui::Ui,
        workspace: &str,
        camera: Camera,
        canvas: Rect,
    ) {
        use crate::tour::anchor;
        anchor::anchor_rect(ui, &anchor::canvas_id(workspace), canvas);
        if let Some((lo, hi)) = self.first_canvas_part_bounds(workspace)
            && let Some(screen) = world_bounds_to_screen(camera, canvas, lo, hi)
        {
            anchor::anchor_rect(ui, &anchor::canvas_part_id(workspace), screen);
        }
        if let Some((lo, hi)) = self.first_canvas_net_bounds(workspace)
            && let Some(screen) = world_bounds_to_screen(camera, canvas, lo, hi)
        {
            anchor::anchor_rect(ui, &anchor::canvas_net_id(workspace), screen);
        }
    }

    fn first_canvas_part_bounds(&self, workspace: &str) -> Option<(Point, Point)> {
        match workspace {
            "schematic" => {
                let view = self.schematic_page();
                let id = self
                    .project
                    .components
                    .iter()
                    .find(|c| crate::page_scope::in_view(&self.project, view, c.sheet))?
                    .id;
                self.bounds_of(id)
            }
            "layout" => {
                let id = self.project.board.footprints.first()?.id;
                self.bounds_of(id)
            }
            _ => None,
        }
    }

    fn first_canvas_net_bounds(&self, workspace: &str) -> Option<(Point, Point)> {
        for net in &self.project.nets {
            let bounds = match workspace {
                "schematic" => schematic_net_bounds(&self.project, self.schematic_page(), net.id),
                "layout" => board_net_bounds(&self.project, net.id),
                _ => None,
            };
            if bounds.is_some() {
                return bounds;
            }
        }
        None
    }

    /// Draw the shapes the designer put on their own layers. Cut layers read
    /// as a strong outline, perforation layers are dotted so they say
    /// "break apart here", and the rest stay quiet so copper stays loudest.
    fn draw_user_layers(&self, painter: &egui::Painter, rect: Rect, camera: Camera, p: &Project) {
        for layer in &p.board.user_layers {
            if !self.art_layer_shown(layer) {
                continue;
            }
            let colour = match layer.kind {
                pcbcraft_doc::ArtKind::Cut => self.colours().canvas.front,
                pcbcraft_doc::ArtKind::Perforation => self.colours().canvas.pad,
                pcbcraft_doc::ArtKind::Silk => self.ink(),
                pcbcraft_doc::ArtKind::Mask => self.colours().canvas.mask,
                pcbcraft_doc::ArtKind::Engrave => self.colours().canvas.engrave,
                pcbcraft_doc::ArtKind::Fabrication => self.colours().canvas.fabrication,
                pcbcraft_doc::ArtKind::Other => self.ink().linear_multiply(0.55),
            };
            let side_alpha = if layer.kind == pcbcraft_doc::ArtKind::Silk {
                self.silk_view_alpha(layer.side == pcbcraft_doc::ArtSide::Bottom)
            } else {
                1.0
            };
            let colour = colour.linear_multiply(self.art_alpha(&layer.name) * side_alpha);
            let stroke = Stroke::new(1.2, colour);
            let dotted = layer.dotted || layer.kind == pcbcraft_doc::ArtKind::Fabrication;
            for shape in &layer.shapes {
                match shape {
                    pcbcraft_doc::ArtShape::Line { start, end } => {
                        Self::push_art(
                            painter,
                            vec![camera.screen(*start, rect), camera.screen(*end, rect)],
                            stroke,
                            dotted,
                        );
                    }
                    pcbcraft_doc::ArtShape::Rect {
                        x,
                        y,
                        width,
                        height,
                        rotate,
                    } => {
                        let center = Point::new(x + width / 2.0, y + height / 2.0);
                        let mut ring: Vec<Pos2> = [
                            Point::new(*x, *y),
                            Point::new(x + width, *y),
                            Point::new(x + width, y + height),
                            Point::new(*x, y + height),
                        ]
                        .into_iter()
                        .map(|c| {
                            center
                                .offset(Point::new(c.x - center.x, c.y - center.y).rotate(*rotate))
                        })
                        .map(|c| camera.screen(c, rect))
                        .collect();
                        ring.push(ring[0]);
                        Self::push_art(painter, ring, stroke, dotted);
                    }
                    pcbcraft_doc::ArtShape::Circle { center, radius } => {
                        let c = camera.screen(*center, rect);
                        let r = (*radius as f32 * camera.zoom).max(1.0);
                        let ring: Vec<Pos2> = (0..=48)
                            .map(|i| {
                                let a = std::f32::consts::TAU * i as f32 / 48.0;
                                c + egui::vec2(a.cos() * r, a.sin() * r)
                            })
                            .collect();
                        Self::push_art(painter, ring, stroke, dotted);
                    }
                    pcbcraft_doc::ArtShape::Poly { points } => {
                        if points.len() < 2 {
                            continue;
                        }
                        let mut ring: Vec<Pos2> =
                            points.iter().map(|pt| camera.screen(*pt, rect)).collect();
                        ring.push(ring[0]);
                        Self::push_art(painter, ring, stroke, dotted);
                    }
                    pcbcraft_doc::ArtShape::Text { at, text, size, .. } => {
                        painter.text(
                            camera.screen(*at, rect),
                            Align2::LEFT_TOP,
                            text,
                            font_mm(*size as f32, camera.zoom, false),
                            colour,
                        );
                    }
                }
            }
        }
    }

    /// One polyline in the layer's style: plain, or broken into dashes when
    /// the layer is a perforation layer.
    fn push_art(painter: &egui::Painter, points: Vec<Pos2>, stroke: Stroke, dotted: bool) {
        if dotted {
            for shape in egui::Shape::dashed_line(&points, stroke, 2.0, 3.0) {
                painter.add(shape);
            }
        } else {
            painter.add(egui::Shape::line(points, stroke));
        }
    }

    /// Close the outline started with the outline draw tool, if enough
    /// corners exist, and hand it to the engine.
    fn commit_poly(&mut self, layer: Id) {
        let points: Vec<[f64; 2]> = self
            .art_points
            .iter()
            .map(|pt| {
                let q = snap(*pt);
                [q.x, q.y]
            })
            .collect();
        self.art_points.clear();
        self.run(
            "board.layer_poly_add",
            json!({"layer": layer, "points": points}),
        );
    }

    /// The object under `pos`, leaving out anything on a layer the Layers tree
    /// locked.
    ///
    /// # Dependencies
    /// - `crates/ui-egui/src/layers_tree.rs` `is_locked` decides what a lock covers.
    pub(super) fn pick_object(&self, pos: Point, zoom: f32) -> Option<Id> {
        self.pick_object_any(pos, zoom)
            .filter(|id| !crate::layers_tree::is_locked(&self.project, &self.tree.locked, *id))
            .filter(|id| !self.sheet_row_hidden(*id))
            .filter(|id| self.pcb_object_shown(*id))
    }
    /// True when the canvas paints the board object `id`: its layer is on and the
    /// sub-layer that holds it (tracks, zones, parts, vias) is on. An object the
    /// canvas does not paint cannot be clicked. Other kinds stay pickable.
    ///
    /// # Dependencies
    /// - `crates/ui-egui/src/board_visibility.rs` decides what each eye paints.
    pub(super) fn pcb_object_shown(&self, id: Id) -> bool {
        use crate::layer_visibility::SubLayer;
        let board = &self.project.board;
        if let Some(t) = board.tracks.iter().find(|t| t.id == id) {
            return self.layer_part_shown(t.layer, SubLayer::Tracks);
        }
        if let Some(z) = board.zones.iter().find(|z| z.id == id) {
            return self.layer_part_shown(z.layer, SubLayer::Zones);
        }
        if let Some(f) = board.footprints.iter().find(|f| f.id == id) {
            return self.part_shown(f);
        }
        if let Some(v) = board.vias.iter().find(|v| v.id == id) {
            return self.via_shown(v);
        }
        if board.cutouts.iter().any(|c| c.id == id) {
            return self.board_edge_shown();
        }
        if board.holes.iter().any(|h| h.id == id) {
            return self.drills_shown();
        }
        if let Some(t) = board.texts.iter().find(|t| t.id == id) {
            return self.layer_part_shown(t.layer, SubLayer::Text)
                && self.layer_part_shown(t.layer, SubLayer::Silk);
        }
        if let Some(g) = self
            .project
            .graphics
            .iter()
            .find(|g| g.id == id && g.layer == "board")
        {
            return self.graphic_shown(g);
        }
        true
    }
    /// True when the sheet row an object belongs to is switched off with the eye,
    /// so the canvas draws nothing there to pick.
    pub(super) fn sheet_row_hidden(&self, id: Id) -> bool {
        crate::layers_tree::sheet_row_of(&self.project, id)
            .is_some_and(|(page, row)| !self.page_row_shown(page, row))
            || self.sheet_toggle_hidden(id)
    }
    /// True when the Layers tree switched off the kind of drawing `id` is (Symbols, Net
    /// labels, Graphics), so the schematic paints nothing there to pick.
    fn sheet_toggle_hidden(&self, id: Id) -> bool {
        if self.project.component(id).is_some() {
            return !self.layer_shown("Symbols");
        }
        if let Some(l) = self.project.labels.iter().find(|l| l.id == id) {
            return l.kind != "power" && !self.layer_shown("Net labels");
        }
        self.project
            .graphics
            .iter()
            .any(|g| g.id == id && g.layer == "schematic")
            && !self.layer_shown("Graphics")
    }
    fn pick_object_any(&self, pos: Point, zoom: f32) -> Option<Id> {
        if self.tab == Tab::Schematic {
            let page = self.schematic_page();
            let sheet = self.sheet_view();
            sheet
                .components
                .iter()
                .flat_map(|c| c.schematic_views())
                .filter(|c| crate::page_scope::in_view(&sheet, page, c.sheet))
                .filter(|c| !self.sheet_row_hidden(c.id))
                .filter(|c| {
                    let local =
                        Point::new(pos.x - c.position.x, pos.y - c.position.y).rotate(c.rotation);
                    let points = c.drawing_points();
                    let margin = 8.0 / zoom as f64;
                    let min = points
                        .iter()
                        .fold(Point::new(f64::INFINITY, f64::INFINITY), |m, p| {
                            Point::new(m.x.min(p.x), m.y.min(p.y))
                        });
                    let max = points
                        .iter()
                        .fold(Point::new(f64::NEG_INFINITY, f64::NEG_INFINITY), |m, p| {
                            Point::new(m.x.max(p.x), m.y.max(p.y))
                        });
                    local.x >= min.x - margin
                        && local.x <= max.x + margin
                        && local.y >= min.y - margin
                        && local.y <= max.y + margin
                })
                .min_by(|a, b| {
                    a.position
                        .distance(pos)
                        .total_cmp(&b.position.distance(pos))
                })
                .map(|c| c.id)
                .or_else(|| {
                    use gestures::Hit;
                    match self.wiring_hit(pos, zoom) {
                        None => None,
                        Some(Hit::WireSegment(id, _) | Hit::Node(id, _)) => Some(id),
                        Some(Hit::NetLabel(id) | Hit::Junction(id) | Hit::Port(id)) => Some(id),
                        Some(_) => None,
                    }
                })
                .or_else(|| self.sheet_graphic_at(pos, zoom))
        } else {
            self.board_items_at(pos, zoom).into_iter().next()
        }
    }
    pub(super) fn select_hover(&mut self) {
        if let Some(pos) = self.cursor {
            let zoom = if self.tab == Tab::Pcb {
                self.pcb.zoom
            } else {
                self.schematic.zoom
            };
            if self.pick_object(pos, zoom).is_some() {
                self.select_at(pos, zoom);
            }
        }
    }
    /// The pin nearest to `pos` within the pick reach, if any.
    pub(crate) fn pick_pin(&self, pos: Point, zoom: f32) -> Option<PinRef> {
        let page = self.schematic_page();
        let sheet = self.sheet_view();
        let mut best: Option<(f64, PinRef)> = None;
        for c in sheet
            .components
            .iter()
            .filter(|c| crate::page_scope::in_view(&sheet, page, c.sheet))
            .filter(|c| !self.sheet_row_hidden(c.id))
        {
            for view in c.schematic_views() {
                let unit = view.library_symbol.as_ref().map(|s| s.unit).unwrap_or(1);
                for pin in &view.pins {
                    let Some(d) = view.pin_position(&pin.number).map(|p| p.distance(pos)) else {
                        continue;
                    };
                    if d * (zoom as f64) < 12.0 && best.as_ref().is_none_or(|(b, _)| d < *b) {
                        best = Some((
                            d,
                            PinRef {
                                component: c.id,
                                pin: pin.number.clone(),
                                unit: Some(unit),
                            },
                        ));
                    }
                }
            }
        }
        best.map(|(_, pin)| pin)
    }
    /// When both clicked pads sit on the same net of a declared differential
    /// pair, the pad each of those footprints has on the partner net, so one
    /// drag routes both sides. None when the net is not paired or a footprint
    /// has no single partner pad.
    pub(super) fn pair_mates(
        &self,
        from: Id,
        from_pad: &str,
        to: Id,
        to_pad: &str,
    ) -> Option<(String, String)> {
        let net_of = |fp: Id, number: &str| {
            self.project
                .footprint(fp)?
                .pads
                .iter()
                .find(|p| p.number == number)?
                .net
        };
        let net = net_of(from, from_pad)?;
        if net_of(to, to_pad)? != net {
            return None;
        }
        let pair = self
            .project
            .board
            .diff_pairs
            .iter()
            .find(|d| d.net_p == net || d.net_n == net)?;
        let partner = if pair.net_p == net {
            pair.net_n
        } else {
            pair.net_p
        };
        let mate = |fp: Id| {
            let f = self.project.footprint(fp)?;
            let mut on_partner = f.pads.iter().filter(|p| p.net == Some(partner));
            let first = on_partner.next()?;
            // Several pads of one pin are still one partner.
            if on_partner.any(|p| p.number != first.number) {
                return None;
            }
            Some(first.number.clone())
        };
        Some((mate(from)?, mate(to)?))
    }
    pub(super) fn pick_pad(&self, pos: Point, zoom: f32) -> Option<(Id, String)> {
        for f in self
            .project
            .board
            .footprints
            .iter()
            .filter(|f| self.part_pads_shown(f))
        {
            // The nearest of the pads in reach: the pads of a split ground
            // pad lie closer together than the reach of a click.
            let reach = |pad: &&pcbcraft_doc::Pad| {
                let gap = f.pad_world_position(pad).distance(pos);
                (gap * (zoom as f64) < (pad.diameter as f32 * zoom / 2.0 + 8.0) as f64)
                    .then_some(gap)
            };
            let nearest = f
                .pads
                .iter()
                .filter_map(|pad| Some((reach(&pad)?, pad)))
                .min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((_, pad)) = nearest {
                return Some((f.id, pad.number.clone()));
            }
        }
        None
    }
    /// The wire whose path passes nearest the click, within a fingertip's
    /// width; curved wires are checked along their bow too. Wires on a locked
    /// Layers tree row are skipped.
    pub(super) fn pick_track(&self, pos: Point, zoom: f32) -> Option<Id> {
        // Same reach as `board_items_at` tracks in `canvas/pick.rs`.
        const REACH: f64 = 8.0;
        let near = |d: f64| d * (zoom as f64) < REACH;
        let mut best: Option<(f64, Id)> = None;
        for track in &self.project.board.tracks {
            if !self.id_allowed(track.id) || !self.pcb_object_shown(track.id) {
                continue;
            }
            let mut reach = segment_distance(pos, track.start, track.end);
            if let Some(mid) = track.arc {
                reach = reach
                    .min(segment_distance(pos, track.start, mid))
                    .min(segment_distance(pos, mid, track.end));
            }
            if near(reach - track.width / 2.0) && best.is_none_or(|(known, _)| reach < known) {
                best = Some((reach, track.id));
            }
        }
        best.map(|(_, id)| id)
    }
    /// Say on the drawing why the last canvas command was refused.
    ///
    /// A refused route leaves no copper behind, so the track the user drew
    /// appears to vanish. The reason is a good one ("pad 5 has no copper on
    /// In1.Cu") and it was only ever written to the status bar, which is not
    /// where anyone is looking at that moment.
    ///
    /// # Rules
    /// - Follow the pointer when there is one, so the reason lands where the
    ///   copper was expected. Fall back to the top of the canvas.
    /// - Red, matching the Via tool's own refusal text.
    ///
    /// # Dependencies
    /// - crates/ui-egui/src/lib.rs (`canvas_refusal`, set by `run`)
    ///
    /// # Do not
    /// - Clear it here. It stands until the next command succeeds.
    pub(crate) fn paint_canvas_refusal(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        camera: Camera,
        cursor: Option<Point>,
    ) {
        let Some(reason) = &self.canvas_refusal else {
            return;
        };
        let (at, align) = match cursor {
            Some(p) => (
                camera.screen(p, rect) + Vec2::new(14.0, 14.0),
                Align2::LEFT_TOP,
            ),
            None => (rect.center_top() + Vec2::new(0.0, 24.0), Align2::CENTER_TOP),
        };
        painter.text(
            at,
            align,
            reason,
            crate::fonts::Role::Mono.font(),
            Color32::from_rgb(230, 70, 70),
        );
    }

    /// Scroll the view while a drag is held against an edge of the canvas.
    ///
    /// Returns whether the camera moved, which is also whether the next frame
    /// has to be asked for so a pointer held still keeps scrolling.
    ///
    /// # Rules
    /// - Speed follows `edge_push`, so it rises with the depth into the band.
    /// - The centre stays inside what is drawn, so the view cannot run away
    ///   past the board.
    ///
    /// # Dependencies
    /// - crates/ui-egui/src/canvas.rs (`edge_push`, `view_bounds`)
    /// - crates/ui-egui/src/lib.rs (`Camera::pan_screen` for the orientation)
    ///
    /// # Do not
    /// - Call this for a hover. Only a held drag scrolls.
    pub(crate) fn edge_scroll(&self, camera: &mut Camera, rect: Rect, at: Pos2, dt: f32) -> bool {
        let push = edge_push(rect, at);
        if push == Vec2::ZERO || dt <= 0.0 {
            return false;
        }
        // A long frame would jump the view, so the step is capped.
        let step = dt.clamp(0.0, 0.05) * EDGE_SCROLL_SPEED;
        let before = camera.center;
        camera.pan_screen(-push * step);
        let (lo, hi) = view_bounds(
            &self.sheet_view(),
            self.tab == Tab::Pcb,
            self.schematic_page(),
        );
        camera.center = Point::new(
            camera.center.x.clamp(lo.x.min(hi.x), lo.x.max(hi.x)),
            camera.center.y.clamp(lo.y.min(hi.y), lo.y.max(hi.y)),
        );
        camera.center.distance(before) > 1e-9
    }

    pub(super) fn pick_via(&self, pos: Point, zoom: f32) -> Option<Id> {
        self.project
            .board
            .vias
            .iter()
            .filter(|v| self.id_allowed(v.id) && self.via_shown(v))
            .filter(|v| {
                pos.distance(v.position) * (zoom as f64)
                    < (v.diameter as f32 * zoom / 2.0 + 6.0) as f64
            })
            .min_by(|a, b| {
                a.position
                    .distance(pos)
                    .total_cmp(&b.position.distance(pos))
            })
            .map(|v| v.id)
    }
    fn canvas_menu_target(&self, pos: Point, zoom: f32) -> CanvasMenuKind {
        if self.corner_at(pos, zoom) {
            return CanvasMenuKind::Corner;
        }
        if self.tab == Tab::Schematic
            && let Some(pin) = self.pick_pin(pos, zoom)
        {
            return CanvasMenuKind::Pin(pin);
        }
        if self.tab == Tab::Pcb
            && let Some((id, pad)) = self.pick_pad(pos, zoom)
        {
            return CanvasMenuKind::Pad(id, pad);
        }
        if let Some(id) = self.items_under(pos, zoom).into_iter().next() {
            if self.project.board.tracks.iter().any(|t| t.id == id) {
                return CanvasMenuKind::Track(id);
            }
            return CanvasMenuKind::Object(id);
        }
        CanvasMenuKind::Empty
    }
    fn open_canvas_menu(&mut self, screen: Pos2, pos: Point, zoom: f32) {
        let kind = self.canvas_menu_target(pos, zoom);
        match &kind {
            CanvasMenuKind::Corner => {
                if self.board_edge_shown()
                    && matches!(
                        self.outline_part_at(pos, zoom),
                        Some(crate::cutout_edit::CutoutHandle::Corner(_))
                    )
                {
                    self.try_pick_outline(pos, zoom);
                } else {
                    self.try_pick_edited_shape_corner(pos, zoom);
                }
            }
            CanvasMenuKind::Empty => {}
            CanvasMenuKind::Pin(pin) => {
                self.select(Some(pin.component));
                self.load_properties();
            }
            CanvasMenuKind::Pad(id, _) => {
                self.select(Some(*id));
                self.load_properties();
            }
            CanvasMenuKind::Track(id) => {
                self.select(Some(*id));
                if let Some(track) = self.project.board.tracks.iter().find(|t| t.id == *id) {
                    self.track_width = track.width;
                }
                self.load_properties();
            }
            CanvasMenuKind::Object(id) => {
                self.select_at(pos, zoom);
                if self.selected != Some(*id) {
                    self.select(Some(*id));
                }
                self.load_properties();
            }
        }
        self.edit.menu_at = Some(pos);
        self.canvas_menu = Some((screen, kind));
    }
    pub(super) fn canvas_click(&mut self, pos: Point, zoom: f32) {
        match self.tool.clone() {
            Tool::Select => {
                if self.cycle_under(pos, zoom) {
                    return;
                }
                self.select_at(pos, zoom);
                self.note_stack_click(pos);
                // A click on a pin or pad starts a wire or a track straight
                // away; no tool button has to be armed first.
                if self.tab == Tab::Schematic
                    && let Some(pin) = self.pick_pin(pos, zoom)
                {
                    if let Some(at) = self.sheet_view().pin_position(&pin) {
                        self.wire_route = vec![at];
                    }
                    self.tool = Tool::Wire(Some(pin));
                } else if self.tab == Tab::Pcb
                    && let Some(end) = self.pick_route_end(pos, zoom)
                {
                    self.tool = Tool::Route(Some(end));
                } else if self.tab == Tab::Pcb
                    && self.selected.is_none()
                    && let Some(id) = self.pick_track(pos, zoom)
                {
                    self.select(Some(id));
                    if let Some(track) = self.project.board.tracks.iter().find(|t| t.id == id) {
                        self.track_width = track.width;
                    }
                    self.message = t!("board.canvas_click.wire_picked_change_its_width");
                    self.note_stack_click(pos);
                }
            }
            Tool::Measure => self.measure_click(pos, zoom),
            Tool::Probe => {
                if matches!(self.tab, Tab::Schematic | Tab::Pcb) {
                    self.probe_click(pos, zoom);
                }
            }
            Tool::Place(kind) => {
                let params = self.on_current_page(json!({"kind":kind,"position":snap(pos)}));
                self.run("component.add", params)
            }
            Tool::LibraryPlace(path, symbol, _) => {
                let params =
                    self.on_current_page(json!({"path":path,"symbol":symbol,"position":snap(pos)}));
                self.run("component.place_library", params);
            }
            Tool::CustomPlace(name, _) => {
                let params = self.on_current_page(json!({"name":name,"position":snap(pos)}));
                self.run("component.place_custom", params)
            }
            Tool::Move => {
                if let Some(id) = self.selected
                    && self.project.footprint(id).is_none()
                    && self.project.component(id).is_none()
                {
                    if let Some(from) = self.drag_origin(id) {
                        let to = snap(pos);
                        self.nudge_item(id, to.x - from.x, to.y - from.y);
                    }
                } else if let Some(id) = self.selected {
                    let mut params = json!({"id":id,"position":self.item_to_page(id, snap(pos))});
                    if self.project.component(id).is_some() {
                        params["unit"] = json!(self.selected_unit);
                    }
                    self.run(
                        if self.project.footprint(id).is_some() {
                            "footprint.move"
                        } else {
                            "component.move"
                        },
                        params,
                    );
                    self.tool = Tool::Select;
                }
            }
            Tool::Wire(_) | Tool::SchematicLabel(_) | Tool::Bus => {
                self.schematic_wire_click(pos, zoom);
            }
            Tool::Route(start) => {
                if let Some(to) = self.pick_route_end(pos, zoom) {
                    match start {
                        // Clicking the same end twice would ask the router to
                        // route a net to itself, so treat it as picking again.
                        Some(from) if from != to => self.finish_route(&from, &to),
                        _ => self.tool = Tool::Route(Some(to)),
                    }
                } else {
                    self.message = t!("board.canvas_click.pick_a_pad_to_start");
                }
            }
            Tool::Via => self.place_via_click(pos, zoom),
            Tool::Fiducial => self.run(
                "board.fiducial_place",
                json!({"position":snap(pos),"diameter":self.fiducial_diameter}),
            ),
            Tool::NoConnect => {
                if let Some(pin) = self.pick_pin(pos, zoom) {
                    self.toggle_no_connect(pin);
                }
            }
            Tool::Port => self.place_hierarchy_port(pos),
            Tool::SheetText => self.place_sheet_text(pos),
            Tool::SheetShape(kind) => self.sheet_shape_click(kind, pos),
            Tool::SheetDimension => self.sheet_dimension_click(pos),
            Tool::SheetPartTable => self.sheet_table_click(pos),
            Tool::BusEntry => self.place_bus_entry(pos),
            Tool::Pad => self.place_pad_click(pos),
            Tool::Keepout => {}
            Tool::Hole => self.run(
                "board.hole_place",
                json!({"position":snap(pos),"diameter":self.hole_diameter}),
            ),
            Tool::Cutout => self.cutout_click(pos, zoom),
            Tool::DrawLayer
                if !matches!(self.current_target(), crate::draw_target::Target::User(_)) =>
            {
                self.draw_click(pos, zoom);
            }
            Tool::DrawLayer => {
                let Some(layer) = self.art_layer else {
                    self.message = t!("board.canvas_click.pick_or_make_a_layer");
                    return;
                };
                let at = snap(pos);
                match self.art_shape {
                    DrawShape::Words => {
                        let text = self.art_text.trim().to_owned();
                        if text.is_empty() {
                            self.message = t!("board.canvas_click.type_the_words_to_print");
                        } else {
                            self.run(
                                "board.layer_text_add",
                                json!({"layer": layer, "x": at.x, "y": at.y, "text": text}),
                            );
                        }
                    }
                    DrawShape::Poly => {
                        let closing = self
                            .art_points
                            .first()
                            .is_some_and(|first| pos.distance(*first) < 6.0 / zoom as f64);
                        if closing && self.art_points.len() >= 3 {
                            self.commit_poly(layer);
                        } else if self.art_points.len() >= 64 {
                            self.message = t!("board.canvas_click.an_outline_holds_up_to");
                        } else {
                            self.art_points.push(pos);
                        }
                    }
                    _ => match self.art_start {
                        None => self.art_start = Some(pos),
                        Some(start) => {
                            let start = snap(start);
                            match self.art_shape {
                                DrawShape::Line => self.run(
                                    "board.layer_line_add",
                                    json!({
                                        "layer": layer,
                                        "x1": start.x,
                                        "y1": start.y,
                                        "x2": at.x,
                                        "y2": at.y,
                                    }),
                                ),
                                DrawShape::Rect => self.run(
                                    "board.layer_rect_add",
                                    json!({
                                        "layer": layer,
                                        "x": start.x.min(at.x),
                                        "y": start.y.min(at.y),
                                        "width": (at.x - start.x).abs(),
                                        "height": (at.y - start.y).abs(),
                                    }),
                                ),
                                _ => self.run(
                                    "board.layer_circle_add",
                                    json!({
                                        "layer": layer,
                                        "x": start.x,
                                        "y": start.y,
                                        "radius": start.distance(at),
                                    }),
                                ),
                            }
                            self.art_start = None;
                        }
                    },
                }
            }
        }
    }
    fn path(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        camera: Camera,
        a: Point,
        b: Point,
        stroke: Stroke,
    ) {
        let mid = (a.x + b.x) / 2.0;
        painter.add(egui::Shape::line(
            vec![
                camera.screen(a, rect),
                camera.screen(Point::new(mid, a.y), rect),
                camera.screen(Point::new(mid, b.y), rect),
                camera.screen(b, rect),
            ],
            stroke,
        ));
    }
    pub(crate) fn paint_schematic(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        camera: Camera,
        p: &Project,
    ) {
        let page = self.schematic_page();
        let shown = |name: &str| self.layer_shown(name);
        let row_shown = |row: &str| self.page_row_shown(page, row);
        let sc = sheet::SheetColours::for_theme(self.colours().dark);
        let sheet_frame = sheet::sheet_for(p, page);
        sheet::paint_sheet(
            painter,
            rect,
            camera,
            &sheet_frame,
            &sc,
            self.preferences.grid && shown("Grid"),
        );
        underlay::paint(painter, rect, camera, p, "schematic");
        let kinds = sheet::power_nets(p);
        let wire = Stroke::new(2.5, sc.wire);
        let names = WireNames::new(painter, rect, camera, sc.wire, p, page);
        for w in p
            .wires
            .iter()
            .filter(|w| on_page(p, page, w.id))
            .filter(|_| shown("Wires"))
        {
            // A ground net is drawn as stubs and symbols, not as a wire.
            if kinds.get(&w.net) == Some(&sheet::PowerKind::Ground) {
                continue;
            }
            let Some(path) = p.wire_path(w) else {
                continue;
            };
            painter.add(egui::Shape::line(
                path.iter()
                    .map(|point| camera.screen(*point, rect))
                    .collect(),
                wire,
            ));
            let fraction = if kinds.contains_key(&w.net) {
                0.72
            } else {
                0.5
            };
            if sheet::schematic_wire_paints_net_name(
                p,
                page,
                w.net,
                &path,
                false,
                kinds.contains_key(&w.net),
            ) {
                names.paint(&path, p.net_name(w.net), fraction);
            }
        }
        if row_shown("power") {
            sheet::paint_power(painter, rect, camera, p, &kinds, &sc, shown("Wires"), page);
        }
        for w in p
            .drawn_wires
            .iter()
            .filter(|w| on_page(p, page, w.id))
            .filter(|_| shown("Wires"))
        {
            painter.add(egui::Shape::line(
                w.points
                    .iter()
                    .map(|point| camera.screen(*point, rect))
                    .collect(),
                wire,
            ));
            let Some(net) = w.net else {
                continue;
            };
            if kinds.get(&net) == Some(&sheet::PowerKind::Ground) {
                continue;
            }
            let fraction = if kinds.contains_key(&net) { 0.72 } else { 0.5 };
            if sheet::schematic_wire_paints_net_name(
                p,
                page,
                net,
                &w.points,
                true,
                kinds.contains_key(&net),
            ) {
                names.paint(&w.points, p.net_name(net), fraction);
            }
        }
        for g in p
            .graphics
            .iter()
            .filter(|g| g.layer == "schematic" && on_page(p, page, g.id))
            .filter(|_| shown("Graphics") && row_shown("drawing"))
        {
            let ink = hex_colour(&g.color).unwrap_or(sc.body);
            if let Some(outline) = g.outline() {
                painter.add(egui::Shape::line(
                    outline
                        .iter()
                        .map(|point| camera.screen(*point, rect))
                        .collect(),
                    Stroke::new((g.width as f32 * camera.zoom).clamp(1.6, 12.0), ink),
                ));
            } else if let Some(anchor) = g.points.first() {
                board_art::paint_turned_text(
                    painter,
                    camera.screen(*anchor, rect),
                    Align2::LEFT_TOP,
                    &g.text,
                    font_mm(g.width as f32, camera.zoom, false),
                    sc.text,
                    g.rotation,
                );
            }
        }
        for l in p
            .labels
            .iter()
            .filter(|l| on_page(p, page, l.id))
            .filter(|l| match l.kind.as_str() {
                "power" => row_shown("power"),
                "bus" => shown("Net labels") && row_shown("buses"),
                "junction" => shown("Net labels"),
                _ => shown("Net labels") && row_shown("labels"),
            })
        {
            let at = camera.screen(l.position, rect);
            if l.kind == "junction" {
                painter.circle_filled(at, 4.5, sc.wire);
            } else if l.kind == "power" {
                painter.circle_filled(at, 3.0, sc.wire);
                painter.text(
                    at + egui::vec2(6.0, 0.0),
                    Align2::LEFT_CENTER,
                    p.net_name(l.net),
                    role_font(TextRole::NetName, camera.zoom),
                    sc.wire,
                );
            } else {
                let spot = sheet::label_spot(p, l, camera);
                painter.text(
                    camera.screen(spot.at, rect),
                    spot.anchor,
                    sheet::label_text(p, l),
                    role_font(TextRole::NetName, camera.zoom),
                    sc.wire,
                );
            }
        }
        for port in p
            .ports
            .iter()
            .filter(|port| crate::page_scope::in_view(p, page, port.sheet))
        {
            let at = camera.screen(port.position, rect);
            painter.text(
                at,
                Align2::CENTER_CENTER,
                format!("[{}]", port.name),
                role_font(TextRole::PortName, camera.zoom),
                sc.wire,
            );
        }
        self.paint_child_sheet_boxes(painter, rect, camera, p, page, &sc);
        self.paint_sheet_instance_boxes(painter, rect, camera, p, page, &sc);
        for f in p.no_connects.iter().filter(|f| on_page(p, page, f.id)) {
            if let Some(anchor) = p.pin_position(&f.pin) {
                let at = camera.screen(anchor, rect);
                painter.line_segment(
                    [at + egui::vec2(-4.0, -4.0), at + egui::vec2(4.0, 4.0)],
                    Stroke::new(1.6, self.colours().canvas.front),
                );
                painter.line_segment(
                    [at + egui::vec2(-4.0, 4.0), at + egui::vec2(4.0, -4.0)],
                    Stroke::new(1.6, self.colours().canvas.front),
                );
            }
        }
        for c in p
            .components
            .iter()
            .flat_map(|c| c.schematic_views())
            .filter(|c| crate::page_scope::in_view(p, page, c.sheet))
            .filter(|c| !crate::page_part::is_page_part(c.id))
            .filter(|_| shown("Symbols") && row_shown("symbols"))
        {
            self.symbol(
                painter,
                rect,
                camera,
                &c,
                self.selected == Some(c.id)
                    && self.selected_unit == c.library_symbol.as_ref().map(|s| s.unit).unwrap_or(1),
                false,
            );
        }
        if shown("Symbols") && row_shown("symbols") {
            self.paint_page_parts(painter, rect, camera, p);
        }
        self.paint_sheet_lit(painter, rect, camera, p, page);
        let outlines = sheet::hit_outlines(p, page, rect, camera, &kinds);
        sheet::hover_outline(painter, &outlines, sc.select);
        if !p
            .components
            .iter()
            .any(|c| crate::page_scope::in_view(p, page, c.sheet))
        {
            painter.text(
                rect.center() - Vec2::new(0.0, 25.0),
                Align2::CENTER_CENTER,
                t!("schematic.paint_schematic.start_your_circuit"),
                crate::fonts::Role::Display.font(),
                self.ink(),
            );
            painter.text(
                rect.center() + Vec2::new(0.0, 20.0),
                Align2::CENTER_CENTER,
                t!("schematic.paint_schematic.press_a_to_add_a"),
                crate::fonts::Role::Body.font(),
                self.muted(),
            );
        }
    }
    pub(super) fn symbol(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        camera: Camera,
        c: &Component,
        selected: bool,
        ghost: bool,
    ) {
        let sc = sheet::SheetColours::for_theme(self.colours().dark);
        let at = |p: Point| camera.screen(c.position.offset(p.rotate(-c.rotation)), rect);
        let color = if let Some(kind) = self.compare_tint.get(&c.id).copied() {
            self.compare_kind_color(kind)
        } else if selected {
            self.accent()
        } else if ghost {
            self.ghost_tint()
        } else {
            sc.body
        };
        let text_colour = if ghost { self.ghost_tint() } else { sc.text };
        let pin_fill = if ghost { self.ghost_tint() } else { sc.sheet };
        let pin_ring = if ghost { self.ghost_tint() } else { sc.pin };
        let stroke = Stroke::new(2.2, color);
        if let Some(library) = &c.library_symbol {
            for g in library
                .definition
                .graphics
                .iter()
                .filter(|g| (g.unit == 0 || g.unit == library.unit) && g.body_style <= 1)
            {
                self.paint_graphic(
                    painter,
                    rect,
                    camera,
                    &g.primitive,
                    (c.position, c.rotation),
                    color,
                );
            }
            for pin in library.definition.pins.iter().filter(|p| {
                (p.unit == 0 && library.unit == 1 || p.unit == library.unit) && p.body_style <= 1
            }) {
                if pin.visible {
                    let end = pin.stem_end();
                    painter.line_segment([at(pin.position), at(end)], stroke);
                    for (center, radius) in pin.decoration_bubbles() {
                        painter.circle_stroke(
                            at(center),
                            (radius * f64::from(camera.zoom)) as f32,
                            stroke,
                        );
                    }
                    for path in pin.decoration_paths() {
                        if path.len() >= 3 {
                            painter.add(egui::Shape::closed_line(
                                path.iter().map(|p| at(*p)).collect(),
                                stroke,
                            ));
                        } else if path.len() == 2 {
                            painter.line_segment([at(path[0]), at(path[1])], stroke);
                        }
                    }
                }
            }
        } else {
            match c.kind.as_str() {
                "capacitor" => {
                    for x in [-0.7, 0.7] {
                        painter.line_segment(
                            [at(Point::new(x, -2.0)), at(Point::new(x, 2.0))],
                            stroke,
                        );
                    }
                    for (a, b) in [(-5.0, -0.7), (0.7, 5.0)] {
                        painter
                            .line_segment([at(Point::new(a, 0.0)), at(Point::new(b, 0.0))], stroke);
                    }
                }
                "led" => {
                    painter.add(egui::Shape::closed_line(
                        vec![
                            at(Point::new(-2.0, -2.0)),
                            at(Point::new(-2.0, 2.0)),
                            at(Point::new(2.0, 0.0)),
                        ],
                        stroke,
                    ));
                    painter.line_segment(
                        [at(Point::new(2.0, -2.0)), at(Point::new(2.0, 2.0))],
                        stroke,
                    );
                    for (a, b) in [(-5.0, -2.0), (2.0, 5.0)] {
                        painter
                            .line_segment([at(Point::new(a, 0.0)), at(Point::new(b, 0.0))], stroke);
                    }
                    // Two emission arrows leaving the diode, each with a head.
                    let arrow = Stroke::new(1.6, color);
                    for x in [0.0, 1.8] {
                        let (tail, tip) = (Point::new(x, -2.4), Point::new(x + 1.4, -3.9));
                        painter.line_segment([at(tail), at(tip)], arrow);
                        for head in [
                            Point::new(tip.x - 0.9, tip.y),
                            Point::new(tip.x, tip.y + 0.9),
                        ] {
                            painter.line_segment([at(tip), at(head)], arrow);
                        }
                    }
                }
                "test_point" => {
                    // A plain pad: a ring with a filled centre on a short lead.
                    let radius = (1.6 * f64::from(camera.zoom)) as f32;
                    painter.line_segment(
                        [at(Point::new(-5.0, 0.0)), at(Point::new(-1.6, 0.0))],
                        stroke,
                    );
                    painter.circle_stroke(at(Point::new(0.0, 0.0)), radius, stroke);
                    painter.circle_filled(at(Point::new(0.0, 0.0)), radius * 0.45, color);
                }
                "connector" => {
                    painter.add(egui::Shape::closed_line(
                        vec![
                            at(Point::new(-3.5, -2.5)),
                            at(Point::new(3.5, -2.5)),
                            at(Point::new(3.5, 2.5)),
                            at(Point::new(-3.5, 2.5)),
                        ],
                        stroke,
                    ));
                    for (a, b) in [(-5.0, -3.5), (3.5, 5.0)] {
                        painter
                            .line_segment([at(Point::new(a, 0.0)), at(Point::new(b, 0.0))], stroke);
                    }
                    for edge in [-3.5, 3.5] {
                        painter.circle_filled(at(Point::new(edge, 0.0)), 4.0, color);
                    }
                }
                _ => {
                    painter.add(egui::Shape::closed_line(
                        vec![
                            at(Point::new(-3.0, -1.0)),
                            at(Point::new(3.0, -1.0)),
                            at(Point::new(3.0, 1.0)),
                            at(Point::new(-3.0, 1.0)),
                        ],
                        stroke,
                    ));
                    for (a, b) in [(-5.0, -3.0), (3.0, 5.0)] {
                        painter
                            .line_segment([at(Point::new(a, 0.0)), at(Point::new(b, 0.0))], stroke);
                    }
                }
            }
        }
        for pin in &c.pins {
            let position = at(pin.offset);
            painter.circle_filled(position, PIN_RADIUS, pin_fill);
            painter.circle_stroke(position, PIN_RADIUS, Stroke::new(1.6, pin_ring));
        }
        for label in symbol_labels(c, camera, rect, &self.project) {
            // A ghost shows no value: it is not placed yet.
            if ghost && label.role == TextRole::Value {
                continue;
            }
            painter.text(
                label.at,
                label.anchor,
                label.text,
                role_font(label.role, camera.zoom),
                match label.ink {
                    LabelInk::Text => text_colour,
                    LabelInk::Muted => sc.muted,
                    LabelInk::Pin => pin_ring,
                },
            );
        }
        if selected && !ghost {
            let outlined = symbol_outline(c, camera, rect, &self.project, painter.ctx());
            let outline = outlined.1;
            #[cfg(test)]
            LAST_OUTLINE.with(|cell| cell.set(Some((outline, outlined.0))));
            sheet::paint_selection(painter, outline, &sc);
        }
    }
    pub(crate) fn paint_board(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        camera: Camera,
        p: &Project,
    ) {
        let art = self.art();
        let sub_on = |layer: pcbcraft_doc::Layer, sub: crate::layer_visibility::SubLayer| {
            self.board_sub_effective_on_layer(layer, sub)
        };
        if self.board_edge_shown() {
            self.paint_board_body(painter, rect, camera, p);
        }
        underlay::paint(painter, rect, camera, p, "pcb");
        for fid in p
            .board
            .fiducials
            .iter()
            .filter(|f| self.layer_group_shown(f.layer))
        {
            let center = camera.screen(fid.position, rect);
            let radius = ((fid.diameter / 2.0) as f32 * camera.zoom).max(1.5);
            let color = if fid.layer == Layer::Front {
                self.colours().canvas.front
            } else {
                self.colours().canvas.back
            };
            painter.circle_filled(center, radius, color);
            painter.circle_stroke(center, radius, Stroke::new(1.0, self.ink()));
        }
        for h in p.board.holes.iter().filter(|_| self.drills_shown()) {
            let radius = ((h.diameter / 2.0) as f32 * camera.zoom).max(1.5);
            if h.is_slot() {
                // A slot is a capsule: a line of the drill width between its
                // two centres, capped with half circles at each end.
                let a = camera.screen(h.start(), rect);
                let b = camera.screen(h.finish(), rect);
                let dir = (b - a).normalized();
                let side = egui::vec2(-dir.y, dir.x) * radius;
                let (a2, b2) = (a + dir * radius, b - dir * radius);
                painter.line_segment([a, b], Stroke::new(radius * 2.0, self.surface()));
                painter.circle_filled(a, radius, self.surface());
                painter.circle_filled(b, radius, self.surface());
                let ink = Stroke::new(1.0, self.ink());
                painter.line_segment([a2 + side, b2 + side], ink);
                painter.line_segment([a2 - side, b2 - side], ink);
                painter.circle_stroke(a, radius, ink);
                painter.circle_stroke(b, radius, ink);
            } else {
                let center = camera.screen(h.position, rect);
                painter.circle_filled(center, radius, art.bg);
                painter.circle_stroke(center, radius, Stroke::new(1.5, art.edge));
                self.paint_keepout_ring(painter, center, radius);
            }
        }
        if self.board_edge_shown() {
            self.paint_datums(painter, rect, camera, p);
        }
        for c in p
            .board
            .cutouts
            .iter()
            .filter(|_| self.layer_shown("Cutouts"))
        {
            let edge = Stroke::new(1.5, art.edge);
            if let Some((centre, radius)) = c.as_circle() {
                let center = camera.screen(centre, rect);
                let radius = radius as f32 * camera.zoom;
                painter.circle_filled(center, radius, art.bg);
                painter.circle_stroke(center, radius, edge);
                self.paint_keepout_ring(painter, center, radius);
            } else {
                let ring = c.ring(pcbcraft_doc::CUTOUT_CHORD_ERROR);
                let screen: Vec<egui::Pos2> =
                    ring.iter().map(|q| camera.screen(*q, rect)).collect();
                crate::shape_preview::fill_concave(painter, &ring, &screen, art.bg);
                painter.add(egui::Shape::closed_line(screen, edge));
            }
        }
        self.paint_ratsnest(painter, rect, camera, p);
        // Paint far to near as the viewer sees the stack; layers nearer than the
        // focused one are see-through and those behind it are dimmed.
        let stack = &self.stack;
        let copper_count = p.copper_layer_count();
        for z in stack.far_to_near(
            p.board
                .zones
                .iter()
                .filter(|z| sub_on(z.layer, crate::layer_visibility::SubLayer::Zones)),
            |z| z.layer,
        ) {
            let screen: Vec<egui::Pos2> = z
                .outline
                .iter()
                .map(|pt| camera.screen(*pt, rect))
                .collect();
            let zone_colour = self.copper_layer_base(z.layer);
            let rgb = [zone_colour.r(), zone_colour.g(), zone_colour.b()];
            let far = stack.copper_alpha(z.layer) * self.lit_alpha(z.layer);
            let fill = if self.selected == Some(z.id) {
                self.accent().linear_multiply(0.35)
            } else {
                Color32::from_rgb(rgb[0], rgb[1], rgb[2]).linear_multiply(0.07 * far)
            };
            if z.filled || self.selected == Some(z.id) {
                painter.add(egui::Shape::convex_polygon(
                    screen.clone(),
                    fill,
                    Stroke::NONE,
                ));
            }
            painter.add(egui::Shape::closed_line(
                screen.clone(),
                Stroke::new(
                    1.0,
                    Color32::from_rgb(rgb[0], rgb[1], rgb[2]).linear_multiply(far),
                ),
            ));
            for cut in &z.cutouts {
                let cut_screen: Vec<egui::Pos2> =
                    cut.iter().map(|pt| camera.screen(*pt, rect)).collect();
                painter.add(egui::Shape::convex_polygon(
                    cut_screen.clone(),
                    Color32::from_rgb(25, 58, 54),
                    Stroke::NONE,
                ));
                painter.add(egui::Shape::closed_line(
                    cut_screen,
                    Stroke::new(1.0, Color32::from_rgb(rgb[0], rgb[1], rgb[2])),
                ));
            }
        }
        // Copper is drawn a run at a time, not a record at a time. A bend is
        // two records sharing a point, and two flat-ended strokes meeting at
        // an angle leave a notch on the outside of the corner; handing the
        // run over as one path lets the tessellator miter the join. Records
        // are grouped by what has to match for one stroke to stand for all of
        // them: layer, net and width. The selected track keeps its own stroke
        // so the accent still picks out one piece.
        let ordered = stack.far_to_near(
            p.board
                .tracks
                .iter()
                .filter(|t| sub_on(t.layer, crate::layer_visibility::SubLayer::Tracks)),
            |t| t.layer,
        );
        let mut groups: Vec<CopperGroup> = Vec::new();
        for t in &ordered {
            if self.selected == Some(t.id) {
                continue;
            }
            let k = (t.layer, t.net, t.width.to_bits());
            match groups.last_mut() {
                Some((at, runs)) if *at == k => runs.push((t.start, t.end)),
                _ => groups.push((k, vec![(t.start, t.end)])),
            }
        }
        let mut net_cues: Vec<(Pos2, String, f32)> = Vec::new();
        let mut pad_labels: Vec<pad_info::PadLabel> = Vec::new();
        for ((layer, net, width), segs) in &groups {
            let colour = self
                .copper(Some(*net), self.copper_layer_base(*layer))
                .linear_multiply(stack.copper_alpha(*layer) * self.lit_alpha(*layer));
            let stroke = Stroke::new(
                (f64::from_bits(*width) as f32 * camera.zoom).max(1.0),
                colour,
            );
            let cue = crate::theme::colour_digit_cue(*net);
            let mut best_len = 0.0f64;
            let mut anchor_world: Option<Point> = None;
            for (start, end) in segs.iter().copied() {
                let dx = end.x - start.x;
                let dy = end.y - start.y;
                let len = dx.hypot(dy);
                if len > best_len {
                    best_len = len;
                    anchor_world =
                        Some(Point::new((start.x + end.x) * 0.5, (start.y + end.y) * 0.5));
                }
            }
            if let Some(world) = anchor_world {
                let alpha = f32::from(colour.a()) / 255.0;
                if alpha > 0.0 {
                    net_cues.push((camera.screen(world, rect), cue, alpha));
                }
            }
            for run in crate::track_runs::assemble(segs) {
                let points: Vec<Pos2> = run.iter().map(|q| camera.screen(*q, rect)).collect();
                if *layer == Layer::Front {
                    painter.add(egui::Shape::line(points, stroke));
                } else if p.is_bottom(*layer) {
                    for shape in egui::Shape::dashed_line(&points, stroke, 4.0, 3.0) {
                        painter.add(shape);
                    }
                } else {
                    for shape in egui::Shape::dashed_line(&points, stroke, 2.0, 5.0) {
                        painter.add(shape);
                    }
                }
            }
        }
        for t in &ordered {
            if self.selected != Some(t.id) {
                continue;
            }
            painter.line_segment(
                [camera.screen(t.start, rect), camera.screen(t.end, rect)],
                Stroke::new((t.width as f32 * camera.zoom).max(1.0), self.accent()),
            );
        }
        for v in p.board.vias.iter().filter(|v| self.via_shown(v)) {
            let at = camera.screen(v.position, rect);
            let radius = (v.diameter as f32 / 2.0 * camera.zoom).max(2.0);
            let through = (0..copper_count)
                .filter_map(|i| Layer::from_index(i).ok())
                .map(|l| stack.copper_alpha(l))
                .fold(0.0f32, f32::max);
            let base = if self.selected == Some(v.id) {
                self.accent()
            } else {
                self.copper(Some(v.net), self.colours().canvas.front)
                    .linear_multiply(through)
            };
            if via_on_layer(p, v, self.route_layer) {
                painter.circle_filled(at, radius, base);
            } else {
                // The via has no copper on the active layer: show a faint ring
                // so it is still found, without looking like copper here.
                painter.circle_stroke(at, radius, Stroke::new(1.0, base.linear_multiply(0.35)));
            }
            if v.drill > 0.0 && via_on_layer(p, v, self.route_layer) {
                painter.circle_filled(
                    at,
                    (v.drill as f32 / 2.0 * camera.zoom).max(1.0),
                    Color32::from_rgb(19, 28, 41),
                );
            }
        }
        for t in &p.board.netties {
            let half = t.diameter / 2.0;
            let axis = pcbcraft_geom::Point::new(half, 0.0).rotate(t.rotation);
            for sign in [1.0, -1.0] {
                let centre = t
                    .position
                    .offset(pcbcraft_geom::Point::new(axis.x * sign, axis.y * sign));
                painter.circle_stroke(
                    camera.screen(centre, rect),
                    (half as f32 * camera.zoom).max(2.0),
                    Stroke::new(
                        1.5,
                        if self.selected == Some(t.id) {
                            self.accent()
                        } else {
                            self.colours().canvas.net_tie
                        },
                    ),
                );
            }
        }
        let label_gap = edge_gap_px(camera.zoom);
        let mut footprint_screen_boxes: HashMap<Id, (Vec<Pos2>, Vec<Pos2>)> = HashMap::new();
        for f in p.board.footprints.iter().filter(|f| self.part_shown(f)) {
            if let Some(boxes) = Self::footprint_boxes(f, rect, camera) {
                footprint_screen_boxes.insert(f.id, boxes);
            }
        }
        let mut label_work: Vec<board_labels::PartLabelDraft> = Vec::new();
        for f in p
            .board
            .footprints
            .iter()
            .filter(|f| self.part_shown(f) && self.part_labels_shown(f))
        {
            let Some(c) = p.component(f.component) else {
                continue;
            };
            let boxes = footprint_screen_boxes.get(&f.id);
            let (ref_natural, val_natural) =
                board_part_label_anchors(f, p, boxes, camera, rect, label_gap);
            let own_body = boxes.map(courtyard_screen_bounds).unwrap_or(Rect::NOTHING);
            label_work.push(board_labels::PartLabelDraft {
                footprint_id: f.id,
                mount_side: self.mount_layer(f),
                reference: c.reference.clone(),
                value: c.value.clone(),
                ref_natural,
                val_natural,
                own_body,
            });
        }
        let footprint_pad_rects: Vec<(Id, Layer, Vec<board_labels::PadObstacle>)> = p
            .board
            .footprints
            .iter()
            .filter(|f| self.part_pads_shown(f))
            .map(|f| {
                (
                    f.id,
                    self.mount_layer(f),
                    footprint_pad_obstacles(f, camera, rect),
                )
            })
            .collect();
        let neighbour_bodies: Vec<board_labels::NeighbourBody> = p
            .board
            .footprints
            .iter()
            .filter(|f| self.part_shown(f))
            .filter_map(|f| {
                let boxes = footprint_screen_boxes.get(&f.id)?;
                let courtyard = courtyard_screen_bounds(boxes);
                Some(board_labels::NeighbourBody {
                    footprint_id: f.id,
                    mount_side: self.mount_layer(f),
                    rect: courtyard,
                })
            })
            .collect();
        let near_view = if self.pcb.mirror {
            pcbcraft_doc::Layer::Back
        } else {
            pcbcraft_doc::Layer::Front
        };
        let near_mount = crate::stack_view::mount_copper(copper_count, near_view);
        label_work.sort_by(|a, b| {
            let rank = |side: Layer| usize::from(side != near_mount);
            rank(a.mount_side)
                .cmp(&rank(b.mount_side))
                .then(a.footprint_id.cmp(&b.footprint_id))
        });
        let zoom = camera.zoom;
        let mut measure = |text: &str, slot: board_labels::LabelSlot, role: TextRole| {
            let galley = painter.layout_no_wrap(
                text.to_owned(),
                role_font(role, zoom),
                Color32::PLACEHOLDER,
            );
            slot.align
                .anchor_size(slot.at, galley.size())
                .expand(board_labels::LABEL_CLEARANCE_PAD_PX)
        };
        let label_plans = board_labels::layout_part_labels(
            &label_work,
            &footprint_pad_rects,
            &neighbour_bodies,
            &mut measure,
        );
        let label_plan: std::collections::HashMap<Id, board_labels::PartLabelPlan> = label_work
            .into_iter()
            .zip(label_plans)
            .map(|(draft, plan)| (draft.footprint_id, plan))
            .collect();
        for f in stack.far_to_near(
            p.board.footprints.iter().filter(|f| self.part_shown(f)),
            |f| crate::stack_view::mount_copper(copper_count, f.board_side()),
        ) {
            let lit = self.lit_alpha(self.mount_layer(f));
            let on_bottom = f.board_side() != Layer::Front;
            let mount = crate::stack_view::mount_copper(copper_count, f.board_side());
            let pad_alpha = stack.copper_alpha(mount);
            let silk_fade = stack.silk_alpha(on_bottom) * self.silk_view_alpha(on_bottom);
            let color = if let Some(kind) = self.compare_tint.get(&f.id).copied() {
                self.compare_kind_color(kind)
            } else if let Some(kind) = self.compare_tint.get(&f.component).copied() {
                self.compare_kind_color(kind)
            } else {
                art.silk.linear_multiply(silk_fade * lit)
            };
            let boxes = Self::footprint_boxes(f, rect, camera);
            if let Some(library) = p
                .component(f.component)
                .and_then(|c| c.library_footprint.as_ref())
            {
                for g in library
                    .definition
                    .graphics
                    .iter()
                    .filter(|_| self.part_artwork_shown(f))
                {
                    if matches!(g,pcbcraft_library::Graphic::Text {text,..} if text=="REF**" || text=="%R" || text=="${REFERENCE}" || text=="${VALUE}" || text==&library.definition.name)
                    {
                        continue;
                    }
                    let flipped;
                    let g = if on_bottom {
                        flipped = board_side::mirrored_graphic(g);
                        &flipped
                    } else {
                        g
                    };
                    self.paint_graphic(painter, rect, camera, g, (f.position, f.rotation), color);
                }
            } else if let Some((silk, _)) = boxes.as_ref().filter(|_| self.part_artwork_shown(f)) {
                painter.add(egui::Shape::closed_line(
                    silk.clone(),
                    Stroke::new(1.5, color),
                ));
            }
            if let Some((_, courtyard)) = boxes.as_ref().filter(|_| self.part_artwork_shown(f)) {
                layout_art::dashed_closed(
                    painter,
                    courtyard,
                    Stroke::new(1.0, art.courtyard.gamma_multiply(0.6 * lit)),
                );
            }
            for pad in f.pads.iter().filter(|_| self.part_pads_shown(f)) {
                {
                    let mechanical = is_mechanical_pad(pad);
                    let outline: Vec<Pos2> = pad
                        .outline_points()
                        .into_iter()
                        .map(|p| camera.screen(f.place(p), rect))
                        .collect();
                    if !mechanical {
                        painter.add(pad_shape(
                            outline.clone(),
                            pad.outline_is_convex(),
                            self.copper(pad.net, self.copper_layer_base(mount))
                                .linear_multiply(pad_alpha * lit),
                        ));
                    }
                    let hole_outline: Vec<Pos2> = pad
                        .drill_outline_points()
                        .into_iter()
                        .map(|p| camera.screen(f.place(p), rect))
                        .collect();
                    if !hole_outline.is_empty() {
                        painter.add(egui::Shape::convex_polygon(
                            hole_outline.clone(),
                            art.bg,
                            if mechanical {
                                Stroke::new(1.0, color)
                            } else {
                                Stroke::NONE
                            },
                        ));
                    }
                    if self.preferences.pad_labels != PadLabels::Off && !pad.number.is_empty() {
                        // A drilled pad carries its label over the hole.
                        let drilled = !hole_outline.is_empty();
                        let room = if drilled { &hole_outline } else { &outline };
                        let circular = if drilled {
                            pad.drill_capsule()
                                .is_some_and(|c| c.start.distance(c.end) < 0.01)
                        } else if let Some(g) = &pad.geometry {
                            matches!(g.shape_kind(), pcbcraft_library::PadShape::Circle)
                        } else {
                            true
                        };
                        let info = pad_info::pin_info(p, f.component, &pad.number, pad.net);
                        if let Some(room) = pad_info::PadBox::of(room, circular) {
                            pad_labels.push(pad_info::PadLabel {
                                room,
                                parts: self.pad_label_parts(&info),
                                color: if drilled { art.silk } else { art.on_copper },
                                near: (f.board_side() == Layer::Front) != camera.mirror,
                            });
                        }
                    }
                }
            }
            if self.part_labels_shown(f)
                && let Some(c) = p.component(f.component)
                && let Some(plan) = label_plan.get(&f.id)
            {
                if let Some(reference) = plan.reference {
                    painter.text(
                        reference.at,
                        reference.align,
                        &c.reference,
                        role_font(TextRole::BoardReference, camera.zoom),
                        art.text.linear_multiply(silk_fade * lit),
                    );
                }
                if let Some(value) = plan.value {
                    painter.text(
                        value.at,
                        value.align,
                        &c.value,
                        role_font(TextRole::BoardValue, camera.zoom),
                        art.muted.linear_multiply(silk_fade * lit),
                    );
                }
            }
            if self.selected == Some(f.id)
                && let Some((_, courtyard)) = &boxes
            {
                self.paint_selection_box(painter, courtyard);
            }
        }
        if let Some(selected_id) = self.selected
            && let Some(f) = p
                .board
                .footprints
                .iter()
                .find(|footprint| footprint.id == selected_id)
            && self.part_shown(f)
            && self.part_labels_shown(f)
            && let Some(c) = p.component(f.component)
            && let Some(plan) = label_plan.get(&f.id)
            && plan.reference.is_none()
        {
            let on_bottom = f.board_side() != Layer::Front;
            let silk_fade = stack.silk_alpha(on_bottom) * self.silk_view_alpha(on_bottom);
            let lit = self.lit_alpha(self.mount_layer(f));
            let boxes = Self::footprint_boxes(f, rect, camera);
            let (ref_natural, _) =
                board_part_label_anchors(f, p, boxes.as_ref(), camera, rect, label_gap);
            painter.text(
                ref_natural,
                Align2::CENTER_BOTTOM,
                &c.reference,
                role_font(TextRole::BoardReference, camera.zoom),
                art.text.linear_multiply(silk_fade * lit),
            );
        }
        pad_info::paint_pad_labels(painter, pad_labels, camera.zoom);
        for t in p.board.texts.iter().filter(|t| {
            sub_on(t.layer, crate::layer_visibility::SubLayer::Text)
                && sub_on(t.layer, crate::layer_visibility::SubLayer::Silk)
        }) {
            let at = camera.screen(t.position, rect);
            let color = if t.layer == pcbcraft_doc::Layer::Front {
                self.ink()
            } else {
                self.ink().gamma_multiply(0.75)
            }
            .linear_multiply(self.silk_view_alpha(t.layer != pcbcraft_doc::Layer::Front));
            board_art::paint_turned_text(
                painter,
                at,
                Align2::LEFT_BOTTOM,
                &t.text,
                crate::fonts::scaled(false, (t.size as f32 * camera.zoom).max(1.0)),
                color,
                -t.rotation,
            );
        }
        self.draw_user_layers(painter, rect, camera, p);
        self.paint_board_graphics(painter, rect, camera, p);
        self.paint_rule_areas(painter, rect, camera, p);
        for (at, cue, alpha) in net_cues {
            if alpha <= 0.0 {
                continue;
            }
            let font = crate::fonts::Role::Caption.font();
            let ink = self.muted().linear_multiply(alpha);
            let galley = painter.layout_no_wrap(cue, font, ink);
            let pad = 2.0;
            let bg =
                egui::Rect::from_center_size(at, galley.size() + egui::vec2(pad * 2.0, pad * 2.0));
            painter.rect_filled(bg, 2.0, self.surface().linear_multiply(alpha));
            painter.galley(
                egui::Align2::CENTER_CENTER
                    .anchor_size(at, galley.size())
                    .min,
                galley,
                ink,
            );
        }
        if self.board_edge_shown() {
            self.paint_board_dimensions(painter, rect, camera, p);
        }
        self.paint_axis_glyph(painter, rect, camera);
        self.paint_rulers(painter, rect, camera);
        self.paint_keyboard_cursor(painter, rect, camera);
    }
}

/// Filled pad copper. Convex outlines use egui's convex fill; custom polygon
/// pads may be concave, so they are ear-clip triangulated into a mesh.
fn pad_shape(mut outline: Vec<Pos2>, convex: bool, color: Color32) -> egui::Shape {
    if !convex {
        if outline.len() > 1 && outline.first() == outline.last() {
            outline.pop();
        }
        let points: Vec<Point> = outline
            .iter()
            .map(|p| Point::new(p.x as f64, p.y as f64))
            .collect();
        let triangles = pcbcraft_geom::triangulate(&points);
        if !triangles.is_empty() {
            let mut mesh = egui::Mesh::default();
            for p in &outline {
                mesh.colored_vertex(*p, color);
            }
            for [a, b, c] in triangles {
                mesh.add_triangle(a as u32, b as u32, c as u32);
            }
            return egui::Shape::mesh(mesh);
        }
    }
    egui::Shape::convex_polygon(outline, color, Stroke::NONE)
}

/// Whether a via has copper on the layer being worked on. `active` is a real
/// index into the stackup, as `App::route_layer` always is.
pub(crate) fn via_on_layer(
    p: &pcbcraft_doc::Project,
    v: &pcbcraft_doc::Via,
    active: pcbcraft_doc::Layer,
) -> bool {
    let index = active.index();
    let (a, b) = p.via_span(v);
    (a.index()..=b.index()).contains(&index)
}

#[cfg(test)]
mod library_render_tests {
    use super::*;
    #[test]
    fn bounds_filter_precedes_center_distance_for_large_symbol() -> Result<(), String> {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = App::create(shared, Preferences::default(), None, None);
        let mut large =
            pcbcraft_doc::component_template("resistor", 1, "R1".into(), Point::default())
                .ok_or("missing template")?;
        large.pins[1].offset = Point::new(10.0, 0.0);
        let nearby =
            pcbcraft_doc::component_template("resistor", 2, "R2".into(), Point::new(9.0, 4.0))
                .ok_or("missing template")?;
        app.project.components = vec![large, nearby];
        app.tab = Tab::Schematic;
        assert_eq!(app.pick_object(Point::new(9.0, 0.0), 10.0), Some(1));
        Ok(())
    }
    #[test]
    fn library_text_angle_and_filled_graphic_reach_painter() {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let app = App::create(shared, Preferences::default(), None, None);
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |root_ui| {
            egui::CentralPanel::default().show(root_ui, |ui| {
                let rect = Rect::from_min_max(Pos2::ZERO, Pos2::new(500.0, 500.0));
                let camera = Camera {
                    mirror: false,
                    turns: 0,
                    up: false,
                    center: Point::default(),
                    zoom: 10.0,
                };
                let text = pcbcraft_library::Graphic::Text {
                    position: Point::default(),
                    angle: 30.0,
                    text: "rotated".into(),
                    size: Point::new(1.0, 1.0),
                    layer: String::new(),
                };
                app.paint_graphic(
                    ui.painter(),
                    rect,
                    camera,
                    &text,
                    (Point::default(), 45.0),
                    Color32::WHITE,
                );
                let body = pcbcraft_library::Graphic::Rectangle {
                    start: Point::new(-1.0, -1.0),
                    end: Point::new(1.0, 1.0),
                    width: 0.2,
                    fill: "solid".into(),
                    layer: String::new(),
                };
                app.paint_graphic(
                    ui.painter(),
                    rect,
                    camera,
                    &body,
                    (Point::default(), 0.0),
                    Color32::WHITE,
                );
            });
        });
        output.textures_delta.clear();
        assert!(output.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if (t.angle-(-75.0_f32).to_radians()).abs()<1e-5)));
        assert!(
            output
                .shapes
                .iter()
                .any(|s| matches!(&s.shape,egui::Shape::Path(p) if p.fill==Color32::WHITE))
        );
    }
    #[test]
    fn every_pad_number_on_a_2x20_header_is_drawn_at_its_own_pad() -> Result<(), String> {
        // A drilled pad puts its number beside itself, clear of the hole. The
        // reach used to be measured from the part origin, so on a 48mm header
        // the labels marched off to the right and the last ones left the
        // board. Each label belongs within a pad width of its own pad.
        let mut project = pcbcraft_doc::Project::default();
        project.components.push(pcbcraft_doc::Component {
            sourcing: Default::default(),
            sheet: 0,
            instance: None,
            prototype: None,
            id: 1,
            reference: "J1".into(),
            value: "2x20".into(),
            kind: "connector".into(),
            position: Point::default(),
            rotation: 0.0,
            pins: vec![],
            units: vec![],
            library_symbol: None,
            library_footprint: None,
            fields: vec![],
            compliance: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
            part: None,
        });
        let pitch = 2.54;
        let span = pitch * 19.0;
        let mut pads = vec![];
        for column in 0..20 {
            for row in 0..2 {
                let at = Point::new(
                    -span / 2.0 + column as f64 * pitch,
                    if row == 0 { -pitch / 2.0 } else { pitch / 2.0 },
                );
                pads.push(pcbcraft_doc::Pad {
                    number: (column * 2 + row + 1).to_string(),
                    offset: at,
                    diameter: 1.7,
                    net: None,
                    castellated: None,
                    geometry: Some(pcbcraft_library::FootprintPad {
                        number: (column * 2 + row + 1).to_string(),
                        pad_type: "thru_hole".into(),
                        shape: "circle".into(),
                        position: at,
                        size: Point::new(1.7, 1.7),
                        layers: vec!["*.Cu".into(), "*.Mask".into()],
                        drill: Some(pcbcraft_library::Drill {
                            size: Point::new(1.0, 1.0),
                            offset: Point::default(),
                        }),
                        ..pcbcraft_library::FootprintPad::default()
                    }),
                });
            }
        }
        project.board.footprints.push(pcbcraft_doc::Footprint {
            preserved: pcbcraft_doc::PreservedSource::default(),
            id: 2,
            component: 1,
            position: Point::default(),
            rotation: 0.0,
            locked: None,
            side: None,
            pads,
        });
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let app = App::create(shared, Preferences::default(), None, None);
        let camera = Camera {
            mirror: false,
            turns: 0,
            up: false,
            center: Point::default(),
            zoom: 12.0,
        };
        let rect = Rect::from_min_max(Pos2::ZERO, Pos2::new(900.0, 900.0));
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |root_ui| {
            egui::CentralPanel::default().show(root_ui, |ui| {
                app.paint_board(ui.painter(), rect, camera, &project);
            });
        });
        output.textures_delta.clear();
        let drawn: Vec<(String, Pos2)> = output
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) => Some((t.galley.text().to_owned(), t.pos)),
                _ => None,
            })
            .collect();
        let footprint = project.board.footprints.first().ok_or("no footprint")?;
        // A pad is 1.7mm across at zoom 12, so 21 screen pixels. The label is
        // placed beside the pad, so two pad widths is generous and still far
        // short of the 48mm part.
        let slack = 1.7 * 2.0 * camera.zoom + 8.0;
        let mut checked = 0;
        for pad in &footprint.pads {
            let want = camera.screen(footprint.pad_world_position(pad), rect);
            let found = drawn
                .iter()
                .find(|(text, _)| *text == pad.number)
                .ok_or_else(|| format!("pad {} has no label drawn", pad.number))?;
            let drift = (found.1.x - want.x).abs();
            assert!(
                drift <= slack,
                "label for pad {} is {drift:.1} pixels from its pad, slack is {slack:.1}",
                pad.number
            );
            checked += 1;
        }
        assert_eq!(checked, 40, "every pad of the 2x20 was measured");
        Ok(())
    }

    #[test]
    fn pad_display_mode_switches_between_number_net_and_nothing() -> Result<(), String> {
        let mut project = pcbcraft_doc::Project::default();
        project.nets.push(pcbcraft_doc::Net {
            id: 3,
            name: "SPOT".into(),
            ..Default::default()
        });
        project.components.push(pcbcraft_doc::Component {
            sourcing: Default::default(),
            sheet: 0,
            instance: None,
            prototype: None,
            id: 1,
            reference: "ZZ8".into(),
            value: "9".into(),
            kind: "resistor".into(),
            position: Point::new(5.0, 5.0),
            rotation: 0.0,
            pins: vec![],
            units: vec![],
            library_symbol: None,
            library_footprint: None,
            fields: vec![],
            compliance: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
            part: None,
        });
        project.board.footprints.push(pcbcraft_doc::Footprint {
            preserved: pcbcraft_doc::PreservedSource::default(),
            id: 2,
            component: 1,
            position: Point::new(5.0, 5.0),
            rotation: 0.0,
            locked: None,
            side: None,
            pads: vec![pcbcraft_doc::Pad {
                number: "7".into(),
                offset: Point::new(1.0, 0.0),
                diameter: 1.5,
                net: Some(3),
                castellated: None,
                geometry: None,
            }],
        });
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = App::create(shared, Preferences::default(), None, None);
        let labels = |app: &App| -> Vec<String> {
            let ctx = egui::Context::default();
            let mut output = ctx.run_ui(egui::RawInput::default(), |root_ui| {
                egui::CentralPanel::default().show(root_ui, |ui| {
                    app.paint_board(
                        ui.painter(),
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(500.0, 500.0)),
                        Camera {
                            mirror: false,
                            turns: 0,
                            up: false,
                            center: Point::default(),
                            zoom: 20.0,
                        },
                        &project,
                    );
                });
            });
            output.textures_delta.clear();
            output
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Text(t) => Some(t.galley.text().to_owned()),
                    _ => None,
                })
                .collect()
        };
        assert_eq!(
            app.preferences.pad_labels,
            PadLabels::Number,
            "pad numbers are the default display mode"
        );
        let numbers = labels(&app);
        assert!(
            numbers.iter().any(|t| t == "7"),
            "pad numbers show in number mode: {numbers:?}"
        );
        assert!(
            numbers.iter().any(|t| t == "SPOT"),
            "a pad with room in number mode also names its net: {numbers:?}"
        );
        app.preferences.pad_labels = PadLabels::Net;
        let nets = labels(&app);
        assert!(
            nets.iter().any(|t| t == "SPOT"),
            "net mode names the net sitting on the pad: {nets:?}"
        );
        assert!(!nets.iter().any(|t| t == "7"), "pad numbers step aside");
        app.preferences.pad_labels = PadLabels::Off;
        let bare = labels(&app);
        assert!(!bare.iter().any(|t| t == "7"), "off hides pad labels");
        assert!(
            bare.iter().any(|t| t == "ZZ8"),
            "the reference label stays in every mode"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scroll_band_only_bites_near_an_edge() {
        let rect = Rect::from_min_size(Pos2::new(100.0, 50.0), Vec2::new(800.0, 600.0));
        assert_eq!(
            edge_push(rect, rect.center()),
            Vec2::ZERO,
            "the middle of the canvas does not scroll"
        );
        let inside = edge_push(
            rect,
            Pos2::new(rect.right() - EDGE_BAND - 1.0, rect.center().y),
        );
        assert_eq!(inside, Vec2::ZERO, "just inside the band is still still");

        // Depth into the band sets the speed, so a small overshoot creeps.
        let little = edge_push(
            rect,
            Pos2::new(rect.right() - EDGE_BAND * 0.75, rect.center().y),
        );
        let lots = edge_push(
            rect,
            Pos2::new(rect.right() - EDGE_BAND * 0.25, rect.center().y),
        );
        assert!(
            little.x > 0.0 && lots.x > little.x,
            "deeper pushes harder: {little:?} then {lots:?}"
        );
        assert!(
            (edge_push(rect, Pos2::new(rect.right() + 200.0, rect.center().y)).x - 1.0).abs()
                < 1e-6,
            "dragged off the panel is a full push, not a stop"
        );
        // Opposite edges push opposite ways, and corners push both axes.
        assert!(edge_push(rect, Pos2::new(rect.left(), rect.center().y)).x < 0.0);
        assert!(edge_push(rect, Pos2::new(rect.center().x, rect.top())).y < 0.0);
        let corner = edge_push(rect, rect.min);
        assert!(corner.x < 0.0 && corner.y < 0.0, "a corner takes both");
    }

    #[test]
    fn a_drag_held_at_the_edge_scrolls_the_view_and_stops_at_the_board() {
        let mut app = App::create(
            pcbcraft_mcp::shared(pcbcraft_engine::Session::default()),
            Preferences::default(),
            None,
            None,
        );
        app.refresh();
        app.tool_call("sample_design", serde_json::json!({}));
        app.tab = Tab::Pcb;
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0));
        let (lo, hi) = view_bounds(&app.sheet_view(), true, 0);
        let mut camera = fit_camera(lo, hi, (rect.width(), rect.height()));
        camera.center = Point::new((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0);

        let start = camera.center;
        let at = Pos2::new(rect.right() - 2.0, rect.center().y);
        assert!(
            app.edge_scroll(&mut camera, rect, at, 1.0 / 60.0),
            "a drag at the edge moves the view"
        );
        assert!(
            camera.center.x > start.x,
            "the view follows the pointer outward: {start:?} then {:?}",
            camera.center
        );
        assert!(
            !app.edge_scroll(&mut camera, rect, rect.center(), 1.0 / 60.0),
            "back inside the canvas it stops"
        );

        // Held against the edge it keeps going, then stops at the drawn edge
        // rather than running away.
        for _ in 0..600 {
            app.edge_scroll(&mut camera, rect, at, 1.0 / 60.0);
        }
        assert!(
            camera.center.x <= hi.x.max(lo.x) + 1e-6,
            "the centre stays inside what is drawn: {:?} against {hi:?}",
            camera.center
        );
    }

    #[test]
    fn a_fresh_view_frames_the_whole_board_instead_of_a_corner_of_it() -> Result<(), String> {
        let mut s = pcbcraft_engine::Session::default();
        let bounds = view_bounds(&s.project, true, 0);
        let camera = fit_camera(bounds.0, bounds.1, (1200.0, 700.0));
        assert!(
            camera.zoom > 1.0,
            "a default board fills the panel, not 60 px of it"
        );
        assert_eq!(camera.center, Point::new(30.0, 20.0), "the board centres");
        s.execute(
            "board.set_outline",
            serde_json::json!({"points":[{"x":0.0,"y":0.0},{"x":300.0,"y":0.0},{"x":300.0,"y":200.0},{"x":0.0,"y":200.0}]}),
            None,
        )
        .map_err(|e| e.to_string())?;
        let (lo, hi) = view_bounds(&s.project, true, 0);
        assert!(hi.x > 290.0, "the outline drives the frame");
        let camera = fit_camera(lo, hi, (1200.0, 700.0));
        assert!(camera.zoom < 6.0, "a big board zooms out to fit");
        assert!(camera.zoom >= 0.02, "zoom stays bounded");
        let mut empty = pcbcraft_engine::Session::default();
        let (lo, hi) = view_bounds(&empty.project, false, 0);
        assert!(hi.x > lo.x, "an empty sheet still has a frame");
        empty
            .execute(
                "component.add",
                serde_json::json!({"kind":"resistor","position":{"x":120.0,"y":60.0}}),
                None,
            )
            .map_err(|e| e.to_string())?;
        let (_lo, hi) = view_bounds(&empty.project, false, 0);
        assert!(hi.x > 110.0, "the schematic frame follows the drawn parts");
        Ok(())
    }

    #[test]
    fn the_net_spotlight_lights_one_net_and_fades_the_rest() {
        let copper = Color32::from_rgb(245, 141, 121);
        let hot = Color32::from_rgb(255, 200, 0);
        assert_eq!(
            spotlight(None, Some(4), copper, hot),
            copper,
            "with no spotlight every net keeps its own colour"
        );
        assert_eq!(
            spotlight(Some(4), Some(4), copper, hot),
            hot,
            "the lit net glows in the accent colour"
        );
        let faded = spotlight(Some(4), Some(9), copper, hot);
        assert_ne!(faded, copper);
        assert!(
            faded.gamma_multiply(4.0) != copper,
            "other copper is dimmed, not recoloured"
        );
        assert_eq!(
            spotlight(Some(4), None, copper, hot),
            copper.gamma_multiply(0.25),
            "copper without a net fades while a net is lit"
        );
    }
}

/// Shortest distance from a point to a straight segment, in millimetres.
pub(crate) fn segment_distance(point: Point, from: Point, to: Point) -> f64 {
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

/// True for a bare drilled hole inside a footprint: no copper, no net.
pub(crate) fn is_mechanical_pad(pad: &pcbcraft_doc::Pad) -> bool {
    pad.geometry
        .as_ref()
        .is_some_and(|g| g.pad_type == "unplated")
}
