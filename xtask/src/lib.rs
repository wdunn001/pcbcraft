//! Library crate root for the `xtask` package.
//!
//! CI filters tests with `package(xtask)`; cargo-nextest builds each selected package with
//! `--lib` and `--bins`. The dispatcher and unit tests stay in `main.rs`.
//!
//! # Dependencies
//! - xtask/src/main.rs
//!
//! # Do not
//! - Grow this file into a second dispatcher without a deliberate refactor.
