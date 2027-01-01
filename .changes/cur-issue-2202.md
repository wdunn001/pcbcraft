---
type: fix
area: io
issues: [2202]
user_visible: true
docs: [crates/io/src/spice_netlist.rs, crates/sim/src/source.rs]
summary: Exported SPICE pulse cards use explicit rise, fall, width and period instead of zero.
---
