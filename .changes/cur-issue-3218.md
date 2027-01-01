---
type: fix
area: engine
issues: [3218]
user_visible: true
docs: [docs/library-tab.md, docs/guide/en/reference/commands.md, crates/engine/src/library_binary.rs, crates/engine/src/authoring.rs]
summary: PartModel import keeps both footprints when a name is already taken and skips a repeat of the same file.
---