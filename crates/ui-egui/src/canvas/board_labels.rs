//! Part reference and value placement on the board canvas.
//!
//! Labels sit just outside the courtyard outline, scale their offset with zoom, and
//! avoid overlapping neighbours or pads. Values hide when no side stays clear.
//!
//! # Rules
//! - Callers sort drafts with the viewed near mount side first; each side is laid out as its own block.
//! - Within a mount side, place every reference before any value on that side.
//! - Value labels hide rather than collide; references hide when no candidate stays clear.
//!
//! # Dependencies
//! - crates/ui-egui/src/canvas/text_style.rs
//! - crates/doc/src/lib.rs (`Id`, `Layer`)
//!
//! # Do not
//! - Paint text here; callers use `LabelSlot` with the board painters.
//!
//! # Limits
//! - Neighbour avoidance uses pad courtyards and measured labels, not library silk or board text.
//! - Pad, neighbour courtyard and placed-label overlap checks use a fixed-size spatial grid.
//! - `sparse_thousand_part_label_layout_stays_within_budget` guards placement time and the number of text measurements on a thousand sparse parts with pads.
//! - Courtyard obstacles use axis-aligned pad bounds; a neighbour that fully encloses this part's courtyard is ignored so labels on parts inside a large outline still paint.
//! - Rotation and partial overlap with a neighbour courtyard can still hide labels.
//! - Placed labels block later candidates on every mount side.
//! - Callers may still paint a selected footprint's reference at its natural anchor when layout hides it.
use std::collections::HashMap;

use egui::{Align2, Pos2, Rect, Vec2};
use pcbcraft_doc::{Id, Layer};

use super::text_style::{TextRole, role_font};

/// Board label gap scales with the reference font size but stays within a readable band.
const GAP_TO_FONT_SIZE: f32 = 0.35;
const MIN_EDGE_GAP_PX: f32 = 3.0;
const MAX_EDGE_GAP_PX: f32 = 18.0;

pub(crate) const LABEL_CLEARANCE_PAD_PX: f32 = 1.0;

const MIN_HORIZONTAL_NUDGE_PX: f32 = 8.0;
const MIN_VERTICAL_NUDGE_PX: f32 = 6.0;
/// Extra space so a one-step nudge clears a same-sized label box.
const NUDGE_STEP_GAP_PX: f32 = 1.0;

/// Gap between courtyard and label anchor, in screen points, scaled with zoom.
pub(crate) fn edge_gap_px(zoom: f32) -> f32 {
    (role_font(TextRole::BoardReference, zoom).size * GAP_TO_FONT_SIZE)
        .clamp(MIN_EDGE_GAP_PX, MAX_EDGE_GAP_PX)
}

/// One label position chosen for painting.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct LabelSlot {
    pub at: Pos2,
    pub align: Align2,
}

/// Reference and optional value slots for one footprint.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PartLabelPlan {
    pub reference: Option<LabelSlot>,
    pub value: Option<LabelSlot>,
}

/// Natural anchor points before collision handling.
#[derive(Clone, Debug)]
pub(crate) struct PartLabelDraft {
    pub footprint_id: Id,
    pub mount_side: Layer,
    pub reference: String,
    pub value: String,
    pub ref_natural: Pos2,
    pub val_natural: Pos2,
    /// Courtyard outline in screen space; rejects nudges that land on the footprint body.
    pub own_body: Rect,
}

/// A pad outline used to reject label slots.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PadObstacle {
    pub rect: Rect,
    /// Through-hole or drilled pads block labels on either mount side.
    pub through: bool,
}

/// Courtyard bounds of another footprint on the same mount side.
#[derive(Clone, Copy, Debug)]
pub(crate) struct NeighbourBody {
    pub footprint_id: Id,
    pub mount_side: Layer,
    pub rect: Rect,
}

fn pad_blocks(pad_mount: Layer, pad: PadObstacle, label_side: Layer, candidate: Rect) -> bool {
    if !pad.rect.intersects(candidate) {
        return false;
    }
    pad.through || pad_mount == label_side
}

/// Uniform grid over pad rects so obstacle checks skip distant footprints.
const PAD_GRID_CELL_PX: f32 = 96.0;

fn spatial_grid_cell_bounds(rect: Rect, cell_px: f32) -> (i32, i32, i32, i32) {
    let inv = 1.0 / cell_px;
    (
        (rect.min.x * inv).floor() as i32,
        (rect.max.x * inv).floor() as i32,
        (rect.min.y * inv).floor() as i32,
        (rect.max.y * inv).floor() as i32,
    )
}

struct PadSpatialIndex<'a> {
    footprint_pads: &'a [(Id, Layer, Vec<PadObstacle>)],
    buckets: HashMap<(i32, i32), Vec<(usize, usize)>>,
}

impl<'a> PadSpatialIndex<'a> {
    fn new(footprint_pads: &'a [(Id, Layer, Vec<PadObstacle>)]) -> Self {
        let mut buckets: HashMap<(i32, i32), Vec<(usize, usize)>> = HashMap::new();
        for (fi, (_, _, pads)) in footprint_pads.iter().enumerate() {
            for (pi, pad) in pads.iter().enumerate() {
                let (x0, x1, y0, y1) = spatial_grid_cell_bounds(pad.rect, PAD_GRID_CELL_PX);
                for cx in x0..=x1 {
                    for cy in y0..=y1 {
                        buckets.entry((cx, cy)).or_default().push((fi, pi));
                    }
                }
            }
        }
        PadSpatialIndex {
            footprint_pads,
            buckets,
        }
    }

    fn each_pad_in_buckets<F>(&self, candidate: Rect, mut visit: F) -> bool
    where
        F: FnMut(usize, usize) -> bool,
    {
        let (x0, x1, y0, y1) = spatial_grid_cell_bounds(candidate, PAD_GRID_CELL_PX);
        for cx in x0..=x1 {
            for cy in y0..=y1 {
                let Some(list) = self.buckets.get(&(cx, cy)) else {
                    continue;
                };
                for &(fi, pi) in list {
                    if visit(fi, pi) {
                        return true;
                    }
                }
            }
        }
        false
    }

    fn any_block(&self, draft: &PartLabelDraft, candidate: Rect) -> bool {
        self.each_pad_in_buckets(candidate, |fi, pi| {
            let (_, mount, pads) = &self.footprint_pads[fi];
            let pad = pads[pi];
            pad_blocks(*mount, pad, draft.mount_side, candidate)
        })
    }

    #[cfg(test)]
    fn pad_bucket_probe_count(&self, candidate: Rect) -> usize {
        let mut probes = 0usize;
        self.each_pad_in_buckets(candidate, |_, _| {
            probes += 1;
            false
        });
        probes
    }
}

fn neighbour_courtyard_blocks(
    body: &NeighbourBody,
    draft: &PartLabelDraft,
    candidate: Rect,
) -> bool {
    if body.footprint_id == draft.footprint_id || body.mount_side != draft.mount_side {
        return false;
    }
    if draft.own_body.width() > 0.0
        && draft.own_body.height() > 0.0
        && body.rect.contains_rect(draft.own_body)
    {
        return false;
    }
    body.rect.intersects(candidate)
}

const NEIGHBOUR_GRID_CELL_PX: f32 = 96.0;

struct NeighbourSpatialIndex<'a> {
    bodies: &'a [NeighbourBody],
    buckets: HashMap<(i32, i32), Vec<usize>>,
}

impl<'a> NeighbourSpatialIndex<'a> {
    fn new(bodies: &'a [NeighbourBody]) -> Self {
        let mut buckets: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
        for (bi, body) in bodies.iter().enumerate() {
            let (x0, x1, y0, y1) = spatial_grid_cell_bounds(body.rect, NEIGHBOUR_GRID_CELL_PX);
            for cx in x0..=x1 {
                for cy in y0..=y1 {
                    buckets.entry((cx, cy)).or_default().push(bi);
                }
            }
        }
        NeighbourSpatialIndex { bodies, buckets }
    }

    fn each_body_in_buckets<F>(&self, candidate: Rect, mut visit: F) -> bool
    where
        F: FnMut(usize) -> bool,
    {
        let (x0, x1, y0, y1) = spatial_grid_cell_bounds(candidate, NEIGHBOUR_GRID_CELL_PX);
        for cx in x0..=x1 {
            for cy in y0..=y1 {
                let Some(list) = self.buckets.get(&(cx, cy)) else {
                    continue;
                };
                for &bi in list {
                    if visit(bi) {
                        return true;
                    }
                }
            }
        }
        false
    }

    fn any_block(&self, draft: &PartLabelDraft, candidate: Rect) -> bool {
        self.each_body_in_buckets(candidate, |bi| {
            neighbour_courtyard_blocks(&self.bodies[bi], draft, candidate)
        })
    }

    #[cfg(test)]
    fn neighbour_bucket_probe_count(&self, candidate: Rect) -> usize {
        let mut probes = 0usize;
        self.each_body_in_buckets(candidate, |_| {
            probes += 1;
            false
        });
        probes
    }
}

fn overlaps_neighbour_bodies(
    index: &NeighbourSpatialIndex<'_>,
    draft: &PartLabelDraft,
    candidate: Rect,
) -> bool {
    index.any_block(draft, candidate)
}

fn overlaps_own_body(draft: &PartLabelDraft, candidate: Rect) -> bool {
    draft.own_body.width() > 0.0
        && draft.own_body.height() > 0.0
        && draft.own_body.intersects(candidate)
}

const PLACED_LABEL_GRID_CELL_PX: f32 = 96.0;

struct PlacedLabelSpatialIndex {
    rects: Vec<Rect>,
    buckets: HashMap<(i32, i32), Vec<usize>>,
    #[cfg(test)]
    overlap_examine_count: std::cell::Cell<usize>,
}

impl PlacedLabelSpatialIndex {
    fn new() -> Self {
        PlacedLabelSpatialIndex {
            rects: Vec::new(),
            buckets: HashMap::new(),
            #[cfg(test)]
            overlap_examine_count: std::cell::Cell::new(0),
        }
    }

    fn push(&mut self, rect: Rect) {
        let index = self.rects.len();
        self.rects.push(rect);
        let (x0, x1, y0, y1) = spatial_grid_cell_bounds(rect, PLACED_LABEL_GRID_CELL_PX);
        for cx in x0..=x1 {
            for cy in y0..=y1 {
                self.buckets.entry((cx, cy)).or_default().push(index);
            }
        }
    }

    fn each_rect_in_buckets<F>(&self, candidate: Rect, mut visit: F) -> bool
    where
        F: FnMut(usize) -> bool,
    {
        let (x0, x1, y0, y1) = spatial_grid_cell_bounds(candidate, PLACED_LABEL_GRID_CELL_PX);
        for cx in x0..=x1 {
            for cy in y0..=y1 {
                let Some(list) = self.buckets.get(&(cx, cy)) else {
                    continue;
                };
                for &index in list {
                    if visit(index) {
                        return true;
                    }
                }
            }
        }
        false
    }

    fn overlaps(&self, candidate: Rect) -> bool {
        self.each_rect_in_buckets(candidate, |index| {
            #[cfg(test)]
            self.overlap_examine_count
                .set(self.overlap_examine_count.get().saturating_add(1));
            self.rects[index].intersects(candidate)
        })
    }

    #[cfg(test)]
    fn reset_overlap_examine_count(&self) {
        self.overlap_examine_count.set(0);
    }

    #[cfg(test)]
    fn overlap_examine_count(&self) -> usize {
        self.overlap_examine_count.get()
    }
}

fn slot_clear(
    draft: &PartLabelDraft,
    pad_index: &PadSpatialIndex<'_>,
    neighbour_index: &NeighbourSpatialIndex<'_>,
    placed_labels: &PlacedLabelSpatialIndex,
    rect: Rect,
) -> bool {
    !placed_labels.overlaps(rect)
        && !pad_index.any_block(draft, rect)
        && !overlaps_neighbour_bodies(neighbour_index, draft, rect)
        && !overlaps_own_body(draft, rect)
}

fn ref_slot(natural: Pos2) -> LabelSlot {
    LabelSlot {
        at: natural,
        align: Align2::CENTER_BOTTOM,
    }
}

fn val_slot(natural: Pos2) -> LabelSlot {
    LabelSlot {
        at: natural,
        align: Align2::CENTER_TOP,
    }
}

fn courtyard_reference_slots(draft: &PartLabelDraft) -> Vec<LabelSlot> {
    let body = draft.own_body;
    if body.width() <= 0.0 || body.height() <= 0.0 {
        return Vec::new();
    }
    let below_gap = (draft.val_natural.y - body.bottom()).max(MIN_EDGE_GAP_PX);
    let side_gap = (body.top() - draft.ref_natural.y).max(MIN_EDGE_GAP_PX);
    let cy = body.center().y;
    let cx = body.center().x;
    vec![
        LabelSlot {
            at: Pos2::new(cx, body.bottom() + below_gap),
            align: Align2::CENTER_TOP,
        },
        LabelSlot {
            at: Pos2::new(body.left() - side_gap, cy),
            align: Align2::RIGHT_CENTER,
        },
        LabelSlot {
            at: Pos2::new(body.right() + side_gap, cy),
            align: Align2::LEFT_CENTER,
        },
    ]
}

fn reference_candidates<M: FnMut(&str, LabelSlot, TextRole) -> Rect>(
    draft: &PartLabelDraft,
    measure: &mut M,
) -> Vec<LabelSlot> {
    let n = draft.ref_natural;
    let rect = measure(&draft.reference, ref_slot(n), TextRole::BoardReference);
    let dx = rect.width().max(MIN_HORIZONTAL_NUDGE_PX) + NUDGE_STEP_GAP_PX;
    let dy = rect.height().max(MIN_VERTICAL_NUDGE_PX) + NUDGE_STEP_GAP_PX;
    let mut slots = vec![
        ref_slot(n),
        ref_slot(n - Vec2::new(0.0, dy)),
        ref_slot(n - Vec2::new(0.0, dy * 2.0)),
        ref_slot(n + Vec2::new(0.0, dy)),
        ref_slot(n - Vec2::new(dx, 0.0)),
        ref_slot(n + Vec2::new(dx, 0.0)),
        ref_slot(n - Vec2::new(dx, dy)),
        ref_slot(n + Vec2::new(dx, -dy)),
        ref_slot(n - Vec2::new(dx, dy * 2.0)),
        ref_slot(n + Vec2::new(dx, -dy * 2.0)),
        ref_slot(n - Vec2::new(dx, -dy)),
    ];
    slots.extend(courtyard_reference_slots(draft));
    slots
}

fn value_candidates<M: FnMut(&str, LabelSlot, TextRole) -> Rect>(
    draft: &PartLabelDraft,
    measure: &mut M,
) -> Vec<Pos2> {
    let n = draft.val_natural;
    let rect = measure(&draft.value, val_slot(n), TextRole::BoardValue);
    let dx = rect.width().max(MIN_HORIZONTAL_NUDGE_PX) + NUDGE_STEP_GAP_PX;
    let dy = rect.height().max(MIN_VERTICAL_NUDGE_PX) + NUDGE_STEP_GAP_PX;
    vec![
        n,
        n - Vec2::new(dx, 0.0),
        n - Vec2::new(dx, dy),
        n + Vec2::new(dx, 0.0),
        n + Vec2::new(0.0, dy),
        n + Vec2::new(-dx, dy),
        n + Vec2::new(dx, dy),
    ]
}

/// Lay out reference and value labels for every part in `drafts`.
pub(crate) fn layout_part_labels<M: FnMut(&str, LabelSlot, TextRole) -> Rect>(
    drafts: &[PartLabelDraft],
    footprint_pads: &[(Id, Layer, Vec<PadObstacle>)],
    neighbour_bodies: &[NeighbourBody],
    measure: &mut M,
) -> Vec<PartLabelPlan> {
    let pad_index = PadSpatialIndex::new(footprint_pads);
    let neighbour_index = NeighbourSpatialIndex::new(neighbour_bodies);
    let mut placed_labels = PlacedLabelSpatialIndex::new();
    let mut references = vec![None; drafts.len()];
    let mut values = vec![None; drafts.len()];

    let mut start = 0;
    while start < drafts.len() {
        let side = drafts[start].mount_side;
        let mut end = start + 1;
        while end < drafts.len() && drafts[end].mount_side == side {
            end += 1;
        }
        for index in start..end {
            let draft = &drafts[index];
            let mut reference = None;
            for slot in reference_candidates(draft, measure) {
                let rect = measure(&draft.reference, slot, TextRole::BoardReference);
                if slot_clear(draft, &pad_index, &neighbour_index, &placed_labels, rect) {
                    reference = Some(slot);
                    placed_labels.push(rect);
                    break;
                }
            }
            references[index] = reference;
        }
        for index in start..end {
            let draft = &drafts[index];
            let mut value = None;
            if !draft.value.is_empty() {
                for at in value_candidates(draft, measure) {
                    let slot = val_slot(at);
                    let rect = measure(&draft.value, slot, TextRole::BoardValue);
                    if slot_clear(draft, &pad_index, &neighbour_index, &placed_labels, rect) {
                        value = Some(slot);
                        placed_labels.push(rect);
                        break;
                    }
                }
            }
            values[index] = value;
        }
        start = end;
    }

    drafts
        .iter()
        .enumerate()
        .map(|(index, _)| PartLabelPlan {
            reference: references[index],
            value: values[index],
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fonts;

    const SIDE: Layer = Layer::Front;

    fn test_fonts() -> egui::Context {
        let ctx = egui::Context::default();
        fonts::install(&ctx);
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::Vec2::new(800.0, 600.0),
                )),
                ..Default::default()
            },
            |_ui| {},
        );
        output.textures_delta.clear();
        ctx
    }

    fn label_rect(
        ctx: &egui::Context,
        text: &str,
        slot: LabelSlot,
        role: TextRole,
        zoom: f32,
    ) -> Rect {
        let measured = |body: &str, slot: LabelSlot, role: TextRole| {
            ctx.fonts_mut(|fonts| {
                let galley = fonts.layout_no_wrap(
                    body.to_owned(),
                    role_font(role, zoom),
                    egui::Color32::PLACEHOLDER,
                );
                slot.align
                    .anchor_size(slot.at, galley.size())
                    .expand(LABEL_CLEARANCE_PAD_PX)
            })
        };
        measured(text, slot, role)
    }

    fn layout(
        ctx: &egui::Context,
        drafts: &[PartLabelDraft],
        footprint_pads: &[(Id, Layer, Vec<PadObstacle>)],
        neighbour_bodies: &[NeighbourBody],
        zoom: f32,
    ) -> Vec<PartLabelPlan> {
        layout_part_labels(
            drafts,
            footprint_pads,
            neighbour_bodies,
            &mut |body: &str, slot: LabelSlot, role: TextRole| {
                ctx.fonts_mut(|fonts| {
                    let galley = fonts.layout_no_wrap(
                        body.to_owned(),
                        role_font(role, zoom),
                        egui::Color32::PLACEHOLDER,
                    );
                    slot.align
                        .anchor_size(slot.at, galley.size())
                        .expand(LABEL_CLEARANCE_PAD_PX)
                })
            },
        )
    }

    fn pads(entries: &[(Id, Vec<PadObstacle>)]) -> Vec<(Id, Layer, Vec<PadObstacle>)> {
        entries
            .iter()
            .map(|(id, rects)| (*id, SIDE, rects.clone()))
            .collect()
    }

    fn pad_rect(rect: Rect) -> PadObstacle {
        PadObstacle {
            rect,
            through: false,
        }
    }

    fn through_pad(rect: Rect) -> PadObstacle {
        PadObstacle {
            rect,
            through: true,
        }
    }

    fn draft(
        footprint_id: Id,
        reference: &str,
        value: &str,
        x: f32,
        gap: f32,
        own_body: Rect,
    ) -> PartLabelDraft {
        PartLabelDraft {
            footprint_id,
            mount_side: SIDE,
            reference: reference.into(),
            value: value.into(),
            ref_natural: Pos2::new(x, 100.0 - gap),
            val_natural: Pos2::new(x, 100.0 + gap),
            own_body,
        }
    }

    #[test]
    fn edge_gap_grows_when_zoomed_in() {
        let near = edge_gap_px(12.0);
        let far = edge_gap_px(6.0);
        assert!(near > far, "gap tracks zoom: {near} vs {far}");
    }

    #[test]
    fn isolated_part_keeps_natural_label_anchors() -> Result<(), String> {
        let ctx = test_fonts();
        let gap = edge_gap_px(10.0);
        let drafts = vec![draft(1, "R1", "1k", 50.0, gap, Rect::NOTHING)];
        let footprint_pads = pads(&[(
            1,
            vec![pad_rect(Rect::from_center_size(
                Pos2::new(80.0, 100.0),
                Vec2::new(4.0, 4.0),
            ))],
        )]);
        let plans = layout(&ctx, &drafts, &footprint_pads, &[], 10.0);
        let reference = plans[0]
            .reference
            .ok_or_else(|| "an isolated reference paints when pads leave room".to_owned())?;
        assert_eq!(
            reference.at, drafts[0].ref_natural,
            "an isolated reference stays on its anchor"
        );
        let value = plans[0]
            .value
            .ok_or_else(|| "an isolated value paints when pads leave room".to_owned())?;
        assert_eq!(
            value.at, drafts[0].val_natural,
            "an isolated value stays on its anchor"
        );
        Ok(())
    }

    #[test]
    fn dense_references_shift_apart_without_overlap() -> Result<(), String> {
        let ctx = test_fonts();
        let gap = edge_gap_px(10.0);
        let drafts = vec![
            draft(1, "R1", "1k", 45.0, gap, Rect::NOTHING),
            draft(2, "R2", "2k", 55.0, gap, Rect::NOTHING),
        ];
        let footprint_pads = pads(&[(1, vec![]), (2, vec![])]);
        let plans = layout(&ctx, &drafts, &footprint_pads, &[], 10.0);
        let mut rects = Vec::new();
        for (draft, plan) in drafts.iter().zip(&plans) {
            let Some(reference) = plan.reference else {
                return Err("every dense reference paints".to_owned());
            };
            rects.push(label_rect(
                &ctx,
                &draft.reference,
                reference,
                TextRole::BoardReference,
                10.0,
            ));
        }
        for i in 0..rects.len() {
            for j in (i + 1)..rects.len() {
                assert!(
                    !rects[i].intersects(rects[j]),
                    "references {i} and {j} overlap: {:?} vs {:?}",
                    rects[i],
                    rects[j]
                );
            }
        }
        Ok(())
    }

    #[test]
    fn references_stay_off_neighbour_pads() -> Result<(), String> {
        let ctx = test_fonts();
        let gap = edge_gap_px(10.0);
        let neighbour_pad = Rect::from_center_size(Pos2::new(55.0, 100.0), Vec2::new(20.0, 10.0));
        let drafts = vec![draft(2, "R2", "", 55.0, gap, Rect::NOTHING)];
        let footprint_pads = pads(&[(1, vec![pad_rect(neighbour_pad)])]);
        let plans = layout(&ctx, &drafts, &footprint_pads, &[], 10.0);
        let r2_ref = plans[0]
            .reference
            .ok_or_else(|| "R2 reference paints after leaving the neighbour pad".to_owned())?;
        let r2 = label_rect(
            &ctx,
            &drafts[0].reference,
            r2_ref,
            TextRole::BoardReference,
            10.0,
        );
        assert!(
            !r2.intersects(neighbour_pad),
            "R2 must leave the neighbour pad: {:?} on {:?}",
            r2,
            neighbour_pad
        );
        assert_ne!(
            r2_ref.at, drafts[0].ref_natural,
            "R2 cannot keep a natural anchor on the neighbour pad"
        );
        Ok(())
    }

    #[test]
    fn enclosed_part_keeps_courtyard_labels() -> Result<(), String> {
        let ctx = test_fonts();
        let gap = edge_gap_px(10.0);
        let carrier = Rect::from_center_size(Pos2::new(55.0, 100.0), Vec2::new(80.0, 60.0));
        let inner_body = Rect::from_center_size(Pos2::new(55.0, 100.0), Vec2::new(10.0, 8.0));
        assert!(
            carrier.contains_rect(inner_body),
            "the carrier courtyard must enclose the small part"
        );
        let drafts = vec![
            draft(1, "U1", "", 8.0, gap, Rect::NOTHING),
            draft(2, "R1", "1k", 55.0, gap, inner_body),
        ];
        let bodies = vec![
            NeighbourBody {
                footprint_id: 1,
                mount_side: SIDE,
                rect: carrier,
            },
            NeighbourBody {
                footprint_id: 2,
                mount_side: SIDE,
                rect: inner_body,
            },
        ];
        let footprint_pads = pads(&[(1, vec![]), (2, vec![])]);
        let plans = layout(&ctx, &drafts, &footprint_pads, &bodies, 10.0);
        let reference = plans[1]
            .reference
            .ok_or_else(|| "a part inside a carrier courtyard keeps its reference".to_owned())?;
        assert_eq!(
            reference.at, drafts[1].ref_natural,
            "an enclosed part keeps its natural reference anchor"
        );
        let value = plans[1]
            .value
            .ok_or_else(|| "a part inside a carrier courtyard keeps its value".to_owned())?;
        assert_eq!(
            value.at, drafts[1].val_natural,
            "an enclosed part keeps its natural value anchor"
        );
        Ok(())
    }

    #[test]
    fn references_stay_outside_neighbour_courtyard() -> Result<(), String> {
        let ctx = test_fonts();
        let gap = edge_gap_px(10.0);
        let body = Rect::from_center_size(Pos2::new(55.0, 100.0), Vec2::new(28.0, 18.0));
        let r2_body = Rect::from_min_max(Pos2::new(63.0, 96.0), Pos2::new(73.0, 104.0));
        assert!(
            !body.contains_rect(r2_body),
            "R2 must stick out of R1 courtyard so the obstacle still applies"
        );
        let drafts = vec![
            draft(1, "", "", 8.0, gap, Rect::NOTHING),
            draft(2, "R2", "2k", 55.0, gap, r2_body),
        ];
        let bodies = vec![
            NeighbourBody {
                footprint_id: 1,
                mount_side: SIDE,
                rect: body,
            },
            NeighbourBody {
                footprint_id: 2,
                mount_side: SIDE,
                rect: r2_body,
            },
        ];
        let footprint_pads = pads(&[(1, vec![]), (2, vec![])]);
        let plans = layout(&ctx, &drafts, &footprint_pads, &bodies, 10.0);
        let r2_ref = plans[1]
            .reference
            .ok_or_else(|| "R2 reference paints outside the neighbour courtyard".to_owned())?;
        let r2 = label_rect(
            &ctx,
            &drafts[1].reference,
            r2_ref,
            TextRole::BoardReference,
            10.0,
        );
        let natural = label_rect(
            &ctx,
            &drafts[1].reference,
            ref_slot(drafts[1].ref_natural),
            TextRole::BoardReference,
            10.0,
        );
        assert!(
            natural.intersects(body),
            "the natural anchor must start inside the neighbour courtyard"
        );
        assert!(
            !r2.intersects(body),
            "R2 must not sit inside R1 courtyard: {:?} on {:?}",
            r2,
            body
        );
        Ok(())
    }

    #[test]
    fn stacked_references_separate_at_high_zoom() -> Result<(), String> {
        let ctx = test_fonts();
        let gap = edge_gap_px(30.0);
        let neighbour_pad = Rect::from_center_size(Pos2::new(80.0, 120.0), Vec2::new(24.0, 12.0));
        let drafts = vec![
            draft(1, "R1", "1k", 80.0, gap, Rect::NOTHING),
            draft(2, "R2", "2k", 80.0, gap, Rect::NOTHING),
        ];
        let footprint_pads = pads(&[(1, vec![]), (2, vec![pad_rect(neighbour_pad)])]);
        let plans = layout(&ctx, &drafts, &footprint_pads, &[], 30.0);
        let r1 = plans[0]
            .reference
            .ok_or_else(|| "the first stacked reference paints at high zoom".to_owned())?;
        let r2 = plans[1]
            .reference
            .ok_or_else(|| "the second stacked reference paints at high zoom".to_owned())?;
        let a = label_rect(
            &ctx,
            &drafts[0].reference,
            r1,
            TextRole::BoardReference,
            30.0,
        );
        let b = label_rect(
            &ctx,
            &drafts[1].reference,
            r2,
            TextRole::BoardReference,
            30.0,
        );
        assert!(
            !a.intersects(b),
            "stacked references must nudge apart at zoom 30: {:?} vs {:?}",
            a,
            b
        );
        Ok(())
    }

    #[test]
    fn a_colliding_value_is_left_out() -> Result<(), String> {
        let ctx = test_fonts();
        let gap = edge_gap_px(10.0);
        let val_natural = Pos2::new(50.0, 100.0 + gap);
        let tight = vec![PartLabelDraft {
            footprint_id: 9,
            mount_side: SIDE,
            reference: "R9".into(),
            value: "long_value".into(),
            ref_natural: Pos2::new(50.0, 40.0),
            val_natural,
            own_body: Rect::NOTHING,
        }];
        let mut measured = |body: &str, slot: LabelSlot, role: TextRole| {
            ctx.fonts_mut(|fonts| {
                let galley = fonts.layout_no_wrap(
                    body.to_owned(),
                    role_font(role, 10.0),
                    egui::Color32::PLACEHOLDER,
                );
                slot.align
                    .anchor_size(slot.at, galley.size())
                    .expand(LABEL_CLEARANCE_PAD_PX)
            })
        };
        let natural_rect = measured(&tight[0].value, val_slot(val_natural), TextRole::BoardValue);
        let mut lowest_candidate_bottom = natural_rect.max.y;
        for at in value_candidates(&tight[0], &mut measured) {
            let rect = measured(&tight[0].value, val_slot(at), TextRole::BoardValue);
            lowest_candidate_bottom = lowest_candidate_bottom.max(rect.max.y);
        }
        let pad_block = Rect::from_min_max(
            Pos2::new(-500.0, natural_rect.min.y - LABEL_CLEARANCE_PAD_PX),
            Pos2::new(
                500.0,
                lowest_candidate_bottom + LABEL_CLEARANCE_PAD_PX + 1.0,
            ),
        );
        for at in value_candidates(&tight[0], &mut measured) {
            let rect = measured(&tight[0].value, val_slot(at), TextRole::BoardValue)
                .expand(LABEL_CLEARANCE_PAD_PX);
            assert!(
                rect.intersects(pad_block),
                "every value candidate must stay on the blocking pad before layout: {:?} on {:?}",
                rect,
                pad_block
            );
        }
        let footprint_pads = pads(&[(9, vec![pad_rect(pad_block)])]);
        let plans = layout(&ctx, &tight, &footprint_pads, &[], 10.0);
        assert!(
            plans[0].value.is_none(),
            "value hides when every candidate hits a pad: {:?}",
            plans[0]
        );
        Ok(())
    }

    #[test]
    fn nudged_reference_stays_off_own_pads() -> Result<(), String> {
        let ctx = test_fonts();
        let gap = edge_gap_px(10.0);
        let own_body = Rect::from_center_size(Pos2::new(50.0, 100.0), Vec2::new(12.0, 8.0));
        let own_pad = Rect::from_min_max(Pos2::new(30.0, 88.0), Pos2::new(70.0, 98.0));
        let drafts = vec![draft(2, "R2", "", 50.0, gap, own_body)];
        let footprint_pads = pads(&[(2, vec![pad_rect(own_pad)])]);
        let plans = layout(&ctx, &drafts, &footprint_pads, &[], 10.0);
        let reference = plans[0]
            .reference
            .ok_or_else(|| "a reference paints when one nudge clears its own pads".to_owned())?;
        let rect = label_rect(
            &ctx,
            &drafts[0].reference,
            reference,
            TextRole::BoardReference,
            10.0,
        );
        assert_ne!(
            reference.at, drafts[0].ref_natural,
            "the natural anchor sits on the footprint pads"
        );
        assert!(
            !rect.intersects(own_pad),
            "a nudged reference must not land on its own pads: {:?} on {:?}",
            rect,
            own_pad
        );
        let natural_rect = label_rect(
            &ctx,
            &drafts[0].reference,
            ref_slot(drafts[0].ref_natural),
            TextRole::BoardReference,
            10.0,
        );
        assert!(
            natural_rect.intersects(own_pad),
            "the fixture must place the natural slot on the footprint pads"
        );
        Ok(())
    }

    #[test]
    fn reference_rejects_candidate_on_own_courtyard() -> Result<(), String> {
        let ctx = test_fonts();
        let zoom = 10.0;
        // Own courtyard sits below the natural reference box but still under a downward nudge.
        let own_body = Rect::from_min_max(Pos2::new(10.0, 97.0), Pos2::new(90.0, 110.0));
        let gap = edge_gap_px(zoom);
        let ref_natural = Pos2::new(50.0, 100.0 - gap);
        let drafts = vec![PartLabelDraft {
            footprint_id: 1,
            mount_side: SIDE,
            reference: "R1".into(),
            value: String::new(),
            ref_natural,
            val_natural: Pos2::new(50.0, 100.0 + gap),
            own_body,
        }];
        let measured = |body: &str, slot: LabelSlot, role: TextRole| {
            ctx.fonts_mut(|fonts| {
                let galley = fonts.layout_no_wrap(
                    body.to_owned(),
                    role_font(role, zoom),
                    egui::Color32::PLACEHOLDER,
                );
                slot.align
                    .anchor_size(slot.at, galley.size())
                    .expand(LABEL_CLEARANCE_PAD_PX)
            })
        };
        let natural_rect = measured(
            &drafts[0].reference,
            ref_slot(ref_natural),
            TextRole::BoardReference,
        );
        assert!(
            !natural_rect.intersects(own_body),
            "the natural slot must sit clear of the own courtyard"
        );
        let dy = natural_rect.height().max(MIN_VERTICAL_NUDGE_PX) + NUDGE_STEP_GAP_PX;
        let dx = natural_rect.width().max(MIN_HORIZONTAL_NUDGE_PX) + NUDGE_STEP_GAP_PX;
        let up1 = Pos2::new(ref_natural.x, ref_natural.y - dy);
        let up2 = Pos2::new(ref_natural.x, ref_natural.y - dy * 2.0);
        let left = Pos2::new(ref_natural.x - dx, ref_natural.y);
        let right = Pos2::new(ref_natural.x + dx, ref_natural.y);
        let neighbours = vec![
            NeighbourBody {
                footprint_id: 90,
                mount_side: SIDE,
                rect: measured(
                    &drafts[0].reference,
                    ref_slot(ref_natural),
                    TextRole::BoardReference,
                ),
            },
            NeighbourBody {
                footprint_id: 91,
                mount_side: SIDE,
                rect: measured(
                    &drafts[0].reference,
                    ref_slot(up1),
                    TextRole::BoardReference,
                ),
            },
            NeighbourBody {
                footprint_id: 92,
                mount_side: SIDE,
                rect: measured(
                    &drafts[0].reference,
                    ref_slot(up2),
                    TextRole::BoardReference,
                ),
            },
            NeighbourBody {
                footprint_id: 93,
                mount_side: SIDE,
                rect: measured(
                    &drafts[0].reference,
                    ref_slot(left),
                    TextRole::BoardReference,
                ),
            },
            NeighbourBody {
                footprint_id: 94,
                mount_side: SIDE,
                rect: measured(
                    &drafts[0].reference,
                    ref_slot(right),
                    TextRole::BoardReference,
                ),
            },
        ];
        let down = Pos2::new(ref_natural.x, ref_natural.y + dy);
        let down_rect = measured(
            &drafts[0].reference,
            ref_slot(down),
            TextRole::BoardReference,
        );
        assert!(
            down_rect.intersects(own_body),
            "the downward candidate must land on the own courtyard before layout"
        );
        let plans = layout(&ctx, &drafts, &[], &neighbours, zoom);
        let reference = plans[0]
            .reference
            .ok_or_else(|| "a reference paints after skipping the own courtyard".to_owned())?;
        let painted = label_rect(
            &ctx,
            &drafts[0].reference,
            reference,
            TextRole::BoardReference,
            zoom,
        );
        assert!(
            reference.at.y < ref_natural.y,
            "layout must reject the downward candidate on the own courtyard"
        );
        assert!(
            !painted.intersects(own_body),
            "the painted reference must stay off the own courtyard: {:?} on {:?}",
            painted,
            own_body
        );
        Ok(())
    }

    #[test]
    fn opposite_mount_references_do_not_share_screen_rect() -> Result<(), String> {
        let ctx = test_fonts();
        let gap = edge_gap_px(10.0);
        let line = 100.0_f32;
        let natural = Pos2::new(50.0, line - gap);
        let drafts = vec![
            PartLabelDraft {
                footprint_id: 1,
                mount_side: Layer::Front,
                reference: "F1".into(),
                value: String::new(),
                ref_natural: natural,
                val_natural: Pos2::new(50.0, line + gap),
                own_body: Rect::NOTHING,
            },
            PartLabelDraft {
                footprint_id: 2,
                mount_side: Layer::Back,
                reference: "B1".into(),
                value: String::new(),
                ref_natural: natural,
                val_natural: Pos2::new(50.0, line + gap),
                own_body: Rect::NOTHING,
            },
        ];
        let plans = layout(&ctx, &drafts, &[], &[], 10.0);
        let front = plans[0]
            .reference
            .ok_or_else(|| "the front reference paints at the shared natural anchor".to_owned())?;
        let back = plans[1].reference.ok_or_else(|| {
            "the back reference paints after nudging off the front label".to_owned()
        })?;
        let front_rect = label_rect(
            &ctx,
            &drafts[0].reference,
            front,
            TextRole::BoardReference,
            10.0,
        );
        let back_rect = label_rect(
            &ctx,
            &drafts[1].reference,
            back,
            TextRole::BoardReference,
            10.0,
        );
        assert!(
            !front_rect.intersects(back_rect),
            "front and back references must not overprint: {:?} vs {:?}",
            front_rect,
            back_rect
        );
        assert_eq!(
            front.at, natural,
            "the near-side reference keeps the natural anchor"
        );
        assert_ne!(
            back.at, natural,
            "the far-side reference must move off the front label box"
        );
        Ok(())
    }

    #[test]
    fn near_side_value_places_before_far_side_reference() -> Result<(), String> {
        let ctx = test_fonts();
        let gap = edge_gap_px(10.0);
        let line = 120.0_f32;
        let shared = Pos2::new(90.0, line + gap);
        let drafts = vec![
            PartLabelDraft {
                footprint_id: 1,
                mount_side: Layer::Front,
                reference: "R_NEAR".into(),
                value: "10k".into(),
                ref_natural: Pos2::new(50.0, line - gap),
                val_natural: shared,
                own_body: Rect::NOTHING,
            },
            PartLabelDraft {
                footprint_id: 2,
                mount_side: Layer::Back,
                reference: "R_FAR".into(),
                value: String::new(),
                ref_natural: shared,
                val_natural: Pos2::new(50.0, line + gap * 3.0),
                own_body: Rect::NOTHING,
            },
        ];
        let plans = layout(&ctx, &drafts, &[], &[], 10.0);
        let near_value = plans[0]
            .value
            .ok_or_else(|| "the near-side value paints at its natural anchor".to_owned())?;
        let far_ref = plans[1].reference.ok_or_else(|| {
            "the far-side reference paints after nudging off the near value".to_owned()
        })?;
        let near_value_rect = label_rect(
            &ctx,
            &drafts[0].value,
            near_value,
            TextRole::BoardValue,
            10.0,
        );
        let far_ref_rect = label_rect(
            &ctx,
            &drafts[1].reference,
            far_ref,
            TextRole::BoardReference,
            10.0,
        );
        assert_eq!(
            near_value.at, shared,
            "the near-side value keeps its anchor before the far-side reference is placed"
        );
        assert!(
            !near_value_rect.intersects(far_ref_rect),
            "the far-side reference must leave the near value clear: {:?} vs {:?}",
            near_value_rect,
            far_ref_rect
        );
        assert_ne!(
            far_ref.at, shared,
            "the far-side reference must nudge off the near-side value box"
        );
        Ok(())
    }

    #[test]
    fn drilled_pad_on_back_blocks_front_label() -> Result<(), String> {
        let ctx = test_fonts();
        let gap = edge_gap_px(10.0);
        let drilled = through_pad(Rect::from_center_size(
            Pos2::new(50.0, 100.0),
            Vec2::new(20.0, 10.0),
        ));
        let drafts = vec![PartLabelDraft {
            footprint_id: 2,
            mount_side: Layer::Front,
            reference: "R2".into(),
            value: String::new(),
            ref_natural: Pos2::new(50.0, 100.0 - gap),
            val_natural: Pos2::new(50.0, 100.0 + gap),
            own_body: Rect::NOTHING,
        }];
        let footprint_pads = vec![(1, Layer::Back, vec![drilled])];
        let plans = layout(&ctx, &drafts, &footprint_pads, &[], 10.0);
        let reference = plans[0]
            .reference
            .ok_or_else(|| "the front reference paints after leaving the through pad".to_owned())?;
        let rect = label_rect(
            &ctx,
            &drafts[0].reference,
            reference,
            TextRole::BoardReference,
            10.0,
        );
        assert!(
            !rect.intersects(drilled.rect),
            "a through pad on the other side still blocks: {:?} on {:?}",
            rect,
            drilled.rect
        );
        assert_ne!(
            reference.at, drafts[0].ref_natural,
            "the natural anchor on a through pad must move"
        );
        Ok(())
    }

    #[test]
    fn later_reference_wins_over_earlier_value() -> Result<(), String> {
        let ctx = test_fonts();
        let gap = edge_gap_px(10.0);
        let line = 100.0_f32;
        let second_ref_x = 130.0_f32;
        let drafts = vec![
            PartLabelDraft {
                footprint_id: 1,
                mount_side: SIDE,
                reference: "R1".into(),
                value: "VAL".into(),
                ref_natural: Pos2::new(50.0, line - gap),
                val_natural: Pos2::new(second_ref_x, line - gap),
                own_body: Rect::NOTHING,
            },
            PartLabelDraft {
                footprint_id: 2,
                mount_side: SIDE,
                reference: "R2".into(),
                value: "2k".into(),
                ref_natural: Pos2::new(second_ref_x, line - gap),
                val_natural: Pos2::new(second_ref_x, line + gap * 3.0),
                own_body: Rect::NOTHING,
            },
        ];
        let footprint_pads = pads(&[(1, vec![]), (2, vec![])]);
        let plans = layout(&ctx, &drafts, &footprint_pads, &[], 10.0);
        let first_ref = plans[0]
            .reference
            .ok_or_else(|| "the first reference paints".to_owned())?;
        let second_ref_slot = plans[1]
            .reference
            .ok_or_else(|| "the second reference paints".to_owned())?;
        let r1_natural = label_rect(
            &ctx,
            &drafts[0].reference,
            ref_slot(drafts[0].ref_natural),
            TextRole::BoardReference,
            10.0,
        );
        let r2_natural = label_rect(
            &ctx,
            &drafts[1].reference,
            ref_slot(drafts[1].ref_natural),
            TextRole::BoardReference,
            10.0,
        );
        assert!(
            !r1_natural.intersects(r2_natural),
            "the fixture keeps reference naturals clear so reference-first ordering is what moves the value"
        );
        assert_eq!(
            first_ref.at, drafts[0].ref_natural,
            "the first reference keeps its anchor when references do not overlap"
        );
        assert_eq!(
            second_ref_slot.at, drafts[1].ref_natural,
            "references place before values so the second reference keeps its anchor"
        );
        let natural_val = label_rect(
            &ctx,
            &drafts[0].value,
            val_slot(drafts[0].val_natural),
            TextRole::BoardValue,
            10.0,
        );
        assert!(
            natural_val.intersects(r2_natural),
            "the natural value slot would overlap the second reference without reference-first ordering"
        );
        let placed_val = label_rect(
            &ctx,
            &drafts[0].value,
            plans[0]
                .value
                .ok_or_else(|| "the first value paints after the second reference".to_owned())?,
            TextRole::BoardValue,
            10.0,
        );
        assert!(
            !placed_val.intersects(r2_natural),
            "the placed value must leave the second reference clear: {:?} vs {:?}",
            placed_val,
            r2_natural
        );
        assert_ne!(
            plans[0].value.map(|slot| slot.at),
            Some(drafts[0].val_natural),
            "the first value must nudge away from the second reference"
        );
        Ok(())
    }

    #[test]
    fn blocked_reference_hides_instead_of_overlapping() -> Result<(), String> {
        let ctx = test_fonts();
        let gap = edge_gap_px(10.0);
        let ref_natural = Pos2::new(50.0, 100.0 - gap);
        let mut measured = |body: &str, slot: LabelSlot, role: TextRole| {
            ctx.fonts_mut(|fonts| {
                let galley = fonts.layout_no_wrap(
                    body.to_owned(),
                    role_font(role, 10.0),
                    egui::Color32::PLACEHOLDER,
                );
                slot.align
                    .anchor_size(slot.at, galley.size())
                    .expand(LABEL_CLEARANCE_PAD_PX)
            })
        };
        let pad_block = Rect::from_min_max(Pos2::new(-500.0, 95.0), Pos2::new(500.0, 500.0));
        let natural_rect = measured("R0", ref_slot(ref_natural), TextRole::BoardReference);
        assert!(
            natural_rect.intersects(pad_block),
            "the pad must cover the natural reference slot before layout: {:?} on {:?}",
            natural_rect,
            pad_block
        );
        let probe = PartLabelDraft {
            footprint_id: 0,
            mount_side: SIDE,
            reference: "R0".into(),
            value: String::new(),
            ref_natural,
            val_natural: Pos2::new(50.0, 100.0 + gap),
            own_body: Rect::NOTHING,
        };
        let mut pad_clear_slots = 0usize;
        for slot in reference_candidates(&probe, &mut measured) {
            let rect = measured("R0", slot, TextRole::BoardReference);
            if slot.at.y + 0.01 >= ref_natural.y {
                assert!(
                    rect.intersects(pad_block),
                    "every downward or natural candidate must start on the pad before layout: {:?} on {:?}",
                    rect,
                    pad_block
                );
            } else if !rect.intersects(pad_block) {
                pad_clear_slots += 1;
            }
        }
        assert_eq!(
            pad_clear_slots, 6,
            "the fixture must leave six upward reference slots before stacking"
        );
        let drafts: Vec<_> = (1u64..=8)
            .map(|id| draft(id, &format!("R{id}"), "", 50.0, gap, Rect::NOTHING))
            .collect();
        let footprint_pads = pads(&[(1, vec![pad_rect(pad_block)])]);
        let plans = layout(&ctx, &drafts, &footprint_pads, &[], 10.0);
        for (index, plan) in plans.iter().enumerate().take(6) {
            plan.reference.ok_or_else(|| {
                format!(
                    "reference R{} paints before every upward slot is taken",
                    index + 1
                )
            })?;
        }
        assert!(
            plans[6].reference.is_none(),
            "the seventh stacked reference hides when only six upward slots stay clear: {:?}",
            plans[6]
        );
        assert!(
            plans[7].reference.is_none(),
            "the eighth stacked reference hides when only six upward slots stay clear: {:?}",
            plans[7]
        );
        Ok(())
    }

    #[test]
    #[ignore = "timed bench: crowded label layout, run with cargo xtask bench, #345"]
    fn large_board_crowded_label_layout_stays_within_its_budget() -> Result<(), String> {
        use std::time::Duration;
        let ctx = test_fonts();
        let zoom = 10.0;
        let gap = edge_gap_px(zoom);
        const COLS: i32 = 16;
        const ROWS: i32 = 12;
        // Tight pitch so labels must nudge or hide against neighbour courtyards and pads.
        const PITCH_PX: f32 = 44.0;
        let mut drafts = Vec::with_capacity((COLS * ROWS) as usize);
        let mut footprint_pads = Vec::with_capacity((COLS * ROWS) as usize);
        let mut bodies = Vec::with_capacity((COLS * ROWS) as usize);
        for row in 0..ROWS {
            for col in 0..COLS {
                let id = (row * COLS + col + 1) as u64;
                let x = 60.0 + col as f32 * PITCH_PX;
                let y = 60.0 + row as f32 * PITCH_PX;
                let own_body = Rect::from_center_size(Pos2::new(x, y), Vec2::new(12.0, 10.0));
                let centre_pad = Rect::from_center_size(Pos2::new(x, y), Vec2::new(8.0, 6.0));
                drafts.push(PartLabelDraft {
                    footprint_id: id,
                    mount_side: SIDE,
                    reference: format!("R{id}"),
                    value: "10k".into(),
                    ref_natural: Pos2::new(x, y - gap),
                    val_natural: Pos2::new(x, y + gap),
                    own_body,
                });
                footprint_pads.push((
                    id,
                    SIDE,
                    vec![
                        pad_rect(centre_pad),
                        pad_rect(Rect::from_center_size(
                            Pos2::new(x - 6.0, y),
                            Vec2::new(4.0, 4.0),
                        )),
                        pad_rect(Rect::from_center_size(
                            Pos2::new(x + 6.0, y),
                            Vec2::new(4.0, 4.0),
                        )),
                    ],
                ));
                bodies.push(NeighbourBody {
                    footprint_id: id,
                    mount_side: SIDE,
                    rect: own_body,
                });
            }
        }
        let started = pcbcraft_clock::instant_now();
        let plans = layout(&ctx, &drafts, &footprint_pads, &bodies, zoom);
        let elapsed = started.elapsed();
        assert_eq!(plans.len(), drafts.len());
        let mut adjusted = 0usize;
        for (draft, plan) in drafts.iter().zip(&plans) {
            match plan.reference {
                None => adjusted += 1,
                Some(reference) if reference.at != draft.ref_natural => adjusted += 1,
                Some(_) => {}
            }
        }
        assert!(
            adjusted > drafts.len() / 4,
            "the bench must force nudges or hides, got {adjusted} of {}",
            drafts.len()
        );
        // Release bench (cargo xtask bench): crowded nudging guard; do not use as proof that a
        // linear courtyard scan would exceed this wall clock on 192 parts.
        eprintln!(
            "bench: {} crowded label drafts with pads and courtyards laid out in {elapsed:?}",
            drafts.len()
        );
        pcbcraft_clock::time_limit(
            "the crowded label layout",
            elapsed,
            Duration::from_millis(500),
        );
        Ok(())
    }

    #[test]
    fn wide_value_nudges_to_avoid_a_distant_pad() -> Result<(), String> {
        let ctx = test_fonts();
        let gap = edge_gap_px(10.0);
        let long_value = "RESISTOR_VALUE_10K_1PCT";
        let drafts = vec![PartLabelDraft {
            footprint_id: 1,
            mount_side: SIDE,
            reference: "R1".into(),
            value: long_value.into(),
            ref_natural: Pos2::new(50.0, 100.0 - gap),
            val_natural: Pos2::new(50.0, 100.0 + gap),
            own_body: Rect::NOTHING,
        }];
        let natural = label_rect(
            &ctx,
            long_value,
            val_slot(drafts[0].val_natural),
            TextRole::BoardValue,
            10.0,
        );
        let pad_far = Rect::from_center_size(
            Pos2::new(natural.max.x - 4.0, natural.center().y),
            Vec2::new(16.0, 16.0),
        );
        assert!(
            natural.intersects(pad_far),
            "the neighbour pad must cover part of the measured natural value box"
        );
        let footprint_pads = pads(&[(2, vec![pad_rect(pad_far)])]);
        let plans = layout(&ctx, &drafts, &footprint_pads, &[], 10.0);
        let value = plans[0]
            .value
            .ok_or_else(|| "a wide value paints after nudging clear of a distant pad".to_owned())?;
        let rect = label_rect(&ctx, long_value, value, TextRole::BoardValue, 10.0);
        assert!(
            !rect.intersects(pad_far),
            "the nudged wide value must leave the distant pad: {:?} on {:?}",
            rect,
            pad_far
        );
        Ok(())
    }

    #[test]
    fn reference_uses_courtyard_below_when_above_is_blocked() -> Result<(), String> {
        let ctx = test_fonts();
        let gap = edge_gap_px(10.0);
        let own_body = Rect::from_center_size(Pos2::new(50.0, 100.0), Vec2::new(70.0, 22.0));
        let ref_natural = Pos2::new(50.0, own_body.top() - gap);
        let val_natural = Pos2::new(50.0, own_body.bottom() + gap);
        let drafts = vec![PartLabelDraft {
            footprint_id: 1,
            mount_side: SIDE,
            reference: "R1".into(),
            value: String::new(),
            ref_natural,
            val_natural,
            own_body,
        }];
        let above = NeighbourBody {
            footprint_id: 2,
            mount_side: SIDE,
            rect: Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(200.0, ref_natural.y - 1.0)),
        };
        let side_blocks = pads(&[(
            3,
            vec![
                pad_rect(Rect::from_min_max(
                    Pos2::new(-500.0, 70.0),
                    Pos2::new(18.0, 130.0),
                )),
                pad_rect(Rect::from_min_max(
                    Pos2::new(82.0, 70.0),
                    Pos2::new(500.0, 130.0),
                )),
            ],
        )]);
        let plans = layout(&ctx, &drafts, &side_blocks, &[above], 10.0);
        let reference = plans[0].reference.ok_or_else(|| {
            "the reference paints below the part when slots above and beside are blocked".to_owned()
        })?;
        assert_eq!(
            reference.align,
            Align2::CENTER_TOP,
            "only the courtyard below should stay clear"
        );
        assert!(
            reference.at.y > own_body.bottom(),
            "the reference must sit below the courtyard: {:?}",
            reference.at
        );
        let rect = label_rect(
            &ctx,
            &drafts[0].reference,
            reference,
            TextRole::BoardReference,
            10.0,
        );
        assert!(
            !rect.intersects(own_body),
            "the below reference must stay outside its own courtyard: {:?}",
            rect
        );
        Ok(())
    }

    #[test]
    fn reference_uses_courtyard_left_when_other_sides_are_blocked() -> Result<(), String> {
        let ctx = test_fonts();
        let gap = edge_gap_px(10.0);
        let own_body = Rect::from_center_size(Pos2::new(50.0, 100.0), Vec2::new(40.0, 20.0));
        let ref_natural = Pos2::new(50.0, own_body.top() - gap);
        let val_natural = Pos2::new(50.0, own_body.bottom() + gap);
        let drafts = vec![PartLabelDraft {
            footprint_id: 1,
            mount_side: SIDE,
            reference: "R1".into(),
            value: String::new(),
            ref_natural,
            val_natural,
            own_body,
        }];
        let obstacles = vec![
            NeighbourBody {
                footprint_id: 2,
                mount_side: SIDE,
                rect: Rect::from_min_max(
                    Pos2::new(0.0, 0.0),
                    Pos2::new(200.0, ref_natural.y - 1.0),
                ),
            },
            NeighbourBody {
                footprint_id: 3,
                mount_side: SIDE,
                rect: Rect::from_min_max(Pos2::new(62.0, 70.0), Pos2::new(200.0, 130.0)),
            },
            NeighbourBody {
                footprint_id: 4,
                mount_side: SIDE,
                rect: Rect::from_min_max(
                    Pos2::new(0.0, own_body.bottom() + 2.0),
                    Pos2::new(200.0, 200.0),
                ),
            },
        ];
        let side_blocks = pads(&[(
            5,
            vec![pad_rect(Rect::from_min_max(
                Pos2::new(-500.0, ref_natural.y - 8.0),
                Pos2::new(own_body.left() - 2.0, ref_natural.y + 4.0),
            ))],
        )]);
        let plans = layout(&ctx, &drafts, &side_blocks, &obstacles, 10.0);
        let reference = plans[0].reference.ok_or_else(|| {
            "the reference paints to the left of the part when other courtyard sides are blocked"
                .to_owned()
        })?;
        assert_eq!(
            reference.align,
            Align2::RIGHT_CENTER,
            "only the courtyard left should stay clear"
        );
        assert!(
            reference.at.x < own_body.left(),
            "the reference anchor must sit left of the courtyard: {:?}",
            reference.at
        );
        let rect = label_rect(
            &ctx,
            &drafts[0].reference,
            reference,
            TextRole::BoardReference,
            10.0,
        );
        assert!(
            !rect.intersects(own_body),
            "the left reference must stay outside its own courtyard: {:?}",
            rect
        );
        Ok(())
    }

    #[test]
    fn value_uses_left_when_right_is_blocked() -> Result<(), String> {
        let ctx = test_fonts();
        let gap = edge_gap_px(10.0);
        let val_natural = Pos2::new(50.0, 100.0 + gap);
        let own_body = Rect::from_center_size(Pos2::new(50.0, 100.0), Vec2::new(14.0, 10.0));
        let right_block = Rect::from_min_max(Pos2::new(48.0, 106.0), Pos2::new(200.0, 140.0));
        let drafts = vec![PartLabelDraft {
            footprint_id: 1,
            mount_side: SIDE,
            reference: "R1".into(),
            value: "10k".into(),
            ref_natural: Pos2::new(50.0, 40.0),
            val_natural,
            own_body,
        }];
        let footprint_pads = pads(&[(1, vec![pad_rect(right_block)])]);
        let plans = layout(&ctx, &drafts, &footprint_pads, &[], 10.0);
        let value = plans[0]
            .value
            .ok_or_else(|| "a value paints when the left slot stays clear".to_owned())?;
        assert!(
            value.at.x < val_natural.x - 4.0,
            "the value must nudge left when right and natural slots hit a pad: {:?} vs {:?}",
            value.at,
            val_natural
        );
        let rect = label_rect(&ctx, &drafts[0].value, value, TextRole::BoardValue, 10.0);
        assert!(
            !rect.intersects(right_block),
            "the left value must leave the right-blocking pad: {:?}",
            rect
        );
        assert!(
            !own_body.intersects(rect),
            "the left value must stay outside its own courtyard: {:?}",
            rect
        );
        Ok(())
    }

    #[test]
    fn neighbour_obstacle_grid_skips_far_courtyards() -> Result<(), String> {
        let near = NeighbourBody {
            footprint_id: 2,
            mount_side: SIDE,
            // Same 96 px bucket as the candidate without overlapping its measured box.
            rect: Rect::from_center_size(Pos2::new(80.0, 60.0), Vec2::new(24.0, 20.0)),
        };
        let mut bodies = vec![near];
        for index in 3..=40 {
            bodies.push(NeighbourBody {
                footprint_id: index,
                mount_side: SIDE,
                rect: Rect::from_center_size(
                    Pos2::new(6000.0 + index as f32 * 8.0, 6000.0),
                    Vec2::new(20.0, 20.0),
                ),
            });
        }
        let index = NeighbourSpatialIndex::new(&bodies);
        let gap = edge_gap_px(10.0);
        let draft = draft(1, "R1", "", 50.0, gap, Rect::NOTHING);
        let candidate = label_rect(
            &test_fonts(),
            "R1",
            ref_slot(draft.ref_natural),
            TextRole::BoardReference,
            10.0,
        );
        let probes = index.neighbour_bucket_probe_count(candidate);
        assert!(
            probes < bodies.len(),
            "the neighbour grid must not scan every courtyard on the board: {probes} of {}",
            bodies.len()
        );
        assert_eq!(
            probes, 1,
            "only the nearby courtyard bucket should be consulted: {probes}"
        );
        assert!(
            !overlaps_neighbour_bodies(&index, &draft, candidate),
            "the candidate must stay clear of the nearby courtyard"
        );
        Ok(())
    }

    #[test]
    fn pad_obstacle_grid_skips_far_pads() -> Result<(), String> {
        let near = pad_rect(Rect::from_center_size(
            Pos2::new(80.0, 60.0),
            Vec2::new(20.0, 16.0),
        ));
        let mut pads = vec![(2u64, SIDE, vec![near])];
        for index in 3..=40 {
            pads.push((
                index,
                SIDE,
                vec![pad_rect(Rect::from_center_size(
                    Pos2::new(6000.0 + index as f32 * 8.0, 6000.0),
                    Vec2::new(16.0, 16.0),
                ))],
            ));
        }
        let pad_index = PadSpatialIndex::new(&pads);
        let gap = edge_gap_px(10.0);
        let draft = draft(1, "R1", "", 50.0, gap, Rect::NOTHING);
        let candidate = label_rect(
            &test_fonts(),
            "R1",
            ref_slot(draft.ref_natural),
            TextRole::BoardReference,
            10.0,
        );
        let probes = pad_index.pad_bucket_probe_count(candidate);
        let pad_count: usize = pads.iter().map(|(_, _, ps)| ps.len()).sum();
        assert!(
            probes < pad_count,
            "the pad grid must not scan every pad on the board: {probes} of {pad_count}"
        );
        assert_eq!(
            probes, 1,
            "only the nearby pad bucket should be consulted: {probes}"
        );
        assert!(
            !pad_index.any_block(&draft, candidate),
            "the candidate must stay clear of the nearby pad"
        );
        Ok(())
    }

    #[test]
    fn placed_label_lookup_checks_only_nearby_labels() -> Result<(), String> {
        let gap = edge_gap_px(10.0);
        let draft = draft(1, "R1", "", 50.0, gap, Rect::NOTHING);
        let candidate = label_rect(
            &test_fonts(),
            "R1",
            ref_slot(draft.ref_natural),
            TextRole::BoardReference,
            10.0,
        );
        let near = candidate.translate(Vec2::new(40.0, 0.0));
        let mut placed = PlacedLabelSpatialIndex::new();
        placed.push(near);
        for index in 2..=50 {
            let far = Rect::from_center_size(
                Pos2::new(6000.0 + index as f32 * 8.0, 6000.0),
                Vec2::new(24.0, 12.0),
            );
            placed.push(far);
        }
        const PLACED: usize = 50;
        placed.reset_overlap_examine_count();
        assert!(
            !placed.overlaps(candidate),
            "the candidate must stay clear of the nearby placed label"
        );
        let probes = placed.overlap_examine_count();
        assert!(
            probes < PLACED,
            "placed-label overlap must not scan every label on the board: {probes} of {PLACED}"
        );
        assert_eq!(
            probes, 1,
            "only the nearby placed label bucket should be consulted: {probes}"
        );
        let blocked = candidate.translate(Vec2::new(40.0, 0.0));
        assert!(
            placed.overlaps(blocked),
            "the candidate must detect overlap with a nearby placed label"
        );
        Ok(())
    }

    #[test]
    fn value_uses_straight_down_when_sides_are_blocked() -> Result<(), String> {
        let ctx = test_fonts();
        let gap = edge_gap_px(10.0);
        let side_block = Rect::from_min_max(Pos2::new(-500.0, 88.0), Pos2::new(500.0, 118.0));
        let drafts = vec![PartLabelDraft {
            footprint_id: 1,
            mount_side: SIDE,
            reference: "R1".into(),
            value: "10k".into(),
            ref_natural: Pos2::new(50.0, 40.0),
            val_natural: Pos2::new(50.0, 100.0 + gap),
            own_body: Rect::NOTHING,
        }];
        let footprint_pads = pads(&[(1, vec![pad_rect(side_block)])]);
        let plans = layout(&ctx, &drafts, &footprint_pads, &[], 10.0);
        let value = plans[0]
            .value
            .ok_or_else(|| "a value paints straight below when side slots hit a pad".to_owned())?;
        let rect = label_rect(&ctx, &drafts[0].value, value, TextRole::BoardValue, 10.0);
        assert!(
            !rect.intersects(side_block),
            "the value must leave the side-blocking pad: {:?}",
            rect
        );
        assert!(
            value.at.y > drafts[0].val_natural.y + 2.0,
            "straight down should sit below the natural anchor when sides are blocked"
        );
        assert!(
            (value.at.x - drafts[0].val_natural.x).abs() < 0.01,
            "straight down keeps the natural horizontal anchor: {:?} vs {:?}",
            value.at,
            drafts[0].val_natural
        );
        Ok(())
    }

    #[test]
    fn value_uses_down_left_when_only_that_slot_is_clear() -> Result<(), String> {
        let ctx = test_fonts();
        let gap = edge_gap_px(10.0);
        let val_natural = Pos2::new(50.0, 100.0 + gap);
        let mut measured = |body: &str, slot: LabelSlot, role: TextRole| {
            ctx.fonts_mut(|fonts| {
                let galley = fonts.layout_no_wrap(
                    body.to_owned(),
                    role_font(role, 10.0),
                    egui::Color32::PLACEHOLDER,
                );
                slot.align
                    .anchor_size(slot.at, galley.size())
                    .expand(LABEL_CLEARANCE_PAD_PX)
            })
        };
        let draft = PartLabelDraft {
            footprint_id: 1,
            mount_side: SIDE,
            reference: "R1".into(),
            value: "10k".into(),
            ref_natural: Pos2::new(50.0, 40.0),
            val_natural,
            own_body: Rect::NOTHING,
        };
        let natural_rect = measured(&draft.value, val_slot(val_natural), TextRole::BoardValue);
        let dx = natural_rect.width().max(MIN_HORIZONTAL_NUDGE_PX) + NUDGE_STEP_GAP_PX;
        let dy = natural_rect.height().max(MIN_VERTICAL_NUDGE_PX) + NUDGE_STEP_GAP_PX;
        let down_left = val_natural + Vec2::new(-dx, dy);
        let blockers = value_candidates(&draft, &mut measured)
            .into_iter()
            .filter(|at| (*at - down_left).length() > 0.01)
            .map(|at| {
                // A dot at each slot centre blocks that slot and no other one.
                let centre = measured(&draft.value, val_slot(at), TextRole::BoardValue).center();
                pad_rect(Rect::from_center_size(centre, Vec2::splat(1.0)))
            })
            .collect();
        let footprint_pads = pads(&[(1, blockers)]);
        let plans = layout(&ctx, &[draft], &footprint_pads, &[], 10.0);
        let value = plans[0].value.ok_or_else(|| {
            "a value paints down-left when every other slot hits a pad".to_owned()
        })?;
        assert!(
            (value.at.x - down_left.x).abs() < 0.5 && (value.at.y - down_left.y).abs() < 0.5,
            "layout must pick the down-left slot: {:?} vs {:?}",
            value.at,
            down_left
        );
        Ok(())
    }

    #[test]
    fn sparse_thousand_part_label_layout_stays_within_budget() -> Result<(), String> {
        use std::time::Duration;
        let zoom = 10.0;
        let gap = edge_gap_px(zoom);
        const COLS: i32 = 40;
        const ROWS: i32 = 25;
        const PITCH_PX: f32 = 200.0;
        const LIMIT: Duration = Duration::from_millis(200);
        let mut drafts = Vec::with_capacity((COLS * ROWS) as usize);
        let mut footprint_pads = Vec::with_capacity((COLS * ROWS) as usize);
        for row in 0..ROWS {
            for col in 0..COLS {
                let id = (row * COLS + col + 1) as u64;
                let x = 80.0 + col as f32 * PITCH_PX;
                let y = 80.0 + row as f32 * PITCH_PX;
                let centre_pad = Rect::from_center_size(Pos2::new(x, y), Vec2::new(8.0, 6.0));
                drafts.push(PartLabelDraft {
                    footprint_id: id,
                    mount_side: SIDE,
                    reference: format!("R{id}"),
                    value: "1".into(),
                    ref_natural: Pos2::new(x, y - gap),
                    val_natural: Pos2::new(x, y + gap),
                    own_body: Rect::NOTHING,
                });
                footprint_pads.push((id, SIDE, vec![pad_rect(centre_pad)]));
            }
        }
        // Boxes of a fixed size per character: shaping a thousand strings costs far more than
        // placing them, and would hide the placement time this test guards. The number of
        // measurements guards the text cost, and does not depend on the machine.
        let mut measured = 0usize;
        let mut measure = |body: &str, slot: LabelSlot, _role: TextRole| {
            measured += 1;
            slot.align
                .anchor_size(slot.at, Vec2::new(6.0 * body.len() as f32, 11.0))
                .expand(LABEL_CLEARANCE_PAD_PX)
        };
        let started = pcbcraft_clock::instant_now();
        let plans = layout_part_labels(&drafts, &footprint_pads, &[], &mut measure);
        let elapsed = started.elapsed();
        assert_eq!(plans.len(), 1_000, "every footprint gets a label plan");
        for (draft, plan) in drafts.iter().zip(&plans) {
            let reference = plan.reference.ok_or_else(|| {
                format!("{} paints on a sparse thousand-part grid", draft.reference)
            })?;
            assert_eq!(
                reference.at, draft.ref_natural,
                "{} keeps its natural anchor on a sparse grid",
                draft.reference
            );
        }
        assert!(
            measured <= 4 * drafts.len(),
            "each part is measured at most four times (two for reference, two for value): {measured} for {} parts",
            drafts.len()
        );
        pcbcraft_clock::time_limit("the sparse label layout", elapsed, LIMIT);
        Ok(())
    }

    #[test]
    fn many_parts_on_a_grid_keep_natural_anchors() -> Result<(), String> {
        let ctx = test_fonts();
        let gap = edge_gap_px(10.0);
        let mut drafts = Vec::new();
        for row in 0..10 {
            for col in 0..20 {
                let id = (row * 20 + col + 1) as u64;
                let x = 40.0 + col as f32 * 72.0;
                let y = 40.0 + row as f32 * 72.0;
                drafts.push(PartLabelDraft {
                    footprint_id: id,
                    mount_side: SIDE,
                    reference: format!("R{id}"),
                    value: String::new(),
                    ref_natural: Pos2::new(x, y - gap),
                    val_natural: Pos2::new(x, y + gap),
                    own_body: Rect::NOTHING,
                });
            }
        }
        let plans = layout(&ctx, &drafts, &[], &[], 10.0);
        assert_eq!(
            plans.len(),
            drafts.len(),
            "every footprint gets a label plan"
        );
        for (draft, plan) in drafts.iter().zip(&plans) {
            let reference = plan
                .reference
                .ok_or_else(|| format!("{} paints on a sparse grid", draft.reference))?;
            assert_eq!(
                reference.at, draft.ref_natural,
                "{} stays on its natural anchor",
                draft.reference
            );
        }
        Ok(())
    }

    const SHOWCASE_AUDIT_TEXT: &[(&str, TextRole)] = &[
        ("J1", TextRole::BoardReference),
        ("U3", TextRole::BoardReference),
        ("SW1", TextRole::BoardReference),
        ("C10", TextRole::BoardReference),
        ("D1", TextRole::BoardReference),
        ("F1", TextRole::BoardReference),
        ("R14", TextRole::BoardReference),
        ("TP2", TextRole::BoardReference),
        ("Y1", TextRole::BoardReference),
        ("USB-C", TextRole::BoardValue),
        ("Charger", TextRole::BoardValue),
        ("16 MHz", TextRole::BoardValue),
        ("Climate", TextRole::BoardValue),
        ("100nF", TextRole::BoardValue),
        ("10uF", TextRole::BoardValue),
        ("4.7uF", TextRole::BoardValue),
        ("18pF", TextRole::BoardValue),
        ("0.5A", TextRole::BoardValue),
        ("10k", TextRole::BoardValue),
        ("Amber", TextRole::BoardValue),
        ("Green", TextRole::BoardValue),
        ("Red", TextRole::BoardValue),
        ("LDO 3V3", TextRole::BoardValue),
        ("VBAT", TextRole::BoardValue),
        ("TVS", TextRole::BoardValue),
        ("MCU", TextRole::BoardValue),
        ("Battery", TextRole::BoardValue),
        ("Debug", TextRole::BoardValue),
        ("Flash", TextRole::BoardValue),
        ("Light", TextRole::BoardValue),
        ("Reset", TextRole::BoardValue),
        ("Switch", TextRole::BoardValue),
        ("User 1", TextRole::BoardValue),
    ];

    #[test]
    fn showcase_label_audit_text_width_covers_measured_labels() -> Result<(), String> {
        use xtask_data::layout::{
            self, FITTED_BOARD_PX_PER_MM, REFERENCE_LABEL_MM, VALUE_LABEL_MM,
        };

        let ctx = test_fonts();
        let zoom = FITTED_BOARD_PX_PER_MM as f32;
        for (text, role) in SHOWCASE_AUDIT_TEXT {
            let font_mm = match role {
                TextRole::BoardReference => REFERENCE_LABEL_MM,
                TextRole::BoardValue => VALUE_LABEL_MM,
                _ => {
                    return Err(format!(
                        "showcase audit text sample uses a board label role only, not {role:?}"
                    ));
                }
            };
            let slot = LabelSlot {
                at: Pos2::ZERO,
                align: Align2::CENTER_CENTER,
            };
            // The audit sizes the painted text; the clearance around it is only kept while placing.
            let measured_px = label_rect(&ctx, text, slot, *role, zoom)
                .shrink(LABEL_CLEARANCE_PAD_PX)
                .width();
            let audit_px = layout::estimated_label_width_mm(text, font_mm) * FITTED_BOARD_PX_PER_MM;
            assert!(
                f64::from(measured_px) <= audit_px + f64::EPSILON,
                "{text} at fitted zoom measures {measured_px} px wide; audit allows {audit_px} px (update xtask/data/src/showcase/layout.rs)"
            );
        }
        Ok(())
    }
}
