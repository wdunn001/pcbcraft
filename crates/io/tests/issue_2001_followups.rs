//! Regression checks for issue #2001 and #3698.

const FOOTPRINT_HANDEDNESS: &str =
    include_str!("../../io-gerber-checks/tests/footprint_handedness.rs");
const VIEW_SIDE: &str = include_str!("../../ui-egui/src/e2e/view_side.rs");

const GEOM_VIEW: &str = "pcbcraft_geom::view::";

const SHARED_LAYOUT_PATHS: &[&str] = &[
    "pcbcraft_geom::view::HANDEDNESS_LAYOUT_CENTER",
    "pcbcraft_geom::view::HANDEDNESS_LAYOUT_ZOOM",
    "pcbcraft_geom::view::HANDEDNESS_LAYOUT_RECT_CENTER",
];

const LAYOUT_CONSTANT_SUFFIXES: &[&str] = &[
    "HANDEDNESS_LAYOUT_CENTER",
    "HANDEDNESS_LAYOUT_ZOOM",
    "HANDEDNESS_LAYOUT_RECT_CENTER",
];

const RENAMED_LOCAL_HANDEDNESS_NAMES: &[&str] = &["HANDEDNESS_RECT_CENTER"];

/// Every handedness layout camera constant must come from geom view, not a local copy.
fn handedness_layout_constants_are_shared(label: &str, source: &str) -> Result<(), String> {
    for renamed in RENAMED_LOCAL_HANDEDNESS_NAMES {
        if source.contains(renamed) {
            return Err(format!(
                "{label} must not use a renamed local handedness constant ({renamed})"
            ));
        }
    }
    if source.contains("const HANDEDNESS_") {
        return Err(format!(
            "{label} must not define local handedness constants"
        ));
    }
    for suffix in LAYOUT_CONSTANT_SUFFIXES {
        if source.contains(&format!("let {suffix}")) {
            return Err(format!(
                "{label} must not bind a local handedness constant ({suffix})"
            ));
        }
        for (idx, _) in source.match_indices(suffix) {
            let prefix_start = idx.saturating_sub(GEOM_VIEW.len());
            if &source[prefix_start..idx] != GEOM_VIEW {
                return Err(format!(
                    "{label} must use {GEOM_VIEW}{suffix}, not an unqualified or renamed name"
                ));
            }
        }
    }
    for path in SHARED_LAYOUT_PATHS {
        if !source.contains(path) {
            return Err(format!("{label} must reference {path}"));
        }
    }
    Ok(())
}

#[test]
fn each_handedness_constant_is_referenced_in_view_side_and_footprint_handedness()
-> Result<(), String> {
    handedness_layout_constants_are_shared("footprint_handedness", FOOTPRINT_HANDEDNESS)?;
    handedness_layout_constants_are_shared("view_side", VIEW_SIDE)?;
    Ok(())
}

#[test]
fn unchanged_sources_still_pass() -> Result<(), String> {
    each_handedness_constant_is_referenced_in_view_side_and_footprint_handedness()
}

#[test]
fn replacing_one_shared_constant_with_a_local_value_fails_the_check() -> Result<(), String> {
    let sample = r#"
fn layout_screen(world: Point) -> Point {
    pcbcraft_geom::view::board_view_screen(
        world,
        pcbcraft_geom::view::HANDEDNESS_LAYOUT_CENTER,
        10.0,
        pcbcraft_geom::view::HANDEDNESS_LAYOUT_RECT_CENTER,
    )
}
"#;
    match handedness_layout_constants_are_shared("sample", sample) {
        Ok(()) => Err(
            "replacing HANDEDNESS_LAYOUT_ZOOM with a literal must fail the handedness check".into(),
        ),
        Err(_) => Ok(()),
    }
}

#[test]
fn a_renamed_local_copy_such_as_handedness_rect_center_fails_the_check() -> Result<(), String> {
    let sample = r#"
fn footprint_handedness_layout_screen_matches_the_board_camera() {
    let rect_center = HANDEDNESS_RECT_CENTER;
    let layout_center = pcbcraft_geom::view::HANDEDNESS_LAYOUT_CENTER;
    let layout_zoom = pcbcraft_geom::view::HANDEDNESS_LAYOUT_ZOOM;
}
"#;
    match handedness_layout_constants_are_shared("sample", sample) {
        Ok(()) => Err("a renamed local handedness constant must fail the handedness check".into()),
        Err(message) if message.contains("HANDEDNESS_RECT_CENTER") => Ok(()),
        Err(message) => Err(format!(
            "expected a failure about HANDEDNESS_RECT_CENTER, got: {message}"
        )),
    }
}
