---
type: fix
area: engine
issues: [682]
user_visible: true
docs: [crates/engine/src/lib.rs]
summary: Output jobs can be removed after a failed run, and one failing export kind no longer blocks the rest.
---