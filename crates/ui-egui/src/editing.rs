//! Everyday editing gestures on the canvas: picking several objects at once
//! (drag box, shift-click), the measure tool, the text
//! clipboard shortcuts and track cleanup. Everything here is reachable by
//! direct manipulation and calls the typed engine commands underneath.

use super::*;
use egui::Pos2;

/// The most objects one selection may hold; matches the clipboard command.
pub(super) const MAX_SELECTED: usize = 64;
/// Distance, in screen points, within which a measure click snaps to a hole,
/// pad, via or part centre.
const MEASURE_SNAP: f64 = 10.0;
/// How far each repeated paste steps away from the copied objects, in mm.
const PASTE_STEP: f64 = 5.0;
/// One arrow-key nudge step on the design grid, in mm.
const NUDGE_STEP: f64 = 0.5;

/// Everything the editing gestures remember between frames.
#[derive(Default)]
pub(super) struct EditState {
    /// Selected objects besides the primary one (`App::selected`).
    pub extra: Vec<Id>,
    /// The Import, Save as and Export dialog (see file_dialogs.rs).
    pub dialog: crate::file_dialogs::DialogState,
    pub box_from: Option<Point>,
    pub box_to: Option<Point>,
    pub box_extend: bool,
    /// The measure tool: first point, then the second once it is clicked.
    pub measure: Option<(Point, Option<Point>)>,
    /// The last text copied, kept so Paste works inside one window even when
    /// the system clipboard is out of reach.
    pub clip: Option<String>,
    /// What was selected when the clip was taken, to select the copies.
    pub clip_sources: Vec<Id>,
    pub pastes: u32,
    /// The array dialog (see arrange.rs).
    pub arrange: crate::arrange::ArrangeState,
    /// The Round corners dialog (see track_round_ui.rs).
    pub round: crate::track_round_ui::RoundState,
    /// Centre of the objects when they were copied; Paste from the menu moves
    /// the copies from here to where the menu was opened.
    pub clip_origin: Option<Point>,
    /// Where the right-click menu was opened, in world millimetres.
    pub menu_at: Option<Point>,
    /// A press that is turning into a drag; see `canvas/gestures.rs`.
    pub press: Option<crate::canvas::gestures::Press>,
    /// What the pointer hovers and what a click there will do.
    pub hover: Option<crate::canvas::gestures::Hover>,
    /// Modifier actions held this frame for the active tool.
    pub live: crate::tool_modifiers::ActionSet,
    /// The status hint for the hovered target and held keys.
    pub hint: String,
    /// Where the last plain canvas click landed and what it selected; a click
    /// there again goes deeper only while that same object stays selected.
    pub last_click: Option<(Point, Id)>,
    /// The rename-a-net prompt, open after a double-click on a net label.
    pub rename: Option<crate::canvas::gestures::Rename>,
    /// The net name or power symbol the armed Label or Power tool will place.
    pub label: crate::wire_canvas::LabelDraft,
    /// Member ids reused for the rest of a drag after the one-at-a-time move
    /// fallback runs once.
    pub drag_move_members: Option<(u64, Id, Vec<Id>)>,
    /// How often the move fallback ran; tests read this counter.
    #[cfg(test)]
    pub selection_move_fallbacks: std::cell::Cell<u32>,
}

/// Distance, dx, dy and angle between two points, as one plain sentence.
/// The angle counts anticlockwise on screen: `up` is the board view, where
/// world +y points up; the schematic runs y down and turns the sign.
pub(super) fn measure_text(a: Point, b: Point, up: bool) -> String {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let distance = (dx * dx + dy * dy).sqrt();
    let angle = (if up { dy } else { -dy }).atan2(dx).to_degrees();
    format!("Distance {distance:.2} mm · dx {dx:.2} · dy {dy:.2} · angle {angle:.1}°")
}

fn bounds_of_points(points: &[Point]) -> Option<(Point, Point)> {
    let first = points.first()?;
    let mut lo = *first;
    let mut hi = *first;
    for p in points {
        lo = Point::new(lo.x.min(p.x), lo.y.min(p.y));
        hi = Point::new(hi.x.max(p.x), hi.y.max(p.y));
    }
    Some((lo, hi))
}

fn around(center: Point, reach: f64) -> (Point, Point) {
    (
        Point::new(center.x - reach, center.y - reach),
        Point::new(center.x + reach, center.y + reach),
    )
}

/// The largest distance from the origin of a set of local drawing points.
fn reach_of(points: &[Point]) -> f64 {
    points
        .iter()
        .map(|p| (p.x * p.x + p.y * p.y).sqrt())
        .fold(1.0_f64, f64::max)
}

/// The most of `set` that previews as one batch, and why the rest was left
/// out. Members that can only move as a group stay together.
fn accepted_together(
    session: &pcbcraft_engine::Session,
    mut set: Vec<pcbcraft_engine::Command>,
) -> (Vec<pcbcraft_engine::Command>, Option<String>) {
    let mut dropped = Vec::new();
    let mut why = None;
    while let Err(err) = session.preview(&set) {
        why.get_or_insert_with(|| err.to_string());
        let fits_without = |k: usize| {
            let mut trial = set.clone();
            trial.remove(k);
            session.preview(&trial).is_ok()
        };
        // With several refusing members no single removal is enough, so the one
        // that ends the first refused prefix goes.
        let Some(at) = (0..set.len())
            .find(|&k| fits_without(k))
            .or_else(|| (0..set.len()).find(|&k| session.preview(&set[..=k]).is_err()))
        else {
            break;
        };
        dropped.push(set.remove(at));
    }
    // A prefix may have ended on a member whose partner had not been added.
    if dropped.len() > 1 {
        for command in dropped {
            set.push(command);
            if session.preview(&set).is_err() {
                set.pop();
            }
        }
    }
    (set, why)
}

/// Object id carried by a move or nudge command.
fn command_object_id(command: &pcbcraft_engine::Command) -> Option<Id> {
    command
        .params
        .get("id")
        .and_then(|value| serde_json::from_value(value.clone()).ok())
}

/// Add tail moves after `commands`, retrying any that failed once partners are
/// already in the batch.
fn append_tail_moves(
    session: &pcbcraft_engine::Session,
    mut commands: Vec<pcbcraft_engine::Command>,
    tail: Vec<pcbcraft_engine::Command>,
    refused: &mut Option<String>,
) -> Vec<pcbcraft_engine::Command> {
    let mut held = Vec::new();
    for candidate in tail {
        let mut trial = commands.clone();
        trial.push(candidate.clone());
        match session.preview(&trial) {
            Ok(_) => commands.push(candidate),
            Err(err) => {
                if refused.is_none() {
                    *refused = Some(err.to_string());
                }
                held.push(candidate);
            }
        }
    }
    for candidate in held {
        let mut trial = commands.clone();
        trial.push(candidate.clone());
        if session.preview(&trial).is_ok() {
            commands.push(candidate);
        }
    }
    commands
}

impl App {
    /// Every selected object, the primary one first, at most `MAX_SELECTED`.
    pub(super) fn selection(&self) -> Vec<Id> {
        let mut ids: Vec<Id> = vec![];
        for id in self.selected.iter().chain(self.edit.extra.iter()) {
            if !ids.contains(id) && ids.len() < MAX_SELECTED {
                ids.push(*id);
            }
        }
        ids
    }

    /// True when the Layers tree has not locked the layer `id` sits on, so a
    /// click or a drag box may pick it up.
    ///
    /// # Dependencies
    /// - `crates/ui-egui/src/layers_tree.rs` `is_locked` decides what a lock covers.
    pub(super) fn id_allowed(&self, id: Id) -> bool {
        !crate::layers_tree::is_locked(&self.project, &self.tree.locked, id)
    }

    /// The object under the pointer, skipping anything on a locked Layers tree row.
    pub(super) fn pick_filtered(&self, pos: Point, zoom: f32) -> Option<Id> {
        self.pick_object(pos, zoom)
            .filter(|id| !crate::page_part::is_page_part(*id))
            .filter(|id| self.id_allowed(*id))
    }

    /// A box around one object in world millimetres, for box select and the
    /// selection outline.
    pub(super) fn bounds_of(&self, id: Id) -> Option<(Point, Point)> {
        let view = self.sheet_view();
        let p: &Project = &view;
        let b = &p.board;
        if self.tab == Tab::Schematic {
            if let Some(c) = p.component(id) {
                let mut lo: Option<(Point, Point)> = None;
                for view in c.schematic_views() {
                    let reach = reach_of(&view.drawing_points());
                    let (a, z) = around(view.position, reach);
                    lo = Some(match lo {
                        None => (a, z),
                        Some((l, h)) => (
                            Point::new(l.x.min(a.x), l.y.min(a.y)),
                            Point::new(h.x.max(z.x), h.y.max(z.y)),
                        ),
                    });
                }
                return lo;
            }
            if let Some(g) = p.graphics.iter().find(|g| g.id == id) {
                return bounds_of_points(&g.points);
            }
            if let Some(w) = p.drawn_wires.iter().find(|w| w.id == id) {
                return bounds_of_points(&w.points);
            }
            return p
                .labels
                .iter()
                .find(|l| l.id == id)
                .map(|l| around(l.position, 1.5))
                .or_else(|| {
                    p.ports
                        .iter()
                        .find(|q| q.id == id)
                        .map(|q| around(q.position, 1.5))
                });
        }
        if let Some(f) = p.footprint(id) {
            return Some(around(f.position, reach_of(&f.drawing_points(p))));
        }
        if let Some(t) = b.tracks.iter().find(|t| t.id == id) {
            let mut pts = vec![t.start, t.end];
            pts.extend(t.arc);
            return bounds_of_points(&pts);
        }
        if let Some(v) = b.vias.iter().find(|v| v.id == id) {
            return Some(around(v.position, v.diameter / 2.0));
        }
        if let Some(z) = b.zones.iter().find(|z| z.id == id) {
            return bounds_of_points(&z.outline);
        }
        if let Some(c) = b.cutouts.iter().find(|c| c.id == id) {
            let (lo, hi) = c.extent();
            return bounds_of_points(&[lo, hi]);
        }
        if let Some(h) = b.holes.iter().find(|h| h.id == id) {
            return Some(around(h.position, h.diameter / 2.0));
        }
        if let Some(t) = b.texts.iter().find(|t| t.id == id) {
            return Some(around(t.position, t.size.max(1.0)));
        }
        if let Some(f) = b.fiducials.iter().find(|f| f.id == id) {
            return Some(around(f.position, f.diameter / 2.0));
        }
        if let Some(t) = b.netties.iter().find(|t| t.id == id) {
            return Some(around(t.position, t.diameter));
        }
        if let Some(d) = b.datums.iter().find(|d| d.id == id) {
            return Some(around(p.datum_position(d), 0.5));
        }
        if let Some(a) = b.rule_areas.iter().find(|a| a.id == id) {
            let r = &a.region;
            return Some((
                Point::new(r.x, r.y),
                Point::new(r.x + r.width, r.y + r.height),
            ));
        }
        p.graphics
            .iter()
            .find(|g| g.id == id && g.layer == "board")
            .and_then(|g| bounds_of_points(&g.points))
    }

    /// Every object on this tab whose box touches the world rectangle and
    /// that no locked Layers tree row covers.
    pub(super) fn ids_in_rect(&self, a: Point, b: Point) -> Vec<Id> {
        let (lo, hi) = (
            Point::new(a.x.min(b.x), a.y.min(b.y)),
            Point::new(a.x.max(b.x), a.y.max(b.y)),
        );
        let p = &self.project;
        let mut candidates: Vec<Id> = vec![];
        if self.tab == Tab::Schematic {
            candidates.extend(p.components.iter().map(|c| c.id));
            candidates.extend(p.graphics.iter().map(|g| g.id));
            candidates.extend(p.labels.iter().map(|l| l.id));
            candidates.extend(p.ports.iter().map(|q| q.id));
        } else {
            let board = &p.board;
            candidates.extend(board.footprints.iter().map(|f| f.id));
            candidates.extend(board.tracks.iter().map(|t| t.id));
            candidates.extend(board.vias.iter().map(|v| v.id));
            candidates.extend(board.zones.iter().map(|z| z.id));
            candidates.extend(board.cutouts.iter().map(|c| c.id));
            candidates.extend(board.holes.iter().map(|h| h.id));
            candidates.extend(board.texts.iter().map(|t| t.id));
            candidates.extend(board.fiducials.iter().map(|f| f.id));
            candidates.extend(board.netties.iter().map(|t| t.id));
            candidates.extend(board.datums.iter().map(|d| d.id));
            candidates.extend(board.rule_areas.iter().map(|a| a.id));
            candidates.extend(
                p.graphics
                    .iter()
                    .filter(|g| g.layer == "board")
                    .map(|g| g.id),
            );
        }
        candidates
            .into_iter()
            .filter(|id| self.id_allowed(*id))
            .filter(|id| !crate::layers_tree::is_locked(&self.project, &self.tree.locked, *id))
            .filter(|id| !self.sheet_row_hidden(*id))
            .filter(|id| self.pcb_object_shown(*id))
            .filter(|id| {
                self.tab != Tab::Schematic
                    || crate::page_scope::object_in_view(&self.project, self.schematic_page(), *id)
            })
            .filter(|id| {
                self.bounds_of(*id)
                    .is_some_and(|(l, h)| l.x <= hi.x && h.x >= lo.x && l.y <= hi.y && h.y >= lo.y)
            })
            .take(MAX_SELECTED)
            .collect()
    }

    /// Make these ids the selection; the first one gets the inspector.
    pub(super) fn set_selection(&mut self, ids: Vec<Id>) {
        let mut ids = ids;
        ids.truncate(MAX_SELECTED);
        match ids.split_first() {
            None => self.select(None),
            Some((first, rest)) => {
                self.select(Some(*first));
                self.edit.extra = rest.to_vec();
            }
        }
    }

    fn selection_message(&mut self) {
        let n = self.selection().len();
        self.message = match n {
            0 => "Nothing selected".into(),
            1 => "1 object selected".into(),
            n => format!("{n} objects selected"),
        };
    }

    /// Shift-click: add the object under the pointer to the selection, or take
    /// it out when it is already in.
    pub(super) fn shift_click(&mut self, pos: Point, zoom: f32) {
        let Some(id) = self.pick_filtered(pos, zoom) else {
            return;
        };
        let mut ids = self.selection();
        if let Some(at) = ids.iter().position(|i| *i == id) {
            ids.remove(at);
        } else if ids.len() < MAX_SELECTED {
            ids.push(id);
        } else {
            self.message = t!(
                "status.shift_click.a_selection_holds_at_most",
                MAX_SELECTED = MAX_SELECTED
            );
            return;
        }
        self.set_selection(ids);
        self.selection_message();
    }

    /// A press on a member of a larger selection keeps the selection and
    /// makes that member the one the inspector shows.
    pub(super) fn promote_member(&mut self, id: Id) -> bool {
        let ids = self.selection();
        if ids.len() < 2 || !ids.contains(&id) {
            return false;
        }
        let mut reordered = vec![id];
        reordered.extend(ids.into_iter().filter(|i| *i != id));
        self.set_selection(reordered);
        true
    }

    pub(super) fn begin_box(&mut self, pos: Point, extend: bool) {
        if !extend {
            self.select(None);
        }
        self.edit.box_from = Some(pos);
        self.edit.box_to = Some(pos);
        self.edit.box_extend = extend;
    }

    pub(super) fn finish_box(&mut self) {
        let (Some(a), Some(b)) = (self.edit.box_from.take(), self.edit.box_to.take()) else {
            return;
        };
        let mut ids = if self.edit.box_extend {
            self.selection()
        } else {
            vec![]
        };
        for id in self.ids_in_rect(a, b) {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        self.set_selection(ids);
        self.selection_message();
    }

    /// Where an object sits before a drag moves it: the point the drag
    /// carries, snapped as the pointer goes.
    pub(super) fn drag_origin(&self, id: Id) -> Option<Point> {
        let view = self.sheet_view();
        let p: &Project = &view;
        let b = &p.board;
        p.component(id)
            .and_then(|c| c.unit_placement(self.selected_unit).map(|p| p.0))
            .or_else(|| p.footprint(id).map(|f| f.position))
            .or_else(|| b.holes.iter().find(|h| h.id == id).map(|h| h.position))
            .or_else(|| b.cutouts.iter().find(|c| c.id == id).map(|c| c.center()))
            .or_else(|| b.fiducials.iter().find(|f| f.id == id).map(|f| f.position))
            .or_else(|| b.netties.iter().find(|t| t.id == id).map(|t| t.position))
            .or_else(|| {
                b.datums
                    .iter()
                    .find(|d| d.id == id)
                    .map(|d| p.datum_position(d))
            })
            .or_else(|| b.vias.iter().find(|v| v.id == id).map(|v| v.position))
            .or_else(|| b.texts.iter().find(|t| t.id == id).map(|t| t.position))
            .or_else(|| {
                b.zones
                    .iter()
                    .find(|z| z.id == id)
                    .and_then(|z| z.outline.first().copied())
            })
            .or_else(|| {
                b.rule_areas
                    .iter()
                    .find(|a| a.id == id)
                    .map(|a| Point::new(a.region.x, a.region.y))
            })
            .or_else(|| {
                p.graphics
                    .iter()
                    .find(|g| g.id == id)
                    .and_then(|g| g.points.first().copied())
            })
            .or_else(|| p.ports.iter().find(|q| q.id == id).map(|q| q.position))
    }

    /// `ids` with the rest of any drawing group they belong to, so the lines
    /// and the figure of a dimension move as one.
    fn with_group_members(&self, ids: Vec<Id>) -> Vec<Id> {
        let mut all: Vec<Id> = vec![];
        for id in ids {
            let group = self
                .project
                .graphic_groups
                .iter()
                .find(|g| g.graphics.contains(&id));
            for member in group.map_or_else(|| vec![id], |g| g.graphics.clone()) {
                if !all.contains(&member) {
                    all.push(member);
                }
            }
        }
        all
    }

    /// Engine command that moves `id` by (dx, dy), matching pointer release on
    /// the same kind (labels and power symbols use their move commands).
    fn move_by_delta(&self, id: Id, dx: f64, dy: f64) -> (&'static str, serde_json::Value) {
        if let Some(c) = self.project.component(id) {
            let to = Point::new(c.position.x + dx, c.position.y + dy);
            return ("component.move", json!({"id":id,"position":to}));
        }
        if let Some(label) = self.project.labels.iter().find(|l| l.id == id) {
            let to =
                self.item_to_page(id, Point::new(label.position.x + dx, label.position.y + dy));
            if label.kind == "power" {
                return ("power_port.move", json!({"id":id,"position":to}));
            }
            return ("label.move", json!({"id":id,"position":to}));
        }
        ("object.nudge", json!({"id":id,"dx":dx,"dy":dy}))
    }

    /// Move one object that is not a part by (dx, dy). A refusal, such as a
    /// lock, is shown with its reason.
    pub(super) fn nudge_item(&mut self, id: Id, dx: f64, dy: f64) {
        if dx == 0.0 && dy == 0.0 {
            return;
        }
        if self.with_group_members(vec![id]).len() > 1 {
            self.move_selection(dx, dy);
        } else {
            let (command, params) = self.move_by_delta(id, dx, dy);
            self.run(command, params);
        }
    }

    /// True for a drawn schematic wire: it follows the parts it is joined to
    /// and is not nudged with a selection.
    fn follows_selection(&self, id: Id) -> bool {
        self.tab == Tab::Schematic && self.project.drawn_wires.iter().any(|w| w.id == id)
    }

    /// The commands that slide the selection by (dx, dy), and why any member
    /// was left out, such as a lock. When `reuse_members` is set, the caller
    /// already ran the fallback for this drag and only wants new deltas.
    fn selection_moves(
        &self,
        dx: f64,
        dy: f64,
        reuse_members: Option<&[Id]>,
    ) -> (
        Vec<pcbcraft_engine::Command>,
        Option<String>,
        Option<Vec<Id>>,
    ) {
        let Ok(session) = self.session.lock() else {
            return (vec![], None, None);
        };
        let mut refused: Option<String> = None;
        let mut candidates = Vec::new();
        let ids: Vec<Id> = if let Some(members) = reuse_members {
            members.to_vec()
        } else {
            self.with_group_members(self.selection())
        };
        for id in ids {
            if self.follows_selection(id) {
                continue;
            }
            if self.project.is_lockable(id) && self.project.is_locked(id) {
                if refused.is_none() {
                    refused = Some("the object is locked".into());
                }
                continue;
            }
            let (command, params) = self.move_by_delta(id, dx, dy);
            candidates.push(pcbcraft_engine::Command {
                command: command.into(),
                params,
            });
        }
        if candidates.is_empty() {
            return (vec![], refused, None);
        }
        if reuse_members.is_some() || session.preview(&candidates).is_ok() {
            return (candidates, refused, None);
        }
        #[cfg(test)]
        self.edit
            .selection_move_fallbacks
            .set(self.edit.selection_move_fallbacks.get() + 1);
        let schematic_group =
            self.tab == Tab::Schematic && self.with_group_members(self.selection()).len() > 1;
        let (mut commands, tail) = if schematic_group {
            let (components, rest): (Vec<_>, Vec<_>) = candidates
                .into_iter()
                .partition(|c| c.command.as_str() == "component.move");
            let (commands, err) = accepted_together(&session, components);
            refused = refused.or(err);
            (commands, rest)
        } else {
            (Vec::new(), candidates)
        };
        commands = append_tail_moves(&session, commands, tail, &mut refused);
        let cache = Some(
            commands
                .iter()
                .filter_map(command_object_id)
                .collect::<Vec<_>>(),
        );
        (commands, refused, cache)
    }

    /// Clear the drag member cache when a drag ends or restarts.
    pub(super) fn clear_drag_move_members(&mut self) {
        self.edit.drag_move_members = None;
    }

    /// The commands a drag of `id` to `at` runs when the pointer lets go.
    fn drag_moves(
        &self,
        id: Id,
        at: Point,
        reuse_members: Option<&[Id]>,
    ) -> (Vec<pcbcraft_engine::Command>, Option<Vec<Id>>) {
        let origin = self.drag_origin(id);
        let part = self.project.footprint(id).is_some() || self.project.component(id).is_some();
        if let Some(origin) = origin {
            let (dx, dy) = (at.x - origin.x, at.y - origin.y);
            if self.selection().len() > 1 || self.with_group_members(vec![id]).len() > 1 {
                let (commands, _, cache) = self.selection_moves(dx, dy, reuse_members);
                return (commands, cache);
            }
            if !part {
                let (command, params) = self.move_by_delta(id, dx, dy);
                return (
                    vec![pcbcraft_engine::Command {
                        command: command.into(),
                        params,
                    }],
                    None,
                );
            }
        }
        let mut params = json!({"id":id,"position":self.item_to_page(id, at)});
        if self.project.component(id).is_some() {
            params["unit"] = json!(self.selected_unit);
        }
        let command = if self.project.footprint(id).is_some() {
            "footprint.move"
        } else {
            "component.move"
        };
        (
            vec![pcbcraft_engine::Command {
                command: command.into(),
                params,
            }],
            None,
        )
    }

    /// The design as the drag in progress would leave it: every picked object
    /// moved, with the wires and tracks that follow. None when nothing has
    /// moved yet.
    pub(super) fn drag_view(&mut self) -> Option<Project> {
        let (id, at) = self.drag?;
        if self.drag_origin(id) == Some(at) {
            return None;
        }
        if let Some((revision, was_id, was_at, view)) = &self.drag_cache
            && (*revision, *was_id, *was_at) == (self.revision, id, at)
        {
            return Some(view.clone());
        }
        let reuse = self
            .edit
            .drag_move_members
            .as_ref()
            .filter(|(revision, drag_id, _)| *revision == self.revision && *drag_id == id)
            .map(|(_, _, members)| members.as_slice());
        let (commands, cache) = self.drag_moves(id, at, reuse);
        if let Some(members) = cache {
            self.edit.drag_move_members = Some((self.revision, id, members));
        }
        if commands.is_empty() {
            return None;
        }
        let session = self.session.lock().ok()?;
        let view = session.preview(&commands).ok()?;
        drop(session);
        self.drag_cache = Some((self.revision, id, at, view.clone()));
        Some(view)
    }

    /// Slide every selected object by the same distance.
    pub(super) fn move_selection(&mut self, dx: f64, dy: f64) {
        if dx == 0.0 && dy == 0.0 {
            return;
        }
        let wire_before: Vec<(Id, Vec<Point>)> = self
            .selection()
            .into_iter()
            .filter(|id| self.follows_selection(*id))
            .filter_map(|id| {
                self.project
                    .drawn_wires
                    .iter()
                    .find(|w| w.id == id)
                    .map(|w| (id, w.points.clone()))
            })
            .collect();
        let (commands, refused, _) = self.selection_moves(dx, dy, None);
        if commands.is_empty() {
            if let Some(reason) = refused {
                self.message = reason;
            }
            return;
        }
        let nudged = commands.len();
        // One batch holds at most 128 commands; the batches undo as one step.
        let mut steps = 0;
        let all = commands.chunks(128).all(|some| {
            let done = self.run_together(some);
            steps += usize::from(done);
            done
        });
        if steps > 1
            && let Ok(mut session) = self.session.lock()
        {
            session.squash_last_undo(steps);
        }
        if !all {
            return;
        }
        let following_moved = wire_before
            .iter()
            .filter(|(id, before)| {
                self.project
                    .drawn_wires
                    .iter()
                    .find(|w| w.id == *id)
                    .is_some_and(|w| w.points != *before)
            })
            .count();
        let moved = nudged + following_moved;
        let expanded = self.with_group_members(self.selection());
        let non_wires = expanded
            .iter()
            .filter(|id| !self.follows_selection(**id))
            .count();
        // A selected wire that did not slide is not part of the move report.
        let asked = non_wires + following_moved;
        if asked > moved {
            self.message = t!(
                "status.move_selection.moved_left_stayed",
                moved = moved,
                stayed = asked - moved,
                reason = refused.as_deref().unwrap_or("")
            );
        } else {
            self.message = t!(
                "status.move_selection.moved_moved_objects_together",
                moved = moved
            );
        }
    }

    /// Move the selection one grid step with an arrow key when the canvas has focus.
    fn nudge_selection_arrow(&mut self, dx: f64, dy: f64) {
        if !matches!(self.tab, Tab::Schematic | Tab::Pcb) || self.minimap.key_held {
            return;
        }
        if matches!(self.tab, Tab::Pcb) && self.key_cursor.is_some() {
            return;
        }
        // A picked corner or side of a shape takes the arrows itself.
        if self.picked_part().is_some() {
            return;
        }
        if matches!(self.tab, Tab::Pcb) && matches!(self.tool, Tool::Route(_)) {
            return;
        }
        if self.selection().is_empty() {
            self.select_hover();
        }
        if self.selection().is_empty() {
            return;
        }
        self.move_selection(dx, dy);
    }

    pub(super) fn nudge_selection_left(&mut self) {
        self.nudge_selection_arrow(-NUDGE_STEP, 0.0);
    }

    pub(super) fn nudge_selection_right(&mut self) {
        self.nudge_selection_arrow(NUDGE_STEP, 0.0);
    }

    pub(super) fn nudge_selection_up(&mut self) {
        self.nudge_selection_arrow(0.0, NUDGE_STEP);
    }

    pub(super) fn nudge_selection_down(&mut self) {
        self.nudge_selection_arrow(0.0, -NUDGE_STEP);
    }

    /// Clears a wire-lit net when those wires are about to be deleted.
    pub(crate) fn clear_wire_highlight_before_delete(&mut self, ids: &[Id]) {
        let lit = self.highlight_net;
        let lit_by_one = self
            .project
            .drawn_wires
            .iter()
            .any(|w| ids.contains(&w.id) && w.net.is_some() && w.net == lit);
        if lit_by_one {
            self.highlight_net = None;
        }
    }

    /// Delete every selected object.
    pub(super) fn delete_selection(&mut self) {
        let ids = self.selection();
        self.clear_wire_highlight_before_delete(&ids);
        for id in &ids {
            if self.project.component(*id).is_some() || self.project_has(*id) {
                self.run("object.delete", json!({"id":id}));
            }
        }
        self.select(None);
        if ids.len() > 1 {
            self.message = t!(
                "status.delete_selection.deleted_len_objects",
                len = ids.len()
            );
        }
    }

    /// True when at least one object is highlighted for copy, cut or delete.
    pub(super) fn selection_nonempty(&self) -> bool {
        !self.selection().is_empty()
    }

    /// Copy the selection to the clipboard, then remove every selected object in one undo step.
    pub(super) fn cut_selection(&mut self, ctx: &egui::Context) {
        if !self.selection_nonempty() {
            self.message = t!("menu.edit.cut.none");
            return;
        }
        // A refused copy keeps its message and deletes nothing.
        if !self.copy_selection(ctx) {
            return;
        }
        let commands: Vec<Value> = self
            .selection()
            .into_iter()
            .filter(|id| self.project.component(*id).is_some() || self.project_has(*id))
            .map(|id| {
                json!({
                    "command": "object.delete",
                    "params": {"id": id},
                })
            })
            .collect();
        if commands.is_empty() {
            self.message = t!("menu.edit.cut.none");
            return;
        }
        if self.tool_call("batch", json!({"commands": commands})) {
            self.select(None);
            self.message = t!("menu.edit.cut.done");
        }
    }

    /// One File or Edit menu row: label on the left, optional shortcut in Mono on the right.
    ///
    /// The shortcut belongs to the button, so a press on it presses the row.
    pub(super) fn menubar_row(
        ui: &mut egui::Ui,
        muted: egui::Color32,
        label: &str,
        shortcut: &str,
        tip: &str,
        enabled: bool,
        disabled_tip: &str,
    ) -> egui::Response {
        let mut button =
            egui::Button::new(label).min_size(egui::vec2(0.0, crate::ui_kit::menu::ROW_HEIGHT));
        if !shortcut.is_empty() {
            button = button.shortcut_text(crate::fonts::mono(shortcut).color(muted));
        }
        ui.add_enabled(enabled, button)
            .on_hover_text(tip)
            .on_disabled_hover_text(disabled_tip)
    }

    fn project_has(&self, id: Id) -> bool {
        self.project.ids().any(|i| i == id)
    }

    /// Duplicate every selected part a little to the side.
    pub(super) fn duplicate_selection(&mut self) {
        let mut targets: Vec<Id> = vec![];
        for id in self.selection() {
            let target = self.project.footprint(id).map_or(id, |fp| fp.component);
            if self.project.component(target).is_some() && !targets.contains(&target) {
                targets.push(target);
            }
        }
        if targets.is_empty() {
            self.message = t!("status.duplicate_selection.select_a_part_to_duplicate");
            return;
        }
        let count = targets.len();
        self.run(
            "object.duplicate",
            json!({"ids": targets, "offset": {"x": 2.0, "y": 2.0}}),
        );
        if count > 1 {
            self.message = t!(
                "status.duplicate_selection.duplicated_count_parts",
                count = count
            );
        }
    }

    // ----- clipboard -----

    /// Copy the selection to the text clipboard. True when the copy was made.
    pub(super) fn copy_selection(&mut self, ctx: &egui::Context) -> bool {
        let mut ids: Vec<Id> = vec![];
        for id in self.selection() {
            let id = self.project.footprint(id).map_or(id, |fp| fp.component);
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        if ids.is_empty() {
            self.message = t!("status.copy_selection.select_something_first_then_copy");
            return false;
        }
        let context = if self.tab == Tab::Schematic {
            "schematic"
        } else {
            "board"
        };
        let result = self.run_and_keep("selection.copy_text", json!({"ids":ids,"context":context}));
        if let Some(text) = result.get("text").and_then(Value::as_str) {
            ctx.copy_text(text.to_owned());
            self.edit.clip = Some(text.to_owned());
            self.edit.clip_sources = self.selection();
            self.edit.pastes = 0;
            self.edit.clip_origin = self.selection_centre();
            self.message = self
                .catalog
                .plural("status.copy_selection.copied_objects", ids.len() as u64);
            return true;
        }
        false
    }

    /// The middle of everything selected, in world millimetres.
    fn selection_centre(&self) -> Option<Point> {
        let boxes: Vec<(Point, Point)> = self
            .selection()
            .into_iter()
            .filter_map(|id| self.bounds_of(id))
            .collect();
        let points: Vec<Point> = boxes.iter().flat_map(|(a, b)| [*a, *b]).collect();
        let (lo, hi) = bounds_of_points(&points)?;
        Some(Point::new((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0))
    }

    /// Paste clipboard text at a step away from the originals, then select
    /// the new copies so they can be moved straight away.
    pub(super) fn paste_text(&mut self, text: &str) -> bool {
        self.paste_text_at(text, None)
    }

    /// Paste the last copy so its middle lands on `at` (the right-click spot).
    pub(super) fn paste_last_copy_at(&mut self, at: Point) {
        if let Some(text) = self.edit.clip.clone() {
            self.paste_text_at(&text, Some(at));
        } else {
            self.message = t!("status.paste_last_copy_at.nothing_copied_yet");
        }
    }

    fn paste_text_at(&mut self, text: &str, at: Option<Point>) -> bool {
        if !text.starts_with("PCBCRAFT selection/") {
            self.message = t!("status.paste_text_at.that_text_is_not_copied");
            return false;
        }
        let (dx, dy) = match (at, self.edit.clip_origin) {
            (Some(at), Some(from)) => (at.x - from.x, at.y - from.y),
            _ => {
                self.edit.pastes += 1;
                let step = PASTE_STEP * f64::from(self.edit.pastes);
                (step, step)
            }
        };
        let result = self.run_and_keep(
            "selection.paste",
            json!({"text":text,"offset":{"x":dx,"y":dy},"renumber":true}),
        );
        self.refresh();
        let Some(map) = result.get("ids").and_then(Value::as_object) else {
            return true;
        };
        let count = result.get("count").and_then(Value::as_u64).unwrap_or(0);
        let mut fresh: Vec<Id> = self
            .edit
            .clip_sources
            .iter()
            .filter_map(|old| map.get(&old.to_string()).and_then(Value::as_u64))
            .collect();
        if fresh.is_empty() {
            fresh = map.values().filter_map(Value::as_u64).collect();
            fresh.sort_unstable();
        }
        fresh.retain(|id| self.project_has(*id));
        self.set_selection(fresh);
        self.message = t!(
            "status.paste_text_at.pasted_count_objects_drag_them",
            count = count
        );
        true
    }

    pub(super) fn paste_last_copy(&mut self) {
        if let Some(text) = self.edit.clip.clone() {
            self.paste_text(&text);
        } else {
            self.message = t!("status.paste_last_copy.nothing_copied_yet");
        }
    }

    /// Cut, copy, paste, select all and the measure key.
    pub(super) fn edit_events(&mut self, ctx: &egui::Context) {
        if self.field_has_keyboard(ctx) || ctx.current_pass_index() > 0 {
            return;
        }
        let (cut, copy, paste, select_all, measure) = ctx.input(|i| {
            let mut cut = false;
            let mut copy = false;
            let mut paste: Option<String> = None;
            for event in &i.events {
                match event {
                    egui::Event::Cut => cut = true,
                    egui::Event::Copy => copy = true,
                    egui::Event::Paste(text) => paste = Some(text.clone()),
                    _ => {}
                }
            }
            (
                cut,
                copy,
                paste,
                i.modifiers.command && i.key_pressed(egui::Key::A),
                self.single_key_shortcuts_enabled()
                    && !i.modifiers.command
                    && i.key_pressed(egui::Key::U),
            )
        });
        if cut && matches!(self.tab, Tab::Schematic | Tab::Pcb) {
            self.cut_selection(ctx);
        }
        if copy {
            self.copy_selection(ctx);
        }
        if let Some(text) = paste
            && !self.paste_text(&text)
        {
            self.paste_last_copy();
        }
        if select_all && matches!(self.tab, Tab::Schematic | Tab::Pcb) {
            let everything = self.ids_in_rect(Point::new(-1.0e6, -1.0e6), Point::new(1.0e6, 1.0e6));
            self.set_selection(everything);
            self.selection_message();
        }
        if measure && matches!(self.tab, Tab::Schematic | Tab::Pcb) {
            self.arm_measure();
        }
    }

    // ----- measure -----

    pub(super) fn arm_measure(&mut self) {
        self.tool = Tool::Measure;
        self.edit.measure = None;
    }

    /// The nearest hole, pad, via or part centre within a fingertip, else the
    /// click itself.
    fn measure_snap(&self, pos: Point, zoom: f32) -> Point {
        let reach = MEASURE_SNAP / f64::from(zoom.max(0.001));
        let mut best: Option<(f64, Point)> = None;
        let mut consider = |at: Point| {
            let d = at.distance(pos);
            if d <= reach && best.is_none_or(|(known, _)| d < known) {
                best = Some((d, at));
            }
        };
        if self.tab == Tab::Pcb {
            for h in self
                .project
                .board
                .holes
                .iter()
                .filter(|_| self.drills_shown())
            {
                consider(h.position);
            }
            for v in self.project.board.vias.iter().filter(|v| self.via_shown(v)) {
                consider(v.position);
            }
            for f in self
                .project
                .board
                .footprints
                .iter()
                .filter(|f| self.part_pads_shown(f))
            {
                for pad in &f.pads {
                    if let Some(at) = f.pad_position(&pad.number) {
                        consider(at);
                    }
                }
            }
        } else {
            let page = self.schematic_page();
            let sheet = self.sheet_view();
            for c in sheet
                .components
                .iter()
                .filter(|c| crate::page_scope::in_view(&sheet, page, c.sheet))
            {
                for pin in &c.pins {
                    if let Some(at) = c.pin_position(&pin.number) {
                        consider(at);
                    }
                }
            }
        }
        best.map_or(pos, |(_, at)| at)
    }

    pub(super) fn measure_click(&mut self, pos: Point, zoom: f32) {
        let at = self.measure_snap(pos, zoom);
        match self.edit.measure {
            Some((first, None)) => {
                self.edit.measure = Some((first, Some(at)));
                self.message = measure_text(first, at, self.tab == Tab::Pcb);
            }
            _ => {
                self.edit.measure = Some((at, None));
                self.message = t!("status.measure_click.measure_click_the_second_point");
            }
        }
    }

    /// The finished reading, for the status strip.
    pub(super) fn measure_readout(&self) -> Option<String> {
        match self.edit.measure {
            Some((a, Some(b))) => Some(measure_text(a, b, self.tab == Tab::Pcb)),
            _ => None,
        }
    }

    /// Dismiss the marks and reading of a measure nobody is holding any more.
    ///
    /// Run once at the end of every frame, so a toolbar button, a hotkey, a
    /// menu entry, a tab switch or anything added later dismisses them without
    /// a line of its own. Covers the canvas ruler and the plot viewer's.
    pub(super) fn dismiss_unused_measures(&mut self) {
        let mut dropped = self.plot_viewer.end_frame();
        if !matches!(self.tool, Tool::Measure)
            && let Some((a, second)) = self.edit.measure.take()
        {
            // The status strip still carries the prompt or the reading.
            let said = match second {
                // A tab switch flips the sign of the angle, so match both.
                Some(b) => [true, false]
                    .iter()
                    .any(|up| self.message == measure_text(a, b, *up)),
                None => self.message == t!("status.measure_click.measure_click_the_second_point"),
            };
            if said {
                self.message.clear();
            }
            dropped = true;
        }
        if dropped && let Some(ctx) = &self.repaint {
            // Parts of this frame were painted before the tool changed.
            ctx.request_repaint();
        }
    }

    // ----- cleanup -----

    pub(super) fn cleanup_tracks(&mut self) {
        let result = self.run_and_keep("track.cleanup", json!({}));
        if result.is_null() {
            if self.message.contains("no track cleanup") {
                self.message = t!("status.cleanup_tracks.track_cleanup_found_nothing_to");
            }
            return;
        }
        let removed = result.get("removed").and_then(Value::as_u64).unwrap_or(0);
        let merged = result.get("merged").and_then(Value::as_u64).unwrap_or(0);
        self.message = if removed + merged == 0 {
            t!("status.cleanup_tracks.track_cleanup_found_nothing_to")
        } else {
            t!(
                "status.cleanup_tracks.track_cleanup_removed_removed_pieces",
                removed = removed,
                merged = merged
            )
        };
        self.refresh();
    }

    // ----- drawing and controls -----

    /// Selection outlines for a multiple selection, the drag box and the
    /// measure line.
    pub(super) fn paint_edit_overlay(&self, painter: &egui::Painter, rect: Rect, camera: Camera) {
        let accent = self.accent();
        let ids = self.selection();
        if ids.len() > 1 {
            for id in ids {
                if let Some((lo, hi)) = self.bounds_of(id) {
                    let r = Rect::from_two_pos(camera.screen(lo, rect), camera.screen(hi, rect));
                    painter.rect_stroke(
                        r.expand(3.0),
                        2.0,
                        Stroke::new(1.5, accent),
                        egui::StrokeKind::Outside,
                    );
                }
            }
        }
        if let (Some(a), Some(b)) = (self.edit.box_from, self.edit.box_to) {
            let r = Rect::from_two_pos(camera.screen(a, rect), camera.screen(b, rect));
            painter.rect_filled(r, 0.0, accent.gamma_multiply(0.12));
            painter.rect_stroke(r, 0.0, Stroke::new(1.0, accent), egui::StrokeKind::Inside);
        }
        if let Some((a, second)) = self.edit.measure {
            let from = camera.screen(a, rect);
            painter.circle_filled(from, 4.0, accent);
            if let Some(b) = second {
                let to = camera.screen(b, rect);
                painter.line_segment([from, to], Stroke::new(1.5, accent));
                painter.circle_filled(to, 4.0, accent);
                let mid = Pos2::new((from.x + to.x) / 2.0, (from.y + to.y) / 2.0);
                painter.text(
                    mid + Vec2::new(8.0, -8.0),
                    Align2::LEFT_BOTTOM,
                    format!("{:.2} mm", a.distance(b)),
                    crate::fonts::Role::Mono.font(),
                    self.ink(),
                );
            }
        }
    }
}

#[cfg(test)]
mod selection_move_fallback_tests {
    use super::*;
    use pcbcraft_engine::Session;

    fn schematic_app() -> App {
        let shared = pcbcraft_mcp::shared(Session::default());
        let mut app = App::create(shared, Preferences::default(), None, None);
        app.refresh();
        app.tool_call("sample_design", json!({}));
        app.tab = Tab::Schematic;
        app
    }

    fn add_resistor(app: &mut App, dx: f64, dy: f64) -> Result<Id, String> {
        let c = app.schematic.center;
        let params = app.on_current_page(
            json!({"kind":"resistor","position":canvas::snap(Point::new(c.x + dx, c.y + dy))}),
        );
        app.run("component.add", params);
        app.project
            .components
            .last()
            .map(|p| p.id)
            .ok_or_else(|| app.message.clone())
    }

    #[test]
    fn a_member_that_needs_a_later_one_still_moves() -> Result<(), String> {
        let mut app = schematic_app();
        let free = add_resistor(&mut app, 0.0, 0.0)?;
        let stuck = add_resistor(&mut app, 40.0, 0.0)?;
        let pos_stuck = app.project.component(stuck).ok_or("stuck part")?.position;
        app.run(
            "component.move",
            json!({"id": stuck, "position": {"x": 99_999.0, "y": pos_stuck.y}}),
        );
        let pos_free = app.project.component(free).ok_or("free part")?.position;
        let pos_stuck = app.project.component(stuck).ok_or("stuck part")?.position;
        let move_free = pcbcraft_engine::Command {
            command: "component.move".into(),
            params: json!({
                "id": free,
                "position": {"x": pos_free.x + 10.0, "y": pos_free.y}
            }),
        };
        let move_stuck = pcbcraft_engine::Command {
            command: "component.move".into(),
            params: json!({
                "id": stuck,
                "position": {"x": pos_stuck.x + 10.0, "y": pos_stuck.y}
            }),
        };
        let session = app.session.lock().map_err(|_| "session lock".to_string())?;
        assert!(
            session.preview(std::slice::from_ref(&move_free)).is_ok(),
            "the free part should move alone"
        );
        assert!(
            session
                .preview(&[move_free.clone(), move_stuck.clone()])
                .is_ok(),
            "both parts should move together when the stuck one is not first in the batch"
        );
        assert!(
            session.preview(std::slice::from_ref(&move_stuck)).is_err(),
            "the stuck part should refuse to move alone"
        );
        let mut refused = None;
        let out = append_tail_moves(
            &session,
            vec![move_free.clone()],
            vec![move_stuck],
            &mut refused,
        );
        assert_eq!(
            out.len(),
            2,
            "tail retry should add the stuck part once the free one is already in the batch"
        );
        Ok(())
    }
}
