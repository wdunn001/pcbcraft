//! Staleness gates for shot ids, guide cites and catalog keys.
//!
//! # Rules
//! - A shot with `guide = true` must appear on at least one guide page.
//! - A shot without `orphan = true` must be cited when `guide` is set.
//! - Every `alt_key` and step text key must exist in the English catalog.
//!
//! # Dependencies
//! - crates/text/strings/en.json
//! - docs/guide/en/
//!
//! # Do not
//! - Render images here.

use super::catalog::Shot;
use std::collections::{BTreeMap, BTreeSet};

/// Keys referenced by steps (`tap_key`, `type_key`, `scroll_to_key`, `hover_key`).
pub fn step_keys(step: &BTreeMap<String, toml::Value>) -> Vec<String> {
    let mut keys = Vec::new();
    for name in [
        "tap_key",
        "type_key",
        "scroll_to_key",
        "hover_key",
        "open_dialog",
    ] {
        if let Some(toml::Value::String(key)) = step.get(name) {
            keys.push(key.clone());
        }
    }
    keys
}

/// Every catalog key a shot needs at parse or run time.
pub fn keys_for_shot(shot: &Shot) -> Vec<String> {
    let mut keys = vec![shot.alt_key.clone()];
    if let Some(ring) = &shot.ring {
        keys.push(ring.clone());
    }
    for step in &shot.steps {
        keys.extend(step_keys(step));
    }
    keys
}

/// Fails when any key is missing from the English catalog.
pub fn missing_en_keys(shot: &Shot, catalog_keys: &BTreeSet<String>) -> Vec<String> {
    keys_for_shot(shot)
        .into_iter()
        .filter(|k| !catalog_keys.contains(k))
        .collect()
}

/// Collects `![](shot:id)` ids from guide bodies.
pub fn guide_shot_cites(body: &str) -> BTreeSet<String> {
    let mut ids = BTreeSet::new();
    let mut rest = body;
    while let Some(at) = rest.find("shot:") {
        let after = &rest[at + 5..];
        let end = after
            .find(|c: char| c.is_whitespace() || c == ')' || c == '}')
            .unwrap_or(after.len());
        let id = after[..end].trim();
        if !id.is_empty() {
            ids.insert(id.to_string());
        }
        rest = &after[end..];
    }
    ids
}

/// Fails when a guide page cites a shot id that is not in the catalog.
pub fn unknown_guide_cites(
    cites: &BTreeSet<String>,
    catalog_ids: &BTreeSet<String>,
) -> Vec<String> {
    cites
        .iter()
        .filter(|id| !catalog_ids.contains(*id))
        .cloned()
        .collect()
}

/// Fails when a non-orphan shot is never cited and `guide` is true.
pub fn unused_shots<'a>(shots: &'a [Shot], cited: &BTreeSet<String>) -> Vec<&'a str> {
    shots
        .iter()
        .filter(|s| s.guide && !s.orphan && !cited.contains(&s.id))
        .map(|s| s.id.as_str())
        .collect()
}
