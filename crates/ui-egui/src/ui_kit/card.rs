//! Card: a panel-coloured box with a header of at least 44 points and a padded body.
//!
//! Context: design system 5.16. Cards group the fields of a page or dialog; the
//! page behind them is `ground`, so the card's `panel` fill and 1 px `line` border
//! lift it.
//! Local rules: header is Title plus an optional muted caption and right-aligned
//! actions; body padding is 8 by 16.
//!
//! # Dependencies
//! - crates/ui-egui/src/theme.rs
//! - crates/ui-egui/src/fonts.rs
//!
//! # Do not
//! - Nest a card inside a card.
use crate::fonts;
use crate::theme::{self, RADIUS_CARD};
use egui::{CornerRadius, Frame, InnerResponse, Layout, Margin, Stroke, Ui, Vec2};

const HEADER_SIDE_INSET: f32 = 16.0;

/// Height of a card header in points.
pub const CARD_HEADER_HEIGHT: f32 = 44.0;

/// Draw a card with `title`, an optional `caption`, header `actions` and a `body`.
///
/// Why: one container for grouped settings, so spacing and borders never drift.
///
/// # Rules
/// - The card fills the available width.
/// - The header has a 1 px `line` rule under it; the body is inset 8 by 16.
///
/// # Dependencies
/// - crates/ui-egui/src/theme.rs
///
/// # Do not
/// - Pass an empty `title`; a card without a name is a plain frame.
pub fn card<R>(
    ui: &mut Ui,
    title: &str,
    caption: Option<&str>,
    actions: impl FnOnce(&mut Ui),
    body: impl FnOnce(&mut Ui) -> R,
) -> InnerResponse<R> {
    card_with_margin(ui, title, caption, actions, Margin::symmetric(16, 8), body)
}

/// A card whose body has no padding. A table or a list runs from edge to edge.
///
/// Why: rows and table heads draw their own 12 point inset and divider; padding the body
/// as well would shrink them away from the card border.
///
/// # Rules
/// - Same header as [`card`]; the body gets the card's full width.
///
/// # Do not
/// - Put loose text in the body; use [`card`].
pub fn card_flush<R>(
    ui: &mut Ui,
    title: &str,
    caption: Option<&str>,
    actions: impl FnOnce(&mut Ui),
    body: impl FnOnce(&mut Ui) -> R,
) -> InnerResponse<R> {
    card_with_margin(ui, title, caption, actions, Margin::ZERO, body)
}

fn card_with_margin<R>(
    ui: &mut Ui,
    title: &str,
    caption: Option<&str>,
    actions: impl FnOnce(&mut Ui),
    margin: Margin,
    body: impl FnOnce(&mut Ui) -> R,
) -> InnerResponse<R> {
    let t = theme::tokens(ui.ctx());
    Frame::new()
        .fill(t.panel)
        .stroke(Stroke::new(theme::BORDER, t.line))
        .corner_radius(CornerRadius::same(RADIUS_CARD))
        .inner_margin(Margin::ZERO)
        .show(ui, |ui| {
            let width = ui.available_width();
            ui.spacing_mut().item_spacing.y = 0.0;
            let header = ui.allocate_ui_with_layout(
                Vec2::new(width, CARD_HEADER_HEIGHT),
                Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_min_width(width);
                    ui.set_max_width(width);
                    ui.set_min_height(CARD_HEADER_HEIGHT);
                    ui.horizontal(|ui| {
                        ui.set_min_height(CARD_HEADER_HEIGHT);
                        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.add_space(HEADER_SIDE_INSET);
                            actions(ui);
                            ui.vertical(|ui| {
                                ui.set_max_width(ui.available_width().max(0.0));
                                ui.spacing_mut().item_spacing.y = theme::SPACE[1];
                                ui.label(fonts::title(title).color(t.text));
                                if let Some(caption) = caption {
                                    ui.add(
                                        egui::Label::new(fonts::caption(caption).color(t.muted))
                                            .wrap(),
                                    );
                                }
                            });
                            ui.add_space(HEADER_SIDE_INSET);
                        });
                    });
                },
            );
            let rect = header.response.rect;
            header
                .response
                .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, title));
            ui.painter().hline(
                rect.x_range(),
                rect.max.y - 0.5,
                Stroke::new(theme::BORDER, t.line),
            );
            Frame::new()
                .inner_margin(margin)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = if margin == Margin::ZERO {
                        0.0
                    } else {
                        theme::SPACE[1]
                    };
                    body(ui)
                })
                .inner
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_kit::button::{Size, ghost_button};
    use crate::ui_kit::testing::{context, frame};
    use egui::Vec2;

    /// The header is 44 high, so the card is at least that tall.
    #[test]
    fn card_is_at_least_header_tall_and_fills_the_width() {
        let ctx = context(true);
        let mut size = Vec2::ZERO;
        frame(&ctx, vec![], |ui| {
            size = card(
                ui,
                "Board outline",
                Some("60 by 40 mm"),
                |_| {},
                |ui| {
                    ui.label("Body");
                },
            )
            .response
            .rect
            .size();
        });
        assert!(size.y >= CARD_HEADER_HEIGHT + 16.0, "{size:?}");
        assert!(size.x > 700.0, "{size:?}");
    }

    /// A short title-only header reserves 44 points, not the rest of the card.
    #[test]
    fn body_starts_within_the_reserved_header_on_a_title_only_card() {
        let ctx = context(true);
        let mut body_top = f32::INFINITY;
        let mut card_top = 0.0f32;
        frame(&ctx, vec![], |ui| {
            let card_response = card(
                ui,
                "Title only",
                None,
                |_| {},
                |ui| {
                    body_top = ui.label("Body marker").rect.min.y;
                },
            );
            card_top = card_response.response.rect.min.y;
        });
        let header_bottom = card_top + CARD_HEADER_HEIGHT;
        assert!(
            body_top >= header_bottom - 0.5,
            "body at {body_top}, expected at least {header_bottom}"
        );
        assert!(
            body_top <= header_bottom + 1.0,
            "body at {body_top}, expected near {header_bottom}"
        );
    }

    /// A header action must not inflate the header to the full card height.
    #[test]
    fn body_starts_within_the_reserved_header_when_a_header_action_is_present() {
        let ctx = context(true);
        let mut body_top = f32::INFINITY;
        let mut card_top = 0.0f32;
        frame(&ctx, vec![], |ui| {
            ui.set_height(200.0);
            let card_response = card(
                ui,
                "With action",
                None,
                |ui| {
                    let _ = ghost_button(ui, None, "Reset", "Restore defaults", Size::Small, true);
                },
                |ui| {
                    body_top = ui.label("Body marker").rect.min.y;
                },
            );
            card_top = card_response.response.rect.min.y;
        });
        let header_bottom = card_top + CARD_HEADER_HEIGHT;
        assert!(
            body_top >= header_bottom - 0.5,
            "body at {body_top}, expected at least {header_bottom}"
        );
        assert!(
            body_top <= header_bottom + 1.0,
            "body at {body_top}, expected near {header_bottom}"
        );
    }

    /// Title text sits 16 points inside the card border on the left.
    #[test]
    fn title_starts_sixteen_points_inside_the_card() {
        let ctx = context(true);
        let title = "Header inset check";
        let mut card_min_x = 0.0f32;
        let mut title_min_x = None::<f32>;
        let out = frame(&ctx, vec![], |ui| {
            let card_response = card(ui, title, None, |_| {}, |_| {});
            card_min_x = card_response.response.rect.min.x;
        });
        if let Some(update) = out.platform_output.accesskit_update {
            for (_, node) in &update.nodes {
                if node.label() == Some(title) {
                    if let Some(b) = node.bounds() {
                        title_min_x = Some(b.x0 as f32);
                        break;
                    }
                }
            }
        }
        assert!(
            matches!(title_min_x, Some(x) if x >= card_min_x + HEADER_SIDE_INSET - 0.5),
            "title bounds {title_min_x:?}, card min x {card_min_x}"
        );
    }

    /// Header actions stay inside the card when a long caption wraps in a narrow panel.
    #[test]
    fn header_actions_stay_inside_when_the_caption_wraps_in_a_narrow_card() {
        let ctx = context(true);
        let long_caption =
            "A long caption that wraps across several lines in a narrow preferences panel.";
        let mut action_max_x = 0.0f32;
        let mut card_max_x = 0.0f32;
        frame(&ctx, vec![], |ui| {
            ui.set_width(320.0);
            let card_response = card(
                ui,
                "Keys",
                Some(long_caption),
                |ui| {
                    action_max_x = ghost_button(
                        ui,
                        None,
                        "Reset all",
                        "Restore every shortcut to defaults",
                        Size::Small,
                        true,
                    )
                    .rect
                    .max
                    .x;
                },
                |_| {},
            );
            card_max_x = card_response.response.rect.max.x;
        });
        assert!(
            action_max_x <= card_max_x + 0.5,
            "action edge {action_max_x} past card {card_max_x}"
        );
    }
}
