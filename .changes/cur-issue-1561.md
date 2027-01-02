---
type: fix
area: engine
issues: [1561]
user_visible: true
docs: [crates/doc/src/lib.rs, crates/io/src/generate.rs, crates/engine/src/lib.rs]
summary: Pdf jobs at board.pdf export the pcb board drawing unless a linked fab_drawing fails; it is not replaced, board.pdf is not written, and a job with no other output returns an error.
---
