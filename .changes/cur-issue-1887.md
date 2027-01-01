---
type: fix
area: sim
issues: [1887]
user_visible: true
docs: [crates/io/src/schematic_sim.rs, crates/engine/src/sim.rs]
summary: DC simulation runs when an inductor has no readable inductance value, while SPICE export still asks for one.
---