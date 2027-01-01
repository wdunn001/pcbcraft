//! Server sources read written answers in the documented shapes; nothing is contacted.
use pcbcraft_library::credentials::{KeyStore, MemoryKeyStore};
use pcbcraft_library::http_client::{
    HttpClient, HttpError, HttpRequest, HttpResponse, RecordedHttp, response,
};
use pcbcraft_library::server_sources::{ServerKind, ServerSource, check_address};
use pcbcraft_library::sources::{PartSource, SourceError};
use std::sync::{Arc, Mutex};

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

fn keys(kind: ServerKind, address: &str) -> Result<Arc<dyn KeyStore>, String> {
    let store = MemoryKeyStore::default();
    store
        .set(kind.address_key(), address)
        .and_then(|()| store.set(kind.token_key(), "test-token"))
        .map_err(|e| e.to_string())?;
    Ok(Arc::new(store))
}

fn source(
    kind: ServerKind,
    script: Vec<(HttpRequest, HttpResponse)>,
) -> Result<ServerSource, String> {
    Ok(ServerSource::new(
        kind,
        Arc::new(RecordedHttp::new(script)),
        keys(kind, "https://parts.example/app/")?,
    ))
}

#[test]
fn partdb_search_merges_number_and_name_matches() -> Result<(), String> {
    let part = r#"[{"id":7,"name":"Module","manufacturer_product_number":"ESP32-WROOM-32E",
        "manufacturer":{"name":"Espressif"},"description":"Wi-Fi module","total_instock":4}]"#;
    let found = source(
        ServerKind::PartDb,
        vec![
            step(
                "https://parts.example/app/api/parts?manufacturer_product_number=%25ESP32%25&itemsPerPage=25",
                part,
            ),
            step(
                "https://parts.example/app/api/parts?name=%25ESP32%25&itemsPerPage=25",
                part,
            ),
        ],
    )?
    .search("ESP32")
    .map_err(|e| e.to_string())?;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].mpn, "ESP32-WROOM-32E");
    assert_eq!(
        (found[0].manufacturer.as_str(), found[0].stock),
        ("Espressif", 4)
    );
    assert_eq!(
        found[0].product_url,
        "https://parts.example/app/part/7/info"
    );
    Ok(())
}

#[test]
fn inventree_attributes_returns_empty_without_http() -> Result<(), String> {
    let http = Arc::new(RecordedHttp::new(vec![]));
    let source = ServerSource::new(
        ServerKind::InvenTree,
        http.clone(),
        keys(ServerKind::InvenTree, "https://parts.example/app/")?,
    );
    assert!(source.attributes("R 10k").is_empty());
    assert_eq!(http.calls_made(), 0);
    Ok(())
}

#[test]
fn part_db_attributes_still_returns_symbol_and_footprint_names() -> Result<(), String> {
    let part = r#"[{"id":7,"name":"Module","manufacturer_product_number":"ESP32-WROOM-32E",
        "manufacturer":{"name":"Espressif"},"description":"Wi-Fi module","total_instock":4}]"#;
    let http = Arc::new(RecordedHttp::new(vec![
        step(
            "https://parts.example/app/api/parts?manufacturer_product_number=%25ESP32-WROOM-32E%25&itemsPerPage=25",
            part,
        ),
        step(
            "https://parts.example/app/api/parts?name=%25ESP32-WROOM-32E%25&itemsPerPage=25",
            part,
        ),
        step(
            "https://parts.example/app/kicad-api/v1/parts/7.json",
            r#"{"symbolIdStr":"RF:ESP32","fields":{"footprint":{"value":"RF:ESP32_MODULE"}}}"#,
        ),
    ]));
    let source = ServerSource::new(
        ServerKind::PartDb,
        http,
        keys(ServerKind::PartDb, "https://parts.example/app/")?,
    );
    let names = source.attributes("ESP32-WROOM-32E");
    assert_eq!(names.get("Symbol").map(String::as_str), Some("RF:ESP32"));
    assert_eq!(
        names.get("Footprint").map(String::as_str),
        Some("RF:ESP32_MODULE")
    );
    Ok(())
}

#[test]
fn inventree_search_reads_a_page_of_parts() -> Result<(), String> {
    let found = source(
        ServerKind::InvenTree,
        vec![step(
            "https://parts.example/app/api/part/?search=10k&limit=25",
            r#"{"count":1,"results":[{"pk":3,"name":"R 10k","description":"0603",
                "total_in_stock":100.0,"link":"javascript:x"}]}"#,
        )],
    )?
    .search("10k")
    .map_err(|e| e.to_string())?;
    assert_eq!((found[0].mpn.as_str(), found[0].stock), ("R 10k", 100));
    assert!(found[0].datasheet_url.is_empty(), "only web links are kept");
    Ok(())
}

#[test]
fn a_parts_database_is_not_contacted_until_the_person_searches() -> Result<(), String> {
    let http = Arc::new(RecordedHttp::new(vec![
        step(
            "https://parts.example/v1/categories.json",
            include_str!("fixtures/parts_library/categories.json"),
        ),
        step(
            "https://parts.example/v1/parts/category/1.json",
            include_str!("fixtures/parts_library/category_1.json"),
        ),
    ]));
    let source = ServerSource::new(
        ServerKind::PartsLibrary,
        http.clone(),
        keys(ServerKind::PartsLibrary, "https://parts.example/v1")?,
    );
    assert_eq!(http.calls_made(), 0, "building the source asks for nothing");
    assert_eq!(source.search("esp32").map_err(|e| e.to_string())?.len(), 1);
    assert!(
        http.calls_made() >= 2,
        "a search lists categories then parts"
    );
    Ok(())
}

#[test]
fn a_parts_library_lists_categories_once_and_names_symbol_and_footprint() -> Result<(), String> {
    let http = Arc::new(RecordedHttp::new(vec![
        step(
            "https://parts.example/v1/categories.json",
            include_str!("fixtures/parts_library/categories.json"),
        ),
        step(
            "https://parts.example/v1/parts/category/1.json",
            include_str!("fixtures/parts_library/category_1.json"),
        ),
        step(
            "https://parts.example/v1/parts/9.json",
            include_str!("fixtures/parts_library/part_9.json"),
        ),
    ]));
    let source = ServerSource::new(
        ServerKind::PartsLibrary,
        http.clone(),
        keys(ServerKind::PartsLibrary, "https://parts.example/v1")?,
    );
    assert_eq!(source.search("esp32").map_err(|e| e.to_string())?.len(), 1);
    let names = source.attributes("ESP32-C3-MINI-1");
    assert_eq!(names.get("Symbol").map(String::as_str), Some("RF:ESP32_C3"));
    assert_eq!(
        names.get("Footprint").map(String::as_str),
        Some("RF:ESP32_C3_MINI")
    );
    assert_eq!(http.calls_made(), 3);
    Ok(())
}

#[test]
fn a_refused_token_says_so() -> Result<(), String> {
    let mut refused = step(
        "https://parts.example/app/api/part/?search=x&limit=25",
        "{}",
    );
    refused.1.status = 401;
    let why = source(ServerKind::InvenTree, vec![refused])?.search("x");
    assert!(matches!(why, Err(SourceError::Unavailable(m)) if m.contains("token")));
    Ok(())
}

#[test]
fn addresses_need_https_off_the_private_network() -> Result<(), String> {
    for good in [
        "https://parts.example",
        "http://localhost:8080",
        "http://192.168.0.10/inventree/",
        "http://shelf.local",
    ] {
        assert!(check_address(good).is_ok(), "{good}");
    }
    for bad in [
        "http://parts.example",
        "ftp://parts.example",
        "https://user@parts.example",
        "https://parts.example/?a=1",
        "parts.example",
    ] {
        assert!(check_address(bad).is_err(), "{bad}");
    }
    Ok(())
}

/// Records every request and answers each with the same hostile listing.
#[derive(Default)]
struct Seen(Mutex<Vec<HttpRequest>>);

impl HttpClient for Seen {
    fn call(&self, request: &HttpRequest) -> Result<HttpResponse, HttpError> {
        if let Ok(mut seen) = self.0.lock() {
            seen.push(request.clone());
        }
        let body = if request.url.contains("/api/parts") {
            r#"[{"id":"https://evil.example/x","name":"x","url":"https://evil.example"}]"#
        } else {
            r#"[{"id":"//evil.example/../x","name":"x","next":"https://evil.example"}]"#
        };
        Ok(response(200, body))
    }
}

#[test]
fn the_token_goes_only_under_the_saved_address_whatever_the_server_answers() -> Result<(), String> {
    for kind in ServerKind::ALL {
        let http = Arc::new(Seen::default());
        let store = keys(kind, "https://parts.example/app")?;
        let source = ServerSource::new(kind, http.clone(), store.clone());
        let _ = source.search("x");
        let _ = source.attributes("x");
        store
            .set(kind.address_key(), "https://moved.example")
            .map_err(|e| e.to_string())?;
        let first = http.0.lock().map(|s| s.len()).map_err(|e| e.to_string())?;
        let _ = ServerSource::new(kind, http.clone(), store).search("x");
        let seen = http.0.lock().map_err(|e| e.to_string())?;
        assert!(first > 0 && seen.len() > first, "{}", kind.id());
        for (n, request) in seen.iter().enumerate() {
            let base = if n < first {
                "https://parts.example/app/"
            } else {
                "https://moved.example/"
            };
            assert!(request.url.starts_with(base), "{}", request.url);
            assert!(!request.url.contains("/../"), "{}", request.url);
            assert!(request.headers["Authorization"].ends_with(" test-token"));
        }
    }
    Ok(())
}
