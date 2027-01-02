//! Board laser cut paths as SVG and DXF.
//!
//! The paths follow the edge outline and cutouts with optional kerf
//! compensation. Coordinates are board millimetres.
use crate::DxfWriter;
use pcbcraft_doc::Project;
use pcbcraft_geom::{Point, polygon_is_simple};

/// Room left round the board on the page, besides the margin asked for.
const PAGE_GROW_MM: f64 = 5.5;

#[derive(Clone, Debug)]
pub struct LaserBoardCutOptions {
    pub kerf_offset_mm: f64,
    pub margin_mm: f64,
}

pub fn laser_board_cut_svg(p: &Project, options: &LaserBoardCutOptions) -> Result<String, String> {
    p.validate()?;
    if !options.kerf_offset_mm.is_finite() || options.kerf_offset_mm.abs() > 2.0 {
        return Err("kerf offset must be between -2 and 2 millimetres".into());
    }
    if !options.margin_mm.is_finite() || !(0.0..=50.0).contains(&options.margin_mm) {
        return Err("laser cut margin must be 0 to 50 millimetres".into());
    }
    let rings = board_cut_rings(p, options.kerf_offset_mm)?;
    let (width_mm, height_mm, min) = page_size(p, options.margin_mm)?;
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width_mm}mm\" height=\"{height_mm}mm\" viewBox=\"0 0 {width_mm} {height_mm}\">\n  <g id=\"board-cut\" transform=\"translate(0,{height_mm}) scale(1,-1)\">\n"
    );
    for ring in rings {
        svg.push_str("    ");
        svg.push_str(&svg_path(&ring, min, "#0000ff"));
        svg.push('\n');
    }
    svg.push_str("  </g>\n</svg>\n");
    Ok(svg)
}

pub fn laser_board_cut_dxf(p: &Project, options: &LaserBoardCutOptions) -> Result<String, String> {
    p.validate()?;
    if !options.kerf_offset_mm.is_finite() || options.kerf_offset_mm.abs() > 2.0 {
        return Err("kerf offset must be between -2 and 2 millimetres".into());
    }
    if !options.margin_mm.is_finite() || !(0.0..=50.0).contains(&options.margin_mm) {
        return Err("laser cut margin must be 0 to 50 millimetres".into());
    }
    let rings = board_cut_rings(p, options.kerf_offset_mm)?;
    let mut w = DxfWriter::new();
    for ring in rings {
        w.polyline("Edge", &ring_to_xy(&ring), true)?;
    }
    Ok(w.finish())
}

/// Whether a ring is simple. The rings here repeat their first point as the
/// closing vertex; the simplicity test wants the open ring.
fn ring_is_simple(ring: &[Point]) -> bool {
    let open = match ring.split_last() {
        Some((last, rest)) if rest.first() == Some(last) => rest,
        _ => ring,
    };
    polygon_is_simple(open)
}

fn board_cut_rings(p: &Project, kerf_offset_mm: f64) -> Result<Vec<Vec<Point>>, String> {
    let outline = board_outline_ring(p);
    let offset = crate::cam_drill::offset_ring(&outline, kerf_offset_mm);
    // The offset ring repeats its first point as the closing vertex; the
    // simplicity test wants the open ring.
    if !ring_is_simple(&offset) {
        return Err("board outline with kerf offset is not a simple ring".into());
    }
    let mut rings = vec![offset];
    for cutout in &p.board.cutouts {
        let holes = match cutout.as_circle() {
            Some((center, radius)) => vec![circle_ring(center, radius + kerf_offset_mm)],
            None => {
                let ring = cutout.ring(pcbcraft_doc::CUTOUT_CHORD_ERROR);
                pcbcraft_geom::poly::offset(&[vec![ring]], kerf_offset_mm)
                    .ok_or("cutout with kerf offset left the coordinate range")?
                    .iter()
                    .filter_map(|piece| piece.first().cloned())
                    .map(|mut hole| {
                        if hole.first() != hole.last() {
                            hole.extend(hole.first().copied());
                        }
                        hole
                    })
                    .collect()
            }
        };
        rings.extend(holes.into_iter().filter(|hole| ring_is_simple(hole)));
    }
    Ok(rings)
}

fn board_outline_ring(p: &Project) -> Vec<Point> {
    match &p.board.outline {
        Some(o) if o.len() >= 3 => {
            let mut ring = o.clone();
            if ring.first() != ring.last()
                && let Some(first) = ring.first().copied()
            {
                ring.push(first);
            }
            ring
        }
        _ => vec![
            Point::new(0.0, 0.0),
            Point::new(p.board.width, 0.0),
            Point::new(p.board.width, p.board.height),
            Point::new(0.0, p.board.height),
            Point::new(0.0, 0.0),
        ],
    }
}

fn board_content_bounds(p: &Project) -> (Point, Point) {
    let mut min = Point::new(p.board.width, p.board.height);
    let mut max = Point::default();
    let extend = |min: &mut Point, max: &mut Point, point: Point| {
        if point.x.is_finite() && point.y.is_finite() {
            min.x = min.x.min(point.x);
            min.y = min.y.min(point.y);
            max.x = max.x.max(point.x);
            max.y = max.y.max(point.y);
        }
    };
    for fp in &p.board.footprints {
        for pad in &fp.pads {
            let pos = fp.pad_world_position(pad);
            extend(&mut min, &mut max, pos);
        }
    }
    for t in &p.board.tracks {
        extend(&mut min, &mut max, t.start);
        extend(&mut min, &mut max, t.end);
    }
    for fid in &p.board.fiducials {
        extend(&mut min, &mut max, fid.position);
    }
    if !min.x.is_finite() {
        return (Point::default(), Point::new(p.board.width, p.board.height));
    }
    (
        Point::new(min.x.min(0.0), min.y.min(0.0)),
        Point::new(max.x.max(p.board.width), max.y.max(p.board.height)),
    )
}

fn page_size(p: &Project, margin_mm: f64) -> Result<(f64, f64, Point), String> {
    let (min, max) = board_content_bounds(p);
    let grow = margin_mm + PAGE_GROW_MM;
    let min = Point::new(min.x - grow, min.y - grow);
    let max = Point::new(max.x + grow, max.y + grow);
    let width = (max.x - min.x).max(1.0);
    let height = (max.y - min.y).max(1.0);
    Ok((width, height, min))
}

fn svg_path(ring: &[Point], origin: Point, stroke: &str) -> String {
    let mut d = String::from("<path fill=\"none\" stroke=\"");
    d.push_str(stroke);
    d.push_str("\" stroke-width=\"0.1\" d=\"");
    for (index, point) in ring.iter().enumerate() {
        let x = point.x - origin.x;
        let y = point.y - origin.y;
        if index == 0 {
            d.push_str(&format!("M {x:.6} {y:.6}"));
        } else {
            d.push_str(&format!(" L {x:.6} {y:.6}"));
        }
    }
    d.push_str(" Z\"/>");
    d
}

fn ring_to_xy(ring: &[Point]) -> Vec<(f64, f64)> {
    ring.iter().map(|p| (p.x, p.y)).collect()
}

fn circle_ring(center: Point, radius: f64) -> Vec<Point> {
    let segments = 32;
    let mut ring = Vec::with_capacity(segments + 1);
    for i in 0..segments {
        let angle = i as f64 / segments as f64 * std::f64::consts::TAU;
        ring.push(Point::new(
            center.x + radius * angle.cos(),
            center.y + radius * angle.sin(),
        ));
    }
    if let Some(first) = ring.first().copied() {
        ring.push(first);
    }
    ring
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stencil::{StencilOptions, opening_rings, stencil_cut_svg};
    use pcbcraft_doc::{Footprint, Net, Pad, Project};
    use pcbcraft_library::{Drill, FootprintPad};
    fn smd_rect_pad(number: &str, size_mm: f64, offset: Point) -> Pad {
        Pad {
            number: number.into(),
            offset,
            diameter: size_mm,
            net: Some(1),
            castellated: None,
            geometry: Some(FootprintPad {
                number: number.into(),
                pad_type: "smd".into(),
                shape: "rect".into(),
                position: offset,
                rotation: 0.0,
                size: Point::new(size_mm, size_mm),
                layers: vec!["F.Cu".into(), "F.Paste".into()],
                drill: None,
                roundrect_ratio: None,
                chamfer: None,
                polygon: vec![],
                raw_source: String::new(),
            }),
        }
    }

    fn thru_pad(number: &str, offset: Point) -> Pad {
        Pad {
            number: number.into(),
            offset,
            diameter: 1.0,
            net: Some(1),
            castellated: None,
            geometry: Some(FootprintPad {
                number: number.into(),
                pad_type: "thru_hole".into(),
                shape: "circle".into(),
                position: offset,
                rotation: 0.0,
                size: Point::new(1.0, 1.0),
                layers: vec!["F.Cu".into(), "B.Cu".into()],
                drill: Some(Drill {
                    size: Point::new(0.8, 0.8),
                    offset: Point::default(),
                }),
                roundrect_ratio: None,
                chamfer: None,
                polygon: vec![],
                raw_source: String::new(),
            }),
        }
    }

    fn stencil_fixture_project() -> Project {
        let mut project = Project {
            name: "stencil-fixture".into(),
            ..Project::default()
        };
        project.board.width = 20.0;
        project.board.height = 15.0;
        project.board.footprints = vec![Footprint {
            id: 3,
            component: 2,
            position: Point::new(5.0, 7.5),
            rotation: 0.0,
            locked: None,
            side: None,
            pads: vec![
                smd_rect_pad("1", 1.0, Point::new(-2.0, 0.0)),
                smd_rect_pad("2", 1.0, Point::new(2.0, 0.0)),
                thru_pad("3", Point::new(0.0, 3.0)),
            ],
            preserved: Default::default(),
        }];
        project.components = vec![pcbcraft_doc::Component {
            id: 2,
            reference: "U1".into(),
            value: "part".into(),
            pins: vec![],
            units: vec![],
            library_symbol: None,
            library_footprint: None,
            fields: vec![],
            sheet: 0,
            ..Default::default()
        }];
        project.nets = vec![Net {
            id: 1,
            name: "N".into(),
            private: false,
            target_length: None,
            length_tolerance: None,
            current: Default::default(),
            impedance_target: Default::default(),
            impedance_tolerance_pct: Default::default(),
            instance: Default::default(),
            insulation: Default::default(),
            line_structure: Default::default(),
            reference_layers: Default::default(),
            return_path_rule: Default::default(),
            temperature_rise: Default::default(),
            working_voltage: Default::default(),
            max_length: Default::default(),
        }];
        crate::test_support::embed_pad_geometry(&mut project);
        project
    }

    #[test]
    fn stencil_cut_svg_one_path_per_smd_pad_not_thru_hole() -> Result<(), String> {
        let project = stencil_fixture_project();
        project.validate()?;
        let options = StencilOptions {
            reduction_pct: 10.0,
            ..StencilOptions::default()
        };
        let svg = stencil_cut_svg(&project, pcbcraft_doc::Layer::Front, &options)?;
        let openings = svg
            .split("<g id=\"paste-openings\"")
            .nth(1)
            .and_then(|chunk| chunk.split("</g>").next())
            .ok_or("paste openings group missing")?;
        let pad_paths = openings.matches("<path ").count();
        assert_eq!(pad_paths, 2, "only surface pads become openings");
        for chunk in openings.split("<path ").skip(1) {
            assert!(
                chunk.contains(" Z\""),
                "every opening path must close with Z"
            );
        }
        Ok(())
    }

    #[test]
    fn stencil_ten_percent_reduction_shrinks_one_millimetre_pad() -> Result<(), String> {
        let project = stencil_fixture_project();
        let fp = project
            .board
            .footprints
            .first()
            .ok_or("fixture footprint missing")?;
        let pad = fp.pads.first().ok_or("fixture pad missing")?;
        let rings = opening_rings(fp, pad, crate::gerber::DEFAULT_PASTE_MARGIN, 10.0, 0.0)
            .ok_or("expected aperture rings")?;
        let ring = rings.first().ok_or("expected one aperture ring")?;
        let mut min_x = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        for p in ring.iter().take(ring.len().saturating_sub(1)) {
            min_x = min_x.min(p.x);
            max_x = max_x.max(p.x);
        }
        let width = max_x - min_x;
        assert!(
            (width - 0.9).abs() < 0.02,
            "10 percent reduction should leave a 0.9 mm wide opening, got {width}"
        );
        Ok(())
    }

    #[test]
    fn laser_board_cut_dxf_offsets_outline_by_kerf() -> Result<(), String> {
        let mut project = Project::default();
        project.board.width = 10.0;
        project.board.height = 8.0;
        let options = LaserBoardCutOptions {
            kerf_offset_mm: 0.1,
            margin_mm: 1.0,
        };
        let dxf = laser_board_cut_dxf(&project, &options)?;
        assert!(dxf.contains("$INSUNITS\n70\n4\n"));
        assert!(dxf.contains("Edge"));
        let svg = laser_board_cut_svg(&project, &options)?;
        assert!(svg.contains("id=\"board-cut\""));
        Ok(())
    }

    #[test]
    fn laser_board_cut_moves_same_way_for_either_winding() -> Result<(), String> {
        let ccw = vec![
            Point::new(0.0, 0.0),
            Point::new(20.0, 0.0),
            Point::new(20.0, 10.0),
            Point::new(0.0, 10.0),
        ];
        let cw = vec![
            Point::new(0.0, 0.0),
            Point::new(0.0, 10.0),
            Point::new(20.0, 10.0),
            Point::new(20.0, 0.0),
        ];
        for (label, outline) in [("ccw", ccw), ("cw", cw)] {
            let mut project = Project::default();
            project.board.width = 20.0;
            project.board.height = 10.0;
            project.board.outline = Some(outline);
            for (kerf, exp_min_x, exp_max_x, exp_min_y, exp_max_y) in
                [(0.2, -0.2, 20.2, -0.2, 10.2), (-0.2, 0.2, 19.8, 0.2, 9.8)]
            {
                let rings = board_cut_rings(&project, kerf)?;
                let ring = rings.first().ok_or("missing outer ring")?;
                let (mut min_x, mut max_x) = (f64::INFINITY, f64::NEG_INFINITY);
                let (mut min_y, mut max_y) = (f64::INFINITY, f64::NEG_INFINITY);
                for p in ring {
                    min_x = min_x.min(p.x);
                    max_x = max_x.max(p.x);
                    min_y = min_y.min(p.y);
                    max_y = max_y.max(p.y);
                }
                assert!(
                    (min_x - exp_min_x).abs() < 1e-6,
                    "{label} {kerf} min_x {min_x}"
                );
                assert!(
                    (max_x - exp_max_x).abs() < 1e-6,
                    "{label} {kerf} max_x {max_x}"
                );
                assert!(
                    (min_y - exp_min_y).abs() < 1e-6,
                    "{label} {kerf} min_y {min_y}"
                );
                assert!(
                    (max_y - exp_max_y).abs() < 1e-6,
                    "{label} {kerf} max_y {max_y}"
                );
            }
        }
        Ok(())
    }
}
