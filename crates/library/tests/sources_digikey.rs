#![cfg(not(target_arch = "wasm32"))]

use pcbcraft_library::credentials::{self, KeyStore, MemoryKeyStore};
use pcbcraft_library::digikey::DigiKeySource;
use pcbcraft_library::http_client::{HttpRequest, HttpResponse, RecordedHttp};
use pcbcraft_library::rate_limit::FixedClock;
use pcbcraft_library::sources::{MAX_RESULTS, PartSource, SourceError};
use std::sync::Arc;

fn search_many_variations_fixture() -> Result<Vec<u8>, serde_json::Error> {
    let products: Vec<serde_json::Value> = (0..20)
        .map(|i| {
            serde_json::json!({
                "ManufacturerProductNumber": format!("MPN-{i:02}"),
                "Manufacturer": {"Name": "TI"},
                "ProductVariations": [
                    {"DigiKeyProductNumber": format!("SKU-{i:02}-A")},
                    {"DigiKeyProductNumber": format!("SKU-{i:02}-B")},
                    {"DigiKeyProductNumber": format!("SKU-{i:02}-C")},
                ]
            })
        })
        .collect();
    serde_json::to_vec(&serde_json::json!({"Products": products}))
}

fn fixture_err(e: serde_json::Error) -> SourceError {
    SourceError::Unavailable(e.to_string())
}

const TOKEN: &str = include_str!("fixtures/sources/digikey_token.json");
const SEARCH: &str = include_str!("fixtures/sources/digikey_search.json");
const MULTI: &str = include_str!("fixtures/sources/digikey_details_multiple.json");
const VARIATIONS: &str = include_str!("fixtures/sources/digikey_search_variations.json");

fn source_err(e: pcbcraft_library::credentials::CredentialError) -> SourceError {
    SourceError::Unavailable(e.to_string())
}

fn keys() -> Result<Arc<MemoryKeyStore>, pcbcraft_library::credentials::CredentialError> {
    let store = Arc::new(MemoryKeyStore::default());
    store.set(credentials::keys::DIGIKEY_CLIENT_ID, "test-id")?;
    store.set(credentials::keys::DIGIKEY_CLIENT_SECRET, "test-secret")?;
    Ok(store)
}

fn token_req() -> HttpRequest {
    HttpRequest {
        method: "POST".into(),
        url: "https://api.digikey.com/v1/oauth2/token".into(),
        headers: Default::default(),
        body: Vec::new(),
    }
}

#[test]
fn digikey_search_parses_a_recorded_response() -> Result<(), SourceError> {
    let http = Arc::new(RecordedHttp::new(vec![
        (
            token_req(),
            HttpResponse {
                status: 200,
                headers: Default::default(),
                body: TOKEN.as_bytes().to_vec(),
            },
        ),
        (
            HttpRequest {
                method: "POST".into(),
                url: "https://api.digikey.com/products/v4/search/keyword".into(),
                headers: Default::default(),
                body: Vec::new(),
            },
            HttpResponse {
                status: 200,
                headers: Default::default(),
                body: SEARCH.as_bytes().to_vec(),
            },
        ),
    ]));
    let source = DigiKeySource::new(http, keys().map_err(source_err)?);
    let found = source.search("RC0603FR-0710KL")?;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].mpn, "RC0603FR-0710KL");
    assert_eq!(found[0].sku, "311-10KLCT-ND");
    assert!(found[0].stock > 0);
    assert!(!found[0].price_breaks.is_empty());
    assert!(!found[0].product_url.is_empty());
    Ok(())
}

#[test]
fn each_variation_from_search_gets_its_own_digi_key_number() -> Result<(), SourceError> {
    let http = Arc::new(RecordedHttp::new(vec![
        (
            token_req(),
            HttpResponse {
                status: 200,
                headers: Default::default(),
                body: TOKEN.as_bytes().to_vec(),
            },
        ),
        (
            HttpRequest {
                method: "POST".into(),
                url: "https://api.digikey.com/products/v4/search/keyword".into(),
                headers: Default::default(),
                body: Vec::new(),
            },
            HttpResponse {
                status: 200,
                headers: Default::default(),
                body: VARIATIONS.as_bytes().to_vec(),
            },
        ),
    ]));
    let source = DigiKeySource::new(http, keys().map_err(source_err)?);
    let found = source.search("NE555P")?;
    assert_eq!(found.len(), 2);
    let skus: Vec<&str> = found.iter().map(|p| p.sku.as_str()).collect();
    assert_eq!(skus, vec!["296-NE555P-ND", "296-NE555PE3-ND"]);
    assert!(
        found.len() <= MAX_RESULTS,
        "search must not return more than the PartSource cap"
    );
    Ok(())
}

#[test]
fn a_search_with_many_variations_keeps_one_row_per_product() -> Result<(), SourceError> {
    let http = Arc::new(RecordedHttp::new(vec![
        (
            token_req(),
            HttpResponse {
                status: 200,
                headers: Default::default(),
                body: TOKEN.as_bytes().to_vec(),
            },
        ),
        (
            HttpRequest {
                method: "POST".into(),
                url: "https://api.digikey.com/products/v4/search/keyword".into(),
                headers: Default::default(),
                body: Vec::new(),
            },
            HttpResponse {
                status: 200,
                headers: Default::default(),
                body: search_many_variations_fixture().map_err(fixture_err)?,
            },
        ),
    ]));
    let source = DigiKeySource::new(http, keys().map_err(source_err)?);
    let found = source.search("many")?;
    assert_eq!(found.len(), MAX_RESULTS);
    for i in 0..20 {
        let mpn = format!("MPN-{i:02}");
        assert!(
            found.iter().any(|p| p.mpn == mpn),
            "expected at least one row for {mpn}"
        );
    }
    Ok(())
}

#[test]
fn digikey_details_with_several_matches_asks_the_user_to_pick() -> Result<(), SourceError> {
    let http = Arc::new(RecordedHttp::new(vec![
        (
            token_req(),
            HttpResponse {
                status: 200,
                headers: Default::default(),
                body: TOKEN.as_bytes().to_vec(),
            },
        ),
        (
            HttpRequest {
                method: "GET".into(),
                url: "https://api.digikey.com/products/v4/product/NE555P".into(),
                headers: Default::default(),
                body: Vec::new(),
            },
            HttpResponse {
                status: 400,
                headers: Default::default(),
                body: MULTI.as_bytes().to_vec(),
            },
        ),
    ]));
    let source = DigiKeySource::new(http, keys().map_err(source_err)?);
    let err = source
        .fetch("NE555P")
        .err()
        .ok_or_else(|| SourceError::Invalid("ambiguous mpn".into()))?;
    assert!(
        matches!(err, SourceError::Invalid(ref m) if m.contains("several parts match")),
        "unexpected {err:?}"
    );
    Ok(())
}

#[test]
fn digikey_token_is_refreshed_before_it_expires() -> Result<(), SourceError> {
    let clock = Arc::new(FixedClock::new(1_000_000));
    let http = Arc::new(RecordedHttp::new(vec![
        (
            token_req(),
            HttpResponse {
                status: 200,
                headers: Default::default(),
                body: TOKEN.as_bytes().to_vec(),
            },
        ),
        (
            HttpRequest {
                method: "POST".into(),
                url: "https://api.digikey.com/products/v4/search/keyword".into(),
                headers: Default::default(),
                body: Vec::new(),
            },
            HttpResponse {
                status: 200,
                headers: Default::default(),
                body: SEARCH.as_bytes().to_vec(),
            },
        ),
        (
            token_req(),
            HttpResponse {
                status: 200,
                headers: Default::default(),
                body: TOKEN.as_bytes().to_vec(),
            },
        ),
        (
            HttpRequest {
                method: "POST".into(),
                url: "https://api.digikey.com/products/v4/search/keyword".into(),
                headers: Default::default(),
                body: Vec::new(),
            },
            HttpResponse {
                status: 200,
                headers: Default::default(),
                body: SEARCH.as_bytes().to_vec(),
            },
        ),
    ]));
    let source =
        DigiKeySource::with_clock(http.clone(), keys().map_err(source_err)?, clock.clone());
    source.search("RC0603FR-0710KL")?;
    clock.advance(601);
    source.search("RC0603FR-0710KL")?;
    assert_eq!(
        http.calls_made(),
        4,
        "a fresh token is fetched after the old one expires"
    );
    Ok(())
}

#[test]
fn a_rejected_sign_in_gives_the_plain_unapproved_key_message() -> Result<(), SourceError> {
    let http = Arc::new(RecordedHttp::new(vec![(
        token_req(),
        HttpResponse {
            status: 401,
            headers: Default::default(),
            body: Vec::new(),
        },
    )]));
    let source = DigiKeySource::new(http, keys().map_err(source_err)?);
    let err = source
        .search("RC0603FR-0710KL")
        .err()
        .ok_or_else(|| SourceError::Invalid("a 401 sign in was accepted".into()))?;
    assert_eq!(
        err,
        SourceError::Unavailable(pcbcraft_library::source_errors::UNAPPROVED_KEY_MESSAGE.into())
    );
    Ok(())
}
