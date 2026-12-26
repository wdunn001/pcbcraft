//! The tool bar row under the tab nav: tool buttons, the Layer and Corners options and
//! the schematic update button, drawn with the kit and never clipped.
//!
//! Context: design system 5.14 and the Layout mockup. One 40 high row; tools that do not
//! fit the width move into a "More" menu, so the row never scrolls or cuts a label.
//! Local rules: the items are data (`Item`), the same list feeds the row and the menu;
//! every control has a tooltip from the catalog; the active tool wears the copper tint.
//!
//! # Dependencies
//! - crates/ui-egui/src/theme.rs
//! - crates/ui-egui/src/ui_kit/segmented.rs, button.rs, checkbox.rs
//! - crates/ui-egui/src/icons.rs (tool icons)
//!
//! # Do not
//! - Add a tool button anywhere else; add an `Item` here.
use super::*;
use crate::fonts::{self, Role};
use crate::theme::{self, Tokens};
use crate::ui_kit::button::{self, Kind, Size};
use crate::ui_kit::icons as kit_icons;
use crate::ui_kit::segmented::{Segment, SegmentedStyle, segmented_styled};
use egui::{CornerRadius, Rect, Sense, Stroke, StrokeKind, Vec2, pos2};

/// What clicking a tool bar item does.
#[derive(Clone, Copy, PartialEq)]
enum Act {
    Select,
    Move,
    Add,
    NetLabel,
    PowerLabel,
    Bus,
    BusEntry,
    NoConnect,
    Port,
    Route,
    Via,
    Keepout,
    Draw(DrawShape),
    DrawShape,
    Cutout,
    Hole,
    Fiducial,
    Pad,
    SheetText,
    SheetShape(sheet_shape_tool::SheetShapeKind),
    Measure,
    Probe,
    Arrange,
}

/// One entry of the bar.
struct Item {
    id: &'static str,
    icon: &'static str,
    label: String,
    tip: String,
    armed: bool,
    act: Act,
    /// A divider is drawn before this item.
    divider: bool,
    /// Entries of the menu this item opens; empty for a plain tool.
    menu: Vec<Item>,
}

const PAD: f32 = 10.0;
const ICON_GAP: f32 = 6.0;
const GROUP_GAP: f32 = 8.0;
/// Cap for the tool hint on the strip right so the row still fits at 1440 wide.
const TOOLBAR_HINT_MAX: f32 = 220.0;

fn label_width(ui: &egui::Ui, text: &str) -> f32 {
    ui.painter()
        .layout_no_wrap(
            text.to_owned(),
            Role::Strong.font(),
            egui::Color32::PLACEHOLDER,
        )
        .size()
        .x
}

impl Item {
    fn width(&self, ui: &egui::Ui) -> f32 {
        let icon = 16.0 + ICON_GAP;
        let gap = if self.divider {
            2.0 * GROUP_GAP + 1.0
        } else {
            0.0
        };
        2.0 * PAD + icon + label_width(ui, &self.label) + 4.0 + gap
    }
}

impl App {
    /// The toolbar button look: copper tint when active, raised on hover.
    fn toolbar_button(&self, ui: &mut egui::Ui, item: &Item) -> egui::Response {
        let t = theme::tokens(ui.ctx());
        let size = Vec2::new(
            item.width(ui)
                - if item.divider {
                    2.0 * GROUP_GAP + 1.0
                } else {
                    0.0
                },
            theme::CONTROL_HEIGHT,
        );
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        let radius = CornerRadius::same(theme::RADIUS_CONTROL);
        let painter = ui.painter();
        let ink = if item.armed {
            painter.rect_filled(rect, radius, t.copper_tint);
            painter.rect_stroke(
                rect,
                radius,
                Stroke::new(theme::BORDER, t.copper),
                StrokeKind::Inside,
            );
            t.copper
        } else {
            if response.hovered() {
                painter.rect_filled(rect, radius, t.raised);
            }
            t.text
        };
        let mut x = rect.min.x + PAD;
        let r = Rect::from_min_size(pos2(x, rect.center().y - 8.0), Vec2::splat(16.0));
        crate::icons::icon_at(ui, r, item.icon, ink);
        x += 16.0 + ICON_GAP;
        let font = if item.armed {
            Role::Strong.font()
        } else {
            Role::Button.font()
        };
        let galley = ui.painter().layout_no_wrap(item.label.clone(), font, ink);
        ui.painter().galley(
            pos2(x, rect.center().y - galley.size().y / 2.0),
            galley,
            ink,
        );
        crate::a11y::name_control(&response, &item.label, Some(item.armed));
        if response.has_focus() {
            crate::ui_kit::focus::paint_ring(ui.painter(), rect, theme::RADIUS_CONTROL, &t);
        }
        response.on_hover_text(&item.tip)
    }

    pub(crate) fn toolbar_divider(ui: &mut egui::Ui, t: &Tokens) {
        ui.add_space(GROUP_GAP);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(1.0, 20.0), Sense::hover());
        ui.painter().rect_filled(rect, 0.0, t.line);
        ui.add_space(GROUP_GAP);
    }

    /// The items for the active workspace tab, in bar order.
    fn toolbar_items(&self) -> Vec<Item> {
        use tool_modifiers::{Hotkey, ToolKind};
        let mut out = Vec::new();
        let mut push = |id, icon, label: String, tip: String, armed, act, divider| {
            out.push(Item {
                id,
                icon,
                label,
                tip,
                armed,
                act,
                divider,
                menu: Vec::new(),
            });
        };
        let pcb = self.tab == Tab::Pcb;
        push(
            "tool-select",
            "select",
            t!("board.tool_strip.select"),
            self.tool_tip(
                t!("board.tool_strip.select_objects_on_the_drawing"),
                ToolKind::Select,
                Some(Hotkey::Select),
            ),
            matches!(self.tool, Tool::Select),
            Act::Select,
            false,
        );
        if pcb {
            push(
                "tool-move",
                "move",
                t!("board.tool_strip.move"),
                self.tool_tip(
                    t!("board.tool_strip.move_tool_drop_the_selection"),
                    ToolKind::Move,
                    None,
                ),
                matches!(self.tool, Tool::Move),
                Act::Move,
                false,
            );
        }
        if self.tab == Tab::Schematic {
            push(
                "tool-add",
                "part",
                t!("toolbar.add"),
                t!("toolbar.add.tip"),
                false,
                Act::Add,
                true,
            );
        }
        if pcb {
            push(
                "tool-route",
                "route",
                t!("board.tool_strip.route"),
                self.tool_tip(
                    t!("board.tool_strip.route_tool_click_two_pads"),
                    ToolKind::Route,
                    Some(Hotkey::Route),
                ),
                matches!(self.tool, Tool::Route(_)),
                Act::Route,
                true,
            );
            push(
                "tool-via",
                "via",
                t!("board.tool_strip.via"),
                self.tool_tip(
                    t!("board.tool_strip.via.tip"),
                    ToolKind::Via,
                    Some(Hotkey::Via),
                ),
                matches!(self.tool, Tool::Via),
                Act::Via,
                false,
            );
            push(
                "tool-keepout",
                "keepout",
                t!("board.tool_strip.keepout"),
                t!("board.tool_strip.keepout.tip"),
                matches!(self.tool, Tool::Keepout),
                Act::Keepout,
                false,
            );
            let shapes = [
                (
                    DrawShape::Line,
                    "tool-line",
                    "line",
                    t!("board.tool_strip.line"),
                    t!("board.tool_strip.draw_a_straight_line_on"),
                ),
                (
                    DrawShape::Rect,
                    "tool-box",
                    "box",
                    t!("board.tool_strip.box"),
                    t!("board.tool_strip.draw_a_box_on_a"),
                ),
                (
                    DrawShape::Circle,
                    "tool-circle",
                    "circle",
                    t!("board.tool_strip.circle"),
                    t!("board.tool_strip.draw_a_circle_on_a"),
                ),
                (
                    DrawShape::Poly,
                    "tool-outline",
                    "board-outline",
                    t!("board.tool_strip.outline"),
                    t!("board.tool_strip.draw_an_outline_on_a"),
                ),
                (
                    DrawShape::Words,
                    "tool-words",
                    "text",
                    t!("board.tool_strip.text"),
                    t!("board.tool_strip.print_words_on_a_user"),
                ),
            ];
            for (i, (shape, id, icon, label, tip)) in shapes.into_iter().enumerate() {
                let armed = matches!(self.tool, Tool::DrawLayer) && self.art_shape == shape;
                let hotkey = (shape == DrawShape::Words).then_some(Hotkey::Text);
                push(
                    id,
                    icon,
                    label,
                    self.tool_tip(tip, ToolKind::DrawLayer, hotkey),
                    armed,
                    Act::Draw(shape),
                    i == 0,
                );
            }
            push(
                "tool-draw-shape",
                "shapes",
                t!("board.tool_strip.draw_shape"),
                t!("board.tool_strip.draw_shape.tip"),
                matches!(self.tool, Tool::DrawLayer),
                Act::DrawShape,
                false,
            );
            push(
                "tool-cutout",
                "cutout",
                t!("board.tool_strip.cutout"),
                self.tool_tip(command_tip("board.cutout.add"), ToolKind::Cutout, None),
                matches!(self.tool, Tool::Cutout),
                Act::Cutout,
                true,
            );
            push(
                "tool-hole",
                "mounting-hole",
                t!("board.tool_strip.mounting_hole"),
                self.tool_tip(
                    t!("board.tool_strip.mounting_hole.tip"),
                    ToolKind::Hole,
                    None,
                ),
                matches!(self.tool, Tool::Hole),
                Act::Hole,
                false,
            );
            push(
                "tool-fiducial",
                "focus",
                t!("board.tool_strip.assembly_mark"),
                self.tool_tip(
                    t!("board.tool_strip.assembly_mark.tip"),
                    ToolKind::Fiducial,
                    None,
                ),
                matches!(self.tool, Tool::Fiducial),
                Act::Fiducial,
                false,
            );
            push(
                "tool-pad",
                "pad-smd",
                t!("board.tool_strip.pad"),
                self.tool_tip(t!("board.tool_strip.pad.tip"), ToolKind::Place, None),
                matches!(self.tool, Tool::Pad),
                Act::Pad,
                false,
            );
        }
        push(
            "tool-measure",
            "measure",
            t!("toolbar.measure"),
            t!("toolbar.measure.tip"),
            matches!(self.tool, Tool::Measure),
            Act::Measure,
            true,
        );
        if pcb {
            push(
                "tool-arrange",
                "grid",
                t!("toolbar.arrange"),
                t!("toolbar.arrange.tip"),
                false,
                Act::Arrange,
                false,
            );
        }
        if pcb {
            // The layout has no Add menu, and the strip folds into More when it is narrow.
            push(
                "tool-probe",
                "focus",
                t!("probe.tool"),
                t!("probe.tool.layout.tip"),
                matches!(self.tool, Tool::Probe),
                Act::Probe,
                false,
            );
        }
        if self.tab == Tab::Schematic {
            let menu = self.add_menu();
            if let Some(item) = out.iter_mut().find(|i| i.act == Act::Add) {
                item.armed = menu.iter().any(|m| m.armed);
                item.menu = menu;
            }
        }
        out
    }

    /// The kinds the Add menu offers on the schematic, in menu order.
    ///
    /// # Rules
    /// - Each entry arms the tool that places it; the tool then keeps placing until
    ///   the person presses Esc or picks Select.
    /// - Ids stay `tool-<kind>` so a story finds an entry by its name.
    ///
    /// # Dependencies
    /// - crates/ui-egui/src/tool_modifiers.rs (tool tips)
    ///
    /// # Do not
    /// - Put a drawing tool here: wires start at a pin and parts come from the Library.
    fn add_menu(&self) -> Vec<Item> {
        use tool_modifiers::ToolKind;
        let entry = |id, icon, label: String, tip: String, armed, act| Item {
            id,
            icon,
            label,
            tip,
            armed,
            act,
            divider: false,
            menu: Vec::new(),
        };
        vec![
            entry(
                "tool-label",
                "label",
                "Label".to_string(),
                "Place a local net label on a wire or pin.".to_string(),
                matches!(
                    self.tool,
                    Tool::SchematicLabel(wire_canvas::SchematicLabelKind::Local)
                ),
                Act::NetLabel,
            ),
            entry(
                "tool-power",
                "power",
                "Power symbol".to_string(),
                "Place a power symbol on a wire or pin.".to_string(),
                matches!(
                    self.tool,
                    Tool::SchematicLabel(wire_canvas::SchematicLabelKind::Power)
                ),
                Act::PowerLabel,
            ),
            entry(
                "tool-bus",
                "bus",
                "Bus".to_string(),
                "Draw a named bus across two or more points.".to_string(),
                matches!(self.tool, Tool::Bus),
                Act::Bus,
            ),
            entry(
                "tool-busentry",
                "bus-entry",
                "Bus entry".to_string(),
                "Tap one wire off a bus.".to_string(),
                matches!(self.tool, Tool::BusEntry),
                Act::BusEntry,
            ),
            entry(
                "tool-port",
                "port",
                t!("schematic.port.tool"),
                command_tip("schematic.place_port"),
                matches!(self.tool, Tool::Port),
                Act::Port,
            ),
            entry(
                "tool-noconnect",
                "no-connect",
                t!("board.tool_strip.no_connect"),
                self.tool_tip(
                    t!("board.tool_strip.mark_a_pin_deliberately_unconnected"),
                    ToolKind::NoConnect,
                    None,
                ),
                matches!(self.tool, Tool::NoConnect),
                Act::NoConnect,
            ),
            entry(
                "tool-probe",
                "focus",
                t!("probe.tool"),
                t!("probe.tool.tip"),
                matches!(self.tool, Tool::Probe),
                Act::Probe,
            ),
            entry(
                "tool-pad",
                "pad-smd",
                t!("board.tool_strip.pad"),
                self.tool_tip(t!("board.tool_strip.pad.tip"), ToolKind::Place, None),
                matches!(self.tool, Tool::Pad),
                Act::Pad,
            ),
            entry(
                "tool-text",
                "text",
                t!("board.tool_strip.text"),
                self.tool_tip(t!("board.tool_strip.text.tip"), ToolKind::DrawLayer, None),
                matches!(self.tool, Tool::SheetText),
                Act::SheetText,
            ),
            entry(
                "tool-line",
                "line",
                "Line".to_string(),
                "Draw a straight line on the sheet.".to_string(),
                matches!(
                    self.tool,
                    Tool::SheetShape(sheet_shape_tool::SheetShapeKind::Line)
                ),
                Act::SheetShape(sheet_shape_tool::SheetShapeKind::Line),
            ),
            entry(
                "tool-rect",
                "rect",
                "Rectangle".to_string(),
                "Draw a rectangle on the sheet.".to_string(),
                matches!(
                    self.tool,
                    Tool::SheetShape(sheet_shape_tool::SheetShapeKind::Rect)
                ),
                Act::SheetShape(sheet_shape_tool::SheetShapeKind::Rect),
            ),
            entry(
                "tool-circle",
                "circle",
                "Circle".to_string(),
                "Draw a circle on the sheet.".to_string(),
                matches!(
                    self.tool,
                    Tool::SheetShape(sheet_shape_tool::SheetShapeKind::Circle)
                ),
                Act::SheetShape(sheet_shape_tool::SheetShapeKind::Circle),
            ),
            entry(
                "tool-arc",
                "arc",
                "Arc".to_string(),
                "Draw a curve through three points on the sheet.".to_string(),
                matches!(
                    self.tool,
                    Tool::SheetShape(sheet_shape_tool::SheetShapeKind::Arc)
                ),
                Act::SheetShape(sheet_shape_tool::SheetShapeKind::Arc),
            ),
            entry(
                "tool-polygon",
                "polygon",
                "Polygon".to_string(),
                "Draw a closed outline; click each corner and click the first one to finish."
                    .to_string(),
                matches!(
                    self.tool,
                    Tool::SheetShape(sheet_shape_tool::SheetShapeKind::Polygon)
                ),
                Act::SheetShape(sheet_shape_tool::SheetShapeKind::Polygon),
            ),
        ]
    }

    fn toolbar_apply(&mut self, act: Act) {
        match act {
            Act::Select => self.tool = Tool::Select,
            Act::Move => self.tool = Tool::Move,
            Act::Add => {}
            Act::NetLabel => {
                self.clear_wire_draft();
                self.tool = Tool::SchematicLabel(wire_canvas::SchematicLabelKind::Local);
            }
            Act::PowerLabel => {
                self.clear_wire_draft();
                self.tool = Tool::SchematicLabel(wire_canvas::SchematicLabelKind::Power);
            }
            Act::Bus => {
                self.clear_wire_draft();
                self.bus_draft.clear();
                self.tool = Tool::Bus;
            }
            Act::BusEntry => {
                self.clear_wire_draft();
                self.bus_entry_member = 0;
                self.tool = Tool::BusEntry;
            }
            Act::NoConnect => self.tool = Tool::NoConnect,
            Act::Port => self.tool = Tool::Port,
            Act::Route => self.tool = Tool::Route(None),
            Act::Via => self.tool = Tool::Via,
            Act::Keepout => {
                self.tool = Tool::Keepout;
                self.pours.keepout_from = None;
            }
            Act::Draw(shape) => {
                self.tool = Tool::DrawLayer;
                self.art_shape = shape;
                self.art_start = None;
                self.art_points.clear();
            }
            Act::DrawShape => {
                self.tool = Tool::DrawLayer;
                self.art_shape = DrawShape::Line;
                self.art_start = None;
                self.art_points.clear();
            }
            Act::Cutout => self.tool = Tool::Cutout,
            Act::Hole => self.tool = Tool::Hole,
            Act::Fiducial => self.tool = Tool::Fiducial,
            Act::Pad => self.tool = Tool::Pad,
            Act::SheetText => {
                self.tool = Tool::SheetText;
                self.sheet_text_position = None;
                self.sheet_text_input.clear();
            }
            Act::SheetShape(kind) => {
                self.tool = Tool::SheetShape(kind);
                self.sheet_shape_start = None;
                self.sheet_shape_points.clear();
            }
            Act::Measure => self.arm_measure(),
            Act::Probe => {
                self.clear_wire_draft();
                self.tool = Tool::Probe;
            }
            Act::Arrange => self.arrange_parts(),
        }
    }

    /// Run the annealing polish over the unlocked parts and say what happened.
    ///
    /// # Rules
    /// - One engine command, one undo step; a refusal is shown as the engine's
    ///   plain sentence and changes nothing.
    ///
    /// # Dependencies
    /// - crates/engine/src/layout.rs (`layout.place_polish`)
    fn arrange_parts(&mut self) {
        let result = self.run_and_keep("layout.place_polish", json!({}));
        if let Some(text) = result.get("message").and_then(Value::as_str) {
            self.message = text.to_owned();
        }
        self.refresh();
    }

    /// The tool bar: tools that fit, then "More" for the rest, then the options.
    ///
    /// # Rules
    /// - The row never scrolls or clips; items that do not fit go into More.
    /// - Options (Keepout toggles while that tool is active, Corners while Route is
    ///   active) sit at the right.
    ///
    /// # Do not
    /// - Draw a tool outside `toolbar_items`.
    pub(crate) fn toolbar_row(&mut self, ui: &mut egui::Ui) {
        if !matches!(self.tab, Tab::Schematic | Tab::Pcb) {
            return;
        }
        let t = theme::tokens(ui.ctx());
        let items = self.toolbar_items();
        let pcb = self.tab == Tab::Pcb;
        // Width the right-hand options take; the tools get the rest.
        let keepout_on = pcb && matches!(self.tool, Tool::Keepout);
        let route_on = pcb && matches!(self.tool, Tool::Route(_));
        let mut right_w = 0.0;
        if route_on {
            right_w += 16.0 + 56.0 + 110.0 + 24.0;
        }
        if keepout_on {
            right_w += 340.0;
        }
        let main_open_on = !pcb && self.main_is_grouping();
        if main_open_on {
            right_w += 190.0;
        }
        let strip_hint = crate::tool_hint(&self.tool);
        let hint_w = ui
            .painter()
            .layout_no_wrap(
                strip_hint.clone(),
                Role::Caption.font(),
                egui::Color32::PLACEHOLDER,
            )
            .size()
            .x
            .min(TOOLBAR_HINT_MAX)
            + 24.0;
        right_w += hint_w;
        let more_label = t!("toolbar.more");
        let more_w = 2.0 * PAD + label_width(ui, &more_label) + 16.0 + 8.0;
        let avail = ui.available_width() - Self::PAGE_GUTTER - right_w - 16.0;
        let mut used = 0.0;
        let mut shown = items.len();
        for (i, item) in items.iter().enumerate() {
            used += item.width(ui) + 2.0;
            let reserve = if i + 1 < items.len() { more_w } else { 0.0 };
            if used + reserve > avail {
                shown = i;
                break;
            }
        }
        let tool_ws = if self.tab == Tab::Pcb {
            "layout"
        } else {
            "schematic"
        };
        let mut action = None;
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.add_space(Self::PAGE_GUTTER - 8.0);
            for (i, item) in items.iter().take(shown).enumerate() {
                if item.divider && i > 0 {
                    Self::toolbar_divider(ui, &t);
                }
                let r = self.toolbar_button(ui, item);
                let anchor = tour::anchor::tool_id(tool_ws, item.id);
                tour::anchor::anchor(ui, &anchor, &r);
                self.record_icon(item.id, r.rect);
                if item.menu.is_empty() {
                    if r.clicked() {
                        action = Some(item.act);
                    }
                } else {
                    egui::Popup::menu(&r).show(|ui| {
                        ui.set_min_width(200.0);
                        for entry in &item.menu {
                            if ui
                                .selectable_label(
                                    entry.armed,
                                    fonts::text(Role::Body, entry.label.clone()),
                                )
                                .on_hover_text(&entry.tip)
                                .clicked()
                            {
                                action = Some(entry.act);
                                ui.close();
                            }
                        }
                    });
                }
            }
            if shown < items.len() {
                let rest = &items[shown..];
                let look = button::Look {
                    kind: Kind::Ghost,
                    size: Size::Normal,
                    icon: None,
                    label: &more_label,
                };
                let size = button::measure(ui, &look) + Vec2::new(16.0, 0.0);
                let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
                let state = if resp.hovered() {
                    button::State::Hover
                } else {
                    button::State::Rest
                };
                button::paint_button(ui, rect, &look, state, &t);
                let chev = Rect::from_center_size(
                    pos2(rect.max.x - 14.0, rect.center().y),
                    Vec2::splat(16.0),
                );
                (kit_icons::CHEVRON_DOWN.0)(ui.painter(), chev, t.muted);
                crate::a11y::name_control(&resp, &more_label, None);
                let resp = resp.on_hover_text(t!("toolbar.more.tip"));
                egui::Popup::menu(&resp).show(|ui| {
                    ui.set_min_width(200.0);
                    let flat = rest.iter().flat_map(|i| {
                        if i.menu.is_empty() {
                            std::slice::from_ref(i).iter()
                        } else {
                            i.menu.iter()
                        }
                    });
                    for item in flat {
                        let label = item.label.clone();
                        if ui
                            .selectable_label(item.armed, fonts::text(Role::Body, label))
                            .on_hover_text(&item.tip)
                            .clicked()
                        {
                            action = Some(item.act);
                            ui.close();
                        }
                    }
                });
            }
            let options_w = right_w - hint_w;
            self.toolbar_strip_hint(ui, &t, &strip_hint, options_w);
            if pcb {
                self.toolbar_options(ui, &t);
            } else if main_open_on {
                self.toolbar_main_open(ui, &t);
            }
        });
        if let Some(act) = action {
            self.toolbar_apply(act);
        }
    }

    /// The contextual tool hint at the right of the strip before route options.
    ///
    /// # Rules
    /// - Truncates with an ellipsis past [`TOOLBAR_HINT_MAX`]; hover shows the full line.
    /// - Width is reserved in `toolbar_row` so tools still fit or fall into More.
    fn toolbar_strip_hint(&self, ui: &mut egui::Ui, t: &Tokens, hint: &str, reserve_right: f32) {
        let bar = ui.max_rect();
        let edge = bar.right() - Self::PAGE_GUTTER - reserve_right;
        let width = TOOLBAR_HINT_MAX.min((edge - bar.left()).max(0.0));
        let hint_rect = Rect::from_min_max(pos2(edge - width, bar.top()), pos2(edge, bar.bottom()));
        let mut hint_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(hint_rect)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        hint_ui.set_clip_rect(hint_rect.intersect(ui.clip_rect()));
        hint_ui
            .add(
                egui::Label::new(fonts::caption(hint).color(t.muted))
                    .selectable(false)
                    .truncate(),
            )
            .on_hover_text(t!("board.tool_hint.tip"));
    }

    /// The right-hand options: Keepout toggles while that tool is active, Corners
    /// and Width while Route is active.
    fn toolbar_options(&mut self, ui: &mut egui::Ui, t: &Tokens) {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.add_space(16.0);
            if matches!(self.tool, Tool::Route(_)) {
                ui.add(crate::number_entry::localized_active(
                    egui::DragValue::new(&mut self.track_width)
                        .range(0.05..=10.0)
                        .speed(0.05)
                        .suffix(format!(" {}", t!("unit.mm"))),
                    3,
                ))
                .named("Width")
                .on_hover_text(t!("toolbar.width.tip"));
                ui.label(fonts::caption(t!("toolbar.width")).color(t.muted))
                    .on_hover_text(t!("toolbar.width.tip"));
                let mut idx = usize::from(!self.preferences.chamfer_corners);
                let chamfer = t!("toolbar.corners_45");
                let square = t!("toolbar.corners_90");
                let (chamfer_tip, square_tip) =
                    (t!("toolbar.corners_45.tip"), t!("toolbar.corners_90.tip"));
                let group = t!("toolbar.corners");
                segmented_styled(
                    ui,
                    "toolbar-corners",
                    &mut idx,
                    &[
                        Segment {
                            label: &chamfer,
                            tip: &chamfer_tip,
                            count: Default::default(),
                            disabled: Default::default(),
                            icon: Default::default(),
                        },
                        Segment {
                            label: &square,
                            tip: &square_tip,
                            count: Default::default(),
                            disabled: Default::default(),
                            icon: Default::default(),
                        },
                    ],
                    SegmentedStyle {
                        group_name: Some(&group),
                        ..Default::default()
                    },
                );
                ui.label(fonts::caption(t!("toolbar.corners")).color(t.muted))
                    .on_hover_text(t!("toolbar.corners.tip"));
                self.preferences.chamfer_corners = idx == 0;
            }
            if matches!(self.tool, Tool::Keepout) {
                ui.add_space(8.0);
                self.keepout_options(ui, t);
            }
        });
    }
}
