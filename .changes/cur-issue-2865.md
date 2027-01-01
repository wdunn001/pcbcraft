---
type: fix
area: io
issues: [2865]
user_visible: true
docs: [crates/io/src/spice_netlist.rs, crates/io/src/schematic_sim.rs]
summary: SPICE export maps control characters in component references so element lines stay on one line.
---