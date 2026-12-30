//! What the desktop app gives the Library dock for distributor sources: an HTTPS client
//! and the key store for the person's own keys.
//!
//! # Rules
//! - Calls go to allowlisted distributor hosts over HTTPS only, with a timeout and a reply size cap.
//! - The one other address allowed is under a server the person runs (`permit`).
//! - Redirects are never followed, so a key cannot travel to another host.
//! - Offline mode answers before any socket is opened.
//! - Keys live in the system keychain; when it cannot be opened they fall back to a file in the
//!   app's settings folder, and the dock says so.
//!
//! # Dependencies
//! - crates/library/src/http_client.rs
//! - crates/library/src/credentials.rs
//!
//! # Do not
//! - Log a request, a header or a body: they carry the key.

use pcbcraft_library::credentials::{CredentialError, FileKeyStore, KeyStore};
use pcbcraft_library::http_client::{HttpClient, HttpError, HttpRequest, HttpResponse};
use std::collections::BTreeMap;
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ureq::http::{Method, Request};

/// Hosts distributor sources may call.
const ALLOWED_HOSTS: &[&str] = &[
    "api.digikey.com",
    "api.mouser.com",
    "api.element14.com",
    "www.lcsc.com",
    "open.jlcpcb.com",
];
/// Most server addresses held at once.
const MAX_SERVERS: usize = 8;
/// Most bytes of a reply read.
const MAX_REPLY: u64 = 4 * 1024 * 1024;
/// Time for one call.
const TIMEOUT: Duration = Duration::from_secs(20);
/// The keychain service name.
const SERVICE: &str = "PCBCraft part sources";

/// The blocking transport behind distributor sources.
pub struct DistributorHttp {
    agent: ureq::Agent,
    offline: Arc<AtomicBool>,
    /// Addresses of the person's own servers that sources have asked to call.
    servers: Mutex<Vec<String>>,
}

impl DistributorHttp {
    /// A client that stops when `offline` is set.
    pub fn new(offline: Arc<AtomicBool>) -> Self {
        Self {
            agent: ureq::Agent::config_builder()
                .max_redirects(0)
                .http_status_as_error(false)
                .timeout_global(Some(TIMEOUT))
                .user_agent(concat!("PCBCraft/", env!("CARGO_PKG_VERSION")))
                .build()
                .into(),
            offline,
            servers: Mutex::new(Vec::new()),
        }
    }

    /// True when `url` is under an address a server source permitted.
    fn under_server(&self, url: &str) -> bool {
        !url.contains("..")
            && self.servers.lock().is_ok_and(|held| {
                held.iter().any(|base| {
                    url.strip_prefix(base.as_str())
                        .is_some_and(|rest| rest.starts_with('/'))
                })
            })
    }
}

/// The host of an `https://` URL, or `None` for any other scheme.
fn https_host(url: &str) -> Option<&str> {
    let rest = url.strip_prefix("https://")?;
    let host = rest.split(['/', '?', '#']).next()?;
    (!host.contains('@') && !host.contains(':')).then_some(host)
}

/// Contract: crates/platform/src/http.rs
impl HttpClient for DistributorHttp {
    fn permit(&self, base: &str) {
        if let Ok(mut held) = self.servers.lock()
            && !held.iter().any(|b| b == base)
        {
            // Older addresses drop off, so a changed server does not stay reachable for long.
            if held.len() >= MAX_SERVERS {
                held.remove(0);
            }
            held.push(base.to_owned());
        }
    }

    fn call(&self, request: &HttpRequest) -> Result<HttpResponse, HttpError> {
        if self.offline.load(Ordering::SeqCst) {
            return Err(HttpError::Failed("Offline mode is on.".into()));
        }
        let allowed = https_host(&request.url).is_some_and(|h| ALLOWED_HOSTS.contains(&h));
        if !allowed && !self.under_server(&request.url) {
            return Err(HttpError::Failed("That address is not allowed.".into()));
        }
        let method = Method::from_bytes(request.method.as_bytes())
            .map_err(|_| HttpError::Failed("That method is not supported.".into()))?;
        let mut builder = Request::builder().method(method).uri(&request.url);
        for (name, value) in &request.headers {
            builder = builder.header(name, value);
        }
        if request.method == "POST" && !request.headers.contains_key("Content-Type") {
            builder = builder.header("Content-Type", "application/x-www-form-urlencoded");
        }
        let payload: &[u8] = if request.body.is_empty() && request.method != "POST" {
            &[]
        } else {
            &request.body
        };
        let http_request = builder
            .body(payload)
            .map_err(|e| HttpError::Failed(e.to_string()))?;
        let response = self.agent.run(http_request).map_err(|e| match e {
            ureq::Error::HostNotFound => {
                HttpError::Failed("The address could not be found.".into())
            }
            ureq::Error::ConnectionFailed => HttpError::Failed("The server did not answer.".into()),
            ureq::Error::Io(_) | ureq::Error::Timeout(_) => {
                HttpError::Failed("The connection broke or timed out.".into())
            }
            other => HttpError::Failed(other.to_string()),
        })?;
        let status = response.status().as_u16();
        let mut headers = BTreeMap::new();
        if let Some(wait) = response
            .headers()
            .get("Retry-After")
            .and_then(|v| v.to_str().ok())
        {
            headers.insert("Retry-After".to_owned(), wait.to_owned());
        }
        let mut body = Vec::new();
        response
            .into_parts()
            .1
            .with_config()
            .limit(MAX_REPLY)
            .reader()
            .take(MAX_REPLY)
            .read_to_end(&mut body)
            .map_err(|_| HttpError::Failed("The reply could not be read.".into()))?;
        Ok(HttpResponse {
            status,
            headers,
            body,
        })
    }
}

/// The system keychain, one entry per value.
struct Keychain;

impl Keychain {
    fn entry(name: &str) -> Result<keyring::Entry, CredentialError> {
        keyring::Entry::new(SERVICE, name).map_err(|e| CredentialError::Failed(e.to_string()))
    }
}

/// Contract: crates/library/src/credentials.rs
impl KeyStore for Keychain {
    fn get(&self, name: &str) -> Result<Option<String>, CredentialError> {
        match Self::entry(name)?.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(CredentialError::Failed(e.to_string())),
        }
    }

    fn set(&self, name: &str, value: &str) -> Result<(), CredentialError> {
        if name.len() > 128 || value.len() > 4096 {
            return Err(CredentialError::Failed(
                "the key name or value is too long".into(),
            ));
        }
        Self::entry(name)?
            .set_password(value)
            .map_err(|e| CredentialError::Failed(e.to_string()))
    }

    fn delete(&self, name: &str) -> Result<(), CredentialError> {
        match Self::entry(name)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(CredentialError::Failed(e.to_string())),
        }
    }
}

/// The keychain when it answers, otherwise a file at `fallback`, otherwise nothing.
///
/// # Rules
/// - The keychain is probed with a read of a name nothing stores; any answer but an error counts.
/// - With no keychain and no settings folder there is no store, so keys are never kept in a temporary file.
pub fn key_store(fallback: Option<std::path::PathBuf>) -> Option<Arc<dyn KeyStore>> {
    match Keychain.get("probe") {
        Ok(_) => Some(Arc::new(Keychain)),
        Err(_) => fallback.map(|path| Arc::new(FileKeyStore::new(path)) as Arc<dyn KeyStore>),
    }
}

#[cfg(test)]
mod tests {
    use super::https_host;

    #[test]
    fn only_plain_https_hosts_are_read_from_an_address() {
        assert_eq!(
            https_host("https://api.digikey.com/x?y"),
            Some("api.digikey.com")
        );
        assert_eq!(https_host("http://api.digikey.com/x"), None);
        assert_eq!(https_host("https://user@api.digikey.com/x"), None);
        assert_eq!(https_host("https://api.digikey.com:8443/x"), None);
    }
}
