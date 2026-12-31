---
type: fix
area: text
issues: [2891]
user_visible: true
docs: [crates/text/src/lib.rs]
summary: Length labels in mils and inches use minimum decimals from the rounded value, so 9.9999 mil shows as 10.0 mil.
---