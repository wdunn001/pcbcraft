# Localization checks

`cargo xtask i18n` is the CI job **Localization**. The catalog is `crates/text/strings/`:
`en.json` is the English base catalog (a flat JSON object mapping each key to its text), and
`de.txt`, `es.txt`, `fr.txt`, `ja.txt` and `pt-BR.txt` override it as `key = value` text files. Undefined keys and
literals inside converted functions are caught by `cargo xtask strings check` (job "UI strings
are in the catalog"); this check adds the rest. Job wiring: [ci.md](ci.md).

This setup ships English only as a JSON catalog for now. To add a later language catalog, copy
the English keys from `crates/text/strings/en.json`, change only the values, and keep all
`{placeholder}` names and plural suffix keys (such as `.one` and `.other`) intact.

## Missing translations

A language file may lack keys. The app shows the English text for each one, and `cargo xtask i18n`
lists them by language (also in the CI job summary) without failing. This holds for every language
but English. A language file still fails `cargo xtask strings check` when it has a key English does
not have, a line that does not parse, or changed `{placeholder}` names.

## What it enforces

| Rule | Counted per | Fix a failure by |
| --- | --- | --- |
| Placeholder parity: each `{name}` and how often it appears matches `en.json` | key, always fatal | Copy the placeholders from English |
| Unused keys: nothing in the code refers to the key | catalog (`unused`) | Delete the key or use it |
| Hard-coded text: a string literal passed to a label, button, heading, tooltip or `RichText` | file (`literals`) | Add a key and call `t!("key")` |
| Joined fragments: two lookups in one `format!` or added with `+` | file (`concatenation`) | Make one key with `{placeholders}` |
| Pseudo-locale `en-XA` (accented, 40% longer) at 1280 and 320 points: text clipped with no ellipsis, controls leaving the window | screen and width, `crates/ui-egui/src/e2e/pseudo-ratchet.txt` | Wrap or elide the text; let the row wrap |
| Every character in every locale file has a glyph in the loaded fonts | always fatal | Add a fallback font in `crates/ui-egui/src/fonts.rs` |

Unused keys, hard-coded text and joined fragments are counts in `crates/text/strings/i18n-ratchet.txt`. They can only shrink: a
count above the file fails, and a count below it fails until the file is lowered. `cargo xtask i18n
--write` prints the current lines. The pseudo-locale builder is `crates/text/src/pseudo.rs`.

## Reported only

Plural rules beyond one and other, and number, unit and date formatting per locale have no check.
The right-to-left shell layout (docks, menus and inspector rows, not the canvases) is covered by the pseudo RTL stories in `crates/ui-egui/src/e2e/layout.rs`. Bidirectional text reordering is unchecked. Each gap has an open issue.

Run it locally with `cargo xtask i18n`.
