//! Coding agents the pane can start over the Agent Client Protocol (desktop only).
//!
//! Context: merges agents found on this computer with ones the user saved in
//! `pcbcraft_assistant::AgentPrefs`. Settings and the pane switcher list [`Entry`]
//! rows from [`entries`].
//! Rules: found agents keep their known id; custom ones keep a stable generated id.
//! Do not: start a login or session during discovery.

use pcbcraft_assistant::{
    AcpDetection, AcpFound, AgentPrefs, AssistantBackend, CustomAgent, Login, split_command,
};

/// One row in Settings and the pane switcher.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub argv: Vec<String>,
    pub version: Option<String>,
    pub login: Login,
    pub found: bool,
    pub install: Option<&'static str>,
}

impl Entry {
    pub fn detail(&self) -> String {
        if let Some(v) = &self.version {
            return v.clone();
        }
        self.argv.join(" ")
    }
}

fn from_found(f: &AcpFound) -> Entry {
    Entry {
        id: f.id.to_string(),
        name: f.name.to_string(),
        argv: f.argv.clone(),
        version: f.version.clone(),
        login: f.login,
        found: true,
        install: None,
    }
}

fn from_custom(c: &CustomAgent) -> Entry {
    Entry {
        id: c.id.clone(),
        name: if c.name.trim().is_empty() {
            c.id.clone()
        } else {
            c.name.clone()
        },
        argv: split_command(&c.command),
        version: None,
        login: Login::Unknown,
        found: false,
        install: None,
    }
}

/// Every agent in display order: found installed agents, then custom ones.
pub fn entries(detection: Option<&AcpDetection>, prefs: &AgentPrefs) -> Vec<Entry> {
    let mut out = Vec::new();
    if let Some(d) = detection {
        out.extend(d.found.iter().map(from_found));
    }
    out.extend(prefs.custom.iter().map(from_custom));
    out
}

/// Missing known agents worth showing an install line for.
pub fn missing_installs(
    detection: &AcpDetection,
) -> Vec<(&'static str, &'static str, &'static str)> {
    detection
        .missing
        .iter()
        .map(|m| (m.id, m.name, m.install))
        .collect()
}

/// Next stable id for a custom agent row (`agent-1`, `agent-2`, …).
pub fn next_custom_id(custom: &[CustomAgent]) -> String {
    let next = custom
        .iter()
        .filter_map(|a| a.id.strip_prefix("agent-"))
        .filter_map(|s| s.parse::<u32>().ok())
        .max()
        .unwrap_or(0)
        .saturating_add(1);
    format!("agent-{next}")
}

/// The agent the user picked, or the default from preferences.
pub fn current<'a>(
    detection: Option<&'a AcpDetection>,
    prefs: &'a AgentPrefs,
    session_pick: Option<&str>,
) -> Option<Entry> {
    let all = entries(detection, prefs);
    let pick = |id: &str| all.iter().find(|e| e.id == id).cloned();
    if let Some(id) = session_pick {
        return pick(id);
    }
    match &prefs.backend {
        AssistantBackend::Agent { id } if !id.is_empty() => pick(id),
        _ => all.first().cloned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pcbcraft_assistant::AcpFound;

    fn fake_detection() -> AcpDetection {
        AcpDetection {
            found: vec![AcpFound {
                id: "codex",
                name: "Codex",
                argv: vec!["codex-acp".into()],
                version: Some("1.0".into()),
                login: Login::Unknown,
            }],
            missing: Vec::new(),
            took_ms: 1,
        }
    }

    #[test]
    fn next_custom_id_reuses_no_slot_after_removal() {
        let custom = vec![CustomAgent {
            id: "agent-2".into(),
            name: "B".into(),
            command: "b".into(),
        }];
        assert_eq!(next_custom_id(&custom), "agent-3");
    }

    #[test]
    fn entries_list_found_then_custom() {
        let mut prefs = AgentPrefs::default();
        prefs.custom.push(CustomAgent {
            id: "mine".into(),
            name: "Mine".into(),
            command: "echo hi".into(),
        });
        let rows = entries(Some(&fake_detection()), &prefs);
        assert_eq!(rows.len(), 2);
        assert!(rows[0].found);
        assert!(!rows[1].found);
    }
}
