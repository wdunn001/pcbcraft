//! A design saved in format 2 opens with its copper where it was, and names the
//! parts for which that is not possible.
//!
//! # Dependencies
//! - `crates/io/src/orientation.rs`
use pcbcraft_doc::{Footprint, LibraryFootprint, Project};
use pcbcraft_engine::Session;
use pcbcraft_geom::Point;
use pcbcraft_io::{
    OpenKind, archive_zip, load_text_for_open, open_document, read_board_interchange, read_project,
    save_bytes,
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
        assert_eq!(p.version, 3);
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
