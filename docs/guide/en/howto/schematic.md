---
title: Draw the schematic
area: howto
kind: howto
---

Open the {{ui:docks.workbench_tabs.schematic}} tab.

![The schematic of the worked example with its parts, power symbols and net names.](shot:window)

## Place a part

1. Open the {{ui:docks.workbench_tabs.library}} panel tab on the left.
2. Click a card, then click the sheet.
3. Press Esc to stop placing.

You can also place from the [Library tab](library.md).

## Select and change a part

Click a part to select it. Its {{ui:props.reference}}, {{ui:library.dock.passive.value_label}}, {{ui:props.footprint}} and position appear under {{ui:tree.menu.properties}}.

![A selected resistor with its reference, value, footprint, position and pins under Properties.](shot:sch-selected)

- Type a new value, then press Enter.
- Drag the part to move it.
- Press R to turn it.
- Press Delete to remove it.

## Connect pins

- {{ui:board.tool_strip.wire}}: click a pin, then another pin.
- {{ui:board.tool_strip.no_connect}}: mark a pin that you leave open on purpose.
- {{ui:toolbar.add}}, then {{ui:library.add_graphic.label}}: name a net. Pins that carry one name are joined without a wire.
- {{ui:toolbar.add}}, then {{ui:kind.power}}: add a supply or ground symbol.
- {{ui:toolbar.add}}, then {{seen:Bus}} or {{seen:Bus entry}}: draw a group of signals.

## Notes and drawings

Use {{ui:board.tool_strip.text}} for notes and {{ui:schematic.tool_strip.draw}} for lines, boxes, circles, arcs and outlines.

## More than one page

1. Click + beside the {{ui:schematic.pages.root}} page tab to add a page.
2. Use {{ui:toolbar.add}}, then {{ui:analyze.row.port}}, to join a net to another page.

## Renumber parts

{{ui:menu.edit}}, then {{ui:menu.edit.renumber}}, gives parts fresh reference numbers. You see a preview first.

## Send changes to the board

The board follows the schematic by itself. To turn that off, open {{ui:menu.view}}, then {{ui:menu.view.board_settings}}.

With it off, press Ctrl+B, or choose {{ui:menu.edit}}, then {{ui:menu.edit.sync}}.
