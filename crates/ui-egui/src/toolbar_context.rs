//! Which Layout tools the tool bar shows: the context read from the armed tool,
//! the selection and the drawing layer, and the layer a tool needs when picked.
//!
//! Context: `toolbar.rs` draws the row. A tool outside the context is not on the
//! row; it waits in More and in the command search, and picking it (or its key)
//! moves the drawing layer to one that can take it.
//! Local rules: this file reads the document and never changes it; the only
//! state it writes is the drawing target, through `App::set_target`.
//!
//! # Dependencies
//! - crates/ui-egui/src/draw_target.rs (`Target`, `Side`)
//! - crates/ui-egui/src/selection.rs (`Selection`)

use crate::draw_target::{Side, Target};
use crate::selection::Selection;
use crate::{App, DrawShape, Tool};
use pcbcraft_doc::{Id, Layer};

/// The kind of work the Layout tool bar is set up for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ToolContext {
    /// Tracks, vias, pours, keepouts and pads.
    Copper,
    /// Silkscreen, mask and a person's own drawing layers.
    Drawing,
    /// The board shape and the holes cut through it.
    Board,
    /// Parts and the marks an assembly machine reads.
    Placement,
    /// Paste follows the pads, so nothing is drawn by hand.
    Paste,
}

/// Whether `shape` can be drawn on `target`.
fn can_hold(target: Target, shape: DrawShape) -> bool {
    match target {
        Target::Silk(_) | Target::User(_) => true,
        Target::Copper(_) | Target::Mask(_) | Target::Edge => shape != DrawShape::Words,
        Target::Paste(_) => false,
    }
}

/// The context a drawing layer stands for.
fn of_target(target: Target) -> ToolContext {
    match target {
        Target::Copper(_) => ToolContext::Copper,
        Target::Silk(_) | Target::Mask(_) | Target::User(_) => ToolContext::Drawing,
        Target::Edge => ToolContext::Board,
        Target::Paste(_) => ToolContext::Paste,
    }
}

fn side_of(layer: Layer) -> Side {
    if layer == Layer::Front {
        Side::Top
    } else {
        Side::Bottom
    }
}

impl App {
    /// The context and drawing layer the selected object calls for, if it is one
    /// object or a parts row. A picked layer row is read from the target instead.
    fn selection_context(&self) -> Option<(ToolContext, Option<Target>)> {
        let id: Id = match &self.subject {
            Selection::Object(id) => *id,
            Selection::Net(_) => return Some((ToolContext::Copper, None)),
            Selection::Row(key) | Selection::Sublayer(key) => {
                let parts = key.split('/').any(|part| part == "components");
                return parts.then_some((ToolContext::Placement, None));
            }
            _ => return None,
        };
        let board = &self.project.board;
        let part = self
            .project
            .footprint(id)
            .map(|f| f.component)
            .unwrap_or(id);
        if let Some(component) = self.project.component(part) {
            let context = if component.is_bare_pad() {
                ToolContext::Copper
            } else {
                ToolContext::Placement
            };
            return Some((context, None));
        }
        if board.fiducials.iter().any(|f| f.id == id) {
            return Some((ToolContext::Placement, None));
        }
        if board.holes.iter().any(|h| h.id == id) || board.cutouts.iter().any(|c| c.id == id) {
            return Some((ToolContext::Board, None));
        }
        if board.tracks.iter().any(|t| t.id == id)
            || board.vias.iter().any(|v| v.id == id)
            || board.zones.iter().any(|z| z.id == id)
        {
            return Some((ToolContext::Copper, None));
        }
        if let Some(text) = board.texts.iter().find(|t| t.id == id) {
            let target = Target::Silk(side_of(text.layer));
            return Some((ToolContext::Drawing, Some(target)));
        }
        let graphic = self
            .project
            .graphics
            .iter()
            .find(|g| g.id == id && g.layer == "board")?;
        let target = match graphic.sublayer.as_str() {
            "B.SilkS" => Target::Silk(Side::Bottom),
            "F.Mask" => Target::Mask(Side::Top),
            "B.Mask" => Target::Mask(Side::Bottom),
            _ => Target::Silk(Side::Top),
        };
        Some((ToolContext::Drawing, Some(target)))
    }

    /// The drawing layer the bar is set up for: the selected drawing's own layer,
    /// else the one picked in the Layers tree.
    pub(crate) fn context_target(&self) -> Target {
        self.selection_context()
            .and_then(|(_, target)| target)
            .unwrap_or_else(|| self.current_target())
    }

    /// What the Layout tool bar is set up for. An armed tool decides first, then
    /// the selected object, then the drawing layer.
    pub(crate) fn tool_context(&self) -> ToolContext {
        match self.tool {
            Tool::Route(_) if self.selection_is_part() => ToolContext::Placement,
            Tool::Route(_) | Tool::Via | Tool::Keepout | Tool::Pad | Tool::Probe => {
                ToolContext::Copper
            }
            Tool::Cutout | Tool::Hole => ToolContext::Board,
            Tool::Fiducial | Tool::Place(_) | Tool::LibraryPlace(..) | Tool::CustomPlace(..) => {
                ToolContext::Placement
            }
            Tool::DrawLayer => of_target(self.current_target()),
            _ => match self.selection_context() {
                Some((context, _)) => context,
                None => of_target(self.current_target()),
            },
        }
    }

    fn selection_is_part(&self) -> bool {
        matches!(self.selection_context(), Some((ToolContext::Placement, _)))
    }

    /// Point the drawing layer at `wanted`, or at the silkscreen of the same
    /// side when `wanted` cannot take the shape.
    pub(crate) fn aim_drawing(&mut self, wanted: Target, shape: DrawShape) {
        let target = if can_hold(wanted, shape) {
            wanted
        } else {
            Target::Silk(match wanted {
                Target::Mask(side) | Target::Paste(side) | Target::Silk(side) => side,
                _ => side_of(self.route_layer),
            })
        };
        if target != self.current_target() {
            self.set_target(target);
        }
    }

    /// When a tool has just been armed, by any route, move the drawing layer to
    /// one it works on.
    ///
    /// Why: a key or a menu row must switch to the right layer, not fail on the
    /// click that follows.
    pub(crate) fn follow_armed_tool(&mut self) {
        let now = (std::mem::discriminant(&self.tool), self.art_shape);
        if self.tool_seen == Some(now) {
            return;
        }
        self.tool_seen = Some(now);
        match self.tool {
            Tool::Route(_) | Tool::Via | Tool::Keepout | Tool::Pad => {
                if !matches!(self.current_target(), Target::Copper(_)) {
                    self.set_target(Target::Copper(self.route_layer));
                }
            }
            Tool::DrawLayer => self.aim_drawing(self.current_target(), self.art_shape),
            _ => {}
        }
    }
}
