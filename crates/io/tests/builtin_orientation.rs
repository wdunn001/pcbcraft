//! Built in footprints must not come out mirrored in the fabrication files.
use pcbcraft_doc::Project;
use pcbcraft_io::fabrication_point;
use pcbcraft_library::{builtin_ids, generate_builtin_part, load_builtin};

#[test]
fn pins_run_counterclockwise_on_the_made_board() -> Result<(), String> {
    let mut project = Project::default();
    project.board.height = 100.0;
    for id in builtin_ids() {
        let file = load_builtin(id)?;
        for pkg in &file.package {
            let part = generate_builtin_part(&file, &pkg.id)?;
            // A footprint placed at the board origin, unrotated, on the top side.
            let pads: Vec<_> = part
                .footprint
                .pads
                .iter()
                .map(|p| fabrication_point(&project, p.position))
                .collect();
            let Some(first) = pads.first() else {
                return Err(format!("{id} {} has no pads", pkg.id));
            };
            if pads.iter().all(|p| (p.y - first.y).abs() < 0.001) {
                continue;
            }
            let twice_area: f64 = pads
                .iter()
                .zip(pads.iter().cycle().skip(1))
                .map(|(a, b)| a.x * b.y - b.x * a.y)
                .sum();
            assert!(twice_area > 0.0, "{id} {} is mirrored", pkg.id);
        }
    }
    Ok(())
}
