//! Part-DB library source acceptance tests (issue #1769). Fixtures only; no network.
use pcbcraft_library::credentials::{KeyStore, MemoryKeyStore};
use pcbcraft_library::distributor_place::{PartShape, suggest};
use pcbcraft_library::http_client::{HttpRequest, HttpResponse, RecordedHttp};
use pcbcraft_library::server_sources::{ServerKind, ServerSource};
use pcbcraft_library::sources::{PartResult, PartSource};
use std::sync::Arc;

fn server(script: Vec<(HttpRequest, HttpResponse)>) -> Result<ServerSource, String> {
    let store = MemoryKeyStore::default();
    store
        .set(
            ServerKind::PartDb.address_key(),
            "https://parts.example/app",
        )
        .and_then(|()| store.set(ServerKind::PartDb.token_key(), "test-token"))
        .map_err(|e| e.to_string())?;
    Ok(ServerSource::new(
        ServerKind::PartDb,
        Arc::new(RecordedHttp::new(script)),
        Arc::new(store),
    ))
}

fn step(url: &str, body: &str) -> (HttpRequest, HttpResponse) {
    (
        HttpRequest {
            method: "GET".into(),
            url: url.into(),
            headers: Default::default(),
            body: Vec::new(),
        },
        HttpResponse {
            status: 200,
            headers: Default::default(),
            body: body.as_bytes().to_vec(),
        },
    )
}

#[test]
fn terms_and_interface_documented_before_implementation() -> Result<(), String> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/library-tab.md");
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("docs/library-tab.md is missing: {e}"))?;
    for needle in [
        "Part-DB",
        "docs.part-db.de/api",
        "read-only token",
        "Your own part servers",
    ] {
        assert!(
            text.contains(needle),
            "library-tab.md should document Part-DB ({needle})"
        );
    }
    Ok(())
}

#[test]
fn part_db_search_returns_fixture_parts_without_network() -> Result<(), String> {
    let body = include_str!("fixtures/sources/part_db_search.json");
    let source = server(vec![
        step(
            "https://parts.example/app/api/parts?manufacturer_product_number=%25ESP32%25&itemsPerPage=25",
            body,
        ),
        step(
            "https://parts.example/app/api/parts?name=%25ESP32%25&itemsPerPage=25",
            body,
        ),
    ])?;
    let found = source.search("ESP32").map_err(|e| e.to_string())?;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].source, "Part-DB");
    assert_eq!(found[0].mpn, "ESP32-WROOM-32E");
    Ok(())
}

#[test]
fn imported_definition_carries_source_and_licence_notice() -> Result<(), String> {
    let body = include_str!("fixtures/sources/part_db_search.json");
    let source = server(vec![
        step(
            "https://parts.example/app/api/parts?manufacturer_product_number=%25ESP32%25&itemsPerPage=25",
            body,
        ),
        step(
            "https://parts.example/app/api/parts?name=%25ESP32%25&itemsPerPage=25",
            "[]",
        ),
    ])?;
    let credit = source.attribution();
    assert!(
        credit.text.contains("Part-DB"),
        "notice names the source: {}",
        credit.text
    );
    assert!(
        credit.url.starts_with("https://parts.example/app"),
        "notice links the saved server: {}",
        credit.url
    );
    let part = source
        .search("ESP32")
        .map_err(|e| e.to_string())?
        .pop()
        .ok_or("no part")?;
    assert_eq!(part.source, "Part-DB");
    assert!(
        part.product_url.contains("/part/7/"),
        "the part keeps a link on the person's server: {}",
        part.product_url
    );
    Ok(())
}

#[test]
fn user_must_confirm_before_definition_is_used() -> Result<(), String> {
    let part = PartResult {
        source: "Part-DB".into(),
        mpn: "ESP32-WROOM-32E".into(),
        manufacturer: "Espressif".into(),
        description: "Wi-Fi module".into(),
        kind: String::new(),
        distributor: "Part-DB".into(),
        sku: "7".into(),
        stock: 4,
        price_breaks: Vec::new(),
        lifecycle: String::new(),
        datasheet_url: String::new(),
        product_url: "https://parts.example/app/part/7/info".into(),
        retrieved_at: 0,
        package: String::new(),
    };
    let picked = suggest(&part);
    assert_eq!(picked.shape, Some(PartShape::Numbered));
    assert!(
        picked.shape.is_some_and(|s| s.needs_pin_check()),
        "a module from Part-DB needs a pin check before it is placed"
    );
    Ok(())
}
