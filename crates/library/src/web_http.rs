//! The web page's route for distributor calls: an [`HttpClient`] that never blocks.
//! The first ask for a request hands it to an [`HttpDispatch`] (the web app starts a
//! browser fetch) and answers with an error; the web app calls [`WebHttp::answer`]
//! when the browser replies, and the next ask gets the reply. The library crate stays
//! free of browser code, so this file is tested natively with recorded answers.
//!
//! # Rules
//! - HTTPS only, to a host on the route's list, with no user info or port in the address.
//! - A request already out is not sent again.
//! - A good reply is kept for [`KEEP_GOOD`], any other for [`KEEP_FAILED`], so a caller
//!   that needs several calls in a row finds the earlier ones answered.
//! - Kept requests hold the person's key. They live in memory only and are never logged.
//! - The Offline switch answers before anything is dispatched.
//!
//! # Dependencies
//! - crates/library/src/http_client.rs
//! - apps/pcbcraft-web/src/browser_http.rs (the one `HttpDispatch` that talks to the browser)
//! - apps/pcbcraft-web/content-security-policy.txt (must allow every host in [`WEB_HOSTS`])
use crate::http_client::{HttpClient, HttpError, HttpRequest, HttpResponse};
use pcbcraft_clock::Instant;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Distributor hosts that answer a web page. Each one was checked with a browser preflight.
pub const WEB_HOSTS: &[&str] = &["api.digikey.com", "api.mouser.com"];
/// How long a good reply is kept for the caller to ask again.
pub const KEEP_GOOD: Duration = Duration::from_secs(60);
/// How long a failed or refused reply is kept.
pub const KEEP_FAILED: Duration = Duration::from_secs(10);
/// Requests remembered at most.
const MAX_KEPT: usize = 32;

/// Starts one browser request. The web app implements it; tests record.
///
/// # Rules
/// - Return at once; the reply comes later through [`WebHttp::answer`].
///
/// # Implementations
/// - `apps/pcbcraft-web/src/browser_http.rs`
/// - `crates/ui-egui/src/e2e/web_library.rs`
pub trait HttpDispatch: Send + Sync {
    /// Begin `request`.
    fn start(&self, request: &HttpRequest);
}

type Reply = Result<HttpResponse, HttpError>;

struct Kept {
    request: HttpRequest,
    reply: Option<(Reply, Instant)>,
}

impl Kept {
    fn expired(&self) -> bool {
        self.reply.as_ref().is_some_and(|(reply, at)| {
            let good = reply.as_ref().is_ok_and(|r| (200..300).contains(&r.status));
            at.elapsed() > if good { KEEP_GOOD } else { KEEP_FAILED }
        })
    }
}

/// A non-blocking [`HttpClient`] driven by the browser.
///
/// # Do not
/// - Hold the lock while calling the [`HttpDispatch`].
pub struct WebHttp {
    dispatch: Box<dyn HttpDispatch>,
    hosts: Vec<String>,
    offline: Arc<AtomicBool>,
    pending_served: AtomicU64,
    kept: Mutex<Vec<Kept>>,
}

impl WebHttp {
    /// A route that asks `dispatch` for requests to `hosts`.
    pub fn new(dispatch: Box<dyn HttpDispatch>, hosts: &[&str], offline: Arc<AtomicBool>) -> Self {
        Self {
            dispatch,
            hosts: hosts.iter().map(|h| (*h).to_ascii_lowercase()).collect(),
            offline,
            pending_served: AtomicU64::new(0),
            kept: Mutex::new(Vec::new()),
        }
    }

    /// Record the browser's reply to a request it was asked to start.
    pub fn answer(&self, request: &HttpRequest, reply: Result<HttpResponse, HttpError>) {
        if let Ok(mut kept) = self.kept.lock()
            && let Some(entry) = kept.iter_mut().find(|k| k.request == *request)
        {
            entry.reply = Some((reply, pcbcraft_clock::instant_now()));
        }
    }

    fn check(&self, url: &str) -> Result<(), HttpError> {
        let host = url
            .strip_prefix("https://")
            .and_then(|rest| rest.split(['/', '?', '#']).next())
            .unwrap_or_default();
        if !host.contains(['@', ':']) && self.reaches(host) {
            Ok(())
        } else {
            Err(HttpError::Failed("That address is not allowed.".into()))
        }
    }
}

/// Contract: crates/library/src/http_client.rs
impl HttpClient for WebHttp {
    fn call(&self, request: &HttpRequest) -> Result<HttpResponse, HttpError> {
        if self.offline.load(Ordering::SeqCst) {
            return Err(HttpError::Failed("Offline mode is on.".into()));
        }
        self.check(&request.url)?;
        let start = {
            let mut kept = self
                .kept
                .lock()
                .map_err(|_| HttpError::Failed("The browser route is busy.".into()))?;
            kept.retain(|k| !k.expired());
            match kept.iter().find(|k| k.request == *request) {
                Some(Kept {
                    reply: Some((reply, _)),
                    ..
                }) => return reply.clone(),
                Some(_) => false,
                None => {
                    if kept.len() >= MAX_KEPT
                        && let Some(old) = kept.iter().position(|k| k.reply.is_some())
                    {
                        kept.remove(old);
                    }
                    kept.push(Kept {
                        request: request.clone(),
                        reply: None,
                    });
                    true
                }
            }
        };
        self.pending_served.fetch_add(1, Ordering::SeqCst);
        if start {
            self.dispatch.start(request);
        }
        Err(HttpError::Failed("Waiting for the reply.".into()))
    }

    fn reaches(&self, host: &str) -> bool {
        self.hosts.contains(&host.to_ascii_lowercase())
    }

    fn blocks(&self) -> bool {
        false
    }

    fn waiting(&self) -> usize {
        self.kept
            .lock()
            .map(|kept| kept.iter().filter(|k| k.reply.is_none()).count())
            .unwrap_or(0)
    }

    fn pending_served(&self) -> u64 {
        self.pending_served.load(Ordering::SeqCst)
    }
}
