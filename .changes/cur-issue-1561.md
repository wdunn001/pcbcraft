---
type: fix
area: engine
issues: [1561]
user_visible: true
docs: [crates/doc/src/lib.rs, crates/io/src/generate.rs, crates/engine/src/lib.rs]
summary: Older pdf job records at board.pdf export the board drawing; a failing linked fab_drawing there is not replaced, board.pdf is not written, and a job with no other output returns an error.
---
