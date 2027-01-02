# Attribution

| Component | Source | Revision / license | Use |
|---|---|---|---|
| ipc2581 | https://github.com/diodeinc/pcb | 0.3.3; MIT OR Apache-2.0 | Native dependency: IPC-2581C XSD validation before fabrication packages; schema file IPC-2581C.xsd ships in the crate |
| dune-core | https://github.com/milkway/dune | 0.12.1 (a6f61e6e72266622fd8a2e11ee6af81dcd32c893); BSD-3-Clause AND ECL-2.0 (ECL-2.0 for `src/bsim4/`) | Simulation engine, copied into `vendor/dune-core` with `pause-resume.patch` applied; its LICENSE and NOTICE are kept beside it |
| BSIM3v3.3.0 and BSIM4 4.8.3 MOSFET models | UC Berkeley BSIM Research Group, translated in dune-core (`src/bsim3/`, `src/bsim4/`) | BSIM3 terms of use (acknowledgment in the product documentation, no charge for the University code) and ECL-2.0; both reproduced in `vendor/dune-core/NOTICE` | PCBCraft acknowledges the UC Berkeley BSIM Research Group, which developed the software |
| dune-netlist, dune-raw | https://github.com/milkway/dune | 0.12.1; BSD-3-Clause | Cargo dependencies of the engine |
| craft-ui | https://github.com/storytold/craft-libs | 1aa81a773aa9198a0e4c0daeda954d622475af38; MIT OR Apache-2.0 | Shared egui tab and widget components, Cargo dependency |
| craft-ui | https://github.com/wdunn001/craft-libs | 1a3cbfd724bf28ccbe51a1f45f19022f131f15bb; MIT OR Apache-2.0 | Shared egui tab and widget components, Cargo dependency |
| craft-cloud-client | https://github.com/wdunn001/collab-craft | d8cd69cbf9e4ee1950ba1b2dc5d0002eee639e32; MIT OR Apache-2.0 | Desktop CollabCraft HTTP client, Cargo dependency |
| collabcraft-share | https://github.com/wdunn001/collab-craft | d8cd69cbf9e4ee1950ba1b2dc5d0002eee639e32; MIT OR Apache-2.0 | CollabCraft share backend for the desktop shell, Cargo dependency |
| SolidCraft architecture | https://github.com/bherbruck/solidcraft | README / AGENTS consulted; MIT OR Apache-2.0 | Architectural reference; no implementation copied |
| SolidCraft recovery design | https://github.com/bherbruck/solidcraft | crates/engine/src/recovery.rs and the recovery screen in crates/ui-egui/src/lib.rs read; MIT OR Apache-2.0 | Design of the per-design autosave entry, lock and offer prompt, adapted to PCBCraft's session, project and atomic write; no source copied |
| SolidCraft agent chat backend | https://github.com/bherbruck/solidcraft | 32558d0a; MIT OR Apache-2.0 | Adapted into `crates/assistant/src/backend.rs` |
| SolidCraft agent chat transcript | https://github.com/bherbruck/solidcraft | 32558d0a; MIT OR Apache-2.0 | Adapted into `crates/assistant/src/transcript.rs` and `turn.rs` |
| SolidCraft agent chat test script backend | https://github.com/bherbruck/solidcraft | 32558d0a; MIT OR Apache-2.0 | Adapted into `crates/assistant/src/script.rs` |
| SolidCraft window control for agents | https://github.com/bherbruck/solidcraft | ca999a7d; MIT OR Apache-2.0 | Adapted from `crates/control/src/auth.rs`, `apps/solidcraft/src/control_server.rs` and `crates/ui-egui/src/control_switch.rs` into `crates/mcp/src/live.rs` and `crates/ui-egui/src/agent_access.rs` |
| SolidCraft assistant setup | https://github.com/bherbruck/solidcraft | ca999a7d; MIT OR Apache-2.0 | `crates/engine/src/agent_setup.rs` adapted into `crates/mcp/src/agent_setup.rs`; the command line launcher in `packaging/linux/AppRun` adapted into ours |
| SolidCraft assistant window and start-up registration | https://github.com/bherbruck/solidcraft | ca999a7d; MIT OR Apache-2.0 | `crates/ui-egui/src/ai_connect.rs` and the Connect AI assistants window in `crates/ui-egui/src/help.rs` adapted into `crates/ui-egui/src/ai_apps.rs` |
| SolidCraft short MCP tool list | https://github.com/bherbruck/solidcraft | ca999a7d; MIT OR Apache-2.0 | `crates/mcp/src/find.rs` and `CORE_TOOLS` in `crates/mcp/src/tools.rs` adapted into `crates/mcp/src/core_tools.rs` |
| SolidCraft window picture for agents | https://github.com/bherbruck/solidcraft | ca999a7d; MIT OR Apache-2.0 | Settling and deadline behaviour of `crates/control-egui/src/screenshot.rs` adapted into `crates/ui-egui/src/agent_access.rs` |
| SolidCraft agent chat API backend | https://github.com/bherbruck/solidcraft | 32558d0a; MIT OR Apache-2.0 | Adapted into `crates/assistant/src/api.rs` |
| SolidCraft agent chat gate | https://github.com/bherbruck/solidcraft | 32558d0a; MIT OR Apache-2.0 | Adapted into `crates/assistant/src/gate.rs` |
| SolidCraft agent chat ACP | https://github.com/bherbruck/solidcraft | 32558d0a; MIT OR Apache-2.0 | Adapted into `crates/assistant/src/acp/` |
| SolidCraft agent chat connections and presets | https://github.com/bherbruck/solidcraft | 32558d0a; MIT OR Apache-2.0 | Adapted into `crates/assistant/src/connections.rs` |
| SolidCraft agent chat settings page | https://github.com/bherbruck/solidcraft | 32558d0a; MIT OR Apache-2.0 | Adapted in shape into `crates/ui-egui/src/assistant/settings.rs` |
| SolidCraft agent chat attachments | https://github.com/bherbruck/solidcraft | 32558d0a; MIT OR Apache-2.0 | Adapted into `crates/assistant/src/attach.rs` |
| SolidCraft agent chat Markdown reader and view | https://github.com/bherbruck/solidcraft | 32558d0a; MIT OR Apache-2.0 | Adapted into `crates/assistant/src/markdown.rs` and `crates/ui-egui/src/assistant/markdown_view.rs` |
| SolidCraft Linux packaging | https://github.com/bherbruck/solidcraft | packaging/linux and packaging/env.sh at 2026-03; MIT OR Apache-2.0 | Adapted AppImage, deb, and rpm scripts, nfpm config, AppRun, and postinst for PCBCraft |
| SolidCraft Windows packaging | https://github.com/bherbruck/solidcraft | packaging/windows and assets/platforms/windows at 2026-03; MIT OR Apache-2.0 | Adapted WiX sources, icon scripts, and package.ps1 for PCBCraft MSI and portable zip |
| IBM Plex Sans (SemiBold) | https://github.com/IBM/plex | Copyright IBM Corp., Reserved Font Name "Plex"; SIL Open Font License 1.1, text in `assets/brand/fonts/OFL.txt` | Outlined to paths in the wordmark masters under `assets/brand/`; the font file is kept there only so `assets/brand/build.sh` can regenerate them |
| KiCad board format | https://dev-docs.kicad.org/en/file-formats/sexpr-pcb/ | Public format documentation | Original limited board writer |
| KiCad library formats | https://dev-docs.kicad.org/en/file-formats/ | Public format documentation | Original Rust symbol/footprint readers |
| KiCad library fixtures | https://gitlab.com/kicad/libraries/kicad-symbols and https://gitlab.com/kicad/libraries/kicad-footprints | Ubuntu packages 10.0.6~ubuntu24.04.1; CC-BY-SA 4.0 + KiCad design-output exception | Extracted R/LED/LM2904/LM358 symbols and unmodified R_0805 footprint; community contributors; exact provenance/checksums and modifications in docs/kicad-libraries.md; original license in crates/library/tests/fixtures/LICENSE-kicad-libraries.md |
| Molded tantalum reference footprints | https://gitlab.com/kicad/libraries/kicad-footprints | Commit a337146e; CC-BY-SA 4.0 + KiCad design-output exception | Unmodified CP_EIA-3216-18_Kemet-A through CP_EIA-7343-31_Kemet-D under crates/library/tests/fixtures/tantalum_molded_reference_case_*.kicad_mod; checksums in docs/kicad-libraries.md |
| IBM Plex Sans | https://github.com/IBM/plex | Variable font 2.x, cut to static weights 400, 500 and 600; SIL OFL 1.1 (crates/ui-egui/assets/fonts/OFL-IBMPlex.txt) | Interface font, embedded in `crates/ui-egui/src/fonts.rs` |
| JetBrains Mono | https://github.com/JetBrains/JetBrainsMono | Regular; SIL OFL 1.1 (crates/ui-egui/assets/fonts/OFL-JetBrainsMono.txt) | Numbers, references and net names font, embedded in `crates/ui-egui/src/fonts.rs` |
| Open library recorded answers | https://gitlab.com/kicad/libraries/kicad-symbols, https://gitlab.com/kicad/libraries/kicad-footprints and https://gitlab.com/kicad/libraries/kicad-packages3D | Repository revisions 45efbd93, a337146e and 89757151; CC-BY-SA 4.0 + KiCad design-output exception | Unmodified R and C symbols, R_0603 footprint and STEP model, folder listings reduced to a few entries, revision answers reduced to id and date; used only as test fixtures in crates/library/tests/fixtures/open_library; recording script and licence beside them (LICENSE-kicad-libraries.md) |
| Starter bundled 3D models | Same open library models collection as the R_0603 fixture above, revision 89757151; CC-BY-SA 4.0 + design-output exception | Unmodified R_0603_1608Metric.step under crates/library/assets/starter_models/ with LICENSE.md; materialized into the user cache when a footprint attaches a starter model |
| Binary library fixtures and format notes | https://github.com/issus/AltiumSharp | TestData/Generated/Individual; MIT, Copyright (c) 2019-2026 Original Circuit Limited | Unmodified `.SchLib` and `.PcbLib` test files in crates/library/tests/fixtures/binary_library with their licence beside them. The project's source was read to learn the file format; the reader in crates/library is original Rust and no code was copied |
| Common symbols pack | https://gitlab.com/kicad/libraries/kicad-symbols | Tag 10.0.9, commit 63659d9742145fe38f5a04081971d3ca3944c313; CC-BY-SA 4.0 with KiCad design-output exception | Unmodified symbol files under library/common/symbols/ with LICENSE.md and manifest.toml; embedded by crates/library/src/common.rs; not under the project MIT OR Apache-2.0 licence |
| Showcase sensor node | `cargo xtask showcase` (`xtask/data/src/showcase/`) | Original design by the PCBCraft authors; CC BY-SA 4.0 | `examples/showcase.pcbcraft` and `examples/showcase-with-findings.pcbcraft`; every symbol, footprint and placement is defined in code, no third-party library data |
| Noto Sans CJK JP and SC | https://github.com/notofonts/noto-cjk (Sans/SubsetOTF/JP/NotoSansJP-Regular.otf, Sans/SubsetOTF/SC/NotoSansSC-Regular.otf) | 165c01b46ea533872e002e0785ff17e44f6d97d8; SIL OFL 1.1 (crates/ui-egui/assets/fonts/OFL-NotoSansCJK.txt) | Unmodified Japanese and Simplified Chinese fallback fonts shipped as `crates/ui-egui/assets/fonts/NotoSansJP-Regular.otf` and `NotoSansSC-Regular.otf`; loaded at runtime behind IBM Plex, never embedded |

KiCad's official PCB_POINT API/source documentation was consulted to distinguish
non-manufactured reference-point metadata from copper/outline geometry; exact links
and fixture checksums are recorded in docs/kicad-libraries.md. No implementation
code was copied or ported. The DIP8 fixture is unmodified; the original dual-amplifier
example/library uses edited LM358 pin metadata and a DIP8 offset oval drill, with
the KiCad data license and source attribution embedded in the native collection.

No KiCad implementation code has been copied or ported in this implementation.
PCBCraft sample circuits are original; imported symbol/footprint artwork retains
its KiCad data license and design-output exception. Dependencies retain their own licenses.

The octagonal-hull walkaround and shove router in crates/engine/src/route and
crates/geom/src/hull.rs is an original implementation from published algorithm
descriptions. No third-party router source was copied or ported.

## UI icons (assets/icons/ui)

Generic icons are copied from Lucide (lucide-static 0.468.0), ISC license with MIT for parts derived from Feather; the license text is in assets/icons/ui/LICENSE-lucide.txt. Each file names its source icon in a leading comment. Domain icons (via, pads, zone, keepout, net, track, diff pair, footprint, courtyard, drill, stackup, layers, board outline, cutout, mounting hole, wire, bus, label, port, power, no-connect, junction, part, sheet, drill file) are drawn for PCBCraft and carry the project license.

## Project licence

The project licence changed from GPL-3.0-or-later to MIT OR Apache-2.0 (see NOTICE). Material listed above under its own licence keeps it. Code adapted from other projects must be under a compatible permissive licence.
