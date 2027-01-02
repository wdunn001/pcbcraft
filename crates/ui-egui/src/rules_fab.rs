//! Fabrication limits of the Analyze rule pages: the maker preset picker, one
//! field per limit, and the class-to-class gap table. Per-class decoupling
//! distance is edited through `class_decoupling_limit` from the shared net
//! class card. Every value is shown with a muted word saying where it came from.
//!
//! # Rules
//! - Every change goes through an engine command; this file holds no rule data.
//! - Text comes from the catalog (`rules.fab.*` in crates/text/strings/en.json).
//! - Draft numbers live in egui memory, not in `App`, so lib.rs stays small.
//!
//! # Dependencies
//! - crates/doc/src/fab.rs
//! - crates/engine/src/lib.rs#rules.preset_apply
//! - crates/engine/src/lib.rs#rules.decoupling_set
//! - crates/text/strings/en.json

use super::*;
use pcbcraft_doc::{FabRules, fab_preset, fab_preset_list};

/// What kind of number a field holds, for its range and unit.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// Millimetres, 0.001 to 100.
    Mm,
    /// A plain ratio, 1 to 50.
    Ratio,
    /// Millimetres, 0 to 0.5 (plating allowance).
    Plating,
    /// Decoupling pad-to-pad limit, 0.1 to 50 mm.
    DecouplingDistance,
}

impl Kind {
    fn range(self) -> (f64, f64) {
        match self {
            Kind::Mm => (0.001, 100.0),
            Kind::Ratio => (1.0, 50.0),
            Kind::Plating => (0.0, 0.5),
            Kind::DecouplingDistance => (0.1, 50.0),
        }
    }
    fn unit(self) -> &'static str {
        if self == Kind::Ratio { "" } else { " mm" }
    }
}

/// One fabrication limit: the `board.rules.set` key, its catalog label and
/// tooltip, and what kind of number it is.
struct FabField {
    key: &'static str,
    label: &'static str,
    tip: &'static str,
    kind: Kind,
}

const FAB_FIELDS: [FabField; 19] = [
    FabField {
        key: "min_track",
        label: "rules.fab.min_track",
        tip: "rules.fab.min_track.tip",
        kind: Kind::Mm,
    },
    FabField {
        key: "min_space",
        label: "rules.fab.min_space",
        tip: "rules.fab.min_space.tip",
        kind: Kind::Mm,
    },
    FabField {
        key: "min_drill",
        label: "rules.fab.min_drill",
        tip: "rules.fab.min_drill.tip",
        kind: Kind::Mm,
    },
    FabField {
        key: "min_npth",
        label: "rules.fab.min_npth",
        tip: "rules.fab.min_npth.tip",
        kind: Kind::Mm,
    },
    FabField {
        key: "min_ring_via",
        label: "rules.fab.min_ring_via",
        tip: "rules.fab.min_ring_via.tip",
        kind: Kind::Mm,
    },
    FabField {
        key: "min_ring_pth",
        label: "rules.fab.min_ring_pth",
        tip: "rules.fab.min_ring_pth.tip",
        kind: Kind::Mm,
    },
    FabField {
        key: "hole_to_hole_via",
        label: "rules.fab.hole_to_hole_via",
        tip: "rules.fab.hole_to_hole_via.tip",
        kind: Kind::Mm,
    },
    FabField {
        key: "hole_to_hole_pad",
        label: "rules.fab.hole_to_hole_pad",
        tip: "rules.fab.hole_to_hole_pad.tip",
        kind: Kind::Mm,
    },
    FabField {
        key: "hole_to_copper_via",
        label: "rules.fab.hole_to_copper_via",
        tip: "rules.fab.hole_to_copper_via.tip",
        kind: Kind::Mm,
    },
    FabField {
        key: "hole_to_copper_pth",
        label: "rules.fab.hole_to_copper_pth",
        tip: "rules.fab.hole_to_copper_pth.tip",
        kind: Kind::Mm,
    },
    FabField {
        key: "hole_to_copper_npth",
        label: "rules.fab.hole_to_copper_npth",
        tip: "rules.fab.hole_to_copper_npth.tip",
        kind: Kind::Mm,
    },
    FabField {
        key: "edge_routed",
        label: "rules.fab.edge_routed",
        tip: "rules.fab.edge_routed.tip",
        kind: Kind::Mm,
    },
    FabField {
        key: "edge_vscore",
        label: "rules.fab.edge_vscore",
        tip: "rules.fab.edge_vscore.tip",
        kind: Kind::Mm,
    },
    FabField {
        key: "silk_line",
        label: "rules.fab.silk_line",
        tip: "rules.fab.silk_line.tip",
        kind: Kind::Mm,
    },
    FabField {
        key: "silk_text_height",
        label: "rules.fab.silk_text_height",
        tip: "rules.fab.silk_text_height.tip",
        kind: Kind::Mm,
    },
    FabField {
        key: "silk_to_pad",
        label: "rules.fab.silk_to_pad",
        tip: "rules.fab.silk_to_pad.tip",
        kind: Kind::Mm,
    },
    FabField {
        key: "mask_dam",
        label: "rules.fab.mask_dam",
        tip: "rules.fab.mask_dam.tip",
        kind: Kind::Mm,
    },
    FabField {
        key: "max_aspect_ratio",
        label: "rules.fab.max_aspect_ratio",
        tip: "rules.fab.max_aspect_ratio.tip",
        kind: Kind::Ratio,
    },
    FabField {
        key: "plating_allowance",
        label: "rules.fab.plating_allowance",
        tip: "rules.fab.plating_allowance.tip",
        kind: Kind::Plating,
    },
];

/// A limit as a plain number, read by its key.
fn rule_value(rules: &FabRules, key: &str) -> Option<f64> {
    serde_json::to_value(rules)
        .ok()
        .and_then(|v| v.get(key).and_then(Value::as_f64))
}

/// Where a fabrication limit came from: the named preset when the number
/// still equals the preset's own, otherwise the person who typed it.
fn fab_origin(rules: &FabRules, key: &str, value: f64) -> String {
    if let Some(name) = rules.preset.as_deref()
        && let Some(preset) = fab_preset(name)
        && rule_value(&preset.rules, key).is_some_and(|p| (p - value).abs() < 1e-9)
    {
        return t!("rules.fab.origin.preset", name = name);
    }
    t!("rules.fab.origin.yours")
}

/// Give a number field the name a screen reader announces.
fn name_field(response: &egui::Response, name: &str) {
    let enabled = response.enabled();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::DragValue, enabled, name));
}

/// Parse a length or ratio typed into a fabrication or net-class rule field.
///
/// Accepts either `.` or `,` as the decimal marker (via [`crate::number_entry::parse_box`])
/// and ignores an optional trailing `mm` unit suffix.
fn parse_length_input(text: &str) -> Option<f64> {
    let trimmed = text.trim();
    let without_unit = trimmed.strip_suffix("mm").unwrap_or(trimmed).trim();
    crate::number_entry::parse_box(without_unit).ok()
}

/// A millimetre field that commits once, when the drag ends or the typed
/// number is accepted, so one edit is one undo step. An unset value reads
/// "not set". Returns the new number when it should be written.
fn commit_field(
    ui: &mut egui::Ui,
    salt: impl std::hash::Hash + std::fmt::Debug,
    name: &str,
    tip: &str,
    current: Option<f64>,
    kind: Kind,
) -> Option<f64> {
    let key = ui.id().with(salt);
    let stored: Option<f64> = ui.data(|d| d.get_temp(key));
    let mut v = stored.unwrap_or_else(|| current.unwrap_or(0.0));
    let (low, high) = kind.range();
    let unit = kind.unit();
    let unset = current.is_none();
    let field_w = ui.available_width().clamp(40.0, 160.0);
    let response = ui
        .add_sized(
            egui::vec2(field_w, ui.spacing().interact_size.y),
            egui::DragValue::new(&mut v)
                .speed(0.01)
                .range(0.0..=high)
                .custom_formatter(move |n, _| {
                    if n == 0.0 && unset {
                        t!("rules.fab.not_set")
                    } else {
                        format!("{n:.3}{unit}")
                    }
                })
                .custom_parser(parse_length_input),
        )
        .on_hover_text(tip);
    name_field(&response, name);
    if crate::number_entry::edit_cancelled(ui, &response) {
        ui.data_mut(|d| d.remove_temp::<f64>(key));
        return None;
    }
    if response.changed() {
        ui.data_mut(|d| d.insert_temp(key, v));
    }
    if (response.drag_stopped() || response.lost_focus())
        && ui.data(|d| d.get_temp::<f64>(key)).is_some()
    {
        ui.data_mut(|d| d.remove_temp::<f64>(key));
        if v >= low && v <= high && current.is_none_or(|c| (c - v).abs() > 1e-9) {
            return Some(v);
        }
    }
    None
}

/// Plain sentence when a decoupling limit is outside 0.1 to 50 mm.
fn decoupling_limit_range_message(low: f64, high: f64) -> String {
    t!(
        "rules.fab.decoupling_limit.range",
        low = format!("{low:.3}"),
        high = format!("{high:.3}")
    )
}

/// Decide whether a committed decoupling limit should be written.
fn decoupling_limit_after_commit(v: f64, stored_mm: Option<f64>) -> Result<Option<f64>, String> {
    let (low, high) = Kind::DecouplingDistance.range();
    if v < low || v > high {
        return Err(decoupling_limit_range_message(low, high));
    }
    if stored_mm.is_some_and(|c| (c - v).abs() <= 1e-9) {
        return Ok(None);
    }
    Ok(Some(v))
}

/// Temp slot for a refused decoupling limit sentence, scoped to one project view.
fn decoupling_limit_error_slot(
    project_path: &str,
    revision: u64,
    class_id: pcbcraft_doc::Id,
) -> egui::Id {
    egui::Id::new(("decoupling-limit-error", project_path, revision, class_id))
}

/// Temp slot for the revision the sentence was raised at. It is shared by every
/// project view, so a sentence left in an older view's slot is not shown again.
fn decoupling_limit_error_revision_slot(class_id: pcbcraft_doc::Id) -> egui::Id {
    egui::Id::new(("decoupling-limit-error-rev", class_id))
}

/// What the decoupling limit field did this frame.
enum DecouplingLimitCommit {
    Written(f64),
    Unchanged,
    Refused(String),
    Cancelled,
}

/// Keep or drop the range sentence under the field after one UI frame.
fn decoupling_limit_range_message_state(
    showing: Option<&str>,
    message_revision: Option<u64>,
    app_revision: u64,
    commit: Option<DecouplingLimitCommit>,
    use_default: bool,
) -> (Option<String>, Option<u64>) {
    match commit {
        Some(DecouplingLimitCommit::Refused(why)) => (Some(why), Some(app_revision)),
        Some(DecouplingLimitCommit::Written(_))
        | Some(DecouplingLimitCommit::Unchanged)
        | Some(DecouplingLimitCommit::Cancelled) => (None, None),
        None if use_default => (None, None),
        None if showing.is_some() && message_revision != Some(app_revision) => (None, None),
        None => (showing.map(str::to_string), message_revision),
    }
}

/// A millimetre field for the class decoupling limit. It always shows a
/// number: the class limit when set, otherwise the project default.
fn commit_decoupling_limit(
    ui: &mut egui::Ui,
    salt: impl std::hash::Hash + std::fmt::Debug,
    name: &str,
    tip: &str,
    shown_mm: f64,
    stored_mm: Option<f64>,
) -> Option<DecouplingLimitCommit> {
    let key = ui.id().with(salt);
    let draft: Option<f64> = ui.data(|d| d.get_temp(key));
    let mut v = draft.unwrap_or(shown_mm);
    let kind = Kind::DecouplingDistance;
    let unit = kind.unit();
    let field_w = ui.available_width().clamp(40.0, 160.0);
    let response = ui
        .add_sized(
            egui::vec2(field_w, ui.spacing().interact_size.y),
            egui::DragValue::new(&mut v)
                .speed(0.01)
                .custom_formatter(move |n, _| format!("{n:.3}{unit}"))
                .custom_parser(parse_length_input),
        )
        .on_hover_text(tip);
    name_field(&response, name);
    let editing_key = key.with("editing");
    if response.gained_focus() {
        ui.data_mut(|d| d.insert_temp(editing_key, true));
    }
    if crate::number_entry::edit_cancelled(ui, &response) {
        ui.data_mut(|d| {
            d.remove_temp::<f64>(key);
            d.remove_temp::<bool>(editing_key);
        });
        return Some(DecouplingLimitCommit::Cancelled);
    }
    if response.changed() {
        ui.data_mut(|d| d.insert_temp(key, v));
    }
    if response.drag_stopped() || response.lost_focus() {
        let had_draft = ui.data(|d| d.get_temp::<f64>(key)).is_some();
        let was_editing = ui
            .data(|d| d.get_temp::<bool>(editing_key))
            .unwrap_or(false);
        if had_draft || (was_editing && response.lost_focus()) {
            ui.data_mut(|d| {
                d.remove_temp::<f64>(key);
                d.remove_temp::<bool>(editing_key);
            });
            if !had_draft {
                return Some(DecouplingLimitCommit::Unchanged);
            }
            return match decoupling_limit_after_commit(v, stored_mm) {
                Ok(Some(committed)) => Some(DecouplingLimitCommit::Written(committed)),
                Ok(None) => Some(DecouplingLimitCommit::Unchanged),
                Err(why) => Some(DecouplingLimitCommit::Refused(why)),
            };
        }
    }
    None
}

impl App {
    /// Preset picker, source line and one field per fabrication limit.
    ///
    /// # Rules
    /// - Applying a preset runs `rules.preset_apply`, one undo step.
    /// - A hand edit runs `board.rules.set` with that single key.
    ///
    /// # Dependencies
    /// - crates/doc/src/fab.rs
    ///
    /// # Do not
    /// - Write limits into the project directly; use the engine commands.
    pub(crate) fn fab_rules_section(&mut self, ui: &mut egui::Ui) {
        ui.add_space(6.0);
        ui.label(crate::fonts::strong(t!("rules.fab.heading")));
        ui.label(crate::fonts::caption(t!("rules.fab.intro")).color(self.muted()));
        ui.add_space(4.0);
        let rules = self.project.board.rules.clone().unwrap_or_default();
        let chosen = rules.preset.clone();
        ui.horizontal_wrapped(|ui| {
            ui.label(t!("rules.fab.preset"));
            let combo = egui::ComboBox::from_id_salt("fab-preset")
                .selected_text(
                    chosen
                        .clone()
                        .unwrap_or_else(|| t!("rules.fab.choose_preset")),
                )
                .show_ui(ui, |ui| {
                    for name in fab_preset_list() {
                        let tip = fab_preset(name).map_or_else(String::new, |p| {
                            t!(
                                "rules.fab.preset_item.tip",
                                source = p.rules.source_url.unwrap_or_default(),
                                date = p.rules.retrieved.unwrap_or_default()
                            )
                        });
                        if ui
                            .selectable_label(chosen.as_deref() == Some(name), name)
                            .on_hover_text(tip)
                            .clicked()
                        {
                            self.run("rules.preset_apply", json!({"name": name}));
                            ui.close();
                        }
                    }
                });
            let shown = combo.response.on_hover_text(t!("rules.fab.preset.tip"));
            name_field(&shown, &t!("rules.fab.preset"));
        });
        if let (Some(name), Some(date)) = (&rules.preset, &rules.retrieved) {
            ui.label(
                crate::fonts::caption(t!(
                    "rules.fab.source",
                    name = name,
                    date = date,
                    url = rules.source_url.clone().unwrap_or_default()
                ))
                .color(self.muted()),
            );
        }
        ui.add_space(4.0);
        for field in &FAB_FIELDS {
            let current = rule_value(&rules, field.key);
            let name = pcbcraft_text::lookup(field.label, &[]);
            let mut write = None;
            let narrow = ui.available_width() < 400.0;
            if narrow {
                ui.label(&name);
                write = commit_field(
                    ui,
                    field.key,
                    &name,
                    &pcbcraft_text::lookup(field.tip, &[]),
                    current,
                    field.kind,
                );
                let origin = match current {
                    Some(v) => fab_origin(&rules, field.key, v),
                    None => t!("rules.fab.origin.default"),
                };
                ui.label(crate::fonts::caption(origin).color(self.muted()));
            } else {
                ui.horizontal_wrapped(|ui| {
                    ui.label(&name);
                    write = commit_field(
                        ui,
                        field.key,
                        &name,
                        &pcbcraft_text::lookup(field.tip, &[]),
                        current,
                        field.kind,
                    );
                    let origin = match current {
                        Some(v) => fab_origin(&rules, field.key, v),
                        None => t!("rules.fab.origin.default"),
                    };
                    ui.label(crate::fonts::caption(origin).color(self.muted()));
                });
            }
            if let Some(v) = write {
                self.run("board.rules.set", json!({ field.key: v }));
            }
        }
        ui.add_space(8.0);
    }

    /// The decoupling distance limit for one net class.
    ///
    /// # Rules
    /// - Shows the project default when the class has no limit of its own.
    /// - Each edit runs `rules.decoupling_set` once, so one undo takes it back.
    /// - A value outside 0.1 to 50 mm is refused; a plain sentence appears under the field until
    ///   it no longer applies (Use default, Escape, Undo, or retyping the stored limit).
    ///
    /// # Do not
    /// - Change `suggested_value` here; that stays a project-wide setting.
    pub(crate) fn class_decoupling_limit(
        &mut self,
        ui: &mut egui::Ui,
        class: &pcbcraft_doc::NetClass,
    ) {
        let project_mm = self.project.decoupling.max_distance_mm;
        let class_mm = self.project.decoupling.class_max_mm.get(&class.id).copied();
        let shown_mm = class_mm.unwrap_or(project_mm);
        let label = pcbcraft_text::lookup("rules.fab.decoupling_limit", &[]);
        let tip = pcbcraft_text::lookup("rules.fab.decoupling_limit.tip", &[]);
        let muted = self.muted();
        let error_slot = decoupling_limit_error_slot(&self.path, self.revision, class.id);
        let error_rev_slot = decoupling_limit_error_revision_slot(class.id);
        let mut commit = None;
        let mut use_default = false;
        ui.horizontal_wrapped(|ui| {
            ui.label(&label);
            if let Some(outcome) = commit_decoupling_limit(
                ui,
                (class.id, "decoupling_limit"),
                &label,
                &tip,
                shown_mm,
                class_mm,
            ) {
                if let DecouplingLimitCommit::Written(v) = outcome {
                    self.run(
                        "rules.decoupling_set",
                        json!({"class": class.id, "max_distance_mm": v}),
                    );
                    commit = Some(DecouplingLimitCommit::Written(v));
                } else {
                    commit = Some(outcome);
                }
            }
            let origin = if class_mm.is_some() {
                t!("rules.fab.origin.class")
            } else {
                t!(
                    "rules.fab.decoupling_limit.origin_project",
                    mm = format!("{project_mm:.3}")
                )
            };
            ui.label(crate::fonts::caption(origin).color(muted));
            if class_mm.is_some()
                && ui
                    .tap_button(t!("rules.fab.decoupling_limit.clear"))
                    .on_hover_text(t!("rules.fab.decoupling_limit.clear.tip"))
                    .clicked()
            {
                use_default = true;
                self.run(
                    "rules.decoupling_set",
                    json!({"class": class.id, "max_distance_mm": null}),
                );
            }
        });
        let ctx = ui.ctx();
        let showing = ctx.data(|d| d.get_temp::<String>(error_slot));
        let message_revision = ctx.data(|d| d.get_temp::<u64>(error_rev_slot));
        let (next_msg, next_rev) = decoupling_limit_range_message_state(
            showing.as_deref(),
            message_revision,
            self.revision,
            commit,
            use_default,
        );
        ctx.data_mut(|d| {
            if let Some(why) = next_msg {
                d.insert_temp(error_slot, why);
                if let Some(rev) = next_rev {
                    d.insert_temp(error_rev_slot, rev);
                }
            } else {
                d.remove_temp::<String>(error_slot);
                d.remove_temp::<u64>(error_rev_slot);
            }
        });
        if let Some(why) = ctx.data(|d| d.get_temp::<String>(error_slot)) {
            let red = crate::theme::tokens(ui.ctx()).red;
            ui.label(crate::fonts::caption(why).color(red));
        }
    }

    /// The class-to-class gap table with Add and Remove.
    ///
    /// # Rules
    /// - Add runs `rules.class_pair_set`; Remove runs `rules.class_pair_remove`.
    /// - The two pickers and the new gap are drafts kept in egui memory.
    ///
    /// # Do not
    /// - Offer a pair of one class with itself; the engine refuses it.
    pub(crate) fn class_pair_section(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.0);
        ui.label(crate::fonts::strong(t!("rules.fab.pairs_heading")));
        ui.label(crate::fonts::caption(t!("rules.fab.pairs_intro")).color(self.muted()));
        let classes: Vec<(Id, String)> = self
            .project
            .net_classes
            .iter()
            .map(|c| (c.id, c.name.clone()))
            .collect();
        let name_of = |id: Id| {
            classes
                .iter()
                .find(|(c, _)| *c == id)
                .map_or_else(|| id.to_string(), |(_, n)| n.clone())
        };
        for rule in self.project.class_pairs.clone() {
            let label = t!(
                "rules.fab.pair_row",
                a = name_of(rule.class_a),
                b = name_of(rule.class_b)
            );
            let mut write = None;
            let mut remove = false;
            ui.horizontal_wrapped(|ui| {
                ui.label(&label);
                write = commit_field(
                    ui,
                    ("pair", rule.class_a, rule.class_b),
                    &label,
                    &t!("rules.fab.pair_gap_edit.tip"),
                    Some(rule.clearance),
                    Kind::Mm,
                );
                ui.label(
                    crate::fonts::caption(t!("rules.fab.origin.class_pair")).color(self.muted()),
                );
                if ui
                    .tap_button(t!("rules.fab.remove_pair"))
                    .on_hover_text(t!("rules.fab.remove_pair.tip"))
                    .clicked()
                {
                    remove = true;
                }
            });
            if let Some(v) = write {
                self.run(
                    "rules.class_pair_set",
                    json!({"class_a": rule.class_a, "class_b": rule.class_b, "clearance": v}),
                );
            }
            if remove {
                self.run(
                    "rules.class_pair_remove",
                    json!({"class_a": rule.class_a, "class_b": rule.class_b}),
                );
            }
        }
        if self.project.class_pairs.is_empty() {
            ui.label(crate::fonts::caption(t!("rules.fab.no_pairs")).color(self.muted()));
        }
        if classes.len() < 2 {
            ui.label(crate::fonts::caption(t!("rules.fab.need_two_classes")).color(self.muted()));
            return;
        }
        let pick_a = ui.id().with("pair-pick-a");
        let pick_b = ui.id().with("pair-pick-b");
        let gap_id = ui.id().with("pair-gap-draft");
        let mut a: Id = ui
            .data(|d| d.get_temp(pick_a))
            .filter(|id| classes.iter().any(|(c, _)| c == id))
            .unwrap_or(classes[0].0);
        let mut b: Id = ui
            .data(|d| d.get_temp(pick_b))
            .filter(|id| classes.iter().any(|(c, _)| c == id))
            .unwrap_or(classes[1].0);
        let mut gap: f64 = ui.data(|d| d.get_temp(gap_id)).unwrap_or(0.5);
        ui.horizontal_wrapped(|ui| {
            for (salt, pick, tip) in [
                ("pair-a", &mut a, "rules.fab.pair_first.tip"),
                ("pair-b", &mut b, "rules.fab.pair_second.tip"),
            ] {
                let shown = name_of(*pick);
                let combo = egui::ComboBox::from_id_salt(salt)
                    .selected_text(shown.clone())
                    .show_ui(ui, |ui| {
                        for (id, name) in &classes {
                            if ui
                                .selectable_label(*pick == *id, name)
                                .on_hover_text(t!("rules.fab.pair_class_item.tip"))
                                .clicked()
                            {
                                *pick = *id;
                                ui.close();
                            }
                        }
                    });
                let shown = combo
                    .response
                    .on_hover_text(pcbcraft_text::lookup(tip, &[]));
                name_field(&shown, &pcbcraft_text::lookup(tip, &[]));
            }
            let response = ui
                .add(
                    egui::DragValue::new(&mut gap)
                        .speed(0.01)
                        .range(0.001..=100.0)
                        .suffix(format!(" {}", t!("unit.mm")))
                        .custom_parser(parse_length_input),
                )
                .on_hover_text(t!("rules.fab.pair_gap_new.tip"));
            name_field(&response, &t!("rules.fab.pair_gap_new"));
            let usable = a != b;
            let add = ui.add_enabled(usable, egui::Button::new(t!("rules.fab.add_pair")));
            let add = if usable {
                add.on_hover_text(t!("rules.fab.add_pair.tip"))
            } else {
                add.on_disabled_hover_text(t!("rules.fab.add_pair.disabled_tip"))
            };
            if add.clicked() {
                self.run(
                    "rules.class_pair_set",
                    json!({"class_a": a, "class_b": b, "clearance": gap}),
                );
            }
        });
        ui.data_mut(|d| {
            d.insert_temp(pick_a, a);
            d.insert_temp(pick_b, b);
            d.insert_temp(gap_id, gap);
        });
        ui.add_space(8.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_kit::testing::{context, frame, key};
    use egui::{Event, Id, Key, Modifiers};

    /// Sixty millimetres through the field path is refused, not clamped to 50.
    #[test]
    fn decoupling_limit_rejects_sixty_through_field_not_only_helper() -> Result<(), String> {
        let english = std::sync::Arc::new(pcbcraft_text::Catalog::english());
        pcbcraft_text::activate(&english);
        let ctx = context(true);
        let parent = Id::new("decoupling-commit-test");
        let class_id = 7_u64;
        let salt = (class_id, "decoupling_limit");
        let mut draft_key = None;
        {
            let mut paint_capture = |ui: &mut egui::Ui| {
                if draft_key.is_none() {
                    draft_key = Some(ui.id().with(salt));
                }
                commit_decoupling_limit(
                    ui,
                    salt,
                    "Decoupling distance limit",
                    "tip",
                    5.0,
                    Some(5.0),
                )
            };
            for _ in 0..2 {
                frame(&ctx, vec![], |ui| {
                    ui.push_id(parent, |ui| {
                        let _ = paint_capture(ui);
                    });
                });
            }
            frame(&ctx, key(Key::Tab), |ui| {
                ui.push_id(parent, |ui| {
                    let _ = paint_capture(ui);
                });
            });
            for _ in 0..2 {
                frame(&ctx, vec![], |ui| {
                    ui.push_id(parent, |ui| {
                        let _ = paint_capture(ui);
                    });
                });
            }
        }
        let temp_key = draft_key.ok_or("the decoupling field draft key was not captured")?;
        let paint = |ui: &mut egui::Ui| {
            commit_decoupling_limit(ui, salt, "Decoupling distance limit", "tip", 5.0, Some(5.0))
        };
        let select_all = |pressed: bool| Event::Key {
            key: Key::A,
            physical_key: Some(Key::A),
            pressed,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        };
        frame(&ctx, vec![select_all(true), select_all(false)], |ui| {
            ui.push_id(parent, |ui| {
                let _ = paint(ui);
            });
        });
        frame(&ctx, vec![Event::Text("60".into())], |ui| {
            ui.push_id(parent, |ui| {
                let _ = paint(ui);
            });
        });
        let drafted = ctx.data(|d| d.get_temp::<f64>(temp_key));
        assert_eq!(
            drafted,
            Some(60.0),
            "the field draft must hold 60 mm, not a range-clamped 50"
        );
        let mut outcome = None;
        frame(&ctx, key(Key::Enter), |ui| {
            ui.push_id(parent, |ui| {
                outcome = paint(ui);
            });
        });
        let why = outcome
            .and_then(|r| match r {
                DecouplingLimitCommit::Refused(why) => Some(why),
                _ => None,
            })
            .ok_or("typing 60 in the field must refuse, not commit 50 mm")?;
        assert!(
            why.contains("0.100") && why.contains("50.000"),
            "the refusal names the allowed span: {why}"
        );
        Ok(())
    }

    /// Values outside 0.1 to 50 mm are refused with a plain range sentence.
    #[test]
    fn a_decoupling_limit_outside_the_range_is_refused_with_a_plain_sentence() -> Result<(), String>
    {
        let english = std::sync::Arc::new(pcbcraft_text::Catalog::english());
        pcbcraft_text::activate(&english);
        assert!(
            decoupling_limit_after_commit(0.05, None).is_err(),
            "below 0.1 mm does not commit"
        );
        let why = decoupling_limit_after_commit(0.05, Some(3.0))
            .err()
            .ok_or("expected a refusal below 0.1 mm")?;
        assert!(
            why.contains("0.100") && why.contains("50.000"),
            "the refusal names the allowed span: {why}"
        );
        let above = decoupling_limit_after_commit(60.0, None).err();
        assert!(above.is_some(), "above 50 mm is refused");
        let ok = decoupling_limit_after_commit(3.0, None)?;
        assert_eq!(ok, Some(3.0));
        let same = decoupling_limit_after_commit(3.0, Some(3.0))?;
        assert!(same.is_none(), "retyping the same limit changes nothing");
        Ok(())
    }

    fn stuck_range_sentence() -> String {
        decoupling_limit_range_message(0.1, 50.0)
    }

    #[test]
    fn retyping_the_stored_decoupling_limit_clears_the_range_message() {
        let stuck = stuck_range_sentence();
        let (msg, rev) = decoupling_limit_range_message_state(
            Some(&stuck),
            Some(3),
            3,
            Some(DecouplingLimitCommit::Unchanged),
            false,
        );
        assert!(
            msg.is_none(),
            "retyping the stored limit drops the sentence"
        );
        assert!(rev.is_none());
    }

    #[test]
    fn use_default_on_decoupling_limit_clears_the_range_message() {
        let stuck = stuck_range_sentence();
        let (msg, rev) = decoupling_limit_range_message_state(Some(&stuck), Some(3), 3, None, true);
        assert!(msg.is_none(), "Use default drops the sentence");
        assert!(rev.is_none());
    }

    #[test]
    fn escape_on_decoupling_limit_clears_the_range_message() {
        let stuck = stuck_range_sentence();
        let (msg, _) = decoupling_limit_range_message_state(
            Some(&stuck),
            Some(3),
            3,
            Some(DecouplingLimitCommit::Cancelled),
            false,
        );
        assert!(msg.is_none(), "Escape drops the sentence");
    }

    #[test]
    fn undo_on_decoupling_limit_clears_the_range_message() {
        let stuck = stuck_range_sentence();
        let (msg, rev) =
            decoupling_limit_range_message_state(Some(&stuck), Some(8), 7, None, false);
        assert!(msg.is_none(), "Undo drops the sentence");
        assert!(rev.is_none());
    }

    #[test]
    fn value_outside_decoupling_limit_range_still_shows_the_message() -> Result<(), String> {
        let english = std::sync::Arc::new(pcbcraft_text::Catalog::english());
        pcbcraft_text::activate(&english);
        let why = decoupling_limit_after_commit(0.05, Some(5.0))
            .err()
            .ok_or("a value outside the range should be refused")?;
        let (msg, rev) = decoupling_limit_range_message_state(
            None,
            None,
            4,
            Some(DecouplingLimitCommit::Refused(why.clone())),
            false,
        );
        assert_eq!(msg, Some(why), "the refusal stays visible");
        assert_eq!(rev, Some(4));
        Ok(())
    }

    #[test]
    fn parse_length_input_accepts_decimal_comma_and_point() {
        assert_eq!(parse_length_input("3,5"), Some(3.5));
        assert_eq!(parse_length_input("3,5 mm"), Some(3.5));
        assert_eq!(parse_length_input("3.5 mm"), Some(3.5));
        assert_eq!(parse_length_input(",2"), Some(0.2));
        assert_eq!(parse_length_input("1,2,3"), None);
        assert_eq!(parse_length_input("abc"), None);
    }

    #[test]
    fn commit_field_accepts_decimal_comma() -> Result<(), String> {
        let english = std::sync::Arc::new(pcbcraft_text::Catalog::english());
        pcbcraft_text::activate(&english);
        let ctx = context(true);
        let parent = Id::new("fab-comma-commit-test");
        let salt = "min_track";
        let paint = |ui: &mut egui::Ui| {
            commit_field(ui, salt, "Narrowest track", "tip", Some(0.15), Kind::Mm)
        };
        for _ in 0..2 {
            frame(&ctx, vec![], |ui| {
                ui.push_id(parent, |ui| {
                    let _ = paint(ui);
                });
            });
        }
        frame(&ctx, key(Key::Tab), |ui| {
            ui.push_id(parent, |ui| {
                let _ = paint(ui);
            });
        });
        for _ in 0..2 {
            frame(&ctx, vec![], |ui| {
                ui.push_id(parent, |ui| {
                    let _ = paint(ui);
                });
            });
        }
        let select_all = |pressed: bool| Event::Key {
            key: Key::A,
            physical_key: Some(Key::A),
            pressed,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        };
        frame(&ctx, vec![select_all(true), select_all(false)], |ui| {
            ui.push_id(parent, |ui| {
                let _ = paint(ui);
            });
        });
        frame(&ctx, vec![Event::Text("3,5".into())], |ui| {
            ui.push_id(parent, |ui| {
                let _ = paint(ui);
            });
        });
        let mut outcome = None;
        frame(&ctx, key(Key::Enter), |ui| {
            ui.push_id(parent, |ui| {
                outcome = paint(ui);
            });
        });
        assert_eq!(
            outcome,
            Some(3.5),
            "typing 3,5 in a fabrication length field must commit 3.5 mm"
        );
        Ok(())
    }

    #[test]
    fn commit_decoupling_limit_accepts_decimal_comma() -> Result<(), String> {
        let english = std::sync::Arc::new(pcbcraft_text::Catalog::english());
        pcbcraft_text::activate(&english);
        let ctx = context(true);
        let parent = Id::new("decoupling-comma-commit-test");
        let salt = (7_u64, "decoupling_limit");
        let paint = |ui: &mut egui::Ui| {
            commit_decoupling_limit(ui, salt, "Decoupling distance limit", "tip", 5.0, Some(5.0))
        };
        for _ in 0..2 {
            frame(&ctx, vec![], |ui| {
                ui.push_id(parent, |ui| {
                    let _ = paint(ui);
                });
            });
        }
        frame(&ctx, key(Key::Tab), |ui| {
            ui.push_id(parent, |ui| {
                let _ = paint(ui);
            });
        });
        for _ in 0..2 {
            frame(&ctx, vec![], |ui| {
                ui.push_id(parent, |ui| {
                    let _ = paint(ui);
                });
            });
        }
        let select_all = |pressed: bool| Event::Key {
            key: Key::A,
            physical_key: Some(Key::A),
            pressed,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        };
        frame(&ctx, vec![select_all(true), select_all(false)], |ui| {
            ui.push_id(parent, |ui| {
                let _ = paint(ui);
            });
        });
        frame(&ctx, vec![Event::Text("3,5".into())], |ui| {
            ui.push_id(parent, |ui| {
                let _ = paint(ui);
            });
        });
        let mut outcome = None;
        frame(&ctx, key(Key::Enter), |ui| {
            ui.push_id(parent, |ui| {
                outcome = paint(ui);
            });
        });
        assert!(
            matches!(outcome, Some(DecouplingLimitCommit::Written(v)) if (v - 3.5).abs() < 1e-9),
            "typing 3,5 in the decoupling distance limit field must commit 3.5 mm"
        );
        Ok(())
    }
}
