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

The preset picks the M0.9x2.5 rivet. While a design carries this laser, new vias take a 0.95 mm drill and a 1.8 mm pad unless the net class states a size. With several galvo lasers on one design, sizing uses the first profile on the design that picks a rivet. The 1.8 mm pad is provisional, chosen to leave room to solder until the head is measured. Vias placed before are not resized, and other fabrication processes keep their own default.

The laser does not plate holes. Pick the hollow rivet you use on the machine page and vias are drilled for it. The hole is the barrel plus a clearance (0.05 mm unless you change it) and the barrel must reach 0.3 mm past the board to be flared; both are defaults to adjust. Enter the head diameter once you have measured it, so pads and spacing are checked. Plated component holes need the lead soldered on both sides.
