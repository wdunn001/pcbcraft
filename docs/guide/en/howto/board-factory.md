---
title: Order from a board factory
area: howto
kind: howto
---

A factory needs one file for each layer and a drill file.

1. Run the [checks](checks.md) and fix what you can. When errors or unrouted nets remain, export shows the finding counts first. You can open the list or export anyway.
2. Choose {{ui:menu.file}}, then {{ui:library.project_library.export}}, then {{seen:Copper and drill files}}.
3. Click {{ui:library.project_library.export}}.

![The copper and drill export window with its file options.](shot:export-gerber)

The files land in an outputs folder beside your design. It holds these:

- One plot file for each copper, mask, paste and silkscreen layer, and the board edge.
- A drill file when the board has holes.
- A job file and a text file of notes for the factory.

## More packages

Choose {{ui:menu.view}}, then {{ui:menu.view.board_settings}}. The buttons there write a complete factory package, a parts list and drawings.

![The board settings page with the buttons that write factory files.](shot:make-files)

## Look before you send

1. Open the {{ui:docks.workbench_tabs.manufacture}} tab.
2. Enter the outputs folder as the plot folder, then click {{ui:manufacture.plot_viewer.load}}.
3. Check each layer.
