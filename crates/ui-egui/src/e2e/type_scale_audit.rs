//! Screenshot audit: chrome text on walk pages uses only the five type-scale sizes.
//!
//! Drawing text on the sheet, the board and a part card's thumbnail is zoom-sized and is skipped.

use super::super::*;
use super::audit::{analyze_entry, listed_walk_controls, walk_ctx};
use super::support::{TallScope, create_app, frame};
use std::collections::HashSet;

const ALLOWED: [f32; 5] = [11.0, 12.0, 13.0, 16.0, 22.0];

fn sample_app(tab: Option<&str>) -> App {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = create_app(shared, Preferences::default(), None, tab);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app
}

fn point_sizes(output: &egui::FullOutput, canvas: egui::Rect) -> HashSet<u32> {
    let mut out = HashSet::new();
    for shape in &output.shapes {
        let egui::Shape::Text(text) = &shape.shape else {
            continue;
        };
        // A part card's thumbnail is a small drawing: its pin text is sized with the symbol.
        let thumbnail = shape.clip_rect.size() == egui::Vec2::splat(crate::library_dock::THUMB);
        if thumbnail || canvas.contains(text.pos) {
            continue;
        }
        for section in &text.galley.job.sections {
            out.insert(section.format.font_id.size.to_bits());
        }
    }
    out
}

/// Every audit-walk page paints chrome text in only the five roles' point sizes.
#[test]
fn screenshot_audit_uses_only_the_five_sizes() -> Result<(), String> {
    let ctx = walk_ctx();
    let pages: Vec<(&str, Option<&str>, Option<Tab>)> = vec![
        ("files", None, Some(Tab::Files)),
        ("schematic", None, Some(Tab::Schematic)),
        ("pcb", None, Some(Tab::Pcb)),
        ("analyze-rules", None, Some(Tab::Analyze)),
        ("settings", None, Some(Tab::Settings)),
        ("analyze-pdn", None, Some(Tab::Analyze)),
        ("library-sources", Some("libraries"), None),
    ];
    let mut problems = Vec::new();
    for (name, arg, tab) in pages {
        let mut app = sample_app(arg);
        if let Some(tab) = tab {
            app.tab = tab;
        }
        if let Some(entry) = analyze_entry(name) {
            app.analyze.entry = entry;
        }
        listed_walk_controls(&ctx, &mut app, name)?;
        let _tall = TallScope::enter();
        let output = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        // The canvas of this frame: the tall screen grows it, and the drawing with it.
        let canvas = app.canvas_rect;
        for bits in point_sizes(&output, canvas) {
            let size = f32::from_bits(bits);
            if !ALLOWED.contains(&size) {
                problems.push(format!("{name}: unexpected font size {size}"));
            }
        }
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems.join("\n"))
    }
}
