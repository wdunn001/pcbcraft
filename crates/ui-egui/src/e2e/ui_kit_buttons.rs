//! End-to-end proof for ui kit buttons, chips, badges and the focus ring.
//!
//! Context: issue #305 asks for a gallery of every widget state in both themes and
//! accessible names on every helper. These tests drive the public kit API headlessly.
//!
//! # Rules
//! - Each test names one acceptance point from the issue enrichment.
//!
//! # Dependencies
//! - crates/ui-egui/src/ui_kit/button.rs
//! - crates/ui-egui/src/ui_kit/chip.rs
//! - crates/ui-egui/src/ui_kit/focus.rs
//! - crates/ui-egui/src/ui_kit/gallery.rs
//! - crates/ui-egui/src/ui_kit/testing.rs

#![cfg(test)]

use crate::a11y::audit;
use crate::theme::{self, FOCUS_STROKE, Tokens};
use crate::ui_kit::button::{self, Kind, Look, Size, State};
use crate::ui_kit::chip::{self, BADGE_HEIGHT, BadgeKind, CHIP_HEIGHT};
use crate::ui_kit::gallery::{self, GalleryState, Page};
use crate::ui_kit::icons;
use crate::ui_kit::testing::{context, frame};
use egui::{Color32, Event, Rect, Vec2};
use std::cell::Cell;

fn texts(out: &egui::FullOutput) -> Vec<String> {
    out.shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_owned()),
            _ => None,
        })
        .collect()
}

fn rect_fills(out: &egui::FullOutput) -> Vec<Color32> {
    out.shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Rect(r) if r.fill != Color32::TRANSPARENT => Some(r.fill),
            _ => None,
        })
        .collect()
}

fn opaque_fills(out: &egui::FullOutput) -> Vec<Color32> {
    out.shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Rect(r) if r.fill.is_opaque() && r.fill != Color32::TRANSPARENT => {
                Some(r.fill)
            }
            _ => None,
        })
        .collect()
}

fn stroke_colors(out: &egui::FullOutput) -> Vec<Color32> {
    out.shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Rect(r) if r.stroke.width > 0.0 => Some(r.stroke.color),
            _ => None,
        })
        .collect()
}

fn shape_painted_color(shape: &egui::Shape, want: Color32) -> bool {
    match shape {
        egui::Shape::Vec(shapes) => shapes.iter().any(|s| shape_painted_color(s, want)),
        egui::Shape::Rect(r) => r.fill == want || r.stroke.color == want,
        egui::Shape::Text(t) => t.override_text_color.unwrap_or(t.fallback_color) == want,
        egui::Shape::Path(p) => {
            p.fill == want
                || matches!(p.stroke.color, egui::epaint::ColorMode::Solid(c) if c == want)
        }
        egui::Shape::LineSegment { stroke, .. } => stroke.color == want,
        _ => false,
    }
}

fn painted_color(out: &egui::FullOutput, want: Color32) -> bool {
    out.shapes
        .iter()
        .any(|s| shape_painted_color(&s.shape, want))
}

fn accesskit_labels(out: &egui::FullOutput) -> Vec<String> {
    let Some(update) = &out.platform_output.accesskit_update else {
        return Vec::new();
    };
    update
        .nodes
        .iter()
        .filter_map(|(_, node)| {
            node.label()
                .or_else(|| node.value())
                .map(|s| s.trim().to_owned())
        })
        .filter(|s| !s.is_empty())
        .collect()
}

fn has_focus_stroke(out: &egui::FullOutput, ink: Color32) -> bool {
    out.shapes.iter().any(|s| {
        let egui::Shape::Rect(r) = &s.shape else {
            return false;
        };
        r.stroke.width == FOCUS_STROKE && r.stroke.color == ink && r.fill == Color32::TRANSPARENT
    })
}

fn paint_look(dark: bool, state: State, kind: Kind) -> egui::FullOutput {
    let ctx = context(dark);
    frame(&ctx, vec![], |ui| {
        let look = Look {
            kind,
            size: Size::Normal,
            icon: if kind == Kind::Icon {
                Some(icons::PLUS)
            } else {
                None
            },
            label: if kind == Kind::Icon { "" } else { "Save" },
        };
        button::static_button(ui, look, state);
    })
}

fn interactive_name<F>(draw: F, want: &str) -> Result<(), String>
where
    F: FnMut(&mut egui::Ui),
{
    let ctx = context(true);
    let out = frame(&ctx, vec![], draw);
    let names: Vec<_> = audit::interactive_nodes(&out)
        .into_iter()
        .map(|(_, name)| name)
        .collect();
    if names.iter().any(|n| n == want) {
        Ok(())
    } else {
        Err(format!("expected accessible name {want}, got {names:?}"))
    }
}

/// A newcomer opens the kit gallery buttons page and sees every state column.
///
/// # Rules
/// - Plain words name each state and each button kind.
///
/// # Dependencies
/// - crates/ui-egui/src/ui_kit/gallery.rs (`buttons`)
#[test]
fn a_newcomer_sees_every_button_state_in_the_kit_gallery() -> Result<(), String> {
    for dark in [true, false] {
        let ctx = egui::Context::default();
        let mut state = GalleryState::new(dark);
        theme::apply(&ctx, &state.tokens);
        crate::fonts::install(&ctx);
        state.page = Page::Buttons;
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(1280.0, 900.0),
                )),
                ..Default::default()
            },
            |ui| gallery::buttons(ui, &state),
        );
        out.textures_delta.clear();
        let joined = texts(&out).join("\n");
        for needle in [
            "REST",
            "HOVER",
            "ACTIVE",
            "DISABLED",
            "FOCUS",
            "Primary",
            "Secondary",
            "Ghost",
            "Chips and badges",
            "Small 24",
            "Normal 28",
            "Large 32",
            "VCC",
            "Current",
        ] {
            if !joined.contains(needle) {
                return Err(format!("theme dark={dark} buttons page missing {needle}"));
            }
        }
    }
    Ok(())
}

#[test]
fn ui_kit_primary_button_states() -> Result<(), String> {
    for dark in [true, false] {
        let t = Tokens::for_dark(dark);
        let rest = paint_look(dark, State::Rest, Kind::Primary);
        let hover = paint_look(dark, State::Hover, Kind::Primary);
        let active = paint_look(dark, State::Active, Kind::Primary);
        assert!(
            opaque_fills(&rest).contains(&t.copper),
            "primary rest should use copper (dark={dark})"
        );
        assert!(
            opaque_fills(&hover).contains(&button::brighten(t.copper)),
            "primary hover should brighten copper (dark={dark})"
        );
        assert!(
            opaque_fills(&active).contains(&button::darken(t.copper)),
            "primary active should darken copper (dark={dark})"
        );
        let disabled = paint_look(dark, State::Disabled, Kind::Primary);
        assert!(
            rect_fills(&disabled).contains(&Tokens::faded(t.copper, 0.45)),
            "primary disabled should fade its copper fill (dark={dark})"
        );
        let focus = paint_look(dark, State::Focus, Kind::Primary);
        assert!(
            has_focus_stroke(&focus, t.text),
            "primary focus should draw the focus ring (dark={dark})"
        );
    }
    Ok(())
}

#[test]
fn ui_kit_secondary_button_states() -> Result<(), String> {
    for dark in [true, false] {
        let t = Tokens::for_dark(dark);
        let rest = paint_look(dark, State::Rest, Kind::Secondary);
        assert!(
            opaque_fills(&rest).contains(&t.raised),
            "secondary rest should use raised fill (dark={dark})"
        );
        let active = paint_look(dark, State::Active, Kind::Secondary);
        assert!(
            opaque_fills(&active).contains(&t.raised),
            "secondary active should keep raised fill (dark={dark})"
        );
        assert!(
            stroke_colors(&active).contains(&t.copper),
            "secondary active should use a copper border (dark={dark})"
        );
        assert!(
            !stroke_colors(&rest).contains(&t.copper),
            "secondary rest should not use a copper border (dark={dark})"
        );
        let hover = paint_look(dark, State::Hover, Kind::Secondary);
        assert!(
            opaque_fills(&hover).contains(&t.hover),
            "secondary hover should use hover fill (dark={dark})"
        );
        let disabled = paint_look(dark, State::Disabled, Kind::Secondary);
        assert!(
            rect_fills(&disabled).contains(&Tokens::faded(t.raised, 0.45)),
            "secondary disabled should fade its raised fill (dark={dark})"
        );
        let focus = paint_look(dark, State::Focus, Kind::Secondary);
        assert!(
            has_focus_stroke(&focus, t.text),
            "secondary focus should draw the focus ring (dark={dark})"
        );
    }
    Ok(())
}

#[test]
fn ui_kit_ghost_button_states() -> Result<(), String> {
    for dark in [true, false] {
        let t = Tokens::for_dark(dark);
        let rest = paint_look(dark, State::Rest, Kind::Ghost);
        assert!(
            painted_color(&rest, t.text),
            "ghost rest should use text ink (dark={dark})"
        );
        assert!(
            !opaque_fills(&rest).contains(&t.hover),
            "ghost rest should not use hover fill (dark={dark})"
        );
        let hover = paint_look(dark, State::Hover, Kind::Ghost);
        assert!(
            opaque_fills(&hover).contains(&t.hover),
            "ghost hover should use hover fill (dark={dark})"
        );
        let active = paint_look(dark, State::Active, Kind::Ghost);
        assert!(
            stroke_colors(&active).contains(&t.copper),
            "ghost active should use a copper border (dark={dark})"
        );
        let disabled = paint_look(dark, State::Disabled, Kind::Ghost);
        assert!(
            painted_color(&disabled, Tokens::faded(t.text, 0.45)),
            "ghost disabled should fade text ink (dark={dark})"
        );
        let focus = paint_look(dark, State::Focus, Kind::Ghost);
        assert!(
            has_focus_stroke(&focus, t.text),
            "ghost focus should draw the focus ring (dark={dark})"
        );
    }
    Ok(())
}

#[test]
fn ui_kit_icon_button_states() -> Result<(), String> {
    for dark in [true, false] {
        let t = Tokens::for_dark(dark);
        let ctx = context(dark);
        let mut side = 0.0;
        let mut rect = Rect::NOTHING;
        let rest = frame(&ctx, vec![], |ui| {
            let r = button::icon_button(ui, icons::PLUS, "Add", "Add a layer", Size::Normal, true);
            side = r.rect.width();
            rect = r.rect;
        });
        assert!(
            (side - 28.0).abs() < 0.1,
            "icon button should be 28 by 28, got {side} (dark={dark})"
        );
        assert!(
            painted_color(&rest, t.muted),
            "icon rest should use muted ink (dark={dark})"
        );
        let disabled = frame(&ctx, vec![], |ui| {
            button::icon_button(ui, icons::PLUS, "Add", "Add a layer", Size::Normal, false);
        });
        assert!(
            painted_color(&disabled, Tokens::faded(t.muted, 0.45)),
            "icon disabled should fade muted ink (dark={dark})"
        );
        let focus_id = Cell::new(None);
        let draw_icon = |ui: &mut egui::Ui| {
            let r = button::icon_button(ui, icons::PLUS, "Add", "Add a layer", Size::Normal, true);
            focus_id.set(Some(r.id));
        };
        frame(&ctx, vec![], draw_icon);
        let id = focus_id.get().ok_or("the icon button did not get an id")?;
        ctx.memory_mut(|m| m.request_focus(id));
        let focus = frame(&ctx, vec![], draw_icon);
        assert!(
            has_focus_stroke(&focus, t.text),
            "icon focus should draw the focus ring (dark={dark})"
        );
        let hover = frame(&ctx, vec![Event::PointerMoved(rect.center())], |ui| {
            button::icon_button(ui, icons::PLUS, "Add", "Add a layer", Size::Normal, true);
        });
        assert!(
            opaque_fills(&hover).contains(&t.raised),
            "icon hover should use raised fill (dark={dark})"
        );
        let at = rect.center();
        let active = frame(
            &ctx,
            vec![
                Event::PointerMoved(at),
                Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            |ui| {
                button::icon_button(ui, icons::PLUS, "Add", "Add a layer", Size::Normal, true);
            },
        );
        assert!(
            painted_color(&active, t.copper),
            "icon active should use copper ink (dark={dark})"
        );
    }
    Ok(())
}

#[test]
fn ui_kit_chip_states() -> Result<(), String> {
    for dark in [true, false] {
        let t = Tokens::for_dark(dark);
        let ctx = context(dark);
        let mut chip_rect = Rect::NOTHING;
        let rest = frame(&ctx, vec![], |ui| {
            let r = chip::chip(ui, "VCC", "Net VCC");
            chip_rect = r.rect;
        });
        let painted_h = rest
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Rect(r) if r.rect.width() > 20.0 && r.fill.is_opaque() => {
                    Some(r.rect.height())
                }
                _ => None,
            })
            .find(|h| (*h - CHIP_HEIGHT).abs() < 0.2);
        assert_eq!(
            painted_h,
            Some(CHIP_HEIGHT),
            "chip drawing should be {CHIP_HEIGHT} high (dark={dark})"
        );
        assert!(
            opaque_fills(&rest).contains(&t.raised),
            "chip rest should use raised fill (dark={dark})"
        );
        let at = chip_rect.center();
        let hover = frame(&ctx, vec![Event::PointerMoved(at)], |ui| {
            chip::chip(ui, "VCC", "Net VCC");
        });
        assert!(
            opaque_fills(&hover).contains(&t.hover),
            "chip hover should use hover fill (dark={dark})"
        );
        let focus_id = Cell::new(None);
        let draw = |ui: &mut egui::Ui| {
            focus_id.set(Some(chip::chip(ui, "VCC", "Net VCC").id));
        };
        frame(&ctx, vec![Event::PointerGone], draw);
        let id = focus_id.get().ok_or("the chip did not get an id")?;
        ctx.memory_mut(|m| m.request_focus(id));
        let focus = frame(&ctx, vec![], draw);
        assert!(
            has_focus_stroke(&focus, t.text),
            "chip focus should draw the focus ring (dark={dark})"
        );
    }
    Ok(())
}

#[test]
fn ui_kit_badge_states() -> Result<(), String> {
    for dark in [true, false] {
        let t = Tokens::for_dark(dark);
        let ctx = context(dark);
        let mut height = 0.0;
        let out = frame(&ctx, vec![], |ui| {
            let r = chip::badge(ui, "3", BadgeKind::Warning, "Three warnings");
            height = r.rect.height();
        });
        assert!(
            (height - BADGE_HEIGHT).abs() < 0.1,
            "badge should be {BADGE_HEIGHT} high, got {height} (dark={dark})"
        );
        assert!(
            painted_color(&out, chip::badge_colors(BadgeKind::Warning, &t).1),
            "badge should write its count in the warning colour (dark={dark})"
        );
        for kind in [
            BadgeKind::Neutral,
            BadgeKind::Warning,
            BadgeKind::Error,
            BadgeKind::Success,
            BadgeKind::Accent,
        ] {
            let out = frame(&ctx, vec![], |ui| {
                chip::badge(ui, "3", kind, "Three findings");
            });
            let (fill, ink) = chip::badge_colors(kind, &t);
            assert!(
                rect_fills(&out).contains(&fill) && painted_color(&out, ink),
                "a {kind:?} badge should paint its own tint and text colour (dark={dark})"
            );
        }
    }
    Ok(())
}

#[test]
fn ui_kit_focus_ring_visible() -> Result<(), String> {
    for dark in [true, false] {
        let t = Tokens::for_dark(dark);
        let ctx = context(dark);
        let focus_id = Cell::new(None);
        let draw = |ui: &mut egui::Ui| {
            let r =
                button::primary_button(ui, None, "Save", "Save the project", Size::Normal, true);
            focus_id.set(Some(r.id));
        };
        frame(&ctx, vec![], draw);
        let id = focus_id.get().ok_or("the button did not get an id")?;
        ctx.memory_mut(|m| m.request_focus(id));
        let out = frame(&ctx, vec![], draw);
        assert!(
            has_focus_stroke(&out, t.text),
            "live button with keyboard focus should draw the focus ring (dark={dark})"
        );
    }
    Ok(())
}

#[test]
fn ui_kit_accessible_names_set() -> Result<(), String> {
    interactive_name(
        |ui| {
            button::primary_button(ui, None, "Save", "Save", Size::Normal, true);
        },
        "Save",
    )?;
    interactive_name(
        |ui| {
            button::secondary_button(ui, None, "Cancel", "Cancel", Size::Normal, true);
        },
        "Cancel",
    )?;
    interactive_name(
        |ui| {
            button::ghost_button(ui, None, "Hide", "Hide", Size::Normal, true);
        },
        "Hide",
    )?;
    interactive_name(
        |ui| {
            button::icon_button(ui, icons::PLUS, "Add layer", "Add", Size::Normal, true);
        },
        "Add layer",
    )?;
    interactive_name(
        |ui| {
            chip::chip(ui, "VCC", "Net VCC");
        },
        "VCC",
    )?;
    let ctx = context(true);
    let out = frame(&ctx, vec![], |ui| {
        chip::badge(ui, "3", BadgeKind::Neutral, "Count");
    });
    let labels = accesskit_labels(&out);
    assert!(
        labels.iter().any(|name| name == "3"),
        "badge accessible name should be its text, got {labels:?}"
    );
    Ok(())
}

#[test]
fn ui_kit_size_variants() -> Result<(), String> {
    for (size, want) in [
        (Size::Small, 24.0),
        (Size::Normal, 28.0),
        (Size::Large, 32.0),
    ] {
        let ctx = context(true);
        let mut heights = Vec::new();
        frame(&ctx, vec![], |ui| {
            heights = [
                button::primary_button(ui, None, "Save", "Save", size, true),
                button::secondary_button(ui, None, "Cancel", "Cancel", size, true),
                button::ghost_button(ui, None, "Hide", "Hide", size, true),
                button::icon_button(ui, icons::PLUS, "Add layer", "Add", size, true),
            ]
            .map(|r| r.rect.height())
            .to_vec();
        });
        assert!(
            heights.len() == 4 && heights.iter().all(|h| (h - want).abs() < 0.1),
            "every {size:?} button should be {want} high, got {heights:?}"
        );
    }
    Ok(())
}
