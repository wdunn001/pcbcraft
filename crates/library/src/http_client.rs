//! HTTP behind a trait so live distributor sources and tests share one shape.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};

/// One outbound call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HttpRequest {
    pub method: String,
    pub url: String,
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
}

/// Answer from the transport.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HttpResponse {
    pub status: u16,
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
}

/// Why a call did not return a response body.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum HttpError {
    #[error("{0}")]
    Failed(String),
}

/// The route a distributor API call takes. The desktop app and the web page each
/// have one; a further route (a helper or a relay) is one more implementation.
///
/// # Implementations
/// - `apps/pcbcraft/src/distributor_http.rs`
/// - `apps/pcbcraft/src/providers.rs`
/// - `crates/library/src/web_http.rs`
/// - `crates/library/src/http_client.rs` (`RecordedHttp`, tests)
pub trait HttpClient: Send + Sync {
    fn call(&self, request: &HttpRequest) -> Result<HttpResponse, HttpError>;

    /// Whether this route can reach `host` at all. A source whose host it cannot reach is not offered.
    fn reaches(&self, _host: &str) -> bool {
        true
    }

    /// True when [`HttpClient::call`] returns only once the reply is in. A route that
    /// cannot wait, such as a web page, answers with an error until a later call.
    fn blocks(&self) -> bool {
        true
    }

    /// Requests sent that have no answer yet.
    fn waiting(&self) -> usize {
        0
    }

    /// How many calls have been answered "not yet". A caller that sees this change
    /// across one piece of work knows that work was partial and asks again.
    fn pending_served(&self) -> u64 {
        0
    }
}

/// Replays recorded answers in order.
pub struct RecordedHttp {
    script: Vec<(HttpRequest, HttpResponse)>,
    step: AtomicUsize,
}

impl RecordedHttp {
    pub fn new(script: Vec<(HttpRequest, HttpResponse)>) -> Self {
        Self {
            script,
            step: AtomicUsize::new(0),
        }
    }

    pub fn calls_made(&self) -> usize {
        self.step.load(Ordering::SeqCst)
    }
}

impl HttpClient for RecordedHttp {
    fn call(&self, request: &HttpRequest) -> Result<HttpResponse, HttpError> {
        let i = self.step.fetch_add(1, Ordering::SeqCst);
        let (expected, response) = self
            .script
            .get(i)
            .ok_or_else(|| HttpError::Failed(format!("no recorded answer for step {i}")))?;
        if expected.method != request.method || expected.url != request.url {
            return Err(HttpError::Failed(format!(
                "step {i} expected {} {}, got {} {}",
                expected.method, expected.url, request.method, request.url
            )));
        }
        let _ = &expected.body;
        Ok(response.clone())
    }
}

/// Match a recorded POST with a JSON body prefix (order-sensitive fields ignored).
pub fn post_json(url: &str, body_prefix: &str) -> HttpRequest {
    HttpRequest {
        method: "POST".into(),
        url: url.into(),
        headers: BTreeMap::new(),
        body: body_prefix.as_bytes().to_vec(),
    }
}

pub fn get(url: &str) -> HttpRequest {
    HttpRequest {
        method: "GET".into(),
        url: url.into(),
        headers: BTreeMap::new(),
        body: Vec::new(),
    }
}

pub fn response(status: u16, body: &str) -> HttpResponse {
    HttpResponse {
        status,
        headers: BTreeMap::new(),
        body: body.as_bytes().to_vec(),
    }
}
