//! Test-only e2e story for the ui kit rows.
//!
//! Context: the Layout page shows a Layers tree and a findings list; these rows
//! are the ui kit widgets that build them. This story drives the row widgets
//! directly through crate::ui_kit::testing to prove they paint, measure and
//! respond as the design system requires.
//!
//! # Rules
//! - Stories drive the ui kit widgets directly; no app harness.
//!
//! # Dependencies
//! - crates/ui-egui/src/ui_kit/rows.rs
//! - crates/ui-egui/src/ui_kit/testing.rs

#![cfg(test)]

use crate::ui_kit::rows::{
    Finding, OutputLineStatus, OutputLogLine, Severity, TreeRow, finding_row, list_row,
    output_log_row, tree_row,
};
use crate::ui_kit::testing::{context, frame};
use egui::{Color32, Event, FontId, Modifiers, PointerButton, TextStyle, pos2};

/// A newcomer browses the Layers tree and the findings list.
///
/// This story proves that tree rows paint their name and swatch, that the eye
/// cell responds to a click, that finding rows measure at the design height and
/// expose the Show, Hide and Mute actions, and that list rows measure correctly.
///
/// # Rules
/// - Plain-word labels, no glyphs.
///
/// # Dependencies
/// - crates/ui-egui/src/ui_kit/rows.rs
/// - crates/ui-egui/src/ui_kit/testing.rs
///
/// # Do not
/// - Drive the full app harness here.
#[test]
fn a_newcomer_browses_the_layers_tree_and_the_findings_list() -> Result<(), String> {
    let ctx = context(true);

    let has_text = |out: &egui::FullOutput, needle: &str| {
        out.shapes
            .iter()
            .any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text().contains(needle)))
    };

    let row = TreeRow {
        depth: 1,
        expanded: Some(true),
        swatch: Some(Color32::from_rgb(200, 120, 40)),
        icon: None,
        name: "Copper Top",
        count: Some("12 nets".to_owned()),
        locked: Some(false),
        visible: Some(true),
        selected: false,
        dimmed: false,
    };

    let mut row_rect = egui::Rect::NOTHING;
    for _ in 0..2 {
        frame(&ctx, vec![], |ui| {
            let resp = tree_row(ui, "layer-top", &row);
            row_rect = resp.row.rect;
        });
    }

    let at = pos2(row_rect.max.x - 16.0, row_rect.center().y);
    frame(
        &ctx,
        vec![Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        }],
        |ui| {
            tree_row(ui, "layer-top", &row);
        },
    );

    let mut eye_pressed = false;
    let tree_out = frame(
        &ctx,
        vec![Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        }],
        |ui| {
            let resp = tree_row(ui, "layer-top", &row);
            eye_pressed = resp.eye_pressed;
        },
    );

    assert!(eye_pressed, "the eye cell did not respond");

    assert!(
        has_text(&tree_out, "Copper Top"),
        "the tree row name was not painted"
    );

    let finding = Finding {
        severity: Severity::Error,
        title: "Track too close to the edge",
        detail: "1 of 24 tracks breaks the keepout",
        chip: Some("GND"),
        selected: false,
        compact: false,
        stack_actions: false,
    };

    let mut finding_rect = egui::Rect::NOTHING;
    let out = frame(&ctx, vec![], |ui| {
        finding_rect = finding_row(ui, &finding).row.rect;
    });

    assert!(
        (finding_rect.height() - 48.0).abs() <= 0.6,
        "finding row height {0}",
        finding_rect.height()
    );

    assert!(
        has_text(&out, "Track too close to the edge"),
        "finding title not painted"
    );

    assert!(has_text(&out, "Show"), "finding Show action not painted");

    assert!(has_text(&out, "Hide"), "finding Hide action not painted");

    assert!(has_text(&out, "Mute"), "finding Mute action not painted");

    let mut list_rect = egui::Rect::NOTHING;
    frame(&ctx, vec![], |ui| {
        list_rect = list_row(ui, true, "board.top.gbr", "Open this plot", |ui| {
            ui.label("ready");
        })
        .rect;
    });

    assert!(
        (list_rect.height() - 36.0).abs() <= 0.6,
        "list row height {0}",
        list_rect.height()
    );

    Ok(())
}

/// A long output folder path fits a narrow Output row with an ellipsis.
#[test]
fn long_output_folder_path_fits_narrow_row_with_ellipsis_or_wrap() -> Result<(), String> {
    let ctx = context(true);
    let folder =
        "/projects/demo-board/rev3/fabrication/outputs/run-2026-01-02/all-gerbers-exported";
    assert_eq!(
        folder.len(),
        folder.chars().count(),
        "the path is plain ASCII for this test"
    );
    let line = OutputLogLine {
        at_secs: 45_000,
        status: OutputLineStatus::Ok,
        text: folder,
    };
    let mut row_rect = egui::Rect::NOTHING;
    let out = frame(&ctx, vec![], |ui| {
        ui.set_width(220.0);
        row_rect = output_log_row(ui, &line).rect;
    });
    let mut saw_message = false;
    let mut elided = false;
    for shape in &out.shapes {
        let egui::Shape::Text(t) = &shape.shape else {
            continue;
        };
        if !t.galley.text().starts_with('/') {
            continue;
        }
        saw_message = true;
        if t.galley.elided {
            elided = true;
        }
        let bounds = t.galley.rect.translate(t.pos.to_vec2());
        let clip = shape.clip_rect;
        let spills = bounds.max.x > clip.max.x + 1.0 || bounds.min.x < clip.min.x - 1.0;
        assert!(
            !spills || t.galley.elided,
            "output message painted past its clip without an ellipsis"
        );
        assert!(
            bounds.max.x <= row_rect.max.x + 1.0,
            "output message ran past the row right edge"
        );
    }
    assert!(saw_message, "the output row did not paint the folder path");
    assert!(
        elided,
        "a path this long in a 220 point row should show an ellipsis"
    );
    Ok(())
}

/// With a larger mono font the time stamp and message still leave a gap between them.
#[test]
fn output_log_row_time_and_message_do_not_overlap_with_larger_mono_font() -> Result<(), String> {
    let ctx = context(true);
    ctx.style_mut_of(ctx.theme(), |style| {
        style
            .text_styles
            .insert(TextStyle::Monospace, FontId::monospace(22.0));
    });
    let line = OutputLogLine {
        at_secs: 45_000,
        status: OutputLineStatus::Ok,
        text: "Exported plots",
    };
    let time_label = crate::ui_kit::rows::output_line_time_hhmm(line.at_secs);
    let out = frame(&ctx, vec![], |ui| {
        ui.set_width(360.0);
        output_log_row(ui, &line);
    });
    let mut time_rect = None;
    let mut message_rect = None;
    for shape in &out.shapes {
        let egui::Shape::Text(t) = &shape.shape else {
            continue;
        };
        let rect = t.galley.rect.translate(t.pos.to_vec2());
        if t.galley.text() == time_label {
            time_rect = Some(rect);
        } else if t.galley.text().starts_with(line.text) {
            message_rect = Some(rect);
        }
    }
    let time_rect = time_rect.ok_or("the time stamp was not painted")?;
    let message_rect = message_rect.ok_or("the message was not painted")?;
    const LEGACY_TIME_MESSAGE_OFFSET: f32 = 44.0;
    const TIME_MESSAGE_GAP: f32 = 8.0;
    let time_width = time_rect.width();
    assert!(
        time_width > LEGACY_TIME_MESSAGE_OFFSET,
        "the time stamp should be wider than the old fixed offset at this font size (width {time_width})"
    );
    let gap = message_rect.min.x - time_rect.max.x;
    assert!(
        (gap - TIME_MESSAGE_GAP).abs() <= 0.6,
        "expected an {TIME_MESSAGE_GAP} pt gap after the time stamp, got {gap}"
    );
    Ok(())
}
