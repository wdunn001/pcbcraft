# Topological routing

Status: design. Nothing on this page is built yet.

PCBCraft will have a second routing method beside the current one. A topological router first decides how wires pass each other and the obstacles (the topology) and only then works out where the copper goes (the geometry). Traces may run at any angle, corners are circular arcs, and no layer has a preferred direction. The aim is shorter tracks, fewer vias and more boards that route completely.

## What exists today

| Piece | Where | Behaviour |
| --- | --- | --- |
| `route.track` modes | `crates/engine/src/route/mod.rs` | `orthogonal`, `octilinear` (walk around octagons), `octilinear_shove` |
| `route.auto` | `crates/engine/src/route_auto.rs` | One connection at a time in a fixed order, on one copper layer, then a bounded rip up pass that shortens. It places no vias |
| `route.improve` | `crates/engine/src/route_auto.rs` | Relays selected runs between the same ends |
| Obstacles and clearance | `crates/rules/src/lib.rs` (`obstacles`), `Project::required_clearance_at` | The same copper list the design checks use |
| Arc tracks | `Track::arc`, `pcbcraft_geom::Arc` | Stored, checked and exported. The walkaround never creates them and treats them as fixed |
| External router exchange | issues #1146, #1147, #1148 | File export and import. Separate from this work |

## Architecture

### One interface for routing methods

`route.auto` gains an optional `method` parameter: `walkaround` (default, today's behaviour, unchanged) or `topological`. Both sit behind one engine trait.

```rust
/// Plans copper for open connections. It reads the project and never changes it.
pub(crate) trait RouteMethod {
    fn id(&self) -> &'static str;
    fn plan(&self, job: &RouteJob<'_>) -> Result<RoutePlan, Error>;
}
```

| Type | Holds |
| --- | --- |
| `RouteJob` | Read only project, next free id, the errors the board already had, connections in the fixed order, layer, parameters (seed, iteration limits, whether existing copper is kept) |
| `RoutePlan` | The whole track and via lists after routing, the next free id, failed connections with a plain reason, counters |

The command does scope, connection order and the report. A shared driver takes only tracks and vias from the plan, so a method cannot change anything else, and refuses a plan that adds a design rule error. The session gives the single undo step. Keeping protected copper is part of each method's contract and is tested per method.

### Layering

| Part | Crate | Content |
| --- | --- | --- |
| Triangulation and tangent geometry | `geom` | Constrained Delaunay triangulation, funnel shortest path, tangents and arcs around discs. No project types |
| Sketch, search, geometry conversion | `engine`, `route/topological/` | The router |
| Exact arc clearance | `rules` | Distance from arcs to copper |

The triangulation uses the `spade` crate (MIT OR Apache-2.0, exact predicates, builds for the browser, already in the lock file through another dependency) behind a `geom` type, so the choice stays local.

## Data structures

| Structure | Content |
| --- | --- |
| Feature | A point with a keep out radius: pad centre or outline corner, via, board outline corner, cutout corner, keepout corner |
| Layer mesh | Constrained Delaunay triangulation of the features of one copper layer. Outline, cutouts, keepouts and foreign pad outlines are constraint edges |
| Cut | A mesh edge between two features. Capacity is its length minus what both ends need. It keeps the ordered list of wires that cross it |
| Wire | Net, width, two terminals and the sequence of (cut, position in the cut order) it passes |
| Sketch | The layer meshes, the wires and the via sites. This is the topology; it holds no coordinates for copper |

A wire's flow through a cut is its width plus the gap to its neighbour. A cut is safe when the flow is not more than the capacity. Wires in one layer never cross, because a new wire is inserted between the existing entries of each cut it passes.

## Algorithm

1. **Mesh** each layer from the features.
2. **Search** one connection with A* over the triangles. A state is a triangle plus the gap in the crossing order where the wire enters. Cost is length, plus a via cost, plus a congestion cost that grows on cuts that were over capacity before. Layers are joined at via sites.
3. **Negotiate.** Connections that share a full cut are ripped up and searched again with a higher history cost for that cut, in the manner of McMurchie and Ebeling. All limits are iteration counts, so the same input and seed give the same copper.
4. **Tighten.** Each wire becomes the shortest path with the same topology (the funnel algorithm over the triangles it passes). This is the rubber band form.
5. **Move vias and branch points** toward lower total tension while every cut stays safe (Dayan and Dai 1991).
6. **Convert** to geometry. Around each wrapped feature, wires are ordered from the feature outward. Each gets a radius equal to the feature radius, plus clearance, plus half its width, plus the widths and gaps of the wires inside it. The path is tangent segments and arcs around those discs. A feature that pushes into a neighbouring wire which does not wrap it adds a new wrap (the spoke step of Dai, Kong and Sato 1991).
7. **Gate.** The shared driver runs the design checks. A connection that still breaks a rule is removed and reported.

The mesh edges are only some of the cuts that decide routability (Maley 1990; Yu and Dai 1997). The capacity test is therefore a fast filter during search. The design checks on the final copper are the authority, and step 6 reports overflow on the other cuts.

Multi terminal nets start as the two terminal connections of the ratsnest. Branch points come with step 5.

## Design rules on arcs and any angle copper

| Rule | How the router obeys it |
| --- | --- |
| Clearance, net classes, net pair rules, rule areas | Radius and cut capacity come from `required_clearance_at` for the two nets at that place |
| Track width, minimum width | Net class width. No neck down in the first version |
| Minimum track radius | The wrap radius is raised to the minimum; a connection that cannot fit is reported |
| Keepouts, footprint keepouts, cutouts, board edge | Constraint edges and feature radii from the edge clearance (also closes the gap in #2505 for this method) |
| Acute angles | Taut paths with tangent arcs have none except at pad exits, which get the existing acute angle check |
| Locked and hand routed tracks | Treated as fixed wires: constraint edges in the mesh |

The checks today test an arc as 16 chords, each widened by the sagitta. For a large radius and a wide sweep that adds tens of micrometres of copper that is not there (48 µm at 10 mm radius and 180 degrees), which would reject legal tight routes. Phase 3 replaces this with exact distance from arcs to segments, arcs, discs and polygons.

## Manufacturing output

No new object types. The router writes `Track` with and without `arc`, and `Via`.

| Output | Requirement |
| --- | --- |
| Gerber package | Writes circular interpolation, or chords within `max_deviation` when arcs are turned off |
| Single layer Gerber writer (`gerber_copper`) | Draws an arc track as its chord today. Must be fixed before the router ships |
| IPC-2581 | Already writes arcs |
| Milling, laser, raster, print | Flatten within a stated tolerance; a fixture with any angle segments and arcs is checked for each |
| Router exchange export (#1146) | Flattens arcs within tolerance if the format cannot hold them |

A board whose tracks have any angle needs no grid anywhere: no writer may round to 45 degrees.

## Length tuning and differential pairs

Length tuning happens on the sketch. The spare capacity of the cuts beside a wire is exactly the room a meander may use. Meanders come from `pcbcraft_geom::meander` with round corners. The tuner today refuses curved tracks; it has to accept the arcs the router makes.

A differential pair is searched as one wide wire of twice the width plus the gap, then split into two offsets of that centre line. Pad entry and the length correction for the inner and outer side of each bend are done after the split. Lengths are measured with `Track::length`, which already measures arcs.

## Phases and acceptance

Fixed benchmark boards are generated in code with fixed seeds, so no third party design is committed.

| Board | Content |
| --- | --- |
| `crossing-bus` | 16 connections that must change order, two layers |
| `fan` | 32 connections from a dense row to a wide arc of pads, one layer |
| `area-array` | 8 by 8 pad array escaping to the board edge, two layers |
| `random` | 60 two pad nets with fixed seed, two layers |
| `obstacles` | 20 connections around round cutouts, one layer |
| `showcase` | `examples/showcase.pcbcraft` with its tracks, vias and copper zones removed |

Metrics per board and method: completed connections out of total, via count, total track length, new design rule errors, search iterations. CI prints the table and fails when a committed bound is broken. Wall clock time is reported and never gated.

| Phase | Delivers | Acceptance (in CI) |
| --- | --- | --- |
| 1 | `RouteMethod` interface, `method` parameter, benchmark boards, baseline | `walkaround` output is identical before and after; baseline numbers are committed and tested |
| 2 | Triangulation, sketch and rubber band paths | Property tests: no wire crosses a constraint or another wire; tightening keeps topology and never lengthens |
| 3 | Arc geometry and exact arc clearance, single layer Gerber arc fix | Conversion of hand built sketches has zero new errors; exact distance agrees with dense sampling within 1 µm |
| 4 | Single layer topological routing | On `fan` and `obstacles`: completion at least the baseline, and for connections both methods complete, total length at most 0.97 of the baseline; zero new errors on every board |
| 5 | Two layers and more, via placement and reduction | On all boards: completion at least 95 percent and at least the baseline; at most 1 via per completed connection on average |
| 6 | Method choice in the app and over MCP, documentation | A story routes a board with the real control; one undo restores it; the browser build passes |
| 7 | Length tuning and differential pairs on arcs | A matched group meets its tolerance; pair skew at most 0.1 mm and pair gap within 10 percent along the coupled length |

The bounds in phases 4 and 5 are targets set before measurement. A phase that cannot meet one reports the measured number and the bound is changed in a reviewed pull request, never silently.

## Risks

| Risk | Answer |
| --- | --- |
| Finding a routable topology is NP hard | Bounded iterations; report what failed and why, never loop |
| Mesh cuts miss some overflow | Final design check removes and reports; add implicit cut checks if the benchmarks show failures |
| Arc math differs between targets in the last bits | Snap output coordinates to a fixed step (1 nm) and test native against browser on one board |
| Speed in the browser | Iteration limits, incremental mesh updates, no threads in the portable path |
| Long parallel runs at any angle raise crosstalk | The parallel crosstalk check must be verified on any angle and arc tracks in phase 3 |
| Zones and planes | Pours are filled after routing as today; plane nets get a via drop in phase 5 |
| Hand editing of arc tracks | Drag and shove treat arcs as fixed today. Editing topological results is a follow up after phase 6 |

## Licences and sources

The code is written from the published work below. No code is taken from any router. Open source topological routers exist under both copyleft and permissive licences; the permissive one found was still being rewritten when this page was written, so this design does not depend on it. Copyleft code is not read into this MIT OR Apache-2.0 project.

- F. M. Maley, Single-layer wire routing and compaction, MIT Press, 1990.
- C. E. Leiserson and F. M. Maley, Algorithms for routing and testing routability of planar VLSI layouts, STOC 1985.
- W. W.-M. Dai, T. Dayan and D. Staepelaere, Topological routing in SURF: generating a rubber-band sketch, DAC 1991.
- W. W.-M. Dai, R. Kong and M. Sato, Routability of a rubber-band sketch, DAC 1991.
- T. Dayan and W. W.-M. Dai, Force-driven constrained wiring optimization, UCSC-CRL-91-40, 1991.
- D. Staepelaere, Geometric transformations for a rubber-band sketch, UCSC-CRL-92-39, 1992.
- T. Dayan and W. W.-M. Dai, Layer assignment for rubber band routing, UCSC-CRL-93-04, 1993.
- T. Dayan, Rubber-band based topological router, PhD thesis, UC Santa Cruz, 1997.
- M.-F. Yu and W. W.-M. Dai, Fast and incremental routability check of a topological routing using a cut-based encoding, UCSC-CRL-97-07, 1997.
- D. T. Lee and F. P. Preparata, Euclidean shortest paths in the presence of rectilinear barriers, Networks, 1984.
- L. McMurchie and C. Ebeling, PathFinder: a negotiation-based performance-driven router for FPGAs, FPGA 1995.
- W. Fang et al., Obstacle-aware length-matching routing for any-direction traces in printed circuit board, arXiv 2407.19195, 2024.
