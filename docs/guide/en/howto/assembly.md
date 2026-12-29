---
title: Assemble the board
area: howto
kind: howto
---

Open the {{ui:docks.workbench_tabs.manufacture}} tab.

![The Manufacture tab with the bill of materials, pick and place and fiber laser groups.](shot:manufacture)

## Bill of materials

Click {{ui:library.browser.preview}} to read it. Click {{seen:Export…}} to save it.

![The bill of materials preview with one row for each part.](shot:bom-preview)

## Pick and place

Choose {{ui:menu.file}}, then {{ui:library.project_library.export}}, then {{ui:libws.machines.kind.pick_place}}. The file says where each part goes and which way it faces.

The {{ui:machines.write_job}} button writes a job for the machine you picked. Today only the NeoDen YY1 has a job writer. The button is grey for other machines.

## Test pads

The right panel shows probe coverage. {{ui:menu.add_pad}} adds a pad so you can measure that net.
