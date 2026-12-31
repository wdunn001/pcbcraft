//! The Properties aside built from kit sections and form rows.
//!
//! # Rules
//! - A part shows GENERAL, POSITION, PINS, MANUFACTURING and, for kind `ldo`, REGULATOR. Other objects show GENERAL. The board root shows BOARD, STACKUP.
//! - Every edit goes through an engine command. A field commits on Enter or when it loses focus.
//! - Every control has a catalog tooltip. The Sourcing section lives in `sourcing_panel.rs`.
//!
//! # Dependencies
//! - crates/ui-egui/src/ui_kit/section.rs
//! - crates/ui-egui/src/ui_kit/form_row.rs
//! - crates/ui-egui/src/ui_kit/number_field.rs
//! - crates/ui-egui/src/ui_kit/segmented.rs
//! - crates/ui-egui/src/lib.rs (`run`, `duplicate_selection`, `delete_selection`)
//!
//! # Do not
//! - Keep state of the document here; read it from `App::project` each frame.
pub(crate) mod artifact_kind;
pub(crate) mod artifact_preview;
mod layer_shape;
mod outline_table;
mod shape;
use super::*;
use crate::fonts::{self, Role};
use crate::theme;
use crate::ui_kit::{
    button::{Size, ghost_button, secondary_button},
    chip::chip,
    form_row::{FormWidth, form_row, toggle_row},
    number_field::{NumberSpec, number_field},
    section::section,
    segmented::{Segment, SegmentedStyle, segmented_styled},
};

const ROW: FormWidth = FormWidth::Aside;

#[derive(Clone, Debug)]
pub(crate) struct NetSplitPrompt {
    pub net: Id,
    pub name: String,
    pub pages: Vec<Id>,
}

#[derive(Clone, Debug)]
pub(crate) struct NetJoinPrompt {
    pub net: Id,
    pub name: String,
}

/// A read-only value in a form row: mono text, muted when empty.
fn value_text(ui: &mut egui::Ui, text: &str) {
    let t = theme::tokens(ui.ctx());
    ui.label(fonts::text(Role::Mono, text).color(t.text));
}

/// The readable, translated name of a part kind; an unlisted kind loses its underscores.
pub(crate) fn kind_name(kind: &str) -> String {
    match kind {
        "mcu" => t!("kind.mcu"),
        "ic" => t!("kind.ic"),
        "ldo" => t!("kind.ldo"),
        "buck" => t!("kind.buck"),
        "crystal" => t!("kind.crystal"),
        "oscillator" => t!("kind.oscillator"),
        "mosfet" => t!("kind.mosfet"),
        "transistor" => t!("kind.transistor"),
        "diode" => t!("kind.diode"),
        "tvs" => t!("kind.tvs"),
        "inductor" => t!("kind.inductor"),
        "fuse" => t!("kind.fuse"),
        "relay" => t!("kind.relay"),
        "motor_driver" => t!("kind.motor_driver"),
        "opamp" => t!("kind.opamp"),
        "sensor" => t!("kind.sensor"),
        "antenna" => t!("kind.antenna"),
        "test_point" => t!("kind.test_point"),
        "connector_power" => t!("kind.connector_power"),
        "common_mode_choke" => t!("kind.common_mode_choke"),
        "resistor" => t!("kind.resistor"),
        "capacitor" => t!("kind.capacitor"),
        "led" => t!("kind.led"),
        "connector" => t!("kind.connector"),
        "power" => t!("kind.power"),
        "ic_mcu" => t!("kind.mcu"),
        "esd" => t!("kind.tvs"),
        other => other.replace('_', " "),
    }
}

impl App {
    /// The header of the Properties aside: reference or name, then a caption line.
    pub(crate) fn properties_header(&self, ui: &mut egui::Ui, title: &str, caption: &str) {
        let t = theme::tokens(ui.ctx());
        egui::Frame::NONE
            .inner_margin(egui::Margin::ZERO)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(fonts::title(title).color(t.text));
                if !caption.is_empty() {
                    ui.label(fonts::caption(caption).color(t.muted));
                }
            });
    }

    /// The part's name, edited in place and committed on Enter or on leaving the field.
    ///
    /// # Rules
    /// - A name another part has is refused with a sentence and the old name stays.
    /// - One rename is one `components.update`, so one undo step.
    fn reference_field(&mut self, ui: &mut egui::Ui, c: &pcbcraft_doc::Component) {
        let memory = egui::Id::new(("prop-reference", c.id));
        let mut text: String = ui
            .data(|d| d.get_temp(memory))
            .unwrap_or_else(|| c.reference.clone());
        let r = ui
            .add(crate::targets::text_field(&mut text).desired_width(f32::INFINITY))
            .named(&t!("props.reference"))
            .on_hover_text(t!("props.reference.tip"));
        if r.lost_focus() {
            ui.data_mut(|d| d.remove_temp::<String>(memory));
            let name = text.trim();
            if name.is_empty() || name == c.reference {
                return;
            }
            if self
                .project
                .components
                .iter()
                .any(|other| other.id != c.id && other.reference == name)
            {
                self.message = t!("props.reference.taken", name = name);
                return;
            }
            self.run(
                "components.update",
                json!({"updates": [{"id": c.id, "reference": name}]}),
            );
        } else if r.has_focus() {
            ui.data_mut(|d| d.insert_temp(memory, text));
        }
    }

    /// A part (schematic symbol or board footprint) as sections.
    ///
    /// # Rules
    /// - Value commits as `component.value`; X, Y and Rotation commit as moves.
    /// - Side flips the footprint; Lock position toggles `footprint.set_locked`.
    ///
    /// # Dependencies
    /// - crates/engine/src/lib.rs for the commands named above.
    ///
    /// # Do not
    /// - Offer a parts-list or placement toggle: the document has no per-part flag for them.
    pub(crate) fn part_properties(
        &mut self,
        ui: &mut egui::Ui,
        id: Id,
        c: &pcbcraft_doc::Component,
    ) {
        let t = theme::tokens(ui.ctx());
        self.properties_header(ui, &c.reference, &kind_name(&c.kind));
        let footprint = self.project.footprint(id).cloned();
        let on_board = footprint.is_some();
        // A bare pad is copper or a hole: it has no value, footprint name or part data.
        let bare = c.is_bare_pad();
        section(
            ui,
            "general",
            &t!("props.general"),
            &t!("props.general.tip"),
            |ui| {
                form_row(ui, ROW, &t!("props.reference"), None, None, |ui| {
                    self.reference_field(ui, c);
                });
                if !c.units.is_empty() && self.project.component(id).is_some() {
                    let before = self.selected_unit;
                    form_row(ui, ROW, &t!("props.unit"), None, None, |ui| {
                        egui::ComboBox::from_id_salt("selected-symbol-unit")
                            .selected_text(t!(
                                "board.inspector.unit_selected_unit",
                                selected_unit = self.selected_unit
                            ))
                            .show_ui(ui, |ui| {
                                for unit in std::iter::once(1).chain(c.units.iter().map(|u| u.unit))
                                {
                                    ui.selectable_value(
                                        &mut self.selected_unit,
                                        unit,
                                        t!("board.inspector.unit_unit", unit = unit),
                                    )
                                    .on_hover_text(t!("board.inspector.unit_unit.tip"));
                                }
                            })
                            .response
                            .named(&t!("a11y.part_unit"));
                    });
                    if before != self.selected_unit {
                        self.load_properties();
                    }
                }
                if bare {
                    return;
                }
                let mut commit = false;
                form_row(
                    ui,
                    ROW,
                    &t!("props.value"),
                    Some(&t!("props.value.hint")),
                    None,
                    |ui| {
                        let r = ui
                            .add(
                                crate::targets::text_field(&mut self.value)
                                    .desired_width(f32::INFINITY),
                            )
                            .named(&t!("board.inspector.value"))
                            .on_hover_text(t!("props.value.hint"));
                        commit = r.lost_focus() && self.value != c.value;
                    },
                );
                if commit {
                    self.run("component.value", json!({"id": c.id, "value": self.value}));
                }
                let footprint_name = c
                    .library_footprint
                    .as_ref()
                    .map(|f| f.definition.name.clone())
                    .unwrap_or_else(|| {
                        if c.library_symbol.is_some() {
                            t!("props.footprint_none")
                        } else {
                            t!("props.footprint_starter")
                        }
                    });
                form_row(ui, ROW, &t!("props.footprint"), None, None, |ui| {
                    value_text(ui, &footprint_name);
                });
            },
        );
        // The body size of the symbol this part draws. The canvas paints a
        // handle on each corner of a selected symbol, which reads as "drag me
        // to resize", and nothing reads those handles. Until they do, this is
        // the way to widen a symbol whose pin names meet in the middle.
        if let Some(symbol) = c.library_symbol.as_ref() {
            let body = symbol
                .definition
                .graphics
                .iter()
                .filter_map(|g| match &g.primitive {
                    pcbcraft_library::Graphic::Rectangle { start, end, .. } => {
                        Some(((end.x - start.x).abs(), (end.y - start.y).abs()))
                    }
                    _ => None,
                })
                .max_by(|a, b| (a.0 * a.1).total_cmp(&(b.0 * b.1)));
            if let Some((bw, bh)) = body {
                section(
                    ui,
                    "symbol-body",
                    &t!("props.body"),
                    &t!("props.body.tip"),
                    |ui| {
                        let spec = NumberSpec {
                            width: 110.0,
                            min: 0.01,
                            max: 1000.0,
                            ..NumberSpec::default()
                        };
                        let (mut w, mut h) = (bw, bh);
                        let wide = form_row(ui, ROW, &t!("props.width"), None, None, |ui| {
                            number_field(
                                ui,
                                "prop-body-w",
                                &mut w,
                                &spec,
                                "Body width",
                                &t!("props.body.width.tip"),
                            )
                            .changed()
                        });
                        let tall = form_row(ui, ROW, &t!("props.height"), None, None, |ui| {
                            number_field(
                                ui,
                                "prop-body-h",
                                &mut h,
                                &spec,
                                "Body height",
                                &t!("props.body.height.tip"),
                            )
                            .changed()
                        });
                        if wide || tall {
                            // The part draws from the copy embedded in it, so
                            // the edit goes to the part. A library edit would
                            // leave this part looking exactly as it did.
                            self.run(
                                "component.symbol_body_resize",
                                json!({"id": id, "width": w, "height": h}),
                            );
                        }
                    },
                );
            }
        }
        section(
            ui,
            "position",
            &t!("props.position"),
            &t!("props.position.tip"),
            |ui| {
                let spec = NumberSpec {
                    width: 110.0,
                    ..NumberSpec::default()
                };
                let (mut x, mut y) = (self.x, self.y);
                let moved_x = form_row(ui, ROW, "X", None, None, |ui| {
                    number_field(
                        ui,
                        "prop-x",
                        &mut x,
                        &spec,
                        "X position",
                        &t!("props.x.tip"),
                    )
                    .changed()
                });
                let moved_y = form_row(ui, ROW, "Y", None, None, |ui| {
                    number_field(
                        ui,
                        "prop-y",
                        &mut y,
                        &spec,
                        "Y position",
                        &t!("props.y.tip"),
                    )
                    .changed()
                });
                if moved_x || moved_y {
                    self.x = x;
                    self.y = y;
                    let mut params = json!({"id": id, "position": {"x": x, "y": y}});
                    if self.project.component(id).is_some() {
                        params["unit"] = json!(self.selected_unit);
                    }
                    self.run(
                        if on_board {
                            "footprint.move"
                        } else {
                            "component.move"
                        },
                        params,
                    );
                }
                let rotation = footprint.as_ref().map_or_else(
                    || {
                        c.unit_placement(self.selected_unit)
                            .map_or(c.rotation, |p| p.1)
                    },
                    |f| f.rotation,
                );
                let mut degrees = rotation;
                let spin = NumberSpec {
                    unit: "°",
                    step: 90.0,
                    min: -360.0,
                    max: 360.0,
                    places: 0,
                    width: 110.0,
                };
                let turned = form_row(ui, ROW, &t!("props.rotation"), None, None, |ui| {
                    number_field(
                        ui,
                        "prop-rot",
                        &mut degrees,
                        &spin,
                        "Rotation",
                        &t!("props.rotation.tip"),
                    )
                    .changed()
                });
                if turned {
                    if on_board {
                        self.run("footprint.rotate", json!({"id": id, "degrees": degrees}));
                    } else {
                        self.run(
                            "component.rotate",
                            json!({"id": id, "unit": self.selected_unit, "degrees": degrees}),
                        );
                    }
                }
                if on_board {
                    let component_id = footprint.as_ref().map(|f| f.component).unwrap_or(id);
                    if secondary_button(
                        ui,
                        None,
                        &t!("board.inspector.place_by_rule"),
                        &t!("board.inspector.place_by_rule.tip"),
                        Size::Small,
                        true,
                    )
                    .clicked()
                    {
                        self.place_satellite_by_rule(component_id);
                    }
                    let bottom = footprint
                        .as_ref()
                        .is_some_and(|f| f.board_side() == pcbcraft_doc::Layer::Back);
                    let mut side = usize::from(bottom);
                    let (top_label, bottom_label) =
                        (t!("workspace.side_top"), t!("workspace.side_bottom"));
                    let (top_tip, bottom_tip) =
                        (t!("props.side_top.tip"), t!("props.side_bottom.tip"));
                    form_row(ui, ROW, &t!("props.side"), None, None, |ui| {
                        let group = t!("props.side");
                        segmented_styled(
                            ui,
                            "prop-side",
                            &mut side,
                            &[
                                Segment::text(&top_label, &top_tip),
                                Segment::text(&bottom_label, &bottom_tip),
                            ],
                            SegmentedStyle {
                                group_name: Some(&group),
                                ..Default::default()
                            },
                        );
                    });
                    if side != usize::from(bottom) {
                        self.run("footprint.flip", json!({"id": id}));
                    }
                    ui.label(
                        fonts::caption(t!("board.inspector.dock_to_board_edge")).color(t.muted),
                    )
                    .on_hover_text(t!("board.inspector.for_an_edge_connector_the"));
                    ui.horizontal_wrapped(|ui| {
                        for edge in ["left", "right", "top", "bottom"] {
                            if secondary_button(
                                ui,
                                None,
                                &t!("board.inspector.dock_edge", edge = edge),
                                &t!("board.inspector.dock_edge.tip", edge = edge),
                                Size::Small,
                                true,
                            )
                            .clicked()
                            {
                                self.run("footprint.dock_edge", json!({"id": id, "edge": edge}));
                            }
                        }
                    });
                }
            },
        );
        crate::mcu_pin_table::mcu_pin_functions_section(self, ui, c);
        section(ui, "pins", &t!("props.pins"), &t!("props.pins.tip"), |ui| {
            for pin in &c.pins {
                let net = pin.net.map(|n| self.project.net_name(n).to_owned());
                let name = if pin.name.is_empty() {
                    String::new()
                } else {
                    pin.name.clone()
                };
                form_row(ui, ROW, &pin.number, None, None, |ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        match &net {
                            Some(net) => {
                                chip(ui, net, &t!("props.pin_net.tip"));
                            }
                            None => {
                                ui.label(fonts::caption(t!("props.pin_unassigned")).color(t.muted));
                            }
                        }
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            value_text(ui, &name);
                        });
                    });
                });
            }
        });
        if on_board {
            self.pads_section(ui, id);
        }
        // The sourcing link comes first, then the free-form Datasheet field.
        let sheet = Self::datasheet_url(Some(&c.bom_value(&t!("board.inspector.datasheet"))));
        if let Some(part_id) = c.part {
            self.part_record_aside(ui, part_id, true, sheet.clone());
        }
        if !bare || on_board {
            section(
                ui,
                "manufacturing",
                &t!("props.manufacturing"),
                &t!("props.manufacturing.tip"),
                |ui| {
                    if let Some(f) = &footprint {
                        let mut locked = f.locked == Some(true);
                        let was = locked;
                        toggle_row(
                            ui,
                            ROW,
                            &t!("board.inspector.lock_in_place"),
                            &t!("board.inspector.freeze_this_part_so_no"),
                            &mut locked,
                        );
                        if locked != was {
                            self.run("footprint.set_locked", json!({"id": id, "locked": locked}));
                        }
                    }
                    if bare {
                        return;
                    }
                    {
                        let mut in_bom = c.include_in_bom;
                        let was_in_bom = in_bom;
                        toggle_row(
                            ui,
                            ROW,
                            &t!("props.manufacturing.include_in_bom"),
                            &t!("props.manufacturing.include_in_bom.tip"),
                            &mut in_bom,
                        );
                        if in_bom != was_in_bom {
                            self.run(
                                "component.set_in_bom",
                                json!({"id": c.id, "in_bom": in_bom}),
                            );
                        }
                    }
                    {
                        let mut in_placement = c.include_in_placement;
                        let was_in_placement = in_placement;
                        toggle_row(
                            ui,
                            ROW,
                            &t!("props.manufacturing.include_in_placement"),
                            &t!("props.manufacturing.include_in_placement.tip"),
                            &mut in_placement,
                        );
                        if in_placement != was_in_placement {
                            self.run(
                                "component.set_in_placement",
                                json!({"id": c.id, "in_placement": in_placement}),
                            );
                        }
                    }
                    // A linked part record shows its own datasheet action above.
                    if c.part.is_none() {
                        form_row(ui, ROW, &t!("props.datasheet"), None, None, |ui| {
                            if ghost_button(
                                ui,
                                None,
                                &t!("board.inspector.view_datasheet"),
                                &if sheet.is_some() {
                                    t!("board.inspector.open_this_part_s_datasheet")
                                } else {
                                    t!("board.inspector.this_part_has_no_web")
                                },
                                Size::Small,
                                sheet.is_some(),
                            )
                            .clicked()
                                && let Some(url) = sheet.clone()
                            {
                                self.open_datasheet(ui.ctx(), url);
                            }
                        });
                    }
                },
            );
        }
        if !bare {
            if self
                .project
                .board
                .footprints
                .iter()
                .any(|f| f.component == c.id)
            {
                self.placement_machine_section(ui, c.id);
            }
            self.regulator_section(ui, c.id, c);
            self.sourcing_section(ui, c);
        }
        egui::Frame::NONE
            .inner_margin(egui::Margin::ZERO)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if secondary_button(
                        ui,
                        None,
                        &t!("board.inspector.rotate_90_r"),
                        &command_tip("component.rotate"),
                        Size::Normal,
                        true,
                    )
                    .clicked()
                    {
                        self.rotate();
                    }
                    if secondary_button(
                        ui,
                        None,
                        &t!("board.inspector.duplicate"),
                        &t!("board.inspector.duplicate.tip"),
                        Size::Normal,
                        true,
                    )
                    .clicked()
                    {
                        self.duplicate_selection();
                    }
                    if !bare
                        && secondary_button(
                            ui,
                            None,
                            &t!("board.inspector.assign_footprint_in_libraries"),
                            &t!("board.inspector.assign_footprint_in_libraries.tip"),
                            Size::Normal,
                            true,
                        )
                        .clicked()
                    {
                        self.open_library_browse();
                        self.library.kind = true;
                        self.library.pending = None;
                        self.library.path.clear();
                        self.library.results = None;
                        self.library.preview = None;
                        self.library.query.clear();
                    }
                    if secondary_button(
                        ui,
                        None,
                        &t!("board.inspector.delete"),
                        &t!("board.inspector.delete.tip"),
                        Size::Normal,
                        true,
                    )
                    .clicked()
                    {
                        self.delete_selection();
                    }
                });
            });
    }

    /// Any other selected object (track, via, zone, text, label): a GENERAL section with
    /// its detail rows, then the object's own controls drawn by the caller.
    pub(crate) fn object_general(&mut self, ui: &mut egui::Ui, id: Id) {
        let label = self.project.board.texts.iter().any(|t| t.id == id);
        // A board label has its own editors in place of the read-only rows.
        let rows = if label {
            Vec::new()
        } else {
            object_detail_rows(&self.project, id)
        };
        let title = t!("board.inspector.selected_object");
        let caption = t!("board.inspector.stable_id_id", id = id);
        self.properties_header(ui, &title, &caption);
        if label {
            self.board_text_controls(ui, id);
            return;
        }
        section(
            ui,
            "general",
            &t!("props.general"),
            &t!("props.general.tip"),
            |ui| {
                for (name, value) in &rows {
                    form_row(ui, ROW, name, None, None, |ui| value_text(ui, value));
                }
            },
        );
        self.label_controls(ui, id);
        self.port_controls(ui, id);
    }

    /// The board root: size, clearance and a stackup summary, then the stackup editor.
    pub(crate) fn board_root_properties(&mut self, ui: &mut egui::Ui) {
        let t = theme::tokens(ui.ctx());
        self.properties_header(
            ui,
            &t!("tree.board_settings"),
            &t!("tree.board_settings.help"),
        );
        let clearance = self.project.board.clearance;
        let copper = self
            .project
            .board
            .layer_records
            .iter()
            .filter(|r| r.kind == "copper")
            .count()
            .max(2);
        let thickness: f64 = self
            .project
            .board
            .layer_records
            .iter()
            .map(|r| r.thickness)
            .sum();
        self.shape_summary_section(ui, None);
        section(
            ui,
            "board-size",
            &t!("props.board"),
            &t!("props.board.tip"),
            |ui| {
                let spec = NumberSpec {
                    min: 1.0,
                    max: 2000.0,
                    step: 0.5,
                    width: 110.0,
                    ..NumberSpec::default()
                };
                let mut nc = clearance;
                let cc = form_row(
                    ui,
                    ROW,
                    &t!("props.clearance"),
                    Some(&t!("props.clearance.hint")),
                    None,
                    |ui| {
                        number_field(
                            ui,
                            "board-clearance",
                            &mut nc,
                            &spec,
                            "Board clearance",
                            &t!("props.clearance.hint"),
                        )
                        .changed()
                    },
                );
                if cc {
                    self.run("board.clearance.set", json!({"clearance": nc}));
                }
            },
        );
        self.board_shape_section(ui);
        section(
            ui,
            "board-stackup",
            &t!("props.stackup"),
            &t!("props.stackup.tip"),
            |ui| {
                form_row(ui, ROW, &t!("props.copper_layers"), None, None, |ui| {
                    value_text(ui, &copper.to_string());
                });
                form_row(ui, ROW, &t!("props.thickness"), None, None, |ui| {
                    value_text(ui, &format!("{thickness:.2} mm"));
                });
                ui.add_space(theme::SPACE[1]);
                self.stackup_section(ui);
            },
        );
        egui::Frame::NONE
            .inner_margin(egui::Margin::ZERO)
            .show(ui, |ui| {
                ui.label(fonts::caption(t!("props.board_more")).color(t.muted));
                self.holes_section(ui);
                self.datums_section(ui);
                self.fiducials_section(ui);
                self.via_spans_section(ui);
            });
    }

    /// Suggest and apply the best anchor-and-satellite placement for the chosen part.
    ///
    /// # Rules
    /// - Runs `layout.rules_for` and `layout.place_suggest` read-only, then one
    ///   `layout.place_apply` as a single undo step.
    /// - Refusals from the engine are shown in the status line and change nothing.
    ///
    /// # Dependencies
    /// - crates/engine/src/layout.rs for `layout.rules_for`
    /// - crates/engine/src/layout.rs for `layout.place_suggest`
    /// - crates/engine/src/layout.rs for `layout.place_apply`
    fn place_satellite_by_rule(&mut self, component: u64) {
        let revision = self.revision;
        let (rule, reference, position) = {
            let Ok(session) = self.session.lock() else {
                self.message = t!("dialogs.run.session_unavailable");
                return;
            };
            let rules = match session.query(
                "layout.rules_for",
                json!({"component": component}),
                Some(revision),
            ) {
                Ok(v) => v,
                Err(e) => {
                    self.message = e.to_string();
                    return;
                }
            };
            let rule = rules
                .pointer("/result/rule")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let mut suggest = json!({"satellite": component, "rule": rule});
            if let Some(anchor) = rules.pointer("/result/anchor").and_then(Value::as_u64) {
                suggest["anchor"] = json!(anchor);
            }
            let suggestion = match session.query("layout.place_suggest", suggest, Some(revision)) {
                Ok(v) => v,
                Err(e) => {
                    self.message = e.to_string();
                    return;
                }
            };
            let Some(best) = suggestion
                .pointer("/result/candidates")
                .and_then(Value::as_array)
                .and_then(|c| c.first())
            else {
                self.message = t!("board.inspector.place_by_rule.none");
                return;
            };
            let reference = rules
                .pointer("/result/reference")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let position = best["position"].clone();
            (rule, reference, position)
        };
        let before = self.revision;
        self.run(
            "layout.place_apply",
            json!({"component": component, "position": position}),
        );
        if self.revision != before {
            self.message = t!(
                "board.inspector.place_by_rule.done",
                reference = reference,
                rule = rule
            );
        }
    }

    /// Net properties shown when a net is selected in the Layers tree.
    pub(crate) fn net_properties(&mut self, ui: &mut egui::Ui, id: Id) {
        let Some(net) = self.project.nets.iter().find(|n| n.id == id).cloned() else {
            return;
        };
        let caption = t!("board.inspector.stable_id_id", id = id);
        self.properties_header(ui, &net.name, &caption);
        let block_reason = self.project.net_private_block_reason(id);
        let allows_private = block_reason.is_none();
        let mut private = net.private;
        section(
            ui,
            "net-general",
            &t!("props.general"),
            &t!("props.general.tip"),
            |ui| {
                if allows_private {
                    toggle_row(
                        ui,
                        ROW,
                        &t!("props.net.private"),
                        &t!("props.net.private.tip"),
                        &mut private,
                    );
                } else {
                    let blocked_tip = match block_reason {
                        Some(pcbcraft_doc::NetPrivateBlock::PowerName) => {
                            t!("props.net.private_blocked_name.tip")
                        }
                        _ => t!("props.net.private_blocked.tip"),
                    };
                    form_row(ui, ROW, &t!("props.net.private"), None, None, |ui| {
                        ui.add_enabled(false, egui::Checkbox::new(&mut private, ""))
                            .named(&t!("props.net.private"))
                            .on_disabled_hover_text(blocked_tip);
                    });
                }
            },
        );
        if allows_private && private != net.private {
            if private {
                let pages = self.project.net_all_pages(id);
                if pages.len() > 1 {
                    self.net_split_prompt = Some(NetSplitPrompt {
                        net: id,
                        name: net.name,
                        pages,
                    });
                } else {
                    self.run("net.set_private", json!({"id": id, "private": true}));
                }
            } else {
                let has_public = self
                    .project
                    .nets
                    .iter()
                    .any(|n| n.id != id && !n.private && n.name == net.name);
                if has_public {
                    self.net_join_prompt = Some(NetJoinPrompt {
                        net: id,
                        name: net.name,
                    });
                } else {
                    self.run("net.set_private", json!({"id": id, "private": false}));
                }
            }
        }
    }

    /// Dialogs for splitting a multi-page net when setting it private, or
    /// confirming join when setting a private net public again.
    pub(crate) fn net_privacy_prompts(&mut self, ctx: &egui::Context) {
        if let Some(prompt) = self.net_split_prompt.clone() {
            let mut close = false;
            let mut chosen_page = None;
            egui::Window::new(t!("props.net.split_title"))
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label(t!("props.net.split_body", name = prompt.name.clone()));
                    ui.add_space(theme::SPACE[2]);
                    for &page in &prompt.pages {
                        let page_label = self
                            .project
                            .page_name(page)
                            .map(str::to_owned)
                            .unwrap_or_else(|| {
                                if page == 0 {
                                    t!("schematic.pages.root")
                                } else {
                                    format!("Page {page}")
                                }
                            });
                        if secondary_button(
                            ui,
                            None,
                            &t!("props.net.split_keep", page = page_label),
                            &t!("props.net.split_keep.tip", page = page_label),
                            Size::Normal,
                            true,
                        )
                        .clicked()
                        {
                            chosen_page = Some(page);
                            close = true;
                        }
                    }
                    ui.add_space(theme::SPACE[2]);
                    if ghost_button(
                        ui,
                        None,
                        &t!("props.net.cancel"),
                        &t!("props.net.cancel.tip"),
                        Size::Normal,
                        true,
                    )
                    .clicked()
                    {
                        close = true;
                    }
                });
            if let Some(keep_page) = chosen_page {
                self.run(
                    "net.set_private",
                    json!({"id": prompt.net, "private": true, "keep_page": keep_page}),
                );
            }
            if close {
                self.net_split_prompt = None;
            }
        }
        if let Some(prompt) = self.net_join_prompt.clone() {
            let mut close = false;
            let mut confirm = false;
            egui::Window::new(t!("props.net.join_title"))
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label(t!("props.net.join_body", name = prompt.name.clone()));
                    ui.add_space(theme::SPACE[2]);
                    ui.horizontal(|ui| {
                        if secondary_button(
                            ui,
                            None,
                            &t!("props.net.join_confirm", name = prompt.name.clone()),
                            &t!("props.net.join_confirm.tip", name = prompt.name.clone()),
                            Size::Normal,
                            true,
                        )
                        .clicked()
                        {
                            confirm = true;
                            close = true;
                        }
                        if ghost_button(
                            ui,
                            None,
                            &t!("props.net.cancel"),
                            &t!("props.net.cancel.tip"),
                            Size::Normal,
                            true,
                        )
                        .clicked()
                        {
                            close = true;
                        }
                    });
                });
            if confirm {
                self.run(
                    "net.set_private",
                    json!({"id": prompt.net, "private": false, "join": true}),
                );
                if let Some(kept) = self
                    .project
                    .nets
                    .iter()
                    .find(|n| !n.private && n.name == prompt.name)
                    .map(|n| n.id)
                {
                    if self.highlight_net == Some(prompt.net) {
                        self.highlight_net = Some(kept);
                    }
                    if self
                        .tree
                        .selected_key
                        .as_deref()
                        .is_some_and(|k| k.ends_with(&format!("/net:{}", prompt.net)))
                    {
                        self.tree.selected_key = Some(format!("nets/net:{kept}"));
                    }
                }
            }
            if close {
                self.net_join_prompt = None;
            }
        }
    }
}

#[cfg(test)]
mod kind_name_tests {
    use super::kind_name;
    use pcbcraft_text::Catalog;

    #[test]
    fn every_part_kind_has_a_readable_name() {
        let en = Catalog::english();
        for kind in pcbcraft_doc::COMPONENT_KIND_SLUGS {
            let name = kind_name(kind);
            assert!(
                !name.contains('_') && !name.contains("kind."),
                "{kind}: {name}"
            );
            assert!(
                name.chars().next().is_some_and(char::is_uppercase),
                "{kind}: {name}"
            );
            let key = format!("kind.{kind}");
            assert_eq!(name, en.get(&key), "{kind}");
        }
        assert_eq!(kind_name("ic_mcu"), kind_name("mcu"), "ic_mcu");
        assert_eq!(kind_name("esd"), kind_name("tvs"), "esd");
    }
}
