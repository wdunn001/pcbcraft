---
type: fix
area: ui-egui
issues: [1581]
user_visible: true
docs: [crates/rules/src/net_pair_leg.rs, crates/engine/src/profiles.rs, crates/ui-egui/src/protocol_template_dialog.rs, crates/ui-egui/src/lib.rs]
summary: Prefixed I2C nets get their own pull ups and profile apply, and batch adds follow the active layer and clear old refusals.
---