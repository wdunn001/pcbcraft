---
type: fix
area: doc
issues: [3982]
user_visible: true
docs: [crates/doc/src/layer_connection.rs, crates/engine/tests/machine_library.rs]
summary: Reopening a plated board no longer pulls rivet settings off the laser on its own; an engine test guards the set command path.
---