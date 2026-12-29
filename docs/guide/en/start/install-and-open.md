---
title: Install and open
area: start
kind: tutorial
story: a_newcomer_reads_every_start_tile_on_one_line_at_any_window_size
shots:
  - start-tabs
since: "0.1"
---

You will build the app once and open the small sample circuit in one window.

## Before you start

You need a clone of the repository and a Rust toolchain installed.

## Steps

1. From the clone root, run `cargo run -p pcbcraft -- --sample`.
2. Wait until the window opens on the {{ui:docks.workbench_tabs.schematic}} tab.
3. Open the {{ui:menu.file}} menu and confirm {{ui:menu.file.open}} is listed.
4. Click the {{ui:docks.workbench_tabs.layout}} tab to see the board.

![](shot:start-tabs)

## What you should see

The title bar reads PCBCraft. Three parts sit on a small board outline.

## If it did not work

Read the error in the terminal. Fix missing tools, then run the command again.

## Related pages

- [Getting started](../../../getting-started.md)