//! Stories for a parts database on the person's own server: search in the Library
//! dock and symbol or footprint names in the place dialog. Answers match the
//! fixtures beside the library crate's server source tests; no story reaches a host.
use super::super::*;
use super::support::*;
use crate::distributor_place::{FootPick, SymbolPick};
use crate::library_dock::Card;
use crate::library_workspace::{Active, Page};
use pcbcraft_library::credentials::{KeyStore, MemoryKeyStore};
use pcbcraft_library::distributor_place::PartShape;
use pcbcraft_library::http_client::{HttpClient, HttpError, HttpRequest, HttpResponse};
use pcbcraft_library::server_sources::ServerKind;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Answers the documented HTTP parts library paths under one interface root.
struct PartsDatabase;

/// Contract: crates/platform/src/http.rs
impl HttpClient for PartsDatabase {
    fn call(&self, request: &HttpRequest) -> Result<HttpResponse, HttpError> {
        let body = if request.url.ends_with("/categories.json") {
            include_str!("../../../library/tests/fixtures/parts_library/categories.json")
        } else if request.url.contains("/parts/category/") {
            include_str!("../../../library/tests/fixtures/parts_library/category_1.json")
        } else if request.url.contains("/parts/9.json") {
            include_str!("../../../library/tests/fixtures/parts_library/part_9.json")
        } else {
            return Err(HttpError::Failed(format!("not recorded: {}", request.url)));
        };
        Ok(HttpResponse {
            status: 200,
            headers: BTreeMap::new(),
            body: body.as_bytes().to_vec(),
        })
    }
}

fn stocked_app() -> Result<(egui::Context, App), String> {
    let store = Arc::new(MemoryKeyStore::default());
    store
        .set(
            ServerKind::PartsLibrary.address_key(),
            "https://parts.example/v1",
        )
        .and_then(|()| store.set(ServerKind::PartsLibrary.token_key(), "test-token"))
        .map_err(|e| e.to_string())?;
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None)
        .with_distributors(Arc::new(PartsDatabase), store);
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
    Ok((ctx, app))
}

fn wait_for_database_row(ctx: &egui::Context, app: &mut App) -> Result<(), String> {
    app.part_search = "esp32".into();
    waits_until(ctx, app, |app| app.distributors_settled());
    assert!(
        waits_for_text(ctx, app, "ESP32-C3-MINI-1")?,
        "the dock lists the database part: {}",
        app.distributors_state()
    );
    assert!(
        waits_for_text(ctx, app, "Parts database answer from")?,
        "the row names the source"
    );
    Ok(())
}

#[test]
fn a_newcomer_picks_a_parts_database_part_in_the_library_tab() -> Result<(), String> {
    let (ctx, mut app) = stocked_app()?;
    wait_for_database_row(&ctx, &mut app)?;
    app.change_tab(Tab::Library);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let card = painted_text_at(&ctx, &mut app, "ESP32-C3-MINI-1")?
        .ok_or("the part row is not on screen")?;
    tap_at(&ctx, &mut app, card)?;
    assert_eq!(
        app.libws.page,
        Page::Overview,
        "clicking the row opens the part overview in the Library tab"
    );
    assert!(
        matches!(app.libws.active, Active::Part(0)),
        "the Library tab shows one open part page"
    );
    let showing = app.library_showing().ok_or("no part page")?;
    match showing {
        Card::Online(p, _) => {
            assert_eq!(
                p.source, "Parts database",
                "the open page is for the parts database source"
            );
        }
        _ => return Err("the parts database part opens as an online card".into()),
    }
    assert!(
        waits_for_text(&ctx, &mut app, "Overview")?,
        "the overview page tab is showing"
    );
    Ok(())
}

#[test]
fn a_newcomer_picks_a_parts_database_part_in_the_distributor_placing_dialog() -> Result<(), String>
{
    let (ctx, mut app) = stocked_app()?;
    wait_for_database_row(&ctx, &mut app)?;
    let card = painted_text_at(&ctx, &mut app, "ESP32-C3-MINI-1")?
        .ok_or("the part row is not on screen")?;
    tap_at(&ctx, &mut app, card)?;
    assert!(
        waits_for_text(&ctx, &mut app, "Place ESP32-C3-MINI-1")?,
        "clicking the row opens the place dialog"
    );
    assert!(
        waits_for_text(
            &ctx,
            &mut app,
            "Your server names symbol ESP32_C3 and footprint ESP32_C3_MINI"
        )?,
        "the dialog shows the symbol and footprint the server holds"
    );
    let draft = app.distributor_place.draft.as_ref().ok_or("no dialog")?;
    assert_eq!(
        draft.symbol,
        SymbolPick::Shape(PartShape::Numbered),
        "the word module suggests a plain numbered box, and the server's symbol name is not picked"
    );
    assert!(
        !draft.touched_symbol && !draft.checked,
        "the numbered box is only a suggestion until the person compares its pins"
    );
    assert_eq!(
        draft.footprint,
        FootPick::Without,
        "a schematic part with no matching footprint starts with No footprint yet"
    );
    assert_eq!(draft.part.source, "Parts database");
    Ok(())
}
