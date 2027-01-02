//! Whether the assistant may send anything at all.
//!
//! Context: the pane asks [`can_send`] before it starts a connection or sends a message, and
//! explains the answer in its own words (the catalog).
//! Rules: with the assistant switched off, with no connection, or with no way to send requests
//! (the browser build), no request leaves the app.
//! Do not: add a path that sends without asking this first.

/// Why nothing may be sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blocked {
    /// The assistant is switched off in Settings.
    Disabled,
    /// This build has no way to send requests (the browser build).
    NoHttp,
    /// No model connection or coding agent has been chosen yet.
    NoConnection,
}

impl std::fmt::Display for Blocked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Blocked::Disabled => "The assistant is switched off in Settings.",
            Blocked::NoHttp => "This build has no way to send requests to a model.",
            Blocked::NoConnection => "Add a model connection or coding agent in Settings to start.",
        })
    }
}

/// `Ok` when the assistant is on and a model connection or coding agent is ready to start.
///
/// A coding agent on desktop does not need [`host_has_http`].
pub fn can_send(
    enabled: bool,
    has_target: bool,
    host_has_http: bool,
    uses_agent: bool,
) -> Result<(), Blocked> {
    if !enabled {
        Err(Blocked::Disabled)
    } else if !uses_agent && !host_has_http {
        Err(Blocked::NoHttp)
    } else if !has_target {
        Err(Blocked::NoConnection)
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CountingHttp;

    #[test]
    fn no_request_leaves_the_app_until_a_connection_exists() {
        let http = CountingHttp::new(Ok(crate::backend::HttpResponse::ok(b"{}".to_vec())));
        let sender = http.http();
        for _ in 0..10 {
            // The pane only sends when the guard says so.
            if can_send(true, false, true, false).is_ok() {
                let _ = sender(&crate::HttpRequest {
                    method: "GET",
                    url: "http://localhost/".into(),
                    headers: vec![],
                    body: None,
                    timeout_s: 1,
                    stream_out: None,
                    cancel: None,
                });
            }
            assert_eq!(
                can_send(true, false, true, false),
                Err(Blocked::NoConnection)
            );
        }
        assert_eq!(http.calls(), 0);
        assert_eq!(can_send(false, true, true, false), Err(Blocked::Disabled));
        assert_eq!(can_send(true, true, false, false), Err(Blocked::NoHttp));
        assert!(can_send(true, true, true, false).is_ok());
        assert!(can_send(true, true, false, true).is_ok());
        // A build that cannot send says so even before a connection exists.
        assert_eq!(can_send(true, false, false, false), Err(Blocked::NoHttp));
    }
}
