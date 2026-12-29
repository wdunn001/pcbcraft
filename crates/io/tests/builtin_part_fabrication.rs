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

/// Pads 1, 2, 3 and on turn counter clockwise in the top copper file, seen from the top.
#[test]
fn builtin_footprints_face_up_in_the_copper_files() -> Result<(), String> {
    for id in builtin_ids() {
        let file = load_builtin(id)?;
        for pkg in &file.package {
            let at = format!("{id} {}", pkg.id);
            let part = generate_builtin_part(&file, &pkg.id)?;
            let count = part.footprint.pads.len();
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
            let pads = (1..=count)
                .map(|n| footprint.pad_position(&n.to_string()))
                .collect::<Option<Vec<_>>>()
                .ok_or_else(|| format!("{at}: a pad is missing from the board"))?;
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
