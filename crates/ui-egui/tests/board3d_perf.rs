//! 3D software renderer benchmark for large boards (issue 367).

use pcbcraft_io::{MeshLayers, bench_project_600_parts, board_mesh};

const BASELINE_MS: u64 = 9000;
const REGRESSION_RATIO: f64 = 1.30;

#[test]
fn six_hundred_parts_render_stays_within_the_baseline() -> Result<(), String> {
    let project = bench_project_600_parts();
    let mesh = board_mesh(&project, MeshLayers::default())?;
    let bodies = mesh
        .parts
        .iter()
        .filter(|p| p.kind == pcbcraft_io::PartKind::Body)
        .count();
    if bodies < 600 {
        return Err(format!("expected 600 bodies, got {bodies}"));
    }
    let basis = bench_camera();
    let outline = pcbcraft_ui_egui::board3d::bench_outline(&project)?;
    let limit = ((BASELINE_MS as f64) * REGRESSION_RATIO).ceil() as u64;
    // One sample per pixel while the camera moves, two when it rests.
    for (label, ss) in [("resting", 2), ("moving", 1)] {
        let start = pcbcraft_clock::instant_now();
        let _ = pcbcraft_ui_egui::board3d::bench_render_supersample(
            &mesh, &basis, 800, 600, ss, &outline,
        );
        let elapsed = start.elapsed().as_millis() as u64;
        println!("{label} 3D render: {elapsed} ms (gate {limit} ms)");
        if elapsed > limit {
            return Err(format!(
                "{label} 3D render took {elapsed} ms, above the {limit} ms gate (baseline {BASELINE_MS} ms + 30%)"
            ));
        }
    }
    Ok(())
}

fn bench_camera() -> pcbcraft_ui_egui::board3d::BenchBasis {
    pcbcraft_ui_egui::board3d::BenchBasis::isometric([100.0, 100.0, 0.0], 280.0)
}
