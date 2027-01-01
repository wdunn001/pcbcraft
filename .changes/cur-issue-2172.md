---
type: fix
area: io
issues: [2172]
user_visible: false
docs: [crates/io/src/wave_csv.rs]
summary: Waveform CSV samples use ten significant digits so round trip stays within 1e-9 relative.
---