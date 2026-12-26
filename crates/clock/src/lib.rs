//! The one place the program reads the clock.
//!
//! WASM has no `std` clock: `SystemTime::now` and `Instant::now` panic there.
//! This crate re-exports `web-time`, which is `std` on desktop and the page clock in the browser.
//! Other crates call these helpers, never `std` directly.
//! `clippy.toml` bans bare `std::time::*::now`. Only the wrappers below may call them.
//! Use [`Instant`] and [`SystemTime`] from here for fields and arguments.
//!
//! # Dependencies
//! - `clippy.toml` (the ban)
//! - `xtask/src/main.rs` (layer 0, no workspace dependencies)
//!
//! # Do not
//! - Call `std::time::SystemTime::now` or `std::time::Instant::now` anywhere.
//! - Add a workspace dependency; this crate sits below every other.

#![allow(clippy::disallowed_methods)]

pub use web_time::{Instant, SystemTime};

/// The current monotonic time, safe in the browser.
///
/// # Rules
/// - Use for timeouts, frame timing and elapsed-time measures only.
///
/// # Do not
/// - Convert to a calendar date; use [`unix_secs`] for that.
pub fn instant_now() -> Instant {
    Instant::now()
}

/// The current wall-clock time, safe in the browser.
///
/// # Do not
/// - Call `SystemTime::now` directly; the lint rejects it.
pub fn system_now() -> SystemTime {
    SystemTime::now()
}

/// Whole seconds since 1970-01-01 UTC; 0 if the clock reads before 1970.
///
/// # Rules
/// - Never panics; a clock set before the epoch gives 0.
pub fn unix_secs() -> u64 {
    system_now()
        .duration_since(web_time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0)
}

/// Nanoseconds since 1970-01-01 UTC; 0 if the clock reads before 1970.
pub fn unix_nanos() -> u128 {
    system_now()
        .duration_since(web_time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    /// The clock reads a date after this code was written and never goes backwards.
    #[test]
    fn the_clock_reads_a_current_time_and_advances() {
        assert!(super::unix_secs() > 1_780_000_000);
        let first = super::instant_now();
        let second = super::instant_now();
        assert!(second >= first);
    }
}
