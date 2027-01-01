//! The Rule sets page's "Add profile" flow: pick a ready made interface profile or a
//! file, read what it would add to this design, then apply it in one step.
//!
//! Context: issue #79. Nothing changes until Apply profile is pressed; the preview
//! comes from `Session::profile_preview`, and Apply runs `rules.profile_apply`, so
//! the whole profile is one undo step.
//! Local rules: a value is drawn as a default when the profile names no document
//! for it. All wording is in the text catalog (`rules.profile.*`). While the picker
//! list is open, built-in and user folder profiles are read once until it closes.
//!
//! # Dependencies
//! - crates/engine/src/profiles.rs (`profile_list`, `profile_read`, `profile_apply`)
//! - crates/ui-egui/src/path_chooser.rs (`Purpose::RuleProfile`)
//! - crates/ui-egui/src/ui_kit/button.rs
use crate::App;
use crate::path_chooser::Purpose;
use crate::ui_kit::button::{self, Size};
use pcbcraft_text::t;
use serde_json::{Value, json};

/// Where the flow stands.
#[derive(Default)]
pub(crate) enum Picker {
    /// Only the Add profile button shows.
    #[default]
    Closed,
    /// Built-in and user profiles already listed, with the last read error if any.
    List {
        note: Option<String>,
        profiles: Value,
    },
    /// What one profile would add.
    Preview(Box<Preview>),
}

/// One profile read against the design.
pub(crate) struct Preview {
    /// The `id` or `path` parameter that names the profile.
    source: Value,
    /// The design revision the preview was read at.
    revision: u64,
    plan: Value,
}

fn text<'a>(row: &'a Value, key: &str) -> &'a str {
    row.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn rows<'a>(plan: &'a Value, key: &str) -> &'a [Value] {
    plan.get(key)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn names(row: &Value, key: &str) -> String {
    rows(row, key)
        .iter()
        .filter_map(Value::as_str)
        .collect::<Vec<_>>()
        .join(", ")
}

fn value_label(field: &str) -> String {
    match field {
        "net_class.clearance" => t!("rules.profile.field.clearance"),
        "net_class.width" => t!("rules.profile.field.width"),
        "pair.gap" => t!("rules.profile.field.pair_gap"),
        "pair.length_tolerance" => t!("rules.profile.field.pair_length"),
        "pair_rule.clearance" => t!("rules.profile.field.keep_apart"),
        "net_class.min_width" => t!("rules.profile.field.min_width"),
        "net_class.max_width" => t!("rules.profile.field.max_width"),
        "net_class.target_length" => t!("rules.profile.field.target_length"),
        "net_class.length_tolerance" => t!("rules.profile.field.pair_length"),
        "net_class.target_impedance" | "pair.impedance" => t!("rules.profile.field.impedance"),
        "pair.impedance_tolerance" => t!("rules.profile.field.impedance_tolerance"),
        _ => t!("rules.profile.field.distance"),
    }
}

/// One rule area the profile would draw, with what it keeps out.
fn area_line(area: &Value) -> String {
    let number = |key: &str| area.get(key).and_then(Value::as_f64).unwrap_or_default();
    let line = t!(
        "rules.profile.area",
        name = text(area, "name"),
        width = number("width"),
        height = number("height"),
        x = number("x"),
        y = number("y"),
        clearance = number("clearance")
    );
    match text(area, "forbid") {
        "" => line,
        forbid => t!("rules.profile.area.forbid", line = line, forbid = forbid),
    }
}

impl App {
    /// The `from <profile>` mark beside a class or pair a profile wrote.
    pub(crate) fn profile_mark(&self, ui: &mut egui::Ui, profile: Option<&str>) {
        if let Some(profile) = profile {
            ui.label(
                crate::fonts::caption(t!("rules.profile.from", profile = profile))
                    .color(self.muted()),
            )
            .on_hover_text(t!("rules.profile.from.tip"));
        }
    }

    /// Read a profile against the design and show it, or say why it cannot be read.
    pub(crate) fn preview_profile(&mut self, source: Value) {
        let read = self
            .session
            .lock()
            .map_err(|_| t!("dialogs.run.session_unavailable"))
            .and_then(|session| session.profile_preview(&source).map_err(|e| e.to_string()));
        match read {
            Ok(plan) => {
                self.profile_picker = Picker::Preview(Box::new(Preview {
                    source,
                    revision: self.revision,
                    plan,
                }));
            }
            Err(reason) => self.open_profile_list(Some(reason)),
        }
    }

    fn fetch_profile_list(&self) -> Value {
        #[cfg(test)]
        profile_list_reads_record();
        self.session
            .lock()
            .map(|session| {
                pcbcraft_engine::profiles::profile_list(&session.project, &session.config)
            })
            .unwrap_or_else(|_| json!({"profiles": [], "skipped": []}))
    }

    fn open_profile_list(&mut self, note: Option<String>) {
        self.profile_picker = Picker::List {
            note,
            profiles: self.fetch_profile_list(),
        };
    }

    /// The Add profile button and, once pressed, the list or the preview below it.
    pub(crate) fn rule_profiles_ui(&mut self, ui: &mut egui::Ui) {
        match std::mem::take(&mut self.profile_picker) {
            Picker::Closed => {
                if button::secondary_button(
                    ui,
                    None,
                    &t!("rules.profile.add"),
                    &t!("rules.profile.add.tip"),
                    Size::Normal,
                    true,
                )
                .clicked()
                {
                    self.open_profile_list(None);
                }
            }
            Picker::List { note, profiles } => {
                let note = note.clone();
                let profiles = profiles.clone();
                self.profile_picker = Picker::List {
                    note: note.clone(),
                    profiles: profiles.clone(),
                };
                ui.group(|ui| self.profile_list_ui(ui, note.as_deref(), &profiles));
            }
            Picker::Preview(preview) => {
                if preview.revision == self.revision {
                    let source = preview.source.clone();
                    let plan = preview.plan.clone();
                    self.profile_picker = Picker::Preview(preview);
                    ui.group(|ui| self.profile_preview_ui(ui, source, &plan));
                } else {
                    // The design moved on, so the matched nets may have too.
                    self.preview_profile(preview.source);
                    ui.ctx().request_repaint();
                }
            }
        }
    }

    fn profile_list_ui(&mut self, ui: &mut egui::Ui, note: Option<&str>, list: &Value) {
        ui.horizontal_wrapped(|ui| {
            if button::ghost_button(
                ui,
                None,
                &t!("rules.profile.close"),
                &t!("rules.profile.close.tip"),
                Size::Small,
                true,
            )
            .clicked()
            {
                self.profile_picker = Picker::Closed;
            }
            if button::ghost_button(
                ui,
                None,
                &t!("rules.profile.from_file"),
                &t!("rules.profile.from_file.tip"),
                Size::Small,
                true,
            )
            .clicked()
            {
                if self.host.takes_bytes() {
                    self.webfs_pick_profile();
                } else {
                    self.open_chooser(Purpose::RuleProfile);
                }
            }
        });
        if let Some(note) = note {
            ui.colored_label(ui.visuals().error_fg_color, note);
        }
        for profile in rows(list, "profiles") {
            let name = text(profile, "name");
            if button::secondary_button(
                ui,
                None,
                name,
                &t!("rules.profile.row.tip", name = name),
                Size::Small,
                true,
            )
            .clicked()
            {
                self.preview_profile(json!({"id": text(profile, "id")}));
            }
            ui.label(crate::fonts::caption(text(profile, "summary")).color(self.muted()));
        }
        let skipped = rows(list, "skipped");
        if !skipped.is_empty() {
            ui.add_space(4.0);
            ui.label(
                crate::fonts::caption(t!("rules.profile.skipped.heading")).color(self.muted()),
            )
            .on_hover_text(t!("rules.profile.skipped.heading.tip"));
            for line in skipped {
                let Some(line) = line.as_str() else {
                    continue;
                };
                let (name, reason) = line.split_once(": ").unwrap_or((line, ""));
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    t!("rules.profile.skipped.row", name = name, reason = reason),
                );
            }
        }
    }

    fn profile_preview_ui(&mut self, ui: &mut egui::Ui, source: Value, plan: &Value) {
        ui.label(egui::RichText::new(text(plan, "name")).strong());
        for class in rows(plan, "classes") {
            let nets = names(class, "nets");
            let nets = if nets.is_empty() {
                t!(
                    "rules.profile.no_nets",
                    patterns = names(class, "unmatched_patterns")
                )
            } else {
                nets
            };
            ui.label(t!(
                "rules.profile.class",
                name = text(class, "name"),
                nets = nets
            ));
        }
        let mut missing = Vec::new();
        for pair in rows(plan, "pairs") {
            ui.label(t!(
                "rules.profile.pair",
                name = text(pair, "name"),
                net_p = text(pair, "net_p"),
                net_n = text(pair, "net_n")
            ));
            let lacking = names(pair, "missing");
            if !lacking.is_empty() {
                missing.push(lacking);
            }
        }
        ui.add_space(4.0);
        for row in rows(plan, "values") {
            let label = value_label(text(row, "field"));
            let item = text(row, "item");
            let value = row.get("value").and_then(Value::as_f64).unwrap_or_default();
            let line = match text(row, "unit") {
                "ohm" => t!(
                    "rules.profile.value.ohm",
                    label = label,
                    item = item,
                    value = value
                ),
                "percent" => t!(
                    "rules.profile.value.percent",
                    label = label,
                    item = item,
                    value = value
                ),
                _ => t!(
                    "rules.profile.value",
                    label = label,
                    item = item,
                    value = value
                ),
            };
            if row.get("cited").and_then(Value::as_bool) == Some(true) {
                ui.label(line).on_hover_text(text(row, "source"));
            } else {
                ui.label(
                    egui::RichText::new(t!("rules.profile.default", line = line))
                        .color(self.muted()),
                )
                .on_hover_text(t!("rules.profile.default.tip"));
            }
        }
        for area in rows(plan, "areas") {
            ui.label(area_line(area));
        }
        let unchecked = names(plan, "unsupported");
        if !unchecked.is_empty() {
            ui.label(
                crate::fonts::caption(t!("rules.profile.unchecked", items = unchecked))
                    .color(self.muted()),
            )
            .on_hover_text(t!("rules.profile.unchecked.tip"));
        }
        let blocked = !missing.is_empty();
        if blocked {
            ui.label(t!("rules.profile.missing", nets = missing.join(", ")));
        }
        ui.horizontal_wrapped(|ui| {
            let tip = if blocked {
                t!("rules.profile.apply.blocked.tip")
            } else {
                t!("rules.profile.apply.tip")
            };
            if button::primary_button(
                ui,
                None,
                &t!("rules.profile.apply"),
                &tip,
                Size::Normal,
                !blocked,
            )
            .clicked()
            {
                self.run("rules.profile_apply", source);
                self.profile_picker = Picker::Closed;
            }
            if button::ghost_button(
                ui,
                None,
                &t!("rules.profile.back"),
                &t!("rules.profile.back.tip"),
                Size::Normal,
                true,
            )
            .clicked()
            {
                self.open_profile_list(None);
            }
        });
    }
}

#[cfg(test)]
std::thread_local! {
    static PROFILE_LIST_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
fn profile_list_reads_record() {
    PROFILE_LIST_READS.with(|reads| reads.set(reads.get() + 1));
}

#[cfg(test)]
pub(crate) fn reset_profile_list_reads_for_test() {
    PROFILE_LIST_READS.with(|reads| reads.set(0));
}

#[cfg(test)]
pub(crate) fn profile_list_reads_for_test() -> usize {
    PROFILE_LIST_READS.with(|reads| reads.get())
}

#[cfg(test)]
mod profile_list_read_counter {
    use super::{
        profile_list_reads_for_test, profile_list_reads_record, reset_profile_list_reads_for_test,
    };

    #[test]
    fn reads_on_one_thread_do_not_change_another_threads_count() -> Result<(), String> {
        reset_profile_list_reads_for_test();
        profile_list_reads_record();
        profile_list_reads_record();
        let other = std::thread::spawn(|| {
            reset_profile_list_reads_for_test();
            profile_list_reads_record();
            profile_list_reads_for_test()
        })
        .join()
        .map_err(|_| "thread join failed".to_string())?;
        assert_eq!(other, 1, "each test thread keeps its own read count");
        assert_eq!(
            profile_list_reads_for_test(),
            2,
            "parallel tests must not add to this thread's count"
        );
        Ok(())
    }
}
