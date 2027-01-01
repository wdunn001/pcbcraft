---
type: fix
area: engine
issues: [2529]
user_visible: true
docs: [crates/engine/src/lib.rs]
summary: Linked artifact paths block only the matching file; gerber job layers still land under gerber/ when another record uses that folder.
---