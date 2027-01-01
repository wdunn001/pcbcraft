//! Pad 1 corner alignment across Layout, library preview and the 3D top view.

use super::super::*;
use super::modifiers::screen_of;
use super::support::*;
use egui::{Color32, Pos2};
use pcbcraft_doc::LibraryFootprint;
use pcbcraft_io::{MeshLayers, PartKind, board_mesh};
use pcbcraft_library::read_footprint;
use serde_json::json;
const SKEWED: &str = "(footprint \"Skewed\" (layer \"F.Cu\") \
    (pad \"1\" smd rect (at -2 -1) (size 1 1) (layers \"F.Cu\" \"F.Paste\" \"F.Mask\")) \
    (pad \"2\" smd rect (at 2 1) (size 2 2) (layers \"F.Cu\" \"F.Paste\" \"F.Mask\")))";

fn assign_skewed_to_r1(app: &mut App) -> Result<(), String> {
    let definition = read_footprint(SKEWED).map_err(|e| e.to_string())?;
    {
        let mut session = app
            .session
            .lock()
            .map_err(|_| "could not open the design session")?;
        let part = session
            .project
            .components
            .iter_mut()
            .find(|c| c.reference == "R1")
            .ok_or("the practice design should carry R1")?;
        part.library_footprint = Some(LibraryFootprint {
            library: "project".into(),
            definition,
        });
    }
    if !app.tool_call("board.sync", json!({})) {
        return Err("the board should pick up the skewed footprint on R1".into());
    }
    Ok(())
}

fn north_west_screen(one: Pos2, two: Pos2) -> bool {
    one.x < two.x && one.y < two.y
}

fn shape_centroid(points: &[Pos2]) -> Pos2 {
    let n = points.len() as f32;
    let (sx, sy) = points
        .iter()
        .fold((0.0f32, 0.0f32), |(x, y), p| (x + p.x, y + p.y));
    Pos2::new(sx / n, sy / n)
}

fn filled_copper_centroid_near(shape: &egui::Shape, copper: Color32, near: Pos2) -> Option<Pos2> {
    let near_point = |points: &[Pos2]| -> Option<Pos2> {
        let c = shape_centroid(points);
        (c.distance(near) < 24.0).then_some(c)
    };
    match shape {
        egui::Shape::Path(path) if path.closed && path.fill == copper => near_point(&path.points),
        egui::Shape::Mesh(mesh) => mesh
            .vertices
            .first()
            .filter(|_| mesh.vertices.iter().all(|v| v.color == copper))
            .map(|_| {
                let pts: Vec<Pos2> = mesh.vertices.iter().map(|v| v.pos).collect();
                shape_centroid(&pts)
            })
            .filter(|c| c.distance(near) < 24.0),
        egui::Shape::Vec(inner) => inner
            .iter()
            .find_map(|child| filled_copper_centroid_near(child, copper, near)),
        _ => None,
    }
}

fn layout_pad_centroids(
    output: &egui::FullOutput,
    app: &App,
    near_one: Pos2,
    near_two: Pos2,
) -> Result<(Pos2, Pos2), String> {
    let copper = app.art().top_copper;
    let mut one = None;
    let mut two = None;
    for clipped in &output.shapes {
        if let Some(c) = filled_copper_centroid_near(&clipped.shape, copper, near_one) {
            one = Some(c);
        }
        if let Some(c) = filled_copper_centroid_near(&clipped.shape, copper, near_two) {
            two = Some(c);
        }
    }
    Ok((
        one.ok_or("pad 1 copper was not painted near its board position")?,
        two.ok_or("pad 2 copper was not painted near its board position")?,
    ))
}

#[test]
fn a_newcomer_sees_pin_one_in_the_same_corner_in_the_preview_and_on_the_board() -> Result<(), String>
{
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    assign_skewed_to_r1(&mut app)?;
    app.refresh();
    let fp = app
        .project
        .board
        .footprints
        .iter()
        .find(|f| {
            app.project
                .component(f.component)
                .is_some_and(|c| c.reference == "R1")
        })
        .ok_or("R1 should have a footprint on the board")?;
    let one = fp.pad_position("1").ok_or("pad 1 should exist")?;
    let two = fp.pad_position("2").ok_or("pad 2 should exist")?;
    let ctx = egui::Context::default();
    app.change_tab(Tab::Pcb);
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let hint_one = screen_of(&app, one);
    let hint_two = screen_of(&app, two);
    let layout_output = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let (drawn_one, drawn_two) = layout_pad_centroids(&layout_output, &app, hint_one, hint_two)?;
    assert!(
        north_west_screen(drawn_one, drawn_two),
        "on Layout pad 1 should be painted north west of pad 2: {drawn_one:?} vs {drawn_two:?}"
    );
    app.change_tab(Tab::Board3d);
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    tap_segment(&ctx, &mut app, "3D view", 0.0, f32::INFINITY, 1, 4)?;
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let rect = app.view3d.rect;
    let mesh = board_mesh(&app.project, MeshLayers::default())?;
    let copper = mesh
        .parts
        .iter()
        .find(|p| p.kind == PartKind::CopperTop)
        .ok_or("top copper should be in the board mesh")?;
    let mesh_centroid = |target: pcbcraft_geom::Point| -> Result<pcbcraft_geom::Point, String> {
        let mut sum = [0.0, 0.0];
        let mut n = 0usize;
        for pos in &copper.positions {
            let dx = pos[0] - target.x;
            let dy = pos[1] - target.y;
            if dx * dx + dy * dy < 2.25 {
                sum[0] += pos[0];
                sum[1] += pos[1];
                n += 1;
            }
        }
        if n < 8 {
            return Err(format!("not enough copper vertices near {target:?}"));
        }
        Ok(pcbcraft_geom::Point::new(
            sum[0] / n as f64,
            sum[1] / n as f64,
        ))
    };
    let mesh_one = mesh_centroid(one)?;
    let mesh_two = mesh_centroid(two)?;
    assert!(
        mesh_one.x < mesh_two.x && mesh_one.y > mesh_two.y,
        "mesh copper should keep pad 1 north west of pad 2: {mesh_one:?} vs {mesh_two:?}"
    );
    let copper_z = crate::board3d::copper_top_surface_z(&mesh)?;
    let (top_one, _) = app
        .view3d
        .project_point(rect, [one.x, one.y, copper_z])
        .ok_or("pad 1 should show in the 3D top view")?;
    let (top_two, _) = app
        .view3d
        .project_point(rect, [two.x, two.y, copper_z])
        .ok_or("pad 2 should show in the 3D top view")?;
    assert!(
        top_one.x < top_two.x && top_one.y < top_two.y,
        "pad 1 should be drawn north west of pad 2: {top_one:?} vs {top_two:?}"
    );
    crate::board3d::assert_skewed_pad_copper_halos_on_top_view(
        &app.view3d,
        &mesh,
        rect,
        one,
        two,
        copper_z,
    )?;
    let def = read_footprint(SKEWED).map_err(|e| e.to_string())?;
    let image =
        crate::library_dock::footprint_image(&def, Color32::WHITE, Color32::GRAY, Color32::BLACK);
    let w = image.width();
    let mut left = Vec::new();
    let mut right = Vec::new();
    for row in 0..image.height() {
        for col in 0..w {
            let px = image[(col, row)];
            if px != Color32::WHITE {
                continue;
            }
            let p = Pos2::new(col as f32, row as f32);
            if col < w / 2 {
                left.push(p);
            } else {
                right.push(p);
            }
        }
    }
    let c1 = shape_centroid(&left);
    let c2 = shape_centroid(&right);
    assert!(
        north_west_screen(c1, c2),
        "the footprint preview should paint pad 1 north west of pad 2: {c1:?} vs {c2:?}"
    );
    assert!(
        left.len() * 2 < right.len(),
        "pad 2 is twice as large as pad 1 in the footprint file: {} vs {} pixels",
        left.len(),
        right.len()
    );
    Ok(())
}
