---
type: refactor
area: ui-egui
issues: [3789]
user_visible: false
docs: n/a: refactor only in raster.rs with no user facing change
summary: Outline edge offset draws and tests share one miter bisector helper; a source test guards against duplicating that math.
---