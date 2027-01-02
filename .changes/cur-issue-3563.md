---
type: fix
area: engine
issues: [3563]
user_visible: true
docs: [crates/engine/src/library_binary.rs]
summary: Part model import reuses library symbols and footprints only when a numbered copy of the clashing name already matches.
---