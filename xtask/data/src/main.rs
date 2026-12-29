//! The binary that `cargo xtask` runs for showcase and data checks.
//!
//! # Dependencies
//! - xtask/data/src/lib.rs
use std::process::ExitCode;

fn main() -> ExitCode {
    let result = xtask_data::root()
        .and_then(|root| xtask_data::run(std::env::args().nth(1).as_deref(), &root));
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}
