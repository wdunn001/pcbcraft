//! Isolated settings folders for headless stories and shot renders.
//!
//! # Dependencies
//! - crates/engine (user config, session)
//! - crates/mcp (shared session handle)
//!
//! # Do not
//! - Point at the designer's real configuration directory.

use pcbcraft_mcp::SharedSession;

/// A settings folder no other test can see: unique per process, tag and call.
///
/// Recents, library sources and saved conversations all live below the
/// folder a session carries, so a story that needs them gets its own and
/// nothing leaks between tests or into the real configuration folder.
pub(crate) fn private_config(
    tag: &str,
) -> Result<(pcbcraft_engine::user_config::UserConfig, std::path::PathBuf), String> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let folder = std::env::temp_dir().join(format!(
        "pcbcraft-config-{}-{}-{tag}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    Ok((
        pcbcraft_engine::user_config::UserConfig::in_folder(&folder),
        folder,
    ))
}

/// An empty session that keeps its settings in `config`.
pub(crate) fn session_with(config: &pcbcraft_engine::user_config::UserConfig) -> SharedSession {
    let mut session = pcbcraft_engine::Session::default();
    session.config = config.clone();
    pcbcraft_mcp::shared(session)
}
