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

use crate::theme::Tokens;
use crate::ui_kit::gallery::{GalleryState, Page, tabs};
use crate::ui_kit::segmented::{Segment, TRACK_HEIGHT, group_id, segmented};
use crate::ui_kit::tab_bar::{TabBarExtras, TabItem, TabSize, tab_bar, tab_id};
use crate::ui_kit::testing::{context, frame, key};
use egui::{Color32, Key};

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

fn has_panel_header_title_below_caption(
    out: &egui::FullOutput,
    caption: &str,
    title: &str,
) -> bool {
    let Some(bottom) = caption_bottom(out, caption) else {
        return false;
    };
    let min_title_y = bottom + 0.5;
    out.shapes.iter().any(|s| {
        let egui::Shape::Text(t) = &s.shape else {
            return false;
        };
        t.galley.text().contains(title) && t.pos.y >= min_title_y
    })
}

/// How many active tabs wear the 2 px copper bar.
fn copper_tab_bars(out: &egui::FullOutput, t: &Tokens) -> usize {
    filled_rects(out, t.copper)
        .into_iter()
        .filter(|r| rect_height_near(r.height(), crate::theme::FOCUS_STROKE))
        .count()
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
    }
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

/// The gallery check fails when fewer than three segmented demos paint a selection.
#[test]
fn segmented_gallery_check_fails_when_a_demo_loses_its_selection() -> Result<(), String> {
    let t = Tokens::for_dark(true);
    let ctx = context(true);
    let mut first = 0usize;
    let mut second = 0usize;
    let pair = [
        Segment::text("One", "first option"),
        Segment::text("Two", "second option"),
    ];
    let out = frame(&ctx, vec![], |ui| {
        segmented(ui, "short-a", &mut first, &pair);
        segmented(ui, "short-b", &mut second, &pair);
    });
    assert_eq!(
        segmented_gallery_demo_selection_count(&out, &t),
        2,
        "two controls should count as two demos with selection"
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
