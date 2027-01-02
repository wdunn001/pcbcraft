//! Placement machine section of Properties. Machine view in Manufacture, Machines.
//! # Rules
//! - `Project.machine_profiles` holds nozzles and rules. This file shows the choice per part. A person can override it.
//! - An empty override means use the rule. Edits use `component.field`, `machine.add`, `machine.set`, `placement_job.export`.
//!
//! # Dependencies
//! - crates/doc/src/placement_machine.rs (`plan_placement`, field names)
//! - crates/ui-egui/src/properties.rs (caller)
//! - crates/ui-egui/src/workspace.rs (caller)
//!
//! # Do not
//! - Keep a copy of the plan. Compute it from `App::project` each frame.
use super::*;
use crate::ui_kit::{
    button::{Size, secondary_button},
    form_row::{FormWidth, form_row, toggle_row},
    number_field::{NumberSpec, number_field},
    section::section,
    select::select,
};
use pcbcraft_doc::{
    FIELD_FEEDER, FIELD_NOZZLE, FIELD_PICK_HEIGHT, FIELD_PLACE_HEIGHT, FIELD_SKIP, FIELD_SPEED,
    MachineProfile, MillTool, PartPlacement, PlannedPart, plan_placement,
};
use pcbcraft_geom::Point;
use serde_json::Value;
use std::sync::Arc;

const ROW: FormWidth = FormWidth::Aside;
const SELECTED: &str = "selected-machine-id";

/// One cached `cam.isolation_paths` answer keyed by revision and mill settings.
#[derive(Clone)]
struct CncIsolationPreviewCache {
    revision: u64,
    machine_id: String,
    params: Value,
    /// `Err` means the engine refused this key; do not call again until the key changes.
    result: Result<Arc<Value>, String>,
}

/// Egui memory id for the isolation preview of machine `machine_id`.
fn cnc_isolation_cache_id(machine_id: &str) -> egui::Id {
    egui::Id::new(("cnc-isolation-preview", machine_id))
}

/// Reports whether a cached isolation preview row still matches the document and mill inputs.
///
/// # Rules
/// - Compares revision, machine id and the full params value sent to `cam.isolation_paths`.
pub(crate) fn cnc_isolation_preview_cache_fresh(
    stored_revision: u64,
    stored_machine_id: &str,
    stored_params: &Value,
    revision: u64,
    machine_id: &str,
    params: &Value,
) -> bool {
    stored_revision == revision && stored_machine_id == machine_id && stored_params == params
}

/// The first pick and place machine saved in the design.
fn pick_place_machine(project: &Project) -> Option<&MachineProfile> {
    project
        .machine_profiles
        .iter()
        .find(|m| m.kind == "pick_place")
}

/// One numeric override row of the Placement machine section.
struct NumberRow {
    key: &'static str,
    salt: &'static str,
    unit: &'static str,
    min: f64,
    max: f64,
    current: f64,
    places: usize,
    step: f64,
    is_own: bool,
    label: String,
    tip: String,
}

impl App {
    /// The "Placement machine" section of a part's Properties.
    ///
    /// # Rules
    /// - Shows the values in force and whether each is the rule's or the part's own.
    /// - Writes one property per edit through `component.field`; "Use the rules"
    ///   clears all six.
    ///
    /// # Dependencies
    /// - crates/doc/src/placement_machine.rs
    ///
    /// # Do not
    /// - Draw the section for a part that is not on the board.
    pub(crate) fn placement_machine_section(&mut self, ui: &mut egui::Ui, id: Id) {
        let Some(machine) = pick_place_machine(&self.project).cloned() else {
            return;
        };
        let Some(component) = self.project.component(id).cloned() else {
            return;
        };
        let plan = plan_placement(&self.project, &machine.pick_place, None);
        let Some(part) = plan.parts.iter().find(|q| q.component == id).cloned() else {
            return;
        };
        let own = PartPlacement::from_component(&component).unwrap_or_default();
        section(
            ui,
            "placement-machine",
            &t!("props.placement"),
            &t!("props.placement.tip"),
            |ui| {
                form_row(ui, ROW, &t!("props.placement.machine"), None, None, |ui| {
                    ui.label(&machine.name);
                });
                self.placement_nozzle_row(ui, id, &machine, &part, &own);
                self.placement_feeder_row(ui, id, &part, &own);
                self.placement_number_rows(ui, id, &part, &own);
                let mut skip = part.skip;
                let was = skip;
                toggle_row(
                    ui,
                    ROW,
                    &t!("props.placement.skip"),
                    &t!("props.placement.skip.tip"),
                    &mut skip,
                );
                if skip != was {
                    self.run(
                        "component.field",
                        json!({"id": id, "key": FIELD_SKIP, "value": if skip { "yes" } else { "no" }}),
                    );
                }
                if !own.is_empty()
                    && secondary_button(
                        ui,
                        None,
                        &t!("props.placement.reset"),
                        &t!("props.placement.reset.tip"),
                        Size::Small,
                        true,
                    )
                    .clicked()
                {
                    for key in [
                        FIELD_NOZZLE,
                        FIELD_FEEDER,
                        FIELD_SPEED,
                        FIELD_PICK_HEIGHT,
                        FIELD_PLACE_HEIGHT,
                        FIELD_SKIP,
                    ] {
                        self.run(
                            "component.field",
                            json!({"id": id, "key": key, "value": null}),
                        );
                    }
                }
            },
        );
    }

    fn placement_nozzle_row(
        &mut self,
        ui: &mut egui::Ui,
        id: Id,
        machine: &MachineProfile,
        part: &PlannedPart,
        own: &PartPlacement,
    ) {
        let hint = if part.resolved.nozzle_overridden {
            t!("props.placement.own")
        } else {
            t!("props.placement.rule")
        };
        let current = part.resolved.nozzle.clone().unwrap_or_default();
        let mut chosen: Option<Option<String>> = None;
        form_row(
            ui,
            ROW,
            &t!("props.placement.nozzle"),
            Some(&hint),
            None,
            |ui| {
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .selectable_label(own.nozzle.is_none(), t!("props.placement.automatic"))
                        .on_hover_text(t!("props.placement.automatic.tip"))
                        .clicked()
                    {
                        chosen = Some(None);
                    }
                    for n in &machine.pick_place.nozzle {
                        let tip = t!(
                            "props.placement.nozzle_choice.tip",
                            id = n.id,
                            size = format!("{:.1}", n.diameter_mm)
                        );
                        if ui
                            .selectable_label(current == n.id, &n.id)
                            .on_hover_text(tip)
                            .clicked()
                        {
                            chosen = Some(Some(n.id.clone()));
                        }
                    }
                });
            },
        );
        if let Some(choice) = chosen {
            self.run(
                "component.field",
                json!({"id": id, "key": FIELD_NOZZLE, "value": choice}),
            );
        }
    }

    fn placement_feeder_row(
        &mut self,
        ui: &mut egui::Ui,
        id: Id,
        part: &PlannedPart,
        own: &PartPlacement,
    ) {
        let hint = if own.feeder.is_some() {
            t!("props.placement.own")
        } else {
            t!("props.placement.rule")
        };
        let mut feeder = f64::from(part.feeder.unwrap_or(0));
        let spec = NumberSpec {
            unit: "",
            step: 1.0,
            min: 0.0,
            max: 999.0,
            places: 0,
            width: 110.0,
        };
        let changed = form_row(
            ui,
            ROW,
            &t!("props.placement.feeder"),
            Some(&hint),
            None,
            |ui| {
                number_field(
                    ui,
                    "placement-feeder",
                    &mut feeder,
                    &spec,
                    &t!("props.placement.feeder"),
                    &t!("props.placement.feeder.tip"),
                )
                .changed()
            },
        );
        if changed {
            let value = if feeder < 1.0 {
                serde_json::Value::Null
            } else {
                json!(format!("{}", feeder.round() as u32))
            };
            self.run(
                "component.field",
                json!({"id": id, "key": FIELD_FEEDER, "value": value}),
            );
        }
    }

    fn placement_number_rows(
        &mut self,
        ui: &mut egui::Ui,
        id: Id,
        part: &PlannedPart,
        own: &PartPlacement,
    ) {
        let rows = [
            NumberRow {
                key: FIELD_SPEED,
                salt: "placement-speed",
                unit: "%",
                min: 1.0,
                max: 100.0,
                current: f64::from(part.resolved.speed_pct),
                places: 0,
                step: 1.0,
                is_own: own.speed_pct.is_some(),
                label: t!("props.placement.speed"),
                tip: t!("props.placement.speed.tip"),
            },
            NumberRow {
                key: FIELD_PICK_HEIGHT,
                salt: "placement-pick",
                unit: "mm",
                min: -50.0,
                max: 50.0,
                current: part.resolved.pick_height_mm,
                places: 1,
                step: 0.1,
                is_own: own.pick_height_mm.is_some(),
                label: t!("props.placement.pick"),
                tip: t!("props.placement.pick.tip"),
            },
            NumberRow {
                key: FIELD_PLACE_HEIGHT,
                salt: "placement-place",
                unit: "mm",
                min: -50.0,
                max: 50.0,
                current: part.resolved.place_height_mm,
                places: 1,
                step: 0.1,
                is_own: own.place_height_mm.is_some(),
                label: t!("props.placement.place"),
                tip: t!("props.placement.place.tip"),
            },
        ];
        for NumberRow {
            key,
            salt,
            unit,
            min,
            max,
            current,
            places,
            step,
            is_own,
            label,
            tip,
        } in rows
        {
            let hint = if is_own {
                t!("props.placement.own")
            } else {
                t!("props.placement.rule")
            };
            let mut value = current;
            let spec = NumberSpec {
                unit,
                step,
                min,
                max,
                places,
                width: 110.0,
            };
            let changed = form_row(ui, ROW, &label, Some(&hint), None, |ui| {
                number_field(ui, salt, &mut value, &spec, &label, &tip).changed()
            });
            if changed {
                let text = if places == 0 {
                    format!("{}", value.round() as i64)
                } else {
                    format!("{value:.1}")
                };
                self.run(
                    "component.field",
                    json!({"id": id, "key": key, "value": text}),
                );
            }
        }
    }

    /// Left tab "Machines": the machines in the design, and the built-in ones to add.
    ///
    /// # Rules
    /// - Picking a machine selects it for the centre view; adding copies the built-in preset.
    pub(crate) fn machines_left(&mut self, ui: &mut egui::Ui) {
        egui::Frame::NONE
            .inner_margin(egui::Margin::symmetric(12, 8))
            .show(ui, |ui| self.machines_list(ui));
    }

    fn machines_list(&mut self, ui: &mut egui::Ui) {
        let selected: Option<String> = ui.data(|d| d.get_temp(egui::Id::new(SELECTED)));
        ui.label(egui::RichText::new(t!("machines.in_design")).color(self.muted()));
        if self.project.machine_profiles.is_empty() {
            ui.label(egui::RichText::new(t!("workspace.machines_hint")).color(self.muted()));
        }
        let rows: Vec<(String, String)> = self
            .project
            .machine_profiles
            .iter()
            .map(|m| (m.id.clone(), m.name.clone()))
            .collect();
        for (id, name) in rows {
            let on = selected.as_deref() == Some(id.as_str());
            if ui
                .selectable_label(on, &name)
                .on_hover_text(t!("machines.pick.tip"))
                .clicked()
            {
                ui.data_mut(|d| d.insert_temp(egui::Id::new(SELECTED), id.clone()));
            }
        }
        ui.add_space(8.0);
        if secondary_button(
            ui,
            None,
            &t!("machines.find_more"),
            &t!("machines.find_more.tip"),
            Size::Small,
            true,
        )
        .clicked()
        {
            self.show_library_machines();
            self.change_tab(Tab::Library);
        }
    }

    /// The "Pick and place file" row of the Manufacture outputs list: a Machine dropdown
    /// fed by the machine library, and Write job file for the chosen machine.
    ///
    /// # Rules
    /// - The dropdown lists the pick and place machines of the library and the project; a
    ///   library machine is copied onto the project when the file is written.
    /// - Write job file is enabled only when the machine's declared dialect has a writer.
    ///
    /// # Dependencies
    /// - crates/engine/src/machines.rs
    /// - `machine.library_list`
    /// - crates/engine/src/machines.rs
    /// - `machine.install`
    /// - crates/io/src/machine_library.rs (`has_placement_writer`)
    pub(crate) fn placement_outputs_ui(&mut self, ui: &mut egui::Ui) {
        self.machine_lib_refresh();
        let muted = self.muted();
        let machines: Vec<(String, String, bool, bool)> = self
            .libws
            .machines
            .cards
            .iter()
            .filter(|c| c.get("kind").and_then(Value::as_str) == Some("pick_place"))
            .filter(|c| c.get("hidden").and_then(Value::as_bool) != Some(true))
            .filter_map(|c| {
                Some((
                    c.get("id")?.as_str()?.to_owned(),
                    c.get("name")?.as_str()?.to_owned(),
                    c.get("in_project").and_then(Value::as_bool) == Some(true),
                    c.get("has_writer").and_then(Value::as_bool) == Some(true),
                ))
            })
            .collect();
        ui.add_space(8.0);
        egui::Frame::NONE
            .inner_margin(egui::Margin::symmetric(12, 0))
            .show(ui, |ui| {
                egui::Frame::group(ui.style())
                    .inner_margin(egui::Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(egui::RichText::new(t!("machines.output")).strong())
                            .on_hover_text(t!("machines.output.tip"));
                        if machines.is_empty() {
                            ui.label(
                                crate::fonts::caption(t!("machines.output.none")).color(muted),
                            );
                            return;
                        }
                        let mut pick = self
                            .pnp_pick
                            .as_ref()
                            .and_then(|id| machines.iter().position(|m| m.0 == *id))
                            .or_else(|| machines.iter().position(|m| m.2))
                            .unwrap_or(0);
                        let names: Vec<&str> = machines.iter().map(|m| m.1.as_str()).collect();
                        ui.horizontal(|ui| {
                            ui.label(t!("machines.output.machine"));
                            // A box wider than the row would push the whole aside wider and take
                            // that width from the page beside it.
                            let width = ui.available_width().min(260.0);
                            select(
                                ui,
                                "pnp-output-machine",
                                &mut pick,
                                &names,
                                &t!("machines.output.machine"),
                                &t!("machines.output.machine.tip"),
                                width,
                            );
                        });
                        let (id, _, in_project, has_writer) = machines[pick].clone();
                        self.pnp_pick = Some(id.clone());
                        ui.add_space(4.0);
                        let tip = if has_writer {
                            t!("machines.write_job.tip")
                        } else {
                            t!("machines.write_job.no_writer")
                        };
                        if secondary_button(
                            ui,
                            None,
                            &t!("machines.write_job"),
                            &tip,
                            Size::Normal,
                            has_writer,
                        )
                        .clicked()
                        {
                            if !in_project {
                                self.run("machine.install", json!({"id": id}));
                                self.libws.machines.stale = true;
                            }
                            self.write_placement_job(&id);
                        }
                    });
            });
    }

    /// Write the placement files of machine `id` to the output folder.
    fn write_placement_job(&mut self, id: &str) {
        let dir = std::path::Path::new(&self.make_directory()).join("pick-and-place");
        self.run(
            "placement_job.export",
            json!({"machine": id, "directory": dir.to_string_lossy(), "side": "both", "layout": "native"}),
        );
    }

    /// Centre view for the selected machine, or false when none is selected.
    ///
    /// # Rules
    /// - Pick and place machines show nozzles, feeder banks, the rules, the part plan,
    ///   the problems and the "Write job file" button; other kinds show a summary.
    pub(crate) fn machine_view(&mut self, ui: &mut egui::Ui) -> bool {
        let mut selected: Option<String> = ui.data(|d| d.get_temp(egui::Id::new(SELECTED)));
        if selected.is_none() {
            // Open on the first machine the design already has.
            selected = self.project.machine_profiles.first().map(|m| m.id.clone());
        }
        let Some(id) = selected else { return false };
        let Some(machine) = self
            .project
            .machine_profiles
            .iter()
            .find(|m| m.id == id)
            .cloned()
        else {
            return false;
        };
        ui.label(egui::RichText::new(&machine.name).font(crate::fonts::Role::Display.font()));
        ui.label(
            egui::RichText::new(format!(
                "{} {}  ({})",
                machine.vendor,
                machine.model,
                machine.kind.replace('_', " ")
            ))
            .color(self.muted()),
        );
        ui.add_space(8.0);
        if machine.kind != "pick_place" {
            ui.label(&machine.notes);
            if machine.kind == "cnc_mill" {
                self.cnc_mill_preview(ui, &machine);
            } else if machine.kind == "laser_galvo" {
                self.fiber_laser_settings_ui(ui, &machine);
            }
            return true;
        }
        self.pick_place_view(ui, &machine);
        true
    }

    fn pick_place_view(&mut self, ui: &mut egui::Ui, machine: &MachineProfile) {
        let pp = &machine.pick_place;
        let plan = plan_placement(&self.project, pp, None);
        section(
            ui,
            "machine-nozzles",
            &t!("machines.nozzles"),
            &t!("machines.nozzles.tip"),
            |ui| {
                egui::Grid::new("machine-nozzle-grid")
                    .num_columns(3)
                    .spacing([16.0, 4.0])
                    .show(ui, |ui| {
                        for n in &pp.nozzle {
                            ui.label(&n.id);
                            ui.label(t!(
                                "machines.nozzle_diameter_mm",
                                diameter = format!("{:.1}", n.diameter_mm)
                            ));
                            ui.label(n.packages.join(", "));
                            ui.end_row();
                        }
                    });
                for bank in &pp.feeders {
                    ui.label(t!(
                        "machines.feeder_bank",
                        name = bank.name.as_str(),
                        first = bank.first,
                        last = bank.last
                    ));
                }
                if pp.nozzle_slots > 0 {
                    ui.label(t!("machines.slots", count = pp.nozzle_slots));
                }
            },
        );
        section(
            ui,
            "machine-rules",
            &t!("machines.rules"),
            &t!("machines.rules.tip"),
            |ui| self.rules_grid(ui, machine),
        );
        section(
            ui,
            "machine-parts",
            &t!("machines.parts"),
            &t!("machines.parts.tip"),
            |ui| {
                egui::Grid::new("machine-part-grid")
                    .num_columns(5)
                    .spacing([16.0, 4.0])
                    .show(ui, |ui| {
                        for h in [
                            t!("props.reference"),
                            t!("props.footprint"),
                            t!("props.placement.nozzle"),
                            t!("props.placement.feeder"),
                            t!("props.placement.speed"),
                        ] {
                            ui.label(egui::RichText::new(h).strong());
                        }
                        ui.end_row();
                        for q in &plan.parts {
                            ui.label(&q.reference);
                            ui.label(&q.package);
                            ui.label(if q.skip {
                                t!("machines.left_out")
                            } else {
                                q.resolved.nozzle.clone().unwrap_or_else(|| "-".into())
                            });
                            ui.label(q.feeder.map_or("-".into(), |n| n.to_string()));
                            ui.label(format!("{}%", q.resolved.speed_pct));
                            ui.end_row();
                        }
                    });
            },
        );
        section(
            ui,
            "machine-problems",
            &t!("machines.problems"),
            &t!("machines.problems.tip"),
            |ui| {
                if plan.problems.is_empty() {
                    ui.label(t!("machines.no_problems"));
                }
                for q in &plan.problems {
                    ui.label(egui::RichText::new(&q.message).color(self.accent()));
                }
            },
        );
        ui.add_space(8.0);
        let has_writer = pcbcraft_io::has_placement_writer(&machine.output.dialect);
        let tip = if has_writer {
            t!("machines.write_job.tip")
        } else {
            t!("machines.write_job.no_writer")
        };
        if secondary_button(
            ui,
            None,
            &t!("machines.write_job"),
            &tip,
            Size::Normal,
            has_writer,
        )
        .clicked()
        {
            self.write_placement_job(&machine.id);
        }
    }

    fn rules_grid(&mut self, ui: &mut egui::Ui, machine: &MachineProfile) {
        let mut edit: Option<(usize, String)> = None;
        egui::Grid::new("machine-rule-grid")
            .num_columns(4)
            .spacing([16.0, 4.0])
            .show(ui, |ui| {
                for h in [
                    t!("machines.rule.package"),
                    t!("machines.rule.size"),
                    t!("machines.rule.height"),
                    t!("props.placement.nozzle"),
                ] {
                    ui.label(egui::RichText::new(h).strong());
                }
                ui.end_row();
                for (i, r) in machine.pick_place.placement_rule.iter().enumerate() {
                    ui.label(if r.package.is_empty() {
                        t!("machines.rule.any")
                    } else {
                        r.package.clone()
                    })
                    .on_hover_text(&r.note);
                    ui.label(bounds(r.min_size_mm, r.max_size_mm));
                    ui.label(bounds(r.min_height_mm, r.max_height_mm));
                    let shown = if r.skip {
                        t!("machines.left_out")
                    } else {
                        r.nozzle.clone()
                    };
                    if r.skip {
                        ui.label(shown);
                    } else {
                        egui::ComboBox::from_id_salt(("rule-nozzle", i))
                            .selected_text(shown)
                            .show_ui(ui, |ui| {
                                for n in &machine.pick_place.nozzle {
                                    if ui
                                        .selectable_label(n.id == r.nozzle, &n.id)
                                        .on_hover_text(t!("machines.rule.nozzle.tip"))
                                        .clicked()
                                    {
                                        edit = Some((i, n.id.clone()));
                                    }
                                }
                            })
                            .response
                            .named(&t!("machines.rule.nozzle"))
                            .on_hover_text(t!("machines.rule.nozzle.tip"));
                    }
                    ui.end_row();
                }
            });
        if let Some((i, nozzle)) = edit {
            let mut profile = machine.clone();
            if let Some(row) = profile.pick_place.placement_rule.get_mut(i) {
                row.nozzle = nozzle;
            }
            if let Ok(value) = serde_json::to_value(&profile) {
                self.run("machine.set", json!({"profile": value}));
            }
        }
    }

    /// Centre the layout view on a board point in millimetres.
    pub(crate) fn focus_board_place(&mut self, x: f64, y: f64) {
        self.change_tab(Tab::Pcb);
        self.pcb.center = Point::new(x, y);
        if self.pcb.zoom < 12.0 {
            self.pcb.zoom = 12.0;
        }
    }

    fn cnc_isolation_params(machine: &MachineProfile, tool: &MillTool) -> Value {
        let max_rpm = machine
            .mill
            .spindle
            .as_ref()
            .map(|s| s.max_rpm)
            .filter(|r| r.is_finite() && *r > 0.0)
            .unwrap_or(18_000.0);
        let rpm = (max_rpm * tool.spindle_percent / 100.0).round().max(1.0) as u64;
        let depth = machine
            .mill
            .material
            .as_ref()
            .map(|m| (m.thickness_mm * 0.05).clamp(0.05, 0.2))
            .unwrap_or(0.08);
        json!({
            "side": "top",
            "tool": {
                "diameter_mm": tool.diameter_mm,
                "feed_mm_min": tool.feed_mm_min,
                "plunge_mm_min": tool.plunge_mm_min,
                "depth_mm": depth,
                "passes": 1,
                "spindle_rpm": rpm,
            }
        })
    }

    /// Runs `cam.isolation_paths` once per revision and mill tool settings, then reuses the answer.
    ///
    /// # Rules
    /// - Cache lives in egui memory under the machine id.
    /// - A new revision or a change to the derived tool params clears the row.
    /// - A refused answer is cached like a success so repaints do not rerun the engine.
    /// - On refusal, the error string is the engine sentence unchanged for the UI to map.
    ///
    /// # Dependencies
    /// - crates/engine/src/lib.rs (`cam.isolation_paths`)
    fn cnc_isolation_preview(
        &self,
        ctx: &egui::Context,
        machine: &MachineProfile,
    ) -> Result<Arc<Value>, String> {
        let tool = machine
            .mill
            .tool
            .first()
            .ok_or_else(|| t!("manufacture.cnc_preview.failed"))?;
        let params = Self::cnc_isolation_params(machine, tool);
        let cache_id = cnc_isolation_cache_id(&machine.id);
        if let Some(hit) = ctx.data(|d| d.get_temp::<CncIsolationPreviewCache>(cache_id))
            && cnc_isolation_preview_cache_fresh(
                hit.revision,
                &hit.machine_id,
                &hit.params,
                self.revision,
                &machine.id,
                &params,
            )
        {
            return hit.result.clone();
        }
        let answer = self
            .session
            .lock()
            .map_err(|_| t!("dialogs.run.session_unavailable"))?
            .execute("cam.isolation_paths", params.clone(), Some(self.revision))
            .map_err(|e| e.to_string())
            .and_then(|out| {
                out.pointer("/result")
                    .cloned()
                    .ok_or_else(|| t!("manufacture.cnc_preview.failed"))
            });
        let cached_result = match answer {
            Ok(value) => Ok(Arc::new(value)),
            Err(reason) => Err(reason),
        };
        ctx.data_mut(|d| {
            d.insert_temp(
                cache_id,
                CncIsolationPreviewCache {
                    revision: self.revision,
                    machine_id: machine.id.clone(),
                    params,
                    result: cached_result.clone(),
                },
            );
        });
        cached_result
    }

    fn paint_cnc_paths(&self, ui: &mut egui::Ui, paths: &[Value], accent: egui::Color32) {
        let height = 200.0;
        let (rect, response) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), height),
            egui::Sense::hover(),
        );
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 4.0, self.surface());
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for ring in paths {
            let Some(points) = ring.as_array() else {
                continue;
            };
            for pt in points {
                let (Some(x), Some(y)) = (
                    pt.get("x").and_then(Value::as_f64),
                    pt.get("y").and_then(Value::as_f64),
                ) else {
                    continue;
                };
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
        if !min_x.is_finite() {
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                t!("manufacture.cnc_preview.empty"),
                crate::fonts::Role::Caption.font(),
                self.muted(),
            );
            return;
        }
        let pad = 2.0;
        min_x -= pad;
        min_y -= pad;
        max_x += pad;
        max_y += pad;
        let span_x = (max_x - min_x).max(1.0);
        let span_y = (max_y - min_y).max(1.0);
        let zoom = (rect.width() / span_x as f32)
            .min(rect.height() / span_y as f32)
            .min(40.0);
        let center = Point::new((min_x + max_x) / 2.0, (min_y + max_y) / 2.0);
        let to_screen = |p: Point| -> egui::Pos2 {
            rect.center()
                + egui::vec2(
                    ((p.x - center.x) as f32) * zoom,
                    ((p.y - center.y) as f32) * zoom,
                )
        };
        let stroke = egui::Stroke::new(1.2, accent);
        for ring in paths {
            let Some(points) = ring.as_array() else {
                continue;
            };
            let screen: Vec<egui::Pos2> = points
                .iter()
                .filter_map(|pt| {
                    let x = pt.get("x").and_then(Value::as_f64)?;
                    let y = pt.get("y").and_then(Value::as_f64)?;
                    Some(to_screen(Point::new(x, y)))
                })
                .collect();
            for pair in screen.windows(2) {
                painter.line_segment([pair[0], pair[1]], stroke);
            }
        }
        response.on_hover_text(t!("manufacture.cnc_preview.canvas.tip"));
    }

    /// Isolation toolpath preview and gap warnings for a milling machine.
    ///
    /// # Rules
    /// - When `cam.isolation_paths` refuses, the caption is the engine sentence, not only the generic failed line.
    pub(crate) fn cnc_mill_preview(&mut self, ui: &mut egui::Ui, machine: &MachineProfile) {
        if machine.mill.tool.is_empty() {
            ui.label(
                crate::fonts::caption(t!("manufacture.cnc_preview.no_tool")).color(self.muted()),
            );
            return;
        }
        section(
            ui,
            "cnc-isolation-preview",
            &t!("manufacture.cnc_preview"),
            &t!("manufacture.cnc_preview.tip"),
            |ui| {
                let result = match self.cnc_isolation_preview(ui.ctx(), machine) {
                    Err(reason) => {
                        let caption = super::refusal_text(&reason);
                        ui.label(crate::fonts::caption(caption).color(self.muted()));
                        return;
                    }
                    Ok(value) => value,
                };
                if let Some(sec) = result.get("estimate_s").and_then(Value::as_f64) {
                    form_row(
                        ui,
                        ROW,
                        &t!("manufacture.cnc_preview.estimate"),
                        None,
                        Some(&t!("manufacture.cnc_preview.estimate.tip")),
                        |ui| {
                            ui.label(pcbcraft_text::numbers::fmt_ui(
                                &pcbcraft_text::active_number_tag(),
                                sec,
                                1,
                            ));
                        },
                    );
                }
                let paths = result
                    .get("paths")
                    .and_then(Value::as_array)
                    .map(|a| a.as_slice())
                    .unwrap_or(&[]);
                self.paint_cnc_paths(ui, paths, self.accent());
                let findings = result
                    .get("findings")
                    .and_then(Value::as_array)
                    .map(|a| a.as_slice())
                    .unwrap_or(&[]);
                if findings.is_empty() {
                    return;
                }
                ui.add_space(8.0);
                ui.label(egui::RichText::new(t!("manufacture.cnc_preview.gaps")).strong())
                    .on_hover_text(t!("manufacture.cnc_preview.gaps.tip"));
                for (i, row) in findings.iter().enumerate() {
                    let Some(message) = row.get("message").and_then(Value::as_str) else {
                        continue;
                    };
                    let place = row
                        .get("markers")
                        .and_then(|m| m.get("place_mm"))
                        .and_then(|p| {
                            let a = p.as_array()?;
                            Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?])
                        });
                    let tip = t!("manufacture.cnc_preview.gap_row.tip");
                    let resp = ui
                        .selectable_label(false, message)
                        .on_hover_text(tip)
                        .named(&format!("CNC toolpath warning {}", i + 1));
                    if resp.clicked()
                        && let Some([x, y]) = place
                    {
                        self.focus_board_place(x, y);
                        self.message = message.to_owned();
                    }
                }
            },
        );
    }
}

fn bounds(min: f64, max: f64) -> String {
    match (min > 0.0, max > 0.0) {
        (false, false) => "-".into(),
        (true, false) => format!("{min:.1} mm and up"),
        (false, true) => format!("up to {max:.1} mm"),
        (true, true) => format!("{min:.1} to {max:.1} mm"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pcbcraft_doc::{Component, Footprint, Layer, Net, Pad, Pin, Track};
    use pcbcraft_geom::Point;

    fn project_where_two_nets_are_closer_than_the_mill_tool() -> Project {
        let mut p = Project::default();
        p.board.width = 20.0;
        p.board.height = 20.0;
        p.nets.push(Net {
            id: 101,
            name: "A".into(),
            ..Net::default()
        });
        p.nets.push(Net {
            id: 102,
            name: "B".into(),
            ..Net::default()
        });
        p.components.push(Component {
            sourcing: Default::default(),
            id: 201,
            reference: "U1".into(),
            value: "A".into(),
            kind: "connector".into(),
            position: Point::new(5.0, 10.0),
            rotation: 0.0,
            pins: vec![Pin {
                number: "1".into(),
                name: "1".into(),
                offset: Point::default(),
                net: Some(101),
                electrical_type: "passive".into(),
                direction: None,
                unit: 1,
                appearances: vec![],
            }],
            units: vec![],
            library_symbol: None,
            library_footprint: None,
            fields: vec![],
            compliance: Default::default(),
            sheet: 0,
            include_in_bom: true,
            include_in_placement: true,
            instance: Default::default(),
            part: None,
            prototype: Default::default(),
        });
        p.components.push(Component {
            sourcing: Default::default(),
            id: 202,
            reference: "U2".into(),
            value: "B".into(),
            kind: "connector".into(),
            position: Point::new(6.05, 10.0),
            rotation: 0.0,
            pins: vec![Pin {
                number: "1".into(),
                name: "1".into(),
                offset: Point::default(),
                net: Some(102),
                electrical_type: "passive".into(),
                direction: None,
                unit: 1,
                appearances: vec![],
            }],
            units: vec![],
            library_symbol: None,
            library_footprint: None,
            fields: vec![],
            compliance: Default::default(),
            sheet: 0,
            include_in_bom: true,
            include_in_placement: true,
            instance: Default::default(),
            part: None,
            prototype: Default::default(),
        });
        let fp1 = Footprint {
            preserved: pcbcraft_doc::PreservedSource::default(),
            id: 10,
            component: 201,
            position: Point::new(5.0, 10.0),
            rotation: 0.0,
            pads: vec![Pad {
                number: "1".into(),
                offset: Point::default(),
                diameter: 2.0,
                net: Some(101),
                castellated: None,
                geometry: None,
            }],
            locked: None,
            side: None,
        };
        let fp2 = Footprint {
            preserved: pcbcraft_doc::PreservedSource::default(),
            id: 11,
            component: 202,
            position: Point::new(6.05, 10.0),
            rotation: 0.0,
            pads: vec![Pad {
                number: "1".into(),
                offset: Point::default(),
                diameter: 2.0,
                net: Some(102),
                castellated: None,
                geometry: None,
            }],
            locked: None,
            side: None,
        };
        p.board.footprints.push(fp1);
        p.board.footprints.push(fp2);
        p.board.tracks.push(Track {
            preserved: pcbcraft_doc::PreservedSource::default(),
            id: 20,
            net: 101,
            start: Point::new(6.0, 10.0),
            end: Point::new(6.02, 10.0),
            width: 0.4,
            layer: Layer::Front,
            arc: None,
        });
        p
    }

    #[test]
    fn failed_cnc_isolation_preview_returns_the_engine_reason() -> Result<(), String> {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        {
            let mut s = shared.lock().map_err(|e| e.to_string())?;
            s.replace(project_where_two_nets_are_closer_than_the_mill_tool())
                .map_err(|e| e.to_string())?;
            s.revision = 1;
        }
        let mut app = App::create(shared, Preferences::default(), None, None);
        app.refresh();
        app.run(
            "machine.install",
            json!({"id": "snapmaker-2-a350t-200w-cnc"}),
        );
        app.refresh();
        let machine = app
            .project
            .machine_profiles
            .iter()
            .find(|m| m.kind == "cnc_mill")
            .cloned()
            .ok_or("expected an installed mill")?;
        let ctx = egui::Context::default();
        let reason = app
            .cnc_isolation_preview(&ctx, &machine)
            .err()
            .ok_or("isolation preview should refuse")?;
        assert!(
            reason.contains("nets") && reason.contains("less than the"),
            "engine reason: {reason}"
        );
        Ok(())
    }
}

#[cfg(test)]
mod cnc_isolation_cache_tests {
    use super::*;
    use pcbcraft_doc::MachineProfile;
    use pcbcraft_engine::Session;
    use pcbcraft_mcp::SharedSession;
    use serde_json::json;

    fn read_isolation_cache(
        ctx: &egui::Context,
        machine_id: &str,
    ) -> Option<CncIsolationPreviewCache> {
        ctx.data(|d| d.get_temp(cnc_isolation_cache_id(machine_id)))
    }

    /// A board with copper and a built-in mill machine, session and app revision in sync.
    fn app_with_mill() -> Result<(App, MachineProfile, SharedSession), String> {
        let shared = pcbcraft_mcp::shared(Session::default());
        let mut session = shared.lock().map_err(|e| e.to_string())?;
        session
            .execute(
                "board.set_outline",
                json!({"points":[[0.0,0.0],[40.0,0.0],[40.0,30.0],[0.0,30.0]]}),
                None,
            )
            .map_err(|e| e.to_string())?;
        let net = session
            .execute("net.create", json!({"name":"SIG"}), None)
            .map_err(|e| e.to_string())?["result"]["id"]
            .as_u64()
            .ok_or("the preview board needs a net id")?;
        session
            .execute(
                "track.add",
                json!({"net":net,"start":[5.0,5.0],"end":[15.0,5.0],"width":0.3,"layer":"F.Cu"}),
                None,
            )
            .map_err(|e| e.to_string())?;
        session
            .execute(
                "machine.add",
                json!({"preset": "snapmaker-2-a350t-200w-cnc"}),
                None,
            )
            .map_err(|e| e.to_string())?;
        drop(session);
        let mut app = App::create(shared.clone(), Preferences::default(), None, None);
        app.refresh();
        let machine = app
            .project
            .machine_profiles
            .iter()
            .find(|m| m.kind == "cnc_mill")
            .cloned()
            .ok_or("the project needs a mill machine")?;
        Ok((app, machine, shared))
    }

    /// Copper sits outside the default CNC work area so `cam.isolation_paths` refuses late.
    fn app_with_mill_outside_work_area() -> Result<(App, MachineProfile, SharedSession), String> {
        let shared = pcbcraft_mcp::shared(Session::default());
        let mut session = shared.lock().map_err(|e| e.to_string())?;
        session
            .execute(
                "board.set_outline",
                json!({"points":[[0.0,0.0],[40.0,0.0],[40.0,30.0],[0.0,30.0]]}),
                None,
            )
            .map_err(|e| e.to_string())?;
        let net = session
            .execute("net.create", json!({"name":"SIG"}), None)
            .map_err(|e| e.to_string())?["result"]["id"]
            .as_u64()
            .ok_or("the preview board needs a net id")?;
        session
            .execute(
                "track.add",
                json!({"net":net,"start":[330.0,5.0],"end":[340.0,5.0],"width":0.3,"layer":"F.Cu"}),
                None,
            )
            .map_err(|e| e.to_string())?;
        session
            .execute(
                "machine.add",
                json!({"preset": "snapmaker-2-a350t-200w-cnc"}),
                None,
            )
            .map_err(|e| e.to_string())?;
        drop(session);
        let mut app = App::create(shared.clone(), Preferences::default(), None, None);
        app.refresh();
        let machine = app
            .project
            .machine_profiles
            .iter()
            .find(|m| m.kind == "cnc_mill")
            .cloned()
            .ok_or("the project needs a mill machine")?;
        Ok((app, machine, shared))
    }

    #[test]
    fn refused_cnc_isolation_preview_is_cached_under_revision_machine_and_params()
    -> Result<(), String> {
        let ctx = egui::Context::default();
        let (app, machine, _) = app_with_mill_outside_work_area()?;
        let tool = machine.mill.tool.first().ok_or("a mill tool")?;
        let params = App::cnc_isolation_params(&machine, tool);
        assert!(
            app.cnc_isolation_preview(&ctx, &machine).is_err(),
            "copper outside the work area must refuse the preview"
        );
        let hit =
            read_isolation_cache(&ctx, &machine.id).ok_or("refusal must store a cache row")?;
        assert!(cnc_isolation_preview_cache_fresh(
            hit.revision,
            &hit.machine_id,
            &hit.params,
            app.revision,
            &machine.id,
            &params,
        ));
        assert!(
            hit.result.is_err(),
            "a refusal row keeps no preview payload"
        );
        Ok(())
    }

    #[test]
    fn repaint_with_unchanged_key_does_not_call_engine_after_refusal() -> Result<(), String> {
        let ctx = egui::Context::default();
        let (app, machine, shared) = app_with_mill_outside_work_area()?;
        assert!(app.cnc_isolation_preview(&ctx, &machine).is_err());
        let (_, _, shared_succeeding) = app_with_mill()?;
        let succeeding = shared_succeeding.lock().map_err(|e| e.to_string())?;
        assert_eq!(
            succeeding.revision, app.revision,
            "fixtures must share a revision so a stale guard is not the explanation"
        );
        let replacement = succeeding.clone();
        drop(succeeding);
        {
            let mut guard = shared.lock().map_err(|e| e.to_string())?;
            *guard = replacement;
        }
        assert!(
            app.cnc_isolation_preview(&ctx, &machine).is_err(),
            "cached refusal must block a rerun even when the session would now succeed"
        );
        Ok(())
    }

    #[test]
    fn revision_or_mill_settings_change_reruns_preview_after_refusal() -> Result<(), String> {
        let ctx = egui::Context::default();
        let (mut app, machine, shared) = app_with_mill_outside_work_area()?;
        assert!(app.cnc_isolation_preview(&ctx, &machine).is_err());
        let net = app.project.nets.first().ok_or("a routed net")?.id;
        shared
            .lock()
            .map_err(|e| e.to_string())?
            .execute("net.unroute", json!({"net": net}), None)
            .map_err(|e| e.to_string())?;
        shared
            .lock()
            .map_err(|e| e.to_string())?
            .execute(
                "track.add",
                json!({"net":net,"start":[5.0,5.0],"end":[15.0,5.0],"width":0.3,"layer":"F.Cu"}),
                None,
            )
            .map_err(|e| e.to_string())?;
        app.refresh();
        let after_revision = app
            .cnc_isolation_preview(&ctx, &machine)
            .ok()
            .ok_or("a new revision must rerun the preview after a cache miss")?;
        assert!(
            after_revision
                .get("paths")
                .and_then(Value::as_array)
                .is_some_and(|a| !a.is_empty()),
            "in-board copper must preview once the refusal key is stale"
        );

        let (app2, machine2, _) = app_with_mill_outside_work_area()?;
        let ctx2 = egui::Context::default();
        assert!(app2.cnc_isolation_preview(&ctx2, &machine2).is_err());
        let mut wider = machine2.clone();
        wider.mill.tool[0].diameter_mm += 0.05;
        let new_params = App::cnc_isolation_params(&wider, &wider.mill.tool[0]);
        assert!(app2.cnc_isolation_preview(&ctx2, &wider).is_err());
        let hit =
            read_isolation_cache(&ctx2, &machine2.id).ok_or("mill change must refresh cache")?;
        assert_eq!(hit.params, new_params);
        Ok(())
    }

    #[test]
    fn isolation_preview_reuses_the_cache_when_the_session_revision_runs_ahead_of_the_ui()
    -> Result<(), String> {
        let ctx = egui::Context::default();
        let (mut app, machine, shared) = app_with_mill()?;
        let first = app.cnc_isolation_preview(&ctx, &machine)?;
        assert!(
            first
                .get("paths")
                .and_then(Value::as_array)
                .is_some_and(|a| !a.is_empty()),
            "the preview must include toolpaths"
        );
        let net = app.project.nets.first().ok_or("a routed net")?.id;
        shared
            .lock()
            .map_err(|e| e.to_string())?
            .execute(
                "track.add",
                json!({"net":net,"start":[20.0,5.0],"end":[30.0,5.0],"width":0.3,"layer":"F.Cu"}),
                None,
            )
            .map_err(|e| e.to_string())?;
        let second = app.cnc_isolation_preview(&ctx, &machine)?;
        assert_eq!(
            second, first,
            "without the cache the stale revision guard would return None"
        );
        let mut wider_machine = machine.clone();
        wider_machine.mill.tool[0].diameter_mm += 0.05;
        app.refresh();
        let third = app.cnc_isolation_preview(&ctx, &wider_machine)?;
        assert_ne!(
            third, first,
            "a change to the mill tool must recompute the preview"
        );
        Ok(())
    }

    #[test]
    fn cache_hit_does_not_deep_copy_path_points() -> Result<(), String> {
        let ctx = egui::Context::default();
        let (app, machine, _) = app_with_mill()?;
        let first = app.cnc_isolation_preview(&ctx, &machine)?;
        let second = app.cnc_isolation_preview(&ctx, &machine)?;
        assert!(
            Arc::ptr_eq(&first, &second),
            "a cache hit must return the same shared preview payload"
        );
        Ok(())
    }

    #[test]
    fn isolation_preview_matches_paths_time_and_gaps_after_arc_cache() -> Result<(), String> {
        let ctx = egui::Context::default();
        let (app, machine, _) = app_with_mill()?;
        let first = app.cnc_isolation_preview(&ctx, &machine)?;
        let second = app.cnc_isolation_preview(&ctx, &machine)?;
        assert_eq!(first.get("paths"), second.get("paths"));
        assert_eq!(
            first.get("estimate_s"),
            second.get("estimate_s"),
            "the time estimate must match on a cache hit"
        );
        assert_eq!(
            first.get("findings"),
            second.get("findings"),
            "gap findings must match on a cache hit"
        );
        Ok(())
    }
}
