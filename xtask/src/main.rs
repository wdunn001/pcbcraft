//! The `cargo xtask` binary entry point.
//!
//! # Dependencies
//! - xtask/src/lib.rs
fn main() {
    if let Err(e) = xtask::run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
