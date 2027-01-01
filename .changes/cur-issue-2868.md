---
type: fix
area: io
issues: [2868]
user_visible: false
docs: [crates/io/src/wave_csv.rs]
summary: Waveform CSV near f64 limits round trip without writing text that parses as infinity.
---