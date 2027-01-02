//! What a pad or pin maps to: its label on the board, its hover card, the pin
//! table in Properties and the light shared by a pad and its schematic pin.
//!
//! # Rules
//! - A label is drawn inside its own pad, along the long side. It is left out
//!   when it would be smaller than `MIN_NUMBER_POINTS` or would cover another.
//! - Pin names and nets come from the design. A pin with no name shows none.
//! - A picked pin stays lit until another part is picked, a click lands away
//!   from any pin or Esc is pressed, so it follows across tabs and pages.
//!
//! # Dependencies
//! - crates/ui-egui/src/canvas.rs (`paint_board`, `paint_schematic`)
//! - crates/ui-egui/src/properties.rs (`part_properties`)
//! - crates/engine/src/pin_map.rs (`pin_map_detail`)
//!
//! # Do not
//! - Size a pad label from the zoom alone; the pad decides how large it can be.
use super::*;
use crate::canvas::text_style::{TextRole, points_mm};
use crate::fonts::{self, Role};
use crate::theme;
use crate::ui_kit::section::section;
use egui::{Pos2, Stroke, Vec2, epaint::TextShape};
use pcbcraft_doc::Component;
use pcbcraft_doc::firmware_design::load_firmware_context;

/// The smallest point size a pad number is drawn at.
pub(crate) const MIN_NUMBER_POINTS: f32 = 6.0;
/// The smallest point size at which a pad also carries its pin name and net.
pub(crate) const MIN_DETAIL_POINTS: f32 = 8.0;

/// One pin, addressed the same way from the board and the schematic.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PinFocus {
    pub(crate) component: Id,
    pub(crate) number: String,
}

/// What one pin or pad number maps to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PinInfo {
    pub(crate) number: String,
    /// Empty when the part data carries no name beyond the number.
    pub(crate) name: String,
    pub(crate) net: Option<String>,
    electrical_type: String,
}

/// The pin `number` of `component`, falling back to the pad for its net.
pub(crate) fn pin_info(
    project: &Project,
    component: Id,
    number: &str,
    pad_net: Option<Id>,
) -> PinInfo {
    let pin = project
        .component(component)
        .and_then(|c| c.pins.iter().find(|p| p.number == number));
    let name = pin
        .map(|p| p.name.as_str())
        .filter(|name| *name != number && *name != "~")
        .unwrap_or_default();
    PinInfo {
        number: number.to_owned(),
        name: name.to_owned(),
        net: pad_net
            .or_else(|| pin.and_then(|p| p.net))
            .map(|net| project.net_name(net).to_owned()),
        electrical_type: pin.map(|p| p.electrical_type.clone()).unwrap_or_default(),
    }
}

/// Every pin of a part, then any pad number with no pin, in number order.
pub(crate) fn pin_rows(project: &Project, c: &Component) -> Vec<PinInfo> {
    let mut numbers: Vec<(&str, Option<Id>)> =
        c.pins.iter().map(|p| (p.number.as_str(), p.net)).collect();
    for f in project
        .board
        .footprints
        .iter()
        .filter(|f| f.component == c.id)
    {
        for pad in &f.pads {
            if !pad.number.is_empty() && numbers.iter().all(|(n, _)| *n != pad.number) {
                numbers.push((&pad.number, pad.net));
            }
        }
    }
    numbers.sort_by_key(|(n, _)| (n.parse::<u64>().unwrap_or(u64::MAX), n.to_string()));
    numbers.dedup_by_key(|(n, _)| *n);
    numbers
        .into_iter()
        .map(|(number, net)| pin_info(project, c.id, number, net))
        .collect()
}

/// The net assigned to the board pad `number` on `component`, if any.
fn board_pad_net(project: &Project, component: Id, number: &str) -> Option<Id> {
    project
        .board
        .footprints
        .iter()
        .filter(|f| f.component == component)
        .flat_map(|f| f.pads.iter())
        .find(|pad| pad.number == number)
        .and_then(|pad| pad.net)
}

/// What the pin hover card shows for `number` on `component` in the current tab.
pub(crate) fn hover_info(project: &Project, tab: Tab, component: Id, number: &str) -> PinInfo {
    let pad_net = if tab == Tab::Pcb {
        board_pad_net(project, component, number)
    } else {
        None
    };
    pin_info(project, component, number, pad_net)
}

fn type_words(electrical_type: &str) -> String {
    match electrical_type {
        "passive" => t!("props.pin_type.passive"),
        "input" => t!("props.pin_type.input"),
        "output" => t!("props.pin_type.output"),
        "bidirectional" => t!("props.pin_type.bidirectional"),
        "tri_state" => t!("props.pin_type.tri_state"),
        "power_in" => t!("props.pin_type.power_in"),
        "power_out" => t!("props.pin_type.power_out"),
        "open_collector" => t!("props.pin_type.open_collector"),
        "open_emitter" => t!("props.pin_type.open_emitter"),
        "no_connect" => t!("props.pin_type.no_connect"),
        other => other.to_owned(),
    }
}

/// The room a label has on screen: a centre, the direction text runs in and
/// the space along and across it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PadBox {
    pub(crate) center: Pos2,
    pub(crate) along: Vec2,
    pub(crate) long: f32,
    pub(crate) short: f32,
}

impl PadBox {
    /// The smallest rectangle round a screen outline, with its long side as the
    /// reading direction. Text reads left to right, or bottom to top.
    pub(crate) fn of(outline: &[Pos2]) -> Option<Self> {
        let first = *outline.first()?;
        let span = |axis: Vec2| {
            outline.iter().fold((f32::MAX, f32::MIN), |(low, high), p| {
                let v = (*p - first).dot(axis);
                (low.min(v), high.max(v))
            })
        };
        let measure = |along: Vec2| {
            let (a, b) = (span(along), span(along.rot90()));
            let center = first + along * ((a.0 + a.1) / 2.0) + along.rot90() * ((b.0 + b.1) / 2.0);
            Self {
                center,
                along,
                long: a.1 - a.0,
                short: b.1 - b.0,
            }
        };
        let mut best = measure(Vec2::X);
        let edges = outline.iter().zip(outline.iter().cycle().skip(1));
        for (a, b) in edges {
            let edge = *b - *a;
            if edge.length() > 0.5 {
                let next = measure(edge.normalized());
                if next.long * next.short < best.long * best.short * 0.98 {
                    best = next;
                }
            }
        }
        if best.short > best.long {
            best = measure(best.along.rot90());
        }
        // A square or round pad reads level.
        if best.long < best.short * 1.15 {
            let level = measure(Vec2::X);
            best = if level.long.max(level.short) <= best.long * 1.15 {
                Self {
                    long: level.long.min(level.short),
                    short: level.long.min(level.short),
                    ..level
                }
            } else {
                best
            };
        }
        if best.along.x < -0.01 || (best.along.x < 0.01 && best.along.y > 0.0) {
            best.along = -best.along;
        }
        // Rounded ends and corners take room that text cannot use.
        if outline.len() > 6 {
            best.long *= 0.92;
            best.short *= 0.95;
        }
        Some(best)
    }

    fn corners(&self, width: f32, height: f32) -> [Pos2; 4] {
        let (u, v) = (
            self.along * (width / 2.0),
            self.along.rot90() * (height / 2.0),
        );
        [
            self.center - u - v,
            self.center + u - v,
            self.center + u + v,
            self.center - u + v,
        ]
    }
}

/// True when two turned rectangles share any area.
fn covers(a: &[Pos2; 4], b: &[Pos2; 4]) -> bool {
    let apart = |of: &[Pos2; 4]| {
        of.iter().zip(of.iter().cycle().skip(1)).any(|(p, q)| {
            let axis = (*q - *p).rot90();
            let range = |shape: &[Pos2; 4]| {
                shape.iter().fold((f32::MAX, f32::MIN), |(low, high), c| {
                    let v = c.to_vec2().dot(axis);
                    (low.min(v), high.max(v))
                })
            };
            let (x, y) = (range(a), range(b));
            x.1 <= y.0 || y.1 <= x.0
        })
    };
    !(apart(a) || apart(b))
}

/// The lines of one label and the point size they are drawn at.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Fit {
    pub(crate) lines: Vec<String>,
    pub(crate) points: f32,
}

/// Width of one fixed-width character and height of one line, per point size.
const CHAR_WIDTH: f32 = 0.62;
const LINE_HEIGHT: f32 = 1.15;

impl Fit {
    fn size(&self) -> Vec2 {
        let chars = self
            .lines
            .iter()
            .map(|line| line.chars().count())
            .max()
            .unwrap_or(0);
        Vec2::new(
            chars as f32 * CHAR_WIDTH * self.points,
            self.lines.len() as f32 * LINE_HEIGHT * self.points,
        )
    }

    /// The fullest of the texts that stays readable inside `room`.
    ///
    /// `parts` come most important first. More of them are tried first, stacked
    /// and then on one line; the first alone is the last resort.
    pub(crate) fn choose(parts: &[String], room: PadBox, most: f32) -> Option<Self> {
        for count in (1..=parts.len()).rev() {
            let kept = parts.get(..count)?;
            let layouts = if count == 1 {
                vec![kept.to_vec()]
            } else {
                vec![kept.to_vec(), vec![kept.join(" ")]]
            };
            let least = if count == 1 {
                MIN_NUMBER_POINTS
            } else {
                MIN_DETAIL_POINTS
            };
            let best = layouts
                .into_iter()
                .map(|lines| {
                    let mut fit = Self { lines, points: 1.0 };
                    let unit = fit.size();
                    fit.points = (room.long * 0.92 / unit.x)
                        .min(room.short * 0.96 / unit.y)
                        .min(most);
                    fit
                })
                .max_by(|a, b| a.points.total_cmp(&b.points));
            if let Some(fit) = best
                && fit.points >= least
            {
                return Some(fit);
            }
        }
        None
    }
}

/// A label waiting for every pad to be painted.
pub(crate) struct PadLabel {
    pub(crate) room: PadBox,
    pub(crate) parts: Vec<String>,
    pub(crate) color: egui::Color32,
    /// True on the side of the board facing the viewer.
    pub(crate) near: bool,
}

/// Draw the labels, the viewer's side first, leaving out any that would cover
/// one already drawn.
pub(crate) fn paint_pad_labels(painter: &egui::Painter, mut labels: Vec<PadLabel>, zoom: f32) {
    labels.sort_by_key(|label| !label.near);
    let mut taken: Vec<[Pos2; 4]> = Vec::new();
    let clip = painter.clip_rect().expand(64.0);
    for label in labels {
        if !clip.contains(label.room.center) {
            continue;
        }
        let most = points_mm(TextRole::PadLabel.mm(), zoom);
        let Some(fit) = Fit::choose(&label.parts, label.room, most) else {
            continue;
        };
        let size = fit.size();
        let room = label.room.corners(size.x, size.y);
        if taken.iter().any(|other| covers(&room, other)) {
            continue;
        }
        taken.push(room);
        let step = fit.points * LINE_HEIGHT;
        // Where the next line goes: below level text, right of upright text.
        let down = Vec2::new(-label.room.along.y, label.room.along.x);
        let angle = label.room.along.angle();
        let middle = (fit.lines.len() as f32 - 1.0) / 2.0;
        for (i, line) in fit.lines.into_iter().enumerate() {
            let at = label.room.center + down * ((i as f32 - middle) * step);
            let galley = painter.layout_no_wrap(line, fonts::scaled(true, fit.points), label.color);
            painter.add(
                TextShape::new(at - galley.size() / 2.0, galley, label.color)
                    .with_angle_and_anchor(angle, egui::Align2::CENTER_CENTER),
            );
        }
    }
}

impl App {
    /// The words a pad label may carry, most important first.
    pub(crate) fn pad_label_parts(&self, info: &PinInfo) -> Vec<String> {
        let net = info.net.clone().unwrap_or_default();
        let parts = match self.preferences.pad_labels {
            PadLabels::Off => vec![],
            PadLabels::Number => vec![info.number.clone(), info.name.clone(), net],
            PadLabels::Net => vec![net],
        };
        let mut kept: Vec<String> = Vec::new();
        for part in parts {
            if !part.is_empty() && !kept.contains(&part) {
                kept.push(part);
            }
        }
        kept
    }

    /// True when `component` pin `number` is under the pointer or was picked.
    pub(crate) fn pin_lit(&self, component: Id, number: &str) -> bool {
        [&self.pin_hover, &self.pin_focus]
            .into_iter()
            .flatten()
            .any(|pin| pin.component == component && pin.number == number)
    }

    fn part_selected(&self, component: Id) -> bool {
        self.selected.is_some_and(|id| {
            id == component
                || self
                    .project
                    .footprint(id)
                    .is_some_and(|f| f.component == component)
        })
    }

    /// The pad or pin under `pos` on the canvas in view.
    pub(crate) fn pin_under(&self, pos: Point, zoom: f32) -> Option<PinFocus> {
        match self.tab {
            Tab::Schematic => self.pick_pin(pos, zoom).map(|pin| PinFocus {
                component: pin.component,
                number: pin.pin,
            }),
            Tab::Pcb => {
                let (id, number) = self.pick_pad(pos, zoom)?;
                Some(PinFocus {
                    component: self.project.footprint(id)?.component,
                    number,
                })
            }
            _ => None,
        }
    }

    /// Selecting, and the track or wire a press on a pad or pin starts.
    fn tool_reads_pins(&self) -> bool {
        matches!(
            self.tool,
            Tool::Select | Tool::Move | Tool::Route(_) | Tool::Wire(_)
        )
    }

    /// A plain click on a pad or pin picks it and selects its part, so
    /// Properties lists the pins; a click elsewhere lets it go.
    pub(crate) fn focus_pin_at(&mut self, pos: Point, zoom: f32) {
        if !self.tool_reads_pins() {
            return;
        }
        self.pin_focus = self.pin_under(pos, zoom);
        let Some(pin) = &self.pin_focus else { return };
        let part = if self.tab == Tab::Pcb {
            self.pick_pad(pos, zoom).map(|(footprint, _)| footprint)
        } else {
            Some(pin.component)
        };
        if self.selected != part {
            self.select(part);
        }
    }

    /// Follow the pointer: light the pin under it and say what it maps to.
    pub(crate) fn hover_pin(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        at: Option<(Point, f32)>,
    ) {
        self.pin_hover = None;
        // Picking another part lets the pin go, and so does Esc. A page change
        // only clears the selection, so the pin stays lit on its new page.
        if ui.input(|i| i.key_pressed(egui::Key::Escape))
            || self
                .pin_focus
                .as_ref()
                .is_some_and(|pin| self.selected.is_some() && !self.part_selected(pin.component))
        {
            self.pin_focus = None;
        }
        if !self.tool_reads_pins() || response.dragged() {
            return;
        }
        let Some((pos, zoom)) = at else { return };
        self.pin_hover = self.pin_under(pos, zoom);
        let Some(pin) = &self.pin_hover else { return };
        let Some(c) = self.project.component(pin.component) else {
            return;
        };
        let info = hover_info(&self.project, self.tab, pin.component, &pin.number);
        let none = t!("props.pin_unassigned");
        let lines = [
            t!(
                "pin_info.title",
                reference = c.reference.as_str(),
                number = info.number.as_str()
            ),
            t!(
                "pin_info.name",
                name = if info.name.is_empty() {
                    t!("pin_info.no_name")
                } else {
                    info.name.clone()
                }
            ),
            t!("pin_info.net", net = info.net.clone().unwrap_or(none)),
        ];
        egui::Tooltip::always_open(
            ui.ctx().clone(),
            response.layer_id,
            egui::Id::new("pin-card"),
            egui::PopupAnchor::Pointer,
        )
        .gap(14.0)
        .show(|ui| {
            for line in lines {
                ui.label(line);
            }
        });
    }

    /// A ring round the lit pad on the board, or the lit pin on the sheet.
    pub(crate) fn paint_lit_pins(&self, painter: &egui::Painter, rect: egui::Rect, camera: Camera) {
        if self.pin_hover.is_none() && self.pin_focus.is_none() {
            return;
        }
        // Light over dark, so the ring shows on copper, mask and bare board.
        let art = self.art();
        let rings = [Stroke::new(6.0, art.bg), Stroke::new(2.5, art.silk)];
        if self.tab == Tab::Pcb {
            for f in &self.project.board.footprints {
                if !self.part_pads_shown(f) {
                    continue;
                }
                for pad in f
                    .pads
                    .iter()
                    .filter(|p| self.pin_lit(f.component, &p.number))
                {
                    let middle = camera.screen(f.pad_world_position(pad), rect);
                    let outline: Vec<Pos2> = pad
                        .outline_points()
                        .into_iter()
                        .map(|p| camera.screen(f.place(p), rect))
                        .map(|p| p + (p - middle).normalized() * 4.0)
                        .collect();
                    for ring in rings {
                        painter.add(egui::Shape::closed_line(outline.clone(), ring));
                    }
                }
            }
        } else if self.tab == Tab::Schematic {
            let page = self.schematic_page();
            let sheet = self.sheet_view();
            for c in sheet
                .components
                .iter()
                .filter(|c| crate::page_scope::in_view(&sheet, page, c.sheet))
                .filter(|c| !self.sheet_row_hidden(c.id))
            {
                for view in c.schematic_views() {
                    for pin in view.pins.iter().filter(|p| self.pin_lit(c.id, &p.number)) {
                        if let Some(at) = view.pin_position(&pin.number) {
                            for ring in rings {
                                painter.circle_stroke(camera.screen(at, rect), 8.0, ring);
                            }
                        }
                    }
                }
            }
        }
    }

    /// Pin, name, function and net of every pin; a row lights its pad.
    pub(crate) fn pin_table_section(&mut self, ui: &mut egui::Ui, c: &Component) {
        let rows = pin_rows(&self.project, c);
        let functions = load_firmware_context(&self.project)
            .ok()
            .filter(|ctx| ctx.mcu_component.id == c.id)
            .and_then(|_| pcbcraft_engine::pin_map_detail(&self.project).ok())
            .map(|detail| detail.rows)
            .unwrap_or_default();
        let t = theme::tokens(ui.ctx());
        let mut picked = None;
        section(ui, "pins", &t!("props.pins"), &t!("props.pins.tip"), |ui| {
            // Grid cells never wrap, so long pin and net names would push the whole aside
            // wider. The table scrolls sideways instead.
            egui::ScrollArea::horizontal()
                .id_salt("part-pin-table-scroll")
                .show(ui, |ui| {
                    egui::Grid::new("part-pin-table")
                        .num_columns(4)
                        .spacing([10.0, 6.0])
                        .show(ui, |ui| {
                            for head in [
                                t!("props.pins.col_pin"),
                                t!("props.pins.col_name"),
                                t!("props.pins.col_function"),
                                t!("props.pins.col_net"),
                            ] {
                                ui.label(fonts::section_caption(head).color(t.muted));
                            }
                            ui.end_row();
                            for row in &rows {
                                let lit = self.pin_lit(c.id, &row.number);
                                let function = functions
                                    .iter()
                                    .find(|f| f.pin == row.number && !f.function.is_empty())
                                    .map(|f| f.function.clone())
                                    .unwrap_or_else(|| type_words(&row.electrical_type));
                                let net = row
                                    .net
                                    .clone()
                                    .unwrap_or_else(|| t!("props.pin_unassigned"));
                                let tip = t!("props.pins.row.tip", number = row.number.as_str());
                                let response = ui
                                    .selectable_label(lit, fonts::mono(&row.number))
                                    .on_hover_text(tip);
                                let name = t!("props.pins.row.name", number = row.number.as_str());
                                crate::a11y::name_control(&response, &name, Some(lit));
                                if response.clicked() {
                                    picked = Some(row.number.clone());
                                }
                                ui.label(fonts::text(Role::Body, &row.name).color(t.text));
                                ui.label(fonts::text(Role::Body, function).color(t.muted));
                                ui.label(fonts::text(Role::Body, net).color(t.text));
                                ui.end_row();
                            }
                        });
                });
        });
        if let Some(number) = picked {
            self.pin_focus = Some(PinFocus {
                component: c.id,
                number,
            });
        }
    }
}

#[cfg(test)]
#[path = "pad_info_tests.rs"]
mod tests;
