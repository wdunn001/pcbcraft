---
title: Lay out the board
area: howto
kind: howto
---

Open the {{ui:docks.workbench_tabs.layout}} tab.

![The board view with the layer tree, the board, its parts and the lines that still need copper.](shot:layout-sample)

## Move parts

- Drag a part to move it.
- Or select it, click {{ui:board.tool_strip.move}}, then click the new place.
- Press R to turn it.
- Right-click a part for {{ui:board.inspector.flip_to_bottom}}, {{ui:board.inspector.lock_in_place}} and {{ui:tree.menu.properties}}.

New parts appear beside the board. Move them onto it yourself.

## Set the board shape

The board can be any shape.

1. Click {{ui:settings.project.board.shape}} at the top of the {{ui:library.browser.tab_layers}} tree.
2. Under {{ui:tree.menu.properties}}, pick a shape such as {{ui:pad.shape.roundrect}} or {{ui:board.tool_strip.circle}}.
3. To use your own outline, click {{ui:settings.project.shape.replace}}.

![Board shape selected in the tree, with shape buttons under Properties.](shot:board-shape)

## Holes, cut-outs and keepouts

- {{ui:board.tool_strip.mounting_hole}}: set the size on the right, then click the board.
- {{ui:board.tool_strip.cutout}}: pick a shape on the right, then click to cut it out of the board.
- {{ui:board.tool_strip.keepout}}: drag a rectangle to keep new tracks out of it.
- {{ui:board.tool_strip.pad}}: click the board to add a copper pad for a test point or contact.
- {{ui:board.tool_strip.assembly_mark}}: click a clear corner to add a bare copper disc for the placement camera.

## Draw on your own layers

Use {{ui:board.tool_strip.line}}, {{ui:board.tool_strip.box}}, {{ui:board.tool_strip.circle}} and {{ui:board.tool_strip.outline}} to draw shapes on a user layer.

## Route copper

1. Click {{ui:board.tool_strip.route}} or press X.
2. Click a pad to start, then click the pad to finish.
3. Pick the corner angle and track width on the right.

Press ] or [ to change the copper layer. Press V, or click {{ui:board.tool_strip.via}}, to drop a via.

## Fill an area with copper

1. Choose {{ui:menu.view}}, then {{ui:menu.view.board_settings}}.
2. Under copper pour, set the rectangle and pick the net.
3. Click {{ui:settings.settings_tab.pour_copper}}.

To draw the area by hand, click {{ui:board.tool_strip.zone}} on the tool bar. {{ui:board.tool_strip.zone.tip}}

## Layers

The {{ui:library.browser.tab_layers}} tree lists every layer. Use the eye to hide one and the lock to protect it.

Right-click a copper layer for {{ui:tree.menu.add_pair}} to make a board with more layers.

## More tools

The tool bar shows the tools for the layer or item you picked. {{ui:toolbar.more}} holds the rest.

![The More menu of the layout tool bar.](shot:layout-more)

- {{ui:menu.edit.round_corners}} turns sharp track corners into arcs.
- {{ui:menu.edit.cleanup}} removes loose track pieces and joins straight ones.
- {{ui:menu.edit.clear_all}} removes all tracks and keeps the parts.
- {{ui:toolbar.arrange}} moves unlocked parts to shorten the connections between them.
- {{ui:toolbar.measure}} is always on the tool bar and reads a distance.

## See it in 3D

Click {{ui:workspace.view_3d}} above the board. Drag to turn it, and scroll to zoom. Click {{ui:workspace.view_2d}} to go back.

![The board in the 3D view.](shot:board-3d)

A part without its own 3D model is drawn as a plain box.
