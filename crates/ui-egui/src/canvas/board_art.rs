//! Free board graphics (imported drawings and traced pictures) on the board
//! canvas, coloured by the fabrication sublayer they belong to.
use super::*;
use egui::{Align2, Color32, epaint::TextShape};

impl App {
    pub(super) fn paint_board_graphics(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        camera: Camera,
        p: &Project,
    ) {
        for g in p
            .graphics
            .iter()
            .filter(|g| g.layer == "board" && self.graphic_shown(g))
        {
            let color = match g.sublayer.as_str() {
                "F.SilkS" => Color32::from_rgb(240, 236, 200),
                "B.SilkS" => Color32::from_rgb(150, 190, 240),
                "F.Mask" => Color32::from_rgb(120, 200, 140),
                "B.Mask" => Color32::from_rgb(90, 150, 120),
                _ => self.accent(),
            };
            let color = if g.sublayer.ends_with("SilkS") || g.sublayer.is_empty() {
                color.linear_multiply(self.silk_view_alpha(self.graphic_layer(g) != Layer::Front))
            } else {
                color
            };
            if let Some(outline) = g.outline() {
                let points: Vec<egui::Pos2> =
                    outline.iter().map(|pt| camera.screen(*pt, rect)).collect();
                let stroke = Stroke::new((g.width as f32 * camera.zoom).clamp(1.0, 6.0), color);
                if g.shape == "line" {
                    painter.add(egui::Shape::line(points, stroke));
                } else {
                    painter.add(egui::Shape::closed_line(points, stroke));
                }
            } else if let Some(anchor) = g.points.first() {
                // World +y points up here, so an anticlockwise world turn is a
                // negative screen angle.
                paint_turned_text(
                    painter,
                    camera.screen(*anchor, rect),
                    Align2::LEFT_TOP,
                    &g.text,
                    text_style::font_mm(g.width as f32, camera.zoom, false),
                    color,
                    -g.rotation,
                );
            }
        }
    }
}

/// Paint `text` with its `align` corner at `at`, turned about that corner.
///
/// # Rules
/// - `clockwise` is in degrees as seen on screen. The board view has world +y
///   up, so it passes the negated rotation; the sheet has +y down and passes
///   the rotation as it is. Both then turn the way `Point::rotate` turns shapes.
pub(super) fn paint_turned_text(
    painter: &egui::Painter,
    at: egui::Pos2,
    align: Align2,
    text: &str,
    font: egui::FontId,
    color: Color32,
    clockwise: f64,
) {
    if clockwise.abs() <= 1e-9 {
        painter.text(at, align, text, font, color);
        return;
    }
    let galley = painter.layout_no_wrap(text.to_owned(), font, color);
    let top_left = align.anchor_size(at, galley.size()).min;
    painter.add(
        TextShape::new(top_left, galley, color)
            .with_angle_and_anchor(clockwise.to_radians() as f32, align),
    );
}
