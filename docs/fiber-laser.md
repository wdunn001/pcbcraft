# Making a board on a fiber laser

A galvo fiber laser can remove the copper, drill the holes and cut the board out. In Manufacture, under Outputs, open the Fiber laser group, choose the laser and press Write laser files. The browser app downloads one zip file; the desktop app writes a `fiber-laser` folder under the output folder.

## What you get

- `laser-job.lcproj`: one page per setup, its layers in run order.
- One DXF per setup, with a layer per operation.
- `laser-test-grid.lcproj`: grids for copper removal, drilling and cutting.
- `laser-notes.txt`: settings, order, vias and what the laser does not do.

All sizes are true size in millimetres and the board is centred in the lens field.

A recorded **laser job** output job writes the same package with default isolation (0.2 mm) and full copper clearing, not the single SVG the older job produced. Change isolation or clearing with `laser_job.package` or the Manufacture panel.

## Run order

Alignment holes (two sided boards), top copper, bottom copper, top and bottom finish (mask opening, marking, cleaning), drills, outline and cut-outs, paste stencils. Put the blank on pins through the alignment holes and turn it over left to right for the bottom pages, which are already mirrored. You can change the order under Run order.

## Settings

Only settings with a recorded source are written. Every other operation has power 0: run the test grid, then enter your values on the machine (Manufacture, Machines). **Use these values** records that you accept the placeholder numbers for that row; change a field first if you only want values you have tried. The marking and cleaning passes of the 60 W MOPA preset are confirmed in use on a 60 W unit with the 150 mm lens; they started from [the maker's article](https://blog.commarker.com/archives/49730). Copper removal, drilling, cutting and stencils need a test grid. A value you change is no longer marked as confirmed. Mask sensitive areas with polyimide tape and inspect after each pass.

Drilling and cutting at this wavelength: glass epoxy tends to char and leave conductive edges, and gives off harmful fumes. Use extraction and check continuity across cut edges. Results depend on material and thickness.

## Vias and rivets

The laser does not plate holes. In project settings, Design rules, pick how the two sides connect: plated holes (usual fab), hollow rivets or soldered wire. For rivets, list the sizes you have, pick one, and set clearance and flare length. New vias take that drill and pad unless a net class states a size. Vias placed before are not resized.

The laser export drills each via at the rivet hole size when the design uses rivets, and the notes list rivet fit checks. Enter the head diameter once you have measured it. Plated component holes need the lead soldered on both sides.
