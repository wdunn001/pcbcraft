//! `thermal_imbalance`: small two-pad parts whose pads see very different copper width.
//!
//! # Rules
//! - Only surface footprints with exactly two pads, both surface mount, on the
//!   part side. Pad-line span must stay within the 1206-class land envelope (includes pad overhang).
//! - Per pad, on its copper layer: sum track widths that touch the pad, plus
//!   solid pour credit or thermal spoke width when poured copper covers the pad.
//! - One warning when the heavier connection is several times the lighter one.
//! - Code `thermal_imbalance`, default severity `warning` through
//!   `Project::rule_severity`. Objects are the footprint id.
//!
//! # Dependencies
//! - crates/rules/src/lib.rs (`copper`, `touching`)
//! - crates/doc/src/fill.rs (`zone_fill`)
//!
//! # Do not
//! - Report through-hole or multi-pad packages here.
//! - Filter by `rule_disabled`; `drc` does that for every code.
use super::{Finding, FindingMarkers, copper, touching};
use pcbcraft_doc::{Footprint, Layer, Pad, Project, ZoneConnect};
use pcbcraft_geom::Point;

/// Pad-line span limit for two-pad 1206-class chips; nominal generated 3.2 mm body lands reach about 4.56 mm.
const SMALL_CHIP_MAX_MM: f64 = 4.6;
/// Width ratio between pad connections that raises a warning.
const CONNECTION_RATIO: f64 = 5.0;

/// DRC findings for uneven thermal connections on small two-pad footprints.
pub(crate) fn thermal_imbalance_findings(project: &Project) -> Vec<Finding> {
    let items = copper(project);
    let mut result = Vec::new();
    for footprint in &project.board.footprints {
        let Some(reference) = project
            .component(footprint.component)
            .map(|c| c.reference.clone())
        else {
            continue;
        };
        if !small_two_pad_smd(footprint) {
            continue;
        }
        let [pad_a, pad_b] = pair_pads(footprint);
        let Some((w_a, layer_a)) = pad_connection_width(project, footprint, pad_a, &items) else {
            continue;
        };
        let Some((w_b, _)) = pad_connection_width(project, footprint, pad_b, &items) else {
            continue;
        };
        if layer_a != project.face_layer(footprint.pad_layer(pad_b)) {
            continue;
        }
        let (light, heavy, light_no, heavy_no) = if w_a <= w_b {
            (w_a, w_b, &pad_a.number, &pad_b.number)
        } else {
            (w_b, w_a, &pad_b.number, &pad_a.number)
        };
        if light <= 0.0 || heavy / light < CONNECTION_RATIO {
            continue;
        }
        result.push(Finding {
            code: "thermal_imbalance",
            severity: project.rule_severity("thermal_imbalance", "warning"),
            message: format!(
                "{reference} pad {heavy_no} has much more joined copper than pad {light_no}, which can lift during soldering; balance tracks or thermals"
            ),
            objects: vec![footprint.id],
            hint: None,
            markers: FindingMarkers::default(),
        });
    }
    result
}

fn pair_pads(footprint: &Footprint) -> [&Pad; 2] {
    let a = &footprint.pads[0];
    let b = &footprint.pads[1];
    [a, b]
}

fn small_two_pad_smd(footprint: &Footprint) -> bool {
    if footprint.pads.len() != 2 {
        return false;
    }
    if !footprint.pads.iter().all(smd_pad) {
        return false;
    }
    body_span_mm(footprint) <= SMALL_CHIP_MAX_MM
}

fn smd_pad(pad: &Pad) -> bool {
    pad.geometry.as_ref().is_some_and(|g| g.pad_type == "smd")
}

/// Pad-centre gap plus the larger pad extent projected onto the axis through both centres.
fn body_span_mm(footprint: &Footprint) -> f64 {
    let a = footprint.pad_world_position(&footprint.pads[0]);
    let b = footprint.pad_world_position(&footprint.pads[1]);
    let centre_gap = a.distance(b);
    if centre_gap <= 0.0 {
        return f64::INFINITY;
    }
    let local_a = footprint.unplace(a);
    let local_b = footprint.unplace(b);
    let axis = Point::new(local_b.x - local_a.x, local_b.y - local_a.y);
    let unit = Point::new(axis.x / centre_gap, axis.y / centre_gap);
    let mut extent = 0.0f64;
    for pad in &footprint.pads {
        extent = extent.max(pad_extent_along_axis(unit, pad));
    }
    centre_gap + extent
}

fn pad_extent_along_axis(unit: Point, pad: &Pad) -> f64 {
    let (w, h) = pad_size_mm(pad);
    let rotation = pad
        .geometry
        .as_ref()
        .map(|g| g.rotation)
        .unwrap_or(0.0)
        .to_radians();
    let (sin, cos) = rotation.sin_cos();
    let axis_x = cos;
    let axis_y = sin;
    let ortho_x = -sin;
    let ortho_y = cos;
    let along_width = unit.x * axis_x + unit.y * axis_y;
    let along_height = unit.x * ortho_x + unit.y * ortho_y;
    along_width.abs() * w + along_height.abs() * h
}

fn pad_size_mm(pad: &Pad) -> (f64, f64) {
    pad.geometry
        .as_ref()
        .map_or((pad.diameter, pad.diameter), |g| (g.size.x, g.size.y))
}

fn same_point(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() < 1e-6 && (a.y - b.y).abs() < 1e-6
}

fn pad_copper<'a>(
    items: &'a [super::Copper],
    footprint: &Footprint,
    pad: &Pad,
    layer: Layer,
) -> Option<&'a super::Copper> {
    let at = footprint.pad_world_position(pad);
    items
        .iter()
        .find(|c| c.pad && c.id == footprint.id && c.layer == layer && same_point(c.start, at))
}

fn track_width_sum(
    project: &Project,
    footprint: &Footprint,
    pad: &Pad,
    layer: Layer,
    items: &[super::Copper],
) -> f64 {
    let Some(pad_item) = pad_copper(items, footprint, pad, layer) else {
        return 0.0;
    };
    let net = pad.net.unwrap_or(0);
    let mut sum = 0.0;
    for track in &project.board.tracks {
        if track.layer != layer || track.net != net {
            continue;
        }
        let Some(track_item) = items.iter().find(|c| c.id == track.id) else {
            continue;
        };
        if touching(pad_item, track_item) {
            sum += track.width;
        }
    }
    sum
}

fn pour_width(
    project: &Project,
    footprint: &Footprint,
    pad: &Pad,
    layer: Layer,
) -> Result<f64, String> {
    let net = pad.net.unwrap_or(0);
    if net == 0 {
        return Ok(0.0);
    }
    let at = footprint.pad_world_position(pad);
    let mut sum = 0.0;
    for zone in project
        .board
        .zones
        .iter()
        .filter(|z| z.filled && z.layer == layer && z.net == net)
    {
        let settings = zone.pour_settings();
        if settings.pad_connect == ZoneConnect::None {
            continue;
        }
        let fill = pcbcraft_doc::zone_fill(project, zone)?;
        if !fill.contains(at) {
            continue;
        }
        match settings.pad_connect {
            ZoneConnect::Solid => {
                let (w, h) = pad_size_mm(pad);
                sum += w.max(h);
            }
            ZoneConnect::Relief => {
                sum += f64::from(settings.spokes) * settings.spoke_width;
            }
            ZoneConnect::None => {}
        }
    }
    Ok(sum)
}

fn pad_connection_width(
    project: &Project,
    footprint: &Footprint,
    pad: &Pad,
    items: &[super::Copper],
) -> Option<(f64, Layer)> {
    if !footprint.pad_on_copper(pad, project.face_layer(footprint.pad_layer(pad))) {
        return None;
    }
    let layer = project.face_layer(footprint.pad_layer(pad));
    let tracks = track_width_sum(project, footprint, pad, layer, items);
    let pours = pour_width(project, footprint, pad, layer).ok()?;
    if tracks + pours <= 0.0 {
        return None;
    }
    Some((tracks + pours, layer))
}

#[cfg(test)]
mod tests {
    use super::{body_span_mm, pad_extent_along_axis, pad_size_mm};
    use pcbcraft_doc::{Footprint, Pad};
    use pcbcraft_geom::Point;
    use pcbcraft_library::FootprintPad;

    fn smd_board_pad(number: &str, x: f64, w: f64, h: f64) -> Pad {
        Pad {
            number: number.into(),
            offset: Point::new(x, 0.0),
            diameter: w.min(h),
            net: Some(1),
            castellated: None,
            geometry: Some(FootprintPad {
                number: number.into(),
                shape: "rect".into(),
                pad_type: "smd".into(),
                position: Point::new(x, 0.0),
                rotation: 0.0,
                size: Point::new(w, h),
                layers: vec!["F.Cu".into()],
                drill: None,
                roundrect_ratio: None,
                chamfer: None,
                polygon: vec![],
                raw_source: String::new(),
            }),
        }
    }

    fn two_pad_footprint(pads: [Pad; 2]) -> Footprint {
        Footprint {
            id: 1,
            component: 1,
            position: Point::default(),
            rotation: 0.0,
            locked: None,
            side: None,
            pads: pads.to_vec(),
            preserved: Default::default(),
        }
    }

    #[test]
    fn span_uses_pad_size_along_line_between_pad_centres() {
        let narrow_axis = two_pad_footprint([
            smd_board_pad("1", -1.0, 0.5, 4.0),
            smd_board_pad("2", 1.0, 0.5, 4.0),
        ]);
        let along_line = pad_extent_along_axis(Point::new(1.0, 0.0), &narrow_axis.pads[0]);
        assert!(
            along_line < 1.0,
            "long pad side across the body should not count along the pad line: {along_line}"
        );
        assert!(
            body_span_mm(&narrow_axis) < 3.5,
            "projected span should treat the part as small: {}",
            body_span_mm(&narrow_axis)
        );
        let generated_1206 = two_pad_footprint([
            smd_board_pad("1", -1.46, 1.64, 1.792),
            smd_board_pad("2", 1.46, 1.64, 1.792),
        ]);
        let span_1206 = body_span_mm(&generated_1206);
        assert!(
            span_1206 <= super::SMALL_CHIP_MAX_MM,
            "generated 1206 lands along the pad axis should fit the small envelope: {span_1206}"
        );
        let (w, h) = pad_size_mm(&generated_1206.pads[0]);
        let old_style = generated_1206
            .pad_world_position(&generated_1206.pads[0])
            .distance(generated_1206.pad_world_position(&generated_1206.pads[1]))
            + w.max(h);
        assert!(
            old_style > super::SMALL_CHIP_MAX_MM,
            "longest pad side over-counts generated 1206 lands: {old_style}"
        );
    }
}
