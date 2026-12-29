//! One window, shared project, tabbed workspaces. Edits use the engine exclusively.
//!
//! # Rules
//! - Every change to the project is an engine command sent through `App::run` or `App::tool_call`.
//! - New tabs, dock pages and menu items land in this file; see AGENTS.md for the `conflict:ui-egui-lib` lane.
//!
//! # Dependencies
//! - crates/engine/src/lib.rs
//! - crates/mcp/src/lib.rs
//! - crates/ui-egui/src/canvas.rs
//! - crates/ui-egui/src/authoring.rs
//! - crates/ui-egui/src/library.rs
// Desktop-only paths (disk thumbnails, background threads, saved library config) are compiled
// out of the browser build, which leaves some shared helpers unused there.
#![cfg_attr(
    target_arch = "wasm32",
    allow(dead_code, unused_imports, unused_variables)
)]
#![warn(missing_docs)]
mod a11y;
mod analyze;
mod arrange;
mod art_layer_panel;
mod artifact_rows;
mod aside;
mod assistant;
mod attachment_rows;
mod authoring;
pub mod board3d;
mod board_check;
mod board_side;
mod board_visibility;
mod bom_export;
mod bottom_sheet;
pub mod brand;
mod browser;
pub mod browser_recovery;
mod bus_entry_tool;
mod canvas;
pub mod cloud;
mod contrast;
mod cutout_edit;
mod datasheet;
mod datasheet_reader;
mod datums;
mod distributors;
mod draw_target;
mod drill_table;
mod editing;
mod fiber_laser_ui;
mod file_dialogs;
mod files_home;
mod finding_set;
pub mod fonts;
mod footprint_wizard;
mod hover_affordance;
mod icons;
mod impedance_panel;
mod keyboard_cursor;
mod keymap;
mod label_edit;
mod layer_picker;
mod layer_record_panel;
mod layer_shape_edit;
mod layer_visibility;
mod layers_tree;
mod layout_totals;
mod library;
mod library_builtin;
mod library_collection_file;
mod library_dock;
mod library_dock_led_tvs;
mod library_dock_network;
mod library_dock_part;
mod library_dock_passive;
mod library_dock_series;
mod library_drop;
mod library_online;
mod library_online_update;
mod library_quality;
mod library_rank;
mod library_workspace;
mod mcu_pin_table;
mod minimap;
mod mixed_line;
mod model_transform;
mod modifier_ui;
mod motion;
mod no_connect;
mod number_entry;
mod outline_arcs;
mod pad_tool;
mod page_part;
mod page_scope;
mod pages;
mod palette;
mod parts_table;
mod parts_table_layout;
mod parts_table_variant;
mod path_chooser;
mod placement_machine_ui;
mod plot_viewer;
mod plugins_panel;
mod pour_panel;
mod preferences;
pub mod presence_bar;
mod probe_tool;
mod project_settings;
mod project_status;
mod properties;
mod protocol_template_dialog;
mod reference_panel;
mod route_drag;
mod rule_profiles;
mod rules_dialog;
mod rules_fab;
mod schematic_port;
mod selection;
mod setup_wizard;
mod shape_preview;
mod sheet_lit;
mod sheet_rows;
mod sheet_shape_tool;
mod sheet_text_tool;
mod showcase;
mod si_findings;
mod sources;
mod sourcing_panel;
mod stack_view;
mod symbol_resize;
mod sync_notice;
#[cfg(test)]
mod target_size;
mod targets;
pub mod theme;
mod tool_modifiers;
mod toolbar;
mod tour;
mod track_round_ui;
mod track_runs;
pub mod ui_kit;
mod via_backdrill;
mod via_covering;
mod via_span;
mod via_tool;
mod wall_clock;
mod webfs;
mod wire_canvas;
mod workspace;
use crate::a11y::Named;
use egui::{Align2, Color32, FontId, Rect, Stroke, Vec2};
use pcbcraft_doc::{Id, PanelSeparation, PinRef, Project, TEMPLATES};
use pcbcraft_geom::Point;
use pcbcraft_mcp::SharedSession;
use pcbcraft_text::t;
#[cfg(test)]
use std::collections::BTreeMap;
use std::collections::HashMap;
use targets::TapButton;

/// Guidance shown when a panel section has no content yet: what belongs
/// there and the command that fills it, so a first-run user is never left
/// staring at a blank list. Each constant is a catalog key (en.json), read
/// through `empty_state`.
#[cfg(test)]
const EMPTY_SYMBOLS: &str = "empty.symbols";
const EMPTY_NETS: &str = "empty.nets";
#[cfg(test)]
const EMPTY_BOARD: &str = "empty.board";
const EMPTY_CHECKS: &str = "empty.checks";

/// Widest an entry tile on the start screen grows, in points.
const START_TILE_MAX: f32 = 520.0;

/// Width shared by every start screen tile: the column's room less a gutter,
/// capped at [`START_TILE_MAX`] so a wide window keeps one tidy column.
fn start_tile_width(available: f32) -> f32 {
    (available - 32.0).clamp(120.0, START_TILE_MAX)
}

fn start_tile_key() -> egui::Id {
    egui::Id::new("start-screen-tile-rects")
}

/// Remember a tile's rectangle for this frame so a story can compare widths.
fn record_start_tile(ctx: &egui::Context, rect: Rect) {
    ctx.data_mut(|d| {
        let mut rects: Vec<Rect> = d.get_temp(start_tile_key()).unwrap_or_default();
        rects.push(rect);
        d.insert_temp(start_tile_key(), rects);
    });
}

/// One start screen entry: a clickable tile of width `width`, the title on its
/// own line and the description below it, both wrapped to the tile.
///
/// Why: laying the description beside the title in a fixed-size button left the
/// title whatever width remained, so a long description wrapped the title one
/// letter per line. A column gives the title the whole tile.
fn start_tile(
    ui: &mut egui::Ui,
    width: f32,
    title: &str,
    description: Option<&str>,
    muted: Color32,
    tip: &str,
) -> egui::Response {
    let pad = Vec2::new(12.0, 10.0);
    let inner = width - 2.0 * pad.x;
    let centred = |text: &str, font: FontId, color: Color32| {
        let mut job = egui::text::LayoutJob::simple(text.to_owned(), font, color, inner);
        job.halign = egui::Align::Center;
        ui.painter().layout_job(job)
    };
    let mut title_font = egui::TextStyle::Button.resolve(ui.style());
    title_font.size = 16.0;
    let small_font = egui::TextStyle::Small.resolve(ui.style());
    let title_color = ui.visuals().widgets.inactive.fg_stroke.color;
    let title_galley = centred(title, title_font, title_color);
    let desc_galley = description.map(|d| centred(d, small_font, muted));
    let mut height = title_galley.size().y + 2.0 * pad.y;
    if let Some(g) = &desc_galley {
        height += g.size().y + 4.0;
    }
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(width, height.max(64.0)), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, title));
    let visuals = *ui.style().interact(&response);
    ui.painter().rect(
        rect,
        visuals.corner_radius,
        visuals.weak_bg_fill,
        visuals.bg_stroke,
        egui::StrokeKind::Inside,
    );
    let mut total = title_galley.size().y;
    if let Some(g) = &desc_galley {
        total += g.size().y + 4.0;
    }
    let mut y = rect.center().y - total / 2.0;
    let x = rect.center().x;
    let title_h = title_galley.size().y;
    let title_dx = title_galley.rect.center().x;
    ui.painter()
        .galley(egui::pos2(x - title_dx, y), title_galley, title_color);
    y += title_h + 4.0;
    if let Some(g) = desc_galley {
        let dx = g.rect.center().x;
        ui.painter().galley(egui::pos2(x - dx, y), g, muted);
    }
    record_start_tile(ui.ctx(), rect);
    response.on_hover_text(tip)
}

/// Render the empty-state line for catalog key `key` in the small muted style.
fn empty_state(ui: &mut egui::Ui, key: &str, muted: egui::Color32) {
    ui.label(
        egui::RichText::new(pcbcraft_text::lookup(key, &[]))
            .small()
            .color(muted),
    );
}

/// Help copy shown under the inspector's editable fields. Each line names
/// what the field is for and the limit the engine will enforce, so the
/// requirement is visible before the first rejected edit.
#[cfg(test)]
const FIELD_HELP_VALUE: &str = "field_help.value";
#[cfg(test)]
const FIELD_HELP_POSITION: &str = "field_help.position";
const FIELD_HELP_BOARD: &str = "field_help.board";
const FIELD_HELP_CUTOUT: &str = "field_help.cutout";

/// Show the help line for catalog key `key` under an inspector field.
fn field_help(ui: &mut egui::Ui, key: &str, muted: egui::Color32) {
    ui.label(
        egui::RichText::new(pcbcraft_text::lookup(key, &[]))
            .small()
            .color(muted)
            .weak(),
    );
}

/// Legacy static shortcut table kept for the unit test that guards catalog keys.
#[cfg(test)]
fn shortcut_rows() -> Vec<(String, String, String)> {
    vec![
        (
            "Ctrl+Z".to_string(),
            t!("shortcut.undo_the_last_action"),
            t!("shortcut.context.anywhere"),
        ),
        (
            "Ctrl+Shift+Z".to_string(),
            t!("shortcut.redo_an_undone_action"),
            t!("shortcut.context.anywhere"),
        ),
        (
            "Ctrl+Y".to_string(),
            t!("shortcut.redo_an_undone_action"),
            t!("shortcut.context.anywhere"),
        ),
        (
            "Ctrl+S".to_string(),
            t!("shortcut.save_the_design_to_its"),
            t!("shortcut.context.anywhere"),
        ),
        (
            "Ctrl+K".to_string(),
            t!("shortcut.open_the_command_palette"),
            t!("shortcut.context.anywhere"),
        ),
        (
            t!("shortcut.keys.up_down"),
            t!("shortcut.move_the_highlight_through_the"),
            t!("shortcut.context.command_palette"),
        ),
        (
            "Enter".to_string(),
            t!("shortcut.load_the_highlighted_command_then"),
            t!("shortcut.context.command_palette"),
        ),
        (
            "?".to_string(),
            t!("shortcut.show_or_hide_this_shortcut"),
            t!("shortcut.context.anywhere"),
        ),
        (
            "Ctrl+C".to_string(),
            t!("shortcut.copy_the_selected_objects_as"),
            t!("shortcut.context.canvas"),
        ),
        (
            "Ctrl+V".to_string(),
            t!("shortcut.paste_the_copied_objects_ready"),
            t!("shortcut.context.canvas"),
        ),
        (
            "Ctrl+A".to_string(),
            t!("shortcut.select_every_object_the_pick"),
            t!("shortcut.context.canvas"),
        ),
        (
            t!("shortcut.keys.shift_click"),
            t!("shortcut.add_an_object_to_the"),
            t!("shortcut.context.canvas"),
        ),
        (
            t!("shortcut.keys.ctrl_click"),
            t!("shortcut.add_or_remove_an_object"),
            t!("shortcut.context.canvas"),
        ),
        (
            t!("shortcut.keys.drag_on_empty_canvas"),
            t!("shortcut.draw_a_box_and_select"),
            t!("shortcut.context.canvas"),
        ),
        (
            "U".to_string(),
            t!("shortcut.measure_tool_click_two_points"),
            t!("shortcut.context.canvas"),
        ),
        (
            "A".to_string(),
            t!("shortcut.open_the_symbol_palette"),
            t!("shortcut.context.schematic_tab"),
        ),
        (
            "W".to_string(),
            t!("shortcut.wire_tool_click_two_pins"),
            t!("shortcut.context.schematic_tab"),
        ),
        (
            "X".to_string(),
            t!("shortcut.route_tool_click_two_pads"),
            t!("shortcut.context.pcb_tab"),
        ),
        (
            "M".to_string(),
            t!("shortcut.move_tool_drop_the_selection"),
            t!("shortcut.context.anywhere"),
        ),
        (
            "R".to_string(),
            t!("shortcut.rotate_the_hovered_or_selected"),
            t!("shortcut.context.anywhere"),
        ),
        (
            "E".to_string(),
            t!("shortcut.load_the_hovered_or_selected"),
            t!("shortcut.context.anywhere"),
        ),
        (
            "Home".to_string(),
            t!("shortcut.zoom_the_view_so_the"),
            t!("shortcut.context.anywhere"),
        ),
        (
            "Delete".to_string(),
            t!("shortcut.delete_every_selected_object"),
            t!("shortcut.context.anywhere"),
        ),
        (
            "Esc".to_string(),
            t!("shortcut.return_to_the_select_tool"),
            t!("shortcut.context.anywhere"),
        ),
        (
            t!("shortcut.keys.middle_drag"),
            t!("shortcut.pan_the_view"),
            t!("shortcut.context.canvas"),
        ),
        (
            t!("shortcut.keys.space_drag"),
            t!("shortcut.pan_the_view"),
            t!("shortcut.context.canvas"),
        ),
        (
            t!("shortcut.keys.scroll"),
            t!("shortcut.zoom_the_view"),
            t!("shortcut.context.canvas"),
        ),
    ]
}

/// The stackup roles the engine accepts, paired with the words a newcomer reads.
const STACK_ROLES: [(&str, &str); 7] = [
    ("copper", "copper"),
    ("core", "core"),
    ("prepreg", "prepreg"),
    ("soldermask", "solder mask"),
    ("silkscreen", "silk"),
    ("paste", "paste"),
    ("custom", "custom"),
];
/// One stackup preset: a name key, a help key, and the layers as name, role and thickness.
type StackShape = (
    &'static str,
    &'static str,
    &'static [(&'static str, &'static str, f64)],
);
/// One line, in plain words, describing a figure drawn on a machine layer.
fn art_shape_text(shape: &pcbcraft_doc::ArtShape) -> String {
    match shape {
        pcbcraft_doc::ArtShape::Line { start, end } => format!(
            "Line at {}, {} to {}, {}",
            start.x.round(),
            start.y.round(),
            end.x.round(),
            end.y.round()
        ),
        pcbcraft_doc::ArtShape::Rect {
            x,
            y,
            width,
            height,
            ..
        } => format!(
            "Box at {}, {} · {width:.2} × {height:.2} mm",
            x.round(),
            y.round()
        ),
        pcbcraft_doc::ArtShape::Circle { center, radius } => format!(
            "Circle at {}, {} · {:.2} mm across",
            center.x.round(),
            center.y.round(),
            radius * 2.0
        ),
        pcbcraft_doc::ArtShape::Poly { points } => {
            format!("Outline through {} points", points.len())
        }
        pcbcraft_doc::ArtShape::Text { text, .. } => format!("Prints “{text}”"),
    }
}

/// Plain words for a check code: the catalog line `check.<code>` when it exists, else the code with underscores turned into a sentence.
fn human_code(code: &str) -> String {
    let key = format!("check.{code}");
    let named = pcbcraft_text::lookup(&key, &[]);
    if named != key {
        return named;
    }
    let words = code.replace('_', " ");
    let mut chars = words.chars();
    match chars.next() {
        Some(first) => first
            .to_uppercase()
            .next()
            .into_iter()
            .chain(chars)
            .collect(),
        None => words,
    }
}
/// The plain measurements a designer can write a check about, as a catalog
/// key for the words and the token the engine stores for each.
const CUSTOM_MEASURES: [(&str, &str); 5] = [
    ("checks.measure.track_width_below", "track width below"),
    ("checks.measure.track_length_above", "track length above"),
    ("checks.measure.part_count_above", "part count above"),
    ("checks.measure.via_count_above", "via count above"),
    (
        "checks.measure.net_track_count_above",
        "net track count above",
    ),
];
/// One line in plain words for a check the designer wrote, e.g. "more than
/// 5 parts" or "wires thinner than 0.20 mm".
fn custom_measure_line(measure: &str, limit: f64) -> String {
    let n = if measure.contains("count") {
        limit as i64
    } else {
        // counts print whole; wire measures keep two decimals
        return t!(
            "checks.custom_measure_line.what_limit_mm",
            what = match measure {
                "track width below" => t!("checks.custom_measure_line.wires_thinner_than"),
                "track length above" => t!("checks.custom_measure_line.wires_longer_than"),
                other => other.to_owned(),
            },
            limit = format!("{:.2}", limit)
        );
    };
    match measure {
        "part count above" => t!("checks.custom_measure_line.more_than_n_parts", n = n),
        "via count above" => t!("checks.custom_measure_line.more_than_n_vias", n = n),
        "net track count above" => t!("checks.custom_measure_line.more_than_n_wires_on", n = n),
        other => format!("{other} {n}"),
    }
}
/// Heading for a group of findings in the review: a check the designer
/// wrote shows the name they gave it, not a code.
fn custom_heading(project: &pcbcraft_doc::Project, code: &str) -> String {
    let written = code
        .strip_prefix("custom_")
        .and_then(|rest| rest.parse::<u64>().ok())
        .and_then(|id| project.custom_checks.iter().find(|c| c.id == id))
        .map(|c| t!("checks.custom_heading.your_check_name", name = c.name));
    written.unwrap_or_else(|| human_code(code))
}
/// The words a newcomer reads for a stackup role token, or the token itself when it is unknown.
fn role_label(kind: &str) -> String {
    STACK_ROLES
        .iter()
        .find(|(token, _)| *token == kind)
        .map_or_else(|| kind.to_owned(), |(_, label)| (*label).to_owned())
}
/// The engine stackup role token for a label from [`STACK_ROLES`], or none when the label is not in that table.
fn role_token(label: &str) -> Option<&'static str> {
    STACK_ROLES
        .iter()
        .find(|(_, l)| *l == label)
        .map(|(token, _)| *token)
}

/// What the mouse and keys will do next for the active tool. The strip is
/// rendered under the toolbar so the next action is always visible instead
/// of being something the user has to remember.
fn tool_hint(tool: &Tool) -> String {
    let common = format!(" {}", t!("board.tool_hint.middle_drag_pan_scroll_zoom"));
    match tool {
        Tool::Select => t!("board.tool_hint.lmb_select_an_object_drag", common = common),
        Tool::Place(_) => t!("board.tool_hint.lmb_place_the_symbol_at", common = common),
        Tool::LibraryPlace(..) | Tool::CustomPlace(..) => {
            t!(
                "board.tool_hint.lmb_place_the_symbol_package",
                common = common
            )
        }
        Tool::Wire(None) => t!("board.tool_hint.lmb_pick_the_first_pin", common = common),
        Tool::Wire(Some(_)) => {
            t!("board.tool_hint.lmb_pick_the_second_pin", common = common)
        }
        Tool::SchematicLabel(wire_canvas::SchematicLabelKind::Local) => {
            "Click a wire or pin to place a net label.".to_string() + &common
        }
        Tool::SchematicLabel(wire_canvas::SchematicLabelKind::Power) => {
            "Click a wire or pin to place a power symbol.".to_string() + &common
        }
        Tool::Bus => {
            "Click two or more points for the bus path, then name it.".to_string() + &common
        }
        Tool::BusEntry => {
            "Click a bus wire to tap a member off it. Keep clicking to tap more.".to_string()
                + &common
        }
        Tool::Route(None) => t!("board.tool_hint.route_drag", common = common),
        Tool::Route(Some(_)) => {
            t!("board.tool_hint.lmb_pick_the_second_pad", common = common)
        }
        Tool::Move => t!(
            "board.tool_hint.lmb_drop_the_selected_object",
            common = common
        ),
        Tool::Cutout => t!(
            "board.tool_hint.lmb_place_a_circular_cutout",
            common = common
        ),
        Tool::Hole => t!("board.tool_hint.lmb_drill_a_mounting_hole", common = common),
        Tool::Keepout => t!("board.tool_hint.lmb_drag_a_keepout", common = common),
        Tool::NoConnect => {
            t!("board.tool_hint.lmb_click_a_pin_to", common = common)
        }
        Tool::Fiducial => t!(
            "board.tool_hint.lmb_place_an_assembly_mark",
            common = common
        ),
        Tool::DrawLayer => {
            t!("board.tool_hint.lmb_place_the_shape_on", common = common)
        }
        Tool::Measure => {
            t!("board.tool_hint.lmb_click_two_points_to", common = common)
        }
        Tool::Probe => t!("probe.tool_hint", common = common),
        Tool::Via => t!("board.tool_hint.lmb_via", common = common),
        Tool::Port => t!("schematic.port.tool_hint", common = common),
        Tool::Pad => t!("board.tool_hint.lmb_place_a_pad", common = common),
        Tool::SheetText => t!("board.tool_hint.lmb_place_sheet_text", common = common),
        Tool::SheetShape(kind) => t!(
            "board.tool_hint.lmb_place_sheet_shape",
            name = kind.name(),
            common = common
        ),
    }
}

/// Move the palette highlight by `delta` rows, wrapping around the ends so
/// the list behaves like a ring; an empty list always lands on row 0 and a
/// stale index (after the filter shrinks the list) is pulled back in range.
fn step_index(current: usize, count: usize, delta: isize) -> usize {
    if count == 0 {
        return 0;
    }
    let base = current.min(count - 1) as isize;
    (base + delta).rem_euclid(count as isize) as usize
}

/// Case-insensitive subsequence match: every character of the query must
/// appear, in order, somewhere in the text.
fn fuzzy_match(query: &str, text: &str) -> bool {
    let mut text = text.chars();
    query
        .chars()
        .all(|q| text.any(|t| t.eq_ignore_ascii_case(&q)))
}

/// A starter parameters object for a command: every required parameter gets
/// a plausible sample value taken from its own schema (the schema default,
/// the first listed option, the schema minimum, or a neutral stand-in), so
/// picking a command in the palette immediately shows the shape its
/// parameters must have; optional parameters are left out to be added.
fn params_template(spec: &pcbcraft_engine::CommandSpec) -> String {
    template_object(&spec.input_schema).to_string()
}

/// One line per required parameter of a command, read from the command's own
/// schema: the parameter name, the shape it accepts (type, bounds, options)
/// and the schema's own description. The palette shows this under the search
/// row so the parameters are explained before a command is ever refused.
fn param_help(spec: &pcbcraft_engine::CommandSpec) -> Vec<String> {
    let schema = &spec.input_schema;
    let properties = schema.get("properties").cloned().unwrap_or(Value::Null);
    schema
        .get("required")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(Value::as_str)
                .filter_map(|key| {
                    properties.get(key).map(|field| {
                        let mut line = format!("{key} ({}):", type_note(field));
                        match field.get("description").and_then(Value::as_str) {
                            Some(text) => line.push_str(&format!(" {text}")),
                            None => line.push_str(&format!(" {}", t!("rules.param_help.required"))),
                        }
                        line
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Plain-words shape of one schema field: the listed options when there are
/// any, otherwise the type with the bounds the schema states.
fn type_note(field: &Value) -> String {
    if let Some(options) = field.get("enum").and_then(Value::as_array) {
        let names: Vec<String> = options
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect();
        if !names.is_empty() {
            return t!(
                "schematic.type_note.one_of_list",
                list = names.join(&format!(" {} ", t!("schematic.type_note.or")))
            );
        }
    }
    match field.get("type").and_then(Value::as_str) {
        Some("integer") | Some("number") => {
            let min = field
                .get("minimum")
                .or_else(|| field.get("exclusiveMinimum"))
                .and_then(Value::as_f64);
            let max = field.get("maximum").and_then(Value::as_f64);
            match (min, max) {
                (Some(lo), Some(hi)) => t!("schematic.type_note.number_lo_to_hi", lo = lo, hi = hi),
                (Some(lo), None) => t!("schematic.type_note.number_from_lo", lo = lo),
                (None, Some(hi)) => t!("schematic.type_note.number_up_to_hi", hi = hi),
                (None, None) => t!("schematic.type_note.number"),
            }
        }
        Some("string") => t!("schematic.type_note.text"),
        Some("boolean") => t!("schematic.type_note.true_or_false"),
        Some("array") => t!("schematic.type_note.list"),
        Some("object") => t!("schematic.type_note.object"),
        _ => t!("schematic.type_note.value"),
    }
}

/// A JSON object of sample values for every required property in a command schema.
fn template_object(schema: &Value) -> Value {
    let properties = schema.get("properties").cloned().unwrap_or(Value::Null);
    let keys: Vec<String> = schema
        .get("required")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let mut object = serde_json::Map::new();
    for key in keys {
        if let Some(field) = properties.get(&key) {
            object.insert(key, sample_value(field));
        }
    }
    Value::Object(object)
}

/// One sample JSON value from a schema: the default, the first enum option, a bound, or a nested template.
fn sample_value(schema: &Value) -> Value {
    if let Some(default) = schema.get("default") {
        return default.clone();
    }
    if let Some(options) = schema.get("enum").and_then(Value::as_array)
        && let Some(first) = options.first()
    {
        return first.clone();
    }
    match schema.get("type").and_then(Value::as_str) {
        Some("integer") => schema.get("minimum").cloned().unwrap_or(json!(1)),
        Some("number") => schema.get("minimum").cloned().unwrap_or(json!(0.0)),
        Some("boolean") => json!(false),
        Some("string") => json!(""),
        Some("array") => {
            let count = schema
                .get("minItems")
                .and_then(Value::as_u64)
                .unwrap_or(2)
                .clamp(2, 8);
            let item = schema
                .get("items")
                .map(sample_value)
                .unwrap_or(json!([0.0, 0.0]));
            Value::Array(vec![item; count as usize])
        }
        _ => {
            if schema.get("properties").is_some() {
                template_object(schema)
            } else {
                json!("")
            }
        }
    }
}

/// The catalog key that stands for one engine refusal: `error.` plus the
/// refusal's words in lowercase, joined by underscores and cut at 60 characters.
fn refusal_key(engine_text: &str) -> String {
    let words: Vec<String> = engine_text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect();
    let joined = words.join("_");
    let cut: String = joined.chars().take(60).collect();
    format!("error.{cut}")
}

/// What the status strip shows for an engine refusal. The engine text is API
/// text and stays English; a language that carries an `error.*` line for it
/// shows that line instead, and every other refusal (or the same words with
/// other spelling) falls back to the engine text unchanged.
fn refusal_text(engine_text: &str) -> String {
    let key = refusal_key(engine_text);
    let known = pcbcraft_text::Catalog::english();
    if known.defines(&key) && known.get(&key) == engine_text {
        pcbcraft_text::lookup_known(&key).unwrap_or_else(|| engine_text.to_owned())
    } else {
        engine_text.to_owned()
    }
}

/// Hover text for a control that runs an engine command: the command
/// registry description is the single source of truth for what the control
/// does, so the UI explanation and the command documentation never drift.
/// A `command.<id>.tip` line in the catalog overrides it per language.
fn command_tip(id: &str) -> String {
    let key = format!("command.{id}.tip");
    let translated = pcbcraft_text::lookup(&key, &[]);
    if translated != key {
        return translated;
    }
    pcbcraft_engine::commands()
        .into_iter()
        .find(|spec| spec.id == id)
        .map_or_else(
            || t!("command.unmapped.tip"),
            |spec| spec.description.to_string(),
        )
}
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// The main workspaces shown as tabs in the one window.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Tab {
    Files,
    Schematic,
    Pcb,
    Board3d,
    Analyze,
    Rules,
    Settings,
    PlotFiles,
    Library,
}

/// A View menu entry that switches tabs or opens the Findings sheet.
enum ViewMenuAct {
    Tab(Tab),
    Findings,
}

/// Rejects `--tab` values that no longer map to a page.
///
/// # Rules
/// Findings live in the bottom sheet; use `--tab pcb` with `--sheet` instead of `--tab checks`.
/// `App::create` still maps `checks` to Layout with the Findings sheet for non-CLI launchers.
pub fn reject_retired_startup_tab(tab: Option<&str>) -> Result<(), String> {
    if tab == Some("checks") {
        return Err(
            "the checks page is gone: open Layout and use --sheet for the Findings panel".into(),
        );
    }
    Ok(())
}

/// What the board canvas draws at each pad centre.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Default)]
enum PadLabels {
    /// The pad's own number, the default assembly view.
    #[default]
    Number,
    /// The net the pad sits on, blank for unconnected pads.
    Net,
    /// Nothing, for a clean copper picture.
    Off,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CompareKind {
    Added,
    Changed,
}

/// True when `key` is a printable character key (letter, digit or punctuation)
/// that WCAG 2.1.4 allows turning off when pressed without Ctrl or Alt.
fn is_character_shortcut_key(key: egui::Key) -> bool {
    matches!(
        key,
        egui::Key::A
            | egui::Key::B
            | egui::Key::C
            | egui::Key::D
            | egui::Key::E
            | egui::Key::F
            | egui::Key::G
            | egui::Key::H
            | egui::Key::I
            | egui::Key::J
            | egui::Key::K
            | egui::Key::L
            | egui::Key::M
            | egui::Key::N
            | egui::Key::O
            | egui::Key::P
            | egui::Key::Q
            | egui::Key::R
            | egui::Key::S
            | egui::Key::T
            | egui::Key::U
            | egui::Key::V
            | egui::Key::W
            | egui::Key::X
            | egui::Key::Y
            | egui::Key::Z
            | egui::Key::Num0
            | egui::Key::Num1
            | egui::Key::Num2
            | egui::Key::Num3
            | egui::Key::Num4
            | egui::Key::Num5
            | egui::Key::Num6
            | egui::Key::Num7
            | egui::Key::Num8
            | egui::Key::Num9
            | egui::Key::Slash
            | egui::Key::OpenBracket
            | egui::Key::CloseBracket
            | egui::Key::Period
            | egui::Key::Comma
            | egui::Key::Semicolon
            | egui::Key::Quote
            | egui::Key::Backtick
            | egui::Key::Minus
            | egui::Key::Plus
            | egui::Key::Equals
            | egui::Key::Backslash
            | egui::Key::IntlBackslash
            | egui::Key::Questionmark
            | egui::Key::Colon
            | egui::Key::Pipe
            | egui::Key::Exclamationmark
            | egui::Key::OpenCurlyBracket
            | egui::Key::CloseCurlyBracket
    )
}

/// Saved window and tool choices that belong to the person, not to a project.
///
/// # Rules
/// - Keys for model connections stay in the system keychain; this struct never stores them.
/// - Added fields take serde defaults. `dark`, `grid`, `accent` and `pad_labels` must be present.
///
/// # Dependencies
/// - crates/ui-egui/src/keymap.rs
/// - crates/ui-egui/src/preferences/mod.rs
#[derive(Clone, Serialize, Deserialize)]
struct Preferences {
    dark: bool,
    grid: bool,
    accent: [u8; 3],
    pad_labels: PadLabels,
    #[serde(default)]
    hidden_layers: Vec<String>,
    /// Vertical split in the right aside: fraction for the Layers tree (top).
    #[serde(default = "default_aside_split")]
    aside_split: f32,
    /// Lower right-aside tab: 0 = Properties, 1 = Assistant.
    #[serde(default)]
    aside_lower_tab: u8,
    /// Left aside tab: 0 = Layers tree, 1 = Library.
    #[serde(default)]
    left_tab: u8,
    /// Library cards the person starred, by card key.
    #[serde(default)]
    library_favourites: Vec<String>,
    /// When on, placing an open-library part also fetches its 3D model into the local cache.
    #[serde(default)]
    fetch_open_library_3d: bool,
    /// Region layout per workspace id; missing means the workspace default.
    #[serde(default)]
    layouts: std::collections::BTreeMap<String, workspace::RegionLayout>,
    /// Language tag of the text catalog, or `system` to follow the computer.
    #[serde(default = "default_language")]
    language: String,
    /// The last exports and imports with the options they used, newest first.
    #[serde(default)]
    recent_files: file_dialogs::Recents,
    /// Projects kept at the top of the Files page, by path.
    #[serde(default)]
    pinned_projects: Vec<String>,
    /// When each project was last opened or saved here, seconds since 1970, by path.
    #[serde(default)]
    project_opened: std::collections::BTreeMap<String, u64>,
    /// Turn off fades, collapses and glided zoom. Dragging is unaffected.
    #[serde(default)]
    reduced_motion: bool,
    /// Minimap look per tab (`layout`, `schematic`): pinned, width, opacity, position.
    #[serde(default)]
    minimap: std::collections::BTreeMap<String, minimap::MapPrefs>,
    /// Interface scale, 0.75 to 2.0; 1.0 is normal size.
    #[serde(default = "default_ui_scale")]
    ui_scale: f32,
    /// Cut routed corners at 45 degrees; off allows right-angle corners.
    #[serde(default = "default_true")]
    chamfer_corners: bool,
    /// Let a new route push other nets' tracks aside; needs chamfered corners.
    #[serde(default)]
    route_shove: bool,
    /// Allow single-letter tool shortcuts without Ctrl/Cmd (WCAG 2.1.4).
    #[serde(default = "default_true")]
    single_key_shortcuts: bool,
    /// Show the Assistant tab and its shortcut; off starts nothing.
    #[serde(default = "default_true")]
    assistant_enabled: bool,
    /// Saved model connections. Keys are never kept here, only in the system keychain.
    #[serde(default)]
    assistant_connections: Vec<pcbcraft_assistant::Connection>,
    /// Id of the connection used by default.
    #[serde(default)]
    assistant_default: String,
    /// What the assistant may do without asking.
    #[serde(default)]
    assistant_mode: pcbcraft_assistant::Mode,
    /// Per-connection override of the mode, by connection id.
    #[serde(default)]
    assistant_modes: std::collections::BTreeMap<String, pcbcraft_assistant::Mode>,
    /// Tool keys the user chose to always allow, by connection id.
    #[serde(default)]
    assistant_always_allow: std::collections::BTreeMap<String, Vec<String>>,
    /// Changes one message may make before the model is told to stop.
    #[serde(default = "default_turn_limit")]
    assistant_turn_limit: u32,
    #[serde(default = "default_keymap_profile")]
    active_keymap_profile: String,
    #[serde(default = "default_keymap_profiles")]
    keymap_profiles: HashMap<String, keymap::Keymap>,
    /// Remapped tool modifiers and tool hotkeys; empty means classic defaults.
    #[serde(default)]
    modifiers: tool_modifiers::Bindings,
    /// After the design setup wizard is finished or skipped, do not open it on every new design.
    #[serde(default)]
    setup_wizard_seen: bool,
    /// When off, no tour chip or first-launch card appears without an explicit ask.
    #[serde(default = "default_true")]
    offer_tours: bool,
    /// Per-tour progress (per browser profile on the web build).
    #[serde(default)]
    tour_progress: std::collections::BTreeMap<String, tour::state::TourRecord>,
    /// Set once any first-launch tour card has been shown or dismissed.
    #[serde(default)]
    tour_first_launch_done: bool,
    /// Follow the computer's light or dark setting instead of `dark`.
    #[serde(default)]
    theme_system: bool,
    /// Unit new projects start in: `mm`, `mil` or `inch`.
    #[serde(default = "default_units")]
    default_units: String,
    /// Schematic snap grid for new projects, millimetres.
    #[serde(default = "default_grid_mm")]
    default_grid_mm: f32,
    /// Layout snap grid for new projects, millimetres.
    #[serde(default = "default_board_grid_mm")]
    board_grid_mm: f32,
    /// How numbers are grouped: 0 is 1,234.5, 1 is 1.234,5 and 2 is 1 234.5.
    #[serde(default)]
    number_format: u8,
    /// Library sources switched off in Preferences, by name (`built_in`, `project`,
    /// `installed`, `online`).
    #[serde(default)]
    library_sources_off: Vec<String>,
    /// Local folder scanned for data-only plugin manifests (one subfolder per plugin).
    #[serde(default)]
    plugin_root: String,
    /// Show vendor and marketplace features; off hides every such control.
    #[serde(default)]
    vendor_integrations_enabled: bool,
}
fn default_units() -> String {
    "mm".into()
}
fn default_grid_mm() -> f32 {
    1.27
}
fn default_board_grid_mm() -> f32 {
    0.5
}
fn default_keymap_profile() -> String {
    "Default".into()
}
fn default_keymap_profiles() -> HashMap<String, keymap::Keymap> {
    let mut map = HashMap::new();
    map.insert("Default".into(), keymap::Keymap::default_bindings());
    map
}
fn default_language() -> String {
    pcbcraft_text::SYSTEM.into()
}
fn default_turn_limit() -> u32 {
    pcbcraft_assistant::DEFAULT_TURN_LIMIT
}
fn default_ui_scale() -> f32 {
    a11y::DEFAULT_UI_SCALE
}
/// Default right-aside split: 0.45 of the height for the upper pane.
fn default_aside_split() -> f32 {
    0.45
}
/// Serde default for flags that start on.
fn default_true() -> bool {
    true
}
/// Factory settings for a first run, including dark theme, millimetre units and chamfered corners.
impl Default for Preferences {
    fn default() -> Self {
        Self {
            dark: true,
            grid: true,
            accent: [227, 154, 91],
            pad_labels: PadLabels::Number,
            hidden_layers: Vec::new(),
            aside_split: default_aside_split(),
            aside_lower_tab: 0,
            left_tab: 0,
            library_favourites: Vec::new(),
            fetch_open_library_3d: false,
            layouts: std::collections::BTreeMap::new(),
            language: default_language(),
            recent_files: Default::default(),
            pinned_projects: Vec::new(),
            project_opened: Default::default(),
            reduced_motion: motion::os_prefers_reduced_motion(),
            minimap: Default::default(),
            ui_scale: a11y::DEFAULT_UI_SCALE,
            chamfer_corners: true,
            route_shove: false,
            single_key_shortcuts: true,
            assistant_enabled: true,
            assistant_connections: Vec::new(),
            assistant_default: String::new(),
            assistant_mode: pcbcraft_assistant::Mode::Ask,
            assistant_modes: Default::default(),
            assistant_always_allow: Default::default(),
            assistant_turn_limit: default_turn_limit(),
            active_keymap_profile: default_keymap_profile(),
            keymap_profiles: default_keymap_profiles(),
            modifiers: Default::default(),
            setup_wizard_seen: false,
            offer_tours: true,
            tour_progress: std::collections::BTreeMap::new(),
            tour_first_launch_done: false,
            theme_system: false,
            default_units: default_units(),
            default_grid_mm: default_grid_mm(),
            board_grid_mm: default_board_grid_mm(),
            number_format: 0,
            library_sources_off: Vec::new(),
            plugin_root: String::new(),
            vendor_integrations_enabled: false,
        }
    }
}
impl Preferences {
    fn active_keymap(&self) -> &keymap::Keymap {
        if let Some(map) = self.keymap_profiles.get(&self.active_keymap_profile) {
            return map;
        }
        if let Some(map) = self.keymap_profiles.get("Default") {
            return map;
        }
        if let Some(map) = self.keymap_profiles.values().next() {
            return map;
        }
        static FALLBACK: std::sync::OnceLock<keymap::Keymap> = std::sync::OnceLock::new();
        FALLBACK.get_or_init(keymap::Keymap::default_bindings)
    }
    fn active_keymap_mut(&mut self) -> &mut keymap::Keymap {
        let name = if self
            .keymap_profiles
            .contains_key(&self.active_keymap_profile)
        {
            self.active_keymap_profile.clone()
        } else {
            self.active_keymap_profile = "Default".into();
            "Default".into()
        };
        self.keymap_profiles
            .entry(name)
            .or_insert_with(keymap::Keymap::default_bindings)
    }
    /// Drop stored schematic toggles that no row of the Layers tree controls any more
    /// (the Nets row used to carry the Wires eye), so an old saved entry cannot hide
    /// anything without a visible control.
    fn normalize_hidden_layers(&mut self) {
        self.hidden_layers
            .retain(|h| !matches!(h.as_str(), "Wires" | "Symbols" | "Net labels" | "Graphics"));
    }
    fn normalize_keymaps(&mut self) {
        if self.keymap_profiles.is_empty() {
            self.keymap_profiles
                .insert("Default".into(), keymap::Keymap::default_bindings());
        }
        if !self.keymap_profiles.contains_key("Default") {
            self.keymap_profiles
                .insert("Default".into(), keymap::Keymap::default_bindings());
        }
        if !self
            .keymap_profiles
            .contains_key(&self.active_keymap_profile)
        {
            self.active_keymap_profile = "Default".into();
        }
        for map in self.keymap_profiles.values_mut() {
            map.sanitize();
        }
    }
}

/// Pair name, coupling gap, both routed lengths and their skew for a net that
/// belongs to a declared differential pair; nothing for any other net.
fn pair_rows(project: &Project, net: Id) -> Vec<(String, String)> {
    let Some(pair) = project
        .board
        .diff_pairs
        .iter()
        .find(|d| d.net_p == net || d.net_n == net)
    else {
        return vec![];
    };
    let length = |n: Id| -> f64 {
        project
            .board
            .tracks
            .iter()
            .filter(|t| t.net == n)
            .map(track_length)
            .sum()
    };
    let (lp, ln) = (length(pair.net_p), length(pair.net_n));
    vec![
        ("Pair".into(), format!("{} · routed together", pair.name)),
        (
            "Pair gap".into(),
            format!("{:.3} mm between the two sides", pair.gap),
        ),
        (
            "Pair lengths".into(),
            format!(
                "{} {:.2} mm · {} {:.2} mm",
                project.net_name(pair.net_p),
                lp,
                project.net_name(pair.net_n),
                ln
            ),
        ),
        (
            "Pair skew".into(),
            format!("{:.2} mm apart", (lp - ln).abs()),
        ),
    ]
}
/// The copper length of a track segment in millimetres, following the bow
/// of an arc when the segment carries one.
fn track_length(track: &pcbcraft_doc::Track) -> f64 {
    let straight =
        ((track.end.x - track.start.x).powi(2) + (track.end.y - track.start.y).powi(2)).sqrt();
    let Some(mid) = track.arc else {
        return straight;
    };
    let (sx, sy) = (track.start.x, track.start.y);
    let (ex, ey) = (track.end.x, track.end.y);
    let d = 2.0 * (sx * (ey - mid.y) + ex * (mid.y - sy) + mid.x * (sy - ey));
    if d.abs() < 1e-12 {
        return straight;
    }
    let s2 = sx * sx + sy * sy;
    let e2 = ex * ex + ey * ey;
    let m2 = mid.x * mid.x + mid.y * mid.y;
    let ux = (s2 * (ey - mid.y) + e2 * (mid.y - sy) + m2 * (sy - ey)) / d;
    let uy = (s2 * (mid.x - ex) + e2 * (sx - mid.x) + m2 * (ex - sx)) / d;
    let radius = ((sx - ux).powi(2) + (sy - uy).powi(2)).sqrt();
    let angle = |x: f64, y: f64| (y - uy).atan2(x - ux);
    let wrap = |mut a: f64| {
        while a > std::f64::consts::PI {
            a -= std::f64::consts::TAU;
        }
        while a < -std::f64::consts::PI {
            a += std::f64::consts::TAU;
        }
        a
    };
    radius
        * (wrap(angle(mid.x, mid.y) - angle(sx, sy)).abs()
            + wrap(angle(ex, ey) - angle(mid.x, mid.y)).abs())
}

/// A held-off renumbering: the letter filter and the planned old/new pairs.
type RenumberPlan = (Option<String>, Vec<(String, String)>);
/// The canvas tool that owns the next pointer and key actions.
#[derive(Clone, Debug)]
enum Tool {
    Select,
    Place(String),
    LibraryPlace(String, String, Box<pcbcraft_library::SymbolDefinition>),
    CustomPlace(String, Box<pcbcraft_library::SymbolDefinition>),
    Wire(Option<PinRef>),
    SchematicLabel(wire_canvas::SchematicLabelKind),
    Bus,
    BusEntry,
    /// The end already picked, which is a pad or a via.
    Route(Option<route_drag::RouteEnd>),
    Move,
    Cutout,
    Hole,
    Keepout,
    NoConnect,
    Fiducial,
    DrawLayer,
    Measure,
    /// Put a virtual probe on a net or pin of the schematic.
    Probe,
    Via,
    Port,
    Pad,
    SheetShape(sheet_shape_tool::SheetShapeKind),
    SheetText,
}
/// The figure the machine-layer draw tool places next.
#[derive(Clone, Copy, PartialEq, Default)]
enum DrawShape {
    #[default]
    Line,
    Rect,
    Circle,
    Poly,
    Words,
}
/// The 2D view transform: pan, zoom, a left-right mirror and quarter turns.
///
/// Every painter and pointer lookup goes through [`Camera::screen`] and
/// [`Camera::world`], so drawing and picking cannot disagree.
///
/// # Rules
/// - Order: shift to the centre, mirror x, lift y when `up` is set, turn by
///   `turns` quarters, then scale. `turns` is always 0 to 3.
/// - The board view sets `up`: world +y points up. The schematic keeps y down.
///
/// # Do not
/// - Offset the centre by screen amounts; use [`Camera::pan_screen`].
#[derive(Clone, Copy)]
struct Camera {
    center: Point,
    zoom: f32,
    /// Look at the board from the other side: screen x runs the other way.
    mirror: bool,
    /// Quarter turns: clockwise on the schematic, counter-clockwise on the board view.
    turns: u8,
    /// World +y points up the screen (the board view). Off, y runs down.
    up: bool,
}
impl Camera {
    /// A zoom-free offset taken through the mirror and the turns.
    fn turn(self, dx: f64, dy: f64) -> (f64, f64) {
        let (mut x, mut y) = (
            if self.mirror { -dx } else { dx },
            if self.up { -dy } else { dy },
        );
        for _ in 0..(self.turns % 4) {
            if self.up {
                (x, y) = (y, -x);
            } else {
                (x, y) = (-y, x);
            }
        }
        (x, y)
    }
    /// The inverse of [`Camera::turn`].
    fn unturn(self, dx: f64, dy: f64) -> (f64, f64) {
        let (mut x, mut y) = (dx, dy);
        for _ in 0..(self.turns % 4) {
            if self.up {
                (x, y) = (-y, x);
            } else {
                (x, y) = (y, -x);
            }
        }
        (
            if self.mirror { -x } else { x },
            if self.up { -y } else { y },
        )
    }
    /// Maps a world point onto the canvas rectangle after pan, zoom, mirror and turns.
    fn screen(self, p: Point, rect: Rect) -> egui::Pos2 {
        let (x, y) = self.turn(p.x - self.center.x, p.y - self.center.y);
        rect.center() + Vec2::new(x as f32 * self.zoom, y as f32 * self.zoom)
    }
    /// Maps a canvas pixel back to world coordinates; inverse of [`Camera::screen`].
    ///
    /// # Rules
    /// - Uses the same pan, zoom, mirror and quarter turns as painting and picking.
    fn world(self, p: egui::Pos2, rect: Rect) -> Point {
        let z = self.zoom as f64;
        let (x, y) = self.unturn(
            (p.x - rect.center().x) as f64 / z,
            (p.y - rect.center().y) as f64 / z,
        );
        Point::new(self.center.x + x, self.center.y + y)
    }
    /// Move the picture by a screen amount, so a drag follows the pointer.
    fn pan_screen(&mut self, d: Vec2) {
        let z = self.zoom as f64;
        let (x, y) = self.unturn(d.x as f64 / z, d.y as f64 / z);
        self.center = self.center.offset(Point::new(-x, -y));
    }
    /// The on-screen angle (egui: clockwise, radians) of text whose baseline
    /// runs along world angle `world` (radians, from +x toward +y). Mirrored
    /// views keep the text readable instead of reversing it.
    fn text_angle(self, world: f64) -> f32 {
        let (dx, dy) = self.turn(world.cos(), world.sin());
        let screen = dy.atan2(dx) as f32;
        let flipped = screen + std::f32::consts::PI;
        match (self.mirror, flipped > std::f32::consts::PI) {
            (false, _) => screen,
            (true, false) => flipped,
            (true, true) => flipped - std::f32::consts::TAU,
        }
    }
    /// Where world +x and +y point on screen, as unit vectors.
    fn axes(self) -> (Vec2, Vec2) {
        let (ax, ay) = self.turn(1.0, 0.0);
        let (bx, by) = self.turn(0.0, 1.0);
        (
            Vec2::new(ax as f32, ay as f32),
            Vec2::new(bx as f32, by as f32),
        )
    }
}
pub use assistant::Host;
pub use motion::{
    ReducedMotionReaderGuard, clear_reduced_motion_reader, reduced_motion_reader_scope,
    set_reduced_motion_reader,
};
/// The application window: one shared project, tabs, tools and inspectors.
///
/// # Rules
/// - Project edits go through `App::run` or `App::tool_call`; see the file header.
///
/// # Dependencies
/// - crates/engine/src/lib.rs
/// - crates/mcp/src/lib.rs
/// - crates/ui-egui/src/workspace.rs
pub struct App {
    session: SharedSession,
    assistant: assistant::State,
    project: Project,
    revision: u64,
    checks: Value,
    tab: Tab,
    tool: Tool,
    selected: Option<Id>,
    /// The one selection value; `selected` and `tree.selected_key` project it (`selection.rs`).
    subject: selection::Selection,
    /// The pair `(selected, selected_key)` last projected from `subject`.
    subject_seen: (Option<Id>, Option<String>),
    edit: editing::EditState,
    view3d: board3d::View3d,
    highlight_net: Option<Id>,
    selected_unit: u32,
    route_layer: pcbcraft_doc::Layer,
    /// What the drawing tools draw on; the Layers tree, toolbar and status bar share it.
    target: draw_target::Target,
    /// How strongly each layer is painted this frame; see `stack_view.rs`.
    stack: stack_view::StackView,
    preferences: Preferences,
    /// Text for the language chosen in Settings.
    catalog: std::sync::Arc<pcbcraft_text::Catalog>,
    /// Embedded in-app tour definitions (#769).
    #[allow(dead_code)]
    tours: tour::data::Doc,
    recent_designs: Vec<String>,
    /// The Files workspace: page, selection, pictures of recent projects.
    files_home: files_home::State,
    home_open: bool,
    home_path_focus: bool,
    /// The unified Layers tree view state (left aside).
    tree: layers_tree::TreeView,
    focus_layer: Option<String>,
    /// Tree path of the layer row that is picked and lit on the canvas; the rest dims.
    layer_lit: Option<String>,
    make_dir: String,
    plugins_ui: plugins_panel::State,
    rule_draft: Option<(pcbcraft_doc::Id, f64, f64)>,
    class_pick: Option<String>,
    build_note: Option<(String, String)>,
    build_pick: Option<String>,
    swap_pick: Option<String>,
    swap_name: String,
    hole_diameter: f64,
    pad_draft: pad_tool::PadFields,
    via_tool: via_tool::ViaToolOptions,
    art_layer: Option<Id>,
    art_shape: DrawShape,
    art_start: Option<Point>,
    sheet_shape_start: Option<Point>,
    sheet_shape_points: Vec<Point>,
    art_points: Vec<Point>,
    art_text: String,
    hole_edit: Option<(Id, f64)>,
    datum_ui: datums::DatumUi,
    fiducial_diameter: f64,
    fiducial_edit: Option<(Id, f64, bool)>,
    renumber_prefix: Option<String>,
    track_width: f64,
    chamfer_size: f64,
    impedance_ui: impedance_panel::ImpedanceUi,
    /// Last signal-integrity finding opened from the sheet, for overlays and Properties.
    si_focus: Option<si_findings::SiFocus>,
    /// Project path when `si_focus` was set; overlays clear when the path changes.
    si_focus_path: String,
    /// Skips clearing `si_focus` while `focus_signal_integrity_finding` selects a track.
    si_focus_guard: bool,
    stitch_spacing: f64,
    pair_a: Id,
    pair_b: Id,
    pair_clearance: f64,
    dp_name: String,
    dp_p: Id,
    dp_n: Id,
    dp_gap: f64,
    area_x: f64,
    area_y: f64,
    area_w: f64,
    area_h: f64,
    area_gap: f64,
    area_limited: bool,
    pours: pour_panel::PourState,
    area_height: f64,
    label_text: String,
    label_x: f64,
    label_y: f64,
    label_size: f64,
    label_front: bool,
    cut_x: f64,
    cut_y: f64,
    cut_r: f64,
    pour_x: f64,
    pour_y: f64,
    pour_w: f64,
    pour_h: f64,
    pour_net: Id,
    teardrop_depth: f64,
    /// Draft name, measure, limit and volume for a check of your own.
    custom_name: String,
    custom_measure: usize,
    custom_limit: f64,
    custom_loud: bool,
    panel_enabled: bool,
    panel_columns: usize,
    panel_rows: usize,
    panel_gap: f64,
    panel_rail: f64,
    panel_separation: String,
    panel_tab_channel: f64,
    panel_plan: Value,
    renumber_plan: Option<RenumberPlan>,
    stack_name: String,
    stack_kind: String,
    stack_thickness: f64,
    stack_edit: Option<(String, String, f64)>,
    /// The File > Project settings dialog.
    project_settings: project_settings::State,
    /// The Edit > Preferences dialog.
    prefs_ui: preferences::State,
    /// Board checks running away from the frame (see `board_check`).
    board_check: Option<board_check::Pending>,
    /// While set, a refresh that would run the board checks from scratch starts a worker.
    defer_checks: bool,
    /// The window's context, to wake it when a worker is done.
    repaint: Option<egui::Context>,
    /// Optional workspace tabs the user closed; the + menu reopens them.
    closed_tabs: Vec<Tab>,
    notes_thick: f64,
    notes_er: f64,
    net_editor: Option<pcbcraft_doc::Id>,
    pin_pick: Option<String>,
    net_draft: Option<(pcbcraft_doc::Id, String)>,
    /// The power symbol the wire being drawn started on, when not on a pin.
    wire_from_port: Option<pcbcraft_doc::Label>,
    net_split_prompt: Option<properties::NetSplitPrompt>,
    net_join_prompt: Option<properties::NetJoinPrompt>,
    wire_route: Vec<Point>,
    wire_place_pending: Option<wire_canvas::WirePlacePending>,
    bus_draft: Vec<Point>,
    bus_name_prompt: Option<wire_canvas::BusNamePrompt>,
    /// The member index for the next bus entry stub; cycles up after each tap.
    bus_entry_member: usize,
    palette: bool,
    part_search: String,
    part_sources: sources::PartSources,
    distributors: distributors::Distributors,
    pending_source: Option<pcbcraft_library::sources::PartResult>,
    hidden_sets: Vec<String>,
    svg_path: String,
    part_search_focus: bool,
    /// The bottom sheet under the canvas.
    sheet: bottom_sheet::SheetState,
    parts_table: parts_table::PartsTableState,
    needs_fit: bool,
    /// The layer view a click pinned: it stays forward until unpinned.
    pinned_view: Option<draw_target::Target>,
    /// Whether the board lacks schematic changes, by revision; see `sync_notice.rs`.
    sync_behind: Option<(u64, bool)>,
    /// The project as Main lays it out, kept until the project changes. Building it clones the whole
    /// project, and a frame asks for it many times, so it is built once per change. See `page_scope.rs`.
    main_view: std::sync::Mutex<page_scope::MainViewCache>,
    /// Which pages Main has opened up; closed pages show as one part. See `page_part.rs`.
    main_open: page_part::MainOpen,
    /// The Renumber parts window, opened from the Edit menu.
    renumber_open: bool,
    /// The Rules and checks window, opened from the Edit menu.
    rules_dialog: rules_dialog::State,
    /// Apply protocol template for nets picked in the Layers tree.
    protocol_template: protocol_template_dialog::State,
    setup_wizard: setup_wizard::State,
    /// Left edge of the central page, so tests can check text keeps its margin.
    page_left: f32,
    schematic: Camera,
    /// Schematic page on the canvas; 0 is the Main page. See `pages.rs`.
    active_page: Id,
    /// The net each page's Add power symbol picker holds.
    power_pick: std::collections::BTreeMap<Id, Id>,
    /// Name the Port tool places on the next canvas click.
    port_pick_name: String,
    pcb: Camera,
    plot_viewer: plot_viewer::State,
    drag: Option<(Id, Point)>,
    route_drag: route_drag::State,
    outline_ui: outline_arcs::OutlineUi,
    cutout_ui: cutout_edit::CutoutUi,
    /// The symbol corner handle being dragged, and the part it belongs to.
    symbol_resize: Option<symbol_resize::SymbolGrab>,
    drag_offset: Point,
    /// The last drag preview, by revision, dragged object and position.
    drag_cache: Option<(u64, Id, Point, Project)>,
    cursor: Option<Point>,
    /// Grid-step pointer on the board tab when the person routes without a mouse.
    key_cursor: Option<Point>,
    /// The board canvas response id this frame, for keyboard focus checks.
    layout_board_key_id: Option<egui::Id>,
    /// What the armed Add tool shows under the pointer this frame.
    ghost: Option<canvas::ghost::PlacementGhost>,
    /// The armed library part's outline paths: the library path, the part name
    /// and the paths, rebuilt only when the armed part changes.
    ghost_paths: Option<(String, String, Vec<Vec<Point>>)>,
    /// Capture option: show the Add tool ghost without a pointer.
    capture_ghost: bool,
    /// What the probes read at the last revision; `None` when there are no probes.
    probe_reading: Option<probe_tool::ProbeReading>,
    canvas_rect: Rect,
    canvas_menu: Option<(egui::Pos2, canvas::CanvasMenuKind)>,
    message: String,
    /// Why the last canvas command was refused, shown on the drawing itself.
    ///
    /// The status bar alone is not enough. A refused route leaves nothing
    /// behind on the canvas, so the copper the user just drew appears to
    /// vanish for no reason while the explanation sits in a corner they are
    /// not looking at.
    canvas_refusal: Option<String>,
    /// True in the browser build, where disk actions are refused (see browser.rs).
    browser: bool,
    /// Where Open, Save and Export go: the native paths, the browser, or a test (see webfs.rs).
    host: Box<dyn pcbcraft_mcp::ProjectHost>,
    webfs: webfs::State,
    chooser: path_chooser::State,
    profile_picker: rule_profiles::Picker,
    value: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    cutout_radius: f64,
    path: String,
    saved_revision: Option<u64>,
    command: String,
    params: String,
    command_open: bool,
    command_query: String,
    shortcuts_open: bool,
    binding_capture: Option<keymap::KeyAction>,
    profile_name_draft: String,
    profile_import_text: String,
    keymap_notice: String,
    connected_cycle: usize,
    last_repeat: Option<(String, Value)>,
    needs_zoom_selection: bool,
    /// The minimap's per-session state (`minimap.rs`).
    minimap: minimap::State,
    tree_search_focus: bool,
    about_open: bool,
    command_focus: bool,
    command_index: usize,
    command_scroll: bool,
    capture: Option<String>,
    /// Reference of the part to select for a capture image.
    capture_select: Option<String>,
    /// Open the canvas right-click menu on the selected part in a capture.
    capture_menu: bool,
    /// Kind of row whose right-click menu opens by itself in a capture image.
    capture_menu_tag: Option<String>,
    /// Capture option: open the bottom sheet on its Findings tab.
    capture_sheet: bool,
    /// Capture option: show this schematic page (name or id) before the image.
    capture_schematic_sheet: Option<String>,
    frames: u32,
    library: library::Browser,
    pub(crate) compare_open: bool,
    pub(crate) compare_baseline_path: String,
    compare_report_open: bool,
    pub(crate) compare_diff: Option<pcbcraft_io::DesignDiff>,
    pub(crate) compare_tint: std::collections::BTreeMap<Id, CompareKind>,
    dock: library_dock::Dock,
    /// The Library tab: open parts, the showing page, recorded supplier answers.
    libws: library_workspace::State,
    /// The Analyze tab: the picked entry, the filter and what was last shown.
    analyze: analyze::State,
    /// The machine chosen in the Manufacture pick and place row, by id.
    pnp_pick: Option<String>,
    tour: tour::Controller,
    datasheet: datasheet_reader::State,
    datasheet_pane: datasheet::Pane,
    #[cfg(test)]
    icon_rects: BTreeMap<String, Rect>,
    /// This design's autosave slot, while the desktop has a recovery folder.
    autosave: Option<pcbcraft_engine::recovery::Autosaver>,
    /// Snapshots a killed app left behind, newest first.
    recovery_offer: Vec<pcbcraft_engine::recovery::Entry>,
    /// True while the offer window is up for the designer to answer.
    recovery_open: bool,
    /// The folder this window autosaves into and offers snapshots from.
    recovery_dir: Option<std::path::PathBuf>,
    /// Roster row for everyone else in a collaborative room.
    presence_bar: craft_ui::presence::PresenceBar,
    /// Cloud account, browse tree and in-flight Open and Save jobs.
    pub cloud: cloud::CloudFiles,
    /// Revisions saved to cloud per design uid, until Save completes.
    pub(crate) cloud_sent: cloud::Sent,
    /// Share link and permission UI for the active cloud design.
    pub share: craft_ui::share::ShareDialog,
    /// True while the cloud Save As window should stay open.
    pub cloud_save_window: bool,
    /// True while the home screen shows the cloud file browser.
    pub cloud_browse: bool,
    /// Stable id for the design open in this window for cloud encode and close.
    pub design_uid: u64,
    /// Browser hook that opens sign-in and provider URLs; unset on desktop.
    pub(crate) cloud_open_url: Option<cloud::CloudOpenUrl>,
    /// The browser build reloaded a design from page storage; show the top banner.
    browser_recovery_banner: bool,
    /// Remove `recovery` from page storage on the next `save` call.
    browser_recovery_forget: bool,
    /// After Discard, do not write recovery again until the session revision changes.
    browser_recovery_skip_store_at_revision: Option<u64>,
    /// Stored position for the sheet text tool while waiting for text input.
    sheet_text_position: Option<Point>,
    /// The text the user is typing for the sheet text tool.
    sheet_text_input: String,
}
/// Plain-language facts about a selected board or schematic object that is not
/// a component, so the properties panel can describe tracks, vias, zones,
/// labels, wires and graphics instead of showing a bare id.
///
/// # Dependencies
/// - crates/doc/src/lib.rs
fn object_detail_rows(project: &Project, id: Id) -> Vec<(String, String)> {
    let net = |id: Id| project.net_name(id).to_string();
    let layer = |value: &pcbcraft_doc::Layer| project.layer_name(*value);
    let clearance_rows = |net: Id, rows: &mut Vec<(String, String)>| {
        let base = project.board.clearance;
        let class = project.net_class(net);
        let (value, source) = match class {
            Some(c) if c.clearance > base => (
                c.clearance,
                t!(
                    "schematic.object_detail_rows.the_usual_gap_for_name",
                    name = c.name
                ),
            ),
            Some(c) => (
                base,
                t!(
                    "schematic.object_detail_rows.the_board_s_usual_gap",
                    name = c.name
                ),
            ),
            None => (
                base,
                t!("schematic.object_detail_rows.the_board_s_usual_gap2"),
            ),
        };
        rows.push((
            t!("schematic.object_detail_rows.clearance"),
            t!(
                "schematic.object_detail_rows.value_mm_source",
                value = format!("{:.3}", value),
                source = source
            ),
        ));
        let stricter: Vec<String> = project
            .board
            .pair_rules
            .iter()
            .filter(|r| (r.a == net || r.b == net) && r.clearance > value)
            .map(|r| {
                let other = if r.a == net { r.b } else { r.a };
                t!(
                    "schematic.object_detail_rows.clearance_mm_away_from_v1",
                    clearance = format!("{:.3}", r.clearance),
                    v1 = project.net_name(other)
                )
            })
            .collect();
        if !stricter.is_empty() {
            rows.push((
                t!("schematic.object_detail_rows.special_gaps"),
                stricter.join(" · "),
            ));
        }
    };
    let mut rows: Vec<(String, String)> = Vec::new();
    if let Some(t) = project.board.tracks.iter().find(|t| t.id == id) {
        rows.push((
            t!("schematic.object_detail_rows.net"),
            t!(
                "schematic.object_detail_rows.v0_follows_the_wiring",
                v0 = net(t.net)
            ),
        ));
        rows.push((t!("schematic.object_detail_rows.layer"), layer(&t.layer)));
        let class = project.net_class(t.net);
        let width_note = match class {
            Some(c) if (t.width - c.width).abs() < 1e-6 => {
                t!(
                    "schematic.object_detail_rows.width_mm_the_usual_width",
                    width = format!("{:.3}", t.width),
                    name = c.name
                )
            }
            Some(c) => t!(
                "schematic.object_detail_rows.width_mm_chosen_for_this",
                width = format!("{:.3}", t.width),
                width2 = format!("{:.3}", c.width),
                name = c.name
            ),
            None => t!(
                "schematic.object_detail_rows.width_mm_chosen_for_this2",
                width = format!("{:.3}", t.width)
            ),
        };
        rows.push((t!("schematic.object_detail_rows.width"), width_note));
        clearance_rows(t.net, &mut rows);
        rows.extend(pair_rows(project, t.net));
        rows.push((
            t!("schematic.object_detail_rows.from"),
            t!(
                "schematic.object_detail_rows.x_y_mm",
                x = format!("{:.2}", t.start.x),
                y = format!("{:.2}", t.start.y)
            ),
        ));
        rows.push((
            t!("schematic.object_detail_rows.to"),
            t!(
                "schematic.object_detail_rows.x_y_mm",
                x = format!("{:.2}", t.end.x),
                y = format!("{:.2}", t.end.y)
            ),
        ));
        if t.arc.is_some() {
            rows.push((
                t!("schematic.object_detail_rows.shape"),
                t!("schematic.object_detail_rows.curved_through_a_midpoint"),
            ));
        }
    } else if let Some(v) = project.board.vias.iter().find(|v| v.id == id) {
        rows.push((
            t!("schematic.object_detail_rows.net"),
            t!(
                "schematic.object_detail_rows.v0_follows_the_wiring",
                v0 = net(v.net)
            ),
        ));
        rows.push((
            t!("schematic.object_detail_rows.copper"),
            t!(
                "schematic.object_detail_rows.diameter_mm",
                diameter = format!("{:.2}", v.diameter)
            ),
        ));
        rows.push((
            t!("schematic.object_detail_rows.drill"),
            t!(
                "schematic.object_detail_rows.drill_mm",
                drill = format!("{:.2}", v.drill)
            ),
        ));
        rows.extend(via_span::via_span_rows(project, v));
        rows.push((
            t!("schematic.object_detail_rows.protection"),
            via_covering::covering_name(v.effective_covering(&project.board)).into(),
        ));
        clearance_rows(v.net, &mut rows);
        rows.push((
            t!("schematic.object_detail_rows.position"),
            t!(
                "schematic.object_detail_rows.x_y_mm",
                x = format!("{:.2}", v.position.x),
                y = format!("{:.2}", v.position.y)
            ),
        ));
    } else if let Some(z) = project.board.zones.iter().find(|z| z.id == id) {
        rows.push((t!("schematic.object_detail_rows.net"), net(z.net)));
        rows.push((t!("schematic.object_detail_rows.layer"), layer(&z.layer)));
        clearance_rows(z.net, &mut rows);
        rows.push((
            t!("schematic.object_detail_rows.copper"),
            if z.filled {
                "poured".into()
            } else {
                t!("schematic.object_detail_rows.outline_only")
            },
        ));
        rows.push((
            t!("schematic.object_detail_rows.outline"),
            t!(
                "schematic.object_detail_rows.len_vertices",
                len = z.outline.len()
            ),
        ));
        if !z.cutouts.is_empty() {
            rows.push((
                t!("schematic.object_detail_rows.cutouts"),
                format!("{}", z.cutouts.len()),
            ));
        }
    } else if let Some(l) = project.labels.iter().find(|l| l.id == id) {
        rows.push((t!("schematic.object_detail_rows.kind"), l.kind.clone()));
        rows.push((t!("schematic.object_detail_rows.net"), net(l.net)));
        rows.push((
            t!("schematic.object_detail_rows.position"),
            t!(
                "schematic.object_detail_rows.x_y_mm",
                x = format!("{:.2}", l.position.x),
                y = format!("{:.2}", l.position.y)
            ),
        ));
    } else if let Some(w) = project.drawn_wires.iter().find(|w| w.id == id) {
        rows.push((
            t!("schematic.object_detail_rows.net"),
            w.net.map(net).unwrap_or_else(|| "unbound".into()),
        ));
        rows.push((
            t!("schematic.object_detail_rows.points"),
            format!("{}", w.points.len()),
        ));
    } else if let Some(t) = project.board.texts.iter().find(|t| t.id == id) {
        rows.push((t!("schematic.object_detail_rows.text"), t.text.clone()));
        rows.push((
            t!("schematic.object_detail_rows.size"),
            t!(
                "schematic.object_detail_rows.size_mm",
                size = format!("{:.2}", t.size)
            ),
        ));
        rows.push((t!("schematic.object_detail_rows.layer"), layer(&t.layer)));
        rows.push((
            t!("schematic.object_detail_rows.angle"),
            t!(
                "schematic.object_detail_rows.rotation_degrees",
                rotation = format!("{:.0}", t.rotation)
            ),
        ));
    } else if let Some(g) = project.graphics.iter().find(|g| g.id == id) {
        rows.push((t!("schematic.object_detail_rows.shape"), g.shape.clone()));
        rows.push((t!("schematic.object_detail_rows.layer"), g.layer.clone()));
        if !g.text.is_empty() {
            rows.push((t!("schematic.object_detail_rows.text"), g.text.clone()));
        }
        rows.push((
            t!("schematic.object_detail_rows.stroke"),
            t!(
                "schematic.object_detail_rows.width_mm",
                width = format!("{:.3}", g.width)
            ),
        ));
        rows.push((
            t!("schematic.object_detail_rows.points"),
            format!("{}", g.points.len()),
        ));
    } else if let Some(gr) = project.graphic_groups.iter().find(|gr| gr.id == id) {
        rows.push((
            t!("schematic.object_detail_rows.group"),
            t!(
                "schematic.object_detail_rows.len_graphics_move_as_one",
                len = gr.graphics.len()
            ),
        ));
    }
    rows
}

impl App {
    /// How long ago a snapshot was written, in words.
    fn ago(saved_at: u64) -> String {
        let now = pcbcraft_clock::unix_secs();
        let seconds = now.saturating_sub(saved_at);
        match seconds {
            0..=59 => "just now".into(),
            60..=3599 => format!("{} minutes ago", seconds / 60),
            3600..=86399 => format!("{} hours ago", seconds / 3600),
            _ => format!("{} days ago", seconds / 86400),
        }
    }

    /// The window that offers work a killed app left behind, newest first.
    fn recovery_window(&mut self, ui: &mut egui::Ui) {
        if !self.recovery_open {
            return;
        }
        let Some(dir) = self.recovery_dir.clone() else {
            self.recovery_open = false;
            return;
        };
        let entries = self.recovery_offer.clone();
        let mut open = true;
        let mut chose: Option<(String, bool)> = None;
        let muted = self.muted();
        egui::Window::new("Pick up where you left off")
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .show(ui, |ui| {
                ui.label(
                    "PCBCraft closed before this work was saved. Recover it, or throw the snapshot away.",
                );
                ui.add_space(6.0);
                if entries.is_empty() {
                    ui.label("Nothing is left to recover.");
                }
                for entry in &entries {
                    let what = match &entry.path {
                        Some(path) => format!("{} · {} · {} pads", entry.name, path, entry.pads),
                        None => format!("{} · never saved · {} pads", entry.name, entry.pads),
                    };
                    egui::Frame::group(ui.style())
                        .inner_margin(10.0)
                        .show(ui, |ui| {
                            ui.label(egui::RichText::new(what).strong());
                            ui.label(
                                egui::RichText::new(format!(
                                    "saved {} · revision {}",
                                    Self::ago(entry.saved_at),
                                    entry.revision
                                ))
                                .small()
                                .color(muted),
                            );
                            ui.horizontal(|ui| {
                                if ui
                                    .button("Recover")
                                    .on_hover_text(
                                        "Open this snapshot as the design, as unsaved work you can keep editing or save.",
                                    )
                                    .clicked()
                                {
                                    chose = Some((entry.id.clone(), true));
                                }
                                if ui
                                    .button("Discard")
                                    .on_hover_text(
                                        "Delete this snapshot and its record; the design file on disk is not touched.",
                                    )
                                    .clicked()
                                {
                                    chose = Some((entry.id.clone(), false));
                                }
                            });
                        });
                }
            });
        if !open {
            self.recovery_open = false;
            return;
        }
        match chose {
            Some((id, true)) => self.recover_entry(&dir, &id),
            Some((id, false)) => {
                match pcbcraft_engine::recovery::remove(&dir, &id) {
                    Ok(()) => self.message = "recovery snapshot discarded".into(),
                    Err(e) => self.message = e,
                }
                self.recovery_offer = pcbcraft_engine::recovery::orphans(&dir);
                self.recovery_open = !self.recovery_offer.is_empty();
            }
            None => {}
        }
    }

    fn recover_entry(&mut self, dir: &std::path::Path, id: &str) {
        let (project, entry) = match pcbcraft_engine::recovery::load(dir, id) {
            Ok(loaded) => loaded,
            Err(e) => {
                self.message = e;
                self.recovery_offer = pcbcraft_engine::recovery::orphans(dir);
                self.recovery_open = !self.recovery_offer.is_empty();
                return;
            }
        };
        let replaced = self
            .session
            .lock()
            .map_err(|_| "the design is busy".to_string())
            .and_then(|mut s| s.replace(project).map_err(|e| e.to_string()));
        match replaced {
            Ok(_) => {
                let _ = pcbcraft_engine::recovery::remove(dir, id);
                self.saved_revision = None;
                self.cloud_document_replaced();
                self.needs_fit = true;
                self.refresh();
                self.message = format!(
                    "recovered {} from {}",
                    entry.name,
                    Self::ago(entry.saved_at)
                );
            }
            Err(e) => self.message = e,
        }
        self.recovery_offer = pcbcraft_engine::recovery::orphans(dir);
        self.recovery_open = !self.recovery_offer.is_empty();
    }

    #[cfg(test)]
    pub(crate) fn recover_orphan_snapshot(&mut self, dir: &std::path::Path, id: &str) {
        self.recovery_dir = Some(dir.to_path_buf());
        self.recover_entry(dir, id);
    }

    /// Builder: set the open path, record the saved revision, reload assistant state.
    ///
    /// # Rules
    /// - Assistant chat loads only when `path` is `Some`.
    ///
    /// # Dependencies
    /// - crates/ui-egui/src/assistant/mod.rs
    ///
    /// # Do not
    /// - Read the project from disk here; the session already holds it.
    pub fn with_project_path(mut self, path: Option<String>) -> Self {
        if let Some(path) = path {
            self.path = path;
            self.saved_revision = self.session.lock().ok().map(|s| s.revision);
            self.assistant_load();
        }
        self
    }
    /// Select the part with this reference once the first frames have run, so a
    /// `--capture` image shows a selection. Ignored outside capture mode.
    pub fn with_capture_select(mut self, reference: Option<String>) -> Self {
        self.capture_select = reference;
        self
    }
    /// Capture option: open the right-click menu of the first visible row of this
    /// kind (`tree-layer`, `tree-part`, `tree-net`, `library-card`, `finding`,
    /// `page-tab`). Ignored outside capture mode.
    pub fn with_capture_menu(mut self, tag: Option<String>) -> Self {
        self.capture_menu_tag = tag;
        self
    }

    /// Capture option: open the canvas right-click menu on the selected part.
    /// Ignored outside capture mode.
    pub fn with_capture_view(mut self, context_menu: bool) -> Self {
        self.capture_menu = context_menu;
        self
    }
    /// Capture option: start with the bottom sheet open. Ignored outside capture mode.
    pub fn with_capture_sheet(mut self, open: bool) -> Self {
        self.capture_sheet |= open;
        self
    }
    /// Capture option: show schematic page `token` (name or id) and fit it.
    /// Ignored outside capture mode.
    pub fn with_capture_schematic_page(mut self, token: Option<String>) -> Self {
        self.capture_schematic_sheet = token;
        self
    }
    /// Fill the Library tab's search box and open that tab, so a `--capture`
    /// image can show a search result.
    pub fn with_capture_search(mut self, query: Option<String>) -> Self {
        if let Some(q) = query {
            self.part_search = q;
            self.preferences.left_tab = 1;
        }
        self
    }
    /// Open the left aside on its Library tab (`library`) or its Layers tab
    /// (`layers`), so a `--capture` image can show either.
    pub fn with_left_tab(mut self, tab: Option<String>) -> Self {
        match tab.as_deref() {
            Some("library") => {
                self.preferences.left_tab = 1;
                self.region().left_tab = "library".to_owned();
            }
            Some("layers") => {
                self.preferences.left_tab = 0;
                self.region().left_tab = "layers".to_owned();
            }
            Some("machines") => self.region().left_tab = "machines".to_owned(),
            _ => {}
        }
        self
    }
    /// Start the 3D view at a named angle (`top`, `front`, `side`, `bottom`)
    /// so a `--capture` image shows that view.
    pub fn with_capture_view3d(mut self, name: Option<String>) -> Self {
        use std::f64::consts::FRAC_PI_2;
        self.view3d.start_angle = match name.as_deref() {
            Some("top") => Some((-FRAC_PI_2, 1.5)),
            Some("front") => Some((-FRAC_PI_2, 0.0)),
            Some("side") => Some((0.0, 0.0)),
            Some("bottom") => Some((-3.0 * FRAC_PI_2 / 2.0, -0.62)),
            _ => None,
        };
        self
    }
    /// Arm an Add tool (`part`, `label`, `power`, `port`, `noconnect`, `pad`,
    /// `via` or `hole`) and show its ghost mid-canvas, so a `--capture` image
    /// shows what the tool will place.
    pub fn with_capture_tool(mut self, name: Option<String>) -> Self {
        let tool = match name.as_deref() {
            Some("part") => Tool::Place("resistor".into()),
            Some("label") => Tool::SchematicLabel(wire_canvas::SchematicLabelKind::Local),
            Some("power") => Tool::SchematicLabel(wire_canvas::SchematicLabelKind::Power),
            Some("port") => Tool::Port,
            Some("noconnect") => Tool::NoConnect,
            Some("pad") => Tool::Pad,
            Some("via") => Tool::Via,
            Some("hole") => Tool::Hole,
            _ => return self,
        };
        self.tool = tool;
        self.capture_ghost = true;
        self
    }
    /// Start with a drawing target (`silk`, `edge` or `copper`), `flipped` to
    /// look from the bottom, `hide-silk` or `hide-all` to hide layers, or `select-cutout`,
    /// `select-hole` or `select-outline` to pick that board object, so a
    /// `--capture` image shows the Active tag on that layer.
    pub fn with_capture_target(mut self, name: Option<String>) -> Self {
        use draw_target::{Side, Target};
        let target = match name.as_deref() {
            Some("silk") => Target::Silk(Side::Top),
            Some("edge") => Target::Edge,
            Some("flipped") => {
                self.set_view_side(true);
                return self;
            }
            // Select the first cut-out or mounting hole, or the outline row.
            Some("select-cutout") => {
                let id = self.project.board.cutouts.first().map(|c| c.id);
                self.select(id);
                return self;
            }
            Some("select-hole") => {
                let id = self.project.board.holes.first().map(|h| h.id);
                self.select(id);
                return self;
            }
            Some("select-outline") => {
                self.tree.expanded.insert("edge".into());
                self.tree.selected_key = Some("edge/edge".into());
                self.tree.reveal_row("edge/edge");
                return self;
            }
            Some("hide-silk") => {
                for path in ["side:top", "side:bottom"] {
                    layer_visibility::set_sub_stored(
                        &mut self.preferences.hidden_layers,
                        path,
                        layer_visibility::SubLayer::Silk,
                        false,
                    );
                }
                return self;
            }
            Some("hide-all") => {
                for path in ["side:top", "side:bottom", "inner:1", "inner:2"] {
                    layer_visibility::set_group_stored(
                        &mut self.preferences.hidden_layers,
                        path,
                        false,
                    );
                }
                return self;
            }
            _ => return self,
        };
        self.set_target(target);
        self.tree.expanded.insert("side:top".into());
        self
    }
    /// Builds the window from saved preferences, then installs fonts.
    ///
    /// # Rules
    /// - Capture mode skips the home screen. An empty project opens home when capture is off.
    /// - The browser build may restore an empty session from stored recovery text under `pcbcraft_io_limit`.
    ///
    /// # Dependencies
    /// - crates/ui-egui/src/fonts.rs
    /// - crates/io/src/lib.rs
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        session: SharedSession,
        capture: Option<String>,
        tab: Option<&str>,
        light: bool,
    ) -> Self {
        let mut preferences: Preferences = cc
            .storage
            .and_then(|s| eframe::get_value(s, "preferences"))
            .unwrap_or_default();
        preferences.normalize_keymaps();
        preferences.normalize_hidden_layers();
        workspace::migrate_layouts(&mut preferences.layouts);
        if light {
            preferences.dark = false;
        }
        #[cfg(target_arch = "wasm32")]
        if let Some(text) = cc
            .storage
            .and_then(|storage| storage.get_string("recovery"))
            && text.len() <= pcbcraft_io_limit()
            && let Ok(project) = pcbcraft_io::read_project(&text)
            && let Ok(mut current) = session.lock()
            && current.revision == 0
            && current.project.components.is_empty()
        {
            let _ = current.replace(project);
        }
        let show_home = capture.is_none();
        let mut app = Self::create(session, preferences, capture, tab);
        app.home_open = show_home && app.project.components.is_empty();
        app.recovery_open = app.capture.is_none() && !app.recovery_offer.is_empty();
        browser_recovery::apply_browser_recovery_banner(&mut app, cc.storage);
        // Install the fonts now, so the fallback font added next lands behind them.
        fonts::install(&cc.egui_ctx);
        cc.egui_ctx
            .data_mut(|d| d.insert_temp(egui::Id::new("design-fonts-installed"), true));
        app.apply_fallback_font(&cc.egui_ctx);
        app
    }
    /// The settings folder this window's session was given. Recents, library
    /// sources and conversations are all read and written below it.
    ///
    /// # Do not
    /// - Read the environment here; the entry point puts the folder in the session.
    pub(crate) fn user_config(&self) -> pcbcraft_engine::user_config::UserConfig {
        self.session.config().clone()
    }
    /// Builds app state from the shared session, preferences and capture options.
    ///
    /// # Dependencies
    /// - crates/ui-egui/src/library.rs
    /// - crates/ui-egui/src/authoring.rs
    fn create(
        session: SharedSession,
        preferences: Preferences,
        capture: Option<String>,
        tab: Option<&str>,
    ) -> Self {
        let recovery = pcbcraft_engine::recovery::folder(session.config()).ok();
        Self::create_with_recovery(session, preferences, capture, tab, recovery)
    }

    pub(crate) fn create_with_recovery(
        session: SharedSession,
        preferences: Preferences,
        capture: Option<String>,
        tab: Option<&str>,
        recovery: Option<std::path::PathBuf>,
    ) -> Self {
        let (autosave, recovery_offer) = recovery_slots(recovery.as_deref());
        let project = session
            .lock()
            .map(|s| s.project.clone())
            .unwrap_or_default();
        let config = session.lock().map(|s| s.config.clone()).unwrap_or_default();
        let width = project.board.width;
        let height = project.board.height;
        let library = library::Browser {
            config: config.clone(),
            editor: authoring::initial_editor(tab, &project),
            ..Default::default()
        };
        // The old checks page is gone; embedded launchers still pass "checks" here.
        let open_findings_sheet = tab == Some("checks");
        let tab = if open_findings_sheet {
            Some("pcb")
        } else {
            tab
        };
        let mut app = Self {
            session,
            assistant: assistant::State::default(),
            project,
            revision: u64::MAX,
            checks: json!({}),
            tab: match tab {
                Some("pcb" | "layout") => Tab::Pcb,
                Some("files") => Tab::Files,
                Some("library") => Tab::Library,
                Some("analyze") => Tab::Analyze,
                Some("rules") => Tab::Rules,
                Some("settings") => Tab::Settings,
                Some("plots") => Tab::PlotFiles,
                Some("3d") => Tab::Board3d,
                // Names of the old Libraries page: it is the Library tab now.
                Some("libraries" | "project-library" | "symbol-editor" | "footprint-editor") => {
                    Tab::Library
                }
                _ => Tab::Schematic,
            },
            tool: Tool::Select,
            selected: None,
            subject: selection::Selection::Empty,
            subject_seen: (None, None),
            edit: editing::EditState::default(),
            view3d: board3d::View3d::for_config(&config),
            highlight_net: None,
            selected_unit: 1,
            route_layer: pcbcraft_doc::Layer::Front,
            target: draw_target::Target::Copper(pcbcraft_doc::Layer::Front),
            catalog: std::sync::Arc::new(pcbcraft_text::Catalog::for_language(
                &preferences.language,
            )),
            tours: tour::data::embedded_for_shell(),
            preferences,
            recent_designs: pcbcraft_engine::recents::load_recent_paths(&config),
            files_home: files_home::State::default(),
            home_open: false,
            home_path_focus: false,
            tree: layers_tree::TreeView::default(),
            focus_layer: None,
            layer_lit: None,
            make_dir: String::new(),
            plugins_ui: plugins_panel::State::default(),
            rule_draft: None,
            class_pick: None,
            build_note: None,
            build_pick: None,
            swap_pick: None,
            swap_name: String::new(),
            hole_diameter: 3.2,
            pad_draft: pad_tool::PadFields::default(),
            via_tool: via_tool::ViaToolOptions::default(),
            art_layer: None,
            art_shape: DrawShape::Line,
            art_start: None,
            sheet_shape_start: None,
            sheet_shape_points: Vec::new(),
            art_points: Vec::new(),
            art_text: "MY BOARD".into(),
            hole_edit: None,
            datum_ui: datums::DatumUi::default(),
            fiducial_diameter: 1.0,
            fiducial_edit: None,
            renumber_prefix: None,
            track_width: 0.25,
            chamfer_size: 0.25,
            impedance_ui: impedance_panel::ImpedanceUi::default(),
            si_focus: None,
            si_focus_path: String::new(),
            si_focus_guard: false,
            stitch_spacing: 3.0,
            pair_a: 0,
            pair_b: 0,
            pair_clearance: 0.4,
            dp_name: "USB".into(),
            dp_p: 0,
            dp_n: 0,
            dp_gap: 0.2,
            area_x: 10.0,
            area_y: 10.0,
            area_w: 20.0,
            area_h: 12.0,
            area_gap: 0.2,
            area_limited: false,
            pours: pour_panel::PourState::default(),
            area_height: 5.0,
            label_text: "Rev A".into(),
            label_x: 1.0,
            label_y: 1.0,
            label_size: 1.0,
            label_front: true,
            cut_x: 25.0,
            cut_y: 15.0,
            cut_r: 1.5,
            pour_x: 10.0,
            pour_y: 10.0,
            pour_w: 20.0,
            pour_h: 12.0,
            pour_net: 0,
            teardrop_depth: 0.5,
            custom_name: String::new(),
            custom_measure: 0,
            custom_limit: 0.2,
            custom_loud: false,
            panel_enabled: false,
            panel_columns: 2,
            panel_rows: 2,
            panel_gap: 2.0,
            panel_rail: 3.0,
            panel_separation: "tab".into(),
            panel_tab_channel: 1.8,
            panel_plan: Value::Null,
            renumber_plan: None,
            stack_name: String::new(),
            stack_kind: "core".to_owned(),
            stack_thickness: 1.2,
            stack_edit: None,
            project_settings: Default::default(),
            prefs_ui: Default::default(),
            board_check: None,
            defer_checks: false,
            repaint: None,
            closed_tabs: Vec::new(),
            notes_thick: 1.6,
            notes_er: 4.4,
            net_editor: None,
            pin_pick: None,
            net_draft: None,
            wire_from_port: None,
            net_split_prompt: None,
            net_join_prompt: None,
            wire_route: Vec::new(),
            wire_place_pending: None,
            bus_draft: Vec::new(),
            bus_name_prompt: None,
            bus_entry_member: 0,
            palette: false,
            part_search: String::new(),
            part_sources: sources::PartSources::default(),
            distributors: distributors::Distributors::default(),
            pending_source: None,
            hidden_sets: Vec::new(),
            svg_path: String::new(),
            part_search_focus: false,
            dock: library_dock::Dock::default(),
            libws: library_workspace::State::default(),
            analyze: analyze::State::default(),
            pnp_pick: None,
            datasheet: datasheet_reader::State::default(),
            datasheet_pane: datasheet::Pane::default(),
            sheet: bottom_sheet::SheetState::default(),
            parts_table: parts_table::PartsTableState::default(),
            needs_fit: true,
            stack: stack_view::StackView::plain(2, false),
            pinned_view: None,
            sync_behind: None,
            renumber_open: false,
            rules_dialog: rules_dialog::State::default(),
            protocol_template: protocol_template_dialog::State::default(),
            setup_wizard: setup_wizard::State::default(),
            active_page: 0,
            main_view: std::sync::Mutex::new(page_scope::MainViewCache::default()),
            main_open: page_part::MainOpen::default(),
            power_pick: std::collections::BTreeMap::new(),
            port_pick_name: String::new(),
            page_left: 0.0,
            schematic: Camera {
                mirror: false,
                turns: 0,
                up: false,
                center: Point::new(40.0, 24.0),
                zoom: 11.0,
            },
            plot_viewer: plot_viewer::State::default(),
            pcb: Camera {
                mirror: false,
                turns: 0,
                up: true,
                center: Point::new(30.0, 20.0),
                zoom: 15.0,
            },
            drag: None,
            route_drag: route_drag::State::default(),
            outline_ui: outline_arcs::OutlineUi::default(),
            cutout_ui: cutout_edit::CutoutUi::default(),
            symbol_resize: None,
            drag_offset: Point::default(),
            drag_cache: None,
            cursor: None,
            key_cursor: None,
            layout_board_key_id: None,
            ghost: None,
            ghost_paths: None,
            capture_ghost: false,
            probe_reading: None,
            canvas_rect: Rect::NOTHING,
            canvas_menu: None,
            canvas_refusal: None,
            message: if cfg!(target_arch = "wasm32") {
                browser::start_message()
            } else {
                t!("status.ready")
            },
            browser: cfg!(target_arch = "wasm32"),
            host: Box::new(pcbcraft_mcp::NativeHost),
            webfs: webfs::State::default(),
            chooser: path_chooser::State::default(),
            profile_picker: rule_profiles::Picker::default(),
            value: String::new(),
            x: 0.0,
            y: 0.0,
            width,
            height,
            cutout_radius: 1.6,
            path: files_home::DEFAULT_PROJECT_PATH.into(),
            saved_revision: None,
            command: "component.add".into(),
            params: "{\"kind\":\"resistor\",\"position\":{\"x\":30,\"y\":20}}".into(),
            command_open: false,
            command_query: String::new(),
            shortcuts_open: false,
            about_open: false,
            command_focus: false,
            command_index: 0,
            command_scroll: false,
            capture,
            capture_select: None,
            capture_menu: false,
            capture_menu_tag: None,
            capture_sheet: open_findings_sheet,
            capture_schematic_sheet: None,
            frames: 0,
            binding_capture: None,
            profile_name_draft: String::new(),
            profile_import_text: String::new(),
            keymap_notice: String::new(),
            connected_cycle: 0,
            last_repeat: None,
            needs_zoom_selection: false,
            minimap: minimap::State::default(),
            tree_search_focus: false,
            compare_open: false,
            compare_baseline_path: String::new(),
            compare_report_open: false,
            compare_diff: None,
            compare_tint: std::collections::BTreeMap::new(),
            library,
            tour: {
                let tours = tour::data::embedded_for_shell();
                let mut catalog = Vec::new();
                for t in tours.tour {
                    if let (Some(ws), Some(tr)) = (
                        tour::state::WorkspaceId::parse(&t.workspace),
                        tour::state::Trigger::parse(&t.trigger),
                    ) {
                        catalog.push(tour::state::TourMeta {
                            id: t.id,
                            version: t.version,
                            trigger: tr,
                            workspace: ws,
                            step_count: t.steps.len(),
                        });
                    }
                }
                #[cfg(test)]
                catalog.extend(tour::state::e2e_fixture_catalog());
                let controller = tour::Controller::new(catalog);
                #[cfg(test)]
                let controller = {
                    let mut quiet = controller;
                    quiet.set_unprompted_offers(false);
                    quiet
                };
                controller
            },
            #[cfg(test)]
            icon_rects: BTreeMap::new(),
            autosave,
            recovery_open: !recovery_offer.is_empty(),
            recovery_offer,
            recovery_dir: recovery,
            presence_bar: presence_bar::new_presence_bar(),
            cloud: cloud::CloudFiles::new(),
            cloud_sent: HashMap::new(),
            share: craft_ui::share::ShareDialog::new().with_labels(cloud::share_labels()),
            cloud_save_window: false,
            cloud_browse: false,
            design_uid: 1,
            cloud_open_url: None,
            browser_recovery_banner: false,
            browser_recovery_forget: false,
            browser_recovery_skip_store_at_revision: None,
            sheet_text_position: None,
            sheet_text_input: String::new(),
        };
        app.apply_library_source_prefs();
        match tab {
            Some("libraries") => app.libws.page = library_workspace::Page::Sources,
            Some("symbol-editor" | "footprint-editor") => {
                app.libws.page = library_workspace::Page::Edit;
            }
            Some("project-library") => app.libws.page = library_workspace::Page::Collections,
            _ => {}
        }
        app
    }

    /// Replace the room roster in the presence bar (everyone else in the room).
    pub fn set_room_presence(&mut self, others: Vec<presence_bar::RoomPeer>) {
        self.presence_bar = presence_bar::new_presence_bar();
        self.presence_bar
            .set(presence_bar::peers_from_roster(&others));
    }

    #[cfg(test)]
    pub(crate) fn set_room_presence_for_test(&mut self, others: &[(&str, &str)]) {
        let peers = others
            .iter()
            .map(|(id, name)| presence_bar::RoomPeer {
                id: (*id).to_string(),
                display: (*name).to_string(),
            })
            .collect();
        self.set_room_presence(peers);
    }

    fn tour_modal_open(&self) -> bool {
        self.about_open
            || self.shortcuts_open
            || self.command_open
            || self.compare_open
            || self.renumber_open
            || self.rules_dialog.open
            || self.protocol_template.open
            || self.edit.dialog.open
            || self.edit.dialog.preview_open
    }
    fn tour_tick(&mut self) {
        if let Some(ws) = tour::WorkspaceId::from_tab(self.tab) {
            self.tour.note_workspace_visit(ws);
        }
        if self.tour.first_launch_handled() {
            self.preferences.tour_first_launch_done = true;
        }
        let modal_open = self.tour_modal_open();
        let tab_changed_at = self.tour.tab_changed_at();
        let view = tour::state::ShellView {
            offer_tours: self.preferences.offer_tours,
            modal_open,
            file_busy: self.pending_source.is_some(),
            tab: self.tab,
            workspace: tour::WorkspaceId::from_tab(self.tab),
            progress: &self.preferences.tour_progress,
            first_launch_done: self.preferences.tour_first_launch_done,
            tab_changed_at,
        };
        self.tour.sync_triggers(view, pcbcraft_clock::instant_now());
    }
    fn tour_panel_hints(&mut self, ui: &mut egui::Ui) {
        let ids: Vec<String> = self.tour.hint_tours().map(|m| m.id.clone()).collect();
        if ids.is_empty() {
            return;
        }
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                for id in ids {
                    self.tour_hint_button(ui, &id);
                }
            });
        });
    }
    fn tour_hint_button(&mut self, ui: &mut egui::Ui, tour_id: &str) {
        if self.tour.meta(tour_id).is_none() {
            return;
        }
        if ui
            .small_button("?")
            .on_hover_text(t!("tour.panel_hint.tip"))
            .clicked()
        {
            self.tour.start_from_menu(
                &mut self.preferences.tour_progress,
                tour_id,
                tour::state::MenuAction::Start,
            );
        }
    }
    /// Pulls project, revision and checks from the session when they changed.
    ///
    /// # Rules
    /// - Clears selection when the object id no longer exists.
    /// - Autosave ticks only on a revision change.
    ///
    /// # Dependencies
    /// - crates/engine/src/lib.rs
    fn refresh(&mut self) {
        self.library.refuse_installed_roots = self.browser;
        self.poll_board_check();
        let mut autosave = self.autosave.take();
        let saved = self.saved_revision;
        let mut autosave_error: Option<String> = None;
        let snapshot = self.session.lock().ok().and_then(|s| {
            if s.revision != self.revision {
                if let Some(slot) = autosave.as_mut()
                    && let Err(e) = slot.tick(&s, saved)
                {
                    autosave_error = Some(e);
                }
                let checks = if self.defer_checks {
                    s.checks_if_ready()
                } else {
                    Some(s.checks())
                };
                let job = checks.is_none().then(|| s.board_check_input().0);
                Some((s.project.clone(), s.revision, checks, job))
            } else {
                None
            }
        });
        self.autosave = autosave;
        if let Some(error) = autosave_error {
            self.message = format!("autosave: {error}");
        }
        if let Some((p, r, checks, job)) = snapshot {
            if self.si_focus.is_some() && self.path != self.si_focus_path {
                self.si_focus = None;
            }
            let was_bottom = self.route_on_bottom();
            let prev_board_track_width = self.project.board.track_width;
            self.project = p;
            self.keep_route_layer_valid(was_bottom);
            self.revision = r;
            if let Some(checks) = checks {
                self.checks = checks;
                self.board_check = None;
            }
            if let Some(project) = job {
                self.start_board_check(project);
            }
            if self
                .selected
                .is_some_and(|id| !self.project.ids().any(|present| present == id))
            {
                self.selected = None;
            }
            self.width = self.project.board.width;
            self.height = self.project.board.height;
            if (self.project.board.track_width - prev_board_track_width).abs() > 1e-9 {
                self.track_width = self.project.board.track_width;
            }
            self.load_properties();
            self.load_panel_fields_from_project();
        }
        self.ensure_probe_reading();
    }
    fn load_panel_fields_from_project(&mut self) {
        if !self.project.panel.enabled {
            return;
        }
        self.panel_enabled = true;
        self.panel_columns = self.project.panel.columns;
        self.panel_rows = self.project.panel.rows;
        if self.project.panel.pitch_x.is_finite() && self.project.panel.pitch_x > 0.0 {
            self.panel_gap = self.project.panel.pitch_x;
        }
        self.panel_rail = self.project.panel.rail;
        self.panel_tab_channel = self.project.panel.tab_channel;
        self.panel_separation = match self.project.panel.separation {
            PanelSeparation::Tab => "tab".into(),
            PanelSeparation::VScore => "v_score".into(),
        };
    }
    fn panel_set_params(&self) -> Value {
        json!({
            "enabled": self.panel_enabled,
            "columns": self.panel_columns,
            "rows": self.panel_rows,
            "pitch_x": self.panel_gap,
            "pitch_y": self.panel_gap,
            "rail": self.panel_rail,
            "tab_channel": self.panel_tab_channel,
            "separation": self.panel_separation,
        })
    }
    fn export_panel_files(&mut self) {
        let directory = self.make_directory();
        if std::fs::create_dir_all(std::path::Path::new(&directory)).is_err() {
            self.message = t!("status.write_job_file.that_folder_could_not_be");
            return;
        }
        self.run("panel.set", self.panel_set_params());
        let out = self.run_and_keep("panel.export", json!({"directory": &directory}));
        if let Some(files) = out.get("files").and_then(Value::as_array) {
            let names = files
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(", ");
            self.message = t!(
                "status.panel_export_saved",
                directory = directory,
                files = names
            );
            self.refresh();
        }
    }
    /// Parses the command palette JSON draft and sends it through `run`.
    fn execute_palette_params(&mut self) {
        match serde_json::from_str(&self.params.clone()) {
            Ok(v) => {
                let command = self.command.clone();
                self.run(&command, v);
            }
            Err(e) => self.message = e.to_string(),
        }
    }

    /// Library drag onto the schematic: places a symbol and opens the Schematic tab.
    ///
    /// # Rules
    /// - Only payloads with `kind: symbol` are accepted.
    ///
    /// # Dependencies
    /// - crates/ui-egui/src/canvas.rs
    ///
    /// # Do not
    /// - Place symbols without `component.place_library`.
    fn place_dropped_library(&mut self, payload: &Value, position: Point) -> bool {
        if payload
            .get("kind")
            .and_then(Value::as_str)
            .is_none_or(|kind| kind != "symbol")
        {
            return false;
        }
        let path = payload.get("path").and_then(Value::as_str).unwrap_or("");
        let symbol = payload.get("name").and_then(Value::as_str).unwrap_or("");
        if path.is_empty() || symbol.is_empty() {
            return false;
        }
        let params = self.on_current_page(
            json!({"path": path, "symbol": symbol, "position": canvas::snap(position)}),
        );
        self.run("component.place_library", params);
        self.change_tab(Tab::Schematic);
        true
    }

    /// Sends one engine command from the UI and shows the outcome in the status line.
    ///
    /// # Rules
    /// - Every edit goes through `Session::execute` with the app's current revision as `expected`, so a stale view is refused, not applied.
    ///
    /// # Dependencies
    /// - crates/engine/src/lib.rs
    ///
    /// # Do not
    /// - Change the project directly; the same command ids run from the CLI and MCP.
    fn run(&mut self, command: &str, params: Value) {
        if command == board_side::VIEW_FROM_BELOW {
            self.toggle_view_from_below();
            return;
        }
        if self.main_refuses(command, &params) {
            return;
        }
        let known = board_side::footprint_ids(&self.project);
        let result = self
            .session
            .lock()
            .map_err(|_| t!("dialogs.run.session_unavailable"))
            .and_then(|mut s| {
                s.execute(command, params, Some(self.revision))
                    .map_err(|e| e.to_string())
            });
        match result {
            Ok(v) => {
                self.canvas_refusal = None;
                self.message = t!("dialogs.run.command_committed", command = command);
                if let Some(skipped) = v
                    .pointer("/result/unassigned_components")
                    .and_then(Value::as_array)
                    && !skipped.is_empty()
                {
                    self.message = t!(
                        "dialogs.run.len_library_symbols_need_a",
                        len = skipped.len()
                    );
                }
                if command != "net.set_private"
                    && let Some(id) = v.pointer("/result/id").and_then(Value::as_u64)
                {
                    if self.selected != Some(id) {
                        self.selected_unit = 1;
                    }
                    self.selected = Some(id);
                    if command == "component.add" {
                        self.refresh();
                        self.adopt_active_layer(&known);
                        self.attach_pending_source(id);
                        return;
                    }
                }
            }
            Err(e) => {
                // Put the reason where the copper was about to appear. The
                // canvas shows nothing when a route is refused, so without
                // this the track simply vanishes and the user is told why in
                // a corner of the window they are not watching.
                self.canvas_refusal = Some(e.clone());
                self.message = e;
            }
        }
        self.refresh();
        // Automatic sync can add a footprint inside any schematic edit, so a
        // part new to the board follows the active layer after every command.
        self.adopt_active_layer(&known);
    }
    /// Runs several commands as one undo step. False when the engine refused
    /// them, with the reason in the status line.
    ///
    /// # Rules
    /// - Uses the same stale revision guard as `run`.
    ///
    /// # Dependencies
    /// - crates/engine/src/lib.rs (`Session::batch`)
    fn run_together(&mut self, commands: &[pcbcraft_engine::Command]) -> bool {
        if commands
            .iter()
            .any(|c| self.main_refuses(&c.command, &c.params))
        {
            return false;
        }
        let outcome = self
            .session
            .lock()
            .map_err(|_| t!("dialogs.run.session_unavailable"))
            .and_then(|mut s| {
                s.batch(commands, Some(self.revision))
                    .map_err(|e| e.to_string())
            });
        let done = outcome.is_ok();
        if let Err(e) = outcome {
            self.canvas_refusal = Some(e.clone());
            self.message = e;
        }
        self.refresh();
        done
    }
    /// Runs one engine command, sets the status line, and returns `/result`, or null on error.
    ///
    /// # Rules
    /// - Uses the same stale revision guard as `run`.
    /// - Does not call `refresh`; callers that need an updated local copy must do that separately.
    ///
    /// # Dependencies
    /// - crates/engine/src/lib.rs
    fn run_and_keep(&mut self, command: &str, params: Value) -> Value {
        let outcome = self
            .session
            .lock()
            .map_err(|_| t!("dialogs.run_and_keep.session_unavailable"))
            .and_then(|mut s| {
                s.execute(command, params, Some(self.revision))
                    .map_err(|e| e.to_string())
            });
        match outcome {
            Ok(v) => {
                self.message = t!("dialogs.run_and_keep.command_reported", command = command);
                v.pointer("/result").cloned().unwrap_or(Value::Null)
            }
            Err(e) => {
                self.message = e;
                Value::Null
            }
        }
    }
    /// Runs an MCP tool by name and refreshes local project state on success.
    ///
    /// # Rules
    /// - The browser build refuses tools that need disk when `browser.rs` says so.
    ///
    /// # Dependencies
    /// - crates/mcp/src/lib.rs
    ///
    /// # Do not
    /// - Call engine handlers directly; tools wrap the same session as the CLI.
    fn tool_call(&mut self, name: &str, args: Value) -> bool {
        if self.browser && browser::needs_desktop(name) {
            self.message = browser::refusal();
            return false;
        }
        if name == "save" && self.read_only_share_needs_copy() {
            return false;
        }
        let result = pcbcraft_mcp::call_tool(&self.session, name, &args);
        let success = result.get("isError").and_then(Value::as_bool) != Some(true);
        self.message = if success {
            project_status::done_sentence(name, &args).unwrap_or_default()
        } else {
            result
                .pointer("/content/0/text")
                .and_then(Value::as_str)
                .map_or_else(|| t!("dialogs.tool_call.operation_failed"), refusal_text)
        };
        if success && name == "open" {
            self.note_merged_nets(&result);
        }
        self.refresh();
        if success && name == "open" {
            self.note_reroute();
        }
        if success && name == "save" {
            self.assistant_save();
        }
        if success && (name == "save" || name == "open") {
            let config = self.user_config();
            pcbcraft_engine::recents::record_recent_path(&config, &self.path);
            self.recent_designs = pcbcraft_engine::recents::load_recent_paths(&config);
            let opened = self.path.clone();
            self.files_note_opened(&opened);
            self.saved_revision = Some(self.revision);
        }
        if success && (name == "open" || name == "sample_design") {
            self.browser_recovery_skip_store_at_revision = None;
        }
        if success && (name == "open" || name == "new_design" || name == "sample_design") {
            self.cloud_document_replaced();
            self.assistant_design_opened(name);
            self.needs_fit = true;
        }
        if success && name == "new_design" && !self.preferences.setup_wizard_seen {
            self.open_setup_wizard();
        }
        success
    }

    pub(crate) fn colours(&self) -> palette::ThemeColours {
        palette::palette(self.preferences.dark, self.preferences.accent)
    }
    /// Accent colour from the active light or dark palette.
    fn accent(&self) -> Color32 {
        self.colours().accent
    }
    /// Panel fill colour from the active theme.
    fn surface(&self) -> Color32 {
        self.colours().surface
    }
    /// Secondary label colour from the active theme.
    fn muted(&self) -> Color32 {
        self.colours().muted
    }
    /// Primary text colour from the active theme.
    fn ink(&self) -> Color32 {
        self.colours().ink
    }
    /// The net of the drawn wire `id`, when it is one and carries a net.
    fn wire_net(&self, id: Id) -> Option<Id> {
        self.project
            .drawn_wires
            .iter()
            .find(|w| w.id == id)
            .and_then(|w| w.net)
    }
    /// Sets the legacy selection id and reloads property fields for it.
    ///
    /// # Dependencies
    /// - crates/ui-egui/src/selection.rs
    ///
    /// # Do not
    /// - Prefer `select_subject` when the tree row must move too.
    fn select(&mut self, id: Option<Id>) {
        self.edit.last_click = None;
        // Leaving a wire puts out the light it lit; choosing one lights its net.
        let lit = self.selected.and_then(|id| self.wire_net(id));
        if lit.is_some() && self.highlight_net == lit {
            self.highlight_net = None;
        }
        self.selected = id;
        self.edit.extra.clear();
        self.selected_unit = 1;
        if id.is_some() {
            self.outline_ui.clear_pick();
        }
        if let Some(net) = id.and_then(|id| self.wire_net(id)) {
            self.highlight_net = Some(net);
        }
        self.adopt_legacy_selection();
        self.load_properties();
        if !self.si_focus_guard {
            self.si_focus = None;
        }
    }
    /// Make `sel` the one selection and project it onto the older fields.
    ///
    /// Why: the tree, the canvas, Properties and Manufacture all read the same value.
    ///
    /// # Rules
    /// - A net also lights its copper (`highlight_net`); leaving a net clears that light.
    /// - Picking a layer lights it on the canvas, as a click on its tree row does.
    ///
    /// # Dependencies
    /// - crates/ui-egui/src/selection.rs (the value and its rules)
    ///
    /// # Do not
    /// - Write `selected` or `tree.selected_key` for a new selection; call this.
    pub(crate) fn select_subject(&mut self, sel: selection::Selection) {
        self.edit.last_click = None;
        let was_net = match self.subject {
            selection::Selection::Net(n) => Some(n),
            _ => None,
        };
        let key = sel.legacy_key(self.tree.selected_key.as_deref());
        self.selected = sel.object();
        self.edit.extra.clear();
        self.selected_unit = 1;
        if self.selected.is_some() {
            self.outline_ui.clear_pick();
        }
        self.tree.selected_key = key;
        match &sel {
            selection::Selection::Net(n) => self.highlight_net = Some(*n),
            _ if was_net.is_some() && self.highlight_net == was_net => self.highlight_net = None,
            _ => {}
        }
        self.subject_seen = (self.selected, self.tree.selected_key.clone());
        self.subject = sel;
        self.load_properties();
        if !self.si_focus_guard {
            self.si_focus = None;
        }
    }
    /// Turn a write to `selected` or `tree.selected_key` into the new value.
    ///
    /// Why: older code still sets those two fields; this keeps `subject` equal to them.
    pub(crate) fn adopt_legacy_selection(&mut self) {
        let now = (self.selected, self.tree.selected_key.clone());
        if now != self.subject_seen {
            self.subject = selection::Selection::from_legacy(now.0, now.1.as_deref());
            self.subject_seen = now;
        }
    }
    /// Copies position and value fields from the selected component or footprint.
    fn load_properties(&mut self) {
        if let Some(id) = self.selected {
            if let Some(c) = self.project.component(id) {
                if c.unit_placement(self.selected_unit).is_none() {
                    self.selected_unit = 1;
                }
                self.value = c.value.clone();
                let position = c
                    .unit_placement(self.selected_unit)
                    .map(|p| p.0)
                    .unwrap_or(c.position);
                self.x = position.x;
                self.y = position.y;
            } else if let Some(f) = self.project.footprint(id) {
                self.x = f.position.x;
                self.y = f.position.y;
                if let Some(c) = self.project.component(f.component) {
                    self.value = c.value.clone();
                }
            }
        }
    }
    /// Switches the main tab, normalizes selection across schematic and board, resets the tool.
    ///
    fn change_tab(&mut self, tab: Tab) {
        if tab != Tab::Pcb {
            self.key_cursor = None;
        }
        if tab == Tab::Pcb
            && let Some(c) = self.selected.and_then(|id| self.project.component(id))
        {
            self.selected = self
                .project
                .board
                .footprints
                .iter()
                .find(|f| f.component == c.id)
                .map(|f| f.id);
        }
        if tab == Tab::Schematic
            && let Some(f) = self.selected.and_then(|id| self.project.footprint(id))
        {
            self.selected = Some(f.component);
        }
        self.closed_tabs.retain(|t| *t != tab);
        // Rules and Settings are pages, not canvases: going to one or coming
        // back from one keeps the user's zoom and pan.
        let page = |t: Tab| matches!(t, Tab::Rules | Tab::Settings);
        if !page(tab) && !page(self.tab) {
            self.needs_fit = true;
        }
        self.tour.note_tab_change(pcbcraft_clock::instant_now());
        self.tab = tab;
        self.tool = Tool::Select;
        self.drag = None;
        self.load_properties();
    }
    /// True while the sheet row `row` (`symbols`, `power`, `drawing` or
    /// `title`) of page `page` is not hidden in the Layers tree.
    ///
    /// # Dependencies
    /// - `crates/ui-egui/src/layers_tree.rs` `page_row_name` builds the stored name.
    fn page_row_shown(&self, page: Id, row: &str) -> bool {
        self.layer_shown(&layers_tree::page_row_name(page, row))
    }
    /// True when the layer name is not in the stored hidden set.
    ///
    /// # Dependencies
    /// - crates/ui-egui/src/layer_visibility.rs
    fn layer_shown(&self, name: &str) -> bool {
        !layer_visibility::hidden_contains_legacy(&self.preferences.hidden_layers, name)
    }
    pub(crate) fn board_sub_effective(
        &self,
        side_path: &str,
        sub: layer_visibility::SubLayer,
    ) -> bool {
        layer_visibility::sub_effective(&self.preferences.hidden_layers, side_path, sub)
    }
    pub(crate) fn board_sub_effective_on_layer(
        &self,
        layer: pcbcraft_doc::Layer,
        sub: layer_visibility::SubLayer,
    ) -> bool {
        let side = layer_visibility::side_path_for_layer(
            usize::from(self.project.copper_layer_count()),
            layer,
        );
        self.board_sub_effective(&side, sub)
    }
    /// Settings tab: stack presets, layer records, finish, thickness and substrate.
    ///
    /// # Rules
    /// - Stack edits go through `run` and `tool_call` engine commands.
    ///
    /// # Dependencies
    /// - crates/engine/src/lib.rs
    ///
    /// # Do not
    /// - Write stackup fields on `project` without an engine command.
    fn stackup_section(&mut self, ui: &mut egui::Ui) {
        ui.label(
            egui::RichText::new(t!("board.stackup_section.board_stackup"))
                .size(10.0)
                .color(self.muted()),
        );
        ui.label(
            egui::RichText::new(t!("board.stackup_section.the_physical_board_copper_core"))
                .small()
                .color(self.muted()),
        );
        ui.label(
            egui::RichText::new(t!("board.stackup_section.start_from_a_shape"))
                .size(10.0)
                .color(self.muted()),
        );
        ui.horizontal_wrapped(|ui| {
            const PRESETS: [StackShape; 3] = [
                (
                    "board.stackup_section.two_layers_1_6_mm",
                    "board.stackup_section.the_usual_starter_board_copper",
                    &[
                        ("Top copper", "copper", 0.035),
                        ("Core", "core", 1.53),
                        ("Bottom copper", "copper", 0.035),
                    ],
                ),
                (
                    "board.stackup_section.two_layers_thin_1_0",
                    "board.stackup_section.a_slimmer_board_for_tight",
                    &[
                        ("Top copper", "copper", 0.035),
                        ("Core", "core", 0.93),
                        ("Bottom copper", "copper", 0.035),
                    ],
                ),
                (
                    "board.stackup_section.four_layers",
                    "board.stackup_section.two_extra_inner_copper_layers",
                    &[
                        ("Top copper", "copper", 0.035),
                        ("Prepreg", "prepreg", 0.2),
                        ("Inner 1", "copper", 0.035),
                        ("Core", "core", 0.86),
                        ("Inner 2", "copper", 0.035),
                        ("Prepreg 2", "prepreg", 0.2),
                        ("Bottom copper", "copper", 0.035),
                    ],
                ),
            ];
            for (title, help, layers) in PRESETS {
                if ui
                    .tap_button(pcbcraft_text::lookup(title, &[]))
                    .on_hover_text(t!(
                        "board.stackup_section.help_choosing_it_replaces_whatever.tip",
                        help = pcbcraft_text::lookup(help, &[])
                    ))
                    .clicked()
                {
                    self.tool_call("board.clear_layer_records", serde_json::json!({}));
                    for (name, kind, thickness) in layers {
                        self.tool_call(
                            "board.set_layer_record",
                            serde_json::json!({"name": name, "kind": kind, "thickness": thickness}),
                        );
                    }
                }
            }
        });
        if self.project.board.layer_records.is_empty() {
            ui.label(
                egui::RichText::new(t!("board.stackup_section.nothing_recorded_yet_this_board"))
                    .small()
                    .color(self.muted()),
            );
        }
        for record in self.project.board.layer_records.clone() {
            let editing = self
                .stack_edit
                .as_ref()
                .is_some_and(|(name, _, _)| *name == record.name);
            ui.group(|ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(&record.name).strong());
                    ui.label(t!(
                        "board.stackup_section.v0_thickness_mm",
                        v0 = role_label(&record.kind),
                        thickness = format!("{:.3}", record.thickness)
                    ))
                    .on_hover_text(t!("board.stackup_section.v0_thickness_mm.tip"));
                    if !editing
                        && ui
                            .tap_button(t!("board.stackup_section.tune"))
                            .on_hover_text(t!("board.stackup_section.tune.tip"))
                            .clicked()
                    {
                        self.stack_edit = Some((
                            record.name.clone(),
                            role_label(&record.kind),
                            record.thickness,
                        ));
                    }
                });
                if editing {
                    let Some((_, label, thickness)) = self.stack_edit.as_mut() else {
                        return;
                    };
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt(("stack-kind", record.name.clone()))
                            .selected_text(label.clone())
                            .show_ui(ui, |ui| {
                                for (_, words) in STACK_ROLES {
                                    if ui
                                        .selectable_label(label == words, words)
                                        .on_hover_text(t!(
                                            "board.stackup_section.what_this_layer_does_in.tip"
                                        ))
                                        .clicked()
                                    {
                                        *label = (*words).to_owned();
                                        ui.close();
                                    }
                                }
                            })
                            .response
                            .on_hover_text(t!("board.stackup_section.pick_what_this_layer_is.tip"))
                            .named(&t!("a11y.layer_kind"));
                        ui.add(crate::number_entry::localized_active(
                            egui::DragValue::new(thickness)
                                .speed(0.01)
                                .range(0.0..=100.0)
                                .suffix(format!(" {}", t!("unit.mm"))),
                            2,
                        ))
                        .on_hover_text(t!("unit.mm.tip"))
                        .named(&t!("a11y.layer_thickness"));
                    });
                    let apply = ui
                        .button(t!("board.stackup_section.apply"))
                        .on_hover_text(t!("board.stackup_section.apply.tip"))
                        .named(&t!("board.stackup_section.apply.name"))
                        .clicked();
                    let cancel = ui
                        .tap_button(t!("board.stackup_section.cancel"))
                        .on_hover_text(t!("board.stackup_section.cancel.tip"))
                        .clicked();
                    if apply {
                        if let Some((name, label, thickness)) = self.stack_edit.take()
                            && let Some(token) = role_token(&label)
                        {
                            self.run(
                                "board.set_layer_record",
                                json!({"name": name, "kind": token, "thickness": thickness}),
                            );
                        }
                    } else if cancel {
                        self.stack_edit = None;
                    }
                }
            });
        }
        if !self.project.board.layer_records.is_empty() {
            let total: f64 = self
                .project
                .board
                .layer_records
                .iter()
                .map(|r| r.thickness)
                .sum();
            ui.label(
                egui::RichText::new(t!(
                    "board.stackup_section.recorded_layers_add_up_to",
                    total = format!("{:.3}", total)
                ))
                .small()
                .color(self.muted()),
            );
        }
        ui.horizontal_wrapped(|ui| {
            ui.add(
                crate::targets::text_field(&mut self.stack_name)
                    .desired_width(150.0)
                    .hint_text(t!("board.stackup_section.layer_name")),
            )
            .named(&t!("board.stackup_section.layer_name"))
            .on_hover_text(t!("board.stackup_section.layer_name.tip"));
            egui::ComboBox::from_id_salt("stack-add-kind")
                .selected_text(self.stack_kind.clone())
                .show_ui(ui, |ui| {
                    for (_, words) in STACK_ROLES {
                        if ui
                            .selectable_label(self.stack_kind == words, words)
                            .on_hover_text(t!("board.stackup_section.what_this_layer_does_in.tip"))
                            .clicked()
                        {
                            self.stack_kind = (*words).to_owned();
                            ui.close();
                        }
                    }
                })
                .response
                .on_hover_text(t!("board.stackup_section.pick_what_this_layer_is.tip"))
                .named(&t!("a11y.new_layer_kind"));
            ui.add(crate::number_entry::localized_active(
                egui::DragValue::new(&mut self.stack_thickness)
                    .speed(0.01)
                    .range(0.0..=100.0)
                    .suffix(format!(" {}", t!("unit.mm"))),
                2,
            ))
            .on_hover_text(t!("unit.mm.tip"))
            .named(&t!("a11y.new_layer_thickness"));
            if ui
                .add_enabled(
                    !self.stack_name.trim().is_empty(),
                    egui::Button::new(t!("board.stackup_section.add_layer")),
                )
                .on_hover_text(t!("board.stackup_section.add_layer.tip"))
                .clicked()
                && let Some(token) = role_token(&self.stack_kind.clone())
            {
                let name = self.stack_name.trim().to_owned();
                self.run(
                    "board.set_layer_record",
                    json!({"name": name, "kind": token, "thickness": self.stack_thickness}),
                );
                self.stack_name.clear();
            }
        });
        if !self.project.board.layer_records.is_empty()
            && ui
                .button(t!("board.stackup_section.back_to_a_plain_two"))
                .on_hover_text(t!("board.stackup_section.back_to_a_plain_two.tip"))
                .clicked()
        {
            self.stack_edit = None;
            self.run("board.clear_layer_records", json!({}));
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(t!("board.stackup_section.finish"));
            egui::ComboBox::from_id_salt("board-finish")
                .selected_text(self.project.board.finish.clone())
                .show_ui(ui, |ui| {
                    for finish in ["HASL", "Lead-free HASL", "ENIG", "OSP", "Immersion silver"] {
                        if ui
                            .selectable_label(self.project.board.finish == finish, finish)
                            .on_hover_text(t!(
                                "board.stackup_section.a_common_coating_for_exposed.tip"
                            ))
                            .clicked()
                        {
                            self.run("board.set_finish", json!({"finish": finish}));
                            ui.close();
                        }
                    }
                })
                .response
                .on_hover_text(t!(
                    "board.stackup_section.the_coating_on_exposed_copper.tip"
                ))
                .named(&t!("settings.project.finish.surface"));
        });
        self.via_covering_default_controls(ui);
        ui.horizontal(|ui| {
            ui.label(t!("board.stackup_section.thickness"));
            ui.add(crate::number_entry::localized_active(
                egui::DragValue::new(&mut self.notes_thick)
                    .speed(0.01)
                    .range(0.2..=100.0)
                    .suffix(format!(" {}", t!("unit.mm"))),
                2,
            ))
            .on_hover_text(t!("unit.mm2.tip"))
            .named(&t!("board.stackup_section.thickness"));
            if ui
                .button(t!("board.stackup_section.set_thickness"))
                .on_hover_text(t!("board.stackup_section.set_thickness.tip"))
                .named(&t!("a11y.apply_thickness"))
                .clicked()
            {
                let thickness = self.notes_thick;
                self.run("board.set_stackup", json!({"thickness": thickness}));
            }
        });
        ui.horizontal(|ui| {
            ui.label(t!("board.stackup_section.substrate"));
            ui.add(crate::number_entry::localized_active(
                egui::DragValue::new(&mut self.notes_er)
                    .speed(0.05)
                    .range(1.0..=20.0),
                3,
            ))
            .on_hover_text(t!(
                "board.stackup_section.how_the_material_between_layers.tip"
            ))
            .named(&t!("a11y.substrate_dielectric_constant"));
            if ui
                .button(t!("board.stackup_section.set_substrate"))
                .on_hover_text(t!("board.stackup_section.set_substrate.tip"))
                .named(&t!("a11y.apply_substrate"))
                .clicked()
            {
                let er = self.notes_er;
                self.run("board.set_stackup", json!({"er": er}));
            }
        });
        let mut plated = self
            .project
            .board
            .machining
            .as_ref()
            .and_then(|m| m.edge_plating)
            .unwrap_or(false);
        if ui
            .checkbox(&mut plated, t!("board.stackup_section.plated_board_edge"))
            .on_hover_text(t!("board.stackup_section.plated_board_edge.tip"))
            .clicked()
        {
            self.run("board.set_machining", json!({"edge_plating": plated}));
        }
    }
    /// Properties panel: lists mounting holes, tunes diameter, deletes through `run`.
    ///
    /// # Dependencies
    /// - crates/ui-egui/src/properties.rs
    fn holes_section(&mut self, ui: &mut egui::Ui) {
        ui.label(
            egui::RichText::new(t!("board.holes_section.mounting_holes"))
                .size(10.0)
                .color(self.muted()),
        );
        if self.project.board.holes.is_empty() {
            ui.label(
                egui::RichText::new(t!("board.holes_section.no_drilled_holes_yet_press"))
                    .small()
                    .color(self.muted()),
            );
            return;
        }
        for hole in self.project.board.holes.clone() {
            let edit = self.hole_edit.filter(|(id, _)| *id == hole.id);
            ui.horizontal(|ui| {
                ui.label(format!("{} ", t!("board.holes_section.text")));
                if let Some((_, mut diameter)) = edit {
                    ui.add(crate::number_entry::localized_active(
                        egui::DragValue::new(&mut diameter)
                            .speed(0.05)
                            .range(0.05..=25.0)
                            .suffix(format!(" {}", t!("unit.mm"))),
                        3,
                    ))
                    .named(&t!("a11y.hole_size"))
                    .on_hover_text(t!("unit.mm3.tip"));
                    if ui
                        .button(t!("board.holes_section.apply"))
                        .on_hover_text(t!("board.holes_section.apply.tip"))
                        .clicked()
                    {
                        self.hole_edit = None;
                        self.run(
                            "board.hole_set_size",
                            json!({"id": hole.id, "diameter": diameter}),
                        );
                    }
                    if ui
                        .button(t!("board.holes_section.cancel"))
                        .on_hover_text(t!("board.holes_section.cancel.tip"))
                        .clicked()
                    {
                        self.hole_edit = None;
                    }
                    if let Some((held_id, held)) = &mut self.hole_edit
                        && *held_id == hole.id
                    {
                        *held = diameter;
                    }
                } else {
                    if hole.is_slot() {
                        ui.label(t!(
                            "board.holes_section.diameter_mm_slot_length_mm",
                            diameter = format!("{:.2}", hole.diameter),
                            length = format!("{:.2}", hole.length()),
                            x = format!("{:.1}", hole.position.x),
                            y = format!("{:.1}", hole.position.y)
                        ))
                        .on_hover_text(t!("board.holes_section.diameter_mm_slot_length_mm.tip"));
                    } else {
                        ui.label(t!(
                            "board.holes_section.diameter_mm_at_x_y",
                            diameter = format!("{:.2}", hole.diameter),
                            x = format!("{:.1}", hole.position.x),
                            y = format!("{:.1}", hole.position.y)
                        ));
                    }
                    if ui
                        .tap_button(t!("board.holes_section.tune"))
                        .on_hover_text(t!("board.holes_section.tune.tip"))
                        .clicked()
                    {
                        self.hole_edit = Some((hole.id, hole.diameter));
                    }
                }
                if ui
                    .tap_button(t!("board.holes_section.text2"))
                    .on_hover_text(t!("board.holes_section.text2.tip"))
                    .clicked()
                {
                    self.hole_edit = None;
                    self.run("object.delete", json!({"id": hole.id}));
                }
            });
        }
    }

    /// Properties panel: lists fiducials, tunes size and layer, removes through `run`.
    ///
    /// # Dependencies
    /// - crates/ui-egui/src/properties.rs
    fn fiducials_section(&mut self, ui: &mut egui::Ui) {
        ui.label(
            egui::RichText::new(t!("board.fiducials_section.assembly_marks"))
                .size(10.0)
                .color(self.muted()),
        );
        if self.project.board.fiducials.is_empty() {
            ui.label(
                egui::RichText::new(t!("board.fiducials_section.no_assembly_marks_yet_press"))
                    .small()
                    .color(self.muted()),
            );
            return;
        }
        for fid in self.project.board.fiducials.clone() {
            let edit = self.fiducial_edit.filter(|(id, _, _)| *id == fid.id);
            ui.horizontal(|ui| {
                ui.label(format!("{} ", t!("board.fiducials_section.text")));
                if let Some((_, mut diameter, mut front)) = edit {
                    ui.add(crate::number_entry::localized_active(
                        egui::DragValue::new(&mut diameter)
                            .speed(0.05)
                            .range(0.2..=10.0)
                            .suffix(format!(" {}", t!("unit.mm"))),
                        3,
                    ))
                    .on_hover_text(t!("unit.mm4.tip"))
                    .named(&t!("board.draw_tool_options.assembly_mark_size"));
                    if ui
                        .selectable_label(front, t!("board.fiducials_section.top"))
                        .on_hover_text(t!("board.fiducials_section.top.tip"))
                        .clicked()
                    {
                        front = true;
                    }
                    if ui
                        .selectable_label(!front, t!("board.fiducials_section.bottom"))
                        .on_hover_text(t!("board.fiducials_section.bottom.tip"))
                        .clicked()
                    {
                        front = false;
                    }
                    if ui
                        .button(t!("board.fiducials_section.apply"))
                        .on_hover_text(t!("board.fiducials_section.apply.tip"))
                        .clicked()
                    {
                        self.fiducial_edit = None;
                        self.run(
                            "board.fiducial_set",
                            json!({
                                "id": fid.id,
                                "diameter": diameter,
                                "layer": if front { "F.Cu" } else { "B.Cu" },
                            }),
                        );
                    }
                    if ui
                        .button(t!("board.fiducials_section.cancel"))
                        .on_hover_text(t!("board.fiducials_section.cancel.tip"))
                        .clicked()
                    {
                        self.fiducial_edit = None;
                    }
                    if let Some((held_id, held, held_front)) = &mut self.fiducial_edit
                        && *held_id == fid.id
                    {
                        *held = diameter;
                        *held_front = front;
                    }
                } else {
                    ui.label(t!(
                        "board.fiducials_section.diameter_mm_on_v1_at",
                        diameter = format!("{:.2}", fid.diameter),
                        v1 = if fid.layer == pcbcraft_doc::Layer::Front {
                            "Top"
                        } else {
                            "Bottom"
                        },
                        x = format!("{:.1}", fid.position.x),
                        y = format!("{:.1}", fid.position.y)
                    ));
                    if ui
                        .tap_button(t!("board.fiducials_section.tune"))
                        .on_hover_text(t!("board.fiducials_section.tune.tip"))
                        .clicked()
                    {
                        self.fiducial_edit = Some((
                            fid.id,
                            fid.diameter,
                            fid.layer == pcbcraft_doc::Layer::Front,
                        ));
                    }
                }
                if ui
                    .tap_button(t!("board.fiducials_section.text2"))
                    .on_hover_text(t!("board.fiducials_section.text2.tip"))
                    .clicked()
                {
                    self.fiducial_edit = None;
                    self.run("board.fiducial_remove", json!({"id": fid.id}));
                }
            });
        }
    }

    /// Rotates the selected component unit or board footprint by 90 degrees.
    ///
    /// # Do not
    /// - Rotate geometry without `component.rotate` or `footprint.rotate`.
    fn rotate(&mut self) {
        if let Some(id) = self.selected {
            if let Some(c) = self.project.component(id) {
                self.run(
                    "component.rotate",
                    json!({"id":id,"unit":self.selected_unit,"degrees":c.unit_placement(self.selected_unit).map(|p|p.1).unwrap_or(c.rotation)+90.0}),
                );
            } else if let Some(f) = self.project.footprint(id) {
                self.run(
                    "footprint.rotate",
                    json!({"id":id,"degrees":f.rotation+90.0}),
                );
            }
        }
    }
    fn net_for_selection(&self, id: Id) -> Option<Id> {
        if let Some(track) = self.project.board.tracks.iter().find(|t| t.id == id) {
            return Some(track.net);
        }
        if let Some(via) = self.project.board.vias.iter().find(|v| v.id == id) {
            return Some(via.net);
        }
        if let Some(fp) = self.project.footprint(id) {
            return fp.pads.iter().find_map(|p| p.net);
        }
        None
    }

    fn dispatch_shortcut(&mut self, action: keymap::KeyAction) {
        use keymap::KeyAction;
        match action {
            KeyAction::Undo => {
                self.tool_call("undo", json!({}));
            }
            KeyAction::Redo => {
                self.tool_call("redo", json!({}));
            }
            KeyAction::Save => {
                self.save_or_ask();
            }
            KeyAction::CommandPalette => {
                self.command_open = !self.command_open;
                self.command_focus = self.command_open;
                self.command_index = 0;
            }
            KeyAction::ToggleShortcutsHelp => {
                self.shortcuts_open = !self.shortcuts_open;
            }
            KeyAction::SymbolPalette => {
                self.palette = true;
            }
            KeyAction::WireTool => {
                self.arm_wire_tool();
            }
            KeyAction::RouteTool => {
                self.tool = Tool::Route(None);
            }
            KeyAction::MoveTool => {
                self.select_hover();
                self.tool = Tool::Move;
            }
            KeyAction::Rotate => {
                self.select_hover();
                self.rotate();
            }
            KeyAction::OpenInspector => {
                self.select_hover();
                self.load_properties();
            }
            KeyAction::ZoomFitDesign => {
                self.needs_fit = true;
            }
            KeyAction::ZoomToSelection => {
                self.needs_zoom_selection = true;
            }
            KeyAction::DeleteSelection => {
                if !self.remove_picked_corner() {
                    self.delete_selection();
                }
            }
            KeyAction::ReturnToSelect => {
                self.cancel_schematic_gestures();
                self.tool = Tool::Select;
                self.drag = None;
                self.palette = false;
                self.shortcuts_open = false;
                self.binding_capture = None;
                self.canvas_menu = None;
                self.edit.box_from = None;
                self.edit.box_to = None;
            }
            KeyAction::ViaTool => {
                self.tool = Tool::Via;
            }
            KeyAction::FlipHorizontal | KeyAction::MirrorVertical => {
                self.select_hover();
                let Some(id) = self.selected else {
                    return;
                };
                let axis = if matches!(action, KeyAction::FlipHorizontal) {
                    "horizontal"
                } else {
                    "vertical"
                };
                if self.project.footprint(id).is_some() {
                    self.run("footprint.mirror", json!({"id": id, "axis": axis}));
                } else if self.project.component(id).is_some() {
                    self.run("component.mirror", json!({"id": id, "axis": axis}));
                }
            }
            KeyAction::SelectConnected => {
                let Some(sel) = self.selected else {
                    return;
                };
                let Some(net) = self.net_for_selection(sel) else {
                    return;
                };
                let mut ids: Vec<Id> = self
                    .project
                    .board
                    .tracks
                    .iter()
                    .filter(|t| t.net == net)
                    .map(|t| t.id)
                    .collect();
                for via in &self.project.board.vias {
                    if via.net == net {
                        ids.push(via.id);
                    }
                }
                ids.sort_unstable();
                ids.dedup();
                if ids.is_empty() {
                    return;
                }
                if ids.len() == 1 {
                    self.highlight_net = Some(net);
                    self.select(Some(ids[0]));
                    return;
                }
                let at = ids.iter().position(|id| *id == sel).unwrap_or(0);
                let next = ids[(at + 1) % ids.len()];
                self.connected_cycle = at + 1;
                self.select(Some(next));
            }
            KeyAction::ToggleNetHighlight => {
                let Some(sel) = self.selected else {
                    return;
                };
                let Some(net) = self.net_for_selection(sel) else {
                    return;
                };
                self.highlight_net = if self.highlight_net == Some(net) {
                    None
                } else {
                    Some(net)
                };
            }
            KeyAction::LayerNext => self.step_route_layer(true),
            KeyAction::LayerPrev => self.step_route_layer(false),
            KeyAction::RepeatLastCommand => {
                if let Some((command, params)) = self.last_repeat.clone() {
                    self.run(&command, params);
                }
            }
            KeyAction::FindInTree => {
                self.tree_search_focus = true;
            }
            KeyAction::PaletteLineUp | KeyAction::PaletteLineDown | KeyAction::PaletteRun => {}
            KeyAction::ToggleAutoSync => {
                let next = !self.project.auto_sync;
                self.run("project.set_auto_sync", json!({"auto_sync": next}));
            }
            KeyAction::UpdateBoardFromSchematic => {
                if !self.project.auto_sync {
                    self.run("board.sync", json!({}));
                }
            }
            KeyAction::ToggleAssistant => {
                self.assistant_toggle();
            }
            KeyAction::RulesAndChecks => {
                self.open_rules_dialog();
            }
            KeyAction::MinimapPeek => {
                self.minimap.key_held = matches!(self.tab, Tab::Pcb | Tab::Schematic);
            }
            KeyAction::NudgeLeft => self.nudge_selection_left(),
            KeyAction::NudgeRight => self.nudge_selection_right(),
            KeyAction::NudgeUp => self.nudge_selection_up(),
            KeyAction::NudgeDown => self.nudge_selection_down(),
        }
    }

    /// Frame hook: resolves keymap chords and single-key tool arms when focus allows.
    ///
    /// # Rules
    /// - Skips while a context menu, text field or preferences sheet owns the keyboard.
    ///
    /// # Dependencies
    /// - crates/ui-egui/src/keymap.rs
    fn shortcuts(&mut self, ctx: &egui::Context) {
        // An open context menu owns the keys: its arrows, letters and Esc are not app shortcuts.
        if ui_kit::menu::any_open(ctx) {
            return;
        }
        if ctx.current_pass_index() > 0 {
            return;
        }
        if let Some(capture) = self.binding_capture {
            let cancelled =
                ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
            if cancelled {
                self.binding_capture = None;
                self.keymap_notice = t!("prefs.keys.cancelled");
                return;
            }
            ctx.input(|i| {
                for event in &i.events {
                    let egui::Event::Key {
                        key,
                        pressed: true,
                        repeat: false,
                        ..
                    } = event
                    else {
                        continue;
                    };
                    if *key == egui::Key::Escape {
                        continue;
                    }
                    let chord = keymap::chord_from_input(*key, i.modifiers);
                    let mut map = self.preferences.active_keymap_mut().clone();
                    match map.set_binding(capture, chord) {
                        Ok(()) => {
                            *self.preferences.active_keymap_mut() = map;
                            self.keymap_notice = t!(
                                "prefs.keys.now",
                                action = keymap::action_label(capture),
                                key = keymap::format_chord(chord)
                            );
                            self.binding_capture = None;
                        }
                        Err(err) => self.keymap_notice = err,
                    }
                    return;
                }
            });
            return;
        }
        if self.prefs_ui.open {
            return;
        }
        if self.field_has_keyboard(ctx) {
            return;
        }
        // The cursor goes first and consumes what it takes; a focused board
        // still answers every other shortcut.
        self.keyboard_cursor_input(ctx);
        let map = self.preferences.active_keymap().clone();
        let tab = self.tab;
        let command_open = self.command_open;
        let single_key = self.single_key_shortcuts_enabled();
        ctx.input(|i| {
            for event in &i.events {
                let egui::Event::Key {
                    key,
                    pressed: true,
                    repeat: false,
                    ..
                } = event
                else {
                    continue;
                };
                let chord = keymap::chord_from_input(*key, i.modifiers);
                if !single_key && !chord.ctrl && !chord.alt && is_character_shortcut_key(chord.key)
                {
                    continue;
                }
                if let Some(action) = map.resolve(chord, tab, command_open)
                    && !matches!(
                        action,
                        keymap::KeyAction::PaletteLineUp
                            | keymap::KeyAction::PaletteLineDown
                            | keymap::KeyAction::PaletteRun
                    )
                {
                    self.dispatch_shortcut(action);
                }
            }
        });
        if single_key {
            ctx.input(|i| {
                let workspace = if self.tab == Tab::Pcb {
                    tool_modifiers::Workspace::Board
                } else {
                    tool_modifiers::Workspace::Schematic
                };
                if matches!(self.tab, Tab::Schematic | Tab::Pcb) {
                    for hotkey in tool_modifiers::Hotkey::ALL {
                        if hotkey != tool_modifiers::Hotkey::Select
                            && hotkey.workspace().is_none_or(|w| w == workspace)
                            && i.key_pressed(self.preferences.modifiers.key_for(hotkey))
                        {
                            self.arm_hotkey(hotkey);
                        }
                    }
                }
            });
        }
    }

    pub(crate) fn single_key_shortcuts_enabled(&self) -> bool {
        self.preferences.single_key_shortcuts
    }

    /// Applies theme tokens and installs fonts on the first frame of a context.
    ///
    /// # Dependencies
    /// - crates/ui-egui/src/theme.rs
    /// - crates/ui-egui/src/fonts.rs
    fn style(&self, ctx: &egui::Context) -> bool {
        let fonts_key = egui::Id::new("design-fonts-installed");
        let fresh = !ctx.data(|d| d.get_temp::<bool>(fonts_key).unwrap_or(false));
        if fresh {
            fonts::install(ctx);
            ctx.data_mut(|d| d.insert_temp(fonts_key, true));
        }
        theme::apply(ctx, &theme::Tokens::for_dark(self.preferences.dark));
        let reduced = self.preferences.reduced_motion;
        ctx.style_mut_of(ctx.theme(), |s| {
            s.spacing.interact_size = Vec2::new(40.0, Self::MIN_TARGET);
            s.animation_time = if reduced { 0.0 } else { 1.0 / 12.0 };
        });
        fresh
    }
    /// Shared side or top panel frame for the app bar and dock chrome.
    fn dock_frame(style: &egui::Style) -> egui::Frame {
        egui::Frame::side_top_panel(style).inner_margin(egui::Margin::symmetric(16, 12))
    }
    /// The smallest side of any control a pointer must hit (WCAG 2.5.8).
    const MIN_TARGET: f32 = targets::MIN_TARGET;
    const APP_BAR_HEIGHT: f32 = 34.0;
    /// Left edge shared by the tab row, the tool strip and the page content.
    const PAGE_GUTTER: f32 = 28.0;
    /// The type scale: page title, section title, body, caption.
    const BODY: f32 = 14.0;
    const CAPTION: f32 = 12.0;
    /// Top app bar: brand control, File, Edit, View and Help menus, optional presence.
    fn header(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top("app-bar")
            .exact_size(Self::APP_BAR_HEIGHT)
            .frame(Self::dock_frame(ui.style()))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let label = egui::RichText::new(t!("app.name"))
                        .size(15.0)
                        .strong()
                        .color(self.ink());
                    let button = match brand::image(ui.ctx(), 20.0) {
                        Some(mark) => egui::Button::image_and_text(mark, label),
                        None => egui::Button::new(label),
                    };
                    let brand = ui.add(button.frame(false).min_size(Vec2::splat(Self::MIN_TARGET)));
                    a11y::name_control(&brand, "PCBCraft start screen", None);
                    if brand.on_hover_text(t!("app.brand.tip")).clicked() {
                        self.home_open = true;
                    }
                    if self.library.editor.mode == 0 {
                        ui.separator();
                        self.file_menu(ui);
                        self.edit_menu(ui);
                        self.view_menu(ui);
                        self.help_menu(ui);
                    }
                    // Inside the menu row: the bar is one row high, so anything below it is clipped.
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        self.cloud_title_bar(ui);
                    });
                });
            });
    }
    /// The tab row: Files, Schematic, Layout, Analyze, Manufacture and Library, left-aligned
    /// with the active tab underlined. Rules and Settings are reached from the
    /// File, Edit and View menus; Findings from View and the status bar counts.
    fn workbench_tabs(&mut self, ui: &mut egui::Ui) {
        const TAB_ANCHORS: [&str; 6] = [
            "shell.tab.files",
            "shell.tab.schematic",
            "shell.tab.layout",
            "shell.tab.analyze",
            "shell.tab.manufacture",
            "shell.tab.library",
        ];
        let shown: [(Tab, String); 6] = [
            (Tab::Files, t!("docks.workbench_tabs.files")),
            (Tab::Schematic, t!("docks.workbench_tabs.schematic")),
            (Tab::Pcb, t!("docks.workbench_tabs.layout")),
            (Tab::Analyze, t!("docks.workbench_tabs.analyze")),
            (Tab::PlotFiles, t!("docks.workbench_tabs.manufacture")),
            (Tab::Library, t!("docks.workbench_tabs.library")),
        ];
        let tokens = theme::tokens(ui.ctx());
        let labels: Vec<(Tab, String, String)> = shown
            .iter()
            .map(|(tab, label)| {
                (
                    *tab,
                    label.clone(),
                    t!(
                        "docks.workbench_tabs.switch_to_the_label_view2",
                        label = label
                    ),
                )
            })
            .collect();
        let mut current = labels
            .iter()
            .position(|(tab, ..)| {
                self.tab == *tab || (*tab == Tab::Pcb && self.tab == Tab::Board3d)
            })
            .unwrap_or(usize::MAX);
        let was = current;
        let items: Vec<ui_kit::tab_bar::TabItem<'_>> = labels
            .iter()
            .map(|(_, label, tip)| ui_kit::tab_bar::TabItem::new(label, tip))
            .collect();
        egui::Panel::top("tab-nav")
            .exact_size(theme::BAR_HEIGHT)
            .frame(
                egui::Frame::NONE
                    .fill(tokens.ground)
                    .inner_margin(egui::Margin::symmetric(8, 0)),
            )
            .show(ui, |ui| {
                // Another page (Rules, Settings) leaves `current` past the end: no tab is active.
                let mut index = current;
                let response = ui_kit::tab_bar::tab_bar(
                    ui,
                    "workbench-tabs",
                    &mut index,
                    &items,
                    ui_kit::tab_bar::TabSize::Nav,
                    Some(&TAB_ANCHORS),
                );
                if response.changed() {
                    current = index;
                }
            });
        if current != was
            && let Some((tab, ..)) = labels.get(current)
        {
            // The Layout workspace remembers whether it was in 3D.
            let remembered_3d = *tab == Tab::Pcb
                && self
                    .preferences
                    .layouts
                    .get("layout")
                    .is_some_and(|l| l.view_3d);
            self.change_tab(if remembered_3d { Tab::Board3d } else { *tab });
        }
    }
    /// The welcome overlay: start a design, run the wizard or open a path.
    ///
    /// # Rules
    /// - New designs and samples call `tool_call`; opening uses the Files flow or a typed path.
    ///
    /// # Dependencies
    /// - crates/ui-egui/src/files_home.rs
    fn start_home(&mut self, ui: &mut egui::Ui) {
        ui.ctx()
            .data_mut(|d| d.remove_temp::<Vec<Rect>>(start_tile_key()));
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(self.surface()))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            ui.add_space(36.0);
                            brand::mark(ui, 96.0);
                            ui.add_space(12.0);
                            ui.label(
                                egui::RichText::new(t!("dialogs.start_home.welcome_to_pcbcraft"))
                                    .size(30.0)
                                    .strong()
                                    .color(self.accent()),
                            );
                            ui.label(
                                egui::RichText::new(t!(
                                    "dialogs.start_home.draw_a_circuit_place_the"
                                ))
                                .size(14.0)
                                .color(self.muted()),
                            );
                            ui.add_space(24.0);
                            // Every tile is one column of the same width, so a title
                            // never shares a line with its description and never
                            // gets squeezed by it.
                            let tile_w = start_tile_width(ui.available_width());
                            let muted = self.muted();
                            if start_tile(
                                ui,
                                tile_w,
                                &t!("dialogs.start_home.new_design"),
                                Some(&t!("dialogs.start_home.begin_with_a_blank_page")),
                                muted,
                                &t!("dialogs.start_home.begin_with_a_blank_page.tip"),
                            )
                            .clicked()
                            {
                                self.tool_call("new_design", json!({}));
                                self.select(None);
                                self.home_open = false;
                            }
                            ui.add_space(6.0);
                            if start_tile(
                                ui,
                                tile_w,
                                &t!("setup.wizard.heading"),
                                None,
                                muted,
                                &t!("setup.wizard.reopen.tip"),
                            )
                            .clicked()
                            {
                                self.open_setup_wizard();
                                self.home_open = false;
                            }
                            ui.add_space(6.0);
                            if start_tile(
                                ui,
                                tile_w,
                                &t!("dialogs.start_home.worked_example"),
                                Some(&t!("dialogs.start_home.a_small_battery_resistor_and")),
                                muted,
                                &t!("dialogs.start_home.a_small_battery_resistor_and.tip"),
                            )
                            .clicked()
                            {
                                self.tool_call("sample_design", json!({}));
                                self.home_open = false;
                            }
                            ui.add_space(6.0);
                            if start_tile(
                                ui,
                                tile_w,
                                &t!("dialogs.start_home.showcase_board"),
                                Some(&t!("dialogs.start_home.a_four_layer_sensor_node_with")),
                                muted,
                                &t!("dialogs.start_home.a_four_layer_sensor_node_with.tip"),
                            )
                            .clicked()
                                && self.open_showcase()
                            {
                                self.home_open = false;
                            }
                            ui.add_space(6.0);
                            // The Open tile holds its own path box and button.
                            let pad = 12.0;
                            let inner_w = tile_w - 2.0 * pad;
                            let open_tile = egui::Frame::new()
                                .fill(ui.visuals().widgets.inactive.weak_bg_fill)
                                .stroke(ui.visuals().widgets.inactive.bg_stroke)
                                .corner_radius(ui.visuals().widgets.inactive.corner_radius)
                                .inner_margin(egui::Margin::same(
                                    (pad - ui.visuals().widgets.inactive.bg_stroke.width) as i8,
                                ))
                                .show(ui, |ui| {
                                    ui.set_width(inner_w);
                                    ui.vertical_centered(|ui| {
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(t!(
                                                    "dialogs.start_home.open_a_design_file"
                                                ))
                                                .size(16.0)
                                                .strong(),
                                            )
                                            .wrap(),
                                        );
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(if self.browser
                                                    && self.host.takes_bytes()
                                                {
                                                    t!("dialogs.start_home.pick_a_file_in_browser")
                                                } else {
                                                    t!("dialogs.start_home.type_a_path_or_pick")
                                                })
                                                .small()
                                                .color(muted),
                                            )
                                            .wrap(),
                                        );
                                    });
                                    ui.add_space(6.0);
                                    if self.browser && self.host.takes_bytes() {
                                        if ui
                                            .button(t!("dialogs.start_home.open"))
                                            .on_hover_text(t!(
                                                "dialogs.start_home.open_in_browser.tip"
                                            ))
                                            .clicked()
                                        {
                                            let _ = self.webfs_open();
                                        }
                                    } else {
                                        ui.horizontal_wrapped(|ui| {
                                            let path_box = ui
                                                .add(
                                                    crate::targets::text_field(&mut self.path)
                                                        .hint_text(t!(
                                                            "dialogs.start_home.design_file_path"
                                                        ))
                                                        .desired_width(if inner_w < 170.0 {
                                                            inner_w
                                                        } else {
                                                            inner_w - 80.0
                                                        }),
                                                )
                                                .named(&t!("dialogs.start_home.design_file_path"))
                                                .on_hover_text(t!(
                                                    "dialogs.start_home.design_file_path.tip"
                                                ));
                                            if self.home_path_focus {
                                                path_box.request_focus();
                                                self.home_path_focus = false;
                                            }
                                            if ui
                                                .button(t!("dialogs.start_home.open"))
                                                .on_hover_text(t!("dialogs.start_home.open.tip"))
                                                .clicked()
                                                && self
                                                    .tool_call("open", json!({"path": self.path}))
                                            {
                                                self.home_open = false;
                                            }
                                        });
                                    }
                                });
                            record_start_tile(ui.ctx(), open_tile.response.rect);
                            open_tile.response.on_hover_text(
                                if self.browser && self.host.takes_bytes() {
                                    t!("dialogs.start_home.open_in_browser.tip")
                                } else {
                                    t!("dialogs.start_home.type_a_path_or_pick.tip")
                                },
                            );
                            if cloud::available(self) {
                                ui.add_space(18.0);
                                ui.label(
                                    egui::RichText::new(t!("cloud.section_title"))
                                        .size(14.0)
                                        .strong(),
                                );
                                if self.cloud_browse {
                                    cloud::open_page(self, ui);
                                } else if ui
                                    .button(t!("cloud.browse"))
                                    .on_hover_text(t!("cloud.browse.tip"))
                                    .clicked()
                                {
                                    self.cloud_browse = true;
                                    cloud::start(self);
                                }
                            }
                            if !self.browser && !self.recent_designs.is_empty() {
                                ui.add_space(18.0);
                                ui.label(
                                    egui::RichText::new(t!(
                                        "dialogs.start_home.open_one_you_worked_on"
                                    ))
                                    .size(14.0)
                                    .strong(),
                                );
                                for design in self.recent_designs.clone() {
                                    if ui
                                        .add(
                                            egui::Button::new(egui::RichText::new(&design).small())
                                                .min_size(egui::vec2(300.0, 28.0)),
                                        )
                                        .on_hover_text(t!(
                                            "dialogs.start_home.open_this_design_again_where.tip"
                                        ))
                                        .clicked()
                                    {
                                        self.path = design;
                                        if self.tool_call("open", json!({"path": self.path})) {
                                            self.home_open = false;
                                        }
                                    }
                                }
                            }
                            ui.add_space(14.0);
                            ui.label(
                                egui::RichText::new(t!(
                                    "dialogs.start_home.press_escape_or_click_pcbcraft"
                                ))
                                .small()
                                .color(self.muted()),
                            );
                            ui.add_space(24.0);
                        });
                    });
            });
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.home_open = false;
        }
    }
    /// The File menu: new, open, save, compare, import, export and copy picture.
    ///
    /// # Rules
    /// - Save and export use the same engine tools as non-interactive callers; the browser uses webfs where needed.
    fn file_menu(&mut self, ui: &mut egui::Ui) {
        let save_shortcut = self
            .preferences
            .active_keymap()
            .chord_for(keymap::KeyAction::Save)
            .map(keymap::format_chord)
            .unwrap_or_default();
        let muted = self.muted();
        let file = ui.menu_button(t!("menu.file"), |ui| {
            if Self::menubar_row(
                ui,
                muted,
                &t!("menu.file.new"),
                "",
                &t!("menu.file.new.tip"),
                true,
                "",
            )
            .clicked()
            {
                self.tool_call("new_design", json!({}));
                self.select(None);
            }
            if Self::menubar_row(
                ui,
                muted,
                &t!("menu.file.open"),
                "",
                &t!("menu.file.open.tip"),
                true,
                "",
            )
            .clicked()
            {
                self.files_run(files_home::Command::Open);
                ui.close();
            }
            let recent_ready = !self.recent_designs.is_empty();
            let recent_tip = if recent_ready {
                t!("menu.file.open_recent.tip")
            } else {
                t!("menu.file.open_recent.none")
            };
            let recent = ui
                .add_enabled_ui(recent_ready, |ui| {
                    ui.menu_button(t!("menu.file.open_recent"), |ui| {
                        for path in self.recent_designs.clone() {
                            if Self::menubar_row(
                                ui,
                                muted,
                                &path,
                                "",
                                &t!("menu.file.open_recent.entry.tip"),
                                true,
                                "",
                            )
                            .clicked()
                            {
                                self.path = path;
                                if self.tool_call("open", json!({"path": self.path})) {
                                    self.select(None);
                                    self.home_open = false;
                                    self.change_tab(Tab::Schematic);
                                }
                                ui.close();
                            }
                        }
                    })
                })
                .inner;
            recent
                .response
                .on_hover_text(recent_tip)
                .on_disabled_hover_text(t!("menu.file.open_recent.none"));
            if Self::menubar_row(
                ui,
                muted,
                &t!("menu.file.save"),
                &save_shortcut,
                &t!("menu.file.save.tip"),
                true,
                "",
            )
            .clicked()
            {
                self.save_or_ask();
                ui.close();
            }
            if self.share.available()
                && self.cloud_share_document_id().is_some()
                && Self::menubar_row(
                    ui,
                    muted,
                    &t!("menu.file.share"),
                    "",
                    &t!("menu.file.share.tip"),
                    true,
                    "",
                )
                .clicked()
            {
                self.open_share_dialog();
                ui.close();
            }
            if Self::menubar_row(
                ui,
                muted,
                &t!("menu.file.save_as"),
                "",
                &t!("menu.file.save_as.tip"),
                true,
                "",
            )
            .clicked()
            {
                self.save_as_or_ask();
                ui.close();
            }
            if Self::menubar_row(
                ui,
                muted,
                &t!("menu.file.compare"),
                "",
                &t!("menu.file.compare.tip"),
                true,
                "",
            )
            .clicked()
            {
                self.compare_open = true;
                ui.close();
            }
            ui.separator();
            self.import_submenu(ui);
            self.export_submenu(ui);
            if Self::menubar_row(
                ui,
                muted,
                &t!("menu.file.copy_picture"),
                "",
                &t!("menu.file.copy_picture.tip"),
                true,
                "",
            )
            .clicked()
            {
                let ctx = ui.ctx().clone();
                self.copy_plot_to_clipboard(&ctx);
                ui.close();
            }
            ui.separator();
            let artifacts = !self.project.artifacts.is_empty();
            if Self::menubar_row(
                ui,
                muted,
                &t!("menu.file.generate_fabrication"),
                "",
                &if artifacts {
                    t!("menu.file.generate_fabrication.tip")
                } else {
                    t!("menu.file.generate_fabrication.none")
                },
                artifacts,
                &t!("menu.file.generate_fabrication.none"),
            )
            .clicked()
            {
                self.generate_fabrication_files();
                ui.close();
            }
            if Self::menubar_row(
                ui,
                muted,
                &t!("menu.file.project_settings"),
                "",
                &t!("menu.file.project_settings.tip"),
                true,
                "",
            )
            .clicked()
            {
                self.open_project_settings(project_settings::TAB_BOARD);
                ui.close();
            }
            ui.separator();
            if Self::menubar_row(
                ui,
                muted,
                &t!("menu.file.close"),
                "",
                &t!("menu.file.close.tip"),
                true,
                "",
            )
            .clicked()
            {
                self.files_run(files_home::Command::Close);
                ui.close();
            }
        });
        if self.capture.is_some() {
            self.edit
                .dialog
                .script
                .rects
                .insert("File", file.response.rect.center());
        }
        file.response.on_hover_text(t!("menu.file.tip"));
    }
    /// The Edit menu: undo, clipboard, preferences, rules, sync and unrouting.
    ///
    /// # Rules
    /// - Design edits use `tool_call` or `run`; undo and redo call `tool_call("undo", …)` and `tool_call("redo", …)` with empty JSON (no revision).
    fn edit_menu(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let map = self.preferences.active_keymap().clone();
        let shortcut = |action: keymap::KeyAction| {
            map.chord_for(action)
                .map(keymap::format_chord)
                .unwrap_or_default()
        };
        let chord = |key: egui::Key| ui_kit::menu::chord(&ctx, key);
        let muted = self.muted();
        let selected = self.selection_nonempty();
        ui.menu_button(t!("menu.edit"), |ui| {
            let (can_undo, can_redo) = self
                .session
                .lock()
                .map(|s| (s.can_undo(), s.can_redo()))
                .unwrap_or((false, false));
            if Self::menubar_row(
                ui,
                muted,
                &t!("menu.edit.undo"),
                &shortcut(keymap::KeyAction::Undo),
                &t!("menu.edit.undo.tip"),
                can_undo,
                &t!("menu.edit.undo.none"),
            )
            .clicked()
            {
                self.tool_call("undo", json!({}));
            }
            if Self::menubar_row(
                ui,
                muted,
                &t!("menu.edit.redo"),
                &shortcut(keymap::KeyAction::Redo),
                &t!("menu.edit.redo.tip"),
                can_redo,
                &t!("menu.edit.redo.none"),
            )
            .clicked()
            {
                self.tool_call("redo", json!({}));
            }
            ui.separator();
            if Self::menubar_row(
                ui,
                muted,
                &t!("menu.edit.cut"),
                &chord(egui::Key::X),
                &t!("menu.edit.cut.tip"),
                selected,
                &t!("menu.edit.cut.none"),
            )
            .clicked()
            {
                self.cut_selection(&ctx);
            }
            if Self::menubar_row(
                ui,
                muted,
                &t!("menu.edit.copy"),
                &chord(egui::Key::C),
                &t!("menu.edit.copy.tip"),
                selected,
                &t!("menu.edit.copy.none"),
            )
            .clicked()
            {
                self.copy_selection(&ctx);
            }
            if Self::menubar_row(
                ui,
                muted,
                &t!("menu.edit.paste"),
                &chord(egui::Key::V),
                &t!("menu.edit.paste.tip"),
                true,
                "",
            )
            .clicked()
            {
                self.paste_last_copy();
            }
            if Self::menubar_row(
                ui,
                muted,
                &t!("menu.edit.delete"),
                &shortcut(keymap::KeyAction::DeleteSelection),
                &t!("menu.edit.delete.tip"),
                selected,
                &t!("menu.edit.delete.none"),
            )
            .clicked()
            {
                self.delete_selection();
            }
            ui.separator();
            if Self::menubar_row(
                ui,
                muted,
                &t!("menu.edit.renumber"),
                "",
                &t!("menu.edit.renumber.tip"),
                true,
                "",
            )
            .clicked()
            {
                self.renumber_open = true;
                ui.close();
            }
            if Self::menubar_row(
                ui,
                muted,
                &t!("menu.edit.rules_checks"),
                &shortcut(keymap::KeyAction::RulesAndChecks),
                &t!("menu.edit.rules_checks.tip"),
                true,
                "",
            )
            .clicked()
            {
                self.open_rules_dialog();
                ui.close();
            }
            if Self::menubar_row(
                ui,
                muted,
                &t!("menu.edit.sync"),
                &shortcut(keymap::KeyAction::UpdateBoardFromSchematic),
                &t!("menu.edit.sync.tip"),
                true,
                "",
            )
            .clicked()
            {
                self.run("board.sync", json!({}));
                self.change_tab(Tab::Pcb);
            }
            ui.separator();
            if Self::menubar_row(
                ui,
                muted,
                &t!("menu.edit.preferences"),
                "",
                &t!("menu.edit.preferences.tip"),
                true,
                "",
            )
            .clicked()
            {
                self.open_preferences(preferences::TAB_APPEARANCE);
                ui.close();
            }
        })
        .response
        .on_hover_text(t!("menu.edit.tip"));
    }
    /// Switch the app's language; the next frame paints in it. A language
    /// that needs a fallback font (Japanese, Chinese) loads it too.
    ///
    /// # Dependencies
    /// `fonts.rs` (`load_for_language`, `add_fallback`).
    fn set_language(&mut self, ctx: &egui::Context, tag: &str) {
        self.preferences.language = tag.to_string();
        self.catalog = std::sync::Arc::new(pcbcraft_text::Catalog::for_language(tag));
        pcbcraft_text::activate(&self.catalog);
        self.apply_fallback_font(ctx);
    }

    /// The language tag the user chose (`en`, `ja`, `zh`...), with `system`
    /// resolved. It can name a language with a font but no translation yet. The browser build reads it to fetch a font.
    pub fn language(&self) -> String {
        if self.preferences.language == "system" {
            pcbcraft_text::resolve_system_language()
        } else {
            self.preferences.language.clone()
        }
    }

    /// Load the fallback font for the showing language when it needs one. A
    /// missing file keeps the default fonts and says so in the status line.
    /// The browser build fetches its font in `apps/pcbcraft-web` instead.
    ///
    /// # Dependencies
    /// `fonts.rs` (`load_for_language`).
    ///
    /// # Do not
    /// Fail or block the app for a missing font; empty boxes are survivable.
    fn apply_fallback_font(&mut self, ctx: &egui::Context) {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(file) = fonts::load_for_language(ctx, &self.language()) {
            self.report_missing_font(file);
        }
        #[cfg(target_arch = "wasm32")]
        let _ = ctx;
    }

    /// Say in the status line that a language's font file could not be
    /// loaded. The browser build calls this when its fetch fails.
    pub fn report_missing_font(&mut self, file: &str) {
        self.message = pcbcraft_text::lookup("font.the_font_file_for_this", &[("file", file)]);
    }

    /// The View menu: pages that are not tabs.
    fn view_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button(t!("menu.view"), |ui| {
            for (label, tip, act) in [
                (
                    t!("menu.view.analyze"),
                    t!("menu.view.analyze.tip"),
                    ViewMenuAct::Tab(Tab::Analyze),
                ),
                (
                    t!("menu.view.checks"),
                    t!("menu.view.checks.tip"),
                    ViewMenuAct::Findings,
                ),
                (
                    t!("menu.view.rules"),
                    t!("menu.view.rules.tip"),
                    ViewMenuAct::Tab(Tab::Rules),
                ),
                (
                    t!("menu.view.board_settings"),
                    t!("menu.view.board_settings.tip"),
                    ViewMenuAct::Tab(Tab::Settings),
                ),
            ] {
                if ui.button(label).on_hover_text(tip).clicked() {
                    match act {
                        ViewMenuAct::Tab(tab) => self.change_tab(tab),
                        ViewMenuAct::Findings => {
                            self.open_sheet(bottom_sheet::SheetTab::Findings);
                        }
                    }
                    ui.close();
                }
            }
            if ui
                .button(t!("menu.view.library_sources"))
                .on_hover_text(t!("menu.view.library_sources.tip"))
                .clicked()
            {
                self.open_library_sources();
                ui.close();
            }
            if ui
                .button(t!("menu.view.reset_layout"))
                .on_hover_text(t!("menu.view.reset_layout.tip"))
                .clicked()
            {
                self.reset_layout();
                ui.close();
            }
        })
        .response
        .on_hover_text(t!("menu.view.tip"));
    }
    /// The Help menu: shortcuts, command list, guided tours and about.
    fn help_menu(&mut self, ui: &mut egui::Ui) {
        let help = ui.menu_button(t!("menu.help"), |ui| {
            if ui
                .button(t!("menu.help.shortcuts"))
                .on_hover_text(t!("menu.help.shortcuts.tip"))
                .clicked()
            {
                self.shortcuts_open = !self.shortcuts_open;
            }
            if ui
                .button(t!("menu.help.commands"))
                .on_hover_text(t!("menu.help.commands.tip"))
                .clicked()
            {
                self.command_open = !self.command_open;
                self.command_focus = self.command_open;
                self.command_index = 0;
            }
            let tours = ui.menu_button(t!("menu.help.tours"), |ui| {
                if self.browser {
                    ui.label(
                        egui::RichText::new(t!("menu.help.tours.browser_note"))
                            .small()
                            .color(self.muted()),
                    );
                    ui.separator();
                }
                for row in self.tour.menu_rows(&self.preferences.tour_progress) {
                    let label = pcbcraft_text::lookup(&row.list_key, &[]);
                    let detail = match row.action {
                        tour::state::MenuAction::Resume => {
                            let step = self
                                .preferences
                                .tour_progress
                                .get(&row.id)
                                .map(|r| r.step + 1)
                                .unwrap_or(1);
                            pcbcraft_text::lookup(&row.detail_key, &[("step", &step.to_string())])
                        }
                        tour::state::MenuAction::Restart | tour::state::MenuAction::Start => {
                            pcbcraft_text::lookup(&row.detail_key, &[])
                        }
                    };
                    if ui
                        .button(format!("{label} ({detail})"))
                        .on_hover_text(t!("menu.help.tours.row.tip", tour = label.as_str()))
                        .clicked()
                    {
                        self.tour.start_from_menu(
                            &mut self.preferences.tour_progress,
                            &row.id,
                            row.action,
                        );
                        ui.close();
                    }
                }
            });
            tour::anchor::anchor(ui, "menu.help.tours", &tours.response);
            tours.response.on_hover_text(t!("menu.help.tours.tip"));
            ui.separator();
            if ui
                .button(t!("app.about"))
                .on_hover_text(t!("app.about.tip"))
                .clicked()
            {
                self.about_open = !self.about_open;
            }
            if ui
                .button(t!("app.report_bug"))
                .on_hover_text(t!("app.report_bug.tip"))
                .clicked()
            {
                let url = format!(
                    "https://github.com/wdunn001/pcbcraft/issues/new?labels=bug&title=Bug%20report&body=Version%20{}%0A",
                    env!("CARGO_PKG_VERSION")
                );
                ui.ctx().open_url(egui::OpenUrl::new_tab(url));
            }
            ui.label(
                egui::RichText::new(t!("app.version", version = env!("CARGO_PKG_VERSION")))
                    .small()
                    .color(self.muted()),
            )
            .on_hover_text(t!("app.version.tip"));
        });
        tour::anchor::anchor(ui, "shell.menu.help", &help.response);
        help.response.on_hover_text(t!("menu.help.tip"));
    }
    /// Open the in-app datasheet reader on the Library tab.
    pub(crate) fn open_datasheet(&mut self, ctx: &egui::Context, url: String) {
        // A PDF on this computer opens in the reader window with its text layer.
        if url.to_ascii_lowercase().starts_with("file://") {
            if !self.datasheet_pane.open_file_url(&url, ctx) {
                self.message = t!("datasheet.pane.open_failed");
            }
            return;
        }
        self.open_library_collections();
        self.library.editor.mode = 1;
        self.datasheet.open_source(ctx, url);
    }

    /// The datasheet address when the field holds a plain web link or a local PDF.
    fn datasheet_url(field: Option<&str>) -> Option<String> {
        let url = field?.trim();
        let lower = url.to_ascii_lowercase();
        let web = lower.starts_with("http://") || lower.starts_with("https://");
        // A local file is accepted only as a PDF, which the reader window draws as a page.
        let local_pdf = lower.starts_with("file://") && lower.ends_with(".pdf");
        ((web || local_pdf) && url.len() <= 2048 && !url.chars().any(char::is_whitespace))
            .then(|| url.to_owned())
    }
    /// Handle a pending datasheet extract request from the pane.
    fn datasheet_extract_frame(&mut self, ctx: &egui::Context) {
        let Some(doc) = self.datasheet_pane.take_extract_request() else {
            return;
        };
        // Build a part name from the pane title, sanitised to [A-Za-z0-9_-].
        let raw = if self.datasheet_pane.is_open() {
            self.project
                .files
                .iter()
                .find(|f| f.name.starts_with("datasheet"))
                .map(|f| f.name.clone())
                .unwrap_or_default()
        } else {
            String::new()
        };
        let part: String = raw
            .chars()
            .take(64)
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
            .collect();
        let part = if part.is_empty() { "datasheet" } else { &part };
        let result = pcbcraft_mcp::call_tool(
            &self.session,
            "datasheet.extract",
            &json!({
                "part": part,
                "document": doc
            }),
        );
        let rows = result
            .get("result")
            .and_then(|r| r.get("pins"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        self.message = t!("datasheet.pane.extract_done", rows = rows);
        ctx.request_repaint();
    }
    /// True when the window is too narrow to put the library dock beside the
    /// drawing (WCAG 1.4.10 reflow at 320 points). The dock steps aside and the
    /// Lib button opens the Library tab instead.
    fn narrow_window(ctx: &egui::Context) -> bool {
        aside::is_narrow(ctx.content_rect().width())
    }
    /// The left aside: tabs Layers (the unified tree, default) and Library.
    /// Context: the only panel left of the drawing; the Layers tree lives in
    /// `layers_tree.rs`, the Library tab keeps the parts list and part picker.
    fn browser(&mut self, ui: &mut egui::Ui) {
        if Self::narrow_window(ui.ctx()) {
            return;
        }
        // The Library tab gives its browser more room; the saved width is kept per panel id
        // and clamped to the range the window width allows.
        let id = if self.tab == Tab::Library {
            "left-aside-library"
        } else {
            "left-aside"
        };
        let widths = aside::aside_widths(ui.ctx().content_rect().width(), self.tab == Tab::Library);
        egui::Panel::left(id)
            .default_size(widths.left_default)
            .size_range(widths.left_min..=widths.left_max)
            .frame(egui::Frame::NONE.fill(ui.style().visuals.panel_fill))
            .show(ui, |ui| {
                self.left_aside_tabs(ui);
                ui.add_space(8.0);
                let tab = self.region().left_tab.clone();
                self.workspace().left_body(self, &tab, ui);
            });
    }
    /// The tab header of the left aside, from the workspace's `left_tabs`.
    ///
    /// # Rules
    /// A saved tab id the workspace no longer lists falls back to its first tab.
    ///
    /// # Do not
    /// Add a Hide button or an Add part button here; parts come from the
    /// Library cards.
    fn left_aside_tabs(&mut self, ui: &mut egui::Ui) {
        let tabs = self.workspace().left_tabs();
        if !tabs.iter().any(|t| t.id == self.region().left_tab) {
            self.region().left_tab = tabs[0].id.to_owned();
        }
        let labels: Vec<(String, String)> = tabs.iter().map(|t| ((t.label)(), (t.tip)())).collect();
        let items: Vec<ui_kit::tab_bar::TabItem<'_>> = labels
            .iter()
            .zip(tabs)
            .map(|((label, tip), tab)| {
                let mut item = ui_kit::tab_bar::TabItem::new(label, tip);
                item.icon = tab.icon;
                item
            })
            .collect();
        let mut current = tabs
            .iter()
            .position(|t| t.id == self.region().left_tab)
            .unwrap_or(0);
        let ws = self.workspace().id();
        let region_ids: Vec<String> = tabs
            .iter()
            .map(|t| tour::anchor::region_tab_id(ws, t.id))
            .collect();
        let region_refs: Vec<&str> = region_ids.iter().map(String::as_str).collect();
        let tokens = theme::tokens(ui.ctx());
        let response = egui::Frame::NONE
            .inner_margin(egui::Margin::symmetric(8, 0))
            .show(ui, |ui| {
                ui_kit::tab_bar::tab_bar(
                    ui,
                    "left-aside-tabs",
                    &mut current,
                    &items,
                    ui_kit::tab_bar::TabSize::Aside,
                    Some(&region_refs),
                )
            })
            .inner;
        let rule = ui.min_rect().bottom();
        ui.painter().hline(
            ui.max_rect().x_range(),
            rule,
            egui::Stroke::new(theme::BORDER, tokens.line),
        );
        if response.changed()
            && let Some(tab) = tabs.get(current)
        {
            self.region().left_tab = tab.id.to_owned();
        }
        if self.region().left_tab == "library" {
            self.tour_panel_hints(ui);
        }
    }
    /// Body of the Layers tab: the parts list and the layer tree.
    ///
    /// # Rules
    /// The tree itself lives in `layers_tree.rs`.
    fn left_layers_tab(&mut self, ui: &mut egui::Ui) {
        layers_tree::layers_tab(ui, self);
    }
    /// Body of the Library tab: part search and the project's parts.
    ///
    /// # Rules
    /// The browser itself lives in `library_dock.rs`.
    fn left_library_tab(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical()
            .id_salt("library-dock-scroll")
            .auto_shrink([false, false])
            .show_viewport(ui, |ui, viewport| {
                ui.add_space(8.0);
                egui::Frame::NONE
                    .inner_margin(egui::Margin::symmetric(12, 0))
                    .show(ui, |ui| self.library_body(ui, viewport));
            });
    }
    /// The Renumber parts window, opened from Edit: pick a letter, preview the
    /// new numbers, then write them as one undoable step.
    ///
    /// # Rules
    /// Nothing changes until Renumber is pressed; Preview runs a dry run.
    ///
    /// # Dependencies
    /// `crates/engine/src/lib.rs` for `components.reannotate`.
    ///
    /// # Do not
    /// Show it as a permanent block in a side panel.
    fn renumber_window(&mut self, ctx: &egui::Context) {
        if !self.renumber_open {
            return;
        }
        let mut open = true;
        egui::Window::new(t!("library.browser.renumber_title"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                if self.project.components.len() < 2 {
                    ui.label(t!("library.browser.renumber_nothing"));
                    return;
                }
                let mut prefixes: Vec<String> = self
                    .project
                    .components
                    .iter()
                    .map(|c| {
                        c.reference
                            .chars()
                            .take_while(char::is_ascii_alphabetic)
                            .collect::<String>()
                    })
                    .filter(|p| !p.is_empty())
                    .collect();
                prefixes.sort();
                prefixes.dedup();
                let mut pick = self
                    .renumber_plan
                    .clone()
                    .map_or_else(|| self.renumber_prefix.clone(), |(prefix, _)| prefix);
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt("renumber-prefix")
                        .selected_text(
                            pick.clone()
                                .unwrap_or_else(|| t!("library.browser.all_letters")),
                        )
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_label(pick.is_none(), t!("library.browser.all_letters"))
                                .on_hover_text(t!("library.browser.all_letters.tip"))
                                .clicked()
                            {
                                pick = None;
                                ui.close();
                            }
                            for prefix in &prefixes {
                                if ui
                                    .selectable_label(
                                        pick.as_deref() == Some(prefix.as_str()),
                                        prefix,
                                    )
                                    .on_hover_text(t!(
                                        "library.browser.only_renumber_the_parts_that.tip"
                                    ))
                                    .clicked()
                                {
                                    pick = Some(prefix.clone());
                                    ui.close();
                                }
                            }
                        })
                        .response
                        .named(&t!("a11y.renumber_prefix"))
                        .on_hover_text(t!("library.browser.renumber_one_kind_of_part.tip"));
                    if ui
                        .button(t!("library.browser.preview"))
                        .on_hover_text(t!("library.browser.preview.tip"))
                        .clicked()
                    {
                        let out = self.run_and_keep(
                            "components.reannotate",
                            json!({"dry_run": true, "prefix": pick}),
                        );
                        self.renumber_plan =
                            out.get("renamed").and_then(Value::as_array).map(|rows| {
                                (
                                    pick.clone(),
                                    rows.iter()
                                        .filter_map(|row| {
                                            let from = row.get("from")?.as_str()?.to_owned();
                                            let to = row.get("to")?.as_str()?.to_owned();
                                            Some((from, to))
                                        })
                                        .collect(),
                                )
                            });
                    }
                });
                if self.renumber_plan.is_none() {
                    self.renumber_prefix = pick.clone();
                }
                if let Some((_, plan)) = self.renumber_plan.clone() {
                    for (from, to) in plan.iter().take(12) {
                        ui.label(
                            egui::RichText::new(t!(
                                "library.browser.from_to",
                                from = from,
                                to = to
                            ))
                            .small()
                            .color(self.muted()),
                        );
                    }
                    ui.horizontal(|ui| {
                        if ui
                            .button(t!("library.browser.renumber"))
                            .on_hover_text(t!("library.browser.renumber.tip"))
                            .clicked()
                        {
                            self.renumber_plan = None;
                            self.run("components.reannotate", json!({"prefix": pick}));
                        }
                        if ui
                            .button(t!("library.browser.cancel"))
                            .on_hover_text(t!("library.browser.cancel.tip"))
                            .clicked()
                        {
                            self.renumber_plan = None;
                        }
                    });
                }
            });
        self.renumber_open = open;
    }
    /// The Library tab: the part browser only. The project's parts are in
    /// the Layers tree under Parts; Renumber parts is in the Edit menu.
    ///
    /// # Dependencies
    /// - crates/ui-egui/src/library_dock.rs
    fn library_body(&mut self, ui: &mut egui::Ui, viewport: egui::Rect) {
        self.library_dock_body(ui, viewport);
    }
    /// The Nets tab of the left dock: add, spotlight and rename connections.
    fn nets_tab(&mut self, ui: &mut egui::Ui) {
        if let Some(lit) = self.highlight_net
            && !self.project.nets.iter().any(|n| n.id == lit)
        {
            self.highlight_net = None;
        }
        if self
            .net_draft
            .as_ref()
            .is_some_and(|(id, _)| !self.project.nets.iter().any(|n| n.id == *id))
        {
            self.net_draft = None;
        }
        if self
            .net_editor
            .is_some_and(|id| !self.project.nets.iter().any(|n| n.id == id))
        {
            self.net_editor = None;
            self.pin_pick = None;
        }
        if ui
            .button(t!("schematic.nets_tab.new_net"))
            .on_hover_text(t!("schematic.nets_tab.new_net.tip"))
            .clicked()
        {
            let name = t!(
                "schematic.nets_tab.net_v0",
                v0 = self.project.nets.len() + 1
            );
            self.tool_call("net.create", json!({"name": name}));
            self.net_editor = self
                .project
                .nets
                .iter()
                .rev()
                .find(|n| n.name == name)
                .map(|n| n.id);
        }
        ui.add_space(4.0);
        let mut lengths: std::collections::BTreeMap<Id, (f64, usize)> = Default::default();
        for track in &self.project.board.tracks {
            let entry = lengths.entry(track.net).or_insert((0.0, 0));
            entry.0 += track_length(track);
        }
        for via in &self.project.board.vias {
            let entry = lengths.entry(via.net).or_insert((0.0, 0));
            entry.1 += 1;
        }
        if !self.project.nets.is_empty() {
            let total: f64 = lengths.values().map(|(length, _)| *length).sum();
            let routed = lengths.len();
            ui.label(
                egui::RichText::new(t!(
                    "schematic.nets_tab.total_mm_of_copper_routed",
                    total = format!("{:.1}", total),
                    routed = routed,
                    len = self.project.nets.len()
                ))
                .small()
                .color(self.muted()),
            )
            .on_hover_text(t!("schematic.nets_tab.total_mm_of_copper_routed.tip"));
        }
        for net in self.project.nets.clone() {
            if !self.tree_matches(&net.name) {
                continue;
            }
            let lit = self.highlight_net == Some(net.id);
            let renaming = self.net_draft.as_ref().is_some_and(|(id, _)| *id == net.id);
            ui.horizontal(|ui| {
                if ui
                    .add(
                        egui::Label::new(if lit { "\u{25cf}" } else { "\u{25cb}" })
                            .sense(egui::Sense::click()),
                    )
                    .on_hover_text(t!("schematic.nets_tab.spotlight_this_net_its_copper.tip"))
                    .clicked()
                {
                    self.highlight_net = if lit { None } else { Some(net.id) };
                }
                if renaming {
                    let Some((_, draft)) = self.net_draft.as_mut() else {
                        return;
                    };
                    ui.add(
                        crate::targets::text_field(draft)
                            .desired_width(120.0)
                            .hint_text(t!("schematic.nets_tab.net_name")),
                    )
                    .named(&t!("schematic.nets_tab.net_name"))
                    .on_hover_text(t!("schematic.nets_tab.net_name.tip"));
                    if ui
                        .button(t!("schematic.nets_tab.use_name"))
                        .on_hover_text(t!("schematic.nets_tab.use_name.tip"))
                        .clicked()
                    {
                        let name = draft.clone();
                        self.net_draft = None;
                        self.tool_call("net.rename", json!({"id": net.id, "name": name}));
                    }
                    if ui
                        .button(t!("schematic.nets_tab.cancel"))
                        .on_hover_text(t!("schematic.nets_tab.cancel.tip"))
                        .clicked()
                    {
                        self.net_draft = None;
                    }
                } else {
                    if ui
                        .selectable_label(lit, &net.name)
                        .on_hover_text(t!("schematic.nets_tab.spotlight_this_net_its_copper.tip"))
                        .clicked()
                    {
                        self.highlight_net = if lit { None } else { Some(net.id) };
                    }
                    if net.private {
                        ui.label(
                            egui::RichText::new(t!("schematic.nets_tab.private_badge"))
                                .small()
                                .color(self.muted()),
                        )
                        .on_hover_text(t!("schematic.nets_tab.private_badge.tip"));
                    }
                    if ui
                        .tap_button(t!("schematic.nets_tab.rename"))
                        .on_hover_text(t!("schematic.nets_tab.rename.tip"))
                        .clicked()
                    {
                        self.net_draft = Some((net.id, net.name.clone()));
                    }
                    let open = self.net_editor == Some(net.id);
                    if ui
                        .tap_button(if open {
                            t!("schematic.nets_tab.hide_pins")
                        } else {
                            t!("schematic.nets_tab.pins")
                        })
                        .on_hover_text(t!("schematic.nets_tab.show_or_hide_the_list.tip"))
                        .clicked()
                    {
                        self.net_editor = if open { None } else { Some(net.id) };
                        self.pin_pick = None;
                    }
                    if let Some((length, vias)) = lengths.get(&net.id) {
                        ui.label(
                            egui::RichText::new(t!(
                                "schematic.nets_tab.length_mm_vias_vias",
                                length = format!("{:.1}", length),
                                vias = vias
                            ))
                            .small()
                            .color(self.muted()),
                        )
                        .on_hover_text(t!("schematic.nets_tab.length_mm_vias_vias.tip"));
                    } else {
                        ui.label(
                            egui::RichText::new(t!("schematic.nets_tab.not_routed_yet"))
                                .small()
                                .color(self.muted()),
                        )
                        .on_hover_text(t!("schematic.nets_tab.not_routed_yet.tip"));
                    }
                }
            });
            if self.net_editor == Some(net.id) {
                let mut members: Vec<(String, PinRef)> = Vec::new();
                let mut spares: Vec<(String, PinRef)> = Vec::new();
                for comp in &self.project.components {
                    for pin in &comp.pins {
                        let label = if pin.name.is_empty() || pin.name == pin.number {
                            t!(
                                "schematic.nets_tab.reference_pin_number",
                                reference = comp.reference,
                                number = pin.number
                            )
                        } else {
                            t!(
                                "schematic.nets_tab.reference_pin_number_name",
                                reference = comp.reference,
                                number = pin.number,
                                name = pin.name
                            )
                        };
                        let r = PinRef {
                            component: comp.id,
                            pin: pin.number.clone(),
                            unit: None,
                        };
                        if pin.net == Some(net.id) {
                            members.push((label, r));
                        } else if pin.net.is_none() {
                            spares.push((label, r));
                        }
                    }
                }
                let mut pick = self.pin_pick.clone().unwrap_or_default();
                ui.indent(("net-pins", net.id), |ui| {
                    if members.is_empty() {
                        ui.label(
                            egui::RichText::new(t!(
                                "schematic.nets_tab.no_pins_on_this_connection"
                            ))
                            .size(10.0)
                            .color(self.muted()),
                        );
                    } else {
                        for (label, r) in &members {
                            ui.horizontal(|ui| {
                                ui.label(label);
                                if ui
                                    .tap_button(t!("schematic.nets_tab.text"))
                                    .on_hover_text(t!("schematic.nets_tab.text.tip"))
                                    .clicked()
                                {
                                    self.tool_call(
                                        "net.disconnect",
                                        json!({"net": net.id, "pins": [r]}),
                                    );
                                    self.pin_pick = None;
                                }
                            });
                        }
                    }
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt(("pin-pick", net.id))
                            .selected_text(if pick.is_empty() {
                                t!("schematic.nets_tab.choose_a_spare_pin")
                            } else {
                                pick.clone()
                            })
                            .show_ui(ui, |ui| {
                                for (label, _) in &spares {
                                    if ui
                                        .selectable_label(&pick == label, label)
                                        .on_hover_text(t!(
                                            "schematic.nets_tab.a_pin_that_is_not.tip"
                                        ))
                                        .clicked()
                                    {
                                        pick = label.clone();
                                        ui.close();
                                    }
                                }
                            })
                            .response
                            .named(&t!("a11y.pin_to_connect"))
                            .on_hover_text(t!("schematic.nets_tab.pick_a_pin_to_add.tip"));
                        if ui
                            .add_enabled(
                                !pick.is_empty(),
                                egui::Button::new(t!("schematic.nets_tab.connect")),
                            )
                            .on_hover_text(t!("schematic.nets_tab.connect.tip"))
                            .clicked()
                            && let Some((_, r)) = spares.iter().find(|(label, _)| *label == pick)
                        {
                            self.tool_call("net.connect", json!({"net": net.id, "pins": [r]}));
                            self.pin_pick = None;
                        }
                    });
                    if spares.is_empty() {
                        ui.label(
                            egui::RichText::new(t!("schematic.nets_tab.every_pin_in_this_design"))
                                .size(10.0)
                                .color(self.muted()),
                        );
                    }
                });
                self.pin_pick = if pick.is_empty() { None } else { Some(pick) };
            }
        }
        if self.project.nets.is_empty() {
            empty_state(ui, EMPTY_NETS, self.muted());
        }
        if let Some(lit) = self.highlight_net
            && let Some(net) = self.project.nets.iter().find(|n| n.id == lit)
        {
            let accent = self.accent();
            mixed_line::show_styled(
                ui,
                &self.catalog,
                "schematic.nets_tab.spotlighting_name_on_the_board",
                &[("name", net.name.as_str())],
                move |text| egui::RichText::new(text).size(10.0).color(accent),
            );
        }
    }
    /// Room for a full-page panel to breathe: wide side margins and one
    /// readable column, so nothing sits flush against the window edge.
    fn margined<T>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> T) -> T {
        egui::Frame::NONE
            .inner_margin(egui::Margin::symmetric(28, 20))
            .show(ui, |ui| {
                ui.set_max_width(ui.available_width().min(720.0));
                add(ui)
            })
            .inner
    }

    /// Everything that used to crowd the right-hand aside: how the app looks
    /// and every setting for the project as a whole.
    fn compare_kind_color(&self, kind: CompareKind) -> Color32 {
        match kind {
            CompareKind::Added => Color32::from_rgb(72, 187, 120),
            CompareKind::Changed => Color32::from_rgb(255, 183, 77),
        }
    }

    fn refresh_compare_tints(&mut self) {
        self.compare_tint.clear();
        let Some(diff) = self.compare_diff.clone() else {
            return;
        };
        for change in &diff.changes {
            let kind = match change.kind.as_str() {
                "added" => CompareKind::Added,
                "changed" => CompareKind::Changed,
                _ => continue,
            };
            self.compare_tint.insert(change.object, kind);
            if let Some(fp) = self
                .project
                .board
                .footprints
                .iter()
                .find(|f| f.id == change.object)
            {
                self.compare_tint.insert(fp.component, CompareKind::Changed);
            }
            if self
                .project
                .components
                .iter()
                .any(|c| c.id == change.object)
                && kind == CompareKind::Changed
                && let Some(fp) = self
                    .project
                    .board
                    .footprints
                    .iter()
                    .find(|f| f.component == change.object)
            {
                self.compare_tint.insert(fp.id, CompareKind::Changed);
            }
        }
    }

    pub(crate) fn run_design_compare(&mut self) -> Result<(), String> {
        let path = self.compare_baseline_path.trim();
        if path.is_empty() {
            return Err("pick a baseline design file to compare against".into());
        }
        let baseline = pcbcraft_io::load(std::path::Path::new(path))?;
        self.compare_with(&baseline);
        Ok(())
    }

    /// Diff the open design against `baseline`, tint what changed and report the count.
    pub(crate) fn compare_with(&mut self, baseline: &Project) {
        let diff = pcbcraft_io::project_diff(baseline, &self.project);
        let count = diff.changes.len();
        self.compare_diff = Some(diff);
        self.refresh_compare_tints();
        self.message = if count == 0 {
            t!("menu.file.compare.matches_baseline")
        } else {
            self.catalog
                .plural("menu.file.compare.changes", count as u64)
        };
    }

    fn compare_window(&mut self, ctx: &egui::Context) {
        let was_open = self.compare_open;
        let mut open = self.compare_open;
        egui::Window::new("Compare design")
            .open(&mut open)
            .collapsible(false)
            .show(ctx, |ui| {
                ui.set_width(ui.available_width());
                ui.add(
                    egui::Label::new(
                        "Compare the open design against an older saved file. Changed parts highlight on the schematic and board.",
                    )
                    .wrap(),
                );
                let picks = self.host.takes_bytes();
                if picks
                    && ui
                        .button(t!("menu.file.compare.choose"))
                        .on_hover_text(t!("menu.file.compare.choose.tip"))
                        .clicked()
                {
                    self.webfs_pick_baseline();
                }
                if !picks {
                    ui.label("Baseline file");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.compare_baseline_path)
                            .hint_text("path to the older design file")
                            .desired_width(ui.available_width()),
                    )
                    .on_hover_text(
                        "The saved design you want to diff against; your open design is the newer side.",
                    );
                }
                ui.horizontal_wrapped(|ui| {
                    if !picks && ui
                        .button("Run compare")
                        .on_hover_text(
                            "Load the baseline file and highlight what changed in the open design.",
                        )
                        .clicked()
                        && let Err(err) = self.run_design_compare()
                    {
                        self.message = err;
                    }
                    if ui
                        .button("Show text report")
                        .on_hover_text(
                            "Open a scrollable list of every change, for copying into a review note.",
                        )
                        .clicked()
                    {
                        self.compare_report_open = true;
                    }
                    if ui
                        .button("Stop comparing")
                        .on_hover_text("Clear highlights and return to normal editing.")
                        .clicked()
                    {
                        self.compare_diff = None;
                        self.compare_tint.clear();
                        self.compare_open = false;
                        self.compare_report_open = false;
                        self.webfs_clear_pick_wait();
                        self.message = "Compare ended.".into();
                    }
                });
                ui.separator();
                ui.add(
                    egui::Label::new(
                        "Legend: green tint means added, amber tint means changed. Removed items appear in the text report only.",
                    )
                    .wrap(),
                );
                if let Some(diff) = &self.compare_diff {
                    ui.add(
                        egui::Label::new(
                            self.catalog
                                .plural("menu.file.compare.report_records", diff.changes.len() as u64),
                        )
                        .wrap(),
                    );
                }
            });
        self.compare_open = open;
        if was_open && !self.compare_open {
            self.webfs_clear_pick_wait();
        }
        if self.compare_report_open {
            let mut report_open = self.compare_report_open;
            egui::Window::new("Compare report")
                .open(&mut report_open)
                .default_width(420.0)
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        if let Some(diff) = &self.compare_diff {
                            ui.monospace(diff.to_text());
                        } else {
                            ui.label("Run compare first to build a report.");
                        }
                    });
                });
            self.compare_report_open = report_open;
        }
    }

    /// Everything that used to crowd the right-hand aside: how the app looks
    fn settings_tab(&mut self, ui: &mut egui::Ui) {
        ui.heading(t!("settings.settings_tab.settings"));
        self.stackup_section(ui);
        if ui
            .button(t!("setup.wizard.open"))
            .on_hover_text(t!("setup.wizard.open.tip"))
            .clicked()
        {
            self.open_setup_wizard();
        }
        ui.add_space(16.0);
        ui.label(
            egui::RichText::new(t!("settings.settings_tab.schematic_and_board"))
                .size(10.0)
                .color(self.muted()),
        );
        let mut sync_on = self.project.auto_sync;
        if ui
            .checkbox(&mut sync_on, t!("settings.settings_tab.auto_sync"))
            .on_hover_text(t!("settings.settings_tab.auto_sync.tip"))
            .changed()
            && sync_on != self.project.auto_sync
        {
            self.run("project.set_auto_sync", json!({"auto_sync": sync_on}));
        }
        ui.add_space(16.0);
        ui.label(
            egui::RichText::new(t!("settings.settings_tab.routing"))
                .size(10.0)
                .color(self.muted()),
        );
        route_drag::shove_checkbox(self, ui);
        ui.add_space(16.0);
        ui.label(
            egui::RichText::new(t!("settings.settings_tab.board_geometry"))
                .size(10.0)
                .color(self.muted()),
        );
        field_help(ui, FIELD_HELP_BOARD, self.muted());
        ui.horizontal(|ui| {
            ui.label(t!("settings.settings_tab.w"));
            ui.add(crate::number_entry::localized_active(
                egui::DragValue::new(&mut self.width)
                    .speed(0.5)
                    .suffix(format!(" {}", t!("unit.mm"))),
                3,
            ))
            .named(&t!("a11y.board_width"))
            .on_hover_text(t!("settings.settings_tab.how_wide_the_board_is.tip"));
        });
        ui.horizontal(|ui| {
            ui.label(t!("settings.settings_tab.h"));
            ui.add(crate::number_entry::localized_active(
                egui::DragValue::new(&mut self.height)
                    .speed(0.5)
                    .suffix(format!(" {}", t!("unit.mm"))),
                3,
            ))
            .named(&t!("a11y.board_height"))
            .on_hover_text(t!("settings.settings_tab.how_tall_the_board_is.tip"));
        });
        if ui
            .button(t!("settings.settings_tab.apply_board_dimensions"))
            .on_hover_text(command_tip("board.resize"))
            .clicked()
        {
            self.run(
                "board.resize",
                json!({"width":self.width,"height":self.height}),
            );
        }
        ui.add_space(8.0);
        ui.label(
            egui::RichText::new(t!("settings.settings_tab.cut_out_hole"))
                .size(10.0)
                .color(self.muted()),
        );
        ui.label(
            egui::RichText::new(t!("settings.settings_tab.a_round_hole_anywhere_inside"))
                .small()
                .color(self.muted()),
        );
        ui.horizontal(|ui| {
            ui.label(t!("settings.settings_tab.x"));
            ui.add(crate::number_entry::localized_active(
                egui::DragValue::new(&mut self.cut_x)
                    .speed(0.5)
                    .suffix(format!(" {}", t!("unit.mm"))),
                3,
            ))
            .named(&t!("a11y.cutout_x"))
            .on_hover_text(t!("settings.settings_tab.cutout_x.tip"));
            ui.label(t!("settings.settings_tab.y"));
            ui.add(crate::number_entry::localized_active(
                egui::DragValue::new(&mut self.cut_y)
                    .speed(0.5)
                    .suffix(format!(" {}", t!("unit.mm"))),
                3,
            ))
            .named(&t!("a11y.cutout_y"))
            .on_hover_text(t!("settings.settings_tab.where_the_centre_of_the.tip"));
        });
        ui.horizontal(|ui| {
            ui.label(t!("settings.settings_tab.radius"));
            ui.add(crate::number_entry::localized_active(
                egui::DragValue::new(&mut self.cut_r)
                    .speed(0.1)
                    .range(0.1..=50.0)
                    .suffix(format!(" {}", t!("unit.mm"))),
                3,
            ))
            .named(&t!("settings.settings_tab.cutout_radius"))
            .on_hover_text(t!("settings.settings_tab.how_big_the_round_hole.tip"));
        });
        if ui
            .button(t!("settings.settings_tab.add_hole"))
            .on_hover_text(t!("settings.settings_tab.add_hole.tip"))
            .clicked()
        {
            self.run(
                "board.cutout.add",
                json!({"center":{"x":self.cut_x,"y":self.cut_y},"radius":self.cut_r}),
            );
        }
        ui.add_space(8.0);
        ui.label(
            egui::RichText::new(t!("settings.settings_tab.copper_pour"))
                .size(10.0)
                .color(self.muted()),
        );
        ui.label(
            egui::RichText::new(t!("settings.settings_tab.a_solid_rectangle_of_copper"))
                .small()
                .color(self.muted()),
        );
        if !self.project.nets.is_empty() && !self.project.nets.iter().any(|n| n.id == self.pour_net)
        {
            self.pour_net = self.project.nets[0].id;
        }
        ui.horizontal(|ui| {
            ui.label(t!("settings.settings_tab.x"));
            ui.add(crate::number_entry::localized_active(
                egui::DragValue::new(&mut self.pour_x)
                    .speed(0.5)
                    .suffix(format!(" {}", t!("unit.mm"))),
                3,
            ))
            .named(&t!("a11y.pour_x"))
            .on_hover_text(t!("settings.settings_tab.pour_x.tip"));
            ui.label(t!("settings.settings_tab.y"));
            ui.add(crate::number_entry::localized_active(
                egui::DragValue::new(&mut self.pour_y)
                    .speed(0.5)
                    .suffix(format!(" {}", t!("unit.mm"))),
                3,
            ))
            .named(&t!("a11y.pour_y"))
            .on_hover_text(t!("settings.settings_tab.where_the_bottom_side_of.tip"));
        });
        ui.horizontal(|ui| {
            ui.label(t!("settings.settings_tab.w"));
            ui.add(crate::number_entry::localized_active(
                egui::DragValue::new(&mut self.pour_w)
                    .speed(0.5)
                    .range(1.0..=500.0)
                    .suffix(format!(" {}", t!("unit.mm"))),
                3,
            ))
            .named(&t!("a11y.pour_width"))
            .on_hover_text(t!("settings.settings_tab.pour_width.tip"));
            ui.label(t!("settings.settings_tab.h"));
            ui.add(crate::number_entry::localized_active(
                egui::DragValue::new(&mut self.pour_h)
                    .speed(0.5)
                    .range(1.0..=500.0)
                    .suffix(format!(" {}", t!("unit.mm"))),
                3,
            ))
            .named(&t!("a11y.pour_height"))
            .on_hover_text(t!(
                "settings.settings_tab.how_tall_the_copper_rectangle.tip"
            ));
        });
        let pour_net = self.pour_net;
        let net_choices: Vec<(Id, String)> = self
            .project
            .nets
            .iter()
            .take(64)
            .map(|n| (n.id, self.project.net_name(n.id).to_owned()))
            .collect();
        egui::ComboBox::from_id_salt("pour_net")
            .selected_text(t!(
                "settings.settings_tab.copper_for_v0",
                v0 = self.project.net_name(pour_net)
            ))
            .show_ui(ui, |ui| {
                for (id, name) in net_choices {
                    ui.selectable_value(&mut self.pour_net, id, name);
                }
            })
            .response
            .named(&t!("a11y.pour_connection"))
            .on_hover_text(t!(
                "settings.settings_tab.choose_which_connection_the_poured.tip"
            ));
        if ui
            .button(t!("settings.settings_tab.pour_copper"))
            .on_hover_text(t!("settings.settings_tab.pour_copper.tip"))
            .clicked()
        {
            self.run(
                "zone.place",
                json!({"net": pour_net, "layer":self.route_layer_param(),"outline":[
                    {"x":self.pour_x,"y":self.pour_y},
                    {"x":self.pour_x+self.pour_w,"y":self.pour_y},
                    {"x":self.pour_x+self.pour_w,"y":self.pour_y+self.pour_h},
                    {"x":self.pour_x,"y":self.pour_y+self.pour_h},
                    {"x":self.pour_x,"y":self.pour_y},
                ]}),
            );
        }
        ui.add_space(8.0);
        ui.label(
            egui::RichText::new(t!("settings.settings_tab.board_labels"))
                .size(10.0)
                .color(self.muted()),
        );
        ui.label(
            egui::RichText::new(t!("settings.settings_tab.words_printed_on_the_board"))
                .small()
                .color(self.muted()),
        );
        ui.horizontal(|ui| {
            ui.add(
                crate::targets::text_field(&mut self.label_text)
                    .desired_width(110.0)
                    .hint_text(t!("settings.settings_tab.what_to_print")),
            )
            .named(&t!("settings.settings_tab.what_to_print"))
            .on_hover_text(t!("settings.settings_tab.what_to_print.tip"));
        });
        ui.horizontal(|ui| {
            ui.label(t!("settings.settings_tab.at"));
            ui.add(crate::number_entry::localized_active(
                egui::DragValue::new(&mut self.label_x)
                    .speed(0.5)
                    .suffix(format!(" {}", t!("unit.mm"))),
                3,
            ))
            .named(&t!("a11y.text_x"))
            .on_hover_text(t!("settings.settings_tab.where_the_words_start_across.tip"));
            ui.add(crate::number_entry::localized_active(
                egui::DragValue::new(&mut self.label_y)
                    .speed(0.5)
                    .suffix(format!(" {}", t!("unit.mm"))),
                3,
            ))
            .named(&t!("a11y.text_y"))
            .on_hover_text(t!("settings.settings_tab.where_the_words_sit_up.tip"));
            ui.add(crate::number_entry::localized_active(
                egui::DragValue::new(&mut self.label_size)
                    .range(0.3..=20.0)
                    .speed(0.1)
                    .suffix(format!(" {}", t!("unit.mm"))),
                3,
            ))
            .on_hover_text(t!("unit.mm15.tip"))
            .named(&t!("library.graphic.text_size"));
        });
        ui.horizontal(|ui| {
            ui.label(t!("settings.settings_tab.side"));
            ui.selectable_value(&mut self.label_front, true, t!("settings.settings_tab.top"))
                .on_hover_text(t!("settings.settings_tab.label_top.tip"));
            ui.selectable_value(
                &mut self.label_front,
                false,
                t!("settings.settings_tab.bottom"),
            )
            .on_hover_text(t!("settings.settings_tab.label_bottom.tip"));
        });
        if ui
            .button(t!("settings.settings_tab.add_label"))
            .on_hover_text(t!("settings.settings_tab.add_label.tip"))
            .clicked()
        {
            let text = self.label_text.trim().to_owned();
            if !text.is_empty() {
                self.run(
                    "text.place",
                    json!({
                        "text": text,
                        "position": {"x": self.label_x, "y": self.label_y},
                        "size": self.label_size,
                        "layer": if self.label_front { "F.Cu" } else { "B.Cu" },
                    }),
                );
            }
        }
        let labels: Vec<(Id, String, bool)> = self
            .project
            .board
            .texts
            .iter()
            .map(|t| (t.id, t.text.clone(), t.layer == pcbcraft_doc::Layer::Front))
            .collect();
        if !labels.is_empty() {
            ui.label(
                egui::RichText::new(t!("settings.settings_tab.words_on_the_board"))
                    .small()
                    .color(self.muted()),
            );
            for (id, text, front) in labels {
                ui.horizontal(|ui| {
                    ui.label(t!(
                        "settings.settings_tab.text_v0",
                        text = text,
                        v0 = if front { "Top" } else { "Bottom" }
                    ));
                    if ui
                        .tap_button(t!("settings.settings_tab.erase"))
                        .on_hover_text(t!("settings.settings_tab.erase.tip"))
                        .clicked()
                    {
                        self.run("object.delete", json!({"id": id}));
                    }
                });
            }
        }
        ui.add_space(8.0);
        ui.label(
            egui::RichText::new(t!("settings.settings_tab.board_edge"))
                .size(10.0)
                .color(self.muted()),
        );
        let corners = self.project.board.outline.as_ref().map_or(0, |o| o.len());
        if corners >= 3 {
            ui.label(
                egui::RichText::new(t!(
                    "settings.settings_tab.a_free_shape_with_corners",
                    corners = corners
                ))
                .small()
                .color(self.muted()),
            );
            if ui
                .button(t!("settings.settings_tab.back_to_a_plain_rectangle"))
                .on_hover_text(t!("settings.settings_tab.back_to_a_plain_rectangle.tip"))
                .clicked()
            {
                self.run("board.clear_outline", json!({}));
            }
        }
        // A browser has no paths to type: the Import window picks the drawing.
        if self.host.takes_bytes() {
            if ui
                .button(t!("settings.settings_tab.choose_drawing"))
                .on_hover_text(t!("settings.settings_tab.choose_drawing.tip"))
                .clicked()
            {
                self.open_dialog(
                    file_dialogs::Mode::Import,
                    Some("svg_drawing"),
                    None,
                    vec![],
                );
            }
        } else {
            ui.horizontal(|ui| {
                ui.add(
                    crate::targets::text_field(&mut self.svg_path)
                        .hint_text(t!("settings.settings_tab.drawing_file_path_svg"))
                        .desired_width(150.0),
                )
                .named(&t!("settings.settings_tab.drawing_file_path_svg"))
                .on_hover_text(t!("settings.settings_tab.drawing_file_path_svg.tip"));
            });
            if ui
                .button(t!("settings.settings_tab.import_drawing"))
                .on_hover_text(t!("settings.settings_tab.import_drawing.tip"))
                .clicked()
            {
                self.run(
                    "svg.import",
                    json!({"path": self.svg_path.clone(), "use_outline": false}),
                );
            }
            if ui
                .button(t!("settings.settings_tab.import_as_board_edge"))
                .on_hover_text(t!("settings.settings_tab.import_as_board_edge.tip"))
                .clicked()
            {
                self.run(
                    "svg.import",
                    json!({"path": self.svg_path.clone(), "use_outline": true}),
                );
            }
        }
        ui.horizontal(|ui| {
            ui.label(t!("settings.settings_tab.cutout_radius"));
            ui.add(crate::number_entry::localized_active(
                egui::DragValue::new(&mut self.cutout_radius)
                    .speed(0.1)
                    .suffix(format!(" {}", t!("unit.mm"))),
                3,
            ))
            .named(&t!("a11y.cutout_tool_radius"))
            .on_hover_text(t!("settings.settings_tab.the_radius_of_the_circle.tip"));
        });
        field_help(ui, FIELD_HELP_CUTOUT, self.muted());
        ui.add_space(12.0);
        self.reference_image_section(ui);
        ui.add_space(12.0);
        ui.label(
            egui::RichText::new(t!("settings.settings_tab.checks"))
                .size(10.0)
                .color(self.muted()),
        );
        let erc = self
            .checks
            .get("erc")
            .and_then(Value::as_array)
            .map(Vec::len)
            .unwrap_or(0);
        let drc = self
            .checks
            .get("drc")
            .and_then(Value::as_array)
            .map(Vec::len)
            .unwrap_or(0);
        if ui
            .button(t!(
                "settings.settings_tab.erc_electrical_drc_board",
                erc = erc,
                drc = drc
            ))
            .on_hover_text(t!("settings.settings_tab.erc_electrical_drc_board.tip"))
            .clicked()
        {
            self.open_sheet(bottom_sheet::SheetTab::Findings);
        }
        ui.label(
            egui::RichText::new(t!("settings.settings_tab.initial_checks_full_erc_drc"))
                .small()
                .color(self.muted()),
        );
        ui.add_space(12.0);
        ui.label(
            egui::RichText::new(t!("settings.settings_tab.make_files"))
                .size(10.0)
                .color(self.muted()),
        );
        ui.label(
            egui::RichText::new(t!("settings.settings_tab.plain_files_for_the_board"))
                .small()
                .color(self.muted()),
        );
        ui.add(
            crate::targets::text_field(&mut self.make_dir)
                .hint_text(t!("settings.settings_tab.folder_for_the_files_blank"))
                .desired_width(220.0),
        )
        .named(&t!("settings.settings_tab.folder_for_the_files_blank"))
        .on_hover_text(t!("settings.settings_tab.folder_for_the_files_blank.tip"));
        if ui
            .button(t!("settings.settings_tab.copper_drill_files"))
            .on_hover_text(t!("settings.settings_tab.copper_drill_files.tip"))
            .clicked()
        {
            self.write_make_files("gerber.export");
        }
        if ui
            .button(t!("settings.settings_tab.fab_complete"))
            .on_hover_text(t!("settings.settings_tab.fab_complete.tip"))
            .clicked()
        {
            self.write_fab_complete();
        }
        if ui
            .button(t!("settings.settings_tab.parts_list_csv"))
            .on_hover_text(t!("settings.settings_tab.parts_list_csv.tip"))
            .clicked()
        {
            self.write_make_files("bom.write");
        }
        if ui
            .button(t!("settings.settings_tab.net_list"))
            .on_hover_text(t!("settings.settings_tab.net_list.tip"))
            .clicked()
        {
            self.write_make_files("netlist.write");
        }
        if ui
            .button(t!("settings.settings_tab.pick_and_place_file"))
            .on_hover_text(t!("settings.settings_tab.pick_and_place_file.tip"))
            .clicked()
        {
            self.write_make_files("placement.write");
        }
        if ui
            .button(t!("settings.settings_tab.design_report"))
            .on_hover_text(t!("settings.settings_tab.design_report.tip"))
            .clicked()
        {
            self.write_make_files("report.write");
        }
        if ui
            .button(t!("settings.settings_tab.drill_map_csv"))
            .on_hover_text(t!("settings.settings_tab.drill_map_csv.tip"))
            .clicked()
        {
            self.write_job_file(
                "drillmap",
                "drill_chart",
                &t!("settings.settings_tab.drill_map"),
            );
        }
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new(t!("settings.settings_tab.board_drawings"))
                .size(10.0)
                .color(self.muted()),
        );
        ui.label(
            egui::RichText::new(t!("settings.settings_tab.flat_drawings_and_3d_models"))
                .small()
                .color(self.muted()),
        );
        if ui
            .button(t!("settings.settings_tab.3d_model_step"))
            .on_hover_text(t!("settings.settings_tab.3d_model_step.tip"))
            .clicked()
        {
            self.write_job_file("step3d", "step", &t!("settings.settings_tab.3d_model"));
        }
        if ui
            .button(t!("settings.settings_tab.3d_viewer_file"))
            .on_hover_text(t!("settings.settings_tab.3d_viewer_file.tip"))
            .clicked()
        {
            self.write_job_file("wrl3d", "vrml", &t!("settings.settings_tab.3d_viewer_file"));
        }
        if ui
            .button(t!("settings.settings_tab.printable_drawing_pdf"))
            .on_hover_text(t!("settings.settings_tab.printable_drawing_pdf.tip"))
            .clicked()
        {
            self.write_job_file(
                "pdfdraw",
                "pdf",
                &t!("settings.settings_tab.printable_drawing"),
            );
        }
        if ui
            .button(t!("settings.settings_tab.web_drawing_svg"))
            .on_hover_text(t!("settings.settings_tab.web_drawing_svg.tip"))
            .clicked()
        {
            self.write_job_file("svgdraw", "svg", &t!("settings.settings_tab.web_drawing"));
        }
        for (side, label, tip) in [
            (
                "top",
                t!("settings.settings_tab.print_art_top_silkscreen"),
                t!("settings.settings_tab.writes_the_top_silkscreen_as"),
            ),
            (
                "bottom",
                t!("settings.settings_tab.print_art_bottom_silkscreen"),
                t!("settings.settings_tab.writes_the_bottom_silkscreen_as"),
            ),
        ] {
            if ui.button(label.clone()).on_hover_text(tip).clicked() {
                self.write_uv_print_files(side, &label);
            }
        }
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new(t!("settings.settings_tab.panel_plan"))
                .size(10.0)
                .color(self.muted()),
        );
        ui.label(
            egui::RichText::new(t!("settings.settings_tab.see_how_your_board_would"))
                .small()
                .color(self.muted()),
        );
        ui.checkbox(
            &mut self.panel_enabled,
            t!("settings.settings_tab.panel_enabled"),
        )
        .on_hover_text(t!("settings.settings_tab.panel_enabled.tip"))
        .named(&t!("a11y.panel_enabled_for_manufacturing"));
        ui.horizontal(|ui| {
            ui.label(t!("settings.settings_tab.panel_separation"));
            let separation_label = if self.panel_separation == "v_score" {
                t!("settings.settings_tab.panel_separation_vscore")
            } else {
                t!("settings.settings_tab.panel_separation_tab")
            };
            egui::ComboBox::from_id_salt("panel-separation")
                .selected_text(separation_label)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(
                            self.panel_separation == "tab",
                            t!("settings.settings_tab.panel_separation_tab"),
                        )
                        .on_hover_text(t!("settings.settings_tab.panel_separation_tab.tip"))
                        .clicked()
                    {
                        self.panel_separation = "tab".into();
                        ui.close();
                    }
                    if ui
                        .selectable_label(
                            self.panel_separation == "v_score",
                            t!("settings.settings_tab.panel_separation_vscore"),
                        )
                        .on_hover_text(t!("settings.settings_tab.panel_separation_vscore.tip"))
                        .clicked()
                    {
                        self.panel_separation = "v_score".into();
                        ui.close();
                    }
                })
                .response
                .on_hover_text(t!("settings.settings_tab.panel_separation.tip"))
                .named(&t!("a11y.panel_separation_method"));
        });
        ui.horizontal(|ui| {
            ui.add(
                egui::DragValue::new(&mut self.panel_columns)
                    .range(1..=32)
                    .suffix(format!(" {}", t!("settings.settings_tab.across")))
                    .speed(1.0),
            )
            .on_hover_text(t!("settings.settings_tab.across.tip"))
            .named(&t!("a11y.copies_across"));
            ui.add(
                egui::DragValue::new(&mut self.panel_rows)
                    .range(1..=32)
                    .suffix(format!(" {}", t!("settings.settings_tab.down")))
                    .speed(1.0),
            )
            .on_hover_text(t!("settings.settings_tab.down.tip"))
            .named(&t!("a11y.copies_down"));
        });
        ui.horizontal(|ui| {
            ui.add(crate::number_entry::localized_active(
                egui::DragValue::new(&mut self.panel_gap)
                    .range(0.0..=25.0)
                    .speed(0.5)
                    .suffix(format!(" {}", t!("settings.settings_tab.mm_gap"))),
                3,
            ))
            .on_hover_text(t!("settings.settings_tab.mm_gap.tip"))
            .named(&t!("a11y.gap_between_copies"));
            ui.add(crate::number_entry::localized_active(
                egui::DragValue::new(&mut self.panel_rail)
                    .range(0.0..=25.0)
                    .speed(0.5)
                    .suffix(format!(" {}", t!("settings.settings_tab.mm_rail"))),
                3,
            ))
            .on_hover_text(t!("settings.settings_tab.mm_rail.tip"))
            .named(&t!("a11y.rail_width"));
        });
        if self.panel_separation == "tab" {
            ui.horizontal(|ui| {
                ui.add(crate::number_entry::localized_active(
                    egui::DragValue::new(&mut self.panel_tab_channel)
                        .range(1.6..=2.0)
                        .speed(0.05)
                        .suffix(format!(
                            " {}",
                            t!("settings.settings_tab.panel_tab_channel_suffix")
                        )),
                    3,
                ))
                .on_hover_text(t!("settings.settings_tab.panel_tab_channel.tip"))
                .named(&t!("a11y.tab_channel_width"));
            });
        }
        if ui
            .button(t!("settings.settings_tab.apply_panel_settings"))
            .on_hover_text(t!("settings.settings_tab.apply_panel_settings.tip"))
            .clicked()
        {
            self.run("panel.set", self.panel_set_params());
        }
        ui.horizontal(|ui| {
            if ui
                .button(t!("settings.settings_tab.preview_panel"))
                .on_hover_text(t!("settings.settings_tab.preview_panel.tip"))
                .clicked()
            {
                self.panel_plan = self.run_and_keep(
                    "board.panel",
                    json!({
                        "columns": self.panel_columns,
                        "rows": self.panel_rows,
                        "pitch_x": self.panel_gap,
                        "pitch_y": self.panel_gap,
                        "rail": self.panel_rail,
                    }),
                );
            }
            if ui
                .button(t!("settings.settings_tab.export_panel_files"))
                .on_hover_text(t!("settings.settings_tab.export_panel_files.tip"))
                .clicked()
            {
                self.export_panel_files();
            }
        });
        if let Some(plan) = self.panel_plan.get("panel") {
            let copies = self
                .panel_plan
                .get("copies")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let width = plan.get("width").and_then(Value::as_f64).unwrap_or(0.0);
            let height = plan.get("height").and_then(Value::as_f64).unwrap_or(0.0);
            ui.label(
                egui::RichText::new(t!(
                    "settings.settings_tab.copies_copies_panel_width_height",
                    copies = copies,
                    width = format!("{:.1}", width),
                    height = format!("{:.1}", height)
                ))
                .small()
                .color(self.muted()),
            )
            .on_hover_text(t!(
                "settings.settings_tab.copies_copies_panel_width_height.tip"
            ));
        }
        ui.label(
            egui::RichText::new(t!(
                "settings.settings_tab.writing_these_files_changes_nothing"
            ))
            .small()
            .color(self.muted()),
        );
    }
    /// The Rules page in the central panel: net classes, keepouts and fab limits.
    ///
    /// # Rules
    /// - Every change is an engine command through `run` (`rules.*`, `netclass.*`, `board.*`, `checks.*`, and `teardrop.*`), not a direct project edit.
    ///
    /// # Dependencies
    /// - crates/rules/src/lib.rs
    fn rules_tab(&mut self, ui: &mut egui::Ui) {
        if self
            .rule_draft
            .is_some_and(|(id, _, _)| !self.project.net_classes.iter().any(|k| k.id == id))
        {
            self.rule_draft = None;
        }
        ui.label(
            egui::RichText::new(t!("rules.rules_tab.design_rules_travel_with_the"))
                .small()
                .color(self.muted()),
        );
        if let Some(rules) = self.project.board.rules.as_ref() {
            ui.label(
                egui::RichText::new(t!("rules.fab.minimums.heading"))
                    .size(10.0)
                    .color(self.muted()),
            );
            if let Some(name) = rules.preset.as_deref() {
                ui.label(format!("Preset: {name}"))
                    .on_hover_text(t!("rules.fab.minimums.preset.tip"));
            }
            if let Some(v) = rules.min_track {
                ui.label(format!("Min track {v:.3} mm"))
                    .on_hover_text(t!("rules.fab.minimums.track.tip"));
            }
            if let Some(v) = rules.min_space {
                ui.label(format!("Min space {v:.3} mm"))
                    .on_hover_text(t!("rules.fab.minimums.space.tip"));
            }
            if let Some(v) = rules.min_drill {
                ui.label(format!("Min drill {v:.3} mm"))
                    .on_hover_text(t!("rules.fab.minimums.drill.tip"));
            }
            ui.add_space(8.0);
        }
        if let Some(pick) = &self.class_pick
            && !self.project.nets.iter().any(|n| n.name == *pick)
        {
            self.class_pick = None;
        }
        if ui
            .button(t!("rules.rules_tab.new_class"))
            .on_hover_text(t!("rules.rules_tab.new_class.tip"))
            .clicked()
        {
            let name = t!(
                "rules.rules_tab.class_v0",
                v0 = self.project.net_classes.len() + 1
            );
            self.run(
                "netclass.add",
                json!({"name": name, "clearance": 0.2, "width": 0.25}),
            );
        }
        self.rule_profiles_ui(ui);
        ui.add_space(4.0);
        for class in self.project.net_classes.clone() {
            let editing = self.rule_draft.is_some_and(|(id, _, _)| id == class.id);
            ui.group(|ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(&class.name).strong());
                    ui.label(t!("rules.rules_tab.len_nets", len = class.nets.len()))
                        .on_hover_text(t!("rules.rules_tab.len_nets.tip"));
                    self.profile_mark(ui, class.profile.as_deref());
                    if !editing {
                        if ui
                            .tap_button(t!("rules.rules_tab.tune"))
                            .on_hover_text(t!("rules.rules_tab.tune.tip"))
                            .clicked()
                        {
                            self.rule_draft = Some((class.id, class.clearance, class.width));
                        }
                        if ui
                            .tap_button(t!("rules.rules_tab.remove"))
                            .on_hover_text(t!("rules.rules_tab.remove.tip"))
                            .clicked()
                        {
                            self.run("netclass.remove", json!({"class": class.id}));
                        }
                    }
                });
                if editing {
                    let Some((_, clearance, width)) = self.rule_draft.as_mut() else {
                        return;
                    };
                    ui.horizontal(|ui| {
                        ui.label(t!("rules.rules_tab.gap"));
                        ui.add(crate::number_entry::localized_active(
                            egui::DragValue::new(clearance)
                                .speed(0.01)
                                .range(0.001..=100.0)
                                .suffix(format!(" {}", t!("unit.mm"))),
                            2,
                        ))
                        .named(&t!("rules.rules_tab.gap"))
                        .on_hover_text(t!("unit.mm10.tip"));
                    });
                    ui.horizontal(|ui| {
                        ui.label(t!("rules.rules_tab.wire_width"));
                        ui.add(crate::number_entry::localized_active(
                            egui::DragValue::new(width)
                                .speed(0.01)
                                .range(0.001..=100.0)
                                .suffix(format!(" {}", t!("unit.mm"))),
                            2,
                        ))
                        .named(&t!("rules.rules_tab.wire_width"))
                        .on_hover_text(t!("unit.mm11.tip"));
                    });
                    ui.horizontal(|ui| {
                        if ui
                            .button(t!("rules.rules_tab.apply"))
                            .on_hover_text(t!("rules.rules_tab.apply.tip"))
                            .clicked()
                            && let Some((id, clearance, width)) = self.rule_draft.take()
                        {
                            self.run(
                                "netclass.clearance",
                                json!({"class": id, "clearance": clearance}),
                            );
                            self.run("netclass.set", json!({"class": id, "width": width}));
                        }
                        if ui
                            .tap_button(t!("rules.rules_tab.cancel"))
                            .on_hover_text(t!("rules.rules_tab.cancel.tip"))
                            .clicked()
                        {
                            self.rule_draft = None;
                        }
                    });
                } else {
                    self.class_decoupling_limit(ui, &class);
                    self.class_fab_fields(ui, &class);
                    ui.label(
                        egui::RichText::new(t!(
                            "rules.rules_tab.gap_clearance_mm_wire_width",
                            clearance = format!("{:.3}", class.clearance),
                            width = format!("{:.3}", class.width)
                        ))
                        .small()
                        .color(self.muted()),
                    );
                    let taken: Vec<pcbcraft_doc::Id> = self
                        .project
                        .net_classes
                        .iter()
                        .flat_map(|k| k.nets.clone())
                        .collect();
                    let free: Vec<(String, pcbcraft_doc::Id)> = self
                        .project
                        .nets
                        .iter()
                        .filter(|n| !taken.contains(&n.id))
                        .map(|n| (n.name.clone(), n.id))
                        .collect();
                    let mut pick = self.class_pick.clone().unwrap_or_default();
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt(("class-pick", class.id))
                            .selected_text(if pick.is_empty() {
                                t!("rules.rules_tab.choose_a_connection_to_put")
                            } else {
                                pick.clone()
                            })
                            .show_ui(ui, |ui| {
                                for (name, _) in &free {
                                    if ui
                                        .selectable_label(&pick == name, name)
                                        .on_hover_text(t!(
                                            "rules.rules_tab.a_connection_that_follows_no.tip"
                                        ))
                                        .clicked()
                                    {
                                        pick = name.clone();
                                        ui.close();
                                    }
                                }
                            })
                            .response
                            .named(&t!("a11y.rule_set_for_connection"))
                            .on_hover_text(t!("rules.rules_tab.pick_a_connection_then_assign.tip"));
                        if ui
                            .add_enabled(
                                !pick.is_empty(),
                                egui::Button::new(t!("rules.rules_tab.assign")),
                            )
                            .on_hover_text(t!("rules.rules_tab.assign.tip"))
                            .clicked()
                            && let Some((_, id)) = free.iter().find(|(name, _)| *name == pick)
                        {
                            self.run("netclass.assign", json!({"net": id, "class": class.id}));
                            self.class_pick = None;
                        }
                    });
                    self.class_pick = if pick.is_empty() { None } else { Some(pick) };
                    if free.is_empty() && class.nets.is_empty() {
                        ui.label(
                            egui::RichText::new(t!(
                                "rules.rules_tab.every_connection_already_follows_a"
                            ))
                            .small()
                            .color(self.muted()),
                        );
                    }
                    for net_id in &class.nets {
                        let Some(name) = self
                            .project
                            .nets
                            .iter()
                            .find(|n| n.id == *net_id)
                            .map(|n| n.name.clone())
                        else {
                            continue;
                        };
                        ui.horizontal(|ui| {
                            ui.label(format!("{} ", t!("rules.rules_tab.text")));
                            ui.label(&name);
                            if ui
                                .tap_button(t!("rules.rules_tab.text2"))
                                .on_hover_text(t!("rules.rules_tab.text2.tip"))
                                .clicked()
                            {
                                self.run("netclass.assign", json!({"net": net_id, "class": null}));
                            }
                        });
                    }
                }
            });
        }
        if self.project.net_classes.is_empty() {
            ui.label(
                egui::RichText::new(t!("rules.rules_tab.no_rule_sets_yet_the"))
                    .small()
                    .color(self.muted()),
            );
        }
        ui.add_space(8.0);
        ui.label(
            egui::RichText::new(t!("rules.rules_tab.teardrops"))
                .size(10.0)
                .color(self.muted()),
        );
        ui.label(
            egui::RichText::new(t!("rules.rules_tab.stem_shaped_copper_where_wires"))
                .small()
                .color(self.muted()),
        );
        ui.horizontal_wrapped(|ui| {
            ui.add(crate::number_entry::localized_active(
                egui::DragValue::new(&mut self.teardrop_depth)
                    .range(0.05..=5.0)
                    .speed(0.05)
                    .suffix(format!(" {}", t!("rules.rules_tab.mm_deep"))),
                3,
            ))
            .named(&t!("a11y.teardrop_depth"))
            .on_hover_text(t!("rules.rules_tab.mm_deep.tip"));
            if ui
                .button(t!("rules.rules_tab.harden_junctions"))
                .on_hover_text(t!("rules.rules_tab.harden_junctions.tip"))
                .clicked()
            {
                self.run("teardrop.add", json!({"depth": self.teardrop_depth}));
            }
            if ui
                .tap_button(t!("rules.rules_tab.remove_teardrops"))
                .on_hover_text(t!("rules.rules_tab.remove_teardrops.tip"))
                .clicked()
            {
                self.run("teardrop.remove", json!({}));
            }
        });
        ui.add_space(12.0);
        ui.label(
            egui::RichText::new(t!("rules.rules_tab.checks_you_write"))
                .size(10.0)
                .color(self.muted()),
        );
        ui.label(
            egui::RichText::new(t!("rules.rules_tab.rules_only_you_know_about"))
                .small()
                .color(self.muted()),
        );
        for c in self.project.custom_checks.clone() {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(t!(
                        "rules.rules_tab.name_v1_v2",
                        name = c.name,
                        v1 = custom_measure_line(&c.measure, c.limit),
                        v2 = if c.severity == "error" {
                            "must fix"
                        } else {
                            "a nudge"
                        }
                    ))
                    .small(),
                )
                .on_hover_text(t!("rules.rules_tab.name_v1_v2.tip"));
                if ui
                    .tap_button(t!("rules.rules_tab.remove_this_check"))
                    .on_hover_text(t!("rules.rules_tab.remove_this_check.tip"))
                    .clicked()
                {
                    self.run("checks.custom_remove", json!({"id": c.id}));
                }
            });
        }
        if self.project.custom_checks.len() < 32 {
            ui.horizontal(|ui| {
                let response = ui
                    .add(
                        crate::targets::text_field(&mut self.custom_name)
                            .hint_text(t!("rules.rules_tab.what_this_check_means_in"))
                            .desired_width(150.0),
                    )
                    .named(&t!("rules.rules_tab.what_this_check_means_in"));
                response.on_hover_text(t!("rules.rules_tab.the_name_this_check_reports.tip"));
                egui::ComboBox::from_id_salt("custom-measure")
                    .selected_text(pcbcraft_text::lookup(
                        CUSTOM_MEASURES[self.custom_measure.min(4)].0,
                        &[],
                    ))
                    .show_ui(ui, |ui| {
                        for (i, (label, _)) in CUSTOM_MEASURES.iter().enumerate() {
                            ui.selectable_value(
                                &mut self.custom_measure,
                                i,
                                pcbcraft_text::lookup(label, &[]),
                            );
                        }
                    })
                    .response
                    .named(&t!("a11y.custom_check_measure"))
                    .on_hover_text(t!("rules.rules_tab.the_one_thing_this_check.tip"));
                let unit = if CUSTOM_MEASURES[self.custom_measure.min(4)]
                    .1
                    .contains("count")
                {
                    ""
                } else {
                    " mm"
                };
                ui.add(crate::number_entry::localized_active(
                    egui::DragValue::new(&mut self.custom_limit)
                        .range(0.01..=100000.0)
                        .speed(0.05)
                        .suffix(unit),
                    3,
                ))
                .named(&t!("a11y.custom_check_limit"))
                .on_hover_text(t!("rules.rules_tab.the_limit_millimetres_for_wire.tip"));
                if ui
                    .selectable_label(self.custom_loud, t!("rules.rules_tab.must_fix"))
                    .on_hover_text(t!("rules.rules_tab.must_fix.tip"))
                    .clicked()
                {
                    self.custom_loud = true;
                }
                if ui
                    .selectable_label(!self.custom_loud, t!("rules.rules_tab.a_nudge"))
                    .on_hover_text(t!("rules.rules_tab.a_nudge.tip"))
                    .clicked()
                {
                    self.custom_loud = false;
                }
            });
            if ui
                .button(t!("rules.rules_tab.add_this_check"))
                .on_hover_text(t!("rules.rules_tab.add_this_check.tip"))
                .clicked()
                && !self.custom_name.trim().is_empty()
            {
                let measure = CUSTOM_MEASURES[self.custom_measure.min(4)].1;
                self.run(
                    "checks.custom_add",
                    json!({
                        "name": self.custom_name,
                        "measure": measure,
                        "limit": self.custom_limit,
                        "severity": if self.custom_loud { "error" } else { "warning" },
                    }),
                );
                self.custom_name.clear();
            }
        }
        ui.add_space(12.0);
        ui.label(
            egui::RichText::new(t!("rules.rules_tab.how_strict_to_be"))
                .size(10.0)
                .color(self.muted()),
        );
        ui.label(
            egui::RichText::new(t!("rules.rules_tab.choose_what_each_automatic_check"))
                .small()
                .color(self.muted()),
        );
        for code in [
            "unassigned_pin",
            "single_pin_net",
            "clearance",
            "copper_short",
            "board_edge",
            "track_width",
            "track_length",
            "unrouted",
            "missing_footprint",
        ] {
            let current = self.project.rule_severity(code, "warning");
            let nice = code.replace('_', " ");
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(&nice).small().strong());
                for level in ["error", "warning", "off"] {
                    let tip = match level {
                        "error" => {
                            t!("rules.rules_tab.treat_this_as_a_real")
                        }
                        "warning" => t!("rules.rules_tab.mention_it_but_do_not"),
                        _ => t!("rules.rules_tab.stop_reporting_this_check_at"),
                    };
                    if ui
                        .selectable_label(current == level, level)
                        .on_hover_text(tip)
                        .clicked()
                    {
                        self.run("rules.severity", json!({"code": code, "severity": level}));
                    }
                }
                if ui
                    .tap_button(t!("rules.rules_tab.auto"))
                    .on_hover_text(t!("rules.rules_tab.auto.tip"))
                    .clicked()
                {
                    self.run("rules.severity", json!({"code": code, "severity": null}));
                }
            });
        }
        ui.add_space(10.0);
        ui.label(
            egui::RichText::new(t!("rules.rules_tab.pair_clearances"))
                .size(10.0)
                .color(self.muted()),
        );
        ui.label(
            egui::RichText::new(t!("rules.rules_tab.extra_room_between_two_connections"))
                .small()
                .color(self.muted()),
        );
        let nets: Vec<(Id, String)> = self
            .project
            .nets
            .iter()
            .take(64)
            .map(|n| (n.id, self.project.net_name(n.id).to_owned()))
            .collect();
        let name_of = |wanted: Id| {
            nets.iter()
                .find(|(id, _)| *id == wanted)
                .map(|(_, name)| name.clone())
                .unwrap_or_else(|| t!("rules.rules_tab.net_wanted", wanted = wanted))
        };
        if nets.len() >= 2 {
            if !nets.iter().any(|(id, _)| *id == self.pair_a) {
                self.pair_a = nets[0].0;
            }
            if !nets.iter().any(|(id, _)| *id == self.pair_b) || self.pair_b == self.pair_a {
                self.pair_b = nets
                    .iter()
                    .map(|(id, _)| *id)
                    .find(|id| *id != self.pair_a)
                    .unwrap_or(self.pair_b);
            }
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("pair_a")
                    .selected_text(name_of(self.pair_a))
                    .show_ui(ui, |ui| {
                        for (id, name) in &nets {
                            ui.selectable_value(&mut self.pair_a, *id, name)
                                .on_hover_text(t!("rules.rules_tab.pick_the_first_net_of.tip"));
                        }
                    })
                    .response
                    .named(&t!("a11y.first_net_of_the_pair"))
                    .on_hover_text(t!("rules.rules_tab.pair_first_net.tip"));
                ui.label(t!("rules.rules_tab.away_from"));
                egui::ComboBox::from_id_salt("pair_b")
                    .selected_text(name_of(self.pair_b))
                    .show_ui(ui, |ui| {
                        for (id, name) in &nets {
                            ui.selectable_value(&mut self.pair_b, *id, name)
                                .on_hover_text(t!("rules.rules_tab.pick_the_second_net_of.tip"));
                        }
                    })
                    .response
                    .named(&t!("a11y.second_net_of_the_pair"))
                    .on_hover_text(t!("rules.rules_tab.choose_the_second_connection_of.tip"));
            });
            ui.horizontal(|ui| {
                ui.label(t!("rules.rules_tab.keep_apart_by"));
                ui.add(crate::number_entry::localized_active(
                    egui::DragValue::new(&mut self.pair_clearance)
                        .range(0.05..=25.0)
                        .speed(0.05)
                        .suffix(format!(" {}", t!("unit.mm"))),
                    3,
                ))
                .on_hover_text(t!("unit.mm12.tip"))
                .named(&t!("rules.rules_tab.keep_apart_by"));
            });
            if ui
                .button(t!("rules.rules_tab.set_spacing"))
                .on_hover_text(t!("rules.rules_tab.set_spacing.tip"))
                .clicked()
            {
                self.run(
                    "board.set_pair_rule",
                    json!({"net_a": self.pair_a, "net_b": self.pair_b, "clearance": self.pair_clearance}),
                );
            }
        }
        let pairs: Vec<(Id, Id, f64)> = self
            .project
            .board
            .pair_rules
            .iter()
            .map(|r| (r.a, r.b, r.clearance))
            .collect();
        if !pairs.is_empty() {
            ui.label(
                egui::RichText::new(t!("rules.rules_tab.spacing_rules_you_have_set"))
                    .small()
                    .color(self.muted()),
            );
            for (a, b, clearance) in pairs {
                ui.horizontal(|ui| {
                    ui.label(t!(
                        "rules.rules_tab.v0_away_from_v1_clearance",
                        v0 = name_of(a),
                        v1 = name_of(b),
                        clearance = clearance
                    ));
                    ui.label(
                        crate::fonts::caption(t!("rules.fab.origin.pair")).color(self.muted()),
                    );
                    if ui
                        .tap_button(t!("rules.rules_tab.clear"))
                        .on_hover_text(t!("rules.rules_tab.clear.tip"))
                        .clicked()
                    {
                        self.run("board.remove_pair_rule", json!({"net_a": a, "net_b": b}));
                    }
                });
            }
        }
        ui.add_space(10.0);
        ui.label(
            egui::RichText::new(t!("rules.rules_tab.differential_pairs"))
                .size(10.0)
                .color(self.muted()),
        );
        ui.label(
            egui::RichText::new(t!("rules.rules_tab.two_connections_that_should_run"))
                .small()
                .color(self.muted()),
        );
        if nets.len() >= 2 {
            if !nets.iter().any(|(id, _)| *id == self.dp_p) {
                self.dp_p = nets[0].0;
            }
            if !nets.iter().any(|(id, _)| *id == self.dp_n) || self.dp_n == self.dp_p {
                self.dp_n = nets
                    .iter()
                    .map(|(id, _)| *id)
                    .find(|id| *id != self.dp_p)
                    .unwrap_or(self.dp_n);
            }
            ui.horizontal(|ui| {
                ui.label(t!("rules.rules_tab.name"));
                ui.add(
                    crate::targets::text_field(&mut self.dp_name)
                        .hint_text(t!("rules.rules_tab.usb"))
                        .desired_width(90.0),
                )
                .named(&t!("rules.rules_tab.usb"))
                .on_hover_text(t!("rules.rules_tab.usb.tip"));
            });
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("dp_p")
                    .selected_text(name_of(self.dp_p))
                    .show_ui(ui, |ui| {
                        for (id, name) in &nets {
                            ui.selectable_value(&mut self.dp_p, *id, name)
                                .on_hover_text(t!("rules.rules_tab.pick_the_net_that_carries.tip"));
                        }
                    })
                    .response
                    .named(&t!("a11y.positive_net"))
                    .on_hover_text(t!("rules.rules_tab.pair_positive_net.tip"));
                ui.label(t!("rules.rules_tab.text3"));
                egui::ComboBox::from_id_salt("dp_n")
                    .selected_text(name_of(self.dp_n))
                    .show_ui(ui, |ui| {
                        for (id, name) in &nets {
                            ui.selectable_value(&mut self.dp_n, *id, name)
                                .on_hover_text(t!(
                                    "rules.rules_tab.pick_the_net_that_carries2.tip"
                                ));
                        }
                    })
                    .response
                    .named(&t!("a11y.negative_net"))
                    .on_hover_text(t!("rules.rules_tab.choose_the_connection_that_carries.tip"));
            });
            ui.horizontal(|ui| {
                ui.label(t!("rules.rules_tab.run_together_with_a_gap"));
                ui.add(crate::number_entry::localized_active(
                    egui::DragValue::new(&mut self.dp_gap)
                        .range(0.02..=10.0)
                        .speed(0.02)
                        .suffix(format!(" {}", t!("unit.mm"))),
                    3,
                ))
                .named(&t!("a11y.run_together_gap"))
                .on_hover_text(t!("unit.mm13.tip"));
            });
            if ui
                .button(t!("rules.rules_tab.declare_pair"))
                .on_hover_text(t!("rules.rules_tab.declare_pair.tip"))
                .clicked()
            {
                self.run(
                    "board.set_diffpair",
                    json!({"name": self.dp_name, "net_p": self.dp_p, "net_n": self.dp_n, "gap": self.dp_gap}),
                );
            }
        }
        let pairs = self.project.board.diff_pairs.clone();
        if !pairs.is_empty() {
            ui.label(
                egui::RichText::new(t!("rules.rules_tab.pairs_you_have_declared"))
                    .small()
                    .color(self.muted()),
            );
            for pair in pairs {
                let (id, name, p, n, gap) = (pair.id, pair.name, pair.net_p, pair.net_n, pair.gap);
                ui.horizontal_wrapped(|ui| {
                    ui.label(t!(
                        "rules.rules_tab.name_v0_v1_gap_gap",
                        name = name,
                        v0 = name_of(p),
                        v1 = name_of(n),
                        gap = gap
                    ));
                    self.profile_mark(ui, pair.profile.as_deref());
                    if ui
                        .tap_button(t!("rules.rules_tab.remove"))
                        .on_hover_text(t!("rules.rules_tab.remove2.tip"))
                        .clicked()
                    {
                        self.run("board.remove_diffpair", json!({"id": id}));
                    }
                });
            }
        }
        ui.add_space(10.0);
        ui.label(
            egui::RichText::new(t!("rules.rules_tab.board_areas"))
                .size(10.0)
                .color(self.muted()),
        );
        ui.label(
            egui::RichText::new(t!("rules.rules_tab.a_corner_of_the_board"))
                .small()
                .color(self.muted()),
        );
        ui.horizontal(|ui| {
            ui.label(t!("rules.rules_tab.corner"));
            ui.add(crate::number_entry::localized_active(
                egui::DragValue::new(&mut self.area_x)
                    .speed(0.5)
                    .suffix(format!(" {}", t!("unit.mm"))),
                3,
            ))
            .named(&t!("a11y.area_corner_x"))
            .on_hover_text(t!("rules.rules_tab.where_the_left_edge_of.tip"));
            ui.add(crate::number_entry::localized_active(
                egui::DragValue::new(&mut self.area_y)
                    .speed(0.5)
                    .suffix(format!(" {}", t!("unit.mm"))),
                3,
            ))
            .named(&t!("a11y.area_corner_y"))
            .on_hover_text(t!("rules.rules_tab.area_corner_y.tip"));
            ui.label(t!("rules.rules_tab.size"));
            ui.add(crate::number_entry::localized_active(
                egui::DragValue::new(&mut self.area_w)
                    .speed(0.5)
                    .range(1.0..=500.0)
                    .suffix(format!(" {}", t!("unit.mm"))),
                3,
            ))
            .named(&t!("a11y.area_width"))
            .on_hover_text(t!("rules.rules_tab.how_wide_the_stricter_area.tip"));
            ui.add(crate::number_entry::localized_active(
                egui::DragValue::new(&mut self.area_h)
                    .speed(0.5)
                    .range(1.0..=500.0)
                    .suffix(format!(" {}", t!("unit.mm"))),
                3,
            ))
            .named(&t!("a11y.area_height"))
            .on_hover_text(t!("rules.rules_tab.how_tall_the_stricter_area.tip"));
        });
        let keepout = self.keepout_checkbox(ui);
        if !keepout {
            ui.horizontal(|ui| {
                ui.label(t!("rules.rules_tab.copper_stays_apart_by_at"));
                ui.add(crate::number_entry::localized_active(
                    egui::DragValue::new(&mut self.area_gap)
                        .range(0.05..=25.0)
                        .speed(0.05)
                        .suffix(format!(" {}", t!("unit.mm"))),
                    3,
                ))
                .on_hover_text(t!("unit.mm14.tip"))
                .named(&t!("a11y.copper_stays_apart_by"));
            });
            ui.horizontal(|ui| {
                ui.checkbox(
                    &mut self.area_limited,
                    t!("rules.rules_tab.parts_here_stand_no_taller"),
                )
                .on_hover_text(t!("rules.rules_tab.parts_here_stand_no_taller.tip"));
                if self.area_limited {
                    ui.add(crate::number_entry::localized_active(
                        egui::DragValue::new(&mut self.area_height)
                            .range(0.1..=100.0)
                            .speed(0.5)
                            .suffix(format!(" {}", t!("unit.mm"))),
                        3,
                    ))
                    .named(&t!("a11y.tallest_part_allowed"));
                }
            });
        }
        if ui
            .button(t!("rules.rules_tab.add_area"))
            .on_hover_text(t!("rules.rules_tab.add_area.tip"))
            .clicked()
        {
            let mut args = json!({
                "clearance": self.area_gap,
                "x": self.area_x,
                "y": self.area_y,
                "width": self.area_w,
                "height": self.area_h,
            });
            if keepout {
                args["keepout"] = json!(true);
                if self.pours.keepout_layer_only {
                    args["layer"] = self.route_layer_param();
                }
            } else if self.area_limited {
                args["max_height"] = json!(self.area_height);
            }
            self.run("rules.area_add", args);
        }
        let areas: Vec<(Id, String, f64, Option<f64>, bool)> = self
            .project
            .board
            .rule_areas
            .iter()
            .map(|a| {
                (
                    a.id,
                    a.name.clone().unwrap_or_else(|| {
                        t!(
                            "rules.rules_tab.area_at_round_round2",
                            round = a.region.x.round(),
                            round2 = a.region.y.round()
                        )
                    }),
                    a.clearance,
                    a.max_height,
                    a.keepout.is_some(),
                )
            })
            .collect();
        if !areas.is_empty() {
            ui.label(
                egui::RichText::new(t!("rules.rules_tab.stricter_areas_on_the_board"))
                    .small()
                    .color(self.muted()),
            );
            for (id, name, clearance, max_height, is_keepout) in areas {
                ui.horizontal(|ui| {
                    if is_keepout {
                        ui.label(t!("rules.rules_tab.keepout_label"));
                    }
                    ui.label(t!(
                        "rules.rules_tab.name_gap_clearance_mm_v0",
                        name = name,
                        clearance = clearance,
                        v0 = max_height.map_or(String::new(), |h| format!(" · up to {h} mm tall"))
                    ));
                    ui.label(
                        crate::fonts::caption(t!("rules.fab.origin.area")).color(self.muted()),
                    );
                    if ui
                        .tap_button(t!("rules.rules_tab.erase_area"))
                        .on_hover_text(t!("rules.rules_tab.erase_area.tip"))
                        .clicked()
                    {
                        self.run("rules.area_remove", json!({"id": id}));
                    }
                });
            }
        }
        self.class_pair_section(ui);
        self.fab_rules_section(ui);
    }
    /// The Builds dock: extra variants, swaps and omitted parts per build.
    ///
    /// # Rules
    /// - Variant changes use `variant.*` commands through `run`.
    fn builds_tab(&mut self, ui: &mut egui::Ui) {
        if let Some((name, _)) = &self.build_note
            && !self.project.variants.iter().any(|v| v.name == *name)
        {
            self.build_note = None;
        }
        if let Some(pick) = &self.build_pick
            && !self.project.components.iter().any(|c| c.reference == *pick)
        {
            self.build_pick = None;
        }
        if let Some(pick) = &self.swap_pick
            && !self.project.components.iter().any(|c| c.reference == *pick)
        {
            self.swap_pick = None;
        }
        ui.label(
            egui::RichText::new(t!("docks.builds_tab.one_design_several_builds_each"))
                .small()
                .color(self.muted()),
        );
        if ui
            .button(t!("docks.builds_tab.new_build"))
            .on_hover_text(t!("docks.builds_tab.new_build.tip"))
            .clicked()
        {
            let name = t!(
                "docks.builds_tab.build_v0",
                v0 = self.project.variants.len() + 1
            );
            self.run("variant.create", json!({"name": name}));
        }
        ui.add_space(4.0);
        for variant in self.project.variants.clone() {
            let editing = self
                .build_note
                .as_ref()
                .is_some_and(|(name, _)| *name == variant.name);
            ui.group(|ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(&variant.name).strong());
                    ui.label(t!("docks.builds_tab.len_left_off", len = variant.dnp.len())).on_hover_text(
                        t!("docks.builds_tab.len_left_off.tip"),
                    );
                    if !variant.footprints.is_empty() {
                        ui.label(t!("docks.builds_tab.len_swapped", len = variant.footprints.len())).on_hover_text(
                            t!("docks.builds_tab.len_swapped.tip"),
                        );
                    }
                    if !editing {
                        if ui
                            .tap_button(t!("docks.builds_tab.note"))
                            .on_hover_text(
                                t!("docks.builds_tab.note.tip"),
                            )
                            .clicked()
                        {
                            self.build_note =
                                Some((variant.name.clone(), variant.note.clone().unwrap_or_default()));
                        }
                        if ui
                            .tap_button(t!("docks.builds_tab.remove"))
                            .on_hover_text(
                                t!("docks.builds_tab.remove.tip"),
                            )
                            .clicked()
                        {
                            self.run("variant.remove", json!({"name": variant.name}));
                        }
                    }
                });
                if let Some(note) = &variant.note
                    && !editing
                {
                    ui.label(
                        egui::RichText::new(note).small().color(self.muted()),
                    );
                }
                if editing {
                    let mut text = self
                        .build_note
                        .as_ref()
                        .map(|(_, note)| note.clone())
                        .unwrap_or_default();
                    ui.add(
                        egui::TextEdit::multiline(&mut text)
                            .desired_width(200.0)
                            .hint_text(t!("docks.builds_tab.what_this_build_changes")),
                    )
                    .named(&t!("docks.builds_tab.what_this_build_changes"))
                    .on_hover_text(t!("docks.builds_tab.what_this_build_changes.tip"));
                    let save = ui
                        .button(t!("docks.builds_tab.save_note"))
                        .on_hover_text(t!("docks.builds_tab.save_note.tip"))
                        .clicked();
                    let cancel = ui
                        .tap_button(t!("docks.builds_tab.cancel"))
                        .on_hover_text(t!("docks.builds_tab.cancel.tip"))
                        .clicked();
                    if save {
                        self.build_note = None;
                        let note = if text.trim().is_empty() {
                            None
                        } else {
                            Some(text.trim().to_owned())
                        };
                        self.run("variant.set_note", json!({"name": variant.name, "note": note}));
                    } else if cancel {
                        self.build_note = None;
                    } else if let Some((_, held)) = self.build_note.as_mut() {
                        *held = text;
                    }
                } else {
                    for id in &variant.dnp {
                        let Some(reference) = self
                            .project
                            .components
                            .iter()
                            .find(|c| c.id == *id)
                            .map(|c| c.reference.clone())
                        else {
                            continue;
                        };
                        ui.horizontal(|ui| {
                            ui.label(format!("{} ", t!("docks.builds_tab.text")));
                            ui.label(&reference);
                            if ui
                                .tap_button(t!("docks.builds_tab.text2"))
                                .on_hover_text(
                                    t!("docks.builds_tab.text2.tip"),
                                )
                                .clicked()
                            {
                                self.run(
                                    "variant.set_dnp",
                                    json!({"name": variant.name, "ids": [id], "dnp": false}),
                                );
                            }
                        });
                    }
                    let free: Vec<String> = self
                        .project
                        .components
                        .iter()
                        .filter(|c| !variant.dnp.contains(&c.id))
                        .map(|c| c.reference.clone())
                        .collect();
                    let mut pick = self.build_pick.clone().unwrap_or_default();
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt(("build-pick", variant.name.clone()))
                            .selected_text(if pick.is_empty() {
                                t!("docks.builds_tab.choose_a_part_to_leave")
                            } else {
                                pick.clone()
                            })
                            .show_ui(ui, |ui| {
                                for reference in &free {
                                    if ui
                                        .selectable_label(&pick == reference, reference)
                                        .on_hover_text(t!("docks.builds_tab.a_part_this_build_still.tip"))
                                        .clicked()
                                    {
                                        pick = reference.clone();
                                        ui.close();
                                    }
                                }
                            })
                            .response.named(&t!("a11y.part_to_populate"))
                            .on_hover_text(
                                t!("docks.builds_tab.pick_a_part_then_leave.tip"),
                            );
                        if ui
                            .add_enabled(!pick.is_empty(), egui::Button::new(t!("docks.builds_tab.leave_off")))
                            .on_hover_text(
                                t!("docks.builds_tab.leave_off.tip"),
                            )
                            .clicked()
                            && let Some(component) = self
                                .project
                                .components
                                .iter()
                                .find(|c| c.reference == pick)
                                .map(|c| c.id)
                        {
                            self.run(
                                "variant.set_dnp",
                                json!({"name": variant.name, "ids": [component], "dnp": true}),
                            );
                            self.build_pick = None;
                            pick.clear();
                        }
                    });
                    self.build_pick = if pick.is_empty() {
                        None
                    } else {
                        Some(pick)
                    };
                    if free.is_empty() {
                        ui.label(
                            egui::RichText::new(t!("docks.builds_tab.every_part_in_this_design"))
                                .small()
                                .color(self.muted()),
                        );
                    }
                    for swap in &variant.footprints {
                        let Some(reference) = self
                            .project
                            .components
                            .iter()
                            .find(|c| c.id == swap.component)
                            .map(|c| c.reference.clone())
                        else {
                            continue;
                        };
                        ui.horizontal(|ui| {
                            ui.label(format!("{} ", t!("docks.builds_tab.text")));
                            ui.label(t!("docks.builds_tab.reference_fits_footprint", reference = reference, footprint = swap.footprint));
                            if ui
                                .tap_button(t!("docks.builds_tab.text2"))
                                .on_hover_text(t!("docks.builds_tab.text22.tip"))
                                .clicked()
                            {
                                self.run(
                                    "variant.clear_footprint",
                                    json!({"name": variant.name, "component": swap.component}),
                                );
                            }
                        });
                    }
                    let mut swap = self.swap_pick.clone().unwrap_or_default();
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt(("build-swap", variant.name.clone()))
                            .selected_text(if swap.is_empty() {
                                t!("docks.builds_tab.choose_a_part_to_swap")
                            } else {
                                swap.clone()
                            })
                            .show_ui(ui, |ui| {
                                for c in &self.project.components {
                                    if ui
                                        .selectable_label(swap == c.reference, &c.reference)
                                        .on_hover_text(t!("docks.builds_tab.a_part_in_this_design.tip"))
                                        .clicked()
                                    {
                                        swap = c.reference.clone();
                                        ui.close();
                                    }
                                }
                            })
                            .response.named(&t!("a11y.part_to_swap"))
                            .on_hover_text(
                                t!("docks.builds_tab.pick_a_part_name_its.tip"),
                            );
                        ui.add(
                            crate::targets::text_field(&mut self.swap_name)
                                .desired_width(80.0)
                                .hint_text(t!("docks.builds_tab.package_name")),
                        ).named(&t!("docks.builds_tab.package_name"))
                        .on_hover_text(
                            t!("docks.builds_tab.package_name.tip"),
                        );
                        if ui
                            .add_enabled(
                                !swap.is_empty() && !self.swap_name.trim().is_empty(),
                                egui::Button::new(t!("docks.builds_tab.swap_package")),
                            )
                            .on_hover_text(
                                t!("docks.builds_tab.swap_package.tip"),
                            )
                            .clicked()
                            && let Some(component) = self
                                .project
                                .components
                                .iter()
                                .find(|c| c.reference == swap)
                                .map(|c| c.id)
                        {
                            let footprint = self.swap_name.trim().to_owned();
                            self.run(
                                "variant.set_footprint",
                                json!({"name": variant.name, "component": component, "footprint": footprint}),
                            );
                            self.swap_pick = None;
                            self.swap_name.clear();
                            swap.clear();
                        }
                    });
                    self.swap_pick = if swap.is_empty() {
                        None
                    } else {
                        Some(swap)
                    };
                }
            });
        }
        if self.project.variants.is_empty() {
            ui.label(
                egui::RichText::new(t!("docks.builds_tab.no_extra_builds_this_board"))
                    .small()
                    .color(self.muted()),
            );
        }
    }
    /// The folder make files land in: the typed one, or "outputs" beside the design.
    pub(crate) fn make_directory(&self) -> String {
        if !self.make_dir.trim().is_empty() {
            return self.make_dir.trim().to_owned();
        }
        let parent = std::path::Path::new(&self.path)
            .parent()
            .map_or_else(|| std::path::PathBuf::from("."), |p| p.to_path_buf());
        parent.join("outputs").to_string_lossy().into_owned()
    }
    /// Run a write-only make file tool into the make folder, creating it first.
    fn write_make_files(&mut self, tool: &str) {
        let directory = self.make_directory();
        if std::fs::create_dir_all(&directory).is_err() {
            self.message = t!("status.write_make_files.that_folder_could_not_be");
            return;
        }
        // The report is a single text file; every other tool takes the folder.
        let path = if tool == "report.write" {
            std::path::Path::new(&directory)
                .join("report.txt")
                .to_string_lossy()
                .into_owned()
        } else {
            directory
        };
        self.tool_call(tool, json!({"path": path}));
    }
    /// Write the UV print artwork for one side into the make folder.
    fn write_uv_print_files(&mut self, side: &str, label: &str) {
        let directory = self.make_directory();
        if std::fs::create_dir_all(&directory).is_err() {
            self.message = t!("status.write_uv_print_files.that_folder_could_not_be");
            return;
        }
        let job = format!("uvprint-{side}");
        let _ = self.tool_call(
            "output_job.add",
            json!({"name": &job, "kinds": ["uv_print"]}),
        );
        if self.tool_call(
            "output_job.run",
            json!({"name": &job, "directory": &directory, "uv_print": {"side": side}}),
        ) {
            self.message = t!(
                "status.write_uv_print_files.label_saved_in_directory",
                label = label,
                directory = directory
            );
        }
    }
    /// Add one output job and write its files into the make folder.
    ///
    /// # Rules
    /// - Creates the make directory first; failures stay in the status line.
    fn write_job_file(&mut self, job: &str, kind: &str, label: &str) {
        let directory = self.make_directory();
        if std::fs::create_dir_all(&directory).is_err() {
            self.message = t!("status.write_job_file.that_folder_could_not_be");
            return;
        }
        let _ = self.tool_call("output_job.add", json!({"name": job, "kinds": [kind]}));
        if self.tool_call(
            "output_job.run",
            json!({"name": job, "directory": &directory}),
        ) {
            self.message = t!(
                "status.write_job_file.label_saved_in_directory",
                label = label,
                directory = directory
            );
        }
    }
    /// Write the complete fab package (Gerber, drill, BOM, CPL, readme) into the make folder.
    fn write_fab_complete(&mut self) {
        let directory = self.make_directory();
        if std::fs::create_dir_all(&directory).is_err() {
            self.message = t!("status.write_fab_complete.that_folder_could_not_be");
            return;
        }
        if self.tool_call(
            "package.export",
            json!({"id": "fab_complete", "directory": &directory}),
        ) {
            self.message = t!(
                "status.write_fab_complete.saved_in_directory",
                directory = directory
            );
        }
    }
    /// Default width and allowed range of the right aside. The left aside is already
    /// laid out, so what is left of the window tells how much of it the drawing keeps.
    fn right_aside_sizes(ui: &egui::Ui) -> (f32, std::ops::RangeInclusive<f32>) {
        let window = ui.ctx().content_rect().width();
        let widths = aside::aside_widths(window, false);
        let left = window - ui.available_width();
        let most = widths.right_max_beside(left);
        (
            widths.right_default.clamp(widths.right_min, most),
            widths.right_min..=most,
        )
    }
    /// The right aside, or a bottom strip when the window is narrow: properties and assistant.
    ///
    /// # Dependencies
    /// - crates/ui-egui/src/aside.rs
    fn inspector(&mut self, ui: &mut egui::Ui) {
        if Self::narrow_window(ui.ctx()) {
            let panel = egui::Panel::bottom("inspector-narrow")
                .default_size(260.0)
                .frame(Self::dock_frame(ui.style()))
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| self.inspector_body(ui, 0.0));
                });
            if let Some(ws) = workspace::workspace_for(self.tab) {
                let id = format!("{}.inspector", ws.id());
                tour::anchor::anchor(ui, &id, &panel.response);
            }
            return;
        }
        let tokens = theme::tokens(ui.ctx());
        let (default, range) = Self::right_aside_sizes(ui);
        let panel = egui::Panel::right("inspector")
            .default_size(default)
            .size_range(range)
            .frame(
                egui::Frame::NONE
                    .fill(tokens.panel)
                    .stroke(egui::Stroke::new(theme::BORDER, tokens.line)),
            )
            .show(ui, |ui| {
                self.inspector_body(ui, 0.0);
            });
        if let Some(ws) = workspace::workspace_for(self.tab) {
            let id = format!("{}.inspector", ws.id());
            tour::anchor::anchor(ui, &id, &panel.response);
        }
    }
    /// The layers tree over the properties page, in the side dock or, in a
    /// narrow window, in the strip under the drawing. `top_h` is the height
    /// the layers tree gets.
    fn inspector_body(&mut self, ui: &mut egui::Ui, _top_h: f32) {
        if self.preferences.aside_lower_tab > 1 {
            self.preferences.aside_lower_tab = 0;
        }
        {
            let props = t!("board.inspector.properties");
            let props_tip = t!("board.inspector.properties.tip");
            let assist = assistant::tab_label(self.assistant.waiting());
            let assist_tip = assistant::tab_tip();
            let mut items = vec![ui_kit::tab_bar::TabItem::new(&props, &props_tip)];
            if assistant::shown(self) {
                items.push(ui_kit::tab_bar::TabItem::new(&assist, &assist_tip));
            }
            let mut index = usize::from(self.preferences.aside_lower_tab);
            let response = ui_kit::tab_bar::tab_bar(
                ui,
                "right-aside-tabs",
                &mut index,
                &items,
                ui_kit::tab_bar::TabSize::Aside,
                None,
            );
            if response.changed() {
                self.preferences.aside_lower_tab = index as _;
            }
        }
        if self.preferences.aside_lower_tab == 1 && assistant::shown(self) {
            let mut padded = egui::Frame::NONE
                .inner_margin(theme::aside_margin())
                .begin(ui);
            self.tour_panel_hints(&mut padded.content_ui);
            assistant::pane::show(self, &mut padded.content_ui);
            padded.end(ui);
            return;
        }
        if self.tab == Tab::Library {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| self.library_properties(ui));
            return;
        }
        if self.tab == Tab::Analyze {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| self.analyze_properties(ui));
            return;
        }
        if self.tab == Tab::Files {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    egui::Frame::NONE
                        .inner_margin(theme::aside_margin())
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = theme::ASIDE_ROW_GAP;
                            self.files_properties(ui);
                        });
                });
            return;
        }
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // One padding for the whole aside: the content below adds none of its own.
                let mut padded = egui::Frame::NONE
                    .inner_margin(theme::aside_margin())
                    .begin(ui);
                {
                    let ui = &mut padded.content_ui;
                    ui.spacing_mut().item_spacing.y = theme::ASIDE_ROW_GAP;
                    if matches!(
                        self.tool,
                        Tool::DrawLayer | Tool::Hole | Tool::Fiducial | Tool::Cutout
                    ) {
                        egui::Frame::NONE
                            .inner_margin(egui::Margin::ZERO)
                            .show(ui, |ui| self.draw_tool_options(ui));
                    }
                    if self.tab == Tab::Schematic
                        && matches!(self.tool, Tool::SheetShape(_) | Tool::SheetText)
                    {
                        egui::Frame::NONE
                            .inner_margin(egui::Margin::ZERO)
                            .show(ui, |ui| self.sheet_draw_tool_options(ui));
                    }
                    if matches!(self.tool, Tool::Pad) {
                        egui::Frame::NONE
                            .inner_margin(egui::Margin::ZERO)
                            .show(ui, |ui| self.pad_tool_options(ui));
                    }
                    if matches!(self.tool, Tool::Via) {
                        egui::Frame::NONE
                            .inner_margin(egui::Margin::ZERO)
                            .show(ui, |ui| self.via_tool_options(ui));
                    }
                    if matches!(self.tool, Tool::Port) {
                        egui::Frame::NONE
                            .inner_margin(egui::Margin::ZERO)
                            .show(ui, |ui| self.port_tool_options(ui));
                    }
                    if let Some(page) = self.hovered_page_preview() {
                        self.page_properties(ui, page, true);
                    } else if self.selected.is_none()
                        && self.editing_shape().0.len() >= 3
                        && (self.outline_ui.segment.is_some()
                            || self
                                .tree
                                .selected_key
                                .as_deref()
                                .is_some_and(|k| k == "edge" || k.ends_with("/edge")))
                    {
                        egui::Frame::NONE
                            .inner_margin(egui::Margin::ZERO)
                            .show(ui, |ui| self.outline_inspector(ui));
                    } else if self.selected.is_none() && self.tree.selected_key.is_some() {
                        self.tree_row_properties(ui);
                    } else if let Some(id) = self
                        .selected
                        .filter(|id| datums::is_datum(&self.project, *id))
                    {
                        egui::Frame::NONE
                            .inner_margin(egui::Margin::ZERO)
                            .show(ui, |ui| self.datum_inspector(ui, id));
                    } else if let Some(id) = self
                        .selected
                        .filter(|id| self.project.board.user_layers.iter().any(|l| l.id == *id))
                    {
                        egui::Frame::NONE
                            .inner_margin(egui::Margin::ZERO)
                            .show(ui, |ui| self.art_layer_properties(ui, id));
                    } else if let Some(id) = self.selected {
                        let c = self.project.component(id).cloned().or_else(|| {
                            self.project
                                .footprint(id)
                                .and_then(|f| self.project.component(f.component))
                                .cloned()
                        });
                        if let Some(c) = c {
                            self.part_properties(ui, id, &c);
                        } else {
                            self.si_focus_properties(ui, id);
                            self.object_general(ui, id);
                            self.cutout_properties(ui, id);
                            self.make_cutout_button(ui, id);
                            self.via_span_controls(ui, id);
                            self.via_covering_controls(ui, id);
                            self.via_backdrill_controls(ui, id);
                            if let Some(track) =
                                self.project.board.tracks.iter().find(|t| t.id == id)
                            {
                                let curved = track.arc.is_some();
                                let net = track.net;
                                let mid = (
                                    (track.start.x + track.end.x) / 2.0,
                                    (track.start.y + track.end.y) / 2.0,
                                );
                                let near = |a: Point, b: Point| {
                                    (a.x - b.x).abs() < 1e-4 && (a.y - b.y).abs() < 1e-4
                                };
                                let span = |a: Point, b: Point| {
                                    ((b.x - a.x).powi(2) + (b.y - a.y).powi(2)).sqrt()
                                };
                                let own_len = span(track.start, track.end);
                                let mate = self
                                    .project
                                    .board
                                    .tracks
                                    .iter()
                                    .filter(|o| o.id != id && o.net == track.net)
                                    .filter_map(|o| {
                                        let joined = near(o.start, track.start)
                                            || near(o.start, track.end)
                                            || near(o.end, track.start)
                                            || near(o.end, track.end);
                                        joined.then(|| (o.id, span(o.start, o.end)))
                                    })
                                    .min_by(|a, b| a.1.total_cmp(&b.1));
                                let max_cut = mate.map_or(0.05, |(_, len)| len.min(own_len) * 0.45);
                                ui_kit::section::section(
                                    ui,
                                    "track",
                                    &t!("props.track"),
                                    &t!("props.track.tip"),
                                    |ui| {
                                        ui.label(t!("board.inspector.wire_width"));
                                        ui.add(crate::number_entry::localized_active(
                                            egui::DragValue::new(&mut self.track_width)
                                                .range(0.05..=10.0)
                                                .speed(0.05)
                                                .suffix(format!(" {}", t!("unit.mm"))),
                                            3,
                                        ))
                                        .named(&t!("rules.rules_tab.wire_width"))
                                        .on_hover_text(t!("unit.mm7.tip"));
                                        if ui
                                            .button(t!("board.inspector.set_width"))
                                            .on_hover_text(command_tip("track.set_width"))
                                            .clicked()
                                        {
                                            self.run(
                                                "track.set_width",
                                                json!({"id": id, "width": self.track_width}),
                                            );
                                        }
                                        if ui
                                            .button(t!("board.inspector.thicken_whole_connection"))
                                            .on_hover_text(t!(
                                                "board.inspector.thicken_whole_connection.tip"
                                            ))
                                            .clicked()
                                        {
                                            self.run(
                                                "track.set_width_net",
                                                json!({"net": net, "width": self.track_width}),
                                            );
                                        }
                                        if ui
                                            .add_enabled(
                                                curved,
                                                egui::Button::new(t!("board.inspector.straighten")),
                                            )
                                            .on_hover_text(if curved {
                                                t!("board.inspector.pull_this_curved_wire_into")
                                            } else {
                                                t!("board.inspector.this_wire_is_already_straight")
                                            })
                                            .clicked()
                                        {
                                            self.run("track.straighten", json!({"id": id}));
                                        }
                                        let corner_ready = mate.is_some();
                                        ui.horizontal(|ui| {
                                            ui.add_enabled(
                                                corner_ready,
                                                crate::number_entry::localized_active(
                                                    egui::DragValue::new(&mut self.chamfer_size)
                                                        .range(0.05..=1.5)
                                                        .speed(0.05)
                                                        .suffix(format!(" {}", t!("unit.mm"))),
                                                    3,
                                                ),
                                            )
                                            .named(&t!("pad.corner"))
                                            .on_hover_text(t!("unit.mm8.tip"));
                                            if ui
                                            .add_enabled(
                                                corner_ready,
                                                egui::Button::new(t!("board.inspector.cut_corner")),
                                            )
                                            .on_hover_text(if corner_ready {
                                                t!("board.inspector.trade_the_sharp_angle_where")
                                            } else {
                                                t!("board.inspector.this_wire_does_not_meet")
                                            })
                                            .clicked()
                                            && let Some((other, _)) = mate
                                        {
                                            let size = self.chamfer_size.min(max_cut);
                                            self.run(
                                                "track.chamfer",
                                                json!({"a": id, "b": other, "size": size}),
                                            );
                                        }
                                        });
                                        self.round_corner_button(ui, id, mate.map(|m| m.0));
                                        if ui
                                            .button(t!("board.inspector.cut_in_half"))
                                            .on_hover_text(t!("board.inspector.cut_in_half.tip"))
                                            .clicked()
                                        {
                                            self.run(
                                                "track.split",
                                                json!({"id": id, "at": {"x": mid.0, "y": mid.1}}),
                                            );
                                        }
                                        if self.si_focus.as_ref().is_some_and(|f| f.net == net) {
                                            self.tune_section(ui, id, net);
                                        } else {
                                            self.impedance_section(ui, id, net);
                                        }
                                    },
                                );
                            }
                            if let Some(zone) = self
                                .project
                                .board
                                .zones
                                .iter()
                                .find(|z| z.id == id)
                                .filter(|z| z.kind.as_deref() != Some("teardrop"))
                            {
                                let net = zone.net;
                                let (mut min_x, mut max_x, mut min_y, mut max_y) =
                                    (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
                                for p in &zone.outline {
                                    min_x = min_x.min(p.x);
                                    max_x = max_x.max(p.x);
                                    min_y = min_y.min(p.y);
                                    max_y = max_y.max(p.y);
                                }
                                ui_kit::section::section(
                                    ui,
                                    "zone",
                                    &t!("props.zone"),
                                    &t!("props.zone.tip"),
                                    |ui| {
                                        self.pour_panel(ui, id);
                                        ui.add_space(10.0);
                                        ui.label(t!("board.inspector.ground_stitching"));
                                        ui.add(crate::number_entry::localized_active(
                                            egui::DragValue::new(&mut self.stitch_spacing)
                                                .range(0.5..=50.0)
                                                .speed(0.5)
                                                .suffix(format!(" {}", t!("unit.mm"))),
                                            3,
                                        ))
                                        .named(&t!("a11y.stitch_spacing"))
                                        .on_hover_text(t!("unit.mm9.tip"));
                                        if ui
                                            .button(t!("board.inspector.fill_with_vias"))
                                            .on_hover_text(t!("board.inspector.fill_with_vias.tip"))
                                            .clicked()
                                        {
                                            self.run(
                                                "via.stitch",
                                                json!({
                                                    "net": net,
                                                    "bounds": {
                                                        "x": min_x,
                                                        "y": min_y,
                                                        "width": max_x - min_x,
                                                        "height": max_y - min_y,
                                                    },
                                                    "spacing": self.stitch_spacing,
                                                    "diameter": 0.6,
                                                    "drill": 0.3,
                                                }),
                                            );
                                        }
                                    },
                                );
                            }
                        }
                        if self.project.component(id).is_none()
                            && self.project.footprint(id).is_none()
                        {
                            egui::Frame::NONE
                                .inner_margin(egui::Margin::ZERO)
                                .show(ui, |ui| {
                                    if ui_kit::button::secondary_button(
                                        ui,
                                        None,
                                        &t!("board.inspector.delete"),
                                        &t!("board.inspector.delete.tip"),
                                        ui_kit::button::Size::Normal,
                                        true,
                                    )
                                    .clicked()
                                    {
                                        self.delete_selection();
                                    }
                                });
                        }
                    } else {
                        egui::Frame::NONE
                            .inner_margin(egui::Margin::ZERO)
                            .show(ui, |ui| {
                                ui.heading(t!("board.inspector.nothing_selected"));
                                ui.label(t!("board.inspector.select_an_item_on_the"));
                            });
                    }
                }
                padded.end(ui);
            });
    }
    /// The status bar: project line, message, findings counts, zoom and cursor.
    ///
    /// # Rules
    /// - Warning and error counts open the bottom sheet on its Findings tab; the command strip calls `execute_palette_params`.
    fn footer(&mut self, ui: &mut egui::Ui) {
        // Notes count with the warnings: the bar says only "warnings" and "errors".
        let (fix, mind) = self.findings().counts().strip();
        let (base, zoom) = match self.tab {
            Tab::Schematic => (15.0, self.schematic.zoom),
            _ => (11.0, self.pcb.zoom),
        };
        let zoom_pct = (zoom / base * 100.0).round() as i32;
        let tokens = theme::tokens(ui.ctx());
        egui::Panel::bottom("status")
            .exact_size(theme::STATUS_HEIGHT)
            .frame(
                egui::Frame::NONE
                    .fill(tokens.ground)
                    .stroke(egui::Stroke::new(theme::BORDER, tokens.line))
                    .inner_margin(egui::Margin::symmetric(8, 0)),
            )
            .show(ui, |ui| {
                use ui_kit::{
                    icons as kit_icons,
                    status_item::{status_item, status_item_named},
                };
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    self.footer_project(ui);
                    let status =
                        status_item(ui, None, &self.message, &t!("status.message.tip"), false);
                    a11y::announce_status(ui.ctx(), &status, &self.message);
                    if self.checking() {
                        status_item(
                            ui,
                            None,
                            &t!("status.checking"),
                            &t!("status.checking.tip"),
                            false,
                        );
                    }
                    if !self.edit.hint.is_empty() {
                        status_item(ui, None, &self.edit.hint, &t!("modifier.status.tip"), false);
                    } else if !self.shape_status().is_empty() {
                        status_item(
                            ui,
                            None,
                            &self.shape_status(),
                            &t!("shape.status.tip"),
                            false,
                        );
                    } else if let Some(text) = self.keyboard_cursor_status() {
                        let layer = self.route_layer_status();
                        let tip = t!("board.footer.key_cursor_xy_mm.tip");
                        let cursor = status_item(ui, None, &text, &tip, false);
                        status_item(ui, None, &layer, &t!("view.layer_status.tip"), false);
                        a11y::announce_status(ui.ctx(), &cursor, &text);
                    } else if !matches!(self.tool, Tool::Select) {
                        status_item(
                            ui,
                            None,
                            &self.status_hint(),
                            &t!("status.message.tip"),
                            false,
                        );
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let zoom_text = t!("board.footer.zoom_pct", zoom_pct = zoom_pct);
                        let zoom_level = t!("board.footer.zoom_level");
                        status_item_named(
                            ui,
                            None,
                            &zoom_text,
                            &t!("board.footer.zoom_pct.tip"),
                            true,
                            &zoom_level,
                        );
                        if let Some(p) = self.cursor {
                            let text = t!(
                                "board.footer.x_y_mm",
                                x = format!("{:.2}", p.x),
                                y = format!("{:.2}", p.y)
                            );
                            status_item(ui, None, &text, &t!("board.footer.x_y_mm.tip"), true);
                        }
                        if self.tab == Tab::Pcb {
                            let text = self.layer_status();
                            status_item(ui, None, &text, &t!("view.layer_status.tip"), false);
                            if !Self::narrow_window(ui.ctx()) {
                                let totals = self.layout_totals_text();
                                status_item(
                                    ui,
                                    None,
                                    &totals,
                                    &t!("board.footer.unrouted.tip"),
                                    false,
                                );
                            }
                        }
                        if let Some(reading) = self.measure_readout() {
                            status_item(
                                ui,
                                None,
                                &reading,
                                &t!("board.footer.the_last_measurement_press_esc.tip"),
                                true,
                            );
                        }
                        let warn_text = self.catalog.plural("board.footer.warnings", mind as u64);
                        let fix_text = self.catalog.plural("board.footer.errors", fix as u64);
                        let warn_btn = status_item(
                            ui,
                            Some(kit_icons::WARNING),
                            &warn_text,
                            &t!("board.footer.warnings.tip"),
                            false,
                        );
                        let fix_btn = status_item(
                            ui,
                            Some(kit_icons::ERROR),
                            &fix_text,
                            &t!("board.footer.errors.tip"),
                            false,
                        );
                        if fix_btn.clicked() || warn_btn.clicked() {
                            self.open_sheet(bottom_sheet::SheetTab::Findings);
                        }
                    });
                });
            });
        if self.command_open {
            egui::Panel::bottom("commands")
                .frame(Self::dock_frame(ui.style()))
                .resizable(true)
                .default_size(220.0)
                .show(ui, |ui| {
                    let query = self.command_query.clone();
                    let matches: Vec<_> = pcbcraft_engine::commands()
                        .into_iter()
                        .chain(std::iter::once(board_side::view_command()))
                        .filter(|spec| {
                            query.is_empty()
                                || fuzzy_match(&query, spec.id)
                                || fuzzy_match(&query, spec.description)
                        })
                        .collect();
                    ui.set_width(ui.available_width());
                    let row_w = ui.available_width();
                    ui.label(
                        egui::RichText::new(t!("board.footer.search"))
                            .small()
                            .color(self.accent()),
                    );
                    let search = ui
                        .add(
                            crate::targets::text_field(&mut self.command_query)
                                .hint_text(t!("board.footer.filter_command_names_and_descriptions"))
                                .desired_width(row_w),
                        )
                        .named(&t!("board.footer.filter_command_names_and_descriptions"));
                    if self.command_focus {
                        search.request_focus();
                        self.command_focus = false;
                    }
                    ui.label(
                        egui::RichText::new(t!("board.footer.parameters"))
                            .small()
                            .color(self.accent()),
                    );
                    let fields = ui
                        .add(
                            egui::TextEdit::multiline(&mut self.params)
                                .hint_text(t!("board.footer.parameters_as_json_one_line"))
                                .desired_width(row_w)
                                .desired_rows(3)
                                .interactive(true),
                        )
                        .named(&t!("board.footer.parameters_as_json_one_line"))
                        .on_hover_text(t!("board.footer.parameters_as_json_one_line.tip"));
                    if ui
                        .button(t!("board.footer.execute"))
                        .on_hover_text(t!("board.footer.execute.tip"))
                        .clicked()
                    {
                        self.execute_palette_params();
                    }
                    let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if query != self.command_query {
                        self.command_index = 0;
                    }
                    let stepped = ui.input(|i| {
                        i.key_pressed(egui::Key::ArrowDown) as isize
                            - i.key_pressed(egui::Key::ArrowUp) as isize
                    });
                    if stepped != 0 {
                        self.command_index = step_index(self.command_index, matches.len(), stepped);
                        self.command_scroll = true;
                        if !search.has_focus() {
                            search.request_focus();
                        }
                    }
                    if enter
                        && search.lost_focus()
                        && let Some(spec) =
                            matches.get(step_index(self.command_index, matches.len(), 0))
                    {
                        self.command = spec.id.into();
                        self.params = params_template(spec);
                        fields.request_focus();
                    } else if enter
                        && ((tool_modifiers::held_now(ui.ctx()).primary && fields.has_focus())
                            || fields.lost_focus())
                    {
                        self.execute_palette_params();
                    }
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(t!(
                                "board.footer.len_of_len2_commands_match",
                                len = matches.len(),
                                len2 = pcbcraft_engine::commands().len()
                            ))
                            .small()
                            .color(self.muted()),
                        )
                        .wrap(),
                    );
                    egui::ScrollArea::vertical()
                        .max_height(180.0)
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            if let Some(spec) = pcbcraft_engine::commands()
                                .into_iter()
                                .find(|spec| spec.id == self.command)
                            {
                                for line in param_help(&spec) {
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(line).small().color(self.muted()),
                                        )
                                        .wrap(),
                                    );
                                }
                            }
                            if self.tab == Tab::Pcb {
                                ui.add_space(8.0);
                                ui.label(
                                    egui::RichText::new(t!(
                                        "board.footer.keyboard_on_board_heading"
                                    ))
                                    .strong(),
                                )
                                .on_hover_text(t!("board.footer.keyboard_on_board_heading.tip"));
                                ui.label(
                                    egui::RichText::new(t!("board.footer.keyboard_on_board_line"))
                                        .small()
                                        .color(self.muted()),
                                );
                            }
                            for (cmd, list_key) in self.tour.command_entries() {
                                let label = pcbcraft_text::lookup(&list_key, &[]);
                                if !query.is_empty()
                                    && !fuzzy_match(&query, &label)
                                    && !fuzzy_match(&query, &cmd)
                                {
                                    continue;
                                }
                                let row_text = t!("tour.command.row", label = label);
                                if ui
                                    .add(egui::Button::selectable(false, row_text).wrap())
                                    .on_hover_text(t!("tour.command.row.tip"))
                                    .clicked()
                                {
                                    let id = cmd.strip_prefix("tour:").unwrap_or(&cmd);
                                    self.tour.start_from_menu(
                                        &mut self.preferences.tour_progress,
                                        id,
                                        tour::state::MenuAction::Start,
                                    );
                                }
                            }
                            for (row, spec) in matches.iter().enumerate() {
                                let row_text = t!(
                                    "board.footer.id_description",
                                    id = spec.id,
                                    description = spec.description
                                );
                                let on_row = self.command == spec.id
                                    || row == step_index(self.command_index, matches.len(), 0);
                                let response = ui
                                    .add(egui::Button::selectable(on_row, row_text).wrap())
                                    .on_hover_text(t!("board.footer.id_description.tip"));
                                if row == self.command_index && self.command_scroll {
                                    response.scroll_to_me(Some(egui::Align::Center));
                                }
                                if response.clicked() {
                                    self.command = spec.id.into();
                                    self.params = params_template(spec);
                                    self.command_index = row;
                                }
                            }
                            self.command_scroll = false;
                        });
                });
        }
        let about_muted = self.muted();
        brand::about_window(ui, &mut self.about_open, about_muted);
        self.array_window(ui.ctx());
        self.file_dialog_window(ui.ctx());
        self.net_privacy_prompts(ui.ctx());
        self.project_settings_window(ui.ctx());
        self.preferences_window(ui.ctx());
        let chooser_was_open = self.chooser_open();
        if let Some(pick) = self.chooser_window(ui.ctx()) {
            self.chooser_done(ui.ctx(), pick);
        } else if chooser_was_open && !self.chooser_open() {
            self.library_export_cancel();
        }
        self.store_library_source_prefs();
        if self.shortcuts_open {
            let muted = self.muted();
            // The list is longer than a laptop screen, so it scrolls inside the window.
            let tallest = ui.ctx().content_rect().height() * 0.7;
            egui::Window::new(t!("board.footer.keyboard_shortcuts"))
                .open(&mut self.shortcuts_open)
                .resizable(false)
                .show(ui, |ui| {
                    let width = ui.available_width();
                    egui::ScrollArea::vertical()
                        .max_height(tallest)
                        .show(ui, |ui| {
                            ui.set_width(width);
                            for (keys, action, context) in
                                self.preferences.active_keymap().rows_for_help()
                            {
                                ui.horizontal_top(|ui| {
                                    ui.label(egui::RichText::new(keys).monospace().strong());
                                    ui.vertical(|ui| {
                                        ui.set_width(ui.available_width());
                                        ui.add(egui::Label::new(action).wrap());
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(context).small().color(muted),
                                            )
                                            .wrap(),
                                        );
                                    });
                                });
                                ui.add_space(4.0);
                            }
                        });
                });
        }
    }
    /// The collapsed list of the original starter symbols, with a place button each.
    pub(crate) fn library_starter_symbols(&mut self, ui: &mut egui::Ui) {
        ui.collapsing(t!("library.library.original_starter_symbols"), |ui| {
            for t in TEMPLATES {
                egui::Frame::group(ui.style())
                    .inner_margin(18.0)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(egui::RichText::new(t.label).size(18.0).strong());
                                ui.label(t!(
                                    "library.library.prefix_value_2_pins",
                                    prefix = t.prefix,
                                    value = t.value
                                ));
                            });
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .button(t!("library.library.place_in_schematic"))
                                        .on_hover_text(command_tip("component.place_library"))
                                        .clicked()
                                    {
                                        self.change_tab(Tab::Schematic);
                                        self.tool = Tool::Place(t.kind.into());
                                    }
                                },
                            );
                        });
                    });
                ui.add_space(10.0);
            }
        })
        .header_response
        .on_hover_text(t!("library.browser.show_or_hide_the_starter.tip"));
    }
    /// The library check results and the lists of hidden findings and quiet
    /// zones, shown under the findings rows in the bottom sheet.
    ///
    /// # Rules
    /// Each hidden finding and quiet zone can be brought back from here until
    /// Project settings takes these lists over.
    fn checks_view(&mut self, ui: &mut egui::Ui) {
        let silenced: Vec<(String, usize)> = self
            .project
            .rule_exclusions
            .iter()
            .map(|(code, ids)| (code.clone(), ids.len()))
            .collect();
        if !silenced.is_empty() {
            ui.label(
                egui::RichText::new(t!("checks.checks_view.things_you_asked_not_to"))
                    .size(Self::CAPTION)
                    .color(self.muted()),
            );
            for (code, count) in silenced {
                ui.horizontal(|ui| {
                    ui.label(t!(
                        "checks.checks_view.code_count_hidden",
                        code = code,
                        count = count
                    ));
                    if ui
                        .tap_button(t!("checks.checks_view.bring_back_code", code = code))
                        .on_hover_text(t!("checks.checks_view.bring_back_code.tip"))
                        .clicked()
                    {
                        self.run("rules.include", json!({"code": code}));
                    }
                });
            }
            ui.add_space(12.0);
        }
        let zones: Vec<(String, usize)> = self
            .project
            .rule_regions
            .iter()
            .map(|(code, regions)| (code.clone(), regions.len()))
            .collect();
        if !zones.is_empty() {
            ui.label(
                egui::RichText::new(t!("checks.checks_view.quiet_zones_checks_that_leave"))
                    .size(Self::CAPTION)
                    .color(self.muted()),
            );
            for (code, count) in zones {
                ui.horizontal(|ui| {
                    ui.label(t!(
                        "checks.checks_view.code_count_zone_s",
                        code = code,
                        count = count
                    ));
                    if ui
                        .tap_button(t!("checks.checks_view.clear_code_zones", code = code))
                        .on_hover_text(t!("checks.checks_view.clear_code_zones.tip"))
                        .clicked()
                    {
                        self.run("rules.include_region", json!({"code": code}));
                    }
                });
            }
            ui.add_space(12.0);
        }
    }
    /// Scripted capture mode: wait frames, apply flags, then save an image or exit.
    ///
    /// # Rules
    /// - Driven by launch flags on `App`; normal editing does not use this path.
    fn capture(&mut self, ctx: &egui::Context) {
        self.frames = self.frames.saturating_add(1);
        if self.frames == 3 && self.capture_sheet {
            self.open_sheet(bottom_sheet::SheetTab::Findings);
        }
        // A numeric reference names a via by id, so an image can show its protection.
        if self.frames == 3
            && let Some(via) = self
                .capture_select
                .as_deref()
                .and_then(|r| r.parse::<Id>().ok())
                .filter(|id| self.project.board.vias.iter().any(|v| v.id == *id))
        {
            self.capture_select = None;
            self.select(Some(via));
        }
        if self.frames == 3
            && let Some(old) = self.capture_select.as_deref().and_then(|s| match s {
                "power-port" => Some(false),
                "power-port-old" => Some(true),
                _ => None,
            })
        {
            // `--select power-port` drags the VBUS port away; `power-port-old` does it
            // the way the label-only move did, so the two images can be compared.
            self.capture_select = None;
            self.capture_power_port(ctx, old);
        }
        if self.frames == 3
            && let Some(row) = self
                .capture_select
                .as_deref()
                .and_then(|s| s.strip_prefix("row:"))
                .map(str::to_owned)
        {
            // `--select row:title` (or symbols, power, drawing) opens that page row.
            self.capture_select = None;
            self.select_sheet_row(0, &row);
        }
        if self.frames == 3
            && let Some(slug) = self
                .capture_select
                .as_deref()
                .and_then(|s| s.strip_prefix("analyze:"))
                .map(str::to_owned)
        {
            // `--select analyze:scope` (or checks pages such as electrical_checks) shows that entry.
            self.capture_select = None;
            if let Some(entry) = analyze::Entry::from_slug(&slug) {
                self.analyze.entry = entry;
            }
        }
        if self.frames == 3
            && let Some(rest) = self
                .capture_select
                .as_deref()
                .and_then(|s| s.strip_prefix("page:"))
                .map(str::to_owned)
        {
            // `--select page:Compute` shows that page (a name or an id) and selects its row in
            // the Layers tree; `page:Compute/symbols` selects its Symbols row instead.
            self.capture_select = None;
            let (page, row) = rest.split_once('/').unwrap_or((rest.as_str(), ""));
            if let Some(id) = self.resolve_page_token(page) {
                self.show_page(id);
                if row.is_empty() {
                    self.select(None);
                    self.tree.selected_key = Some(Self::page_row_key(id));
                } else {
                    self.select_sheet_row(id, row);
                }
            }
        }
        if self.frames == 3
            && let Some(token) = self.capture_schematic_sheet.take()
        {
            if let Some(id) = self.resolve_page_token(&token) {
                self.show_page(id);
                self.needs_fit = true;
            } else {
                let message = format!("unknown schematic page: {token}");
                eprintln!("{message}");
                self.message = message;
                self.capture = None;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                #[cfg(all(not(target_arch = "wasm32"), not(test)))]
                std::process::exit(1);
            }
        }
        if self.frames == 3
            && let Some(reference) = self.capture_select.take()
            && let Some(component) = self
                .project
                .components
                .iter()
                .find(|c| c.reference == reference)
        {
            let id = if self.tab == Tab::Pcb {
                self.project
                    .board
                    .footprints
                    .iter()
                    .find(|f| f.component == component.id)
                    .map_or(component.id, |f| f.id)
            } else {
                component.id
            };
            self.select(Some(id));
            if self.capture_menu {
                let at = egui::pos2(ctx.content_rect().center().x, ctx.content_rect().center().y);
                self.canvas_menu = Some((at, canvas::CanvasMenuKind::Object(id)));
            }
        }
        if self.frames == 3 {
            self.capture_scene();
        }
        ui_kit::menu::request_capture(ctx, self.capture_menu_tag.as_deref());
        let library_ready = !(self.tab == Tab::Library
            && self.libws.page == library_workspace::Page::Collections)
            || self.library.editor.mode != 0
            || (self.library.catalog.is_some()
                && (self.library.results.is_some() || self.library.path.is_empty())
                && self.library.pending.is_none());
        let needs_library_sources = (self.tab == Tab::Library
            && self.libws.page == library_workspace::Page::Sources)
            || self.edit.dialog.script.show.as_deref() == Some("preferences-libraries");
        let sources_ready = !needs_library_sources
            || (self.library.sources.is_some() && self.library.pending.is_none());
        if self.capture.is_some()
            && self.frames >= 5
            && library_ready
            && sources_ready
            && self.online_settled()
            && self.edit.dialog.script.ready()
            // A staged dialog fades in; wait until it is fully drawn.
            && (self.edit.dialog.script.show.is_none() || self.frames >= 30)
            && (self.tab != Tab::Files || self.files_home.settled(&self.files_probe_paths()))
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
        }
        if let Some(path) = self.capture.clone() {
            let images = ctx.input(|i| {
                i.events
                    .iter()
                    .filter_map(|e| {
                        if let egui::Event::Screenshot { image, .. } = e {
                            Some(image.clone())
                        } else {
                            None
                        }
                    })
                    .collect::<Vec<_>>()
            });
            for image in images {
                let bytes: Vec<u8> = image.pixels.iter().flat_map(|p| p.to_array()).collect();
                if let Err(e) = image::save_buffer(
                    &path,
                    &bytes,
                    image.size[0] as u32,
                    image.size[1] as u32,
                    image::ColorType::Rgba8,
                ) {
                    self.message = t!("status.capture.capture_failed_e", e = e);
                    eprintln!("{}", self.message);
                }
                self.capture = None;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            ctx.request_repaint();
        }
    }
}
impl App {
    /// Copy a PNG preview of the active schematic or board view to the clipboard.
    ///
    /// # Dependencies
    /// - crates/io/src/lib.rs
    fn copy_plot_to_clipboard(&mut self, ctx: &egui::Context) {
        let view = if matches!(self.tab, Tab::Schematic) {
            "schematic"
        } else {
            "pcb"
        };
        let bytes = self
            .session
            .lock()
            .ok()
            .and_then(|session| pcbcraft_io::preview_png(&session.project, view).ok())
            .and_then(|bytes| {
                let mut reader = std::io::Cursor::new(bytes);
                image::load(&mut reader, image::ImageFormat::Png)
                    .map(|image| image.into_rgba8())
                    .ok()
            });
        match bytes {
            Some(image) => {
                ctx.copy_image(egui::ColorImage::from_rgba_unmultiplied(
                    [image.width() as usize, image.height() as usize],
                    image.as_raw(),
                ));
                self.message = t!("status.copy_plot_to_clipboard.plot_copied_to_the_clipboard");
            }
            None => self.message = t!("status.copy_plot_to_clipboard.copy_failed_no_plot_to"),
        }
    }

    /// Record a control rectangle for scripted screenshots (e2e tests only).
    fn record_icon(&mut self, _id: &str, _rect: Rect) {
        #[cfg(test)]
        self.icon_rects.insert(_id.to_owned(), _rect);
    }

    /// A toolbar tooltip with the tool's hotkey and modifier lines added.
    fn tool_tip(
        &self,
        base: String,
        tool: tool_modifiers::ToolKind,
        hotkey: Option<tool_modifiers::Hotkey>,
    ) -> String {
        modifier_ui::tip(
            base,
            tool,
            hotkey,
            &self.preferences.modifiers,
            tool_modifiers::Platform::host(),
        )
    }
    /// Extra controls for the active layout tool: draw shape, hole size and fiducial size.
    fn draw_tool_options(&mut self, ui: &mut egui::Ui) {
        if self.tab != Tab::Pcb {
            return;
        }
        if matches!(self.tool, Tool::DrawLayer) {
            self.draw_on_chip(ui);
            ui.horizontal(|ui| {
                for (shape, label, tip) in [
                    (
                        DrawShape::Line,
                        t!("board.draw_tool_options.line"),
                        t!("board.draw_tool_options.two_clicks_start_and_end"),
                    ),
                    (
                        DrawShape::Rect,
                        t!("board.draw_tool_options.box"),
                        t!("board.draw_tool_options.two_clicks_on_opposite_corners"),
                    ),
                    (
                        DrawShape::Circle,
                        t!("board.draw_tool_options.circle"),
                        t!("board.draw_tool_options.centre_then_edge"),
                    ),
                    (
                        DrawShape::Poly,
                        t!("board.draw_tool_options.outline"),
                        t!("board.draw_tool_options.corners_enter_to_close"),
                    ),
                    (
                        DrawShape::Words,
                        t!("board.draw_tool_options.words"),
                        t!("board.draw_tool_options.type_below_then_click_once"),
                    ),
                ] {
                    if ui
                        .selectable_label(self.art_shape == shape, label)
                        .on_hover_text(tip)
                        .clicked()
                    {
                        self.art_shape = shape;
                        self.art_start = None;
                        self.art_points.clear();
                    }
                }
            });
            if self.art_shape == DrawShape::Words {
                ui.add(
                    crate::targets::text_field(&mut self.art_text)
                        .hint_text(t!("board.draw_tool_options.words_to_print"))
                        .desired_width(f32::INFINITY),
                )
                .named(&t!("board.draw_tool_options.words_to_print"))
                .on_hover_text(t!("board.draw_tool_options.words_to_print.tip"));
            }
            ui.separator();
        }
        if matches!(self.tool, Tool::Cutout) {
            self.cutout_tool_options(ui);
        }
        if matches!(self.tool, Tool::Hole) {
            ui.label(t!("board.draw_tool_options.mounting_hole_size"));
            ui.add(crate::number_entry::localized_active(
                egui::DragValue::new(&mut self.hole_diameter)
                    .speed(0.05)
                    .range(0.05..=25.0)
                    .suffix(format!(" {}", t!("unit.mm"))),
                3,
            ))
            .on_hover_text(t!("unit.mm5.tip"))
            .named(&t!("board.draw_tool_options.mounting_hole_size"));
            ui.separator();
        }
        if matches!(self.tool, Tool::Fiducial) {
            ui.label(t!("board.draw_tool_options.assembly_mark_size"));
            ui.add(crate::number_entry::localized_active(
                egui::DragValue::new(&mut self.fiducial_diameter)
                    .speed(0.05)
                    .range(0.2..=10.0)
                    .suffix(format!(" {}", t!("unit.mm"))),
                3,
            ))
            .on_hover_text(t!("unit.mm6.tip"))
            .named(&t!("board.draw_tool_options.assembly_mark_size"));
            ui.separator();
        }
    }

    /// The tool bar row; the items and the overflow menu live in `toolbar.rs`.
    fn tool_strip(&mut self, ui: &mut egui::Ui) {
        self.toolbar_row(ui);
    }
    /// The Layout 3D tab; picks and enclosure visibility sync through engine commands.
    ///
    /// # Dependencies
    /// - crates/ui-egui/src/board3d.rs
    fn board3d_tab(&mut self, ui: &mut egui::Ui) {
        let design_dir = std::path::Path::new(&self.path)
            .parent()
            .filter(|p| !p.as_os_str().is_empty());
        let mut env = board3d::Env {
            project: &self.project,
            revision: self.revision,
            selected: self.selected,
            bg: self.surface(),
            muted: self.muted(),
            design_dir,
            message: Some(&mut self.message),
        };
        if let Some(id) = board3d::show(&mut self.view3d, ui, &mut env) {
            self.select(Some(id));
        }
        if let Some(visible) = self.view3d.enclosure_visible_request.take() {
            self.tool_call("board.enclosure.set_view", json!({ "visible": visible }));
        }
    }

    /// Lay out one frame: menus, docks, the active workspace page and modals.
    fn show(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.repaint = Some(ctx.clone());
        pcbcraft_text::activate(&self.catalog);
        #[cfg(test)]
        self.icon_rects.clear();
        self.refresh();
        // Folder linking finishes on a worker thread; poll every frame so the table
        // updates when Preferences closes before `library_sources_poll` runs again.
        self.library.poll();
        self.adopt_legacy_selection();
        self.tour_tick();
        icons::install(&ctx);
        if self.preferences.theme_system
            && let Some(system) = ctx.system_theme()
        {
            self.preferences.dark = system == egui::Theme::Dark;
        }
        a11y::sync_ui_scale(&ctx, &mut self.preferences.ui_scale);
        self.assistant_frame();
        if self.style(&ctx) {
            // The font set takes effect on the next pass; painting now would
            // ask for a family that is not bound yet.
            ctx.request_discard("fonts installed");
            ctx.request_repaint();
            return;
        }
        self.webfs_frame(&ctx);
        cloud::pump(self, &ctx);
        cloud::conflict_modal(self, &ctx);
        cloud::save_window(self, &ctx);
        self.share_frame(&ctx);
        self.file_shortcuts(&ctx);
        self.shortcuts(&ctx);
        if self.compare_open {
            self.compare_window(&ctx);
        }
        self.datasheet_pane.ui(&ctx);
        self.datasheet_extract_frame(&ctx);
        self.edit_events(&ctx);
        self.header(ui);
        self.browser_recovery_banner(ui);
        self.footer(ui);
        self.renumber_window(&ctx);
        self.rules_dialog_window(&ctx);
        self.protocol_template_dialog_window(&ctx);
        self.online_update_dialog_window(&ctx);
        self.recovery_window(ui);
        self.setup_wizard_window(&ctx);
        if self.home_open {
            self.start_home(ui);
        } else {
            self.workbench_tabs(ui);
            self.toolbar_panel(ui);
            self.browser(ui);
            self.inspector(ui);
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE.fill(self.surface()))
                .show(ui, |ui| {
                    self.bottom_sheet(ui);
                    self.page_left = ui.max_rect().left();
                    if let Some(workspace) = workspace::workspace_for(self.tab) {
                        workspace.center(self, ui);
                    } else {
                        match self.tab {
                            Tab::Rules => {
                                egui::ScrollArea::vertical()
                                    .show(ui, |ui| Self::margined(ui, |ui| self.rules_tab(ui)));
                            }
                            Tab::Settings => {
                                egui::ScrollArea::vertical()
                                    .show(ui, |ui| Self::margined(ui, |ui| self.settings_tab(ui)));
                            }
                            _ => {}
                        }
                    }
                });
        }
        a11y::paint_focus_ring(&ctx, self.accent());
        let muted = self.muted();
        let accent = self.accent();
        tour::paint_offers(
            ui,
            &mut self.tour,
            &mut self.preferences.tour_progress,
            &self.tours,
            muted,
            accent,
        );
        self.dismiss_unused_measures();
        self.capture(&ctx);
        ctx.request_repaint_after(std::time::Duration::from_millis(200));
    }
}
impl eframe::App for App {
    /// eframe hook: each painted frame runs `show`.
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.show(ui);
    }
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        self.capture_inputs(raw_input);
    }
    /// Persist preferences, assistant chat and browser recovery when applicable.
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, "preferences", &self.preferences);
        self.assistant_save();
        if self.browser_recovery_forget {
            storage.remove_string("recovery");
            self.browser_recovery_forget = false;
        }
        if self.browser {
            let skip_rev = self.browser_recovery_skip_store_at_revision;
            let (outcome, clear_skip) = {
                let Ok(session) = self.session.lock() else {
                    return;
                };
                let mut store = true;
                let clear_skip = if let Some(skip_rev) = skip_rev {
                    if session.revision == skip_rev {
                        store = false;
                        false
                    } else {
                        true
                    }
                } else {
                    false
                };
                let outcome = if store {
                    Some(browser_recovery::store_recovery(storage, &session.project))
                } else {
                    None
                };
                (outcome, clear_skip)
            };
            if clear_skip {
                self.browser_recovery_skip_store_at_revision = None;
            }
            if let Some(outcome) = outcome {
                browser_recovery::note_recovery_store_outcome(self, outcome);
            }
        }
    }
}

impl Drop for App {
    fn drop(&mut self) {
        let Some(slot) = self.autosave.take() else {
            return;
        };
        let saved = self.saved_revision;
        match self.session.lock() {
            Ok(session) => slot.close(&session, saved),
            Err(_) => slot.discard(),
        }
    }
}

fn recovery_slots(
    dir: Option<&std::path::Path>,
) -> (
    Option<pcbcraft_engine::recovery::Autosaver>,
    Vec<pcbcraft_engine::recovery::Entry>,
) {
    let Some(dir) = dir else {
        return (None, Vec::new());
    };
    let offer = pcbcraft_engine::recovery::orphans(dir);
    match pcbcraft_engine::recovery::Autosaver::new(dir) {
        Ok(slot) => (Some(slot), offer),
        Err(_) => (None, offer),
    }
}

/// Byte cap for browser recovery JSON and other guarded IO in this crate.
pub(crate) fn pcbcraft_io_limit() -> usize {
    8 * 1024 * 1024
}

#[cfg(test)]
fn pcb_screen(app: &App, world: Point) -> egui::Pos2 {
    app.pcb.screen(world, app.canvas_rect)
}

#[cfg(test)]
mod tests {
    use super::e2e::support::*;
    use super::*;

    #[test]
    fn selected_board_objects_describe_themselves_in_the_properties_panel() -> Result<(), String> {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let made = |command: &str, params: Value| -> Result<u64, String> {
            shared
                .lock()
                .map_err(|_| "session lock unavailable")?
                .execute(command, params, None)
                .map_err(|e| e.to_string())?["result"]["id"]
                .as_u64()
                .ok_or_else(|| format!("{command} returned no id"))
        };
        let net = made("net.create", json!({"name":"PWR"}))?;
        let track = made(
            "track.add",
            json!({"net":net,"start":{"x":0.0,"y":0.0},"end":{"x":10.0,"y":0.0},"width":0.3}),
        )?;
        let via = made(
            "via.place",
            json!({"net":net,"position":{"x":5.0,"y":5.0},"diameter":0.7,"drill":0.3}),
        )?;
        let zone = made(
            "zone.place",
            json!({"net":net,"layer":"F.Cu","outline":[{"x":0.0,"y":0.0},{"x":10.0,"y":0.0},{"x":10.0,"y":10.0},{"x":0.0,"y":10.0},{"x":0.0,"y":0.0}]}),
        )?;
        let text = made(
            "text.place",
            json!({"text":"REV A","position":{"x":20.0,"y":20.0},"size":1.5,"layer":"F.Cu"}),
        )?;
        let label = made(
            "label.place",
            json!({"kind":"label","net":net,"position":{"x":1.0,"y":1.0}}),
        )?;
        let project = shared
            .lock()
            .map_err(|_| "session lock unavailable")?
            .project
            .clone();
        let find = |id: u64, name: &str| {
            object_detail_rows(&project, id)
                .into_iter()
                .find(|(row, _)| row == name)
                .map(|(_, value)| value)
        };
        assert_eq!(
            find(track, "Net").as_deref(),
            Some("PWR · follows the wiring"),
            "a track names its net and says where it comes from"
        );
        assert_eq!(
            find(track, "Width").as_deref(),
            Some("0.300 mm · chosen for this wire"),
            "a track states its width and says it was picked on purpose"
        );
        assert_eq!(
            find(via, "Drill").as_deref(),
            Some("0.30 mm"),
            "a via states its drill"
        );
        assert_eq!(
            find(zone, "Copper").as_deref(),
            Some("poured"),
            "a zone states its pour"
        );
        assert_eq!(
            find(zone, "Outline").as_deref(),
            Some("5 vertices"),
            "a zone counts its outline"
        );
        assert_eq!(
            find(text, "Text").as_deref(),
            Some("REV A"),
            "text shows its string"
        );
        assert_eq!(
            find(label, "Kind").as_deref(),
            Some("label"),
            "a schematic label states its kind"
        );
        assert!(
            object_detail_rows(&project, 999).is_empty(),
            "an unknown id stays quiet"
        );
        Ok(())
    }

    #[test]
    fn a_folder_added_from_anywhere_joins_the_list_and_removal_forgets_it_again()
    -> Result<(), String> {
        let (config, directory) = e2e::support::private_config("sources")?;
        let outcome = source_round_trip(&config);
        let _ = std::fs::remove_dir_all(&directory);
        outcome
    }
    /// Press `label` until `done` holds. The library browser drops a press
    /// that arrives while an earlier request is still in flight, so a press
    /// that lands then is repeated rather than lost.
    fn press_until(
        ctx: &egui::Context,
        app: &mut App,
        label: &str,
        mut done: impl FnMut(&App) -> bool,
    ) -> Result<bool, String> {
        for _ in 0..12 {
            authoring::tests::tap(ctx, app, label)?;
            if e2e::support::waits_until(ctx, app, |app| done(app)) {
                return Ok(true);
            }
        }
        Ok(false)
    }
    /// The visible loop a newcomer follows: choose a folder, watch its collections
    /// appear, select one, press Remove source, and watch both the list and the
    /// remembered config forget it.
    fn source_round_trip(config: &pcbcraft_engine::user_config::UserConfig) -> Result<(), String> {
        let file = config.file("library-sources.json")?;
        let shared = e2e::support::session_with(config);
        let mut app = App::create(shared, Preferences::default(), None, None);
        app.open_library_sources();
        app.refresh();
        let ctx = egui::Context::default();
        let ready = e2e::support::waits_until(&ctx, &mut app, |app| {
            app.library.sources.is_some() && app.library.pending.is_none()
        });
        assert!(ready, "the folder listing arrives on its own");
        let shelf = std::fs::canonicalize(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../library/tests/fixtures"),
        )
        .map_err(|e| format!("fixture shelf missing: {e}"))?
        .to_string_lossy()
        .into_owned();
        e2e::support::tap_id(&ctx, &mut app, "button:Choose folder")?;
        e2e::support::type_into(&ctx, &mut app, "textinput:Folder path", &shelf)?;
        e2e::support::tap_id(&ctx, &mut app, "button:Go")?;
        e2e::support::tap_id(&ctx, &mut app, "button:Add this folder")?;
        let added =
            e2e::support::waits_until(&ctx, &mut app, |app| app.library.notice.contains("Added"));
        assert!(
            added,
            "adding the folder reports back: {}",
            app.library.notice
        );
        let saved =
            std::fs::read_to_string(&file).map_err(|e| format!("config not written: {e}"))?;
        assert!(
            saved.contains(&shelf),
            "the folder is remembered in the config file"
        );
        let listed = e2e::support::waits_until(&ctx, &mut app, |app| {
            app.library_source_rows()
                .iter()
                .any(|row| row.folder.as_deref().is_some_and(|f| f.starts_with(&shelf)))
        });
        assert!(listed, "the added folder is a row of the Sources table");
        let removed = press_until(&ctx, &mut app, "Remove", |app| {
            app.library.notice.contains("Removed")
        })?;
        assert!(removed, "removal reports back: {}", app.library.notice);
        let saved = std::fs::read_to_string(file).map_err(|_| "config vanished")?;
        assert!(
            !saved.contains(&shelf),
            "the forgotten folder is out of the config file"
        );
        Ok(())
    }

    #[test]
    fn copy_plot_renders_the_current_view_for_the_clipboard() -> Result<(), String> {
        let session =
            pcbcraft_mcp::shared(pcbcraft_engine::Session::sample().map_err(|e| e.to_string())?);
        let mut app = App::create(session, Preferences::default(), None, None);
        app.refresh();
        let ctx = egui::Context::default();
        app.copy_plot_to_clipboard(&ctx);
        assert_eq!(
            app.message,
            t!("status.copy_plot_to_clipboard.plot_copied_to_the_clipboard")
        );
        app.tab = Tab::Schematic;
        app.copy_plot_to_clipboard(&ctx);
        assert_eq!(
            app.message,
            t!("status.copy_plot_to_clipboard.plot_copied_to_the_clipboard")
        );
        Ok(())
    }

    #[test]
    fn the_file_menu_is_where_you_open_save_and_start_a_design() -> Result<(), String> {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        // A first New opens the setup wizard over the window; this story is about the menus.
        let preferences = Preferences {
            setup_wizard_seen: true,
            ..Preferences::default()
        };
        let mut app = App::create(shared, preferences, None, None);
        app.refresh();
        let file = std::env::temp_dir()
            .join(format!(
                "pcbcraft-menu-save-{}.pcbcraft",
                std::process::id()
            ))
            .to_string_lossy()
            .into_owned();
        app.path = file.clone();
        let ctx = egui::Context::default();
        for _ in 0..4 {
            frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        }
        assert!(
            !paints_text(&ctx, &mut app, "Project file")?,
            "the old bottom file strip is gone; file jobs live in the File menu"
        );
        app.tool_call("sample_design", json!({}));
        authoring::tests::tap(&ctx, &mut app, "File")?;
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        assert!(
            !paints_text(&ctx, &mut app, "Load LED example")?,
            "the example lives on the start screen, not in the menu"
        );
        authoring::tests::tap(&ctx, &mut app, "Save")?;
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        assert!(
            app.message.starts_with("Saved to"),
            "saving answers: {}",
            app.message
        );
        assert!(
            std::fs::metadata(&file).is_ok_and(|m| m.len() > 0),
            "the design lands in the file the menu names"
        );
        authoring::tests::tap(&ctx, &mut app, "File")?;
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        authoring::tests::tap(&ctx, &mut app, "New")?;
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        assert!(
            app.project.components.is_empty(),
            "New empties the design: {} parts left",
            app.project.components.len()
        );
        authoring::tests::tap(&ctx, &mut app, "Edit")?;
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        authoring::tests::tap(&ctx, &mut app, "Undo")?;
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        assert!(
            app.message.starts_with("Undid"),
            "undo answers: {}",
            app.message
        );
        assert!(
            !app.project.components.is_empty(),
            "undo brings the design back"
        );
        let _ = std::fs::remove_file(&file);
        Ok(())
    }

    #[test]
    fn a_drawn_shape_from_a_file_becomes_the_board_edge_and_back_again() -> Result<(), String> {
        let file =
            std::env::temp_dir().join(format!("pcbcraft-board-edge-{}.svg", std::process::id()));
        std::fs::write(
            &file,
            r#"<svg width="30mm" height="20mm" stroke="none"><polygon points="1,1 29,1 29,19 15,19 1,12" stroke="edge"/><line x1="2mm" y1="2mm" x2="28mm" y2="2mm" stroke="artwork"/></svg>"#,
        )
        .map_err(|e| e.to_string())?;
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = App::create(shared, Preferences::default(), None, None);
        app.refresh();
        let ctx = egui::Context::default();
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        authoring::tests::open_page(&ctx, &mut app, "Settings")?;
        assert!(
            scrolled_to_at(&ctx, &mut app, "BOARD EDGE", 700.0)?,
            "the board's edge lives in its own plain-language section"
        );
        app.svg_path = file.to_string_lossy().into_owned();
        for _ in 0..2 {
            frame(
                &ctx,
                &mut app,
                vec![
                    egui::Event::PointerMoved(egui::pos2(1300.0, 500.0)),
                    egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Line,
                        delta: egui::vec2(0.0, -4.0),
                        phase: egui::TouchPhase::Move,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                egui::Modifiers::NONE,
            );
        }
        authoring::tests::tap(&ctx, &mut app, "Import as board edge")?;
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        let corners = app.project.board.outline.as_ref().map_or(0, |o| o.len());
        assert!(
            corners >= 3,
            "the drawn shape became the board edge: {corners} corners"
        );
        assert!(
            paints_text(&ctx, &mut app, "Back to a plain rectangle")?,
            "the shape explains itself and offers a way back"
        );
        authoring::tests::tap(&ctx, &mut app, "Back to a plain rectangle")?;
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        assert!(
            app.project.board.outline.as_ref().map_or(0, |o| o.len()) == 4,
            "the board is a plain rectangle again"
        );
        let _ = std::fs::remove_file(&file);
        Ok(())
    }

    #[test]
    fn switching_a_layer_off_hides_it_on_the_sheet_without_touching_the_design()
    -> Result<(), String> {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = App::create(shared, Preferences::default(), None, None);
        app.refresh();
        app.tool_call("sample_design", json!({}));
        let revision = {
            let session = app.session.lock().map_err(|_| "session unavailable")?;
            session.revision
        };
        let ctx = egui::Context::default();
        app.change_tab(Tab::Schematic);
        let shapes = |app: &mut App, ctx: &egui::Context| -> usize {
            frame(ctx, app, vec![], egui::Modifiers::NONE).shapes.len()
        };
        let before = shapes(&mut app, &ctx);
        assert!(before > 0, "the worked example draws something");
        // The Symbols row of the page carries the eye for the part symbols.
        assert!(
            paints_text(&ctx, &mut app, "Symbols")?,
            "the layers tree lists the symbols as a row"
        );
        e2e::support::tap_id(&ctx, &mut app, "button:Hide Symbols")?;
        let after = shapes(&mut app, &ctx);
        assert!(
            after < before,
            "the symbols vanish from the sheet: {before} shapes became {after}"
        );
        let now = {
            let session = app.session.lock().map_err(|_| "session unavailable")?;
            session.revision
        };
        assert_eq!(
            now, revision,
            "hiding a layer is only a view change; the design itself is untouched"
        );
        Ok(())
    }

    #[test]
    fn selection_grows_handles_and_the_old_button_bar_is_gone() -> Result<(), String> {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = App::create(shared, Preferences::default(), None, None);
        app.refresh();
        app.tool_call("sample_design", json!({}));
        let ctx = egui::Context::default();
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        assert!(
            !paints_text(&ctx, &mut app, "Select  Esc")?,
            "the wall of tool buttons is gone from the top"
        );
        assert!(
            !paints_text(&ctx, &mut app, "Sync to PCB >")?,
            "sync moved into the Edit menu"
        );
        let fit = app
            .icon_rects
            .get("canvas-fit")
            .copied()
            .ok_or("a floating Fit icon sits in the work area")?;
        assert!(
            fit.max.x <= 1440.0 - right_aside() && fit.min.x >= left_aside() && fit.min.y > 60.0,
            "the Fit icon stays inside the canvas between the asides: {fit:?}"
        );
        let first = app.project.components[0].id;
        let before = app.project.components[0].rotation;
        app.select(Some(first));
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        let handle = app
            .icon_rects
            .get("handle-rotate")
            .copied()
            .ok_or("a selected part grows a Rotate handle beside it")?;
        assert!(
            handle.max.x <= 1440.0 - right_aside() && handle.min.x >= left_aside(),
            "the handle stays inside the canvas: {handle:?}"
        );
        authoring::tests::tap_icon(&ctx, &mut app, "handle-rotate")?;
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        let after = app
            .project
            .component(first)
            .map(|c| c.rotation)
            .unwrap_or(before);
        assert!(
            (after - before).abs() > 1e-6,
            "the handle turns the part: {before} -> {after}"
        );
        Ok(())
    }

    #[test]
    fn the_nets_tab_adds_names_and_shines_a_spotlight() -> Result<(), String> {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = App::create(shared, Preferences::default(), None, None);
        app.refresh();
        app.tool_call("sample_design", json!({}));
        let before = app.project.nets.len();
        let ctx = egui::Context::default();
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        app.change_tab(Tab::Pcb);
        open_tree_row(&ctx, &mut app, "nets");
        assert!(
            scrolled_to(&ctx, &mut app, "New net")?,
            "the layers tree offers a way to add a connection"
        );
        authoring::tests::tap(&ctx, &mut app, "New net")?;
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        assert_eq!(
            app.project.nets.len(),
            before + 1,
            "one click adds one named connection"
        );
        let added = app.project.nets.len() - 1;
        let fresh = app.project.nets[added].name.clone();
        assert!(
            scrolled_to(&ctx, &mut app, &fresh)?,
            "the new connection appears in the tree: {fresh}"
        );
        authoring::tests::tap(&ctx, &mut app, &fresh)?;
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        assert_eq!(
            app.highlight_net,
            Some(app.project.nets[added].id),
            "clicking a net lights it up on the board"
        );
        let fresh_id = app.project.nets[added].id;
        app.net_draft = Some((fresh_id, "Flashlight".into()));
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        authoring::tests::tap(&ctx, &mut app, "Use name")?;
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        assert!(
            app.project
                .nets
                .iter()
                .any(|n| n.id == fresh_id && n.name == "Flashlight"),
            "the rename sticks: {}",
            app.message
        );
        Ok(())
    }

    #[test]
    fn the_make_files_section_writes_the_factory_folder() -> Result<(), String> {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = App::create(shared, Preferences::default(), None, None);
        app.refresh();
        app.tool_call("sample_design", json!({}));
        let directory = std::env::temp_dir().join(format!("pcbcraft-make-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        app.make_dir = directory.to_string_lossy().into_owned();
        let revision = app.revision;
        let ctx = egui::Context::default();
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        for _ in 0..10 {
            frame(
                &ctx,
                &mut app,
                vec![
                    egui::Event::PointerMoved(egui::pos2(1300.0, 500.0)),
                    egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Line,
                        delta: egui::vec2(0.0, -4.0),
                        phase: egui::TouchPhase::Move,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                egui::Modifiers::NONE,
            );
        }
        authoring::tests::open_page(&ctx, &mut app, "Settings")?;
        assert!(
            scrolled_to_at(&ctx, &mut app, "MAKE FILES", 700.0)?,
            "the settings page should offer the factory files"
        );
        authoring::tests::tap(&ctx, &mut app, "Copper & drill files")?;
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        let listed = |directory: &std::path::Path| -> Result<Vec<String>, String> {
            std::fs::read_dir(directory)
                .map_err(|e| format!("the folder should exist: {e}"))?
                .filter_map(|entry| entry.ok())
                .map(|entry| Ok(entry.file_name().to_string_lossy().into_owned()))
                .collect()
        };
        let names = listed(&directory)?;
        assert!(
            !names.is_empty(),
            "copper and drill files should land in the folder: {}",
            app.message
        );
        authoring::tests::tap(&ctx, &mut app, "Parts list (CSV)")?;
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        authoring::tests::tap(&ctx, &mut app, "Net list")?;
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        authoring::tests::tap(&ctx, &mut app, "Pick and place file")?;
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        authoring::tests::tap(&ctx, &mut app, "Design report")?;
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        let names = listed(&directory)?;
        assert!(
            names.iter().any(|n| n.ends_with(".csv"))
                && names.iter().any(|n| n.ends_with(".net"))
                && names.iter().any(|n| n == "placement.txt")
                && names.iter().any(|n| n.ends_with(".txt")),
            "every factory file should land in the folder: {names:?}"
        );
        assert_eq!(
            app.revision, revision,
            "writing files leaves the design itself untouched"
        );
        let _ = std::fs::remove_dir_all(&directory);
        Ok(())
    }

    #[test]
    fn the_start_screen_is_the_first_thing_a_newcomer_sees() -> Result<(), String> {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = App::create(shared, Preferences::default(), None, None);
        app.refresh();
        app.home_open = true;
        let ctx = egui::Context::default();
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        assert!(
            paints_text(&ctx, &mut app, "New design")?,
            "the start screen offers a blank page"
        );
        assert!(
            paints_text(&ctx, &mut app, "Worked example")?,
            "the start screen offers something to explore"
        );
        authoring::tests::tap(&ctx, &mut app, "Worked example")?;
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        assert!(
            !app.home_open,
            "picking the example leaves the start screen"
        );
        assert!(
            !app.project.components.is_empty(),
            "the example fills the design from one click"
        );
        Ok(())
    }

    #[test]
    fn the_start_screen_lists_designs_you_can_open_again() -> Result<(), String> {
        let (config, directory) = e2e::support::private_config("home-recents")?;
        let shared = e2e::support::session_with(&config);
        let mut app = App::create(shared, Preferences::default(), None, None);
        app.refresh();
        let file = directory
            .join("flashlight.pcbcraft")
            .to_string_lossy()
            .into_owned();
        app.path = file.clone();
        app.tool_call("sample_design", json!({}));
        app.tool_call("save", json!({"path": file}));
        app.home_open = true;
        let ctx = egui::Context::default();
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        assert!(
            paints_text(&ctx, &mut app, "flashlight.pcbcraft")?,
            "a design you saved is listed for one-click return"
        );
        let want = app.path.clone();
        // The start screen is taller than the window: scroll down to the list.
        for _ in 0..3 {
            frame(
                &ctx,
                &mut app,
                vec![
                    egui::Event::PointerMoved(egui::pos2(720.0, 500.0)),
                    egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: egui::vec2(0.0, -400.0),
                        phase: egui::TouchPhase::Move,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                egui::Modifiers::NONE,
            );
        }
        authoring::tests::tap(&ctx, &mut app, &want)?;
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        assert!(
            !app.home_open,
            "clicking a recent design opens it and leaves the start screen: {}",
            app.message
        );
        let _ = std::fs::remove_dir_all(&directory);
        Ok(())
    }

    #[test]
    fn the_library_split_pages_now_open_one_unified_page() -> Result<(), String> {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = App::create(shared, Preferences::default(), None, None);
        app.refresh();
        app.open_library_collections();
        app.library.editor.mode = 1; // an old split-view selection
        let ctx = egui::Context::default();
        let output = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        assert_eq!(
            app.library.editor.mode, 0,
            "the separate project page is gone; one library shows everything"
        );
        assert_eq!(output.viewport_output.len(), 1, "the unified page paints");
        Ok(())
    }

    #[test]
    fn the_library_browser_groups_collections_by_the_source_they_came_from() {
        let catalog = json!({"symbol_libraries":[
            {"name":"Device","path":"/installed/Device.kicad_sym","source":"Installed collections"},
            {"name":"DigiKeyParts","path":"/home/me/digikey/DigiKeyParts.kicad_sym","source":"Digi-Key shelf"},
            {"name":"R","path":"/installed/R.kicad_sym"}
        ]});
        let items = catalog["symbol_libraries"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        assert_eq!(
            library::entry_source(&items[2]),
            "Installed collections",
            "an entry without a source tag still answers with one"
        );
        assert_eq!(
            library::distinct_sources(&items),
            vec!["Digi-Key shelf", "Installed collections"],
            "every source is named once, in list order"
        );
    }

    #[test]
    fn the_libraries_tab_paints_the_unified_list_from_added_sources() -> Result<(), String> {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = App::create(shared, Preferences::default(), None, None);
        app.refresh();
        app.open_library_collections();
        app.library.catalog = Some(json!({"symbol_libraries":[
            {"name":"Device","path":"/installed/Device.kicad_sym","source":"Installed collections"},
            {"name":"DigiKeyParts","path":"/home/me/digikey/DigiKeyParts.kicad_sym","source":"Digi-Key shelf"}
        ],"footprint_libraries":[],"scan_truncated":false}));
        app.library.sources = Some(json!({"sources":[
            {"name":"Digi-Key shelf","path":"/home/me/digikey","kind":"added","symbol_libraries":1,"footprint_libraries":0},
            {"name":"Installed collections","path":"/usr/share/design-collections","kind":"built-in","symbol_libraries":1,"footprint_libraries":0}
        ]}));
        app.library.results = Some(json!({"total":2,"entries":[
            {"name":"Device","path":"/installed/Device.kicad_sym","kind":"symbol"},
            {"name":"DigiKeyParts","path":"/home/me/digikey/DigiKeyParts.kicad_sym","kind":"symbol"}
        ]}));
        let ctx = egui::Context::default();
        let output = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        assert_eq!(
            output.viewport_output.len(),
            1,
            "the unified library view paints"
        );
        Ok(())
    }

    #[test]
    fn library_filter_narrows_listed_entries_by_name_or_description() {
        let led = json!({"name":"LED","description":"light emitting diode"});
        let resistor = json!({"name":"R","description":"resistor"});
        assert!(
            library::entry_matches(&led, ""),
            "an empty filter shows everything"
        );
        assert!(
            library::entry_matches(&led, "lig"),
            "descriptions match too"
        );
        assert!(
            library::entry_matches(&resistor, "RESIST"),
            "the filter ignores case"
        );
        assert!(!library::entry_matches(&resistor, "led"));
        assert!(!library::entry_matches(&led, "9"));
    }
    #[test]
    fn an_engine_refusal_shows_in_the_language_that_names_it() {
        let english = std::sync::Arc::new(pcbcraft_text::Catalog::english());
        pcbcraft_text::activate(&english);
        assert_eq!(
            refusal_key("Nothing to undo!"),
            "error.nothing_to_undo",
            "the key is the refusal's words"
        );
        assert_eq!(
            refusal_text("Nothing to undo!"),
            "Nothing to undo!",
            "other spelling keeps the engine text"
        );
        assert_eq!(
            refusal_text("nothing to undo"),
            "nothing to undo",
            "a refusal English lists shows its own words in English"
        );
        let spanish = std::sync::Arc::new(
            pcbcraft_text::Catalog::english()
                .with_language("zz", "error.nothing_to_undo = Nada que deshacer"),
        );
        pcbcraft_text::activate(&spanish);
        assert_eq!(refusal_text("nothing to undo"), "Nada que deshacer");
        assert_eq!(
            refusal_text("Another refusal"),
            "Another refusal",
            "an unmapped refusal keeps the engine words"
        );
        pcbcraft_text::activate(&english);
    }

    #[test]
    fn control_tooltips_come_from_the_command_registry() -> Result<(), String> {
        let registry = pcbcraft_engine::commands();
        for id in [
            "component.add",
            "board.sync",
            "board.resize",
            "object.delete",
            "wire.connect",
            "pin.no_connect",
            "graphic.add",
        ] {
            let want = registry
                .iter()
                .find(|spec| spec.id == id)
                .map(|spec| spec.description)
                .unwrap_or_default();
            assert!(
                !want.is_empty() && command_tip(id) == want,
                "the tooltip for {id} must be the registry description"
            );
        }
        assert_eq!(
            command_tip("no.such_command"),
            "This control runs an engine command.",
            "an unmapped id still explains itself"
        );
        Ok(())
    }

    #[test]
    fn empty_states_name_the_command_that_fills_the_panel() {
        // Guidance must reference commands that actually exist, so a novice
        // who follows the hint always finds a real command to run.
        let registry: Vec<&str> = pcbcraft_engine::commands()
            .iter()
            .map(|spec| spec.id)
            .collect();
        for key in [EMPTY_SYMBOLS, EMPTY_NETS, EMPTY_BOARD] {
            let copy = pcbcraft_text::lookup(key, &[]);
            let copy = copy.as_str();
            for name in ["component.add", "netlist.import", "board.sync"] {
                if copy.contains(name) {
                    assert!(registry.contains(&name), "{name} must exist");
                }
            }
            assert!(
                copy.contains("component.add")
                    || copy.contains("netlist.import")
                    || copy.contains("board.sync"),
                "empty guidance must name a filling command: {copy}"
            );
        }
        assert!(pcbcraft_text::lookup(EMPTY_CHECKS, &[]).contains("automatically"));
    }

    #[test]
    fn no_control_asks_the_user_to_know_a_tool_brand() {
        let brand = ["Ki", "Cad"].concat();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut offenders = Vec::new();
        for file in ["lib.rs", "canvas.rs", "library.rs", "authoring.rs"] {
            let text = std::fs::read_to_string(dir.join(file)).unwrap_or_default();
            for line in text.lines() {
                let code = line.split("//").next().unwrap_or("");
                if !code.contains('"') || !code.contains(&brand) {
                    continue;
                }
                let allowed = code.contains("credits the")
                    || code.contains("-derived data")
                    || code.contains("LICENSE-")
                    || code.contains(".contains(&brand)")
                    || code.contains("code.contains");
                if !allowed {
                    offenders.push(format!("{file}: {}", code.trim()));
                }
            }
        }
        assert!(
            offenders.is_empty(),
            "buttons and labels must speak plainly, not name other tools: {offenders:?}"
        );
    }

    #[test]
    fn dragging_a_list_entry_onto_the_sheet_places_that_real_symbol() -> Result<(), String> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../library/tests/fixtures/device.kicad_sym")
            .to_string_lossy()
            .into_owned();
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = App::create(shared.clone(), Preferences::default(), None, None);
        app.refresh();
        assert!(
            !app.place_dropped_library(&json!({"kind": "footprint"}), Point::new(20.0, 15.0)),
            "a footprint entry cannot be dropped on the schematic"
        );
        assert!(app.place_dropped_library(
            &json!({"kind": "symbol", "path": path, "name": "R"}),
            Point::new(20.0, 15.0)
        ));
        let placed = shared
            .lock()
            .map_err(|_| "session unavailable")?
            .project
            .components
            .first()
            .cloned();
        let placed = placed.ok_or("the dropped entry never arrived")?;
        assert!(
            placed.library_symbol.is_some(),
            "the drop places the library's own definition, not a template"
        );
        assert!(
            (placed.position.x - 20.0).abs() < 2.0,
            "the part lands where the pointer let go"
        );
        assert!(
            matches!(app.tab, Tab::Schematic),
            "the sheet shows the drop"
        );
        Ok(())
    }

    #[test]
    fn designs_opened_on_this_computer_are_remembered_for_the_start_screen() -> Result<(), String> {
        let (config, directory) = e2e::support::private_config("ui-recents")?;
        pcbcraft_engine::recents::record_recent_path(&config, "/designs/flashlight.board.json");
        pcbcraft_engine::recents::record_recent_path(&config, "/designs/radio.board.json");
        let shared = e2e::support::session_with(&config);
        let mut app = App::create(shared, Preferences::default(), None, None);
        app.refresh();
        assert_eq!(
            app.recent_designs,
            vec![
                "/designs/radio.board.json",
                "/designs/flashlight.board.json"
            ],
            "the newest design leads the list"
        );
        let ctx = egui::Context::default();
        let output = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        assert_eq!(
            output.viewport_output.len(),
            1,
            "the app keeps the recent list ready for the Start screen"
        );
        let _ = std::fs::remove_dir_all(&directory);
        Ok(())
    }

    /// Keeps window file writes inside the session folder.
    ///
    /// # Rules
    /// - A test session has no folder. Tests must not write the real config, cache or data folders.
    /// - A child process runs the stories in `COVERED` with empty sentinel folders.
    /// - A source scan fails when a new file names those folders.
    ///
    /// # Do not
    /// - Add a story that writes on disk without listing its module in `COVERED`.
    #[test]
    fn the_ui_suite_leaves_the_real_configuration_folder_untouched() -> Result<(), String> {
        const INNER: &str = "PCBCRAFT_CONFIG_PROOF_INNER";
        /// Name filters of the stories the child runs.
        const COVERED: [&str; 8] = [
            "e2e::board3d",
            "e2e::files_home",
            "e2e::settings",
            "e2e::library::",
            "e2e::library_dock",
            "e2e::datasheet",
            "e2e::online",
            "e2e::tours_progress",
        ];
        if std::env::var_os(INNER).is_some() {
            return Ok(());
        }
        fn files_below(folder: &std::path::Path, found: &mut Vec<String>) {
            let Ok(entries) = std::fs::read_dir(folder) else {
                return;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    files_below(&path, found);
                } else {
                    found.push(path.display().to_string());
                }
            }
        }
        let root = std::env::temp_dir().join(format!("pcbcraft-sentinel-{}", std::process::id()));
        let sentinel = |name: &str| -> Result<std::path::PathBuf, String> {
            let folder = root.join(name);
            std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
            Ok(folder)
        };
        let (home, config, appdata, cache) = (
            sentinel("home")?,
            sentinel("config")?,
            sentinel("appdata")?,
            sentinel("cache")?,
        );
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let run = std::process::Command::new(exe)
            .args(["--test-threads=8"])
            .args(COVERED)
            .args([
                "--skip",
                "the_ui_suite_leaves_the_real_configuration_folder_untouched",
            ])
            .env(INNER, "1")
            .env("HOME", &home)
            .env("XDG_CONFIG_HOME", &config)
            .env("APPDATA", &appdata)
            .env("XDG_CACHE_HOME", &cache)
            .env("LOCALAPPDATA", &cache)
            .output()
            .map_err(|e| e.to_string())?;
        let mut found = Vec::new();
        for folder in [&home, &config, &appdata, &cache] {
            files_below(folder, &mut found);
        }
        let _ = std::fs::remove_dir_all(&root);
        let log = String::from_utf8_lossy(&run.stdout);
        let tail: Vec<&str> = log.lines().rev().take(40).collect();
        assert!(
            found.is_empty(),
            "the suite wrote into the real configuration folders: {found:?}"
        );
        let ran = log
            .lines()
            .find_map(|l| {
                l.strip_prefix("running ")?
                    .split(' ')
                    .next()?
                    .parse::<u32>()
                    .ok()
            })
            .unwrap_or(0);
        assert!(ran >= 20, "the sentinel run ran only {ran} stories");
        assert!(
            run.status.success(),
            "the suite failed in the sentinel run:\n{}",
            tail.into_iter().rev().collect::<Vec<_>>().join("\n")
        );
        Ok(())
    }

    /// The folders of the real user are named in two places only: the open-library
    /// source cache, which runs only for a session that carries a settings folder,
    /// and the library workspace's cache path. A new file that names them must be
    /// added here after checking that a test session cannot reach it.
    #[test]
    fn real_folders_are_named_only_where_a_session_has_a_folder() {
        let tokens = [
            ["default_cache", "_dir("].concat(),
            ["from_", "environment("].concat(),
            ["ImportCache::", "default("].concat(),
            ["ModelCache::", "default("].concat(),
        ];
        let allowed = ["sources.rs", "library_workspace/mod.rs"];
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut offenders = Vec::new();
        let mut stack = vec![root.clone()];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    if path.file_name().is_some_and(|n| n == "e2e") {
                        continue;
                    }
                    stack.push(path);
                    continue;
                }
                if path.extension().is_none_or(|e| e != "rs") {
                    continue;
                }
                let name = path
                    .strip_prefix(&root)
                    .map(|p| p.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_default();
                let text = std::fs::read_to_string(&path).unwrap_or_default();
                let code: String = text
                    .lines()
                    .filter(|l| !l.trim_start().starts_with("//"))
                    .collect::<Vec<_>>()
                    .join("\n");
                if tokens.iter().any(|t| code.contains(t.as_str()))
                    && !allowed.contains(&name.as_str())
                {
                    offenders.push(name);
                }
            }
        }
        assert!(
            offenders.is_empty(),
            "these files name the real user folders: {offenders:?}"
        );
    }

    #[test]
    fn every_control_hovers_a_plain_sentence_for_a_first_time_user() {
        let click = [".button", "("].concat();
        let pick = [".selectable_", "label("].concat();
        let choice = [".selectable_", "value("].concat();
        let tip = ["on_hover", "_text"].concat();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut offenders = Vec::new();
        for file in ["lib.rs", "canvas.rs", "library.rs", "authoring.rs"] {
            let text = std::fs::read_to_string(dir.join(file)).unwrap_or_default();
            let lines: Vec<&str> = text.lines().collect();
            for (n, line) in lines.iter().enumerate() {
                let code = line.split("//").next().unwrap_or("");
                if !(code.contains(&click) || code.contains(&pick) || code.contains(&choice)) {
                    continue;
                }
                let window: String = lines[n.min(n)..(n + 10).min(lines.len())]
                    .iter()
                    .map(|l| l.split("//").next().unwrap_or(""))
                    .collect();
                if !window.contains(&tip) {
                    offenders.push(format!("{file}:{}: {}", n + 1, code.trim()));
                }
            }
        }
        assert!(
            offenders.is_empty(),
            "every clickable control must explain itself on hover: {offenders:?}"
        );
    }

    #[test]
    fn every_editable_field_explains_its_bounds_and_effect() {
        // The help copy for the inspector's free-form fields must state the
        // same limits the engine enforces, so a novice never has to guess
        // why a value was refused.
        assert!(pcbcraft_text::lookup(FIELD_HELP_VALUE, &[]).contains("name or value"));
        assert!(pcbcraft_text::lookup(FIELD_HELP_POSITION, &[]).contains("origin"));
        assert!(pcbcraft_text::lookup(FIELD_HELP_BOARD, &[]).contains("larger than zero"));
        assert!(pcbcraft_text::lookup(FIELD_HELP_CUTOUT, &[]).contains("inside the board"));
    }

    #[test]
    fn shortcut_list_documents_every_binding_the_app_installs() {
        let rows = shortcut_rows();
        let keys: Vec<&str> = rows.iter().map(|(keys, _, _)| keys.as_str()).collect();
        for wanted in ["Ctrl+Z", "Ctrl+K", "?", "W", "X", "Delete", "Esc"] {
            assert!(
                keys.contains(&wanted),
                "the shortcut list must mention {wanted}"
            );
        }
        let mut seen: Vec<&str> = keys.clone();
        seen.sort_unstable();
        let unique = {
            let mut v = seen.clone();
            v.dedup();
            v
        };
        assert_eq!(seen.len(), unique.len(), "no key is listed twice");
        for (keys, action, context) in &rows {
            assert!(!keys.is_empty() && !action.is_empty());
            assert!(
                [
                    "anywhere",
                    "schematic tab",
                    "pcb tab",
                    "canvas",
                    "command palette",
                ]
                .contains(&context.as_str()),
                "{keys} claims an unknown context {context}"
            );
        }
    }

    #[test]
    fn tool_hints_name_the_next_action_for_every_tool() {
        let cases = [
            (Tool::Place("resistor".into()), "symbol"),
            (Tool::Wire(None), "first pin"),
            (
                Tool::Wire(Some(PinRef {
                    component: 1,
                    pin: "1".into(),
                    unit: None,
                })),
                "second pin",
            ),
            (Tool::Route(None), "first pad"),
            (
                Tool::Route(Some(route_drag::RouteEnd::Pad(1, "1".into()))),
                "second pad",
            ),
            (Tool::Move, "drop"),
            (Tool::Cutout, "shape"),
            (Tool::Hole, "mounting hole"),
            (Tool::Keepout, "keepout"),
            (Tool::NoConnect, "unused"),
            (Tool::Fiducial, "assembly"),
        ];
        for (tool, verb) in cases {
            let hint = tool_hint(&tool);
            assert!(
                hint.contains(verb) && hint.contains("LMB") && hint.contains("Esc"),
                "{verb} must be spelled out for the active tool: {hint}"
            );
        }
    }

    #[test]
    fn the_nets_tab_reports_the_copper_each_net_carries() -> Result<(), String> {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = App::create(shared, Preferences::default(), None, None);
        app.refresh();
        app.tool_call("sample_design", json!({}));
        app.run(
            "track.route",
            json!({"from":{"footprint":10,"pad":"1"},"to":{"footprint":11,"pad":"1"},"layer":"F.Cu"}),
        );
        let ctx = egui::Context::default();
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        app.change_tab(Tab::Pcb);
        open_tree_row(&ctx, &mut app, "nets");
        assert!(
            scrolled_to(&ctx, &mut app, "of 3 nets routed")?,
            "the dock totals the routing at a glance: {}",
            app.message
        );
        assert!(
            scrolled_to(&ctx, &mut app, "not routed yet")?,
            "a connection without copper says so plainly: {}",
            app.message
        );
        assert!(
            paints_text(&ctx, &mut app, "mm")?,
            "routed lengths are spelled out in millimetres: {}",
            app.message
        );
        Ok(())
    }

    #[test]
    fn clicking_a_pad_starts_a_track_without_any_button() -> Result<(), String> {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = App::create(shared, Preferences::default(), None, None);
        app.refresh();
        app.tool_call("sample_design", json!({}));
        app.tab = Tab::Pcb;
        let from = app
            .project
            .footprint(10)
            .and_then(|f| f.pad_position("1"))
            .ok_or("the sample should have a footprint 10 with a pad 1")?;
        let to = app
            .project
            .footprint(11)
            .and_then(|f| f.pad_position("1"))
            .ok_or("the sample should have a footprint 11 with a pad 1")?;
        let before = app.project.board.tracks.len();
        app.canvas_click(from, 1.0);
        assert!(
            matches!(&app.tool,
                Tool::Route(Some(route_drag::RouteEnd::Pad(id, pad))) if *id == 10 && pad == "1"),
            "clicking a pad starts a track: {:?}",
            app.tool
        );
        app.canvas_click(to, 1.0);
        assert!(
            app.project.board.tracks.len() > before,
            "the two pads are joined by a track: {} -> {} · {}",
            before,
            app.project.board.tracks.len(),
            app.message
        );
        assert!(
            matches!(app.tool, Tool::Select),
            "finishing a track hands the mouse straight back: {:?}",
            app.tool
        );
        Ok(())
    }

    #[test]
    fn a_refused_route_says_why_on_the_drawing() -> Result<(), String> {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = App::create(shared, Preferences::default(), None, None);
        app.refresh();
        app.tool_call("sample_design", json!({}));
        app.tab = Tab::Pcb;
        assert!(app.canvas_refusal.is_none(), "nothing refused yet");

        // A surface-mount pad holds copper on one face. Routing from it on a
        // layer it does not reach is refused, and the canvas is left with no
        // copper to show for the gesture, so the reason has to be on screen.
        app.run(
            "track.route",
            json!({"from":{"footprint":10,"pad":"1"},
                   "to":{"x":-500.0,"y":-500.0},
                   "layer":"F.Cu","mode":"octilinear"}),
        );
        let said = app
            .canvas_refusal
            .clone()
            .ok_or("a refused route should leave its reason for the canvas")?;
        assert!(!said.is_empty(), "the reason should not be blank");
        assert_eq!(said, app.message, "the canvas and the status bar agree");

        // It stands until something works, then clears.
        app.run("board.resize", json!({"width":80.0,"height":60.0}));
        assert!(
            app.canvas_refusal.is_none(),
            "a command that works clears the refusal: {:?}",
            app.canvas_refusal
        );
        Ok(())
    }

    #[test]
    fn an_escape_via_beside_its_pad_wins_the_click() -> Result<(), String> {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = App::create(shared, Preferences::default(), None, None);
        app.refresh();
        app.tool_call("sample_design", json!({}));
        app.tab = Tab::Pcb;
        // This is the shape a real board grows: a surface-mount pad with its
        // escape via a fraction of a millimetre away. pick_pad carries more
        // slop than pick_via, so a pad-first rule never lets the via be aimed
        // at, which is the whole point of routing from one.
        let pad = app
            .project
            .footprint(10)
            .and_then(|f| f.pad_position("1"))
            .ok_or("the sample should have a footprint 10 with a pad 1")?;
        let beside = Point::new(pad.x + 0.6, pad.y);
        app.tool_call(
            "via.place",
            json!({"net":4,"position":{"x":beside.x,"y":beside.y},
                   "diameter":0.45,"drill":0.25}),
        );
        if !app.project.board.vias.iter().any(|v| v.position == beside) {
            return Err(format!("the escape via should be placed: {}", app.message));
        }
        // Press on the via itself. The pad is only 0.6mm away and would be
        // picked by the old rule.
        assert!(
            matches!(app.pick_route_end(beside, 8.0),
                Some(route_drag::RouteEnd::Via(at, _)) if at == beside),
            "the nearer via wins: {:?}",
            app.pick_route_end(beside, 8.0)
        );
        // Press on the pad and the pad still wins, so nothing regressed.
        assert!(
            matches!(app.pick_route_end(pad, 8.0),
                Some(route_drag::RouteEnd::Pad(id, ref n)) if id == 10 && n == "1"),
            "the nearer pad still wins: {:?}",
            app.pick_route_end(pad, 8.0)
        );
        Ok(())
    }

    #[test]
    fn clicking_a_via_starts_a_track_from_it() -> Result<(), String> {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = App::create(shared, Preferences::default(), None, None);
        app.refresh();
        app.tool_call("sample_design", json!({}));
        app.tab = Tab::Pcb;
        // The sample board has no vias. Two on one net stand in for the escape
        // vias a real board grows, which is where this came up: the pad is on
        // one side and the run has to leave from the via beside it.
        for x in [20.0, 26.0] {
            app.tool_call(
                "via.place",
                json!({"net":4,"position":{"x":x,"y":30.0},"diameter":0.8,"drill":0.4}),
            );
        }
        if app.project.board.vias.len() != 2 {
            return Err(format!("both vias should be placed: {}", app.message));
        }
        let from = app.project.board.vias[0].position;
        let to = app.project.board.vias[1].position;
        let before = app.project.board.tracks.len();
        app.canvas_click(from, 1.0);
        assert!(
            matches!(&app.tool, Tool::Route(Some(route_drag::RouteEnd::Via(at, net)))
                if *net == 4 && *at == from),
            "clicking a via starts a track from it: {:?}",
            app.tool
        );
        app.canvas_click(to, 1.0);
        assert!(
            app.project.board.tracks.len() > before,
            "the two vias are joined by a track: {} -> {} · {}",
            before,
            app.project.board.tracks.len(),
            app.message
        );
        Ok(())
    }

    #[test]
    fn clicking_a_pin_starts_a_wire_without_any_button() -> Result<(), String> {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = App::create(shared, Preferences::default(), None, None);
        app.refresh();
        app.tab = Tab::Schematic;
        app.tool_call(
            "component.add",
            json!({"kind":"resistor","position":{"x":0.0,"y":0.0}}),
        );
        app.tool_call(
            "component.add",
            json!({"kind":"resistor","position":{"x":20.0,"y":0.0}}),
        );
        let first = app.project.components[0].clone();
        let second = app.project.components[1].clone();
        let from = first
            .pin_position("1")
            .ok_or("a resistor should have a pin 1")?;
        let to = second
            .pin_position("1")
            .ok_or("a resistor should have a pin 1")?;
        app.canvas_click(from, 1.0);
        assert!(
            matches!(&app.tool, Tool::Wire(Some(pin)) if pin.component == first.id && pin.pin == "1"),
            "clicking a pin starts a wire: {:?}",
            app.tool
        );
        app.canvas_click(to, 1.0);
        assert_eq!(
            app.project.wires.len(),
            1,
            "the two pins are wired together: {}",
            app.message
        );
        assert!(
            matches!(app.tool, Tool::Select),
            "finishing a wire hands the mouse straight back: {:?}",
            app.tool
        );
        Ok(())
    }

    #[test]
    fn an_idle_board_shows_no_mouse_legend() -> Result<(), String> {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = App::create(shared, Preferences::default(), None, None);
        app.refresh();
        app.tool_call("sample_design", json!({}));
        let ctx = egui::Context::default();
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        assert!(
            !paints_text(&ctx, &mut app, "LMB:")?,
            "the mouse legend only appears while a tool waits for a click"
        );
        Ok(())
    }

    #[test]
    fn palette_highlight_walks_the_list_as_a_ring() {
        assert_eq!(step_index(0, 5, 1), 1);
        assert_eq!(
            step_index(4, 5, 1),
            0,
            "walking past the last row wraps to the first"
        );
        assert_eq!(
            step_index(0, 5, -1),
            4,
            "walking above the first row wraps to the last"
        );
        assert_eq!(step_index(9, 3, 0), 2, "a stale index is pulled back");
        assert_eq!(step_index(0, 0, 1), 0, "an empty list stays put");
    }

    #[test]
    fn palette_filtering_matches_subsequences_of_names_and_descriptions() {
        assert!(fuzzy_match("sync", "board.sync"));
        assert!(fuzzy_match("bre", "board.resize"));
        assert!(fuzzy_match("PAD", "board.pad_stack"));
        assert!(
            !fuzzy_match("xyz", "board.sync"),
            "characters that are not there never match"
        );
        assert!(
            !fuzzy_match("copperplating", "component.value"),
            "order matters in a subsequence"
        );
    }

    #[test]
    fn palette_help_explains_every_required_parameter() -> Result<(), String> {
        let spec = pcbcraft_engine::commands()
            .into_iter()
            .find(|spec| spec.id == "padstack.define")
            .ok_or_else(|| "padstack.define must be a command".to_string())?;
        let help = param_help(&spec);
        assert_eq!(
            help.len(),
            spec.input_schema
                .get("required")
                .and_then(Value::as_array)
                .map_or(0, |list| list.len()),
            "one help line per required parameter"
        );
        let joined = help.join("\n");
        assert!(joined.contains("name (text)"), "name is text: {joined}");
        assert!(
            joined.contains("circle or rect or oval or roundrect"),
            "the shape options are listed: {joined}"
        );
        assert!(
            joined.contains("number 0.05 to 100"),
            "the copper bounds are stated before the first refusal: {joined}"
        );
        for spec in pcbcraft_engine::commands() {
            assert_eq!(
                param_help(&spec).len(),
                spec.input_schema
                    .get("required")
                    .and_then(Value::as_array)
                    .map_or(0, |list| list.len()),
                "{} must explain exactly its required parameters",
                spec.id
            );
        }
        Ok(())
    }

    #[test]
    fn palette_templates_hold_exactly_the_required_parameters() -> Result<(), String> {
        let mut checked = 0usize;
        for spec in pcbcraft_engine::commands() {
            let template: Value =
                serde_json::from_str(&params_template(&spec)).map_err(|e| e.to_string())?;
            let object = template
                .as_object()
                .ok_or_else(|| format!("{} template is not an object", spec.id))?;
            let required = spec
                .input_schema
                .get("required")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            assert_eq!(
                object.len(),
                required.len(),
                "{} template must hold exactly the required parameters",
                spec.id
            );
            for key in required.iter().filter_map(Value::as_str) {
                assert!(
                    object.contains_key(key),
                    "{} template misses the required parameter {key}",
                    spec.id
                );
            }
            checked += 1;
        }
        assert!(checked >= 150, "the sweep covered the whole registry");
        Ok(())
    }

    #[test]
    fn a_beginners_first_session_places_two_parts_and_walks_every_tab() -> Result<(), String> {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = App::create(shared.clone(), Preferences::default(), None, None);
        app.refresh();
        let ctx = egui::Context::default();
        let key = |key, modifiers| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        assert!(
            matches!(app.tab, Tab::Schematic),
            "the app opens on the schematic"
        );
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);

        // Step 1: press A, pick the first part from the palette, click the sheet.
        frame(
            &ctx,
            &mut app,
            vec![key(egui::Key::A, egui::Modifiers::NONE)],
            egui::Modifiers::NONE,
        );
        assert!(app.palette, "A opens the symbol palette");
        app.palette = false;
        app.tool = Tool::Place(TEMPLATES[0].kind.into());
        for pressed in [true, false] {
            frame(
                &ctx,
                &mut app,
                vec![
                    egui::Event::PointerMoved(egui::Pos2::new(680.0, 360.0)),
                    egui::Event::PointerButton {
                        pos: egui::Pos2::new(680.0, 360.0),
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                egui::Modifiers::NONE,
            );
        }
        assert_eq!(
            shared
                .lock()
                .map_err(|_| "session unavailable")?
                .project
                .components
                .len(),
            1,
            "the first part lands on the sheet"
        );

        // Step 2: open the command console with Ctrl+K and add a second part.
        let ctrl = egui::Modifiers {
            ctrl: true,
            command: true,
            ..Default::default()
        };
        frame(&ctx, &mut app, vec![key(egui::Key::K, ctrl)], ctrl);
        assert!(app.command_open, "Ctrl+K opens the command console");
        app.command_query = "component.add".into();
        app.params = json!({"kind":"resistor","position":{"x":40.0,"y":30.0}}).to_string();
        app.execute_palette_params();
        assert_eq!(
            shared
                .lock()
                .map_err(|_| "session unavailable")?
                .project
                .components
                .len(),
            2,
            "the console adds the second part"
        );
        assert!(
            app.message.contains("committed"),
            "the console tells the user what happened"
        );

        // Step 3: every tab paints, and each one shows something useful.
        for tab in [Tab::Pcb, Tab::Library, Tab::Schematic] {
            app.change_tab(tab);
            let output = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
            assert_eq!(
                output.viewport_output.len(),
                1,
                "the tab a beginner just clicked must paint, not throw"
            );
        }
        app.open_sheet(bottom_sheet::SheetTab::Findings);
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        assert!(
            app.checks.get("erc").is_some() && app.checks.get("drc").is_some(),
            "the Findings sheet has real results to show"
        );
        Ok(())
    }

    #[test]
    fn a_command_with_a_multi_line_parameter_box_still_runs() -> Result<(), String> {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = App::create(shared.clone(), Preferences::default(), None, None);
        app.refresh();
        app.command = "board.set_outline".into();
        app.params = "{\n  \"points\": [\n    { \"x\": 0.0, \"y\": 0.0 },\n    { \"x\": 80.0, \"y\": 0.0 },\n    { \"x\": 80.0, \"y\": 50.0 },\n    { \"x\": 0.0, \"y\": 50.0 }\n  ]\n}".into();
        app.execute_palette_params();
        assert!(
            app.message.contains("committed"),
            "a boxed outline typed over several lines runs just the same"
        );
        let width = shared
            .lock()
            .map_err(|_| "session unavailable")?
            .project
            .board
            .width;
        assert!(width > 70.0, "the outline from the box sized the board");
        Ok(())
    }

    #[test]
    fn tab_click_preserves_component_identity_and_rotation_undo_works() -> Result<(), String> {
        let session =
            pcbcraft_mcp::shared(pcbcraft_engine::Session::sample().map_err(|e| e.to_string())?);
        let mut app = App::create(session, Preferences::default(), None, None);
        app.refresh();
        app.select(Some(2));
        let ctx = egui::Context::default();
        let output = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        assert_eq!(
            output.viewport_output.len(),
            1,
            "editor must have only its root window"
        );
        authoring::tests::tap(&ctx, &mut app, "Layout")?;
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        assert!(matches!(app.tab, Tab::Pcb));
        assert_eq!(app.selected, Some(11));
        let key = |key, modifiers| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        frame(
            &ctx,
            &mut app,
            vec![key(egui::Key::R, egui::Modifiers::NONE)],
            egui::Modifiers::NONE,
        );
        assert_eq!(app.project.footprint(11).map(|f| f.rotation), Some(90.0));
        let ctrl = egui::Modifiers {
            ctrl: true,
            command: true,
            ..Default::default()
        };
        frame(&ctx, &mut app, vec![key(egui::Key::Z, ctrl)], ctrl);
        assert_eq!(app.project.footprint(11).map(|f| f.rotation), Some(0.0));
        Ok(())
    }
    #[test]
    fn library_placement_uses_shared_engine_and_single_viewport() -> Result<(), String> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../library/tests/fixtures/device.kicad_sym")
            .to_string_lossy()
            .into_owned();
        let def = pcbcraft_engine::library::symbol(std::path::Path::new(&path), "R")?;
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = App::create(shared.clone(), Preferences::default(), None, None);
        app.refresh();
        app.tool = Tool::LibraryPlace(path, "R".into(), Box::new(def));
        let ctx = egui::Context::default();
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        let pos = egui::Pos2::new(680.0, 360.0);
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
                egui::Modifiers::NONE,
            );
        }
        let project = shared
            .lock()
            .map_err(|_| "session unavailable")?
            .project
            .clone();
        assert_eq!(project.components.len(), 1);
        assert!(
            project
                .components
                .first()
                .is_some_and(|c| c.library_symbol.is_some())
        );
        app.change_tab(Tab::Schematic);
        assert_eq!(app.selected, project.components.first().map(|c| c.id));
        let output = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        assert_eq!(output.viewport_output.len(), 1);
        Ok(())
    }
    #[test]
    fn selecting_units_and_new_placement_preserves_correct_target() -> Result<(), String> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../library/tests/fixtures/lm358.kicad_sym")
            .to_string_lossy()
            .into_owned();
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = App::create(shared, Preferences::default(), None, None);
        app.refresh();
        app.run(
            "component.place_library",
            json!({"path":path,"symbol":"LM358","position":{"x":20,"y":15}}),
        );
        let pos = app
            .project
            .component(1)
            .and_then(|c| c.unit_placement(2))
            .ok_or("missing unit")?
            .0;
        app.select_at(pos, 11.0);
        assert_eq!(app.selected, Some(1));
        assert_eq!(app.selected_unit, 2);
        app.rotate();
        assert_eq!(
            app.project
                .component(1)
                .and_then(|c| c.unit_placement(2))
                .map(|p| p.1),
            Some(90.0)
        );
        assert_eq!(app.project.component(1).map(|c| c.rotation), Some(0.0));
        app.run(
            "component.add",
            json!({"kind":"resistor","position":{"x":60,"y":40}}),
        );
        assert_eq!(app.selected_unit, 1);
        app.rotate();
        assert_eq!(app.project.component(2).map(|c| c.rotation), Some(90.0));
        Ok(())
    }
    #[test]
    fn agent_changes_refresh_the_displayed_document() -> Result<(), String> {
        let shared =
            pcbcraft_mcp::shared(pcbcraft_engine::Session::sample().map_err(|e| e.to_string())?);
        let mut app = App::create(shared.clone(), Preferences::default(), None, None);
        app.refresh();
        let result =
            pcbcraft_mcp::call_tool(&shared, "component.value", &json!({"id":2,"value":"470 Ω"}));
        assert_eq!(result.get("isError"), Some(&json!(false)));
        app.refresh();
        assert_eq!(
            app.project.component(2).map(|c| c.value.as_str()),
            Some("470 Ω")
        );
        Ok(())
    }

    fn large_board() -> Result<Project, String> {
        let mut project = Project::default();
        project.board.width = 240.0;
        project.board.height = 180.0;
        for net in 1..=8 {
            project.nets.push(pcbcraft_doc::Net {
                id: net,
                name: format!("net {net}"),
                ..Default::default()
            });
        }
        let (columns, rows, spacing, packages) = (8u64, 8u64, 1.2, 160u64);
        for package in 0..packages {
            let id = 10 + package;
            let origin = Point::new(
                8.0 + (package % 16) as f64 * 14.0,
                8.0 + (package / 16) as f64 * 17.0,
            );
            let mut pins = Vec::new();
            let mut pads = Vec::new();
            for pad in 0..columns * rows {
                let number = (pad + 1).to_string();
                let net = 1 + (pad % 8);
                let offset = Point::new(
                    (pad % columns) as f64 * spacing,
                    (pad / columns) as f64 * spacing,
                );
                pins.push(pcbcraft_doc::Pin {
                    number: number.clone(),
                    name: number.clone(),
                    offset,
                    net: Some(net),
                    electrical_type: "passive".into(),
                    direction: None,
                    unit: 1,
                    appearances: Default::default(),
                });
                pads.push(pcbcraft_doc::Pad {
                    number,
                    offset,
                    diameter: 0.8,
                    net: Some(net),
                    castellated: None,
                    geometry: None,
                });
            }
            project.components.push(pcbcraft_doc::Component {
                id,
                reference: format!("J{id}"),
                value: "header".into(),
                kind: "connector".into(),
                position: origin,
                rotation: 0.0,
                pins,
                units: Vec::new(),
                library_symbol: None,
                library_footprint: None,
                fields: Vec::new(),
                sourcing: Default::default(),
                sheet: 0,
                compliance: Default::default(),
                include_in_bom: true,
                include_in_placement: true,
                instance: Default::default(),
                part: None,
                prototype: Default::default(),
            });
            project.board.footprints.push(pcbcraft_doc::Footprint {
                id: 2000 + package,
                component: id,
                position: origin,
                rotation: 0.0,
                locked: None,
                side: None,
                pads,
                preserved: Default::default(),
            });
        }
        for track in 0..400u64 {
            let start = Point::new(
                8.0 + (track % 16) as f64 * 14.0,
                16.0 + (track / 16) as f64 * 17.0,
            );
            project.board.tracks.push(pcbcraft_doc::Track {
                id: 5000 + track,
                net: 1 + (track % 8),
                start,
                end: Point::new(start.x + 6.0, start.y),
                width: 0.25,
                layer: pcbcraft_doc::Layer::Front,
                arc: None,
                preserved: Default::default(),
            });
        }
        project.validate()?;
        Ok(project)
    }

    #[test]
    #[ignore = "timed bench: run with cargo xtask bench, #883"]
    fn large_board_ten_thousand_pads_stays_within_its_budget() -> Result<(), String> {
        use std::time::Duration;
        let project = large_board()?;
        let pads: usize = project.board.footprints.iter().map(|f| f.pads.len()).sum();
        assert_eq!(pads, 10_240, "the bench board holds ten thousand pads");
        let (pairs, items) = pcbcraft_rules::copper_pair_candidates(&project);
        assert!(
            pairs <= items * 40,
            "the broad phase should hand the exact test at most 40 pairs per item, not {pairs} for {items} items"
        );
        let started = pcbcraft_clock::instant_now();
        let findings = pcbcraft_rules::drc(&project);
        let checks = started.elapsed();
        assert!(
            !findings.is_empty(),
            "the bench board is dense enough to report findings"
        );
        let started = pcbcraft_clock::instant_now();
        let airwires = pcbcraft_rules::airwires(&project);
        let wires = started.elapsed();
        assert!(
            airwires.len() <= items,
            "one airwire per extra island at most"
        );
        eprintln!(
            "bench: {items} copper items, {pairs} candidate pairs, checks {checks:?}, airwires {wires:?} ({} wires)",
            airwires.len()
        );
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        shared
            .lock()
            .map_err(|_| "the design is busy".to_string())?
            .replace(project)
            .map_err(|e| e.to_string())?;
        let mut app =
            App::create_with_recovery(shared, Preferences::default(), None, Some("pcb"), None);
        app.refresh();
        let ctx = egui::Context::default();
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        let started = pcbcraft_clock::instant_now();
        for step in 0..5 {
            frame(
                &ctx,
                &mut app,
                vec![
                    egui::Event::PointerMoved(egui::pos2(600.0 + step as f32, 500.0)),
                    egui::Event::PointerButton {
                        pos: egui::pos2(600.0, 500.0),
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                egui::Modifiers::NONE,
            );
        }
        let painted = started.elapsed();
        assert!(
            checks < Duration::from_secs(20),
            "the copper checks on ten thousand pads took {checks:?}"
        );
        assert!(
            painted < Duration::from_secs(20),
            "five selection frames on ten thousand pads took {painted:?}"
        );
        eprintln!("bench: five frames {painted:?}");
        Ok(())
    }
    #[test]
    fn camera_quarter_turn_runs_counter_clockwise_on_the_board_view() {
        let cam = Camera {
            center: Point::new(0.0, 0.0),
            zoom: 1.0,
            mirror: false,
            turns: 1,
            up: true,
        };
        let rect = Rect::from_min_max(egui::Pos2::new(0.0, 0.0), egui::Pos2::new(200.0, 200.0));
        let s = cam.screen(Point::new(10.0, 0.0), rect);
        assert!(
            (s.x - 100.0).abs() < 0.001 && (s.y - 90.0).abs() < 0.001,
            "turns 1 up true: (10,0) should map to (100,90), got ({}, {})",
            s.x,
            s.y
        );
        let cam0 = Camera { turns: 0, ..cam };
        let s0 = cam0.screen(Point::new(10.0, 0.0), rect);
        assert!(
            (s0.x - 110.0).abs() < 0.001 && (s0.y - 100.0).abs() < 0.001,
            "turns 0: (10,0) should map to (110,100), got ({}, {})",
            s0.x,
            s0.y
        );
        let s1 = cam0.screen(Point::new(0.0, 10.0), rect);
        assert!(
            (s1.x - 100.0).abs() < 0.001 && (s1.y - 90.0).abs() < 0.001,
            "turns 0: (0,10) should map to (100,90), got ({}, {})",
            s1.x,
            s1.y
        );
    }

    #[test]
    fn keyboard_cursor_steps_by_the_grid() {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = App::create(shared, Preferences::default(), None, None);
        app.key_cursor = Some(Point::new(0.0, 0.0));
        app.keyboard_cursor_move(1, 0);
        assert_eq!(app.key_cursor, Some(Point::new(0.5, 0.0)));
        app.keyboard_cursor_move(0, 2);
        assert_eq!(app.key_cursor, Some(Point::new(0.5, 1.0)));
    }

    #[test]
    fn escape_cancels_a_half_route() -> Result<(), String> {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = App::create(shared, Preferences::default(), None, None);
        app.refresh();
        app.tool_call("sample_design", json!({}));
        app.tab = Tab::Pcb;
        let from = app
            .project
            .footprint(10)
            .and_then(|f| f.pad_position("1"))
            .ok_or("missing pad")?;
        let to = app
            .project
            .footprint(11)
            .and_then(|f| f.pad_position("1"))
            .ok_or("missing second pad")?;
        let before = app.project.board.tracks.len();
        app.key_cursor = Some(from);
        let ctx = egui::Context::default();
        frame(
            &ctx,
            &mut app,
            vec![egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            egui::Modifiers::NONE,
        );
        assert!(
            matches!(app.tool, Tool::Route(Some(_))),
            "Enter on the first pad should start a route"
        );
        app.key_cursor = Some(to);
        frame(
            &ctx,
            &mut app,
            vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            egui::Modifiers::NONE,
        );
        assert!(matches!(app.tool, Tool::Select));
        assert!(
            !app.route_drag.active(),
            "Escape should clear the half-made route drag state"
        );
        assert_eq!(app.project.board.tracks.len(), before);
        frame(
            &ctx,
            &mut app,
            vec![egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            egui::Modifiers::NONE,
        );
        assert_eq!(
            app.project.board.tracks.len(),
            before,
            "Enter after Escape must not finish the cancelled route"
        );
        Ok(())
    }

    #[test]
    fn keys_do_nothing_while_the_command_palette_is_open() -> Result<(), String> {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = App::create(shared, Preferences::default(), None, None);
        app.refresh();
        app.tab = Tab::Pcb;
        app.command_open = true;
        app.command_focus = true;
        let ctx = egui::Context::default();
        frame(
            &ctx,
            &mut app,
            vec![egui::Event::Key {
                key: egui::Key::K,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            egui::Modifiers::NONE,
        );
        assert!(
            app.key_cursor.is_none(),
            "K must not arm the keyboard cursor while the command palette is open"
        );
        Ok(())
    }

    #[test]
    fn arrow_keys_do_not_nudge_while_the_layers_tree_has_focus() -> Result<(), String> {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = App::create(shared, Preferences::default(), None, None);
        app.refresh();
        app.tool_call("sample_design", json!({}));
        app.change_tab(Tab::Pcb);
        app.select(Some(10));
        let before = app
            .project
            .footprint(10)
            .map(|f| f.position)
            .ok_or("footprint 10 should exist")?;
        app.region().left_tab = "layers".to_owned();
        let ctx = egui::Context::default();
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        let row_key = "side:top";
        let row_id = egui::Id::new(("layers-tree-row", row_key));
        for _ in 0..12 {
            app.tree.focus_row(row_key);
            frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
            if app.tree.keyboard_focused() || ctx.memory(|m| m.has_focus(row_id)) {
                break;
            }
        }
        assert!(
            app.tree.keyboard_focused() || ctx.memory(|m| m.has_focus(row_id)),
            "the Layers tree should hold keyboard focus before arrows are tested"
        );
        frame(
            &ctx,
            &mut app,
            vec![egui::Event::Key {
                key: egui::Key::ArrowRight,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            egui::Modifiers::NONE,
        );
        let after = app
            .project
            .footprint(10)
            .map(|f| f.position)
            .ok_or("footprint 10 should still exist")?;
        assert_eq!(
            after, before,
            "arrows must not nudge a part while the Layers tree has focus"
        );
        Ok(())
    }

    #[test]
    fn every_printable_key_is_covered_by_the_single_key_switch() {
        const NON_CHARACTER: &[egui::Key] = &[
            egui::Key::ArrowDown,
            egui::Key::ArrowLeft,
            egui::Key::ArrowRight,
            egui::Key::ArrowUp,
            egui::Key::Escape,
            egui::Key::Tab,
            egui::Key::Backspace,
            egui::Key::Enter,
            egui::Key::Insert,
            egui::Key::Delete,
            egui::Key::Home,
            egui::Key::End,
            egui::Key::PageUp,
            egui::Key::PageDown,
            egui::Key::Copy,
            egui::Key::Cut,
            egui::Key::Paste,
            egui::Key::Space,
            egui::Key::F1,
            egui::Key::F2,
            egui::Key::F3,
            egui::Key::F4,
            egui::Key::F5,
            egui::Key::F6,
            egui::Key::F7,
            egui::Key::F8,
            egui::Key::F9,
            egui::Key::F10,
            egui::Key::F11,
            egui::Key::F12,
            egui::Key::F13,
            egui::Key::F14,
            egui::Key::F15,
            egui::Key::F16,
            egui::Key::F17,
            egui::Key::F18,
            egui::Key::F19,
            egui::Key::F20,
            egui::Key::F21,
            egui::Key::F22,
            egui::Key::F23,
            egui::Key::F24,
            egui::Key::F25,
            egui::Key::F26,
            egui::Key::F27,
            egui::Key::F28,
            egui::Key::F29,
            egui::Key::F30,
            egui::Key::F31,
            egui::Key::F32,
            egui::Key::F33,
            egui::Key::F34,
            egui::Key::F35,
            egui::Key::BrowserBack,
            egui::Key::ShiftLeft,
            egui::Key::ShiftRight,
            egui::Key::ControlLeft,
            egui::Key::ControlRight,
            egui::Key::AltLeft,
            egui::Key::AltRight,
            egui::Key::SuperLeft,
            egui::Key::SuperRight,
        ];
        for key in egui::Key::ALL {
            let covered = is_character_shortcut_key(*key) || NON_CHARACTER.contains(key);
            assert!(
                covered,
                "key {} must be in is_character_shortcut_key or NON_CHARACTER",
                key.name()
            );
        }
    }

    #[test]
    fn k_and_l_follow_the_single_key_shortcuts_preference() -> Result<(), String> {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = App::create(shared, Preferences::default(), None, None);
        app.refresh();
        app.tab = Tab::Pcb;
        app.preferences.single_key_shortcuts = false;
        let ctx = egui::Context::default();
        frame(
            &ctx,
            &mut app,
            vec![egui::Event::Key {
                key: egui::Key::K,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            egui::Modifiers::NONE,
        );
        assert!(
            app.key_cursor.is_none(),
            "K must not toggle the keyboard cursor when single-key shortcuts are off"
        );
        let press = |app: &mut App, key: egui::Key| {
            frame(
                &ctx,
                app,
                vec![egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                egui::Modifiers::NONE,
            );
        };
        let layer = app.route_layer;
        press(&mut app, egui::Key::L);
        assert_eq!(app.route_layer, layer, "L is a single-key shortcut too");
        app.preferences.single_key_shortcuts = true;
        press(&mut app, egui::Key::L);
        assert_ne!(app.route_layer, layer, "L changes the route layer");
        press(&mut app, egui::Key::K);
        assert!(app.key_cursor.is_some(), "K arms the keyboard cursor");
        app.change_tab(Tab::Schematic);
        assert!(
            app.key_cursor.is_none(),
            "the cursor stays on the Layout tab"
        );
        Ok(())
    }

    #[test]
    fn camera_screen_and_world_are_inverse_with_y_up() {
        let p = Point::new(12.5, -3.0);
        for turns in 0..4 {
            for mirror in [false, true] {
                let cam = Camera {
                    center: Point::new(0.0, 0.0),
                    zoom: 1.0,
                    mirror,
                    turns,
                    up: true,
                };
                let rect =
                    Rect::from_min_max(egui::Pos2::new(0.0, 0.0), egui::Pos2::new(200.0, 200.0));
                let screen = cam.screen(p, rect);
                let back = cam.world(screen, rect);
                assert!(
                    (back.x - p.x).abs() < 1e-6 && (back.y - p.y).abs() < 1e-6,
                    "turns {} mirror {}: world(screen(p)) != p, got ({}, {})",
                    turns,
                    mirror,
                    back.x,
                    back.y
                );
            }
        }
    }
}

#[cfg(test)]
mod e2e;

#[cfg(test)]
mod vendor_integrations_tests {
    use super::*;

    #[test]
    fn vendor_integrations_off_by_default() {
        let prefs = Preferences::default();
        assert!(!prefs.vendor_integrations_enabled);
    }
}
