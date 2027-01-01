//! The web page's route for distributor calls: an [`HttpClient`] that never blocks.
//! The first ask for a request hands it to an [`HttpDispatch`] (the web app starts a
//! browser fetch) and answers with an error; the web app calls [`WebHttp::answer`]
//! when the browser replies, and the next ask gets the reply. The library crate stays
//! free of browser code, so this file is tested natively with recorded answers.
//!
//! # Rules
//! - HTTPS only, to a host on the route's list, with no user info or port in the address.
//! - Also under the address of a server the person runs ([`HttpClient::permit`]): HTTPS, or
//!   HTTP to this computer. Nothing outside that address becomes reachable.
//! - A request already out is not sent again until it replies or hits [`REQUEST_LIMIT`].
//! - A good reply is kept for [`KEEP_GOOD`], any other for [`KEEP_FAILED`], so a caller
//!   that needs several calls in a row finds the earlier ones answered.
//! - Kept requests hold the person's key. They live in memory only and are never logged.
//! - The Offline switch answers before anything is dispatched.
//!
//! # Dependencies
//! - crates/library/src/http_client.rs
//! - apps/pcbcraft-web/src/browser_http.rs (the one `HttpDispatch` that talks to the browser)
//! - apps/pcbcraft-web/content-security-policy.txt (must allow [`WEB_HOSTS`] and any server
//!   address [`web_can_reach`] accepts)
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
/// How long to wait for a full reply, headers and body, before counting it as failed.
pub const REQUEST_LIMIT: Duration = Duration::from_secs(30);
/// Plain error when no reply arrives within [`REQUEST_LIMIT`].
pub const REQUEST_TIMEOUT_MSG: &str = "The distributor did not answer in time.";
/// Requests remembered at most.
const MAX_KEPT: usize = 96;
/// Most server addresses permitted at once.
const MAX_SERVERS: usize = 8;

/// Whether the page can call a server at `base`: by `https`, or by `http` on this computer.
///
/// # Rules
/// - Browsers block a secure page from plain `http` anywhere but this computer.
///
/// # Dependencies
/// - apps/pcbcraft-web/content-security-policy.txt
pub fn web_can_reach(base: &str) -> bool {
    let base = base.trim();
    if base.contains("..") || base.contains('@') {
        return false;
    }
    if let Some(rest) = base.strip_prefix("https://") {
        return !rest.is_empty() && !rest.starts_with('/');
    }
    base.strip_prefix("http://").is_some_and(|rest| {
        let authority = rest.split('/').next().unwrap_or_default();
        let host = authority.split(':').next().unwrap_or_default();
        host == "localhost" || host == "127.0.0.1"
    })
}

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
    started: Instant,
    reply: Option<(Reply, Instant)>,
}

impl Kept {
    fn expired(&self, _pending_limit: Duration, keep_failed: Duration) -> bool {
        match &self.reply {
            None => false,
            Some((reply, at)) => {
                let good = reply.as_ref().is_ok_and(|r| (200..300).contains(&r.status));
                at.elapsed() > if good { KEEP_GOOD } else { keep_failed }
            }
        }
    }

    fn settle_pending(&mut self, pending_limit: Duration) {
        if self.reply.is_none() && self.started.elapsed() > pending_limit {
            self.reply = Some((
                Err(HttpError::Failed(REQUEST_TIMEOUT_MSG.into())),
                pcbcraft_clock::instant_now(),
            ));
        }
    }
}

/// A non-blocking [`HttpClient`] driven by the browser.
///
/// # Do not
/// - Hold the lock while calling the [`HttpDispatch`].
pub struct WebHttp {
    dispatch: Box<dyn HttpDispatch>,
    hosts: Vec<String>,
    servers: Mutex<Vec<String>>,
    offline: Arc<AtomicBool>,
    pending_limit: Duration,
    keep_failed: Duration,
    pending_served: AtomicU64,
    kept: Mutex<Vec<Kept>>,
}

impl WebHttp {
    /// A route that asks `dispatch` for requests to `hosts`.
    pub fn new(dispatch: Box<dyn HttpDispatch>, hosts: &[&str], offline: Arc<AtomicBool>) -> Self {
        Self::with_limits(dispatch, hosts, offline, REQUEST_LIMIT, KEEP_FAILED)
    }

    /// Like [`Self::new`] with custom wait and failure cache times. Tests use short limits.
    pub fn with_limits(
        dispatch: Box<dyn HttpDispatch>,
        hosts: &[&str],
        offline: Arc<AtomicBool>,
        pending_limit: Duration,
        keep_failed: Duration,
    ) -> Self {
        Self {
            dispatch,
            hosts: hosts.iter().map(|h| (*h).to_ascii_lowercase()).collect(),
            servers: Mutex::new(Vec::new()),
            offline,
            pending_limit,
            keep_failed,
            pending_served: AtomicU64::new(0),
            kept: Mutex::new(Vec::new()),
        }
    }

    /// Record the browser's reply to a request it was asked to start.
    pub fn answer(&self, request: &HttpRequest, reply: Result<HttpResponse, HttpError>) {
        if let Ok(mut kept) = self.kept.lock() {
            self.refresh_kept(&mut kept);
            if let Some(entry) = kept.iter_mut().find(|k| k.request == *request)
                && entry.reply.is_none()
            {
                entry.reply = Some((reply, pcbcraft_clock::instant_now()));
            }
        }
    }

    fn refresh_kept(&self, kept: &mut Vec<Kept>) {
        for entry in kept.iter_mut() {
            entry.settle_pending(self.pending_limit);
        }
        kept.retain(|k| !k.expired(self.pending_limit, self.keep_failed));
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

    fn check(&self, url: &str) -> Result<(), HttpError> {
        if self.under_server(url) {
            return Ok(());
        }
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

/// Contract: crates/platform/src/http.rs
impl HttpClient for WebHttp {
    fn permit(&self, base: &str) {
        if web_can_reach(base)
            && let Ok(mut held) = self.servers.lock()
            && !held.iter().any(|b| b == base)
        {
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
        self.check(&request.url)?;
        let start = {
            let mut kept = self
                .kept
                .lock()
                .map_err(|_| HttpError::Failed("The browser route is busy.".into()))?;
            self.refresh_kept(&mut kept);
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
                        started: pcbcraft_clock::instant_now(),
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
            .map(|mut kept| {
                self.refresh_kept(&mut kept);
                kept.iter().filter(|k| k.reply.is_none()).count()
            })
            .unwrap_or(0)
    }

    fn pending_served(&self) -> u64 {
        self.pending_served.load(Ordering::SeqCst)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http_client::get;

    /// A pending entry past the limit must survive `retain` until `settle_pending` runs.
    #[test]
    fn a_pending_entry_past_the_limit_is_not_dropped_as_expired() -> Result<(), String> {
        let limit = Duration::from_millis(200);
        let started = pcbcraft_clock::instant_now()
            .checked_sub(limit + Duration::from_millis(50))
            .ok_or_else(|| "the clock went backwards".to_string())?;
        let kept = Kept {
            request: get("https://api.digikey.com/x"),
            started,
            reply: None,
        };
        if kept.expired(limit, KEEP_FAILED) {
            return Err("retain must not drop a pending entry before settle_pending runs".into());
        }
        Ok(())
    }
}
