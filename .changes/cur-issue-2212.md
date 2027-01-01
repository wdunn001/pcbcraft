---
type: fix
area: engine
issues: [2212]
user_visible: true
docs: n/a: behaviour fix documented in engine doc block beside prepare_laser_rivet_fields_on_set
summary: machine.set refuses non-empty new or changed rivet sizes on a laser profile and points to board.layer_connection.set; omitted fields still clear legacy copies.
---