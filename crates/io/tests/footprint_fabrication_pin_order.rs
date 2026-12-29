//! Pad centres in fabrication coordinates run counterclockwise by pin number.
use pcbcraft_doc::{Component, Footprint, LibraryFootprint, Pad, Pin, Project};
use pcbcraft_geom::Point;
use pcbcraft_io::fabrication_point;
use pcbcraft_library::{
    FootprintDefinition, LandPatternDensity, LandPatternParams, generate_footprint,
};

fn generated(
    family: &str,
    pitch: f64,
    count: u32,
    body: (f64, f64),
    span: f64,
) -> Result<FootprintDefinition, String> {
    let params = LandPatternParams {
        name: "FabOrient".into(),
        pitch,
        pin_count: count,
        body_length: body.0,
        body_width: body.1,
        row_spacing: span,
        ..LandPatternParams::default()
    };
    generate_footprint(family, LandPatternDensity::Nominal, &params)
}

fn place(project: &mut Project, def: &FootprintDefinition, at: Point) {
    project.board.width = 120.0;
    project.board.height = 80.0;
    let comp_id = 1_u64;
    let fp_id = 2_u64;
    let pins: Vec<Pin> = def
        .pads
        .iter()
        .map(|p| Pin {
            number: p.number.clone(),
            ..Default::default()
        })
        .collect();
    let pads: Vec<Pad> = def
        .pads
        .iter()
        .map(|p| Pad {
            number: p.number.clone(),
            offset: p.position,
            geometry: Some(p.clone()),
            ..Default::default()
        })
        .collect();
    project.components.push(Component {
        id: comp_id,
        reference: "U1".into(),
        value: "TEST".into(),
        pins,
        library_footprint: Some(LibraryFootprint {
            library: "Test".into(),
            definition: def.clone(),
        }),
        ..Default::default()
    });
    project.board.footprints.push(Footprint {
        id: fp_id,
        component: comp_id,
        position: at,
        pads,
        ..Default::default()
    });
}

fn fab_polygon(project: &Project, footprint: &Footprint) -> Result<Vec<Point>, String> {
    let mut pads: Vec<_> = footprint.pads.iter().collect();
    fn pin_rank(number: &str) -> u32 {
        number.parse::<u32>().unwrap_or(u32::MAX)
    }
    pads.sort_by_key(|a| pin_rank(&a.number));
    Ok(pads
        .iter()
        .map(|pad| {
            let board = footprint.position.offset(pad.offset);
            fabrication_point(project, board)
        })
        .collect())
}

/// Positive signed area means counterclockwise winding in fabrication space (y up).
fn assert_counterclockwise(label: &str, points: &[Point]) -> Result<(), String> {
    if points.len() < 3 {
        return Ok(());
    }
    let mut area = 0.0;
    for i in 0..points.len() {
        let j = (i + 1) % points.len();
        area += points[i].x * points[j].y - points[j].x * points[i].y;
    }
    if area <= 0.0 {
        return Err(format!(
            "{label}: pins run clockwise in fabrication output (signed area {area})"
        ));
    }
    Ok(())
}

fn assert_family(
    family: &str,
    pitch: f64,
    count: u32,
    body: (f64, f64),
    span: f64,
) -> Result<(), String> {
    let def = generated(family, pitch, count, body, span)?;
    let mut project = Project::default();
    place(&mut project, &def, Point::new(40.0, 30.0));
    let footprint = project.board.footprints.first().ok_or("footprint")?;
    let points = fab_polygon(&project, footprint)?;
    assert_counterclockwise(family, &points)
}

#[test]
fn a_placed_dip_runs_counterclockwise_in_fabrication_output() -> Result<(), String> {
    assert_family("dip", 2.54, 8, (9.27, 6.35), 0.0)
}

#[test]
fn a_placed_soic_runs_counterclockwise_in_fabrication_output() -> Result<(), String> {
    assert_family("soic", 1.27, 8, (4.9, 3.9), 0.0)
}

#[test]
fn a_placed_qfp_runs_counterclockwise_in_fabrication_output() -> Result<(), String> {
    assert_family("qfp", 0.8, 32, (7.0, 7.0), 8.5)
}
