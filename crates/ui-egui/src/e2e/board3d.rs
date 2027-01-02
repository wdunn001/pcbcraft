use super::super::bottom_sheet::SheetTab;
use super::super::*;
use super::support::*;

fn open_preferences_appearance(ctx: &egui::Context, app: &mut App) -> Result<(), String> {
    authoring::tests::tap(ctx, app, "Edit")?;
    authoring::tests::tap(ctx, app, "Preferences")?;
    for _ in 0..3 {
        frame(ctx, app, vec![], egui::Modifiers::NONE);
    }
    Ok(())
}

fn pick_theme_segment(ctx: &egui::Context, app: &mut App, slot: usize) -> Result<(), String> {
    tap_dialog_segment(ctx, app, "Theme", slot, 3)
}

fn open_3d() -> Result<(egui::Context, App, Id), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.refresh();
    let j1 = app
        .project
        .components
        .iter()
        .find(|c| c.reference == "J1")
        .map(|c| c.id)
        .ok_or("the practice design should carry J1")?;
    app.change_tab(Tab::Board3d);
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    Ok((ctx, app, j1))
}

fn drag(ctx: &egui::Context, app: &mut App, from: egui::Pos2, by: egui::Vec2) {
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    frame(
        ctx,
        app,
        vec![egui::Event::PointerMoved(from)],
        egui::Modifiers::NONE,
    );
    frame(ctx, app, vec![button(from, true)], egui::Modifiers::NONE);
    for step in 1..=6 {
        let pos = from + by * (step as f32 / 6.0);
        frame(
            ctx,
            app,
            vec![egui::Event::PointerMoved(pos)],
            egui::Modifiers::NONE,
        );
    }
    frame(
        ctx,
        app,
        vec![button(from + by, false)],
        egui::Modifiers::NONE,
    );
    frame(ctx, app, vec![], egui::Modifiers::NONE);
}

// This is the umbrella check for issue 357.
// Every part shows a model or a generated body and metal pins make parts read as real.
#[test]
fn a_newcomer_opens_the_3d_view_and_every_part_shows_a_model_or_a_generated_body_with_pins()
-> Result<(), String> {
    let (ctx, mut app, _) = open_3d()?;
    let mesh = pcbcraft_io::board_mesh(&app.project, pcbcraft_io::MeshLayers::default())?;
    let bodies = mesh
        .parts
        .iter()
        .filter(|p| p.kind == pcbcraft_io::PartKind::Body)
        .collect::<Vec<_>>();
    for component in &app.project.components {
        if !bodies.iter().any(|b| b.name == component.reference) {
            return Err(format!(
                "component {} shows no body in the 3D view",
                component.reference
            ));
        }
    }
    let leads = mesh
        .parts
        .iter()
        .filter(|p| p.materials.contains(&pcbcraft_io::MaterialClass::TinLead))
        .count();
    if leads == 0 {
        return Err("the 3D view shows no metal pins on the parts".to_string());
    }
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    Ok(())
}

#[test]
fn a_newcomer_opens_the_3d_view_and_sees_the_parts() -> Result<(), String> {
    let (ctx, mut app, _) = open_3d()?;
    assert!(
        paints_text(&ctx, &mut app, "Drag to turn the board.")?,
        "the 3D tab shows its hint with no GPU renderer"
    );
    assert!(
        paints_text(&ctx, &mut app, "J1")?,
        "the Layers tree names the connector"
    );
    assert!(
        paints_text(&ctx, &mut app, "default boxes")?,
        "the tab says bodies are default boxes"
    );
    let output = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        output
            .shapes
            .iter()
            .any(|s| matches!(s.shape, egui::Shape::Mesh(_))),
        "the board is drawn as triangles"
    );
    Ok(())
}

#[test]
fn a_newcomer_turns_the_board_around_in_3d() -> Result<(), String> {
    let (ctx, mut app, _) = open_3d()?;
    let before = (app.view3d.yaw, app.view3d.pitch);
    let rect = app.view3d.rect;
    assert!(rect.width() > 100.0, "the viewport has a size");
    drag(&ctx, &mut app, rect.center(), egui::vec2(80.0, 30.0));
    let after = (app.view3d.yaw, app.view3d.pitch);
    assert!(
        (after.0 - before.0).abs() > 0.1,
        "dragging sideways turns the board: {before:?} -> {after:?}"
    );
    assert!(
        (after.1 - before.1).abs() > 0.05,
        "dragging down tilts the board: {before:?} -> {after:?}"
    );
    Ok(())
}

#[test]
fn a_newcomer_clicks_a_part_in_3d_and_sees_its_properties() -> Result<(), String> {
    let (ctx, mut app, j1) = open_3d()?;
    let (lo, hi) = app
        .view3d
        .body_bounds(j1)
        .ok_or("J1 should have a body in the mesh")?;
    let top = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, hi[2]];
    let (pos, _) = app
        .view3d
        .project_point(app.view3d.rect, top)
        .ok_or("the top of J1 should be in view")?;
    assert!(app.selected != Some(j1), "nothing is selected at first");
    for pressed in [true, false] {
        frame(
            &ctx,
            &mut app,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            egui::Modifiers::NONE,
        );
    }
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let j1_fp = app
        .project
        .board
        .footprints
        .iter()
        .find(|f| f.component == j1)
        .map(|f| f.id)
        .ok_or("J1 should have a footprint on the practice board")?;
    assert_eq!(
        app.selected,
        Some(j1_fp),
        "a click on J1 in the viewport keeps the footprint id so the tree can mark its row"
    );
    assert!(
        paints_text(&ctx, &mut app, "5V input")?,
        "the inspector shows J1's value"
    );
    let row = format!("components/fp:{j1_fp}");
    assert!(
        app.tree.expanded.contains("components"),
        "the Parts branch opens when J1 is picked in 3D: {:?}",
        app.tree.expanded
    );
    assert_eq!(
        app.tree.cursor.as_deref(),
        Some(row.as_str()),
        "the tree cursor rests on J1's row after a 3D pick"
    );
    assert!(
        app.view3d.has_cached_picture(),
        "the 3D viewport should paint a cached frame after the pick"
    );
    assert_eq!(
        app.view3d.cached_picture_selection(),
        Some(j1),
        "the cached frame should highlight J1 by component id while app.selected stays the footprint id {:?}",
        app.selected
    );
    Ok(())
}

#[test]
fn a_newcomer_picks_a_part_from_the_layers_tree_in_3d() -> Result<(), String> {
    let (ctx, mut app, j1) = open_3d()?;
    tap_left(&ctx, &mut app, "J1")?;
    let reference = app
        .selected
        .and_then(|id| app.project.footprint(id).map(|f| f.component))
        .or(app.selected)
        .and_then(|id| app.project.component(id))
        .map(|c| c.reference.clone());
    assert_eq!(
        reference.as_deref(),
        Some("J1"),
        "a Parts row selects the part in 3D too (J1 is {j1}, selected {:?})",
        app.selected
    );
    for _ in 0..5 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        app.view3d.has_cached_picture(),
        "the 3D viewport should paint a cached frame after a tree pick"
    );
    assert_eq!(
        app.view3d.cached_picture_selection(),
        Some(j1),
        "the cached frame should highlight J1 by component id after a Layers row click"
    );
    Ok(())
}

/// Give J1 a footprint that names `model_path`, then open the 3D tab and let
/// the loader settle. The edit goes through the session so a refresh keeps it.
fn open_3d_with_model(model_path: &str) -> Result<(egui::Context, App, Id), String> {
    open_3d_with_model_part(model_path, None)
}

/// [`open_3d_with_model`] where the footprint also names one part inside the file.
fn open_3d_with_model_part(
    model_path: &str,
    cad_part: Option<&str>,
) -> Result<(egui::Context, App, Id), String> {
    let (ctx, mut app, j1) = open_3d()?;
    {
        let mut s = app.session.lock().map_err(|_| "session lock")?;
        let mut pads = vec![];
        for f in s
            .project
            .board
            .footprints
            .iter_mut()
            .filter(|f| f.component == j1)
        {
            for p in &mut f.pads {
                let mut g = authoring::new_pad(&p.number, p.diameter);
                g.position = p.offset;
                g.size = pcbcraft_geom::Point::new(p.diameter, p.diameter);
                p.geometry = Some(g.clone());
                pads.push(g);
            }
        }
        let c = s
            .project
            .components
            .iter_mut()
            .find(|c| c.id == j1)
            .ok_or("J1 vanished")?;
        c.library_footprint = Some(pcbcraft_doc::LibraryFootprint {
            library: "test".into(),
            definition: pcbcraft_library::FootprintDefinition {
                name: "WithModel".into(),
                description: String::new(),
                keywords: String::new(),
                pads,
                graphics: vec![],
                model: Some(pcbcraft_library::Model3D {
                    path: model_path.into(),
                    offset: [0.0; 3],
                    scale: [1.0; 3],
                    rotate: [0.0; 3],
                    cad_part: cad_part.map(str::to_owned),
                    raw_source: String::new(),
                    body_id: Default::default(),
                    embedded: Default::default(),
                }),
                rules: None,
                box_body: None,
                source: None,
                raw_source: String::new(),
                unsupported: vec![],
                retained: vec![],
            },
        });
        s.revision += 1;
    }
    app.refresh();
    // The model file loads on a worker thread. Until the view has noted the
    // part there is no status at all, and then it reads Loading, so wait for
    // an answer (loaded or failed) or for the build to report its error.
    waits_until(&ctx, &mut app, |app| {
        app.view3d.build_error().is_some()
            || !matches!(
                app.view3d.model_status(j1),
                None | Some(pcbcraft_io::ModelStatus::Loading)
            )
    });
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    if let Some(e) = app.view3d.build_error() {
        return Err(format!("the 3D view could not be built: {e}"));
    }
    Ok((ctx, app, j1))
}

fn scratch_file(name: &str, bytes: &[u8]) -> Result<String, String> {
    let dir = std::env::temp_dir().join(format!("pcbcraft-3d-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join(name);
    std::fs::write(&file, bytes).map_err(|e| e.to_string())?;
    file.to_str().map(str::to_string).ok_or("path".into())
}

#[test]
fn a_newcomer_sees_the_real_part_model_in_3d() -> Result<(), String> {
    let (_, _, j1) = open_3d()?;
    let box_triangles = {
        let (_, app, _) = open_3d()?;
        app.view3d.body_triangles(j1).ok_or("J1 box")?
    };
    let path = scratch_file(
        "wedge.gltf",
        include_bytes!("../../../io/tests/fixtures/wedge.gltf"),
    )?;
    let (_ctx, app, j1) = open_3d_with_model(&path)?;
    assert_eq!(
        app.view3d.model_status(j1),
        Some(pcbcraft_io::ModelStatus::Loaded)
    );
    let triangles = app.view3d.body_triangles(j1).ok_or("J1 body")?;
    assert_eq!(
        triangles, 2,
        "the wedge has two faces, the box had {box_triangles}"
    );
    assert_ne!(triangles, box_triangles);
    assert_eq!(app.view3d.body_family(j1).as_deref(), Some("model"));
    let (lo, hi) = app.view3d.body_bounds(j1).ok_or("bounds")?;
    assert!(
        (hi[0] - lo[0] - 4.0).abs() < 1e-3 && (hi[1] - lo[1] - 3.0).abs() < 1e-3,
        "the 4 by 3 millimetre wedge sits on the board: {lo:?} {hi:?}"
    );
    Ok(())
}

/// A model file with two parts: a 1 by 1 millimetre triangle on the root and a
/// 4 by 3 millimetre triangle on the part named "Lid".
fn two_part_model_file() -> String {
    json!({
        "format": "solidcraft/22",
        "name": "Two parts",
        "units": "mm",
        "next_id": 2,
        "components": [
            {"id": 0, "name": "Root", "parent": 0},
            {"id": 5, "name": "Lid", "parent": 0}
        ],
        "features": [
            {"id": 1, "name": "Base", "type": "mesh_import", "file": "t",
             "meshes": [{"name": "Base",
                "positions": [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
                "triangles": [0, 1, 2]}]},
            {"id": 2, "name": "Lid", "type": "mesh_import", "file": "t", "component": 5,
             "meshes": [{"name": "Lid",
                "positions": [0.0, 0.0, 0.0, 4.0, 0.0, 0.0, 0.0, 3.0, 0.0],
                "triangles": [0, 1, 2]}]}
        ]
    })
    .to_string()
}

#[test]
fn a_newcomer_sees_the_named_part_of_a_model_file_in_3d() -> Result<(), String> {
    let path = scratch_file("two-parts.solidcraft", two_part_model_file().as_bytes())?;
    let (_ctx, app, j1) = open_3d_with_model_part(&path, Some("Lid"))?;
    assert_eq!(
        app.view3d.model_status(j1),
        Some(pcbcraft_io::ModelStatus::Loaded),
        "the named part loads from the file"
    );
    assert_eq!(app.view3d.body_family(j1).as_deref(), Some("model"));
    let (lo, hi) = app.view3d.body_bounds(j1).ok_or("bounds")?;
    assert!(
        (hi[0] - lo[0] - 4.0).abs() < 1e-3 && (hi[1] - lo[1] - 3.0).abs() < 1e-3,
        "the 4 by 3 millimetre Lid is on the board, not the root: {lo:?} {hi:?}"
    );
    let (_ctx, whole, j1) = open_3d_with_model_part(&path, None)?;
    let (lo, hi) = whole.view3d.body_bounds(j1).ok_or("bounds")?;
    assert!(
        (hi[0] - lo[0] - 1.0).abs() < 1e-3 && (hi[1] - lo[1] - 1.0).abs() < 1e-3,
        "without a part name the root loads: {lo:?} {hi:?}"
    );
    let output_has_mesh = {
        let ctx = egui::Context::default();
        let mut app = app;
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE)
            .shapes
            .iter()
            .any(|s| matches!(s.shape, egui::Shape::Mesh(_)))
    };
    assert!(output_has_mesh, "the 3D view output draws triangles");
    Ok(())
}

#[test]
fn a_newcomer_sees_why_a_model_did_not_load() -> Result<(), String> {
    let path = scratch_file("broken.gltf", b"this is not a model")?;
    let (ctx, mut app, j1) = open_3d_with_model(&path)?;
    assert!(
        matches!(
            app.view3d.model_status(j1),
            Some(pcbcraft_io::ModelStatus::Failed(_))
        ),
        "a corrupt file is a failure, not a crash"
    );
    assert_eq!(
        app.view3d.body_family(j1).as_deref().map(|f| f != "model"),
        Some(true),
        "the default box stays"
    );
    assert!(
        paints_text(&ctx, &mut app, "Box kept.")?,
        "the 3D tab says the box was kept"
    );
    assert!(
        paints_text(&ctx, &mut app, "could not be read")?,
        "the 3D tab says why in plain words"
    );
    assert!(
        app.message.contains("Model load failed") || app.message.contains("could not be read"),
        "the status line shows the model load failure: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_sees_a_model_load_failure_in_the_message_strip() -> Result<(), String> {
    let path = scratch_file("broken.gltf", b"this is not a model")?;
    let (_ctx, app, _j1) = open_3d_with_model(&path)?;
    assert!(
        app.message.contains("Model load failed"),
        "the message strip names the failed file: {}",
        app.message
    );
    assert!(
        app.message.contains("broken.gltf"),
        "the message strip names the file: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_finds_a_relative_model_beside_the_library_folder() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let bytes = include_bytes!("../../../io/tests/fixtures/wedge.gltf");
    std::fs::write(dir.path().join("wedge.gltf"), bytes).map_err(|e| e.to_string())?;
    let folder = dir.path().to_string_lossy().into_owned();
    let (ctx, mut app, j1) = open_3d()?;
    assert!(
        app.tool_call("library.link", json!({"name": "test", "path": folder})),
        "the library folder links: {}",
        app.message
    );
    {
        let mut s = app.session.lock().map_err(|_| "session lock")?;
        let mut pads = vec![];
        for f in s
            .project
            .board
            .footprints
            .iter_mut()
            .filter(|f| f.component == j1)
        {
            for p in &mut f.pads {
                let mut g = authoring::new_pad(&p.number, p.diameter);
                g.position = p.offset;
                g.size = pcbcraft_geom::Point::new(p.diameter, p.diameter);
                p.geometry = Some(g.clone());
                pads.push(g);
            }
        }
        let c = s
            .project
            .components
            .iter_mut()
            .find(|c| c.id == j1)
            .ok_or("J1 vanished")?;
        c.library_footprint = Some(pcbcraft_doc::LibraryFootprint {
            library: "test".into(),
            definition: pcbcraft_library::FootprintDefinition {
                name: "WithModel".into(),
                description: String::new(),
                keywords: String::new(),
                pads,
                graphics: vec![],
                model: Some(pcbcraft_library::Model3D {
                    path: "wedge.gltf".into(),
                    offset: [0.0; 3],
                    scale: [1.0; 3],
                    rotate: [0.0; 3],
                    cad_part: None,
                    raw_source: String::new(),
                    body_id: Default::default(),
                    embedded: Default::default(),
                }),
                rules: None,
                box_body: None,
                source: None,
                raw_source: String::new(),
                unsupported: vec![],
                retained: vec![],
            },
        });
        s.revision += 1;
    }
    app.refresh();
    waits_until(&ctx, &mut app, |app| {
        app.view3d.build_error().is_some()
            || !matches!(
                app.view3d.model_status(j1),
                None | Some(pcbcraft_io::ModelStatus::Loading)
            )
    });
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    if let Some(e) = app.view3d.build_error() {
        return Err(format!("the 3D view could not be built: {e}"));
    }
    assert_eq!(
        app.view3d.model_status(j1),
        Some(pcbcraft_io::ModelStatus::Loaded),
        "the relative model beside the library folder loads"
    );
    let triangles = app.view3d.body_triangles(j1).ok_or("J1 body")?;
    assert_eq!(triangles, 2, "the wedge has two faces");
    Ok(())
}

#[test]
fn a_newcomer_with_many_missing_models_still_sees_the_board() -> Result<(), String> {
    let (ctx, mut app, _j1) = open_3d()?;
    let before = app.view3d.rect.height();
    for n in 0..150u64 {
        app.view3d
            .note_failed(10_000 + n, "The model file part.step was not found.");
    }
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        paints_text(&ctx, &mut app, "150 part models not found")?,
        "one line says how many models are missing"
    );
    assert!(
        !paints_text(&ctx, &mut app, "Box kept.")?,
        "the long list is not painted until it is asked for"
    );
    let after = app.view3d.rect.height();
    assert!(
        after > 200.0 && after + 1.0 >= before - 40.0,
        "the board viewport stays tall: {before} before, {after} after"
    );
    app.view3d.notes_open = true;
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        app.view3d.rect.height() > 120.0,
        "an open list is bounded and leaves the board visible"
    );
    Ok(())
}

#[test]
fn a_newcomer_looks_from_the_top_and_resets_the_3d_view() -> Result<(), String> {
    let (ctx, mut app, _j1) = open_3d()?;
    app.view3d.yaw = 0.3;
    super::support::tap_segment(&ctx, &mut app, "3D view", 0.0, f32::INFINITY, 1, 4)?;
    assert!(
        (app.view3d.yaw - crate::board3d::VIEW_CARDINAL_YAW).abs() < 1e-9,
        "Top view looks straight down at the board"
    );
    assert!(
        (app.view3d.pitch - crate::board3d::VIEW_TOP_PITCH).abs() < 1e-9,
        "Top view pitch matches the preset"
    );
    app.view3d.yaw = 0.9;
    tap_id(&ctx, &mut app, "icon:board3d-fit")?;
    assert!(
        (app.view3d.yaw - 0.9).abs() > 1e-9,
        "Reset view frames the board again"
    );
    Ok(())
}

#[test]
fn a_newcomer_sees_a_flipped_part_hang_below_the_board() -> Result<(), String> {
    let (ctx, mut app, _) = open_3d()?;
    // Find J1's footprint id; fall back to R1 if J1 is through-hole and flip fails.
    let component_ids: Vec<Id> = app
        .project
        .components
        .iter()
        .filter(|c| c.reference == "J1" || c.reference == "R1")
        .map(|c| c.id)
        .collect();
    let fp_id = component_ids
        .iter()
        .find_map(|&comp_id| {
            app.project
                .board
                .footprints
                .iter()
                .find(|f| f.component == comp_id)
                .map(|f| f.id)
        })
        .ok_or("the practice design should place J1 or R1")?;
    let before = app
        .view3d
        .body_bounds(component_ids[0])
        .ok_or("the first part should have a body in the mesh")?;
    let top = before.1[2];
    assert!(
        top >= 0.0,
        "the part sits on the board top face before the flip (z={top})"
    );
    app.tool_call("footprint.flip", json!({"id": fp_id}));
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let after = app
        .view3d
        .body_bounds(component_ids[0])
        .ok_or("the flipped part should still have a body in the mesh")?;
    assert!(
        after.1[2] <= 1e-6,
        "the flipped part hangs below the board bottom face (z={:.4})",
        after.1[2]
    );
    let output = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        output
            .shapes
            .iter()
            .any(|s| matches!(s.shape, egui::Shape::Mesh(_))),
        "the flipped board still draws as triangles"
    );
    app.tool_call("undo", json!({}));
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let restored = app
        .view3d
        .body_bounds(component_ids[0])
        .ok_or("the part should still have a body after undo")?;
    assert!(
        restored.0[2] >= -1e-6,
        "undo puts the part back above the board (z={:.4})",
        restored.0[2]
    );
    Ok(())
}

#[test]
fn a_newcomer_shows_an_enclosure_around_the_board() -> Result<(), String> {
    let (ctx, mut app, _) = open_3d()?;
    assert!(
        !paints_text(&ctx, &mut app, "Enclosure")?,
        "the Enclosure toggle stays hidden while the board has no enclosure"
    );
    let mesh = pcbcraft_io::board_mesh(&app.project, pcbcraft_io::MeshLayers::default())?;
    let json = pcbcraft_io::solidcraft_board(
        &app.project,
        &mesh,
        pcbcraft_io::SolidcraftLayers::default(),
    )?;
    let path =
        std::env::temp_dir().join(format!("pcbcraft-case-{}.solidcraft", std::process::id()));
    std::fs::write(&path, json).map_err(|e| e.to_string())?;
    let imported = app.tool_call(
        "board.enclosure.import",
        json!({ "path": path.to_string_lossy() }),
    );
    std::fs::remove_file(&path).map_err(|e| e.to_string())?;
    assert!(imported, "the enclosure file imports");
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let visible = |app: &App| app.project.board.enclosure.as_ref().map(|e| e.visible);
    let enclosure_parts = |app: &App| app.view3d.part_count_in_family("enclosure");
    assert_eq!(
        visible(&app),
        Some(true),
        "an imported enclosure starts shown"
    );
    assert!(
        enclosure_parts(&app) > 0,
        "the 3D view draws the enclosure bodies"
    );
    tap_id(&ctx, &mut app, "checkbox:Enclosure")?;
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert_eq!(visible(&app), Some(false), "the toggle hides the enclosure");
    assert_eq!(enclosure_parts(&app), 0, "a hidden enclosure draws nothing");
    tap_id(&ctx, &mut app, "checkbox:Enclosure")?;
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert_eq!(visible(&app), Some(true), "the toggle shows it again");
    assert!(enclosure_parts(&app) > 0, "the bodies are back");
    Ok(())
}

// Issue 627: a mounting hole drilled through the board shows as a cutout in the 3D view.
#[test]
fn a_newcomer_drills_a_mounting_hole_and_sees_it_cut_in_the_3d_view() -> Result<(), String> {
    let (ctx, mut app, _) = open_3d()?;
    let before = app.view3d.board_slab_vertex_count();
    assert!(before > 0, "the 3D view builds a board slab");
    let (x, y) = (
        app.project.board.width / 2.0,
        app.project.board.height / 2.0,
    );
    let placed = app.tool_call(
        "board.hole_place",
        json!({ "position": { "x": x, "y": y }, "diameter": 3.2 }),
    );
    assert!(placed, "the mounting hole is drilled");
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        !app.project.board.holes.is_empty(),
        "the board now carries a hole"
    );
    assert!(
        app.view3d.board_slab_vertex_count() > before,
        "the 3D board shows the hole as a cutout wall"
    );
    Ok(())
}

/// Turns J1 into an eight-pin dual in-line chip marked LM358, the way a library
/// part would arrive, so its body is large enough to carry printed text.
fn make_j1_a_marked_ic(app: &mut App, j1: Id) -> Result<(), String> {
    {
        let mut s = app.session.lock().map_err(|_| "session lock")?;
        let mut geometry = vec![];
        for i in 0..4 {
            let x = -3.81 + 2.54 * f64::from(i);
            for (number, y) in [(i + 1, -3.81), (i + 5, 3.81)] {
                let mut g = authoring::new_pad(&number.to_string(), 0.0);
                g.pad_type = "thru_hole".into();
                g.layers = vec!["*.Cu".into()];
                g.position = pcbcraft_geom::Point::new(x, y);
                g.size = pcbcraft_geom::Point::new(1.6, 1.6);
                g.drill = Some(pcbcraft_library::Drill {
                    size: pcbcraft_geom::Point::new(0.8, 0.8),
                    offset: pcbcraft_geom::Point::new(0.0, 0.0),
                });
                geometry.push(g);
            }
        }
        let c = s
            .project
            .components
            .iter_mut()
            .find(|c| c.id == j1)
            .ok_or("J1 vanished")?;
        // Pins the connector already had keep their nets, so its wires stay valid.
        let old_pins = c.pins.clone();
        let pins: Vec<pcbcraft_doc::Pin> = geometry
            .iter()
            .map(|g| {
                old_pins
                    .iter()
                    .find(|p| p.number == g.number)
                    .cloned()
                    .unwrap_or_else(|| pcbcraft_doc::Pin {
                        number: g.number.clone(),
                        name: g.number.clone(),
                        offset: pcbcraft_geom::Point::new(0.0, 0.0),
                        net: None,
                        electrical_type: "passive".into(),
                        direction: None,
                        unit: 1,
                        appearances: Default::default(),
                    })
            })
            .collect();
        let pads: Vec<pcbcraft_doc::Pad> = geometry
            .iter()
            .map(|g| pcbcraft_doc::Pad {
                number: g.number.clone(),
                offset: g.position,
                diameter: 1.6,
                net: pins
                    .iter()
                    .find(|p| p.number == g.number)
                    .and_then(|p| p.net),
                castellated: None,
                geometry: Some(g.clone()),
            })
            .collect();
        c.kind = "ic".into();
        c.value = "LM358".into();
        c.pins = pins;
        c.library_footprint = Some(pcbcraft_doc::LibraryFootprint {
            library: "test".into(),
            definition: pcbcraft_library::FootprintDefinition {
                name: "T".into(),
                description: String::new(),
                keywords: String::new(),
                pads: geometry,
                graphics: vec![],
                model: None,
                rules: None,
                box_body: None,
                source: None,
                raw_source: String::new(),
                unsupported: vec![],
                retained: vec![],
            },
        });
        for f in s
            .project
            .board
            .footprints
            .iter_mut()
            .filter(|f| f.component == j1)
        {
            f.pads = pads.clone();
        }
        s.revision += 1;
    }
    app.refresh();
    Ok(())
}

const PART_MARKING: &str = "button:Marking";

#[test]
fn a_newcomer_sees_the_chip_marking_in_3d_and_switches_it_off() -> Result<(), String> {
    let (ctx, mut app, j1) = open_3d()?;
    make_j1_a_marked_ic(&mut app, j1)?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    if let Some(e) = app.view3d.build_error() {
        return Err(format!("the 3D view could not be built: {e}"));
    }
    let shown = app
        .view3d
        .marking_triangles(j1)
        .ok_or("the chip should have a body in the 3D output")?;
    tap_id(&ctx, &mut app, PART_MARKING)?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let hidden = app
        .view3d
        .marking_triangles(j1)
        .ok_or("the chip should keep its body with marking off")?;
    assert!(
        shown > hidden,
        "the printed text adds triangles to the body ({shown} with it, {hidden} without)"
    );
    tap_id(&ctx, &mut app, PART_MARKING)?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert_eq!(
        app.view3d.marking_triangles(j1),
        Some(shown),
        "switching the option back on prints the text again"
    );
    Ok(())
}

/// The component under the point of the 3D view where `at` on the top face is drawn.
fn part_under(app: &App, at: Point) -> Result<Option<Id>, String> {
    let rect = app.view3d.rect;
    let top = [at.x, at.y, app.project.board.thickness];
    let (pos, _) = app
        .view3d
        .project_point(rect, top)
        .ok_or("the point is in front of the camera")?;
    Ok(app.view3d.pick(rect, pos).map(|(id, _)| id))
}

/// True when the board slab has a top face triangle over `at`.
fn slab_covers(app: &App, at: Point) -> Result<bool, String> {
    let mesh = pcbcraft_io::board_mesh(&app.project, pcbcraft_io::MeshLayers::default())?;
    let slab = mesh
        .parts
        .iter()
        .find(|p| p.kind == pcbcraft_io::PartKind::Board)
        .ok_or("the 3D view has no board")?;
    let top = app.project.board.thickness;
    Ok(slab.indices.as_chunks::<3>().0.iter().any(|t| {
        let v = t.map(|i| slab.positions[i as usize]);
        let sides = [0, 1, 2].map(|i| {
            let (a, b) = (v[i], v[(i + 1) % 3]);
            (b[0] - a[0]) * (at.y - a[1]) - (b[1] - a[1]) * (at.x - a[0])
        });
        v.iter().all(|p| (p[2] - top).abs() < 1e-9) && sides.iter().all(|s| *s > 0.0)
    }))
}

#[test]
fn a_newcomer_adds_a_cutout_and_sees_it_in_the_3d_view() -> Result<(), String> {
    let (ctx, mut app, _) = open_3d()?;
    let board = &app.project.board;
    let centre = Point::new(board.width / 2.0 + 0.1, board.height / 2.0 + 0.2);
    assert!(
        slab_covers(&app, centre)?,
        "before the cutout the board is solid in the middle"
    );
    let before = app.view3d.board_slab_vertex_count();
    let added = app.tool_call(
        "board.cutout.add",
        json!({ "center": { "x": centre.x, "y": centre.y }, "radius": 3.0 }),
    );
    assert!(added, "the cutout is added to the board");
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        app.view3d.board_slab_vertex_count() > before,
        "the 3D board gains the walls of the cutout"
    );
    assert!(!slab_covers(&app, centre)?, "the board is open there");
    assert_eq!(
        part_under(&app, centre)?,
        None,
        "clicking through the cutout picks nothing"
    );
    Ok(())
}

#[test]
fn a_newcomer_cuts_a_notch_at_the_board_edge_and_sees_it_in_3d() -> Result<(), String> {
    let (ctx, mut app, _) = open_3d()?;
    let width = app.project.board.width;
    let inside = Point::new(width / 2.0 + 0.1, 1.2);
    assert!(
        slab_covers(&app, inside)?,
        "before the notch the edge is solid"
    );
    let cut = app.tool_call(
        "board.notch",
        json!({ "segment": 0, "at": width / 2.0, "width": 6.0, "depth": 3.0 }),
    );
    assert!(cut, "the notch is cut into the first edge");
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        !slab_covers(&app, inside)?,
        "the 3D board shows the notch at the edge"
    );
    Ok(())
}

fn board3d_env<'a>(app: &'a App) -> crate::board3d::Env<'a> {
    let highlight = app
        .selected
        .map(|id| app.project.footprint(id).map(|f| f.component).unwrap_or(id));
    crate::board3d::Env {
        project: &app.project,
        revision: app.revision,
        selected: highlight,
        bg: app.surface(),
        muted: app.muted(),
        design_dir: None,
        message: None,
    }
}

/// Sum of per-channel distances from an sRGB triplet after tone mapping.
fn colour_distance(p: egui::Color32, rgb: [u8; 3]) -> u32 {
    let [r, g, b, _] = p.to_array();
    u32::from(r.abs_diff(rgb[0])) + u32::from(g.abs_diff(rgb[1])) + u32::from(b.abs_diff(rgb[2]))
}

/// Default soldermask and FR4 colours from the 3D raster (`board3d/raster.rs`).
const DEFAULT_MASK_SRGB: [u8; 3] = [23, 86, 52];
const FR4_BOARD_SRGB: [u8; 3] = [186, 158, 102];

/// How many pixels change when the view-only outline band is painted on.
fn edge_band_pixel_gain(app: &App, ctx: &egui::Context) -> Result<usize, String> {
    let env = board3d_env(app);
    let with = app
        .view3d
        .themed_picture(ctx, &env, [400, 400], true, true)
        .ok_or("the 3D view has no board")?;
    let without = app
        .view3d
        .themed_picture(ctx, &env, [400, 400], true, false)
        .ok_or("the 3D view has no board")?;
    Ok(with
        .pixels
        .iter()
        .zip(without.pixels.iter())
        .filter(|(left, right)| left != right)
        .count())
}

/// How much a fixed backdrop pixel darkens when the soft ground shadow is on.
fn backdrop_shadow_gain(app: &App, ctx: &egui::Context) -> Result<i32, String> {
    let env = board3d_env(app);
    let with = app
        .view3d
        .themed_picture(ctx, &env, [240, 200], true, true)
        .ok_or("the 3D view has no board")?;
    let without = app
        .view3d
        .themed_picture(ctx, &env, [240, 200], false, true)
        .ok_or("the 3D view has no board")?;
    Ok(crate::board3d::backdrop_shadow_luminance_gain(
        &with, &without,
    ))
}

/// How many pixels of the current 3D picture are painted in the assembly mark colour.
fn mark_pixels(app: &App) -> Result<usize, String> {
    let edge = [
        crate::theme::CanvasColors::DARK.board_edge.r(),
        crate::theme::CanvasColors::DARK.board_edge.g(),
        crate::theme::CanvasColors::DARK.board_edge.b(),
    ];
    let thickness = app.project.board.thickness;
    let picture = app
        .view3d
        .still_picture(400, 400, edge, thickness)
        .ok_or("the 3D view has no board")?;
    Ok(picture
        .pixels
        .iter()
        .filter(|p| {
            let [r, g, b, _] = p.to_array().map(u16::from);
            r > 2 * g && b > 2 * g && r > 30
        })
        .count())
}

fn place_mark(ctx: &egui::Context, app: &mut App, layer: &str) -> bool {
    let (x, y) = (
        app.project.board.width / 2.0,
        app.project.board.height / 2.0,
    );
    let placed = app.tool_call(
        "board.fiducial_place",
        json!({ "position": { "x": x, "y": y }, "diameter": 3.0, "layer": layer }),
    );
    for _ in 0..4 {
        frame(ctx, app, vec![], egui::Modifiers::NONE);
    }
    placed
}

#[test]
fn a_newcomer_adds_an_assembly_mark_and_sees_it_in_the_3d_view() -> Result<(), String> {
    let (ctx, mut app, _) = open_3d()?;
    assert_eq!(mark_pixels(&app)?, 0, "a board without marks shows none");
    assert!(
        place_mark(&ctx, &mut app, "F.Cu"),
        "the mark is placed on top"
    );
    assert!(mark_pixels(&app)? > 0, "the mark shows in its own colour");
    Ok(())
}

#[test]
fn a_newcomer_reads_under_the_3d_view_what_could_not_be_cut() -> Result<(), String> {
    let (ctx, mut app, _) = open_3d()?;
    let y = app.project.board.height / 2.0;
    assert!(
        app.tool_call(
            "board.hole_place",
            json!({ "position": { "x": 0.5, "y": y }, "diameter": 3.2 }),
        ),
        "the hole is drilled"
    );
    assert!(
        paints_text(&ctx, &mut app, "were not cut")?,
        "the line under the board says a hole was left out"
    );
    Ok(())
}

#[test]
fn a_newcomer_flips_the_board_and_finds_the_back_marks() -> Result<(), String> {
    let (ctx, mut app, _) = open_3d()?;
    assert!(
        place_mark(&ctx, &mut app, "B.Cu"),
        "the mark is placed underneath"
    );
    assert_eq!(mark_pixels(&app)?, 0, "from above the back mark is hidden");
    let centre = app.view3d.rect.center();
    for _ in 0..2 {
        drag(&ctx, &mut app, centre, egui::vec2(0.0, -200.0));
    }
    assert!(
        mark_pixels(&app)? > 0,
        "turning the board over shows the mark"
    );
    Ok(())
}

#[test]
fn a_newcomer_adds_a_slot_and_sees_it_in_the_3d_view() -> Result<(), String> {
    let (ctx, mut app, _) = open_3d()?;
    let (x, y) = (
        app.project.board.width / 2.0,
        app.project.board.height / 2.0,
    );
    // Near the far end of the slot, clear of the round part at its start.
    let far_end = Point::new(x + 3.9, y + 0.2);
    assert!(
        slab_covers(&app, far_end)?,
        "before the slot the board is solid there"
    );
    let before = app.view3d.board_slab_vertex_count();
    let milled = app.tool_call(
        "hole.slot",
        json!({ "start": { "x": x - 4.0, "y": y }, "end": { "x": x + 4.0, "y": y }, "width": 2.0 }),
    );
    assert!(milled, "the slot is milled");
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        app.view3d.board_slab_vertex_count() > before,
        "the 3D board gains the walls of the slot"
    );
    assert!(
        !slab_covers(&app, far_end)?,
        "the board is open along the whole slot"
    );
    Ok(())
}

#[test]
fn a_newcomer_opens_3d_and_sees_the_outline_band_and_ground_shadow() -> Result<(), String> {
    let (ctx, app, _) = open_3d()?;
    assert!(
        app.view3d.outline_band_triangles() > 0,
        "opening the 3D tab should build the view-only gold outline band"
    );
    assert!(
        !app.view3d.outline_rings.is_empty(),
        "opening the 3D tab should fill carved outline rings for the ground shadow"
    );
    assert!(
        edge_band_pixel_gain(&app, &ctx)? > 30,
        "the painted board should show more theme edge pixels when the outline band is on"
    );
    assert!(
        backdrop_shadow_gain(&app, &ctx)? > 3,
        "the soft shadow should darken a backdrop pixel beside the board"
    );
    Ok(())
}

#[test]
fn a_newcomer_switches_theme_on_the_3d_tab_and_the_outline_edge_changes() -> Result<(), String> {
    let (ctx, mut app, _) = open_3d()?;
    let dark_token = theme::CanvasColors::DARK.board_edge;
    let dark_pic = {
        let env = board3d_env(&app);
        app.view3d
            .themed_picture(&ctx, &env, [400, 400], true, true)
            .ok_or("the 3D view has no board")?
    };
    let dark = edge_band_pixel_gain(&app, &ctx)?;
    assert!(dark > 30, "the dark theme should paint the edge band");
    open_preferences_appearance(&ctx, &mut app)?;
    pick_theme_segment(&ctx, &mut app, 1)?;
    for _ in 0..2 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    app.change_tab(Tab::Board3d);
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let light_token = theme::CanvasColors::LIGHT.board_edge;
    assert!(!theme::tokens(&ctx).is_dark(), "the theme is now light");
    assert_ne!(
        dark_token, light_token,
        "the edge token should change with the theme"
    );
    let light = edge_band_pixel_gain(&app, &ctx)?;
    assert!(
        light > 30,
        "the light theme should still paint more edge pixels when the band is on"
    );
    let light_pic = {
        let env = board3d_env(&app);
        app.view3d
            .themed_picture(&ctx, &env, [400, 400], true, true)
            .ok_or("the 3D view has no board")?
    };
    let theme_diff = dark_pic
        .pixels
        .iter()
        .zip(light_pic.pixels.iter())
        .filter(|(left, right)| left != right)
        .count();
    assert!(
        theme_diff > 30,
        "the edge frame should look different in light and dark themes"
    );
    Ok(())
}

#[test]
fn a_newcomer_at_a_wide_window_sees_a_compact_angle_strip_on_the_top_row() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.change_tab(Tab::Board3d);
    let ctx = egui::Context::default();
    let size = egui::Vec2::new(1400.0, 900.0);
    for _ in 0..5 {
        super::support::frame_at(&ctx, &mut app, size, vec![], egui::Modifiers::NONE);
    }
    let viewport = app.view3d.rect;
    let angle = ctx
        .memory(|m| m.area_rect(egui::Id::new("layout-3d-view-angle-card")))
        .ok_or("the angle preset card should be on screen")?;
    let toggles = ctx
        .memory(|m| m.area_rect(egui::Id::new("layout-view-toggles")))
        .ok_or("the view toggle card should be on screen")?;
    assert!(
        angle.width() < viewport.width() * 0.55,
        "the preset strip should float compact at the upper left, not span the viewport"
    );
    assert!(
        !angle.intersects(toggles),
        "the preset strip and view card must not overlap at a wide window size"
    );
    assert!(
        (toggles.min.y - angle.min.y).abs() < 6.0,
        "the view card should stay on the top row when the presets are compact"
    );
    Ok(())
}

#[test]
fn a_newcomer_picks_isometric_top_bottom_and_front_from_one_control() -> Result<(), String> {
    let (ctx, mut app, _) = open_3d()?;
    let default = (app.view3d.yaw, app.view3d.pitch);
    for (slot, pitch) in [
        (1, crate::board3d::VIEW_TOP_PITCH),
        (2, crate::board3d::VIEW_BOTTOM_PITCH),
        (3, crate::board3d::VIEW_FRONT_PITCH),
        (0, default.1),
    ] {
        super::support::tap_segment(&ctx, &mut app, "3D view", 0.0, f32::INFINITY, slot, 4)?;
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        if slot == 0 {
            assert!(
                (app.view3d.yaw - default.0).abs() < 0.02
                    && (app.view3d.pitch - default.1).abs() < 0.02,
                "Isometric returns to the default angle"
            );
        } else {
            assert!(
                (app.view3d.yaw - crate::board3d::VIEW_CARDINAL_YAW).abs() < 0.02,
                "cardinal view {slot} sets yaw"
            );
            assert!(
                (app.view3d.pitch - pitch).abs() < 0.02,
                "cardinal view {slot} sets pitch"
            );
        }
    }
    Ok(())
}

#[test]
fn a_newcomer_hides_the_parts_in_3d_and_sees_only_the_bare_board() -> Result<(), String> {
    let (ctx, mut app, _) = open_3d()?;
    assert!(
        app.view3d.body_part_count() > 0,
        "the practice board starts with part bodies"
    );
    tap_id(&ctx, &mut app, "checkbox:Parts")?;
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert_eq!(
        app.view3d.body_part_count(),
        0,
        "turning Parts off removes component bodies from the mesh"
    );
    Ok(())
}

#[test]
fn a_newcomer_turns_four_times_and_the_isometric_preset_still_matches() -> Result<(), String> {
    let (ctx, mut app, _) = open_3d()?;
    app.view3d.fit();
    let (yaw0, pitch0) = (app.view3d.yaw, app.view3d.pitch);
    assert_eq!(
        app.view3d.view_angle_preset(),
        Some(0),
        "the default fitted view is isometric"
    );
    for _ in 0..4 {
        tap_id(&ctx, &mut app, "icon:board3d-turn")?;
        for _ in 0..2 {
            frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        }
    }
    let yaw_same = {
        let mut d = (app.view3d.yaw - yaw0).rem_euclid(std::f64::consts::TAU);
        if d > std::f64::consts::PI {
            d -= std::f64::consts::TAU;
        }
        d.abs() < 0.02
    };
    assert!(
        yaw_same && (app.view3d.pitch - pitch0).abs() < 0.02,
        "four quarter turns return the same camera angle"
    );
    assert_eq!(
        app.view3d.view_angle_preset(),
        Some(0),
        "the isometric preset still highlights after a full turn"
    );
    Ok(())
}

#[test]
fn a_newcomer_zooms_the_3d_view_from_the_corner_fab() -> Result<(), String> {
    let (ctx, mut app, _) = open_3d()?;
    let before = app.view3d.dist;
    tap_id(&ctx, &mut app, "icon:board3d-zoom-in")?;
    for _ in 0..2 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let after_in = app.view3d.dist;
    assert!(
        after_in < before,
        "Zoom in moves the camera closer to the board"
    );
    tap_id(&ctx, &mut app, "icon:board3d-zoom-out")?;
    for _ in 0..2 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        app.view3d.dist > after_in,
        "Zoom out moves the camera farther from the board"
    );
    Ok(())
}

#[test]
fn a_newcomer_toggles_silk_copper_and_mask_in_3d() -> Result<(), String> {
    let (ctx, mut app, _) = open_3d()?;
    let labels = ["Silk", "Copper", "Mask"];
    for (i, label) in labels.iter().enumerate() {
        let kind = match *label {
            "Silk" => pcbcraft_io::PartKind::SilkTop,
            "Copper" => pcbcraft_io::PartKind::CopperTop,
            "Mask" => pcbcraft_io::PartKind::MaskTop,
            _ => continue,
        };
        assert!(
            app.view3d.mesh_includes_layer(kind),
            "the practice board should show {label} before it is toggled"
        );
        if *label == "Mask" {
            super::support::tap_segment(&ctx, &mut app, "3D view", 0.0, f32::INFINITY, 1, 4)?;
            for _ in 0..3 {
                frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
            }
            let env = board3d_env(&app);
            let picture = app
                .view3d
                .themed_picture(&ctx, &env, [400, 400], false, false)
                .ok_or("the board should paint from the Top preset")?;
            let centre = 200 * 400 + 200;
            let top = picture.pixels[centre];
            assert!(
                colour_distance(top, DEFAULT_MASK_SRGB) < colour_distance(top, FR4_BOARD_SRGB),
                "with Mask on the bare board top should read solder mask, not FR4"
            );
        }
        let before = [
            app.view3d.show_silk,
            app.view3d.show_copper,
            app.view3d.show_mask,
        ][i];
        tap_id(&ctx, &mut app, &format!("checkbox:{label}"))?;
        for _ in 0..3 {
            frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        }
        let after = [
            app.view3d.show_silk,
            app.view3d.show_copper,
            app.view3d.show_mask,
        ][i];
        assert_ne!(
            before, after,
            "tapping {label} toggles whether that layer is shown"
        );
        assert_eq!(
            app.view3d.mesh_includes_layer(kind),
            after,
            "the rebuilt mesh {label} visibility matches the checkbox"
        );
        if *label == "Mask" && !after {
            for _ in 0..3 {
                frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
            }
            let env = board3d_env(&app);
            let picture = app
                .view3d
                .themed_picture(&ctx, &env, [400, 400], false, false)
                .ok_or("the board should repaint after Mask is turned off")?;
            let centre = 200 * 400 + 200;
            let top = picture.pixels[centre];
            assert!(
                colour_distance(top, FR4_BOARD_SRGB) < colour_distance(top, DEFAULT_MASK_SRGB),
                "with Mask off the bare board top should read FR4, not solder mask"
            );
        }
    }
    Ok(())
}

#[test]
fn a_newcomer_reads_the_3d_hint_until_the_first_drag() -> Result<(), String> {
    let (ctx, mut app, _) = open_3d()?;
    assert!(
        paints_text(&ctx, &mut app, "Drag to turn the board.")?,
        "the drag hint shows before the first orbit"
    );
    let centre = app.view3d.rect.center();
    drag(&ctx, &mut app, centre, egui::vec2(40.0, 0.0));
    for _ in 0..2 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        app.view3d.hint_seen,
        "the first drag dismisses the hint for this session"
    );
    assert!(
        !paints_text(&ctx, &mut app, "Drag to turn the board.")?,
        "the drag hint text is gone after the first orbit"
    );
    Ok(())
}

#[test]
fn a_newcomer_can_return_to_isometric_after_orbiting_the_board() -> Result<(), String> {
    let (ctx, mut app, _) = open_3d()?;
    let default = (app.view3d.yaw, app.view3d.pitch);
    let centre = app.view3d.rect.center();
    drag(&ctx, &mut app, centre, egui::vec2(80.0, 40.0));
    for _ in 0..2 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        (app.view3d.yaw - default.0).abs() > 0.05 || (app.view3d.pitch - default.1).abs() > 0.05,
        "the drag leaves a non-preset angle"
    );
    super::support::tap_segment(&ctx, &mut app, "3D view", 0.0, f32::INFINITY, 0, 4)?;
    for _ in 0..2 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        (app.view3d.yaw - default.0).abs() < 0.02 && (app.view3d.pitch - default.1).abs() < 0.02,
        "Isometric applies again after a free orbit"
    );
    Ok(())
}

#[test]
fn a_newcomer_never_sees_overlap_between_preset_and_view_cards_across_window_widths()
-> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.change_tab(Tab::Board3d);
    let ctx = egui::Context::default();
    let angle_id = egui::Id::new("layout-3d-view-angle-card");
    let toggles_id = egui::Id::new("layout-view-toggles");
    let none = egui::Modifiers::NONE;
    for width in (1000u16..=1400).step_by(16) {
        let size = egui::Vec2::new(f32::from(width), 680.0);
        for _ in 0..5 {
            super::support::frame_at(&ctx, &mut app, size, vec![], none);
        }
        let angle = ctx
            .memory(|m| m.area_rect(angle_id))
            .ok_or_else(|| format!("the angle preset card should be on screen at width {width}"))?;
        let toggles = ctx
            .memory(|m| m.area_rect(toggles_id))
            .ok_or_else(|| format!("the view toggle card should be on screen at width {width}"))?;
        assert!(
            !angle.intersects(toggles),
            "the preset strip and view card must not overlap at width {width}"
        );
    }
    Ok(())
}

#[test]
fn a_newcomer_at_the_minimum_window_size_clicks_every_3d_angle_preset_without_overlap()
-> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.change_tab(Tab::Board3d);
    let ctx = egui::Context::default();
    let size = egui::Vec2::new(1000.0, 680.0);
    for _ in 0..5 {
        super::support::frame_at(&ctx, &mut app, size, vec![], egui::Modifiers::NONE);
    }
    let angle_id = egui::Id::new("layout-3d-view-angle-card");
    let toggles_id = egui::Id::new("layout-view-toggles");
    let angle = ctx
        .memory(|m| m.area_rect(angle_id))
        .ok_or("the angle preset card should be on screen")?;
    let toggles = ctx
        .memory(|m| m.area_rect(toggles_id))
        .ok_or("the view toggle card should be on screen")?;
    assert!(
        !angle.intersects(toggles),
        "the preset strip and view card must not overlap at the minimum window size"
    );
    for slot in 0..4 {
        super::support::tap_segment(&ctx, &mut app, "3D view", 0.0, f32::INFINITY, slot, 4)?;
        for _ in 0..2 {
            super::support::frame_at(&ctx, &mut app, size, vec![], egui::Modifiers::NONE);
        }
        assert_eq!(
            app.view3d.view_angle_preset(),
            Some(slot),
            "preset slot {slot} should apply at the minimum window size"
        );
    }
    Ok(())
}

#[test]
fn a_newcomer_on_a_narrow_window_toggles_silk_from_the_show_menu() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.change_tab(Tab::Board3d);
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let size = egui::Vec2::new(320.0, 900.0);
    let mut click = |name: &str| -> Result<(), String> {
        let none = egui::Modifiers::NONE;
        for _ in 0..3 {
            super::support::frame_at(&ctx, &mut app, size, vec![], none);
        }
        let out = super::support::frame_at(&ctx, &mut app, size, vec![], none);
        let bounds = out
            .platform_output
            .accesskit_update
            .and_then(|update| {
                update
                    .nodes
                    .into_iter()
                    .find(|(_, node)| node.label() == Some(name))
                    .and_then(|(_, node)| node.bounds())
            })
            .ok_or_else(|| format!("{name} should be on the narrow screen"))?;
        assert!(
            bounds.x1 <= f64::from(size.x),
            "{name} should be inside the narrow window"
        );
        let at = egui::pos2(
            ((bounds.x0 + bounds.x1) / 2.0) as f32,
            ((bounds.y0 + bounds.y1) / 2.0) as f32,
        );
        super::support::frame_at(
            &ctx,
            &mut app,
            size,
            vec![egui::Event::PointerMoved(at)],
            none,
        );
        for pressed in [true, false] {
            let press = egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: none,
            };
            super::support::frame_at(&ctx, &mut app, size, vec![press], none);
        }
        Ok(())
    };
    click("Show")?;
    click("Silk")?;
    assert!(
        !app.view3d.show_silk,
        "the menu switches the silk layer off"
    );
    Ok(())
}

fn bottom_sheet_top(ctx: &egui::Context, open: bool) -> Result<f32, String> {
    let id = if open {
        "bottom-sheet-open"
    } else {
        "bottom-sheet"
    };
    egui::containers::panel::PanelState::load(ctx, egui::Id::new(id))
        .map(|s| s.outer_rect.min.y)
        .ok_or_else(|| format!("the sheet panel {id} never showed"))
}

fn assert_3d_footer_ends_above_sheet(
    ctx: &egui::Context,
    app: &App,
    sheet_open: bool,
) -> Result<(), String> {
    let sheet_top = bottom_sheet_top(ctx, sheet_open)?;
    let footer = app.view3d.footer_rect;
    assert!(
        footer.is_finite() && footer.height() > 0.0,
        "the 3D footer should be painted"
    );
    assert!(
        footer.max.y <= sheet_top + 1.0,
        "the footer ends at {:.1} but the sheet starts at {:.1}",
        footer.max.y,
        sheet_top
    );
    Ok(())
}

#[test]
fn a_newcomer_reads_the_3d_note_above_the_bottom_sheet() -> Result<(), String> {
    let (ctx, mut app, _) = open_3d()?;
    let y = app.project.board.height / 2.0;
    assert!(
        app.tool_call(
            "board.hole_place",
            json!({ "position": { "x": 0.5, "y": y }, "diameter": 3.2 }),
        ),
        "the hole is drilled"
    );
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        paints_text(&ctx, &mut app, "were not cut")?,
        "the footer still names what the mesh left out"
    );
    for sheet_open in [false, true] {
        app.region().bottom_open = sheet_open;
        if sheet_open {
            app.open_sheet(SheetTab::Findings);
        }
        for _ in 0..4 {
            frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        }
        assert_3d_footer_ends_above_sheet(&ctx, &app, sheet_open)?;
    }
    Ok(())
}

#[test]
fn a_wrapped_3d_footer_stays_inside_the_view() -> Result<(), String> {
    let (ctx, mut app, _) = open_3d()?;
    for i in 0..10u8 {
        app.view3d.push_mesh_warning(format!(
            "Omitted feature {i}: holes, labels, or cuts the mesher skipped"
        ));
    }
    let size = egui::Vec2::new(420.0, 680.0);
    for _ in 0..5 {
        super::support::frame_at(&ctx, &mut app, size, vec![], egui::Modifiers::NONE);
    }
    let footer = app.view3d.footer_rect;
    assert!(
        footer.height() > 28.0,
        "several warnings at a narrow width should wrap the footer past one line"
    );
    assert!(
        footer.min.y >= app.view3d.rect.max.y - 1.0,
        "the footer sits under the viewport, not over it"
    );
    assert_3d_footer_ends_above_sheet(&ctx, &app, false)?;
    app.region().bottom_open = true;
    app.open_sheet(SheetTab::Findings);
    for _ in 0..4 {
        super::support::frame_at(&ctx, &mut app, size, vec![], egui::Modifiers::NONE);
    }
    assert_3d_footer_ends_above_sheet(&ctx, &app, true)?;
    Ok(())
}
