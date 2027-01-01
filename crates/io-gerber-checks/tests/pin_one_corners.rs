//! Pad 1 stays in the north west corner in stencil and laser SVG readback, matching top copper.
//!
//! # Rules
//! - Board space is y up; footprint space is y down. The skewed fixture marks pad 1 north west.
//! - Copper flashes are read with `gerber_parser`, independent of the writers under test.
//! - Stencil paths stay in board millimetres inside `scale(1,-1)`; laser page paths are read back as SVG y down.
//!
//! # Dependencies
//! - `crates/io-gerber-checks/tests/footprint_handedness.rs` (same skewed footprint and sample R1 placement)
use gerber_parser::gerber_types::{Command, DCode, FunctionCode, Operation};
use pcbcraft_doc::LibraryFootprint;
use pcbcraft_doc::{Cutout, Layer};
use pcbcraft_engine::Session;
use pcbcraft_geom::Point;
use pcbcraft_io::{LaserBoardCutOptions, StencilOptions, laser_board_cut_svg, stencil_cut_svg};
use pcbcraft_library::read_footprint;
use serde_json::json;

type T = Result<(), String>;

const SKEWED: &str = "(footprint \"Skewed\" (layer \"F.Cu\") \
    (pad \"1\" smd rect (at -2 -1) (size 1 1) (layers \"F.Cu\" \"F.Paste\" \"F.Mask\")) \
    (pad \"2\" smd rect (at 2 1) (size 2 2) (layers \"F.Cu\" \"F.Paste\" \"F.Mask\")))";

fn run(s: &mut Session, command: &str, params: serde_json::Value) -> T {
    s.execute(command, params, None)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn skewed_sample() -> Result<Session, String> {
    let mut s = Session::sample().map_err(|e| e.to_string())?;
    let definition = read_footprint(SKEWED).map_err(|e| e.to_string())?;
    let part = s
        .project
        .components
        .iter_mut()
        .find(|c| c.reference == "R1")
        .ok_or("no R1")?;
    part.library_footprint = Some(LibraryFootprint {
        library: "project".into(),
        definition,
    });
    run(&mut s, "board.sync", json!({}))?;
    Ok(s)
}

fn flashes(text: &str) -> Result<Vec<(f64, f64)>, String> {
    let doc = gerber_parser::parse(std::io::BufReader::new(text.as_bytes()))
        .map_err(|(_, e)| e.to_string())?;
    let (mut x, mut y) = (0.0f64, 0.0f64);
    let mut out = Vec::new();
    for command in doc.commands() {
        let Command::FunctionCode(FunctionCode::DCode(DCode::Operation(op))) = command else {
            continue;
        };
        let (Operation::Interpolate(c, _) | Operation::Move(c) | Operation::Flash(c)) = op;
        if let Some(c) = c {
            if let Some(v) = c.x {
                x = f64::from(v);
            }
            if let Some(v) = c.y {
                y = f64::from(v);
            }
        }
        if matches!(op, Operation::Flash(_)) {
            out.push((x, y));
        }
    }
    Ok(out)
}

fn near(a: Point, b: Point) -> bool {
    a.distance(b) < 0.05
}

/// Pad 1 is left and higher than pad 2 on a top view of the board.
fn pad_one_is_north_west_of_pad_two(one: Point, two: Point) -> bool {
    one.x < two.x && one.y > two.y
}

fn parse_path_points(d: &str) -> Result<Vec<Point>, String> {
    let mut pts = Vec::new();
    let mut parts = d.split_whitespace();
    while let Some(cmd) = parts.next() {
        if cmd == "M" || cmd == "L" {
            let x: f64 = parts
                .next()
                .ok_or("path coordinate missing")?
                .parse()
                .map_err(|_| "path x is not a number")?;
            let y: f64 = parts
                .next()
                .ok_or("path coordinate missing")?
                .parse()
                .map_err(|_| "path y is not a number")?;
            pts.push(Point::new(x, y));
        }
    }
    if pts.is_empty() {
        return Err("opening path has no points".into());
    }
    Ok(pts)
}

fn opening_centroid_near(svg: &str, target: Point) -> Result<Point, String> {
    let chunk = svg
        .split("<g id=\"paste-openings\"")
        .nth(1)
        .and_then(|t| t.split("</g>").next())
        .ok_or("paste openings group missing")?;
    let mut rest = chunk;
    let mut best: Option<(f64, Point)> = None;
    while let Some(start) = rest.find("d=\"") {
        let d = rest[(start + 3)..]
            .split('"')
            .next()
            .ok_or("opening path data missing")?;
        let pts = parse_path_points(d)?;
        let (sx, sy) = pts.iter().fold((0.0, 0.0), |(x, y), p| (x + p.x, y + p.y));
        let n = pts.len() as f64;
        let centroid = Point::new(sx / n, sy / n);
        let dist = centroid.distance(target);
        if best.is_none_or(|(d, _)| dist < d) {
            best = Some((dist, centroid));
        }
        rest = &rest[(start + 3 + d.len() + 1)..];
    }
    best.map(|(_, p)| p)
        .ok_or_else(|| "no paste opening paths in stencil svg".into())
}

fn laser_page_height(svg: &str) -> Result<f64, String> {
    let quote = svg
        .split("height=\"")
        .nth(1)
        .and_then(|t| t.split("mm\"").next())
        .ok_or("svg height missing")?;
    quote
        .parse()
        .map_err(|_| "svg height is not a number".into())
}

fn laser_cut_paths(svg: &str) -> Result<Vec<Vec<Point>>, String> {
    let chunk = svg
        .split("<g id=\"board-cut\"")
        .nth(1)
        .and_then(|t| t.split("</g>").next())
        .ok_or("board cut group missing")?;
    let mut out = Vec::new();
    let mut rest = chunk;
    while let Some(start) = rest.find("d=\"") {
        let d = rest[(start + 3)..]
            .split('"')
            .next()
            .ok_or("cut path data missing")?;
        out.push(parse_path_points(d)?);
        rest = &rest[(start + 3 + d.len() + 1)..];
    }
    if out.is_empty() {
        return Err("no board cut paths".into());
    }
    Ok(out)
}

/// Page y up inside the path, converted to SVG y down on the page.
fn laser_path_centroid_svg(svg: &str, path: &[Point]) -> Result<Point, String> {
    let height = laser_page_height(svg)?;
    let (sx, sy) = path.iter().fold((0.0, 0.0), |(x, y), p| (x + p.x, y + p.y));
    let n = path.len() as f64;
    Ok(Point::new(sx / n, height - sy / n))
}

fn laser_page_min_board(project: &pcbcraft_doc::Project, margin_mm: f64) -> Point {
    const PAGE_GROW_MM: f64 = 5.5;
    let grow = margin_mm + PAGE_GROW_MM;
    let mut min = Point::new(project.board.width, project.board.height);
    let mut max = Point::default();
    let mut extend = |point: Point| {
        if point.x.is_finite() && point.y.is_finite() {
            min.x = min.x.min(point.x);
            min.y = min.y.min(point.y);
            max.x = max.x.max(point.x);
            max.y = max.y.max(point.y);
        }
    };
    for fp in &project.board.footprints {
        for pad in &fp.pads {
            if let Some(pos) = fp.pad_position(&pad.number) {
                extend(pos);
            }
        }
    }
    for t in &project.board.tracks {
        extend(t.start);
        extend(t.end);
    }
    for fid in &project.board.fiducials {
        extend(fid.position);
    }
    if !min.x.is_finite() {
        return Point::new(-grow, -grow);
    }
    Point::new(min.x.min(0.0) - grow, min.y.min(0.0) - grow)
}

fn board_point_to_laser_svg(height: f64, page_min: Point, board: Point) -> Point {
    let px = board.x - page_min.x;
    let py = board.y - page_min.y;
    Point::new(px, height - py)
}

fn path_bbox_area(path: &[Point]) -> f64 {
    let mut min = Point::new(f64::INFINITY, f64::INFINITY);
    let mut max = Point::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
    for p in path {
        min.x = min.x.min(p.x);
        min.y = min.y.min(p.y);
        max.x = max.x.max(p.x);
        max.y = max.y.max(p.y);
    }
    (max.x - min.x) * (max.y - min.y)
}

#[test]
fn stencil_cut_svg_centroid_matches_top_copper_for_pad_one() -> T {
    let s = skewed_sample()?;
    let fp = s.project.footprint(11).ok_or("no footprint")?;
    let one = fp.pad_position("1").ok_or("no pad 1")?;
    let two = fp.pad_position("2").ok_or("no pad 2")?;
    assert!(
        pad_one_is_north_west_of_pad_two(one, two),
        "fixture pad 1 at {one:?}, pad 2 at {two:?}"
    );
    let files = pcbcraft_io::gerber_files_at(&s.project, "2026-10-29T00:00:00Z")?;
    let copper = files
        .iter()
        .find(|(name, _)| name.ends_with("F.Cu.gbr"))
        .map(|(_, text)| text.as_str())
        .ok_or("no top copper")?;
    let found = flashes(copper)?;
    let flash_one = found
        .iter()
        .find(|(x, y)| near(Point::new(*x, *y), one))
        .copied()
        .ok_or_else(|| format!("copper flashes {found:?}, expected pad 1 at {one:?}"))?;
    let svg = stencil_cut_svg(&s.project, Layer::Front, &StencilOptions::default())?;
    assert!(
        svg.contains("scale(1,-1)"),
        "stencil cut is drawn y down: {svg}"
    );
    let open = opening_centroid_near(&svg, one)?;
    let flash = Point::new(flash_one.0, flash_one.1);
    assert!(
        open.distance(flash) < 0.2,
        "stencil opening at {open:?}, copper flash at {flash:?}"
    );
    Ok(())
}

#[test]
fn laser_board_cut_svg_places_an_off_centre_cutout_by_pad_one_in_the_north_west() -> T {
    let mut s = skewed_sample()?;
    let fp = s.project.footprint(11).ok_or("no footprint")?;
    let one = fp.pad_position("1").ok_or("no pad 1")?;
    let two = fp.pad_position("2").ok_or("no pad 2")?;
    let cutout_center = Point::new(one.x - 1.5, one.y + 0.75);
    s.project
        .board
        .cutouts
        .push(Cutout::circle(50, cutout_center, 0.6));
    s.project.validate().map_err(|e| e.to_string())?;
    let svg = laser_board_cut_svg(
        &s.project,
        &LaserBoardCutOptions {
            kerf_offset_mm: 0.0,
            margin_mm: 1.0,
        },
    )?;
    assert!(
        svg.contains("translate(0,") && svg.contains("scale(1,-1)"),
        "board cut paths are drawn y down: {svg}"
    );
    let paths = laser_cut_paths(&svg)?;
    let height = laser_page_height(&svg)?;
    assert!(
        paths.len() >= 2,
        "expected outline and cutout paths, got {paths:?}"
    );
    let page_min = laser_page_min_board(&s.project, 1.0);
    let cutout_target = board_point_to_laser_svg(height, page_min, cutout_center);
    let mut by_area: Vec<(f64, &Vec<Point>)> =
        paths.iter().map(|p| (path_bbox_area(p), p)).collect();
    by_area.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut cutout = by_area[1].1;
    let mut best_dist = f64::INFINITY;
    for (_, path) in &by_area[1..] {
        let centroid = laser_path_centroid_svg(&svg, path)?;
        let dist = centroid.distance(cutout_target);
        if dist < best_dist {
            best_dist = dist;
            cutout = path;
        }
    }
    let cut_svg = laser_path_centroid_svg(&svg, cutout)?;
    assert!(
        cut_svg.distance(cutout_target) < 1.5,
        "cutout should open near pad 1 on the page in svg y down: drawn {cut_svg:?}, expected {cutout_target:?}"
    );
    let one_svg = board_point_to_laser_svg(height, page_min, one);
    let two_svg = board_point_to_laser_svg(height, page_min, two);
    assert!(
        one_svg.x < two_svg.x && one_svg.y < two_svg.y,
        "pad 1 should sit above and left of pad 2 on the page in svg y down: {one_svg:?} vs {two_svg:?}"
    );
    assert!(
        cut_svg.x < two_svg.x && cut_svg.y < two_svg.y,
        "the north west cutout should sit above and left of pad 2 on the page: cutout {cut_svg:?}, pad 2 {two_svg:?}"
    );
    assert!(
        pad_one_is_north_west_of_pad_two(one, two),
        "board pads keep pad 1 north west of pad 2: {one:?} vs {two:?}"
    );
    assert!(
        cutout_center.x < one.x && cutout_center.y > one.y,
        "the cutout should hug pad 1 toward the north west: {cutout_center:?} vs {one:?}"
    );
    Ok(())
}
