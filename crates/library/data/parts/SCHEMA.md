# Cited built-in part file (schema = 1)

File suffix: `.toml` (TOML only in this slice).

## Required provenance

| Field | Meaning |
| --- | --- |
| `[datasheet].url` | Maker datasheet URL (https) |
| `[datasheet].revision` | Document id or edition on the cover |
| `[datasheet].retrieved` | ISO date when the table was captured |

Validation refuses a file when `url` or `revision` is empty.

## Part

- `[part]`: `id`, `manufacturer`, `mpn`, optional `description`, `keywords`, and `dock_category` (`ic_mcu` when omitted; op amps use `ic_analog`)
- `[[package]]`: one row per placeable package variant: `id`, `label`, `pin_count`, `body_length_mm` (x), `body_width_mm` (y), `pinout` (figure or table and page), `drawing` (package drawing and page)
- `[package.land]`: `style` (`dip`, `dual`, `quad`, `corner_quad`, `single`, `sot223`, `sot25`), `pitch_mm`, `span_mm` (centre to centre of opposite rows, or vertical pad span for `corner_quad`), `pad_width_mm`, then `pad_length_mm` for surface mount or `drill_mm` for through-hole, `tab_width_mm` and `tab_length_mm` for a tab, and `basis`
- `[[package.pin]]`: pins for that package only (`number`, `name`, `kind` as `PinKind`). A `~` before a signal name stands for the bar the datasheet draws over it (`~RESET`, `~OC1B`)

Optional `[limits]`: supply and logic fields the rule checks may read later (`vdd_min`, `vdd_max`, `vih_min`, `vil_max`, `idd_white_max` as strings; empty when not cited).

## Land patterns

`basis = "maker"` copies the datasheet's recommended land pattern. `basis = "derived"` is for datasheets that give only the package drawing:

- Surface mount gull wing: outer edge to outer edge is the largest lead span plus 0.7 mm; inner edge to inner edge is the smallest lead span less twice the longest foot, less 0.1 mm; pad width 0.6 mm at 1.27 mm pitch.
- Through-hole DIP: 1.6 mm pad with 0.8 mm drill. TO-220: 1.7 mm pad with 1.2 mm drill.

## Generation

Footprint pads come from `[package.land]`, numbered counterclockwise from pin 1 seen from the top, in footprint coordinates, which are y down; the fabrication files flip them. Symbols place pins on a 2.54 mm grid with names and electrical types from the file.

## Tests

Every pin name of every package is written out again in `crates/library/tests/builtin_part_*.rs`, typed from the datasheet.