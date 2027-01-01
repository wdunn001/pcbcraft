---
type: fix
area: io
issues: [2279]
user_visible: false
docs: n/a: one conditional in gerber package merge, doc block on new helper only
summary: Soldermask Gerber export uses one mask file per board side with stack inference so mask plots, presets and fab output do not duplicate rows.
---