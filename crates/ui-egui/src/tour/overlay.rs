//! Tour spotlight overlay and step card (#770).
//!
//! While a tour runs, the window is dimmed everywhere except a cutout around
//! the control the step names, and a card with the step title, body and the
//! Back, Skip and Next buttons sits beside the cutout. Clicks on the dim strips
//! stop on the strips; the cutout has no blocker so the named control stays
//! usable. Steps with a cutout are not modal; full-screen dim steps use a modal card only.
//! Geometry comes from [`super::layout::step_layout`] and the target
//! rectangle from the anchor registry, recomputed every frame so scroll, resize
//! and scale changes follow.
//!
//! # Rules
//! - The card words are catalog keys read from the tour data, never literals.
//! - A tour that is not in the data (a test fixture) gets no overlay and the
//!   caller falls back to the small step panel.
//!
//! # Dependencies
//! - crates/ui-egui/src/tour/anchor.rs
//! - crates/ui-egui/src/tour/data.rs
//! - crates/ui-egui/src/tour/layout.rs
//! - crates/ui-egui/src/tour/state.rs
//! - crates/ui-egui/src/theme.rs
//! - crates/text/strings/en.json
//!
//! # Do not
//! - Let a dim strip click reach the widget underneath it.

use super::data::{Doc, Step, Tour};
use super::layout::{StepLayout, glide_hole, step_layout};
use super::state::{Controller, TourRecord};
use crate::tool_modifiers::{Held, Platform};
use egui::{
    Align2, Color32, Context, EventFilter, Id, LayerId, Order, Rect, RichText, Sense, Stroke,
    StrokeKind, UiKind, accesskit,
};
use pcbcraft_text::{lookup, t};
use std::collections::BTreeMap;

const GLIDE_SEC: f64 = 0.15;

fn card_shell() -> Id {
    Id::new("tour-card-shell")
}

fn hole_key() -> Id {
    Id::new("tour-hole-shown")
}

fn return_focus_key() -> Id {
    Id::new("tour-return-focus")
}

fn card_buttons_key() -> Id {
    Id::new("tour-card-buttons")
}

/// Drop any tour modal layer so the shell accepts input again when no overlay paints.
pub(crate) fn release_modal_layer(ctx: &Context) {
    ctx.memory_mut(|mem| mem.set_modal_layer(tour_modal_clear_layer()));
}

fn tour_modal_clear_layer() -> LayerId {
    LayerId::new(Order::Background, Id::new("tour-modal-clear"))
}

/// Spotlight steps lower the modal floor so a prior full-screen step does not block the cutout.
/// Full-screen dim steps claim the tour card layer. Idle overlay passes do not touch modal state.
fn sync_tour_modal_layer(ctx: &Context, layout: &StepLayout, full_screen_card: Option<LayerId>) {
    let layer = if layout.hole.is_some() {
        tour_modal_clear_layer()
    } else {
        full_screen_card.unwrap_or_else(tour_modal_clear_layer)
    };
    ctx.memory_mut(|mem| mem.set_modal_layer(layer));
}

/// Paint the overlay and card for the running tour step.
///
/// Returns true when a card was painted. False means no tour is running or the
/// running tour has no step data, so the caller may show the plain panel.
pub(crate) fn paint_step_overlay(
    ctx: &Context,
    ctrl: &mut Controller,
    progress: &mut BTreeMap<String, TourRecord>,
    tours: &Doc,
    muted: Color32,
    accent: Color32,
) -> bool {
    apply_pending_focus_return(ctx);
    let Some((meta, index)) = ctrl.active().map(|(m, s)| (m.clone(), s as usize)) else {
        return false;
    };
    let Some(tour) = tours.tour.iter().find(|t| t.id == meta.id) else {
        return false;
    };
    let Some(step) = tour.steps.get(index) else {
        return false;
    };
    let screen = ctx.content_rect();
    let target = super::anchor::lookup(ctx, &step.target);
    let layout = step_layout(screen, &step.target, target, &step.placement);
    let shown_hole = animated_hole(ctx, layout.hole, &meta.id, index);
    paint_dim(ctx, screen, shown_hole, accent);
    let shown = Shown { tour, step, index };
    let modal_layer = paint_card(ctx, ctrl, progress, &shown, &layout, muted, accent);
    handle_keyboard(ctx, ctrl, progress, &step.target);
    if ctrl.active().is_some() {
        sync_tour_modal_layer(ctx, &layout, modal_layer);
    }
    true
}

/// Last frame's cutout for glide tests.
#[cfg(test)]
pub(crate) fn test_shown_hole(ctx: &Context) -> Option<Rect> {
    ctx.data(|d| d.get_temp(hole_key()))
}

fn reduced_motion(ctx: &Context) -> bool {
    ctx.global_style().animation_time <= 0.0
}

fn animated_hole(ctx: &Context, target: Option<Rect>, tour_id: &str, step: usize) -> Option<Rect> {
    let Some(target) = target else {
        ctx.data_mut(|d| d.remove::<Rect>(hole_key()));
        return None;
    };
    let now = ctx.input(|i| i.time);
    let reduced = reduced_motion(ctx);
    let step_key = (tour_id.to_owned(), step);
    let step_id = Id::new("tour-hole-step-key");
    let anim_id = Id::new("tour-hole-anim");
    let prev_step = ctx.data(|d| d.get_temp::<(String, usize)>(step_id));
    let prev_shown = ctx.data(|d| d.get_temp::<Rect>(hole_key()));
    let (start, from_rect) = if prev_step.as_ref() != Some(&step_key) {
        let from = prev_shown.unwrap_or(target);
        ctx.data_mut(|d| {
            d.insert_temp(step_id, step_key);
            d.insert_temp(anim_id, (now, from));
        });
        (now, from)
    } else {
        ctx.data(|d| d.get_temp::<(f64, Rect)>(anim_id).unwrap_or((now, target)))
    };
    let progress = if reduced || from_rect == target {
        1.0
    } else {
        ((now - start) / GLIDE_SEC) as f32
    };
    let shown = glide_hole(from_rect, target, progress, reduced);
    ctx.data_mut(|d| d.insert_temp(hole_key(), shown));
    if progress < 1.0 && !reduced {
        ctx.request_repaint();
    }
    Some(shown)
}

fn paint_dim(ctx: &Context, screen: Rect, hole: Option<Rect>, accent: Color32) {
    let dim = crate::theme::tokens(ctx).scrim;
    let Some(hole) = hole else {
        paint_dim_strip(ctx, 0, screen, dim, true);
        return;
    };
    let strips = [
        Rect::from_min_max(screen.min, egui::pos2(screen.max.x, hole.min.y)),
        Rect::from_min_max(egui::pos2(screen.min.x, hole.max.y), screen.max),
        Rect::from_min_max(
            egui::pos2(screen.min.x, hole.min.y),
            egui::pos2(hole.min.x, hole.max.y),
        ),
        Rect::from_min_max(
            egui::pos2(hole.max.x, hole.min.y),
            egui::pos2(screen.max.x, hole.max.y),
        ),
    ];
    for (i, strip) in strips.into_iter().enumerate() {
        if strip.width() > 0.0 && strip.height() > 0.0 {
            paint_dim_strip(ctx, i, strip, dim, true);
        }
    }
    let painter = ctx.layer_painter(LayerId::new(Order::Foreground, Id::new("tour-hole-ring")));
    painter.rect_stroke(
        hole,
        crate::theme::RADIUS_CARD,
        Stroke::new(2.0, accent),
        StrokeKind::Outside,
    );
}

fn paint_dim_strip(ctx: &Context, index: usize, rect: Rect, dim: Color32, block_clicks: bool) {
    egui::Area::new(Id::new(("tour-dim", index)))
        .order(Order::Foreground)
        .fixed_pos(rect.min)
        .interactable(block_clicks)
        .show(ctx, |ui| {
            ui.set_min_size(rect.size());
            let local = ui.max_rect();
            ui.ctx()
                .accesskit_node_builder(ui.unique_id(), |node| node.set_hidden());
            ui.painter().rect_filled(local, 0.0, dim);
            if block_clicks {
                let block = ui.interact(local, Id::new(("tour-dim-hit", index)), Sense::click());
                block.ctx.accesskit_node_builder(block.id, |node| {
                    node.set_role(accesskit::Role::GenericContainer);
                    node.set_hidden();
                });
            }
        });
}

/// The step being shown and where it sits in its tour.
#[derive(Clone, Copy)]
struct Shown<'a> {
    tour: &'a Tour,
    step: &'a Step,
    index: usize,
}

fn paint_card(
    ctx: &Context,
    ctrl: &mut Controller,
    progress: &mut BTreeMap<String, TourRecord>,
    shown: &Shown<'_>,
    layout: &StepLayout,
    muted: Color32,
    accent: Color32,
) -> Option<LayerId> {
    let Shown { tour, step, index } = *shown;
    let title = lookup(&step.title, &[]);
    let body = lookup(&step.body, &[]);
    let step_text = t!(
        "tour.runner.step",
        step = index + 1,
        total = tour.steps.len()
    );
    let description = format!("{body} {step_text}");
    let spotlight_step = layout.hole.is_some();
    let base = egui::Area::new(card_shell())
        .order(Order::Foreground)
        .fixed_pos(layout.card.min)
        .pivot(Align2::LEFT_TOP)
        .interactable(true);
    let area = if spotlight_step {
        base
    } else {
        base.kind(UiKind::Modal)
    };
    let layer = area.layer();
    let mut button_ids = Vec::new();
    area.show(ctx, |ui| {
        ui.set_min_size(layout.card.size());
        ui.set_max_size(layout.card.size());
        let shell = ui.interact(
            ui.max_rect(),
            card_shell(),
            Sense::focusable_noninteractive(),
        );
        shell.ctx.accesskit_node_builder(shell.id, |node| {
            node.set_role(accesskit::Role::Dialog);
            node.set_label(title.as_str());
            node.set_description(description);
        });
        egui::Frame::popup(ui.style())
            .fill(ui.style().visuals.window_fill)
            .show(ui, |ui| {
                ui.set_width(layout.card.width());
                ui.label(RichText::new(&title).strong().color(accent));
                ui.label(&body);
                ui.add_space(6.0);
                let counter = ui
                    .label(crate::fonts::caption(&step_text).color(muted))
                    .on_hover_text(t!("tour.runner.step.tip"));
                ui.ctx().accesskit_node_builder(counter.id, |node| {
                    node.set_role(accesskit::Role::Status);
                    node.set_live(accesskit::Live::Polite);
                    node.set_label(step_text.as_str());
                });
                ui.horizontal_wrapped(|ui| {
                    if index > 0 {
                        let back = ui
                            .button(t!("tour.runner.back"))
                            .on_hover_text(t!("tour.runner.back.tip"));
                        if back.clicked() {
                            on_back(ctrl, progress);
                        }
                        button_ids.push(back.id);
                    }
                    let skip = ui
                        .button(t!("tour.runner.skip"))
                        .on_hover_text(t!("tour.runner.skip.tip"));
                    if skip.clicked() {
                        end_and_focus(ctx, ctrl, progress, &step.target);
                    }
                    button_ids.push(skip.id);
                    if step.wait_for.is_some() {
                        let try_it = ui
                            .button(t!("tour.runner.try_it"))
                            .on_hover_text(t!("tour.runner.try_it.tip"));
                        if try_it.clicked() {
                            focus_target(ctx, &step.target);
                        }
                        button_ids.push(try_it.id);
                    }
                    // Nothing watches `wait_for` yet, so Next stays the way on.
                    let next = ui
                        .button(t!("tour.runner.next"))
                        .on_hover_text(t!("tour.runner.next.tip"));
                    if next.clicked() {
                        on_advance(ctx, ctrl, progress, &step.target);
                    }
                    button_ids.push(next.id);
                });
                let try_target = step
                    .wait_for
                    .is_some()
                    .then_some(step.target.as_str())
                    .filter(|t| !t.is_empty() && *t != "none");
                keep_focus_in_card(ui, &button_ids, try_target);
            });
    });
    ctx.data_mut(|d| d.insert_temp(card_buttons_key(), button_ids));
    if spotlight_step { None } else { Some(layer) }
}

fn keep_focus_in_card(ui: &mut egui::Ui, buttons: &[Id], try_target: Option<&str>) {
    let Some(&first) = buttons.first() else {
        return;
    };
    let ctx = ui.ctx();
    let focused = ctx.memory(|m| m.focused());
    if let (Some(id), Some(target)) = (focused, try_target)
        && super::anchor::lookup_focus(ctx, target) == Some(id)
    {
        return;
    }
    let Some((focused, at)) =
        focused.and_then(|id| buttons.iter().position(|b| *b == id).map(|at| (id, at)))
    else {
        ctx.memory_mut(|m| m.request_focus(first));
        return;
    };
    ctx.memory_mut(|m| {
        m.set_focus_lock_filter(
            focused,
            EventFilter {
                tab: true,
                // Left and Right step through the tour instead of moving focus.
                horizontal_arrows: true,
                escape: true,
                ..Default::default()
            },
        );
    });
    if ctx.input(|i| i.key_pressed(egui::Key::Tab)) {
        let platform = Platform::of(ctx);
        let back = ctx.input(|i| Held::new(i.modifiers, platform).shift);
        let step = if back { buttons.len() - 1 } else { 1 };
        if let Some(&next) = buttons.get((at + step) % buttons.len()) {
            ctx.memory_mut(|m| m.request_focus(next));
        }
    }
}

fn on_back(ctrl: &mut Controller, progress: &mut BTreeMap<String, TourRecord>) {
    ctrl.back(progress);
}

fn on_advance(
    ctx: &Context,
    ctrl: &mut Controller,
    progress: &mut BTreeMap<String, TourRecord>,
    target: &str,
) {
    let was_active = ctrl.active().is_some();
    ctrl.advance(progress);
    if was_active && ctrl.active().is_none() {
        schedule_focus_return(ctx, target);
    }
}

fn end_and_focus(
    ctx: &Context,
    ctrl: &mut Controller,
    progress: &mut BTreeMap<String, TourRecord>,
    target: &str,
) {
    if ctrl.active().is_some() {
        ctrl.skip(progress);
        schedule_focus_return(ctx, target);
    }
}

fn focus_target(ctx: &Context, target: &str) {
    if let Some(id) = super::anchor::lookup_focus(ctx, target) {
        ctx.memory_mut(|m| m.request_focus(id));
    }
}

fn schedule_focus_return(ctx: &Context, target: &str) {
    if let Some(id) = super::anchor::lookup_focus(ctx, target) {
        ctx.data_mut(|d| d.insert_temp(return_focus_key(), id));
    }
}

fn apply_pending_focus_return(ctx: &Context) {
    let pending = ctx.data(|d| d.get_temp::<Id>(return_focus_key()));
    if let Some(id) = pending {
        ctx.data_mut(|d| d.remove::<Id>(return_focus_key()));
        ctx.memory_mut(|m| m.request_focus(id));
    }
}

/// Handle keyboard navigation for the tour card.
fn handle_keyboard(
    ctx: &Context,
    ctrl: &mut Controller,
    progress: &mut BTreeMap<String, TourRecord>,
    target: &str,
) {
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        end_and_focus(ctx, ctrl, progress, target);
    }
    if ctrl.active().is_some() && !ctx.text_edit_focused() {
        let on_card = ctx.memory(|m| m.focused()).is_some_and(|id| {
            ctx.data(|d| {
                d.get_temp::<Vec<Id>>(card_buttons_key())
                    .is_some_and(|buttons| buttons.contains(&id))
            })
        });
        if on_card {
            if ctx.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
                on_advance(ctx, ctrl, progress, target);
            } else if ctx.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
                on_back(ctrl, progress);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_kit::testing::{context, frame};

    #[test]
    fn reduced_motion_snaps_the_hole_in_overlay() -> Result<(), String> {
        let ctx = context(true);
        ctx.global_style_mut(|s| s.animation_time = 0.0);
        let from = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(40.0, 40.0));
        let to = Rect::from_min_size(egui::pos2(120.0, 80.0), egui::vec2(50.0, 50.0));
        frame(&ctx, vec![], |ui| {
            let _ = animated_hole(ui.ctx(), Some(to), "probe", 0);
            ui.ctx().data_mut(|d| d.insert_temp(hole_key(), from));
            let _ = animated_hole(ui.ctx(), Some(to), "probe", 1);
        });
        let hole = test_shown_hole(&ctx).ok_or("hole was stored")?;
        assert_eq!(hole, to);
        Ok(())
    }
}
