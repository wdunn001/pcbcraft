use pcbcraft_geom::Point;
use pcbcraft_library::{PIN_GRAPHICAL_STYLES, SymbolPin};

fn pin(style: &str, visible: bool) -> SymbolPin {
    SymbolPin {
        number: "1".into(),
        name: "P".into(),
        position: Point::new(5.0, 10.0),
        angle: 90.0,
        length: 2.54,
        electrical_type: "input".into(),
        unit: 1,
        body_style: 1,
        graphical_style: style.into(),
        visible,
    }
}

#[test]
fn graphical_style_supported_matches_standard_token_list() -> Result<(), String> {
    for token in PIN_GRAPHICAL_STYLES {
        assert!(
            SymbolPin::graphical_style_supported(token),
            "expected supported style {token}"
        );
    }
    assert!(
        !(SymbolPin::graphical_style_supported("mystery_shape")),
        "mystery_shape must be rejected"
    );
    assert!(
        !(SymbolPin::graphical_style_supported("")),
        "empty style must be rejected"
    );
    Ok(())
}

#[test]
fn stem_end_uses_kicad_angle_in_y_down_space() -> Result<(), String> {
    let horizontal = pin("line", true);
    let mut h = horizontal.clone();
    h.angle = 0.0;
    h.position = Point::new(0.0, 0.0);
    assert_eq!(
        h.stem_end(),
        Point::new(2.54, 0.0),
        "horizontal stem_end mismatch"
    );
    let vertical = pin("line", true);
    assert_eq!(
        vertical.stem_end(),
        Point::new(5.0, 7.46),
        "vertical stem_end mismatch"
    );
    Ok(())
}

#[test]
fn circle_points_emits_sixteen_points_on_the_radius() -> Result<(), String> {
    let center = Point::new(1.0, 2.0);
    let radius = 3.0;
    let pts = SymbolPin::circle_points(center, radius);
    assert_eq!(pts.len(), 16, "expected 16 points, got {}", pts.len());
    for p in &pts {
        assert!(
            (center.distance(*p) - radius).abs() < 1e-9,
            "circle_points must lie on the circle"
        );
    }
    assert!((pts[0].x - 4.0).abs() < 1e-9, "first sample point mismatch");
    assert!((pts[0].y - 2.0).abs() < 1e-9, "first sample point mismatch");
    Ok(())
}

#[test]
fn decoration_bubbles_draw_respects_visibility_flag() -> Result<(), String> {
    let hidden = pin("inverted", false);
    assert!(
        hidden.decoration_bubbles().is_empty(),
        "hidden pin must not emit bubbles"
    );
    let forced = hidden.decoration_bubbles_draw(false);
    assert_eq!(
        forced.len(),
        1,
        "inverted pin must draw one bubble when forced"
    );
    let (center, bubble_radius) = forced[0];
    assert!(
        (hidden.position.distance(center) - bubble_radius).abs() < 0.05,
        "bubble must sit one radius from the pin"
    );
    assert!(
        pin("clock", true).decoration_bubbles_draw(true).is_empty(),
        "clock style must not draw bubbles"
    );
    Ok(())
}

#[test]
fn decoration_paths_draw_skips_line_and_builds_clock_wedge() -> Result<(), String> {
    assert!(
        pin("line", true).decoration_paths_draw(true).is_empty(),
        "line style must not draw decoration paths"
    );
    let paths = pin("clock", true).decoration_paths_draw(true);
    assert_eq!(
        paths.len(),
        1,
        "clock wedge must be a single three-point path"
    );
    assert_eq!(
        paths[0].len(),
        3,
        "clock wedge must be a single three-point path"
    );
    let hidden = pin("clock", false);
    assert!(
        hidden.decoration_paths().is_empty(),
        "hidden clock pin must not emit paths"
    );
    assert_eq!(
        hidden.decoration_paths_draw(false).len(),
        1,
        "forced clock pin must draw one path"
    );
    Ok(())
}
