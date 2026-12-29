---
title: Edit a design
area: howto
kind: howto
shots:
  - start-tabs
since: "0.1"
---

The {{ui:menu.edit}} menu changes the design. Entries that need a selection stay grey without one.

## Step back and forward

- {{ui:menu.edit.undo}} steps back one action.
- {{ui:menu.edit.redo}} repeats the action you undid.

## Copy and remove

- {{ui:menu.edit.copy}} copies the selected objects as text.
- {{ui:menu.edit.cut}} copies the selection and then removes it. One undo brings it back.
- {{ui:menu.edit.paste}} places the last copy a little to the side, with new reference numbers.
- {{ui:menu.edit.delete}} removes the selected objects.

## Keep parts, rules and board in order

- {{ui:menu.edit.renumber}} gives parts fresh reference numbers. You see a preview first.
- {{ui:menu.edit.rules_checks}} lists every problem found and sets how strict each check is.
- {{ui:menu.edit.sync}} copies symbols, wires and nets to the board, then shows the board.
- {{ui:menu.edit.preferences}} opens appearance, language, units and project settings.

## Tidy the copper

These tools sit on the tool strip of the {{ui:docks.workbench_tabs.layout}} tab.

- {{ui:menu.edit.cleanup}} removes zero length and dangling track pieces and joins straight neighbours.
- {{ui:menu.edit.round_corners}} turns sharp wire corners into arcs. With nothing selected, it rounds every wire.
- {{ui:menu.edit.clear_all}} removes the copper wiring on the whole board. Parts, connections and zones stay.

![](shot:start-tabs)
