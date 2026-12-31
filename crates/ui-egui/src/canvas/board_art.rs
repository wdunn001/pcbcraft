//! Free board graphics (imported drawings and traced pictures) on the board
//! canvas, coloured by the fabrication sublayer they belong to.
use super::*;
use egui::Color32;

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
                board_text::paint(
                    painter,
                    rect,
                    camera,
                    board_text::Placement {
                        anchor: *anchor,
                        angle: 0.0,
                        hold: board_text::Hold::TopLeft,
                        back: self.graphic_layer(g) != Layer::Front,
                    },
                    &g.text,
                    text_style::font_mm(g.width as f32, camera.zoom, false),
                    color,
                );
            }
        }
    }
}
