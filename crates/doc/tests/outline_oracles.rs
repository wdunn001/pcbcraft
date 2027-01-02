//! Geometry and outline oracle tests for pads and board outlines.
use pcbcraft_doc::{
    Graphic, Pad, circle_through, outline_area, outline_signed_area, validate_closed_outline,
};
use pcbcraft_geom::Point;
use pcbcraft_library::FootprintPad;
use pcbcraft_text::{Catalog, activate, format_length_mm, lookup, lookup_known};
use std::sync::Arc;

type T = Result<(), String>;

#[test]
fn circle_through_finds_the_circumcircle_of_an_equilateral_triangle() -> T {
    let a = Point::new(0.0, 0.0);
    let b = Point::new(2.0, 0.0);
    let c = Point::new(1.0, 3.0_f64.sqrt());
    let (centre, radius) = circle_through(a, b, c).ok_or("non-collinear triangle")?;
    assert!((centre.x - 1.0).abs() < 1e-9);
    assert!((centre.y - 3.0_f64.sqrt() / 3.0).abs() < 1e-9);
    let want_r = 2.0 / 3.0_f64.sqrt();
    assert!((radius - want_r).abs() < 1e-9);
    assert!(circle_through(a, b, Point::new(1.0, 0.0)).is_none());
    Ok(())
}

#[test]
fn outline_signed_area_uses_the_shoelace_formula() {
    let tri = vec![
        Point::new(0.0, 0.0),
        Point::new(4.0, 0.0),
        Point::new(0.0, 3.0),
    ];
    assert!((outline_signed_area(&tri) - 6.0).abs() < 1e-12);
    assert!((outline_area(&tri) - 6.0).abs() < 1e-12);
    assert_eq!(outline_signed_area(&[Point::default()]), 0.0);
}

#[test]
fn validate_closed_outline_accepts_a_square_and_rejects_degenerate() -> T {
    let square = vec![
        Point::new(0.0, 0.0),
        Point::new(10.0, 0.0),
        Point::new(10.0, 10.0),
        Point::new(0.0, 10.0),
        Point::new(0.0, 0.0),
    ];
    validate_closed_outline(&square)?;
    let open = vec![
        Point::new(0.0, 0.0),
        Point::new(1.0, 0.0),
        Point::new(1.0, 1.0),
        Point::new(0.0, 1.0),
    ];
    assert!(validate_closed_outline(&open).is_err());
    let bowtie = vec![
        Point::new(0.0, 0.0),
        Point::new(10.0, 10.0),
        Point::new(10.0, 0.0),
        Point::new(0.0, 10.0),
        Point::new(0.0, 0.0),
    ];
    assert!(validate_closed_outline(&bowtie).is_err());
    let two = vec![Point::new(0.0, 0.0), Point::new(1.0, 0.0)];
    assert!(validate_closed_outline(&two).is_err());
    Ok(())
}

#[test]
fn graphic_vertex_rule_counts_vertices_per_shape() {
    assert_eq!(Graphic::vertex_rule("line"), Some((2, 2)));
    assert_eq!(Graphic::vertex_rule("polygon"), Some((3, 256)));
    assert_eq!(Graphic::vertex_rule("spiral"), None);
}

fn sample_line_graphic() -> Graphic {
    Graphic {
        id: 1,
        layer: "board".into(),
        shape: "line".into(),
        points: vec![Point::new(10.0, 20.0), Point::new(30.0, 40.0)],
        width: 0.15,
        text: String::new(),
        rotation: 0.0,
        sublayer: "F.SilkS".into(),
        color: String::new(),
    }
}

#[test]
fn graphic_tree_label_names_shapes_in_plain_words() {
    activate(&Arc::new(Catalog::for_language("en")));
    let line = sample_line_graphic();
    assert_eq!(line.tree_label("mm"), "Line 10, 20 to 30, 40");
    let note = Graphic {
        shape: "text".into(),
        text: "REV A".into(),
        ..line.clone()
    };
    assert_eq!(note.tree_label("mm"), "Text “REV A”");
}

#[test]
fn drawn_shape_type_names_come_from_string_tables() {
    activate(&Arc::new(Catalog::for_language("en")));
    let keys = [
        "tree.graphic.line",
        "tree.graphic.box",
        "tree.graphic.circle",
        "tree.graphic.arc",
        "tree.graphic.outline",
        "tree.graphic.outline_points",
        "tree.graphic.text",
        "tree.graphic.empty_word",
    ];
    for key in keys {
        assert!(
            lookup_known(key).is_some(),
            "English catalog must define {key}"
        );
    }
    let base = sample_line_graphic();
    let line = base.tree_label("mm");
    assert_eq!(
        line,
        lookup("tree.graphic.line", &[("from", "10, 20"), ("to", "30, 40")])
    );
    let unit = "mm";
    let box_shape = Graphic {
        shape: "rect".into(),
        points: vec![Point::new(0.0, 0.0), Point::new(10.0, 5.0)],
        ..base.clone()
    };
    assert_eq!(
        box_shape.tree_label(unit),
        lookup(
            "tree.graphic.box",
            &[
                ("anchor", "0, 0"),
                ("width", &format_length_mm(10.0, unit)),
                ("height", &format_length_mm(5.0, unit)),
            ]
        )
    );
    let circle = Graphic {
        shape: "circle".into(),
        points: vec![Point::new(1.0, 2.0)],
        width: 1.25,
        ..base.clone()
    };
    assert_eq!(
        circle.tree_label(unit),
        lookup(
            "tree.graphic.circle",
            &[
                ("anchor", "1, 2"),
                ("diameter", &format_length_mm(2.5, unit)),
            ]
        )
    );
    let arc = Graphic {
        shape: "arc".into(),
        points: vec![
            Point::new(0.0, 0.0),
            Point::new(1.0, 1.0),
            Point::new(2.0, 0.0),
        ],
        ..base.clone()
    };
    assert_eq!(
        arc.tree_label("mm"),
        lookup("tree.graphic.arc", &[("from", "0, 0"), ("to", "2, 0")])
    );
    let outline = Graphic {
        shape: "polygon".into(),
        points: vec![
            Point::new(0.0, 0.0),
            Point::new(4.0, 0.0),
            Point::new(0.0, 3.0),
        ],
        ..base
    };
    assert_eq!(
        outline.tree_label(unit),
        lookup(
            "tree.graphic.outline",
            &[
                ("anchor", "0, 0"),
                ("width", &format_length_mm(4.0, unit)),
                ("height", &format_length_mm(3.0, unit)),
            ]
        )
    );
}

#[test]
fn box_and_circle_sizes_use_decimal_comma_for_comma_language() {
    activate(&Arc::new(Catalog::for_language("de")));
    let base = sample_line_graphic();
    let box_shape = Graphic {
        shape: "rect".into(),
        points: vec![Point::new(0.0, 0.0), Point::new(10.5, 5.25)],
        ..base.clone()
    };
    let box_label = box_shape.tree_label("mm");
    assert!(
        box_label.contains("10,5 mm") && box_label.contains("5,25 mm"),
        "box label should use a decimal comma: {box_label}"
    );
    let circle = Graphic {
        shape: "circle".into(),
        points: vec![Point::new(0.0, 0.0)],
        width: 1.25,
        ..base
    };
    let circle_label = circle.tree_label("mm");
    assert!(
        circle_label.contains("2,5 mm"),
        "circle label should use a decimal comma: {circle_label}"
    );
}

#[test]
fn outline_sizes_use_decimal_comma_for_comma_language() {
    activate(&Arc::new(Catalog::for_language("de")));
    let base = sample_line_graphic();
    let outline = Graphic {
        shape: "polygon".into(),
        points: vec![
            Point::new(0.0, 0.0),
            Point::new(4.5, 0.0),
            Point::new(0.0, 3.25),
        ],
        ..base
    };
    let label = outline.tree_label("mm");
    assert!(
        label.contains("4,5 mm") && label.contains("3,25 mm"),
        "outline label should use a decimal comma: {label}"
    );
}

#[test]
fn layer_tree_box_sizes_show_mil_when_project_length_unit_is_mil() {
    activate(&Arc::new(Catalog::for_language("en")));
    let base = sample_line_graphic();
    let box_shape = Graphic {
        shape: "rect".into(),
        points: vec![Point::new(0.0, 0.0), Point::new(25.4, 12.7)],
        ..base
    };
    let label = box_shape.tree_label("mil");
    let width = format_length_mm(25.4, "mil");
    let height = format_length_mm(12.7, "mil");
    assert!(
        label.contains(&width) && label.contains(&height),
        "box sizes should be in mil: {label}"
    );
    assert!(
        !label.contains(" mm"),
        "box label should not use mm: {label}"
    );
}

#[test]
fn layer_tree_circle_and_outline_sizes_show_inch_when_project_length_unit_is_inch() {
    activate(&Arc::new(Catalog::for_language("en")));
    let base = sample_line_graphic();
    let circle = Graphic {
        shape: "circle".into(),
        points: vec![Point::new(0.0, 0.0)],
        width: 12.7,
        ..base.clone()
    };
    let circle_label = circle.tree_label("inch");
    let diameter = format_length_mm(25.4, "inch");
    assert!(
        circle_label.contains(&diameter),
        "circle diameter should be in inches: {circle_label}"
    );
    let outline = Graphic {
        shape: "polygon".into(),
        points: vec![
            Point::new(0.0, 0.0),
            Point::new(25.4, 0.0),
            Point::new(0.0, 12.7),
        ],
        ..base
    };
    let outline_label = outline.tree_label("inch");
    let width = format_length_mm(25.4, "inch");
    let height = format_length_mm(12.7, "inch");
    assert!(
        outline_label.contains(&width) && outline_label.contains(&height),
        "outline sizes should be in inches: {outline_label}"
    );
}

#[test]
fn tree_label_uses_chosen_language_for_shape_name() {
    let graphic = sample_line_graphic();
    activate(&Arc::new(Catalog::for_language("en")));
    let english = graphic.tree_label("mm");
    activate(&Arc::new(Catalog::for_language("es")));
    let spanish = graphic.tree_label("mm");
    assert_ne!(english, spanish);
    assert!(spanish.starts_with("Línea"), "Spanish name: {spanish}");
    assert!(!spanish.starts_with("Line"), "Spanish name: {spanish}");
}

#[test]
fn pad_outline_error_and_contact_radius_match_hand_formulas() {
    let pad = Pad {
        number: "1".into(),
        offset: Point::default(),
        diameter: 1.0,
        net: None,
        castellated: None,
        geometry: Some(FootprintPad {
            number: "1".into(),
            pad_type: "smd".into(),
            shape: "roundrect".into(),
            position: Point::default(),
            rotation: 0.0,
            size: Point::new(2.0, 2.0),
            layers: vec!["F.Cu".into()],
            drill: None,
            roundrect_ratio: Some(0.25),
            chamfer: None,
            polygon: vec![],
            raw_source: String::new(),
        }),
    };
    let radius = 2.0_f64.min(2.0) * 0.25;
    let want_err = radius * (1.0 - (std::f64::consts::PI / 64.0).cos());
    assert!((pad.outline_error() - want_err).abs() < 1e-12);
    assert!((pad.contact_radius() - 0.5).abs() < 1e-12);
}

#[test]
fn pad_drill_outline_points_sample_the_plated_hole() -> T {
    let pad = Pad {
        number: "1".into(),
        offset: Point::default(),
        diameter: 1.6,
        net: None,
        castellated: None,
        geometry: Some(FootprintPad {
            number: "1".into(),
            pad_type: "thru_hole".into(),
            shape: "circle".into(),
            position: Point::default(),
            rotation: 0.0,
            size: Point::new(1.6, 1.6),
            layers: vec!["*.Cu".into()],
            drill: Some(pcbcraft_library::Drill {
                size: Point::new(0.8, 0.8),
                offset: Point::default(),
            }),
            roundrect_ratio: None,
            chamfer: None,
            polygon: vec![],
            raw_source: String::new(),
        }),
    };
    let outline = pad.drill_outline_points();
    assert!(
        outline.len() >= 4,
        "a round hole closes with sampled vertices"
    );
    let first = *outline.first().ok_or("hole outline empty")?;
    let last = *outline.last().ok_or("hole outline empty")?;
    assert!(first.distance(last) < 1e-6, "hole outline closes");
    let drill_r = 0.4;
    for pt in &outline {
        assert!((pt.distance(Point::default()) - drill_r).abs() < 1e-6);
    }
    Ok(())
}
