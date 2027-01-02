//! Routing methods are measured on fixed boards and held to committed numbers.
//!
//! A change that moves a number must change the baseline here, in review. The
//! shortening pass is off: it runs the design checks hundreds of times a board.
//!
//! # Dependencies
//! - crates/engine/tests/support/routing_boards.rs

#[path = "support/routing_boards.rs"]
mod routing_boards;

use routing_boards::{BOARDS, Build};
use serde_json::{Value, json};

/// What one method does on one board.
#[derive(Debug, PartialEq)]
struct Numbers {
    completed: u64,
    connections: u64,
    vias: usize,
    /// Total track length in tenths of a millimetre.
    length: i64,
    new_errors: usize,
}

fn board(name: &str) -> Result<Build, String> {
    BOARDS
        .into_iter()
        .find(|(n, _)| *n == name)
        .map(|(_, build)| build)
        .ok_or_else(|| format!("no board {name}"))
}

fn errors(project: &pcbcraft_doc::Project) -> usize {
    pcbcraft_rules::drc(project)
        .into_iter()
        .filter(|f| f.severity == "error")
        .count()
}

fn measure(name: &str, method: &str) -> Result<Numbers, String> {
    let mut s = board(name)?()?;
    let before = errors(&s.project);
    let out = s
        .execute(
            "route.auto",
            json!({"scope":"board","method":method,"improve":false}),
            None,
        )
        .map_err(|e| e.to_string())?;
    let count = |key: &str| out["result"][key].as_u64().ok_or(format!("no {key}"));
    let length: f64 = s.project.board.tracks.iter().map(|t| t.length()).sum();
    Ok(Numbers {
        completed: count("completed")?,
        connections: count("open_connections")?,
        vias: s.project.board.vias.len(),
        length: (length * 10.0).round() as i64,
        new_errors: errors(&s.project).saturating_sub(before),
    })
}

/// Measure walkaround on one board, print its row and compare it.
fn walkaround(name: &str, want: Numbers) -> Result<(), String> {
    let n = measure(name, "walkaround")?;
    println!(
        "board {name}: completed {}/{}, vias {}, length {:.1} mm, new errors {}",
        n.completed,
        n.connections,
        n.vias,
        n.length as f64 / 10.0,
        n.new_errors
    );
    assert_eq!(n, want, "{name}");
    Ok(())
}

macro_rules! baseline {
    ($test:ident, $name:literal, $completed:expr, $connections:expr, $vias:expr, $length:expr) => {
        #[test]
        fn $test() -> Result<(), String> {
            walkaround(
                $name,
                Numbers {
                    completed: $completed,
                    connections: $connections,
                    vias: $vias,
                    length: $length,
                    new_errors: 0,
                },
            )
        }
    };
}

// Board, completed, connections, vias, length in 0.1 mm.
baseline!(crossing_bus_baseline, "crossing-bus", 15, 16, 0, 9094);
baseline!(fan_baseline, "fan", 32, 32, 0, 10074);
baseline!(area_array_baseline, "area-array", 46, 64, 0, 12813);
baseline!(random_baseline, "random", 23, 60, 0, 10208);
baseline!(obstacles_baseline, "obstacles", 20, 20, 0, 14689);
baseline!(showcase_baseline, "showcase", 94, 136, 0, 9359);

fn two_runs_give_identical_report_and_copper(board_name: &str) -> Result<(), String> {
    let run = || -> Result<(Value, Value), String> {
        let mut s = board(board_name)?()?;
        let out = s
            .execute(
                "route.auto",
                json!({"scope":"board","max_improvement_attempts":4}),
                None,
            )
            .map_err(|e| e.to_string())?;
        let copper = json!([s.project.board.tracks, s.project.board.vias]);
        Ok((out["result"].clone(), copper))
    };
    let (report_a, copper_a) = run()?;
    let (report_b, copper_b) = run()?;
    assert_eq!(report_a, report_b, "{board_name} route.auto report");
    assert_eq!(copper_a, copper_b, "{board_name} copper");
    Ok(())
}

#[test]
fn two_runs_on_one_board_give_identical_copper() -> Result<(), String> {
    two_runs_give_identical_report_and_copper("crossing-bus")
}

#[test]
fn two_runs_on_second_board_give_identical_copper_and_report() -> Result<(), String> {
    two_runs_give_identical_report_and_copper("fan")
}
