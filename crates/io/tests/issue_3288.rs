//! Regression checks for issue #3288: the nested zone cutout test keeps the
//! paint order assertion without brittle comment or call-layout guards.

use pcbcraft_doc::{CopperZone, Layer, Net, Project};
use pcbcraft_geom::Point;
use pcbcraft_io::{FabLayer, RasterDepth, RasterOptions, fabrication_point, raster_svg};

const RASTER: &str = include_str!("../src/raster.rs");

const CUTOUT_TEST_FN: &str =
    "fn a_zone_inside_a_larger_zones_cutout_still_rasterises_when_listed_first";

fn cutout_listed_first_test_body() -> Result<&'static str, String> {
    let start = RASTER
        .find(CUTOUT_TEST_FN)
        .ok_or("raster.rs is missing the nested zone cutout raster test")?;
    let after_fn = &RASTER[start..];
    let next_test = after_fn[1..]
        .find("\n    #[test]")
        .map(|i| i + 1)
        .unwrap_or(after_fn.len());
    Ok(&after_fn[..next_test])
}

fn body_calls_even_odd_host_paint_order_check(body: &str) -> Result<(), String> {
    if !body.contains("even_odd_host_painted_before_inner_pour") {
        return Err(
            "the nested zone cutout test must call even_odd_host_painted_before_inner_pour".into(),
        );
    }
    Ok(())
}

fn explanatory_comment_sits_above_paint_order_call(body: &str) -> Result<(), String> {
    body_calls_even_odd_host_paint_order_check(body)?;
    let lines: Vec<&str> = body.lines().collect();
    let Some(call_line) = lines
        .iter()
        .position(|line| line.contains("even_odd_host_painted_before_inner_pour"))
    else {
        return Err(
            "the nested zone cutout test must call even_odd_host_painted_before_inner_pour".into(),
        );
    };
    for line in lines[..call_line].iter().rev() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with("//") {
            return Ok(());
        }
        break;
    }
    Err("a comment must sit directly above the paint order assertion".into())
}

fn nested_zone_cutout_listed_first_project() -> Result<Project, String> {
    let mut p = Project::default();
    p.board.width = 40.0;
    p.board.height = 30.0;
    p.nets.push(Net {
        id: 1,
        name: "GND".into(),
        ..Default::default()
    });
    let cutout = vec![
        Point::new(15.0, 10.0),
        Point::new(25.0, 10.0),
        Point::new(25.0, 20.0),
        Point::new(15.0, 20.0),
        Point::new(15.0, 10.0),
    ];
    p.board.zones.push(CopperZone {
        id: 10,
        net: 1,
        layer: Layer::Front,
        outline: vec![
            Point::new(16.0, 11.0),
            Point::new(24.0, 11.0),
            Point::new(24.0, 19.0),
            Point::new(16.0, 19.0),
            Point::new(16.0, 11.0),
        ],
        cutouts: vec![],
        filled: true,
        kind: None,
        preserved: pcbcraft_doc::PreservedSource::default(),
        pour: None,
    });
    p.board.zones.push(CopperZone {
        id: 11,
        net: 1,
        layer: Layer::Front,
        outline: vec![
            Point::new(0.0, 0.0),
            Point::new(40.0, 0.0),
            Point::new(40.0, 30.0),
            Point::new(0.0, 30.0),
            Point::new(0.0, 0.0),
        ],
        cutouts: vec![cutout],
        filled: true,
        kind: None,
        preserved: pcbcraft_doc::PreservedSource::default(),
        pour: None,
    });
    p.validate()?;
    Ok(p)
}

fn cutout_raster_opts() -> RasterOptions {
    RasterOptions {
        layer: FabLayer::CopperTop,
        dpi: 1000,
        mirror: false,
        invert: false,
        outline: false,
        registration: None,
        drill_marks: None,
        margin_mm: 0.0,
        depth: RasterDepth::Grey8,
    }
}

fn path_d_attribute(line: &str) -> Option<&str> {
    let start = line.find(" d=\"")? + 4;
    let rest = &line[start..];
    let end = rest.find('"')?;
    Some(&rest[..end])
}

fn parse_raster_path_d_outer_ring(d: &str) -> Result<Vec<Point>, String> {
    let tokens: Vec<&str> = d.split_whitespace().collect();
    let mut ring = Vec::new();
    let mut index = 0usize;
    while index < tokens.len() {
        match tokens[index] {
            "M" => {
                if !ring.is_empty() {
                    return Ok(ring);
                }
                index += 1;
                if index + 1 >= tokens.len() {
                    return Err("path data ended after M".into());
                }
                let x: f64 = tokens[index]
                    .parse()
                    .map_err(|_| "path coordinate".to_string())?;
                index += 1;
                let y: f64 = tokens[index]
                    .parse()
                    .map_err(|_| "path coordinate".to_string())?;
                ring.push(Point::new(x, y));
                index += 1;
            }
            "L" => {
                index += 1;
                if index + 1 >= tokens.len() {
                    return Err("path data ended after L".into());
                }
                let x: f64 = tokens[index]
                    .parse()
                    .map_err(|_| "path coordinate".to_string())?;
                index += 1;
                let y: f64 = tokens[index]
                    .parse()
                    .map_err(|_| "path coordinate".to_string())?;
                ring.push(Point::new(x, y));
                index += 1;
            }
            "Z" => {
                return Ok(ring);
            }
            command => return Err(format!("unsupported path command {command}")),
        }
    }
    Ok(ring)
}

fn board_point_in_svg_mm(p: &Project, opts: &RasterOptions, at: Point) -> Point {
    let fab = fabrication_point(p, at);
    let w = p.board.width + 2.0 * opts.margin_mm;
    let mut x = fab.x + opts.margin_mm;
    if opts.mirror {
        x = w - x;
    }
    Point::new(x, fab.y + opts.margin_mm)
}

fn host_and_inner_pour_line_indices(
    svg: &str,
    p: &Project,
    opts: &RasterOptions,
) -> Result<(usize, usize), String> {
    let probe = board_point_in_svg_mm(p, opts, Point::new(20.0, 15.0));
    let host = svg
        .lines()
        .enumerate()
        .find(|(_, line)| line.contains("fill-rule=\"evenodd\""))
        .map(|(index, _)| index)
        .ok_or("exported SVG is missing the even-odd host pour path")?;
    let inner = svg
        .lines()
        .enumerate()
        .find(|(_, line)| {
            if !(line.starts_with("<path") && line.contains("fill=\"black\"")) {
                return false;
            }
            if line.contains("fill-rule=\"evenodd\"") {
                return false;
            }
            let Some(d) = path_d_attribute(line) else {
                return false;
            };
            parse_raster_path_d_outer_ring(d)
                .ok()
                .is_some_and(|ring| pcbcraft_geom::point_in_polygon(probe, &ring))
        })
        .map(|(index, _)| index)
        .ok_or("exported SVG is missing the inner pour path at the cutout probe")?;
    Ok((host, inner))
}

fn even_odd_host_painted_before_inner_pour(
    svg: &str,
    p: &Project,
    opts: &RasterOptions,
) -> Result<bool, String> {
    let (host, inner) = host_and_inner_pour_line_indices(svg, p, opts)?;
    Ok(host < inner)
}

fn svg_with_reversed_host_and_inner_paint_order(
    svg: &str,
    p: &Project,
    opts: &RasterOptions,
) -> Result<String, String> {
    let (host, inner) = host_and_inner_pour_line_indices(svg, p, opts)?;
    if host == inner {
        return Err("host and inner pour paths must be distinct lines".into());
    }
    let mut lines: Vec<String> = svg.lines().map(str::to_string).collect();
    let (lo, hi) = if host < inner {
        (host, inner)
    } else {
        (inner, host)
    };
    lines.swap(lo, hi);
    Ok(lines.join("\n"))
}

#[test]
fn rewording_the_raster_comment_does_not_fail_tests() -> Result<(), String> {
    let mut source = RASTER.to_string();
    source = source.replace(
        "the only check in this test that fails when SVG paint order is wrong",
        "this assertion catches incorrect host versus inner stacking in the SVG",
    );
    let start = source
        .find(CUTOUT_TEST_FN)
        .ok_or("raster.rs is missing the nested zone cutout raster test")?;
    let after_fn = &source[start..];
    let next_test = after_fn[1..]
        .find("\n    #[test]")
        .map(|i| i + 1)
        .unwrap_or(after_fn.len());
    let body = &after_fn[..next_test];
    explanatory_comment_sits_above_paint_order_call(body)?;
    body_calls_even_odd_host_paint_order_check(body)?;
    Ok(())
}

#[test]
fn reformatting_even_odd_host_painted_before_inner_pour_call_does_not_fail_tests()
-> Result<(), String> {
    let mut source = RASTER.to_string();
    source = source.replace(
        "even_odd_host_painted_before_inner_pour(&svg, &p, &opts)",
        "even_odd_host_painted_before_inner_pour(\n                &svg,\n                &p,\n                &opts,\n            )",
    );
    let start = source
        .find(CUTOUT_TEST_FN)
        .ok_or("raster.rs is missing the nested zone cutout raster test")?;
    let after_fn = &source[start..];
    let next_test = after_fn[1..]
        .find("\n    #[test]")
        .map(|i| i + 1)
        .unwrap_or(after_fn.len());
    let body = &after_fn[..next_test];
    body_calls_even_odd_host_paint_order_check(body)?;
    Ok(())
}

#[test]
fn explanatory_comment_stays_in_raster_rs() -> Result<(), String> {
    let body = cutout_listed_first_test_body()?;
    explanatory_comment_sits_above_paint_order_call(body)
}

#[test]
fn paint_order_assertion_still_fails_when_svg_paint_order_is_wrong() -> Result<(), String> {
    let p = nested_zone_cutout_listed_first_project()?;
    let opts = cutout_raster_opts();
    opts.validate()?;
    let svg = raster_svg(&p, &opts)?;
    if !even_odd_host_painted_before_inner_pour(&svg, &p, &opts)? {
        return Err("correct SVG export should paint the host before the inner pour".into());
    }
    let reversed = svg_with_reversed_host_and_inner_paint_order(&svg, &p, &opts)?;
    if even_odd_host_painted_before_inner_pour(&reversed, &p, &opts)? {
        return Err("reversed paint order should fail the host-before-inner check".into());
    }
    Ok(())
}
