---
title: Install and open
area: start
kind: tutorial
---

PCBCraft draws a schematic, lays out a board and writes the files to make it.

## Use it in a browser

1. Open [the browser version](https://pcbcraft.net/demo/).
2. Wait for the app to load. The first visit takes longest.

The browser needs WebGPU or WebGL 2. A recent Chrome or Edge works.

The browser keeps your edits until its storage is cleared. {{ui:menu.file}} then {{ui:menu.file.save}} downloads the design file.

## Install the desktop app

Test builds for Linux, macOS and Windows are on [the releases page](https://github.com/wdunn001/pcbcraft/releases). They are marked as pre-releases.

## Run from source

You need a copy of the repository and Rust 1.95 or newer. Run this from its folder.

```sh
cargo run -p pcbcraft -- --sample
```

## The start screen

Click PCBCraft in the top left corner to open the start screen.

![The start screen with tiles to start a new design, run the setup wizard, open the examples or open a file.](shot:start-screen)

- {{ui:dialogs.start_home.new_design}} begins an empty board.
- {{ui:setup.wizard.heading}} asks for size, layers and rules first.
- {{ui:dialogs.start_home.worked_example}} is a small LED circuit.
- {{ui:dialogs.start_home.showcase_board}} is a finished board.
- {{ui:dialogs.start_home.open_a_design_file}} opens a design you saved.

Next: [make your first board](first-board.md).
