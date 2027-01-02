//! Regression checks for issue #2001 and the handedness constant guard in #3697.
//!
//! # Dependencies
//! - `crates/io-gerber-checks/tests/footprint_handedness.rs`
//! - `crates/ui-egui/src/e2e/view_side.rs`
//! - `crates/geom/src/view.rs` `HANDEDNESS_LAYOUT_*`

const FOOTPRINT_HANDEDNESS_PATH: &str = "crates/io-gerber-checks/tests/footprint_handedness.rs";
const VIEW_SIDE_PATH: &str = "crates/ui-egui/src/e2e/view_side.rs";

fn rejects_local_handedness_layout_constants(path: &str, source: &str) -> Result<(), String> {
    if source.contains("const HANDEDNESS_LAYOUT") {
        return Err(format!(
            "{path} must not redefine handedness layout constants"
        ));
    }
    Ok(())
}

#[test]
fn handedness_layout_camera_constants_have_one_source() -> Result<(), String> {
    let handedness = include_str!("../../io-gerber-checks/tests/footprint_handedness.rs");
    let view_side = include_str!("../../ui-egui/src/e2e/view_side.rs");
    let needle = "pcbcraft_geom::view::HANDEDNESS_LAYOUT";
    if !handedness.contains(needle) {
        return Err(
            "footprint_handedness should use HANDEDNESS_LAYOUT constants from geom view".into(),
        );
    }
    if !view_side.contains(needle) {
        return Err("view_side should use HANDEDNESS_LAYOUT constants from geom view".into());
    }
    rejects_local_handedness_layout_constants(FOOTPRINT_HANDEDNESS_PATH, handedness)?;
    rejects_local_handedness_layout_constants(VIEW_SIDE_PATH, view_side)?;
    Ok(())
}

#[test]
fn local_const_handedness_layout_in_view_side_makes_test_fail() -> Result<(), String> {
    let snippet = "const HANDEDNESS_LAYOUT_CENTER: Point = Point { x: 0.0, y: 0.0 };";
    match rejects_local_handedness_layout_constants(VIEW_SIDE_PATH, snippet) {
        Err(msg) if msg.contains(VIEW_SIDE_PATH) => Ok(()),
        Err(msg) => Err(format!("failure should name the file, got: {msg}")),
        Ok(()) => Err("redefinition in view_side snippet should fail".into()),
    }
}

#[test]
fn local_const_handedness_layout_in_footprint_handedness_makes_test_fail() -> Result<(), String> {
    let snippet = "const HANDEDNESS_LAYOUT_ZOOM: f64 = 1.0;";
    match rejects_local_handedness_layout_constants(FOOTPRINT_HANDEDNESS_PATH, snippet) {
        Err(msg) if msg.contains(FOOTPRINT_HANDEDNESS_PATH) => Ok(()),
        Err(msg) => Err(format!("failure should name the file, got: {msg}")),
        Ok(()) => Err("redefinition in footprint_handedness snippet should fail".into()),
    }
}
