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
use egui::{CornerRadius, Frame, InnerResponse, Layout, Margin, Sense, Stroke, Ui, Vec2};
use std::sync::Arc;

/// Space between the card border and the header's text or actions, in points.
const HEADER_SIDE_INSET: f32 = 16.0;

/// Height of a card header in points; a header whose text wraps is taller.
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
            ui.spacing_mut().item_spacing.y = 0.0;
            card_header(ui, title, caption, actions);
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

/// Draw the header row: actions from the right, then the title and caption in what is left.
///
/// The caption sits beside the title while both fit on one line. Otherwise it wraps under
/// the title and the header grows past [`CARD_HEADER_HEIGHT`]; the actions stay in the top row.
fn card_header(ui: &mut Ui, title: &str, caption: Option<&str>, actions: impl FnOnce(&mut Ui)) {
    let t = theme::tokens(ui.ctx());
    let width = ui.available_width();
    let (row, response) =
        ui.allocate_exact_size(Vec2::new(width, CARD_HEADER_HEIGHT), Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, title));
    let inner = row.shrink2(Vec2::new(HEADER_SIDE_INSET, 0.0));

    let mut right = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inner)
            .layout(Layout::right_to_left(egui::Align::Center)),
    );
    actions(&mut right);
    let used = right.min_rect();
    let text_right = if used.width() > 0.0 {
        used.min.x - theme::SPACE[1]
    } else {
        inner.max.x
    };
    let text_width = (text_right - inner.min.x).max(0.0);

    let title = ui.painter().layout(
        title.to_owned(),
        fonts::Role::Title.font(),
        t.text,
        text_width,
    );
    let caption_font = fonts::Role::Caption.font();
    let header_height;
    if let Some(caption) = caption {
        let gap = theme::SPACE[1] + ui.spacing().item_spacing.x;
        let one_line =
            ui.painter()
                .layout_no_wrap(caption.to_owned(), caption_font.clone(), t.muted);
        if title.size().x + gap + one_line.size().x <= text_width {
            let caption_x = inner.min.x + title.size().x + gap;
            header_height = header_height_for(title.size().y.max(one_line.size().y));
            let middle = row.min.y + header_height / 2.0;
            place_text(ui, inner.min.x, middle - title.size().y / 2.0, title);
            place_text(ui, caption_x, middle - one_line.size().y / 2.0, one_line);
        } else {
            let wrapped =
                ui.painter()
                    .layout(caption.to_owned(), caption_font, t.muted, text_width);
            let text_height = title.size().y + theme::SPACE[0] + wrapped.size().y;
            header_height = header_height_for(text_height);
            let top = row.min.y + (header_height - text_height) / 2.0;
            let caption_top = top + title.size().y + theme::SPACE[0];
            place_text(ui, inner.min.x, top, title);
            place_text(ui, inner.min.x, caption_top, wrapped);
        }
    } else {
        header_height = header_height_for(title.size().y);
        let top = row.min.y + (header_height - title.size().y) / 2.0;
        place_text(ui, inner.min.x, top, title);
    }

    let extra = header_height - CARD_HEADER_HEIGHT;
    if extra > 0.0 {
        ui.allocate_space(Vec2::new(width, extra));
    }
    ui.painter().hline(
        row.x_range(),
        row.min.y + header_height - 0.5,
        Stroke::new(theme::BORDER, t.line),
    );
}

/// Header height in whole points for a text block: 44, or more when wrapped lines need it.
fn header_height_for(text_height: f32) -> f32 {
    (text_height + 2.0 * theme::SPACE[1])
        .ceil()
        .max(CARD_HEADER_HEIGHT)
}

/// Add laid out text as a label with its top left corner at `x`, `y`.
fn place_text(ui: &mut Ui, x: f32, y: f32, galley: Arc<egui::Galley>) {
    let rect = egui::Rect::from_min_size(egui::pos2(x, y.round()), galley.size());
    ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::top_down(egui::Align::Min)),
    )
    .add(egui::Label::new(galley));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_kit::button::{Size, ghost_button};
    use crate::ui_kit::testing::{context, frame};
    use egui::Vec2;

    /// Where `exact` is painted, from the text shape itself.
    fn painted_text_bounds(output: &egui::FullOutput, exact: &str) -> Option<egui::Rect> {
        output.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == exact => {
                Some(text.galley.rect.translate(text.pos.to_vec2()))
            }
            _ => None,
        })
    }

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
            let card_response = card_flush(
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
            let card_response = card_flush(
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
        let out = frame(&ctx, vec![], |ui| {
            let card_response = card(ui, title, None, |_| {}, |_| {});
            card_min_x = card_response.response.rect.min.x;
        });
        let title_min_x = painted_text_bounds(&out, title).map(|r| r.min.x - card_min_x);
        let inset = HEADER_SIDE_INSET - 0.5..=HEADER_SIDE_INSET + theme::BORDER + 0.5;
        assert!(
            title_min_x.is_some_and(|x| inset.contains(&x)),
            "title painted {title_min_x:?} from the card edge, expected {inset:?}"
        );
    }

    /// A one line title and its short caption are painted in the middle of the 44 point row.
    #[test]
    fn short_header_text_is_vertically_centred() {
        let ctx = context(true);
        for caption in [None, Some("60 by 40 mm")] {
            let mut card_top = 0.0f32;
            let out = frame(&ctx, vec![], |ui| {
                let card_response = card(ui, "Board outline", caption, |_| {}, |_| {});
                card_top = card_response.response.rect.min.y;
            });
            let middle = card_top + theme::BORDER + CARD_HEADER_HEIGHT / 2.0;
            for words in ["Board outline"].into_iter().chain(caption) {
                let centre = painted_text_bounds(&out, words).map(|r| r.center().y);
                assert!(
                    centre.is_some_and(|y| (y - middle).abs() <= 1.5),
                    "{words:?} is centred at {centre:?}, expected {middle}"
                );
            }
        }
    }

    /// Header actions stay inside the card when a long caption wraps in a narrow panel,
    /// and the wrapped caption keeps clear of the actions, the title and the body.
    #[test]
    fn header_actions_stay_inside_when_the_caption_wraps_in_a_narrow_card() {
        let ctx = context(true);
        let long_caption =
            "A long caption that wraps across several lines in a narrow preferences panel.";
        let mut action_min_x = 0.0f32;
        let mut action_max_x = 0.0f32;
        let mut card_max_x = 0.0f32;
        let mut body_top = 0.0f32;
        let out = frame(&ctx, vec![], |ui| {
            ui.set_width(320.0);
            let card_response = card_flush(
                ui,
                "Keys",
                Some(long_caption),
                |ui| {
                    let action = ghost_button(
                        ui,
                        None,
                        "Reset all",
                        "Restore every shortcut to defaults",
                        Size::Small,
                        true,
                    )
                    .rect;
                    action_min_x = action.min.x;
                    action_max_x = action.max.x;
                },
                |ui| {
                    body_top = ui.label("Body marker").rect.min.y;
                },
            );
            card_max_x = card_response.response.rect.max.x;
        });
        let title = painted_text_bounds(&out, "Keys");
        let caption = painted_text_bounds(&out, long_caption);
        assert!(
            caption.is_some_and(|c| c.max.x <= action_min_x && c.max.y <= body_top),
            "caption {caption:?}, action from {action_min_x}, body from {body_top}"
        );
        assert!(
            title.zip(caption).is_some_and(|(t, c)| t.max.y <= c.min.y),
            "caption {caption:?} should sit under the title {title:?}"
        );
        assert!(
            action_max_x <= card_max_x + 0.5,
            "action edge {action_max_x} past card {card_max_x}"
        );
    }
}
