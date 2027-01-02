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

- `[part]`: `id`, `manufacturer`, `mpn`, optional `description`, `keywords`, and `dock_category` (`ic_mcu` when omitted; op amps use `ic_analog`), optional `lifecycle` with matching `lifecycle_source_url` to the maker or distributor page where the phrase was read (the URL must start with `http://` or `https://`; validation refuses a non-empty lifecycle without that web address, including placeholders such as `n/a`; when `lifecycle` is omitted, the part lists as Unknown in the library UI)
- `[[package]]`: one row per placeable package variant: `id`, `label`, `pin_count`, `body_length_mm` (x), `body_width_mm` (y), optional `body_offset_y_mm` (body centre y from the pad origin, y down, for `module_u` and `explicit` modules whose antenna end reaches past the pads), `pinout` (figure or table and page), `drawing` (package drawing and page)
- `[package.land]`: `style` (`dip`, `dual`, `quad`, `corner_quad`, `single`, `sot223`, `sot25`, `module_u`, `explicit`, `cited`), `pitch_mm` (for `corner_quad`, horizontal centre to centre of the left and right pad columns), `span_mm` (centre to centre of opposite rows, or for `corner_quad` vertical centre to centre of the top and bottom pad rows), optional `module_bottom_row_y_mm` on `module_u` parts, `pad_width_mm`, then `pad_length_mm` for surface mount or `drill_mm` for through-hole, `tab_width_mm` and `tab_length_mm` for a tab or an exposed pad that takes the last pin number, optional `tab_x_mm` and `tab_y_mm` on `module_u` parts when the exposed pad centre is not the pad origin, `thermal_size_mm` instead of the tab sizes for the square exposed pad of a `quad` whose pin is numbered `EP`, `module_left`, `module_bottom` and `module_right` pad counts on `module_u` parts, and `basis`
- `[[package.land_pad]]` when `style = explicit`: `number`, `x_mm`, `y_mm`, `width_mm`, `length_mm`
- `[[package.land.pad]]` when `style = cited`, one row per pad: `number`, `pad_type` (`smd`, `tht`, `npth`), `shape` (`rect`, `oval`, `circle`), `x_mm`, `y_mm`, `width_mm`, `height_mm`, `drill_mm`, optional `drill_height_mm` for slot drills. A `cited` land needs no `pitch_mm`, `span_mm` or `pad_width_mm`
- `[[package.land.hole]]` when `style = cited`, optional unnumbered locating holes: `x_mm`, `y_mm`, `drill_mm`
- `[package.antenna_keepout]` on antenna modules: `drawing`, `x_min_mm`, `x_max_mm`, `y_min_mm`, `y_max_mm`
- `[[package.pin]]`: pins for that package only (`number`, `name`, `kind` as `PinKind`). A `~` before a signal name stands for the bar the datasheet draws over it (`~RESET`, `~OC1B`)

Optional `[limits]`: supply and logic fields the rule checks may read later (`vdd_min`, `vdd_max`, `vih_min`, `vil_max`, `idd_white_max` as strings; empty when not cited).

## Land patterns

`basis = "maker"` copies the datasheet's recommended land pattern. `basis = "derived"` is for datasheets that give only the package drawing:

- Surface mount gull wing: outer edge to outer edge is the largest lead span plus 0.7 mm; inner edge to inner edge is the smallest lead span less twice the longest foot, less 0.1 mm; pad width 0.6 mm at 1.27 mm pitch.
- Through-hole DIP: 1.6 mm pad with 0.8 mm drill. TO-220: 1.7 mm pad with 1.2 mm drill.

## Generation

Footprint pads come from `[package.land]`, numbered counterclockwise from pin 1 seen from the top, in footprint coordinates, which are y down; the fabrication files flip them. A `cited` land pattern keeps the pad order of the maker's layout, drawn from the component side, and a test per connector pins where contact 1 sits. Symbols place pins on a 2.54 mm grid with names and electrical types from the file.

## Tests

Every pin name of every package is written out again in `crates/library/tests/builtin_part_*.rs`, typed from the datasheet. Regulator and PIC land dimensions are checked against the package drawing named in each file in `builtin_part_regulator.rs` and `builtin_part_pic.rs`.