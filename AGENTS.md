# PCBCraft agent instructions

Rust EDA app, MIT OR Apache-2.0, MCP-first. Home: [wdunn001/pcbcraft](https://github.com/wdunn001/pcbcraft). Start here: issue [#673](https://github.com/wdunn001/pcbcraft/issues/673) (authoritative), then [CONTRIBUTING.md](CONTRIBUTING.md) and [docs/getting-started.md](docs/getting-started.md).

The agent rules live in `.cursor/rules/*.mdc`, one topic per file. This file only points to them.

- **Tooltips.** Each control tooltip states what it does, why or when to use it, any shortcut from the keymap, and limits when needed, in at most two short lines. See [docs/tooltips.md](docs/tooltips.md).
- **Test runs.** Before each run, state the question it answers and its stopping condition (pass, one named failure, or a frame or time budget). Stop when the condition is met. Do not repeat expensive runs until output looks clean without a stated reason. Mechanical test rules: `pcbcraft-tests.mdc` and [docs/testing-standard.md](docs/testing-standard.md).
- **Failure paths.** A pull request that touches blocking I/O, concurrency or shared state reviews stalls, full queues, disconnects and overlapping operations in code, not only the happy path. In the build report, say which of those were covered by tests and which were only read in review.

| File | Topic |
| --- | --- |
| `pcbcraft-pipeline.mdc` | claims, branches, pull requests, CI, changesets, integrators |
| `pcbcraft-core.mdc` | code: typed commands, no panics, layering |
| `pcbcraft-rust.mdc` | Rust style: wired or not written, `expect` overrides, typed errors, strong types, names, sans-IO, MCP SDK |
| `pcbcraft-ui.mdc` | `crates/ui-egui`: design docs, widgets, tabs |
| `pcbcraft-tests.mdc` | stories, tooltips, golden files, flaky list |
| `pcbcraft-docs.mdc` | documentation layers and edit procedure |
| `pcbcraft-public-repo.mdc` | public repo hygiene, licences, names |

Before editing a file (`docs/doc-standard.md`):

- **Pre-edit:** read the file's `//!` header and the doc block of each function you change.
- **Pre-edit:** confirm every path under `# Dependencies` and every `Contract:` line exists. If one is missing, stop and report it on the issue.
- **Pre-edit:** before editing a trait or the engine command registry, open every file under its `# Implementations`. If the list is missing or stale, stop and report.

`cargo xtask docs check` must pass.