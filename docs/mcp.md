# MCP and live control

## Getting started

Build the CLI, start MCP on stdio, and call `design.summary` and `inspect_design` before any edit.
To work in the design the desktop shows, turn on **Let AI agents connect** in
Preferences, Assistant (see [The open window](#the-open-window)). Tool and command counts on fork `main` are in
[getting-started.md](getting-started.md).

```sh
cargo build -p pcbcraft-cli
cargo run -p pcbcraft-cli -- mcp
```

## Details

The executable `pcbcraft-cli mcp` implements a stdio MCP server. It negotiates
2025-11-25, 2025-06-18 or 2024-11-05 protocol versions, advertises tools, and returns
tool failures as `isError` responses. Messages are capped at 1 MiB. Until a
successful `initialize`, the stdio server answers every request except `initialize` and
`ping` with error -32002; notifications get no reply. A call that gives the same
`part.place` parameter key twice is a tool failure and places nothing.

### Set up the assistants on this computer

In the app: Help, **Connect AI assistants**. Each assistant found has a Connect button, which adds
the `pcbcraft` entry and turns on **Let AI agents connect**, so the assistant works in the open
window. Disconnect takes the entry out, and turns window access off when no other assistant is
connected.

The app also adds the entry by itself each time it starts, to every assistant found except those
disconnected in that window. This gives an assistant the command only; window access stays off
until it is turned on. Preferences, Assistant, **Make PCBCraft available to AI apps on this
computer** turns this off and takes the entries out. A development build never does it.
Resetting the Assistant tab in Preferences does not clear that disconnect list or turn this
checkbox on when it was off.

From a terminal:

```sh
pcbcraft-cli mcp setup             # every assistant found
pcbcraft-cli mcp setup --dry-run   # say what would change, write nothing
pcbcraft-cli mcp setup --client opencode
pcbcraft-cli mcp setup --remove
```

This adds one entry named `pcbcraft`, with the path of this `pcbcraft-cli`, to each assistant whose
settings folder exists:

| `--client` | File |
| --- | --- |
| `opencode` | `~/.config/opencode/opencode.json`, or `opencode.jsonc` when only that exists |
| `claude-desktop` | `claude_desktop_config.json` in the app's settings folder |
| `claude-code` | `~/.claude.json` |
| `cursor` | `~/.cursor/mcp.json` |
| `codex` | `~/.codex/config.toml`, or in `CODEX_HOME` |
| `gemini` | `~/.gemini/settings.json` |
| `copilot` | `~/.copilot/mcp-config.json` |
| `windsurf` | `~/.codeium/windsurf/mcp_config.json` |
| `zed` | `~/.config/zed/settings.json` |
| `vscode` | `mcp.json` in the user settings folder |
| `muse` | `~/.config/muse/settings.json` |
| `atomcode` | `~/.atomcode/mcp.json`, or in `ATOMCODE_HOME` |

- Comments, other servers and other settings stay as they are. The version before the change is
  kept beside the file as `NAME.bak`.
- An entry that points at another copy of `pcbcraft-cli` is updated. An entry with other arguments
  or another program is yours and is left alone, also by `--remove`.
- A file that does not parse is reported and left alone, and an entry to paste is printed.
- From the AppImage the entry names `~/.local/bin/pcbcraft-cli`, a small launcher the AppImage
  writes when it starts. From the Flatpak it runs `flatpak run --command=pcbcraft-cli`. The Flatpak
  cannot see the assistants' own folders, so there setup prints the entry to paste.

#### AppImage without the launcher yet

If `pcbcraft-cli mcp setup` runs from inside the AppImage before `~/.local/bin/pcbcraft-cli`
exists, it stops with an error. Setup needs that launcher, not the copy inside the AppImage
mount. The message names two common causes and what to change:

- Desktop integration off: unset `PCBCRAFT_NO_DESKTOP_INTEGRATION`, remove
  `~/.local/share/pcbcraft/no-desktop-integration` if it exists, then start PCBCraft from the
  AppImage file once so it can write the launcher.
- Another file at `~/.local/bin/pcbcraft-cli`: rename or remove it, then start PCBCraft from the
  AppImage file once.

After the launcher exists, run `pcbcraft-cli mcp setup` again.

Restart an assistant that is running for it to see the entry. To write the entry by hand:

```json
{
  "mcpServers": {
    "pcbcraft": {
      "command": "/absolute/path/to/target/debug/pcbcraft-cli",
      "args": ["mcp"]
    }
  }
}
```

### The open window

Preferences, Assistant, **Let AI agents connect** is off for a new install. While it is on,
`pcbcraft-cli mcp` with no flags edits the design in the open window, and the person sees each
change and can undo it.

- The window listens on a free loopback port. Other computers cannot reach it.
- It writes `control/PORT.json` in the PCBCraft settings folder, with the address and a random
  token made for this launch. Only the user can read the file and its folder. The file goes when
  the setting is turned off or the app closes.
- A request without the token is refused with error `-32001` and runs nothing.
- `open`, `save`, `new_design` and `sample_design` are answered by the window itself, so its title
  and file follow. The other tools also work while the window is minimised.
- `screenshot` with `view: "window"` returns a PNG of the window as the person sees it; `schematic` and `pcb` draw the design without a window. Window PNGs are at most 2000 pixels on the longer side. A minimised window, or a session with no window, gets an error that says so.
- With several windows, the one that turned the setting on last is used.
- With no window, the tools work on a private design. Once that design has edits the session stays
  on it. Once a session has used a window and the window goes away, calls fail and say why, until a
  window is back.
- `--headless`, `--project FILE` and `--sample` always use a private design.

The code is `crates/mcp/src/live.rs` and `crates/ui-egui/src/agent_access.rs`.

### A fixed port without a token

For local automation, launch:

```sh
pcbcraft --sample --control 127.0.0.1:7991
pcbcraft-cli mcp --connect 127.0.0.1:7991
```

The bridge binds only to literal loopback addresses. It is trusted local automation
with filesystem access as the invoking user. It has no remote authentication.
Only tools/call requests are forwarded; tool discovery comes from the same registry.
Do not expose this port through forwarding to an untrusted network.

### Assistant gated bridge

When the desktop assistant starts a user's coding agent, it also starts a separate
loopback MCP bridge (`start_gated_bridge` in `crates/mcp`). That bridge picks a free
port on `127.0.0.1`, returns the port to the app, and requires a per-launch random
token on every JSON line. Requests without a matching token get error `-32001`
(unauthorized). `tools/list` is answered locally from the tool registry;
`tools/call` is handed to the assistant gate and may wait up to 300 seconds while
the user approves a change. The CLI waits as long for that reply; an app that cannot
be reached still fails within three seconds.

The agent's MCP entry uses `pcbcraft-cli mcp --connect 127.0.0.1:PORT --token TOKEN`.
The token is passed on the command line in the agent session setup, not in the agent's
environment. An agent could read its own session parameters; the gate, not the token,
is the real guard.

For manual testing, pass the same token to the CLI:

```sh
pcbcraft-cli mcp --connect 127.0.0.1:PORT --token TOKEN
```

When `--token` is omitted, `PCBCRAFT_CONTROL_TOKEN` is used (the same variable name
as for the unauthenticated `--control` bridge, but the assistant bridge uses a fresh
token each launch).

How the server measures against the specification, and the test list, are in
[mcp-conformance.md](mcp-conformance.md).

## Recommended agent flow

1. `design.summary`: a short, bounded view of the design (counts, board, parts, nets, findings). Read it first.
2. `inspect_design`: read current revision, stable IDs and capability limits when you need a full record.
3. `list_commands`: inspect schemas and millimetre/degree units.
4. `execute` or `batch`: supply `expected_revision` when coordinating concurrent edits. Preview and export commands that only read the design (for example `gerber.files` with no directory, `netlist.export`, `components.table.export`, `laser_job.package`, and `bom.export`) do not change the revision or undo history.
5. `checks`: inspect scope, findings and object IDs; initial checks are not full ERC/DRC.
6. `screenshot`: obtain a PNG of `window`, `schematic` or `pcb`.
7. `save` / `export`: use server-host paths. WSL paths differ from Windows paths.

Every engine command is also a directly callable MCP tool, such as `component.add`
or `board.cutout.add`. Use the generic `execute` wrapper for revision guards.

```json
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"example","version":"1"}}}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"execute","arguments":{"command":"component.add","params":{"kind":"resistor","position":{"x":30,"y":20}},"expected_revision":0}}}
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"inspect_design","arguments":{}}}
```

Atomic batch example:

```json
{"commands":[{"command":"board.resize","params":{"width":80,"height":50}},{"command":"board.cutout.add","params":{"center":{"x":5,"y":5},"radius":1.6}}],"expected_revision":1}
```

The entire batch is one undo step. Failure leaves document, revision and history
unchanged. New/open/sample replacements are undoable. IDs are not recycled after undo.

`screenshot` with `schematic` or `pcb` renders a headless design preview without a window.
`view: "window"` returns a PNG of the open window as the person sees it; the window must not be minimised.
The desktop `--capture /absolute/path.png` option is another way to save a UI image from the CLI.

## Library workflow

`library.list` filters part listings (embedded Samtec connector series records, the open project's saved parts, installed libraries and any `listings` you pass) with one
filter (`categories`, `packages`, `value_min`, `value_max`, `voltage_min`,
`temp_range`, `stock_min`, `lifecycle`, `sources`, `rohs`, `text`), `limit`
(1-100) and a `cursor` from the previous answer. It returns `items`,
`next_cursor` and `total_known`. A listing with an empty number never matches a
numeric filter. Results are grouped by source in each source's own order and are
not ranked across sources. Optional `listings` carries already loaded
distributor pages to filter with the same rules. It is read-only.
Embedded cited parts (`source_id` `builtin-part`) include `symbol`, `footprint` and
`package_key` for the default package. Call `library.builtin.place` with `part_id`,
optional `package_id`, `target` and `position` to generate and place in one undo
step. Or call `library.builtin.generate` with that row (or with `part_id` and
optional `package_id`), then `part.place` with the returned symbol and footprint
objects.

`library.catalog` discovers host folders and returns `configurable_connectors` (the embedded Samtec series catalog; see docs/samtec-library.md). `library.search` accepts `path`, `kind`
(`symbol` or `footprint`), optional `query`, and `limit` (1–100). A symbol path is
a `.kicad_sym` file; a footprint search path is a `.pretty` directory. Results
report search and directory-scan truncation. `library.inspect_symbol` accepts
`path` and `name`; `library.inspect_footprint` accepts a `.kicad_mod` `path`.
Read tools return resolved geometry and unsupported features without changing or
locking the project. Symbol catalogs cache two files using length/mtime; restart
to refresh external replacements deliberately preserving both metadata fields.

`component.place_library` accepts `path`, `symbol`, `position` and optional
`reference`/`value`. `footprint.assign` accepts component `id` and footprint `path`.
The engine validates supported placement and exact numbered-pin/pad correspondence,
embeds the used definitions, and makes assignment undoable. `board.sync` returns
`unassigned_components` rather than inventing packages for imported symbols.
These commands also work in atomic batches and the live desktop bridge.

`part.attach_source` records distributor answers on a placed component in one undo
step. It requires component `id`, non-empty `manufacturer` and `mpn`, and accepts
optional `datasheet`, `distributor`, `sku`, `stock`, `retrieved_at`, and `checked_at`. It writes named properties
`Manufacturer`, `MPN`, `Datasheet`, and either `SKU` or `<distributor> SKU` when a
seller line is present. Length and control-character checks match `component.field`.
The library crate searches online part sources; the engine does not call them.

`component.move` and `component.rotate` accept optional `unit` (default 1) for
independent schematic unit placement. All package pins still use the same
component ID and physical pin number. `track.route` accepts `layer` (`F.Cu` default
or `B.Cu`) and requires copper on that layer at both endpoints. Plated through-hole
pads connect their own front/back copper; two different pads are never bridged.
`track.route_pair` takes four pad refs (`from_p`, `from_n`, `to_p`, `to_n`) for a
declared differential pair, optional `width`, and `layer` (default `F.Cu`). It
routes both nets with coupled orthogonal L geometry and refuses when the pair gap
cannot be kept.

`track.tune_skew` takes a differential pair `id` or `name`, optional `layer`
(default `F.Cu`), and a declared `length_tolerance` on the pair. It serpentines
the shorter net until skew is within tolerance, in one undo step.

`track.drag` takes a track `id`, which `end` ("start" or "end"), a `position` and an
optional `mode` (`octilinear` by default, or `octilinear_shove`). The other end stays
put and the track is re-laid as 45-degree copper around pads, cutouts and other
nets' tracks; shove mode also pushes other nets' tracks aside within fixed limits.
A refusal gives a plain reason and changes nothing. `track.set_end` stays the
unchecked move.

A run is one track record per straight piece. A corner is therefore two records
sharing a point. A drag on one end carries every other piece that meets it. A
corner stays a corner. The ids of the carried copper come back in `carried`. A
piece is carried when it shares the point on the same net and the same layer.
Pieces joined through a via sit on another layer and stay put, since the via
does not move. A carried piece whose far end is the new position has become
nothing and is dropped. That is what straightening a corner away means.

`library.inspect_symbol` and `library.inspect_footprint` accept `include_source`.
When true, up to 512 KiB of original nodes are returned for editing; larger source
nodes report `source_truncated`. The GUI disables copying truncated definitions.
Original files are never modified by placement or editing.

## Native library authoring

`library.symbol.upsert` / `library.footprint.upsert` accept a full validated
`definition` DTO and optional attribution `notice`. Inspect a source definition
with `include_source: true`, or construct one using the fields documented in
docs/kicad-libraries.md. `library.symbol.remove` / `library.footprint.remove` accept
`name`. `component.place_custom` accepts `name`, `position`, optional reference/value;
`footprint.assign_custom` accepts component `id` and footprint `name`.

`library.pin_pad_assign` (`name`, `pin`, `pad`, optional `only`) chooses the footprint pad a
symbol pin drives on a project-library part, and `library.pin_pad_role` (`name`, `pad`, `role` of
electrical, mechanical, thermal or no_connect) says what a pad is for. Each is one undoable step,
refuses an unknown part, pin, pad or role without changing anything, and returns the pin to pad
findings after the change.

`library.import_online` adds a part fetched from an online library to the project
library in one undoable step. It takes a `symbol` definition, an optional `footprint`
definition, an optional `model` (a file path with optional offset, scale and rotate),
up to four `notices` that record the source and licence in the project library, and
`on_conflict` (`refuse` by default, `replace`, or `keep_both`). Importing identical
content again changes nothing and answers `unchanged`. When a footprint is stored, the
symbol's linked footprint field is set to that footprint's project-library name so
`part.place` by symbol name can assign the footprint. A symbol already in the project
library keeps a link that works: moving it to a footprint of another name counts as a
name clash and follows `on_conflict`. `library.place_online` does the
same import and then places the part: `target` is `schematic` or `layout`, `position`
is the drop point in that view, and a layout drop also adds the part to the schematic
at a free spot, with the footprint on the board at `position`. Pad numbers must match
the symbol pins or the whole command changes nothing. The engine never fetches files;
the caller reads them with the library crate first. It also takes a `part` record, which is kept in the project library, linked to the
placed part and always arrives unverified; a record with the same manufacturer and part number is replaced and keeps its id.

`library.save {path}` atomically writes a `.pcbcraft-lib` collection without
changing history. `library.load {path}` validates and replaces the project-library
collection as one undoable edit. Collections carry `format: "pcbcraft-library"`,
`version: 1`, and `library` containing symbols, footprints and notices. These
operations retain original nodes/notices and reject unknown native fields.
Placed components retain embedded copies when library definitions are edited or
removed; edits do not silently rewrite existing circuits.

```sh
pcbcraft-cli tool library.catalog
pcbcraft-cli tool library.search --args '{"path":"/usr/share/kicad/symbols/Device.kicad_sym","kind":"symbol","query":"resistor","limit":20}'
```

## Fabrication and output jobs

`gerber.export` writes the full fabrication Gerber set (copper, mask, paste, silk,
outline, drill map, split plated and unplated Excellon, readme) into a directory
without editing the project. `output_job.add` records a named recipe
(listing export kinds such as `gerbers`, `netlist`, `bom`, `placement`, `dxf`,
`panel`, `layer_plots`, `conformal_coat` and `raster`). `output_job.run` writes every file in that
recipe into one folder after layout changes. It exports every artifact record that names the job,
then renders the job kinds that no record covers. A kind or record that fails is listed in `failed`
and the others are still written; the command fails only when nothing was written, with JSON that lists every `failed` entry. Drawn silk, mask and machine layers
in `layer_plots` become their own Gerber, DXF, SVG and HP-GL files as positive
ink, not negative soldermask from pads. The `conformal_coat` kind writes one
Gerber keep-out plot from the drawn layer named in `board.set_conformal_coat_keepout`.
The `raster` kind writes six high-DPI
PNGs (top and bottom copper, mask and legend). `panel.export` duplicates
fabrication outputs for every copy when a panel grid is enabled.

## Virtual probes

A probe is a virtual instrument: a point on a net or pin of the design whose DC voltage the
simulator reports. It touches no hardware. The schematic and the layout both place probes through
`probe.add`: a click on a schematic pin or a layout pad names the pin (the pad number is the pin
number of the same part), and a click on a wire, track or via names the net. `probe.add` takes exactly one of `net` or `pin` (a
`component` id and pin number), an optional `reference` net (ground by default) and an optional
`label` of up to 40 bytes, and returns the probe `id`. `probe.remove` takes an `id`. Each is one
undoable step, a design holds at most 64 probes, and a refusal (an unknown net, pin or id, both
or neither point, a repeated point, a probe measured against its own net) changes nothing.
`probe.list` returns the probes with their point in words. `probe.read` runs the same solve as
`sim.dc` and returns each probe's `volts` relative to its reference. When the solve cannot run,
`solved` is false and `reason` is a plain sentence, and a probe on a net the solve does not reach
has `volts` null and a `note`; no number is made up. Both read commands leave the revision alone.
Probes are stored with the design, and a probe whose net or pin is deleted is dropped with it.
The readings are DC only and follow the limits of `sim.dc`: R, V, I, C and L parts with a
`sim.model` field (L is a short at DC in the netlist; C is open at DC and is omitted from it), and a net named GND or 0 for ground. A modelled part has pins 1 and 2, or
names two of its pins in a `sim.pins` field, plus first: `2,1` on a connector makes it a source
with pin 2 positive. `sim.dc` refuses an inductor with both pins on one net, and parallel inductors or ferrites modelled as `L` as a DC loop. The showcase sample uses this for its connector, regulator and load switch;
its rail voltages are the values set on those sources, not a model of the regulator.

A probe can also say what it should read, which turns it into a behaviour test. The expected range
is `min` and `max` in volts, both optional but at least one present, each a finite number from
-1000 to 1000 with `min` not above `max`. `probe.add` takes it as an optional `expect` object, and
`probe.expect` sets it later: give `id` with `min`, `max` or both, or with `target` and
`tolerance_percent` (0 to 100, a share of the target's size; stored as `min` and `max`, so
`target` 5 with `tolerance_percent` 5 becomes 4.75 to 5.25), or give `id` with `clear` true to
remove it. Setting replaces the earlier range, each call is one undoable step, and a refusal (an
unknown id, no bounds, `min` above `max`, a value out of bounds, a target without a tolerance, a
range given both ways, clearing a probe that has none) changes nothing. `probe.list` returns each
probe's `expect`. `probe.read` adds to each probe a `status` and a plain `status_reason`: `pass`
when the reading is inside the range (a reading on a bound passes), `fail` when it is outside, and
`unchecked` when the probe has no range or the solve could not run or did not reach its net, in
which case the reason says why and no number is made up. A probe that fails raises the finding
`probe_out_of_range`, a warning by default, naming the probe, the reading and the range; it is
listed with the other findings in the Findings sheet and in `checks`, a
severity set with `rules.severity` applies to it, `off` hides it, and no finding is raised while
the solve cannot run. An assistant can set expectations from a datasheet or from the intent of a
rail (for example 3.3 V within 5 percent on the supply of a part), place the probes, and read back
`pass` or `fail` through these same commands, with nothing added for it. The check is DC only and
follows `sim.dc`.

## Transient simulation

`sim.tran` is listed with its parameters (`t_end`, `step`, `method`, `probes`) and their bounds,
but it is not built yet (#482): a call inside the bounds returns an error that says so. No
waveform is produced until then.

## The tool list

`pcbcraft-cli mcp` lists 15 tools, about 10 KB, instead of the full list of over 600 tools and
400 KB, which would fill much of a model's memory. The 15 are the usual ones (`design.summary`,
`inspect_design`, `checks`, `screenshot`, `batch`, `dry_run`, `undo`, `redo`, `new_design`, `open`,
`save`, `export`, `help.term`) and two that reach everything else:

- `find_commands {query, limit?}` gives the best matches for a few words, each with its name,
  description and input schema. `limit` is 5 unless given, 25 at most.
- `call_command {name, params}` runs one. It is turned into a plain call of that tool, so its own
  checks apply, and the desktop assistant asks for approval by its real name.

Any tool can still be called by its own name. `--all-tools`, or `PCBCRAFT_MCP_ALL_TOOLS=1`, lists
them all. The same holds for `--connect` and `--http`. The code is `crates/mcp/src/core_tools.rs`.

## Limits

MCP requests are capped at 1 MiB, and a reply read from the desktop at 64 MiB. The live bridge is loopback-only trusted
automation with no remote authentication. Initial checks exposed through `checks`
are not full ERC/DRC. Preview `export` supports PNG and SVG for schematic/PCB
views; it does not write fabrication BMP rasters (those PNGs come from output
jobs).

## Cancellation

The MCP spec lets a client send `notifications/cancelled` with a `requestId` so the
server can stop work for that call. PCBCraft treats every JSON-RPC message without
an `id` as a notification: `handle_rpc` returns no reply, including for
`notifications/cancelled`. The server does not track in-flight request ids and does
not stop a tool that is already running.

On stdio, `serve` reads stdin one line at a time and only handles the next message
after the current `tools/call` finishes. A cancel notification sent while a long
export runs is not read until that call returns, so it cannot interrupt
`output_job.package`, `step.write`, `odb.write`, `pdf.write`, or similar file
writers. The loopback `--connect` bridge handles one request per TCP connection with
the same limitation. Stopping mid-export would need a concurrent reader and
cooperative checks inside the writers; that is out of scope for the current server.
Fast tools do not need cancellation in practice.

## See also

- [architecture.md](architecture.md) for the mutation boundary and crate layers
- [kicad-libraries.md](kicad-libraries.md) for library DTO fields used in authoring
- README **CLI and MCP** for copy-paste sample commands

## Tool hints

Every tool in `tools/list` carries a `title` and an `annotations` block with the four
MCP hints, so a client can decide when to ask the user first.

| Kind | Tools | readOnly | destructive | idempotent |
| --- | --- | --- | --- | --- |
| Read only | `inspect_design`, `list_commands`, `checks`, `board_mesh`, `screenshot`, `library.catalog`, `library.search`, `library.list`, `library.inspect_*`, `library.compare`, `library.drop_in_check`, `library.sources`, `design.recents`, `design.list_open`, `design.activate` | yes | no | yes |
| Writes files outside the project | `*.write`, `*.export`, `export`, `save`, `library.save`, `library.export_*`, `output_job.package` | no | no | yes |
| Replaces the whole design | `new_design`, `sample_design`, `open` | no | yes | no |
| Everything else (`execute`, `batch`, `undo`, `redo`, engine commands, `library.add_folder`, `library.remove_folder`) | edits that can be undone | no | no | no |

`openWorldHint` is false for every tool. The title is the tool name with dots and
underscores turned into spaces. The table lives in `annotations_for` in
`crates/mcp/src/lib.rs`.

## Streamable HTTP

`pcbcraft-cli mcp --http 127.0.0.1:PORT` serves MCP over the Streamable HTTP transport
(revision 2025-11-25) on one endpoint, `http://127.0.0.1:PORT/mcp`. It prints the endpoint
and a per-run random bearer token to stderr; stdout is never used. With
`--token-file PATH` the token goes to that file (mode 0600) and is not printed.

```sh
pcbcraft-cli mcp --http 127.0.0.1:7992 --token-file ~/.pcbcraft-mcp-token
curl -s http://127.0.0.1:7992/mcp -H "Authorization: Bearer $(cat ~/.pcbcraft-mcp-token)" \
  -H "Accept: application/json, text/event-stream" -H "Content-Type: application/json" \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/list"}'
```

The full guide, with sessions, progress streaming, cancellation and the remote opt-in, is in
[mcp-http.md](mcp-http.md). In short:

- It binds a literal loopback address by default; another address needs `--allow-remote`.
- Every request needs `Authorization: Bearer <token>` (401 otherwise). A foreign `Origin` or
  `Host` gets 403; a request with no `Origin` is allowed.
- POST carries requests (200 with JSON, or an event stream with progress when asked), a
  notification gets 202, `DELETE` ends a session, GET gets 405.
- `initialize` issues an `MCP-Session-Id`. `notifications/cancelled` stops a queued call.
- It reuses `handle_rpc`, the same dispatcher as stdio and the `--control` bridge.

## Resources

The server advertises `resources` (no subscribe, no list-changed notice) and answers
`resources/list`, `resources/templates/list` and `resources/read`. Reading never edits the
design; it goes through the active design like the tools do.

| URI | Type | Content |
| --- | --- | --- |
| `pcbcraft://design` | JSON | Same as `inspect_design` |
| `pcbcraft://summary` | JSON | Same as `design.summary` |
| `pcbcraft://commands` | JSON | Same as `list_commands` |
| `pcbcraft://checks` | JSON | Runs `checks` when read; there is no stored last result |
| `pcbcraft://design/preview/{view}` | PNG blob | `schematic` or `pcb`, same renderer as `screenshot` |

An unknown URI is error -32002 "Resource not found" with the URI in `data`. A preview view
other than `schematic` or `pcb` is -32602.

## Prompts

The server advertises `prompts` (no list-changed notice) and answers `prompts/list` and
`prompts/get`. Prompts are templates the user picks; each only names tools from `tools/list`.

| Prompt | Argument | What it asks the model to do |
| --- | --- | --- |
| `review_board` | `focus`: `placement`, `power` or `signal` (optional) | Call `inspect_design` and `checks`, review, report by object id, edit nothing |
| `fix_findings` | none | Call `checks`, fix the findings by object id with `execute` or `batch`, check again |
| `fix_unrouted_nets` | none | Call `checks`, route the unrouted nets with `execute` or `batch`, check again |
| `prepare_fabrication` | `fab`: short text (optional) | Run `checks`, stop on errors, else write outputs with `gerber.export`, `bom.write`, `placement.write` |

An unknown prompt name or a `focus` outside the list is error -32602. Argument text is
inserted as plain text and clipped to 200 characters.

## Browser model routes (research notes, November 2026)

WebMCP is a draft from the W3C Web Machine Learning Community Group, not a standard. It
lets a page register tools that an in-browser agent can call; it ships only behind a
Chrome origin trial, and sources disagree on whether the entry point is
`navigator.modelContext` or `document.modelContext`, so feature-detect both and check the
draft and the Chrome release notes before relying on either name. PCBCraft would expose
its existing tool list through it, using the same names as `tools/list`.

WebGPU is available by default in Chrome and Edge (since version 113), and in recent Safari
and Firefox with gaps (Firefox on Linux and Android). Libraries such as WebLLM run models on
it behind an OpenAI-style chat API, which fits the `ModelProvider` wire format already used
by `CloudProvider`. A local model should run in a Web Worker and report through the same
callback. Sources: the WebMCP draft and the web-features explorer entry for
`modelContext`; MDN's WebGPU compatibility table; the WebLLM project documentation.
