//! Custom coding agents and which assistant backend is active (desktop only).
//!
//! Context: API model connections live in the main preferences file. ACP agent commands
//! and the active backend choice live here so the shared preferences struct stays unchanged.
//! Rules: only custom commands are stored; detected agents are found at runtime. Keys never
//! appear in this file.
//! Do not: store credentials or transcripts here.

use pcbcraft_engine::user_config::UserConfig;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// One agent the user added by command line.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CustomAgent {
    /// Stable id referenced by [`AssistantBackend::Agent`].
    pub id: String,
    /// The name shown in Settings.
    pub name: String,
    /// The program and arguments that start the agent.
    pub command: String,
}

/// Whether the pane uses a model connection or a coding agent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AssistantBackend {
    /// A saved model endpoint from the main preferences file.
    Connection {
        /// The [`Connection`](crate::Connection) id from preferences.
        id: String,
    },
    /// A detected or custom coding agent (see [`AgentPrefs::custom`]).
    Agent {
        /// Agent id from detection or a [`CustomAgent`].
        id: String,
    },
}

impl Default for AssistantBackend {
    fn default() -> Self {
        AssistantBackend::Connection { id: String::new() }
    }
}

/// Saved agent settings.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AgentPrefs {
    /// User-defined agents stored beside detection results.
    #[serde(default)]
    pub custom: Vec<CustomAgent>,
    /// Which backend the assistant pane should open.
    #[serde(default)]
    pub backend: AssistantBackend,
    /// The model last chosen for each agent, by agent id.
    #[serde(default)]
    pub models: std::collections::BTreeMap<String, String>,
}

fn agents_file(config: &UserConfig) -> Option<PathBuf> {
    Some(config.folder()?.join("assistant").join("agents.json"))
}

/// Read agent settings; missing or damaged files become the default.
pub fn load(config: &UserConfig) -> AgentPrefs {
    let Some(path) = agents_file(config) else {
        return AgentPrefs::default();
    };
    let Ok(text) = std::fs::read_to_string(&path) else {
        return AgentPrefs::default();
    };
    serde_json::from_str(&text).unwrap_or_default()
}

/// Write agent settings atomically.
pub fn save(config: &UserConfig, prefs: &AgentPrefs) -> Result<(), String> {
    let path = agents_file(config).ok_or("no configuration folder")?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let temp = path.with_extension("tmp");
    let text = serde_json::to_string_pretty(prefs).map_err(|e| e.to_string())?;
    std::fs::write(&temp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&temp, &path).map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use pcbcraft_engine::user_config::UserConfig;

    #[test]
    fn round_trip_custom_agents_and_backend() -> Result<(), String> {
        let dir = std::env::temp_dir().join(format!("pcbcraft-agent-prefs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let config = UserConfig::in_folder(dir.clone());
        let prefs = AgentPrefs {
            custom: vec![CustomAgent {
                id: "custom-1".into(),
                name: "Test".into(),
                command: "/bin/echo".into(),
            }],
            backend: AssistantBackend::Agent {
                id: "custom-1".into(),
            },
            models: [("custom-1".to_string(), "fast".to_string())].into(),
        };
        save(&config, &prefs)?;
        let again = load(&config);
        assert_eq!(again, prefs);
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }
}
