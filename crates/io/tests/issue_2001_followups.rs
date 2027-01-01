//! Regression checks for issue #2001.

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
    if view_side.contains("const HANDEDNESS_LAYOUT") {
        return Err("view_side must not redefine handedness layout constants".into());
    }
    Ok(())
}
