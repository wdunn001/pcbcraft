---
type: fix
area: io
issues: [2530]
user_visible: true
docs: [crates/doc/src/lib.rs, crates/io/src/generate.rs, crates/io/src/migrate.rs]
summary: A fabrication drawing saved as board.pdf stays one after reload; files from older versions are still converted once when opened.
---
