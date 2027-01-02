---
title: Find your way around
area: start
kind: tutorial
---

The same design is shown on several tabs.

![The window on the schematic tab with the worked example: menus, tabs, tool bar, left panel, drawing and properties.](shot:window)

## Menus and tabs

The menus are {{ui:menu.file}}, {{ui:menu.edit}}, {{ui:menu.view}} and {{ui:menu.help}}.

| Tab | What you do there |
| --- | --- |
| {{ui:docks.workbench_tabs.files}} | See the project, open, import and export. |
| {{ui:docks.workbench_tabs.schematic}} | Draw the circuit. |
| {{ui:docks.workbench_tabs.layout}} | Arrange parts and copper on the board. |
| {{ui:docks.workbench_tabs.analyze}} | Run checks, edit rule sets and net classes, and read probe voltages. |
| {{ui:docks.workbench_tabs.manufacture}} | Write the files and machine jobs. |
| {{ui:docks.workbench_tabs.library}} | Find, compare and edit parts and machines. |

## Panels

- The left panel holds {{ui:library.browser.tab_layers}}, a tree of everything on the drawing, and {{ui:docks.workbench_tabs.library}}.
- The right panel holds {{ui:tree.menu.properties}} for what you selected.
- The tool bar above the drawing holds the drawing tools.
- The bottom sheet holds {{ui:sheet.tab_findings}}, {{ui:checks.pin_matrix.type.output}}, {{ui:analyze.fw.console}}, {{ui:machines.parts}} and {{ui:sheet.tab_simulation}}.
- The bottom right corner counts errors and warnings and shows the zoom.
- {{ui:menu.view}}, then {{ui:menu.view.reset_layout}}, puts the side and bottom panels back to how they started.

## Moving around a drawing

- Scroll to zoom.
- Drag with the middle button, or hold Space and drag, to pan.
- Press Home to fit the whole design.
- Press Esc to leave a tool.

## Tours

{{ui:menu.help}}, then {{ui:menu.help.tours}}, walks you through the window and placing your first part.

## Glossary and calculators

{{ui:menu.help}}, then {{ui:menu.help.reference}}, opens the Help Reference panel. Press F1 from anywhere. It lists glossary terms and runs read-only calculators. Nothing there changes the open design.
