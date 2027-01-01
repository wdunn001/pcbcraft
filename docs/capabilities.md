# What is implemented

Short inventory of behaviour on fork `main`. Open gaps are in
[ROADMAP.md](../ROADMAP.md). First-run steps:
[getting-started.md](getting-started.md).

## Window

One process, one window. Tabs: Files, Schematic, Layout, Analyze, Manufacture,
Library.
Project browser and properties stay docked. Dark default, optional light theme,
optional high contrast in Edit > Preferences > Appearance, persistent accent and
grid. Language can switch to German, Spanish, French or Brazilian Portuguese in
the same dialog. Open schematic and layout views sit in the document dock as
tabs you can close; View brings them back. Help > Help Reference (F1) lists
glossary terms and read-only calculators. Zoom about the cursor, middle-button pan. A drag
held against an edge of the canvas scrolls the view that way. The speed rises
with how far the pointer goes into the margin. A selection box, a part or a
track end can therefore be taken past what is already on screen. Periodic
project recovery, including on a normal close. The browser build shows a
persistent warning when recovery storage is off for the open design, including
when an older recovered copy may still load after a reload.

## Automatic routing

`route.auto` routes on one copper layer and places no vias. Its `method`
parameter names the router; `walkaround` is the default and the only one built.
It does not route on a board whose copper pour already covers the pads of other
nets (#3442).

## Schematic

Built-in two-pin symbols (resistor, capacitor, LED, connector). Project-library
symbols support graphical pin styles. Explicit logical nets. Orthogonal pin-to-pin
wires and free-form wires with editable vertices.
Local, global, hierarchical and power symbols; junctions; no-connect flags.
Free graphics: line, rectangle, circle, arc, polygon, text. Multi-unit symbols
share one reference and footprint; units move independently.

Parts table graphics, dimensions, barcodes (Code 39), find-and-replace across
the project, named component properties, per-part parts-list and placement
inclusion flags, bill of materials grouping.

## Board

Front SMD and plated through-hole pads (circle, rectangle, roundrect, oval).
Unplated footprint pads plus board mounting holes, routed slots and rectangular
edge notches. Straight, two-segment orthogonal and arc tracks. Vias, including
stitch grids, follow plated holes, rivets or soldered wire from design rules.
Teardrop copper grown where tracks meet pads and vias, removed in one pass,
exported with other filled copper. Poured zones with
cutouts; unfilled zones are outline only. Rectangular or polygonal outline,
board cut-outs of any closed shape, Edge.Cuts export. Copper move, width and layer edits update
clearance findings. Step-and-repeat arrays, placement locks, edge docking,
castellated pad flags. Footprints may carry a keepout area that moves with the
part; pours, checks and exports respect it.

Net classes set default width, clearance, length targets and a maximum routed
length that the design rule check enforces. Per-net length targets, width
bounds, net-pair gaps, rectangular rule areas. Built-in interface rule profiles
and profiles loaded from disk apply as one undo step from Analyze > Rule sets.
Assembly variants with do-not-populate sets and footprint swaps.

## Libraries

Search and preview installed symbol and footprint libraries, including inherited
definitions and a built-in parts catalog with datasheet citations. Place, assign
in bulk by reference wildcard, embed used geometry. Import text or binary symbol
and footprint libraries into the project library. When no library matches a
distributor part, Make from datasheet builds a symbol and footprint beside the
PDF for you to review. Part records show verification status, thumbnails and
datasheet actions in the Library tab and Properties. Project-library editors for
pins, pads and drawing primitives. IPC land-pattern generate and read-only
footprint or symbol check commands. `.pcbcraft-lib` round-trip. The 3D view
draws a part's model file, or a generated body when it has none.
Per-footprint clearance and mask/paste margin overrides are stored; only the
clearance is checked.

Pad and unit limits, unsupported styles, and fixture licenses:
[kicad-libraries.md](kicad-libraries.md).

## DC voltage probes

The Probe tool puts a probe on a schematic net or pin, or on a layout pad, track
or via. The simulated DC voltage shows in a badge on the canvas and in the Scope
table on the Analyze tab, where a probe can also be removed. A probe can carry a
minimum and a maximum expected voltage, and the table then says whether the
reading is in range. The same probes are reached through the commands described
in [mcp.md](mcp.md).

## Checks and reports

Initial ERC and DRC with object IDs: shorts, clearance, board edge, cutout,
unrouted nets, pin assignment. Polarised parts warn when the board shows no pin
1, cathode or positive mark. Linear regulators warn when entered ratings predict
overload or junction overheating. Test points can store an expected voltage and
warn when ground is too far away. Findings can be re-levelled or silenced per
code, per object, or per rectangle. A design that sets a probe minimum (probe_min_pad_mm or probe_min_spacing_mm) also lists each net with no probe pad as a finding, and the isolation toolpath preview returns a warning where two copper regions leave a gap narrower than the bit. Pad table, drill chart, board statistics,
impedance estimates from recorded stackup, net chain walk, library part
compare. The responsible sourcing rule set checks minerals reporting, PFAS status and Proposition 65 listed substances, surfacing findings as information or warnings. Compliance data report export (CSV, Markdown, HTML or PDF) summarises
part declarations and supplier questions; it is not a product certification.
File > Export > More… > Compliance data report writes it into the make folder.

## Export

RS-274X Gerber (every copper layer from the stack, outline with cutouts), Excellon (including
plated/unplated split and oval slots), solder mask and paste, stencil SVG with
pad apertures, drill map, fabrication readme, netlist, BOM CSV, DXF,
pick-and-place and positive plots of drawn machine layers. Assembly drawings for
the top and bottom; the fabrication drawing includes a drill map with symbols and
outline dimensions. Output jobs write those drawings as PDF or SVG; the
Documentation package writes PDF. Named output jobs rerun gerbers, netlist,
bill of materials, placement, DXF, panel copies, layer plots and
fabrication-layer PNG rasters. Panel export duplicates fabrication outputs for
every copy in the grid. File export in the UI counts errors and unrouted nets
first and lets you open Findings or export anyway. PNG and SVG previews; plot
report CSVs. Native project is `.pcbcraft`.

## Engine and MCP

Typed commands with JSON schemas, atomic batches, stable IDs, revision guards,
32-step undo, validated saves. Fork `main` lists **306** engine commands and
**359** MCP tools; see [getting-started.md](getting-started.md#cli-and-mcp).
`pcbcraft-cli commands` prints the engine surface. Stdio MCP lists fifteen tools
by default and reaches every command through `find_commands` and `call_command`
([mcp.md](mcp.md#the-tool-list)). MCP also exposes library search, recent files,
inspect, export helpers and rasters.
Headless session or loopback bridge into the live desktop.
The shared UI compiles to WebAssembly. In the browser, Open picks a design
file, Save and some exports download files, and the other exports need the
desktop app.
