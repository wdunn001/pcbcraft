//! Part sources on servers the person runs: Part-DB, InvenTree, and any
//! database-backed library published over the HTTP parts library interface
//! (`categories.json`, `parts/category/{id}.json`, `parts/{id}.json`).
//!
//! # Rules
//! - Each call goes to the address the person saved and carries only their token.
//! - HTTPS is required, except for this computer and private network addresses.
//! - Answers name a symbol and a footprint at most; no drawing is fetched.
//! - Listings and replies are bounded.
//!
//! # Dependencies
//! - crates/library/src/sources.rs
//! - crates/library/src/http_client.rs
//! - crates/library/src/credentials.rs
//!
//! # Do not
//! - Log a request: it carries the token.
use crate::credentials::KeyStore;
use crate::http_client::{HttpClient, HttpRequest};
use crate::sources::{
    Attribution, MAX_RESULTS, PartResult, PartSource, SetupCard, SourceError, check_query,
};
use pcbcraft_clock::Instant;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Longest server address kept.
const MAX_ADDRESS_BYTES: usize = 512;
/// Most categories of a parts library that are listed.
const MAX_CATEGORIES: usize = 40;
/// Most parts held from all category listings.
const MAX_LISTED: usize = 20_000;
/// How long a parts library listing is reused.
const LISTING_LIFE: Duration = Duration::from_secs(600);

/// The kinds of server the person can point the app at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServerKind {
    /// A Part-DB server.
    PartDb,
    /// An InvenTree server.
    InvenTree,
    /// A database or web service that publishes the HTTP parts library interface.
    PartsLibrary,
}

impl ServerKind {
    /// Every kind, in the order they are offered.
    pub const ALL: [Self; 3] = [Self::PartDb, Self::InvenTree, Self::PartsLibrary];

    /// Short stable identifier.
    pub fn id(self) -> &'static str {
        match self {
            Self::PartDb => "partdb",
            Self::InvenTree => "inventree",
            Self::PartsLibrary => "parts-library",
        }
    }

    /// Name shown on cards.
    pub fn name(self) -> &'static str {
        match self {
            Self::PartDb => "Part-DB",
            Self::InvenTree => "InvenTree",
            Self::PartsLibrary => "Parts database",
        }
    }

    /// Key store name of the server address.
    pub const fn address_key(self) -> &'static str {
        match self {
            Self::PartDb => "partdb.url",
            Self::InvenTree => "inventree.url",
            Self::PartsLibrary => "parts_library.url",
        }
    }

    /// Key store name of the access token.
    pub const fn token_key(self) -> &'static str {
        match self {
            Self::PartDb => "partdb.token",
            Self::InvenTree => "inventree.token",
            Self::PartsLibrary => "parts_library.token",
        }
    }
}

/// True for this computer and the private network address ranges.
fn is_local_host(host: &str) -> bool {
    let host = host
        .rsplit_once(':')
        .filter(|(_, port)| port.bytes().all(|b| b.is_ascii_digit()))
        .map_or(host, |(h, _)| h);
    if host == "localhost" || host == "[::1]" || host.ends_with(".local") {
        return true;
    }
    host.parse::<std::net::Ipv4Addr>()
        .is_ok_and(|ip| ip.is_loopback() || ip.is_private())
}

/// The address as it is stored: no trailing slash.
///
/// # Rules
/// - `https://`, or `http://` for this computer and private network addresses.
/// - No user name, query, fragment or spaces.
pub fn check_address(address: &str) -> Result<String, SourceError> {
    let text = address.trim().trim_end_matches('/');
    let bad = |why: &str| SourceError::Invalid(why.into());
    if text.len() > MAX_ADDRESS_BYTES {
        return Err(bad("the server address is too long"));
    }
    let (scheme, rest) = text
        .split_once("://")
        .ok_or_else(|| bad("the server address starts with https://"))?;
    let host = rest.split('/').next().unwrap_or("");
    if host.is_empty()
        || text.contains(['?', '#', '@', '\\'])
        || text.contains("..")
        || text.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(bad("that is not a server address"));
    }
    match scheme {
        "https" => Ok(text.to_owned()),
        "http" if is_local_host(host) => Ok(text.to_owned()),
        "http" => Err(bad(
            "use https, so the token is not sent in the open over the internet",
        )),
        _ => Err(bad("the server address starts with https://")),
    }
}

#[derive(Clone)]
struct Listed {
    id: String,
    name: String,
    description: String,
    keywords: String,
}

/// One server the person runs.
pub struct ServerSource {
    kind: ServerKind,
    http: Arc<dyn HttpClient>,
    keys: Arc<dyn KeyStore>,
    listing: Mutex<Option<(Instant, Vec<Listed>)>>,
}

/// A JSON value as text: servers send numbers where the interface says text.
fn text_of(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

fn web_link(value: &Value) -> String {
    let text = text_of(value);
    if text.starts_with("https://") || text.starts_with("http://") {
        text
    } else {
        String::new()
    }
}

/// Percent encode everything but letters, digits and `-._~`.
fn encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn unreadable() -> SourceError {
    SourceError::Unavailable("the server's answer was not in the expected form".into())
}

impl ServerSource {
    /// A source that reads its address and token from `keys` at each call.
    pub fn new(kind: ServerKind, http: Arc<dyn HttpClient>, keys: Arc<dyn KeyStore>) -> Self {
        Self {
            kind,
            http,
            keys,
            listing: Mutex::new(None),
        }
    }

    fn saved(&self, name: &str) -> Result<String, SourceError> {
        self.keys
            .get(name)
            .ok()
            .flatten()
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty())
            .ok_or_else(|| {
                SourceError::Unavailable(format!(
                    "add your {} address and token in setup",
                    self.kind.name()
                ))
            })
    }

    fn base(&self) -> Result<String, SourceError> {
        check_address(&self.saved(self.kind.address_key())?)
    }

    /// GET `path` under the saved address with `scheme` authorization.
    fn get(&self, path: &str, scheme: &str) -> Result<Value, SourceError> {
        let token = self.saved(self.kind.token_key())?;
        let mut headers = BTreeMap::new();
        headers.insert("Authorization".into(), format!("{scheme} {token}"));
        headers.insert("Accept".into(), "application/json".into());
        let base = self.base()?;
        self.http.permit(&base);
        let response = self
            .http
            .call(&HttpRequest {
                method: "GET".into(),
                url: format!("{base}{path}"),
                headers,
                body: Vec::new(),
            })
            .map_err(|e| SourceError::Unavailable(e.to_string()))?;
        match response.status {
            200 => serde_json::from_slice(&response.body).map_err(|_| unreadable()),
            401 | 403 => Err(SourceError::Unavailable(
                "the server refused the token".into(),
            )),
            404 => Err(SourceError::NotFound(path.to_owned())),
            429 => Err(SourceError::RateLimited {
                retry_after_secs: 30,
            }),
            status => Err(SourceError::Unavailable(format!(
                "the server answered with status {status}"
            ))),
        }
    }

    fn part(&self, mpn: String, id: &str) -> PartResult {
        PartResult {
            source: self.kind.name().into(),
            mpn,
            manufacturer: String::new(),
            description: String::new(),
            kind: String::new(),
            distributor: self.kind.name().into(),
            sku: id.to_owned(),
            stock: 0,
            price_breaks: Vec::new(),
            lifecycle: String::new(),
            datasheet_url: String::new(),
            product_url: String::new(),
            retrieved_at: pcbcraft_clock::unix_secs(),
            package: String::new(),
        }
    }

    fn search_partdb(&self, query: &str) -> Result<Vec<PartResult>, SourceError> {
        let like = encode(&format!("%{query}%"));
        let mut found = Vec::new();
        for field in ["manufacturer_product_number", "name"] {
            let reply = self.get(
                &format!("/api/parts?{field}={like}&itemsPerPage=25"),
                "Bearer",
            )?;
            for item in reply.as_array().ok_or_else(unreadable)? {
                let id = text_of(&item["id"]);
                if id.is_empty() || found.iter().any(|p: &PartResult| p.sku == id) {
                    continue;
                }
                let number = text_of(&item["manufacturer_product_number"]);
                let name = if number.is_empty() {
                    text_of(&item["name"])
                } else {
                    number
                };
                let mut part = self.part(name, &id);
                part.manufacturer = text_of(&item["manufacturer"]["name"]);
                part.description = text_of(&item["description"]);
                part.stock = item["total_instock"]
                    .as_f64()
                    .map_or(0, |v| v.max(0.0) as u64);
                part.product_url = format!("{}/part/{}/info", self.base()?, encode(&id));
                found.push(part);
            }
        }
        Ok(found)
    }

    fn search_inventree(&self, query: &str) -> Result<Vec<PartResult>, SourceError> {
        let reply = self.get(
            &format!("/api/part/?search={}&limit=25", encode(query)),
            "Token",
        )?;
        let base = self.base()?;
        let items = reply["results"].as_array().ok_or_else(unreadable)?;
        Ok(items
            .iter()
            .filter_map(|item| {
                let id = text_of(&item["pk"]);
                if id.is_empty() {
                    return None;
                }
                let mut part = self.part(text_of(&item["name"]), &id);
                part.description = text_of(&item["description"]);
                part.stock = item["total_in_stock"]
                    .as_f64()
                    .map_or(0, |v| v.max(0.0) as u64);
                part.datasheet_url = web_link(&item["link"]);
                part.product_url = format!("{base}/web/part/{}/", encode(&id));
                Some(part)
            })
            .collect())
    }

    /// Every part of the parts library, listed again when the copy is old.
    fn listed(&self) -> Result<Vec<Listed>, SourceError> {
        let mut held = self
            .listing
            .lock()
            .map_err(|_| SourceError::Unavailable("the listing lock failed".into()))?;
        if let Some((at, parts)) = held.as_ref()
            && at.elapsed() < LISTING_LIFE
        {
            return Ok(parts.clone());
        }
        let categories = self.get("/categories.json", "Token")?;
        let categories = categories.as_array().ok_or_else(unreadable)?;
        let mut parts = Vec::new();
        let mut pending = None;
        for category in categories.iter().take(MAX_CATEGORIES) {
            let id = text_of(&category["id"]);
            if id.is_empty() {
                continue;
            }
            let reply = match self.get(&format!("/parts/category/{}.json", encode(&id)), "Token") {
                Ok(reply) => reply,
                // A page's route answers later: send every request before giving up.
                Err(why) if !self.http.blocks() => {
                    pending.get_or_insert(why);
                    continue;
                }
                Err(why) => return Err(why),
            };
            for item in reply.as_array().ok_or_else(unreadable)? {
                let id = text_of(&item["id"]);
                if id.is_empty() || parts.len() >= MAX_LISTED {
                    continue;
                }
                let name = text_of(&item["name"]);
                parts.push(Listed {
                    name: if name.is_empty() { id.clone() } else { name },
                    description: text_of(&item["description"]),
                    keywords: text_of(&item["keywords"]),
                    id,
                });
            }
        }
        if let Some(why) = pending {
            return Err(why);
        }
        *held = Some((pcbcraft_clock::instant_now(), parts.clone()));
        Ok(parts)
    }

    fn search_library(&self, query: &str) -> Result<Vec<PartResult>, SourceError> {
        let wanted = query.to_lowercase();
        Ok(self
            .listed()?
            .into_iter()
            .filter(|p| {
                [&p.name, &p.description, &p.keywords]
                    .iter()
                    .any(|text| text.to_lowercase().contains(&wanted))
            })
            .take(MAX_RESULTS)
            .map(|p| {
                let mut part = self.part(p.name, &p.id);
                part.description = p.description;
                part
            })
            .collect())
    }

    /// The symbol and footprint names the server holds for one part id.
    fn names(&self, id: &str) -> Result<BTreeMap<String, String>, SourceError> {
        let prefix = match self.kind {
            ServerKind::PartDb => "/kicad-api/v1",
            ServerKind::PartsLibrary => "",
            ServerKind::InvenTree => return Ok(BTreeMap::new()),
        };
        let reply = self.get(&format!("{prefix}/parts/{}.json", encode(id)), "Token")?;
        let mut out = BTreeMap::new();
        for (key, value) in [
            ("Symbol", &reply["symbolIdStr"]),
            ("Footprint", &reply["fields"]["footprint"]["value"]),
        ] {
            let text = text_of(value);
            if !text.is_empty() && text.len() <= 256 {
                out.insert(key.to_owned(), text);
            }
        }
        Ok(out)
    }
}

/// Contract: crates/library/src/sources.rs
impl PartSource for ServerSource {
    fn id(&self) -> &str {
        self.kind.id()
    }
    fn name(&self) -> &str {
        self.kind.name()
    }
    fn search(&self, query: &str) -> Result<Vec<PartResult>, SourceError> {
        let query = check_query(query)?;
        let mut found = match self.kind {
            ServerKind::PartDb => self.search_partdb(query),
            ServerKind::InvenTree => self.search_inventree(query),
            ServerKind::PartsLibrary => self.search_library(query),
        }?;
        found.truncate(MAX_RESULTS);
        Ok(found)
    }
    fn fetch(&self, mpn: &str) -> Result<PartResult, SourceError> {
        let wanted = check_query(mpn)?;
        self.search(wanted)?
            .into_iter()
            .find(|p| p.mpn.eq_ignore_ascii_case(wanted))
            .ok_or_else(|| SourceError::NotFound(wanted.to_owned()))
    }
    /// The `Symbol` and `Footprint` names for one part, when the server holds them.
    fn attributes(&self, mpn: &str) -> BTreeMap<String, String> {
        if matches!(self.kind, ServerKind::InvenTree) {
            return BTreeMap::new();
        }
        self.fetch(mpn)
            .and_then(|part| self.names(&part.sku))
            .unwrap_or_default()
    }
    fn setup(&self) -> SetupCard {
        SetupCard {
            steps: vec![
                "Copy your server's address.".into(),
                "Make a read-only access token in your account on that server.".into(),
            ],
            portal_url: String::new(),
            fields: vec![self.kind.address_key().into(), self.kind.token_key().into()],
        }
    }
    fn attribution(&self) -> Attribution {
        Attribution {
            text: format!("From your {} server", self.kind.name()),
            url: self.base().unwrap_or_default(),
        }
    }
}
