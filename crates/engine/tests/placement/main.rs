//! Acceptance tests for automatic part placement (issues 1121 and 1122).
//!
//! Tests for slices still in flight stay `#[ignore = "built in slice-<issue>-<letter>"]`
//! until that slice lands; polish tests run today. Numbers come from the text
//! fixtures in `tests/fixtures/placement/`, each cross-checked by hand or by an
//! independent script as described in the pull request that added them.
//!
//! Run them with `cargo test -p pcbcraft-engine --test placement`.
mod fixture;
mod global;
mod polish;
