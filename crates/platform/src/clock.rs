//! Seconds clock for pacing tests and in-memory stores.
pub use pcbcraft_clock::{Instant, SystemTime, instant_now, system_now, unix_nanos, unix_secs};

/// Whole-second clock injectable in tests and token buckets.
///
/// # Implementations
/// - crates/library/src/rate_limit.rs (`SystemClock`, `FixedClock`)
/// - crates/library/src/digikey.rs (`ClockProxy`)
/// - crates/library/src/element14.rs (`ClockProxy`)
/// - crates/library/src/jlcpcb.rs (`ClockProxy`)
/// - crates/library/src/lcsc.rs (`ClockProxy`)
/// - crates/library/src/mouser.rs (`ClockProxy`)
/// - crates/platform/src/memfs.rs (`FixedClock`, tests only)
///
/// # Do not
/// - Call `std::time` from shared crates; use re-exports in this module instead.
pub trait Clock: Send + Sync {
    /// The current time in whole seconds.
    fn now_secs(&self) -> u64;
}
