---
type: fix
area: io
issues: [2514]
user_visible: true
docs: [crates/io/src/fiber_laser.rs]
summary: Fiber laser export now refuses a NaN or infinite stencil kerf instead of silently using zero.
---