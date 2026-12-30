//! Rebuild xtask when the English catalog, strings-check logic, or scan helpers change.
fn main() {
    println!("cargo:rerun-if-changed=../crates/text/strings/en.json");
    println!("cargo:rerun-if-changed=../crates/text/src/lib.rs");
    println!("cargo:rerun-if-changed=src/lib.rs");
}
