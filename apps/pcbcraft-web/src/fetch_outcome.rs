//! Outcome text when a browser assistant fetch fails before a full reply.
//!
//! # Rules
//! - Stop sets the cancel flag; an abort from the browser reports the user cancelled error.
//!
//! # Dependencies
//! - crates/assistant/src/provider.rs (`USER_CANCELLED`)
//!
//! # Do not
//! - Log a header or echo a key in an error line.
use pcbcraft_assistant::USER_CANCELLED;

/// Error text after `fetch` fails before the reply body is read.
pub fn pending_fetch_error(
    user_cancelled: bool,
    signal_aborted: bool,
    navigator_online: bool,
) -> String {
    if user_cancelled || signal_aborted {
        USER_CANCELLED.into()
    } else if navigator_online {
        "The model server did not answer. It may refuse requests from web pages, or the address is wrong.".into()
    } else {
        "The browser has no connection.".into()
    }
}
