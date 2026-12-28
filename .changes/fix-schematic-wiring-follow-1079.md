---
type: fix
area: schematic
issues: [1079, 1077]
user_visible: true
docs: n/a: behaviour matches issue acceptance; Findings messages explain the rule
summary: Schematic wires follow parts and symbols through the usual move, drag, delete, paste and page commands, bus taps included; bus entry draws a straight stub from the bus to the pin; ERC reports wire_loose_end, pin_not_joined and net_drawn_split when the drawing and netlist diverge (split islands ignore separate power, global labels and hierarchy ports on the same net); batch accepts up to 512 commands in one undo step; multi-selection drags use selection.translate so any count stays one undo step without hitting the batch cap.
---
