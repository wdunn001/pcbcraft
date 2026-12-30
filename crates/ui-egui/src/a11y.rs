//! Keyboard and screen-reader support for the application shell.
//!
//! Three small pieces live here so `lib.rs` only needs thin hooks:
//! accessible names for controls that show no text, a visible focus ring
//! for keyboard users, and the interface scale preference.

use egui::{Color32, Context, Id, LayerId, Order, Response, Stroke, StrokeKind};

/// Smallest interface scale the settings accept.
pub(crate) const MIN_UI_SCALE: f32 = 0.75;
/// Largest interface scale the settings accept.
pub(crate) const MAX_UI_SCALE: f32 = 2.0;
/// Scale the app starts with.
pub(crate) const DEFAULT_UI_SCALE: f32 = 1.0;
/// Bring any stored or typed scale into the supported range; junk becomes
/// the default.
pub(crate) fn clamp_ui_scale(scale: f32) -> f32 {
    if scale.is_finite() {
        scale.clamp(MIN_UI_SCALE, MAX_UI_SCALE)
    } else {
        DEFAULT_UI_SCALE
    }
}

/// Give a control the name a screen reader announces. Use it for controls
/// whose visible face is a glyph, an abbreviation or a bare symbol.
pub(crate) fn name_control(response: &Response, name: &str, selected: Option<bool>) {
    let enabled = response.enabled();
    response.widget_info(|| match selected {
        Some(on) => egui::WidgetInfo::selected(egui::WidgetType::Button, enabled, on, name),
        None => egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, name),
    });
}

/// Name a row of the Layers tree for assistive technology.
///
/// # Rules
/// - The node is a tree item with level and, when the row expands, expanded state.
/// - `selected` is the keyboard or pointer highlight on the row.
///
/// # Dependencies
/// - `crates/ui-egui/src/layers_tree.rs` calls this on every painted row.
///
/// # Do not
/// - Use on toolbar buttons; those use [`name_control`].
pub(crate) fn name_tree_row(
    response: &Response,
    name: &str,
    selected: bool,
    level: u8,
    expanded: Option<bool>,
) {
    let enabled = response.enabled();
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, enabled, selected, name)
    });
    response.ctx.accesskit_node_builder(response.id, |node| {
        use egui::accesskit::Role;
        node.set_role(Role::TreeItem);
        node.set_label(name);
        node.set_level(usize::from(level));
        node.set_selected(selected);
        if let Some(on) = expanded {
            node.set_expanded(on);
        }
    });
}

/// Give a combo box the name a screen reader announces, built on the same
/// AccessKit label as [`Named::named`].
///
/// # Rules
/// - The name says what the list chooses, not the current value.
/// - Prefer a visible label in the row when there is room.
///
/// # Dependencies
/// - crates/ui-egui/src/e2e/shell.rs
///
/// # Do not
/// - Use on buttons; those use `name_control`.
pub(crate) fn name_combo(response: &Response, name: &str) {
    response
        .ctx
        .accesskit_node_builder(response.id, |node| node.set_label(name));
}

/// Give a field a spoken name in one call: `ui.add(field).named(&t!(key))`.
///
/// # Rules
/// - The name is short and says what the field holds, not its value.
/// - Does nothing while no screen reader is attached.
/// - English names come from the text catalog through `t!(...)`.
///
/// # Dependencies
/// - `crates/text/strings/en.json` holds the English screen reader names passed
///   through the `t!` macro and [`Named::named`].
/// - `crates/ui-egui/src/e2e/shell.rs` gate counts controls left without a name.
///
/// # Do not
/// - Pass a string literal; the scan test in this file fails when one appears.
/// - Use it on a button; buttons use `name_control`.
pub(crate) trait Named {
    /// Set the accessible name and hand the response back.
    fn named(self, name: &str) -> Self;
}

impl Named for Response {
    fn named(self, name: &str) -> Self {
        self.ctx
            .accesskit_node_builder(self.id, |node| node.set_label(name));
        self
    }
}

/// Make a painted line of text a polite live region, so a screen reader
/// reads it when its words change without moving keyboard focus (WCAG
/// 4.1.3 Status Messages). The node label is always the visible text, and
/// the adapter only speaks when that label differs from the last frame, so
/// an unchanged message is never read twice.
///
/// # Rules
/// - Call it on the response of the label that paints `text`, every frame.
/// - Does nothing while no screen reader is attached.
///
/// # Dependencies
/// - `crates/ui-egui/src/lib.rs` status panel is the only caller.
///
/// # Do not
/// - Use `Live::Assertive`; status messages must never interrupt speech.
pub(crate) fn announce_status(ctx: &Context, response: &Response, text: &str) {
    ctx.accesskit_node_builder(response.id, |node| {
        node.set_live(egui::accesskit::Live::Polite);
        node.set_label(text);
    });
}

/// Keep the egui zoom factor and the saved scale in step. A change made
/// with the keyboard zoom keys is adopted into the preference; a change
/// made in Settings is pushed to egui.
pub(crate) fn sync_ui_scale(ctx: &Context, scale: &mut f32) {
    let key = Id::new("a11y-applied-ui-scale");
    let zoom = ctx.zoom_factor();
    let last = ctx.data(|d| d.get_temp::<f32>(key)).unwrap_or(zoom);
    *scale = clamp_ui_scale(*scale);
    let applied = if (zoom - last).abs() > 1e-4 {
        // Zoomed from the keyboard since the last frame.
        clamp_ui_scale(zoom)
    } else {
        *scale
    };
    *scale = applied;
    if (zoom - applied).abs() > 1e-4 {
        ctx.set_zoom_factor(applied);
    }
    ctx.data_mut(|d| d.insert_temp(key, applied));
}

/// Draw a clear ring around the widget that has keyboard focus. Stock
/// egui widgets only shade a focused control; this makes the position
/// obvious on every dock, menu and tab.
pub(crate) fn paint_focus_ring(ctx: &Context, color: Color32) {
    let Some(id) = ctx.memory(|m| m.focused()) else {
        return;
    };
    let Some(response) = ctx.read_response(id) else {
        return;
    };
    if !response.rect.is_finite() || response.rect.width() < 2.0 || response.rect.height() < 2.0 {
        return;
    }
    ctx.layer_painter(LayerId::new(Order::Foreground, Id::new("a11y-focus-ring")))
        .rect_stroke(
            response.rect.expand(2.0),
            egui::CornerRadius::same(5),
            Stroke::new(2.0, color),
            StrokeKind::Outside,
        );
}

#[cfg(test)]
pub(crate) mod audit {
    use super::*;
    use egui::accesskit::Role;

    /// Roles a person can act on; each must carry a name.
    pub(crate) fn needs_name(role: Role) -> bool {
        matches!(
            role,
            Role::Button
                | Role::CheckBox
                | Role::RadioButton
                | Role::ComboBox
                | Role::TextInput
                | Role::MultilineTextInput
                | Role::Slider
                | Role::SpinButton
                | Role::Tab
                | Role::MenuItem
                | Role::Link
                | Role::TreeItem
        )
    }

    /// Every interactive node in this frame's accessibility tree, as
    /// (node id, role, name). The name is empty when the control announces
    /// nothing. The node id is egui's widget id, which stays the same from
    /// run to run for the same screen.
    pub(crate) fn nodes(output: &egui::FullOutput) -> Vec<(u64, Role, String)> {
        let Some(update) = &output.platform_output.accesskit_update else {
            return Vec::new();
        };
        update
            .nodes
            .iter()
            .filter(|(_, node)| needs_name(node.role()))
            .map(|(id, node)| {
                (
                    id.0,
                    node.role(),
                    node.label().unwrap_or_default().trim().to_owned(),
                )
            })
            .collect()
    }

    /// Every interactive node in this frame's accessibility tree, as
    /// (role, name).
    pub(crate) fn interactive_nodes(output: &egui::FullOutput) -> Vec<(Role, String)> {
        nodes(output)
            .into_iter()
            .map(|(_, role, name)| (role, name))
            .collect()
    }

    /// The name of whatever holds keyboard focus after this frame.
    pub(crate) fn focused_name(ctx: &Context, output: &egui::FullOutput) -> Option<String> {
        let id = ctx.memory(|m| m.focused())?;
        let update = output.platform_output.accesskit_update.as_ref()?;
        let target = id.accesskit_id();
        update
            .nodes
            .iter()
            .find(|(node_id, _)| *node_id == target)
            .and_then(|(_, node)| node.label().map(str::to_owned))
    }
}

#[cfg(test)]
mod named_catalog {
    use std::path::{Path, PathBuf};

    fn walk_rs(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
        for entry in std::fs::read_dir(dir).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let path = entry.path();
            if path.is_dir() {
                if path.file_name().is_some_and(|n| n == "e2e") {
                    continue;
                }
                walk_rs(&path, out)?;
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
        Ok(())
    }

    /// Every `.named(` call must load its text from the catalog so locales can translate it.
    #[test]
    fn accessible_names_read_from_the_text_catalog() -> Result<(), String> {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        walk_rs(&root, &mut files)?;
        let mut bad = Vec::new();
        for path in files {
            let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
            for (n, line) in text.lines().enumerate() {
                if line.trim_start().starts_with("//") {
                    continue;
                }
                if line.contains(".named(\"") {
                    bad.push(format!(
                        "{}:{}: {}",
                        path.strip_prefix(&root).unwrap_or(&path).display(),
                        n + 1,
                        line.trim()
                    ));
                }
            }
        }
        assert!(
            bad.is_empty(),
            "pass a catalog key through t!() instead of a string literal: {bad:?}"
        );
        Ok(())
    }
}
