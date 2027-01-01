//! Built-in part footprints must not come out mirrored in the copper files.
//!
//! # Rules
//! - Copper is read back with `gerber_parser`, independent of the writer.
use gerber_parser::gerber_types::{Command, DCode, FunctionCode, Operation};
use pcbcraft_engine::Session;
use pcbcraft_geom::Point;
use pcbcraft_io::gerber_files_at;
use pcbcraft_library::{builtin_ids, generate_builtin_part, load_builtin};
use serde_json::json;

fn flashes(text: &str) -> Result<Vec<Point>, String> {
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
            out.push(Point::new(x, y));
        }
    }
    Ok(out)
}

/// Which way pads 1, 12 and 14 of the USB Type-C connector turn on the board.
///
/// The points are board positions, which are y up like the copper files: placing a
/// footprint negates its y, because part files are y down. The maker layout, seen from
/// the component side, has A1 (pad 1) on the left, A12 (pad 12) on the right and the
/// front stake (pad 14) below them. Left, right, then down is clockwise, and with y up
/// a clockwise turn is negative. Mirrored contacts give a positive turn.
fn type_c_turn(a1: Point, a12: Point, front: Point) -> f64 {
    (a12.x - a1.x) * (front.y - a1.y) - (a12.y - a1.y) * (front.x - a1.x)
}

/// Pads 1, 2, 3 and on turn counter clockwise in the top copper file, seen from the top.
#[test]
fn builtin_footprints_face_up_in_the_copper_files() -> Result<(), String> {
    for id in builtin_ids() {
        let file = load_builtin(id)?;
        for pkg in &file.package {
            let at = format!("{id} {}", pkg.id);
            let part = generate_builtin_part(&file, &pkg.id)?;
            // Locating holes carry no number and no copper.
            let numbers: Vec<String> = part
                .footprint
                .pads
                .iter()
                .filter(|p| !p.number.trim().is_empty())
                .map(|p| p.number.clone())
                .collect();
            let mut session = Session::default();
            let placed = session
                .execute(
                    "part.place",
                    json!({
                        "target": "board",
                        "position": {"x": 20.0, "y": 20.0},
                        "symbol": part.symbol,
                        "footprint": part.footprint,
                    }),
                    None,
                )
                .map_err(|e| format!("{at}: {e}"))?;
            let footprint = session
                .project
                .board
                .footprints
                .first()
                .ok_or_else(|| format!("{at}: nothing on the board: {placed}"))?;
            let pads = numbers
                .iter()
                .map(|n| {
                    footprint
                        .pad_position(n)
                        .ok_or_else(|| format!("{at}: pad {n} is missing from the board"))
                })
                .collect::<Result<Vec<_>, _>>()?;
            let files = gerber_files_at(&session.project, "2026-10-29T00:00:00Z")?;
            let copper = files
                .iter()
                .find(|(name, _)| name.ends_with("F.Cu.gbr"))
                .map(|(_, text)| text)
                .ok_or("no copper file")?;
            let found = flashes(copper)?;
            for pad in &pads {
                assert!(
                    found.iter().any(|f| f.distance(*pad) < 1e-5),
                    "{at}: no flash at {pad:?}"
                );
            }
            // Only numbered pads go round the part; an exposed pad sits in the middle.
            let pads: Vec<Point> = numbers
                .iter()
                .zip(&pads)
                .filter(|(n, _)| n.parse::<u32>().is_ok())
                .map(|(_, p)| *p)
                .collect();
            // The contacts are one row, so the winding below follows the shell stakes only.
            if *id == "usb4105-gf-a" {
                let pad_at = |number: &str| {
                    footprint
                        .pad_position(number)
                        .ok_or_else(|| format!("{at}: pad {number} is missing from the board"))
                };
                let turn = type_c_turn(pad_at("1")?, pad_at("12")?, pad_at("14")?);
                assert!(turn < 0.0, "{at} has mirrored contacts in the copper file");
            }
            // A single row has no handedness.
            if pads.iter().all(|p| (p.y - pads[0].y).abs() < 0.001) {
                continue;
            }
            let twice_area: f64 = pads
                .iter()
                .zip(pads.iter().cycle().skip(1))
                .map(|(a, b)| a.x * b.y - b.x * a.y)
                .sum();
            assert!(twice_area > 0.0, "{at} is mirrored in the copper file");
        }
    }
    Ok(())
}

/// The Type-C contact check accepts the maker layout and refuses a mirrored contact row.
///
/// The positions come from the flashes read back from the top copper file, so the sign
/// is judged in the file a board maker receives.
#[test]
fn the_type_c_contact_check_refuses_a_mirrored_contact_row() -> Result<(), String> {
    let file = load_builtin("usb4105-gf-a")?;
    let pkg = file.package.first().ok_or("the connector has no package")?;
    let part = generate_builtin_part(&file, &pkg.id)?;
    let local = |number: &str| {
        part.footprint
            .pads
            .iter()
            .find(|p| p.number == number)
            .map(|p| p.position)
            .ok_or_else(|| format!("pad {number} is missing from the part"))
    };
    let (a1, a12, front) = (local("1")?, local("12")?, local("14")?);
    assert!(
        a1.x < a12.x && a1.y < front.y,
        "the part file is y down: A1 left of A12, and the contacts above the front stakes"
    );

    let mut mirrored = part.footprint.clone();
    for pad in &mut mirrored.pads {
        if pad.number.parse::<u32>().is_ok_and(|n| n <= 12) {
            pad.position.x = -pad.position.x;
        }
    }
    let mut turns = Vec::new();
    for footprint in [&part.footprint, &mirrored] {
        let mut session = Session::default();
        session
            .execute(
                "part.place",
                json!({
                    "target": "board",
                    "position": {"x": 20.0, "y": 20.0},
                    "symbol": part.symbol,
                    "footprint": footprint,
                }),
                None,
            )
            .map_err(|e| e.to_string())?;
        let placed = session
            .project
            .board
            .footprints
            .first()
            .ok_or("nothing on the board")?;
        let files = gerber_files_at(&session.project, "2026-10-29T00:00:00Z")?;
        let copper = files
            .iter()
            .find(|(name, _)| name.ends_with("F.Cu.gbr"))
            .map(|(_, text)| text)
            .ok_or("no copper file")?;
        let found = flashes(copper)?;
        let flash_of = |number: &str| {
            let pad = placed
                .pad_position(number)
                .ok_or_else(|| format!("pad {number} is missing from the board"))?;
            found
                .iter()
                .copied()
                .find(|f| f.distance(pad) < 1e-5)
                .ok_or_else(|| format!("no flash for pad {number}"))
        };
        let (a1, a12, front) = (flash_of("1")?, flash_of("12")?, flash_of("14")?);
        assert!(
            a1.y > front.y,
            "the copper file is y up: the contacts sit above the front stakes"
        );
        turns.push((a1.x < a12.x, type_c_turn(a1, a12, front)));
    }
    let (left, turn) = turns[0];
    assert!(
        left && turn < 0.0,
        "the maker layout passes the check with A1 on the left: {turn}"
    );
    let (left, turn) = turns[1];
    assert!(
        !left && turn > 0.0,
        "a mirrored contact row fails the check: {turn}"
    );
    Ok(())
}
