//! Plugin root, approval and export on the Manufacture outputs aside.
//!
//! # Rules
//! - Listing and export call the same engine commands as MCP; approval is stored beside the root.
//! - Export stays disabled until the chosen plugin is approved at its current hash.
//!
//! # Dependencies
//! - crates/engine/src/plugins.rs
//! - `plugins.list`
//! - crates/engine/src/plugins.rs
//! - `plugins.approve`
//! - crates/engine/src/plugins.rs
//! - `plugins.export`
//! - crates/ui-egui/src/workspace.rs (Manufacture left aside)
//!
//! # Do not
//! - Load plugin folders without a path the person typed or picked.
use crate::{App, fonts, targets};
use pcbcraft_text::t;
use serde_json::{Value, json};

/// Cached list payload from the last refresh.
#[derive(Default)]
pub(crate) struct State {
    pub last_json: Value,
}

struct PluginExportTemplate {
    id: String,
    description: String,
    output_name: Option<String>,
}

/// Button label for one export template; `single_template` uses the generic export phrase.
fn plugin_export_button_label(single_template: bool, template: &PluginExportTemplate) -> String {
    if single_template {
        return t!("plugins.panel.export");
    }
    t!(
        "plugins.panel.export_named",
        name = template_export_name(template)
    )
}

fn template_export_name(template: &PluginExportTemplate) -> &str {
    if template.description.is_empty() {
        template.id.as_str()
    } else {
        template.description.as_str()
    }
}

/// True when the export label would not fit the aside and the button should ellipsize it.
fn plugin_export_button_label_shortened(ui: &egui::Ui, full: &str) -> bool {
    let pad = ui.style().spacing.button_padding.x;
    let room = (ui.available_width() - 2.0 * pad).max(0.0);
    let font = ui
        .style()
        .text_styles
        .get(&egui::TextStyle::Button)
        .cloned()
        .unwrap_or_else(egui::FontId::default);
    let galley =
        ui.painter()
            .layout_no_wrap(full.to_owned(), font.clone(), egui::Color32::PLACEHOLDER);
    if galley.size().x <= room {
        return false;
    }
    let mut job =
        egui::text::LayoutJob::simple_singleline(full.to_owned(), font, egui::Color32::PLACEHOLDER);
    job.wrap = egui::text::TextWrapping::truncate_at_width(room);
    ui.painter().layout_job(job).elided
}

/// Hover text on a disabled export button before approval.
fn plugin_export_button_disabled_tooltip(
    template: &PluginExportTemplate,
    shortened: bool,
) -> String {
    if shortened {
        return format!(
            "{}\n{}",
            t!("plugins.panel.export_blocked.tip"),
            template_export_name(template)
        );
    }
    t!("plugins.panel.export_blocked.tip")
}

/// Hover text for one export template; a shortened label shows the full template name here.
fn plugin_export_button_tooltip(
    single_template: bool,
    template: &PluginExportTemplate,
    label_shortened: bool,
) -> String {
    if label_shortened {
        return template_export_name(template).to_owned();
    }
    if single_template {
        if template.description.is_empty() {
            return t!("plugins.panel.export.tip");
        }
        return template.description.clone();
    }
    if let Some(file) = template
        .output_name
        .as_deref()
        .filter(|name| !name.is_empty())
    {
        return t!("plugins.panel.export_named.tip", file = file);
    }
    t!("plugins.panel.export_named_no_output.tip")
}

struct PluginRow {
    id: String,
    name: String,
    version: String,
    license: String,
    hash: String,
    approved: bool,
    export_templates: Vec<PluginExportTemplate>,
}

enum PluginAction {
    Refresh,
    Approve(String),
    Export { id: String, template_id: String },
}

impl App {
    fn refresh_plugin_list(&mut self) {
        let root = self.preferences.plugin_root.trim();
        if root.is_empty() {
            self.plugins_ui.last_json = Value::Null;
            return;
        }
        self.plugins_ui.last_json = self.run_and_keep("plugins.list", json!({"root": root}));
    }

    fn plugin_rows(&self) -> Vec<PluginRow> {
        let Some(plugins) = self
            .plugins_ui
            .last_json
            .get("plugins")
            .and_then(Value::as_array)
        else {
            return Vec::new();
        };
        plugins
            .iter()
            .filter_map(|plugin| {
                let id = plugin.get("id")?.as_str()?.to_owned();
                let export_templates = plugin
                    .get("export_templates")
                    .and_then(Value::as_array)
                    .map(|templates| {
                        templates
                            .iter()
                            .filter_map(|t| {
                                let output_name = match t.get("output_name") {
                                    Some(Value::String(name)) if !name.is_empty() => {
                                        Some(name.clone())
                                    }
                                    _ => None,
                                };
                                Some(PluginExportTemplate {
                                    id: t.get("id")?.as_str()?.to_owned(),
                                    description: t
                                        .get("description")
                                        .and_then(Value::as_str)
                                        .unwrap_or("")
                                        .to_owned(),
                                    output_name,
                                })
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                Some(PluginRow {
                    name: plugin
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned(),
                    version: plugin
                        .get("version")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned(),
                    license: plugin
                        .get("license")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned(),
                    hash: plugin
                        .get("manifest_hash")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned(),
                    approved: plugin.get("approved").and_then(Value::as_bool) == Some(true),
                    id,
                    export_templates,
                })
            })
            .collect()
    }

    fn run_plugin_action(&mut self, action: PluginAction) {
        match action {
            PluginAction::Refresh => self.refresh_plugin_list(),
            PluginAction::Approve(id) => {
                let root = self.preferences.plugin_root.trim().to_owned();
                self.run_and_keep("plugins.approve", json!({"root": root, "plugin_id": id}));
                self.refresh_plugin_list();
            }
            PluginAction::Export { id, template_id } => {
                let root = self.preferences.plugin_root.trim().to_owned();
                let directory = self.make_directory();
                let result = self.run_and_keep(
                    "plugins.export",
                    json!({
                        "root": root,
                        "plugin_id": id,
                        "template_id": template_id,
                        "directory": directory,
                    }),
                );
                if result.get("file").is_some() {
                    self.message = t!(
                        "plugins.panel.export_done",
                        file = result["file"].as_str().unwrap_or("")
                    );
                }
            }
        }
    }

    /// The plugin export card on the Manufacture outputs list.
    pub(crate) fn plugins_outputs_ui(&mut self, ui: &mut egui::Ui) {
        let muted = self.muted();
        let rows = self.plugin_rows();
        let list_missing =
            !self.preferences.plugin_root.trim().is_empty() && self.plugins_ui.last_json.is_null();
        let mut action = None;
        ui.add_space(8.0);
        egui::Frame::NONE
            .inner_margin(egui::Margin::symmetric(12, 0))
            .show(ui, |ui| {
                egui::Frame::group(ui.style())
                    .inner_margin(egui::Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(egui::RichText::new(t!("plugins.panel.title")).strong())
                            .on_hover_text(t!("plugins.panel.title.tip"));
                        ui.add_space(4.0);
                        ui.label(fonts::caption(t!("plugins.panel.root_label")).color(muted));
                        ui.add(targets::text_field(&mut self.preferences.plugin_root))
                            .on_hover_text(t!("plugins.panel.root.tip"));
                        ui.horizontal(|ui| {
                            if ui
                                .button(t!("plugins.panel.refresh"))
                                .on_hover_text(t!("plugins.panel.refresh.tip"))
                                .clicked()
                            {
                                action = Some(PluginAction::Refresh);
                            }
                        });
                        if list_missing {
                            ui.label(
                                fonts::caption(t!("plugins.panel.press_refresh")).color(muted),
                            );
                            return;
                        }
                        if rows.is_empty() && !self.preferences.plugin_root.trim().is_empty() {
                            ui.label(fonts::caption(t!("plugins.panel.none_found")).color(muted));
                            return;
                        }
                        for row in rows {
                            ui.add_space(6.0);
                            ui.separator();
                            ui.label(egui::RichText::new(&row.name).strong());
                            ui.label(
                                fonts::caption(format!("{} · {}", row.version, row.license))
                                    .color(muted),
                            )
                            .on_hover_text(t!("plugins.panel.meta.tip"));
                            ui.label(fonts::caption(&row.hash).color(muted))
                                .on_hover_text(t!("plugins.panel.hash.tip"));
                            if row.approved {
                                ui.label(fonts::caption(t!("plugins.panel.approved")).color(muted))
                                    .on_hover_text(t!("plugins.panel.approved.tip"));
                            } else if ui
                                .button(t!("plugins.panel.approve"))
                                .on_hover_text(t!("plugins.panel.approve.tip"))
                                .clicked()
                            {
                                action = Some(PluginAction::Approve(row.id.clone()));
                            }
                            let single_template = row.export_templates.len() == 1;
                            for template in &row.export_templates {
                                let export_enabled = row.approved;
                                let full_label =
                                    plugin_export_button_label(single_template, template);
                                let shortened =
                                    plugin_export_button_label_shortened(ui, &full_label);
                                let export_tip = plugin_export_button_tooltip(
                                    single_template,
                                    template,
                                    shortened,
                                );
                                let disabled_tip =
                                    plugin_export_button_disabled_tooltip(template, shortened);
                                let button = egui::Button::new(&full_label)
                                    .truncate()
                                    .min_size(egui::vec2(ui.available_width(), 0.0));
                                if ui
                                    .add_enabled(export_enabled, button)
                                    .on_hover_text(export_tip)
                                    .on_disabled_hover_text(disabled_tip)
                                    .clicked()
                                {
                                    action = Some(PluginAction::Export {
                                        id: row.id.clone(),
                                        template_id: template.id.clone(),
                                    });
                                }
                            }
                        }
                    });
            });
        if let Some(pending) = action {
            self.run_plugin_action(pending);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multi_template_export_label_names_the_template_in_english() {
        let template = PluginExportTemplate {
            id: "pin-map-csv".into(),
            description: "Comma-separated pin map for spreadsheets".into(),
            output_name: Some("pin-map.csv".into()),
        };
        let label = plugin_export_button_label(false, &template);
        assert_eq!(
            label, "Export Comma-separated pin map for spreadsheets",
            "the label must say export and use the template description"
        );
    }

    #[test]
    fn multi_template_export_label_falls_back_to_template_id() {
        let template = PluginExportTemplate {
            id: "pin-map-csv".into(),
            description: String::new(),
            output_name: None,
        };
        let label = plugin_export_button_label(false, &template);
        assert_eq!(
            label, "Export pin-map-csv",
            "an empty description must still name the template by id"
        );
    }

    #[test]
    fn multi_template_export_tooltip_differs_from_label() {
        let template = PluginExportTemplate {
            id: "pin-map-csv".into(),
            description: "Comma-separated pin map for spreadsheets".into(),
            output_name: Some("pin-map.csv".into()),
        };
        let label = plugin_export_button_label(false, &template);
        let tip = plugin_export_button_tooltip(false, &template, false);
        assert_ne!(
            tip, label,
            "the tooltip must not repeat the button label for multi-template exports"
        );
        assert_eq!(
            tip,
            t!("plugins.panel.export_named.tip", file = "pin-map.csv"),
            "multi-template tips must come from the string catalog with the output file name"
        );
    }

    #[test]
    fn export_tooltip_when_output_name_is_null() {
        let template = PluginExportTemplate {
            id: "pin-map-csv".into(),
            description: "Comma-separated pin map for spreadsheets".into(),
            output_name: None,
        };
        let label = plugin_export_button_label(false, &template);
        let tip = plugin_export_button_tooltip(false, &template, false);
        assert_ne!(tip, label, "a missing output name must not copy the label");
        assert_eq!(
            tip,
            t!("plugins.panel.export_named_no_output.tip"),
            "a missing output name must use the catalog fallback tip"
        );
    }

    #[test]
    fn single_template_shows_description_not_only_generic_label() {
        let template = PluginExportTemplate {
            id: "pin-map-tsv".into(),
            description: "Tab-separated pin map for tooling".into(),
            output_name: Some("pin-map.tsv".into()),
        };
        let label = plugin_export_button_label(true, &template);
        let tip = plugin_export_button_tooltip(true, &template, false);
        assert_eq!(
            label, "Export template",
            "one template keeps the generic label"
        );
        assert_eq!(
            tip, "Tab-separated pin map for tooling",
            "one template puts the description in the tooltip"
        );
    }

    #[test]
    fn plugin_export_strings_come_from_catalog() {
        let template = PluginExportTemplate {
            id: "pin-map-csv".into(),
            description: "Comma-separated pin map for spreadsheets".into(),
            output_name: Some("pin-map.csv".into()),
        };
        let tip = plugin_export_button_tooltip(false, &template, false);
        assert_eq!(
            tip,
            t!("plugins.panel.export_named.tip", file = "pin-map.csv"),
            "multi-template tips must come from the string catalog"
        );
    }

    #[test]
    fn shortened_multi_template_export_tooltip_shows_full_description() {
        let template = PluginExportTemplate {
            id: "pin-map-csv".into(),
            description: "Comma-separated pin map for spreadsheets".into(),
            output_name: Some("pin-map.csv".into()),
        };
        let tip = plugin_export_button_tooltip(false, &template, true);
        assert_eq!(
            tip, "Comma-separated pin map for spreadsheets",
            "a shortened label must put the full template description in the tooltip"
        );
    }

    #[test]
    fn shortened_disabled_export_tooltip_includes_full_description() {
        let template = PluginExportTemplate {
            id: "pin-map-csv".into(),
            description: "Comma-separated pin map for spreadsheets".into(),
            output_name: Some("pin-map.csv".into()),
        };
        let tip = plugin_export_button_disabled_tooltip(&template, true);
        assert!(
            tip.contains("Comma-separated pin map for spreadsheets"),
            "a shortened disabled export must still name the full template: {tip}"
        );
        assert!(
            tip.contains(&t!("plugins.panel.export_blocked.tip")),
            "the disabled tip must still explain approval: {tip}"
        );
    }
}
