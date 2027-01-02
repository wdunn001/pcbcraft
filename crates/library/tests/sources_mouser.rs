#![cfg(not(target_arch = "wasm32"))]

use pcbcraft_library::credentials::{self, KeyStore, MemoryKeyStore};
use pcbcraft_library::http_client::{
    HttpClient, HttpError, HttpRequest, HttpResponse, RecordedHttp,
};
use pcbcraft_library::mouser::MouserSource;
use pcbcraft_library::sources::PartSource;
use std::sync::{Arc, Mutex};

const SEARCH: &str = include_str!("fixtures/sources/mouser_search.json");
const SEARCH_ONLY_NULL_ERRORS: &str =
    include_str!("fixtures/sources/mouser_search_only_null_errors.json");

fn source_err(
    e: pcbcraft_library::credentials::CredentialError,
) -> pcbcraft_library::sources::SourceError {
    pcbcraft_library::sources::SourceError::Unavailable(e.to_string())
}

fn sample_key_store() -> Result<Arc<MemoryKeyStore>, pcbcraft_library::sources::SourceError> {
    let store = Arc::new(MemoryKeyStore::default());
    store
        .set(credentials::keys::MOUSER_API_KEY, "sample-key")
        .map_err(source_err)?;
    Ok(store)
}

fn search_url() -> String {
    "https://api.mouser.com/api/v1/search/partnumber?apiKey=sample-key".into()
}

fn search_with_body(
    query: &str,
    body: &str,
) -> Result<Vec<pcbcraft_library::sources::PartResult>, pcbcraft_library::sources::SourceError> {
    let http = Arc::new(RecordedHttp::new(vec![(
        HttpRequest {
            method: "POST".into(),
            url: search_url(),
            headers: Default::default(),
            body: Vec::new(),
        },
        HttpResponse {
            status: 200,
            headers: Default::default(),
            body: body.as_bytes().to_vec(),
        },
    )]));
    MouserSource::new(http, sample_key_store()?).search(query)
}

#[test]
fn mouser_search_parses_a_recorded_response() -> Result<(), pcbcraft_library::sources::SourceError>
{
    let url = search_url();
    let http = Arc::new(RecordedHttp::new(vec![(
        HttpRequest {
            method: "POST".into(),
            url,
            headers: Default::default(),
            body: Vec::new(),
        },
        HttpResponse {
            status: 200,
            headers: Default::default(),
            body: SEARCH.as_bytes().to_vec(),
        },
    )]));
    let source = MouserSource::new(http, sample_key_store()?);
    let found = source.search("CRCW060310K0FKEA")?;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].mpn, "CRCW060310K0FKEA");
    assert!(found[0].stock > 0);
    assert!(!found[0].price_breaks.is_empty());
    Ok(())
}

#[test]
fn a_rejected_mouser_key_gives_a_plain_message()
-> Result<(), pcbcraft_library::sources::SourceError> {
    let store = Arc::new(MemoryKeyStore::default());
    store
        .set(credentials::keys::MOUSER_API_KEY, "wrong-key")
        .map_err(source_err)?;
    let url = "https://api.mouser.com/api/v1/search/partnumber?apiKey=wrong-key";
    let http = Arc::new(RecordedHttp::new(vec![(
        HttpRequest {
            method: "POST".into(),
            url: url.into(),
            headers: Default::default(),
            body: Vec::new(),
        },
        HttpResponse {
            status: 200,
            headers: Default::default(),
            body: br#"{"Errors":[{"Id":0,"Code":"Invalid","Message":"Invalid unique identifier.","ResourceKey":"InvalidIdentifier"}],"SearchResults":null}"#.to_vec(),
        },
    )]));
    let refused = MouserSource::new(http, store).search("R1");
    assert_eq!(
        refused,
        Err(pcbcraft_library::sources::SourceError::Unavailable(
            pcbcraft_library::source_errors::UNAPPROVED_KEY_MESSAGE.into()
        ))
    );
    Ok(())
}

#[test]
fn null_then_invalid_identifier_shows_unapproved_key_message()
-> Result<(), pcbcraft_library::sources::SourceError> {
    let store = Arc::new(MemoryKeyStore::default());
    store
        .set(credentials::keys::MOUSER_API_KEY, "wrong-key")
        .map_err(source_err)?;
    let url = "https://api.mouser.com/api/v1/search/partnumber?apiKey=wrong-key";
    let http = Arc::new(RecordedHttp::new(vec![(
        HttpRequest {
            method: "POST".into(),
            url: url.into(),
            headers: Default::default(),
            body: Vec::new(),
        },
        HttpResponse {
            status: 200,
            headers: Default::default(),
            body: br#"{"Errors":[null,{"Id":0,"Code":"Invalid","Message":"Invalid unique identifier.","ResourceKey":"InvalidIdentifier"}],"SearchResults":null}"#.to_vec(),
        },
    )]));
    let refused = MouserSource::new(http, store).search("R1");
    assert_eq!(
        refused,
        Err(pcbcraft_library::sources::SourceError::Unavailable(
            pcbcraft_library::source_errors::UNAPPROVED_KEY_MESSAGE.into()
        ))
    );
    Ok(())
}

#[test]
fn a_non_key_error_in_the_reply_is_reported() -> Result<(), pcbcraft_library::sources::SourceError>
{
    let body = r#"{
        "Errors": [null, {"ResourceKey": "OtherProblem"}, null],
        "SearchResults": null
    }"#;
    let err = search_with_body("PART", body).err().ok_or_else(|| {
        pcbcraft_library::sources::SourceError::Invalid("a distributor error was accepted".into())
    })?;
    assert_eq!(
        err,
        pcbcraft_library::sources::SourceError::Unavailable(
            "the distributor refused the search".into()
        )
    );
    Ok(())
}

#[test]
fn null_text_fields_parse_as_empty() -> Result<(), pcbcraft_library::sources::SourceError> {
    let body = r#"{
        "SearchResults": {
            "Parts": [
                {
                    "ManufacturerPartNumber": null,
                    "Manufacturer": "Vishay",
                    "Description": null,
                    "Availability": "10 In Stock",
                    "DataSheetUrl": null,
                    "ProductDetailUrl": "https://example.invalid/p/1",
                    "PriceBreaks": []
                },
                {
                    "ManufacturerPartNumber": "GOOD-MPN",
                    "Manufacturer": null,
                    "Description": "still listed",
                    "Availability": null,
                    "DataSheetUrl": "",
                    "ProductDetailUrl": null,
                    "PriceBreaks": [
                        {"Quantity": 1, "Price": "$1.00", "Currency": null}
                    ]
                }
            ]
        },
        "Errors": null
    }"#;
    let parts = search_with_body("GOOD-MPN", body)?;
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].mpn, "GOOD-MPN");
    assert!(parts[0].manufacturer.is_empty());
    assert_eq!(parts[0].description, "still listed");
    assert_eq!(parts[0].stock, 0);
    assert_eq!(parts[0].price_breaks.len(), 1);
    assert_eq!(parts[0].price_breaks[0].currency, "USD");
    Ok(())
}

#[test]
fn package_attributes_are_read_and_packaging_is_not()
-> Result<(), pcbcraft_library::sources::SourceError> {
    let body = r#"{"SearchResults": {"Parts": [
        {"ManufacturerPartNumber": "A", "ProductAttributes": [
            {"AttributeName": "Packaging", "AttributeValue": "Reel"},
            {"AttributeName": "Package / Case", "AttributeValue": "SOT-23-5"},
            {"AttributeName": null, "AttributeValue": null}
        ]},
        {"ManufacturerPartNumber": "B", "ProductAttributes": null}
    ]}, "Errors": []}"#;
    let parts = search_with_body("A", body)?;
    let packages: Vec<&str> = parts.iter().map(|p| p.package.as_str()).collect();
    assert_eq!(packages, ["SOT-23-5", ""]);
    Ok(())
}

#[test]
fn a_null_part_list_gives_no_results() -> Result<(), pcbcraft_library::sources::SourceError> {
    let body = r#"{"SearchResults": {"Parts": null}, "Errors": []}"#;
    let parts = search_with_body("NONE", body)?;
    assert!(parts.is_empty());
    Ok(())
}

#[test]
fn null_elements_in_parts_and_price_breaks_are_skipped()
-> Result<(), pcbcraft_library::sources::SourceError> {
    let body = r#"{
        "SearchResults": {
            "Parts": [
                null,
                {
                    "ManufacturerPartNumber": "KEEP-ME",
                    "Manufacturer": "Acme",
                    "Description": "good part",
                    "Availability": "3 In Stock",
                    "DataSheetUrl": "",
                    "ProductDetailUrl": "",
                    "PriceBreaks": [
                        null,
                        {"Quantity": 1, "Price": "$2.00", "Currency": "USD"}
                    ]
                },
                null
            ]
        },
        "Errors": []
    }"#;
    let parts = search_with_body("KEEP-ME", body)?;
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].mpn, "KEEP-ME");
    assert_eq!(parts[0].price_breaks.len(), 1);
    assert!((parts[0].price_breaks[0].unit_price - 2.0).abs() < f64::EPSILON);
    assert_eq!(parts[0].stock, 3);
    Ok(())
}

#[test]
fn null_elements_in_product_attributes_are_skipped()
-> Result<(), pcbcraft_library::sources::SourceError> {
    let body = r#"{
        "SearchResults": {
            "Parts": [{
                "ManufacturerPartNumber": "KEEP-ATTR",
                "Manufacturer": "Acme",
                "Description": "part with holey attributes",
                "Availability": "7 In Stock",
                "DataSheetUrl": "https://example.invalid/ds",
                "ProductDetailUrl": "https://example.invalid/p",
                "ProductAttributes": [
                    null,
                    {"AttributeName": "Package / Case", "AttributeValue": "SOIC-8"},
                    null
                ],
                "PriceBreaks": []
            }]
        },
        "Errors": []
    }"#;
    let parts = search_with_body("KEEP-ATTR", body)?;
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].mpn, "KEEP-ATTR");
    assert_eq!(parts[0].manufacturer, "Acme");
    assert_eq!(parts[0].description, "part with holey attributes");
    assert_eq!(parts[0].stock, 7);
    assert_eq!(parts[0].package, "SOIC-8");
    Ok(())
}

#[test]
fn errors_list_of_only_null_reads_as_no_errors()
-> Result<(), pcbcraft_library::sources::SourceError> {
    let url = search_url();
    let http = Arc::new(RecordedHttp::new(vec![(
        HttpRequest {
            method: "POST".into(),
            url,
            headers: Default::default(),
            body: Vec::new(),
        },
        HttpResponse {
            status: 200,
            headers: Default::default(),
            body: SEARCH_ONLY_NULL_ERRORS.as_bytes().to_vec(),
        },
    )]));
    let parts = MouserSource::new(http, sample_key_store()?).search("ONLY-MPN")?;
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].mpn, "ONLY-MPN");
    assert_eq!(parts[0].manufacturer, "Acme");
    assert_eq!(parts[0].description, "part");
    assert_eq!(parts[0].stock, 5);
    Ok(())
}

#[test]
fn errors_list_of_only_null_fails_if_treated_as_refused_search()
-> Result<(), pcbcraft_library::sources::SourceError> {
    let outcome = search_with_body("ONLY-MPN", SEARCH_ONLY_NULL_ERRORS);
    assert_ne!(
        outcome,
        Err(pcbcraft_library::sources::SourceError::Unavailable(
            "the distributor refused the search".into()
        ))
    );
    let parts = outcome?;
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].mpn, "ONLY-MPN");
    Ok(())
}

#[test]
fn a_null_price_list_gives_a_part_without_prices()
-> Result<(), pcbcraft_library::sources::SourceError> {
    let body = r#"{
        "SearchResults": {
            "Parts": [{
                "ManufacturerPartNumber": "ONLY-MPN",
                "Manufacturer": "Acme",
                "Description": "part",
                "Availability": "5 In Stock",
                "DataSheetUrl": "",
                "ProductDetailUrl": "",
                "PriceBreaks": null
            }]
        }
    }"#;
    let parts = search_with_body("ONLY-MPN", body)?;
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].mpn, "ONLY-MPN");
    assert!(parts[0].price_breaks.is_empty());
    assert_eq!(parts[0].stock, 5);
    Ok(())
}

/// Keeps every request and answers with the recorded search.
#[derive(Default)]
struct Capture(Mutex<Vec<HttpRequest>>);

/// Contract: crates/platform/src/http.rs
impl HttpClient for Capture {
    fn call(&self, request: &HttpRequest) -> Result<HttpResponse, HttpError> {
        self.0
            .lock()
            .map_err(|_| HttpError::Failed("lock".into()))?
            .push(request.clone());
        Ok(HttpResponse {
            status: 200,
            headers: Default::default(),
            body: SEARCH.as_bytes().to_vec(),
        })
    }
}

#[test]
fn a_part_search_posts_the_documented_json_body()
-> Result<(), pcbcraft_library::sources::SourceError> {
    let store = sample_key_store()?;
    let http = Arc::new(Capture::default());
    MouserSource::new(http.clone(), store).search("CRCW060310K0FKEA")?;
    let sent = http
        .0
        .lock()
        .map_err(|_| {
            pcbcraft_library::sources::SourceError::Unavailable("the capture lock failed".into())
        })?
        .clone();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].method, "POST");
    assert_eq!(
        sent[0].url,
        "https://api.mouser.com/api/v1/search/partnumber?apiKey=sample-key"
    );
    assert_eq!(
        sent[0].headers.get("Content-Type").map(String::as_str),
        Some("application/json")
    );
    let body: serde_json::Value = serde_json::from_slice(&sent[0].body).map_err(|e| {
        pcbcraft_library::sources::SourceError::Unavailable(format!("bad test body: {e}"))
    })?;
    assert_eq!(
        body,
        serde_json::json!({"SearchByPartRequest": {"mouserPartNumber": "CRCW060310K0FKEA"}})
    );
    Ok(())
}

#[test]
fn a_kept_mouser_part_with_null_description_lists_with_an_empty_description()
-> Result<(), pcbcraft_library::sources::SourceError> {
    let body = r#"{
        "SearchResults": {
            "Parts": [{
                "ManufacturerPartNumber": "KEPT-MPN",
                "Manufacturer": "Acme",
                "Description": null,
                "Availability": "5 In Stock",
                "DataSheetUrl": "https://example.invalid/d.pdf",
                "ProductDetailUrl": "https://example.invalid/p",
                "PriceBreaks": [{"Quantity": 1, "Price": "$1.00", "Currency": "USD"}]
            }]
        },
        "Errors": []
    }"#;
    let found = search_with_body("KEPT-MPN", body)?;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].mpn, "KEPT-MPN");
    assert!(found[0].description.is_empty());
    Ok(())
}

#[test]
fn a_kept_mouser_part_with_null_mouser_part_number_and_category_lists_with_empty_sku_and_kind()
-> Result<(), pcbcraft_library::sources::SourceError> {
    let body = r#"{
        "SearchResults": {
            "Parts": [{
                "ManufacturerPartNumber": "KEPT-MPN",
                "MouserPartNumber": null,
                "Manufacturer": "Acme",
                "Description": "still listed",
                "Category": null,
                "Availability": "5 In Stock",
                "DataSheetUrl": "https://example.invalid/d.pdf",
                "ProductDetailUrl": "https://example.invalid/p",
                "PriceBreaks": [{"Quantity": 1, "Price": "$1.00", "Currency": "USD"}]
            }]
        },
        "Errors": []
    }"#;
    let found = search_with_body("KEPT-MPN", body)?;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].mpn, "KEPT-MPN");
    assert!(found[0].sku.is_empty());
    assert!(found[0].kind.is_empty());
    Ok(())
}

#[test]
fn a_kept_mouser_part_with_null_datasheet_url_lists_with_an_empty_datasheet_url()
-> Result<(), pcbcraft_library::sources::SourceError> {
    let body = r#"{
        "SearchResults": {
            "Parts": [{
                "ManufacturerPartNumber": "KEPT-MPN",
                "Manufacturer": "Acme",
                "Description": "still listed",
                "Availability": "5 In Stock",
                "DataSheetUrl": null,
                "ProductDetailUrl": "https://example.invalid/p",
                "PriceBreaks": [{"Quantity": 1, "Price": "$1.00", "Currency": "USD"}]
            }]
        },
        "Errors": []
    }"#;
    let found = search_with_body("KEPT-MPN", body)?;
    assert_eq!(found.len(), 1);
    assert!(found[0].datasheet_url.is_empty());
    Ok(())
}

#[test]
fn a_kept_mouser_part_with_null_quantity_uses_one_as_the_break_quantity()
-> Result<(), pcbcraft_library::sources::SourceError> {
    let body = r#"{
        "SearchResults": {
            "Parts": [{
                "ManufacturerPartNumber": "KEPT-MPN",
                "Manufacturer": "Acme",
                "Description": "part",
                "Availability": "5 In Stock",
                "DataSheetUrl": "",
                "ProductDetailUrl": "",
                "PriceBreaks": [{"Quantity": null, "Price": "$1.50", "Currency": "USD"}]
            }]
        },
        "Errors": []
    }"#;
    let found = search_with_body("KEPT-MPN", body)?;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].price_breaks.len(), 1);
    assert_eq!(found[0].price_breaks[0].quantity, 1);
    assert!((found[0].price_breaks[0].unit_price - 1.5).abs() < f64::EPSILON);
    Ok(())
}

#[test]
fn a_kept_mouser_part_with_null_price_has_no_price_for_that_break()
-> Result<(), pcbcraft_library::sources::SourceError> {
    let body = r#"{
        "SearchResults": {
            "Parts": [{
                "ManufacturerPartNumber": "KEPT-MPN",
                "Manufacturer": "Acme",
                "Description": "part",
                "Availability": "5 In Stock",
                "DataSheetUrl": "",
                "ProductDetailUrl": "",
                "PriceBreaks": [{"Quantity": 1, "Price": null, "Currency": "USD"}]
            }]
        },
        "Errors": []
    }"#;
    let found = search_with_body("KEPT-MPN", body)?;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].mpn, "KEPT-MPN");
    assert!(found[0].price_breaks.is_empty());
    Ok(())
}

#[test]
fn a_kept_mouser_error_with_null_resource_key_refuses_the_search_without_key_wording()
-> Result<(), pcbcraft_library::sources::SourceError> {
    let body = r#"{
        "Errors": [{"ResourceKey": null}],
        "SearchResults": {
            "Parts": [{
                "ManufacturerPartNumber": "KEPT-MPN",
                "Manufacturer": "Acme",
                "Description": "part",
                "Availability": "5 In Stock",
                "DataSheetUrl": "",
                "ProductDetailUrl": "",
                "PriceBreaks": []
            }]
        }
    }"#;
    let refused = search_with_body("KEPT-MPN", body);
    assert_eq!(
        refused,
        Err(pcbcraft_library::sources::SourceError::Unavailable(
            "the distributor refused the search".into()
        ))
    );
    Ok(())
}
