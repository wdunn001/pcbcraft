//! Stories for InvenTree in the Library dock and the place dialog (issue #1770).
//! Answers are the recordings next to the library crate's tests; no story reaches a host.
//!
//! A newcomer story places from the dialog and checks the part on the design (issue #3182).
use super::super::*;
use super::support::*;
use crate::distributor_place::SymbolPick;
use pcbcraft_library::credentials::{KeyStore, MemoryKeyStore};
use pcbcraft_library::distributor_place::PartShape;
use pcbcraft_library::http_client::{HttpClient, HttpError, HttpRequest, HttpResponse};
use pcbcraft_library::server_sources::ServerKind;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

const FIXTURES: &str = "../library/tests/fixtures/sources";
const EXAMPLE_BASE: &str = "https://parts.example/app";
const PART_MPN: &str = "R 10k";
const SOURCE_NAME: &str = "InvenTree";
const PART_DESCRIPTION: &str = "0603 resistor";
/// Server part id from `inventree_search.json` for the recorded row.
const SERVER_PART_NUMBER: &str = "3";
const PLACE_DIALOG: &str = "distributor-place";

/// Full search URL the recorded client accepts (`search_dock` queries `10k`).
fn expected_inventree_search_url() -> String {
    format!("{EXAMPLE_BASE}/api/part/?search=10k&limit=25")
}

struct Recorded {
    body: Vec<u8>,
    urls: Mutex<Vec<String>>,
}

impl Recorded {
    fn new() -> Result<Self, String> {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(FIXTURES)
            .join("inventree_search.json");
        Ok(Self {
            body: std::fs::read(path).map_err(|e| e.to_string())?,
            urls: Mutex::default(),
        })
    }
}

/// Contract: crates/platform/src/http.rs
impl HttpClient for Recorded {
    fn call(&self, request: &HttpRequest) -> Result<HttpResponse, HttpError> {
        if let Ok(mut seen) = self.urls.lock() {
            seen.push(request.url.clone());
        }
        let expected = expected_inventree_search_url();
        if request.url != expected {
            return Err(HttpError::Failed(format!("not recorded: {}", request.url)));
        }
        Ok(HttpResponse {
            status: 200,
            headers: BTreeMap::new(),
            body: self.body.clone(),
        })
    }
}

fn inventree_store() -> Result<Arc<MemoryKeyStore>, String> {
    let store = Arc::new(MemoryKeyStore::default());
    store
        .set(ServerKind::InvenTree.address_key(), EXAMPLE_BASE)
        .and_then(|()| store.set(ServerKind::InvenTree.token_key(), "fake-token"))
        .map_err(|e| e.to_string())?;
    Ok(store)
}

fn dock(http: Arc<Recorded>, store: Arc<MemoryKeyStore>) -> (egui::Context, App) {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app =
        App::create(shared, Preferences::default(), None, None).with_distributors(http, store);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.dock.roots = Some(Vec::new());
    app.region().left_tab = "library".to_owned();
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    app.change_tab(Tab::Schematic);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    (ctx, app)
}

fn search_dock(ctx: &egui::Context, app: &mut App) -> Result<(), String> {
    app.part_search = "10k".into();
    waits_until(ctx, app, |app| app.distributors_settled());
    assert!(
        waits_for_text(ctx, app, PART_MPN)?,
        "InvenTree lists the part: {}",
        app.distributors_state()
    );
    Ok(())
}

fn row_center(ctx: &egui::Context, app: &mut App, label: &str) -> Result<egui::Pos2, String> {
    let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
    output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(t) if t.galley.text() == label => Some(t.pos + t.galley.size() / 2.0),
            _ => None,
        })
        .ok_or_else(|| format!("no row called {label} is on screen"))
}

#[test]
fn a_newcomer_finds_inventree_parts_in_the_library_dock() -> Result<(), String> {
    let http = Arc::new(Recorded::new()?);
    let (ctx, mut app) = dock(http.clone(), inventree_store()?);
    search_dock(&ctx, &mut app)?;
    assert!(
        paints_text_tall(&ctx, &mut app, "InvenTree answer from")?,
        "the dock dates the answer"
    );
    assert!(
        paints_text_tall(&ctx, &mut app, SOURCE_NAME)?,
        "the card names the source"
    );
    let urls = http.urls.lock().map_err(|e| e.to_string())?;
    assert!(
        urls.iter().all(|u| u.starts_with(EXAMPLE_BASE)),
        "requests stay under the saved address: {urls:?}"
    );
    Ok(())
}

#[test]
fn a_newcomer_opens_the_place_dialog_from_an_inventree_row() -> Result<(), String> {
    let http = Arc::new(Recorded::new()?);
    let (ctx, mut app) = dock(http, inventree_store()?);
    search_dock(&ctx, &mut app)?;
    let card = row_center(&ctx, &mut app, PART_MPN)?;
    tap_at(&ctx, &mut app, card)?;
    assert!(
        waits_for_text(&ctx, &mut app, &format!("Place {PART_MPN}"))?,
        "the row opens the place dialog"
    );
    Ok(())
}

#[test]
fn a_newcomer_reads_preview_and_source_in_the_inventree_place_dialog() -> Result<(), String> {
    let http = Arc::new(Recorded::new()?);
    let (ctx, mut app) = dock(http, inventree_store()?);
    search_dock(&ctx, &mut app)?;
    let card = row_center(&ctx, &mut app, PART_MPN)?;
    tap_at(&ctx, &mut app, card)?;
    assert!(
        waits_for_text(&ctx, &mut app, &format!("Place {PART_MPN}"))?,
        "the row opens the place dialog"
    );
    let draft = app
        .distributor_place
        .draft
        .as_ref()
        .ok_or("no place dialog")?;
    assert_eq!(
        draft.part.description, PART_DESCRIPTION,
        "the dialog draft holds the server description"
    );
    assert_eq!(draft.part.source, SOURCE_NAME, "the draft names the server");
    assert_eq!(
        draft.part.sku, SERVER_PART_NUMBER,
        "the draft holds the server part number"
    );
    assert!(
        paints_text_in_dialog(&ctx, &mut app, PART_DESCRIPTION, PLACE_DIALOG)?,
        "the dialog shows the description from the server"
    );
    assert!(
        paints_text_in_dialog(&ctx, &mut app, "InvenTree number 3", PLACE_DIALOG)?,
        "the dialog shows the server name and part number"
    );
    assert!(
        paints_text_in_dialog(&ctx, &mut app, "Import a file", PLACE_DIALOG)?,
        "the dialog offers a file import"
    );
    Ok(())
}

#[test]
fn the_inventree_search_url_is_built_in_one_place() -> Result<(), String> {
    let source = include_str!("inventree.rs");
    let format_calls = source
        .matches("format!(\"{EXAMPLE_BASE}/api/part/?search=10k&limit=25\")")
        .count();
    if format_calls != 1 {
        return Err(format!(
            "the expected InvenTree search URL must be built once, found {format_calls} format! calls"
        ));
    }
    Ok(())
}

#[test]
fn story_assertion_messages_match_what_they_check() -> Result<(), String> {
    let source = include_str!("inventree.rs");
    // The leading line break keeps the search from finding this literal instead of the story.
    let marker = "\nfn a_newcomer_reads_preview_and_source_in_the_inventree_place_dialog";
    let start = source
        .find(marker)
        .ok_or_else(|| format!("missing {}", marker.trim_start()))?;
    let story = source[start..]
        .split("\n#[test]")
        .next()
        .ok_or("story body")?;
    if story.contains("names no drawing") {
        return Err(
            "the InvenTree place dialog story must not claim file import depends on server drawing state in an assertion message".into(),
        );
    }
    if !story.contains("draft.part.description, PART_DESCRIPTION") {
        return Err(
            "the InvenTree place dialog story must keep the draft description check".into(),
        );
    }
    const PAINT_DESCRIPTION: &str =
        "paints_text_in_dialog(&ctx, &mut app, PART_DESCRIPTION, PLACE_DIALOG)";
    if !story.contains(PAINT_DESCRIPTION) {
        return Err(
            "the InvenTree place dialog story must paint-check PART_DESCRIPTION in the place dialog".into(),
        );
    }
    Ok(())
}

#[test]
fn a_newcomer_places_inventree_part_and_checks_design() -> Result<(), String> {
    let http = Arc::new(Recorded::new()?);
    let (ctx, mut app) = dock(http.clone(), inventree_store()?);
    search_dock(&ctx, &mut app)?;
    let before = app.project.components.len();
    let card = row_center(&ctx, &mut app, PART_MPN)?;
    tap_at(&ctx, &mut app, card)?;
    assert!(
        waits_for_text(&ctx, &mut app, &format!("Place {PART_MPN}"))?,
        "the row opens the place dialog"
    );
    let draft = app.distributor_place.draft.as_ref().ok_or("no dialog")?;
    assert_eq!(
        draft.symbol,
        SymbolPick::Shape(PartShape::Resistor),
        "the description picks a resistor symbol"
    );
    assert_eq!(
        draft.part.mpn, PART_MPN,
        "the dialog keeps the name from the recorded answer"
    );
    tap_id(&ctx, &mut app, "button:Place")?;
    assert_eq!(
        app.project.components.len(),
        before + 1,
        "Place adds one part: {}",
        app.message
    );
    let part = app.project.components.last().ok_or("no placed part")?;
    assert_eq!(
        part.sourcing.mpn, PART_MPN,
        "the design keeps the manufacturer's part number from the server"
    );
    assert_eq!(
        part.sourcing.supplier_number(SOURCE_NAME),
        Some(SERVER_PART_NUMBER),
        "the placed part keeps the InvenTree id from the recorded answer"
    );
    assert!(
        app.distributor_place.draft.is_none(),
        "the dialog closes after a successful place"
    );
    let urls = http.urls.lock().map_err(|e| e.to_string())?;
    let expected = expected_inventree_search_url();
    assert_eq!(
        urls.len(),
        1,
        "only the recorded search is requested: {urls:?}"
    );
    assert_eq!(urls[0], expected, "requests stay on the recorded path");
    Ok(())
}
