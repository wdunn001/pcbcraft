---
type: fix
area: schematic
issues: [1079, 1077]
user_visible: true
docs: n/a: behaviour matches issue acceptance; Findings messages explain the rule
summary: Schematic wires follow parts and symbols through the usual move, drag, delete, paste and page commands, bus taps included; bus entry draws a straight stub from the bus to the pin; ERC reports wire_loose_end, pin_not_joined and net_drawn_split when the drawing and netlist diverge (split islands also treat labels and ports on a wire segment as one island); net labels and ports on a wire segment slide with the wire and delete cut-back trims to them; wire.place and wire.remove_point refuse endpoints that would merge distant nets or drop a tee branch; collapsing a sheet instance removes copied parent wiring only when geometry and net match; multi-selection drags use selection.translate so any count stays one undo step without the batch cap.
---
