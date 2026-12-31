//! Text that is part of the board: silkscreen labels, drawn words and package text.
//!
//! Such text lies on a face of the board, so it turns with the view and reads mirrored when
//! its face is seen from behind. Part references, values and pad numbers are editor labels,
//! not ink on the board, and stay upright.
//!
//! # Rules
//! - The caller gives the anchor, the baseline direction and the face in board space. The
//!   screen frame comes from [`Camera::screen`] and [`Camera::turn`] alone.
//! - Text on the back face is mirrored inside the box it would fill on the front face.
//! - The fabrication export mirrors back silkscreen the same way.
//!
//! # Dependencies
//! - crates/ui-egui/src/lib.rs (`Camera`)
//! - crates/io/src/silk_font.rs (`back_text_strokes`)
//!
//! # Do not
//! - Paint board text with `Painter::text`: it ignores the view's turns and flip.
use super::*;
use egui::epaint::{Mesh, Shape, Tessellator, TextShape};
use egui::{Color32, FontId};

/// Which point of the text box sits on the anchor, as read on its own face.
#[derive(Clone, Copy)]
pub(super) enum Hold {
    /// The lower left of the first glyph.
    BottomLeft,
    /// The upper left of the first glyph.
    TopLeft,
    /// The middle of the box.
    Center,
}

/// Where a piece of board text lies.
#[derive(Clone, Copy)]
pub(super) struct Placement {
    /// Board position of the held point.
    pub anchor: Point,
    /// Baseline direction on the board, degrees counter clockwise seen from the top.
    pub angle: f64,
    pub hold: Hold,
    /// The text is on the back face.
    pub back: bool,
}

/// Paint `text` lying on the board as `at` says, seen through `camera`.
///
/// Returns the screen corners of the painted box, in order round it.
pub(super) fn paint(
    painter: &egui::Painter,
    rect: Rect,
    camera: Camera,
    at: Placement,
    text: &str,
    font: FontId,
    color: Color32,
) -> [Pos2; 4] {
    let galley = painter.layout_no_wrap(text.to_owned(), font, color);
    let size = galley.size();
    let (sine, cosine) = at.angle.to_radians().sin_cos();
    let unit = |x: f64, y: f64| {
        let (x, y) = camera.turn(x, y);
        Vec2::new(x as f32, y as f32)
    };
    // Where the baseline runs and which way is up, for the front face.
    let along = unit(cosine, sine);
    let up = unit(-sine, cosine);
    let (dx, dy) = match at.hold {
        Hold::BottomLeft => (0.5, 0.5),
        Hold::TopLeft => (0.5, -0.5),
        Hold::Center => (0.0, 0.0),
    };
    let center = camera.screen(at.anchor, rect) + along * (size.x * dx) + up * (size.y * dy);
    let (half_wide, half_high) = (along * (size.x / 2.0), up * (size.y / 2.0));
    let quad = [
        center - half_wide - half_high,
        center + half_wide - half_high,
        center + half_wide + half_high,
        center - half_wide + half_high,
    ];
    let right = if at.back { -along } else { along };
    let down = -up;
    let corner = center - right * (size.x / 2.0) - down * (size.y / 2.0);
    if right.x * down.y - right.y * down.x > 0.0 {
        let mut shape = TextShape::new(corner, galley, color);
        shape.angle = right.y.atan2(right.x);
        painter.add(shape);
        return quad;
    }
    // Seen from behind. A text shape cannot mirror, so map its triangles.
    let ctx = painter.ctx();
    let mut tessellator = Tessellator::new(
        ctx.pixels_per_point(),
        ctx.tessellation_options(|options| *options),
        ctx.fonts(|fonts| fonts.font_image_size()),
        Vec::new(),
    );
    let mut mesh = Mesh::default();
    tessellator.tessellate_shape(
        Shape::Text(TextShape::new(Pos2::ZERO, galley, color)),
        &mut mesh,
    );
    for vertex in &mut mesh.vertices {
        vertex.pos = corner + right * vertex.pos.x + down * vertex.pos.y;
    }
    painter.add(Shape::mesh(mesh));
    quad
}

impl App {
    /// The board's own text labels.
    pub(super) fn paint_board_texts(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        camera: Camera,
        p: &Project,
    ) {
        use crate::layer_visibility::SubLayer;
        let mut boxes = std::collections::BTreeMap::new();
        for t in p.board.texts.iter().filter(|t| {
            self.board_sub_effective_on_layer(t.layer, SubLayer::Text)
                && self.board_sub_effective_on_layer(t.layer, SubLayer::Silk)
        }) {
            let back = t.layer != Layer::Front;
            let color = if back {
                self.ink().gamma_multiply(0.75)
            } else {
                self.ink()
            }
            .linear_multiply(self.silk_view_alpha(back));
            let quad = paint(
                painter,
                rect,
                camera,
                Placement {
                    anchor: t.position,
                    angle: t.rotation,
                    hold: Hold::BottomLeft,
                    back,
                },
                &t.text,
                crate::fonts::scaled(false, (t.size as f32 * camera.zoom).max(1.0)),
                color,
            );
            if self.selection().contains(&t.id) {
                painter.add(Shape::closed_line(
                    quad.to_vec(),
                    Stroke::new(1.5, self.accent()),
                ));
            }
            // Kept from the anchor, so a moved label is found before the next paint.
            boxes.insert(
                t.id,
                quad.map(|corner| {
                    let at = camera.world(corner, rect);
                    Point::new(at.x - t.position.x, at.y - t.position.y)
                }),
            );
        }
        *self.text_boxes.borrow_mut() = boxes;
    }

    /// The board corners of a label: where it was last painted, so picking and the
    /// selection box cover the words as the font set them.
    ///
    /// # Rules
    /// - Before the first paint the box is the stroke font's, as the fabrication
    ///   files draw the label.
    pub(crate) fn text_box(&self, t: &pcbcraft_doc::BoardText) -> [Point; 4] {
        if let Some(corners) = self.text_boxes.borrow().get(&t.id) {
            return corners.map(|c| t.position.offset(c));
        }
        let width = t.size * 0.6 * t.text.chars().count().max(1) as f64;
        [(0.0, 0.0), (width, 0.0), (width, t.size), (0.0, t.size)]
            .map(|(x, y)| t.position.offset(Point::new(x, y).rotate(t.rotation)))
    }
}

#[cfg(test)]
mod tests;
