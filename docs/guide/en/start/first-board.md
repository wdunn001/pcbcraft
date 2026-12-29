---
title: Your first board
area: start
kind: tutorial
---

You will place three parts, wire them, lay out the board and write the factory files.

## 1. Start a new design

1. Click PCBCraft in the top left corner.
2. Click {{ui:dialogs.start_home.new_design}}.
3. The setup wizard opens. Click {{ui:props.placement.skip}} to keep a 60 by 40 mm, two layer board.

## 2. Place the parts

1. In the left panel, open the {{ui:docks.workbench_tabs.library}} panel tab, beside {{ui:library.browser.tab_layers}}.
2. Click the card {{seen:2-pin connector}}, then click the sheet.
3. Do the same with {{ui:kind.resistor}} and {{ui:kind.led}}.
4. Press Esc.

![Three parts on the schematic: a connector J1, a resistor R1 and an LED D1.](shot:first-parts)

## 3. Wire the parts

1. Press W, or click {{ui:board.tool_strip.wire}}.
2. Click a pin of J1, then a pin of R1. The wire is drawn and the tool returns to {{ui:board.tool_strip.select}}.
3. Wire the other pin of R1 to the LED.
4. Wire the other LED pin back to the connector.

![The three parts joined by wires in one loop.](shot:first-wired)

## 4. Arrange the board

1. Click the {{ui:docks.workbench_tabs.layout}} tab. The new parts sit beside the board.
2. Press Home to fit everything in the window.
3. Drag each part onto the board. You can also select it, click {{ui:board.tool_strip.move}}, then click the new place.

Dashed lines show which pads still need copper.

![The three parts on the board with dashed lines between pads that need copper.](shot:first-unrouted)

## 5. Route the copper

1. Press X, or click {{ui:board.tool_strip.route}}.
2. Click a pad, then click the pad its dashed line goes to.
3. Repeat for the other two connections.
4. Check the bottom right corner. It should show no errors and nothing unrouted.

![The board with all three connections routed in copper.](shot:first-routed)

## 6. Save and write the factory files

1. Choose {{ui:menu.file}}, then {{ui:menu.file.save_as}}. Enter where to save, then confirm.
2. Choose {{ui:menu.file}}, then {{ui:library.project_library.export}}, then {{seen:Copper and drill files}}.
3. Click {{ui:library.project_library.export}}. The files are written to an outputs folder beside your design.

![The copper and drill export window with its file options.](shot:export-gerber)

Send that folder to a board factory. See [order from a board factory](../howto/board-factory.md).
