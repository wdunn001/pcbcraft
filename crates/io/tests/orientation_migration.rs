//! A design saved in format 2 opens with its copper where it was, and names the
//! parts for which that is not possible.
//!
//! # Dependencies
//! - `crates/io/src/orientation.rs`
use pcbcraft_doc::{
    BoardEnclosure, ENCLOSURE_ATTACHMENT_NAME, EnclosureSourceFormat, Footprint, LibraryFootprint,
    Project,
};
use pcbcraft_engine::Session;
use pcbcraft_geom::Point;
use pcbcraft_io::{
    MeshPart, OpenKind, SolidcraftAppearances, SolidcraftComponent, SolidcraftDesign,
    SolidcraftOccurrence, append_enclosure_parts, archive_zip, attach_enclosure_file,
    load_text_for_open, open_document, read_board_interchange, read_project, save_bytes,
    write_solidcraft_json,
};
use pcbcraft_library::read_footprint;
use serde_json::json;

type T = Result<(), String>;

/// A 40 by 30 board in file coordinates: one part turned 90 and a track on pad 1.
const BOARD: &str = "(kicad_pcb (version 20260206) (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal))\n\
    (gr_rect (start 100 50) (end 140 80) (layer \"Edge.Cuts\"))\n\
    (footprint \"L:F\" (layer \"F.Cu\") (at 110 60 90) (property \"Reference\" \"R1\") \
     (pad \"1\" smd rect (at -2 -1 90) (size 1 1) (layers \"F.Cu\" \"F.Mask\") (net \"A\")) \
     (pad \"2\" smd rect (at 2 1 90) (size 1 1) (layers \"F.Cu\" \"F.Mask\") (net \"B\")))\n\
    (segment (start 109 62) (end 120 62) (width 0.25) (layer \"F.Cu\") (net \"A\")))";

fn near(a: Point, b: Point) -> bool {
    a.distance(b) < 1e-6
}

fn r1(p: &Project) -> Result<&Footprint, String> {
    let id = p
        .components
        .iter()
        .find(|c| c.reference == "R1")
        .ok_or("no R1")?
        .id;
    p.board
        .footprints
        .iter()
        .find(|f| f.component == id)
        .ok_or_else(|| "R1 is not placed".into())
}

/// Where format 2 put each pad of R1.
fn old_pads(p: &Project) -> Result<Vec<Point>, String> {
    let f = r1(p)?;
    Ok(f.pads
        .iter()
        .map(|pad| f.position.offset(pad.offset.rotate(-f.rotation)))
        .collect())
}

fn new_pads(p: &Project) -> Result<Vec<Point>, String> {
    let f = r1(p)?;
    Ok(f.pads.iter().map(|pad| f.pad_world_position(pad)).collect())
}

fn as_format_2(mut p: Project) -> Result<String, String> {
    p.version = 2;
    serde_json::to_string(&p).map_err(|e| e.to_string())
}

/// The sample with R1 turned 90, and a skewed footprint on it when asked.
fn saved(skewed: bool) -> Result<Project, String> {
    let mut s = Session::sample().map_err(|e| e.to_string())?;
    if skewed {
        let definition = read_footprint(
            "(footprint \"Skewed\" (layer \"F.Cu\") \
             (pad \"1\" smd rect (at -2 -1) (size 1 1) (layers \"F.Cu\" \"F.Mask\")) \
             (pad \"2\" smd rect (at 2 1) (size 1 1) (layers \"F.Cu\" \"F.Mask\")))",
        )
        .map_err(|e| e.to_string())?;
        s.project
            .components
            .iter_mut()
            .find(|c| c.reference == "R1")
            .ok_or("no R1")?
            .library_footprint = Some(LibraryFootprint {
            library: "project".into(),
            definition,
        });
        s.execute("board.sync", json!({}), None)
            .map_err(|e| e.to_string())?;
    }
    s.execute("footprint.rotate", json!({"id": 11, "degrees": 90}), None)
        .map_err(|e| e.to_string())?;
    Ok(s.project.clone())
}

#[test]
fn a_symmetric_part_keeps_its_copper_through_every_way_of_opening() -> T {
    let mut old = saved(false)?;
    let want = old_pads(&old)?;
    old.version = 2;
    let zip = archive_zip(&old)?;
    let text = as_format_2(old)?;
    let mut opened = vec![read_project(&text)?, load_text_for_open(&text)?];
    for (bytes, name) in [(text.as_bytes(), "a.pcbcraft"), (zip.as_slice(), "a.zip")] {
        match open_document(bytes, name)? {
            OpenKind::Project(p) => opened.push(*p),
            _ => return Err("not a project".into()),
        }
    }
    for p in opened {
        assert_eq!(p.version, pcbcraft_doc::FORMAT_VERSION);
        assert!(p.reroute_parts.is_empty(), "{:?}", p.reroute_parts);
        for (a, b) in new_pads(&p)?.into_iter().zip(&want) {
            assert!(near(a, *b), "{a:?} moved from {b:?}");
        }
    }
    Ok(())
}

#[test]
fn a_part_that_cannot_keep_its_copper_is_listed_and_stays_listed() -> T {
    let opened = read_project(&as_format_2(saved(true)?)?)?;
    assert_eq!(opened.reroute_parts, ["R1"]);
    // Saved as format 3 it is not converted a second time.
    let bytes = save_bytes(&opened)?;
    let again = read_project(std::str::from_utf8(&bytes).map_err(|e| e.to_string())?)?;
    assert_eq!(again.reroute_parts, ["R1"]);
    assert_eq!(again.board.footprints, opened.board.footprints);
    let mut session = Session::default();
    let result = session.open_project(again).map_err(|e| e.to_string())?;
    assert_eq!(result["reroute"], json!(["R1"]));
    Ok(())
}

#[test]
fn an_imported_board_saved_in_format_2_opens_as_its_file_draws_it() -> T {
    let fresh = read_board_interchange(BOARD)?;
    // Format 2 held the same import with y as the file counts it, downwards.
    let mut old = fresh.clone();
    let height = old.board.height;
    let flip = |p: &mut Point| p.y = height - p.y;
    old.board
        .footprints
        .iter_mut()
        .for_each(|f| flip(&mut f.position));
    for t in &mut old.board.tracks {
        flip(&mut t.start);
        flip(&mut t.end);
    }
    let opened = read_project(&as_format_2(old)?)?;
    assert!(opened.reroute_parts.is_empty());
    assert_eq!(opened.board.footprints, fresh.board.footprints);
    for (a, b) in opened.board.tracks.iter().zip(&fresh.board.tracks) {
        assert!(near(a.start, b.start) && near(a.end, b.end));
    }
    let one = new_pads(&opened)?.first().copied().ok_or("no pad")?;
    assert!(near(one, Point::new(9.0, 18.0)), "{one:?}");
    Ok(())
}

fn flip_board_y_to_format_2(p: &mut Project) {
    let height = p.board.height;
    let flip = |pt: &mut Point| pt.y = height - pt.y;
    p.board
        .footprints
        .iter_mut()
        .for_each(|f| flip(&mut f.position));
    for t in &mut p.board.tracks {
        flip(&mut t.start);
        flip(&mut t.end);
    }
}

/// A box spanning local y from 0 to 10 with extra vertices near the y = 0 wall.
fn uneven_box_enclosure_bytes() -> Result<Vec<u8>, String> {
    const W: f64 = 8.0;
    const H: f64 = 10.0;
    const D: f64 = 4.0;
    let corners: [[f64; 3]; 8] = [
        [0.0, 0.0, 0.0],
        [W, 0.0, 0.0],
        [W, H, 0.0],
        [0.0, H, 0.0],
        [0.0, 0.0, D],
        [W, 0.0, D],
        [W, H, D],
        [0.0, H, D],
    ];
    let mut positions: Vec<[f64; 3]> = corners.to_vec();
    for xi in 1..15 {
        for zi in 0..4 {
            positions.push([W * xi as f64 / 15.0, 0.05, D * zi as f64 / 3.0]);
        }
    }
    let mut triangles: Vec<u32> = vec![
        0, 1, 5, 0, 5, 4, 3, 2, 6, 3, 6, 7, 0, 1, 2, 0, 2, 3, 4, 7, 6, 4, 6, 5, 0, 3, 7, 0, 7, 4,
        1, 5, 6, 1, 6, 2,
    ];
    let base = 8u32;
    for i in 0..positions.len() as u32 - base {
        triangles.extend([0, 1, base + i]);
    }
    let flat: Vec<f64> = positions.into_iter().flatten().collect();
    let design = SolidcraftDesign {
        format: "solidcraft/22".into(),
        name: "box".into(),
        units: "mm".into(),
        metadata: Default::default(),
        params: vec![],
        features: vec![serde_json::json!({
            "id": 1,
            "name": "Body1",
            "type": "mesh_import",
            "file": "test",
            "meshes": [{
                "name": "Body1",
                "positions": flat,
                "triangles": triangles
            }]
        })],
        next_id: 1,
        components: vec![SolidcraftComponent {
            id: 0,
            name: "Root".into(),
            parent: 0,
            extra: Default::default(),
        }],
        occurrences: vec![SolidcraftOccurrence {
            id: 1,
            component: 0,
            parent: 0,
            name: "Root".into(),
            transform: None,
            grounded: false,
            extra: Default::default(),
        }],
        user_materials: vec![],
        materials: Default::default(),
        appearances: SolidcraftAppearances {
            bodies: Default::default(),
            extra: Default::default(),
        },
        extra: Default::default(),
    };
    Ok(write_solidcraft_json(&design)?.into_bytes())
}

fn user_enclosure(offset: [f64; 3], rotate: [f64; 3]) -> BoardEnclosure {
    BoardEnclosure {
        file: ENCLOSURE_ATTACHMENT_NAME.into(),
        source_path: String::new(),
        auto_aligned: false,
        offset,
        scale: [1.0, 1.0, 1.0],
        rotate,
        visible: true,
        opacity: 0.45,
        transform: [
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ],
        source_format: None,
        bounds: None,
        mesh_path: None,
        linked_datums: Vec::new(),
        notice: None,
    }
}

fn enclosure_vertices(project: &Project) -> Result<Vec<[f64; 3]>, String> {
    let enc = project.board.enclosure.as_ref().ok_or("no enclosure")?;
    let mut parts: Vec<MeshPart> = Vec::new();
    append_enclosure_parts(&mut parts, project, enc)?;
    Ok(parts.into_iter().flat_map(|p| p.positions).collect())
}

fn mesh_point_near(a: [f64; 3], b: [f64; 3]) -> bool {
    (a[0] - b[0]).abs() < 1e-5 && (a[1] - b[1]).abs() < 1e-5 && (a[2] - b[2]).abs() < 1e-5
}

fn mesh_set_matches(got: &[[f64; 3]], want: &[[f64; 3]]) -> Result<(), String> {
    if got.len() != want.len() {
        return Err(format!(
            "enclosure has {} vertices but {} were expected",
            got.len(),
            want.len()
        ));
    }
    let mut used = vec![false; want.len()];
    for g in got {
        let mut matched = false;
        for (i, w) in want.iter().enumerate() {
            if !used[i] && mesh_point_near(*g, *w) {
                used[i] = true;
                matched = true;
                break;
            }
        }
        if !matched {
            return Err(format!(
                "enclosure vertex {g:?} has no match in the expected set"
            ));
        }
    }
    Ok(())
}

fn mirror_mesh_y(mesh: &[[f64; 3]], height: f64) -> Vec<[f64; 3]> {
    mesh.iter().map(|v| [v[0], height - v[1], v[2]]).collect()
}

#[test]
fn an_imported_board_with_a_placed_enclosure_keeps_its_enclosure_transform() -> T {
    let stored_offset = [4.0, 9.0, 2.0];
    let stored_rotate = [12.0, 25.0, 40.0];
    let bytes = uneven_box_enclosure_bytes()?;
    let mut target = read_board_interchange(BOARD)?;
    attach_enclosure_file(&mut target, &bytes)?;
    target.board.enclosure = Some(user_enclosure(stored_offset, stored_rotate));
    let want_pads = new_pads(&target)?;

    let mut old = target.clone();
    old.version = 2;
    flip_board_y_to_format_2(&mut old);
    let height = old.board.height;
    let old_mesh = enclosure_vertices(&old)?;
    let want_mesh = mirror_mesh_y(&old_mesh, height);
    let opened = read_project(&as_format_2(old)?)?;
    for (a, b) in new_pads(&opened)?.into_iter().zip(&want_pads) {
        assert!(near(a, *b), "pad {a:?} moved from {b:?}");
    }
    let got_mesh = enclosure_vertices(&opened)?;
    // The first eight vertices are the box corners. The box is symmetric, so a
    // correct placement mirrors them exactly. The other vertices only crowd one
    // wall, so a centre taken as their average would miss.
    mesh_set_matches(
        got_mesh.get(..8).ok_or("no corners")?,
        want_mesh.get(..8).ok_or("no corners")?,
    )?;
    Ok(())
}

#[test]
fn an_upgrade_leaves_the_placement_fields_of_a_referenced_step_body() -> T {
    let mut old = read_board_interchange(BOARD)?;
    let mut step = user_enclosure([0.0; 3], [0.0; 3]);
    step.file = String::new();
    step.source_path = "case.step".into();
    step.source_format = Some(EnclosureSourceFormat::Step);
    old.board.enclosure = Some(step);
    old.version = 2;
    flip_board_y_to_format_2(&mut old);
    let opened = read_project(&as_format_2(old)?)?;
    let enc = opened.board.enclosure.ok_or("no enclosure")?;
    assert_eq!((enc.offset, enc.rotate), ([0.0; 3], [0.0; 3]));
    Ok(())
}
