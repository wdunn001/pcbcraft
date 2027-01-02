//! World and screen mapping for the board layout view (y up, no mirror, no turn).
//!
//! # Rules
//! - `Camera::screen` in `crates/ui-egui/src/lib.rs` calls `board_view_screen`
//!   when `up` is set, `mirror` is false and `turns` is zero.
//! - `Camera::world` calls `board_view_world` on that same default path.
//!
//! # Dependencies
//! - crates/geom/src/lib.rs `Point`
//!
//! # Do not
//! - Add egui or UI types here; callers pass rectangle centre and zoom in mm.
use crate::Point;

/// Pan centre of the sample board layout camera in
/// `crates/io-gerber-checks/tests/footprint_handedness.rs`.
pub const HANDEDNESS_LAYOUT_CENTER: Point = Point { x: 28.0, y: 12.0 };
/// Zoom of that camera, in screen millimetres per board millimetre.
pub const HANDEDNESS_LAYOUT_ZOOM: f64 = 10.0;
/// Screen centre of the 400 by 300 millimetre layout rectangle in the same tests.
pub const HANDEDNESS_LAYOUT_RECT_CENTER: Point = Point { x: 200.0, y: 150.0 };

/// Maps a board world point to screen millimetres for the layout camera.
///
/// # Rules
/// - `center` is the world point at `rect_center`.
/// - Positive world y moves up on screen when `zoom` is positive.
pub fn board_view_screen(world: Point, center: Point, zoom: f64, rect_center: Point) -> Point {
    let dx = world.x - center.x;
    let dy = world.y - center.y;
    Point::new(rect_center.x + dx * zoom, rect_center.y - dy * zoom)
}

/// Maps a screen millimetre point back to board world for the layout camera.
///
/// # Rules
/// - Inverse of [`board_view_screen`] for the same `center`, `zoom` and `rect_center`.
/// - Positive world y still means up on screen when `zoom` is positive.
pub fn board_view_world(screen: Point, center: Point, zoom: f64, rect_center: Point) -> Point {
    let dx = (screen.x - rect_center.x) / zoom;
    let dy = (rect_center.y - screen.y) / zoom;
    Point::new(center.x + dx, center.y + dy)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn board_view_screen_lifts_positive_world_y() {
        let origin = board_view_screen(
            Point::new(0.0, 0.0),
            Point::new(0.0, 0.0),
            10.0,
            Point::new(100.0, 100.0),
        );
        let above = board_view_screen(
            Point::new(0.0, 2.0),
            Point::new(0.0, 0.0),
            10.0,
            Point::new(100.0, 100.0),
        );
        assert!(
            (above.y - origin.y + 20.0).abs() < 1e-9,
            "two mm above the centre sits twenty screen mm higher"
        );
    }

    #[test]
    fn board_view_screen_round_trips_world_point_within_tolerance() {
        const TOL: f64 = 1e-9;
        let center = Point::new(3.5, -1.25);
        let zoom = 17.5;
        let rect_center = Point::new(200.0, 150.0);
        let world = Point::new(-0.390_625, 12.75);
        let screen = board_view_screen(world, center, zoom, rect_center);
        let back = board_view_world(screen, center, zoom, rect_center);
        let dist = ((back.x - world.x).powi(2) + (back.y - world.y).powi(2)).sqrt();
        assert!(
            dist < TOL,
            "screen then world should land within {TOL} mm, got distance {dist}"
        );
    }
}
