//! Workspace UI for reusable schematic page copies, board repeat layout, and design block files.
//!
//! Context: engine commands `schematic.instance_add`, `board.repeat_layout`,
//! `schematic.export_design_block` and `schematic.import_design_block` live in
//! `crates/engine/src/lib.rs`. This module is the only place those commands are
//! reached from menus and the schematic properties aside.
//!
//! # Dependencies
//! - crates/doc/src/sheet_instances.rs (`SheetInstance`, bounds)
//! - crates/ui-egui/src/schematic_port.rs (child box size for placement gaps)
//!
//! # Do not
//! - Call the engine with hand-built project edits; always go through `App::run` or `tool_call`.

use super::*;
use crate::pages::page_label;
use crate::schematic_port::{CHILD_BOX_H, CHILD_BOX_W};
use crate::ui_kit::{
    button::{Size, secondary_button},
    form_row::{FormWidth, form_row},
    number_field::{NumberSpec, number_field},
    section::section,
    select::select,
};

const ROW: FormWidth = FormWidth::Aside;

/// Dialog and form state for instance placement, repeat layout, and design blocks.
#[derive(Clone, Debug, Default)]
pub(crate) struct State {
    pub repeat_open: bool,
    pub block_save_open: bool,
    pub block_insert_open: bool,
    template_sheet: Id,
    instance_name: String,
    reference_offset: u64,
    repeat_source: Id,
    repeat_anchor: String,
    repeat_targets: Vec<Id>,
    block_path: String,
    block_import_name: String,
    block_import_offset: u64,
}

impl State {
    /// Opens the repeat-layout dialog with defaults from the current page copies.
    pub(crate) fn begin_repeat_layout(&mut self, instances: &[pcbcraft_doc::SheetInstance]) {
        self.repeat_open = true;
        if self.repeat_anchor.is_empty() {
            self.repeat_anchor = "R1".into();
        }
        let src = instances.first().map(|i| i.id).unwrap_or(0);
        self.repeat_source = src;
        self.repeat_targets = repeat_candidates(instances, src);
    }
}

/// Copies that can take the layout of `source`: same template, same parent page.
fn repeat_candidates(instances: &[pcbcraft_doc::SheetInstance], source: Id) -> Vec<Id> {
    let Some(from) = instances.iter().find(|i| i.id == source) else {
        return Vec::new();
    };
    instances
        .iter()
        .filter(|i| i.id != source && i.sheet == from.sheet && i.parent == from.parent)
        .map(|i| i.id)
        .collect()
}

fn template_sheets(project: &Project) -> Vec<(Id, String)> {
    project
        .sheets
        .iter()
        .filter(|s| {
            project
                .components
                .iter()
                .any(|c| c.sheet == s.id && c.instance.is_none())
        })
        .map(|s| (s.id, s.name.clone()))
        .collect()
}

/// The first free spot in the top row of `parent`, clear of page copies and child page boxes.
fn next_entry(project: &Project, parent: Id) -> Point {
    let taken: Vec<Point> = project
        .sheet_instances
        .iter()
        .filter(|i| i.parent == parent)
        .map(|i| i.entry)
        .chain(
            project
                .sheets
                .iter()
                .filter(|s| s.parent == Some(parent))
                .filter_map(|s| s.entry),
        )
        .collect();
    let mut at = Point::new(10.0, 10.0);
    // One box covers at most two spots, so this many steps always reach a free one.
    for _ in 0..=taken.len() * 2 {
        let clear = taken
            .iter()
            .all(|e| (e.x - at.x).abs() >= CHILD_BOX_W || (e.y - at.y).abs() >= CHILD_BOX_H);
        if clear {
            break;
        }
        at.x += CHILD_BOX_W + 10.0;
    }
    at
}

/// The instance whose box contains `pos` on parent page `parent`.
pub(crate) fn instance_at(project: &Project, parent: Id, pos: Point) -> Option<Id> {
    project
        .sheet_instances
        .iter()
        .filter(|i| i.parent == parent)
        .find(|i| inside_box(i.entry, pos))
        .map(|i| i.id)
}

fn inside_box(entry: Point, pos: Point) -> bool {
    let lo = entry;
    let hi = Point::new(entry.x + CHILD_BOX_W, entry.y + CHILD_BOX_H);
    pos.x >= lo.x && pos.x <= hi.x && pos.y >= lo.y && pos.y <= hi.y
}

pub(crate) fn template_sheet_for_instance(project: &Project, instance: Id) -> Option<Id> {
    project
        .sheet_instances
        .iter()
        .find(|i| i.id == instance)
        .map(|i| i.sheet)
}

impl App {
    pub(crate) fn paint_sheet_instance_boxes(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        camera: Camera,
        p: &Project,
        page: Id,
        sc: &canvas::sheet::SheetColours,
    ) {
        for inst in p.sheet_instances.iter().filter(|i| i.parent == page) {
            let (a, b) = (
                inst.entry,
                Point::new(inst.entry.x + CHILD_BOX_W, inst.entry.y + CHILD_BOX_H),
            );
            let tl = camera.screen(a, rect);
            let br = camera.screen(b, rect);
            let frame = egui::Rect::from_min_max(tl, br);
            painter.rect_stroke(
                frame,
                0.0,
                Stroke::new(2.0, sc.select),
                egui::StrokeKind::Inside,
            );
            let sheet_name = page_label(p, inst.sheet);
            let label = format!("{} ({} +{})", inst.name, sheet_name, inst.reference_offset);
            painter.text(
                frame.left_top() + egui::vec2(4.0, 2.0),
                Align2::LEFT_TOP,
                label,
                crate::canvas::text_style::role_font(
                    crate::canvas::text_style::TextRole::Value,
                    camera.zoom,
                ),
                sc.text,
            );
        }
    }

    /// Properties aside: place another copy of a template page on the open parent page.
    pub(crate) fn sheet_instance_properties(&mut self, ui: &mut egui::Ui) {
        if self.tab != Tab::Schematic {
            return;
        }
        let parent = self.schematic_page();
        let mut templates = template_sheets(&self.project);
        // A page cannot hold a copy of itself.
        templates.retain(|(id, _)| *id != parent);
        if templates.is_empty() {
            return;
        }
        let mut st = self.sheet_instances_ui.clone();
        if !templates.iter().any(|(id, _)| *id == st.template_sheet) {
            st.template_sheet = templates[0].0;
        }
        let tip_place = command_tip("schematic.instance_add");
        section(
            ui,
            ("sheet-instances", parent),
            &t!("schematic.instances.section"),
            &t!("schematic.instances.section.tip"),
            |ui| {
                let names: Vec<String> = templates.iter().map(|(_, n)| n.clone()).collect();
                let labels: Vec<&str> = names.iter().map(String::as_str).collect();
                let mut pick = templates
                    .iter()
                    .position(|(id, _)| *id == st.template_sheet)
                    .unwrap_or(0);
                form_row(
                    ui,
                    ROW,
                    &t!("schematic.instances.template"),
                    None,
                    None,
                    |ui| {
                        select(
                            ui,
                            "instance-template",
                            &mut pick,
                            &labels,
                            &t!("schematic.instances.template"),
                            &t!("schematic.instances.template.tip"),
                            160.0,
                        );
                    },
                );
                st.template_sheet = templates[pick].0;
                form_row(ui, ROW, &t!("schematic.instances.name"), None, None, |ui| {
                    ui.add(
                        crate::targets::text_field(&mut st.instance_name)
                            .hint_text(t!("schematic.instances.name.hint")),
                    )
                    .on_hover_text(t!("schematic.instances.name.tip"))
                    .named(&t!("schematic.instances.name"));
                });
                form_row(
                    ui,
                    ROW,
                    &t!("schematic.instances.offset"),
                    None,
                    None,
                    |ui| {
                        let mut off = st.reference_offset as f64;
                        let spec = NumberSpec {
                            unit: "",
                            step: 1.0,
                            min: 0.0,
                            max: pcbcraft_doc::MAX_REFERENCE_OFFSET as f64,
                            places: 0,
                            width: 120.0,
                        };
                        number_field(
                            ui,
                            "instance-offset",
                            &mut off,
                            &spec,
                            &t!("schematic.instances.offset"),
                            &t!("schematic.instances.offset.tip"),
                        );
                        st.reference_offset = off.round() as u64;
                    },
                );
                if secondary_button(
                    ui,
                    None,
                    &t!("schematic.instances.place"),
                    &tip_place,
                    Size::Normal,
                    true,
                )
                .clicked()
                {
                    let name = st.instance_name.trim().to_string();
                    if name.is_empty() {
                        self.message = t!("schematic.instances.name_missing");
                    } else {
                        let entry = next_entry(&self.project, parent);
                        self.tool_call(
                            "schematic.instance_add",
                            json!({
                                "sheet": st.template_sheet,
                                "name": name,
                                "parent": parent,
                                "entry": entry,
                                "reference_offset": st.reference_offset,
                            }),
                        );
                    }
                }
                let on_parent: Vec<_> = self
                    .project
                    .sheet_instances
                    .iter()
                    .filter(|i| i.parent == parent)
                    .collect();
                if !on_parent.is_empty() {
                    ui.add_space(6.0);
                    ui.label(fonts::caption(t!("schematic.instances.on_page")));
                    for inst in on_parent {
                        ui.label(fonts::text(
                            fonts::Role::Mono,
                            format!(
                                "{} · {} +{}",
                                inst.name,
                                page_label(&self.project, inst.sheet),
                                inst.reference_offset
                            ),
                        ));
                    }
                }
            },
        );
        self.sheet_instances_ui = st;
    }

    pub(crate) fn repeat_layout_window(&mut self, ctx: &egui::Context) {
        if !self.sheet_instances_ui.repeat_open {
            return;
        }
        let mut open = true;
        let tip = command_tip("board.repeat_layout");
        egui::Window::new(t!("schematic.instances.repeat_title"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                let instances = self.project.sheet_instances.clone();
                if instances.len() < 2 {
                    ui.label(t!("schematic.instances.repeat_need_two"));
                    return;
                }
                let mut st = self.sheet_instances_ui.clone();
                if !instances.iter().any(|i| i.id == st.repeat_source) {
                    st.repeat_source = instances[0].id;
                }
                let source_labels: Vec<String> = instances
                    .iter()
                    .map(|i| format!("{} ({})", i.name, page_label(&self.project, i.sheet)))
                    .collect();
                let source_refs: Vec<&str> = source_labels.iter().map(String::as_str).collect();
                let mut source_pick = instances
                    .iter()
                    .position(|i| i.id == st.repeat_source)
                    .unwrap_or(0);
                form_row(
                    ui,
                    ROW,
                    &t!("schematic.instances.repeat_source"),
                    None,
                    None,
                    |ui| {
                        select(
                            ui,
                            "repeat-source",
                            &mut source_pick,
                            &source_refs,
                            &t!("schematic.instances.repeat_source"),
                            &t!("schematic.instances.repeat_source.tip"),
                            200.0,
                        );
                    },
                );
                let source_changed = st.repeat_source != instances[source_pick].id;
                st.repeat_source = instances[source_pick].id;
                form_row(
                    ui,
                    ROW,
                    &t!("schematic.instances.repeat_anchor"),
                    None,
                    None,
                    |ui| {
                        ui.add(crate::targets::text_field(&mut st.repeat_anchor))
                            .on_hover_text(t!("schematic.instances.repeat_anchor.tip"))
                            .named(&t!("schematic.instances.repeat_anchor"));
                    },
                );
                ui.label(fonts::caption(t!("schematic.instances.repeat_targets")));
                let candidates = repeat_candidates(&instances, st.repeat_source);
                if source_changed {
                    st.repeat_targets = candidates.clone();
                }
                st.repeat_targets.retain(|id| candidates.contains(id));
                if candidates.is_empty() {
                    ui.label(t!("schematic.instances.repeat_need_two"));
                }
                for inst in instances.iter().filter(|i| candidates.contains(&i.id)) {
                    let mut on = st.repeat_targets.contains(&inst.id);
                    let label =
                        format!("{} ({})", inst.name, page_label(&self.project, inst.sheet));
                    if ui
                        .checkbox(&mut on, label)
                        .on_hover_text(t!("schematic.instances.repeat_targets.tip"))
                        .changed()
                    {
                        if on {
                            st.repeat_targets.push(inst.id);
                        } else {
                            st.repeat_targets.retain(|id| *id != inst.id);
                        }
                    }
                }
                if secondary_button(
                    ui,
                    None,
                    &t!("schematic.instances.repeat_run"),
                    &tip,
                    Size::Normal,
                    !st.repeat_targets.is_empty() && !st.repeat_anchor.trim().is_empty(),
                )
                .clicked()
                {
                    self.run(
                        "board.repeat_layout",
                        json!({
                            "source_instance": st.repeat_source,
                            "targets": st.repeat_targets,
                            "anchor_reference": st.repeat_anchor.trim(),
                        }),
                    );
                    st.repeat_open = false;
                }
                self.sheet_instances_ui = st;
            });
        self.sheet_instances_ui.repeat_open &= open;
    }

    pub(crate) fn design_block_windows(&mut self, ctx: &egui::Context) {
        if self.sheet_instances_ui.block_save_open {
            let mut open = true;
            let tip = command_tip("schematic.export_design_block");
            egui::Window::new(t!("menu.file.design_block_save"))
                .open(&mut open)
                .collapsible(false)
                .show(ctx, |ui| {
                    let mut st = self.sheet_instances_ui.clone();
                    let templates = template_sheets(&self.project);
                    if templates.is_empty() {
                        ui.label(t!("schematic.instances.block_no_template"));
                        self.sheet_instances_ui.block_save_open = false;
                        return;
                    }
                    if !templates.iter().any(|(id, _)| *id == st.template_sheet) {
                        st.template_sheet = templates[0].0;
                    }
                    let names: Vec<String> = templates.iter().map(|(_, n)| n.clone()).collect();
                    let labels: Vec<&str> = names.iter().map(String::as_str).collect();
                    let mut pick = templates
                        .iter()
                        .position(|(id, _)| *id == st.template_sheet)
                        .unwrap_or(0);
                    form_row(
                        ui,
                        ROW,
                        &t!("schematic.instances.template"),
                        None,
                        None,
                        |ui| {
                            select(
                                ui,
                                "block-export-sheet",
                                &mut pick,
                                &labels,
                                &t!("schematic.instances.template"),
                                &t!("schematic.instances.template.tip"),
                                200.0,
                            );
                        },
                    );
                    st.template_sheet = templates[pick].0;
                    form_row(
                        ui,
                        ROW,
                        &t!("schematic.instances.block_path"),
                        None,
                        None,
                        |ui| {
                            ui.add(crate::targets::text_field(&mut st.block_path))
                                .on_hover_text(t!("schematic.instances.block_path.tip"))
                                .named(&t!("schematic.instances.block_path"));
                        },
                    );
                    if secondary_button(
                        ui,
                        None,
                        &t!("menu.file.design_block_save"),
                        &tip,
                        Size::Normal,
                        !st.block_path.trim().is_empty(),
                    )
                    .clicked()
                    {
                        let path = st.block_path.trim().to_string();
                        self.tool_call(
                            "schematic.export_design_block",
                            json!({"sheet": st.template_sheet, "path": path}),
                        );
                        st.block_save_open = false;
                    }
                    self.sheet_instances_ui = st;
                });
            self.sheet_instances_ui.block_save_open &= open;
        }
        if self.sheet_instances_ui.block_insert_open {
            let mut open = true;
            let tip = command_tip("schematic.import_design_block");
            egui::Window::new(t!("menu.file.design_block_insert"))
                .open(&mut open)
                .collapsible(false)
                .show(ctx, |ui| {
                    let mut st = self.sheet_instances_ui.clone();
                    let parent = if self.tab == Tab::Schematic {
                        self.schematic_page()
                    } else {
                        0
                    };
                    form_row(
                        ui,
                        ROW,
                        &t!("schematic.instances.block_path"),
                        None,
                        None,
                        |ui| {
                            ui.add(crate::targets::text_field(&mut st.block_path))
                                .on_hover_text(t!("schematic.instances.block_path.tip"))
                                .named(&t!("schematic.instances.block_path"));
                        },
                    );
                    form_row(ui, ROW, &t!("schematic.instances.name"), None, None, |ui| {
                        ui.add(crate::targets::text_field(&mut st.block_import_name))
                            .on_hover_text(t!("schematic.instances.block_import_name.tip"))
                            .named(&t!("schematic.instances.name"));
                    });
                    form_row(
                        ui,
                        ROW,
                        &t!("schematic.instances.offset"),
                        None,
                        None,
                        |ui| {
                            let mut off = st.block_import_offset as f64;
                            let spec = NumberSpec {
                                unit: "",
                                step: 1.0,
                                min: 0.0,
                                max: pcbcraft_doc::MAX_REFERENCE_OFFSET as f64,
                                places: 0,
                                width: 120.0,
                            };
                            number_field(
                                ui,
                                "block-import-offset",
                                &mut off,
                                &spec,
                                &t!("schematic.instances.offset"),
                                &t!("schematic.instances.offset.tip"),
                            );
                            st.block_import_offset = off.round() as u64;
                        },
                    );
                    if secondary_button(
                        ui,
                        None,
                        &t!("menu.file.design_block_insert"),
                        &tip,
                        Size::Normal,
                        !st.block_path.trim().is_empty(),
                    )
                    .clicked()
                    {
                        let path = st.block_path.trim().to_string();
                        let name = st.block_import_name.trim();
                        let entry = next_entry(&self.project, parent);
                        let mut params = json!({
                            "path": path,
                            "parent": parent,
                            "entry": entry,
                            "reference_offset": st.block_import_offset,
                        });
                        if !name.is_empty() {
                            params["name"] = json!(name);
                        }
                        self.tool_call("schematic.import_design_block", params);
                        st.block_insert_open = false;
                    }
                    self.sheet_instances_ui = st;
                });
            self.sheet_instances_ui.block_insert_open &= open;
        }
    }
}
