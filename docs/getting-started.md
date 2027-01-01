# Getting started

[wdunn001/pcbcraft](https://github.com/wdunn001/pcbcraft) is the project's home:
code, issues, pull requests and CI all live there. The old tracker on
tangency-labs/pcbcraft is frozen history. Start with
[issue #673](https://github.com/wdunn001/pcbcraft/issues/673).

## Install and run

Need Rust 1.95 or newer. Ubuntu window libraries:

```sh
sudo apt install build-essential pkg-config libxkbcommon-dev libwayland-dev \
  libx11-dev libxi-dev libxrandr-dev libxcursor-dev libgl1-mesa-dev
```

```sh
git clone https://github.com/wdunn001/pcbcraft.git
cd pcbcraft
cargo run -p pcbcraft -- --sample
```

Open a saved project, or a specific tab:

```sh
cargo run -p pcbcraft -- --project led.pcbcraft --tab pcb
```

Headless capture without a desktop (Xvfb):

```sh
xvfb-run -a -s '-screen 0 1600x1100x24' \
  env -u WAYLAND_DISPLAY WGPU_BACKEND=vulkan \
  cargo run -p pcbcraft -- --sample --capture /tmp/pcbcraft.png
```

To capture one schematic page by name or number, add `--tab schematic --sheet PAGE`.
The view fits the whole page. `cargo xtask screenshots` accepts the same
`--sheet PAGE` flag for schematic views. A typo in `PAGE` makes the run fail
instead of saving another page.

Windows uses the same `cargo run -p pcbcraft -- --sample` line natively.

## CLI and MCP

```sh
cargo run -p pcbcraft-cli -- commands
cargo run -p pcbcraft-cli -- sample --out led.pcbcraft
cargo run -p pcbcraft-cli -- run examples/led-indicator.json --save led.pcbcraft
cargo run -p pcbcraft-cli -- checks --project led.pcbcraft
cargo run -p pcbcraft-cli -- snapshot --sample --view pcb --out led.png
cargo run -p pcbcraft-cli -- mcp
cargo run -p pcbcraft-cli -- mcp --connect 127.0.0.1:7991
```

`commands` prints the engine command list. Fork `main` exposes **306** engine
commands and **359** MCP tools (session helpers plus every command). A stdio
`pcbcraft-cli mcp` session lists **15** tools by default; `find_commands` and
`call_command` reach the rest, and `--all-tools` lists them all. Counts are also
in [architecture.md](architecture.md#limits) and [mcp.md](mcp.md#the-tool-list).

MCP is JSON-RPC over newline-delimited stdio; logs go to stderr. Client setup:
[mcp.md](mcp.md).

Bridge the CLI into a running desktop with `--control 127.0.0.1:7991` on the
app and `--connect` on `pcbcraft-cli mcp`. Bind loopback only.

## First circuit

1. Load **LED example**, or press **A**, pick a symbol, click to place.
2. Press **W**, click two pin circles. A net is created when neither pin has
   one; conflicting nets are refused.
3. **Sync to PCB** builds footprints for parts that have an assignment.
4. Press **X**, click two same-net pads. The track is orthogonal pad-to-pad.
5. Open the **Findings** sheet (View > **Checks**). Save `.pcbcraft`.

Limits you will hit on this path: the router does not avoid obstacles; inspect
clearance findings. Tracks and vias joined to a pad follow when you move its
footprint, in one undo step. Wire crossings do not join logical nets.

`examples/dual-amplifier.pcbcraft` is a larger native sample (multi-unit op-amp,
edited DIP8, front and back copper).

`examples/showcase.pcbcraft` is the finished showcase board: a battery powered
sensor node with 55 parts on three schematic pages, a four-layer board with
ground and power pours, stitching vias, a USB pair, two builds and no check
findings. Open it from the Start page (**Showcase board**). Regenerate it with
`cargo xtask showcase`; `examples/showcase-with-findings.pcbcraft` is the same
design with one error and two warnings, for reading the Findings sheet.

The showcase board opens set up for the analyses and the factory:

- Six voltage probes with expected ranges, and load currents for the DC solution.
- A USB net class and differential pair with a 90 ohm target over the ground
  plane, a gap between the power and USB classes, and one custom check.
- Fabrication limits, and a stackup with the thickness and permittivity of each
  dielectric.
- Fabrication, assembly and document output jobs, and a 2 by 2 panel.

No placement machine is saved in it, since the machine belongs to a shop. Part
numbers are left empty in the parts list.

## What the checks cover

Design checks run after every edit. Open the Findings sheet from View or the status counts to read what they found, grouped by check.

- Pins with no connection (pins flagged no-connect are skipped), parts with no footprint, and power pins left floating.
- Copper clearance, using the strictest of the board default and the net classes on either side. A rule between two named nets can ask for a bigger gap.
- Track width, stub length and minimum arc radius against the net class limits when set, plus acute corners at track joints and shallow rect-pad joins.
- Pads, drills, part courtyards, board text and silkscreen that touch or overlap, and cut, perforation and mask figures against copper, pads and the board edge.
- Board outline edge and cutout clearance.

Limits: some findings can be false alarms. When fabrication limits are set on the board, minimum track width, drill size, and annular ring on vias and plated pads are checked, and drills that touch or overlap are errors. You can apply a named fabrication preset that sets all the limits at once and records where the values came from. Clearance between two named net classes can be set independently of the board default. Pin-type rules beyond ERC, zones and hierarchy are not covered yet. Each check can be set to warning or turned off in the project rules. Hide this hides one finding; Quiet this area hides a check inside a box around the finding.

## Layout shapes and cut-outs

A cut-out can be any closed shape: a circle, a preset shape, or straight and arced segments you give point by point. On the Layout tab, pick the Cutout tool, choose a shape and click on the board; a freehand shape closes on its first point or with Enter. The pointer is a crosshair with scissors, and after the first click a preview shows the shape that will be cut; a circle shows its size before the click. Select a cut-out to drag its corners, bend its sides or set its size. A selected drawn shape has a Cut out this shape button. On the board outline, cut-outs and drawn polygons, square markers are corners and round markers bend a side. To bend a straight side, drag the circle slightly off the edge midline. Drag a side to move it or nudge the picked side with the arrow keys when the keyboard cursor is off; press K for a keyboard cursor on the Layout tab, then arrow keys move that cursor instead. Type a side offset in Properties for a picked side or its curve marker. Click a corner and press Delete, or right click it, to remove it. `board.cutout.add` makes one, `board.cutout.from_shape` turns drawn board shapes into one, and the other `board.cutout.*` commands move, resize and edit it.

## The 3D view

The 3D view cuts drills, mounting holes and cutouts through the board. A cutout that crosses the board edge shows as a notch. When something cannot be cut, the line under the view says what was left out and how many.

## Assembly marks in 3D

The 3D view paints assembly marks in a dark magenta, on the top and on the bottom, so they stand apart from pads and tracks. The mask is open over each one.

## Libraries

Open **Libraries**. Search a symbol, preview it, **Place in schematic**. Select
the placed part, **Assign footprint**, pick a package whose pad numbers match
the pins. **Sync to PCB** keeps existing placements and reports symbols that
still need a package. Used geometry is embedded in the project file.

**Edit a copy**, **New symbol**, or **New footprint** writes into the project
library. `.pcbcraft-lib` collections are reusable. Placed definitions do not
change until you reassign. Formats, pad limits and fixture licenses:
[kicad-libraries.md](kicad-libraries.md).

## Import a file

File, Import brings in a board or schematic interchange file, a DXF or SVG drawing, a
schematic sheet, a symbol library file, a footprint file or a machine profile. Pick the
kind, press Choose file… (or drop the file on the window), then press Import. The window
says why when a file cannot be read. In the web build a schematic with sub-sheets cannot
be imported from one chosen file.

## Keyboard

| Shortcut | Action |
| --- | --- |
| A | Add-symbol chooser (schematic) |
| W | Wire between pins (schematic) |
| X | Route between pads (PCB) |
| M | Move selection, then click destination |
| R | Rotate selection 90 degrees |
| E | Properties |
| Delete | Delete selection |
| Escape | Cancel tool |
| Ctrl+Z / Ctrl+Y | Undo / redo (Ctrl+Shift+Z also redoes) |
| Ctrl+S | Save |
| Ctrl+K | Command panel |
| Home | Fit the active canvas |

These are the shipping defaults, not a full user keymap.

## Screen readers

The desktop app hands its controls to the screen reader through AccessKit, so Narrator on Windows and VoiceOver on macOS can read the buttons, menus, tabs and settings by name. Linux support is not claimed yet. The canvas buttons Fit, Move and Rotate have names too. Nothing is sent until a screen reader asks, so the app costs nothing extra for everyone else. The WCAG 2.2 map is in [accessibility-wcag.md](accessibility-wcag.md).

## Contribute

Branch from `main`, merge the latest `origin/main` before the last push and push
the feature branch only. Open a pull request against `main`. The green CI run on
that pull request is the proof. A local `cargo xtask ci` is optional and heavy: it
builds the whole workspace. If your machine struggles, push and read the CI run.
Every pull request also adds one change file under `.changes/`
([.changes/README.md](../.changes/README.md)). Rules: [CONTRIBUTING.md](../CONTRIBUTING.md),
[AGENTS.md](../AGENTS.md), [ci.md](ci.md). Onboarding:
[issue #673](https://github.com/wdunn001/pcbcraft/issues/673).

## What to read next

| Goal | Page |
| --- | --- |
| Feature inventory | [capabilities.md](capabilities.md) |
| Planned work | [ROADMAP.md](../ROADMAP.md) |
| Crate layers | [architecture.md](architecture.md) |
| How the first subset was checked | [validation.md](validation.md) |
| Adapted code and library licenses | [ATTRIBUTION.md](../ATTRIBUTION.md) |
| WCAG 2.2 map | [accessibility-wcag.md](accessibility-wcag.md) |
| Doc map | [README.md](README.md) |

Properties names each part kind in your language, for example Test point or Resistor, under the part reference.
