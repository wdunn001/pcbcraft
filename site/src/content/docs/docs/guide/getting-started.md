---
title: "Install and open"
description: "PCBCraft draws a schematic, lays out a board and writes the files to make it."
sidebar:
  order: 1
# generated: docs/guide/en/start/getting-started.md
---

PCBCraft draws a schematic, lays out a board and writes the files to make it.

## Use it in a browser

1. Open [the browser version](https://pcbcraft.net/demo/).
2. Wait for the app to load. The first visit takes longest.

The browser needs WebGPU or WebGL 2. A recent Chrome or Edge works.

The browser keeps your edits until its storage is cleared. **File** then **Save** downloads the design file.

## Install the desktop app

Test builds for Linux, macOS and Windows are on [the releases page](https://github.com/wdunn001/pcbcraft/releases). They are marked as pre-releases.

## Run from source

You need a copy of the repository and Rust 1.95 or newer. Run this from its folder.

```sh
cargo run -p pcbcraft -- --sample
```

## The start screen

Click PCBCraft in the top left corner to open the start screen.

![The start screen with tiles to start a new design, run the setup wizard, open the examples or open a file.](../../../../assets/guide/start-screen.png)

- **New design** begins an empty board.
- **Design setup wizard** asks for size, layers and rules first.
- **Worked example** is a small LED circuit.
- **Showcase board** is a finished board.
- **Open a design file…** opens a design you saved.

Next: [make your first board](../first-board/).
