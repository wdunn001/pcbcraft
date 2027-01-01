---
type: fix
area: io
issues: [2666]
user_visible: true
docs: [crates/io/src/schematic_sim.rs]
summary: Simulation netlist build now asks for R, L, V or I parts before reporting a missing ground net when only capacitors are marked.
---