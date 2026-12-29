---
title: Draw on the schematic
description: Pick a tool, place a part, wire two pins and undo a step.
sidebar:
  order: 4
---

The schematic shows how the parts connect. You place parts and join their pins with wires. The board then gets the same parts and connections.

## Before you start

Open the sample with `cargo run -p pcbcraft -- --sample` and stay on the **Schematic** tab.

## Pick a tool

1. Look at the tool strip under the tabs.
2. The tools are **Select**, **Move**, **Wire**, **No connect**, **Draw**, **Text**, **Add** and **Measure**. **Draw** holds **Line**, **Box**, **Circle**, **Arc** and **Outline**. **Add** holds **Label**, **Power symbol**, **Bus**, **Bus entry**, **Port**, **Probe** and **Pad**.
3. Hover a tool to read what it does. The active tool is outlined.

Press **Esc** at any time to go back to Select.

## Place a part

1. Open the **Library** beside the Layers tree.
2. Pick a card, for example **Resistor**.
3. Drag the card onto the sheet where the part goes.

The Library page explains the other ways to place a part.

## Wire two pins

1. Click **Wire**, or press **W**.
2. Click the first pin. The status line reads: pick the first pin of the new wire.
3. Click the second pin. The wire is drawn and the tool goes back to Select.

   ![The sample schematic. J1, R1 and D1 are joined by green wires. Small circles mark the pins.](../../../../assets/guide/start-schematic.png)

You can also click a pin while Select is active. That starts a wire too. Right-click a pin and pick **Start wire** for the same result.

## Mark a pin as unused

1. Click **No connect**.
2. Click the pin that stays empty. Click it again to undo the mark.

## Undo a step

1. Open **Edit**.
2. Pick **Undo**, or press **Ctrl+Z**.

Every edit is one undoable step. **Redo** steps forward again.

## What you should see

- A wire joins the two pins you clicked.
- The board shows a dashed line between the matching pads, unless sync is off.

## Related

- [Place parts from the Library](../place-parts/)
- [Update the board from the schematic](../update-board-from-schematic/)
- [Route the board](../route-board/)
