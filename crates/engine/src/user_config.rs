//! Where this computer keeps the app's own settings files.
//! # Rules
//! - Recents, sources and conversations are host knowledge. Each Session has one UserConfig.
//! - A detached config has no folder. Reads find nothing. Writes are refused or skipped.
//! - Only the application entry points call UserConfig::from_environment and
//!   ClientHomes::from_environment.
//! # Dependencies
//! - crates/engine/src/recents.rs
//! - crates/engine/src/library.rs
//! - crates/engine/src/compliance_lists.rs
//! - crates/engine/src/profiles.rs
//! - crates/engine/src/recovery.rs
//! - crates/assistant/src/store.rs
//! - crates/mcp/src/agent_setup.rs
//! # Do not
//! - Read `XDG_CONFIG_HOME`, `APPDATA` or `HOME` anywhere else.
//! - Keep a process-wide override; pass the config instead.
use std::path::{Path, PathBuf};

/// Where other programs on this computer keep their settings, and how this one was started.
///
/// Why: setting up AI assistants writes to their files. A test names a fixture folder for each.
///
/// # Rules
/// - `Default` names nothing, so nothing is found and nothing is written.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClientHomes {
    /// The user's home folder.
    pub home: Option<PathBuf>,
    /// `APPDATA` on Windows.
    pub appdata: Option<PathBuf>,
    /// `LOCALAPPDATA` on Windows.
    pub local_appdata: Option<PathBuf>,
    /// `XDG_CONFIG_HOME`, when it is set.
    pub xdg_config: Option<PathBuf>,
    /// `CODEX_HOME`, when it is set.
    pub codex_home: Option<PathBuf>,
    /// `ATOMCODE_HOME`, when it is set.
    pub atomcode_home: Option<PathBuf>,
    /// Where a running AppImage is mounted.
    pub appdir: Option<PathBuf>,
    /// Where the user's own commands go, `~/.local/bin` for most.
    pub bin: Option<PathBuf>,
    /// Whether this runs in a Flatpak's sandbox.
    pub flatpak: bool,
}

impl ClientHomes {
    /// The folders the environment names.
    ///
    /// # Do not
    /// - Call this from a test or a library; only a binary's `main` does.
    pub fn from_environment() -> Self {
        let folder = |key: &str| {
            std::env::var_os(key)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        };
        let home = folder("HOME").or_else(|| folder("USERPROFILE"));
        Self {
            appdata: folder("APPDATA"),
            local_appdata: folder("LOCALAPPDATA"),
            xdg_config: folder("XDG_CONFIG_HOME"),
            codex_home: folder("CODEX_HOME"),
            atomcode_home: folder("ATOMCODE_HOME"),
            appdir: folder("APPDIR"),
            bin: folder("XDG_BIN_HOME")
                .or_else(|| home.as_ref().map(|h| h.join(".local").join("bin"))),
            flatpak: folder("FLATPAK_ID").is_some(),
            home,
        }
    }

    /// `$XDG_CONFIG_HOME`, else `~/.config`.
    pub fn config_home(&self) -> Option<PathBuf> {
        self.xdg_config.clone().or_else(|| self.in_home(".config"))
    }

    /// `name` below the home folder.
    pub fn in_home(&self, name: &str) -> Option<PathBuf> {
        self.home.as_ref().map(|h| h.join(name))
    }
}

/// The folder that holds the app's settings files, or none.
///
/// # Rules
/// - `Default` is detached (no folder).
/// - The folder is the `pcbcraft` directory itself; file names are joined below it.
///
/// # Do not
/// - Create the folder before something is written.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UserConfig {
    folder: Option<PathBuf>,
}

impl UserConfig {
    /// A config with no folder: nothing is remembered and nothing is written.
    pub fn detached() -> Self {
        Self::default()
    }

    /// A config rooted at `folder`, such as a test's own temporary directory.
    pub fn in_folder(folder: impl Into<PathBuf>) -> Self {
        Self {
            folder: Some(folder.into()),
        }
    }

    /// The per-user `pcbcraft` folder from `XDG_CONFIG_HOME`, `APPDATA` or
    /// `HOME/.config`, or a detached config when none is set.
    ///
    /// # Do not
    /// - Call this from a test or a library; only a binary's `main` does.
    pub fn from_environment() -> Self {
        let directory = |key: &str| {
            std::env::var(key)
                .ok()
                .map(|value| value.trim().to_owned())
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
        };
        directory("XDG_CONFIG_HOME")
            .or_else(|| directory("APPDATA"))
            .or_else(|| directory("HOME").map(|home| home.join(".config")))
            .map_or_else(Self::detached, |base| {
                Self::in_folder(base.join("pcbcraft"))
            })
    }

    /// The folder, when there is one.
    pub fn folder(&self) -> Option<&Path> {
        self.folder.as_deref()
    }

    /// `name` below the folder, or the plain refusal a caller can show.
    pub fn file(&self, name: &str) -> Result<PathBuf, String> {
        self.folder
            .as_ref()
            .map(|folder| folder.join(name))
            .ok_or_else(|| "no user configuration folder was found".into())
    }

    /// A subdirectory below the settings folder, such as `recovery` or
    /// `compliance-lists`.
    pub fn subfolder(&self, name: &str) -> Result<PathBuf, String> {
        self.folder
            .as_ref()
            .map(|folder| folder.join(name))
            .ok_or_else(|| "no user configuration folder was found".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_detached_config_has_no_files_and_a_folder_config_joins_names() {
        assert!(UserConfig::default().file("x.json").is_err());
        let config = UserConfig::in_folder("/somewhere/pcbcraft");
        assert_eq!(
            config.file("x.json"),
            Ok(PathBuf::from("/somewhere/pcbcraft/x.json"))
        );
        assert_eq!(
            config.subfolder("recovery"),
            Ok(PathBuf::from("/somewhere/pcbcraft/recovery"))
        );
    }
}
