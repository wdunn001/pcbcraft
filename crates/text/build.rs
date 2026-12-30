//! Rebuild when the English catalog changes so `include_str!` picks up edits.
fn main() {
    println!("cargo:rerun-if-changed=strings/en.json");
}
