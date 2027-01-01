//! Catalog and gate tests for issue #254.

use super::RendererId;
use super::catalog::parse_catalog;
use super::gates::{guide_shot_cites, missing_en_keys, unknown_guide_cites, unused_shots};
use super::hashes::{
    DIFF_MAX_FAILED, DIFF_THRESHOLD, ShotHash, WriteDecision, fingerprint, images_match_yiq,
    write_png,
};
use super::run::{collect_guide_cites, load_catalog};
use super::runner::{audit_id_for_key, render_twice_stable, same_shot_bytes};
use super::{render_shot, shot_app};
use image::{ImageBuffer, Rgba};
use std::collections::{BTreeMap, BTreeSet};
const FIXTURE: &str = r#"
[[shot]]
id = "full"
group = "test"
project = "sample"
sample = true
tab = "schematic"
theme = "light"
scale = 2.0
lang = "en"
size = [1440.0, 940.0]
steps = [
  { tab = "pcb" },
  { tap_key = "board.tool_strip.route" },
  { wait_frames = 2 },
]
crop = [1.0, 2.0, 100.0, 80.0]
ring = "board.tool_strip.route"
guide = true
alt_key = "shots.full.alt"
orphan = false
after = "other"
"#;

#[test]
fn catalog_parses_every_field() -> Result<(), String> {
    let shots = parse_catalog(FIXTURE)?;
    let shot = shots
        .into_iter()
        .find(|s| s.id == "full")
        .ok_or("full shot missing")?;
    if shot.group != "test" || shot.tab != "schematic" || shot.theme != "light" {
        return Err("metadata did not round-trip".into());
    }
    if shot.scale != 2.0 || shot.lang != "en" || shot.size != [1440.0, 940.0] {
        return Err("size or scale did not round-trip".into());
    }
    if shot.steps.len() != 3 || shot.crop.is_none() || shot.after.as_deref() != Some("other") {
        return Err("steps or optional fields did not round-trip".into());
    }
    Ok(())
}

/// The runner loads this file before it renders anything, so one bad row stops every shot.
#[test]
fn the_committed_catalog_loads_and_passes_the_gates() -> Result<(), String> {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let shots = load_catalog(&repo)?;
    if !shots.iter().any(|s| s.group != "guide") {
        return Err("the catalog has no shot for the runner to take".into());
    }
    Ok(())
}

#[test]
fn a_repeated_shot_id_fails_the_catalog() -> Result<(), String> {
    match parse_catalog(&format!("{FIXTURE}{FIXTURE}")) {
        Err(e) if e == "duplicate shot id `full`" => Ok(()),
        other => Err(format!("expected the duplicate id error, got {other:?}")),
    }
}

#[test]
fn guide_cites_are_read_from_the_section_folders() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let section = dir.path().join("howto");
    std::fs::create_dir_all(&section).map_err(|e| e.to_string())?;
    std::fs::write(section.join("page.md"), "![](shot:in-a-section)\n")
        .map_err(|e| e.to_string())?;
    let mut cited = BTreeSet::new();
    collect_guide_cites(dir.path(), &mut cited)?;
    if !cited.contains("in-a-section") {
        return Err(format!("the page in the section was not read: {cited:?}"));
    }
    Ok(())
}

#[test]
fn a_missing_en_key_fails_the_shot() -> Result<(), String> {
    let shots = parse_catalog(
        r#"[[shot]]
id = "x"
group = "g"
tab = "schematic"
size = [100.0, 100.0]
alt_key = "missing.key.xyz"
"#,
    )?;
    let keys: BTreeSet<String> = ["other.key".into()].into_iter().collect();
    let missing = missing_en_keys(&shots[0], &keys);
    if !missing.iter().any(|k| k == "missing.key.xyz") {
        return Err("expected missing alt_key".into());
    }
    Ok(())
}

#[test]
fn an_unused_shot_fails_unless_orphan() -> Result<(), String> {
    let shots = parse_catalog(
        r#"[[shot]]
id = "lonely"
group = "g"
tab = "schematic"
size = [100.0, 100.0]
alt_key = "menu.file"
guide = true
"#,
    )?;
    let cited: BTreeSet<String> = ["start-tabs".into()].into_iter().collect();
    if unused_shots(&shots, &cited).is_empty() {
        return Err("expected unused shot".into());
    }
    let mut orphan = shots[0].clone();
    orphan.orphan = true;
    if !unused_shots(&[orphan], &cited).is_empty() {
        return Err("orphan should be allowed".into());
    }
    Ok(())
}

#[test]
fn a_guide_cite_of_an_unknown_id_fails() -> Result<(), String> {
    let cites: BTreeSet<String> = ["missing-shot".into()].into_iter().collect();
    let catalog: BTreeSet<String> = ["known".into()].into_iter().collect();
    if unknown_guide_cites(&cites, &catalog).is_empty() {
        return Err("expected unknown cite".into());
    }
    Ok(())
}

#[test]
fn a_guide_cite_extractor_finds_shot_ids() -> Result<(), String> {
    let cites = guide_shot_cites("See ![](shot:start-tabs) there.");
    if !cites.contains("start-tabs") {
        return Err("shot id not found".into());
    }
    Ok(())
}

#[test]
fn a_second_render_that_differs_fails() -> Result<(), String> {
    let (mut app, _folder) = shot_app()?;
    let size = egui::Vec2::new(400.0, 300.0);
    render_twice_stable(&mut app, size, 1.0)?;
    let first = render_shot(&mut app, size, 1.0)?;
    app.preferences.dark = !app.preferences.dark;
    let second = render_shot(&mut app, size, 1.0)?;
    if first.as_raw() == second.as_raw() {
        return Err("test setup did not change pixels".into());
    }
    if same_shot_bytes(&first, &second).is_ok() {
        return Err("expected double render failure".into());
    }
    Ok(())
}

/// The same open menu row resolves on a tall screen and fails on a short one, so the
/// failure comes from where the row sits and not from its name.
#[test]
fn an_offscreen_target_fails_the_shot() -> Result<(), String> {
    const ROW: &str = "menu.edit.preferences";
    let on_screen = |height: f32| -> Result<String, String> {
        support::REPLAY_SCREEN.with(|cell| cell.set(Some((1440.0, height))));
        let (mut app, _folder) = shot_app()?;
        let ctx = egui::Context::default();
        for _ in 0..45 {
            support::frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        }
        let edit_id = audit_id_for_key(&ctx, &mut app, "t", "menu.edit")?;
        support::tap_id(&ctx, &mut app, &edit_id)?;
        for _ in 0..3 {
            support::frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        }
        audit_id_for_key(&ctx, &mut app, "t", ROW)
    };
    let (tall, short) = (on_screen(940.0), on_screen(120.0));
    support::REPLAY_SCREEN.with(|cell| cell.set(None));
    tall.map_err(|e| format!("the menu row should resolve on a tall screen: {e}"))?;
    match short {
        Err(e) if e == format!("t: `{ROW}` is not on screen") => Ok(()),
        other => Err(format!("expected the off-screen error, got {other:?}")),
    }
}

/// A key that names no control on the screen fails with the shot id and the key.
#[test]
fn a_target_that_is_not_shown_fails_the_shot() -> Result<(), String> {
    let (mut app, _folder) = shot_app()?;
    let ctx = egui::Context::default();
    for _ in 0..3 {
        support::frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    // The menu is closed, so its rows are not there.
    match audit_id_for_key(&ctx, &mut app, "t", "menu.edit.preferences") {
        Err(e) if e == "t: no control named by `menu.edit.preferences` is shown" => Ok(()),
        other => Err(format!("expected the not-shown error, got {other:?}")),
    }
}

#[test]
fn an_unchanged_hash_keeps_the_file() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let png = dir.path().join("same.png");
    let image: image::RgbaImage = ImageBuffer::from_pixel(2, 2, Rgba([1, 2, 3, 255]));
    write_png_bytes(&png, &image)?;
    let (sha, ph) = fingerprint(&image);
    let renderer = RendererId {
        adapter: "a".into(),
        driver: "d".into(),
    };
    let prior = ShotHash {
        sha256: sha,
        perceptual: ph,
        adapter: "a".into(),
        driver: "d".into(),
    };
    let mut hashes = BTreeMap::new();
    match write_png("same", &png, &image, &renderer, &mut hashes, Some(&prior))? {
        WriteDecision::Unchanged => Ok(()),
        other => Err(format!("expected unchanged, got {other:?}")),
    }
}

#[test]
fn a_changed_renderer_id_skips_the_compare() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let png = dir.path().join("r.png");
    let image: image::RgbaImage = ImageBuffer::from_pixel(2, 2, Rgba([4, 5, 6, 255]));
    write_png_bytes(&png, &image)?;
    let (sha, ph) = fingerprint(&image);
    let prior = ShotHash {
        sha256: sha,
        perceptual: ph,
        adapter: "old".into(),
        driver: "drv".into(),
    };
    let renderer = RendererId {
        adapter: "new".into(),
        driver: "drv".into(),
    };
    let mut hashes = BTreeMap::new();
    match write_png("r", &png, &image, &renderer, &mut hashes, Some(&prior))? {
        WriteDecision::SkippedCompare { .. } => Ok(()),
        other => Err(format!("expected skip, got {other:?}")),
    }
}

#[test]
fn yiq_compare_uses_the_issue_thresholds() -> Result<(), String> {
    let mut a: image::RgbaImage = ImageBuffer::from_pixel(4, 4, Rgba([10, 10, 10, 255]));
    let mut b = a.clone();
    b.put_pixel(0, 0, Rgba([12, 10, 10, 255]));
    if !images_match_yiq(a.clone(), b.clone())? {
        return Err("single pixel drift should pass".into());
    }
    for p in a.pixels_mut() {
        p.0 = [255, 10, 10, 255];
    }
    if images_match_yiq(a, b)? {
        return Err("large drift should fail".into());
    }
    let black: image::RgbaImage = ImageBuffer::from_pixel(4, 4, Rgba([0, 0, 0, 255]));
    let white: image::RgbaImage = ImageBuffer::from_pixel(4, 4, Rgba([255, 255, 255, 255]));
    if images_match_yiq(black, white)? {
        return Err("black and white must not match within the threshold".into());
    }
    let red: image::RgbaImage = ImageBuffer::from_pixel(4, 4, Rgba([255, 0, 0, 255]));
    let black: image::RgbaImage = ImageBuffer::from_pixel(4, 4, Rgba([0, 0, 0, 255]));
    if images_match_yiq(red, black)? {
        return Err("red and black must not match within the threshold".into());
    }
    if DIFF_THRESHOLD != 0.6 || DIFF_MAX_FAILED != 10 {
        return Err("threshold constants moved".into());
    }
    Ok(())
}

fn write_png_bytes(path: &std::path::Path, image: &image::RgbaImage) -> Result<(), String> {
    image
        .save(path)
        .map_err(|e| format!("{}: {e}", path.display()))
}

use crate::e2e::support;
