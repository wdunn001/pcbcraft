//! The repository tasks that need the app's own crates: the sample projects and two
//! data checks. `cargo xtask` runs this crate's binary for them.
//!
//! # Rules
//! - A task that only reads text belongs in `xtask`, which must stay quick to build.
//!
//! # Dependencies
//! - xtask/src/main.rs
//! - xtask/data/src/showcase/mod.rs
//! - xtask/data/src/compliance_lists.rs
//! - xtask/data/src/registry_check.rs
mod compliance_lists;
mod registry_check;
mod showcase;

pub use showcase::layout;

use std::path::{Path, PathBuf};

/// The repository root, two levels above this package.
pub fn root() -> Result<PathBuf, String> {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .map(Path::to_path_buf)
        .ok_or_else(|| "xtask-data has no repository above it".into())
}

/// Runs one named task against `root`.
pub fn run(task: Option<&str>, root: &Path) -> Result<(), String> {
    match task {
        Some("showcase") => showcase::run(root),
        Some("compliance-lists") => compliance_lists::run(root),
        Some("registry-check") => registry_check::run(root, false),
        _ => Err("usage: xtask-data <showcase | compliance-lists | registry-check>".into()),
    }
}
