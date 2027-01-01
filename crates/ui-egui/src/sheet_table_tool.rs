//! Schematic part table tool: drop a component field table on the sheet.
//!
//! Context: the Schematic Add menu arms the tool. One click on the canvas runs
//! `schematic.table` at the snapped point. The tool stays armed until Esc.
//! Local rules: nothing is stored on the app between clicks; each click edits the sheet.
//!
//! # Dependencies
//! - crates/engine/src/lib.rs
//! - `schematic.table`
//! - crates/ui-egui/src/canvas.rs (`snap`)
//! - crates/text/strings/en.json (every label and tooltip)
//!
//! # Do not
//! - Use this on the board tab; the table belongs to the schematic only.

use super::*;
use crate::canvas::snap;

impl App {
    /// Handle a click while the part table tool is armed.
    ///
    /// # Rules
    /// - One click places the default reference and value table at the snapped point.
    ///
    /// # Dependencies
    /// - crates/engine/src/lib.rs
    /// - `schematic.table` default fields
    pub(crate) fn sheet_table_click(&mut self, pos: Point) {
        self.run(
            "schematic.table",
            json!({
                "position": snap(pos),
            }),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_click_adds_schematic_table_graphics() {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = crate::e2e::support::create_app(shared, Preferences::default(), None, None);
        app.tool_call("sample_design", json!({}));
        app.tab = Tab::Schematic;
        app.tool = Tool::SheetPartTable;
        let before = app
            .project
            .graphics
            .iter()
            .filter(|g| g.layer == "schematic")
            .count();
        app.canvas_click(Point::new(80.0, 80.0), 10.0);
        let after = app
            .project
            .graphics
            .iter()
            .filter(|g| g.layer == "schematic")
            .count();
        assert!(
            after > before + 3,
            "the table adds lines and labels on the sheet: {} -> {} ({})",
            before,
            after,
            app.message
        );
    }
}
