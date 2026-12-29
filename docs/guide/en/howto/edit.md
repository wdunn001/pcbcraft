---
title: Undo, copy and delete
area: howto
kind: howto
---

The {{ui:menu.edit}} menu changes the design.

![The window with the worked example.](shot:window)

- {{ui:menu.edit.undo}} steps back one action. Press Ctrl+Z.
- {{ui:menu.edit.redo}} repeats the action you undid. Press Ctrl+Shift+Z.

## Copy and remove

- {{ui:menu.edit.copy}} copies the selected objects as text.
- {{ui:menu.edit.cut}} copies the selection and then removes it. One undo brings it back.
- {{ui:menu.edit.paste}} places the last copy a little to the side, with new reference numbers.
- {{ui:menu.edit.delete}} removes the selected objects.

## Keep parts, rules and board in order

- {{ui:menu.edit.renumber}} gives parts fresh reference numbers. You see a preview first.
- {{ui:menu.edit.rules_checks}} lists every problem found and sets how strict each check is.
- {{ui:menu.edit.sync}} copies symbols, wires and nets to the board, then shows the board.
- {{ui:menu.edit.repeat_layout}} copies footprint placement and instance copper from one page copy to the others.
- It stays grey until the schematic holds at least two page copies.
- {{ui:menu.edit.preferences}} opens appearance, language, units and project settings.

## Tidy the copper

These tools sit on the tool strip of the {{ui:docks.workbench_tabs.layout}} tab.

- {{ui:menu.edit.cleanup}} removes zero length and dangling track pieces and joins straight neighbours.
- {{ui:menu.edit.round_corners}} turns sharp wire corners into arcs. With nothing selected, it rounds every wire.
- {{ui:menu.edit.clear_all}} removes the copper wiring on the whole board. Parts, connections and zones stay.

![The window with the worked example and its tabs along the top.](shot:start-tabs)
