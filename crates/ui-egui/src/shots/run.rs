//! Batch shot export for `cargo xtask screenshots` and the CLI entry point.
//!
//! # Rules
//! - Reads `docs/shots/catalog.toml`, writes PNGs, `shots.json`, and `docs/shots/hashes.toml`.
//! - Validates guide cites and catalog keys before rendering.
//!
//! # Dependencies
//! - docs/shots/catalog.toml
//! - crates/text/strings/en.json
//! - docs/guide/en/
//!
//! # Do not
//! - Commit PNG masters; callers upload them as artifacts.

use super::catalog::{Shot, parse_catalog};
use super::gates::{guide_shot_cites, missing_en_keys, unknown_guide_cites, unused_shots};
use super::hashes::{WriteDecision, load, render_hashes, write_png};
use super::runner;
use serde_json::json;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Read the committed catalog and check it against the guide and the English strings.
pub(super) fn load_catalog(repo: &Path) -> Result<Vec<Shot>, String> {
    let catalog_path = repo.join("docs/shots/catalog.toml");
    let catalog_text = std::fs::read_to_string(&catalog_path)
        .map_err(|e| format!("{}: {e}", catalog_path.display()))?;
    let shots = parse_catalog(&catalog_text)?;
    let en_keys = english_catalog_keys(repo)?;
    validate_all(&shots, &en_keys, repo)?;
    Ok(shots)
}

/// Run every shot in the catalog and write outputs under `out`.
pub fn run_catalog(repo: &Path, out: &Path) -> Result<(), String> {
    let shots = load_catalog(repo)?;
    let mut hashes = load(&repo.join("docs/shots/hashes.toml"))?;
    std::fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let mut manifest = Vec::new();
    let mut warnings = Vec::new();
    for shot in &shots {
        if shot.group == "guide" {
            continue;
        }
        println!(
            "shot {}: {} by {} at {} scale",
            shot.id, shot.size[0], shot.size[1], shot.scale
        );
        let (image, renderer) = runner::run_shot(shot, repo)?;
        let png = out.join(format!("{}.png", shot.id));
        let prior = hashes.get(&shot.id).cloned();
        match write_png(
            &shot.id,
            &png,
            &image,
            &renderer,
            &mut hashes,
            prior.as_ref(),
        )? {
            WriteDecision::Unchanged => println!("shot {}: unchanged", shot.id),
            WriteDecision::Wrote(path) => println!("shot {}: wrote {}", shot.id, path.display()),
            WriteDecision::SkippedCompare { warning, .. } => {
                warnings.push(warning);
                println!("shot {}: wrote with new renderer", shot.id);
            }
        }
        let alt = pcbcraft_text::lookup(&shot.alt_key, &[]);
        manifest.push(json!({
            "id": shot.id,
            "width": image.width(),
            "height": image.height(),
            "theme": shot.theme,
            "scale": shot.scale,
            "alt": alt,
        }));
    }
    for warning in warnings {
        eprintln!("warning: {warning}");
    }
    let shots_json = out.join("shots.json");
    std::fs::write(
        &shots_json,
        serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?,
    )
    .map_err(|e| format!("{}: {e}", shots_json.display()))?;
    let hash_text = render_hashes(&hashes);
    let hash_path = repo.join("docs/shots/hashes.toml");
    std::fs::write(&hash_path, hash_text).map_err(|e| format!("{}: {e}", hash_path.display()))?;
    Ok(())
}

fn english_catalog_keys(repo: &Path) -> Result<BTreeSet<String>, String> {
    let path = repo.join("crates/text/strings/en.json");
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let (pairs, errors) = pcbcraft_text::parse_json(&text);
    if !errors.is_empty() {
        return Err(errors
            .iter()
            .map(|e| format!("en.json {e}"))
            .collect::<Vec<_>>()
            .join("\n"));
    }
    Ok(pairs.into_iter().map(|(k, _)| k).collect())
}

fn validate_all(shots: &[Shot], en_keys: &BTreeSet<String>, repo: &Path) -> Result<(), String> {
    let catalog_ids: BTreeSet<String> = shots.iter().map(|s| s.id.clone()).collect();
    let mut cited = BTreeSet::new();
    collect_guide_cites(&repo.join("docs/guide/en"), &mut cited)?;
    let mut errors = Vec::new();
    for shot in shots {
        for key in missing_en_keys(shot, en_keys) {
            errors.push(format!("{}: missing catalog key `{key}`", shot.id));
        }
    }
    errors.extend(
        unused_shots(shots, &cited)
            .into_iter()
            .map(|id| format!("{id}: unused shot; set orphan = true or cite it in the guide")),
    );
    let unknown = unknown_guide_cites(&cited, &catalog_ids);
    for id in unknown {
        errors.push(format!("guide cites unknown shot id `{id}`"));
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}

/// Add the shot ids cited by every page under `dir`; the guide keeps its pages in section folders.
pub(super) fn collect_guide_cites(dir: &Path, cited: &mut BTreeSet<String>) -> Result<(), String> {
    if !dir.is_dir() {
        return Ok(());
    }
    for entry in std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if path.is_dir() {
            collect_guide_cites(&path, cited)?;
            continue;
        }
        if path.extension().and_then(|e| e.to_str()) != Some("md") {
            continue;
        }
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        cited.extend(guide_shot_cites(&text));
    }
    Ok(())
}

/// CLI wrapper used by the desktop binary.
pub fn run_cli(repo: &Path, out: Option<PathBuf>, window: bool) -> Result<(), String> {
    if window {
        return Err("window smoke captures stay in xtask; pass --shot-run without --window".into());
    }
    let out = out.unwrap_or_else(|| repo.join("target").join("shots"));
    run_catalog(repo, &out)
}
