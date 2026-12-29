---
title: Work with design files
area: howto
kind: howto
shots:
  - start-tabs
since: "0.1"
---

The {{ui:menu.file}} menu starts, opens, saves and closes a design.

## Start and open

- {{ui:menu.file.new}} starts a fresh empty design.
- {{ui:menu.file.open}} lets you choose a design to open.
- {{ui:menu.file.open_recent}} lists designs you worked on recently. It is grey until there is one.

## Save

- {{ui:menu.file.save}} writes the design. The first time, the desktop app asks for a name.
- {{ui:menu.file.save_as}} saves the whole project under a new name or as an archive.
- In a browser, saving may download the file instead.
- {{ui:menu.file.close}} leaves a blank project. It asks first if you have unsaved changes.

## Compare with an older design

1. Choose {{ui:menu.file.compare}}.
2. In a browser, press {{ui:menu.file.compare.choose}} and pick the older file.
3. On the desktop, type the path of the older file and press {{ui:menu.file.compare.run}}.
4. Press {{ui:menu.file.compare.show_report}} to list every change.
5. Press {{ui:menu.file.compare.stop}} to clear the highlights.

<!-- guide-coverage: {{ui:menu.file.compare.run.tip}} {{ui:menu.file.compare.show_report.tip}} {{ui:menu.file.compare.stop.tip}} -->

Added parts show in green and changed parts in amber. Removed items appear only in the text report.

## Take results out

- {{ui:menu.file.copy_picture}} copies a PNG picture you can paste into a document.
- It draws the schematic when you are on the {{ui:docks.workbench_tabs.schematic}} tab, and the board otherwise.
- {{ui:menu.file.generate_fabrication}} makes every out of date fabrication output again.
- It stays grey until you add outputs on the {{ui:docks.workbench_tabs.manufacture}} tab.
- {{ui:menu.file.project_settings}} opens the settings that travel with this design.

![](shot:start-tabs)
