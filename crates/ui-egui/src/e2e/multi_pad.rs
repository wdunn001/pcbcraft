//! Story: a module whose ground pad is cut into nine pieces, all one number,
//! is placed on the board, netted and routed like any other part.
use super::super::*;
use super::support::*;
use pcbcraft_library::open_library::{FetchError, Fetcher};

const MODULE: &str =
    include_str!("../../../library/tests/fixtures/multi_pad/WROOM-like_Module.kicad_mod");
const NAME: &str = "WROOM-like_Module";

/// The recorded open library with the module added to one of its folders.
struct WithModule(RecordedLibrary);

/// Contract: crates/library/src/open_library.rs
impl Fetcher for WithModule {
    fn get(&self, url: &str) -> Result<Vec<u8>, FetchError> {
        if url.contains(NAME) {
            return Ok(MODULE.as_bytes().to_vec());
        }
        let answer = self.0.get(url)?;
        if !url.contains("tree?path=Package_QFP.pretty&") {
            return Ok(answer);
        }
        let mut rows: serde_json::Value =
            serde_json::from_slice(&answer).map_err(|e| FetchError::Failed(e.to_string()))?;
        if let Some(rows) = rows.as_array_mut() {
            let file = format!("{NAME}.kicad_mod");
            rows.push(serde_json::json!({
                "id": "0000000000000000000000000000000000000000",
                "name": file,
                "type": "blob",
                "path": format!("Package_QFP.pretty/{file}"),
                "mode": "100644"
            }));
        }
        serde_json::to_vec(&rows).map_err(|e| FetchError::Failed(e.to_string()))
    }
}

#[test]
fn a_newcomer_places_a_module_with_a_split_ground_pad_and_wires_it() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    let ctx = egui::Context::default();
    let none = egui::Modifiers::NONE;
    frame(&ctx, &mut app, vec![], none);
    app.change_tab(Tab::Pcb);
    // The library list is open beside the board; it also collects the download.
    app.region().left_tab = "library".to_owned();
    let dir = std::env::temp_dir().join(format!("pcbcraft-multi-pad-{}", std::process::id()));
    app.use_open_source(Box::new(WithModule(RecordedLibrary::load()?)), Some(dir));
    // The folder's name in the search keeps it to the folder that holds it.
    let found = app
        .part_sources
        .open()
        .ok_or("the open library should be on")?
        .search_cards(
            pcbcraft_library::open_library::CardScope::Footprints,
            "Package_QFP wroom",
        )
        .map_err(|e| e.to_string())?;
    let part = found
        .iter()
        .find(|p| p.mpn == NAME)
        .ok_or("the library should know the module")?;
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
    let footprint = app.project.board.footprints.first().ok_or("no footprint")?;
    let (id, component) = (footprint.id, footprint.component);
    assert_eq!(footprint.pads.len(), 47, "{}", app.message);

    // One ground pin on the schematic stands for all nine pads.
    let net = app.run_and_keep("net.create", serde_json::json!({"name":"GND"}))["id"]
        .as_u64()
        .ok_or("no net")?;
    app.refresh();
    app.run(
        "net.connect",
        serde_json::json!({"net":net,"pins":[{"component":component,"pin":"39"}]}),
    );
    app.refresh();
    let footprint = app.project.footprint(id).ok_or("no footprint")?;
    let ground: Vec<Point> = footprint
        .pads_numbered("39")
        .filter(|p| p.net == Some(net))
        .map(|p| footprint.pad_world_position(p))
        .collect();
    assert_eq!(ground.len(), 9, "{}", app.message);

    // Pointing at one of the nine starts copper on that one.
    let (from, to) = (
        ground.get(8).copied().ok_or("no pad")?,
        ground.get(7).copied().ok_or("no pad")?,
    );
    let start = app.pick_route_end(from, 40.0).ok_or("no start pad")?;
    let end = app.pick_route_end(to, 40.0).ok_or("no end pad")?;
    assert_eq!(start.position(&app.project), Some(from));
    assert_eq!(end.position(&app.project), Some(to));
    let open = |app: &App| {
        pcbcraft_rules::drc(&app.project)
            .iter()
            .filter(|f| f.code == "unrouted")
            .count()
    };
    assert_eq!(open(&app), 8);
    app.finish_route(&start, &end);
    app.refresh();
    assert_eq!(open(&app), 7, "{}", app.message);
    Ok(())
}
