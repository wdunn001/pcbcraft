//! Modal dialog frame: dimmed scrim, header, optional tab row, scrolling body, footer.
//!
//! # Rules
//! - Built on `egui::Modal`. Header 40. Footer 48. Body padding 16.
//! - Escape cancels. Enter runs the primary action unless a text box has focus.
//! # Dependencies
//! - crates/ui-egui/src/theme.rs (dialog colours)
//! - crates/ui-egui/src/ui_kit/button.rs (footer buttons)
//! - crates/ui-egui/src/ui_kit/tab_bar.rs (page tabs)
//! # Do not
//! - Close on a click outside. Unsaved settings would be lost by accident.
//! - Put a side list of pages in a dialog. Pages are tabs at the top.
use super::button::{self, Size};
use super::icons;
use super::tab_bar::{self, TabItem, TabSize};
use crate::fonts;
use crate::theme::{self, RADIUS_CARD};
use egui::{
    Color32, Context, CornerRadius, Frame, Id, Key, Layout, Margin, Modal, Modifiers, Popup,
    ScrollArea, Sense, Stroke, Ui, Vec2,
};

/// Header height in points.
pub const HEADER_HEIGHT: f32 = 40.0;
/// Footer height in points.
pub const FOOTER_HEIGHT: f32 = 48.0;
/// Body padding in points.
pub const BODY_PADDING: i8 = 16;

/// What a dialog shows.
#[derive(Clone, Debug)]
pub struct Dialog<'a> {
    /// Stable id of the dialog.
    pub id: &'a str,
    /// Title, in the header.
    pub title: &'a str,
    /// Width in points.
    pub width: f32,
    /// Tabs at the top of the dialog; empty for none.
    pub tabs: &'a [TabItem<'a>],
    /// Muted note in the footer, left of or above the action buttons.
    pub note: Option<&'a str>,
    /// The secondary button as (label, tooltip); `None` for a single-button dialog.
    pub cancel: Option<(&'a str, &'a str)>,
    /// The primary button as (label, tooltip).
    pub primary: (&'a str, &'a str),
}

/// What the person did this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Still open.
    Open,
    /// The primary action ran (button or Enter).
    Primary,
    /// Cancelled (Cancel, the close button or Escape).
    Cancel,
}

const FOOTER_HPAD: f32 = 16.0;
const FOOTER_ITEM_GAP: f32 = 8.0;
/// When less than this width remains beside the buttons, the note moves above them.
const FOOTER_NOTE_MIN_BESIDE: f32 = 64.0;

// Last footer `Rect` from `show_with_extra`, for unit tests that assert layout.
#[cfg(test)]
thread_local! {
    static LAST_FOOTER_RECT: std::cell::RefCell<Option<egui::Rect>> =
        const { std::cell::RefCell::new(None) };
}

/// Response rects from the last `show_with_extra` frame, for unit tests that click footer controls.
#[cfg(test)]
#[derive(Default, Clone, Copy)]
pub(crate) struct FooterControlRects {
    pub close: Option<egui::Rect>,
    pub reset: Option<egui::Rect>,
    pub primary: Option<egui::Rect>,
    pub cancel: Option<egui::Rect>,
    pub note: Option<egui::Rect>,
}

#[cfg(test)]
thread_local! {
    static LAST_FOOTER_CONTROLS: std::cell::RefCell<FooterControlRects> =
        const { std::cell::RefCell::new(FooterControlRects {
            close: None,
            reset: None,
            primary: None,
            cancel: None,
            note: None,
        }) };
}

/// Take the footer control rects recorded on the previous `show_with_extra` frame.
#[cfg(test)]
pub(crate) fn take_footer_control_rects() -> FooterControlRects {
    LAST_FOOTER_CONTROLS.with(|slot| slot.replace(FooterControlRects::default()))
}

enum FooterNotePlacement {
    Beside { note_width: f32 },
    Above,
}

/// Width in points for one footer button label.
fn button_width(ctx: &Context, label: &str, with_icon: bool) -> f32 {
    let font = fonts::Role::Button.font();
    let text_w = ctx.fonts_mut(|f| {
        f.layout_no_wrap(label.to_owned(), font, Color32::PLACEHOLDER)
            .size()
            .x
    });
    let icon_w = if with_icon { icons::ICON_SIZE } else { 0.0 };
    let gap = if with_icon && text_w > 0.0 { 6.0 } else { 0.0 };
    text_w + icon_w + gap + 2.0 * Size::Normal.padding()
}

/// Width in points for every footer action button in reading order.
fn footer_actions_width(ctx: &Context, dialog: &Dialog<'_>, extra: Option<(&str, &str)>) -> f32 {
    let mut w = 0.0;
    let mut first = true;
    let mut add = |chunk: f32| {
        if !first {
            w += FOOTER_ITEM_GAP;
        }
        w += chunk;
        first = false;
    };
    if let Some((label, _)) = extra {
        add(button_width(ctx, label, true));
    }
    add(button_width(ctx, dialog.primary.0, false));
    if let Some((label, _)) = dialog.cancel {
        add(button_width(ctx, label, false));
    }
    w
}

/// Size of a wrapped caption at `width`.
fn wrapped_caption_size(ctx: &Context, text: &str, width: f32) -> Vec2 {
    if width <= 0.0 {
        return Vec2::ZERO;
    }
    let font = fonts::Role::Caption.font();
    let mut job = egui::text::LayoutJob::simple(text.to_owned(), font, Color32::PLACEHOLDER, width);
    job.wrap.max_width = width;
    ctx.fonts_mut(|f| f.layout_job(job)).size()
}

/// How the footer lays out its note and how tall the footer row must be.
fn footer_plan(
    ctx: &Context,
    dialog: &Dialog<'_>,
    extra: Option<(&str, &str)>,
    inner_width: f32,
) -> (FooterNotePlacement, f32, f32) {
    let note = dialog.note.unwrap_or("");
    let actions_w = footer_actions_width(ctx, dialog, extra);
    let beside_note_w = (inner_width - actions_w - FOOTER_ITEM_GAP).max(0.0);
    if note.is_empty() {
        let button_row = theme::CONTROL_HEIGHT;
        let vertical_pad = ((FOOTER_HEIGHT - button_row) * 0.5).max(0.0);
        return (
            FooterNotePlacement::Beside { note_width: 0.0 },
            FOOTER_HEIGHT,
            vertical_pad,
        );
    }
    let stack = beside_note_w < FOOTER_NOTE_MIN_BESIDE;
    let note_size = if stack {
        wrapped_caption_size(ctx, note, inner_width)
    } else {
        wrapped_caption_size(ctx, note, beside_note_w)
    };
    let button_row = theme::CONTROL_HEIGHT;
    let default_pad = ((FOOTER_HEIGHT - button_row) * 0.5).max(0.0);
    let row_content = note_size.y.max(button_row);
    let height = if stack {
        default_pad + note_size.y + FOOTER_ITEM_GAP + button_row + default_pad
    } else {
        row_content + default_pad * 2.0
    };
    let height = height.max(FOOTER_HEIGHT);
    let vertical_pad = if stack {
        default_pad
    } else {
        ((height - row_content) * 0.5).max(0.0)
    };
    let placement = if stack {
        FooterNotePlacement::Above
    } else {
        FooterNotePlacement::Beside {
            note_width: beside_note_w,
        }
    };
    (placement, height, vertical_pad)
}

/// Show a modal dialog for one frame and report what happened.
/// # Rules
/// - `tab` is the selected tab index when `dialog.tabs` is not empty.
/// - The body callback receives that index after the tab row updates, so its page matches the active tab on the same frame.
/// - The body scrolls. Its height is bounded by 80 percent of the window.
/// - Escape returns `Cancel` unless a popup is open. Enter returns `Primary` unless a text box is being typed in.
/// - Clicks outside the dialog do nothing.
/// # Dependencies
/// - crates/ui-egui/src/ui_kit/button.rs (footer buttons)
/// - crates/ui-egui/src/ui_kit/tab_bar.rs (page tabs)
/// # Do not
/// - Call it when the dialog is closed. The caller owns the open flag.
pub fn show(
    ctx: &Context,
    dialog: &Dialog<'_>,
    tab: &mut usize,
    body: impl FnOnce(&mut Ui, usize),
) -> Outcome {
    show_with_extra(ctx, dialog, tab, None, false, body).0
}

/// Like [`show`], with one extra secondary button at the left of the footer.
///
/// Why: Preferences has a Reset to defaults button that is neither Cancel nor Done. The
/// footer keeps a left note and right-aligned action buttons, as in `docs/design-system.md`.
///
/// # Rules
/// - `extra` is (label, tooltip); the second value is true on the frame it was pressed.
/// - When `suppress_shortcuts` is true, Escape and Enter do not change the outcome, and Close,
///   Cancel and the primary button do not run; another window owns the keyboard.
/// - Everything else behaves as in [`show`].
///
/// # Dependencies
/// - crates/ui-egui/src/ui_kit/button.rs
///
/// # Do not
/// - Use it for a destructive action without a confirmation the caller owns.
pub fn show_with_extra(
    ctx: &Context,
    dialog: &Dialog<'_>,
    tab: &mut usize,
    extra: Option<(&str, &str)>,
    suppress_shortcuts: bool,
    body: impl FnOnce(&mut Ui, usize),
) -> (Outcome, bool) {
    let t = theme::tokens(ctx);
    let mut outcome = Outcome::Open;
    let mut extra_pressed = false;
    // A box that gave up focus this frame because Enter committed it must not also
    // press the primary button, so what was focused at the start counts as typing.
    let typing_at_start = ctx.egui_wants_keyboard_input();
    let footer_actions_enabled = !suppress_shortcuts;
    let inner_footer_w = dialog.width - 2.0 * FOOTER_HPAD;
    let (note_placement, footer_height, footer_vertical_pad) =
        footer_plan(ctx, dialog, extra, inner_footer_w);
    let frame = Frame::new()
        .fill(t.panel)
        .stroke(Stroke::new(theme::BORDER, t.edge))
        .corner_radius(CornerRadius::same(RADIUS_CARD))
        .inner_margin(Margin::ZERO);
    let max_body = (ctx.content_rect().height() * 0.8
        - HEADER_HEIGHT
        - footer_height
        - if dialog.tabs.is_empty() {
            0.0
        } else {
            theme::BAR_HEIGHT
        })
    .max(120.0);
    Modal::new(Id::new(("pcbcraft-dialog", dialog.id)))
        .backdrop_color(t.scrim)
        .frame(frame)
        .show(ctx, |ui| {
            #[cfg(test)]
            LAST_FOOTER_CONTROLS.with(|slot| *slot.borrow_mut() = FooterControlRects::default());
            ui.set_width(dialog.width);
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            // Header: title left, close right, rule under it.
            let (header, _) =
                ui.allocate_exact_size(Vec2::new(dialog.width, HEADER_HEIGHT), Sense::hover());
            let inner = header.shrink2(Vec2::new(16.0, 0.0));
            let mut left = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(inner)
                    .layout(Layout::left_to_right(egui::Align::Center)),
            );
            left.label(fonts::title(dialog.title).color(t.text));
            let mut right = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(inner)
                    .layout(Layout::right_to_left(egui::Align::Center)),
            );
            let close = button::icon_button(
                &mut right,
                icons::CLOSE,
                "Close",
                "Close without saving",
                Size::Normal,
                footer_actions_enabled,
            );
            #[cfg(test)]
            LAST_FOOTER_CONTROLS.with(|slot| slot.borrow_mut().close = Some(close.rect));
            if close.clicked() {
                outcome = Outcome::Cancel;
            }
            ui.painter().hline(
                header.x_range(),
                header.max.y - 0.5,
                Stroke::new(theme::BORDER, t.line),
            );
            // Tab row.
            if !dialog.tabs.is_empty() {
                let (row, _) = ui.allocate_exact_size(
                    Vec2::new(dialog.width, theme::BAR_HEIGHT),
                    Sense::hover(),
                );
                let mut tabs_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(row.shrink2(Vec2::new(8.0, 0.0)))
                        .layout(Layout::top_down(egui::Align::Min)),
                );
                let mut pick = None;
                tab_bar::tab_bar(
                    &mut tabs_ui,
                    ("dialog-tabs", dialog.id),
                    tab,
                    dialog.tabs,
                    TabSize::Aside,
                    tab_bar::TabBarExtras::minimal(&mut pick),
                );
                ui.painter().hline(
                    row.x_range(),
                    row.max.y - 0.5,
                    Stroke::new(theme::BORDER, t.line),
                );
            }
            // Scrolling body.
            ScrollArea::vertical()
                .id_salt(("dialog-body", dialog.id))
                .max_height(max_body)
                .min_scrolled_height(max_body)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    Frame::new()
                        .inner_margin(Margin::same(BODY_PADDING))
                        .show(ui, |ui| {
                            ui.set_width(dialog.width - 2.0 * f32::from(BODY_PADDING));
                            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                            body(ui, *tab);
                        });
                });
            // Footer: optional extra left; note left of or above the action buttons.
            let (footer, _) =
                ui.allocate_exact_size(Vec2::new(dialog.width, footer_height), Sense::hover());
            #[cfg(test)]
            LAST_FOOTER_RECT.with(|slot| *slot.borrow_mut() = Some(footer));
            ui.painter().hline(
                footer.x_range(),
                footer.min.y + 0.5,
                Stroke::new(theme::BORDER, t.line),
            );
            let inner = footer.shrink2(Vec2::new(FOOTER_HPAD, 0.0));
            let mut paint_reset = |ui: &mut Ui| {
                if let Some((label, tip)) = extra {
                    let reset = button::secondary_button(
                        ui,
                        Some(icons::REFRESH),
                        label,
                        tip,
                        Size::Normal,
                        footer_actions_enabled,
                    );
                    #[cfg(test)]
                    LAST_FOOTER_CONTROLS.with(|slot| slot.borrow_mut().reset = Some(reset.rect));
                    extra_pressed = reset.clicked();
                }
            };
            let mut paint_primary_and_cancel = |ui: &mut Ui| {
                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    let primary = button::primary_button(
                        ui,
                        None,
                        dialog.primary.0,
                        dialog.primary.1,
                        Size::Normal,
                        footer_actions_enabled,
                    );
                    #[cfg(test)]
                    LAST_FOOTER_CONTROLS
                        .with(|slot| slot.borrow_mut().primary = Some(primary.rect));
                    if primary.clicked() {
                        outcome = Outcome::Primary;
                    }
                    if let Some((label, tip)) = dialog.cancel {
                        let cancel = button::secondary_button(
                            ui,
                            None,
                            label,
                            tip,
                            Size::Normal,
                            footer_actions_enabled,
                        );
                        #[cfg(test)]
                        LAST_FOOTER_CONTROLS
                            .with(|slot| slot.borrow_mut().cancel = Some(cancel.rect));
                        if cancel.clicked() {
                            outcome = Outcome::Cancel;
                        }
                    }
                });
            };
            let mut paint_footer_actions = |ui: &mut Ui| {
                paint_reset(ui);
                paint_primary_and_cancel(ui);
            };
            match note_placement {
                FooterNotePlacement::Above => {
                    let stacked_inner = egui::Rect::from_min_max(
                        egui::pos2(inner.min.x, inner.min.y + footer_vertical_pad),
                        egui::pos2(inner.max.x, inner.max.y - footer_vertical_pad),
                    );
                    let mut footer_ui = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(stacked_inner)
                            .layout(Layout::top_down(egui::Align::Min)),
                    );
                    footer_ui.spacing_mut().item_spacing.y = FOOTER_ITEM_GAP;
                    if let Some(note) = dialog.note {
                        let r = footer_ui
                            .add(egui::Label::new(fonts::caption(note).color(t.muted)).wrap());
                        #[cfg(test)]
                        LAST_FOOTER_CONTROLS.with(|slot| slot.borrow_mut().note = Some(r.rect));
                        r.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::WidgetType::Label, true, note)
                        });
                    }
                    footer_ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = FOOTER_ITEM_GAP;
                        paint_footer_actions(ui);
                    });
                }
                FooterNotePlacement::Beside { note_width } => {
                    let beside_inner = egui::Rect::from_min_max(
                        egui::pos2(inner.min.x, inner.min.y + footer_vertical_pad),
                        egui::pos2(inner.max.x, inner.max.y - footer_vertical_pad),
                    );
                    let beside_row_height = beside_inner.height();
                    let mut footer_ui = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(beside_inner)
                            .layout(Layout::left_to_right(egui::Align::Center)),
                    );
                    footer_ui.spacing_mut().item_spacing.x = FOOTER_ITEM_GAP;
                    paint_reset(&mut footer_ui);
                    if let Some(note) = dialog.note
                        && note_width > 0.0
                    {
                        footer_ui.allocate_ui_with_layout(
                            Vec2::new(note_width, beside_row_height),
                            Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                let r = ui.add(
                                    egui::Label::new(fonts::caption(note).color(t.muted)).wrap(),
                                );
                                #[cfg(test)]
                                LAST_FOOTER_CONTROLS
                                    .with(|slot| slot.borrow_mut().note = Some(r.rect));
                                r.widget_info(|| {
                                    egui::WidgetInfo::labeled(egui::WidgetType::Label, true, note)
                                });
                            },
                        );
                    }
                    paint_primary_and_cancel(&mut footer_ui);
                }
            }
        });
    if outcome == Outcome::Open && !Popup::is_any_open(ctx) && !suppress_shortcuts {
        let typing = typing_at_start || ctx.egui_wants_keyboard_input();
        let (esc, enter) = ctx.input_mut(|i| {
            (
                i.consume_key(Modifiers::NONE, Key::Escape),
                !typing && i.consume_key(Modifiers::NONE, Key::Enter),
            )
        });
        if esc {
            outcome = Outcome::Cancel;
        } else if enter {
            outcome = Outcome::Primary;
        }
    }
    (outcome, extra_pressed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_kit::testing::{context, key};

    /// Run one frame that shows the dialog and report its outcome and the tree.
    fn run(
        ctx: &Context,
        events: Vec<egui::Event>,
        tab: &mut usize,
    ) -> (Outcome, egui::FullOutput) {
        let tabs = [
            TabItem::new("Board", "Board and stackup"),
            TabItem::new("Rules", "Design rules"),
        ];
        let spec = Dialog {
            id: "project",
            title: "Project settings",
            width: 560.0,
            tabs: &tabs,
            note: Some("Changes apply when you press Save"),
            cancel: Some(("Cancel", "Close without saving")),
            primary: ("Save", "Save the settings and close"),
        };
        let mut outcome = Outcome::Open;
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(800.0, 600.0),
                )),
                events,
                ..Default::default()
            },
            |ui| {
                outcome = show(ui.ctx(), &spec, tab, |ui, _| {
                    ui.label("Body");
                });
            },
        );
        out.textures_delta.clear();
        (outcome, out)
    }

    /// Nothing fires without a key.
    #[test]
    fn stays_open_by_default() {
        let ctx = context(true);
        let mut tab = 0;
        assert_eq!(run(&ctx, vec![], &mut tab).0, Outcome::Open);
        assert_eq!(run(&ctx, vec![], &mut tab).0, Outcome::Open);
    }

    /// Escape cancels.
    #[test]
    fn escape_cancels() {
        let ctx = context(true);
        let mut tab = 0;
        run(&ctx, vec![], &mut tab);
        assert_eq!(run(&ctx, key(Key::Escape), &mut tab).0, Outcome::Cancel);
    }

    /// Enter runs the primary action.
    #[test]
    fn enter_runs_the_primary_action() {
        let ctx = context(true);
        let mut tab = 0;
        run(&ctx, vec![], &mut tab);
        assert_eq!(run(&ctx, key(Key::Enter), &mut tab).0, Outcome::Primary);
    }

    /// Enter does not run the primary action while shortcuts are suppressed.
    #[test]
    fn enter_stays_open_while_shortcuts_are_suppressed() {
        use crate::ui_kit::testing::frame;

        let ctx = context(true);
        let mut tab = 0;
        let tabs = [TabItem::new("Board", "Board and stackup")];
        let spec = Dialog {
            id: "overlay",
            title: "Settings",
            width: 560.0,
            tabs: &tabs,
            note: None,
            cancel: None,
            primary: ("Done", "Close"),
        };
        let mut draw = |outcome: &mut Outcome| {
            frame(&ctx, vec![], |ui| {
                *outcome = show_with_extra(ui.ctx(), &spec, &mut tab, None, true, |ui, _| {
                    ui.label("Body");
                })
                .0;
            });
        };
        let mut outcome = Outcome::Open;
        draw(&mut outcome);
        assert_eq!(outcome, Outcome::Open);
        outcome = Outcome::Open;
        frame(&ctx, key(Key::Enter), |ui| {
            outcome = show_with_extra(ui.ctx(), &spec, &mut tab, None, true, |ui, _| {
                ui.label("Body");
            })
            .0;
        });
        assert_eq!(outcome, Outcome::Open);
    }

    /// Reset to defaults stays off while another overlay owns the keyboard.
    #[test]
    fn reset_stays_off_while_shortcuts_are_suppressed() -> Result<(), String> {
        use crate::ui_kit::testing::{frame, tap};

        let ctx = context(true);
        let mut tab = 0;
        let tabs = [TabItem::new("Board", "Board and stackup")];
        let spec = Dialog {
            id: "overlay-reset",
            title: "Settings",
            width: 560.0,
            tabs: &tabs,
            note: None,
            cancel: None,
            primary: ("Done", "Close"),
        };
        let extra = Some(("Reset to defaults", "Reset the tab"));
        let mut draw = |ui: &mut Ui, suppress: bool| {
            show_with_extra(ui.ctx(), &spec, &mut tab, extra, suppress, |ui, _| {
                ui.label("Body");
            })
        };
        frame(&ctx, vec![], |ui| {
            let _ = draw(ui, true);
        });
        frame(&ctx, vec![], |ui| {
            let _ = draw(ui, false);
        });
        frame(&ctx, vec![], |ui| {
            let _ = draw(ui, false);
        });
        let reset_center = take_footer_control_rects()
            .reset
            .ok_or_else(|| "Reset to defaults was not painted in the footer".to_owned())?
            .center();
        let mut reset_pressed = false;
        tap(&ctx, reset_center, |ui| {
            (_, reset_pressed) = draw(ui, true);
        });
        if reset_pressed {
            return Err("Reset does not run while shortcuts are suppressed".into());
        }
        reset_pressed = false;
        tap(&ctx, reset_center, |ui| {
            (_, reset_pressed) = draw(ui, false);
        });
        if !reset_pressed {
            return Err(
                "Reset runs when shortcuts are not suppressed and the button is clicked".into(),
            );
        }
        Ok(())
    }

    /// Reset stays off in the stacked footer layout used at narrow dialog widths.
    #[test]
    fn reset_stays_off_with_stacked_footer_note_while_shortcuts_are_suppressed()
    -> Result<(), String> {
        use crate::ui_kit::testing::{frame, tap};

        let ctx = context(true);
        let mut tab = 0;
        let tabs = [TabItem::new("Libraries", "Library sources")];
        let spec = Dialog {
            id: "overlay-reset-stacked",
            title: "Preferences",
            width: 280.0,
            tabs: &tabs,
            note: Some("Changes apply at once."),
            cancel: None,
            primary: ("Done", "Close preferences"),
        };
        let extra = Some(("Reset to defaults", "Reset the tab"));
        let mut draw = |ui: &mut Ui, suppress: bool| {
            show_with_extra(ui.ctx(), &spec, &mut tab, extra, suppress, |ui, _| {
                ui.label("Body");
            })
        };
        frame(&ctx, vec![], |ui| {
            let _ = draw(ui, true);
        });
        frame(&ctx, vec![], |ui| {
            let _ = draw(ui, false);
        });
        frame(&ctx, vec![], |ui| {
            let _ = draw(ui, false);
        });
        let reset_center = take_footer_control_rects()
            .reset
            .ok_or_else(|| "Reset to defaults was not painted in the stacked footer".to_owned())?
            .center();
        let mut reset_pressed = false;
        tap(&ctx, reset_center, |ui| {
            (_, reset_pressed) = draw(ui, true);
        });
        if reset_pressed {
            return Err(
                "Reset does not run while shortcuts are suppressed in the stacked footer".into(),
            );
        }
        reset_pressed = false;
        tap(&ctx, reset_center, |ui| {
            (_, reset_pressed) = draw(ui, false);
        });
        if !reset_pressed {
            return Err(
                "Reset runs when shortcuts are not suppressed in the stacked footer".into(),
            );
        }
        Ok(())
    }

    /// Done stays off while another overlay owns the keyboard.
    #[test]
    fn done_stays_off_while_shortcuts_are_suppressed() -> Result<(), String> {
        use crate::ui_kit::testing::{frame, tap};

        let ctx = context(true);
        let mut tab = 0;
        let tabs = [TabItem::new("Board", "Board and stackup")];
        let spec = Dialog {
            id: "overlay-done",
            title: "Settings",
            width: 560.0,
            tabs: &tabs,
            note: None,
            cancel: None,
            primary: ("Done", "Close"),
        };
        let mut draw = |ui: &mut Ui, suppress: bool| {
            show_with_extra(ui.ctx(), &spec, &mut tab, None, suppress, |ui, _| {
                ui.label("Body");
            })
            .0
        };
        frame(&ctx, vec![], |ui| {
            let _ = draw(ui, true);
        });
        frame(&ctx, vec![], |ui| {
            let _ = draw(ui, false);
        });
        frame(&ctx, vec![], |ui| {
            let _ = draw(ui, false);
        });
        let done_center = take_footer_control_rects()
            .primary
            .ok_or_else(|| "Done was not painted in the footer".to_owned())?
            .center();
        let mut outcome = Outcome::Open;
        tap(&ctx, done_center, |ui| {
            outcome = draw(ui, true);
        });
        if outcome != Outcome::Open {
            return Err("Done does not run while shortcuts are suppressed".into());
        }
        outcome = Outcome::Open;
        tap(&ctx, done_center, |ui| {
            outcome = draw(ui, false);
        });
        if outcome != Outcome::Primary {
            return Err(
                "Done runs when shortcuts are not suppressed and the button is clicked".into(),
            );
        }
        Ok(())
    }

    /// The header close control stays off while another overlay owns the keyboard.
    #[test]
    fn close_stays_off_while_shortcuts_are_suppressed() -> Result<(), String> {
        use crate::ui_kit::testing::{frame, tap};

        let ctx = context(true);
        let mut tab = 0;
        let tabs = [TabItem::new("Board", "Board and stackup")];
        let spec = Dialog {
            id: "overlay-close",
            title: "Settings",
            width: 560.0,
            tabs: &tabs,
            note: None,
            cancel: None,
            primary: ("Done", "Close"),
        };
        let mut draw = |ui: &mut Ui, suppress: bool| {
            show_with_extra(ui.ctx(), &spec, &mut tab, None, suppress, |ui, _| {
                ui.label("Body");
            })
            .0
        };
        frame(&ctx, vec![], |ui| {
            let _ = draw(ui, true);
        });
        frame(&ctx, vec![], |ui| {
            let _ = draw(ui, false);
        });
        frame(&ctx, vec![], |ui| {
            let _ = draw(ui, false);
        });
        let close_center = take_footer_control_rects()
            .close
            .ok_or_else(|| "Close was not painted in the header".to_owned())?
            .center();
        let mut outcome = Outcome::Open;
        tap(&ctx, close_center, |ui| {
            outcome = draw(ui, true);
        });
        if outcome != Outcome::Open {
            return Err("Close does not run while shortcuts are suppressed".into());
        }
        outcome = Outcome::Open;
        tap(&ctx, close_center, |ui| {
            outcome = draw(ui, false);
        });
        if outcome != Outcome::Cancel {
            return Err(
                "Close runs when shortcuts are not suppressed and the button is clicked".into(),
            );
        }
        Ok(())
    }

    /// Cancel stays off while another overlay owns the keyboard.
    #[test]
    fn cancel_stays_off_while_shortcuts_are_suppressed() -> Result<(), String> {
        use crate::ui_kit::testing::{frame, tap};

        let ctx = context(true);
        let mut tab = 0;
        let tabs = [TabItem::new("Board", "Board and stackup")];
        let spec = Dialog {
            id: "overlay-cancel",
            title: "Settings",
            width: 560.0,
            tabs: &tabs,
            note: None,
            cancel: Some(("Cancel", "Close without saving")),
            primary: ("Save", "Save"),
        };
        let mut draw = |ui: &mut Ui, suppress: bool| {
            show_with_extra(ui.ctx(), &spec, &mut tab, None, suppress, |ui, _| {
                ui.label("Body");
            })
            .0
        };
        frame(&ctx, vec![], |ui| {
            let _ = draw(ui, true);
        });
        frame(&ctx, vec![], |ui| {
            let _ = draw(ui, false);
        });
        frame(&ctx, vec![], |ui| {
            let _ = draw(ui, false);
        });
        let cancel_center = take_footer_control_rects()
            .cancel
            .ok_or_else(|| "Cancel was not painted in the footer".to_owned())?
            .center();
        let mut outcome = Outcome::Open;
        tap(&ctx, cancel_center, |ui| {
            outcome = draw(ui, true);
        });
        if outcome != Outcome::Open {
            return Err("Cancel does not run while shortcuts are suppressed".into());
        }
        outcome = Outcome::Open;
        tap(&ctx, cancel_center, |ui| {
            outcome = draw(ui, false);
        });
        if outcome != Outcome::Cancel {
            return Err(
                "Cancel runs when shortcuts are not suppressed and the button is clicked".into(),
            );
        }
        Ok(())
    }

    fn rects_overlap(a: egui::Rect, b: egui::Rect) -> bool {
        a.intersects(b)
    }

    fn take_recorded_footer_rect() -> Result<egui::Rect, String> {
        LAST_FOOTER_RECT.with(|slot| {
            slot.borrow_mut()
                .take()
                .ok_or_else(|| "dialog footer rect was not recorded".to_string())
        })
    }

    fn footer_content_bounds(footer: &egui::Rect, vertical_pad: f32) -> (f64, f64, f64, f64) {
        let pad = f64::from(vertical_pad);
        (
            f64::from(footer.min.x + FOOTER_HPAD),
            f64::from(footer.max.x - FOOTER_HPAD),
            f64::from(footer.min.y) + pad,
            f64::from(footer.max.y) - pad,
        )
    }

    fn bounds_must_fit_footer(
        footer: &egui::Rect,
        vertical_pad: f32,
        name: &str,
        bounds: egui::Rect,
    ) -> Result<(), String> {
        let (inner_x0, inner_x1, inner_y0, inner_y1) = footer_content_bounds(footer, vertical_pad);
        let x0 = f64::from(bounds.min.x);
        let x1 = f64::from(bounds.max.x);
        let y0 = f64::from(bounds.min.y);
        let y1 = f64::from(bounds.max.y);
        if x0 < inner_x0 - 1.0 || x1 > inner_x1 + 1.0 {
            return Err(format!(
                "{name} spills past the footer horizontal padding ({bounds:?})"
            ));
        }
        if y0 < inner_y0 - 1.0 || y1 > inner_y1 + 1.0 {
            return Err(format!(
                "{name} spills past the footer vertical padding ({bounds:?})"
            ));
        }
        Ok(())
    }

    /// The footer note must not paint over Done when the dialog is at its narrowest width.
    #[test]
    fn note_does_not_overlap_done_at_narrow_width() -> Result<(), String> {
        use crate::ui_kit::testing::frame;

        let ctx = context(true);
        let mut tab = 0;
        let tabs = [TabItem::new("Libraries", "Library sources")];
        let spec = Dialog {
            id: "preferences-narrow",
            title: "Preferences",
            width: 280.0,
            tabs: &tabs,
            note: Some("Changes apply at once."),
            cancel: None,
            primary: ("Done", "Close preferences"),
        };
        let extra = Some(("Reset to defaults", "Reset the tab"));
        frame(&ctx, vec![], |ui| {
            let _ = show_with_extra(ui.ctx(), &spec, &mut tab, extra, false, |ui, _| {
                ui.label("Body");
            });
        });
        let inner_w = spec.width - 2.0 * FOOTER_HPAD;
        let (_, _footer_height, vertical_pad) = footer_plan(&ctx, &spec, extra, inner_w);
        let footer = take_recorded_footer_rect()?;
        let controls = take_footer_control_rects();
        let done = controls
            .primary
            .ok_or_else(|| "Done was not painted in the footer".to_owned())?;
        let note = controls
            .note
            .ok_or_else(|| "Changes apply at once. was not painted in the footer".to_owned())?;
        if rects_overlap(done, note) {
            return Err("The footer note overlaps Done at narrow width".into());
        }
        let reset = controls
            .reset
            .ok_or_else(|| "Reset to defaults was not painted in the footer".to_owned())?;
        if note.max.y > reset.min.y + 1.0 {
            return Err("The footer note spills into the button row at narrow width".into());
        }
        bounds_must_fit_footer(&footer, vertical_pad, "Done", done)?;
        bounds_must_fit_footer(&footer, vertical_pad, "Reset to defaults", reset)?;
        bounds_must_fit_footer(&footer, vertical_pad, "note", note)?;
        Ok(())
    }

    /// A long locale string still fits above the buttons when the dialog is at its narrowest width.
    #[test]
    fn note_stays_inside_the_footer_with_a_long_locale_string() -> Result<(), String> {
        use crate::ui_kit::testing::frame;

        let ctx = context(true);
        let mut tab = 0;
        let tabs = [TabItem::new("Libraries", "Library sources")];
        let note = "Änderungen gelten sofort.";
        let spec = Dialog {
            id: "preferences-narrow-de",
            title: "Preferences",
            width: 280.0,
            tabs: &tabs,
            note: Some(note),
            cancel: None,
            primary: ("Done", "Close preferences"),
        };
        let extra = Some(("Reset to defaults", "Reset the tab"));
        frame(&ctx, vec![], |ui| {
            let _ = show_with_extra(ui.ctx(), &spec, &mut tab, extra, false, |ui, _| {
                ui.label("Body");
            });
        });
        let inner_w = spec.width - 2.0 * FOOTER_HPAD;
        let (_, _footer_height, vertical_pad) = footer_plan(&ctx, &spec, extra, inner_w);
        let footer = take_recorded_footer_rect()?;
        let controls = take_footer_control_rects();
        let note_bounds = controls
            .note
            .ok_or_else(|| format!("{note} was not painted in the footer"))?;
        let done = controls
            .primary
            .ok_or_else(|| "Done was not painted in the footer".to_owned())?;
        let reset = controls
            .reset
            .ok_or_else(|| "Reset to defaults was not painted in the footer".to_owned())?;
        if rects_overlap(done, note_bounds) {
            return Err("The German footer note overlaps Done at narrow width".into());
        }
        if note_bounds.max.y > reset.min.y + 1.0 {
            return Err("The German footer note spills into the button row".into());
        }
        bounds_must_fit_footer(&footer, vertical_pad, "Done", done)?;
        bounds_must_fit_footer(&footer, vertical_pad, "Reset to defaults", reset)?;
        bounds_must_fit_footer(&footer, vertical_pad, "note", note_bounds)?;
        Ok(())
    }

    /// A note plus Cancel and a primary button stay inside the footer without overlapping.
    #[test]
    fn note_cancel_and_primary_stay_inside_the_footer() -> Result<(), String> {
        use crate::ui_kit::testing::frame;

        let ctx = context(true);
        let mut tab = 0;
        let tabs = [TabItem::new("Board", "Board and stackup")];
        let note = "Project settings apply when you save.";
        let spec = Dialog {
            id: "project-settings-footer",
            title: "Project settings",
            width: 560.0,
            tabs: &tabs,
            note: Some(note),
            cancel: Some(("Cancel", "Close without saving")),
            primary: ("Save", "Save project settings"),
        };
        frame(&ctx, vec![], |ui| {
            let _ = show_with_extra(ui.ctx(), &spec, &mut tab, None, false, |ui, _| {
                ui.label("Body");
            });
        });
        let inner_w = spec.width - 2.0 * FOOTER_HPAD;
        let (_, _footer_height, vertical_pad) = footer_plan(&ctx, &spec, None, inner_w);
        let footer = take_recorded_footer_rect()?;
        let controls = take_footer_control_rects();
        let save = controls
            .primary
            .ok_or_else(|| "Save was not painted in the footer".to_owned())?;
        let cancel = controls
            .cancel
            .ok_or_else(|| "Cancel was not painted in the footer".to_owned())?;
        let note_bounds = controls
            .note
            .ok_or_else(|| format!("{note} was not painted in the footer"))?;
        bounds_must_fit_footer(&footer, vertical_pad, "Save", save)?;
        bounds_must_fit_footer(&footer, vertical_pad, "Cancel", cancel)?;
        bounds_must_fit_footer(&footer, vertical_pad, "note", note_bounds)?;
        if rects_overlap(save, note_bounds) {
            return Err("The footer note overlaps Save".into());
        }
        if rects_overlap(cancel, note_bounds) {
            return Err("The footer note overlaps Cancel".into());
        }
        if rects_overlap(save, cancel) {
            return Err("Save overlaps Cancel".into());
        }
        if (save.center().y - cancel.center().y).abs() > 2.0 {
            return Err("Save and Cancel are not on the same row".into());
        }
        Ok(())
    }

    /// Close, Cancel, Save and both tabs are named controls inside the dialog.
    #[test]
    fn controls_are_named() {
        let ctx = context(true);
        let mut tab = 0;
        run(&ctx, vec![], &mut tab);
        let (_, out) = run(&ctx, vec![], &mut tab);
        let names: Vec<String> = out
            .platform_output
            .accesskit_update
            .map(|u| {
                u.nodes
                    .iter()
                    .filter_map(|(_, n)| n.label().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        for expected in ["Close", "Cancel", "Save", "Board", "Rules"] {
            assert!(
                names.iter().any(|n| n == expected),
                "missing {expected}: {names:?}"
            );
        }
    }
}
