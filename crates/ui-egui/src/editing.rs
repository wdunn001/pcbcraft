//! Everyday editing gestures on the canvas: picking several objects at once
//! (drag box, shift-click), the measure tool, the text
//! clipboard shortcuts and track cleanup. Everything here is reachable by
//! direct manipulation and calls the typed engine commands underneath.

use super::*;
use egui::Pos2;
use std::collections::BTreeSet;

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

/// The most of `set` that previews as one batch, any members that still do not
/// fit but may preview after other moves, and why a member was left out.
fn accepted_together(
    session: &pcbcraft_engine::Session,
    mut set: Vec<pcbcraft_engine::Command>,
) -> (
    Vec<pcbcraft_engine::Command>,
    Vec<pcbcraft_engine::Command>,
    Option<String>,
) {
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
    let mut retry = Vec::new();
    // A prefix may have ended on a member whose partner had not been added yet.
    for command in dropped {
        set.push(command.clone());
        if session.preview(&set).is_err() {
            set.pop();
            retry.push(command);
        }
    }
    (set, retry, why)
}

/// Commands from `pending` that preview on top of `base`, retried until a full
/// pass adds nothing. Updates `refused` with the first rejection reason.
fn append_previewed(
    session: &pcbcraft_engine::Session,
    mut commands: Vec<pcbcraft_engine::Command>,
    pending: Vec<pcbcraft_engine::Command>,
    refused: &mut Option<String>,
) -> Vec<pcbcraft_engine::Command> {
    let mut pending = pending;
    loop {
        let mut next = Vec::new();
        let mut progressed = false;
        for candidate in pending {
            let mut trial = commands.clone();
            trial.push(candidate.clone());
            match session.preview(&trial) {
                Ok(_) => {
                    commands.push(candidate);
                    progressed = true;
                }
                Err(err) => {
                    if refused.is_none() {
                        *refused = Some(err.to_string());
                    }
                    next.push(candidate);
                }
            }
        }
        if !progressed {
            break;
        }
        pending = next;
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
                .map(|l| {
                    let spot = canvas::sheet::label_spot(p, l, self.schematic);
                    let (a, b) = (around(spot.at, 1.5), around(spot.end, 1.5));
                    (
                        Point::new(a.0.x.min(b.0.x), a.0.y.min(b.0.y)),
                        Point::new(a.1.x.max(b.1.x), a.1.y.max(b.1.y)),
                    )
                })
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
    /// was left out, such as a lock.
    fn selection_moves(&self, dx: f64, dy: f64) -> (Vec<pcbcraft_engine::Command>, Option<String>) {
        let Ok(session) = self.session.lock() else {
            return (vec![], None);
        };
        let ids = self.with_group_members(self.selection());
        let schematic_group = self.tab == Tab::Schematic && ids.len() > 1;
        let mut refused: Option<String> = None;
        let mut candidates = Vec::new();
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
            return (vec![], refused);
        }
        if session.preview(&candidates).is_ok() {
            return (candidates, refused);
        }
        let (mut commands, tail) = if schematic_group {
            let (components, rest): (Vec<_>, Vec<_>) = candidates
                .into_iter()
                .partition(|c| c.command.as_str() == "component.move");
            let (commands, dropped, err) = accepted_together(&session, components);
            refused = refused.or(err);
            let mut tail = rest;
            tail.extend(dropped);
            (commands, tail)
        } else {
            (Vec::new(), candidates)
        };
        commands = append_previewed(&session, commands, tail, &mut refused);
        (commands, refused)
    }

    /// The commands a drag of `id` to `at` runs when the pointer lets go.
    fn drag_moves(&self, id: Id, at: Point) -> Vec<pcbcraft_engine::Command> {
        let origin = self.drag_origin(id);
        let part = self.project.footprint(id).is_some() || self.project.component(id).is_some();
        if let Some(origin) = origin {
            let (dx, dy) = (at.x - origin.x, at.y - origin.y);
            if self.selection().len() > 1 || self.with_group_members(vec![id]).len() > 1 {
                return self.selection_moves(dx, dy).0;
            }
            if !part {
                let (command, params) = self.move_by_delta(id, dx, dy);
                return vec![pcbcraft_engine::Command {
                    command: command.into(),
                    params,
                }];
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
        vec![pcbcraft_engine::Command {
            command: command.into(),
            params,
        }]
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
        let commands = self.drag_moves(id, at);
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
        let (commands, refused) = self.selection_moves(dx, dy);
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
        let selected_wires: BTreeSet<Id> = wire_before.iter().map(|(id, _)| *id).collect();
        let expanded = self.with_group_members(self.selection());
        let non_wires = expanded
            .iter()
            .filter(|id| !selected_wires.contains(id) && !self.follows_selection(**id))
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
                    let at = f.pad_world_position(pad);
                    consider(at);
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
mod selection_preview_tests {
    use super::{App, Preferences, Tab, append_previewed};
    use pcbcraft_doc::PinRef;
    use pcbcraft_engine::{Command, Session};
    use pcbcraft_geom::Point;
    use serde_json::json;

    fn run(
        session: &mut Session,
        id: &str,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        Ok(session
            .execute(id, params, None)
            .map_err(|e| e.to_string())?["result"]
            .clone())
    }

    fn id_of(value: &serde_json::Value) -> Result<u64, String> {
        value
            .get("id")
            .and_then(|id| id.as_u64())
            .ok_or_else(|| "the command should return an id".into())
    }

    /// Junction placement before the wire that carries its net: the junction is retried once the wire is in the batch.
    #[test]
    fn a_move_that_needs_a_later_command_is_retried_after_the_first_pass() -> Result<(), String> {
        let mut session = Session::default();
        let part = id_of(&run(
            &mut session,
            "component.add",
            json!({"kind":"resistor","position":{"x":0.0,"y":0.0}}),
        )?)?;
        let pin = session
            .project
            .pin_position(&PinRef {
                component: part,
                pin: "1".into(),
                unit: None,
            })
            .ok_or("the resistor should expose pin 1")?;
        let net = id_of(&run(&mut session, "net.create", json!({"name":"SIG"}))?)?;
        let at = Point::new(25.0, pin.y);
        let junction_cmd = Command {
            command: "label.place".into(),
            params: json!({"kind":"junction","net":net,"position":at}),
        };
        let wire_cmd = Command {
            command: "wire.place".into(),
            params: json!({"points":[pin, at],"pins":[{"component":part,"pin":"1"}],"net":net}),
        };
        assert!(
            session
                .preview(std::slice::from_ref(&junction_cmd))
                .is_err(),
            "a junction cannot preview before its wire exists"
        );
        assert!(
            session.preview(std::slice::from_ref(&wire_cmd)).is_ok(),
            "the wire should preview alone"
        );
        let mut refused = None;
        let commands = append_previewed(
            &session,
            vec![],
            vec![junction_cmd.clone(), wire_cmd.clone()],
            &mut refused,
        );
        assert_eq!(
            commands.len(),
            2,
            "the wire and junction should preview after retry, not {:?}",
            refused
        );
        assert_eq!(commands[0].command, wire_cmd.command);
        assert_eq!(commands[1].command, junction_cmd.command);
        session.preview(&commands).map_err(|e| e.to_string())?;
        Ok(())
    }

    /// A dropped part joins the retry list, and staying refused there does not stop the junction behind it from being retried once its wire is in.
    #[test]
    fn a_dropped_part_does_not_stop_the_retry_of_other_commands() -> Result<(), String> {
        let mut session = Session::default();
        let a = id_of(&run(
            &mut session,
            "component.add",
            json!({"kind":"resistor","position":{"x":0.0,"y":0.0}}),
        )?)?;
        let b = id_of(&run(
            &mut session,
            "component.add",
            json!({"kind":"resistor","position":{"x":50.0,"y":18.0}}),
        )?)?;
        let stuck = id_of(&run(
            &mut session,
            "component.add",
            json!({"kind":"resistor","position":{"x":0.0,"y":40.0}}),
        )?)?;
        run(
            &mut session,
            "component.move",
            json!({"id":stuck,"position":{"x":99_999.0,"y":40.0}}),
        )?;
        let origin = |id: u64| {
            session
                .project
                .component(id)
                .ok_or("the part should exist")
                .map(|c| c.position)
        };
        let dx = 10.0;
        let moves: Vec<Command> = [a, b, stuck]
            .into_iter()
            .map(|id| {
                let pos = origin(id)?;
                Ok(Command {
                    command: "component.move".into(),
                    params: json!({"id":id,"position":Point::new(pos.x + dx, pos.y)}),
                })
            })
            .collect::<Result<_, String>>()?;
        assert!(
            session.preview(&moves).is_err(),
            "the three moves should not preview in one batch"
        );
        let (base, mut tail, _) = super::accepted_together(&session, moves);
        assert_eq!(base.len(), 2, "two parts should preview together");
        assert_eq!(
            tail.len(),
            1,
            "the out-of-range part should land in the tail"
        );
        let net = id_of(&run(&mut session, "net.create", json!({"name":"SIG"}))?)?;
        // Clear of the parts: the base moves carry their pins away from any wire
        // that is drawn to where the pins were.
        let from = Point::new(25.0, 30.0);
        let at = Point::new(35.0, 30.0);
        let junction_cmd = Command {
            command: "label.place".into(),
            params: json!({"kind":"junction","net":net,"position":at}),
        };
        let wire_cmd = Command {
            command: "wire.place".into(),
            params: json!({"points":[from, at],"net":net}),
        };
        let refused_junction = session
            .preview(std::slice::from_ref(&junction_cmd))
            .is_err();
        assert!(
            refused_junction,
            "the junction placement should be refused before the wire exists"
        );
        tail.extend([junction_cmd, wire_cmd]);
        let mut refused = None;
        let out = append_previewed(&session, base, tail, &mut refused);
        assert_eq!(
            out.len(),
            4,
            "the in-range moves, wire, and junction should preview after retry, not {:?}",
            refused
        );
        session.preview(&out).map_err(|e| e.to_string())?;
        Ok(())
    }

    /// The wiring settles only when a run of moves ends, and `power_port.move` ends it. So a junction on a part's pin has no wire vertex to land on until the power symbol's move is in the batch.
    #[test]
    fn a_junction_refused_before_the_power_symbol_moves_is_retried_through_selection_moves()
    -> Result<(), String> {
        let shared = pcbcraft_mcp::shared(Session::default());
        let mut app = App::create(shared, Preferences::default(), None, None);
        app.refresh();
        app.tab = Tab::Schematic;
        app.run(
            "component.add",
            json!({"kind":"resistor","position":{"x":0.0,"y":0.0}}),
        );
        let part = app.project.components.last().ok_or("the part")?.id;
        let pin = app
            .project
            .component(part)
            .and_then(|c| c.pin_position("1"))
            .ok_or("the resistor should expose pin 1")?;
        app.run("net.create", json!({"name":"SIG"}));
        let net = app.project.nets.last().ok_or("the net")?.id;
        app.run(
            "wire.place",
            json!({"points":[pin, Point::new(pin.x, pin.y - 10.0)],
                   "pins":[{"component":part,"pin":"1"}],"net":net}),
        );
        app.run(
            "label.place",
            json!({"kind":"power","name":"3V3","position":{"x":40.0,"y":30.0}}),
        );
        let power = app.project.labels.last().ok_or("the power symbol")?.id;
        app.run(
            "label.place",
            json!({"kind":"junction","net":net,"position":pin}),
        );
        let junction = app.project.labels.last().ok_or("the junction")?.id;
        assert_ne!(junction, power, "the junction should be placed on the pin");

        app.set_selection(vec![junction, power, part]);
        let dx = 5.0;
        let (commands, _) = app.selection_moves(dx, 0.0);
        let order: Vec<Option<u64>> = commands.iter().map(|c| c.params["id"].as_u64()).collect();
        assert_eq!(
            order,
            [Some(part), Some(power), Some(junction)],
            "the junction should be accepted on the second pass, after the power symbol"
        );
        let first_try = [commands[0].clone(), commands[2].clone()];
        assert!(
            app.session
                .lock()
                .map_err(|e| e.to_string())?
                .preview(&first_try)
                .is_err(),
            "the junction should be refused while only the part has moved"
        );

        let revision = app.revision;
        app.move_selection(dx, 0.0);
        assert_eq!(
            app.revision,
            revision + 1,
            "the move should commit: {}",
            app.message
        );
        assert!(
            app.message.contains("Moved 3 objects together"),
            "nothing should be reported as left behind: {}",
            app.message
        );
        let at = |id: u64| {
            app.project
                .labels
                .iter()
                .find(|l| l.id == id)
                .map(|l| l.position)
        };
        let junction_at = at(junction).ok_or("the junction should remain")?;
        let power_at = at(power).ok_or("the power symbol should remain")?;
        assert!(
            junction_at.distance(Point::new(pin.x + dx, pin.y)) < 1e-6,
            "the junction should move with the pin: {junction_at:?}"
        );
        assert!(
            power_at.distance(Point::new(40.0 + dx, 30.0)) < 1e-6,
            "the power symbol should move too: {power_at:?}"
        );
        Ok(())
    }
}

#[cfg(test)]
mod selection_move_tests {
    use super::*;
    use pcbcraft_geom::Point;

    fn command_ids(commands: &[pcbcraft_engine::Command]) -> Vec<Id> {
        commands
            .iter()
            .filter_map(|command| command.params.get("id").and_then(|value| value.as_u64()))
            .collect()
    }

    fn place_resistor(app: &mut App, dx: f64, dy: f64) -> Result<(Id, Point), String> {
        let center = app.schematic.center;
        let params = app.on_current_page(
            json!({"kind":"resistor","position":canvas::snap(Point::new(center.x + dx, center.y + dy))}),
        );
        app.run("component.add", params);
        let part = app
            .project
            .components
            .last()
            .ok_or("the resistor should be placed")?;
        let pin = part
            .pin_position("1")
            .ok_or("pin 1 should exist on the resistor")?;
        Ok((part.id, pin))
    }

    /// When batch preflight refuses a schematic pick, `selection_moves` keeps
    /// the wired parts that move together and drops the junction that lags.
    #[test]
    fn batch_preflight_refusal_falls_back_to_the_parts_that_move_together() -> Result<(), String> {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = App::create(shared, Preferences::default(), None, None);
        app.refresh();
        app.tool_call("sample_design", json!({}));
        app.tab = Tab::Schematic;
        let (a, _) = place_resistor(&mut app, 0.0, 0.0)?;
        let (b, to) = place_resistor(&mut app, 50.0, 18.0)?;
        let from = app
            .project
            .component(a)
            .and_then(|component| component.pin_position("2"))
            .ok_or("pin 2 should exist on the first part")?;
        app.run("net.create", json!({"name": "SIG"}));
        let net = app
            .project
            .nets
            .last()
            .map(|net| net.id)
            .ok_or("the net should be created")?;
        let mid = Point::new((from.x + to.x) / 2.0, from.y);
        let elbow = Point::new(mid.x, to.y);
        app.run(
            "wire.place",
            json!({
                "points": [from, mid, elbow, to],
                "pins": [
                    {"component": a, "pin": "2"},
                    {"component": b, "pin": "1"}
                ],
                "net": net
            }),
        );
        app.run(
            "label.place",
            json!({"kind": "junction", "net": net, "position": elbow}),
        );
        let junction = app
            .project
            .labels
            .last()
            .map(|label| label.id)
            .ok_or("the junction should be placed")?;
        let pos_a = app.project.component(a).ok_or("part a")?.position;
        let pos_b = app.project.component(b).ok_or("part b")?.position;
        let dx = to.x - elbow.x;
        assert!(
            dx > 1.0,
            "the elbow should sit before the far pin so the move lands on that vertex"
        );
        app.set_selection(vec![a, b, junction]);
        let session = app
            .session
            .lock()
            .map_err(|_| "the engine session should be available")?;
        let move_a = pcbcraft_engine::Command {
            command: "component.move".into(),
            params: json!({"id": a, "position": {"x": pos_a.x + dx, "y": pos_a.y}}),
        };
        let move_b = pcbcraft_engine::Command {
            command: "component.move".into(),
            params: json!({"id": b, "position": {"x": pos_b.x + dx, "y": pos_b.y}}),
        };
        let move_j = pcbcraft_engine::Command {
            command: "label.move".into(),
            params: json!({
                "id": junction,
                "position": {"x": elbow.x + dx, "y": elbow.y}
            }),
        };
        assert!(
            session
                .peek("component.move", move_a.params.clone())
                .is_ok()
                && session
                    .peek("component.move", move_b.params.clone())
                    .is_ok()
                && session.peek("label.move", move_j.params.clone()).is_ok(),
            "each lone move should pass peek before the batch is tried"
        );
        assert!(
            session
                .preview(&[move_a.clone(), move_b.clone(), move_j.clone()])
                .is_err(),
            "the full batch should refuse once the parts slide and the junction target is stale"
        );
        assert!(
            session.preview(&[move_a, move_b]).is_ok(),
            "both parts should still preflight together"
        );
        drop(session);
        let (commands, refused) = app.selection_moves(dx, 0.0);
        assert_eq!(
            command_ids(&commands),
            vec![a, b],
            "only the wired parts should be in the fallback commands"
        );
        assert!(
            refused.is_some(),
            "the junction refusal should surface as a reason"
        );
        let session = app
            .session
            .lock()
            .map_err(|_| "the engine session should be available")?;
        assert!(
            session.preview(&commands).is_ok(),
            "the fallback command list should preflight the same way a drag preview uses"
        );
        Ok(())
    }

    /// On the board, when batch preflight fails, each member is tried alone so
    /// only the valid footprints are returned.
    #[test]
    fn layout_batch_preflight_refusal_moves_members_one_at_a_time() -> Result<(), String> {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = App::create(shared, Preferences::default(), None, None);
        app.refresh();
        app.tool_call("sample_design", json!({}));
        app.change_tab(Tab::Pcb);
        let free = app
            .project
            .board
            .footprints
            .first()
            .map(|footprint| footprint.id)
            .ok_or("the sample should include a footprint")?;
        let stuck = app
            .project
            .board
            .footprints
            .get(1)
            .map(|footprint| footprint.id)
            .ok_or("the sample needs a second footprint")?;
        let stuck_y = app
            .project
            .footprint(stuck)
            .ok_or("the stuck footprint")?
            .position
            .y;
        app.run(
            "footprint.move",
            json!({"id": stuck, "position": {"x": 99_999.0, "y": stuck_y}}),
        );
        app.set_selection(vec![free, stuck]);
        let dx = 10.0;
        let session = app
            .session
            .lock()
            .map_err(|_| "the engine session should be available")?;
        let free_at = app
            .project
            .footprint(free)
            .ok_or("free footprint")?
            .position;
        let stuck_at = app
            .project
            .footprint(stuck)
            .ok_or("stuck footprint")?
            .position;
        let move_free = pcbcraft_engine::Command {
            command: "footprint.move".into(),
            params: json!({"id": free, "position": {"x": free_at.x + dx, "y": free_at.y}}),
        };
        let move_stuck = pcbcraft_engine::Command {
            command: "footprint.move".into(),
            params: json!({"id": stuck, "position": {"x": stuck_at.x + dx, "y": stuck_at.y}}),
        };
        assert!(
            session
                .preview(&[move_free.clone(), move_stuck.clone()])
                .is_err(),
            "the batch should refuse when one footprint cannot nudge"
        );
        assert!(
            session.preview(std::slice::from_ref(&move_free)).is_ok(),
            "the valid footprint should still preflight alone"
        );
        drop(session);
        let (commands, _) = app.selection_moves(dx, 0.0);
        assert_eq!(
            command_ids(&commands),
            vec![free],
            "the fallback should move only the footprint that preflights"
        );
        Ok(())
    }
}
