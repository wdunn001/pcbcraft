//! Live distributor source for the Product Information API (keyword search and product details).

// The vendor wire formats name their fields in camel and Pascal case.
#![allow(non_snake_case)]

use crate::credentials::{self, KeyStore};
use crate::http_client::{HttpClient, HttpError, HttpRequest, HttpResponse};
use crate::rate_limit::{Clock, SystemClock, TokenBucket, rate_limited};
use crate::source_errors::map_auth_or_permission;
use crate::sources::{
    Attribution, DEFAULT_CACHE_SECS, MAX_RESULTS, PartResult, PartSource, PriceBreak, SetupCard,
    SourceError, check_query,
};
use serde::Deserialize;
use std::sync::{Arc, Mutex};

/// Cache key segment for this source.
pub const SOURCE_ID: &str = "digikey";
const SOURCE_NAME: &str = "Digi-Key";
const TOKEN_URL: &str = "https://api.digikey.com/v1/oauth2/token";
const SEARCH_URL: &str = "https://api.digikey.com/products/v4/search/keyword";
const DETAILS_URL: &str = "https://api.digikey.com/products/v4/product/";

/// One search per minute budget from the public rate table.
const REQUESTS_PER_MINUTE: u64 = 120;

struct OAuthToken {
    access_token: String,
    expires_at: u64,
}

/// Live keyword search and product details through the distributor Product Information API.
pub struct DigiKeySource {
    http: Arc<dyn HttpClient>,
    keys: Arc<dyn KeyStore>,
    bucket: Mutex<TokenBucket>,
    token: Mutex<Option<OAuthToken>>,
    clock: Arc<dyn Clock>,
}

impl DigiKeySource {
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
            token: Mutex::new(None),
            clock,
        }
    }

    fn now(&self) -> u64 {
        self.clock.now_secs()
    }

    fn credentials_ready(&self) -> Result<(String, String), SourceError> {
        let id = self
            .keys
            .get(credentials::keys::DIGIKEY_CLIENT_ID)
            .map_err(map_cred_err)?
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| SourceError::Unavailable("add your Digi-Key keys in setup".into()))?;
        let secret = self
            .keys
            .get(credentials::keys::DIGIKEY_CLIENT_SECRET)
            .map_err(map_cred_err)?
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| SourceError::Unavailable("add your Digi-Key keys in setup".into()))?;
        Ok((id, secret))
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

    fn bearer(&self, client_id: &str, client_secret: &str) -> Result<String, SourceError> {
        let now = self.now();
        if let Ok(guard) = self.token.lock()
            && let Some(tok) = guard.as_ref()
            && tok.expires_at > now.saturating_add(30)
        {
            return Ok(tok.access_token.clone());
        }
        self.take_token()?;
        let body = format!(
            "client_id={}&client_secret={}&grant_type=client_credentials",
            url_encode(client_id),
            url_encode(client_secret)
        );
        let response = self
            .http
            .call(&HttpRequest {
                method: "POST".into(),
                url: TOKEN_URL.into(),
                headers: Default::default(),
                body: body.into_bytes(),
            })
            .map_err(map_http_err)?;
        handle_rate_limit(&response)?;
        if matches!(response.status, 400 | 401 | 403)
            && let Some(rejected) = map_auth_or_permission(401, None)
        {
            return Err(rejected);
        }
        if response.status != 200 {
            return Err(SourceError::Unavailable(
                "could not sign in to the distributor".into(),
            ));
        }
        let parsed: TokenResponse = serde_json::from_slice(&response.body).map_err(|e| {
            SourceError::Unavailable(format!("the sign-in answer was not valid: {e}"))
        })?;
        let expires_at = now.saturating_add(parsed.expires_in.min(3600));
        let access = parsed.access_token;
        if let Ok(mut guard) = self.token.lock() {
            *guard = Some(OAuthToken {
                access_token: access.clone(),
                expires_at,
            });
        }
        Ok(access)
    }

    fn authorized_post(
        &self,
        url: &str,
        client_id: &str,
        body: &str,
    ) -> Result<HttpResponse, SourceError> {
        let (id, secret) = self.credentials_ready()?;
        let bearer = self.bearer(&id, &secret)?;
        self.take_token()?;
        let mut headers = std::collections::BTreeMap::new();
        headers.insert("Authorization".into(), format!("Bearer {bearer}"));
        headers.insert("X-DIGIKEY-Client-Id".into(), client_id.to_owned());
        headers.insert("Content-Type".into(), "application/json".into());
        let response = self
            .http
            .call(&HttpRequest {
                method: "POST".into(),
                url: url.into(),
                headers,
                body: body.as_bytes().to_vec(),
            })
            .map_err(map_http_err)?;
        if response.status == 429 {
            apply_retry_after(&response, &self.bucket)?;
        }
        handle_rate_limit(&response)?;
        Ok(response)
    }

    fn authorized_get(&self, url: &str, client_id: &str) -> Result<HttpResponse, SourceError> {
        let (id, secret) = self.credentials_ready()?;
        let bearer = self.bearer(&id, &secret)?;
        self.take_token()?;
        let mut headers = std::collections::BTreeMap::new();
        headers.insert("Authorization".into(), format!("Bearer {bearer}"));
        headers.insert("X-DIGIKEY-Client-Id".into(), client_id.to_owned());
        let response = self
            .http
            .call(&HttpRequest {
                method: "GET".into(),
                url: url.into(),
                headers,
                body: Vec::new(),
            })
            .map_err(map_http_err)?;
        if response.status == 429 {
            apply_retry_after(&response, &self.bucket)?;
        }
        handle_rate_limit(&response)?;
        Ok(response)
    }

    fn search_live(&self, query: &str) -> Result<Vec<PartResult>, SourceError> {
        let (client_id, _) = self.credentials_ready()?;
        let body = format!(
            r#"{{"Keywords":"{}","RecordCount":25,"RecordStartPosition":0}}"#,
            escape_json_string(query)
        );
        let response = self.authorized_post(SEARCH_URL, &client_id, &body)?;
        if response.status == 404 {
            return Err(SourceError::NotFound(query.to_owned()));
        }
        if response.status != 200 {
            return Err(SourceError::Unavailable(
                "the distributor search failed".into(),
            ));
        }
        let parsed: SearchResponse = serde_json::from_slice(&response.body).map_err(|e| {
            SourceError::Unavailable(format!("the search answer was not valid: {e}"))
        })?;
        let now = self.now();
        Ok(flatten_search_within_cap(parsed.Products, now, MAX_RESULTS))
    }

    fn fetch_live(&self, mpn: &str) -> Result<PartResult, SourceError> {
        let (client_id, _) = self.credentials_ready()?;
        let url = format!("{DETAILS_URL}{}", url_encode_path(mpn));
        let response = self.authorized_get(&url, &client_id)?;
        if response.status == 404 {
            return Err(SourceError::NotFound(mpn.to_owned()));
        }
        if response.status == 400 {
            let text = String::from_utf8_lossy(&response.body);
            if text.contains("Multiple") || text.contains("multiple") {
                return Err(SourceError::Invalid("several parts match, pick one".into()));
            }
        }
        if response.status != 200 {
            return Err(SourceError::Unavailable(
                "the distributor details call failed".into(),
            ));
        }
        let parsed: ProductResponse = serde_json::from_slice(&response.body).map_err(|e| {
            SourceError::Unavailable(format!("the details answer was not valid: {e}"))
        })?;
        part_from_product(parsed.Product, self.now())
            .ok_or_else(|| SourceError::NotFound(mpn.to_owned()))
    }
}

impl PartSource for DigiKeySource {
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
        let part = self.fetch_live(q)?;
        crate::source_log::query_summary(SOURCE_ID, q.len(), 1);
        Ok(part)
    }
    fn setup(&self) -> SetupCard {
        SetupCard {
            steps: vec![
                "Create a free developer account on the distributor site.".into(),
                "Register an app and copy the client id and client secret.".into(),
                "Paste both values into the fields below and press Test.".into(),
            ],
            portal_url: "https://developer.digikey.com/".into(),
            fields: vec![
                credentials::keys::DIGIKEY_CLIENT_ID.into(),
                credentials::keys::DIGIKEY_CLIENT_SECRET.into(),
            ],
        }
    }
    fn attribution(&self) -> Attribution {
        Attribution {
            text: "Pricing and availability from Digi-Key Electronics".into(),
            url: "https://www.digikey.com/".into(),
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

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    expires_in: u64,
}

#[derive(Deserialize)]
struct SearchResponse {
    #[serde(default)]
    Products: Vec<ProductJson>,
}

#[derive(Deserialize)]
struct ProductResponse {
    Product: ProductJson,
}

#[derive(Deserialize)]
struct ProductJson {
    #[serde(default)]
    ManufacturerProductNumber: String,
    #[serde(default)]
    Manufacturer: ManufacturerJson,
    #[serde(default)]
    Description: DescriptionJson,
    #[serde(default)]
    QuantityAvailable: u64,
    #[serde(default)]
    ProductUrl: String,
    #[serde(default)]
    DatasheetUrl: String,
    #[serde(default)]
    ProductStatus: StatusJson,
    #[serde(default)]
    StandardPricing: Vec<PriceJson>,
    #[serde(default)]
    Category: Option<CategoryJson>,
    #[serde(default)]
    ProductVariations: Option<Vec<VariationJson>>,
    #[serde(default)]
    Parameters: Option<Vec<ParameterJson>>,
}

#[derive(Deserialize)]
struct ParameterJson {
    #[serde(default)]
    ParameterText: Option<String>,
    #[serde(default)]
    ValueText: Option<String>,
}

/// The attributes that describe the package, the case first.
fn package_text(parameters: Vec<ParameterJson>) -> String {
    const WANTED: [&str; 5] = [
        "Package / Case",
        "Supplier Device Package",
        "Size / Dimension",
        "Number of Positions",
        "Pitch - Mating",
    ];
    WANTED
        .iter()
        .filter_map(|wanted| {
            let value = parameters
                .iter()
                .find(|p| p.ParameterText.as_deref() == Some(*wanted))?
                .ValueText
                .as_deref()
                .filter(|v| *v != "-")?;
            Some(match *wanted {
                "Number of Positions" => format!("{value} POS"),
                "Pitch - Mating" => format!("{value} pitch"),
                _ => value.to_owned(),
            })
        })
        .collect::<Vec<_>>()
        .join("; ")
}

#[derive(Deserialize)]
struct CategoryJson {
    #[serde(default)]
    Name: Option<String>,
}

#[derive(Deserialize)]
struct VariationJson {
    #[serde(default)]
    DigiKeyProductNumber: Option<String>,
}

#[derive(Default, Deserialize)]
struct ManufacturerJson {
    #[serde(default)]
    Name: String,
}

#[derive(Default, Deserialize)]
struct DescriptionJson {
    #[serde(default)]
    ProductDescription: String,
}

#[derive(Default, Deserialize)]
struct StatusJson {
    #[serde(default)]
    Status: String,
}

#[derive(Deserialize)]
struct PriceJson {
    #[serde(default)]
    BreakQuantity: u32,
    #[serde(default)]
    UnitPrice: f64,
    #[serde(default)]
    Currency: String,
}

fn part_from_product(p: ProductJson, retrieved_at: u64) -> Option<PartResult> {
    parts_from_product(p, retrieved_at).into_iter().next()
}

/// Spread product rows across the search cap so each product keeps at least one row.
fn flatten_search_within_cap(
    products: Vec<ProductJson>,
    retrieved_at: u64,
    max: usize,
) -> Vec<PartResult> {
    let per_product: Vec<Vec<PartResult>> = products
        .into_iter()
        .map(|p| parts_from_product(p, retrieved_at))
        .filter(|rows| !rows.is_empty())
        .collect();
    let mut out = Vec::new();
    for rows in &per_product {
        if out.len() >= max {
            break;
        }
        if let Some(first) = rows.first() {
            out.push(first.clone());
        }
    }
    let mut extra = 1usize;
    loop {
        if out.len() >= max {
            break;
        }
        let mut added = false;
        for rows in &per_product {
            if out.len() >= max {
                break;
            }
            if extra < rows.len() {
                out.push(rows[extra].clone());
                added = true;
            }
        }
        if !added {
            break;
        }
        extra += 1;
    }
    out
}

/// One search row per variation so the stored SKU matches the row the user picked.
fn parts_from_product(p: ProductJson, retrieved_at: u64) -> Vec<PartResult> {
    if p.ManufacturerProductNumber.is_empty() {
        return Vec::new();
    }
    let price_breaks: Vec<PriceBreak> = p
        .StandardPricing
        .into_iter()
        .map(|b| PriceBreak {
            quantity: b.BreakQuantity.max(1),
            unit_price: b.UnitPrice,
            currency: if b.Currency.is_empty() {
                "USD".into()
            } else {
                b.Currency
            },
        })
        .collect();
    let package = package_text(p.Parameters.unwrap_or_default());
    let skus: Vec<String> = p
        .ProductVariations
        .unwrap_or_default()
        .into_iter()
        .filter_map(|v| v.DigiKeyProductNumber.filter(|n| !n.is_empty()))
        .collect();
    let build = |sku: String| PartResult {
        source: SOURCE_NAME.into(),
        mpn: p.ManufacturerProductNumber.clone(),
        manufacturer: p.Manufacturer.Name.clone(),
        description: p.Description.ProductDescription.clone(),
        kind: p
            .Category
            .as_ref()
            .and_then(|c| c.Name.clone())
            .unwrap_or_default(),
        distributor: SOURCE_NAME.into(),
        sku,
        stock: p.QuantityAvailable,
        price_breaks: price_breaks.clone(),
        lifecycle: p.ProductStatus.Status.clone(),
        datasheet_url: p.DatasheetUrl.clone(),
        product_url: p.ProductUrl.clone(),
        retrieved_at,
        package: package.clone(),
    };
    if skus.is_empty() {
        return vec![build(String::new())];
    }
    skus.into_iter().map(build).collect()
}

fn map_cred_err(e: crate::credentials::CredentialError) -> SourceError {
    SourceError::Unavailable(e.to_string())
}

fn map_http_err(e: HttpError) -> SourceError {
    SourceError::Unavailable(e.to_string())
}

fn handle_rate_limit(response: &HttpResponse) -> Result<(), SourceError> {
    if response.status == 429 {
        let wait = response
            .headers
            .get("Retry-After")
            .and_then(|h| h.parse::<u64>().ok())
            .unwrap_or(60);
        return Err(rate_limited(wait));
    }
    Ok(())
}

fn apply_retry_after(
    response: &HttpResponse,
    bucket: &Mutex<TokenBucket>,
) -> Result<(), SourceError> {
    let wait = response
        .headers
        .get("Retry-After")
        .and_then(|h| h.parse::<u64>().ok())
        .unwrap_or(60);
    if let Ok(mut b) = bucket.lock() {
        b.pause_for(wait);
    }
    Err(rate_limited(wait))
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

fn url_encode_path(s: &str) -> String {
    url_encode(s)
}

fn escape_json_string(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

#[cfg(test)]
mod search_cap_tests {
    use super::*;

    fn sample_product(mpn: &str, skus: &[&str]) -> ProductJson {
        ProductJson {
            ManufacturerProductNumber: mpn.into(),
            Manufacturer: ManufacturerJson { Name: "TI".into() },
            Description: DescriptionJson::default(),
            QuantityAvailable: 1,
            ProductUrl: String::new(),
            DatasheetUrl: String::new(),
            ProductStatus: StatusJson::default(),
            StandardPricing: Vec::new(),
            Category: None,
            ProductVariations: Some(
                skus.iter()
                    .map(|sku| VariationJson {
                        DigiKeyProductNumber: Some((*sku).into()),
                    })
                    .collect(),
            ),
            Parameters: None,
        }
    }

    #[test]
    fn every_product_keeps_a_row_before_extra_variations_fill_the_cap() {
        let products: Vec<_> = (0..20)
            .map(|i| sample_product(&format!("MPN-{i:02}"), &["a", "b", "c"]))
            .collect();
        let out = flatten_search_within_cap(products, 0, MAX_RESULTS);
        assert_eq!(out.len(), MAX_RESULTS);
        let mpns: Vec<&str> = out.iter().map(|p| p.mpn.as_str()).collect();
        for i in 0..20 {
            let want = format!("MPN-{i:02}");
            assert!(
                mpns.contains(&want.as_str()),
                "missing at least one row for {want}: {mpns:?}"
            );
        }
    }
}

#[cfg(test)]
mod package_tests {
    use super::*;

    #[test]
    fn the_case_the_positions_and_the_pitch_are_read() -> Result<(), serde_json::Error> {
        let parameters: Vec<ParameterJson> = serde_json::from_str(
            r#"[
                {"ParameterText": "Mounting Type", "ValueText": "Surface Mount"},
                {"ParameterText": "Number of Positions", "ValueText": "6"},
                {"ParameterText": "Package / Case", "ValueText": "8-SOIC (0.154\", 3.90mm Width)"},
                {"ParameterText": "Supplier Device Package", "ValueText": "-"},
                {"ParameterText": "Pitch - Mating", "ValueText": "0.100\" (2.54mm)"}
            ]"#,
        )?;
        assert_eq!(
            package_text(parameters),
            "8-SOIC (0.154\", 3.90mm Width); 6 POS; 0.100\" (2.54mm) pitch"
        );
        Ok(())
    }
}
