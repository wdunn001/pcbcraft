//! Polarity mark visibility on placed polarised parts.
//! `drc` calls it once per footprint. It reads library graphics and placed pads.
//!
//! # Rules
//! - Pin 1 dots, cathode bars, positive silk, filled silk shapes and chamfered pads count as marks.
//! - Chamfered pads are visible marks; only silk geometry is checked for cover.
//! - Silk marks hidden under a pad opening or under the fabrication body report.
//! - Resistors, inductors, connectors and other non-polarised kinds are skipped.
//! - Capacitors are checked when `+`/`-` pin names or footprint text shows polarisation.
//! - Footprint text that says non polar, unpolarised, bipolar or bi-polar skips the capacitor even when a polar keyword appears as a substring.
//!
//! # Dependencies
//! - crates/doc/src/lib.rs (`Component`, `Footprint`, `Pad`, `Project`)
//! - crates/library/src/lib.rs (`FootprintDefinition`, `Graphic`)
use super::{Finding, FindingMarkers};
use pcbcraft_doc::{Component, Footprint, Layer, Project};
use pcbcraft_geom::{Point, point_in_polygon, segment_distance};
use pcbcraft_library::{FootprintDefinition, Graphic};

const SILK_LAYER: &str = "F.SilkS";
const FAB_LAYER: &str = "F.Fab";
const BODY_INSET_MM: f64 = 0.05;
const SEG_EPS: f64 = 1e-9;

#[derive(Clone)]
enum SilkCheck {
    Segment(Point, Point),
    Center(Point),
    Filled(Vec<Point>),
}

fn is_silk_layer(layer: &str) -> bool {
    layer == SILK_LAYER || layer == "B.SilkS"
}

fn to_world(f: &Footprint, p: Point) -> Point {
    let local = if f.board_side() == Layer::Back {
        Point::new(-p.x, p.y)
    } else {
        p
    };
    f.place(local)
}

fn pin_names_show_polarity(component: &Component) -> bool {
    component.pins.iter().any(|pin| {
        let name = pin.name.trim().to_ascii_lowercase();
        matches!(name.as_str(), "+" | "-" | "anode" | "cathode")
    })
}

fn footprint_text_explicitly_non_polar(text: &str) -> bool {
    [
        "unpolarised",
        "unpolarized",
        "non-polar",
        "non polar",
        "nonpolar",
        "non-polarised",
        "non polarised",
        "non-polarized",
        "non polarized",
        "nonpolarised",
        "nonpolarized",
        "bipolar",
        "bi-polar",
    ]
    .iter()
    .any(|needle| text.contains(needle))
}

fn footprint_text_show_polar_cap(def: &FootprintDefinition) -> bool {
    let text = format!("{} {}", def.keywords, def.description).to_ascii_lowercase();
    if footprint_text_explicitly_non_polar(&text) {
        return false;
    }
    [
        "electrolytic",
        "tantalum",
        "polarised",
        "polarized",
        "polar capacitor",
        "polar cap",
    ]
    .iter()
    .any(|needle| text.contains(needle))
}

fn capacitor_is_polarised(component: &Component, def: &FootprintDefinition) -> bool {
    pin_names_show_polarity(component) || footprint_text_show_polar_cap(def)
}

fn part_needs_polarity_mark(component: &Component, def: &FootprintDefinition) -> bool {
    match component.kind.as_str() {
        "diode" | "led" | "transistor" | "mosfet" => true,
        "capacitor" => capacitor_is_polarised(component, def),
        _ => false,
    }
}

fn pin1_mark_present(def: &FootprintDefinition) -> bool {
    for pad in &def.pads {
        if pad.number == "1" && pad.chamfer.is_some() {
            return true;
        }
    }
    let pad1 = def.pads.iter().find(|p| p.number.trim() == "1");
    for graphic in &def.graphics {
        let Graphic::Circle {
            center,
            radius,
            layer,
            ..
        } = graphic
        else {
            continue;
        };
        if !is_silk_layer(layer) || *radius <= 0.05 || *radius >= 2.0 {
            continue;
        }
        if center.x <= 0.0 && center.y <= 0.0 {
            return true;
        }
        if let Some(pad1) = pad1 {
            let reach = pad1.size.x.max(pad1.size.y) + 1.5;
            let dx = center.x - pad1.position.x;
            let dy = center.y - pad1.position.y;
            let d1_sq = dx * dx + dy * dy;
            if d1_sq <= reach * reach {
                let nearer_pad1 = def.pads.iter().all(|pad| {
                    if pad.number.trim() == "1" {
                        return true;
                    }
                    let pdx = center.x - pad.position.x;
                    let pdy = center.y - pad.position.y;
                    pdx * pdx + pdy * pdy >= d1_sq - 1e-12
                });
                if nearer_pad1 {
                    return true;
                }
            }
        }
    }
    false
}

fn is_solid_fill(fill: &str) -> bool {
    fill == "solid"
}

fn closed_polyline_ring(points: &[Point]) -> Vec<Point> {
    if points.len() < 3 {
        return vec![];
    }
    let mut ring = points.to_vec();
    let first = ring[0];
    let last = ring[ring.len() - 1];
    if (first.x - last.x).abs() < SEG_EPS && (first.y - last.y).abs() < SEG_EPS {
        ring.pop();
    }
    if ring.len() >= 3 { ring } else { vec![] }
}

fn filled_silk_shapes(def: &FootprintDefinition) -> Vec<Vec<Point>> {
    let mut out = vec![];
    for graphic in &def.graphics {
        match graphic {
            Graphic::Polyline {
                points,
                fill,
                layer,
                ..
            } if is_silk_layer(layer) && is_solid_fill(fill) => {
                let ring = closed_polyline_ring(points);
                if ring.len() >= 3 {
                    out.push(ring);
                }
            }
            Graphic::Rectangle {
                start,
                end,
                fill,
                layer,
                ..
            } if is_silk_layer(layer) && is_solid_fill(fill) => {
                let min = Point::new(start.x.min(end.x), start.y.min(end.y));
                let max = Point::new(start.x.max(end.x), start.y.max(end.y));
                out.push(vec![
                    min,
                    Point::new(max.x, min.y),
                    max,
                    Point::new(min.x, max.y),
                ]);
            }
            _ => {}
        }
    }
    out
}

fn silk_lines(def: &FootprintDefinition) -> Vec<(Point, Point)> {
    def.graphics
        .iter()
        .filter_map(|g| {
            let Graphic::Line {
                start, end, layer, ..
            } = g
            else {
                return None;
            };
            is_silk_layer(layer).then_some((*start, *end))
        })
        .collect()
}

fn silk_bbox(lines: &[(Point, Point)]) -> Option<(Point, Point)> {
    if lines.is_empty() {
        return None;
    }
    let mut min = lines[0].0;
    let mut max = lines[0].0;
    for (a, b) in lines {
        for p in [*a, *b] {
            min = Point::new(min.x.min(p.x), min.y.min(p.y));
            max = Point::new(max.x.max(p.x), max.y.max(p.y));
        }
    }
    Some((min, max))
}

fn is_vertical_bar(a: Point, b: Point) -> bool {
    let dx = (b.x - a.x).abs();
    let dy = (b.y - a.y).abs();
    dy >= 0.3 && dx < dy * 0.15
}

fn full_height_vertical_on_bbox_edge(
    a: Point,
    b: Point,
    bbox_min: Point,
    bbox_max: Point,
) -> Option<bool> {
    if !is_vertical_bar(a, b) {
        return None;
    }
    let dy = (b.y - a.y).abs();
    let height = bbox_max.y - bbox_min.y;
    if height < 0.3 || dy < height * 0.85 {
        return None;
    }
    let x = (a.x + b.x) / 2.0;
    if (x - bbox_min.x).abs() <= 0.08 {
        return Some(true);
    }
    if (x - bbox_max.x).abs() <= 0.08 {
        return Some(false);
    }
    None
}

fn opposing_package_outline_vertical(
    on_left: bool,
    lines: &[(Point, Point)],
    bbox_min: Point,
    bbox_max: Point,
) -> bool {
    if bbox_max.x - bbox_min.x < 0.15 {
        return false;
    }
    lines.iter().any(|(a, b)| {
        full_height_vertical_on_bbox_edge(*a, *b, bbox_min, bbox_max) == Some(!on_left)
    })
}

fn is_package_outline_vertical_edge(
    a: Point,
    b: Point,
    lines: &[(Point, Point)],
    bbox_min: Point,
    bbox_max: Point,
) -> bool {
    let Some(on_left) = full_height_vertical_on_bbox_edge(a, b, bbox_min, bbox_max) else {
        return false;
    };
    opposing_package_outline_vertical(on_left, lines, bbox_min, bbox_max)
}

fn cathode_bar_segments(def: &FootprintDefinition) -> Vec<(Point, Point)> {
    let lines = silk_lines(def);
    let Some((bbox_min, bbox_max)) = silk_bbox(&lines) else {
        return vec![];
    };
    lines
        .iter()
        .copied()
        .filter(|(a, b)| {
            is_vertical_bar(*a, *b)
                && !is_package_outline_vertical_edge(*a, *b, &lines, bbox_min, bbox_max)
        })
        .collect()
}

fn segments_form_plus_sign(a: (Point, Point), b: (Point, Point)) -> bool {
    let (a0, a1) = a;
    let (b0, b1) = b;
    let dxa = a1.x - a0.x;
    let dya = a1.y - a0.y;
    let dxb = b1.x - b0.x;
    let dyb = b1.y - b0.y;
    let ax = dxa.abs();
    let ay = dya.abs();
    let bx = dxb.abs();
    let by = dyb.abs();
    if !((ax > ay && bx < by) || (ay > ax && by < bx)) {
        return false;
    }
    let denom = dxa * dyb - dya * dxb;
    if denom.abs() < SEG_EPS {
        return false;
    }
    let t = ((b0.x - a0.x) * dyb - (b0.y - a0.y) * dxb) / denom;
    let u = ((b0.x - a0.x) * dya - (b0.y - a0.y) * dxa) / denom;
    const MIN_IN: f64 = 0.12;
    const MAX_IN: f64 = 0.88;
    (MIN_IN..=MAX_IN).contains(&t) && (MIN_IN..=MAX_IN).contains(&u)
}

fn plus_mark_segments(def: &FootprintDefinition) -> Vec<(Point, Point)> {
    let lines = silk_lines(def);
    for i in 0..lines.len() {
        for j in (i + 1)..lines.len() {
            if segments_form_plus_sign(lines[i], lines[j]) {
                return vec![lines[i], lines[j]];
            }
        }
    }
    vec![]
}

fn has_polarity_mark(def: &FootprintDefinition) -> bool {
    if def.pads.iter().any(|p| p.chamfer.is_some()) {
        return true;
    }
    pin1_mark_present(def)
        || !plus_mark_segments(def).is_empty()
        || !cathode_bar_segments(def).is_empty()
        || !filled_silk_shapes(def).is_empty()
}

fn fab_inner(def: &FootprintDefinition) -> Option<(Point, Point)> {
    for graphic in &def.graphics {
        if let Graphic::Rectangle {
            start, end, layer, ..
        } = graphic
            && layer == FAB_LAYER
        {
            let min = Point::new(start.x.min(end.x), start.y.min(end.y));
            let max = Point::new(start.x.max(end.x), start.y.max(end.y));
            let inner_min = Point::new(min.x + BODY_INSET_MM, min.y + BODY_INSET_MM);
            let inner_max = Point::new(max.x - BODY_INSET_MM, max.y - BODY_INSET_MM);
            if inner_min.x < inner_max.x && inner_min.y < inner_max.y {
                return Some((inner_min, inner_max));
            }
        }
    }
    None
}

fn point_in_rect(p: Point, min: Point, max: Point) -> bool {
    p.x >= min.x && p.x <= max.x && p.y >= min.y && p.y <= max.y
}

fn silk_checks(def: &FootprintDefinition) -> Vec<SilkCheck> {
    let mut checks = vec![];
    if pin1_mark_present(def) && def.pads.iter().all(|p| p.chamfer.is_none()) {
        for graphic in &def.graphics {
            let Graphic::Circle {
                center,
                radius,
                layer,
                ..
            } = graphic
            else {
                continue;
            };
            if is_silk_layer(layer) && *radius > 0.05 && *radius < 2.0 {
                checks.push(SilkCheck::Center(*center));
            }
        }
    }
    for (a, b) in cathode_bar_segments(def)
        .into_iter()
        .chain(plus_mark_segments(def))
    {
        checks.push(SilkCheck::Segment(a, b));
    }
    for ring in filled_silk_shapes(def) {
        checks.push(SilkCheck::Filled(ring));
    }
    checks
}

fn segment_hidden_by_pad(f: &Footprint, a: Point, b: Point, pad_outline: &[Point]) -> bool {
    if pad_outline.is_empty() {
        return false;
    }
    let wa = to_world(f, a);
    let wb = to_world(f, b);
    let world: Vec<Point> = pad_outline.iter().map(|p| f.place(*p)).collect();
    if point_in_polygon(wa, &world) || point_in_polygon(wb, &world) {
        return true;
    }
    let mid = Point::new((wa.x + wb.x) / 2.0, (wa.y + wb.y) / 2.0);
    if point_in_polygon(mid, &world) {
        return true;
    }
    world
        .windows(2)
        .any(|edge| segment_distance(wa, wb, edge[0], edge[1]) <= SEG_EPS)
}

fn center_hidden_by_pad(f: &Footprint, center: Point, pad_outline: &[Point]) -> bool {
    let wc = to_world(f, center);
    let world: Vec<Point> = pad_outline.iter().map(|p| f.place(*p)).collect();
    point_in_polygon(wc, &world)
}

fn filled_hidden_by_pad(f: &Footprint, ring: &[Point], pad_outline: &[Point]) -> bool {
    if pad_outline.is_empty() || ring.is_empty() {
        return false;
    }
    let world: Vec<Point> = pad_outline.iter().map(|p| f.place(*p)).collect();
    ring.iter()
        .map(|p| to_world(f, *p))
        .all(|p| point_in_polygon(p, &world))
}

fn silk_hidden_under_body(def: &FootprintDefinition, check: &SilkCheck) -> bool {
    let Some((inner_min, inner_max)) = fab_inner(def) else {
        return false;
    };
    match check {
        SilkCheck::Segment(a, b) => {
            point_in_rect(*a, inner_min, inner_max) && point_in_rect(*b, inner_min, inner_max)
        }
        SilkCheck::Center(c) => point_in_rect(*c, inner_min, inner_max),
        SilkCheck::Filled(ring) => {
            !ring.is_empty() && ring.iter().all(|p| point_in_rect(*p, inner_min, inner_max))
        }
    }
}

fn silk_hidden_under_pad(f: &Footprint, check: &SilkCheck) -> bool {
    for pad in &f.pads {
        let outline = pad.outline_points();
        if outline.len() < 3 {
            continue;
        }
        let hidden = match check {
            SilkCheck::Segment(a, b) => segment_hidden_by_pad(f, *a, *b, &outline),
            SilkCheck::Center(c) => center_hidden_by_pad(f, *c, &outline),
            SilkCheck::Filled(ring) => filled_hidden_by_pad(f, ring, &outline),
        };
        if hidden {
            return true;
        }
    }
    false
}

fn only_chamfer_mark(def: &FootprintDefinition) -> bool {
    def.pads.iter().any(|p| p.chamfer.is_some()) && silk_checks(def).is_empty()
}

/// Findings for missing or obscured polarity marks on placed parts.
pub(crate) fn polarity_mark_findings(project: &Project) -> Vec<Finding> {
    let mut result = vec![];
    for f in &project.board.footprints {
        let Some(component) = project.component(f.component) else {
            continue;
        };
        let Some(library) = component.library_footprint.as_ref() else {
            continue;
        };
        let def = &library.definition;
        if !part_needs_polarity_mark(component, def) {
            continue;
        }
        let reference = component.reference.clone();
        let footprint_id = f.id;
        if !has_polarity_mark(def) {
            result.push(Finding {
                code: "polarity_mark_missing",
                severity: project.rule_severity("polarity_mark_missing", "warning"),
                message: format!(
                    "{reference} is polarised but has no pin 1, cathode or positive mark on the footprint"
                ),
                objects: vec![footprint_id, component.id],
                hint: Some(
                    "Add a silk dot, a filled silk shape, a cathode bar, a plus sign or a chamfered polarity pad"
                        .into(),
                ),
                markers: FindingMarkers::default(),
            });
            continue;
        }
        if only_chamfer_mark(def) {
            continue;
        }
        for check in silk_checks(def) {
            if silk_hidden_under_pad(f, &check) {
                result.push(Finding {
                    code: "polarity_mark_under_pad",
                    severity: project.rule_severity("polarity_mark_under_pad", "warning"),
                    message: format!("{reference} has a polarity mark hidden under a pad opening"),
                    objects: vec![footprint_id, component.id],
                    hint: Some(
                        "Move the silk mark clear of the pad or rely on a chamfered pad".into(),
                    ),
                    markers: FindingMarkers::default(),
                });
                break;
            }
            if silk_hidden_under_body(def, &check) {
                result.push(Finding {
                    code: "polarity_mark_under_body",
                    severity: project.rule_severity("polarity_mark_under_body", "warning"),
                    message: format!(
                        "{reference} has a polarity mark hidden under the package body"
                    ),
                    objects: vec![footprint_id, component.id],
                    hint: Some("Draw the mark outside the fabrication body outline on silk".into()),
                    markers: FindingMarkers::default(),
                });
                break;
            }
        }
    }
    result
}
