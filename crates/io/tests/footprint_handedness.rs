//! A part keeps the handedness of its datasheet top view on the board, in the
//! copper files and in the placement data, and turns counter clockwise.
//!
//! # Rules
//! - Footprint space is y down; the board and every fabrication file are y up.
//! - Copper is read back with `gerber_parser`, independent of the writer.
//!
//! # Dependencies
//! - `crates/doc/src/lib.rs` `place_local`
//! - `crates/io/src/board_import.rs`
//! - `crates/ui-egui/src/canvas.rs` pads use [`Footprint::pad_world_position`] and the board
//!   view [`Camera::screen`] (`crates/ui-egui/src/lib.rs`, y up, no mirror or quarter turns).
use gerber_parser::gerber_types::{Command, DCode, FunctionCode, Operation};
use pcbcraft_doc::LibraryFootprint;
use pcbcraft_engine::Session;
use pcbcraft_geom::Point;
use pcbcraft_io::{gerber_files_at, kicad_board, placement_rows, read_board_interchange};
use pcbcraft_library::{LandPatternDensity, LandPatternParams, generate_footprint, read_footprint};
use serde_json::json;

type T = Result<(), String>;

const CREATED: &str = "2026-10-29T00:00:00Z";

/// Pad 1 top left and pad 2 bottom right, as a datasheet top view draws them.
const SKEWED: &str = "(footprint \"Skewed\" (layer \"F.Cu\") \
    (pad \"1\" smd rect (at -2 -1) (size 1 1) (layers \"F.Cu\" \"F.Mask\")) \
    (pad \"2\" smd rect (at 2 1) (size 1 1) (layers \"F.Cu\" \"F.Mask\")))";

/// R1 of the sample, at (28, 12), carrying the skewed footprint.
fn placed() -> Result<Session, String> {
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

fn run(s: &mut Session, command: &str, params: serde_json::Value) -> T {
    s.execute(command, params, None)
        .map(|_| ())
        .map_err(|e| e.to_string())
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
    a.distance(b) < 1e-6
}

/// Board layout screen position: same pan, zoom, mirror and quarter turns as
/// `Camera::screen` with `up` set, `mirror` false and `turns` zero.
fn layout_screen(world: Point) -> Point {
    let center = Point::new(28.0, 12.0);
    let zoom = 10.0;
    let rect_center = Point::new(200.0, 150.0);
    let dx = world.x - center.x;
    let dy = world.y - center.y;
    Point::new(rect_center.x + dx * zoom, rect_center.y - dy * zoom)
}

/// Pad 1 on screen matches its board position and the same layout camera the canvas uses.
fn assert_pad1_screen(s: &Session, want_world: Point) -> T {
    let f = s.project.footprint(11).ok_or("no footprint")?;
    let pad = f.pads.iter().find(|p| p.number == "1").ok_or("no pad 1")?;
    let world = f.pad_world_position(pad);
    assert!(
        near(world, want_world),
        "pad 1 at {world:?}, expected {want_world:?}"
    );
    let on_screen = layout_screen(world);
    let want_screen = layout_screen(want_world);
    assert!(
        near(on_screen, want_screen),
        "pad 1 screen {on_screen:?}, expected {want_screen:?}"
    );
    Ok(())
}

/// Pads 1 and 2 of R1 are where expected, and the copper file flashes there.
fn assert_copper(s: &Session, layer: &str, one: Point, two: Point) -> T {
    let f = s.project.footprint(11).ok_or("no footprint")?;
    for (number, want) in [("1", one), ("2", two)] {
        let at = f.pad_position(number).ok_or("no pad")?;
        assert!(near(at, want), "pad {number} at {at:?}, expected {want:?}");
    }
    let files = gerber_files_at(&s.project, CREATED)?;
    let copper = files
        .iter()
        .find(|(name, _)| name.ends_with(&format!("{layer}.gbr")))
        .map(|(_, text)| text)
        .ok_or("no copper file")?;
    let found = flashes(copper)?;
    for want in [one, two] {
        assert!(
            found.iter().any(|(x, y)| near(Point::new(*x, *y), want)),
            "no flash at {want:?} in {found:?}"
        );
    }
    Ok(())
}

#[test]
fn a_footprint_from_a_library_file_is_not_mirrored_in_the_gerbers() -> T {
    let s = placed()?;
    // Board y is up, so the top left pad has the larger y.
    assert_copper(&s, "F.Cu", Point::new(26.0, 13.0), Point::new(30.0, 11.0))
}

#[test]
fn rotation_is_counter_clockwise_in_copper_and_placement_on_both_sides() -> T {
    // Offsets of pad 1 from the part origin at zero rotation, seen from the top.
    for (bottom, start) in [(false, Point::new(-2.0, 1.0)), (true, Point::new(2.0, 1.0))] {
        for degrees in [90.0, 270.0] {
            let mut s = placed()?;
            if bottom {
                run(&mut s, "footprint.flip", json!({"id": 11}))?;
            }
            run(
                &mut s,
                "footprint.rotate",
                json!({"id": 11, "degrees": degrees}),
            )?;
            let row = placement_rows(&s.project)?
                .into_iter()
                .find(|r| r.reference == "R1")
                .ok_or("no placement row")?;
            assert!((row.rotation - degrees).abs() < 1e-9);
            // A reader of the placement file turns counter clockwise.
            let offset = start.rotate(row.rotation);
            let one = Point::new(28.0 + offset.x, 12.0 + offset.y);
            let two = if bottom {
                // Pad 2 mirrors to (-2, -1) from the origin.
                let o = Point::new(-2.0, -1.0).rotate(row.rotation);
                Point::new(28.0 + o.x, 12.0 + o.y)
            } else {
                Point::new(28.0 - offset.x, 12.0 - offset.y)
            };
            let layer = if bottom { "B.Cu" } else { "F.Cu" };
            assert_copper(&s, layer, one, two)?;
            assert_pad1_screen(&s, one)?;
        }
    }
    Ok(())
}

#[test]
fn the_generated_soic_counts_counter_clockwise_from_the_top_left() -> T {
    let params = LandPatternParams {
        name: "SOIC8".into(),
        description: String::new(),
        keywords: String::new(),
        pitch: 1.27,
        pin_count: 8,
        body_length: 4.9,
        body_width: 3.9,
        row_spacing: 0.0,
        lead_width: 0.0,
        pad_length: 0.0,
        lead_diameter: 0.0,
        grid_rows: 0,
        grid_cols: 0,
        thermal_size: 0.0,
    };
    let def = generate_footprint("soic", LandPatternDensity::Nominal, &params)?;
    let mut at = Vec::new();
    for number in 1..=8 {
        let pad = def
            .pads
            .iter()
            .find(|p| p.number == number.to_string())
            .ok_or("missing pad")?;
        at.push(pcbcraft_doc::place_local(
            Point::default(),
            0.0,
            pad.position,
        ));
    }
    let one = at.first().copied().ok_or("no pads")?;
    assert!(one.x < 0.0 && one.y > 0.0, "pin 1 is top left: {one:?}");
    let area: f64 = at
        .iter()
        .zip(at.iter().cycle().skip(1))
        .map(|(a, b)| a.x * b.y - b.x * a.y)
        .sum();
    assert!(area > 0.0, "pins count counter clockwise: {at:?}");
    Ok(())
}

/// A 40 by 30 board in file coordinates (y down): one part turned 90 and a
/// track leaving its pad 1.
const BOARD: &str = "(kicad_pcb (version 20260206) (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal))\n\
    (gr_rect (start 100 50) (end 140 80) (layer \"Edge.Cuts\"))\n\
    (footprint \"L:F\" (layer \"F.Cu\") (at 110 60 90) (property \"Reference\" \"R1\") \
     (pad \"1\" smd rect (at -2 -1 90) (size 1 1) (layers \"F.Cu\" \"F.Mask\") (net \"A\")) \
     (pad \"2\" smd rect (at 2 1 90) (size 1 1) (layers \"F.Cu\" \"F.Mask\") (net \"B\")))\n\
    (segment (start 109 62) (end 120 62) (width 0.25) (layer \"F.Cu\") (net \"A\")))";

#[test]
fn an_imported_board_keeps_its_handedness() -> T {
    let first = read_board_interchange(BOARD)?;
    let again = read_board_interchange(&kicad_board(&first)?)?;
    for p in [&first, &again] {
        let f = p.board.footprints.first().ok_or("no part")?;
        // File (109, 62) is 9 from the left edge and 18 above the bottom edge.
        let one = f.pad_position("1").ok_or("no pad 1")?;
        assert!(near(one, Point::new(9.0, 18.0)), "{one:?}");
        let two = f.pad_position("2").ok_or("no pad 2")?;
        assert!(near(two, Point::new(11.0, 22.0)), "{two:?}");
        let track = p.board.tracks.first().ok_or("no track")?;
        assert!(near(track.start, one), "{:?}", track.start);
        assert!(near(track.end, Point::new(20.0, 18.0)), "{:?}", track.end);
    }
    Ok(())
}

#[test]
fn mechanical_body_rings_run_counter_clockwise_on_both_sides() -> Result<(), String> {
    let mut s = Session::sample().map_err(|e| e.to_string())?;
    if let Some(f) = s.project.board.footprints.first_mut() {
        f.side = Some(pcbcraft_doc::Layer::Back);
    }
    let boxes = pcbcraft_io::part_boxes(&s.project);
    assert!(boxes.len() > 1, "bodies on both sides");
    for body in boxes {
        let ring = &body.ring;
        let area: f64 = ring
            .iter()
            .zip(ring.iter().cycle().skip(1))
            .map(|(a, b)| a.x * b.y - b.x * a.y)
            .sum();
        assert!(area > 0.0, "{} runs clockwise", body.name);
    }
    Ok(())
}
