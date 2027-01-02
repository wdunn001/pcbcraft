//! Polarity mark visibility on a small board built for this check.
//!
//! Story: a polarised diode on the board must keep its pin 1, cathode or positive
//! mark visible after placement. Silk on a pad or under the body is reported; a
//! chamfered polarity pad passes.
//!
//! # Dependencies
//! - crates/rules/src/polarity_mark.rs (`polarity_mark_findings` via `drc`)
//! - crates/doc (`Project`, `Footprint`, `component_template`)
//!
//! # Do not
//! - Weaken an assertion to make a board pass; fix the check instead.

use pcbcraft_doc::{Footprint, LibraryFootprint, Net, Pad, Project, component_template};
use pcbcraft_geom::Point;
use pcbcraft_library::{ChamferCorners, FootprintDefinition, FootprintPad, Graphic, PadChamfer};
use pcbcraft_rules::{Finding, drc};

type T = Result<(), String>;

const FAB: &str = "F.Fab";
const SILK: &str = "F.SilkS";

fn smd_pad(number: &str, x: f64, y: f64) -> FootprintPad {
    FootprintPad {
        number: number.into(),
        shape: "rect".into(),
        pad_type: "smd".into(),
        position: Point::new(x, y),
        rotation: 0.0,
        size: Point::new(1.0, 1.2),
        layers: vec!["F.Cu".into(), "F.Mask".into()],
        drill: None,
        roundrect_ratio: None,
        chamfer: None,
        polygon: vec![],
        raw_source: String::new(),
    }
}

/// Fixture board: one part at (25, 25) with the given kind and library footprint.
fn fixture_board(kind: &str, reference: &str, def: FootprintDefinition) -> Result<Project, String> {
    let mut p = Project::default();
    p.nets.push(Net {
        id: 1,
        name: "N".into(),
        ..Default::default()
    });
    let at = Point::new(25.0, 25.0);
    let mut component =
        component_template(kind, 2, reference.into(), at).ok_or("component template")?;
    component.kind = kind.into();
    for pin in &mut component.pins {
        pin.net = Some(1);
    }
    component.library_footprint = Some(LibraryFootprint {
        library: "test".into(),
        definition: def.clone(),
    });
    p.components.push(component);
    let pads = ["1", "2"]
        .iter()
        .map(|n| {
            let def_pad = def
                .pads
                .iter()
                .find(|p| p.number == *n)
                .ok_or("pad missing in fixture")?;
            Ok(Pad {
                number: (*n).into(),
                offset: def_pad.position,
                diameter: 1.0,
                net: Some(1),
                castellated: None,
                geometry: Some(def_pad.clone()),
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    p.board.footprints.push(Footprint {
        id: 10,
        component: 2,
        position: at,
        rotation: 0.0,
        locked: None,
        side: None,
        pads,
        preserved: Default::default(),
    });
    p.validate().map_err(|e| e.to_string())?;
    Ok(p)
}

fn fab_outline() -> Graphic {
    Graphic::Rectangle {
        start: Point::new(-1.0, -0.6),
        end: Point::new(1.0, 0.6),
        width: 0.1,
        fill: "none".into(),
        layer: FAB.into(),
    }
}

fn symmetrical_silk_outline() -> Vec<Graphic> {
    let w = 0.12;
    [
        (Point::new(-1.0, -0.6), Point::new(1.0, -0.6)),
        (Point::new(1.0, -0.6), Point::new(1.0, 0.6)),
        (Point::new(1.0, 0.6), Point::new(-1.0, 0.6)),
        (Point::new(-1.0, 0.6), Point::new(-1.0, -0.6)),
    ]
    .into_iter()
    .map(|(start, end)| Graphic::Line {
        start,
        end,
        width: w,
        layer: SILK.into(),
    })
    .collect()
}

fn polarity_codes(p: &Project) -> Vec<&'static str> {
    drc(p)
        .into_iter()
        .filter(|f: &Finding| {
            matches!(
                f.code,
                "polarity_mark_missing" | "polarity_mark_under_pad" | "polarity_mark_under_body"
            )
        })
        .map(|f| f.code)
        .collect()
}

#[test]
fn a_polarised_part_with_no_mark_is_reported() -> T {
    let def = FootprintDefinition {
        name: "D".into(),
        pads: vec![smd_pad("1", -0.8, 0.0), smd_pad("2", 0.8, 0.0)],
        graphics: vec![fab_outline()],
        ..Default::default()
    };
    let p = fixture_board("diode", "D1", def)?;
    let codes = polarity_codes(&p);
    assert_eq!(codes, vec!["polarity_mark_missing"], "{codes:?}");
    Ok(())
}

#[test]
fn a_diode_with_only_a_symmetrical_silk_outline_is_reported() -> T {
    let def = FootprintDefinition {
        name: "D".into(),
        pads: vec![smd_pad("1", -0.8, 0.0), smd_pad("2", 0.8, 0.0)],
        graphics: {
            let mut g = vec![fab_outline()];
            g.extend(symmetrical_silk_outline());
            g
        },
        ..Default::default()
    };
    let p = fixture_board("diode", "D1", def)?;
    assert_eq!(
        polarity_codes(&p),
        vec!["polarity_mark_missing"],
        "{:?}",
        polarity_codes(&p)
    );
    Ok(())
}

#[test]
fn an_unpolarised_two_pin_connector_is_not_reported() -> T {
    let def = FootprintDefinition {
        name: "J".into(),
        pads: vec![smd_pad("1", -0.8, 0.0), smd_pad("2", 0.8, 0.0)],
        graphics: vec![fab_outline()],
        ..Default::default()
    };
    let p = fixture_board("connector", "J1", def)?;
    assert!(polarity_codes(&p).is_empty(), "{:?}", polarity_codes(&p));
    Ok(())
}

#[test]
fn an_unmarked_polarised_capacitor_is_reported() -> T {
    let def = FootprintDefinition {
        name: "C".into(),
        pads: vec![smd_pad("1", -0.8, 0.0), smd_pad("2", 0.8, 0.0)],
        graphics: vec![fab_outline()],
        ..Default::default()
    };
    let mut p = fixture_board("capacitor", "C1", def)?;
    for pin in &mut p.components[0].pins {
        if pin.number == "1" {
            pin.name = "+".into();
        }
        if pin.number == "2" {
            pin.name = "-".into();
        }
    }
    assert_eq!(
        polarity_codes(&p),
        vec!["polarity_mark_missing"],
        "{:?}",
        polarity_codes(&p)
    );
    Ok(())
}

#[test]
fn an_unmarked_ceramic_capacitor_is_not_reported() -> T {
    let def = FootprintDefinition {
        name: "C".into(),
        description: "Ceramic capacitor".into(),
        keywords: "capacitor ceramic mlcc".into(),
        pads: vec![smd_pad("1", -0.8, 0.0), smd_pad("2", 0.8, 0.0)],
        graphics: vec![fab_outline()],
        ..Default::default()
    };
    let p = fixture_board("capacitor", "C1", def)?;
    assert!(polarity_codes(&p).is_empty(), "{:?}", polarity_codes(&p));
    Ok(())
}

#[test]
fn an_unpolarized_capacitor_footprint_text_is_not_reported() -> T {
    let def = FootprintDefinition {
        name: "C".into(),
        description: "Unpolarized capacitor".into(),
        keywords: "capacitor".into(),
        pads: vec![smd_pad("1", -0.8, 0.0), smd_pad("2", 0.8, 0.0)],
        graphics: vec![fab_outline()],
        ..Default::default()
    };
    let p = fixture_board("capacitor", "C1", def)?;
    assert!(polarity_codes(&p).is_empty(), "{:?}", polarity_codes(&p));
    Ok(())
}

#[test]
fn a_non_polar_electrolytic_capacitor_footprint_text_is_not_reported() -> T {
    let def = FootprintDefinition {
        name: "C".into(),
        description: "Capacitor".into(),
        keywords: "non-polar electrolytic".into(),
        pads: vec![smd_pad("1", -0.8, 0.0), smd_pad("2", 0.8, 0.0)],
        graphics: vec![fab_outline()],
        ..Default::default()
    };
    let p = fixture_board("capacitor", "C1", def)?;
    assert!(polarity_codes(&p).is_empty(), "{:?}", polarity_codes(&p));
    Ok(())
}

#[test]
fn bipolar_and_polarised_electrolytic_polarity_mark_behaviour() -> T {
    let bipolar_def = FootprintDefinition {
        name: "C".into(),
        description: "Bipolar electrolytic capacitor".into(),
        keywords: "capacitor".into(),
        pads: vec![smd_pad("1", -0.8, 0.0), smd_pad("2", 0.8, 0.0)],
        graphics: vec![fab_outline()],
        ..Default::default()
    };
    let polarised_def = FootprintDefinition {
        name: "C".into(),
        description: "Electrolytic capacitor".into(),
        keywords: "capacitor".into(),
        pads: vec![smd_pad("1", -0.8, 0.0), smd_pad("2", 0.8, 0.0)],
        graphics: vec![fab_outline()],
        ..Default::default()
    };
    let bi_polar_def = FootprintDefinition {
        name: "C".into(),
        description: "Capacitor".into(),
        keywords: "bi-polar electrolytic".into(),
        pads: vec![smd_pad("1", -0.8, 0.0), smd_pad("2", 0.8, 0.0)],
        graphics: vec![fab_outline()],
        ..Default::default()
    };
    let bipolar = fixture_board("capacitor", "C1", bipolar_def)?;
    assert!(
        polarity_codes(&bipolar).is_empty(),
        "bipolar electrolytic: {:?}",
        polarity_codes(&bipolar)
    );
    let bi_polar = fixture_board("capacitor", "C2", bi_polar_def)?;
    assert!(
        polarity_codes(&bi_polar).is_empty(),
        "bi-polar electrolytic: {:?}",
        polarity_codes(&bi_polar)
    );
    let polarised = fixture_board("capacitor", "C3", polarised_def)?;
    assert_eq!(
        polarity_codes(&polarised),
        vec!["polarity_mark_missing"],
        "{:?}",
        polarity_codes(&polarised)
    );
    Ok(())
}

#[test]
fn an_unmarked_electrolytic_capacitor_footprint_text_is_reported() -> T {
    let def = FootprintDefinition {
        name: "C".into(),
        description: "Electrolytic capacitor".into(),
        keywords: "capacitor".into(),
        pads: vec![smd_pad("1", -0.8, 0.0), smd_pad("2", 0.8, 0.0)],
        graphics: vec![fab_outline()],
        ..Default::default()
    };
    let p = fixture_board("capacitor", "C1", def)?;
    assert_eq!(
        polarity_codes(&p),
        vec!["polarity_mark_missing"],
        "{:?}",
        polarity_codes(&p)
    );
    Ok(())
}

#[test]
fn a_visible_mark_beside_an_outline_segment_on_a_pad_is_not_hidden() -> T {
    let def = FootprintDefinition {
        name: "D".into(),
        pads: vec![smd_pad("1", -0.8, 0.0), smd_pad("2", 0.8, 0.0)],
        graphics: {
            let mut g = vec![fab_outline()];
            g.extend(symmetrical_silk_outline());
            g.push(Graphic::Circle {
                center: Point::new(-1.6, 0.0),
                radius: 0.15,
                width: 0.12,
                fill: "none".into(),
                layer: SILK.into(),
            });
            g
        },
        ..Default::default()
    };
    let p = fixture_board("diode", "D1", def)?;
    assert!(polarity_codes(&p).is_empty(), "{:?}", polarity_codes(&p));
    Ok(())
}

#[test]
fn a_mark_hidden_under_a_pad_is_reported() -> T {
    let def = FootprintDefinition {
        name: "D".into(),
        pads: vec![smd_pad("1", -0.8, 0.0), smd_pad("2", 0.8, 0.0)],
        graphics: vec![
            fab_outline(),
            Graphic::Circle {
                center: Point::new(-0.8, 0.0),
                radius: 0.15,
                width: 0.12,
                fill: "none".into(),
                layer: SILK.into(),
            },
        ],
        ..Default::default()
    };
    let p = fixture_board("diode", "D1", def)?;
    assert!(
        polarity_codes(&p).contains(&"polarity_mark_under_pad"),
        "{:?}",
        polarity_codes(&p)
    );
    Ok(())
}

#[test]
fn a_mark_hidden_under_the_body_is_reported() -> T {
    let def = FootprintDefinition {
        name: "D".into(),
        pads: vec![smd_pad("1", -0.8, 0.0), smd_pad("2", 0.8, 0.0)],
        graphics: vec![
            fab_outline(),
            Graphic::Line {
                start: Point::new(0.0, -0.4),
                end: Point::new(0.0, 0.4),
                width: 0.15,
                layer: SILK.into(),
            },
        ],
        ..Default::default()
    };
    let p = fixture_board("diode", "D1", def)?;
    assert!(
        polarity_codes(&p).contains(&"polarity_mark_under_body"),
        "{:?}",
        polarity_codes(&p)
    );
    Ok(())
}

fn u_shaped_diode_silk_with_cathode_bar() -> Vec<Graphic> {
    let w = 0.12;
    [
        (Point::new(-1.6, 0.6), Point::new(1.0, 0.6)),
        (Point::new(-1.6, -0.6), Point::new(1.0, -0.6)),
        (Point::new(-1.6, 0.6), Point::new(-1.6, -0.6)),
    ]
    .into_iter()
    .map(|(start, end)| Graphic::Line {
        start,
        end,
        width: w,
        layer: SILK.into(),
    })
    .collect()
}

#[test]
fn a_lone_cathode_bar_counts_as_a_polarity_mark() -> T {
    let def = FootprintDefinition {
        name: "D".into(),
        pads: vec![smd_pad("1", -0.8, 0.0), smd_pad("2", 0.8, 0.0)],
        graphics: vec![
            fab_outline(),
            Graphic::Line {
                start: Point::new(-1.6, -0.5),
                end: Point::new(-1.6, 0.5),
                width: 0.15,
                layer: SILK.into(),
            },
        ],
        ..Default::default()
    };
    let p = fixture_board("diode", "D1", def)?;
    assert!(polarity_codes(&p).is_empty(), "{:?}", polarity_codes(&p));
    Ok(())
}

#[test]
fn a_u_shaped_diode_silk_with_a_cathode_bar_passes() -> T {
    let def = FootprintDefinition {
        name: "D".into(),
        pads: vec![smd_pad("1", -0.8, 0.0), smd_pad("2", 0.8, 0.0)],
        graphics: {
            let mut g = vec![fab_outline()];
            g.extend(u_shaped_diode_silk_with_cathode_bar());
            g
        },
        ..Default::default()
    };
    let p = fixture_board("diode", "D1", def)?;
    assert!(polarity_codes(&p).is_empty(), "{:?}", polarity_codes(&p));
    Ok(())
}

fn cathode_filled_triangle(outside_x: f64) -> Graphic {
    Graphic::Polyline {
        points: vec![
            Point::new(outside_x, -0.35),
            Point::new(outside_x, 0.35),
            Point::new(outside_x - 0.35, 0.0),
        ],
        width: 0.1,
        fill: "solid".into(),
        layer: SILK.into(),
    }
}

#[test]
fn a_filled_silk_triangle_counts_as_a_polarity_mark() -> T {
    let def = FootprintDefinition {
        name: "D".into(),
        pads: vec![smd_pad("1", -0.8, 0.0), smd_pad("2", 0.8, 0.0)],
        graphics: vec![fab_outline(), cathode_filled_triangle(-1.6)],
        ..Default::default()
    };
    let p = fixture_board("diode", "D1", def)?;
    assert!(polarity_codes(&p).is_empty(), "{:?}", polarity_codes(&p));
    Ok(())
}

#[test]
fn a_filled_silk_polygon_counts_as_a_polarity_mark() -> T {
    let def = FootprintDefinition {
        name: "D".into(),
        pads: vec![smd_pad("1", -0.8, 0.0), smd_pad("2", 0.8, 0.0)],
        graphics: vec![
            fab_outline(),
            Graphic::Polyline {
                points: vec![
                    Point::new(-1.6, -0.2),
                    Point::new(-1.35, 0.0),
                    Point::new(-1.6, 0.2),
                    Point::new(-1.85, 0.0),
                ],
                width: 0.1,
                fill: "solid".into(),
                layer: SILK.into(),
            },
        ],
        ..Default::default()
    };
    let p = fixture_board("diode", "D1", def)?;
    assert!(polarity_codes(&p).is_empty(), "{:?}", polarity_codes(&p));
    Ok(())
}

#[test]
fn a_filled_silk_triangle_hidden_under_a_pad_is_reported() -> T {
    let def = FootprintDefinition {
        name: "D".into(),
        pads: vec![smd_pad("1", -0.8, 0.0), smd_pad("2", 0.8, 0.0)],
        graphics: vec![fab_outline(), cathode_filled_triangle(-0.8)],
        ..Default::default()
    };
    let p = fixture_board("diode", "D1", def)?;
    assert!(
        polarity_codes(&p).contains(&"polarity_mark_under_pad"),
        "{:?}",
        polarity_codes(&p)
    );
    Ok(())
}

#[test]
fn a_filled_silk_triangle_hidden_under_the_body_is_reported() -> T {
    let def = FootprintDefinition {
        name: "D".into(),
        pads: vec![smd_pad("1", -0.8, 0.0), smd_pad("2", 0.8, 0.0)],
        graphics: vec![
            fab_outline(),
            Graphic::Polyline {
                points: vec![
                    Point::new(-0.35, -0.25),
                    Point::new(-0.35, 0.25),
                    Point::new(0.0, 0.0),
                ],
                width: 0.1,
                fill: "solid".into(),
                layer: SILK.into(),
            },
        ],
        ..Default::default()
    };
    let p = fixture_board("diode", "D1", def)?;
    assert!(
        polarity_codes(&p).contains(&"polarity_mark_under_body"),
        "{:?}",
        polarity_codes(&p)
    );
    Ok(())
}

#[test]
fn a_visible_polarity_mark_passes_the_check() -> T {
    let mut pad1 = smd_pad("1", -0.8, 0.0);
    pad1.shape = "chamfered".into();
    pad1.chamfer = Some(PadChamfer {
        ratio: 0.3,
        corners: ChamferCorners {
            top_left: true,
            top_right: false,
            bottom_left: false,
            bottom_right: false,
        },
    });
    let def = FootprintDefinition {
        name: "D".into(),
        pads: vec![pad1, smd_pad("2", 0.8, 0.0)],
        graphics: vec![fab_outline()],
        ..Default::default()
    };
    let p = fixture_board("diode", "D1", def)?;
    assert!(polarity_codes(&p).is_empty(), "{:?}", polarity_codes(&p));
    Ok(())
}
