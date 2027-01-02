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

use std::path::Path;
use std::time::Duration;

/// Names the file [`time_limit`] appends to. `cargo xtask` sets it for a test run.
pub const SLOW_LOG: &str = "PCB_SLOW_LOG";

/// Notes that a test step took longer than its wall-clock limit. It never fails the test.
///
/// A slow machine must not fail good code, so the overrun is written to the file
/// [`SLOW_LOG`] names, or to standard error without one. `cargo xtask` prints the
/// file as warnings, and `cargo xtask time-limits` fails on it in a job that does
/// not block a merge.
///
/// # Rules
/// - Only for how long something took. Whether it did the right thing stays an assertion.
///
/// # Dependencies
/// - xtask/src/time_limits.rs
pub fn time_limit(what: &str, took: Duration, limit: Duration) {
    let log = std::env::var_os(SLOW_LOG);
    note_overrun(log.as_deref().map(Path::new), what, took, limit);
}

/// [`time_limit`] with the log file given.
fn note_overrun(log: Option<&Path>, what: &str, took: Duration, limit: Duration) {
    use std::io::Write as _;
    if took <= limit {
        return;
    }
    // The test harness names each test's thread after the test.
    let thread = std::thread::current();
    let test = thread.name().unwrap_or("unnamed");
    let line = format!("{test}: {what} took {took:.0?}, limit {limit:?}\n");
    let written = log.is_some_and(|path| {
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            // One write, so lines of tests running side by side do not mix.
            .and_then(|mut file| file.write_all(line.as_bytes()))
            .is_ok()
    });
    if !written {
        eprint!("slow: {line}");
    }
}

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
    use std::time::Duration;

    /// Only a step over its limit is written down, one line each.
    #[test]
    fn a_step_over_its_time_limit_is_logged() -> Result<(), String> {
        let log = std::env::temp_dir().join(format!("pcbcraft-slow-{}", super::unix_nanos()));
        let limit = Duration::from_secs(1);
        super::note_overrun(Some(&log), "quick step", limit, limit);
        assert!(!log.exists(), "a step inside its limit writes nothing");
        super::note_overrun(Some(&log), "first", Duration::from_secs(2), limit);
        super::note_overrun(Some(&log), "second", Duration::from_secs(3), limit);
        let text = std::fs::read_to_string(&log).map_err(|e| e.to_string())?;
        std::fs::remove_file(&log).map_err(|e| e.to_string())?;
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2, "{text}");
        assert!(
            lines[0].contains("a_step_over_its_time_limit_is_logged: first took 2s, limit 1s"),
            "{text}"
        );
        assert!(lines[1].contains("second took 3s"), "{text}");
        Ok(())
    }
    /// The clock reads a date after this code was written and never goes backwards.
    #[test]
    fn the_clock_reads_a_current_time_and_advances() {
        assert!(super::unix_secs() > 1_780_000_000);
        let first = super::instant_now();
        let second = super::instant_now();
        assert!(second >= first);
    }
}
