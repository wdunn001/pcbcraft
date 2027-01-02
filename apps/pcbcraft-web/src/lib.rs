//! Shared pieces of the browser entry point: online library transport and tests.
//!
//! # Rules
//! - Network tests replay fixtures from the library crate; nothing reaches a live host in CI.
//!
//! # Dependencies
//! - `crates/library/src/open_library.rs`
//! - `apps/pcbcraft-web/src/main.rs`
//!
//! # Do not
//! - Block the UI thread on the browser fetch API inside `Fetcher::get`.

pub mod fetch_outcome;
pub mod transport;

#[cfg(test)]
mod cloud_standalone;

#[cfg(test)]
mod fetch_outcome_tests {
    use super::fetch_outcome::pending_fetch_error;
    use pcbcraft_assistant::{HttpRequest, USER_CANCELLED};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    /// Contract: apps/pcbcraft-web/src/browser_keys.rs (`fetch`, Stop and `AbortController`)
    #[test]
    fn cancel_flag_aborts_pending_browser_fetch_with_user_cancelled() {
        let stop = Arc::new(AtomicBool::new(false));
        let request = HttpRequest {
            method: "GET",
            url: "https://example.test/v1".into(),
            headers: Vec::new(),
            body: None,
            timeout_s: 120,
            stream_out: None,
            cancel: Some(stop.clone()),
        };
        assert!(!request.user_cancelled(), "fetch should still be pending");
        stop.store(true, Ordering::Relaxed);
        assert!(request.user_cancelled(), "Stop should set the cancel flag");
        assert_eq!(
            pending_fetch_error(request.user_cancelled(), true, true),
            USER_CANCELLED,
            "abort while pending"
        );
        let generic = pending_fetch_error(false, false, true);
        assert_ne!(
            generic, USER_CANCELLED,
            "plain failure should not read as Stop: {generic}"
        );
    }
}
