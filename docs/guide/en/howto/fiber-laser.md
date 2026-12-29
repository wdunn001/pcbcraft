---
title: Make a board with a fiber laser
area: howto
kind: howto
---

A galvo fiber laser removes copper, drills holes and cuts the board out.

1. Open the {{ui:docks.workbench_tabs.manufacture}} tab.
2. In the {{ui:laser.output}} group, pick your laser.
3. Open {{ui:laser.settings}} and check the isolation width, copper removal and copper weight.
4. Click {{ui:laser.write}}.

![The fiber laser group with its operation settings open.](shot:laser)

The desktop app writes a fiber-laser folder. The browser downloads one zip file. It holds these:

- A laser project with one page for each setup.
- A drawing file for each setup.
- A test grid for copper removal, drilling and cutting.
- Notes with the settings and the run order.

Run the test grid first. Settings without a recorded source are written with no power.

The laser does not plate holes. Use extraction, because drilling and cutting give off harmful fumes.
