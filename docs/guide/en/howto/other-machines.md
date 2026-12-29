---
title: Printer, mill and reflow oven
area: howto
kind: howto
---

## UV printer

1. Choose {{ui:menu.view}}, then {{ui:menu.view.board_settings}}.
2. Click {{ui:settings.settings_tab.print_art_top_silkscreen}} or {{ui:settings.settings_tab.print_art_bottom_silkscreen}}.

![The board settings page with the print art buttons.](shot:make-files)

## Mill

Isolation milling has no button yet. Run it from the command list.

1. Choose {{ui:menu.help}}, then {{ui:menu.help.commands}}.
2. Search for cam.iso and pick an isolation command.

![The command list filtered to the milling commands.](shot:mill-commands)

Check the tool path in your machine's own software before you cut.

## Reflow oven

You can record an oven on the {{ui:docks.workbench_tabs.library}} tab under {{ui:settings.project.tab.machines}}. PCBCraft writes no file for an oven yet.
