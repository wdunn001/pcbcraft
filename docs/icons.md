# Icon inventory

One shared icon set lives in `assets/icons/ui/` and is drawn only through `crates/ui-egui/src/icons.rs` (`SvgIconSet`, Lucide general glyphs plus PCBCraft domain SVG). The UI kit still paints small gallery shapes in `crates/ui-egui/src/ui_kit/icons.rs` until follow-up issues wire those rows to the shared set.

## Rules

- Tool strip and rail: icon plus text when the row is wide; icon with tooltip when the strip folds into More.
- Tree rows: kind icon plus name (kind icons are still kit-painted; see issue #224).
- Menus: text first; a menu row may show a kit glyph when it names a tool.
- Status chips: icon plus text.
- Floating canvas buttons: icon with tooltip and a short accessible name (see `canvas_icon` in `crates/ui-egui/src/canvas.rs`).
- Layout view toggles on the canvas overlay: icon with tooltip, a short accessible name, and a longer tooltip string.
- Icon size follows the UI scale preference (issue #194); minimum touch target 24 by 24 points.
- Every icon-only control keeps a tooltip and `widget_info` / `name_control` text.
- Each `library-card-*` row stands for one button on every card. The published id ends with the card's key, for example `library-card-star-built-in/resistor`.
- Library card Open and Place ids are published when the card is hovered on schematic and layout asides. Add (installed parts) and Import (open library parts) are published on any hovered card that is not in the project yet. The star is the only icon-only card control on the Library main tab.

## Shared set controls

| Control id | Group | Presentation | Icon |
| --- | --- | --- | --- |
| tool-select | Tool strip | both | select |
| tool-move | Tool strip | both | move |
| tool-wire | Tool strip | both | wire |
| tool-noconnect | Tool strip | both | no-connect |
| tool-line | Tool strip | both | line |
| tool-draw | Tool strip | both | shapes |
| tool-box | Tool strip | both | box |
| tool-circle | Tool strip | both | circle |
| tool-arc | Tool strip | both | arc |
| tool-outline | Tool strip | both | board-outline |
| tool-text | Tool strip | both | text |
| tool-words | Tool strip | both | text |
| tool-add | Tool strip | both | part |
| tool-dimension | Tool strip (Draw menu) | both | line |
| tool-part-table | Tool strip (Add menu) | both | grid |
| tool-label | Tool strip (Add menu) | both | label |
| tool-power | Tool strip (Add menu) | both | power |
| tool-bus | Tool strip (Add menu) | both | bus |
| tool-busentry | Tool strip (Add menu) | both | bus-entry |
| tool-port | Tool strip (Add menu) | both | port |
| tool-route | Tool strip | both | route |
| tool-via | Tool strip | both | via |
| tool-zone | Tool strip | both | board-outline |
| tool-keepout | Tool strip | both | keepout |
| tool-draw-shape | Tool strip | both | shapes |
| tool-cutout | Tool strip | both | cutout |
| tool-hole | Tool strip | both | mounting-hole |
| tool-fiducial | Tool strip | both | focus |
| tool-pad | Tool strip | both | pad-smd |
| tool-measure | Tool strip | both | measure |
| tool-arrange | Tool strip | both | grid |
| tool-shorten-routes | Tool strip | both | route |
| tool-cleanup | Tool strip | both | trash |
| tool-array | Tool strip | both | part |
| tool-round | Tool strip | both | route |
| tool-clear-net | Tool strip | both | trash |
| tool-clear-all | Tool strip | both | trash |
| tool-probe | Tool strip | both | focus |
| library-search | Library dock | both | search |
| library-view | Library dock | both | sheet / footprint / layers |
| library-chip-box | Library dock filters | icon | box |
| library-chip-folder | Library dock filters | icon | folder |
| library-chip-library | Library dock filters | icon | library |
| library-chip-globe | Library dock filters | icon | globe |
| library-chip-omega | Library dock filters | icon | omega |
| library-chip-cpu | Library dock filters | icon | cpu |
| library-chip-plug | Library dock filters | icon | plug |
| library-chip-star | Library dock filters | icon | star |
| library-card-star | Library dock card | icon | star / star-filled |
| library-card-open | Library dock card | icon | open |
| library-card-add | Library dock card | both | add |
| library-card-import | Library dock card | both | import |
| library-card-place | Library dock card | both | move |
| layout-rotate-ccw | Layout canvas overlay | icon | rotate-ccw |
| layout-rotate | Layout canvas overlay | icon | rotate |
| layout-fit | Layout canvas overlay | icon | fit |
| layout-unpin | Layout canvas overlay | icon | close |
| layout-3d-view-angle | Board 3D view presets | both | view-3d / view-top / view-bottom / view-front |
| board3d-marking | Board 3D toolbar | icon | text |
| board3d-turn | Board 3D corner buttons | icon | rotate |
| board3d-zoom-out | Board 3D corner buttons | icon | zoom-out |
| board3d-zoom-in | Board 3D corner buttons | icon | zoom-in |
| board3d-fit | Board 3D corner buttons | icon | fit |
| canvas-zoom-out | Canvas overlay | icon | zoom-out |
| canvas-zoom-in | Canvas overlay | icon | zoom-in |
| canvas-fit | Canvas overlay | icon | fit |
| canvas-map | Canvas overlay | icon | map |
| handle-move | Canvas selection | icon | move |
| handle-rotate | Canvas selection | icon | rotate |
| cutout-pointer | Canvas pointer badge (not a control) | decoration | scissors |

## Other groups (not on the shared set yet)

| Control id | Group | Presentation | Icon |
| --- | --- | --- | --- |
| minimap-surface | Minimap chrome | icon | painted |
| minimap-pin | Minimap chrome | icon | painted |
| minimap-resize | Minimap chrome | icon | painted |
| minimap-resize-right | Minimap chrome | icon | painted |
| minimap-resize-bottom | Minimap chrome | icon | painted |
| minimap-opacity-slider | Minimap chrome | icon | painted |
| minimap-opacity | Minimap chrome | icon | painted |
| minimap-hide | Minimap chrome | icon | painted |
| minimap-eject | Minimap chrome | icon | painted |
| minimap-dock | Minimap chrome | icon | painted |
| minimap-move | Minimap chrome | icon | painted |
| layers-tree-eye | Layers tree row | icon | kit painted |
| layers-tree-lock | Layers tree row | icon | kit painted |
| layers-tree-focus | Layers tree row | icon | kit painted |
| dialog-close | Dialog chrome | icon | kit painted |
| library-workspace-close-part | Library workspace aside | icon | kit painted |
| stackup-remove | Project settings stack table | icon | kit painted |
| analyze-add | Analyze sidebar | both | kit painted |
| menu-row-glyph | Context menus | both | kit painted |
| status-chip-glyph | Status chips | both | kit painted |
| files-tree-kind | Files tree row | both | kit painted |
| files-toolbar-icon | Files toolbar (narrow) | icon | kit painted |
| sheet-collapse | Bottom sheet chrome | icon | kit painted |