# The Library tab

The Library tab is a work area of its own, the last tab, after Manufacture. It is where you read about
a part, compare parts, see what they cost and edit them. The Library panel stays in the left aside
of the Schematic and Layout tabs for finding and placing parts. Issues #695, #698 and #699.

## What is on screen

- **Left aside:** the same Library browser as everywhere else (search, source and kind filters,
  cards), a little wider. Picking a card, or pressing the open button that shows on a card in
  the other tabs, opens that part here. The menu bar item Library > Library parts opens this page
  from anywhere.
- **Centre:** one tab per open part (up to eight) and a Compare tab when two or more are open.
  A part has five pages: Overview, Datasheet, Vendors, 3D model and Edit.
- **Right aside:** the part's Properties. A part placed in the project edits its manufacturer,
  part number, lifecycle, compliance and supplier numbers there, one undo step per edit. A part
  that is not in the project is read-only and says how to make it editable.
- **Tool bar:** New part, Edit symbol, Edit footprint, Import symbol/footprint file, Generate
  footprint, Refresh prices. A part from an installed library is copied into the project with
  Add to project in the part header, and a part from the open library or the Celestial library
  with Import there.

## Sources

The page tabs at the top are Parts and Sources. The menu bar item Library > Library sources opens
Sources from anywhere. The table lists where parts come from, each with an On switch. Choosing a
source by its name shows its symbols and footprints under the table:

| Source | What shows |
| --- | --- |
| This project | New symbol, New footprint, Generate footprint, Load library, Save library, and the saved definitions with Edit, Place, Export and Remove. |
| Built in parts | The starter symbols, each with Place in schematic. |
| Installed libraries, a linked folder | Pick a library, search, filter, preview, Place in schematic, Assign to the selected part, Edit a copy. |
| Open library, Celestial library, a distributor | A line saying to search it from the parts list on the left. |

## Pages

| Page | Shows |
| --- | --- |
| Overview | Symbol, footprint and 3D previews, key parameters, lifecycle and compliance, description. A value no source gave reads "Not listed". |
| Datasheet | The datasheet link (opens in your browser on native builds), the details known for the part, and the ratings and dimensions read from the datasheet when the project holds an extraction for it. Pressing one opens the datasheet window on its page and flashes the spot it came from. On native builds the window opens only a local PDF file; in the browser build see the paragraph below for drops, link-out and cached copies. A value with no recorded place has its button off and says so in its tooltip. |
| Vendors | Supplier, SKU, stock and price breaks from cached answers, each with the date it was taken, and the Sources card. |
| 3D model | The part on a small board in the board renderer, the model file, offset, rotation and scale, and the pads drawn over the model's outline. |
| Edit | The symbol and footprint editor of the Libraries page, a pin map that shows which footprint pad each symbol pin reaches, and a Pad assignments card with a pad picker for every pin and a role picker for every pad. |

In the browser build, dropping a PDF opens the floating reader pane on page one. File > Open picks a PDF the same way. Dropping on a blocked http(s) link while the library datasheet reader shows link-out attaches the file to that link when page storage has room. The File, Edit, View and Help menus stay available while that reader is open. Attached copies share page storage with design recovery (about 3 MiB of encoded blob budget, LRU eviction, and browser save may evict or clear them when recovery needs the space); **Clear saved copy** forgets the attachment and shows the link again. Saving a large design may clear saved copies so the design can still be recovered; the library reader then says saved copies were removed. If recovery still cannot be stored, saved copies are put back. PDFs over 25 MiB are refused before parsing on web open paths.

## Prices come from cached answers

No live supplier connection exists yet, so Vendors says so in one plain notice and shows cached
values with their date. Refresh prices changes nothing until a connection is set up and says why.
Cached answers are read from `supplier-quotes.json` next to the online cache folder
(`pcbcraft/supplier-quotes.json` under the user's cache directory), in the format of the recorded
sample sources in `crates/library/src/sources.rs` (`FixtureSource`). Tests use a recorded fixture
and never touch the network.

Supplier numbers typed on a placed part show as rows with no price and no date until an answer is
cached. Money is never converted between currencies.

## Compare

The Compare tab puts the open parts side by side: package, pin count, value, tolerance, rated
voltage, power, temperature range, lifecycle, RoHS, REACH, price at 1, 100 or 1000 pieces,
stock and datasheet link. A row differs when its cells are not all equal; a missing value counts
as different from a value and is marked "Not listed" with an icon. Highlight differences and Only
differences are switches. The rule is `rows` in `crates/ui-egui/src/library_workspace/compare.rs`.

## 3D model

The model is edited on the footprint in the project's library with `library.footprint.set_model`
(offset in millimetres, rotation in degrees, scale), one undo step per change. Scale factors must
be finite and non-zero. A negative scale on one axis mirrors the model; zero scale is rejected. A
footprint that is not in the project's library shows its model read-only. A part with no model
file shows the generated body. Saving the design to another folder copies each referenced
companion model file and its STEP sidecars into the same relative paths beside the new file when
needed so folder-relative companion model paths still resolve. Other files under `companion-cad`
stay beside the old design.

## Parts from the open library

With Open library switched on, type a chip number such as STM32F103R8 in the part search and
click the card, or use Import on a card to copy the symbol, footprint and 3D model into the
project library with source and licence notices. Imported cards show an Imported badge. When
another part already holds the same name, choose Replace, Keep both or Cancel. Import rewrites
the symbol's linked footprint field to the footprint name stored in the project library so
later placement from the project card can find the footprint.

The part is placed with its pins, the package its symbol names, and these fields
when the symbol states them: Manufacturer, MPN, Datasheet and Description. A chip number also
finds its family library, so the library name is not needed.

A placed part may have up to 256 pins, and a pin name up to 256 bytes. A larger symbol is refused, and the message names the limit.

On the Schematic tab a card places the part on the page that was open when the card was clicked.
The placement commands `part.place` and `library.place_online` take a `sheet` page id for this.
Without one the part goes on Main.

- Many chips are stored as a small symbol that inherits its pins from a parent symbol in another
  file of the same library. Both files are fetched and both are named in the project's library
  notices (`read_symbol_with_parents` in `crates/library/src/symbol_inherit.rs`).
- Manufacturer is filled only when the symbol has it; it is never guessed. MPN is the symbol's
  own part number property, or the symbol value when the symbol links a datasheet. A generic
  symbol such as a resistor gets neither (`sourcing_fields` in
  `crates/library/src/symbol_sourcing.rs`).
- Pin alternate functions are kept in the symbol's source text and no longer stop a part from
  being placed.

### Parts from the Celestial library

The Celestial library is a free community library of about 7,900 symbols and 2,200 footprints with STEP models. It is off until you switch it on, with the button above the search results or on the Sources page.

- Search shows a card for each symbol and footprint whose name matches. Only the files of the cards on screen and of the parts you place or import are fetched.
- The list of names is read again after a day. Files already fetched stay in the cache on your computer.
- The files may be used in commercial designs. They may not be sold, and their author Mark Harris must be credited.
- The public files do not say which footprint belongs to which part number. PCBCraft looks for the footprint the symbol file names, then for one with the symbol's own name. Capital letters, spaces and punctuation in the names do not count. It joins the two only when exactly one footprint has that name and every pin has a pad. About 80 symbols have a footprint of the same name. Where nothing is joined you choose a footprint yourself. If the library does not answer while PCBCraft looks for the footprint, the part is not placed or imported and a message says why, so you can try again.
- The table of part numbers, values and prices needs an account with the library's maker. PCBCraft does not use it.
- A pad that the symbol does not draw, such as a shield tab, is added to the symbol as a plain pin.

## Your own distributor keys

Library > Sources has one key card per distributor: Digi-Key, Mouser,
element14, LCSC and JLCPCB. A card
lists the steps to make a developer key on that site and has the fields it needs: a client id and a
client secret for Digi-Key, an API key for Mouser, an API key and a regional store id for element14,
an API key and secret for LCSC, and an app id, access key and secret key for JLCPCB. The last three
vendors review each application before they grant access, and these sources have been checked against
recorded answers only. JLCPCB looks up its part codes (such as C1525), not keywords. Secret fields are masked. In the desktop app, with no key
stored, the Digi-Key card starts open and the others wait for a click. In the web app every card starts
closed; click a card title to open it. The Library dock has no key fields. With no key stored it has one
button, Add distributor key, which opens that page.

- Save key keeps the values on this computer through the key store in
  `crates/library/src/credentials.rs`: the system keychain, or a plain file in the settings folder
  when the keychain cannot be opened. The card says which one is in use. A project file never holds
  the key.
- Test key runs one search with the typed values and shows Connected, or the reason the key was
  rejected. It saves nothing.
- Remove key deletes the values and returns the card to its first state.
- A distributor with a stored key has a row in the sources table with an On switch and its state. A
  distributor that is off is not asked. Saving or removing its key switches it on again.
- Keys stored by an earlier version are read from the same place, so nothing is entered again.
- The card is drawn by `crates/ui-egui/src/distributors.rs`. The desktop app gives the window its
  HTTPS client and key store in `apps/pcbcraft/src/distributor_http.rs`.

## Searching distributors

With a key stored and its switch on, the part search in the dock also asks that distributor after you pause typing. Its cards are listed first
and name it as their source, with stock and the first price break. Every part in an answer has its
own card, and keeps it after the part is placed, so the same card places it again.

- With no key stored the dock builds no distributor source and shows no error.
- Answers are kept on disk in the app's own cache folder, each with the date it was taken, and the
  dock shows that date under the cards (Digi-Key answer from 2026-11-11). An answer younger than the
  source's cache window is used again, so the same words do not ask again, even after a restart. An
  older one is asked for again. Answers older than the window are deleted when the app starts.
- Nothing secret is stored: an answer that names a key, secret or token is shown but never kept, each
  source keeps at most 128 answers, and saving or removing the key empties the cache.
- The source's own pacing applies, and a pause the distributor asks for is shown in plain words.
- The Offline switch stops distributor requests. The dock then shows the saved answer with its date
  (Saved Digi-Key answer from 2026-11-11), or says no saved answer exists for a search never made.
  Prices are cached values and may have changed since their date.
- The web app keeps answers in memory only, until the page is closed. See the next section.
- A distributor card lists stock and price and has no drawing of its own. Placing one (click, drag,
  double-click or the card menu) opens a dialog. It shows what was read from the part's package
  attributes, category and description: a symbol shape, a package and a pin count, and the value.
  Each can be changed, and a symbol or footprint from the project, from the installed libraries, from
  the app, from the open library, from an imported file or from typed package dimensions can be used
  instead. A part with nothing matched opens the same dialog with nothing chosen.
- A pin order is never chosen for you. Diodes, LEDs, polarised capacitors and transistors wait for one,
  and every part other than a resistor, unpolarised capacitor or inductor waits for the tick that the
  pins were compared with the datasheet.
- Place runs `library.place_online` once. The part carries the maker, the maker's part number, the
  distributor's number and link, the datasheet link, stock, the value, and a Price field with the unit
  price at the smallest quantity.
- Matching looks in the project, the installed libraries, the parts the app ships and the open
  library. A part number matches a symbol of the same name, a name with `x` wildcards, or a name the
  part number extends by an ordering code (`ESP32-WROOM-32E-N4` takes `ESP32-WROOM-32E`). A module
  never takes the symbol of the chip it carries. A footprint matches by the package: chip size, pin
  count, pitch, body size and exposed pad, or by the footprint the matched symbol names.
- A library match is preselected only when nothing the text leaves open separates it from another
  plain footprint. Otherwise the candidates are listed, best first, and Place waits for your choice on
  the board. A wide SOIC with no body length, a QFN with no exposed pad size and a module with no
  library entry are of this kind.
- The open library is only listed when the dialog opens. A file is fetched when you press its Get
  button, and it brings its licence notice with it. When the open library is switched off, the dialog
  has a button that switches it on.
- With no library match, footprints are made for chip sizes, SOT-23, SOD-123, SOD-323, narrow SOIC
  up to 16 pins, TSSOP, MSOP, DIP and pin headers whose rows and pitch are stated.
- The package reader is `crates/library/src/package_text.rs` and the ranking is
  `crates/library/src/part_match.rs`. The match table of common parts is
  `crates/library/tests/fixtures/match/parts.tsv`.
- The sources are built by `configured_sources` in `crates/ui-egui/src/distributors.rs`, which is
  where the other distributors join the list.

## Distributors in the web app

Digi-Key and Mouser are searched from the web app too, with your own key. The page sends the
request straight to the distributor; no other server sees the key. The key is kept in the
browser's storage for this site, where any script of the page can read it, and the key card says so.

element14, LCSC and JLCPCB do not answer a web page, so the web app offers no search and no key
card for them. The Sources page of the Library tab says so under each name.

The dock asks through one route (`HttpClient` in `crates/library/src/http_client.rs`). The desktop
client is one route and the page's own fetch (`crates/library/src/web_http.rs`) is another, so a
further route can be added without changing the dock.

The host of the page must send a content security policy that allows these calls. The policy is
`apps/pcbcraft-web/content-security-policy.txt`. The deploy step warns when the served page does
not send every host in it.

## Make a resistor, capacitor or inductor from a value

The part list of the Library dock holds the connector series, a Resistor generator entry, a
Capacitor generator entry and an Inductor generator entry beside the other parts (issues #757, #894
and #972). The search box, the kind
switches, the built in source switch and favourites apply to them as to any part. Each shows its
maker or source as a line of the entry. Choosing a series opens its form under the row: rows,
positions, lead or stack code and alignment posts, then the part number it makes. Choosing a
generator opens a form: the series (E6, E12, E24 or
E96), the chip size (0402, 0603, 0805 or 1206), a range of values (one decade) and a value from that
series. A line reads "Makes" followed by the part number and the value. Place on schematic, or Place
on board on the Layout tab, adds the part with its symbol and footprint to the project in one undo
step. Only values of the chosen series can be picked, and the tolerance follows the series (E6 20,
E12 10, E24 5, E96 1 percent). Resistors run from 1 ohm to just under 10 Mohm and capacitors from
1 pF to just under 100 uF. The inductor generator adds a current rating you type, a named pinout with
a pin to pad line you can read before Place, and stores the rating in a component field. Inductors
run from 1 nH to 1 mH. Generated inductors are generic and have no manufacturer part number. The
CLI and MCP do not have a command for this yet.

## Generate a footprint from a package drawing

Edit footprint offers Generate footprint. Type the numbers from the maker drawing. For SOT, SOIC, TSSOP, SSOP, MSOP and QFP, Lead span is the width across the lead tips; 0 picks a typical one. Pins count counterclockwise seen from the top, and pads follow maker land patterns for the common pitches. Check the result against the drawing of your part, because exposed pads and wide bodies differ between makers. BGA and LGA pads are numbered 1 upward, without row letters.

## Pad assignments

The Edit page of a part in the project library ends with a Pad assignments card (issue #759). Each
symbol pin has a picker for the footprint pad it drives, and each footprint pad has a picker for its
role: electrical, mechanical, thermal or no connect. A pad chosen for a pin stays with any other pin
that already drives it, so a pad given to two pins is listed under the card title as a problem until
one pin is moved; a pad that no pin drives while its role is electrical is listed the same way. The
problems update after every pick, and each pick is one undo step. The card needs a project library
part whose symbol names a project library footprint; any other part says to copy it into the project
library first. The CLI and MCP reach the same edits through `library.pin_pad_assign` (name, pin, pad,
and `only` to keep other pins' pads) and `library.pin_pad_role` (name, pad, role). A refused call,
for an unknown part, pin, pad or role, changes nothing.

## Open library and distributor stock

When a distributor key is stored, each open-library card in the dock also asks the dated
distributor cache for the same manufacturer part number and paints stock and price on that card.
The first distributor that is switched on is asked, one part at a time in the background and only
after the normal distributor search has answered, so stock appears card by card. A part it does not
carry keeps its CAD card and is not asked for again until the saved answer expires. With Offline on
nothing is sent and only saved answers are shown. Once a card has its stock and maker, the list shows
that one card instead of a second distributor card for the same part number.
With no key the CAD side and licence stay, and a muted line says to add a key to see stock.

## Not built yet

- Symbol and footprint canvases side by side on the Edit page; today one editor shows one at a time.
- Auto-align of the model to the pads, and snapping.

## Machines

The Library page has two tabs in its left panel, Parts and Machines. The Machines tab holds the machine library. Its left panel has a search box, a Kind list (All kinds, Pick and place, Laser, Mill, UV printer, Reflow oven), a Source list (Built in, My machines, This project, Shared folder) with a count on each row, and Show hidden machines. Add machine and Import are pinned at the bottom of the panel. The centre is a two column grid of machine cards. The right panel shows the selected machine with a Selected machine section and a Summary section. The library holds every machine a person can use, shown as cards with a source badge:

- Built in: ships with the program. A built-in machine can be hidden (Show hidden machines lists it again) but never changed or deleted. To change one, Duplicate it and edit the copy.
- My machines: files in the `machines` folder beside the preferences, shared by every project on this computer.
- This project: the copy a project keeps. A project always holds its own copy of each machine it uses, so its output does not change when the library does.

Clicking a kind or source row narrows the cards, and the search box matches name, maker, model and id. Clicking a card selects it. A card offers Edit (off for now) and Duplicate. The right panel offers Add to this project, Edit a copy, Export (off for now), Hide or Show (built in), Save to my machines (project copies), Remove (my machines) and, when the library machine has a newer version than the project copy, Update from library. The tool bar has Add machine, Duplicate, Import (off for now), Export (off for now), Check for updates and Sort by Name (off for now). Import, Export, Edit and Sort stay off until the engine has commands for them. The Shared folder row lists nothing until a shared folder exists.

Add machine opens a window to start from a library machine or a blank machine of one kind, name it, and choose whether it goes on the project and whether it is kept in My machines. The blank kinds are Pick and place, Laser (galvo), Laser (gantry), Mill, UV printer, Reflow oven and Other machine.

A Reflow oven records its soldering area (the work area), rated power, top temperature, a plain description of the heating and the number of ready-made profiles. The built-in Puhui T-962A uses the figures in the maker's manual: 300 x 320 mm, 1500 W, up to 280 C, eight profiles and a 1 to 8 minute cycle. Its mains line and outside size are unverified and the machine note says so. Reflow profiles are added, listed and removed with the `reflow.profile_add`, `reflow.profile_list` and `reflow.profile_remove` commands, and there is no panel for editing them yet. Other machine records a name, maker, model, work area and a note for any machine that fits no kind. A machine with no output offers no job file in Manufacture.

In Manufacture, the Pick and place file row has a Machine dropdown fed by the library. Write job file is available when the machine's declared output dialect has a writer; it does not depend on a machine name. The commands behind all of this are `machine.library_list`, `machine.add`, `machine.install`, `machine.duplicate`, `machine.update_from_library`, `machine.library_save`, `machine.library_hide` and `machine.library_remove`; the job file command is `placement_job.export` (`placement_yy1.export` still works for one release).


## Import a symbol or footprint file

**Import symbol/footprint file** on the Library tool bar, or Library > Import symbol or footprint
file in the menu bar, adds a file you have to this project's library. It works with no part open.
The dialog holds the licence note, which is kept with the project next to the imported part
(change it before you choose the file if you wish). Choose file then picks a symbol file or a
footprint file. A file dropped anywhere on the Library tab, or beside a drawing while the parts
list shows, is added the same way with the same note. One undo removes it. This is the way in for
sites that do not allow apps to fetch their files: download the file yourself, then import it.
PCBCraft contacts no provider.

The file can be a text symbol or footprint file, or a binary `.SchLib` symbol library or `.PcbLib` footprint library. A binary library may hold many parts; all of them are added in one step.

- Pins keep their number, name, electrical type, unit and place. A pin that the file draws twice under two names becomes one pin with both names.
- Pads keep their number, shape, size, hole, slot, turn and side. Free pad outlines come across as custom pads.
- Solid copper drawn over the pads of one number becomes part of that pad. Copper on another layer under it is left out. Copper that belongs to no pad stays a drawing, and such a footprint cannot be placed on the board yet.
- Solder mask and paste margins become footprint margins when all pads agree.
- A mechanical layer becomes a courtyard or an assembly drawing only when the file says what the layer is for. Other mechanical layers become plain drawings.
- The STEP model inside a footprint file is stored with the footprint. The browser build leaves the model out.
- Vias under a part, keepout shapes, pictures, text frames and symbol text parameters are left out. The message after the import names what was left out.

From a command, `library.import_symbol_file` and `library.import_footprint_file` take `path`, `text` (the contents of a text file) or `data` (the contents of a binary file, as base64), at most 8 MiB, and an optional `notice`. Their answer lists the added `names` and the `notes` about what was left out.

A PartModel file (`.xml`) from the JEP30 part data standard may be imported the same way, or with `library.import_part_model`.

- The pin table becomes a symbol. Pin types come from the stated direction and ground marks. Power pins stay unspecified when the file does not settle them. A drawn symbol in the file sets the side and order of the pins.
- The recommended land pattern becomes a footprint when the file gives every pad its place, shape and number.
- Nothing is worked out from package dimensions. The message after the import says what the file does not state.
- When a footprint or symbol name is already taken by different geometry, the import keeps both and the notes name the new library entry. A repeat import of the same file changes nothing.
- The reader was written from the first edition of the schemas and one file of version 5.0.0. Newer schema downloads need a standards-body account and have not been checked here.

## Shared part libraries

Placing a distributor part first looks for a part you made yourself, then in the shared part libraries, then in
the other libraries. A shared part library is a public git repository on github.com or gitlab.com that holds
finished parts: symbol, footprint, 3D sizes, and the parts and layout rules the datasheet asks for around them.
The app starts with [pcbcraft-parts](https://github.com/wdunn001/pcbcraft-parts); its FORMAT.md and STRUCTURE.md
describe the files. **Shared part libraries** in the filter menu of the library list adds and removes libraries.

- A part is found by its part number or by another orderable number of the same part.
- A part marked `generated` was made by a tool and not checked by a person. The dialog says so, and you tick that you
  compared the pins with the datasheet before it can be placed. A part marked `checked` needs no tick.
- The dialog lists the parts it needs around it, and separately what is already inside it.
- When no library has the part but one has another part in the same package, that footprint is offered in the
  footprint list. It is never picked for you.
- The list of parts is read again once a day. With no connection the last list and the parts read before still work.

**Save for a shared library** writes the files of a part you made from its datasheet: a folder in your copy of the
repository, or one archive in the browser. Nothing is sent. Add the folder with a pull request; it is marked
`generated` until a person checks it there.

## The circuit around a part

A part can carry the circuit its datasheet asks for: a current-sense amplifier needs a shunt across its inputs and
a capacitor at its supply. When such a part is placed on the schematic, the dialog lists those parts under **Parts to
place with it**. Required ones are ticked, suggested ones are not. Type your own numbers, such as the largest
current, and the sizes follow; the tooltip of a row shows its formula, and the row names the datasheet page.
**Place** puts the part and the ticked parts on the page, connected to its pins.

The chosen numbers stay with the part, so the checks work out the same sizes later. The checks report:

- a required part that is missing, and one whose value does not fit;
- a part farther from its pin than the datasheet asks;
- sense tracks that carry other connections, or differ in length;
- copper or parts in an area that must stay clear, such as under an antenna.

The checks follow tracks, not filled areas, so a shunt joined to a wide pour is not judged. A part of a shared library
gets its circuit from the open positions of its record. Only a position with one plain size between two pins can be
placed; a range or a sentence stays text. The shunt of an amplifier with a known gain is sized from your current,
the heat you allow and the output voltage.

## Part services

Some services publish symbols, footprints and 3D models and do not let apps fetch them.
The app links to their search for a part number, under the part list and in the Place a distributor part dialog.
You download the archive there with your own account, then import the ZIP:
drop it on the Library tab, or use File, Import.
One import adds the symbol, the footprint and the 3D model, and one undo takes them back.
The app keeps a note of the source with the project library.
If you clicked a service's link before the import, the note names that service and the part number you searched for.
The click counts for one import only; opening another project or closing the placing dialog also forgets it.

| Service | What works | Why |
| --- | --- | --- |
| Component Search Engine (SamacSys) | Search link, archive import | [Supplyframe's terms](https://intelligence.supplyframe.com/terms/) forbid automated agents and data mining. No public interface is documented. |
| SnapMagic | Search link, archive import | [The terms](https://www.snapeda.com/about/terms) forbid automated means. Its interface is granted on request only. |
| Ultra Librarian | Search link, archive import | [Registration](https://app.ultralibrarian.com/Account/Register) shows the end user agreement; downloads need an account. No public interface is documented. |
| LCSC and EasyEDA | Search link only | [EasyEDA's terms](https://easyeda.com/legal) forbid automated downloading. The documented LCSC interface has no drawings. No archive in a form the app reads is offered. |

The import reads current text symbol files, footprint files and STEP models from any folder of the archive.
Older symbol and footprint forms beside them are ignored.
The command is `library.import_part_archive`, with `path` or `data` (base64), and optional `service`, `part_number` and `notice`.

## Your own part servers

The Sources page has a card for Part-DB, InvenTree and a parts database, beside the distributor cards.
Each takes the server's address and an access token, kept like a distributor key.
The address starts with `https://`; `http://` is accepted for this computer and private network addresses only.
Their parts show in the part list under the distributors' rows.

| Card | Address | Interface used |
| --- | --- | --- |
| Part-DB | The server's base address | [Its REST interface](https://docs.part-db.de/api/intro.html), with a read-only token |
| InvenTree | The server's base address | [Its REST interface](https://docs.inventree.org/en/latest/api/) |
| Parts database | The interface root, ending in `v1` | [The HTTP parts library interface](https://dev-docs.kicad.org/en/apis-and-binding/http-libraries/), which a database web service can publish |

A Part-DB or parts database server can name the symbol and footprint of a part.
The Place a distributor part dialog shows those names and fills the footprint search; it fetches no drawing from the server.
The parts database search lists up to 40 categories and filters them on this computer.
In the web app the same cards work, with two conditions that each card states.
The server must allow cross-origin requests from the app's page, including the `Authorization` header.
The address is `https://`, or `http://` on this computer; browsers block plain `http` elsewhere.
The token is sent only to requests under the address you saved, and the page follows no redirects.

## Making a part from its datasheet

When no library holds a distributor part, **Make from datasheet** in the place window opens the
datasheet beside the values a symbol and a footprint need. The desktop app fetches the file from the
part's datasheet link. In the browser, or when the link fails, attach the PDF or drop it on the window.

- Three pages hold the values: **Pins**, **Package** and **Pads**. Each value has the datasheet page it
  came from, and **Show** turns to that page and boxes it.
- A value with no page cannot be saved. A value that is not in the text of its page needs the **I see it**
  tick, because drawings and scans can hold numbers the text does not.
- The checks compare the pieces: every pin is listed once and matches the lead count, the row of leads fits
  the body, the pads reach the leads, no pads overlap, and a pad under the part has a pin row.
- With no recommended pattern in the datasheet, leave **Pads** empty. They are worked out from the lead sizes
  and tolerances by the usual land pattern method.
- **Save part** works only when nothing is open and every compare tick is set. A part with no circuit needs the
  **Pins**, **Package** and **Pads** ticks. A part with a circuit also needs the **Circuit** tick. A later change
  drops the tick of that page.
- Saved parts stay on this computer, or in this browser, and are picked first the next time the same part is placed.

**Read with the assistant** asks about the pins first, then the package sizes and pads, then the circuit as a third
question after the sizes. It uses the
connection chosen in Settings: a service with your own key, or a model on this computer. It works in the
desktop app and in the browser.

- Nothing is sent until you tick **Send datasheet pages to** the named model. The text of up to ten pages goes
  out per question, with pictures of up to four of them when the connection takes pictures. Your design is not sent.
- The pages are picked by their headings, so the same datasheet always gives the same pages.
- The answer only fills in the form. A page number that was not sent is dropped, the checks run on every value
  and every compare tick is still yours to make.
- An answer that was cut off or is not a filled-in form is not used, and the values stay as they were.
- A connected coding agent cannot be used for this yet; it needs a model connection.

The part also gets a 3D body with the datasheet's body size and largest height, and a lead at every pad. The
3D view and the exports that draw part bodies use it. A module is drawn as a small circuit board with a metal
can beside its pads; the outline of that can is worked out from the pads, not read from the datasheet.

Packages covered: SOT with 3 to 8 leads, leads on two or four sides, no-lead packages, two-row through hole
and modules with edge pads. Ball grids, power tabs and connectors are not covered.

The checks and the drawing are in `crates/library/src/part_draft/`, the window in
`crates/ui-egui/src/part_draft.rs`.

### The circuit tab

The **Circuit** tab holds the parts the datasheet asks for around this one and its layout rules. **Read with the
assistant** fills it in after the sizes; **Add support part** adds a row by hand. A row has two ends, each a pin
name or `#` and a name for a point between two support parts, a size or a formula, a page and the words found there.
A row whose words are not on its page needs your tick, a pin the part does not have stops the save, and the tab says
how many rows of an answer could not be used. When the part keeps a circuit, tick **I compared the circuit with the
datasheet** before **Save part** works. **Leave the circuit out** saves the part without one.
