//! The 3D picture is the same as before bands, at any thread count (issue 367).
//!
//! The reference pictures in `fixtures/` are a one-thread render with the
//! current bench mesh, without the view-only outline band and backdrop shadow.
//! The thread comparison on the large board draws both. Re-bless after an
//! intended picture change: set `PCBCRAFT_3D_WRITE_REFERENCE` and run this test.

#![cfg(not(target_arch = "wasm32"))]

use pcbcraft_io::{BoardMesh, MeshLayers, bench_project_600_parts, board_mesh};
use pcbcraft_ui_egui::board3d::{
    BenchBasis, BenchOutline, bench_outline, bench_render_supersample,
};

const W: usize = 200;
const H: usize = 150;
/// Largest channel difference allowed between platforms' maths libraries.
const TOLERANCE: u8 = 2;

/// Six of the bench parts on a small board.
fn small_board() -> Result<BoardMesh, String> {
    let mut project = bench_project_600_parts();
    project.components.truncate(6);
    project.board.footprints.truncate(6);
    project.board.width = 46.0;
    project.board.height = 24.0;
    board_mesh(&project, MeshLayers::default())
}

fn camera() -> BenchBasis {
    BenchBasis::isometric([23.0, 12.0, 0.0], 60.0)
}

/// The mesh alone: no outline band and no shadow on the backdrop.
fn no_outline() -> BenchOutline {
    BenchOutline {
        band: None,
        rings: Vec::new(),
        thickness: 0.0,
    }
}

fn render(
    mesh: &BoardMesh,
    outline: &BenchOutline,
    camera: &BenchBasis,
    ss: usize,
    threads: usize,
) -> Result<Vec<u8>, String> {
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build()
        .map_err(|e| e.to_string())?;
    let picture = pool.install(|| bench_render_supersample(mesh, camera, W, H, ss, outline));
    Ok(picture.pixels.iter().flat_map(|p| p.to_array()).collect())
}

fn matches_reference(ss: usize, name: &str, reference: &[u8]) -> Result<(), String> {
    let mesh = small_board()?;
    if std::env::var_os("PCBCRAFT_3D_WRITE_REFERENCE").is_some() {
        let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
        let pixels = render(&mesh, &no_outline(), &camera(), ss, 1)?;
        return image::save_buffer(
            path,
            &pixels,
            W as u32,
            H as u32,
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|e| e.to_string());
    }
    let expected = image::load_from_memory(reference)
        .map_err(|e| e.to_string())?
        .into_rgba8()
        .into_raw();
    for threads in [1, 4] {
        let got = render(&mesh, &no_outline(), &camera(), ss, threads)?;
        if got.len() != expected.len() {
            return Err(format!("{name}: the picture changed size"));
        }
        let changed = got
            .iter()
            .zip(&expected)
            .filter(|(a, b)| a.abs_diff(**b) > TOLERANCE)
            .count();
        if changed > 0 {
            return Err(format!(
                "{name}: {changed} channels differ on {threads} threads"
            ));
        }
    }
    Ok(())
}

#[test]
fn small_board_resting_picture_is_unchanged() -> Result<(), String> {
    matches_reference(
        2,
        "board3d_small_rest.png",
        include_bytes!("fixtures/board3d_small_rest.png"),
    )
}

#[test]
fn small_board_moving_picture_is_unchanged() -> Result<(), String> {
    matches_reference(
        1,
        "board3d_small_moving.png",
        include_bytes!("fixtures/board3d_small_moving.png"),
    )
}

#[test]
fn six_hundred_parts_look_the_same_on_one_and_four_threads() -> Result<(), String> {
    let project = bench_project_600_parts();
    let mesh = board_mesh(&project, MeshLayers::default())?;
    let outline = bench_outline(&project)?;
    // The close view fills the frame with parts; the far one shows the board edge and its shadow.
    let far = BenchBasis::isometric([100.0, 100.0, 0.0], 500.0);
    for view in [camera(), far] {
        for ss in [1, 2] {
            let one = render(&mesh, &outline, &view, ss, 1)?;
            if one != render(&mesh, &outline, &view, ss, 4)? {
                return Err(format!("threads changed the picture at {ss} samples"));
            }
        }
    }
    Ok(())
}
