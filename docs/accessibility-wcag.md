# WCAG 2.2 Level A and AA map

PCBCraft aims at WCAG 2.2 AA applied through WCAG2ICT. WCAG is written for web
pages. WCAG2ICT says almost every criterion applies to non-web software with
"web page" read as "software". Two criteria are reworded: 1.4.4 Resize Text
(the app offers its own scaling to 200 percent) and 2.4.2 Page Titled (each
window or screen has a title the platform can expose).

WCAG 2.2 has 55 Level A and AA success criteria: 31 at Level A and 24 at Level
AA. Criterion 4.1.1 Parsing was removed in 2.2. Criteria 2.4.12, 2.4.13 and
3.3.9 are Level AAA and are out of scope. Criterion 3.2.6 Consistent Help is
Level A.

The CI rules that already run are listed in [accessibility.md](accessibility.md).
This page maps every A and AA criterion to the desktop window, the browser
build, the canvas, the docks and the dialogs.

Sources: W3C WCAG 2.2 Recommendation and the W3C WCAG2ICT 2.2 Note, retrieved
2026-10-29. Code on `main` was read for this table. Status words:

- **Met**: confirmed from code, tests or the platform default.
- **Gap**: a confirmed miss with an open issue on the fork tracker.
- **Audit**: a test or a person still has to check it.
- **Not applicable**: the app has no such content.
- **Accepted limitation**: the criterion still applies but the toolkit cannot meet it; 1.4.12 only.

`cargo xtask docs check` fails when a Gap row has no issue link, when 1.4.12 is not Accepted limitation, or when any other SC uses Accepted limitation.

The canvas cannot meet 1.1.1 or 2.1.1 in full until objects are exposed (#131)
and keyboard editing lands (#132).

## Success criteria

| Criterion | Level | Status | Applies | Where | How met today | Gap | Issue |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 1.1.1 Non-text Content | A | Gap | Yes | Canvas, docks, dialogs | Canvas buttons Fit, Map, Move, Rotate, Zoom in and Zoom out have names. Kit controls set `widget_info`. | Board and schematic objects are painted and are not in the tree. | [#131](https://github.com/wdunn001/pcbcraft/issues/131) |
| 1.2.1 Audio-only and Video-only (Prerecorded) | A | Not applicable | No | none | No prerecorded audio or video. | none | none |
| 1.2.2 Captions (Prerecorded) | A | Not applicable | No | none | No prerecorded media. | none | none |
| 1.2.3 Audio Description or Media Alternative (Prerecorded) | A | Not applicable | No | none | No prerecorded video. | none | none |
| 1.2.4 Captions (Live) | AA | Not applicable | No | none | No live media. | none | none |
| 1.2.5 Audio Description (Prerecorded) | AA | Not applicable | No | none | No prerecorded video. | none | none |
| 1.3.1 Info and Relationships | A | Gap | Yes | Docks, dialogs, canvas | Named kit controls carry role and name in the AccessKit tree. | Canvas objects and some groups are not in the tree. Combo box names and Tab order are still open. | [#131](https://github.com/wdunn001/pcbcraft/issues/131), [#134](https://github.com/wdunn001/pcbcraft/issues/134) |
| 1.3.2 Meaningful Sequence | A | Audit | Yes | Desktop window, browser build | Reading order follows tree order once a node exists. | Canvas objects are missing from that order. | [#131](https://github.com/wdunn001/pcbcraft/issues/131) |
| 1.3.3 Sensory Characteristics | A | Audit | Yes | Help, tooltips | Tooltip standard asks for plain words. | Help text still needs a pass for "the red button" and "on the left". | [#197](https://github.com/wdunn001/pcbcraft/issues/197) |
| 1.3.4 Orientation | AA | Met | Yes | Desktop window, browser build | The desktop window can be resized. The browser page does not lock orientation. | none | none |
| 1.3.5 Identify Input Purpose | AA | Not applicable | No | none | No user account fields. | none | none |
| 1.4.1 Use of Color | A | Gap | Yes | Canvas, docks | Layers tree and findings also use words. | Layer, net and status identity still lean on colour. The colour-only count is ratcheted. | [#133](https://github.com/wdunn001/pcbcraft/issues/133), [#397](https://github.com/wdunn001/pcbcraft/issues/397) |
| 1.4.2 Audio Control | A | Not applicable | No | none | No audio. | none | none |
| 1.4.3 Contrast (Minimum) | AA | Audit | Yes | Desktop window, browser build | Theme token pairs are checked at 4.5:1 for text and 3:1 for large text. The exemption list is empty. | Canvas colours still need the contrast issue. | [#193](https://github.com/wdunn001/pcbcraft/issues/193) |
| 1.4.4 Resize Text | AA | Met | Yes | Desktop window, browser build | Settings scale the interface from 75 to 200 percent. Keyboard zoom keys change the same scale. | #40 is still open. | [#40](https://github.com/wdunn001/pcbcraft/issues/40) |
| 1.4.5 Images of Text | AA | Met | Yes | Canvas, docks | Labels are real text. The canvas draws vector text. | none | none |
| 1.4.10 Reflow | AA | Gap | Yes | Docks, dialogs, browser build | The board canvas is a two-dimensional view, which the criterion exempts. | Docks and dialogs still need a 320 point width audit. | [#217](https://github.com/wdunn001/pcbcraft/issues/217) |
| 1.4.11 Non-text Contrast | AA | Audit | Yes | Focus ring, icons, canvas | Theme parts are checked at 3:1. A 2 point focus ring is painted. | Focus ring, icons and canvas selection still need the contrast issue on every theme. | [#193](https://github.com/wdunn001/pcbcraft/issues/193) |
| 1.4.12 Text Spacing | AA | Accepted limitation | Yes | Desktop window, browser build | The toolkit draws its own line and letter spacing. | No user override for line height or letter spacing. Revisit at a text engine change. | none |
| 1.4.13 Content on Hover or Focus | AA | Audit | Yes | Tooltips | Every control has a tooltip. | Hoverable, dismissible and persistent tooltip behaviour still needs a test. | [#197](https://github.com/wdunn001/pcbcraft/issues/197), [#198](https://github.com/wdunn001/pcbcraft/issues/198) |
| 2.1.1 Keyboard | A | Gap | Yes | Desktop window, canvas | Shortcuts exist for tools and file actions. Tab reaches named controls. On the Layout tab a keyboard cursor routes pad to pad and arrows move the selected part. | Adding track corners and editing the schematic canvas without a pointer are still missing. | [#132](https://github.com/wdunn001/pcbcraft/issues/132) |
| 2.1.2 No Keyboard Trap | A | Audit | Yes | Dialogs, text boxes | The accessibility gate fails on a Tab trap. | Dialogs still need a person to leave them with Tab or Esc. | [#134](https://github.com/wdunn001/pcbcraft/issues/134) |
| 2.1.4 Character Key Shortcuts | A | Audit | Yes | Desktop window, browser build | Settings can remap or clear a shortcut. Menus pause single-key tools. | A dedicated off switch for letter shortcuts is still open. | [#218](https://github.com/wdunn001/pcbcraft/issues/218) |
| 2.2.1 Timing Adjustable | A | Audit | Yes | Status line | No session time limit. | Status message auto-dismiss still needs a check. | [#194](https://github.com/wdunn001/pcbcraft/issues/194) |
| 2.2.2 Pause, Stop, Hide | A | Audit | Yes | Spinners, canvas motion | Reduce motion sets animation time to zero. The browser loading view honours the OS reduce-motion setting. | Remaining motion on auto-updating panels still needs a check. | [#194](https://github.com/wdunn001/pcbcraft/issues/194) |
| 2.3.1 Three Flashes or Below Threshold | A | Met | Yes | Desktop window, browser build | No flashing content. | none | none |
| 2.4.1 Bypass Blocks | A | Met | Judgement | Desktop window, browser build | Menus, Ctrl+K command search and shortcuts skip repeated chrome. WCAG2ICT leaves a single app as a judgement. | none | none |
| 2.4.2 Page Titled | A | Audit | Yes | Desktop window, browser build, dialogs | The native window title is PCBCraft. The browser page title is PCBCraft. | Dialog titles still need a pass. | [#40](https://github.com/wdunn001/pcbcraft/issues/40) |
| 2.4.3 Focus Order | A | Gap | Yes | Docks, dialogs | Tab order follows creation order. The gate counts mismatches against reading order. | Focus-order counts are still above zero. | [#134](https://github.com/wdunn001/pcbcraft/issues/134), [#397](https://github.com/wdunn001/pcbcraft/issues/397) |
| 2.4.4 Link Purpose (In Context) | A | Audit | Yes | Help | Help and About use named actions. | Link-like labels in help still need a pass. | [#197](https://github.com/wdunn001/pcbcraft/issues/197) |
| 2.4.5 Multiple Ways | AA | Met | Judgement | Desktop window, browser build | Tabs, menus, the Layers tree and command search reach the same work. | none | none |
| 2.4.6 Headings and Labels | AA | Audit | Yes | Docks, dialogs | Kit fields take a name. The accessible-name exemption list is empty. | Combo boxes and remaining field labels still need #134. | [#134](https://github.com/wdunn001/pcbcraft/issues/134) |
| 2.4.7 Focus Visible | AA | Audit | Yes | Desktop window, browser build | A 2 point ring is painted on the focused control. | The ring still needs a contrast check on every theme. | [#193](https://github.com/wdunn001/pcbcraft/issues/193) |
| 2.4.11 Focus Not Obscured (Minimum) | AA | Audit | Yes | Docks, floating windows, canvas overlays, dialogs, status messages | `tabbing_through_the_docks_never_leaves_focus_under_a_floating_window` in `crates/ui-egui/src/e2e/workbench.rs` tabs Schematic, Layout, Rules, Checks and Settings with a part selected, including Layout with the command console open; five probe points on each focused control must sit on its layer, not under a higher one. | Toasts and every dialog are not in the walk yet. | [#219](https://github.com/wdunn001/pcbcraft/issues/219) |
| 2.5.1 Pointer Gestures | A | Gap | Yes | Canvas | Zoom in, Zoom out and Fit are single-pointer buttons. | Pinch and multi-finger canvas gestures still need a full single-pointer path. | [#132](https://github.com/wdunn001/pcbcraft/issues/132) |
| 2.5.2 Pointer Cancellation | A | Gap | Yes | Canvas, docks | Escape cancels a canvas press in some edit paths. | Actions must fire on release, and a drag must cancel with Esc. | [#220](https://github.com/wdunn001/pcbcraft/issues/220) |
| 2.5.3 Label in Name | A | Audit | Yes | Named controls | Visible text is the accessible name for labelled kit controls. | Remaining custom widgets still need the name pass. | [#134](https://github.com/wdunn001/pcbcraft/issues/134), [#216](https://github.com/wdunn001/pcbcraft/issues/216) |
| 2.5.4 Motion Actuation | A | Not applicable | No | none | No motion sensors. | none | none |
| 2.5.7 Dragging Movements | AA | Audit | Yes | Canvas, docks | Library place, dock resize and many canvas drags have a click path. See the table below. | Canvas drags without a click path remain open. | [#221](https://github.com/wdunn001/pcbcraft/issues/221), [#132](https://github.com/wdunn001/pcbcraft/issues/132), [#178](https://github.com/wdunn001/pcbcraft/issues/178) |
| 2.5.8 Target Size (Minimum) | AA | Audit | Yes | Docks, dialogs, canvas buttons | `interact_size` is 28 by 28. Compact buttons and fields use a 24 point minimum. The size exemption list is empty. | Canvas handles that stay small still belong to #194. | [#194](https://github.com/wdunn001/pcbcraft/issues/194) |
| 3.1.1 Language of Page | A | Met | Yes | Desktop window, browser build | The browser page language is English. The app language defaults to the system setting and can be changed. | Catalog work is still open. | [#46](https://github.com/wdunn001/pcbcraft/issues/46) |
| 3.1.2 Language of Parts | AA | Not applicable | No | none | No mixed-language screen. | none | none |
| 3.2.1 On Focus | A | Audit | Yes | Docks, dialogs | Focus moves the ring. It does not run a command. | Still needs a person to confirm every dialog. | [#134](https://github.com/wdunn001/pcbcraft/issues/134) |
| 3.2.2 On Input | A | Audit | Yes | Combo boxes, fields | Changing a field edits a value. Commands run from buttons. | Combo boxes still need the name and Tab pass. | [#134](https://github.com/wdunn001/pcbcraft/issues/134) |
| 3.2.3 Consistent Navigation | AA | Met | Judgement | Desktop window, browser build | File, Edit, View and Help stay in the same order. Tabs stay in the same bar. | none | none |
| 3.2.4 Consistent Identification | AA | Audit | Yes | Icons, names, tooltips | The same canvas action keeps the same name. | Icon audit and tooltip standard are still open. | [#377](https://github.com/wdunn001/pcbcraft/issues/377), [#197](https://github.com/wdunn001/pcbcraft/issues/197) |
| 3.2.6 Consistent Help | A | Met | Yes | Help menu | Help is a top-level menu on every screen the accessibility walk opens. | Help content still follows the tooltip standard. | [#197](https://github.com/wdunn001/pcbcraft/issues/197) |
| 3.3.1 Error Identification | A | Audit | Yes | Checks, dialogs | Refusals are shown as text on the status line and in Checks. | Colour-only status is still ratcheted. | [#197](https://github.com/wdunn001/pcbcraft/issues/197), [#397](https://github.com/wdunn001/pcbcraft/issues/397) |
| 3.3.2 Labels or Instructions | A | Audit | Yes | Fields, dialogs | Fields take a visible label or a named control. | Same pass as 2.4.6. | [#134](https://github.com/wdunn001/pcbcraft/issues/134) |
| 3.3.3 Error Suggestion | AA | Audit | Yes | Checks, status line | Refusal text often states the fix. | Tooltip and refusal wording still need the content standard. | [#197](https://github.com/wdunn001/pcbcraft/issues/197) |
| 3.3.4 Error Prevention (Legal, Financial, Data) | AA | Met | Yes | Save, export, edits | Edits are undoable. Save and export ask for a path. | none | none |
| 3.3.7 Redundant Entry | A | Audit | Yes | Wizards | none confirmed | The design setup wizard must not ask for the same value twice. | [#376](https://github.com/wdunn001/pcbcraft/issues/376) |
| 3.3.8 Accessible Authentication (Minimum) | AA | Audit | Yes | Key entry | Password fields hide characters. Paste is a platform default. | Distributor and assistant key entry must keep paste and must not use a memory test. | [#181](https://github.com/wdunn001/pcbcraft/issues/181) |
| 4.1.2 Name, Role, Value | A | Gap | Yes | Desktop window, browser build, canvas buttons | AccessKit is compiled in. The e2e walk fails on an unnamed interactive node. Canvas icon buttons have names. | Canvas objects still have no name or role. | [#131](https://github.com/wdunn001/pcbcraft/issues/131), [#216](https://github.com/wdunn001/pcbcraft/issues/216) |
| 4.1.3 Status Messages | AA | Met | Yes | Status line, tours, browser loading view | The status line is a polite live region. Tour counters use the same live role. The browser loading view uses `role="status"`. | none | none |

Every Gap row names an open issue.

## 2.5.7 Dragging alternatives

WCAG 2.5.7 asks for a single-pointer alternative to each dragging movement that
is essential. This table lists the drags called out in the #192 gap list that
this issue covers. Workbench docking of the main tabs is tracked in [#203](https://github.com/wdunn001/pcbcraft/issues/203).

| Drag | Where | Single-pointer alternative |
| --- | --- | --- |
| Library card onto schematic or board | Library left aside | **Place** on the card, then click the drawing; or **Place on schematic** / **Place on board** in the card menu |
| Left or right dock width | Aside inner edge | Edit > Preferences > Appearance > Side docks: width in points, or **Wider left** / **Narrower left** / **Wider right** / **Narrower right** |
| Move a part on the sheet | Schematic or board canvas | **Move** tool (toolbar or handle on the selection): select the part, arm Move, click the destination |
| Resize a schematic symbol body | Schematic canvas handle | Properties: body width and height fields |
| Pan the drawing | Canvas | Hold **Space** and drag, middle-drag, the scroll wheel (zoom), and the canvas **Fit** control |

## Desktop equivalents

WCAG talks about browsers. The desktop app uses these platform equivalents.

- **Screen reader.** The desktop build compiles the AccessKit adapter. Narrator on Windows and VoiceOver on macOS can read named controls. Linux screen reader support is not claimed. Nothing is sent until a screen reader asks. Headless tests turn AccessKit on and read `FullOutput.platform_output.accesskit_update`.
- **High contrast, reduced motion, text scale.** egui does not read those OS settings by itself. For a new profile the app reads Linux `enable-animations` through gsettings, macOS `reduceMotion` through defaults, and on Windows the client-area animation bit of `UserPreferencesMask` through reg query. The browser build follows `prefers-reduced-motion`. Reduce motion and a high-contrast theme are switches in Edit > Preferences > Appearance, and the interface scales from 75 to 200 percent.
- **Keyboard focus.** egui keeps focus. The app paints a ring on the focused control. Dialogs that already call `request_focus` keep that call. The workbench tab walk in `crates/ui-egui/src/e2e/workbench.rs` checks that focus is not fully hidden under a higher layer.

## Browser build

The browser page is one canvas plus a loading view. The page title is PCBCraft.
The page language is English. The viewport is not locked. The loading view is a
polite live region, and its spinner stops when the browser asks for reduced
motion.

The shared UI crate is the same as the desktop. eframe on the web has an
experimental built-in screen reader that must be switched on at run time. This
audit did not turn that reader on in a live browser session. Headless tests of
the shared crate walk the same AccessKit tree the desktop adapter publishes.

What was reviewed for this page:

- Native: the desktop sample was built and captured. The window showed File,
  Edit, View and Help, the six main tabs, named canvas zoom controls, the
  Layers tree with names beside colour, and a status line with Ready, error
  count and warning count. AccessKit feature flags, interface scale, target
  size, contrast tokens, reduce motion and the status live region were read
  in code.
- Browser: `apps/pcbcraft-web` checked for wasm32. The page markup was read
  for title, language, viewport, loading status and reduce-motion CSS. The
  wasm bundle smoke needs the trunk tool, which this review did not run.

A live Narrator, VoiceOver or browser screen reader session was not run for
this document.

## Honest limit

The app may say it aims at WCAG 2.2 AA applied through WCAG2ICT. It may not say
it conforms until the Gap rows close, the Audit rows are tested, and canvas
objects are in the tree.
