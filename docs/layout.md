# Layout commands

Read-only layout commands share one `scope` object and return plain JSON in a fixed order.

## Scope

`{"layers": ["F.Cu"], "nets": [4], "components": [1], "respect_locked": true}`

- Give at least one of `layers`, `nets`, `components`. An empty scope is refused; there is no implicit whole board. To mean everything, list every copper layer.
- Lists that are given narrow the scope together: a part must match each one. A part matches a layer by the side it is mounted on, a net when one of its pads is on it, a component by its id.
- Each list holds at most 1024 entries. Unknown layers, nets and components are refused.
- `respect_locked` (default true) marks locked parts as not movable. Parts outside the scope are obstacles and are never moved.

## layout.report

Input: `{"scope": {...}}`. Changes nothing, adds no undo step, same input gives the same bytes. Numbers are millimetres rounded to 0.0001.

Output keys:

- `parts`: in-scope parts sorted by reference: `footprint`, `component`, `reference`, `x`, `y`, `rotation`, `side`, `locked`, `movable`, `box` (`min_x`, `min_y`, `max_x`, `max_y` around pads and drawn graphics).
- `gaps`: for each in-scope part, its nearest neighbour on the same side and the box-to-box gap (0 when touching or overlapping).
- `alignment_groups`: rows (`axis` "y") and columns (`axis` "x") of two or more parts whose centres agree within 0.05 mm.
- `nets`: for each net with a pad on an in-scope part: `pads`, `hpwl_mm` (half-perimeter of the pad box), `ratsnest_mm` (spanning tree over pads, ignores copper), `unrouted_mm` (airwires still open after existing copper).
- `totals`: the three wirelength sums over `nets`.
- `off_board`: parts whose box leaves the board outline.
- `overlaps`: pairs on the same side whose boxes overlap, where at least one is in scope.

The wirelength functions live in `crates/engine/src/wirelength.rs` (`hpwl`, `ratsnest_length`, `net_pad_points`) so placers can reuse them.

## layout.rules_for

Input: `{"component": <id>}`. Changes nothing.

Returns the placement rule that applies to a placed part (`decoupling`, `crystal`, `esd` or `edge`), the anchor component id and reference when one exists, and `max_distance_mm` from the project rule settings.

## layout.place_suggest and layout.place_apply

`layout.place_suggest` takes `satellite` (component id to move), optional `anchor`, and optional `rule`. When `rule` is omitted, the rule is inferred from the part kind and its nets. It returns a sorted `candidates` table (`position`, `score`, `distance_mm`) and changes nothing. Scores prefer lower wirelength on the relevant net when that net has two or more pads.

For decoupling, crystal and ESD parts `distance_mm` is measured from the anchor pad to the satellite pad on the same net, and candidates are tried at several distances up to the rule limit. With no anchor given, decoupling and crystal share one integrated-circuit rule: ic-like kinds or a reference starting with U, and never connector, connector_power, test points, diodes, or other non-integrated-circuit kinds. Decoupling picks the first such part that has a power input pin on the capacitor's supply net; ground nets do not count. Crystal picks the first such part on a shared non-ground net that is not a supply net; ground and supply nets do not count. A connector goes to the nearest edge of the board outline with room for it, whatever the outline's shape. A candidate that would add a design rule error is left out, except that the edge rule allows copper on the board edge. When none is left the command says so and changes nothing.

`layout.place_apply` takes `component`, `position`, and optional `revision`. It moves the footprint centre in one undo step. It refuses locked footprints and a stale `revision` when the design changed after the suggestion.

## layout.place_polish (Arrange)

Input (all optional): `{"scope": {...}, "seed": 0, "moves": 500}`. Without a scope it covers every copper layer, that is the whole board. This command changes the design, so it is one undo step. The Arrange button on the Layout tool bar sends it; it shows while a part is picked and waits in More otherwise.

It runs the bounded annealing polish over the unlocked parts. The polish tries small moves, quarter turns and swaps of same-sized parts, keeps the arrangement with the shortest wire, and never trades the hard rules for wire: a part never overlaps another part, enters a keepout or leaves the board edge margin (0.5 mm) because of it.

- Locked parts never move. Parts whose box comes within 1 mm of the board edge and parts turned to an angle that is not a multiple of 90 degrees are treated as fixed too.
- The work is bounded by a move count, never by time: `moves` is 1 to 20000 (default 50 per unlocked part, at least 500), at most 500 unlocked parts, and no clock is read. The random generator is seeded (`seed`, default 0), so the same board and seed give the same result.
- The result lists the parts that moved (`moved`: `footprint`, `reference`, `x`, `y`, `turns`), their `count`, how many parts were `unlocked`, the wire length before and after in millimetres, and a plain `message`.
- It refuses with a plain sentence, and writes nothing and adds no undo step, when no part can move, when nothing would improve, or when the result would add a rule error (the checks are run before and after).
- Tracks joined to a moved part follow its pads, as after any other move. Arrange measures and checks the board before they follow, so it is meant for a board before routing, and a routed board may refuse with the new-error sentence.

## rules.decoupling_set and the decoupling checks

`rules.decoupling_set {"max_distance_mm": 3.0, "suggested_value": "100 nF"}` stores the settings on the project (distance 0.1 to 50 mm). For each power input pin of an integrated circuit the checks report:

- `missing_decoupling`: no capacitor on the pin's net. Ground-named nets are skipped.
- `decoupling_distance`: the nearest capacitor is farther than the limit. The distance is the copper path from the pin's pad to the capacitor's pad, so tracks count their length and vias the board thickness. A capacitor with no copper path to the pin is left to `unrouted`.
- `decoupling_ground_via`: the capacitor's ground pad has no ground via or ground pour within 1 mm.

The default limit is 2 mm. While it is left at the default, a 1 uF capacitor is allowed 5 mm and a bulk capacitor 20 mm. To loosen or tighten one net class, send `{"class": <net class id>, "max_distance_mm": 6.0}`; `null` removes the class limit. Severity follows `rules.severity` (default warning) and `rules.exclude` silences a finding for particular parts.

## rules.decoupling_table

`rules.decoupling_table {}` returns one row per bypass capacitor on each decoupled IC power pin: the part, pin, capacitor reference, copper distance, distance limit, ground return gap and loop length. Rows are sorted longest loop first. Loop length is the supply copper distance plus the ground return gap when both apply; missing ground return leaves loop length empty and sorts above rows with a known loop. A capacitor with no copper path to the pin is listed with no distance. The command changes nothing.

The Findings sheet lists the same rows, and Open selects the capacitor on the board.

## rules.stitch_distance_mm and the return path check

`rules.stitch_distance_mm {"distance_mm": 2.0}` sets how close a ground stitching via must sit to a layer change on a fast net, from 0.1 to 50 mm. The `return_path` check reports a layer change that has no ground via within that distance, and the finding names the distance in its message. A new design uses 2 mm, and that default is not written to the saved file, so a file saved before this setting existed loads with 2 mm. The change is one undo step. A value outside the range, or one that is not a number, is refused and the design stays as it was.

### The return path rule of a net

A net or its net class can record a return path rule with `net.set_properties` or `netclass.properties`, and the `return_path` check reads it. The net's own rule wins over the class rule.

- Unset or `continuous`: every point of a fast track is over ground pour.
- `no_split`: in addition, one filled piece of pour holds the whole of each track. A track that steps from one piece to the next is reported even when the two touch.
- `same_net_plane`: in addition, the pour under all the tracks of the net, on every layer they use, belongs to one ground net. A net with one track over a GND pour and another over an AGND pour is reported.

Each finding names the rule. The check looks at the nets marked fast and the two sides of a differential pair, and samples the track centre line every 0.25 mm.

## rules.testpoint_ground_distance_mm and the test point checks

`rules.testpoint_ground_distance_mm {"distance_mm": 2.0}` sets how close a ground pad or via must sit to a test point signal pad for the `testpoint_ground` check, from 0.1 to 50 mm. A new design uses 2 mm, and that default is not written to the saved file, so a file saved before this setting existed loads with 2 mm. The change is one undo step. A value outside the range, or one that is not a number, is refused and the design stays as it was.

On a test point part, `component.field` sets or clears `Expected reading`: one voltage in volts, with an optional `V` suffix. It names what a person expects at the probe, not a measured value. Invalid text on a test point is refused. When the field is set but the text is not a voltage, `testpoint_expected_reading` reports it. When the text is valid and the DC simulation can solve the net, `testpoint_reading` compares the solved voltage to the expected value with one percent tolerance; when the pin has no net or the net is outside the solve, that finding says the reading was not checked.

When the project sets `probe_min_pad_mm` or `probe_min_spacing_mm`, `testpoint_coverage` lists each board net that has no probe site large enough and spaced for those minimums. With neither parameter set, the coverage check stays quiet. Severity follows `rules.severity` (default warning) and `rules.exclude` silences a finding for particular parts or nets.

## impedance.apply_width

`impedance.apply_width {"net": 3}` sets every track of a net to the width that meets the net's impedance target, solved from the stackup of the layer each track is on. A higher target needs a narrower track and a lower target a wider one, and the hint on the `impedance_target` finding says which. The whole change is one undo step. The answer lists the tracks it changed and the tracks it skipped because no width reaches the target on their layer. A net in a differential pair is refused because a pair needs a gap change. A net without a target, or with no solvable track, is refused too, and the design stays as it was. The widths come from closed form estimates, so check a controlled impedance order with the board maker.

## rules.crosstalk_limits and the crosstalk checks

`rules.crosstalk_limits {"gap_widths": 3.0, "edge_fraction": 0.1667}` sets two limits of the crosstalk estimate; give one or both. They apply to nets in a class with a rise time.

- `gap_widths`, 1 to 10, default 3: the `parallel_crosstalk` check looks at parallel tracks whose edge to edge gap is under this many trace widths.
- `edge_fraction`, 0.05 to 1, default one sixth: a side by side run is reported by `parallel_crosstalk`, and a routed net by `net_electrically_long`, when it is longer than this share of the rise-time edge length.

The defaults are not written to the saved file, so older files load with them. The change is one undo step. A value outside the range is refused and the design stays as it was. These are rules of thumb and not a field solver.

## Pad labels and pin information

- A label is drawn inside its own pad, turned along the long side. It is left out when it would be unreadable or would cover another label. A drilled pad carries it over the hole.
- With the pad label preference on Number, a pad with room adds the pin name and the net. Net shows the net alone.
- Resting the pointer on a pad or a schematic pin shows the part, pin number, name and net.
- A click on a pad or pin selects its part. Properties lists every pin with name, function and net; the function is the one chosen in the firmware design, or else the electrical type.
- The picked pin is ringed on the board and on the schematic. Choosing a row in the list picks that pin.

## Pads that share a number

A footprint may repeat a pad number: the ground pad of a radio module cut into nine pieces, or the shield pads of a connector. Those pads are one pin.

- They all take the net of that pin, and each keeps its own copper, mask and paste in the fabrication files.
- Copper has to reach each one. A pad that no track, via or pour reaches shows as not connected.
- A route starts and ends on the pad pointed at. In `track.route` and `track.route_pair`, `near` picks the pad; without it the one nearest the other end is used.
- `pad.edit` and `pad.remove` act on every pad of the number. Moving one of them is done in the footprint.

## Keepouts that come with a footprint

A footprint may carry its own keepout area, such as the space around the antenna of a radio module. The area is placed with the part. It moves, turns and flips with it, and it goes when the part is removed. The board shows it as a dashed outline.

- The design rules check reports a track, a via or a pad of another part inside it, under the `keepout` rule. The part's own pads may lie inside.
- A pour is cut out of the area. A ground plane drawn across it is not a finding.
- The autorouter export writes the area for the copper layers it covers. An area that only stops pours or pads is left out, because the file has no word for it.
- The board file and the footprint file keep the area.
- Not acted on yet: the rule that keeps other parts out is stored and exported, but only their pads are checked. Automatic routing and part placement in the program do not steer around the area, so run the check after them.
- An area with curved sides, and copper drawn in a footprint as a zone, are still refused when the part is placed.

## pad.add, pad.edit and pad.remove

These commands add, change and remove single copper pads from the canvases. The Layout Pad tool, Add pad in the right-click menu of a placed part and Pad under Add on the Schematic tab send them.

- `pad.add` with `position` makes a free pad: a one-pad part (kind `test_point`, reference `TP1`, `TP2` and so on) at that board position. With `schematic_position` the part also sits on that sheet, and a board position is optional; the board pad shows on the same net. With `footprint` it adds a pad to that placed part instead, at `offset` (local) or `position` (board), and the part gains a pin with the same number.
- Options: `number`, `shape` (circle, rect, oval, roundrect, chamfered), `width`, `height`, `rotation` (degrees), `corner_ratio` (corner radius or cut as a fraction of the shorter side), `drill`, `drill_height` (slot length; 0 is round), `side` (top, bottom or through) and `net`. A surface pad has no drill; a through-hole pad needs one smaller than the copper.
- `pad.edit` changes every pad of that number on a placed part; the pin follows the number and the net. `release_net` takes them off their net. When several pads share the number, `offset` is refused; move them in the footprint.
- `pad.remove` removes every pad of that number and its pin. The only pad of a free pad part removes the part. Any other part keeps at least one pad.

### Pad kinds

`kind` picks what the pad is for. In Layout, the Pad tool and the Pads section of Properties have a Kind list.

- `plain` is the ordinary pad: open mask, paste printed.
- `exposed` is bare copper for contacts such as test pads, card edge fingers and spring contacts. The mask is open and no paste is printed. It is a surface pad (top or bottom), not a through-hole pad.
- `notched` is a rectangle with one corner or edge cut out. Give `notch_place` (`corner_nw`, `corner_ne`, `corner_se`, `corner_sw`, `edge_n`, `edge_e`, `edge_s` or `edge_w`), `notch_width` and `notch_depth`; a missing value is a quarter of the pad. An edge notch is centred and stays under half the pad deep; a corner notch must leave 0.05 mm of the pad in width or height. `paste` (`full` or `none`) belongs to a notched pad. The shape is stored as the pad's polygon, so saving, loading, undo and the Gerber copper, mask and paste outputs follow it.

The kind is read back from the stored layers and polygon, `pad.table` lists it, and resizing a notched pad scales its notch with it. The checks hold a notched pad to the board edge by its real outline. Two further checks cover the new kinds: `mask_web` (warning) when the mask between an exposed or notched pad and its neighbour is thinner than 0.1 mm, and `notch_feature` (error) when a notch or the copper arm beside it is thinner than the board's minimum track width (0.1 mm without fabrication rules).

Half pads (clipped by the board edge) and castellated hole rows are not part of this slice. The `footprint.set_castellated` flag stays as it was.

Clearance checks, net connectivity, Gerber, drill, undo and saving treat a free pad like any other pad.

### Bare pads

A bare pad, test point, mounting pad or fiducial is copper or a hole with nothing to buy or mount. It is the test point kind, or a footprint whose name starts with `Fiducial`, `MountingHole`, `MountingPad`, `TestPoint_Pad`, `TestPoint_THTPad` or `TestPoint_Plated`. The 3D view shows its copper, mask opening and hole with no body. It is left out of the bill of materials, placement files, board model bodies, the Parts list and the Parts table, and its Properties has no sourcing or assembly fields. A layer lists it under Pads. A maker, a maker's part number, a declared body or a 3D model makes it a part again.

## Moving parts with routed copper

Tracks and vias joined to a pad follow it when its part is moved, dragged, nudged, rotated, mirrored, flipped, aligned, snapped, docked or moved in a group, in the same undo step. While you drag, every picked part and its tracks are drawn where they will land; Escape puts them back.

Mounting holes, cut-outs, assembly marks, net ties, datums, text, drawn shapes and dimensions are dragged the same way as parts, and each drag is one undo step. Schematic net labels, ports and junctions use the same nudge and drag path. Moving a whole schematic wire or a board track body is still done by its ends or by moving the part the copper follows. A copper pour or a keepout covers an area, so click it first and then drag; a drag on one that is not picked draws a selection box. A part that is a single pad moves once it is selected. A locked item stays and the status line says why. Shapes on user drawn layers that have no object id cannot be picked.

Where items cover each other, click the same spot again to step to the next one down, or hold Alt and click. The right-click menu lists everything under that spot in "Select what is here". Shift+F10 opens the menu without a mouse, at the pointer when it is on the canvas, or else at the centre of the selected item; only items under that point appear in the list. The arrow keys and Enter pick from it. Covered tracks are also listed under their net in the Layers tree.

- Only the run that reaches a moved pad is laid again, with 45 degree bends and around other nets. Copper between parts that moved the same way keeps its shape.
- A via inside a pad moves with the pad. A surface pad that changes side gets a via beside the pad, never in it, so it can be a rivet, with a short track on each side. When there is no clear spot for the via, the connection is left unrouted.
- Locked and curved tracks do not change; new copper leads from them to the pad.
- Zone outlines stay put; poured copper is worked out from the current board when it is shown or checked, so it follows moved pads and tracks without moving the outline. Teardrops at a moved pad are removed.
- When no path exists without crossing another net, the track stays where it was. The command result lists it in `unfollowed`, and the ratsnest and Findings show the open net.

## Hiding and picking a layer

The eye on a layer row hides everything that belongs to that layer: its tracks, zones, pads, part outlines and courtyards, reference and value labels, text, drawn board shapes, the vias that only reach hidden layers, and the ratsnest lines whose ends are all on hidden layers. A part mounted on a hidden side goes as one thing. Click the name of a layer row to pick it: its elements stay at full strength, everything else dims, and the hint says what the layer holds ("Top copper: 6 tracks, 3 pads, 6 silkscreen items, 2 vias shown"). Click the name again to clear it. Only the arrow opens or closes a layer row. The focus button still dims everything else without picking the row.

On the board canvas, reference and value labels scale their gap with zoom and try to stay clear of pads and neighbours. Labels on the viewed near mount side are placed before labels on the far side; within each side every reference is placed before any value. A neighbour whose courtyard fully encloses a part still lets that part keep its reference and value at the usual anchors; a neighbour that only partly overlaps can still block nudges. References can move to a slot below or beside the courtyard when the natural anchor and fixed nudges stay blocked. When every candidate is blocked, a label is left out; selecting the part paints its reference at the natural spot again. A ghosted far-side reference cannot hide a near-side value that already claimed its slot.

## Via tool

Arm Via and click anywhere inside the board outline to drop a via. The via takes the net of the track, pad or via under the cursor; on bare board it takes the net picked in the tool options, and with Auto it has no net. A via with no net is reported by the checks ("Via with no net") until you give it one in Properties. The options hold the Net, the via type (through, blind or buried, with the layers it joins on boards that allow them), the size and drill (they start from the net class or the fabrication rules), and Snap. A ghost via follows the cursor in the colours of the layers it joins and turns red, with the reason beside it, where the via would sit outside the board, too close to the edge, with too thin a copper ring, or too close to other copper. The status bar says what was placed or why not. The options sit in the right-hand panel for now.

## Route on any copper layer

The Layers tree is the one place to pick the layer. Click the row of a copper layer (Top, each inner layer by the name the stackup gives it, or Bottom) and it gets the Active tag; new tracks, routes and pours go there. The `]` and `[` keys step to the next and previous copper layer and wrap at the ends. Adding or removing an inner pair keeps you on the bottom if you were on the bottom.

Commands that name a layer take `F.Cu`, `B.Cu` (always the last copper layer), `In1.Cu` and so on, or a stackup row name. The checks and the unrouted-connection list read every copper layer, and a plated through-hole pad joins a track on any of them.

Copper is drawn a run at a time rather than a record at a time. A routed run is one track record per straight piece. A bend is therefore two records sharing a point. Drawn separately each piece has flat ends. Two flat ends meeting at an angle leave a notch on the outside of the corner. The whole run goes to the drawing as one path instead. The bend is then mitered. The copper looks like the continuous thing it is. Only ends that match exactly are joined. A point where three or more ends meet is a junction rather than a bend. The run stops there.

A route can start or finish on a via as well as on a pad, by click or by drag. A board needs this once its surface-mount pads have escape vias beside them. Such a pad holds copper on one side only. The run has to leave from the via instead. A via carries its own net. Where both ends of a route are vias, that net travels to the route command with them. Whichever of the two the pointer is nearer wins. A pad does not win on being a pad. An escape via sits a fraction of a millimetre from the pad it serves. A pad-first rule would swallow every via worth aiming at. Differential pairs are named by their two pads. Pair routing therefore stays pad to pad.

A route is refused outright when it starts or finishes on a pad that has no copper on the layer being routed. A surface-mount pad holds copper on one face. Routing from one onto an inner layer or the back is therefore refused, with the pad and the layer named. The refusal is drawn on the canvas beside the pointer, in red. A refused route leaves no copper behind. The gesture otherwise looks like it simply vanished. The reason stays until a command succeeds. To take such a pad to another layer, run a short stub on the pad's own layer, place a via, and carry on from the via.

A track whose end lies on a pad of its own net, where the pad has no copper on the track's layer, is reported as an error by the check named Track on a layer its pad does not reach. The finding names the net, the track layer, the pad and the layers the pad does have. A surface-mount pad has copper on one layer only, so a bottom track that ends on a front pad is the usual case. A plated through-hole pad has copper on every layer and a via joins layers, so ends on either of those are never reported. The route command reports such a connection as failed and keeps no copper for it.

## Inner layer roles

When a board has inner copper layers, the designer can mark each one as a ground plane or a power plane, or leave it as signal routing. This is set in the Layers panel by selecting a copper layer and choosing its role. A pour drawn on a layer marked as a plane is understood as a plane pour in the checks and in the stackup report, so the user can tell at a glance that a layer carries power or ground. Only inner copper layers can carry a role; the top and bottom layers are always signal. The role travels with the layer when the stackup is reordered.

## Renaming a part

Properties edits a part's reference in place, on the schematic and the layout. Enter or leaving the field applies it as one undo step. A name another part has is refused. Nets, labels, the bill of materials, placement files and simulation refer to the part itself, so they show the new name.
