---
type: fix
area: rules
issues: [1366]
user_visible: false
docs: [crates/geom/src/view.rs, crates/geom/src/lib.rs, crates/rules/src/acute.rs, crates/io/tests/footprint_handedness.rs, crates/ui-egui/src/e2e/view_side.rs]
summary: Acute pad outlines use footprint place, and layout screen mapping is shared with the canvas camera.
---