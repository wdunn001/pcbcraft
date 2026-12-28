//! Draws every application icon from the SVG files in `assets/icons/ui`.
//!
//! # Rules
//! - Draw icons only through the helpers in this file.
//! - `icon_button` requires an accessible name and a tooltip.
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

/// An icon-only button. `name` is the screen-reader label; `tip` is hover text.
pub(crate) fn icon_button(
    ui: &mut Ui,
    icon: &str,
    name: &str,
    tip: &str,
    selected: bool,
) -> Response {
    icon_button_sized(ui, icon, name, tip, selected, 26.0)
}

/// An icon-only button of a given side, for dense rows of toggles. The side
/// must stay at least `targets::MIN_TARGET`.
pub(crate) fn icon_button_sized(
    ui: &mut Ui,
    icon: &str,
    name: &str,
    tip: &str,
    selected: bool,
    side: f32,
) -> Response {
    let button = egui::Button::image(image(ui, icon, ICON_SIZE, selected))
        .selected(selected)
        .min_size(Vec2::splat(side.max(crate::targets::MIN_TARGET)));
    let response = ui.add(button).on_hover_text(tip);
    crate::a11y::name_control(&response, name, Some(selected));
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
            if cols.len() < 4 || cols[0] == "Control id" || cols[0].starts_with("---") {
                continue;
            }
            for part in cols[3].split('/') {
                let stem = part.trim();
                if !stem.is_empty() && stem != "painted" && stem != "kit painted" {
                    names.insert(stem.to_owned());
                }
            }
        }
        Ok(names)
    }

    /// The next `"…"` token at `pos`, allowing only leading whitespace.
    fn immediate_quoted_literal(text: &str, pos: usize) -> Option<(String, usize)> {
        let rest = text[pos..].trim_start();
        let base = pos + text[pos..].len() - rest.len();
        let after_open = rest.strip_prefix('"')?;
        let end = after_open.find('"')?;
        Some((after_open[..end].to_owned(), base + 1 + end + 1))
    }

    /// Start of the next comma-separated argument in a call that opens at `open_paren`.
    fn skip_call_arg(text: &str, mut pos: usize) -> Option<usize> {
        let bytes = text.as_bytes();
        let mut paren = 0i32;
        let mut angle = 0i32;
        let mut sq = 0i32;
        let mut brace = 0i32;
        let mut in_str = false;
        let mut escape = false;
        while pos < bytes.len() {
            if in_str {
                if escape {
                    escape = false;
                } else if bytes[pos] == b'\\' {
                    escape = true;
                } else if bytes[pos] == b'"' {
                    in_str = false;
                }
                pos += 1;
                continue;
            }
            match bytes[pos] {
                b'"' => in_str = true,
                b'(' => paren += 1,
                b')' if paren == 0 && angle == 0 && sq == 0 && brace == 0 => return Some(pos),
                b')' => paren -= 1,
                b'<' if paren == 0 => angle += 1,
                b'>' if angle > 0 => angle -= 1,
                b'[' => sq += 1,
                b']' => sq -= 1,
                b'{' => brace += 1,
                b'}' => brace -= 1,
                b',' if paren == 0 && angle == 0 && sq == 0 && brace == 0 => return Some(pos),
                _ => {}
            }
            pos += 1;
        }
        None
    }

    fn quoted_literal_in_call_arg(
        text: &str,
        open_paren: usize,
        arg_index: usize,
    ) -> Option<String> {
        let mut pos = open_paren + 1;
        for _ in 0..arg_index {
            pos = skip_call_arg(text, pos)? + 1;
            while pos < text.len() && text.as_bytes()[pos].is_ascii_whitespace() {
                pos += 1;
            }
        }
        immediate_quoted_literal(text, pos).map(|(name, _)| name)
    }

    fn record_icon_button_call(
        text: &str,
        open_paren: usize,
        names: &mut std::collections::BTreeSet<String>,
    ) {
        if let Some(name) = quoted_literal_in_call_arg(text, open_paren, 1) {
            names.insert(name);
        }
    }

    fn is_icon_button_call(text: &str, at: usize) -> bool {
        if !text[at..].starts_with("icon_button(") {
            return false;
        }
        if at == 0 {
            return true;
        }
        let prev = text.as_bytes()[at - 1];
        !(prev.is_ascii_alphanumeric() || prev == b'_')
    }

    fn array_body_after_marker(text: &str, marker: &str) -> Option<&str> {
        let start = text.find(marker)? + marker.len();
        let after = &text[start..];
        let end = after.find(']')?;
        Some(&after[..end])
    }

    fn quoted_strings_in_paren_group(text: &str, open: usize) -> Option<(Vec<String>, usize)> {
        if !text[open..].starts_with('(') {
            return None;
        }
        let mut strings = Vec::new();
        let mut in_str = false;
        let mut word = String::new();
        let mut depth = 0i32;
        let mut escape = false;
        for (offset, ch) in text[open..].char_indices() {
            let i = open + offset;
            if in_str {
                if escape {
                    word.push(ch);
                    escape = false;
                } else if ch == '\\' {
                    escape = true;
                } else if ch == '"' {
                    strings.push(std::mem::take(&mut word));
                    in_str = false;
                } else {
                    word.push(ch);
                }
                continue;
            }
            match ch {
                '"' => in_str = true,
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some((strings, i + ch.len_utf8()));
                    }
                }
                _ => {}
            }
        }
        None
    }

    fn quoted_strings_in_bracket_array(text: &str, marker: &str) -> Vec<String> {
        let Some(body) = array_body_after_marker(text, marker) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let mut i = 0;
        let bytes = body.as_bytes();
        while i < bytes.len() {
            if bytes[i] == b'"' {
                let start = i + 1;
                let mut j = start;
                while j < bytes.len() && bytes[j] != b'"' {
                    j += 1;
                }
                if j < bytes.len() {
                    out.push(String::from_utf8_lossy(&bytes[start..j]).into_owned());
                }
                i = j.saturating_add(1);
            } else {
                i += 1;
            }
        }
        out
    }

    fn quoted_strings_per_tuple_in_array(text: &str, marker: &str) -> Vec<Vec<String>> {
        let Some(body) = array_body_after_marker(text, marker) else {
            return Vec::new();
        };
        let mut groups = Vec::new();
        let mut i = 0;
        let bytes = body.as_bytes();
        while i < bytes.len() {
            if bytes[i] == b'(' {
                if let Some((strings, next)) = quoted_strings_in_paren_group(body, i) {
                    groups.push(strings);
                    i = next;
                    continue;
                }
            }
            i += 1;
        }
        groups
    }

    fn icon_names_from_star_button(text: &str) -> Vec<String> {
        let Some(after_fn) = text.find("fn star_button") else {
            return Vec::new();
        };
        let rest = &text[after_fn..];
        let body_end = rest[1..].find("\nfn ").map(|i| i + 1).unwrap_or(rest.len());
        let body = &rest[..body_end];
        let mut names = std::collections::BTreeSet::new();
        let mut i = 0;
        let bytes = body.as_bytes();
        while i < bytes.len() {
            if bytes[i] == b'(' {
                if let Some((strings, next)) = quoted_strings_in_paren_group(body, i) {
                    if let Some(icon) = strings.first()
                        && !icon.is_empty()
                        && !icon.contains('.')
                        && icon.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
                    {
                        names.insert(icon.clone());
                    }
                    i = next;
                    continue;
                }
            }
            i += 1;
        }
        names.into_iter().collect()
    }

    fn icon_names_from_tuple_arrays(path: &std::path::Path, text: &str) -> Vec<String> {
        let file = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let mut out = Vec::new();
        match file {
            "library_dock.rs" => {
                for group in quoted_strings_per_tuple_in_array(text, "let sources = [") {
                    if let Some(icon) = group.into_iter().next() {
                        out.push(icon);
                    }
                }
                out.extend(quoted_strings_in_bracket_array(text, "let icon_names = ["));
                out.extend(icon_names_from_star_button(text));
            }
            "workspace.rs" => {
                for group in quoted_strings_per_tuple_in_array(
                    text,
                    "for (id, name, short, tip, yaw, pitch) in [",
                ) {
                    if let Some(name) = group.get(1).cloned() {
                        out.push(name);
                    }
                }
                let layout_needles = [
                    "layout-rotate-ccw",
                    "layout-rotate",
                    "layout-fit",
                    "layout-unpin",
                ];
                for needle in layout_needles {
                    let marker = format!("record_icon(\"{needle}\"");
                    if text.contains(&marker) {
                        let icon = match needle {
                            "layout-rotate-ccw" => "rotate-ccw",
                            "layout-rotate" => "rotate",
                            "layout-fit" => "fit",
                            "layout-unpin" => "close",
                            _ => continue,
                        };
                        out.push(icon.to_owned());
                    }
                }
            }
            _ => {}
        }
        out
    }

    fn scan_call_needles(
        text: &str,
        needles: &[&str],
        names: &mut std::collections::BTreeSet<String>,
    ) {
        for needle in needles {
            let mut pos = 0;
            while let Some(at) = text[pos..].find(needle) {
                let abs = pos + at;
                if *needle == "icon_button(" && !is_icon_button_call(text, abs) {
                    pos = abs + 1;
                    continue;
                }
                let open_paren = abs + needle.len() - 1;
                record_icon_button_call(text, open_paren, names);
                pos = open_paren + 1;
            }
        }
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
                    scan_call_needles(&text, &["icon_button(", "icon_button_sized("], &mut names);
                    for needle in ["icons::icon_at(", "crate::icons::icon_at("] {
                        let mut pos = 0;
                        while let Some(at) = text[pos..].find(needle) {
                            let open_paren = pos + at + needle.len() - 1;
                            if let Some(name) = quoted_literal_in_call_arg(&text, open_paren, 2) {
                                names.insert(name);
                            }
                            pos = open_paren + 1;
                        }
                    }
                    let mut pos = 0;
                    while let Some(at) = text[pos..].find("icon_label_button(") {
                        let open_paren = pos + at + "icon_label_button(".len() - 1;
                        if let Some(name) = quoted_literal_in_call_arg(&text, open_paren, 1) {
                            names.insert(name);
                        }
                        pos = open_paren + 1;
                    }
                    for needle in [".canvas_icon(", "self.canvas_icon("] {
                        let mut pos = 0;
                        while let Some(at) = text[pos..].find(needle) {
                            let open_paren = pos + at + needle.len() - 1;
                            if let Some(name) = quoted_literal_in_call_arg(&text, open_paren, 2) {
                                names.insert(name);
                            }
                            pos = open_paren + 1;
                        }
                    }
                    let mut pos = 0;
                    while let Some(at) = text[pos..].find("icon: Some(\"") {
                        let after_open = pos + at + "icon: Some(\"".len();
                        let Some(end) = text[after_open..].find('"') else {
                            break;
                        };
                        names.insert(text[after_open..after_open + end].to_owned());
                        pos = after_open + end + 1;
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
                    for extra in icon_names_from_tuple_arrays(&path, &text) {
                        names.insert(extra);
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
        for must in [
            "fit",
            "rotate-ccw",
            "rotate",
            "close",
            "view-top",
            "view-front",
            "view-side",
            "box",
            "folder",
            "library",
            "globe",
            "open",
            "zoom-in",
            "zoom-out",
            "map",
            "move",
            "text",
            "star",
            "star-filled",
        ] {
            if !used.contains(must) {
                return Err(format!(
                    "icon name scanner missed {must}; check call needles and tuple markers"
                ));
            }
        }
        if used.len() < 35 {
            return Err(format!(
                "icon name scanner found only {} names; markers may be stale",
                used.len()
            ));
        }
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
