//! What the browser build cannot do, and how it says so.
//!
//! The wasm build has no disk to open from or save to. The design lives in memory and a
//! copy of it is written to page storage (`store_recovery` in `browser_recovery.rs`), which the web
//! entry point reads back after a reload. Instead of failing inside the engine, the
//! some export commands are stopped here and the status strip says they cannot be used yet.
//! Open and Save are not refused: they go through the project host (`webfs.rs`).
//!
//! Local rules: the wording lives in the text catalog (`web.*` keys in
//! `../../text/strings/en.json`). The flag is `App::browser`, true on wasm32
//! builds and settable in tests.

/// True for the engine tool names that read or write files on disk.
///
/// # Rules
/// - Only names that touch the disk belong here; edits stay available.
/// - Open and Save are not listed: the browser reaches them through the project host
///   (`webfs.rs`), never through a path.
///
/// # Dependencies
/// - `crates/mcp/src/lib.rs` tool names (`export`)
///
/// # Do not
/// - Add a tool that only changes the in-memory design.
pub(crate) fn needs_desktop(tool: &str) -> bool {
    matches!(
        tool,
        "export" | "schematic.export_design_block" | "schematic.import_design_block"
    )
}

/// The status line shown when a disk action is refused in the browser.
pub(crate) fn refusal() -> String {
    pcbcraft_text::Catalog::english().get("web.needs_desktop")
}

/// The status line shown when the browser build starts.
pub(crate) fn start_message() -> String {
    pcbcraft_text::Catalog::english().get("web.limits")
}

mod datasheet_browser_store;
pub(crate) use datasheet_browser_store::{
    browser_cache_message, clear_datasheet_cache, load_by_url, remove_by_url,
    restore_datasheet_cache, snapshot_datasheet_cache, store_pdf, url_cache_entry_present,
    yield_storage_for_recovery,
};
#[cfg(test)]
pub(crate) use datasheet_browser_store::{
    clear_test_page_store, load_by_digest, test_datasheet_cache_blob_keys,
    test_datasheet_cache_keys, use_test_page_store,
};
