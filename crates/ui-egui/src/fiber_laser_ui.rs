//! Manufacture controls for a galvo fiber laser: the package export and the
//! machine's own settings.
//!
//! # Rules
//! - Settings are saved on the design with `machine.set`, one edit per undo step.
//! - A value typed here is marked as entered on this design, so the job writes it.
//! - Files are downloaded where the host takes bytes, written to the output
//!   folder otherwise.
//!
//! # Dependencies
//! - crates/io/src/fiber_laser.rs (`fiber_laser_package`)
//! - crates/engine/src/lib.rs for `laser_job.package`
//! - crates/engine/src/lib.rs for `machine.install`
//! - crates/engine/src/lib.rs for `machine.set`
//!
//! # Do not
//! - Talk to a machine from here.
use crate::App;
use crate::ui_kit::button::{Size, secondary_button};
use crate::ui_kit::number_field::{NumberSpec, number_field};
use crate::ui_kit::select::select;
use pcbcraft_doc::{LaserOperation, MachineProfile, ViaRivet};
use pcbcraft_io::{FIBER_LASER_STEPS, FiberLaserOptions};
use pcbcraft_text::t;
use serde_json::{Value, json};

/// Words stored as the source of a value typed by the person.
const ENTERED: &str = "entered on this design";

/// What the panel remembers between frames.
#[derive(Clone, Default)]
struct Panel {
    machine: Option<String>,
    options: FiberLaserOptions,
    checks: Vec<String>,
    not_done: Vec<String>,
}

fn panel_id() -> egui::Id {
    egui::Id::new("fiber-laser-panel")
}

fn step_label(step: &str) -> String {
    pcbcraft_text::lookup(&format!("laser.step.{step}"), &[])
}

/// A number field with a label in front; the new value on the frame it moved.
fn number(
    ui: &mut egui::Ui,
    salt: impl std::hash::Hash + std::fmt::Debug,
    value: f64,
    (unit, min, max, step, places): (&str, f64, f64, f64, usize),
    name: &str,
    tip: &str,
) -> Option<f64> {
    let mut v = value;
    let spec = NumberSpec {
        unit,
        min,
        max,
        step,
        places,
        width: 110.0,
    };
    number_field(ui, salt, &mut v, &spec, name, tip)
        .changed()
        .then_some(v)
}

impl App {
    /// The fiber laser group among the Manufacture outputs.
    pub(crate) fn fiber_laser_outputs_ui(&mut self, ui: &mut egui::Ui) {
        self.machine_lib_refresh();
        let machines: Vec<(String, String, bool)> = self
            .libws
            .machines
            .cards
            .iter()
            .filter(|c| c.get("kind").and_then(Value::as_str) == Some("laser_galvo"))
            .filter(|c| c.get("hidden").and_then(Value::as_bool) != Some(true))
            .filter_map(|c| {
                Some((
                    c.get("id")?.as_str()?.to_owned(),
                    c.get("name")?.as_str()?.to_owned(),
                    c.get("in_project").and_then(Value::as_bool) == Some(true),
                ))
            })
            .collect();
        if machines.is_empty() {
            return;
        }
        let mut panel: Panel = ui.data(|d| d.get_temp(panel_id())).unwrap_or_default();
        let mut write = None;
        ui.add_space(8.0);
        egui::Frame::NONE
            .inner_margin(egui::Margin::symmetric(12, 0))
            .show(ui, |ui| {
                egui::Frame::group(ui.style())
                    .inner_margin(egui::Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(egui::RichText::new(t!("laser.output")).strong())
                            .on_hover_text(t!("laser.output.tip"));
                        let mut pick = panel
                            .machine
                            .as_ref()
                            .and_then(|id| machines.iter().position(|m| m.0 == *id))
                            .or_else(|| machines.iter().position(|m| m.2))
                            .unwrap_or(0);
                        let names: Vec<&str> = machines.iter().map(|m| m.1.as_str()).collect();
                        select(
                            ui,
                            "laser-output-machine",
                            &mut pick,
                            &names,
                            &t!("laser.machine"),
                            &t!("laser.machine.tip"),
                            260.0,
                        );
                        let Some((id, _, installed)) = machines.get(pick).cloned() else {
                            return;
                        };
                        panel.machine = Some(id.clone());
                        if secondary_button(
                            ui,
                            None,
                            &t!("laser.write"),
                            &t!("laser.write.tip"),
                            Size::Normal,
                            true,
                        )
                        .clicked()
                        {
                            write = Some((id, installed));
                        }
                        let o = &mut panel.options;
                        egui::CollapsingHeader::new(t!("laser.settings"))
                            .id_salt("laser-output-settings")
                            .default_open(false)
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let name = t!("laser.isolation");
                                    ui.label(&name);
                                    let range = ("mm", 0.01, 2.0, 0.05, 2);
                                    let tip = t!("laser.isolation.tip");
                                    if let Some(v) = number(
                                        ui,
                                        "laser-isolation",
                                        o.isolation_width_mm,
                                        range,
                                        &name,
                                        &tip,
                                    ) {
                                        o.isolation_width_mm = v;
                                    }
                                });
                                ui.horizontal(|ui| {
                                    ui.label(t!("laser.clearing"));
                                    let mut at = usize::from(!o.full_clearing);
                                    let full = t!("laser.clearing.full");
                                    let isolation = t!("laser.clearing.isolation");
                                    select(
                                        ui,
                                        "laser-clearing",
                                        &mut at,
                                        &[&full, &isolation],
                                        &t!("laser.clearing"),
                                        &t!("laser.clearing.tip"),
                                        180.0,
                                    );
                                    o.full_clearing = at == 0;
                                });
                                ui.horizontal(|ui| {
                                    let name = t!("laser.copper");
                                    ui.label(&name);
                                    let range = ("oz", 0.25, 6.0, 0.25, 2);
                                    let tip = t!("laser.copper.tip");
                                    if let Some(v) =
                                        number(ui, "laser-copper", o.copper_oz, range, &name, &tip)
                                    {
                                        o.copper_oz = v;
                                    }
                                });
                                ui.collapsing(t!("laser.order"), |ui| {
                                    if o.order.len() != FIBER_LASER_STEPS.len() {
                                        o.order = FIBER_LASER_STEPS.map(str::to_owned).to_vec();
                                    }
                                    let mut earlier = None;
                                    for (at, step) in o.order.iter().enumerate() {
                                        ui.horizontal(|ui| {
                                            let label = step_label(step);
                                            let tip = t!("laser.order.earlier.tip", step = label);
                                            if secondary_button(
                                                ui,
                                                None,
                                                &t!("laser.order.earlier"),
                                                &tip,
                                                Size::Small,
                                                at > 0,
                                            )
                                            .clicked()
                                            {
                                                earlier = Some(at);
                                            }
                                            ui.label(label);
                                        });
                                    }
                                    if let Some(at) = earlier {
                                        o.order.swap(at - 1, at);
                                    }
                                });
                            });
                        for line in panel.checks.iter().chain(&panel.not_done) {
                            ui.label(crate::fonts::caption(line).color(self.muted()));
                        }
                    });
            });
        if let Some((id, installed)) = write {
            if !installed {
                self.run("machine.install", json!({"id": id}));
                self.libws.machines.stale = true;
            }
            self.write_fiber_laser_package(&id, &mut panel);
        }
        ui.data_mut(|d| d.insert_temp(panel_id(), panel));
    }

    /// Hand the package of machine `id` to the person: a download or a folder.
    fn write_fiber_laser_package(&mut self, id: &str, panel: &mut Panel) {
        let Some(machine) = self.project.machine_profiles.iter().find(|m| m.id == id) else {
            self.message = t!("laser.machine.missing");
            return;
        };
        let package = match pcbcraft_io::fiber_laser_package(&self.project, machine, &panel.options)
        {
            Ok(package) => package,
            Err(e) => {
                self.message = e;
                return;
            }
        };
        if self.host.takes_bytes() {
            let files: Vec<(String, Vec<u8>)> = package
                .files
                .into_iter()
                .map(|(name, text)| (name, text.into_bytes()))
                .collect();
            self.message = match self.host.save_zip("fiber-laser.zip", &files) {
                Ok(()) => t!("laser.written"),
                Err(e) => e,
            };
        } else {
            let dir = std::path::Path::new(&self.make_directory()).join("fiber-laser");
            let o = &panel.options;
            self.run(
                "laser_job.package",
                json!({
                    "profile_id": id,
                    "isolation_width_mm": o.isolation_width_mm,
                    "clearing": if o.full_clearing { "full" } else { "isolation" },
                    "copper_oz": o.copper_oz,
                    "stencil_reduction_pct": o.stencil_reduction_pct,
                    "order": o.order,
                    "directory": dir.to_string_lossy(),
                }),
            );
        }
        panel.checks = package.checks;
        panel.not_done = package.not_done;
    }

    /// Wattage, rivets and per operation settings of one galvo laser.
    pub(crate) fn fiber_laser_settings_ui(&mut self, ui: &mut egui::Ui, machine: &MachineProfile) {
        let mut next = machine.clone();
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let name = t!("laser.watts");
            ui.label(&name);
            let watts = next.laser.source_watts.unwrap_or(0.0);
            let range = ("W", 1.0, 1000.0, 1.0, 0);
            let tip = t!("laser.watts.tip");
            if let Some(v) = number(ui, "laser-watts", watts, range, &name, &tip) {
                next.laser.source_watts = Some(v);
            }
        });
        ui.label(egui::RichText::new(t!("laser.rivets")).strong())
            .on_hover_text(t!("laser.rivets.tip"));
        self.rivet_rows(ui, &mut next);
        ui.add_space(8.0);
        ui.label(egui::RichText::new(t!("laser.settings")).strong())
            .on_hover_text(t!("laser.settings.tip"));
        for op in &mut next.laser.operation {
            operation_rows(ui, op);
        }
        if next != *machine
            && let Ok(profile) = serde_json::to_value(&next)
        {
            self.run("machine.set", json!({"profile": profile}));
        }
    }

    fn rivet_rows(&mut self, ui: &mut egui::Ui, next: &mut MachineProfile) {
        let none = t!("laser.rivet.none");
        let mut names = vec![none.as_str()];
        names.extend(next.laser.rivet.iter().map(|r| r.name.as_str()));
        let mut at = next
            .laser
            .via_rivet
            .as_ref()
            .and_then(|n| names.iter().position(|name| name == n))
            .unwrap_or(0);
        ui.horizontal(|ui| {
            ui.label(t!("laser.rivet.used"));
            select(
                ui,
                "laser-via-rivet",
                &mut at,
                &names,
                &t!("laser.rivet.used"),
                &t!("laser.rivet.used.tip"),
                180.0,
            );
        });
        let picked = (at > 0)
            .then(|| names.get(at).map(|n| (*n).to_owned()))
            .flatten();
        next.laser.via_rivet = picked;
        egui::Grid::new("laser-rivet-grid")
            .num_columns(5)
            .spacing([8.0, 4.0])
            .show(ui, |ui| {
                ui.label(t!("laser.rivet.size"));
                ui.label(t!("laser.rivet.barrel"));
                ui.label(t!("laser.rivet.length"));
                ui.label(t!("laser.rivet.head"));
                ui.label(t!("laser.rivet.pad"));
                ui.end_row();
                for r in &mut next.laser.rivet {
                    ui.label(&r.name);
                    let tip = t!("laser.rivet.used.tip");
                    let mm = ("mm", 0.1, 20.0, 0.1, 2);
                    let salt = ("rivet-barrel", r.name.clone());
                    if let Some(v) = number(ui, salt, r.barrel_mm, mm, &r.name, &tip) {
                        r.barrel_mm = v;
                    }
                    let salt = ("rivet-length", r.name.clone());
                    if let Some(v) = number(ui, salt, r.length_mm, mm, &r.name, &tip) {
                        r.length_mm = v;
                    }
                    let salt = ("rivet-head", r.name.clone());
                    let head = r.head_mm.unwrap_or(0.0);
                    let range = ("mm", 0.0, 20.0, 0.1, 2);
                    if let Some(v) = number(ui, salt, head, range, &r.name, &tip) {
                        r.head_mm = (v > 0.0).then_some(v);
                    }
                    let salt = ("rivet-pad", r.name.clone());
                    let pad = r.pad_mm.unwrap_or(r.barrel_mm * 2.0);
                    if let Some(v) = number(ui, salt, pad, mm, &r.name, &tip) {
                        r.pad_mm = Some(v);
                    }
                    ui.end_row();
                }
            });
        if secondary_button(
            ui,
            None,
            &t!("laser.rivet.add"),
            &t!("laser.rivet.add.tip"),
            Size::Small,
            true,
        )
        .clicked()
        {
            let number = next.laser.rivet.len() + 1;
            next.laser.rivet.push(ViaRivet {
                name: format!("rivet {number}"),
                barrel_mm: 1.0,
                length_mm: 3.0,
                head_mm: None,
                pad_mm: None,
            });
        }
    }
}

/// The editable values of one operation. An edit marks the row as entered.
fn operation_rows(ui: &mut egui::Ui, op: &mut LaserOperation) {
    let before = op.clone();
    let title = if op.source.is_empty() {
        t!("laser.needs_test", operation = op.name)
    } else {
        op.name.clone()
    };
    ui.collapsing(title, |ui| {
        if !op.source.is_empty() {
            ui.label(crate::fonts::caption(t!(
                "laser.source",
                source = op.source
            )));
        }
        egui::Grid::new(("laser-op", &op.name))
            .num_columns(2)
            .spacing([8.0, 4.0])
            .show(ui, |ui| {
                let row = |ui: &mut egui::Ui,
                           key: &str,
                           value: &mut f64,
                           range: (&str, f64, f64, f64, usize)| {
                    let name = pcbcraft_text::lookup(&format!("laser.field.{key}"), &[]);
                    ui.label(&name);
                    let salt = ("laser-field", before.name.clone(), key.to_owned());
                    let tip = t!("laser.settings.tip");
                    if let Some(v) = number(ui, salt, *value, range, &name, &tip) {
                        *value = v;
                    }
                    ui.end_row();
                };
                row(
                    ui,
                    "power",
                    &mut op.power_percent,
                    ("%", 0.0, 100.0, 1.0, 0),
                );
                row(
                    ui,
                    "speed",
                    &mut op.speed_mm_s,
                    ("mm/s", 1.0, 10000.0, 10.0, 0),
                );
                row(
                    ui,
                    "frequency",
                    &mut op.frequency_khz,
                    ("kHz", 1.0, 4000.0, 1.0, 0),
                );
                row(
                    ui,
                    "pulse",
                    &mut op.pulse_width_ns,
                    ("ns", 2.0, 500.0, 1.0, 0),
                );
                let mut passes = f64::from(op.passes);
                row(ui, "passes", &mut passes, ("", 1.0, 1000.0, 1.0, 0));
                op.passes = passes.round().clamp(1.0, 1000.0) as u32;
                let mut spacing = op.line_interval_mm.unwrap_or(0.05);
                let shown = spacing;
                row(ui, "spacing", &mut spacing, ("mm", 0.001, 1.0, 0.005, 3));
                if spacing != shown {
                    op.line_interval_mm = Some(spacing);
                }
            });
        if secondary_button(
            ui,
            None,
            &t!("laser.confirm"),
            &t!("laser.confirm.tip"),
            Size::Small,
            op.source.is_empty(),
        )
        .clicked()
        {
            op.source = ENTERED.to_owned();
        }
    });
    let values_changed = LaserOperation {
        source: before.source.clone(),
        ..op.clone()
    } != before;
    if values_changed {
        op.source = ENTERED.to_owned();
        // What was confirmed in use was the old values.
        op.verified = false;
    }
}
