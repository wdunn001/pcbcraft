//! Shot catalog parsing for `docs/shots/catalog.toml`.
//!
//! # Rules
//! - One `[[shot]]` table per image; every field the issue lists is accepted here.
//! - Steps are tables; exactly one action key names each step.
//!
//! # Dependencies
//! - docs/shots/catalog.toml
//!
//! # Do not
//! - Execute steps here; the runner owns that.

use serde::Deserialize;
use std::collections::BTreeMap;

/// One scripted screen capture.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Shot {
    /// Unique name; the PNG file stem and the id guide pages cite.
    pub id: String,
    /// Batch the shot belongs to; the runner skips `guide`.
    pub group: String,
    /// Project file to open, relative to the repository root, or `sample`.
    #[serde(default)]
    pub project: Option<String>,
    /// Open the built-in sample design.
    #[serde(default)]
    pub sample: bool,
    /// Tab the app starts on.
    pub tab: String,
    /// `light` for the light theme; any other value is dark.
    #[serde(default = "default_theme")]
    pub theme: String,
    /// Pixels per point.
    #[serde(default = "default_scale")]
    pub scale: f32,
    /// Interface language; parsed but not applied yet.
    #[serde(default = "default_lang")]
    pub lang: String,
    /// Window width and height in points.
    pub size: [f32; 2],
    /// Actions run in order before the render.
    #[serde(default)]
    pub steps: Vec<BTreeMap<String, toml::Value>>,
    /// Region to cut out, four numbers; parsed but not applied yet.
    #[serde(default)]
    pub crop: Option<[f32; 4]>,
    /// Text key of the control to ring; parsed but not applied yet.
    #[serde(default)]
    pub ring: Option<String>,
    /// The shot must be cited by a guide page unless `orphan` is set.
    #[serde(default)]
    pub guide: bool,
    /// Text key of the alternative text written to `shots.json`.
    pub alt_key: String,
    /// Allow a `guide` shot that no page cites.
    #[serde(default)]
    pub orphan: bool,
    /// Id of a related shot; parsed but not applied yet.
    #[serde(default)]
    pub after: Option<String>,
    /// Capture-only: part reference to select (`--select`).
    #[serde(default)]
    pub select: Option<String>,
    /// Capture-only: staged dialog scene (`--show`).
    #[serde(default)]
    pub show: Option<String>,
    /// Capture-only: drawing target (`--target`).
    #[serde(default)]
    pub target: Option<String>,
    /// Capture-only: open the canvas context menu on the selection.
    #[serde(default)]
    pub context_menu: bool,
    /// Capture-only: right-click menu tag (`--menu`).
    #[serde(default)]
    pub menu: Option<String>,
    /// Capture-only: initial 3D view angle (`--view3d`).
    #[serde(default)]
    pub view3d: Option<String>,
}

fn default_theme() -> String {
    "dark".into()
}

fn default_scale() -> f32 {
    1.0
}

fn default_lang() -> String {
    "en".into()
}

/// Parsed catalog file.
#[derive(Clone, Debug, Deserialize)]
struct CatalogFile {
    shot: Vec<Shot>,
}

/// Read every `[[shot]]` entry from TOML text.
pub fn parse_catalog(text: &str) -> Result<Vec<Shot>, String> {
    let file: CatalogFile = toml::from_str(text).map_err(|e| e.to_string())?;
    if file.shot.is_empty() {
        return Err("catalog has no [[shot]] entries".into());
    }
    let mut seen = std::collections::BTreeSet::new();
    for shot in &file.shot {
        if shot.id.trim().is_empty() {
            return Err("shot id is empty".into());
        }
        if !seen.insert(shot.id.clone()) {
            return Err(format!("duplicate shot id `{}`", shot.id));
        }
        if shot.size[0] <= 0.0 || shot.size[1] <= 0.0 {
            return Err(format!("{}: size must be positive", shot.id));
        }
        if shot.scale <= 0.0 {
            return Err(format!("{}: scale must be positive", shot.id));
        }
    }
    Ok(file.shot)
}
