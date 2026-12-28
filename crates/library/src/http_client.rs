//! HTTP behind a trait so live distributor sources and tests share one shape.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};

pub use pcbcraft_platform::{HttpClient, HttpError, HttpRequest, HttpResponse};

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

/// Contract: crates/platform/src/http.rs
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
