//! Schematic sheet linear dimension tool: measure between two points on the sheet.
//!
//! Context: the Schematic Draw menu arms the tool. The first click stores the start
//! point, the second click commits `dimension.add` on the schematic layer with a
//! rubber-band preview while the start is set. The tool stays armed until Esc.
//! Local rules: the start point lives on the app until the dimension is placed;
//! the document changes only on the second click.
//!
//! # Dependencies
//! - crates/engine/src/lib.rs
//! - `dimension.add`
//! - crates/ui-egui/src/canvas.rs (snap, preview painting)
//! - crates/text/strings/en.json (every label and tooltip)
//!
//! # Do not
//! - Use this on the board tab; committed dimensions belong to the schematic only.
//! - Confuse this tool with the ephemeral Measure strip tool, which never edits the sheet.

use super::*;
use crate::canvas::snap;

impl App {
    /// Place a linear dimension from two corners on the sheet.
    pub(crate) fn sheet_dimension_place_two(&mut self, start: Point, end: Point) {
        let start = snap(start);
        let end = snap(end);
        if start.distance(end) < 0.01 {
            return;
        }
        self.run(
            "dimension.add",
            json!({
                "layer": "schematic",
                "start": start,
                "end": end,
            }),
        );
        self.sheet_shape_start = None;
    }

    /// Handle a click while the sheet dimension tool is armed.
    ///
    /// # Rules
    /// - The first click stores the snapped start point.
    /// - The second click places the dimension and clears the start.
    ///
    /// # Dependencies
    /// - crates/engine/src/lib.rs
    /// - `dimension.add` on the schematic layer
    pub(crate) fn sheet_dimension_click(&mut self, pos: Point) {
        let snapped = snap(pos);
        match self.sheet_shape_start {
            None => self.sheet_shape_start = Some(snapped),
            Some(start) => self.sheet_dimension_place_two(start, snapped),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_clicks_commit_a_schematic_dimension() {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = crate::e2e::support::create_app(shared, Preferences::default(), None, None);
        app.tool_call("sample_design", json!({}));
        app.tab = Tab::Schematic;
        app.tool = Tool::SheetDimension;
        let before = app.project.graphic_groups.len();
        app.canvas_click(Point::new(10.0, 10.0), 10.0);
        app.canvas_click(Point::new(30.0, 10.0), 10.0);
        assert_eq!(
            app.project.graphic_groups.len(),
            before + 1,
            "one dimension group was added: {}",
            app.message
        );
        assert!(
            app.project
                .graphics
                .iter()
                .any(|g| g.layer == "schematic" && g.shape == "text" && !g.text.is_empty()),
            "the dimension label is on the sheet: {}",
            app.message
        );
    }
}
