---
title: Simulate and analyze
area: howto
kind: howto
---

Open the {{ui:menu.view.analyze}} tab. The list on the left holds checks and analyses.

![The Analyze tab with the list of analyses, the probe card and the empty scope.](shot:analyze-scope)

## Read a voltage with a probe

1. Give each part a simulation model first. There is no form for this yet.
2. Choose {{ui:menu.help}}, then {{ui:menu.help.commands}}, and run component.field for each part.
3. Use the key sim.model on each part you want in the DC netlist. R is a resistor, V is a voltage source, I is a current source, and L is an inductor. At DC, L is treated as a short. C is open at DC and is omitted from the netlist. Parts marked D or ignore are skipped and do not appear in the netlist.
4. On the {{ui:docks.workbench_tabs.schematic}} tab, click {{ui:toolbar.add}}, then {{ui:analyze.tool.probe}}.
5. Click a pin, then press Esc.
6. Open {{ui:menu.view.analyze}}. The {{ui:analyze.scope.probes}} card lists the DC voltage at each probe.

Without models, a probe shows no reading and the card says why. Name the ground net GND.

DC simulation (`sim.dc` and the probe card) refuses an inductor with both pins on one net.
It also refuses parallel inductors or ferrites modelled as `L` that form a loop.

On the board, {{ui:analyze.tool.probe}} is on the tool bar while you work on copper.

![The probe card listing one probe with no reading, because no part has a model.](shot:probe-card)

## What is not there yet

- The {{ui:analyze.scope.plot}} draws no waveforms. No simulation run feeds it.
- The {{ui:analyze.entry.eye_diagram}} page is an estimate against a teaching mask. With a routed differential pair, it starts from that pair's length, width and dielectric height and names the pair.
- {{ui:analyze.entry.firmware}}, {{ui:analyze.entry.hardware_link}} and {{ui:analyze.entry.ide_link}} are not built.

Do not rely on these pages to prove that a circuit works.
