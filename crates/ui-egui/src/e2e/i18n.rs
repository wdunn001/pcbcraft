//! Localization gates behind `cargo xtask i18n`: the pseudo-locale walk and font coverage.
//!
//! Context: `en-XA` is English accented and 40% longer (`crates/text/src/pseudo.rs`). Every
//! screen of `a11y_gate::each_screen` is drawn under it at 1280 and 320 points wide; text
//! that spills out of its clip rectangle without an ellipsis, and controls that leave the
//! window, are counted per screen and compared with `pseudo-ratchet.txt`.
//! Local rules: counts may only go down. Docs: `docs/localization.md`.
//!
//! # Dependencies
//! - crates/ui-egui/src/e2e/a11y_gate.rs supplies the screens
//! - crates/ui-egui/src/e2e/pseudo-ratchet.txt
//! - crates/text/src/pseudo.rs
//!
//! # Do not
//! - Raise a count; shorten the layout's demands (wrap, truncate with an ellipsis) instead.

use super::super::*;
use super::a11y_gate::{each_screen, practice};
use super::support::*;
use std::sync::Arc;

/// Draw one frame on a screen of the given size, after the warm-up in `frame`.
fn frame_sized(ctx: &egui::Context, app: &mut App, width: f32, height: f32) -> egui::FullOutput {
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    let mut out = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(width, height),
            )),
            ..Default::default()
        },
        |ui| app.show(ui),
    );
    out.textures_delta.clear();
    out
}

/// Painted text cut off by its clip rectangle with no ellipsis, as screen/width problems.
fn clipped_text(out: &egui::FullOutput) -> usize {
    let mut seen = std::collections::BTreeSet::new();
    for clipped in &out.shapes {
        if let egui::Shape::Text(t) = &clipped.shape {
            let text = t.galley.rect.translate(t.pos.to_vec2());
            let clip = clipped.clip_rect;
            let spills = text.max.x > clip.max.x + 1.0 || text.min.x < clip.min.x - 1.0;
            if spills
                && !t.galley.elided
                && !t.galley.text().trim().is_empty()
                && clip.width() > 0.0
            {
                seen.insert(t.galley.text().to_owned());
            }
        }
    }
    seen.len()
}

/// Controls whose rectangle leaves a window `width` points wide sideways.
///
/// Why: the window is drawn at `width` itself. Reading the controls from the
/// default test window instead counted everything right of `width` in a 1440
/// point layout, which grows with every control added anywhere and says nothing
/// about a narrow window. A fresh context keeps the start page's centred 300 point
/// actions stable from one run to the next.
fn escaped_at(ctx: &egui::Context, app: &mut App, width: f32) -> usize {
    use egui::accesskit::Role;
    ctx.enable_accesskit();
    let paint = |ctx: &egui::Context, app: &mut App| {
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(width, 900.0),
                )),
                ..Default::default()
            },
            |ui| app.show(ui),
        );
        out.textures_delta.clear();
        out
    };
    let _ = paint(ctx, app);
    let _ = paint(ctx, app);
    let output = paint(ctx, app);
    let mut n = 0;
    if let Some(update) = output.platform_output.accesskit_update {
        for (_, node) in update.nodes {
            let pressable = matches!(
                node.role(),
                Role::Button
                    | Role::CheckBox
                    | Role::RadioButton
                    | Role::ComboBox
                    | Role::TextInput
                    | Role::MultilineTextInput
                    | Role::Slider
                    | Role::SpinButton
                    | Role::Link
                    | Role::Tab
                    | Role::MenuItem
                    | Role::Switch
                    | Role::ColorWell
            );
            if let (true, Some(b)) = (pressable, node.bounds()) {
                let max_x = b.x1 as f32;
                let min_x = b.x0 as f32;
                if max_x > width + 1.0 || min_x < -1.0 {
                    n += 1;
                }
            }
        }
    }
    n
}

fn ratchet() -> Vec<(String, usize)> {
    include_str!("pseudo-ratchet.txt")
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            let (key, count) = l.rsplit_once('|')?;
            Some((key.trim().to_string(), count.trim().parse().ok()?))
        })
        .collect()
}

#[test]
fn i18n_pseudo_locale_fits_every_screen_at_1280_and_320() -> Result<(), String> {
    let pseudo = Arc::new(pcbcraft_text::Catalog::pseudo());
    let setup = |app: &mut App| {
        app.catalog = pseudo.clone();
        pcbcraft_text::activate(&app.catalog);
    };
    let mut now: Vec<(String, usize)> = Vec::new();
    each_screen(&setup, &mut |name, ctx, app| {
        for width in [1280.0_f32, 320.0] {
            let out = frame_sized(ctx, app, width, 900.0);
            let out = if width < 400.0 {
                frame_sized(ctx, app, width, 900.0)
            } else {
                out
            };
            let clipped = clipped_text(&out);
            let escaped = if name == "Start page" {
                escaped_at(&egui::Context::default(), app, width)
            } else {
                escaped_at(ctx, app, width)
            };
            now.push((format!("clipped | {name} | {width:.0}"), clipped));
            now.push((format!("escaped | {name} | {width:.0}"), escaped));
        }
    })?;
    let allowed = ratchet();
    let mut problems = Vec::new();
    let mut lines = Vec::new();
    for (key, n) in &now {
        let max = allowed
            .iter()
            .find(|(k, _)| k == key)
            .map_or(0, |(_, m)| *m);
        if *n > 0 {
            lines.push(format!("{key} | {n}"));
        }
        if *n != max {
            problems.push(format!("{key}: {n}, file says {max}"));
        }
    }
    if let Ok(dir) = std::env::var("PCBCRAFT_I18N_REPORT") {
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(
            std::path::Path::new(&dir).join("pseudo.txt"),
            lines.join("\n"),
        );
    }
    assert!(
        problems.is_empty(),
        "pseudo-locale counts moved (lower the file when fewer, fix the layout when more):\n{}\ncurrent lines for pseudo-ratchet.txt:\n{}",
        problems.join("\n"),
        lines.join("\n")
    );
    Ok(())
}

fn settle_fonts(ctx: &egui::Context) {
    let mut output = ctx.run_ui(egui::RawInput::default(), |_ui| {});
    output.textures_delta.clear();
}

fn add_fallback_for_tag(ctx: &egui::Context, tag: &str) -> Result<(), String> {
    let Some(file) = crate::fonts::font_file_for(tag) else {
        return Ok(());
    };
    let path = format!("{}/assets/fonts/{file}", env!("CARGO_MANIFEST_DIR"));
    let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
    if !bytes.is_empty() {
        crate::fonts::add_fallback(ctx, crate::fonts::font_stem(file), bytes);
        settle_fonts(ctx);
    }
    Ok(())
}

fn missing_glyphs_in_values(ctx: &egui::Context, label: &str, values: &[String]) -> Vec<String> {
    let font = crate::fonts::Role::Body.font();
    let mut chars = std::collections::BTreeSet::new();
    for value in values {
        chars.extend(value.chars().filter(|c| !c.is_control()));
    }
    let mut missing = Vec::new();
    for c in chars {
        if !ctx.fonts_mut(|f| f.has_glyph(&font, c)) {
            missing.push(format!("{label}: U+{:04X} {c}", c as u32));
        }
    }
    missing
}

#[test]
fn i18n_every_character_of_every_locale_has_a_glyph() -> Result<(), String> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../text/strings");
    let mut missing = Vec::new();
    let entries = std::fs::read_dir(&dir).map_err(|e| e.to_string())?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let skip = ["converted-fns.txt", "i18n-ratchet.txt"];
        let is_english_json = name == "en.json";
        if (!is_english_json && !name.ends_with(".txt"))
            || skip.contains(&name.as_str())
            || name.starts_with("fixture")
        {
            continue;
        }
        let tag = if is_english_json {
            "en".to_owned()
        } else {
            name.strip_suffix(".txt").unwrap_or(&name).to_owned()
        };
        let text = std::fs::read_to_string(entry.path()).map_err(|e| e.to_string())?;
        let catalog = if is_english_json {
            pcbcraft_text::parse_json(&text).0
        } else {
            pcbcraft_text::parse(&text).0
        };
        let values: Vec<String> = catalog.into_iter().map(|(_, v)| v).collect();
        let ctx = egui::Context::default();
        crate::fonts::install(&ctx);
        add_fallback_for_tag(&ctx, &tag)?;
        settle_fonts(&ctx);
        missing.extend(missing_glyphs_in_values(&ctx, &name, &values));
    }
    assert!(
        missing.is_empty(),
        "characters no loaded font can draw (add a fallback font in fonts.rs):\n{}",
        missing.join("\n")
    );
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_newcomer_sees_shipped_language_names_drawn_in_the_picker_while_english_is_active()
-> Result<(), String> {
    let fonts = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/fonts");
    let _guard = crate::fonts::push_test_fonts_dir(fonts);
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.catalog = Arc::new(pcbcraft_text::Catalog::for_language("en"));
    pcbcraft_text::activate(&app.catalog);
    app.preferences.language = "en".to_owned();
    let ctx = egui::Context::default();
    for _ in 0..2 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    app.open_preferences(crate::preferences::TAB_LANGUAGE);
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let mut missing = Vec::new();
    for language in pcbcraft_text::shipped_languages() {
        if !language.name.is_ascii() {
            missing.extend(missing_glyphs_in_values(
                &ctx,
                &format!("picker:{}", language.tag),
                std::slice::from_ref(&language.name),
            ));
        }
    }
    assert!(
        missing.is_empty(),
        "the Language tab loads shipped name fonts before drawing the list:\n{}",
        missing.join("\n")
    );
    Ok(())
}

#[test]
fn a_newcomer_sees_every_label_in_english_from_the_catalog() -> Result<(), String> {
    let catalog = pcbcraft_text::Catalog::for_language("en");

    // Start screen (no open project): labels come from the English JSON catalog.
    let start_ctx = egui::Context::default();
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut start_app = App::create(shared, Preferences::default(), None, None);
    start_app.home_open = true;
    start_app.catalog = Arc::new(pcbcraft_text::Catalog::for_language("en"));
    pcbcraft_text::activate(&start_app.catalog);
    for key in [
        "menu.file",
        "menu.edit",
        "dialogs.start_home.welcome_to_pcbcraft",
        "dialogs.start_home.new_design",
    ] {
        let expected = catalog.get(key);
        assert!(
            paints_text(&start_ctx, &mut start_app, &expected)?,
            "the start screen shows the English catalog label `{expected}` for key `{key}`"
        );
    }

    // Schematic tab: top-bar and tab labels match the loaded English catalog.
    let (ctx, mut app) = practice();
    app.catalog = Arc::new(pcbcraft_text::Catalog::for_language("en"));
    pcbcraft_text::activate(&app.catalog);
    for key in ["menu.file", "menu.edit", "menu.view"] {
        let expected = catalog.get(key);
        assert!(
            paints_text(&ctx, &mut app, &expected)?,
            "the schematic tab shows the English catalog label `{expected}` for key `{key}`"
        );
    }
    Ok(())
}
