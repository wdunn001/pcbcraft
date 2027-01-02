//! Project query, clearance, and schematic helper oracle tests.
use pcbcraft_doc::{
    ArtKind, ArtLayer, ArtShape, BoardText, Component, Footprint, Layer, LibraryFootprint, Net,
    NetClass, NetPairRule, Pad, Project, RuleArea, RuleRegion, SymbolUnitPlacement, Track,
    ViaCovering, ViaKind, component_template, fill::KeepoutKind, symbol_units,
};
use pcbcraft_geom::Point;
use pcbcraft_library::Graphic;
use std::collections::BTreeSet;

type T = Result<(), String>;

#[test]
fn component_unit_placement_and_schematic_views_split_units() -> T {
    let mut c =
        component_template("resistor", 1, "U1".into(), Point::new(1.0, 2.0)).ok_or("template")?;
    c.units.push(SymbolUnitPlacement {
        unit: 2,
        position: Point::new(40.0, 0.0),
        rotation: 90.0,
    });
    let (pos, rot) = c.unit_placement(2).ok_or("unit 2")?;
    assert!((pos.x - 40.0).abs() < 1e-12 && (rot - 90.0).abs() < 1e-12);
    let views = c.schematic_views();
    assert_eq!(views.len(), 2);
    assert!(views.iter().any(|v| v.reference == "U1B"));
    let points = c.drawing_points();
    assert!(!points.is_empty());
    Ok(())
}

#[test]
fn footprint_drawing_points_include_pad_outlines() -> T {
    let mut p = Project::default();
    p.components
        .push(component_template("resistor", 1, "R1".into(), Point::default()).ok_or("template")?);
    let fp = Footprint {
        id: 2,
        component: 1,
        position: Point::default(),
        rotation: 0.0,
        locked: None,
        side: None,
        pads: vec![Pad {
            number: "1".into(),
            offset: Point::default(),
            diameter: 1.0,
            net: None,
            castellated: None,
            geometry: None,
        }],
        preserved: Default::default(),
    };
    let points = fp.drawing_points(&p);
    assert!(!points.is_empty());
    Ok(())
}

fn asymmetric_artwork_fixture(side: Option<Layer>) -> Result<(Project, Footprint), String> {
    let mut project = Project::default();
    project.components.push(Component {
        id: 1,
        reference: "U1".into(),
        value: "TEST".into(),
        library_footprint: Some(LibraryFootprint {
            library: "Test".into(),
            definition: pcbcraft_library::FootprintDefinition {
                name: "ASY".into(),
                graphics: vec![Graphic::Line {
                    start: Point::new(2.0, -0.5),
                    end: Point::new(4.0, 0.5),
                    width: 0.12,
                    layer: "F.SilkS".into(),
                }],
                ..Default::default()
            },
        }),
        ..Default::default()
    });
    let footprint = Footprint {
        id: 2,
        component: 1,
        position: Point::default(),
        rotation: 0.0,
        locked: None,
        side,
        pads: vec![],
        preserved: Default::default(),
    };
    project.board.footprints.push(footprint.clone());
    Ok((project, footprint))
}

fn local_x_bounds(points: &[Point]) -> (f64, f64) {
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    for point in points {
        min_x = min_x.min(point.x);
        max_x = max_x.max(point.x);
    }
    (min_x, max_x)
}

fn world_x_bounds(footprint: &Footprint, points: &[Point]) -> (f64, f64) {
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    for point in points {
        let world = footprint.place(*point);
        min_x = min_x.min(world.x);
        max_x = max_x.max(world.x);
    }
    (min_x, max_x)
}

#[test]
fn top_mounted_drawing_points_unchanged_for_asymmetric_artwork() -> T {
    let (project, footprint) = asymmetric_artwork_fixture(None)?;
    let points = footprint.drawing_points(&project);
    let (min_x, max_x) = local_x_bounds(&points);
    assert!(
        min_x > 1.0 && max_x > min_x,
        "top artwork stays on positive x: min {min_x} max {max_x}"
    );
    Ok(())
}

#[test]
fn bottom_mounted_drawing_points_mirror_asymmetric_artwork() -> T {
    let (project, footprint) = asymmetric_artwork_fixture(Some(Layer::Back))?;
    let points = footprint.drawing_points(&project);
    let (min_x, max_x) = local_x_bounds(&points);
    assert!(
        max_x < -1.0 && min_x < max_x,
        "bottom artwork mirrors to negative x: min {min_x} max {max_x}"
    );
    Ok(())
}

#[test]
fn asymmetric_footprint_extents_differ_by_board_side() -> T {
    let (top_project, top_fp) = asymmetric_artwork_fixture(None)?;
    let (bottom_project, bottom_fp) = asymmetric_artwork_fixture(Some(Layer::Back))?;
    let top_local = local_x_bounds(&top_fp.drawing_points(&top_project));
    let bottom_local = local_x_bounds(&bottom_fp.drawing_points(&bottom_project));
    assert!(
        (top_local.0 + bottom_local.1).abs() < 1e-9 && (top_local.1 + bottom_local.0).abs() < 1e-9,
        "local bounds mirror: top {top_local:?} bottom {bottom_local:?}"
    );
    let top_world = world_x_bounds(&top_fp, &top_fp.drawing_points(&top_project));
    let bottom_world = world_x_bounds(&bottom_fp, &bottom_fp.drawing_points(&bottom_project));
    assert!(
        top_world.0 != bottom_world.0 || top_world.1 != bottom_world.1,
        "world extents differ when the part flips: top {top_world:?} bottom {bottom_world:?}"
    );
    Ok(())
}

#[test]
fn footprint_pad_world_position_rotates_offsets() {
    let pad = Pad {
        number: "1".into(),
        offset: Point::new(2.0, 0.0),
        diameter: 1.0,
        net: None,
        castellated: None,
        geometry: None,
    };
    let fp = Footprint {
        id: 1,
        component: 1,
        position: Point::new(10.0, 5.0),
        rotation: 0.0,
        locked: None,
        side: None,
        pads: vec![pad.clone()],
        preserved: Default::default(),
    };
    let at_zero = fp.pad_world_position(&fp.pads[0]);
    assert!((at_zero.x - 12.0).abs() < 1e-9 && (at_zero.y - 5.0).abs() < 1e-9);
    assert_eq!(fp.pad_position("1"), Some(at_zero));
    assert!(fp.pad_position("missing").is_none());
    let fp180 = Footprint {
        rotation: 180.0,
        ..fp
    };
    let at_180 = fp180.pad_world_position(&fp180.pads[0]);
    assert!((at_180.x - 8.0).abs() < 1e-9 && (at_180.y - 5.0).abs() < 1e-9);
}

#[test]
fn track_curve_and_layer_labels_follow_geometry() -> T {
    let straight = Track {
        id: 0,
        net: 1,
        start: Point::new(0.0, 0.0),
        end: Point::new(2.0, 0.0),
        width: 0.2,
        layer: Layer::Front,
        arc: None,
        preserved: Default::default(),
    };
    assert!(straight.curve().is_none());
    let track = Track {
        id: 1,
        net: 1,
        start: Point::new(0.0, 0.0),
        end: Point::new(2.0, 0.0),
        width: 0.2,
        layer: Layer::Front,
        arc: Some(Point::new(1.0, 1.0)),
        preserved: Default::default(),
    };
    let arc = track.curve().ok_or("midpoint defines an arc")?;
    assert!(arc.length() > track.start.distance(track.end));
    assert_eq!(Layer::Front.index(), 0);
    assert_eq!(Layer::Front.label(), "Top");
    assert_eq!(ViaKind::Buried.label(), "Buried");
    assert_eq!(ViaCovering::Filled.label(), "filled");
    assert_eq!(ArtKind::Mask.label(), "solder mask");
    assert_eq!(KeepoutKind::Pads.label(), "pad");
    Ok(())
}

#[test]
fn art_shape_anchor_is_the_navigation_point() {
    let rect = ArtShape::Rect {
        x: 0.0,
        y: 0.0,
        width: 10.0,
        height: 4.0,
        rotate: 0.0,
    };
    assert_eq!(rect.anchor(), Point::new(5.0, 2.0));
}

#[test]
fn project_net_and_copper_layer_queries() -> T {
    let mut p = Project::default();
    p.nets.push(Net {
        id: 3,
        name: "CLK".into(),
        ..Default::default()
    });
    assert_eq!(p.net_name(3), "CLK");
    assert_eq!(p.net_name(99), "unassigned");
    p.board.layer_records.push(pcbcraft_doc::LayerRecord {
        name: "L1.Cu".into(),
        kind: "copper".into(),
        thickness: 0.035,
        ..Default::default()
    });
    p.board.layer_records.push(pcbcraft_doc::LayerRecord {
        name: "Core".into(),
        kind: "core".into(),
        thickness: 1.0,
        ..Default::default()
    });
    p.board.layer_records.push(pcbcraft_doc::LayerRecord {
        name: "L2.Cu".into(),
        kind: "copper".into(),
        thickness: 0.035,
        ..Default::default()
    });
    let copper: Vec<_> = p.copper_layer_records().collect();
    assert_eq!(copper.len(), 2);
    assert_eq!(p.copper_layers().len(), 2);
    assert_eq!(p.layer_name(Layer::Front), "L1.Cu");
    p.board.tracks.push(Track {
        id: 5,
        net: 1,
        start: Point::default(),
        end: Point::new(1.0, 0.0),
        width: 0.2,
        layer: Layer::Back,
        arc: None,
        preserved: Default::default(),
    });
    assert_eq!(p.max_copper_layer_index_used(), Some(1));
    let reason = p.stack_shrink_blocked_reason(1).ok_or("blocked")?;
    assert!(reason.contains("track"));
    let mut only_front = Project::default();
    only_front.board.tracks.push(Track {
        id: 1,
        net: 1,
        start: Point::default(),
        end: Point::new(1.0, 0.0),
        width: 0.2,
        layer: Layer::Front,
        arc: None,
        preserved: Default::default(),
    });
    assert!(only_front.stack_shrink_blocked_reason(4).is_none());
    Ok(())
}

#[test]
fn net_class_and_rule_overrides() -> T {
    let mut p = Project::default();
    p.nets.push(Net {
        id: 1,
        name: "A".into(),
        ..Default::default()
    });
    p.nets.push(Net {
        id: 2,
        name: "B".into(),
        ..Default::default()
    });
    p.net_classes.push(NetClass {
        id: 10,
        name: "fast".into(),
        clearance: 0.5,
        width: 0.2,
        min_width: None,
        max_width: None,
        target_length: None,
        length_tolerance: None,
        max_stub: None,
        via_diameter: None,
        via_drill: None,
        pair_width: None,
        pair_gap: None,
        nets: vec![1],
        profile: None,
        backdrill: Default::default(),
        current: Default::default(),
        fast: Default::default(),
        impedance_target: Default::default(),
        impedance_tolerance_pct: Default::default(),
        insulation: Default::default(),
        line_structure: Default::default(),
        max_vias: Default::default(),
        reference_layers: Default::default(),
        return_path_rule: Default::default(),
        target_impedance: Default::default(),
        temperature_rise: Default::default(),
        working_voltage: Default::default(),
        corner_radius: Default::default(),
        min_radius: Default::default(),
        rise_time: Default::default(),
        max_length: Default::default(),
    });
    assert_eq!(p.net_class_id(1), Some(10));
    let class = p.net_class(1).ok_or("net 1 is in class 10")?;
    assert!((class.clearance - 0.5).abs() < 1e-12);
    assert!(p.net_class(2).is_none());
    p.rule_severity.insert("short".into(), "warning".into());
    assert_eq!(p.rule_severity("short", "error"), "warning");
    p.rule_severity.insert("note".into(), "info".into());
    assert_eq!(p.rule_severity("note", "warning"), "info");
    assert_eq!(p.rule_severity("open", "error"), "error");
    p.rule_severity.insert("quiet".into(), "off".into());
    assert!(p.rule_disabled("quiet"));
    p.rule_exclusions.insert("short".into(), vec![7, 8]);
    assert!(p.rule_excluded("short", &[7, 8]));
    // Every named object must be on the list; one that is not keeps the finding.
    assert!(p.rule_excluded("short", &[7]));
    assert!(!p.rule_excluded("short", &[7, 9]));
    p.rule_regions.insert(
        "short".into(),
        vec![RuleRegion {
            x: 0.0,
            y: 0.0,
            width: 10.0,
            height: 10.0,
        }],
    );
    p.board.tracks.push(Track {
        id: 7,
        net: 1,
        start: Point::new(1.0, 1.0),
        end: Point::new(2.0, 1.0),
        width: 0.2,
        layer: Layer::Front,
        arc: None,
        preserved: Default::default(),
    });
    assert!(p.rule_region_excluded("short", &[7]));
    let net = 99;
    p.nets.push(Net {
        id: net,
        name: "LONG".into(),
        ..Default::default()
    });
    p.board.tracks.push(Track {
        id: 8,
        net,
        start: Point::new(2.0, 2.0),
        end: Point::new(4.0, 2.0),
        width: 0.2,
        layer: Layer::Front,
        arc: None,
        preserved: Default::default(),
    });
    assert!(
        p.rule_region_excluded("short", &[net]),
        "every track midpoint on the net must sit in the region"
    );
    Ok(())
}

#[test]
fn required_clearance_takes_the_strictest_rule() -> T {
    let mut p = Project::default();
    p.board.clearance = 0.15;
    p.nets.extend([
        Net {
            id: 1,
            name: "A".into(),
            ..Default::default()
        },
        Net {
            id: 2,
            name: "B".into(),
            ..Default::default()
        },
    ]);
    p.net_classes.push(NetClass {
        id: 10,
        name: "wide".into(),
        clearance: 0.4,
        width: 0.2,
        min_width: None,
        max_width: None,
        target_length: None,
        length_tolerance: None,
        max_stub: None,
        via_diameter: None,
        via_drill: None,
        pair_width: None,
        pair_gap: None,
        nets: vec![1],
        profile: None,
        backdrill: Default::default(),
        current: Default::default(),
        fast: Default::default(),
        impedance_target: Default::default(),
        impedance_tolerance_pct: Default::default(),
        insulation: Default::default(),
        line_structure: Default::default(),
        max_vias: Default::default(),
        reference_layers: Default::default(),
        return_path_rule: Default::default(),
        target_impedance: Default::default(),
        temperature_rise: Default::default(),
        working_voltage: Default::default(),
        corner_radius: Default::default(),
        min_radius: Default::default(),
        rise_time: Default::default(),
        max_length: Default::default(),
    });
    assert!((p.required_clearance(1, 2) - 0.4).abs() < 1e-12);
    p.board.pair_rules.push(NetPairRule {
        a: 1,
        b: 2,
        clearance: 0.6,
        profile: Default::default(),
    });
    assert!((p.required_clearance(1, 2) - 0.6).abs() < 1e-12);
    p.board.rule_areas.push(RuleArea {
        id: 1,
        name: None,
        net: None,
        layer: None,
        clearance: 0.9,
        keepout: None,
        max_height: None,
        region: RuleRegion {
            x: 0.0,
            y: 0.0,
            width: 20.0,
            height: 20.0,
        },
        profile: None,
        footprint_ref: Default::default(),
        forbid: Default::default(),
    });
    let at = Point::new(5.0, 5.0);
    assert!(
        (p.required_clearance_at(1, 2, at, at, Layer::Front, Layer::Front) - 0.9).abs() < 1e-12
    );
    Ok(())
}

#[test]
fn object_position_user_layer_and_ids() -> T {
    let mut p = Project::default();
    p.components.push(Component {
        id: 4,
        reference: "R1".into(),
        value: "1k".into(),
        kind: "resistor".into(),
        position: Point::new(3.0, 4.0),
        rotation: 0.0,
        library_symbol: None,
        library_footprint: None,
        fields: vec![],
        sheet: 0,
        pins: vec![],
        units: vec![],
        compliance: Default::default(),
        part: None,
        sourcing: Default::default(),
        instance: Default::default(),
        prototype: Default::default(),
        include_in_bom: true,
        include_in_placement: true,
    });
    assert_eq!(p.object_position(4), Some(Point::new(3.0, 4.0)));
    p.board.user_layers.push(ArtLayer {
        side: Default::default(),
        id: 20,
        name: "Outline".into(),
        kind: ArtKind::Cut,
        dotted: false,
        dot_pitch: 1.0,
        dot_size: 0.5,
        visible: true,
        shapes: vec![ArtShape::Line {
            start: Point::new(1.0, 2.0),
            end: Point::new(3.0, 4.0),
        }],
    });
    assert!(p.user_layer(20).is_some());
    p.board.texts.push(BoardText {
        id: 30,
        text: "rev A".into(),
        position: Point::new(1.0, 1.0),
        size: 1.0,
        layer: Layer::Front,
        rotation: 0.0,
        component: None,
    });
    let ids: BTreeSet<_> = p.ids().collect();
    assert!(ids.contains(&4) && ids.contains(&20) && ids.contains(&30));
    Ok(())
}

#[test]
fn symbol_units_collects_pin_and_graphic_units() -> T {
    let symbol = pcbcraft_library::read_symbols(include_str!(
        "../../library/tests/fixtures/device.kicad_sym"
    ))
    .map_err(|e| e.to_string())?
    .into_iter()
    .find(|s| s.name == "R")
    .ok_or("missing R")?;
    let units = symbol_units(&symbol)?;
    assert!(units.contains(&1));
    Ok(())
}
