//! The repository tasks that need the app's own crates: the sample projects and two
//! data checks. `cargo xtask` runs this program for them.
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

use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// The repository root, two levels above this package.
fn root() -> Result<PathBuf, String> {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .map(Path::to_path_buf)
        .ok_or_else(|| "xtask-data has no repository above it".into())
}

fn run(task: Option<&str>) -> Result<(), String> {
    match task {
        Some("showcase") => showcase::run(&root()?),
        Some("compliance-lists") => compliance_lists::run(&root()?),
        Some("registry-check") => registry_check::run(&root()?, false),
        _ => Err("usage: xtask-data <showcase | compliance-lists | registry-check>".into()),
    }
}

fn main() -> ExitCode {
    match run(std::env::args().nth(1).as_deref()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}
