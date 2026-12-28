//! Card and spotlight hole geometry shared by the overlay (#770) and CI replay.
//!
//! Pure math: no widgets, no platform code.

use egui::{Align2, Pos2, Rect, Vec2};

const CARD_MIN: Vec2 = Vec2::new(280.0, 120.0);
const CARD_MAX: Vec2 = Vec2::new(360.0, 220.0);
const GAP: f32 = 12.0;
const HOLE_PAD: f32 = 8.0;

/// Where the card and cutout land for one step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct StepLayout {
    pub card: Rect,
    pub hole: Option<Rect>,
}

/// Place the card beside the anchor (or centered when there is no target).
pub(crate) fn step_layout(
    screen: Rect,
    target: &str,
    anchor: Option<Rect>,
    placement: &str,
) -> StepLayout {
    let card_size = CARD_MIN;
    let hole = match (target, anchor) {
        ("none", _) | (_, None) => None,
        (_, Some(r)) => Some(r.expand(HOLE_PAD).intersect(screen)),
    };
    let card = if target == "none" || anchor.is_none() {
        clamp_rect_in_screen(
            screen,
            Align2::CENTER_CENTER
                .align_size_within_rect(card_size, screen)
                .shrink(24.0),
        )
    } else {
        place_card(
            screen,
            anchor.unwrap_or(screen),
            placement,
            card_size.min(CARD_MAX),
        )
    };
    StepLayout { card, hole }
}

/// Move a rectangle as little as needed so it fits fully inside `screen`.
pub(crate) fn clamp_rect_in_screen(screen: Rect, mut card: Rect) -> Rect {
    if card.width() > screen.width() {
        card.set_width(screen.width());
    }
    if card.height() > screen.height() {
        card.set_height(screen.height());
    }
    let mut shift = Vec2::ZERO;
    if card.max.x > screen.max.x {
        shift.x = screen.max.x - card.max.x;
    }
    if card.min.x + shift.x < screen.min.x {
        shift.x = screen.min.x - card.min.x;
    }
    if card.max.y + shift.y > screen.max.y {
        shift.y = screen.max.y - card.max.y;
    }
    if card.min.y + shift.y < screen.min.y {
        shift.y = screen.min.y - card.min.y;
    }
    card.translate(shift)
}

fn place_card(screen: Rect, anchor: Rect, placement: &str, size: Vec2) -> Rect {
    if placement == "auto" {
        for side in ["top", "bottom", "right"] {
            let rect = clamp_rect_in_screen(screen, rect_on_side(side, anchor, size));
            if screen.contains_rect(rect) {
                return rect;
            }
        }
        return clamp_rect_in_screen(screen, rect_on_side("right", anchor, size));
    }
    let primary = rect_on_side(placement, anchor, size);
    if screen.contains_rect(primary) {
        return primary;
    }
    let flipped = rect_on_side(flip_side(placement), anchor, size);
    if screen.contains_rect(flipped) {
        return flipped;
    }
    clamp_rect_in_screen(screen, primary)
}

fn flip_side(placement: &str) -> &'static str {
    match placement {
        "top" => "bottom",
        "bottom" => "top",
        "left" => "right",
        "right" => "left",
        _ => "bottom",
    }
}

fn rect_on_side(side: &str, anchor: Rect, size: Vec2) -> Rect {
    match side {
        "top" => card_above(anchor, size),
        "bottom" => card_below(anchor, size),
        "left" => card_left(anchor, size),
        _ => card_right(anchor, size),
    }
}

/// Interpolate between two hole rects; `progress` is 0 to 1.
pub(crate) fn glide_hole(from: Rect, to: Rect, progress: f32, reduced_motion: bool) -> Rect {
    if reduced_motion || progress >= 1.0 {
        return to;
    }
    let t = progress.clamp(0.0, 1.0);
    Rect::from_min_max(from.min.lerp(to.min, t), from.max.lerp(to.max, t))
}

fn card_above(anchor: Rect, size: Vec2) -> Rect {
    let y = anchor.min.y - GAP - size.y;
    Rect::from_min_size(Pos2::new(anchor.center().x - size.x * 0.5, y), size)
}

fn card_below(anchor: Rect, size: Vec2) -> Rect {
    let y = anchor.max.y + GAP;
    Rect::from_min_size(Pos2::new(anchor.center().x - size.x * 0.5, y), size)
}

fn card_left(anchor: Rect, size: Vec2) -> Rect {
    let x = anchor.min.x - GAP - size.x;
    Rect::from_min_size(Pos2::new(x, anchor.center().y - size.y * 0.5), size)
}

fn card_right(anchor: Rect, size: Vec2) -> Rect {
    let x = anchor.max.x + GAP;
    Rect::from_min_size(Pos2::new(x, anchor.center().y - size.y * 0.5), size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlay_card_stays_in_window_at_small_size_and_high_scale() -> Result<(), String> {
        let anchor = Rect::from_min_size(Pos2::new(720.0, 520.0), Vec2::new(48.0, 28.0));
        for (name, screen) in [
            (
                "800x600",
                Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0)),
            ),
            (
                "200% scale",
                Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0)),
            ),
        ] {
            for placement in ["top", "bottom", "left", "right", "auto"] {
                let layout = step_layout(screen, "probe", Some(anchor), placement);
                assert!(
                    screen.contains_rect(layout.card),
                    "{name} placement {placement}: card {:?} left {:?}",
                    layout.card,
                    screen
                );
            }
            let full_screen = step_layout(screen, "none", None, "bottom");
            assert!(
                screen.contains_rect(full_screen.card),
                "{name} full screen card {:?} left {:?}",
                full_screen.card,
                screen
            );
            assert!(
                full_screen.hole.is_none(),
                "{name} full screen step has no cutout"
            );
        }
        Ok(())
    }

    #[test]
    fn reduced_motion_snaps_the_hole_to_the_target() -> Result<(), String> {
        let from = Rect::from_min_size(Pos2::new(10.0, 10.0), Vec2::new(40.0, 40.0));
        let to = Rect::from_min_size(Pos2::new(200.0, 80.0), Vec2::new(50.0, 50.0));
        let mid = glide_hole(from, to, 0.2, true);
        assert_eq!(mid, to);
        Ok(())
    }
}
