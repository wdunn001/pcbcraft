---
type: fix
area: io
issues: [2973]
user_visible: true
docs: [crates/io/src/schematic_sim.rs]
summary: A zero-valued inductor is modeled as a DC short while SPICE export still refuses it.
---