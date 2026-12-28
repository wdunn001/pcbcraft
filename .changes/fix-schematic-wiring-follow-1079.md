---
type: fix
area: schematic
issues: [1079, 1077]
user_visible: true
docs: n/a: behaviour matches issue acceptance; Findings messages explain the rule
summary: Schematic wires follow parts and symbols through the usual move, drag, delete, paste and page commands, bus taps included; bus entry draws a straight stub from the bus to the pin; breaks between drawing and netlist, including split islands on one net, are reported as errors.
---
