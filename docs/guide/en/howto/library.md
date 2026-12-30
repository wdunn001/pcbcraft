---
title: Find parts and machines
area: howto
kind: howto
---

There are two places for parts. The {{ui:docks.workbench_tabs.library}} panel places them while you draw. The {{ui:docks.workbench_tabs.library}} tab shows everything about them.

![The Library tab with the part list, part cards and properties.](shot:library-tab)

## Built-in parts

PCBCraft ships a resistor, an LED, a capacitor, connectors and a protection diode. Generators make resistors, capacitors, transistors, headers and sockets from values you pick.

## Online parts

Online part sources start switched off. Click {{ui:library.dock.turn_on_open_library}} in the Library to search them.

## Your own sources

On the {{ui:docks.workbench_tabs.library}} tab, open {{ui:libws.view.sources}}. {{ui:libws.sources.add_source}} adds a library. {{ui:libws.sources.update_all}} reads the library folders again.

## Library menu

The {{ui:menu.library}} menu has three entries.

- {{ui:menu.library.parts}}: {{ui:menu.library.parts.tip}}
- {{ui:menu.library.sources}}: {{ui:menu.library.sources.tip}} Click a source to see what it holds.
- {{ui:menu.library.import}} adds a symbol file or a footprint file you have to the project library.

<!-- guide-coverage: {{ui:menu.library.tip}} {{ui:menu.library.import.tip}} -->

## Look at a part

Click a card on the {{ui:docks.workbench_tabs.library}} tab. The part opens with these pages: {{ui:libws.page.overview}}, {{ui:props.datasheet}}, {{ui:libws.page.vendors}}, {{ui:settings.settings_tab.3d_model}}, {{ui:libws.page.alternates}} and {{ui:menu.edit}}.

![A resistor open on the Library tab with its symbol and footprint previews.](shot:library-part)

Click {{ui:libws.place}} to use it.

## Make your own part

- {{ui:libws.new_part}} starts an empty one.
- {{ui:libws.edit_symbol}} and {{ui:libws.edit_footprint}} open the editors.
- {{ui:library.drop.button}} or {{ui:menu.library.import}} reads a symbol or footprint file.
- {{ui:library.library_workspaces.generate_footprint}} builds pads from the numbers on a package drawing.

Check every footprint against the maker's drawing before you order boards.

## Machines

Open {{ui:settings.project.tab.machines}} on the {{ui:docks.workbench_tabs.library}} tab. It holds lasers, mills, printers, ovens and pick and place machines.

![The machine library with a card for each built-in machine.](shot:machines)

{{ui:libws.machines.use}} copies a machine into your design. Built-in machines cannot be edited, so use {{ui:library.library_editor.duplicate_preview_unit}} first.
