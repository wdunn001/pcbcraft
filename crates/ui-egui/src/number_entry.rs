//! Number boxes in the language's format: the display side and the entry side.
//!
//! Context: egui's `DragValue` lets a formatter and a parser be swapped in, so
//! one helper gives every numeric box the active language's decimal marker
//! on display and one entry rule on input (`,` or `.`, from #661).
//!
//! Local rules: the stored value is always an `f64` in the unit the box
//! already used; only the text changes. Nothing here writes files, G-code or
//! the clipboard; those stay plain C-locale through `pcbcraft_text::numbers::fmt_machine`.
use pcbcraft_text::numbers::{fmt_ui, parse_number};

/// Give a `DragValue` the language's decimal marker and the shared entry rule.
///
/// Shows at most `places` decimals with trailing zeros dropped (`1,6`, not
/// `1,60`). A typed entry that is not a number leaves the old value in place.
///
/// # Rules
/// Display uses [`fmt_ui`]; entry uses [`parse_number`] and accepts both
/// markers in every language. Pass the tag from `Catalog::number_tag`.
///
/// # Dependencies
/// `../../text/src/numbers.rs` for `fmt_ui` and `parse_number`.
///
/// # Do not
/// Use on integer counters, and never on values that are written out.
pub fn localized<'a>(drag: egui::DragValue<'a>, tag: &str, places: usize) -> egui::DragValue<'a> {
    let tag = tag.to_string();
    drag.custom_formatter(move |value, range| {
        let max = places.max(*range.end());
        trim_zeros(&tag, fmt_ui(&tag, value, max), *range.start())
    })
    .custom_parser(|text| parse_box(text).ok())
}

/// [`localized`] with the tag of the language now showing.
///
/// # Rules
/// Same as [`localized`].
/// # Dependencies
/// `../../text/src/lib.rs` (`active_number_tag`).
/// # Do not
/// Cache the result across frames; the language can change.
pub fn localized_active(drag: egui::DragValue<'_>, places: usize) -> egui::DragValue<'_> {
    localized(drag, &pcbcraft_text::active_number_tag(), places)
}

/// Draw a drag box for a length stored in millimetres, labelled in the project unit.
///
/// # Rules
/// `project_unit` is `mm`, `mil` or `inch`. Only `value_mm` is stored; the box shows
/// the converted number and the matching unit suffix.
///
/// # Dependencies
/// - crates/text/src/lib.rs (`length_mm_to_project`, `length_project_to_mm`, `length_unit_suffix`)
///
/// # Do not
/// Keep a separate display copy outside this call.
pub fn length_mm_drag(
    ui: &mut egui::Ui,
    value_mm: &mut f64,
    project_unit: &str,
    places: usize,
    configure: impl FnOnce(egui::DragValue<'_>) -> egui::DragValue<'_>,
) -> egui::Response {
    let suffix = pcbcraft_text::length_unit_suffix(project_unit);
    let mut display = pcbcraft_text::length_mm_to_project(*value_mm, project_unit);
    let response = ui.add(localized_active(
        configure(egui::DragValue::new(&mut display).suffix(suffix)),
        places,
    ));
    if response.changed() {
        *value_mm = pcbcraft_text::length_project_to_mm(display, project_unit);
    }
    response
}

/// Whether Escape ended the edit of the field behind `response` this frame.
///
/// Why: egui ends a drag and drops focus on Escape, so `drag_stopped` and `lost_focus`
/// answer true on that frame, just as they do when the person accepts the value.
///
/// # Rules
/// Ask before committing; when true, drop the draft and issue no command. It holds for
/// that one frame. egui does not resume the drag, so there is nothing to remember.
///
/// # Do not
/// Keep a cancelled flag across frames: it would swallow the next edit.
pub(crate) fn edit_cancelled(ui: &egui::Ui, response: &egui::Response) -> bool {
    // A drag that stops while the button is still down was cancelled, even when a
    // dialog has already taken the Escape key press.
    ui.input(|i| {
        i.key_pressed(egui::Key::Escape) || (response.drag_stopped() && i.pointer.primary_down())
    })
}

/// Read a number typed in a text box, or the plain refusal message.
///
/// # Rules
/// Same entry rule as the drag boxes.
/// # Dependencies
/// `../../text/src/numbers.rs`.
/// # Do not
/// Show the error text anywhere but next to the box it came from.
pub fn parse_box(text: &str) -> Result<f64, String> {
    parse_number(text)
}

/// Drop trailing zeros after the decimal marker, keeping `min` decimals.
fn trim_zeros(tag: &str, text: String, min: usize) -> String {
    let marker = pcbcraft_text::numbers::style(tag).decimal;
    let Some(at) = text.find(marker) else {
        return text;
    };
    let keep_to = at + marker.len_utf8() + min;
    let mut end = text.len();
    while end > keep_to && text.as_bytes()[end - 1] == b'0' {
        end -= 1;
    }
    if end == at + marker.len_utf8() {
        end = at;
    }
    text[..end].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drag_value_shows_a_decimal_comma_in_german_and_a_point_in_english() {
        assert_eq!(trim_zeros("de", fmt_ui("de", 1.6, 3), 0), "1,6");
        assert_eq!(trim_zeros("en", fmt_ui("en", 1.6, 3), 0), "1.6");
        assert_eq!(trim_zeros("de", fmt_ui("de", 2.0, 3), 0), "2");
        assert_eq!(trim_zeros("de", fmt_ui("de", 0.2, 3), 0), "0,2");
        assert_eq!(trim_zeros("de", fmt_ui("de", 1.5, 3), 2), "1,50");
    }

    #[test]
    fn typing_0_comma_2_into_a_converted_box_stores_0_point_2() {
        assert_eq!(parse_box("0,2"), Ok(0.2));
        assert_eq!(parse_box("0.2"), Ok(0.2));
        assert_eq!(parse_box(",2"), Ok(0.2));
    }

    #[test]
    fn a_bad_drag_entry_keeps_the_old_value_and_has_no_on_screen_message() {
        // Drag boxes use the parser path only: None leaves the stored value alone.
        let value = 0.25_f64;
        let typed = parse_box("1,2,3").ok().unwrap_or(value);
        assert_eq!(typed, 0.25, "a refused entry leaves the number alone");
        assert_eq!(
            parse_box("abc").err().as_deref(),
            Some("Type a number such as 0,2")
        );
        assert_eq!(trim_zeros("de", fmt_ui("de", typed, 3), 0), "0,25");
    }

    #[test]
    fn every_numeric_box_in_lib_rs_uses_the_localized_helper() {
        // Integer counters stay plain; every other box goes through the helper.
        const COUNTERS: [&str; 2] = ["&mut self.panel_columns", "&mut self.panel_rows"];
        let source = include_str!("lib.rs");
        let production = source.split("\n#[cfg(test)]").next().unwrap_or(source);
        let mut plain = Vec::new();
        for (at, _) in production.match_indices("egui::DragValue::new(") {
            let before = production[..at].trim_end();
            let rest = &production[at + "egui::DragValue::new(".len()..];
            let arg = rest.split(')').next().unwrap_or("");
            if !before.ends_with("localized_active(") && !COUNTERS.contains(&arg) {
                plain.push(arg.to_string());
            }
        }
        assert!(plain.is_empty(), "boxes not localized: {plain:?}");
    }
}
