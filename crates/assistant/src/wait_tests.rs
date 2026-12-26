//! The one wait helper of this crate's unit tests (docs/testing-standard.md).
use std::time::Duration;

/// Ask `ready` until it says yes, for at most ten seconds.
pub(crate) fn wait_until(what: &str, mut ready: impl FnMut() -> bool) -> Result<(), String> {
    for _ in 0..2000 {
        if ready() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    Err(format!("timed out waiting for {what}"))
}
