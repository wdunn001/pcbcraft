//! Live distributor source for the Mouser Search API.
//!
//! # Rules
//! - A part number search is a `POST` with a JSON `SearchByPartRequest` body and the
//!   key in the `apiKey` query, as the vendor's API reference describes it.

// The vendor wire format names its fields in Pascal case.
#![allow(non_snake_case)]

use crate::credentials::{self, KeyStore};
use crate::http_client::{HttpClient, HttpError, HttpRequest};
use crate::rate_limit::{Clock, SystemClock, TokenBucket, rate_limited};
use crate::source_errors::{UNAPPROVED_KEY_MESSAGE, map_auth_or_permission};
use crate::sources::{
    Attribution, DEFAULT_CACHE_SECS, PartResult, PartSource, PriceBreak, SetupCard, SourceError,
    check_query,
};
use serde::Deserialize;
use std::sync::{Arc, Mutex};

/// Cache key segment for this source.
pub const SOURCE_ID: &str = "mouser";
const SOURCE_NAME: &str = "Mouser";
const SEARCH_BASE: &str = "https://api.mouser.com/api/v1/search/partnumber";

/// Public rate table: thirty calls per minute.
const REQUESTS_PER_MINUTE: u64 = 30;

/// Live part number search through the distributor Search API.
pub struct MouserSource {
    http: Arc<dyn HttpClient>,
    keys: Arc<dyn KeyStore>,
    bucket: Mutex<TokenBucket>,
    clock: Arc<dyn Clock>,
}

impl MouserSource {
    pub fn new(http: Arc<dyn HttpClient>, keys: Arc<dyn KeyStore>) -> Self {
        Self::with_clock(http, keys, Arc::new(SystemClock))
    }

    pub fn with_clock(
        http: Arc<dyn HttpClient>,
        keys: Arc<dyn KeyStore>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        let bucket = TokenBucket::new(REQUESTS_PER_MINUTE, REQUESTS_PER_MINUTE, {
            let c = Arc::clone(&clock);
            Box::new(ClockProxy(c))
        });
        Self {
            http,
            keys,
            bucket: Mutex::new(bucket),
            clock,
        }
    }

    fn api_key(&self) -> Result<String, SourceError> {
        self.keys
            .get(credentials::keys::MOUSER_API_KEY)
            .map_err(|e| SourceError::Unavailable(e.to_string()))?
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| SourceError::Unavailable("add your Mouser key in setup".into()))
    }

    fn take_token(&self) -> Result<(), SourceError> {
        let mut bucket = self
            .bucket
            .lock()
            .map_err(|_| SourceError::Unavailable("the rate limiter lock failed".into()))?;
        match bucket.try_take() {
            Ok(()) => Ok(()),
            Err(wait) => Err(rate_limited(wait)),
        }
    }

    fn search_live(&self, query: &str) -> Result<Vec<PartResult>, SourceError> {
        let key = self.api_key()?;
        self.take_token()?;
        let url = format!("{SEARCH_BASE}?apiKey={}", url_encode(&key));
        let body = serde_json::json!({
            "SearchByPartRequest": { "mouserPartNumber": query }
        });
        let response = self
            .http
            .call(&HttpRequest {
                method: "POST".into(),
                url,
                headers: [("Content-Type".to_owned(), "application/json".to_owned())].into(),
                body: body.to_string().into_bytes(),
            })
            .map_err(map_http_err)?;
        if response.status == 429 {
            let wait = response
                .headers
                .get("Retry-After")
                .and_then(|h| h.parse::<u64>().ok())
                .unwrap_or(12);
            if let Ok(mut b) = self.bucket.lock() {
                b.pause_for(wait);
            }
            return Err(rate_limited(wait));
        }
        if response.status == 404 {
            return Err(SourceError::NotFound(query.to_owned()));
        }
        if let Some(err) = map_auth_or_permission(response.status, None) {
            return Err(err);
        }
        if response.status != 200 {
            return Err(SourceError::Unavailable(
                "the distributor search failed".into(),
            ));
        }
        let parsed: SearchResponse = serde_json::from_slice(&response.body).map_err(|e| {
            SourceError::Unavailable(format!("the search answer was not valid: {e}"))
        })?;
        // A rejected key arrives as status 200 with an error list and no results.
        if let Some(first) = parsed.Errors.first() {
            return Err(SourceError::Unavailable(
                if first.ResourceKey == "InvalidIdentifier" {
                    UNAPPROVED_KEY_MESSAGE.into()
                } else {
                    "the distributor refused the search".into()
                },
            ));
        }
        let now = self.clock.now_secs();
        Ok(parsed
            .search_results
            .unwrap_or_default()
            .Parts
            .into_iter()
            .filter_map(|p| part_from_part(p, now))
            .collect())
    }
}

impl PartSource for MouserSource {
    fn id(&self) -> &str {
        SOURCE_ID
    }
    fn name(&self) -> &str {
        SOURCE_NAME
    }
    fn search(&self, query: &str) -> Result<Vec<PartResult>, SourceError> {
        let q = check_query(query)?;
        let results = self.search_live(q)?;
        crate::source_log::query_summary(SOURCE_ID, q.len(), results.len());
        Ok(results)
    }
    fn fetch(&self, mpn: &str) -> Result<PartResult, SourceError> {
        let q = check_query(mpn)?;
        let mut results = self.search_live(q)?;
        results
            .pop()
            .ok_or_else(|| SourceError::NotFound(q.to_owned()))
    }
    fn setup(&self) -> SetupCard {
        SetupCard {
            steps: vec![
                "Create a free developer account on the distributor site.".into(),
                "Request a Search API key and copy it.".into(),
                "Paste the key into the field below and press Test.".into(),
            ],
            portal_url: "https://www.mouser.com/api-hub/".into(),
            fields: vec![credentials::keys::MOUSER_API_KEY.into()],
        }
    }
    fn attribution(&self) -> Attribution {
        Attribution {
            text: "Pricing and availability from Mouser Electronics".into(),
            url: "https://www.mouser.com/".into(),
        }
    }
    fn cache_secs(&self) -> u64 {
        DEFAULT_CACHE_SECS
    }
}

struct ClockProxy(Arc<dyn Clock>);

/// Contract: crates/platform/src/clock.rs
impl Clock for ClockProxy {
    fn now_secs(&self) -> u64 {
        self.0.now_secs()
    }
}

/// Reads a JSON value that may be absent or `null` and substitutes `T::default()`.
fn null_as_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

/// Reads a JSON array, or `null` as empty, and drops elements that are `null`.
fn vec_skip_nulls<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    let items: Option<Vec<Option<T>>> = Option::deserialize(deserializer)?;
    Ok(items.unwrap_or_default().into_iter().flatten().collect())
}

#[derive(Deserialize)]
struct SearchResponse {
    #[serde(default, rename = "SearchResults")]
    search_results: Option<PartsWrapper>,
    #[serde(default, deserialize_with = "vec_skip_nulls")]
    Errors: Vec<ErrorJson>,
}

#[derive(Deserialize)]
struct ErrorJson {
    #[serde(default, deserialize_with = "null_as_default")]
    ResourceKey: String,
}

#[derive(Default, Deserialize)]
struct PartsWrapper {
    #[serde(default, deserialize_with = "vec_skip_nulls")]
    Parts: Vec<PartJson>,
}

#[derive(Deserialize)]
struct PartJson {
    #[serde(default, deserialize_with = "null_as_default")]
    MouserPartNumber: String,
    #[serde(default, deserialize_with = "null_as_default")]
    ManufacturerPartNumber: String,
    #[serde(default, deserialize_with = "null_as_default")]
    Manufacturer: String,
    #[serde(default, deserialize_with = "null_as_default")]
    Description: String,
    #[serde(default, deserialize_with = "null_as_default")]
    Category: String,
    #[serde(default, deserialize_with = "null_as_default")]
    Availability: String,
    #[serde(default, deserialize_with = "null_as_default")]
    DataSheetUrl: String,
    #[serde(default, deserialize_with = "null_as_default")]
    ProductDetailUrl: String,
    #[serde(default, deserialize_with = "vec_skip_nulls")]
    PriceBreaks: Vec<PriceJson>,
    #[serde(default, deserialize_with = "null_as_default")]
    ProductAttributes: Vec<AttributeJson>,
}

#[derive(Deserialize)]
struct AttributeJson {
    #[serde(default, deserialize_with = "null_as_default")]
    AttributeName: String,
    #[serde(default, deserialize_with = "null_as_default")]
    AttributeValue: String,
}

/// `Package / Case` and its kin, not `Packaging`, which says reel or tape.
fn is_package_attribute(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    !name.contains("packaging") && (name.contains("package") || name.contains("case"))
}

#[derive(Deserialize)]
struct PriceJson {
    #[serde(default, deserialize_with = "null_as_default")]
    Quantity: u32,
    #[serde(default, deserialize_with = "null_as_default")]
    Price: String,
    #[serde(default, deserialize_with = "null_as_default")]
    Currency: String,
}

fn part_from_part(p: PartJson, retrieved_at: u64) -> Option<PartResult> {
    if p.ManufacturerPartNumber.is_empty() {
        return None;
    }
    let stock = parse_availability(&p.Availability);
    let price_breaks = p
        .PriceBreaks
        .into_iter()
        .filter_map(|b| {
            let unit = parse_price(&b.Price)?;
            Some(PriceBreak {
                quantity: b.Quantity.max(1),
                unit_price: unit,
                currency: if b.Currency.is_empty() {
                    "USD".into()
                } else {
                    b.Currency
                },
            })
        })
        .collect();
    Some(PartResult {
        source: SOURCE_NAME.into(),
        mpn: p.ManufacturerPartNumber,
        manufacturer: p.Manufacturer,
        description: p.Description,
        kind: p.Category,
        distributor: SOURCE_NAME.into(),
        sku: p.MouserPartNumber,
        stock,
        price_breaks,
        lifecycle: String::new(),
        datasheet_url: p.DataSheetUrl,
        product_url: p.ProductDetailUrl,
        retrieved_at,
        package: p
            .ProductAttributes
            .into_iter()
            .filter(|a| is_package_attribute(&a.AttributeName))
            .map(|a| a.AttributeValue)
            .collect::<Vec<_>>()
            .join("; "),
    })
}

fn parse_availability(text: &str) -> u64 {
    text.chars()
        .filter(|c| c.is_ascii_digit())
        .collect::<String>()
        .parse()
        .unwrap_or(0)
}

fn parse_price(text: &str) -> Option<f64> {
    let cleaned: String = text
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    cleaned.parse().ok()
}

fn map_http_err(e: HttpError) -> SourceError {
    SourceError::Unavailable(e.to_string())
}

fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts_from_json(body: &str) -> Result<Vec<PartResult>, String> {
        let parsed: SearchResponse =
            serde_json::from_str(body).map_err(|e| format!("parse failed: {e}"))?;
        Ok(parsed
            .search_results
            .unwrap_or_default()
            .Parts
            .into_iter()
            .filter_map(|p| part_from_part(p, 0))
            .collect())
    }

    #[test]
    fn null_text_fields_parse_as_empty() -> Result<(), String> {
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
        let parts = parts_from_json(body)?;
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
    fn package_attributes_are_read_and_packaging_is_not() -> Result<(), String> {
        let body = r#"{"SearchResults": {"Parts": [
            {"ManufacturerPartNumber": "A", "ProductAttributes": [
                {"AttributeName": "Packaging", "AttributeValue": "Reel"},
                {"AttributeName": "Package / Case", "AttributeValue": "SOT-23-5"},
                {"AttributeName": null, "AttributeValue": null}
            ]},
            {"ManufacturerPartNumber": "B", "ProductAttributes": null}
        ]}, "Errors": []}"#;
        let parts = parts_from_json(body)?;
        let packages: Vec<&str> = parts.iter().map(|p| p.package.as_str()).collect();
        assert_eq!(packages, ["SOT-23-5", ""]);
        Ok(())
    }

    #[test]
    fn a_null_part_list_gives_no_results() -> Result<(), String> {
        let body = r#"{"SearchResults": {"Parts": null}, "Errors": []}"#;
        let parts = parts_from_json(body)?;
        assert!(parts.is_empty());
        Ok(())
    }

    #[test]
    fn null_elements_in_parts_and_price_breaks_are_skipped() -> Result<(), String> {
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
        let parts = parts_from_json(body)?;
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].mpn, "KEEP-ME");
        assert_eq!(parts[0].price_breaks.len(), 1);
        assert!((parts[0].price_breaks[0].unit_price - 2.0).abs() < f64::EPSILON);
        assert_eq!(parts[0].stock, 3);
        Ok(())
    }

    #[test]
    fn null_elements_in_errors_are_skipped() -> Result<(), String> {
        let body = r#"{
            "Errors": [
                null,
                {"ResourceKey": "OtherProblem"},
                null
            ],
            "SearchResults": null
        }"#;
        let parsed: SearchResponse =
            serde_json::from_str(body).map_err(|e| format!("parse failed: {e}"))?;
        assert_eq!(parsed.Errors.len(), 1);
        assert_eq!(parsed.Errors[0].ResourceKey, "OtherProblem");
        Ok(())
    }

    #[test]
    fn errors_list_of_only_null_reads_as_no_errors() -> Result<(), String> {
        let body = r#"{
            "Errors": [null, null],
            "SearchResults": {
                "Parts": [{
                    "ManufacturerPartNumber": "ONLY-MPN",
                    "Manufacturer": "Acme",
                    "Description": "part",
                    "Availability": "5 In Stock",
                    "DataSheetUrl": "",
                    "ProductDetailUrl": "",
                    "PriceBreaks": []
                }]
            }
        }"#;
        let parts = parts_from_json(body)?;
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].mpn, "ONLY-MPN");
        Ok(())
    }

    #[test]
    fn null_then_invalid_identifier_shows_unapproved_key_message() -> Result<(), String> {
        use crate::credentials::{self, KeyStore, MemoryKeyStore};
        use crate::http_client::{HttpRequest, HttpResponse, RecordedHttp};
        use std::sync::Arc;

        let store = Arc::new(MemoryKeyStore::default());
        store
            .set(credentials::keys::MOUSER_API_KEY, "wrong-key")
            .map_err(|e| e.to_string())?;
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
            Err(SourceError::Unavailable(UNAPPROVED_KEY_MESSAGE.into()))
        );
        Ok(())
    }

    #[test]
    fn a_null_price_list_gives_a_part_without_prices() -> Result<(), String> {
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
        let parts = parts_from_json(body)?;
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].mpn, "ONLY-MPN");
        assert!(parts[0].price_breaks.is_empty());
        assert_eq!(parts[0].stock, 5);
        Ok(())
    }
}
