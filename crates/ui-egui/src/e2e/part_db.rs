//! Part-DB in the Library dock and distributor place dialog (issue #1769).
//! Recorded JSON fixtures only; keys aim at a fake server address.
use super::super::*;
use super::support::*;
use pcbcraft_library::credentials::{KeyStore, MemoryKeyStore};
use pcbcraft_library::http_client::{HttpClient, HttpError, HttpRequest, HttpResponse};
use std::sync::Arc;

const SEARCH: &str = include_str!("../../../library/tests/fixtures/sources/part_db_search.json");
const NAMES: &str = include_str!("../../../library/tests/fixtures/sources/part_db_names.json");

struct RecordedPartDb;

/// Contract: crates/platform/src/http.rs
impl HttpClient for RecordedPartDb {
    fn call(&self, request: &HttpRequest) -> Result<HttpResponse, HttpError> {
        if !request.url.starts_with("https://parts.example/") {
            return Err(HttpError::Failed(format!("not recorded: {}", request.url)));
        }
        let body = if request.url.contains("/api/parts?") {
            SEARCH
        } else if request.url.contains("/kicad-api/v1/parts/") {
            NAMES
        } else {
            return Err(HttpError::Failed(format!("not recorded: {}", request.url)));
        };
        Ok(HttpResponse {
            status: 200,
            headers: Default::default(),
            body: body.as_bytes().to_vec(),
        })
    }
}

fn partdb_keys() -> Result<Arc<MemoryKeyStore>, String> {
    let store = Arc::new(MemoryKeyStore::default());
    store
        .set("partdb.url", "https://parts.example/app")
        .and_then(|()| store.set("partdb.token", "test-token"))
        .map_err(|e| e.to_string())?;
    Ok(store)
}

fn partdb_app() -> Result<(egui::Context, App), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None)
        .with_distributors(Arc::new(RecordedPartDb), partdb_keys()?);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.dock.roots = Some(Vec::new());
    app.region().left_tab = "library".to_owned();
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    Ok((ctx, app))
}

fn search_partdb(ctx: &egui::Context, app: &mut App, query: &str) -> Result<(), String> {
    app.part_search = query.into();
    assert!(
        waits_until(ctx, app, |app| app.distributors_settled()),
        "Part-DB should answer: {}",
        app.distributors_state()
    );
    assert!(
        waits_for_text(ctx, app, "ESP32-WROOM-32E")?,
        "the Part-DB row is listed: {}",
        app.distributors_state()
    );
    Ok(())
}

#[test]
fn part_from_part_db_is_choosable_in_distributor_placing_dialog() -> Result<(), String> {
    let (ctx, mut app) = partdb_app()?;
    app.change_tab(Tab::Schematic);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    search_partdb(&ctx, &mut app, "ESP32")?;
    let card = row_label(&ctx, &mut app, "ESP32-WROOM-32E")?;
    tap_at(&ctx, &mut app, card)?;
    assert!(
        waits_for_text(&ctx, &mut app, "Place ESP32-WROOM-32E")?,
        "clicking the row opens the place dialog: {}",
        app.message
    );
    assert!(
        paints_text_tall(&ctx, &mut app, "The pinout of this part is not known here.")?,
        "the dialog shows the definition before it is placed"
    );
    Ok(())
}

#[test]
fn part_from_part_db_is_choosable_in_library_tab() -> Result<(), String> {
    let (ctx, mut app) = partdb_app()?;
    app.change_tab(Tab::Library);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    search_partdb(&ctx, &mut app, "ESP32")?;
    assert!(
        paints_text(&ctx, &mut app, "Part-DB answer from")?,
        "the Library tab lists the dated Part-DB answer"
    );
    let card = row_label(&ctx, &mut app, "ESP32-WROOM-32E")?;
    let secondary = egui::PointerButton::Secondary;
    frame(
        &ctx,
        &mut app,
        vec![egui::Event::PointerMoved(card)],
        egui::Modifiers::NONE,
    );
    frame(
        &ctx,
        &mut app,
        vec![
            egui::Event::PointerButton {
                pos: card,
                button: secondary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
            egui::Event::PointerButton {
                pos: card,
                button: secondary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ],
        egui::Modifiers::NONE,
    );
    assert!(
        paints_text(&ctx, &mut app, "Place on schematic")?,
        "the Part-DB card menu offers placing"
    );
    tap_id(&ctx, &mut app, "button:Place on schematic")?;
    assert!(
        waits_for_text(&ctx, &mut app, "Place ESP32-WROOM-32E")?,
        "placing from the Library tab opens the distributor dialog"
    );
    Ok(())
}

/// Where the MPN of a dock row is painted.
fn row_label(ctx: &egui::Context, app: &mut App, label: &str) -> Result<egui::Pos2, String> {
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
