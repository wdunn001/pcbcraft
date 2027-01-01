//! Host bridge for opening uploads and triggering downloads without std::fs in the UI crate.
use pcbcraft_io::OpenKind;
use std::sync::MutexGuard;

/// Browser, desktop or test provider for byte-oriented project I/O.
///
/// Default `save_zip` delegates to `save_download` after zipping. Native builds
/// use path dialogs instead of byte pickers (`takes_bytes` is false).
///
/// The UI asks the provider and never touches the file system itself. A provider
/// that moves bytes (`takes_bytes` is true) picks files to open, downloads one
/// file under a suggested name, or downloads several named files as one zip. The
/// native provider moves no bytes: it answers false and the desktop keeps its
/// path-based dialogs.
///
/// # Implementations
/// - crates/mcp/src/project_host.rs
/// - apps/pcbcraft-web/src/wasm_host.rs
/// - crates/ui-egui/src/e2e/browser_limits.rs
/// - crates/ui-egui/src/e2e/webfs.rs
/// - crates/ui-egui/src/e2e/import_dialog.rs
/// - crates/ui-egui/src/e2e/datasheet_browser.rs
pub trait ProjectHost {
    /// True when this provider opens and saves through bytes (picker, download).
    fn takes_bytes(&self) -> bool {
        false
    }
    /// Ask the user to pick a file; the bytes arrive later through `pick_open`.
    fn request_open(&mut self) {}
    /// As `request_open`, offering only the named endings, such as `.svg,.dxf`.
    fn request_open_types(&mut self, _accept: &str) {
        self.request_open();
    }
    /// Return the next user-picked file, if one is ready.
    fn pick_open(&mut self) -> Option<(String, Vec<u8>)>;
    /// True once when the user closed the file picker without choosing a file.
    fn take_open_cancelled(&mut self) -> bool {
        false
    }
    /// Download one file in the browser, or write through native paths when unset.
    fn save_download(&mut self, filename: &str, bytes: &[u8]) -> Result<(), String>;
    /// Download several named files as one zip archive.
    fn save_zip(&mut self, filename: &str, entries: &[(String, Vec<u8>)]) -> Result<(), String> {
        let zip = pcbcraft_io::zip_named(entries)?;
        self.save_download(filename, &zip)
    }
    /// Name to show for the open file, when the provider knows one.
    fn display_name(&self) -> Option<String> {
        None
    }
}

/// Desktop provider: moves no bytes, so filesystem and MCP paths stay in the existing dialogs.
pub struct NativeHost;

/// Contract: crates/mcp/src/project_host.rs
impl ProjectHost for NativeHost {
    fn pick_open(&mut self) -> Option<(String, Vec<u8>)> {
        None
    }
    fn save_download(&mut self, _filename: &str, _bytes: &[u8]) -> Result<(), String> {
        Err("native builds save through file paths".into())
    }
}

/// In-memory host for unit tests and headless round-trip checks.
pub struct MemHost {
    /// Files that `pick_open` hands out, as name and bytes.
    pub open_queue: Vec<(String, Vec<u8>)>,
    /// Files that were saved, as name and bytes.
    pub downloads: Vec<(String, Vec<u8>)>,
}

impl MemHost {
    /// An empty host.
    pub fn new() -> Self {
        Self {
            open_queue: Vec::new(),
            downloads: Vec::new(),
        }
    }
}

impl Default for MemHost {
    fn default() -> Self {
        Self::new()
    }
}

fn lock_session<'a>(
    session: &'a crate::SharedSession,
) -> Result<MutexGuard<'a, pcbcraft_engine::Session>, String> {
    session
        .lock()
        .map_err(|_| "session unavailable after internal failure".to_string())
}

/// Apply an opened document to the shared session when it is a full project replacement.
pub fn replace_session_from_open(
    session: &crate::SharedSession,
    kind: OpenKind,
) -> Result<(), String> {
    match kind {
        OpenKind::Project(project) => {
            let mut current = lock_session(session)?;
            current
                .open_project(*project)
                .map(|_| ())
                .map_err(|e| e.to_string())
        }
        _ => Err("only a full project file can replace the session here".into()),
    }
}

/// Contract: crates/mcp/src/project_host.rs
impl ProjectHost for MemHost {
    fn takes_bytes(&self) -> bool {
        true
    }
    fn pick_open(&mut self) -> Option<(String, Vec<u8>)> {
        if self.open_queue.is_empty() {
            None
        } else {
            Some(self.open_queue.remove(0))
        }
    }
    fn save_download(&mut self, filename: &str, bytes: &[u8]) -> Result<(), String> {
        self.downloads.push((filename.to_string(), bytes.to_vec()));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pcbcraft_doc::Project;
    use pcbcraft_io::{open_document, save_bytes};

    #[test]
    fn project_host_memory_open_edit_save_reopen_equal() -> Result<(), String> {
        let session = crate::shared(pcbcraft_engine::Session::default());
        let mut host = MemHost::new();
        let seed = Project {
            name: "Host round trip".into(),
            ..Project::default()
        };
        let seed_bytes = save_bytes(&seed)?;
        host.open_queue
            .push(("roundtrip.pcbcraft".into(), seed_bytes));

        let (hint, bytes) = host.pick_open().ok_or("expected a queued open file")?;
        let kind = open_document(&bytes, &hint)?;
        replace_session_from_open(&session, kind)?;

        {
            let mut current = lock_session(&session)?;
            let mut edited = current.project.clone();
            edited.name = "Host round trip edited".into();
            current.replace(edited).map_err(|e| e.to_string())?;
        }

        let saved = {
            let current = lock_session(&session)?;
            save_bytes(&current.project)?
        };
        host.save_download("roundtrip.pcbcraft", &saved)?;

        let (_, reopened_bytes) = host.downloads.last().ok_or("download was not recorded")?;
        let reopened = open_document(reopened_bytes, "roundtrip.pcbcraft")?;
        match reopened {
            OpenKind::Project(project) => {
                let current = lock_session(&session)?;
                assert_eq!(*project, current.project);
            }
            _ => return Err("reopened file was not a project".into()),
        }
        Ok(())
    }
}
