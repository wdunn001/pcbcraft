//! Draws every application icon from the SVG files in `assets/icons/ui`.
//!
//! # Rules
//! - Draw icons only through the helpers in this file.
//! - `icon_button` requires a tooltip. The tooltip is the screen-reader name.
//!
//! # Dependencies
//! - assets/icons/ui (SVG files)
//! - crates/ui-egui/src/a11y.rs (`name_control`)
//!
//! # Do not
//! - Hard-code an icon colour. Pass the theme colour.

use std::sync::OnceLock;

use egui::{Color32, Context, Image, Response, Ui, Vec2};

use craft_ui::icons::{SvgIconSet, SvgStyle};

macro_rules! icon {
    ($name:literal) => {
        (
            $name,
            include_bytes!(concat!("../../../assets/icons/ui/", $name, ".svg")) as &[u8],
        )
    };
}

static ICONS: &[(&str, &[u8])] = &[
    icon!("add"),
    icon!("arc"),
    icon!("bus-entry"),
    icon!("map"),
    icon!("omega"),
    icon!("plug"),
    icon!("cpu"),
    icon!("library"),
    icon!("folder"),
    icon!("globe"),
    icon!("star-filled"),
    icon!("star"),
    icon!("assistant"),
    icon!("board-outline"),
    icon!("bom"),
    icon!("box"),
    icon!("bus"),
    icon!("check"),
    icon!("chevron-down"),
    icon!("chevron-right"),
    icon!("circle"),
    icon!("close"),
    icon!("copy"),
    icon!("courtyard"),
    icon!("cutout"),
    icon!("diff-pair"),
    icon!("drill"),
    icon!("drill-file"),
    icon!("error"),
    icon!("eye"),
    icon!("eye-off"),
    icon!("fit"),
    icon!("focus"),
    icon!("footprint"),
    icon!("grid"),
    icon!("help"),
    icon!("info"),
    icon!("junction"),
    icon!("keepout"),
    icon!("label"),
    icon!("layer-copper"),
    icon!("layer-core"),
    icon!("layer-mask"),
    icon!("layer-paste"),
    icon!("layer-silk"),
    icon!("layers"),
    icon!("line"),
    icon!("lock"),
    icon!("measure"),
    icon!("menu"),
    icon!("mounting-hole"),
    icon!("move"),
    icon!("net"),
    icon!("no-connect"),
    icon!("open"),
    icon!("pad-smd"),
    icon!("pad-th"),
    icon!("part"),
    icon!("plot"),
    icon!("port"),
    icon!("power"),
    icon!("redo"),
    icon!("rotate"),
    icon!("rotate-ccw"),
    icon!("view-top"),
    icon!("view-front"),
    icon!("view-side"),
    icon!("route"),
    icon!("save"),
    icon!("search"),
    icon!("select"),
    icon!("settings"),
    icon!("shapes"),
    icon!("sheet"),
    icon!("stackup"),
    icon!("text"),
    icon!("track"),
    icon!("trash"),
    icon!("undo"),
    icon!("unlock"),
    icon!("via"),
    icon!("view-3d"),
    icon!("warning"),
    icon!("wire"),
    icon!("zone"),
    icon!("zoom-in"),
    icon!("zoom-out"),
];

/// Default icon edge in points; 16 reads in a toolbar, 24 is the pointer target.
pub(crate) const ICON_SIZE: f32 = 18.0;

fn set() -> &'static SvgIconSet {
    static SET: OnceLock<SvgIconSet> = OnceLock::new();
    SET.get_or_init(|| {
        SvgIconSet::new(
            ICONS,
            SvgStyle {
                current_color: "#ffffff",
                stroke_width: None,
            },
            "bytes://pcbcraft/icons/ui/",
            "help",
        )
    })
}

/// Install the SVG loader on the context. Safe to call every frame.
pub(crate) fn install(ctx: &Context) {
    egui_extras::install_image_loaders(ctx);
}

/// Whether the set holds an icon called `name`.
#[cfg(test)]
pub(crate) fn exists(name: &str) -> bool {
    set().contains(name)
}

/// Colour for an icon on this control: the selected colour while armed.
fn tint(ui: &Ui, selected: bool) -> Color32 {
    if selected {
        ui.visuals().selection.stroke.color
    } else {
        ui.visuals().widgets.inactive.fg_stroke.color
    }
}

fn image(ui: &Ui, name: &str, size: f32, selected: bool) -> Image<'static> {
    Image::new(set().source(name))
        .fit_to_exact_size(Vec2::splat(size))
        .tint(tint(ui, selected))
}

/// A small icon in a line of text, not clickable.
///
/// # Rules
/// - Decorative: the text beside it carries the meaning.
#[expect(dead_code, reason = "wired in the tree and rail steps that follow")]
pub(crate) fn icon_inline(ui: &mut Ui, name: &str) -> Response {
    ui.add(image(ui, name, ICON_SIZE, false))
}

/// An icon laid at a fixed spot, not clickable: a mark inside a field or a
/// placeholder picture on a card. `color` comes from the theme.
///
/// # Rules
/// - Decorative: whatever it stands for is named by its neighbour. The image node is hidden from the accessibility tree.
pub(crate) fn icon_at(ui: &mut Ui, rect: egui::Rect, name: &str, color: Color32) {
    let image = Image::new(set().source(name))
        .fit_to_exact_size(rect.size())
        .tint(color);
    let mut at = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    let response = at.add(image);
    // The neighbour names this icon; do not count it as a colour-only status.
    at.ctx().accesskit_node_builder(response.id, |node| {
        node.set_hidden();
    });
}

/// An icon-only button. The tip is required: it is the hover text and the
/// screen-reader name.
pub(crate) fn icon_button(ui: &mut Ui, name: &str, tip: &str, selected: bool) -> Response {
    icon_button_sized(ui, name, tip, selected, 26.0)
}

/// An icon-only button of a given side, for dense rows of toggles. The side
/// must stay at least `targets::MIN_TARGET`.
pub(crate) fn icon_button_sized(
    ui: &mut Ui,
    name: &str,
    tip: &str,
    selected: bool,
    side: f32,
) -> Response {
    let button = egui::Button::image(image(ui, name, ICON_SIZE, selected))
        .selected(selected)
        .min_size(Vec2::splat(side.max(crate::targets::MIN_TARGET)));
    let response = ui.add(button).on_hover_text(tip);
    crate::a11y::name_control(&response, tip, Some(selected));
    response
}

/// A button with an icon and its label. `tip` is the longer hover text.
pub(crate) fn icon_label_button(
    ui: &mut Ui,
    name: &str,
    label: &str,
    tip: &str,
    selected: bool,
) -> Response {
    let button = egui::Button::image_and_text(image(ui, name, ICON_SIZE, selected), label)
        .selected(selected);
    let response = ui.add(button).on_hover_text(tip);
    crate::a11y::name_control(&response, label, Some(selected));
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    fn svg_stems(dir: &std::path::Path) -> Result<Vec<String>, String> {
        let mut out = Vec::new();
        for entry in std::fs::read_dir(dir).map_err(|e| e.to_string())? {
            let path = entry.map_err(|e| e.to_string())?.path();
            if path.extension().is_some_and(|e| e == "svg")
                && let Some(stem) = path.file_stem().and_then(|s| s.to_str())
            {
                out.push(stem.to_owned());
            }
        }
        Ok(out)
    }

    #[test]
    fn every_icon_file_is_in_the_set() -> Result<(), String> {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/icons/ui");
        let missing: Vec<String> = svg_stems(&dir)?
            .into_iter()
            .filter(|stem| !exists(stem))
            .collect();
        if missing.is_empty() {
            Ok(())
        } else {
            Err(format!("icons not in the set: {missing:?}"))
        }
    }

    fn icon_names_in_docs() -> Result<std::collections::BTreeSet<String>, String> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/icons.md");
        let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
        let mut names = std::collections::BTreeSet::new();
        for line in text.lines() {
            let Some(rest) = line.strip_prefix('|') else {
                continue;
            };
            let cols: Vec<_> = rest.split('|').map(str::trim).collect();
            if cols.len() < 5 || cols[1] == "Control id" || cols[1].starts_with("---") {
                continue;
            }
            for part in cols[4].split('/') {
                let stem = part.trim();
                if !stem.is_empty() && stem != "painted" && stem != "kit painted" {
                    names.insert(stem.to_owned());
                }
            }
        }
        Ok(names)
    }

    fn quoted_after(s: &str) -> Option<(String, &str)> {
        let start = s.find('"')?;
        let rest = &s[start + 1..];
        let end = rest.find('"')?;
        Some((rest[..end].to_owned(), &rest[end + 1..]))
    }

    fn take_quoted_literal(text: &str, pos: usize) -> Option<(String, usize)> {
        let rest = &text[pos..];
        let q = rest.find('"')? + pos;
        let after = &text[q + 1..];
        let end = after.find('"')? + q + 1;
        Some((text[q + 1..end].to_owned(), end + 1))
    }

    fn icon_names_used_in_code() -> Result<std::collections::BTreeSet<String>, String> {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut stack = vec![dir];
        let mut names = std::collections::BTreeSet::new();
        while let Some(d) = stack.pop() {
            for entry in std::fs::read_dir(d).map_err(|e| e.to_string())? {
                let path = entry.map_err(|e| e.to_string())?.path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().is_some_and(|e| e == "rs")
                    && path.file_name().is_some_and(|n| n != "icons.rs")
                {
                    let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
                    for needle in [
                        "icon_button(ui, ",
                        "icon_button_sized(ui, ",
                        "icons::icon_button(&mut child, ",
                        "icon(ui, ",
                        "icon: Some(",
                    ] {
                        let mut pos = 0;
                        while pos < text.len() {
                            let Some(at) = text[pos..].find(needle) else {
                                break;
                            };
                            let start = pos + at + needle.len();
                            if let Some((name, next)) = take_quoted_literal(&text, start) {
                                names.insert(name);
                                pos = next;
                            } else {
                                pos = start;
                            }
                        }
                    }
                    let mut pos = 0;
                    while let Some(at) = text[pos..].find("icon_label_button(") {
                        let mut at_pos = pos + at + "icon_label_button(".len();
                        if let Some((_, next)) = take_quoted_literal(&text, at_pos) {
                            at_pos = next;
                            if let Some((name, _)) = take_quoted_literal(&text, at_pos) {
                                names.insert(name);
                            }
                        }
                        pos += at + 1;
                    }
                    if path.file_name().is_some_and(|n| n == "canvas.rs") {
                        for name in ["zoom-out", "zoom-in", "fit", "map", "move", "rotate"] {
                            if text.contains(&format!("\"{name}\"")) {
                                names.insert(name.to_owned());
                            }
                        }
                    }
                    if path.file_name().is_some_and(|n| n == "toolbar.rs") {
                        let lines: Vec<_> = text.lines().collect();
                        for w in lines.windows(2) {
                            if let (Some(id), Some(icon)) = (
                                w[0].trim()
                                    .strip_prefix('"')
                                    .and_then(|s| s.strip_suffix("\",")),
                                w[1].trim()
                                    .strip_prefix('"')
                                    .and_then(|s| s.strip_suffix("\",")),
                            ) && id.starts_with("tool-")
                            {
                                names.insert(icon.to_owned());
                            }
                        }
                    }
                    if path.file_name().is_some_and(|n| n == "library_dock.rs") {
                        for chunk in ["box", "folder", "library", "globe"] {
                            if text.contains(&format!("\"{chunk}\"")) {
                                names.insert(chunk.to_owned());
                            }
                        }
                        for chunk in [
                            "omega",
                            "cpu",
                            "plug",
                            "star",
                            "star-filled",
                            "open",
                            "add",
                            "sheet",
                        ] {
                            if text.contains(&format!("\"{chunk}\"")) {
                                names.insert(chunk.to_owned());
                            }
                        }
                        for chunk in ["sheet", "footprint", "layers"] {
                            if text.contains(&format!("icon: Some(\"{chunk}\")")) {
                                names.insert(chunk.to_owned());
                            }
                        }
                    }
                }
            }
        }
        Ok(names)
    }

    #[test]
    fn every_icon_name_used_in_code_exists_in_the_set_and_has_a_docs_row() -> Result<(), String> {
        let docs = icon_names_in_docs()?;
        let used = icon_names_used_in_code()?;
        let missing_set: Vec<String> = used.iter().filter(|n| !exists(n)).cloned().collect();
        if !missing_set.is_empty() {
            return Err(format!("icon names missing from the set: {missing_set:?}"));
        }
        let missing_docs: Vec<String> = used.into_iter().filter(|n| !docs.contains(n)).collect();
        if missing_docs.is_empty() {
            Ok(())
        } else {
            Err(format!(
                "icon names missing from docs/icons.md: {missing_docs:?}"
            ))
        }
    }

    #[test]
    fn icon_only_helpers_require_a_nonempty_tooltip_in_callers() -> Result<(), String> {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut stack = vec![dir];
        let mut bad = Vec::new();
        while let Some(d) = stack.pop() {
            for entry in std::fs::read_dir(d).map_err(|e| e.to_string())? {
                let path = entry.map_err(|e| e.to_string())?.path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().is_some_and(|e| e == "rs")
                    && path.file_name().is_some_and(|n| n != "icons.rs")
                {
                    let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
                    for func in ["icon_button(", "icon_button_sized("] {
                        let mut pos = 0;
                        while let Some(at) = text[pos..].find(func) {
                            let tail = &text[pos + at + func.len()..];
                            if let Some((name, rest)) = quoted_after(tail)
                                && let Some((tip, _)) = quoted_after(rest)
                                && tip.is_empty()
                            {
                                bad.push(format!(
                                    "{:?} passes an empty tooltip for icon {name}",
                                    path.file_name()
                                ));
                            }
                            pos += at + func.len();
                        }
                    }
                }
            }
        }
        if bad.is_empty() {
            Ok(())
        } else {
            Err(format!("{bad:?}"))
        }
    }

    #[test]
    fn icons_are_drawn_only_in_the_icon_module() -> Result<(), String> {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut stack = vec![dir];
        let mut bad = Vec::new();
        while let Some(d) = stack.pop() {
            for entry in std::fs::read_dir(d).map_err(|e| e.to_string())? {
                let path = entry.map_err(|e| e.to_string())?.path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().is_some_and(|e| e == "rs")
                    // The brand mark is a texture of the app logo, not a glyph of the icon set.
                    && path
                        .file_name()
                        .is_some_and(|n| n != "icons.rs" && n != "brand.rs")
                {
                    let text = std::fs::read_to_string(&path).unwrap_or_default();
                    for needle in ["egui::Image::", "ImageButton", "include_image!"] {
                        if text.contains(needle) {
                            bad.push(format!("{} uses {needle}", path.display()));
                        }
                    }
                }
            }
        }
        if bad.is_empty() {
            Ok(())
        } else {
            Err(format!("{bad:?}"))
        }
    }
}
