//! The "Generate footprint" form of the library editor: pick a package
//! family, type the datasheet numbers, see the pads, and load the result
//! into the footprint editor like any hand-made footprint.
//!
//! # Rules
//! - Families match `pcbcraft_library::generate_footprint` ids, including TSSOP, DFN, LGA, SOD and TO.
//! - Optional terminal width maps to land pattern `lead_width`; zero keeps each family's default.
//!
//! # Dependencies
//! - crates/library/src/footprint_generate.rs [`generate_footprint`]
//! - crates/ui-egui/src/authoring.rs (library editor draft)
use super::*;
use crate::a11y::Named;
use pcbcraft_library::{
    FootprintDefinition, FootprintDrawingSource, LandPatternDensity, LandPatternParams,
};
use pcbcraft_text::lookup;

pub(super) const FAMILIES: [(&str, &str); 18] = [
    (
        "chip_2terminal",
        "library.footprint_wizard.family.chip_2terminal",
    ),
    ("sod", "library.footprint_wizard.family.sod"),
    ("sot", "library.footprint_wizard.family.sot"),
    ("soic", "library.footprint_wizard.family.soic"),
    ("tssop", "library.footprint_wizard.family.tssop"),
    ("ssop", "library.footprint_wizard.family.ssop"),
    ("msop", "library.footprint_wizard.family.msop"),
    ("qfp", "library.footprint_wizard.family.qfp"),
    ("qfn", "library.footprint_wizard.family.qfn"),
    ("dfn", "library.footprint_wizard.family.dfn"),
    ("bga", "library.footprint_wizard.family.bga"),
    ("lga", "library.footprint_wizard.family.lga"),
    ("dip", "library.footprint_wizard.family.dip"),
    ("to_single", "library.footprint_wizard.family.to_single"),
    (
        "header_single",
        "library.footprint_wizard.family.header_single",
    ),
    (
        "header_double",
        "library.footprint_wizard.family.header_double",
    ),
    ("radial", "library.footprint_wizard.family.radial"),
    ("axial", "library.footprint_wizard.family.axial"),
];

/// What the person has typed so far.
pub(super) struct Wizard {
    pub open: bool,
    pub family: &'static str,
    pub density: char,
    pub name: String,
    pub pitch: f64,
    pub pin_count: u32,
    pub body_length: f64,
    pub body_width: f64,
    pub row_spacing: f64,
    pub lead_width: f64,
    pub lead_diameter: f64,
    pub grid_rows: u32,
    pub grid_cols: u32,
    pub thermal_size: f64,
    pub source: Option<FootprintDrawingSource>,
}

impl Default for Wizard {
    fn default() -> Self {
        Self {
            open: false,
            family: "qfn",
            density: 'B',
            name: "QFN_generated".into(),
            pitch: 0.5,
            pin_count: 32,
            body_length: 5.0,
            body_width: 5.0,
            row_spacing: 0.0,
            lead_width: 0.0,
            lead_diameter: 0.0,
            grid_rows: 8,
            grid_cols: 8,
            thermal_size: 0.0,
            source: None,
        }
    }
}

impl Wizard {
    /// Build the footprint these numbers describe, or say in plain words
    /// what is wrong with them.
    pub fn build(&self) -> Result<FootprintDefinition, String> {
        let density = LandPatternDensity::parse(&self.density.to_string())
            .ok_or_else(|| t!("library.footprint_wizard.err_pick_density"))?;
        if !self.pitch.is_finite() || !(0.1..=25.4).contains(&self.pitch) {
            return Err(t!("library.footprint_wizard.err_pitch_range"));
        }
        let params = LandPatternParams {
            name: self.name.trim().to_string(),
            pitch: self.pitch,
            pin_count: self.pin_count,
            body_length: self.body_length,
            body_width: self.body_width,
            row_spacing: self.row_spacing,
            lead_width: self.lead_width,
            lead_diameter: self.lead_diameter,
            grid_rows: self.grid_rows,
            grid_cols: self.grid_cols,
            thermal_size: self.thermal_size,
            ..Default::default()
        };
        pcbcraft_library::generate_footprint(self.family, density, &params)
    }
}

/// Drag speed for wizard length fields: 0.05 mm per step, in project units.
fn wizard_length_drag_speed(project_unit: &str) -> f64 {
    pcbcraft_text::length_mm_to_project(0.05, project_unit)
}

fn field(ui: &mut egui::Ui, label_key: &str, tip_key: &str, value: &mut f64, project_unit: &str) {
    let label = lookup(label_key, &[]);
    let tip = lookup(tip_key, &[]);
    let speed = wizard_length_drag_speed(project_unit);
    ui.horizontal(|ui| {
        ui.label(&label);
        crate::number_entry::length_mm_drag(ui, value, project_unit, 3, |d| d.speed(speed))
            .named(&label)
            .on_hover_text(tip);
    });
}

fn count(ui: &mut egui::Ui, label_key: &str, tip_key: &str, value: &mut u32, max: u32) {
    let label = lookup(label_key, &[]);
    let tip = lookup(tip_key, &[]);
    ui.horizontal(|ui| {
        ui.label(&label);
        ui.add(egui::DragValue::new(value).range(1..=max))
            .named(&label)
            .on_hover_text(tip);
    });
}

impl App {
    /// The form, drawn inside the library editor tab while it is open.
    pub(super) fn footprint_wizard(&mut self, ui: &mut egui::Ui) {
        if !self.library.editor.wizard.open {
            return;
        }
        let mut use_it = false;
        let mut close = false;
        let unit = self.project.unit.clone();
        let built = self.library.editor.wizard.build();
        egui::Frame::group(ui.style())
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                let w = &mut self.library.editor.wizard;
                ui.label(crate::fonts::title(t!("library.footprint_wizard.title")));
                ui.label(t!("library.footprint_wizard.intro"));
                ui.horizontal(|ui| {
                    ui.label(t!("library.footprint_wizard.package"));
                    let family_tip = t!("library.footprint_wizard.package.tip");
                    egui::ComboBox::from_id_salt("wizard-family")
                        .selected_text(
                            FAMILIES
                                .iter()
                                .find(|f| f.0 == w.family)
                                .map(|f| lookup(f.1, &[]))
                                .unwrap_or_else(|| t!("library.footprint_wizard.package")),
                        )
                        .show_ui(ui, |ui| {
                            for (id, label_key) in FAMILIES {
                                ui.selectable_value(&mut w.family, id, lookup(label_key, &[]))
                                    .on_hover_text(family_tip.as_str());
                            }
                        })
                        .response
                        .named(&t!("a11y.package_family"))
                        .on_hover_text(family_tip);
                });
                ui.horizontal(|ui| {
                    ui.label(t!("library.footprint_wizard.density"));
                    for (d, label_key, tip_key) in [
                        (
                            'A',
                            "library.footprint_wizard.density.most",
                            "library.footprint_wizard.density.most.tip",
                        ),
                        (
                            'B',
                            "library.footprint_wizard.density.nominal",
                            "library.footprint_wizard.density.nominal.tip",
                        ),
                        (
                            'C',
                            "library.footprint_wizard.density.least",
                            "library.footprint_wizard.density.least.tip",
                        ),
                    ] {
                        ui.selectable_value(&mut w.density, d, lookup(label_key, &[]))
                            .on_hover_text(lookup(tip_key, &[]));
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(t!("library.footprint_wizard.name"));
                    ui.add(crate::targets::text_field(&mut w.name))
                        .named(&t!("a11y.footprint_name"))
                        .on_hover_text(t!("library.footprint_wizard.name.tip"));
                });
                if !matches!(w.family, "chip_2terminal" | "sod") {
                    field(
                        ui,
                        "library.footprint_wizard.pitch",
                        "library.footprint_wizard.pitch.tip",
                        &mut w.pitch,
                        &unit,
                    );
                }
                if matches!(w.family, "bga" | "lga") {
                    let (rows_key, rows_tip, cols_key, cols_tip) = if w.family == "bga" {
                        (
                            "library.footprint_wizard.grid_rows_bga",
                            "library.footprint_wizard.grid_rows_bga.tip",
                            "library.footprint_wizard.grid_cols_bga",
                            "library.footprint_wizard.grid_cols_bga.tip",
                        )
                    } else {
                        (
                            "library.footprint_wizard.grid_rows_lga",
                            "library.footprint_wizard.grid_rows_lga.tip",
                            "library.footprint_wizard.grid_cols_lga",
                            "library.footprint_wizard.grid_cols_lga.tip",
                        )
                    };
                    count(ui, rows_key, rows_tip, &mut w.grid_rows, 40);
                    count(ui, cols_key, cols_tip, &mut w.grid_cols, 40);
                    if w.family == "bga" {
                        field(
                            ui,
                            "library.footprint_wizard.ball_size",
                            "library.footprint_wizard.ball_size.tip",
                            &mut w.lead_diameter,
                            &unit,
                        );
                    }
                } else if !matches!(w.family, "chip_2terminal" | "radial" | "axial" | "sod") {
                    let (pin_key, pin_tip, pin_max) = if w.family == "to_single" {
                        (
                            "library.footprint_wizard.pins_row",
                            "library.footprint_wizard.pins_row.tip",
                            7,
                        )
                    } else {
                        (
                            "library.footprint_wizard.pins",
                            "library.footprint_wizard.pins.tip",
                            256,
                        )
                    };
                    count(ui, pin_key, pin_tip, &mut w.pin_count, pin_max);
                }
                if w.family != "header_single" {
                    field(
                        ui,
                        "library.footprint_wizard.body_length",
                        "library.footprint_wizard.body_length.tip",
                        &mut w.body_length,
                        &unit,
                    );
                    field(
                        ui,
                        "library.footprint_wizard.body_width",
                        "library.footprint_wizard.body_width.tip",
                        &mut w.body_width,
                        &unit,
                    );
                }
                if matches!(w.family, "dip" | "header_double") {
                    field(
                        ui,
                        "library.footprint_wizard.row_spacing",
                        "library.footprint_wizard.row_spacing.tip",
                        &mut w.row_spacing,
                        &unit,
                    );
                }
                if matches!(w.family, "soic" | "sot" | "tssop" | "ssop" | "msop" | "qfp") {
                    field(
                        ui,
                        "library.footprint_wizard.lead_span",
                        "library.footprint_wizard.lead_span.tip",
                        &mut w.row_spacing,
                        &unit,
                    );
                }
                if matches!(
                    w.family,
                    "dip" | "header_single" | "header_double" | "radial" | "axial" | "to_single"
                ) {
                    field(
                        ui,
                        "library.footprint_wizard.lead_size",
                        "library.footprint_wizard.lead_size.tip",
                        &mut w.lead_diameter,
                        &unit,
                    );
                }
                if matches!(
                    w.family,
                    "soic"
                        | "sot"
                        | "tssop"
                        | "ssop"
                        | "msop"
                        | "qfp"
                        | "qfn"
                        | "dfn"
                        | "lga"
                        | "sod"
                ) {
                    field(
                        ui,
                        "library.footprint_wizard.terminal_width",
                        "library.footprint_wizard.terminal_width.tip",
                        &mut w.lead_width,
                        &unit,
                    );
                }
                if w.family == "qfn" {
                    field(
                        ui,
                        "library.footprint_wizard.thermal_pad",
                        "library.footprint_wizard.thermal_pad.tip",
                        &mut w.thermal_size,
                        &unit,
                    );
                }
                match &built {
                    Ok(def) => {
                        let thermal = def.pads.iter().any(|p| p.number == "EP");
                        ui.label(if thermal {
                            t!(
                                "library.footprint_wizard.pad_summary_thermal",
                                count = def.pads.len()
                            )
                        } else {
                            t!(
                                "library.footprint_wizard.pad_summary",
                                count = def.pads.len()
                            )
                        });
                    }
                    Err(e) => {
                        ui.colored_label(Color32::LIGHT_RED, e);
                    }
                }
                if let Ok(def) = &built {
                    self.library_preview(ui, None, Some(def));
                }
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            built.is_ok(),
                            egui::Button::new(t!("library.footprint_wizard.create")),
                        )
                        .on_hover_text(t!("library.footprint_wizard.create.tip"))
                        .clicked()
                    {
                        use_it = true;
                    }
                    if ui
                        .button(t!("library.footprint_wizard.cancel"))
                        .on_hover_text(t!("library.footprint_wizard.cancel.tip"))
                        .clicked()
                    {
                        close = true;
                    }
                });
            });
        if use_it && let Ok(mut def) = built {
            def.source = self.library.editor.wizard.source.clone();
            self.library.editor.draft = Some(super::authoring::Draft::footprint(def));
            self.library.editor.notice = None;
            self.library.editor.wizard.open = false;
        }
        if close {
            self.library.editor.wizard.open = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn smd_pads_overlap(def: &FootprintDefinition) -> bool {
        if def.pads.len() < 2 {
            return false;
        }
        let a = &def.pads[0];
        let b = &def.pads[1];
        let gap = (b.position.x - a.position.x).abs() - a.size.x / 2.0 - b.size.x / 2.0;
        gap < 0.0
    }

    #[test]
    fn drag_speed_uses_length_mm_to_project() {
        let mm = wizard_length_drag_speed("mm");
        let mil = wizard_length_drag_speed("mil");
        assert!((mm - 0.05).abs() < 1e-12);
        assert!((mil - 0.05 / 0.0254).abs() < 1e-9);
        assert!((mil / mm - 1.0 / 0.0254).abs() < 1e-6);
    }

    #[test]
    fn same_drag_delta_stores_same_mm_in_mm_mil_and_inch_projects() {
        for unit in ["mm", "mil", "inch"] {
            let step = wizard_length_drag_speed(unit);
            let back_mm = pcbcraft_text::length_project_to_mm(step, unit);
            assert!(
                (back_mm - 0.05).abs() < 1e-12,
                "unit {unit}: one speed step should be 0.05 mm, got {back_mm}"
            );
        }
    }

    #[test]
    fn sod_from_wizard_defaults_keeps_the_two_pads_separate() -> Result<(), String> {
        let wizard = Wizard {
            family: "sod",
            density: 'B',
            name: "SOD_generated".into(),
            body_length: 3.2,
            body_width: 1.6,
            ..Wizard::default()
        };
        let def = wizard.build()?;
        if smd_pads_overlap(&def) {
            return Err("SOD footprint wizard pads overlap".into());
        }
        Ok(())
    }
}
