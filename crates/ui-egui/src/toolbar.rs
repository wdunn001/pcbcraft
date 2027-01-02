//! The tool bar row under the tab nav: Layout and Schematic tool buttons, route
//! options on Layout, and the schematic Draw and Add menus, drawn with the kit and never clipped.
//!
//! Context: design system 5.14 and the Layout mockup. One 40 high row; tools that do not
//! fit the width move into a "More" menu, so the row never scrolls or cuts a label.
//! Local rules: the items are data (`Item`), the same list feeds the row and the menu;
//! every control has a tooltip from the catalog; the active tool wears the copper tint.
//! On Layout, Select, Move and Measure keep their places and the tools after them
//! follow the context; the rest wait in More under their group.
//!
//! # Dependencies
//! - crates/ui-egui/src/theme.rs
//! - crates/ui-egui/src/ui_kit/segmented.rs
//! - crates/ui-egui/src/ui_kit/button.rs
//! - crates/ui-egui/src/ui_kit/checkbox.rs
//! - crates/ui-egui/src/icons.rs (tool icons)
//! - crates/ui-egui/src/toolbar_context.rs (which Layout tools show)
//!
//! # Do not
//! - Add a tool button anywhere else; add an `Item` here.
use super::*;
use crate::a11y::Named;
use crate::fonts::{self, Role};
use crate::theme::{self, Tokens};
use crate::ui_kit::button::{self, Kind, Size};
use crate::ui_kit::icons as kit_icons;
use crate::ui_kit::segmented::{Segment, SegmentedStyle, segmented_styled};
use egui::{CornerRadius, Rect, Sense, Stroke, StrokeKind, Vec2, pos2};
use toolbar_context::ToolContext;

/// What clicking a tool bar item does.
#[derive(Clone, Copy, PartialEq)]
enum Act {
    Select,
    Move,
    Add,
    SheetDraw,
    NetLabel,
    PowerLabel,
    Bus,
    BusEntry,
    NoConnect,
    Port,
    Wire,
    Route,
    Via,
    Keepout,
    Draw(DrawShape),
    DrawShape,
    Zone,
    Cutout,
    Hole,
    Fiducial,
    Pad,
    SheetText,
    SheetShape(sheet_shape_tool::SheetShapeKind),
    SheetDimension,
    SheetPartTable,
    Measure,
    Probe,
    Arrange,
    ShortenRoutes,
    CleanupTracks,
    OpenArray,
    RoundCorners,
    ClearLitNet,
    ClearAllWiring,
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
    /// Layout contexts whose row holds the item; empty means every context.
    /// The first names its group in More.
    contexts: &'static [ToolContext],
}

const PAD: f32 = 10.0;
const ICON_GAP: f32 = 6.0;
const GROUP_GAP: f32 = 8.0;

/// Cap for the tool hint on the strip right so the row still fits at 1440 wide.
const TOOLBAR_HINT_MAX: f32 = 220.0;

/// How many toolbar items fit in `avail` before the rest go to More.
///
/// # Rules
/// - Overflow is counted in logical bar order, so the same items are dropped in
///   both reading directions.
/// - `more_always` says More is drawn even when every item fits, so its width
///   `more_w` is kept free after the last item too.
fn toolbar_fit_count(
    items: &[Item],
    ui: &egui::Ui,
    avail: f32,
    more_w: f32,
    more_always: bool,
) -> usize {
    let mut used = 0.0;
    let mut shown = items.len();
    for (i, item) in items.iter().enumerate() {
        used += item.width(ui) + 2.0;
        let reserve = if i + 1 < items.len() || more_always {
            more_w
        } else {
            0.0
        };
        if used + reserve > avail {
            shown = i;
            break;
        }
    }
    shown
}

/// A one-press action on what is already there, not a tool that waits for clicks.
fn is_action(act: Act) -> bool {
    matches!(
        act,
        Act::Arrange
            | Act::ShortenRoutes
            | Act::CleanupTracks
            | Act::OpenArray
            | Act::RoundCorners
            | Act::ClearLitNet
            | Act::ClearAllWiring
    )
}

/// The Layout contexts whose tool row holds the tool `id`.
fn layout_contexts(id: &str) -> &'static [ToolContext] {
    use ToolContext::{Board, Copper, Drawing, Placement};
    match id {
        "tool-route" => &[Copper, Placement],
        "tool-via"
        | "tool-zone"
        | "tool-keepout"
        | "tool-pad"
        | "tool-shorten-routes"
        | "tool-cleanup"
        | "tool-round"
        | "tool-clear-net"
        | "tool-clear-all"
        | "tool-probe" => &[Copper],
        "tool-line" | "tool-words" | "tool-draw-shape" => &[Drawing],
        "tool-box" | "tool-circle" | "tool-outline" => &[Drawing, Board],
        "tool-cutout" | "tool-hole" => &[Board],
        "tool-fiducial" | "tool-arrange" | "tool-array" => &[Placement],
        _ => &[],
    }
}

/// Width to reserve when another tool may not fit and the More control will appear.
pub(crate) fn toolbar_more_reserve_width(ui: &egui::Ui) -> f32 {
    let more_label = t!("toolbar.more");
    let look = button::Look {
        kind: Kind::Ghost,
        size: Size::Normal,
        icon: None,
        label: &more_label,
    };
    button::measure(ui, &look).x + 16.0 + 8.0
}

/// The ghost More control and its overflow menu; the row-specific entries live in `menu`.
///
/// # Rules
/// - Matches the Layout and Schematic strips and the Analyze tool bar.
///
/// # Dependencies
/// - crates/ui-egui/src/ui_kit/button.rs (`paint_button`, `measure`)
/// - crates/ui-egui/src/ui_kit/icons.rs (`CHEVRON_DOWN`)
pub(crate) fn toolbar_more_overflow(
    ui: &mut egui::Ui,
    t: &Tokens,
    menu: impl FnOnce(&mut egui::Ui),
) {
    let more_label = t!("toolbar.more");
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
    button::paint_button(ui, rect, &look, state, t);
    let chev = Rect::from_center_size(pos2(rect.max.x - 14.0, rect.center().y), Vec2::splat(16.0));
    (kit_icons::CHEVRON_DOWN.0)(ui.painter(), chev, t.muted);
    crate::a11y::name_control(&resp, &more_label, None);
    let resp = resp.on_hover_text(t!("toolbar.more.tip"));
    egui::Popup::menu(&resp).show(|ui| {
        ui.set_min_width(200.0);
        menu(ui);
    });
}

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
                contexts: &[],
            });
        };
        let schematic = self.tab == Tab::Schematic;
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
        if schematic || pcb {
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
        if schematic {
            push(
                "tool-wire",
                "wire",
                t!("board.tool_strip.wire"),
                self.tool_tip(command_tip("wire.connect"), ToolKind::Wire, None),
                matches!(self.tool, Tool::Wire(_)),
                Act::Wire,
                true,
            );
            push(
                "tool-noconnect",
                "no-connect",
                t!("board.tool_strip.no_connect"),
                self.tool_tip(command_tip("pin.no_connect"), ToolKind::NoConnect, None),
                matches!(self.tool, Tool::NoConnect),
                Act::NoConnect,
                false,
            );
            push(
                "tool-draw",
                "shapes",
                t!("schematic.tool_strip.draw"),
                t!("schematic.tool_strip.draw.tip"),
                false,
                Act::SheetDraw,
                true,
            );
            push(
                "tool-text",
                "text",
                t!("board.tool_strip.text"),
                self.tool_tip(t!("board.tool_strip.text.tip"), ToolKind::DrawLayer, None),
                matches!(self.tool, Tool::SheetText),
                Act::SheetText,
                true,
            );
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
        push(
            "tool-measure",
            "measure",
            t!("toolbar.measure"),
            t!("toolbar.measure.tip"),
            matches!(self.tool, Tool::Measure),
            Act::Measure,
            !pcb,
        );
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
                "tool-zone",
                "board-outline",
                t!("board.tool_strip.zone"),
                t!("board.tool_strip.zone.tip"),
                matches!(self.tool, Tool::DrawLayer)
                    && matches!(self.current_target(), draw_target::Target::Copper(_))
                    && self.draw_shape() == DrawShape::Poly,
                Act::Zone,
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
                let armed = matches!(self.tool, Tool::DrawLayer) && self.draw_shape() == shape;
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
            push(
                "tool-shorten-routes",
                "route",
                t!("toolbar.shorten_routes"),
                t!("toolbar.shorten_routes.tip"),
                false,
                Act::ShortenRoutes,
                false,
            );
            push(
                "tool-cleanup",
                "trash",
                t!("menu.edit.cleanup"),
                t!("menu.edit.cleanup.tip"),
                false,
                Act::CleanupTracks,
                false,
            );
            push(
                "tool-array",
                "part",
                t!("toolbar.layout.array"),
                t!("toolbar.layout.array.tip"),
                false,
                Act::OpenArray,
                false,
            );
            push(
                "tool-round",
                "route",
                t!("menu.edit.round_corners"),
                t!("menu.edit.round_corners.tip"),
                false,
                Act::RoundCorners,
                false,
            );
            if let Some(lit) = self.highlight_net
                && let Some(net) = self.project.nets.iter().find(|n| n.id == lit)
            {
                push(
                    "tool-clear-net",
                    "trash",
                    t!("menu.edit.clear_net", name = net.name),
                    t!("menu.edit.clear_net.tip"),
                    false,
                    Act::ClearLitNet,
                    false,
                );
            }
            push(
                "tool-clear-all",
                "trash",
                t!("menu.edit.clear_all"),
                t!("menu.edit.clear_all.tip"),
                false,
                Act::ClearAllWiring,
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
        if pcb {
            for item in &mut out {
                item.contexts = layout_contexts(item.id);
            }
        }
        if self.tab == Tab::Schematic {
            let draw_menu = self.draw_menu();
            if let Some(item) = out.iter_mut().find(|i| i.act == Act::SheetDraw) {
                item.armed = draw_menu.iter().any(|m| m.armed);
                item.menu = draw_menu;
            }
            let menu = self.add_menu();
            if let Some(item) = out.iter_mut().find(|i| i.act == Act::Add) {
                item.armed = menu.iter().any(|m| m.armed);
                item.menu = menu;
            }
        }
        out
    }

    /// The bar split into what the row holds now and what waits in More.
    ///
    /// # Rules
    /// - An armed tool is always on the row, after the context's own tools.
    /// - Mask takes no words, so Text waits in More there.
    fn toolbar_split(&self) -> (Vec<Item>, Vec<Item>) {
        let context = self.tool_context();
        let masked = matches!(self.context_target(), draw_target::Target::Mask(_));
        let pouring = self.tool_context() == ToolContext::Copper
            && matches!(self.tool, Tool::DrawLayer)
            && self.draw_shape() == DrawShape::Poly;
        let mut shown = Vec::new();
        let mut hidden = Vec::new();
        let mut armed = Vec::new();
        // The actions work on picked things, so with nothing picked they wait in More.
        let picked = self.subject != selection::Selection::Empty
            && self.tool_context() != ToolContext::Drawing;
        for item in self.toolbar_items() {
            let fits = item.contexts.is_empty()
                || (item.contexts.contains(&context)
                    && !(masked && item.id == "tool-words")
                    && (picked || self.tab != Tab::Pcb || !is_action(item.act)));
            // "Draw shape" and the Zone pour stand for other shape buttons.
            let stands_in = (item.id == "tool-draw-shape" && context == ToolContext::Copper)
                || (item.id == "tool-outline" && pouring);
            if fits {
                shown.push(item);
            } else if item.armed && !stands_in {
                armed.push(item);
            } else {
                hidden.push(item);
            }
        }
        // Before the context's actions, which fold into More first.
        let at = shown
            .iter()
            .position(|i| is_action(i.act))
            .unwrap_or(shown.len());
        shown.splice(at..at, armed);
        if self.tab == Tab::Pcb {
            let mut first = true;
            for item in &mut shown {
                item.divider = !item.contexts.is_empty() && std::mem::take(&mut first);
            }
        }
        (shown, hidden)
    }

    /// The Layout tool rows of the command search that match `query`; picking one
    /// arms the tool as its button would.
    pub(crate) fn tool_search_rows(&mut self, ui: &mut egui::Ui, query: &str) {
        if query.is_empty() || self.tab != Tab::Pcb {
            return;
        }
        let mut picked = None;
        for item in self.toolbar_items() {
            if !crate::fuzzy_match(query, &item.label) {
                continue;
            }
            let row = t!("toolbar.command_row", label = item.label.clone());
            if ui
                .add(egui::Button::selectable(item.armed, row).wrap())
                .on_hover_text(&item.tip)
                .clicked()
            {
                picked = Some(item.act);
            }
        }
        if let Some(act) = picked {
            self.toolbar_apply(act);
        }
    }

    /// The shape kinds the Draw menu offers on the schematic, in menu order.
    ///
    /// # Rules
    /// - Each entry arms the sheet shape tool; the tool stays armed until Esc.
    /// - Ids stay `tool-<kind>` so a story finds an entry by its name.
    ///
    /// # Dependencies
    /// - crates/ui-egui/src/sheet_shape_tool.rs (`SheetShapeKind`)
    ///
    /// # Do not
    /// - Put Text here; it stays on the strip.
    fn draw_menu(&self) -> Vec<Item> {
        let entry = |id, icon, label: String, tip: String, armed, act| Item {
            id,
            icon,
            label,
            tip,
            armed,
            act,
            divider: false,
            menu: Vec::new(),
            contexts: &[],
        };
        let shapes = [
            (
                sheet_shape_tool::SheetShapeKind::Line,
                "tool-line",
                "line",
                t!("board.tool_strip.line"),
                t!("schematic.shape.line.tip"),
            ),
            (
                sheet_shape_tool::SheetShapeKind::Rect,
                "tool-box",
                "box",
                t!("board.tool_strip.box"),
                t!("schematic.shape.rect.tip"),
            ),
            (
                sheet_shape_tool::SheetShapeKind::Circle,
                "tool-circle",
                "circle",
                t!("board.tool_strip.circle"),
                t!("schematic.shape.circle.tip"),
            ),
            (
                sheet_shape_tool::SheetShapeKind::Arc,
                "tool-arc",
                "arc",
                t!("schematic.shape.arc"),
                t!("schematic.shape.arc.tip"),
            ),
            (
                sheet_shape_tool::SheetShapeKind::Polygon,
                "tool-outline",
                "board-outline",
                t!("board.tool_strip.outline"),
                t!("schematic.shape.polygon.tip"),
            ),
        ];
        let mut menu: Vec<Item> = shapes
            .into_iter()
            .map(|(kind, id, icon, label, tip)| {
                let armed = matches!(self.tool, Tool::SheetShape(active) if active == kind);
                entry(id, icon, label, tip, armed, Act::SheetShape(kind))
            })
            .collect();
        menu.push(entry(
            "tool-dimension",
            "line",
            t!("schematic.tool.dimension"),
            t!("schematic.tool.dimension.tip"),
            matches!(self.tool, Tool::SheetDimension),
            Act::SheetDimension,
        ));
        menu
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
    /// - Put a strip drawing tool here: sheet shapes live under Draw; text stays on the strip.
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
            contexts: &[],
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
                "tool-part-table",
                "grid",
                t!("schematic.tool.part_table"),
                command_tip("schematic.table"),
                matches!(self.tool, Tool::SheetPartTable),
                Act::SheetPartTable,
            ),
        ]
    }

    fn toolbar_apply(&mut self, act: Act) {
        if self.tab == Tab::Pcb {
            self.aim_for(act);
        }
        match act {
            Act::Select => self.tool = Tool::Select,
            Act::Move => self.tool = Tool::Move,
            Act::Add | Act::SheetDraw => {}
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
            Act::Wire => {
                self.clear_wire_draft();
                self.tool = Tool::Wire(None);
            }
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
            Act::Zone => {
                self.tool = Tool::DrawLayer;
                self.art_shape = DrawShape::Poly;
                self.art_start = None;
                self.art_points.clear();
            }
            Act::DrawShape => {
                self.tool = Tool::DrawLayer;
                self.art_shape = DrawShape::Line;
                self.art_start = None;
                self.art_points.clear();
            }
            Act::Cutout => {
                self.tool = Tool::Cutout;
                self.cutout_ui.clear();
            }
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
            Act::SheetDimension => {
                self.tool = Tool::SheetDimension;
                self.sheet_shape_start = None;
                self.sheet_shape_points.clear();
            }
            Act::SheetPartTable => {
                self.tool = Tool::SheetPartTable;
                self.sheet_shape_start = None;
                self.sheet_shape_points.clear();
            }
            Act::Measure => self.arm_measure(),
            Act::Probe => {
                self.clear_wire_draft();
                self.tool = Tool::Probe;
            }
            Act::Arrange => self.arrange_parts(),
            Act::ShortenRoutes => self.shorten_selected_routes(),
            Act::CleanupTracks => self.cleanup_tracks(),
            Act::OpenArray => self.open_array_dialog(),
            Act::RoundCorners => self.open_round_corners_dialog(),
            Act::ClearLitNet => {
                if let Some(lit) = self.highlight_net {
                    self.run("net.unroute", json!({"net": lit}));
                }
            }
            Act::ClearAllWiring => self.run("board.unroute", json!({})),
        }
    }

    /// Move the drawing layer to the one a picked tool draws on: the pour goes
    /// on copper, and a shape goes on the layer its row is set up for, keeping
    /// the current layer when picked from More.
    fn aim_for(&mut self, act: Act) {
        let shape = match act {
            Act::Zone => {
                self.aim_drawing(
                    draw_target::Target::Copper(self.route_layer),
                    DrawShape::Poly,
                );
                return;
            }
            Act::Draw(shape) => shape,
            Act::DrawShape => DrawShape::Line,
            _ => return,
        };
        let on_row = self.toolbar_split().0.iter().any(|item| item.act == act);
        let wanted = if on_row {
            self.context_target()
        } else {
            self.current_target()
        };
        self.aim_drawing(wanted, shape);
    }

    /// Run the annealing polish over the unlocked parts and say what happened.
    ///
    /// # Rules
    /// - One engine command, one undo step; a refusal is shown as the engine's
    ///   plain sentence and changes nothing.
    ///
    /// # Dependencies
    /// - crates/engine/src/layout.rs
    /// - `layout.place_polish`
    fn arrange_parts(&mut self) {
        let result = self.run_and_keep("layout.place_polish", json!({}));
        if let Some(text) = result.get("message").and_then(Value::as_str) {
            self.message = text.to_owned();
        }
        self.refresh();
    }

    /// Replace the selected tracks with a shorter path between the same ends.
    ///
    /// # Rules
    /// - Layout tab only; needs at least one selected track.
    /// - One engine command, one undo step.
    ///
    /// # Dependencies
    /// - crates/engine/src/route_auto.rs
    /// - `route.improve`
    fn shorten_selected_routes(&mut self) {
        let tracks: Vec<Id> = self
            .selection()
            .into_iter()
            .filter(|id| self.project.board.tracks.iter().any(|t| t.id == *id))
            .collect();
        if tracks.is_empty() {
            self.message = t!("status.shorten_routes.need_selection");
            return;
        }
        let before: f64 = self.project.board.tracks.iter().map(|t| t.length()).sum();
        let result = self.run_and_keep("route.improve", json!({"tracks": tracks}));
        if result.is_null() {
            return;
        }
        let after: f64 = self.project.board.tracks.iter().map(|t| t.length()).sum();
        self.message = t!(
            "status.shorten_routes.done",
            before = format!("{before:.2}"),
            after = format!("{after:.2}")
        );
        self.refresh();
    }

    /// The tool bar: tools that fit, then "More" for the rest, then the options.
    ///
    /// # Rules
    /// - The row never scrolls or clips; items that do not fit go into More.
    /// - Items are counted and drawn in logical bar order; under RTL the right to left
    ///   layout mirrors the row, so the list itself is never reversed.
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
        self.follow_armed_tool();
        let (items, hidden) = self.toolbar_split();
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
        // Idle (Select) paints nothing: the mouse legend belongs to a tool that waits for a click.
        let strip_hint = (!matches!(self.tool, Tool::Select)).then(|| crate::tool_hint(&self.tool));
        let hint_w = strip_hint.as_ref().map_or(0.0, |hint| {
            ui.painter()
                .layout_no_wrap(
                    hint.clone(),
                    Role::Caption.font(),
                    egui::Color32::PLACEHOLDER,
                )
                .size()
                .x
                .min(TOOLBAR_HINT_MAX)
                + 24.0
        });
        right_w += hint_w;
        let more_w = toolbar_more_reserve_width(ui);
        let avail = ui.available_width() - Self::PAGE_GUTTER - right_w - 16.0;
        let shown = toolbar_fit_count(&items, ui, avail, more_w, !hidden.is_empty());
        let tool_ws = if self.tab == Tab::Pcb {
            "layout"
        } else {
            "schematic"
        };
        let mut action = None;
        let shell_rtl = self.shell_rtl;
        let paint_row = |ui: &mut egui::Ui| {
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
                            let row = ui
                                .selectable_label(
                                    entry.armed,
                                    fonts::text(Role::Body, entry.label.clone()),
                                )
                                .on_hover_text(&entry.tip);
                            if row.clicked() {
                                action = Some(entry.act);
                                ui.close();
                            }
                            row.named(&entry.label);
                        }
                    });
                }
            }
            if shown < items.len() || !hidden.is_empty() {
                let rest = &items[shown..];
                toolbar_more_overflow(ui, &t, |ui| {
                    let tallest = ui.ctx().content_rect().height() - 120.0;
                    let mut groups: Vec<(Option<String>, Vec<&Item>)> = Vec::new();
                    let flat = rest.iter().flat_map(|i| {
                        if i.menu.is_empty() {
                            std::slice::from_ref(i).iter()
                        } else {
                            i.menu.iter()
                        }
                    });
                    groups.push((None, flat.collect()));
                    for (context, name) in [
                        (ToolContext::Copper, t!("toolbar.group.copper")),
                        (ToolContext::Drawing, t!("toolbar.group.drawing")),
                        (ToolContext::Board, t!("toolbar.group.board")),
                        (ToolContext::Placement, t!("toolbar.group.placement")),
                    ] {
                        let tools: Vec<&Item> = hidden
                            .iter()
                            .filter(|i| i.contexts.first() == Some(&context))
                            .collect();
                        if !tools.is_empty() {
                            groups.push((Some(name), tools));
                        }
                    }
                    egui::ScrollArea::vertical()
                        .max_height(tallest)
                        // A popup offers less room than the window has.
                        .min_scrolled_height(tallest)
                        .show(ui, |ui| {
                            for (name, tools) in &groups {
                                if let Some(name) = name {
                                    ui.separator();
                                    ui.label(fonts::caption(name).color(t.muted));
                                }
                                for item in tools {
                                    let label = item.label.clone();
                                    let row = ui
                                        .selectable_label(
                                            item.armed,
                                            fonts::text(Role::Body, label.clone()),
                                        )
                                        .on_hover_text(&item.tip);
                                    if row.clicked() {
                                        action = Some(item.act);
                                        ui.close();
                                    }
                                    row.named(&label);
                                }
                            }
                        });
                });
            }
            let options_w = right_w - hint_w;
            if let Some(hint) = &strip_hint {
                self.toolbar_strip_hint(ui, &t, hint, options_w);
            }
            if pcb {
                self.toolbar_options(ui, &t);
            } else if main_open_on {
                self.toolbar_main_open(ui, &t);
            }
        };
        if shell_rtl {
            ui.with_layout(shell_layout::start_aligned_layout(true), paint_row);
        } else {
            ui.horizontal_centered(paint_row);
        }
        if let Some(act) = action {
            self.toolbar_apply(act);
        }
    }

    /// The contextual tool hint at the trailing edge of the strip before route options.
    ///
    /// # Rules
    /// - Truncates with an ellipsis past [`TOOLBAR_HINT_MAX`]; hover shows the full line.
    /// - Width is reserved in `toolbar_row` so tools still fit or fall into More.
    /// - Under right to left, the hint sits on the left so it does not cover the tools.
    fn toolbar_strip_hint(&self, ui: &mut egui::Ui, t: &Tokens, hint: &str, reserve_options: f32) {
        let bar = ui.max_rect();
        let gutter = Self::PAGE_GUTTER;
        let hint_rect = if self.shell_rtl {
            let left = bar.left() + gutter + reserve_options;
            let width = TOOLBAR_HINT_MAX.min((bar.right() - left).max(0.0));
            Rect::from_min_max(pos2(left, bar.top()), pos2(left + width, bar.bottom()))
        } else {
            let right = bar.right() - gutter - reserve_options;
            let width = TOOLBAR_HINT_MAX.min((right - bar.left()).max(0.0));
            Rect::from_min_max(pos2(right - width, bar.top()), pos2(right, bar.bottom()))
        };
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
        ui.with_layout(shell_layout::end_aligned_layout(self.shell_rtl), |ui| {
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
                .named(&t!("toolbar.width"))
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

#[cfg(test)]
fn toolbar_more_reserve_width_label_estimate(ui: &egui::Ui) -> f32 {
    let more_label = t!("toolbar.more");
    2.0 * PAD + label_width(ui, &more_label) + 16.0 + 8.0
}

#[cfg(test)]
mod more_overflow {
    use super::toolbar_more_reserve_width;
    use crate::ui_kit::button::{self, Kind, Size};
    use pcbcraft_text::t;

    fn run_ui<T>(f: impl FnOnce(&mut egui::Ui) -> T) -> Result<T, String> {
        let ctx = egui::Context::default();
        crate::fonts::install(&ctx);
        let mut out = None;
        let mut f = Some(f);
        let mut full = ctx.run_ui(egui::RawInput::default(), |root| {
            egui::CentralPanel::default().show(root, |ui| {
                if let Some(f) = f.take() {
                    out = Some(f(ui));
                }
            });
        });
        full.textures_delta.clear();
        out.ok_or_else(|| "the frame did not run".to_owned())
    }

    #[test]
    fn two_reserve_width_calculations_are_compared_and_difference_documented() -> Result<(), String>
    {
        let (measured, legacy, painted) = run_ui(|ui| {
            let more_label = t!("toolbar.more");
            let look = button::Look {
                kind: Kind::Ghost,
                size: Size::Normal,
                icon: None,
                label: &more_label,
            };
            let painted = button::measure(ui, &look).x + 16.0;
            (
                toolbar_more_reserve_width(ui),
                super::toolbar_more_reserve_width_label_estimate(ui),
                painted,
            )
        })?;
        let delta = measured - legacy;
        assert!(
            measured > legacy,
            "shared reserve {measured:.2} must exceed legacy label estimate {legacy:.2} (delta {delta:.2})"
        );
        let gap = measured - painted;
        assert!(
            (gap - 8.0).abs() < 0.05,
            "shared reserve {measured:.2} must trail painted More width {painted:.2} by 8pt (gap {gap:.2})"
        );
        Ok(())
    }

    #[test]
    fn toolbar_row_uses_toolbar_more_reserve_width() {
        let src = include_str!("toolbar.rs");
        let body = src
            .split("pub(crate) fn toolbar_row")
            .nth(1)
            .and_then(|rest| rest.split("\n    fn ").next())
            .unwrap_or("");
        assert!(
            body.contains("toolbar_more_reserve_width(ui)"),
            "toolbar_row must reserve More width through toolbar_more_reserve_width"
        );
        assert!(
            !body.contains("label_width(ui, &more_label)"),
            "toolbar_row must not use the inline label estimate for More"
        );
    }

    #[test]
    fn layout_and_analyze_toolbars_share_the_more_overflow_helper() {
        let toolbar = include_str!("toolbar.rs");
        let analyze = include_str!("analyze/mod.rs");
        let toolbar_src = toolbar.split("\n#[cfg(test)]").next().unwrap_or(toolbar);
        let analyze_src = analyze.split("\n#[cfg(test)]").next().unwrap_or(analyze);
        assert!(
            toolbar_src.contains("pub(crate) fn toolbar_more_overflow"),
            "toolbar.rs defines toolbar_more_overflow"
        );
        assert_eq!(
            toolbar_src.matches("toolbar_more_overflow(").count(),
            2,
            "toolbar.rs defines and calls toolbar_more_overflow once"
        );
        assert_eq!(
            analyze_src.matches("toolbar_more_overflow(").count(),
            1,
            "analyze/mod.rs calls toolbar_more_overflow once"
        );
        assert!(
            !analyze_src.contains("(kit_icons::CHEVRON_DOWN.0)(ui.painter()"),
            "analyze must not paint its own More chevron"
        );
    }
}
