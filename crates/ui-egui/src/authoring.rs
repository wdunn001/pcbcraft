//! Symbol and footprint authoring: the canvas, property editing and the
//! footprint wizard. The engine receives the finished definition, never the
//! half-built draft.
//!
//! # Rules
//! - The editor builds a `Draft` and only writes it to the project on Save.
//! - Pad and pin counts are validated against the crate limits.
//!
//! # Dependencies
//! - crates/library/src/lib.rs
//! - crates/ui-egui/src/footprint_wizard.rs
//!
use super::*;
use crate::a11y::Named;
use crate::ui_kit::segmented::{Segment, SegmentedStyle, segmented_styled};
use egui::{Pos2, Sense};
use pcbcraft_geom::point_segment;
use pcbcraft_library::{
    ChamferCorners, Drill, FootprintBoxBody, FootprintDefinition, FootprintDrawingSource,
    FootprintDrawingView, FootprintPad, Graphic, MAX_PAD_POLYGON_VERTICES, PIN_GRAPHICAL_STYLES,
    PadChamfer, SymbolDefinition, SymbolPin, UnitGraphic,
};
use std::collections::BTreeSet;

/// Most pads the editor lists one by one; a 40 by 40 BGA fits.
/// Placing a footprint still stops at 64 pads until the placement limit is lifted.
const PAD_LIST_LIMIT: usize = 1600;

/// Plain sentence for one electrical pin type.
fn pin_type_tip(kind: &str) -> String {
    match kind {
        "passive" => t!("library.library_editor.pin_type.passive.tip"),
        "input" => t!("library.library_editor.pin_type.input.tip"),
        "output" => t!("library.library_editor.pin_type.output.tip"),
        "bidirectional" => t!("library.library_editor.pin_type.bidirectional.tip"),
        "tri_state" => t!("library.library_editor.pin_type.tri_state.tip"),
        "power_in" => t!("library.library_editor.pin_type.power_in.tip"),
        "power_out" => t!("library.library_editor.pin_type.power_out.tip"),
        "open_collector" => t!("library.library_editor.pin_type.open_collector.tip"),
        "open_emitter" => t!("library.library_editor.pin_type.open_emitter.tip"),
        "no_connect" => t!("library.library_editor.pin_type.no_connect.tip"),
        _ => t!("library.library_editor.pin_graphical_style.tip"),
    }
}

/// Plain sentence for one graphical pin style.
fn pin_style_tip(style: &str) -> String {
    match style {
        "line" => t!("library.library_editor.pin_style.line.tip"),
        "inverted" => t!("library.library_editor.pin_style.inverted.tip"),
        "clock" => t!("library.library_editor.pin_style.clock.tip"),
        "inverted_clock" => t!("library.library_editor.pin_style.inverted_clock.tip"),
        "input_low" => t!("library.library_editor.pin_style.input_low.tip"),
        "clock_low" => t!("library.library_editor.pin_style.clock_low.tip"),
        "output_low" => t!("library.library_editor.pin_style.output_low.tip"),
        "edge_clock_high" => t!("library.library_editor.pin_style.edge_clock_high.tip"),
        "non_logic" => t!("library.library_editor.pin_style.non_logic.tip"),
        _ => t!("library.library_editor.pin_graphical_style.tip"),
    }
}

/// A half-built symbol or footprint, kept until the editor writes it.
#[derive(Clone)]
pub(super) enum Draft {
    Symbol(Box<SymbolDefinition>),
    Footprint(Box<FootprintDefinition>),
}

impl Draft {
    /// A symbol draft; both kinds are boxed so the draft stays small.
    pub(super) fn symbol(def: SymbolDefinition) -> Self {
        Self::Symbol(Box::new(def))
    }

    /// A footprint draft.
    pub(super) fn footprint(def: FootprintDefinition) -> Self {
        Self::Footprint(Box::new(def))
    }
}

/// The tool active in the library editor.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
/// Toolbar tool currently selected in the library editor.
///
/// Controls what happens when the user clicks or drags on the canvas:
/// placing pins, pads, or drawing graphics.
///
/// # Rules
/// - Select is the default tool.
/// - Pin and Pad tools auto-advance to Select after placement.
///
/// # Dependencies
/// - crates/text/strings/en.json (tool tooltip string keys)
pub(super) enum LibraryTool {
    #[default]
    Select,
    Pin,
    Pad,
    Line,
    Rectangle,
    Circle,
    Arc,
    Polyline,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LibraryPick {
    Pin(usize),
    Pad(usize),
    SymbolGraphic(usize),
    FootprintGraphic(usize),
    SymbolGraphicHandle(usize, usize),
    FootprintGraphicHandle(usize, usize),
}

impl LibraryPick {
    /// The shape a handle belongs to; every other pick is returned unchanged.
    fn whole_shape(self) -> Self {
        match self {
            Self::SymbolGraphicHandle(i, _) => Self::SymbolGraphic(i),
            Self::FootprintGraphicHandle(i, _) => Self::FootprintGraphic(i),
            other => other,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LibraryFormRow {
    Pin(usize),
    Pad(usize),
    SymbolGraphic(usize),
    FootprintGraphic(usize),
}

/// The symbol and footprint editor state, including the canvas camera.
pub(super) struct Editor {
    pub mode: u8,
    pub draft: Option<Draft>,
    pub notice: Option<String>,
    pub wizard: super::footprint_wizard::Wizard,
    pub tool: LibraryTool,
    pub camera: Camera,
    pub needs_fit: bool,
    pub canvas_rect: Option<Rect>,
    pick: Option<LibraryPick>,
    graphic_start: Option<Point>,
    poly_points: Vec<Point>,
    arc_points: Vec<Point>,
    drag_anchor: Option<(LibraryPick, Point)>,
    /// The draft as it was when the canvas drag began, put back by Escape.
    drag_origin: Option<Draft>,
    /// When set, the matching form row opens on the next editor frame.
    form_reveal: Option<LibraryFormRow>,
    /// Path for symbol export: one library file holding every chosen symbol.
    export_symbol_path: String,
    /// Folder that receives one footprint library file per chosen footprint.
    export_footprint_dir: String,
    /// Export waiting for a chooser answer; cleared on cancel.
    export_pending: Option<(String, Vec<String>)>,
    selected_symbols: BTreeSet<String>,
    selected_footprints: BTreeSet<String>,
}
impl Default for Editor {
    fn default() -> Self {
        Self {
            mode: 0,
            draft: None,
            export_symbol_path: String::new(),
            export_footprint_dir: String::new(),
            export_pending: None,
            selected_symbols: BTreeSet::new(),
            selected_footprints: BTreeSet::new(),
            notice: None,
            wizard: Default::default(),
            tool: LibraryTool::Select,
            camera: Camera {
                mirror: false,
                turns: 0,
                up: false,
                center: Point::default(),
                zoom: 18.0,
            },
            needs_fit: true,
            canvas_rect: None,
            pick: None,
            graphic_start: None,
            poly_points: Vec::new(),
            arc_points: Vec::new(),
            drag_anchor: None,
            drag_origin: None,
            form_reveal: None,
        }
    }
}
impl Editor {
    fn reset_draw(&mut self) {
        self.graphic_start = None;
        self.poly_points.clear();
        self.arc_points.clear();
    }
    fn symbol_layer(&self) -> &'static str {
        ""
    }
    fn footprint_layer(&self) -> &'static str {
        "F.SilkS"
    }
}
/// Create an editor for the tab named, loading the first library item if needed.
pub(super) fn initial_editor(tab: Option<&str>, project: &Project) -> Editor {
    match tab {
        Some("symbol-editor") => Editor {
            draft: Some(Draft::symbol(
                project
                    .library
                    .symbols
                    .first()
                    .cloned()
                    .unwrap_or_else(new_symbol),
            )),
            needs_fit: true,
            ..Default::default()
        },
        Some("footprint-editor") => Editor {
            draft: Some(Draft::footprint(
                project
                    .library
                    .footprints
                    .first()
                    .cloned()
                    .unwrap_or_else(new_footprint),
            )),
            needs_fit: true,
            ..Default::default()
        },
        _ => Editor::default(),
    }
}
fn rectangle(layer: &str) -> Graphic {
    Graphic::Rectangle {
        start: Point::new(-3.0, -2.0),
        end: Point::new(3.0, 2.0),
        width: 0.15,
        fill: "none".into(),
        layer: layer.into(),
    }
}
/// A blank symbol with one unnamed pin, ready for editing.
pub(super) fn new_symbol() -> SymbolDefinition {
    SymbolDefinition {
        name: "NewSymbol".into(),
        reference: "U".into(),
        value: "NewSymbol".into(),
        description: "Custom symbol".into(),
        keywords: String::new(),
        footprint: String::new(),
        set: String::new(),
        extends: None,
        raw_source: String::new(),
        unsupported: vec![],
        retained: vec![],
        pins: vec![
            new_pin("1", 1, Point::new(-5.0, 0.0), 0.0),
            new_pin("2", 1, Point::new(5.0, 0.0), 180.0),
        ],
        graphics: vec![UnitGraphic {
            unit: 0,
            body_style: 1,
            primitive: rectangle(""),
        }],
    }
}
fn new_pin(number: &str, unit: u32, position: Point, angle: f64) -> SymbolPin {
    SymbolPin {
        number: number.into(),
        name: String::new(),
        position,
        angle,
        length: 2.0,
        electrical_type: "passive".into(),
        unit,
        body_style: 1,
        graphical_style: "line".into(),
        visible: true,
    }
}
/// Create a new SMD pad at the given position.
///
/// Returns a 1x1mm rectangular SMD pad on the front copper layer with
/// paste and mask layers. The pad has no drill hole.
///
/// # Rules
/// - Default size is 1x1mm.
/// - Default layers are F.Cu, F.Paste, F.Mask.
/// - No drill is created.
///
/// # Dependencies
/// - crates/library/src/lib.rs (FootprintPad)
pub(crate) fn new_pad(number: &str, x: f64) -> FootprintPad {
    FootprintPad {
        number: number.into(),
        pad_type: "thru_hole".into(),
        shape: "circle".into(),
        position: Point::new(x, 0.0),
        rotation: 0.0,
        size: Point::new(1.8, 1.8),
        layers: vec!["*.Cu".into(), "*.Mask".into()],
        drill: Some(Drill {
            size: Point::new(0.8, 0.8),
            offset: Point::default(),
        }),
        roundrect_ratio: None,
        chamfer: None,
        polygon: vec![],
        raw_source: String::new(),
    }
}
/// A blank footprint with one pad, ready for editing.
pub(super) fn new_footprint() -> FootprintDefinition {
    FootprintDefinition {
        name: "NewFootprint".into(),
        description: "Custom through-hole package".into(),
        keywords: String::new(),
        pads: vec![new_pad("1", -2.5), new_pad("2", 2.5)],
        graphics: vec![rectangle("F.SilkS")],
        model: None,
        rules: None,
        box_body: None,
        source: None,
        raw_source: String::new(),
        unsupported: vec![],
        retained: vec![],
    }
}
/// Plain label for a pad shape in the shape list.
///
/// # Rules
/// - Words come from the text catalog; unknown shapes show as stored.
///
/// # Dependencies
/// - `crates/text/strings/en.json` keys `library.library_editor.shape_*`.
///
/// # Do not
/// - Change the stored shape names; the library and the writers match them.
fn pad_shape_label(shape: &str) -> String {
    match shape {
        "circle" => t!("library.library_editor.shape_circle"),
        "rect" => t!("library.library_editor.shape_rect"),
        "oval" => t!("library.library_editor.shape_oval"),
        "roundrect" => t!("library.library_editor.shape_roundrect"),
        "chamfered" => t!("library.library_editor.shape_chamfered"),
        "custom" => t!("library.library_editor.shape_custom"),
        other => other.to_string(),
    }
}

/// Stored pad type id to catalog label for lists and combos.
///
/// Why: internal ids such as `thru_hole` read as debug output to a screen reader.
///
/// # Rules
/// - Words come from the text catalog; unknown types show as stored.
///
/// # Dependencies
/// - `crates/text/strings/en.json` for `library.library_editor.front_smd`
/// - `crates/text/strings/en.json` for `library.library_editor.plated_through_hole`
/// - `crates/text/strings/en.json` for `library.library_editor.unplated_hole`
///
/// # Do not
/// - Change the stored type names; the library and the writers match them.
fn pad_type_label(pad_type: &str) -> String {
    match pad_type {
        "smd" => t!("library.library_editor.front_smd"),
        "thru_hole" => t!("library.library_editor.plated_through_hole"),
        "unplated" => t!("library.library_editor.unplated_hole"),
        _ => pad_type.to_string(),
    }
}
/// Shape list for one pad, with extra controls per shape.
///
/// Chamfered adds a quarter cut on the top left (pin 1). Custom starts from
/// the pad rectangle. Another shape clears data only the old shape used.
///
/// # Rules
/// - Every control has a tooltip and a screen reader name.
/// - Outline problems show in red from `pcbcraft_library::custom_polygon_error`.
///
/// # Dependencies
/// - `crates/library/src/lib.rs` (`PadChamfer`, `ChamferCorners`, `MAX_PAD_POLYGON_VERTICES`, `custom_polygon_error`).
/// - `crates/ui-egui/src/a11y.rs` for `name_control`.
///
/// # Do not
/// - Save from here; the footprint editor's save button validates.
fn pad_shape_controls(ui: &mut egui::Ui, pad: &mut FootprintPad) {
    let before = pad.shape.clone();
    crate::a11y::name_combo(
        &egui::ComboBox::from_id_salt("pad-shape")
            .selected_text(pad_shape_label(&pad.shape))
            .show_ui(ui, |ui| {
                for shape in ["circle", "rect", "oval", "roundrect", "chamfered", "custom"] {
                    let tip = match shape {
                        "chamfered" => t!("library.library_editor.shape_chamfered.tip"),
                        "custom" => t!("library.library_editor.shape_custom.tip"),
                        _ => t!("library.library_editor.copper_outline_of_the_pad.tip"),
                    };
                    ui.selectable_value(&mut pad.shape, shape.into(), pad_shape_label(shape))
                        .on_hover_text(tip);
                }
            })
            .response,
        &t!("library.library_editor.pad_shape"),
    );
    if before != pad.shape {
        if pad.shape == "chamfered" && pad.chamfer.is_none() {
            pad.chamfer = Some(PadChamfer {
                ratio: 0.25,
                corners: ChamferCorners {
                    top_left: true,
                    ..ChamferCorners::default()
                },
            });
        }
        if pad.shape == "custom" && pad.polygon.is_empty() {
            let (hx, hy) = (pad.size.x / 2.0, pad.size.y / 2.0);
            pad.polygon = vec![
                Point::new(-hx, -hy),
                Point::new(hx, -hy),
                Point::new(hx, hy),
                Point::new(-hx, hy),
            ];
        }
    }
    if pad.shape == "roundrect" {
        let response = ui
            .add(crate::number_entry::localized_active(
                egui::DragValue::new(pad.roundrect_ratio.get_or_insert(0.25))
                    .range(0.0..=0.5)
                    .speed(0.01)
                    .prefix(format!("{} ", t!("library.library_editor.corner_ratio"))),
                3,
            ))
            .on_hover_text(t!("library.library_editor.corner_ratio.tip"));
        crate::a11y::name_control(&response, &t!("library.library_editor.corner_ratio"), None);
    } else {
        pad.roundrect_ratio = None;
    }
    if pad.shape == "chamfered" {
        if let Some(chamfer) = &mut pad.chamfer {
            let response = ui
                .add(crate::number_entry::localized_active(
                    egui::DragValue::new(&mut chamfer.ratio)
                        .range(0.01..=0.5)
                        .speed(0.01)
                        .prefix(format!("{} ", t!("library.library_editor.cut_size"))),
                    3,
                ))
                .on_hover_text(t!("library.library_editor.cut_size.tip"));
            crate::a11y::name_control(&response, &t!("library.library_editor.cut_size"), None);
            let corners = &mut chamfer.corners;
            ui.horizontal(|ui| {
                ui.checkbox(
                    &mut corners.top_left,
                    t!("library.library_editor.corner_top_left"),
                )
                .on_hover_text(t!("library.library_editor.corner_top_left.tip"));
                ui.checkbox(
                    &mut corners.top_right,
                    t!("library.library_editor.corner_top_right"),
                )
                .on_hover_text(t!("library.library_editor.corner_top_right.tip"));
            });
            ui.horizontal(|ui| {
                ui.checkbox(
                    &mut corners.bottom_left,
                    t!("library.library_editor.corner_bottom_left"),
                )
                .on_hover_text(t!("library.library_editor.corner_bottom_left.tip"));
                ui.checkbox(
                    &mut corners.bottom_right,
                    t!("library.library_editor.corner_bottom_right"),
                )
                .on_hover_text(t!("library.library_editor.corner_bottom_right.tip"));
            });
            if !corners.any() {
                ui.label(t!("library.library_editor.pick_a_corner"));
            }
        }
    } else {
        pad.chamfer = None;
    }
    if pad.shape == "custom" {
        ui.label(t!("library.library_editor.outline_points"));
        let mut remove = None;
        let count = pad.polygon.len();
        for (i, vertex) in pad
            .polygon
            .iter_mut()
            .enumerate()
            .take(MAX_PAD_POLYGON_VERTICES)
        {
            ui.push_id(("vertex", i), |ui| {
                point(
                    ui,
                    &t!("library.library_editor.point_v0", v0 = i + 1),
                    vertex,
                );
                if count > 3
                    && ui
                        .button(t!("library.library_editor.delete_point"))
                        .on_hover_text(t!("library.library_editor.delete_point.tip"))
                        .clicked()
                {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = remove {
            pad.polygon.remove(i);
        }
        if pad.polygon.len() < MAX_PAD_POLYGON_VERTICES
            && ui
                .button(t!("library.library_editor.add_point"))
                .on_hover_text(t!("library.library_editor.add_point.tip"))
                .clicked()
        {
            let last = pad.polygon.last().copied().unwrap_or_default();
            pad.polygon.push(Point::new(last.x + 0.1, last.y + 0.1));
        }
        if let Some(reason) = pcbcraft_library::custom_polygon_error(pad.size, &pad.polygon) {
            ui.colored_label(Color32::LIGHT_RED, reason);
        }
    } else {
        pad.polygon.clear();
    }
}
fn point(ui: &mut egui::Ui, label: &str, p: &mut Point) {
    ui.horizontal(|ui| {
        ui.label(label);
        let size = label.to_lowercase().contains("size");
        let name = label.to_lowercase();
        let (across, up) = if size {
            (
                format!("How wide the {name} is, in millimetres."),
                format!("How tall the {name} is, in millimetres."),
            )
        } else {
            (
                format!(
                    "Sideways position of the {name} in millimetres, from the drawing's origin."
                ),
                format!(
                    "Up-and-down position of the {name} in millimetres, from the drawing's origin."
                ),
            )
        };
        ui.add(crate::number_entry::localized_active(
            egui::DragValue::new(&mut p.x).speed(0.1).prefix("X "),
            3,
        ))
        .named(&format!("{label} X"))
        .on_hover_text(across);
        ui.add(crate::number_entry::localized_active(
            egui::DragValue::new(&mut p.y).speed(0.1).prefix("Y "),
            3,
        ))
        .named(&format!("{label} Y"))
        .on_hover_text(up);
    });
}
fn text(ui: &mut egui::Ui, label: &str, value: &mut String) {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.add(crate::targets::text_field(value))
            .named(label)
            .on_hover_text(text_field_tip(label));
    });
}
/// What a text box in the symbol and package editors is for, keyed by its
/// label, so each box says what to type and what it changes.
fn text_field_tip(label: &str) -> String {
    if label == t!("library.library_editor.name") {
        t!("library.library_editor.name.tip")
    } else if label == t!("library.library_editor.reference_prefix") {
        t!("library.library_editor.reference_prefix.tip")
    } else if label == t!("library.library_editor.default_value") {
        t!("library.library_editor.default_value.tip")
    } else if label == t!("library.library_editor.description") {
        t!("library.library_editor.description.tip")
    } else if label == t!("library.library_editor.suggested_footprint") {
        t!("library.library_editor.suggested_footprint.tip")
    } else if label == t!("library.library_editor.number") {
        t!("library.library_editor.number.tip")
    } else if label == t!("library.graphic.layer") {
        t!("library.graphic.layer.tip")
    } else if label == t!("library.graphic.fill") {
        t!("library.graphic.fill.tip")
    } else if label == t!("library.graphic.text") {
        t!("library.graphic.text.tip")
    } else if label == t!("library.library_editor.source_document") {
        t!("library.library_editor.source_document.tip")
    } else {
        t!("library.library_editor.field_default.tip")
    }
}

/// Source document, page and drawing view for a footprint draft.
pub(crate) fn footprint_drawing_source_form(
    ui: &mut egui::Ui,
    source: &mut Option<FootprintDrawingSource>,
) {
    ui.label(crate::fonts::title(t!(
        "library.library_editor.drawing_source"
    )));
    let slot = source.get_or_insert_with(FootprintDrawingSource::default);
    text(
        ui,
        &t!("library.library_editor.source_document"),
        &mut slot.document,
    );
    let mut page = slot.page.unwrap_or(0) as i32;
    let page_label = t!("library.library_editor.source_page");
    ui.horizontal(|ui| {
        ui.label(&page_label);
        ui.add(egui::DragValue::new(&mut page).range(0..=10_000).speed(1.0))
            .named(&page_label)
            .on_hover_text(t!("library.library_editor.source_page.tip"));
    });
    if page <= 0 {
        slot.page = None;
    } else {
        slot.page = Some(page as u32);
    }
    let mut idx = match slot.view {
        FootprintDrawingView::NotConfirmed => 0,
        FootprintDrawingView::Top => 1,
        FootprintDrawingView::Bottom => 2,
    };
    let view_unconfirmed = t!("library.library_editor.drawing_view_not_confirmed");
    let view_unconfirmed_tip = t!("library.library_editor.drawing_view_not_confirmed.tip");
    let view_top = t!("library.library_editor.drawing_view_top");
    let view_top_tip = t!("library.library_editor.drawing_view_top.tip");
    let view_bottom = t!("library.library_editor.drawing_view_bottom");
    let view_bottom_tip = t!("library.library_editor.drawing_view_bottom.tip");
    let segments = [
        Segment::text(&view_unconfirmed, &view_unconfirmed_tip),
        Segment::text(&view_top, &view_top_tip),
        Segment::text(&view_bottom, &view_bottom_tip),
    ];
    segmented_styled(
        ui,
        "fp-drawing-view",
        &mut idx,
        &segments,
        SegmentedStyle {
            group_name: Some("fp-drawing-view"),
            ..Default::default()
        },
    );
    slot.view = match idx {
        1 => FootprintDrawingView::Top,
        2 => FootprintDrawingView::Bottom,
        _ => FootprintDrawingView::NotConfirmed,
    };
    if slot.is_empty() {
        *source = None;
    }
}
fn number(ui: &mut egui::Ui, label: &str, value: &mut f64) {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.add(crate::number_entry::localized_active(
            egui::DragValue::new(value).speed(0.1),
            3,
        ))
        .named(label)
        .on_hover_text(match label {
            "Angle" => "The angle in degrees. Positive turns counter-clockwise.",
            "Length" => "How long the shape is, in millimetres.",
            "Radius" => "The distance from the centre to the edge, in millimetres.",
            "Stroke" => "How thick the outline is, in millimetres. Zero draws the thinnest line.",
            _ => "Type a number for this field. It updates the draft in the editor straight away.",
        });
    });
}
fn graphic(ui: &mut egui::Ui, g: &mut Graphic) {
    match g {
        Graphic::Line {
            start,
            end,
            width,
            layer,
        } => {
            point(ui, &t!("library.graphic.start"), start);
            point(ui, &t!("library.graphic.end"), end);
            number(ui, &t!("library.graphic.stroke"), width);
            text(ui, &t!("library.graphic.layer"), layer);
        }
        Graphic::Rectangle {
            start,
            end,
            width,
            fill,
            layer,
        } => {
            point(ui, &t!("library.graphic.start"), start);
            point(ui, &t!("library.graphic.end"), end);
            number(ui, &t!("library.graphic.stroke"), width);
            text(ui, &t!("library.graphic.fill"), fill);
            text(ui, &t!("library.graphic.layer"), layer);
        }
        Graphic::Circle {
            center,
            radius,
            width,
            fill,
            layer,
        } => {
            point(ui, &t!("library.graphic.center"), center);
            number(ui, &t!("library.graphic.radius"), radius);
            number(ui, &t!("library.graphic.stroke"), width);
            text(ui, &t!("library.graphic.fill"), fill);
            text(ui, &t!("library.graphic.layer"), layer);
        }
        Graphic::Arc {
            start,
            mid,
            end,
            width,
            layer,
        } => {
            point(ui, &t!("library.graphic.start"), start);
            point(ui, &t!("library.graphic.through"), mid);
            point(ui, &t!("library.graphic.end"), end);
            number(ui, &t!("library.graphic.stroke"), width);
            text(ui, &t!("library.graphic.layer"), layer);
        }
        Graphic::Polyline {
            points,
            width,
            fill,
            layer,
        } => {
            for (i, p) in points.iter_mut().enumerate().take(128) {
                point(ui, &t!("library.graphic.vertex_v0", v0 = i + 1), p);
            }
            if points.len() > 128 {
                ui.label(t!("library.graphic.remaining_vertices_are_preserved"));
            }
            if ui
                .button(t!("library.graphic.add_vertex"))
                .on_hover_text(t!("library.graphic.add_vertex.tip"))
                .clicked()
                && points.len() < 128
            {
                points.push(Point::default());
            }
            if ui
                .button(t!("library.graphic.remove_last_vertex"))
                .on_hover_text(t!("library.graphic.remove_last_vertex.tip"))
                .clicked()
                && points.len() > 2
            {
                points.pop();
            }
            number(ui, &t!("library.graphic.stroke"), width);
            text(ui, &t!("library.graphic.fill"), fill);
            text(ui, &t!("library.graphic.layer"), layer);
        }
        Graphic::Text {
            position,
            angle,
            text: content,
            size,
            layer,
        } => {
            point(ui, &t!("library.graphic.position"), position);
            text(ui, &t!("library.graphic.text"), content);
            point(ui, &t!("library.graphic.text_size"), size);
            number(ui, &t!("library.graphic.angle"), angle);
            text(ui, &t!("library.graphic.layer"), layer);
        }
    }
}
fn add_graphic(ui: &mut egui::Ui, layer: &str) -> Option<Graphic> {
    let mut result = None;
    ui.horizontal_wrapped(|ui| {
        ui.label(t!("library.add_graphic.add_drawing"));
        if ui
            .button(t!("library.add_graphic.line"))
            .on_hover_text(t!("library.add_graphic.line.tip"))
            .clicked()
        {
            result = Some(Graphic::Line {
                start: Point::new(-3.0, 0.0),
                end: Point::new(3.0, 0.0),
                width: 0.15,
                layer: layer.into(),
            });
        }
        if ui
            .button(t!("library.add_graphic.rectangle"))
            .on_hover_text(t!("library.add_graphic.rectangle.tip"))
            .clicked()
        {
            result = Some(rectangle(layer));
        }
        if ui
            .button(t!("library.add_graphic.circle"))
            .on_hover_text(t!("library.add_graphic.circle.tip"))
            .clicked()
        {
            result = Some(Graphic::Circle {
                center: Point::default(),
                radius: 2.0,
                width: 0.15,
                fill: "none".into(),
                layer: layer.into(),
            });
        }
        if ui
            .button(t!("library.add_graphic.arc"))
            .on_hover_text(t!("library.add_graphic.arc.tip"))
            .clicked()
        {
            result = Some(Graphic::Arc {
                start: Point::new(-3.0, 0.0),
                mid: Point::new(0.0, -3.0),
                end: Point::new(3.0, 0.0),
                width: 0.15,
                layer: layer.into(),
            });
        }
        if ui
            .button(t!("library.add_graphic.polyline"))
            .on_hover_text(t!("library.add_graphic.polyline.tip"))
            .clicked()
        {
            result = Some(Graphic::Polyline {
                points: vec![
                    Point::new(-2.0, 2.0),
                    Point::new(0.0, -2.0),
                    Point::new(2.0, 2.0),
                ],
                width: 0.15,
                fill: "none".into(),
                layer: layer.into(),
            });
        }
        if ui
            .button(t!("library.add_graphic.text"))
            .on_hover_text(t!("library.add_graphic.text.tip"))
            .clicked()
        {
            result = Some(Graphic::Text {
                position: Point::default(),
                angle: 0.0,
                text: t!("library.add_graphic.label"),
                size: Point::new(1.0, 1.0),
                layer: layer.into(),
            });
        }
    });
    result
}

fn next_pin_number(def: &SymbolDefinition) -> u32 {
    let mut n = 1u32;
    while def.pins.iter().any(|p| p.number == n.to_string()) {
        n += 1;
    }
    n
}

fn next_pad_number(def: &FootprintDefinition) -> u32 {
    let mut n = 1u32;
    while def.pads.iter().any(|p| p.number == n.to_string()) {
        n += 1;
    }
    n
}

fn pin_tip(pin: &SymbolPin) -> Point {
    pin.position.offset(Point::new(
        pin.length * pin.angle.to_radians().cos(),
        -pin.length * pin.angle.to_radians().sin(),
    ))
}

fn dist_segment(pos: Point, a: Point, b: Point) -> f64 {
    point_segment(pos, a, b)
}

impl App {
    fn library_editor_click(
        &mut self,
        draft: &mut Draft,
        pos: Point,
        zoom: f32,
        ctx: &egui::Context,
    ) {
        let at = canvas::snap(pos);
        let tool = self.library.editor.tool;
        match tool {
            LibraryTool::Select => {
                let pick = self.library_pick_at(draft, pos, zoom);
                self.library_set_canvas_pick(pick, ctx);
                self.library.editor.reset_draw();
            }
            LibraryTool::Pin => {
                if let Draft::Symbol(def) = draft
                    && def.pins.len() < 64
                {
                    let n = next_pin_number(def);
                    def.pins.push(new_pin(
                        &n.to_string(),
                        self.library.preview_unit.max(1),
                        at,
                        0.0,
                    ));
                }
            }
            LibraryTool::Pad => {
                if let Draft::Footprint(def) = draft
                    && def.pads.len() < 64
                {
                    let n = next_pad_number(def);
                    let mut pad = new_pad(&n.to_string(), 0.0);
                    pad.position = at;
                    def.pads.push(pad);
                }
            }
            LibraryTool::Line | LibraryTool::Rectangle | LibraryTool::Circle => {
                match self.library.editor.graphic_start {
                    None => self.library.editor.graphic_start = Some(pos),
                    Some(start) => {
                        let start = canvas::snap(start);
                        let layer = match draft {
                            Draft::Symbol(_) => self.library.editor.symbol_layer(),
                            Draft::Footprint(_) => self.library.editor.footprint_layer(),
                        };
                        let graphic = match tool {
                            LibraryTool::Line => Graphic::Line {
                                start,
                                end: at,
                                width: 0.15,
                                layer: layer.into(),
                            },
                            LibraryTool::Rectangle => Graphic::Rectangle {
                                start,
                                end: at,
                                width: 0.15,
                                fill: "none".into(),
                                layer: layer.into(),
                            },
                            LibraryTool::Circle => Graphic::Circle {
                                center: start,
                                radius: start.distance(at).max(0.25),
                                width: 0.15,
                                fill: "none".into(),
                                layer: layer.into(),
                            },
                            _ => return,
                        };
                        self.library_push_graphic(draft, graphic);
                        self.library.editor.graphic_start = None;
                    }
                }
            }
            LibraryTool::Arc => {
                self.library.editor.arc_points.push(at);
                if self.library.editor.arc_points.len() >= 3 {
                    let layer = match draft {
                        Draft::Symbol(_) => self.library.editor.symbol_layer(),
                        Draft::Footprint(_) => self.library.editor.footprint_layer(),
                    };
                    let points = self.library.editor.arc_points.clone();
                    let graphic = Graphic::Arc {
                        start: points[0],
                        mid: points[1],
                        end: points[2],
                        width: 0.15,
                        layer: layer.into(),
                    };
                    self.library_push_graphic(draft, graphic);
                    self.library.editor.arc_points.clear();
                }
            }
            LibraryTool::Polyline => {
                let closing = self
                    .library
                    .editor
                    .poly_points
                    .first()
                    .is_some_and(|first| pos.distance(*first) < 6.0 / zoom as f64);
                if closing && self.library.editor.poly_points.len() >= 3 {
                    self.library_commit_poly(draft);
                } else if self.library.editor.poly_points.len() >= 64 {
                    self.message =
                        "An outline holds up to 64 corners; click the first point to close it"
                            .into();
                } else {
                    self.library.editor.poly_points.push(at);
                }
            }
        }
    }

    fn library_push_graphic(&mut self, draft: &mut Draft, graphic: Graphic) {
        match draft {
            Draft::Symbol(def) if def.graphics.len() < 256 => {
                def.graphics.push(UnitGraphic {
                    unit: self.library.preview_unit.max(1),
                    body_style: 1,
                    primitive: graphic,
                });
            }
            Draft::Footprint(def) if def.graphics.len() < 256 => {
                def.graphics.push(graphic);
            }
            _ => {}
        }
    }

    fn library_commit_poly(&mut self, draft: &mut Draft) {
        if self.library.editor.poly_points.len() < 3 {
            return;
        }
        let layer = match draft {
            Draft::Symbol(_) => self.library.editor.symbol_layer(),
            Draft::Footprint(_) => self.library.editor.footprint_layer(),
        };
        let graphic = Graphic::Polyline {
            points: self.library.editor.poly_points.clone(),
            width: 0.15,
            fill: "none".into(),
            layer: layer.into(),
        };
        self.library_push_graphic(draft, graphic);
        self.library.editor.poly_points.clear();
    }

    fn library_pick_at(&self, draft: &Draft, pos: Point, zoom: f32) -> Option<LibraryPick> {
        if let Some(pick) = self.library_pick_graphic_handle(draft, pos, zoom) {
            return Some(pick);
        }
        let margin = 6.0 / zoom as f64;
        match draft {
            Draft::Symbol(def) => {
                let unit = self.library.preview_unit.max(1);
                let mut best: Option<(f64, LibraryPick)> = None;
                for (i, pin) in def.pins.iter().enumerate().take(64) {
                    if (pin.unit != unit && !(pin.unit == 0 && unit == 1)) || pin.body_style > 1 {
                        continue;
                    }
                    let tip = pin_tip(pin);
                    let d = dist_segment(pos, pin.position, tip)
                        .min(pos.distance(pin.position))
                        .min(pos.distance(tip));
                    if d <= margin && best.as_ref().map(|(bd, _)| d < *bd).unwrap_or(true) {
                        best = Some((d, LibraryPick::Pin(i)));
                    }
                }
                for (i, g) in def.graphics.iter().enumerate().take(256) {
                    if (g.unit != 0 && g.unit != unit) || g.body_style > 1 {
                        continue;
                    }
                    for edge in g.primitive.path_points().windows(2) {
                        let d = dist_segment(pos, edge[0], edge[1]);
                        if d <= margin && best.as_ref().map(|(bd, _)| d < *bd).unwrap_or(true) {
                            best = Some((d, LibraryPick::SymbolGraphic(i)));
                        }
                    }
                }
                best.map(|(_, p)| p)
            }
            Draft::Footprint(def) => {
                let mut best: Option<(f64, LibraryPick)> = None;
                for (i, pad) in def.pads.iter().enumerate().take(64) {
                    let outline = pcbcraft_doc::Pad {
                        number: pad.number.clone(),
                        offset: pad.position,
                        diameter: pad.size.x.min(pad.size.y),
                        net: None,
                        castellated: None,
                        geometry: Some(pad.clone()),
                    }
                    .outline_points();
                    if outline.len() >= 3
                        && canvas::polygon_contains(&outline, pos)
                        && best.as_ref().map(|(bd, _)| 0.0 < *bd).unwrap_or(true)
                    {
                        best = Some((0.0, LibraryPick::Pad(i)));
                    } else if pos.distance(pad.position) <= margin
                        && best
                            .as_ref()
                            .map(|(bd, _)| pos.distance(pad.position) < *bd)
                            .unwrap_or(true)
                    {
                        best = Some((pos.distance(pad.position), LibraryPick::Pad(i)));
                    }
                }
                for (i, g) in def.graphics.iter().enumerate().take(256) {
                    for edge in g.path_points().windows(2) {
                        let d = dist_segment(pos, edge[0], edge[1]);
                        if d <= margin && best.as_ref().map(|(bd, _)| d < *bd).unwrap_or(true) {
                            best = Some((d, LibraryPick::FootprintGraphic(i)));
                        }
                    }
                }
                best.map(|(_, p)| p)
            }
        }
    }

    fn library_pick_graphic_handle(
        &self,
        draft: &Draft,
        pos: Point,
        zoom: f32,
    ) -> Option<LibraryPick> {
        let margin = 8.0 / zoom as f64;
        let graphic_idx = match self.library.editor.pick {
            Some(LibraryPick::SymbolGraphic(i)) | Some(LibraryPick::SymbolGraphicHandle(i, _)) => {
                Some((true, i))
            }
            Some(LibraryPick::FootprintGraphic(i))
            | Some(LibraryPick::FootprintGraphicHandle(i, _)) => Some((false, i)),
            _ => None,
        };
        let (symbol, graphic_idx) = graphic_idx?;
        let handles = match draft {
            Draft::Symbol(def) if symbol => def
                .graphics
                .get(graphic_idx)
                .map(|g| graphic_handle_points(&g.primitive)),
            Draft::Footprint(def) if !symbol => {
                def.graphics.get(graphic_idx).map(graphic_handle_points)
            }
            _ => None,
        }?;
        for (i, pt) in handles.into_iter().enumerate() {
            if pos.distance(pt) <= margin {
                return Some(if symbol {
                    LibraryPick::SymbolGraphicHandle(graphic_idx, i)
                } else {
                    LibraryPick::FootprintGraphicHandle(graphic_idx, i)
                });
            }
        }
        None
    }

    fn library_set_canvas_pick(&mut self, pick: Option<LibraryPick>, ctx: &egui::Context) {
        if self.library.editor.pick == pick {
            return;
        }
        self.library.editor.pick = pick;
        self.library.editor.form_reveal = pick.map(|p| match p {
            LibraryPick::Pin(i) => LibraryFormRow::Pin(i),
            LibraryPick::Pad(i) => LibraryFormRow::Pad(i),
            LibraryPick::SymbolGraphic(i) | LibraryPick::SymbolGraphicHandle(i, _) => {
                LibraryFormRow::SymbolGraphic(i)
            }
            LibraryPick::FootprintGraphic(i) | LibraryPick::FootprintGraphicHandle(i, _) => {
                LibraryFormRow::FootprintGraphic(i)
            }
        });
        if self.library.editor.form_reveal.is_some() {
            ctx.request_repaint();
        }
    }

    fn library_move_pick(draft: &mut Draft, pick: LibraryPick, pos: Point) {
        let at = canvas::snap(pos);
        match (draft, pick) {
            (Draft::Symbol(def), LibraryPick::Pin(i)) => {
                if let Some(pin) = def.pins.get_mut(i) {
                    pin.position = at;
                }
            }
            (Draft::Symbol(def), LibraryPick::SymbolGraphic(i)) => {
                if let Some(g) = def.graphics.get_mut(i) {
                    library_translate_graphic(&mut g.primitive, at);
                }
            }
            (Draft::Symbol(def), LibraryPick::SymbolGraphicHandle(i, pt)) => {
                if let Some(g) = def.graphics.get_mut(i) {
                    library_set_graphic_point(&mut g.primitive, pt, at);
                }
            }
            (Draft::Footprint(def), LibraryPick::Pad(i)) => {
                if let Some(pad) = def.pads.get_mut(i) {
                    pad.position = at;
                }
            }
            (Draft::Footprint(def), LibraryPick::FootprintGraphic(i)) => {
                if let Some(g) = def.graphics.get_mut(i) {
                    library_translate_graphic(g, at);
                }
            }
            (Draft::Footprint(def), LibraryPick::FootprintGraphicHandle(i, pt)) => {
                if let Some(g) = def.graphics.get_mut(i) {
                    library_set_graphic_point(g, pt, at);
                }
            }
            _ => {}
        }
    }

    fn library_delete_pick(draft: &mut Draft, pick: LibraryPick) {
        match (draft, pick) {
            (Draft::Symbol(def), LibraryPick::Pin(i)) if i < def.pins.len() => {
                def.pins.remove(i);
            }
            (Draft::Symbol(def), LibraryPick::SymbolGraphic(i))
            | (Draft::Symbol(def), LibraryPick::SymbolGraphicHandle(i, _))
                if i < def.graphics.len() =>
            {
                def.graphics.remove(i);
            }
            (Draft::Footprint(def), LibraryPick::Pad(i)) if i < def.pads.len() => {
                def.pads.remove(i);
            }
            (Draft::Footprint(def), LibraryPick::FootprintGraphic(i))
            | (Draft::Footprint(def), LibraryPick::FootprintGraphicHandle(i, _))
                if i < def.graphics.len() =>
            {
                def.graphics.remove(i);
            }
            _ => {}
        }
    }

    fn library_rotate_pick(draft: &mut Draft, pick: LibraryPick) {
        match (draft, pick) {
            (Draft::Symbol(def), LibraryPick::Pin(i)) => {
                if let Some(pin) = def.pins.get_mut(i) {
                    pin.angle = (pin.angle + 90.0).rem_euclid(360.0);
                }
            }
            (Draft::Footprint(def), LibraryPick::Pad(i)) => {
                if let Some(pad) = def.pads.get_mut(i) {
                    pad.rotation = (pad.rotation + 90.0).rem_euclid(360.0);
                }
            }
            _ => {}
        }
    }

    fn library_pick_position(draft: &Draft, pick: LibraryPick) -> Option<Point> {
        match (draft, pick) {
            (Draft::Symbol(def), LibraryPick::Pin(i)) => def.pins.get(i).map(|p| p.position),
            (Draft::Symbol(def), LibraryPick::SymbolGraphic(i)) => {
                def.graphics.get(i).map(|g| graphic_anchor(&g.primitive))
            }
            (Draft::Symbol(def), LibraryPick::SymbolGraphicHandle(i, pt)) => def
                .graphics
                .get(i)
                .and_then(|g| graphic_handle_points(&g.primitive).get(pt).copied()),
            (Draft::Footprint(def), LibraryPick::Pad(i)) => def.pads.get(i).map(|p| p.position),
            (Draft::Footprint(def), LibraryPick::FootprintGraphic(i)) => {
                def.graphics.get(i).map(graphic_anchor)
            }
            (Draft::Footprint(def), LibraryPick::FootprintGraphicHandle(i, pt)) => def
                .graphics
                .get(i)
                .and_then(|g| graphic_handle_points(g).get(pt).copied()),
            _ => None,
        }
    }

    fn library_pick_draggable(pick: LibraryPick) -> bool {
        matches!(
            pick,
            LibraryPick::Pin(_)
                | LibraryPick::Pad(_)
                | LibraryPick::SymbolGraphic(_)
                | LibraryPick::FootprintGraphic(_)
                | LibraryPick::SymbolGraphicHandle(_, _)
                | LibraryPick::FootprintGraphicHandle(_, _)
        )
    }

    /// Library editor drawing canvas with toolbar and pan/zoom.
    ///
    /// # Rules
    /// - The canvas occupies the remaining space after the toolbar.
    /// - Camera transform is applied to all world coordinates.
    /// - Grid snapping uses the 0.5 mm library grid.
    ///
    /// # Dependencies
    /// - crates/ui-egui/src/canvas.rs (snap, fit_camera)
    /// - crates/ui-egui/src/library.rs (library_geometry_paths)
    ///
    /// # Do not
    /// - Change the canvas rect calculation without updating world_to_screen.
    pub(super) fn library_editor_canvas(&mut self, ui: &mut egui::Ui, draft: &mut Draft) {
        let symbol = matches!(draft, Draft::Symbol(_));
        ui.horizontal_wrapped(|ui| {
            if ui
                .selectable_label(
                    self.library.editor.tool == LibraryTool::Select,
                    t!("library.authoring.canvas.select"),
                )
                .on_hover_text(t!("library.authoring.canvas.select.tip"))
                .clicked()
            {
                self.library.editor.tool = LibraryTool::Select;
                self.library.editor.reset_draw();
            }
            if symbol {
                if ui
                    .selectable_label(
                        self.library.editor.tool == LibraryTool::Pin,
                        t!("library.authoring.canvas.pin"),
                    )
                    .on_hover_text(t!("library.authoring.canvas.pin.tip"))
                    .clicked()
                {
                    self.library.editor.tool = LibraryTool::Pin;
                    self.library.editor.reset_draw();
                }
            } else if ui
                .selectable_label(
                    self.library.editor.tool == LibraryTool::Pad,
                    t!("library.authoring.canvas.pad"),
                )
                .on_hover_text(t!("library.authoring.canvas.pad.tip"))
                .clicked()
            {
                self.library.editor.tool = LibraryTool::Pad;
                self.library.editor.reset_draw();
            }
            for (tool, label_key, tip_key) in [
                (
                    LibraryTool::Line,
                    "library.authoring.canvas.line",
                    "library.authoring.canvas.line.tip",
                ),
                (
                    LibraryTool::Rectangle,
                    "library.authoring.canvas.rectangle",
                    "library.authoring.canvas.rectangle.tip",
                ),
                (
                    LibraryTool::Circle,
                    "library.authoring.canvas.circle",
                    "library.authoring.canvas.circle.tip",
                ),
                (
                    LibraryTool::Arc,
                    "library.authoring.canvas.arc",
                    "library.authoring.canvas.arc.tip",
                ),
                (
                    LibraryTool::Polyline,
                    "library.authoring.canvas.polyline",
                    "library.authoring.canvas.polyline.tip",
                ),
            ] {
                if ui
                    .selectable_label(
                        self.library.editor.tool == tool,
                        pcbcraft_text::lookup(label_key, &[]),
                    )
                    .on_hover_text(pcbcraft_text::lookup(tip_key, &[]))
                    .clicked()
                {
                    self.library.editor.tool = tool;
                    self.library.editor.reset_draw();
                }
            }
            if ui
                .button(t!("library.authoring.canvas.fit"))
                .on_hover_text(t!("library.authoring.canvas.fit.tip"))
                .clicked()
            {
                self.library.editor.needs_fit = true;
            }
        });
        if let Draft::Symbol(def) = draft {
            let units = pcbcraft_doc::symbol_units(def).unwrap_or_default();
            if units.len() > 1 {
                ui.horizontal_wrapped(|ui| {
                    ui.label(t!("library.authoring.canvas.preview_unit"));
                    for unit in units {
                        ui.selectable_value(&mut self.library.preview_unit, unit, unit.to_string())
                            .on_hover_text(t!("library.authoring.canvas.preview_unit.tip"));
                    }
                });
            }
        }
        let hint_key = match self.library.editor.tool {
            LibraryTool::Select => "library.authoring.canvas.hint.select",
            LibraryTool::Pin => "library.authoring.canvas.hint.pin",
            LibraryTool::Pad => "library.authoring.canvas.hint.pad",
            LibraryTool::Line => "library.authoring.canvas.hint.line",
            LibraryTool::Rectangle => "library.authoring.canvas.hint.rectangle",
            LibraryTool::Circle => "library.authoring.canvas.hint.circle",
            LibraryTool::Arc => "library.authoring.canvas.hint.arc",
            LibraryTool::Polyline => "library.authoring.canvas.hint.polyline",
        };
        ui.label(pcbcraft_text::lookup(hint_key, &[]));
        let height = 420.0_f32.max(ui.available_height());
        let (response, painter) = ui.allocate_painter(
            Vec2::new(ui.available_width(), height),
            Sense::click_and_drag().union(Sense::hover()),
        );
        self.library.editor.canvas_rect = Some(response.rect);
        let mut camera = self.library.editor.camera;
        if self.library.editor.needs_fit
            && response.rect.width() > 40.0
            && response.rect.height() > 40.0
        {
            let (symbol, footprint) = match &draft {
                Draft::Symbol(s) => (Some(&**s), None),
                Draft::Footprint(f) => (None, Some(&**f)),
            };
            let paths = super::library::library_geometry_paths(
                symbol,
                footprint,
                self.library.preview_unit.max(1),
            );
            let (lo, hi) = super::library::library_paths_bounds(&paths);
            camera = canvas::fit_camera(lo, hi, (response.rect.width(), response.rect.height()));
            self.library.editor.needs_fit = false;
        }
        if response.hovered() {
            let scroll = motion::wheel_zoom_delta(ui, self.preferences.reduced_motion);
            if scroll.abs() > 0.01
                && let Some(mouse) = ui.input(|i| i.pointer.hover_pos())
            {
                let before = camera.world(mouse, response.rect);
                camera.zoom = (camera.zoom * (scroll * 0.003).exp()).clamp(0.02, 100.0);
                let after = camera.world(mouse, response.rect);
                camera.center = camera
                    .center
                    .offset(Point::new(before.x - after.x, before.y - after.y));
            }
        }
        if response.dragged_by(egui::PointerButton::Middle) {
            let d = ui.input(|i| i.pointer.delta());
            camera.center = camera.center.offset(Point::new(
                -d.x as f64 / camera.zoom as f64,
                -d.y as f64 / camera.zoom as f64,
            ));
        }
        self.library.editor.camera = camera;
        let cursor = response.hover_pos().map(|p| camera.world(p, response.rect));
        let snapped = cursor.map(canvas::snap);
        if response.hovered() {
            if ui.input(|i| i.key_pressed(egui::Key::Enter))
                && self.library.editor.tool == LibraryTool::Polyline
                && self.library.editor.poly_points.len() >= 3
            {
                self.library_commit_poly(draft);
            }
            if ui.input(|i| i.key_pressed(egui::Key::Delete))
                && let Some(pick) = self.library.editor.pick
            {
                Self::library_delete_pick(draft, pick);
                self.library_set_canvas_pick(None, ui.ctx());
            }
            if self.single_key_shortcuts_enabled()
                && ui.input(|i| i.key_pressed(egui::Key::R))
                && let Some(pick) = self.library.editor.pick
            {
                Self::library_rotate_pick(draft, pick);
            }
        }
        if response.drag_started_by(egui::PointerButton::Primary)
            && self.library.editor.tool == LibraryTool::Select
            && let Some(origin) = ui.input(|i| i.pointer.press_origin())
        {
            let pos = camera.world(origin, response.rect);
            if let Some(pick) = self.library_pick_at(draft, pos, camera.zoom) {
                self.library_set_canvas_pick(Some(pick), ui.ctx());
                if Self::library_pick_draggable(pick)
                    && let Some(anchor) = Self::library_pick_position(draft, pick)
                {
                    self.library.editor.drag_origin = Some(draft.clone());
                    self.library.editor.drag_anchor =
                        Some((pick, Point::new(anchor.x - pos.x, anchor.y - pos.y)));
                }
            } else if let Some(pick) = self.library.editor.pick.map(LibraryPick::whole_shape)
                && Self::library_pick_draggable(pick)
                && let Some(anchor) = Self::library_pick_position(draft, pick)
            {
                self.library_set_canvas_pick(Some(pick), ui.ctx());
                self.library.editor.drag_origin = Some(draft.clone());
                self.library.editor.drag_anchor =
                    Some((pick, Point::new(anchor.x - pos.x, anchor.y - pos.y)));
            }
        }
        if response.dragged_by(egui::PointerButton::Primary)
            && self.library.editor.tool == LibraryTool::Select
            && let (Some((pick, offset)), Some(pos)) = (self.library.editor.drag_anchor, cursor)
            && Self::library_pick_draggable(pick)
        {
            Self::library_move_pick(draft, pick, pos.offset(offset));
        }
        if crate::number_entry::edit_cancelled(ui, &response)
            && let Some(origin) = self.library.editor.drag_origin.take()
        {
            *draft = origin;
            self.library.editor.drag_anchor = None;
        }
        // Any end of the drag forgets its start, so a later Escape cannot undo a finished move.
        if !response.dragged() {
            self.library.editor.drag_anchor = None;
            self.library.editor.drag_origin = None;
        }
        if response.clicked()
            && let Some(pos) = cursor
            && self.library.editor.tool != LibraryTool::Select
        {
            self.library_editor_click(draft, pos, camera.zoom, ui.ctx());
        }
        if response.clicked()
            && self.library.editor.tool == LibraryTool::Select
            && let Some(pos) = cursor
        {
            let pick = self.library_pick_at(draft, pos, camera.zoom);
            self.library_set_canvas_pick(pick, ui.ctx());
            self.library.editor.reset_draw();
        }
        painter.rect_filled(response.rect, 6.0, self.surface());
        let accent = self.accent();
        let select_color = Color32::from_rgb(255, 214, 102);
        match draft {
            Draft::Symbol(def) => {
                let unit = self.library.preview_unit.max(1);
                for g in def
                    .graphics
                    .iter()
                    .filter(|g| (g.unit == 0 || g.unit == unit) && g.body_style <= 1)
                {
                    self.paint_graphic(
                        &painter,
                        response.rect,
                        camera,
                        &g.primitive,
                        (Point::default(), 0.0),
                        accent,
                    );
                }
                for (i, pin) in def.pins.iter().enumerate().take(64) {
                    if (pin.unit != unit && !(pin.unit == 0 && unit == 1)) || pin.body_style > 1 {
                        continue;
                    }
                    let tip = pin_tip(pin);
                    let stroke = if self.library.editor.pick == Some(LibraryPick::Pin(i)) {
                        Stroke::new(2.5, select_color)
                    } else {
                        Stroke::new(1.5, accent)
                    };
                    painter.line_segment(
                        [
                            camera.screen(pin.position, response.rect),
                            camera.screen(tip, response.rect),
                        ],
                        stroke,
                    );
                    painter.circle_filled(camera.screen(pin.position, response.rect), 3.0, accent);
                }
            }
            Draft::Footprint(def) => {
                for g in def.graphics.iter() {
                    self.paint_graphic(
                        &painter,
                        response.rect,
                        camera,
                        g,
                        (Point::default(), 0.0),
                        accent,
                    );
                }
                for (i, pad) in def.pads.iter().enumerate().take(64) {
                    let doc_pad = pcbcraft_doc::Pad {
                        number: pad.number.clone(),
                        offset: pad.position,
                        diameter: pad.size.x.min(pad.size.y),
                        net: None,
                        castellated: None,
                        geometry: Some(pad.clone()),
                    };
                    let outline = doc_pad.outline_points();
                    let color = if self.library.editor.pick == Some(LibraryPick::Pad(i)) {
                        select_color
                    } else {
                        accent
                    };
                    if outline.len() >= 3 {
                        let pts: Vec<Pos2> = outline
                            .iter()
                            .map(|p| camera.screen(*p, response.rect))
                            .collect();
                        painter.add(egui::Shape::closed_line(pts, Stroke::new(1.5, color)));
                    }
                }
            }
        }
        if let Some(handles) = library_handles_for_pick(draft, self.library.editor.pick) {
            for pt in handles {
                painter.circle_filled(camera.screen(pt, response.rect), 4.0, select_color);
            }
        }
        if let Some(snapped) = snapped {
            let stroke = Stroke::new(1.0, accent);
            match self.library.editor.tool {
                LibraryTool::Line | LibraryTool::Rectangle | LibraryTool::Circle => {
                    if let Some(start) = self.library.editor.graphic_start {
                        let a = camera.screen(start, response.rect);
                        let b = camera.screen(snapped, response.rect);
                        if self.library.editor.tool == LibraryTool::Line {
                            painter.line_segment([a, b], stroke);
                        } else if self.library.editor.tool == LibraryTool::Rectangle {
                            painter.rect_stroke(
                                egui::Rect::from_min_max(a, b),
                                0.0,
                                stroke,
                                egui::StrokeKind::Inside,
                            );
                        } else if self.library.editor.tool == LibraryTool::Circle {
                            let radius = (b - a).length().max(1.0);
                            painter.circle_stroke(a, radius, stroke);
                        }
                    }
                }
                LibraryTool::Polyline => {
                    let mut pts: Vec<Pos2> = self
                        .library
                        .editor
                        .poly_points
                        .iter()
                        .map(|pt| camera.screen(*pt, response.rect))
                        .collect();
                    pts.push(camera.screen(snapped, response.rect));
                    if pts.len() >= 2 {
                        painter.add(egui::Shape::line(pts, stroke));
                    }
                }
                LibraryTool::Arc => {
                    let mut pts = self.library.editor.arc_points.clone();
                    pts.push(snapped);
                    if pts.len() >= 2 {
                        let screen: Vec<Pos2> = pts
                            .iter()
                            .map(|p| camera.screen(*p, response.rect))
                            .collect();
                        painter.add(egui::Shape::line(screen, stroke));
                    }
                }
                _ => {}
            }
        }
    }
}

fn library_handles_for_pick(draft: &Draft, pick: Option<LibraryPick>) -> Option<Vec<Point>> {
    match (draft, pick?) {
        (Draft::Symbol(def), LibraryPick::SymbolGraphic(i))
        | (Draft::Symbol(def), LibraryPick::SymbolGraphicHandle(i, _)) => def
            .graphics
            .get(i)
            .map(|g| graphic_handle_points(&g.primitive)),
        (Draft::Footprint(def), LibraryPick::FootprintGraphic(i))
        | (Draft::Footprint(def), LibraryPick::FootprintGraphicHandle(i, _)) => {
            def.graphics.get(i).map(graphic_handle_points)
        }
        _ => None,
    }
}

fn graphic_handle_points(graphic: &Graphic) -> Vec<Point> {
    match graphic {
        Graphic::Line { start, end, .. } => vec![*start, *end],
        Graphic::Rectangle { start, end, .. } => vec![*start, *end],
        Graphic::Circle { center, radius, .. } => {
            vec![*center, Point::new(center.x + *radius, center.y)]
        }
        Graphic::Arc {
            start, mid, end, ..
        } => vec![*start, *mid, *end],
        Graphic::Polyline { points, .. } => points.clone(),
        Graphic::Text { position, .. } => vec![*position],
    }
}

fn library_set_graphic_point(graphic: &mut Graphic, index: usize, pos: Point) {
    match graphic {
        Graphic::Line { start, end, .. } => match index {
            0 => *start = pos,
            1 => *end = pos,
            _ => {}
        },
        Graphic::Rectangle { start, end, .. } => match index {
            0 => *start = pos,
            1 => *end = pos,
            _ => {}
        },
        Graphic::Circle { center, radius, .. } => match index {
            0 => *center = pos,
            1 => *radius = center.distance(pos).max(0.25),
            _ => {}
        },
        Graphic::Arc {
            start, mid, end, ..
        } => match index {
            0 => *start = pos,
            1 => *mid = pos,
            2 => *end = pos,
            _ => {}
        },
        Graphic::Polyline { points, .. } => {
            if let Some(p) = points.get_mut(index) {
                *p = pos;
            }
        }
        Graphic::Text { position, .. } if index == 0 => *position = pos,
        Graphic::Text { .. } => {}
    }
}

fn library_translate_graphic(graphic: &mut Graphic, target: Point) {
    let anchor = graphic_anchor(graphic);
    let delta = Point::new(target.x - anchor.x, target.y - anchor.y);
    graphic_translate(graphic, delta);
}

fn graphic_anchor(graphic: &Graphic) -> Point {
    match graphic {
        Graphic::Line { start, .. } => *start,
        Graphic::Rectangle { start, .. } => *start,
        Graphic::Circle { center, .. } => *center,
        Graphic::Arc { start, .. } => *start,
        Graphic::Polyline { points, .. } => points.first().copied().unwrap_or_default(),
        Graphic::Text { position, .. } => *position,
    }
}

fn graphic_translate(graphic: &mut Graphic, delta: Point) {
    match graphic {
        Graphic::Line { start, end, .. } => {
            *start = start.offset(delta);
            *end = end.offset(delta);
        }
        Graphic::Rectangle { start, end, .. } => {
            *start = start.offset(delta);
            *end = end.offset(delta);
        }
        Graphic::Circle { center, .. } => *center = center.offset(delta),
        Graphic::Arc {
            start, mid, end, ..
        } => {
            *start = start.offset(delta);
            *mid = mid.offset(delta);
            *end = end.offset(delta);
        }
        Graphic::Polyline { points, .. } => {
            for p in points {
                *p = p.offset(delta);
            }
        }
        Graphic::Text { position, .. } => *position = position.offset(delta),
    }
}

impl App {
    /// Drop a pending export when the chooser is cancelled.
    pub(crate) fn library_export_cancel(&mut self) {
        self.library.editor.export_pending = None;
    }

    /// Open the chooser for one export; the engine runs in `library_export_done`.
    fn library_export_start(&mut self, kind: &str, names: Vec<String>) {
        if names.is_empty() {
            self.library.editor.notice =
                Some(t!("library.project_library.export_pick_at_least_one"));
            return;
        }
        if self.host.takes_bytes() {
            let path = self.library_export_default_path(kind, &names);
            self.library_export_download(kind, names, &path);
            return;
        }
        self.library.editor.export_pending = Some((kind.to_owned(), names));
        let purpose = if kind == "symbol" {
            crate::path_chooser::Purpose::ExportSymbol
        } else {
            crate::path_chooser::Purpose::ExportFootprint
        };
        self.open_chooser(purpose);
    }

    /// Filename or folder label used when the host accepts a download instead of a disk path.
    fn library_export_default_path(&self, kind: &str, names: &[String]) -> String {
        match kind {
            "symbol" => {
                if self.library.editor.export_symbol_path.is_empty() {
                    "symbols.kicad_sym".into()
                } else {
                    self.library.editor.export_symbol_path.clone()
                }
            }
            "footprint" if names.len() == 1 => {
                if self.library.editor.export_footprint_dir.is_empty()
                    || !self
                        .library
                        .editor
                        .export_footprint_dir
                        .ends_with(".kicad_mod")
                {
                    format!("{}.kicad_mod", names[0])
                } else {
                    self.library.editor.export_footprint_dir.clone()
                }
            }
            "footprint" => {
                if self.library.editor.export_footprint_dir.is_empty() {
                    "library-footprints".into()
                } else {
                    self.library.editor.export_footprint_dir.clone()
                }
            }
            _ => String::new(),
        }
    }

    /// Hand project-library exports to the host as one download or a zip.
    fn library_export_download(&mut self, kind: &str, names: Vec<String>, path: &str) {
        if path.trim().is_empty() {
            self.library.editor.notice = Some(t!("library.project_library.export_path_required"));
            return;
        }
        let params = json!({"kind": kind, "path": path.trim(), "names": names});
        let files = pcbcraft_mcp::write_tool_files(&self.session, "library.export", &params);
        let line = match files {
            Ok(files) if files.is_empty() => {
                t!("library.project_library.export_pick_at_least_one")
            }
            Ok(files) => {
                let (label, handed) = if let [(name, bytes)] = files.as_slice() {
                    (name.clone(), self.host.save_download(name, bytes))
                } else {
                    let zip_name = if path.ends_with(".zip") {
                        path.to_owned()
                    } else {
                        format!("{path}.zip")
                    };
                    let handed = self.host.save_zip(&zip_name, &files);
                    (zip_name, handed)
                };
                match handed {
                    Ok(()) => t!("library.project_library.export_done", path = label),
                    Err(e) => e,
                }
            }
            Err(e) => e,
        };
        self.library.editor.notice = Some(line);
    }

    /// Take the chosen export path and run `library.export`.
    pub(crate) fn library_export_done(&mut self, path: &str) {
        let Some((kind, names)) = self.library.editor.export_pending.take() else {
            return;
        };
        if kind == "symbol" {
            self.library.editor.export_symbol_path = path.to_owned();
        } else {
            self.library.editor.export_footprint_dir = path.to_owned();
        }
        self.run_library_export(&kind, names, path);
    }

    /// Write project-library definitions through `library.export` without changing the design.
    fn run_library_export(&mut self, kind: &str, names: Vec<String>, path: &str) {
        if names.is_empty() {
            self.library.editor.notice =
                Some(t!("library.project_library.export_pick_at_least_one"));
            return;
        }
        let path = path.trim();
        if path.is_empty() {
            self.library.editor.notice = Some(t!("library.project_library.export_path_required"));
            return;
        }
        let params = json!({"kind": kind, "path": path, "names": names});
        let result = self
            .session
            .lock()
            .map_err(|_| t!("dialogs.run.session_unavailable"))
            .and_then(|mut s| {
                s.execute("library.export", params, Some(self.revision))
                    .map_err(|e| e.to_string())
            });
        match result {
            Ok(_) => {
                self.refresh();
                self.library.editor.notice =
                    Some(t!("library.project_library.export_done", path = path));
            }
            Err(e) => self.library.editor.notice = Some(e),
        }
    }

    /// True when the library collections reader is visible (link-out attach allowed).
    pub(crate) fn library_link_out_on_screen(&self) -> bool {
        !self.import_window_open()
            && !self.home_open
            && self.tab == Tab::Library
            && self.libws.page == library_workspace::Page::Sources
            && self.library.editor.mode == 1
            && self.datasheet.open
    }

    /// The row of New symbol, New footprint and Generate footprint buttons.
    ///
    /// # Rules
    /// - Each one opens the editor on the Edit page with a fresh draft or the wizard.
    pub(crate) fn library_new_item_buttons(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui
                .button(t!("library.library_workspaces.new_symbol"))
                .on_hover_text(t!("library.library_workspaces.new_symbol.tip"))
                .clicked()
            {
                self.library.editor.draft = Some(Draft::symbol(new_symbol()));
                self.library_show_editor();
            }
            if ui
                .button(t!("library.library_workspaces.new_footprint"))
                .on_hover_text(t!("library.library_workspaces.new_footprint.tip"))
                .clicked()
            {
                self.library.editor.draft = Some(Draft::footprint(new_footprint()));
                self.library_show_editor();
            }
            if ui
                .button(t!("library.library_workspaces.generate_footprint"))
                .on_hover_text(t!("library.library_workspaces.generate_footprint.tip"))
                .clicked()
            {
                self.library.editor.wizard.open = true;
                self.library_show_editor();
            }
        });
    }
    /// Show the editor on the Library tab's Edit page.
    ///
    /// # Rules
    /// - Clears the notice and fits the drawing on the next frame.
    pub(crate) fn library_show_editor(&mut self) {
        self.library.editor.notice = None;
        self.library.editor.needs_fit = true;
        self.libws.page = library_workspace::Page::Edit;
        self.set_library_left_tab("library");
        if self.tab != Tab::Library {
            self.change_tab(Tab::Library);
        }
    }
    /// The definitions saved in this project, shown when This project is the chosen source.
    ///
    /// # Do not
    /// - Draw the editor here; the Edit page owns it.
    pub(super) fn project_library(&mut self, ui: &mut egui::Ui) {
        ui.label(crate::fonts::title(t!(
            "library.project_library.this_project_s_definitions"
        )));
        ui.label(t!("library.project_library.saved_here_live_with_the"));
        if let Some(notice) = &self.library.editor.notice {
            ui.colored_label(Color32::LIGHT_YELLOW, notice);
        }
        ui.horizontal(|ui| {
            if ui
                .button(t!("library.project_library.load_library"))
                .on_hover_text(t!("library.project_library.load_library.tip"))
                .clicked()
            {
                self.library_load_start(ui.ctx());
            }
            if ui
                .button(t!("library.project_library.save_library"))
                .on_hover_text(t!("library.project_library.save_library.tip"))
                .clicked()
            {
                self.library_save_start();
            }
        });
        ui.separator();
        ui.label(crate::fonts::title(t!("library.project_library.symbols")));
        ui.vertical(|ui| {
            if !self.library.editor.export_symbol_path.is_empty() {
                ui.label(t!(
                    "library.project_library.chosen_symbol_export",
                    path = self.library.editor.export_symbol_path.as_str()
                ));
            }
            let export_selected = !self.library.editor.selected_symbols.is_empty();
            if ui
                .add_enabled(
                    export_selected,
                    egui::Button::new(t!("library.project_library.export_selected")),
                )
                .on_hover_text(t!("library.project_library.export_selected.tip"))
                .clicked()
            {
                let names: Vec<String> = self
                    .library
                    .editor
                    .selected_symbols
                    .iter()
                    .cloned()
                    .collect();
                self.library_export_start("symbol", names);
            }
        });
        ui.add_space(4.0);
        for def in self.project.library.symbols.clone() {
            ui.horizontal_wrapped(|ui| {
                let mut selected = self.library.editor.selected_symbols.contains(&def.name);
                ui.checkbox(&mut selected, "")
                    .on_hover_text(t!("library.project_library.select_for_export.tip"));
                if selected {
                    self.library
                        .editor
                        .selected_symbols
                        .insert(def.name.clone());
                } else {
                    self.library.editor.selected_symbols.remove(&def.name);
                }
                ui.strong(&def.name);
                ui.label(t!(
                    "library.project_library.len_physical_pins",
                    len = def.pins.len()
                ));
                if ui
                    .button(t!("library.project_library.export"))
                    .on_hover_text(t!("library.project_library.export.tip"))
                    .clicked()
                {
                    self.library_export_start("symbol", vec![def.name.clone()]);
                }
                if ui
                    .button(t!("library.project_library.edit"))
                    .on_hover_text(t!("library.project_library.edit.tip"))
                    .clicked()
                {
                    self.library.editor.draft = Some(Draft::symbol(def.clone()));
                    self.library_show_editor();
                }
                let supported = pcbcraft_doc::library_component(
                    def.clone(),
                    "project".into(),
                    0,
                    "preview".into(),
                    Point::default(),
                    None,
                )
                .is_ok();
                if ui
                    .add_enabled(
                        supported,
                        egui::Button::new(t!("library.project_library.place")),
                    )
                    .clicked()
                {
                    self.change_tab(Tab::Schematic);
                    self.tool = Tool::CustomPlace(def.name.clone(), Box::new(def.clone()));
                }
                if ui
                    .button(t!("library.project_library.remove"))
                    .on_hover_text(t!("library.project_library.remove.tip"))
                    .clicked()
                {
                    self.run("library.symbol.remove", json!({"name":def.name}));
                }
            });
        }
        ui.separator();
        ui.label(crate::fonts::title(t!(
            "library.project_library.footprints"
        )));
        ui.vertical(|ui| {
            if !self.library.editor.export_footprint_dir.is_empty() {
                ui.label(t!(
                    "library.project_library.chosen_footprint_export",
                    path = self.library.editor.export_footprint_dir.as_str()
                ));
            }
            let export_selected = !self.library.editor.selected_footprints.is_empty();
            if ui
                .add_enabled(
                    export_selected,
                    egui::Button::new(t!("library.project_library.export_selected")),
                )
                .on_hover_text(t!("library.project_library.export_selected_footprints.tip"))
                .clicked()
            {
                let names: Vec<String> = self
                    .library
                    .editor
                    .selected_footprints
                    .iter()
                    .cloned()
                    .collect();
                self.library_export_start("footprint", names);
            }
        });
        ui.add_space(4.0);
        self.refresh_footprint_quality();
        for def in self.project.library.footprints.clone() {
            ui.horizontal_wrapped(|ui| {
                let mut selected = self.library.editor.selected_footprints.contains(&def.name);
                ui.checkbox(&mut selected, "")
                    .on_hover_text(t!("library.project_library.select_for_export.tip"));
                if selected {
                    self.library
                        .editor
                        .selected_footprints
                        .insert(def.name.clone());
                } else {
                    self.library.editor.selected_footprints.remove(&def.name);
                }
                ui.strong(&def.name);
                ui.label(t!("library.project_library.len_pads", len = def.pads.len()));
                self.quality_badge(ui, &def.name);
                if ui
                    .button(t!("library.project_library.export"))
                    .on_hover_text(t!("library.project_library.export_footprint.tip"))
                    .clicked()
                {
                    self.library_export_start("footprint", vec![def.name.clone()]);
                }
                if ui
                    .button(t!("library.project_library.edit"))
                    .on_hover_text(t!("library.project_library.edit.tip"))
                    .clicked()
                {
                    self.library.editor.draft = Some(Draft::footprint(def.clone()));
                    self.library_show_editor();
                }
                let selected = self.selected.and_then(|id| self.project.component(id));
                let matching = selected.is_some_and(|c| {
                    c.pins
                        .iter()
                        .map(|p| p.number.as_str())
                        .collect::<std::collections::BTreeSet<_>>()
                        == def
                            .pads
                            .iter()
                            .map(|p| p.number.as_str())
                            .collect::<std::collections::BTreeSet<_>>()
                });
                if ui
                    .add_enabled(
                        matching && pcbcraft_doc::validate_footprint_support(&def).is_ok(),
                        egui::Button::new(t!("library.project_library.assign_to_selection")),
                    )
                    .clicked()
                    && let Some(id) = selected.map(|c| c.id)
                {
                    self.run("footprint.assign_custom", json!({"id":id,"name":def.name}));
                }
                if ui
                    .button(t!("library.project_library.remove"))
                    .on_hover_text(t!("library.project_library.remove.tip"))
                    .clicked()
                {
                    self.run("library.footprint.remove", json!({"name":def.name}));
                }
            });
        }
    }
    /// Full library editor page with property panel and canvas.
    ///
    /// # Rules
    /// - If no draft is open, shows the create new item prompt.
    /// - Validation errors are shown before allowing save.
    /// - Save operations use tool calls to persist to the project library.
    ///
    /// # Dependencies
    /// - crates/ui-egui/src/authoring.rs (library_editor_canvas, footprint_wizard)
    /// - crates/text/strings/en.json for library.editor string keys
    ///
    /// # Do not
    /// - Change the save flow without updating the tool call names.
    pub(super) fn library_editor(&mut self, ui: &mut egui::Ui) {
        self.footprint_wizard(ui);
        let Some(mut draft) = self.library.editor.draft.take() else {
            ui.label(crate::fonts::title(t!(
                "library.library_editor.library_editor"
            )));
            ui.label(t!("library.library_editor.create_a_symbol_or_footprint"));
            return;
        };
        let mut save = None;
        let form_reveal = self.library.editor.form_reveal.take();
        let canvas_pick = self.library.editor.pick;
        ui.label(t!(
            "library.library_editor.dimensions_are_millimetres_angles_are"
        ));
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                // One fixed width: a row that opens when its shape is picked must not
                // push the canvas sideways under the pointer.
                let form_width = ui.available_width().clamp(340.0, 400.0);
                ui.set_min_width(form_width);
                ui.set_max_width(form_width);
                match &mut draft {
            Draft::Symbol(def) => {
                ui.label(crate::fonts::title(t!("library.library_editor.symbol_editor")));
                text(ui, &t!("library.library_editor.name"), &mut def.name);
                text(ui, &t!("library.library_editor.reference_prefix"), &mut def.reference);
                text(ui, &t!("library.library_editor.default_value"), &mut def.value);
                text(ui, &t!("library.library_editor.description"), &mut def.description);
                text(ui, &t!("library.library_editor.suggested_footprint"), &mut def.footprint);
                ui.horizontal(|ui| {
                    ui.label(t!("library.library_editor.set"))
                        .on_hover_text(t!("library.library_editor.set.tip"));
                    ui.add(crate::targets::text_field(&mut def.set))
                        .named(&t!("a11y.set_name"))
                        .on_hover_text(t!("library.library_editor.set_field.tip"));
                });
                if let Err(e) = def.validate() {
                    ui.colored_label(Color32::LIGHT_RED, e.to_string());
                }
                if !def.unsupported.is_empty() {
                    ui.label(t!("library.library_editor.preserved_unsupported_features_v0", v0 = def.unsupported.join(", ")));
                }
                if ui
                    .button(t!("library.library_editor.save_symbol_to_project_library"))
                    .on_hover_text(t!("library.library_editor.save_symbol_to_project_library.tip"))
                    .clicked()
                {
                    save = Some(("library.symbol.upsert", json!({"definition":def})));
                }
                ui.separator();
                ui.label(crate::fonts::title(t!("library.library_editor.pins")));
                if ui
                    .button(t!("library.library_editor.duplicate_preview_unit"))
                    .on_hover_text(t!("library.library_editor.duplicate_preview_unit.tip"))
                    .clicked()
                {
                    let unit = def
                        .pins
                        .iter()
                        .map(|p| p.unit)
                        .chain(def.graphics.iter().map(|g| g.unit))
                        .max()
                        .unwrap_or(1)
                        + 1;
                    let source = self.library.preview_unit.max(1);
                    if unit <= 32 {
                        let mut pins: Vec<_> = def
                            .pins
                            .iter()
                            .filter(|p| p.unit == source)
                            .cloned()
                            .collect();
                        let mut numbers: std::collections::BTreeSet<_> =
                            def.pins.iter().map(|p| p.number.clone()).collect();
                        for pin in &mut pins {
                            let mut n = 1;
                            while numbers.contains(&n.to_string()) {
                                n += 1;
                            }
                            pin.number = n.to_string();
                            numbers.insert(pin.number.clone());
                            pin.unit = unit;
                        }
                        def.pins.extend(pins);
                        let graphics: Vec<_> = def
                            .graphics
                            .iter()
                            .filter(|g| g.unit == source)
                            .cloned()
                            .map(|mut g| {
                                g.unit = unit;
                                g
                            })
                            .collect();
                        def.graphics.extend(graphics);
                        self.library.preview_unit = unit;
                    }
                }
                if ui
                    .button(t!("library.library_editor.add_pin"))
                    .on_hover_text(t!("library.library_editor.add_pin.tip"))
                    .clicked()
                    && def.pins.len() < 64
                {
                    let mut n = 1;
                    while def.pins.iter().any(|p| p.number == n.to_string()) {
                        n += 1;
                    }
                    def.pins.push(new_pin(
                        &n.to_string(),
                        self.library.preview_unit.max(1),
                        Point::new(-5.0, 0.0),
                        0.0,
                    ));
                }
                let mut remove = None;
                let pin_highlight = Color32::from_rgb(255, 214, 102);
                for (i, pin) in def.pins.iter_mut().enumerate().take(64) {
                    let reveal = form_reveal == Some(LibraryFormRow::Pin(i));
                    let highlighted = matches!(canvas_pick, Some(LibraryPick::Pin(i2)) if i2 == i);
                    ui.push_id(i, |ui| {
                        let title = t!("library.library_editor.pin_number_unit_unit", number = pin.number, unit = pin.unit);
                        let label = if highlighted {
                            egui::RichText::new(title).color(pin_highlight)
                        } else {
                            egui::RichText::new(title)
                        };
                        egui::CollapsingHeader::new(label)
                            .open(reveal.then_some(true))
                            .show(ui, |ui| {
                            text(ui, &t!("library.library_editor.number"), &mut pin.number);
                            text(ui, &t!("library.library_editor.name"), &mut pin.name);
                            point(ui, &t!("library.library_editor.connection"), &mut pin.position);
                            number(ui, &t!("library.library_editor.angle"), &mut pin.angle);
                            number(ui, &t!("library.library_editor.length"), &mut pin.length);
                            ui.add(
                                egui::DragValue::new(&mut pin.unit)
                                    .range(1..=32)
                                    .prefix(format!("{} ", t!("library.library_editor.unit"))),
                            ).named(&t!("a11y.pin_unit"));
                            egui::ComboBox::from_id_salt("pin-type")
                                .selected_text(&pin.electrical_type)
                                .show_ui(ui, |ui| {
                                    for t in [
                                        "passive",
                                        "input",
                                        "output",
                                        "bidirectional",
                                        "tri_state",
                                        "power_in",
                                        "power_out",
                                        "open_collector",
                                        "open_emitter",
                                        "no_connect",
                                    ] {
                                        ui.selectable_value(&mut pin.electrical_type, t.into(), t)
                                            .on_hover_text(pin_type_tip(t));
                                    }
                                }).response.named(&t!("a11y.pin_type"));
                            ui.separator();
                            ui.horizontal_wrapped(|ui| {
                                ui.label(t!("library.library_editor.pin_graphical_style"))
                                    .on_hover_text(t!("library.library_editor.pin_graphical_style.tip"));
                                for s in PIN_GRAPHICAL_STYLES {
                                    ui.selectable_value(&mut pin.graphical_style, (*s).into(), *s)
                                        .on_hover_text(pin_style_tip(s));
                                }
                            }).response.named(&t!("library.library_editor.pin_graphical_style"));
                            let mut hidden = !pin.visible;
                            if ui
                                .checkbox(&mut hidden, t!("library.library_editor.pin_hidden"))
                                .on_hover_text(t!("library.library_editor.pin_hidden.tip"))
                                .changed()
                            {
                                pin.visible = !hidden;
                            }
                            if ui
                                .button(t!("library.library_editor.delete_pin"))
                                .on_hover_text(t!("library.library_editor.delete_pin.tip"))
                                .clicked()
                            {
                                remove = Some(i);
                            }
                        })
.header_response
.on_hover_text(t!("library.library_editor.show_or_hide_the_settings.tip"));
                    });
                }
                if let Some(i) = remove {
                    def.pins.remove(i);
                }
                ui.separator();
                ui.label(crate::fonts::title(t!("library.library_editor.drawing")));
                if let Some(primitive) = add_graphic(ui, "") {
                    def.graphics.push(UnitGraphic {
                        unit: self.library.preview_unit.max(1),
                        body_style: 1,
                        primitive,
                    });
                }
                let mut remove = None;
                for (i, g) in def.graphics.iter_mut().enumerate().take(256) {
                    let reveal = form_reveal == Some(LibraryFormRow::SymbolGraphic(i));
                    let highlighted = matches!(
                        canvas_pick,
                        Some(LibraryPick::SymbolGraphic(i2) | LibraryPick::SymbolGraphicHandle(i2, _))
                            if i2 == i
                    );
                    ui.push_id(("symbol-graphic", i), |ui| {
                        let title = t!("library.library_editor.graphic_v0_unit_unit", v0 = i + 1, unit = g.unit);
                        let label = if highlighted {
                            egui::RichText::new(title).color(pin_highlight)
                        } else {
                            egui::RichText::new(title)
                        };
                        egui::CollapsingHeader::new(label)
                            .open(reveal.then_some(true))
                            .show(ui, |ui| {
                            ui.add(
                                egui::DragValue::new(&mut g.unit)
                                    .range(0..=32)
                                    .prefix(format!("{} ", t!("library.library_editor.unit_0_shared"))),
                            ).named(&t!("a11y.graphic_unit"));
                            graphic(ui, &mut g.primitive);
                            if ui
                                .button(t!("library.library_editor.delete_graphic"))
                                .on_hover_text(t!("library.library_editor.delete_graphic.tip"))
                                .clicked()
                            {
                                remove = Some(i);
                            }
                        })
.header_response
.on_hover_text(t!("library.library_editor.show_or_hide_the_settings2.tip"));
                    });
                }
                if let Some(i) = remove {
                    def.graphics.remove(i);
                }
            }
            Draft::Footprint(def) => {
                ui.label(crate::fonts::title(t!("library.library_editor.footprint_editor")));
                text(ui, &t!("library.library_editor.name"), &mut def.name);
                text(ui, &t!("library.library_editor.description"), &mut def.description);
                footprint_drawing_source_form(ui, &mut def.source);
                let mut has_body = def.box_body.is_some();
                if ui
                    .checkbox(&mut has_body, t!("library.library_editor.box_body"))
                    .on_hover_text(t!("library.library_editor.box_body.tip"))
                    .changed()
                {
                    if has_body {
                        def.box_body = Some(FootprintBoxBody { width: 1.0, depth: 1.0, height: 1.0 });
                    } else {
                        def.box_body = None;
                    }
                }
                if let Some(body) = &mut def.box_body {
                    number(ui, &t!("library.library_editor.box_body_width"), &mut body.width);
                    number(ui, &t!("library.library_editor.box_body_depth"), &mut body.depth);
                    number(ui, &t!("library.library_editor.box_body_height"), &mut body.height);
                }

                if let Err(e) = def.validate() {
                    ui.colored_label(Color32::LIGHT_RED, e.to_string());
                }
                if let Err(e) = pcbcraft_doc::validate_footprint_support(def) {
                    ui.label(e);
                }
                if ui
                    .button(t!("library.library_editor.save_footprint_to_project_library"))
                    .on_hover_text(t!("library.library_editor.save_footprint_to_project_library.tip"))
                    .clicked()
                {
                    save = Some(("library.footprint.upsert", json!({"definition":def})));
                }
                ui.separator();
                ui.label(crate::fonts::title(t!("library.library_editor.pads")));
                if ui
                    .button(t!("library.library_editor.add_pad"))
                    .on_hover_text(t!("library.library_editor.add_pad.tip"))
                    .clicked()
                    && def.pads.len() < PAD_LIST_LIMIT
                {
                    let mut n = 1;
                    while def.pads.iter().any(|p| p.number == n.to_string()) {
                        n += 1;
                    }
                    def.pads.push(new_pad(&n.to_string(), 0.0));
                }
                let mut remove = None;
                let pad_highlight = Color32::from_rgb(255, 214, 102);
                for (i, pad) in def.pads.iter_mut().enumerate().take(PAD_LIST_LIMIT) {
                    let reveal = form_reveal == Some(LibraryFormRow::Pad(i));
                    let highlighted = matches!(canvas_pick, Some(LibraryPick::Pad(i2)) if i2 == i);
                    ui.push_id(("pad", i), |ui| {
                        let title = t!(
                            "library.library_editor.pad_number_pad_type",
                            number = pad.number,
                            pad_type = pad_type_label(&pad.pad_type),
                        );
                        let label = if highlighted {
                            egui::RichText::new(title).color(pad_highlight)
                        } else {
                            egui::RichText::new(title)
                        };
                        egui::CollapsingHeader::new(label)
                            .open(reveal.then_some(true))
                            .show(ui, |ui| {
                            text(ui, &t!("library.library_editor.number"), &mut pad.number);
                            point(ui, &t!("library.library_editor.position"), &mut pad.position);
                            point(ui, &t!("library.library_editor.copper_size"), &mut pad.size);
                            number(ui, &t!("library.library_editor.angle"), &mut pad.rotation);
                            let before = pad.pad_type.clone();
                            egui::ComboBox::from_id_salt("pad-type")
                                .selected_text(pad_type_label(&pad.pad_type))
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(
                                        &mut pad.pad_type,
                                        "smd".into(),
                                        t!("library.library_editor.front_smd"),
                                    )
                                    .on_hover_text(t!("library.library_editor.front_smd.tip"));
                                    ui.selectable_value(
                                        &mut pad.pad_type,
                                        "thru_hole".into(),
                                        t!("library.library_editor.plated_through_hole"),
                                    )
                                    .on_hover_text(t!("library.library_editor.plated_through_hole.tip"));
                                    ui.selectable_value(
                                        &mut pad.pad_type,
                                        "unplated".into(),
                                        t!("library.library_editor.unplated_hole"),
                                    )
                                    .on_hover_text(
                                        t!("library.library_editor.unplated_hole.tip"),
                                    );
                                }).response.named(&t!("a11y.pad_type"));
                            if before != pad.pad_type {
                                if pad.pad_type == "unplated" {
                                    apply_unplated_defaults(pad);
                                } else if pad.pad_type == "thru_hole" {
                                    pad.layers = vec!["*.Cu".into(), "*.Mask".into()];
                                    pad.drill = Some(Drill {
                                        size: Point::new(0.8, 0.8),
                                        offset: Point::default(),
                                    });
                                } else {
                                    pad.layers =
                                        vec!["F.Cu".into(), "F.Paste".into(), "F.Mask".into()];
                                    pad.drill = None;
                                }
                            }
                            pad_shape_controls(ui, pad);
                            if let Some(drill) = &mut pad.drill {
                                point(ui, &t!("library.library_editor.drill_size_oval_if_unequal"), &mut drill.size);
                                point(ui, &t!("library.library_editor.drill_offset"), &mut drill.offset);
                            }
                            ui.label(t!("library.library_editor.layers_v0", v0 = pad.layers.join(", ")));
                            if ui
                                .button(t!("library.library_editor.delete_pad"))
                                .on_hover_text(t!("library.library_editor.delete_pad.tip"))
                                .clicked()
                            {
                                remove = Some(i);
                            }
                        })
.header_response
.on_hover_text(t!("library.library_editor.show_or_hide_the_settings3.tip"));
                    });
                }
                if let Some(i) = remove {
                    def.pads.remove(i);
                }
                ui.separator();
                ui.label(crate::fonts::title(t!("library.library_editor.drawing")));
                if let Some(g) = add_graphic(ui, "F.SilkS") {
                    def.graphics.push(g);
                }
                let mut remove = None;
                for (i, g) in def.graphics.iter_mut().enumerate().take(256) {
                    let reveal = form_reveal == Some(LibraryFormRow::FootprintGraphic(i));
                    let highlighted = matches!(
                        canvas_pick,
                        Some(LibraryPick::FootprintGraphic(i2) | LibraryPick::FootprintGraphicHandle(i2, _))
                            if i2 == i
                    );
                    ui.push_id(("footprint-graphic", i), |ui| {
                        let title = t!("library.library_editor.graphic_v0", v0 = i + 1);
                        let label = if highlighted {
                            egui::RichText::new(title).color(pad_highlight)
                        } else {
                            egui::RichText::new(title)
                        };
                        egui::CollapsingHeader::new(label)
                            .open(reveal.then_some(true))
                            .show(ui, |ui| {
                            graphic(ui, g);
                            if ui
                                .button(t!("library.library_editor.delete_graphic"))
                                .on_hover_text(t!("library.library_editor.delete_graphic.tip"))
                                .clicked()
                            {
                                remove = Some(i);
                            }
                        })
.header_response
.on_hover_text(t!("library.library_editor.show_or_hide_the_settings2.tip"));
                    });
                }
                if let Some(i) = remove {
                    def.graphics.remove(i);
                }
                ui.separator();
                let footprint_name = def.name.clone();
                crate::model_transform::footprint_model_transform_panel(
                    ui,
                    self,
                    &footprint_name,
                    def,
                    true,
                );
            }
                }
            });
            ui.add_space(12.0);
            ui.vertical(|ui| {
                let room = ui.available_width().max(240.0);
                ui.set_min_width(room);
                ui.set_max_width(room);
                self.library_editor_canvas(ui, &mut draft);
            });
        });
        self.library.editor.draft = Some(draft);
        if let Some((command, mut params)) = save {
            if let Some(notice) = &self.library.editor.notice {
                params["notice"] = json!(format!(
                    "Derived entry saved as {}.\n{}",
                    params
                        .pointer("/definition/name")
                        .and_then(Value::as_str)
                        .unwrap_or("entry"),
                    notice
                ));
            }
            self.run(command, params);
        }
    }
}

/// Turn a library pad into an unplated mechanical hole: no number, no copper
/// layers, zero copper size, and a drill that alone defines the hole.
pub(crate) fn apply_unplated_defaults(pad: &mut pcbcraft_library::FootprintPad) {
    pad.number.clear();
    pad.layers.clear();
    let size = pad.drill.as_ref().map_or(Point::new(1.0, 1.0), |d| d.size);
    pad.size = Point::default();
    pad.drill = Some(Drill {
        size,
        offset: Point::default(),
    });
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    /// Run one egui frame for library editor tests.
    ///
    /// Processes the given events and returns the full output including
    /// shapes and viewport information for assertion.
    ///
    /// # Rules
    /// - Always call before asserting on rendered output.
    /// - Pass empty events vec for a quiescent frame.
    ///
    /// # Dependencies
    /// - crates/ui-egui/src/e2e/support.rs (frame)
    ///
    /// # Do not
    /// - Skip this call when testing UI state changes.
    pub(crate) fn frame(
        ctx: &egui::Context,
        app: &mut App,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        crate::e2e::support::frame(ctx, app, events, egui::Modifiers::NONE)
    }
    #[test]
    fn editor_button_commits_one_undoable_edit_and_retains_original_nodes() -> Result<(), String> {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = crate::e2e::support::create_app(
            shared.clone(),
            Preferences::default(),
            None,
            Some("symbol-editor"),
        );
        app.refresh();
        let mut definition = new_symbol();
        definition.raw_source = "(original unknown metadata)".into();
        definition.unsupported = vec!["unknown original expression".into()];
        app.library.editor.draft = Some(Draft::symbol(definition.clone()));
        app.library.editor.notice = Some("Original source and data license retained".into());
        let ctx = egui::Context::default();
        let output = frame(&ctx, &mut app, vec![]);
        assert_eq!(output.viewport_output.len(), 1);
        let pos = output
            .shapes
            .iter()
            .find_map(|s| {
                if let egui::Shape::Text(t) = &s.shape {
                    if t.galley.text() == "Save" {
                        Some(t.pos + t.galley.size() / 2.0)
                    } else {
                        None
                    }
                } else {
                    None
                }
            })
            .ok_or("save button not rendered")?;
        for pressed in [true, false] {
            frame(
                &ctx,
                &mut app,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
        }
        let session = shared.lock().map_err(|_| "session unavailable")?;
        assert_eq!(session.project.library.symbols, vec![definition]);
        assert_eq!(session.project.library.notices.len(), 1);
        assert_eq!(session.revision, 1);
        drop(session);
        app.tool_call("undo", json!({}));
        assert!(app.project.library.symbols.is_empty());
        app.tool_call("redo", json!({}));
        assert_eq!(app.project.library.symbols.len(), 1);
        Ok(())
    }
    /// Opens a page the way a person does now that the pages live in menus:
    /// Settings is View > Board settings, Rules and Checks are in View too, and the Library
    /// pages are in the Library menu.
    pub(crate) fn open_page(ctx: &egui::Context, app: &mut App, page: &str) -> Result<(), String> {
        let (menu, item) = match page {
            "Settings" => ("View", "Board settings"),
            "Rules" => ("View", "Rules"),
            "Checks" => ("View", "Checks"),
            "Library sources" => ("Library", "Library sources"),
            "Library parts" => ("Library", "Library parts"),
            other => return Err(format!("{other} is not a page in a menu")),
        };
        // The Library tab and the parts list share the menu's word, so the menu is found
        // as a button.
        if menu == "Library" {
            crate::e2e::support::tap_id(ctx, app, "button:Library")?;
        } else {
            tap(ctx, app, menu)?;
        }
        frame(ctx, app, vec![]);
        tap(ctx, app, item)
    }
    /// Find the button whose label reads exactly `label`, scrolling the page
    /// down and then up if needed, and click it like a person would.
    pub(crate) fn tap(ctx: &egui::Context, app: &mut App, label: &str) -> Result<(), String> {
        // Two quiet passes first: hit-testing always trails the painter by a
        // frame, and a scroll area only grows its scrollbar on the second
        // pass, which shifts every row a hair.
        frame(ctx, app, vec![]);
        frame(ctx, app, vec![]);
        // Where to park the pointer when a label sits off screen: the middle
        // page low and high, the settings column, and the left dock. A spot
        // that nothing moves under (a text field swallowing the wheel, or
        // the canvas zooming instead) is given up on after two still frames.
        let lanes = [
            egui::pos2(720.0, 750.0),
            egui::pos2(720.0, 400.0),
            egui::pos2(300.0, 500.0),
            egui::pos2(150.0, 500.0),
            egui::pos2(1180.0, 400.0),
        ];
        // Later shapes sit on top of earlier ones, so the last visible
        // copy of a label is the one a real click would land on.
        let find = |output: &egui::FullOutput| -> Option<egui::Pos2> {
            let mut found = None;
            for shape in &output.shapes {
                if let egui::Shape::Text(text) = &shape.shape
                    && text.galley.text() == label
                {
                    let center = text.pos + text.galley.size() / 2.0;
                    if shape.clip_rect.contains(center) {
                        found = Some(center);
                    }
                }
            }
            found
        };
        // A fingerprint of where the words sit: if it repeats, the wheel
        // is being swallowed here and there is no point turning it more.
        let witness = |output: &egui::FullOutput| -> Vec<(i32, i32)> {
            let mut marks: Vec<(i32, i32)> = output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) => {
                        Some((text.pos.x.round() as i32, text.pos.y.round() as i32))
                    }
                    _ => None,
                })
                .collect();
            marks.sort_unstable();
            marks.truncate(40);
            marks
        };
        for lane in lanes {
            for direction in [-60.0, 90.0] {
                let mut stills = 0;
                while stills < 2 {
                    let output = frame(ctx, app, vec![]);
                    if let Some(seen) = find(&output) {
                        // One more quiet frame: the page may still be settling,
                        // and the click must land where the label rests.
                        let pos = find(&frame(ctx, app, vec![])).unwrap_or(seen);
                        for pressed in [true, false] {
                            frame(
                                ctx,
                                app,
                                vec![
                                    egui::Event::PointerMoved(pos),
                                    egui::Event::PointerButton {
                                        pos,
                                        button: egui::PointerButton::Primary,
                                        pressed,
                                        modifiers: egui::Modifiers::NONE,
                                    },
                                ],
                            );
                        }
                        return Ok(());
                    }
                    let before = witness(&output);
                    let wheel = egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: egui::vec2(0.0, direction),
                        phase: egui::TouchPhase::Move,
                        modifiers: egui::Modifiers::NONE,
                    };
                    let after = frame(ctx, app, vec![egui::Event::PointerMoved(lane), wheel]);
                    if witness(&after) == before {
                        stills += 1;
                    } else {
                        stills = 0;
                    }
                    // A scrolled frame needs one more pass before its
                    // hit-testing matches what the painter just drew.
                    frame(ctx, app, vec![]);
                }
            }
        }
        Err(format!("{label} never appeared on screen"))
    }

    /// Click a tool-strip icon registered under `id` on the last painted frame.
    pub(crate) fn tap_icon(ctx: &egui::Context, app: &mut App, id: &str) -> Result<(), String> {
        frame(ctx, app, vec![]);
        frame(ctx, app, vec![]);
        let pos = app
            .icon_rects()
            .get(id)
            .map(|rect| rect.center())
            .ok_or_else(|| format!("icon {id} was not published"))?;
        for pressed in [true, false] {
            frame(
                ctx,
                app,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
        }
        Ok(())
    }

    /// Symbol draft from the library editor, cloned for tests.
    ///
    /// # Rules
    /// - Returns Err if no draft is open.
    /// - Returns Err if the draft is a footprint.
    ///
    /// # Dependencies
    /// - crates/library/src/lib.rs (SymbolDefinition)
    ///
    /// # Do not
    /// - Use this to modify the draft; it returns a reference.
    pub(crate) fn draft_symbol(app: &App) -> Result<SymbolDefinition, String> {
        app.library
            .editor
            .draft
            .as_ref()
            .map(|draft| match draft {
                Draft::Symbol(def) => Ok((**def).clone()),
                Draft::Footprint(_) => Err("the draft is a footprint".to_string()),
            })
            .unwrap_or_else(|| Err("there is no draft".to_string()))
    }
    /// Fresh library editor test setup for a symbol or footprint kind.
    ///
    /// # Rules
    /// - The app starts with no draft open.
    /// - The library editor page is opened automatically.
    ///
    /// # Dependencies
    /// - crates/mcp/src/lib.rs (SharedSession)
    /// - crates/ui-egui/src/authoring.rs (open_page)
    ///
    /// # Do not
    /// - Reuse the returned session across multiple tests.
    pub(crate) fn editor(
        kind: &str,
    ) -> Result<(pcbcraft_mcp::SharedSession, App, egui::Context), String> {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = crate::e2e::support::create_app(
            shared.clone(),
            Preferences::default(),
            None,
            Some(kind),
        );
        app.refresh();
        // The Library tab has more chrome than the old page: give the editor a tall screen.
        crate::e2e::support::TALL_SCREEN.with(|tall| tall.set(true));
        Ok((shared, app, egui::Context::default()))
    }
    #[test]
    fn adding_pins_in_the_editor_then_saving_reaches_the_project_numbered_in_order()
    -> Result<(), String> {
        let (shared, mut app, ctx) = editor("symbol-editor")?;
        tap(&ctx, &mut app, "Add pin")?;
        tap(&ctx, &mut app, "Add pin")?;
        let draft = draft_symbol(&app)?;
        assert_eq!(draft.pins.len(), 4, "two clicks add two pins");
        let numbers: Vec<&str> = draft.pins.iter().map(|p| p.number.as_str()).collect();
        assert_eq!(
            numbers,
            ["1", "2", "3", "4"],
            "new pins get the next free numbers"
        );
        tap(&ctx, &mut app, "Save")?;
        let session = shared.lock().map_err(|_| "session unavailable")?;
        assert_eq!(session.project.library.symbols[0].pins.len(), 4);
        Ok(())
    }
    #[test]
    fn adding_a_pad_to_a_new_footprint_and_saving_stores_three_pads() -> Result<(), String> {
        let (shared, mut app, ctx) = editor("footprint-editor")?;
        tap(&ctx, &mut app, "Add pad")?;
        let Some(Draft::Footprint(draft)) = app.library.editor.draft.clone() else {
            return Err("the footprint editor lost its draft".to_string());
        };
        assert_eq!(draft.pads.len(), 3, "one click adds one pad");
        assert_eq!(
            draft.pads[2].number, "3",
            "the new pad gets the next free number"
        );
        tap(&ctx, &mut app, "Save footprint to project library")?;
        let session = shared.lock().map_err(|_| "session unavailable")?;
        assert_eq!(session.project.library.footprints[0].pads.len(), 3);
        Ok(())
    }
    #[test]
    fn duplicating_the_preview_unit_copies_the_pins_into_a_second_unit() -> Result<(), String> {
        let (_shared, mut app, ctx) = editor("symbol-editor")?;
        tap(&ctx, &mut app, "Duplicate")?;
        let draft = draft_symbol(&app)?;
        assert_eq!(draft.pins.len(), 4, "the unit copy doubles the pins");
        assert!(
            draft.pins.iter().any(|p| p.unit == 2),
            "the copies live in a new unit"
        );
        assert_eq!(
            app.library.preview_unit, 2,
            "the preview follows the new unit"
        );
        Ok(())
    }
    #[test]
    fn a_polyline_grows_a_vertex_and_gives_it_back() -> Result<(), String> {
        let (_shared, mut app, ctx) = editor("symbol-editor")?;
        tap(&ctx, &mut app, "Polyline")?;
        let count = |app: &App| -> usize {
            draft_symbol(app)
                .map(|draft| {
                    draft
                        .graphics
                        .iter()
                        .filter(|g| matches!(g.primitive, Graphic::Polyline { .. }))
                        .map(|g| match &g.primitive {
                            Graphic::Polyline { points, .. } => points.len(),
                            _ => 0,
                        })
                        .sum()
                })
                .unwrap_or(0)
        };
        assert_eq!(count(&app), 3, "a fresh polyline starts with three corners");
        tap(&ctx, &mut app, "Graphic 2 · unit 1")?;
        tap(&ctx, &mut app, "Add vertex")?;
        assert_eq!(count(&app), 4, "the button appends a corner");
        tap(&ctx, &mut app, "Remove last vertex")?;
        assert_eq!(count(&app), 3, "the other button takes it back off");
        Ok(())
    }
    #[test]
    fn edit_then_remove_on_a_saved_definition_round_trip_the_project_library() -> Result<(), String>
    {
        let (shared, mut app, ctx) = editor("symbol-editor")?;
        tap(&ctx, &mut app, "Save")?;
        tap(&ctx, &mut app, "Sources")?;
        tap(&ctx, &mut app, "Edit")?;
        assert_eq!(
            draft_symbol(&app)?.name,
            "NewSymbol",
            "Edit reopens the very definition that was saved"
        );
        tap(&ctx, &mut app, "Sources")?;
        tap(&ctx, &mut app, "Remove")?;
        let session = shared.lock().map_err(|_| "session unavailable")?;
        assert!(
            session.project.library.symbols.is_empty(),
            "Remove takes the definition out of the project"
        );
        Ok(())
    }
    /// Click at a world coordinate on the library editor canvas.
    ///
    /// Converts the world coordinate to screen space and simulates a mouse
    /// click at that location. The click is snapped to the library grid.
    ///
    /// # Rules
    /// - World coordinates are in millimeters.
    /// - The canvas must be visible and the camera must be initialized.
    ///
    /// # Dependencies
    /// - crates/geom/src/lib.rs (Point)
    /// - crates/ui-egui/src/authoring.rs (frame)
    ///
    /// # Do not
    /// - Use this to test toolbar interactions; it targets the canvas.
    pub(crate) fn library_world_click(
        ctx: &egui::Context,
        app: &mut App,
        world: Point,
    ) -> Result<(), String> {
        frame(ctx, app, vec![]);
        let rect = app
            .library
            .editor
            .canvas_rect
            .ok_or("library canvas was not laid out")?;
        let at = app.library.editor.camera.screen(canvas::snap(world), rect);
        frame(ctx, app, vec![egui::Event::PointerMoved(rect.center())]);
        frame(ctx, app, vec![egui::Event::PointerMoved(at)]);
        frame(ctx, app, vec![]);
        let rect = app
            .library
            .editor
            .canvas_rect
            .ok_or("library canvas was not laid out")?;
        let pos = app.library.editor.camera.screen(canvas::snap(world), rect);
        for pressed in [true, false] {
            frame(
                ctx,
                app,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
        }
        Ok(())
    }

    /// Drag from one world coordinate to another on the library editor canvas.
    ///
    /// Simulates a mouse drag operation between two world coordinates,
    /// useful for testing object movement and selection rectangle drawing.
    ///
    /// # Rules
    /// - Both from and to coordinates are in millimeters.
    /// - The drag is snapped to the library grid at both endpoints.
    ///
    /// # Dependencies
    /// - crates/geom/src/lib.rs (Point)
    /// - crates/ui-egui/src/authoring.rs (frame)
    ///
    /// # Do not
    /// - Use this for canvas panning; it targets object interaction.
    pub(crate) fn library_world_drag(
        ctx: &egui::Context,
        app: &mut App,
        from: Point,
        to: Point,
    ) -> Result<(), String> {
        frame(ctx, app, vec![]);
        let rect = app
            .library
            .editor
            .canvas_rect
            .ok_or("library canvas was not laid out")?;
        let camera = app.library.editor.camera;
        let a = camera.screen(from, rect);
        let b = camera.screen(to, rect);
        for event in [
            egui::Event::PointerMoved(a),
            egui::Event::PointerButton {
                pos: a,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ] {
            frame(ctx, app, vec![event]);
        }
        let mid = egui::pos2((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
        for p in [mid, b] {
            frame(ctx, app, vec![egui::Event::PointerMoved(p)]);
            frame(ctx, app, vec![]);
        }
        frame(
            ctx,
            app,
            vec![egui::Event::PointerButton {
                pos: b,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        frame(ctx, app, vec![]);
        Ok(())
    }

    /// Clear all pins and graphics from the current symbol draft.
    ///
    /// Resets the symbol draft to an empty state while preserving the
    /// draft definition itself (name, reference, etc.).
    ///
    /// # Rules
    /// - Only affects symbol drafts; footprint drafts are unchanged.
    /// - Does not remove the draft; it just clears its contents.
    ///
    /// # Dependencies
    /// - crates/ui-egui/src/authoring.rs (Draft)
    ///
    /// # Do not
    /// - Call this expecting to remove the draft entirely.
    pub(crate) fn clear_symbol_draft(app: &mut App) {
        if let Some(Draft::Symbol(def)) = app.library.editor.draft.as_mut() {
            def.pins.clear();
            def.graphics.clear();
        }
    }

    /// Move the pointer over the library editor canvas without pressing buttons.
    pub(crate) fn library_world_hover(
        ctx: &egui::Context,
        app: &mut App,
        world: Point,
    ) -> Result<egui::FullOutput, String> {
        frame(ctx, app, vec![]);
        let rect = app
            .library
            .editor
            .canvas_rect
            .ok_or("library canvas was not laid out")?;
        let at = app.library.editor.camera.screen(canvas::snap(world), rect);
        Ok(frame(ctx, app, vec![egui::Event::PointerMoved(at)]))
    }

    /// Count line segments painted inside the library editor canvas this frame.
    pub(crate) fn library_canvas_line_segments(
        app: &App,
        output: &egui::FullOutput,
    ) -> Result<usize, String> {
        let rect = library_canvas_clip_rect(app)?;
        Ok(output
            .shapes
            .iter()
            .filter(|s| rect.intersects(s.clip_rect))
            .filter(|s| matches!(s.shape, egui::Shape::LineSegment { .. }))
            .count())
    }

    /// Count stroked circles painted inside the library editor canvas this frame.
    pub(crate) fn library_canvas_circle_strokes(
        app: &App,
        output: &egui::FullOutput,
    ) -> Result<usize, String> {
        let rect = library_canvas_clip_rect(app)?;
        Ok(output
            .shapes
            .iter()
            .filter(|s| rect.intersects(s.clip_rect))
            .filter(|s| {
                matches!(
                    s.shape,
                    egui::Shape::Circle(c) if c.stroke.width > 0.0
                )
            })
            .count())
    }

    /// Count open paths painted inside the library editor canvas this frame.
    pub(crate) fn library_canvas_open_paths(
        app: &App,
        output: &egui::FullOutput,
    ) -> Result<usize, String> {
        let rect = library_canvas_clip_rect(app)?;
        Ok(output
            .shapes
            .iter()
            .filter(|s| rect.intersects(s.clip_rect))
            .filter(|s| {
                matches!(
                    &s.shape,
                    egui::Shape::Path(p)
                        if !p.closed && p.points.len() >= 2 && p.stroke.width > 0.0
                )
            })
            .count())
    }

    fn library_canvas_clip_rect(app: &App) -> Result<Rect, String> {
        app.library
            .editor
            .canvas_rect
            .ok_or_else(|| "library canvas was not laid out".into())
    }

    /// Scroll the wheel over the library canvas center.
    pub(crate) fn library_canvas_wheel(
        ctx: &egui::Context,
        app: &mut App,
        delta_y: f32,
    ) -> Result<(), String> {
        frame(ctx, app, vec![]);
        let rect = app
            .library
            .editor
            .canvas_rect
            .ok_or("library canvas was not laid out")?;
        let center = rect.center();
        frame(
            ctx,
            app,
            vec![
                egui::Event::PointerMoved(center),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, delta_y),
                    phase: egui::TouchPhase::Move,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        Ok(())
    }

    /// Middle-drag across the library canvas in screen space.
    pub(crate) fn library_canvas_middle_drag(
        ctx: &egui::Context,
        app: &mut App,
        from: egui::Pos2,
        to: egui::Pos2,
    ) -> Result<(), String> {
        frame(ctx, app, vec![egui::Event::PointerMoved(from)]);
        frame(
            ctx,
            app,
            vec![egui::Event::PointerButton {
                pos: from,
                button: egui::PointerButton::Middle,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        for step in [
            from,
            egui::pos2((from.x + to.x) / 2.0, (from.y + to.y) / 2.0),
            to,
        ] {
            frame(ctx, app, vec![egui::Event::PointerMoved(step)]);
        }
        frame(
            ctx,
            app,
            vec![egui::Event::PointerButton {
                pos: to,
                button: egui::PointerButton::Middle,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        Ok(())
    }
}
