//! Outbound HTTP behind one trait for distributor APIs and tests.

use std::collections::BTreeMap;

/// One outbound call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HttpRequest {
    /// HTTP method name.
    pub method: String,
    /// Full request URL.
    pub url: String,
    /// Header names and values to send.
    pub headers: BTreeMap<String, String>,
    /// Request body bytes, empty for none.
    pub body: Vec<u8>,
}

/// Answer from the transport.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HttpResponse {
    /// HTTP status code.
    pub status: u16,
    /// Response header names and values.
    pub headers: BTreeMap<String, String>,
    /// Response body bytes.
    pub body: Vec<u8>,
}

/// Why a call did not return a response body.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum HttpError {
    /// The call did not complete, with a plain reason.
    #[error("{0}")]
    Failed(String),
}

/// The route a distributor API call takes.
///
/// # Implementations
/// - apps/pcbcraft/src/distributor_http.rs
/// - apps/pcbcraft/src/providers.rs
/// - crates/library/src/web_http.rs
/// - crates/library/src/http_client.rs (`RecordedHttp`, tests)
/// - crates/library/tests/sources_mouser.rs (`Capture`, test only)
/// - crates/ui-egui/src/e2e/digikey.rs (test only)
/// - crates/ui-egui/src/e2e/distributor_place.rs (test only)
/// - crates/ui-egui/src/e2e/inventree.rs (test only)
/// - crates/ui-egui/src/e2e/lcsc_drawings.rs (test only)
/// - crates/ui-egui/src/e2e/part_db.rs (test only)
/// - crates/ui-egui/src/e2e/part_draft.rs (test only)
/// - crates/ui-egui/src/e2e/parts_database.rs (test only)
///
/// # Do not
/// - Add a method without a default unless every listed implementation is updated.
pub trait HttpClient: Send + Sync {
    /// Sends one request and returns the response.
    fn call(&self, request: &HttpRequest) -> Result<HttpResponse, HttpError>;

    /// Allow calls under `base`, the address of a server the person runs. A route with a
    /// fixed host list adds it; others need nothing.
    fn permit(&self, _base: &str) {}

    /// Whether this route can reach `host` at all.
    fn reaches(&self, _host: &str) -> bool {
        true
    }

    /// True when [`HttpClient::call`] returns only once the reply is in.
    fn blocks(&self) -> bool {
        true
    }

    /// Requests sent that have no answer yet.
    fn waiting(&self) -> usize {
        0
    }

    /// How many calls have been answered "not yet".
    fn pending_served(&self) -> u64 {
        0
    }
}
