//! Story: a radio module is found by its own name, placed with the keepout around its
//! antenna, and the area is drawn on the board and followed by the rules check.
use super::super::*;
use super::support::*;
use pcbcraft_library::open_library::{CardScope, FetchError, Fetcher};

const MODULE: &str =
    include_str!("../../../library/tests/fixtures/footprint_keepout/Antenna_Module.kicad_mod");
const NAME: &str = "ESP32-WROOM-32";

/// The recorded open library with one module in the radio module folder.
struct WithRadioModule(RecordedLibrary);

/// Contract: crates/library/src/open_library.rs
impl Fetcher for WithRadioModule {
    fn get(&self, url: &str) -> Result<Vec<u8>, FetchError> {
        if url.contains("tree?path=RF_Module.pretty&") {
            let file = format!("{NAME}.kicad_mod");
            let rows = serde_json::json!([{
                "id": "0000000000000000000000000000000000000000",
                "name": file,
                "type": "blob",
                "path": format!("RF_Module.pretty/{file}"),
                "mode": "100644"
            }]);
            return serde_json::to_vec(&rows).map_err(|e| FetchError::Failed(e.to_string()));
        }
        if url.contains(NAME) {
            return Ok(MODULE.as_bytes().to_vec());
        }
        self.0.get(url)
    }
}

/// How many dashes the board shows along the straight line between two places.
fn dashes(ctx: &egui::Context, app: &mut App, from: Point, to: Point) -> usize {
    fn walk(shape: &egui::Shape, out: &mut Vec<[egui::Pos2; 2]>) {
        match shape {
            egui::Shape::Vec(inner) => inner.iter().for_each(|s| walk(s, out)),
            egui::Shape::LineSegment { points, .. } => out.push(*points),
            _ => {}
        }
    }
    let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
    let mut lines = Vec::new();
    for clipped in &output.shapes {
        walk(&clipped.shape, &mut lines);
    }
    let (a, b) = (canvas_screen(app, from), canvas_screen(app, to));
    let on_line = |p: egui::Pos2| (p.distance(a) + p.distance(b) - a.distance(b)).abs() < 0.05;
    lines
        .iter()
        .filter(|[p, q]| p.distance(*q) < 7.0 && on_line(*p) && on_line(*q))
        .count()
}

#[test]
fn a_newcomer_finds_a_radio_module_by_name_and_sees_its_keepout() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.change_tab(Tab::Pcb);
    app.region().left_tab = "library".to_owned();
    let dir = std::env::temp_dir().join(format!("pcbcraft-keepout-{}", std::process::id()));
    app.use_open_source(
        Box::new(WithRadioModule(RecordedLibrary::load()?)),
        Some(dir),
    );
    let found = app
        .part_sources
        .open()
        .ok_or("the open library should be on")?
        .search_cards(CardScope::Footprints, NAME)
        .map_err(|e| e.to_string())?;
    let part = found
        .iter()
        .find(|p| p.mpn == NAME)
        .ok_or("the module's own name should find it")?;
    app.place_online_for_test(&ctx, part, "board", Point::new(30.0, 30.0));
    assert!(
        waits_until(&ctx, &mut app, |app| !app
            .project
            .board
            .footprints
            .is_empty()),
        "picking the module puts it on the board: {}",
        app.message
    );
    let placed = app.project.board.footprints.first().ok_or("no footprint")?;
    let (id, at) = (placed.id, placed.position);
    // The far edge of the area, from the module's own drawing.
    let edge = |at: Point| {
        (
            Point::new(at.x - 14.0, at.y + 15.0),
            Point::new(at.x + 10.0, at.y + 15.0),
        )
    };
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    pin_board_view(&mut app, &ctx);
    let (from, to) = edge(at);
    assert!(
        dashes(&ctx, &mut app, from, to) > 3,
        "the keepout is drawn with the part"
    );

    // Moved, the area is drawn at the new place and no longer at the old one.
    let there = Point::new(at.x + 3.0, at.y - 5.0);
    app.run(
        "footprint.move",
        serde_json::json!({"id": id, "position": there}),
    );
    app.refresh();
    assert_eq!(dashes(&ctx, &mut app, from, to), 0);
    let (from, to) = edge(there);
    assert!(dashes(&ctx, &mut app, from, to) > 3);

    // Copper beside the antenna is reported.
    let net = app.run_and_keep("net.create", serde_json::json!({"name":"SIG"}))["id"]
        .as_u64()
        .ok_or("no net")?;
    app.refresh();
    let inside = Point::new(there.x, there.y + 11.0);
    app.run(
        "via.place",
        serde_json::json!({"net":net,"position":inside,"diameter":0.6,"drill":0.3}),
    );
    app.refresh();
    assert!(
        pcbcraft_rules::drc(&app.project)
            .iter()
            .any(|f| f.code == "keepout"),
        "{}",
        app.message
    );
    Ok(())
}
