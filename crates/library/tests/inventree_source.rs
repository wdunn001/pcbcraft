//! InvenTree source acceptance for issue #1770: documented interface links, fixture-only search.
use pcbcraft_library::credentials::{KeyStore, MemoryKeyStore};
use pcbcraft_library::http_client::{
    HttpClient, HttpError, HttpRequest, HttpResponse, RecordedHttp,
};
use pcbcraft_library::server_sources::{ServerKind, ServerSource};
use pcbcraft_library::sources::PartSource;
use std::sync::Arc;

const API_DOC: &str = "https://docs.inventree.org/en/latest/api/";
const SEARCH_FIXTURE: &str = include_str!("fixtures/sources/inventree_search.json");
const EXAMPLE_BASE: &str = "https://parts.example/app";

fn fixture_keys() -> Result<Arc<dyn KeyStore>, String> {
    let store = MemoryKeyStore::default();
    store
        .set(ServerKind::InvenTree.address_key(), EXAMPLE_BASE)
        .and_then(|()| store.set(ServerKind::InvenTree.token_key(), "test-token"))
        .map_err(|e| e.to_string())?;
    Ok(Arc::new(store))
}

fn recorded_source() -> Result<ServerSource, String> {
    let script = vec![(
        HttpRequest {
            method: "GET".into(),
            url: format!("{EXAMPLE_BASE}/api/part/?search=10k&limit=25"),
            headers: Default::default(),
            body: Vec::new(),
        },
        HttpResponse {
            status: 200,
            headers: Default::default(),
            body: SEARCH_FIXTURE.as_bytes().to_vec(),
        },
    )];
    Ok(ServerSource::new(
        ServerKind::InvenTree,
        Arc::new(RecordedHttp::new(script)),
        fixture_keys()?,
    ))
}

#[test]
fn terms_and_interface_documented_before_code() -> Result<(), String> {
    let docs = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/library-tab.md"),
    )
    .map_err(|e| e.to_string())?;
    assert!(
        docs.contains(API_DOC),
        "the library tab documents the REST interface"
    );
    assert!(
        docs.contains("| InvenTree |"),
        "the part server table names InvenTree"
    );
    Ok(())
}

#[test]
fn search_never_calls_live_inventree_service() -> Result<(), String> {
    struct LiveGuard(Arc<RecordedHttp>);

    impl HttpClient for LiveGuard {
        fn call(&self, request: &HttpRequest) -> Result<HttpResponse, HttpError> {
            let host = request
                .url
                .split("://")
                .nth(1)
                .and_then(|rest| rest.split('/').next())
                .unwrap_or("");
            if host.contains("inventree.org") || host.ends_with(".inventree.io") {
                return Err(HttpError::Failed(format!(
                    "tests must not call a live host: {}",
                    request.url
                )));
            }
            self.0.call(request)
        }
    }

    let inner = Arc::new(RecordedHttp::new(vec![(
        HttpRequest {
            method: "GET".into(),
            url: format!("{EXAMPLE_BASE}/api/part/?search=10k&limit=25"),
            headers: Default::default(),
            body: Vec::new(),
        },
        HttpResponse {
            status: 200,
            headers: Default::default(),
            body: SEARCH_FIXTURE.as_bytes().to_vec(),
        },
    )]));
    let source = ServerSource::new(
        ServerKind::InvenTree,
        Arc::new(LiveGuard(inner.clone())),
        fixture_keys()?,
    );
    let found = source.search("10k").map_err(|e| e.to_string())?;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].mpn, "R 10k");
    assert_eq!(inner.calls_made(), 1);
    Ok(())
}

#[test]
fn inventree_search_uses_the_recorded_fixture_shape() -> Result<(), String> {
    let found = recorded_source()?
        .search("10k")
        .map_err(|e| e.to_string())?;
    assert_eq!(
        (
            found[0].mpn.as_str(),
            found[0].description.as_str(),
            found[0].stock
        ),
        ("R 10k", "0603 resistor", 100)
    );
    assert!(
        found[0].product_url.contains("/web/part/3/"),
        "each part keeps a link back to the person's server"
    );
    Ok(())
}
