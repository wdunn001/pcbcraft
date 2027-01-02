//! World to screen mapping for the board layout view (y up, no mirror, no turn).
//!
//! # Rules
//! - `Camera::screen` in `crates/ui-egui/src/lib.rs` calls `board_view_screen`
//!   when `up` is set, `mirror` is false and `turns` is zero. It passes
//!   `rect_center` in egui points and receives screen points back.
//!
//! # Dependencies
//! - crates/geom/src/lib.rs `Point`
//!
//! # Do not
//! - Add egui or UI types here; callers pass `rect_center` in screen units.
use crate::Point;

/// Pan centre of the sample board layout camera in
/// `crates/io-gerber-checks/tests/footprint_handedness.rs`.
pub const HANDEDNESS_LAYOUT_CENTER: Point = Point { x: 28.0, y: 12.0 };
/// Zoom of that camera, in screen units per board millimetre.
pub const HANDEDNESS_LAYOUT_ZOOM: f64 = 10.0;
/// Screen centre of the 400 by 300 point layout rectangle in the same tests.
pub const HANDEDNESS_LAYOUT_RECT_CENTER: Point = Point { x: 200.0, y: 150.0 };

/// Maps a board world point to screen coordinates for the layout camera.
///
/// # Rules
/// - `world` and `center` are in mm. `zoom` is screen units per mm.
/// - The result uses the same screen units as `rect_center` (egui points for
///   the canvas camera).
/// - `center` is the world point at `rect_center`.
/// - Positive world y moves up on screen when `zoom` is positive.
pub fn board_view_screen(world: Point, center: Point, zoom: f64, rect_center: Point) -> Point {
    let dx = world.x - center.x;
    let dy = world.y - center.y;
    Point::new(rect_center.x + dx * zoom, rect_center.y - dy * zoom)
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIEW_RS: &str = include_str!("view.rs");

    fn board_view_screen_doc_block() -> Result<&'static str, String> {
        let start = VIEW_RS
            .find("/// Maps a board world point")
            .ok_or("board_view_screen doc block missing".to_string())?;
        let end = VIEW_RS
            .find("pub fn board_view_screen")
            .ok_or("board_view_screen fn missing".to_string())?;
        if end <= start {
            return Err("board_view_screen doc block bounds wrong".to_string());
        }
        Ok(&VIEW_RS[start..end])
    }

    fn view_module_header() -> Result<&'static str, String> {
        let end = VIEW_RS
            .find("use crate::Point")
            .ok_or("view.rs module header missing".to_string())?;
        Ok(&VIEW_RS[..end])
    }

    #[test]
    fn board_view_screen_doc_matches_rect_center_screen_units() -> Result<(), String> {
        let doc = board_view_screen_doc_block()?;
        if !doc.contains("same screen units as `rect_center`") {
            return Err(
                "board_view_screen doc must tie the return to rect_center screen units".into(),
            );
        }
        if !doc.contains("egui points") {
            return Err("board_view_screen doc must name egui points for the canvas camera".into());
        }
        Ok(())
    }

    #[test]
    fn board_view_screen_doc_states_world_and_center_mm_and_zoom_units() -> Result<(), String> {
        let doc = board_view_screen_doc_block()?;
        if !doc.contains("`world` and `center` are in mm") {
            return Err("board_view_screen doc must state world and center are in mm".into());
        }
        if !doc.contains("`zoom` is screen units per mm") {
            return Err("board_view_screen doc must state zoom is screen units per mm".into());
        }
        Ok(())
    }

    #[test]
    fn view_module_note_rect_center_not_mm() -> Result<(), String> {
        let header = view_module_header()?;
        if header.contains("rectangle centre and zoom in mm") {
            return Err("module note must not say rectangle centre is in mm".into());
        }
        if !header.contains("egui points") {
            return Err(
                "module note must say Camera::screen uses egui points for rect_center".into(),
            );
        }
        Ok(())
    }

    fn board_view_screen_lifts_positive_world_y_source() -> Result<&'static str, String> {
        const ANCHOR: &str = "fn board_view_screen_lifts_positive_world_y() {\n        let origin";
        let start = VIEW_RS
            .rfind(ANCHOR)
            .ok_or("board_view_screen_lifts_positive_world_y missing".to_string())?;
        Ok(&VIEW_RS[start..])
    }

    #[test]
    fn board_view_screen_lifts_positive_world_y_message_not_screen_mm() -> Result<(), String> {
        let section = board_view_screen_lifts_positive_world_y_source()?;
        const NEEDLE: &str = concat!("screen ", "mm");
        if section.contains(NEEDLE) {
            return Err("assertion message must not use screen mm for the delta units".into());
        }
        Ok(())
    }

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
            "two mm above the centre sits twenty screen points higher"
        );
    }
}
