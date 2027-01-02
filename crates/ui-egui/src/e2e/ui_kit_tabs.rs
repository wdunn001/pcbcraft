//! End-to-end stories for the ui kit tabs gallery page and keyboard controls.
//!
//! Context: issue #306. The gallery `tabs` page is the visual proof for segmented
//! controls, tab bars, panel headers, cards, empty states and status items.
//! Keyboard stories drive the real widgets through the shared test helpers.
//!
//! # Rules
//! - Stories render the gallery page headlessly; no full app harness.
//!
//! # Dependencies
//! - crates/ui-egui/src/ui_kit/gallery.rs
//! - crates/ui-egui/src/ui_kit/segmented.rs
//! - crates/ui-egui/src/ui_kit/tab_bar.rs
//! - crates/ui-egui/src/ui_kit/testing.rs
//!
//! # Do not
//! - Open the desktop shell for these proofs.

#![cfg(test)]

use crate::fonts::Role;
use crate::theme::{self, SHEET_TAB_HEIGHT, Tokens};
use crate::ui_kit::gallery::{GalleryState, Page, tabs};
use crate::ui_kit::segmented::{
    Segment, SegmentedStyle, TRACK_HEIGHT, group_id, segmented, segmented_styled,
};
use crate::ui_kit::tab_bar::{TabBarExtras, TabItem, TabSize, tab_bar, tab_id};
use crate::ui_kit::testing::{context, frame, key};
use egui::epaint::{ClippedShape, TextShape};
use egui::{Color32, Key, Pos2};

/// The tabs page after two frames, on a screen that holds all of it: egui paints
/// nothing for a widget that is off the screen.
fn renders_tabs_page(dark: bool) -> egui::FullOutput {
    let ctx = context(dark);
    let mut state = GalleryState::new(dark);
    state.page = Page::Tabs;
    let mut out = egui::FullOutput::default();
    for _ in 0..2 {
        out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1280.0, 900.0),
                )),
                ..Default::default()
            },
            |ui| tabs(ui, &mut state),
        );
        out.textures_delta.clear();
    }
    out
}

fn paints_text(out: &egui::FullOutput, needle: &str) -> bool {
    out.shapes.iter().any(|s| {
        matches!(
            &s.shape,
            egui::Shape::Text(t) if t.galley.text().contains(needle)
        )
    })
}

const HEIGHT_EPS: f32 = 0.6;

/// Vertical item spacing below a gallery caption, matching `theme::apply_spacing`.
const GALLERY_CAPTION_TO_STRIP_GAP: f32 = 4.0;

fn rect_height_near(height: f32, want: f32) -> bool {
    (height - want).abs() <= HEIGHT_EPS
}

fn filled_rects(out: &egui::FullOutput, fill: Color32) -> Vec<egui::Rect> {
    out.shapes
        .iter()
        .filter_map(|s| {
            let egui::Shape::Rect(r) = &s.shape else {
                return None;
            };
            if r.fill == fill { Some(r.rect) } else { None }
        })
        .collect()
}

/// How many segmented demos the tabs gallery must paint with a visible selection.
const SEGMENTED_GALLERY_DEMOS: usize = 3;

/// Raised tracks that contain a copper segment, matching `segmented::paint`.
fn segmented_gallery_demo_selection_count(out: &egui::FullOutput, t: &Tokens) -> usize {
    let segment_height = TRACK_HEIGHT - 4.0;
    let tracks: Vec<_> = filled_rects(out, t.raised)
        .into_iter()
        .filter(|r| rect_height_near(r.height(), TRACK_HEIGHT))
        .collect();
    let segments: Vec<_> = filled_rects(out, t.copper)
        .into_iter()
        .filter(|r| rect_height_near(r.height(), segment_height))
        .collect();
    tracks
        .iter()
        .filter(|track| {
            segments
                .iter()
                .any(|segment| track.contains(segment.center()))
        })
        .count()
}

/// Every demo on the tabs gallery page shows a track with a selected segment.
fn all_segmented_gallery_demos_have_track_and_selection(
    out: &egui::FullOutput,
    t: &Tokens,
) -> bool {
    segmented_gallery_demo_selection_count(out, t) == SEGMENTED_GALLERY_DEMOS
}

fn caption_bottom(out: &egui::FullOutput, caption: &str) -> Option<f32> {
    out.shapes
        .iter()
        .filter_map(|s| {
            let egui::Shape::Text(t) = &s.shape else {
                return None;
            };
            if !t.galley.text().contains(caption) {
                return None;
            }
            Some(t.pos.y + t.galley.size().y)
        })
        .max_by(|a, b| a.total_cmp(b))
}

/// Top y of the panel header strip from painted caption bottom and layout gap.
fn panel_header_strip_top_below_caption(
    out: &egui::FullOutput,
    caption: &str,
    caption_to_strip_gap: f32,
) -> Option<f32> {
    Some(caption_bottom(out, caption)? + caption_to_strip_gap)
}

/// Strip height from measured top y to the painted bottom rule.
fn panel_header_gallery_strip_height(
    out: &egui::FullOutput,
    t: &Tokens,
    caption: &str,
    title: &str,
    caption_to_strip_gap: f32,
) -> Option<f32> {
    let strip_top = panel_header_strip_top_below_caption(out, caption, caption_to_strip_gap)?;
    let (title_center, title_left, title_right) = panel_header_title_band(out, caption, title)?;
    let rule_y = panel_header_bottom_rule_y(out, t, title_center, title_left, title_right)?;
    Some(rule_y + 0.5 - strip_top)
}

fn panel_header_gallery_strip_height_ok(
    out: &egui::FullOutput,
    t: &Tokens,
    caption: &str,
    title: &str,
    caption_to_strip_gap: f32,
) -> bool {
    panel_header_gallery_strip_height(out, t, caption, title, caption_to_strip_gap)
        .is_some_and(|height| rect_height_near(height, SHEET_TAB_HEIGHT))
}

fn has_panel_header_title_below_caption(
    out: &egui::FullOutput,
    caption: &str,
    title: &str,
) -> bool {
    panel_header_title_band(out, caption, title).is_some()
}

/// Center y and horizontal span of the panel header title under its gallery caption.
fn panel_header_title_band(
    out: &egui::FullOutput,
    caption: &str,
    title: &str,
) -> Option<(f32, f32, f32)> {
    let bottom = caption_bottom(out, caption)?;
    let min_title_y = bottom + 0.5;
    let mut pick: Option<(f32, f32, f32, f32)> = None;
    for clipped in &out.shapes {
        let egui::Shape::Text(t) = &clipped.shape else {
            continue;
        };
        if !t.galley.text().contains(title) || t.pos.y < min_title_y {
            continue;
        }
        let size = t.galley.size();
        let center = t.pos.y + size.y * 0.5;
        let left = t.pos.x;
        let right = t.pos.x + size.x;
        if pick.is_none_or(|(y, _, _, _)| t.pos.y < y) {
            pick = Some((t.pos.y, center, left, right));
        }
    }
    pick.map(|(_, center, left, right)| (center, left, right))
}

fn walk_shapes(shape: &egui::Shape, f: &mut impl FnMut(&egui::Shape)) {
    if let egui::Shape::Vec(inner) = shape {
        inner.iter().for_each(|s| walk_shapes(s, f));
    } else {
        f(shape);
    }
}

fn is_horizontal_segment(points: [egui::Pos2; 2]) -> bool {
    (points[0].y - points[1].y).abs() <= 0.5
}

/// A 1 px `line` rule along the bottom of the 36 px strip, matching `panel_header.rs`.
fn panel_header_bottom_rule_y(
    out: &egui::FullOutput,
    t: &Tokens,
    title_center: f32,
    title_left: f32,
    title_right: f32,
) -> Option<f32> {
    let want_y = title_center + SHEET_TAB_HEIGHT * 0.5 - 0.5;
    let mut best: Option<(f32, f32)> = None;
    for clipped in &out.shapes {
        walk_shapes(&clipped.shape, &mut |shape| {
            let egui::Shape::LineSegment { stroke, points } = shape else {
                return;
            };
            if stroke.color != t.line || stroke.width != theme::BORDER {
                return;
            }
            if !is_horizontal_segment(*points) {
                return;
            }
            let x_min = points[0].x.min(points[1].x);
            let x_max = points[0].x.max(points[1].x);
            if x_max - x_min < 80.0 {
                return;
            }
            if x_max < title_left - 4.0 || x_min > title_right + 4.0 {
                return;
            }
            let mid = (points[0].y + points[1].y) * 0.5;
            let dist = (mid - want_y).abs();
            if best.is_none_or(|(_, d)| dist < d) {
                best = Some((mid, dist));
            }
        });
    }
    best.filter(|(_, dist)| *dist <= HEIGHT_EPS)
        .map(|(mid, _)| mid)
}

/// Hand-built gallery paint with a chosen caption bottom and title center for height proofs.
fn synthetic_panel_header_gallery_out(
    ctx: &egui::Context,
    t: &Tokens,
    caption: &str,
    title: &str,
    caption_bottom: f32,
    title_center: f32,
) -> egui::FullOutput {
    let caption_galley = ctx
        .fonts_mut(|fonts| fonts.layout_no_wrap(caption.to_owned(), Role::Caption.font(), t.text));
    let caption_pos = egui::pos2(100.0, caption_bottom - caption_galley.size().y);

    let title_galley =
        ctx.fonts_mut(|fonts| fonts.layout_no_wrap(title.to_owned(), Role::Strong.font(), t.text));
    let title_size = title_galley.size();
    let title_pos = egui::pos2(100.0, title_center - title_size.y * 0.5);
    let title_left = title_pos.x;
    let title_right = title_pos.x + title_size.x;

    let rule_y = title_center + SHEET_TAB_HEIGHT * 0.5 - 0.5;
    let rule = egui::Shape::LineSegment {
        points: [
            egui::pos2(title_left - 8.0, rule_y),
            egui::pos2(title_right + 120.0, rule_y),
        ],
        stroke: egui::Stroke::new(theme::BORDER, t.line),
    };

    let clip = egui::Rect::EVERYTHING;
    let mut out = egui::FullOutput::default();
    out.shapes.push(ClippedShape {
        clip_rect: clip,
        shape: egui::Shape::Text(TextShape::new(caption_pos, caption_galley, t.text)),
    });
    out.shapes.push(ClippedShape {
        clip_rect: clip,
        shape: egui::Shape::Text(TextShape::new(title_pos, title_galley, t.text)),
    });
    out.shapes.push(ClippedShape {
        clip_rect: clip,
        shape: rule,
    });
    out
}

/// How many active tabs wear the 2 px copper bar.
fn copper_tab_bars(out: &egui::FullOutput, t: &Tokens) -> usize {
    filled_rects(out, t.copper)
        .into_iter()
        .filter(|r| rect_height_near(r.height(), crate::theme::FOCUS_STROKE))
        .count()
}

/// Center of the painted text. A centred galley is laid out around `pos`, not to
/// the right of it, so the galley rectangle gives the place, not its size alone.
fn text_center(out: &egui::FullOutput, needle: &str) -> Option<Pos2> {
    out.shapes.iter().find_map(|s| {
        let egui::Shape::Text(t) = &s.shape else {
            return None;
        };
        if !t.galley.text().contains(needle) {
            return None;
        }
        Some(t.galley.rect.translate(t.pos.to_vec2()).center())
    })
}

fn text_ink(out: &egui::FullOutput, needle: &str) -> Option<Color32> {
    out.shapes.iter().find_map(|s| {
        let egui::Shape::Text(t) = &s.shape else {
            return None;
        };
        if !t.galley.text().contains(needle) {
            return None;
        }
        Some(t.override_text_color.unwrap_or(t.fallback_color))
    })
}

/// Cards on the tabs page: `panel` fill and a `line` border.
fn stroked_panel_cards(out: &egui::FullOutput, t: &Tokens) -> Vec<egui::Rect> {
    out.shapes
        .iter()
        .filter_map(|s| {
            let egui::Shape::Rect(r) = &s.shape else {
                return None;
            };
            if r.fill == t.panel && r.stroke.color == t.line {
                Some(r.rect)
            } else {
                None
            }
        })
        .collect()
}

/// A horizontal rule in `line` between two y coordinates inside the card width.
fn header_rule_y_in_card(out: &egui::FullOutput, card: egui::Rect, line: Color32) -> Option<f32> {
    out.shapes
        .iter()
        .filter_map(|s| {
            let egui::Shape::LineSegment { stroke, points } = &s.shape else {
                return None;
            };
            if stroke.color != line || (points[0].y - points[1].y).abs() > 0.5 {
                return None;
            }
            let y = points[0].y;
            if y <= card.min.y + 1.0 || y >= card.max.y - 1.0 {
                return None;
            }
            let span = (points[0].x - points[1].x).abs();
            if span < card.width() * 0.5 {
                return None;
            }
            Some(y)
        })
        .min_by(|a, b| a.total_cmp(b))
}

/// Panel card with a 44 px header, matching `card::card`.
fn has_card_panel_and_header(out: &egui::FullOutput, t: &Tokens) -> bool {
    let Some(title) = text_center(out, "Board outline") else {
        return false;
    };
    let Some(card) = stroked_panel_cards(out, t)
        .into_iter()
        .find(|r| r.contains(title) && r.width() > 400.0)
    else {
        return false;
    };
    let Some(rule_y) = header_rule_y_in_card(out, card, t.line) else {
        return false;
    };
    rect_height_near(rule_y - card.min.y, 44.0)
}

/// Empty state disc: 40 px on `raised`, above the title.
fn has_empty_state_raised_disc(out: &egui::FullOutput, t: &Tokens) -> bool {
    let Some(title) = text_center(out, "No fabrication files yet") else {
        return false;
    };
    out.shapes.iter().any(|s| {
        let egui::Shape::Circle(c) = &s.shape else {
            return false;
        };
        c.fill == t.raised
            && rect_height_near(c.radius * 2.0, 40.0)
            && c.center.y < title.y
            && title.distance(c.center) < 60.0
    })
}

fn status_button_bounds(out: &egui::FullOutput, label: &str) -> Option<egui::Rect> {
    let update = out.platform_output.accesskit_update.as_ref()?;
    update.nodes.iter().find_map(|(_, node)| {
        if node.role() != egui::accesskit::Role::Button || node.label() != Some(label) {
            return None;
        }
        let b = node.bounds()?;
        Some(egui::Rect::from_min_max(
            egui::pos2(b.x0 as f32, b.y0 as f32),
            egui::pos2(b.x1 as f32, b.y1 as f32),
        ))
    })
}

fn has_status_items_sized_and_muted(out: &egui::FullOutput, t: &Tokens) -> bool {
    for label in ["Ready", "0 errors", "3 warnings"] {
        let Some(rect) = status_button_bounds(out, label) else {
            return false;
        };
        if !rect_height_near(rect.height(), 24.0) {
            return false;
        }
        if text_ink(out, label) != Some(t.muted) {
            return false;
        }
    }
    true
}

/// The tabs gallery page paints the segmented control demos in both themes.
#[test]
fn a_newcomer_sees_segmented_control_in_gallery() -> Result<(), String> {
    for dark in [true, false] {
        let t = Tokens::for_dark(dark);
        let out = renders_tabs_page(dark);
        assert!(
            paints_text(&out, "Top") && paints_text(&out, "Bottom"),
            "theme {:?} missing segmented labels",
            t.theme
        );
        assert!(
            all_segmented_gallery_demos_have_track_and_selection(&out, &t),
            "theme {:?}: expected {} segmented demos each with a raised 28 px track and a copper segment, found {}",
            t.theme,
            SEGMENTED_GALLERY_DEMOS,
            segmented_gallery_demo_selection_count(&out, &t)
        );
    }
    Ok(())
}

/// The tabs gallery page paints all three tab bar sizes in both themes.
#[test]
fn a_newcomer_sees_tab_bar_in_gallery() -> Result<(), String> {
    for dark in [true, false] {
        let t = Tokens::for_dark(dark);
        let out = renders_tabs_page(dark);
        for label in ["Files", "Schematic", "Library", "Findings", "Console"] {
            assert!(
                paints_text(&out, label),
                "theme {:?} missing tab label {label}",
                t.theme
            );
        }
        assert_eq!(
            copper_tab_bars(&out, &t),
            3,
            "theme {:?}: each of the three tab bars marks its active tab with a copper bar",
            t.theme
        );
    }
    Ok(())
}

/// The tabs gallery page paints a panel header in both themes.
#[test]
fn a_newcomer_sees_panel_header_in_gallery() -> Result<(), String> {
    for dark in [true, false] {
        let t = Tokens::for_dark(dark);
        let out = renders_tabs_page(dark);
        assert!(
            paints_text(&out, "Panel header (36)"),
            "theme {:?} missing the panel header caption",
            t.theme
        );
        assert!(
            has_panel_header_title_below_caption(&out, "Panel header (36)", "Layers"),
            "theme {:?} missing the panel header title below its caption (aside tabs also say Layers higher on the page)",
            t.theme
        );
        let Some((title_center, title_left, title_right)) =
            panel_header_title_band(&out, "Panel header (36)", "Layers")
        else {
            return Err(format!(
                "theme {:?} did not locate the panel header title band",
                t.theme
            ));
        };
        if panel_header_bottom_rule_y(&out, &t, title_center, title_left, title_right).is_none() {
            return Err(format!(
                "theme {:?} missing the 1 px line rule under the panel header",
                t.theme
            ));
        }
        assert!(
            panel_header_gallery_strip_height_ok(
                &out,
                &t,
                "Panel header (36)",
                "Layers",
                GALLERY_CAPTION_TO_STRIP_GAP,
            ),
            "theme {:?} panel header strip should be {} px tall from caption-based top to bottom rule, measured {:?} px",
            t.theme,
            SHEET_TAB_HEIGHT,
            panel_header_gallery_strip_height(
                &out,
                &t,
                "Panel header (36)",
                "Layers",
                GALLERY_CAPTION_TO_STRIP_GAP,
            ),
        );
    }
    Ok(())
}

/// Panel header strip top comes from the gallery caption bottom plus item spacing.
#[test]
fn a_newcomer_sees_panel_header_strip_top_from_caption_bottom() -> Result<(), String> {
    const CAPTION: &str = "Panel header (36)";
    for dark in [true, false] {
        let out = renders_tabs_page(dark);
        let Some(bottom) = caption_bottom(&out, CAPTION) else {
            return Err(format!(
                "theme {:?} missing caption bottom for the panel header",
                Tokens::for_dark(dark).theme
            ));
        };
        let Some(strip_top) =
            panel_header_strip_top_below_caption(&out, CAPTION, GALLERY_CAPTION_TO_STRIP_GAP)
        else {
            return Err(format!(
                "theme {:?} could not measure panel header strip top from the caption",
                Tokens::for_dark(dark).theme
            ));
        };
        assert!(
            (strip_top - (bottom + GALLERY_CAPTION_TO_STRIP_GAP)).abs() <= HEIGHT_EPS,
            "theme {:?} strip top {:?} should sit {:?} px below the caption bottom {:?}",
            Tokens::for_dark(dark).theme,
            strip_top,
            GALLERY_CAPTION_TO_STRIP_GAP,
            bottom
        );
    }
    Ok(())
}

/// Panel header height is the gap from measured strip top to the painted bottom rule.
#[test]
fn a_newcomer_sees_panel_header_height_matches_paint_top_to_bottom_rule() -> Result<(), String> {
    const CAPTION: &str = "Panel header (36)";
    for dark in [true, false] {
        let t = Tokens::for_dark(dark);
        let out = renders_tabs_page(dark);
        let Some(height) = panel_header_gallery_strip_height(
            &out,
            &t,
            CAPTION,
            "Layers",
            GALLERY_CAPTION_TO_STRIP_GAP,
        ) else {
            return Err(format!(
                "theme {:?} could not measure panel header height from paint",
                t.theme
            ));
        };
        assert!(
            rect_height_near(height, SHEET_TAB_HEIGHT),
            "theme {:?} panel header strip measured {:?} px, want {} px",
            t.theme,
            height,
            SHEET_TAB_HEIGHT
        );
    }
    Ok(())
}

/// Wrong 35 or 37 px strips fail `panel_header_gallery_strip_height_ok` while the rule is found.
#[test]
fn a_newcomer_sees_panel_header_height_check_fails_on_bad_strip() -> Result<(), String> {
    const CAPTION: &str = "Panel header (36)";
    const TITLE: &str = "Layers";
    const TITLE_CENTER: f32 = 200.0;
    let ctx = context(true);
    frame(&ctx, vec![], |_| {});
    let t = Tokens::for_dark(true);
    let rule_y = TITLE_CENTER + SHEET_TAB_HEIGHT * 0.5 - 0.5;
    let correct_caption_bottom = rule_y + 0.5 - GALLERY_CAPTION_TO_STRIP_GAP - SHEET_TAB_HEIGHT;

    for (label, caption_bottom) in [
        ("37 px strip", correct_caption_bottom - 1.0),
        ("35 px strip", correct_caption_bottom + 1.0),
    ] {
        let out = synthetic_panel_header_gallery_out(
            &ctx,
            &t,
            CAPTION,
            TITLE,
            caption_bottom,
            TITLE_CENTER,
        );
        let Some((title_center, title_left, title_right)) =
            panel_header_title_band(&out, CAPTION, TITLE)
        else {
            return Err(format!(
                "{label}: could not locate the panel header title band"
            ));
        };
        if panel_header_bottom_rule_y(&out, &t, title_center, title_left, title_right).is_none() {
            return Err(format!(
                "{label}: bottom rule should still match want_y when only the caption gap is wrong"
            ));
        }
        let measured = panel_header_gallery_strip_height(
            &out,
            &t,
            CAPTION,
            TITLE,
            GALLERY_CAPTION_TO_STRIP_GAP,
        );
        assert!(
            !panel_header_gallery_strip_height_ok(
                &out,
                &t,
                CAPTION,
                TITLE,
                GALLERY_CAPTION_TO_STRIP_GAP,
            ),
            "{label}: height check must fail when paint measures {measured:?} px",
        );
    }

    let good = synthetic_panel_header_gallery_out(
        &ctx,
        &t,
        CAPTION,
        TITLE,
        correct_caption_bottom,
        TITLE_CENTER,
    );
    assert!(
        panel_header_gallery_strip_height_ok(
            &good,
            &t,
            CAPTION,
            TITLE,
            GALLERY_CAPTION_TO_STRIP_GAP,
        ),
        "a 36 px strip built from caption bottom plus gap should pass the gallery height check"
    );
    Ok(())
}

/// The tabs gallery page paints a card with a header and body in both themes.
#[test]
fn a_newcomer_sees_card_in_gallery() -> Result<(), String> {
    for dark in [true, false] {
        let t = Tokens::for_dark(dark);
        let out = renders_tabs_page(dark);
        assert!(
            paints_text(&out, "Board outline") && paints_text(&out, "60 by 40 mm"),
            "theme {:?} missing card header lines",
            t.theme
        );
        assert!(
            paints_text(&out, "Corners are cut at 45 degrees."),
            "theme {:?} missing card body text",
            t.theme
        );
        assert!(
            has_card_panel_and_header(&out, &t),
            "theme {:?} missing a panel card with a 44 px header rule",
            t.theme
        );
    }
    Ok(())
}

/// The tabs gallery page paints an empty state with its action button in both themes.
#[test]
fn a_newcomer_sees_empty_state_in_gallery() -> Result<(), String> {
    for dark in [true, false] {
        let t = Tokens::for_dark(dark);
        let out = renders_tabs_page(dark);
        assert!(
            paints_text(&out, "No fabrication files yet"),
            "theme {:?} missing empty state title",
            t.theme
        );
        assert!(
            paints_text(&out, "Go to Plot files"),
            "theme {:?} missing empty state button",
            t.theme
        );
        assert!(
            has_empty_state_raised_disc(&out, &t),
            "theme {:?} missing the 40 px raised disc above the empty state title",
            t.theme
        );
    }
    Ok(())
}

/// The tabs gallery page paints status items in both themes.
#[test]
fn a_newcomer_sees_status_item_in_gallery() -> Result<(), String> {
    for dark in [true, false] {
        let t = Tokens::for_dark(dark);
        let out = renders_tabs_page(dark);
        for label in ["Ready", "0 errors", "3 warnings"] {
            assert!(
                paints_text(&out, label),
                "theme {:?} missing status label {label}",
                t.theme
            );
        }
        assert!(
            has_status_items_sized_and_muted(&out, &t),
            "theme {:?} missing 24 px status items in muted ink",
            t.theme
        );
    }
    Ok(())
}

const SEGMENTS: [Segment<'static>; 3] = [
    Segment::text("45", "Cut corners at 45 degrees"),
    Segment::text("90", "Square corners"),
    Segment::text("Free", "Any angle"),
];

fn tab_items() -> Vec<TabItem<'static>> {
    vec![
        TabItem::new("Layers", "Layers of the board"),
        TabItem::new("Library", "Parts library"),
        TabItem::new("Nets", "Nets of the board"),
    ]
}

/// Arrow keys move the active tab while the bar has focus.
#[test]
fn a_newcomer_navigates_tabs_with_arrow_keys() -> Result<(), String> {
    let ctx = context(true);
    let mut current = 0usize;
    let first = std::cell::Cell::new(None);
    let draw = |ui: &mut egui::Ui, current: &mut usize| {
        first.set(Some(tab_id(ui, "demo-tabs", 0)));
        let mut pick = None;
        tab_bar(
            ui,
            "demo-tabs",
            current,
            &tab_items(),
            TabSize::Aside,
            TabBarExtras::minimal(&mut pick),
        );
    };
    frame(&ctx, vec![], |ui| draw(ui, &mut current));
    let id = first.get().ok_or("the story did not draw the tab bar")?;
    ctx.memory_mut(|m| m.request_focus(id));
    frame(&ctx, vec![], |ui| draw(ui, &mut current));
    frame(&ctx, key(Key::ArrowRight), |ui| draw(ui, &mut current));
    assert_eq!(current, 1, "ArrowRight should select the second tab");
    frame(&ctx, key(Key::ArrowLeft), |ui| draw(ui, &mut current));
    assert_eq!(current, 0, "ArrowLeft should return to the first tab");
    Ok(())
}

/// The gallery check fails when three segmented demos include one with `none_selected`
/// that paints no segment, so only two count as having a selection.
#[test]
fn segmented_gallery_check_fails_when_a_demo_loses_its_selection() -> Result<(), String> {
    const NONE: usize = 2;
    let t = Tokens::for_dark(true);
    let ctx = context(true);
    let mut first = 0usize;
    let mut second = 0usize;
    let mut none_pick = NONE;
    let pair = [
        Segment::text("One", "first option"),
        Segment::text("Two", "second option"),
    ];
    let out = frame(&ctx, vec![], |ui| {
        segmented(ui, "short-a", &mut first, &pair);
        segmented(ui, "short-b", &mut second, &pair);
        segmented_styled(
            ui,
            "short-c",
            &mut none_pick,
            &pair,
            SegmentedStyle {
                none_selected: Some(NONE),
                ..Default::default()
            },
        );
    });
    assert_eq!(
        segmented_gallery_demo_selection_count(&out, &t),
        2,
        "two of three controls should paint a track with a selected segment"
    );
    assert!(
        !all_segmented_gallery_demos_have_track_and_selection(&out, &t),
        "the tabs gallery check must fail unless all three demos show a selection"
    );
    Ok(())
}

/// Arrow keys move the segmented selection while the track has focus.
#[test]
fn a_newcomer_navigates_segments_with_arrow_keys() -> Result<(), String> {
    let ctx = context(true);
    let mut selected = 0usize;
    let first = std::cell::Cell::new(None);
    let draw = |ui: &mut egui::Ui, selected: &mut usize| {
        first.set(Some(group_id(ui, "demo-seg")));
        segmented(ui, "demo-seg", selected, &SEGMENTS);
    };
    frame(&ctx, vec![], |ui| draw(ui, &mut selected));
    let id = first
        .get()
        .ok_or("the story did not draw the segmented control")?;
    ctx.memory_mut(|m| m.request_focus(id));
    frame(&ctx, vec![], |ui| draw(ui, &mut selected));
    frame(&ctx, key(Key::ArrowRight), |ui| draw(ui, &mut selected));
    assert_eq!(selected, 1, "ArrowRight should move to the middle segment");
    frame(&ctx, key(Key::ArrowRight), |ui| draw(ui, &mut selected));
    assert_eq!(selected, 2, "ArrowRight should move to the last segment");
    Ok(())
}
