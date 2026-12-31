//! What lies under a point of the canvas, topmost first. A click takes the
//! first; the rest are reached from the list of items under the pointer.

use super::*;

/// How close, in screen points, the pointer must come to a mark or a stroke.
const REACH: f64 = 8.0;

impl App {
    /// The board objects under `pos` in the order a click prefers them: parts,
    /// cut-outs, holes, marks, vias, text, drawings, tracks, pours, rule areas.
    ///
    /// # Rules
    /// - Reach is in screen points, so it feels the same at every zoom.
    /// - Objects the canvas does not paint are left out by `pick_object`.
    pub(super) fn board_items_at(&self, pos: Point, zoom: f32) -> Vec<Id> {
        let board = &self.project.board;
        let near = |d: f64| d * (zoom as f64) < REACH;
        let inside_local = |local: Point, points: &[Point]| {
            let margin = REACH / zoom as f64;
            let (lo, hi) = points.iter().fold(
                (
                    Point::new(f64::INFINITY, f64::INFINITY),
                    Point::new(f64::NEG_INFINITY, f64::NEG_INFINITY),
                ),
                |(lo, hi), p| {
                    (
                        Point::new(lo.x.min(p.x), lo.y.min(p.y)),
                        Point::new(hi.x.max(p.x), hi.y.max(p.y)),
                    )
                },
            );
            local.x >= lo.x - margin
                && local.x <= hi.x + margin
                && local.y >= lo.y - margin
                && local.y <= hi.y + margin
        };
        let inside_box = |origin: Point, rotation: f64, points: &[Point]| {
            let local = Point::new(pos.x - origin.x, pos.y - origin.y).rotate(rotation);
            inside_local(local, points)
        };
        let mut found: Vec<Id> = board
            .footprints
            .iter()
            .filter(|f| self.part_shown(f))
            .filter(|f| inside_local(f.unplace(pos), &f.drawing_points(&self.project)))
            .map(|f| f.id)
            .collect();
        if self.board_edge_shown() {
            found.extend(
                board
                    .cutouts
                    .iter()
                    .filter(|c| c.edge_distance(pos) * (zoom as f64) < 10.0)
                    .map(|c| c.id),
            );
        }
        // A mounting hole is picked inside its drill, ahead of any pour over it.
        if self.drills_shown() {
            found.extend(
                board
                    .holes
                    .iter()
                    .filter(|h| {
                        let end = h.end.unwrap_or(h.position);
                        (segment_distance(pos, h.position, end) - h.diameter / 2.0) * (zoom as f64)
                            < 10.0
                    })
                    .map(|h| h.id),
            );
        }
        found.extend(
            board
                .fiducials
                .iter()
                .filter(|f| self.layer_group_shown(f.layer))
                .filter(|f| near(f.position.distance(pos) - f.diameter / 2.0))
                .map(|f| f.id),
        );
        found.extend(
            board
                .netties
                .iter()
                .filter(|t| near(t.position.distance(pos) - t.diameter))
                .map(|t| t.id),
        );
        if self.board_edge_shown() {
            found.extend(
                board
                    .datums
                    .iter()
                    .filter(|d| near(self.project.datum_position(d).distance(pos)))
                    .map(|d| d.id),
            );
        }
        found.extend(
            board
                .vias
                .iter()
                .filter(|v| self.via_shown(v))
                .filter(|v| near(v.position.distance(pos) - v.diameter / 2.0))
                .map(|v| v.id),
        );
        found.extend(
            board
                .texts
                .iter()
                .filter(|t| {
                    // The anchor is the lower left of the first letter.
                    let width = t.size * 0.6 * t.text.chars().count().max(1) as f64;
                    inside_box(
                        t.position,
                        t.rotation,
                        &[Point::new(0.0, 0.0), Point::new(width, t.size)],
                    )
                })
                .map(|t| t.id),
        );
        // A drawn layer is one object: taken by any of its strokes, and a
        // silkscreen drawing also by the space it covers.
        found.extend(
            board
                .user_layers
                .iter()
                .filter(|l| self.art_layer_shown(l))
                .filter(|l| {
                    l.shapes.iter().any(|s| near(s.pick_distance(pos)))
                        || (l.kind == pcbcraft_doc::ArtKind::Silk
                            && l.bounds().is_some_and(|(low, high)| {
                                (low.x..=high.x).contains(&pos.x)
                                    && (low.y..=high.y).contains(&pos.y)
                            }))
                })
                .map(|l| l.id),
        );
        found.extend(
            self.project
                .graphics
                .iter()
                .filter(|g| g.layer == "board" && self.graphic_shown(g))
                .filter(|g| graphic_under(g, pos, zoom))
                .map(|g| g.id),
        );
        let mut tracks: Vec<(f64, Id)> = board
            .tracks
            .iter()
            .filter(|t| self.layer_part_shown(t.layer, crate::layer_visibility::SubLayer::Tracks))
            .filter_map(|t| {
                let reach = match t.arc {
                    Some(mid) => {
                        segment_distance(pos, t.start, mid).min(segment_distance(pos, mid, t.end))
                    }
                    None => segment_distance(pos, t.start, t.end),
                };
                near(reach - t.width / 2.0).then_some((reach, t.id))
            })
            .collect();
        tracks.sort_by(|a, b| a.0.total_cmp(&b.0));
        found.extend(tracks.into_iter().map(|(_, id)| id));
        found.extend(
            board
                .zones
                .iter()
                .filter(|z| {
                    self.layer_part_shown(z.layer, crate::layer_visibility::SubLayer::Zones)
                })
                .filter(|z| polygon_contains(&z.outline, pos))
                .map(|z| z.id),
        );
        found.extend(
            board
                .rule_areas
                .iter()
                .filter(|a| a.footprint_ref.is_none())
                .filter(|a| {
                    let r = &a.region;
                    (r.x..=r.x + r.width).contains(&pos.x)
                        && (r.y..=r.y + r.height).contains(&pos.y)
                })
                .map(|a| a.id),
        );
        found
    }

    /// Everything that can be picked under `pos`, the one a click takes first.
    ///
    /// # Rules
    /// - Locked Layers tree rows and switched off layers are left out, as for
    ///   a click.
    pub(crate) fn items_under(&self, pos: Point, zoom: f32) -> Vec<Id> {
        let mut here: Vec<Id> = vec![];
        if self.tab == Tab::Schematic {
            here.extend(self.pick_filtered(pos, zoom));
            let reach = 4.0 / zoom as f64;
            let sheet = self.sheet_view();
            here.extend(
                self.ids_in_rect(
                    Point::new(pos.x - reach, pos.y - reach),
                    Point::new(pos.x + reach, pos.y + reach),
                )
                .into_iter()
                .filter(|id| {
                    // A slanted line's box is mostly empty; ask its stroke.
                    sheet
                        .graphics
                        .iter()
                        .find(|g| g.id == *id)
                        .is_none_or(|g| graphic_under(g, pos, zoom))
                }),
            );
            let page = self.schematic_page();
            if self.layer_shown("Wires") {
                here.extend(
                    sheet
                        .drawn_wires
                        .iter()
                        .filter(|w| {
                            crate::page_scope::in_view(
                                &sheet,
                                page,
                                sheet.schematic_drawn_wire_page(w),
                            )
                        })
                        .filter(|w| {
                            w.points
                                .windows(2)
                                .any(|s| segment_distance(pos, s[0], s[1]) * (zoom as f64) < 5.0)
                        })
                        .map(|w| w.id),
                );
            }
        } else {
            here.extend(self.board_items_at(pos, zoom));
            here.retain(|id| self.pcb_object_shown(*id));
        }
        let mut seen = std::collections::BTreeSet::new();
        here.retain(|id| {
            seen.insert(*id)
                && !crate::page_part::is_page_part(*id)
                && self.id_allowed(*id)
                && !self.sheet_row_hidden(*id)
        });
        here
    }

    /// Select one of the items under the pointer and say which it is.
    pub(super) fn pick_item(&mut self, id: Id, here: &[Id]) {
        self.select(Some(id));
        if let Some(at) = here.iter().position(|i| *i == id) {
            self.message = t!(
                "modifier.pick_under.message",
                number = at + 1,
                count = here.len()
            );
        }
    }

    /// Remember the object a plain canvas click just picked at `pos`.
    pub(super) fn note_stack_click(&mut self, pos: Point) {
        self.edit.last_click = self.selected.map(|id| (pos, id));
    }

    /// A second click on the same spot moves the selection to the next item
    /// under it. False when this click is an ordinary one.
    pub(super) fn cycle_under(&mut self, pos: Point, zoom: f32) -> bool {
        let Some((last, last_sel)) = self.edit.last_click else {
            return false;
        };
        if last.distance(pos) * (zoom as f64) >= 3.0 {
            return false;
        }
        let Some(cur) = self.selected else {
            return false;
        };
        if cur != last_sel {
            return false;
        }
        let here = self.items_under(pos, zoom);
        let Some(at) = here.iter().position(|id| *id == cur) else {
            return false;
        };
        if here.len() < 2 {
            return false;
        }
        let next = here[(at + 1) % here.len()];
        self.pick_item(next, &here);
        self.edit.last_click = Some((pos, next));
        true
    }

    /// Shift+F10 opens the right-click menu without a mouse: at the pointer,
    /// or else on the selected object.
    pub(super) fn keyboard_menu(
        &mut self,
        ui: &egui::Ui,
        rect: Rect,
        camera: Camera,
        cursor: Option<Point>,
    ) {
        if ui.ctx().egui_wants_keyboard_input()
            || !ui.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, egui::Key::F10))
        {
            return;
        }
        let spot = cursor.or_else(|| {
            let (lo, hi) = self.bounds_of(self.selected?)?;
            Some(Point::new((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0))
        });
        if let Some(pos) = spot {
            self.open_canvas_menu(camera.screen(pos, rect), pos, camera.zoom);
        }
    }

    /// What to call the object `id` in the status hint and in lists.
    pub(crate) fn item_name(&self, id: Id) -> String {
        let p = &self.project;
        let b = &p.board;
        let net = |n: Id| p.net_name(n).to_owned();
        let reference = |component: Id| p.component(component).map(|c| c.reference.clone());
        if let Some(name) = reference(id) {
            return name;
        }
        if let Some(name) = p.footprint(id).and_then(|f| reference(f.component)) {
            return name;
        }
        if let Some(t) = b.tracks.iter().find(|t| t.id == id) {
            return t!("item.track", name = net(t.net));
        }
        if let Some(v) = b.vias.iter().find(|v| v.id == id) {
            return t!("item.via", name = net(v.net));
        }
        if let Some(z) = b.zones.iter().find(|z| z.id == id) {
            return t!("item.zone", name = net(z.net));
        }
        if let Some(d) = b.datums.iter().find(|d| d.id == id) {
            return t!("item.datum", name = d.name.clone());
        }
        if let Some(l) = b.user_layers.iter().find(|l| l.id == id) {
            return l.name.clone();
        }
        if let Some(t) = b.texts.iter().find(|t| t.id == id) {
            return t!("item.text", name = t.text.clone());
        }
        if let Some(q) = p.ports.iter().find(|q| q.id == id) {
            return t!("item.port", name = q.name.clone());
        }
        if let Some(l) = p.labels.iter().find(|l| l.id == id) {
            return if l.kind == "junction" {
                t!("item.junction", name = net(l.net))
            } else {
                t!("item.label", name = net(l.net))
            };
        }
        if let Some(w) = p.drawn_wires.iter().find(|w| w.id == id) {
            return t!("item.wire", name = w.net.map(net).unwrap_or_default());
        }
        if b.holes.iter().any(|h| h.id == id) {
            t!("item.hole")
        } else if b.cutouts.iter().any(|c| c.id == id) {
            t!("item.cutout")
        } else if b.fiducials.iter().any(|f| f.id == id) {
            t!("item.fiducial")
        } else if b.netties.iter().any(|x| x.id == id) {
            t!("item.nettie")
        } else if b.rule_areas.iter().any(|a| a.id == id) {
            t!("item.area")
        } else if p.graphics.iter().any(|g| g.id == id) {
            t!("item.graphic")
        } else {
            t!("item.other")
        }
    }

    /// The drawn sheet graphic under `pos`, the latest first.
    pub(super) fn sheet_graphic_at(&self, pos: Point, zoom: f32) -> Option<Id> {
        let page = self.schematic_page();
        self.sheet_view()
            .graphics
            .iter()
            .rev()
            .filter(|g| g.layer == "schematic")
            .filter(|g| crate::page_scope::object_in_view(&self.project, page, g.id))
            .find(|g| graphic_under(g, pos, zoom))
            .map(|g| g.id)
    }

    /// Rule areas as dashed rectangles, so there is something to take hold of, and the
    /// keepouts that belong to parts as dashed outlines.
    pub(super) fn paint_rule_areas(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        camera: Camera,
        p: &Project,
    ) {
        for a in p
            .board
            .rule_areas
            .iter()
            .filter(|a| a.footprint_ref.is_none())
        {
            let r = &a.region;
            let corners = [
                (r.x, r.y),
                (r.x + r.width, r.y),
                (r.x + r.width, r.y + r.height),
                (r.x, r.y + r.height),
                (r.x, r.y),
            ]
            .map(|(x, y)| camera.screen(Point::new(x, y), rect));
            let colour = if self.selection().contains(&a.id) {
                self.accent()
            } else {
                // Not silkscreen ink: a keepout is not printed on the board.
                self.muted()
            };
            painter.extend(egui::Shape::dashed_line(
                &corners,
                egui::Stroke::new(1.2, colour),
                6.0,
                4.0,
            ));
        }
        for area in pcbcraft_doc::keepout_shapes(p) {
            // Part of its part: picked, moved and removed with it.
            let Some(owner) = area.owner else { continue };
            let corners: Vec<egui::Pos2> = area
                .outline
                .iter()
                .chain(area.outline.first())
                .map(|c| camera.screen(*c, rect))
                .collect();
            let colour = if self.selection().contains(&owner) {
                self.accent()
            } else {
                self.muted()
            };
            painter.extend(egui::Shape::dashed_line(
                &corners,
                egui::Stroke::new(1.2, colour),
                6.0,
                4.0,
            ));
        }
    }
}

/// True when `pos` is on the stroke of a drawn shape, or on a piece of text.
fn graphic_under(g: &pcbcraft_doc::Graphic, pos: Point, zoom: f32) -> bool {
    let near = |d: f64| d * (zoom as f64) < REACH;
    let Some(mut outline) = g.outline() else {
        let Some(at) = g.points.first() else {
            return false;
        };
        let width = g.width * 0.6 * g.text.chars().count().max(1) as f64;
        return (at.x - 0.5..=at.x + width).contains(&pos.x) && (pos.y - at.y).abs() <= g.width;
    };
    if g.shape != "line" && g.shape != "arc" {
        outline.extend(outline.first().copied());
    }
    outline
        .windows(2)
        .any(|s| near(segment_distance(pos, s[0], s[1])))
}
