//! Mixed-direction labels: catalog templates split at placeholders so Latin values
//! stay readable inside a right-to-left sentence.
//!
//! Context: egui lays out right-to-left runs but does not reorder mixed strings, so
//! a net name inside an RTL sentence needs separate segments (issue #231).
//!
//! # Rules
//! Display-only labels; never use on editable fields.
//!
//! # Dependencies
//! - `crates/text/src/lib.rs` for [`pcbcraft_text::Catalog`] and [`pcbcraft_text::placeholders`]
//!
//! # Do not
//! - Merge placeholder values back into one string for RTL languages.
use egui::{Align, Layout, Ui};
use pcbcraft_text::{Catalog, Direction};

/// One piece of a catalog template after splitting on `{name}` placeholders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Segment {
    /// Literal text from the template.
    Text(String),
    /// A placeholder name such as `name` from `{name}`.
    Placeholder(String),
}

/// Split `template` into literal text and placeholder segments in template order.
///
/// Only placeholders made of ASCII letters, digits and `_` are recognized, matching
/// [`pcbcraft_text::placeholders`].
pub fn segments(template: &str) -> Vec<Segment> {
    let mut out = Vec::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        let before = &rest[..open];
        if !before.is_empty() {
            out.push(Segment::Text(before.to_owned()));
        }
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else {
            if !rest.is_empty() {
                out.push(Segment::Text(rest.to_owned()));
            }
            return out;
        };
        let name = &after[..close];
        if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
            out.push(Segment::Text(rest[..open + 1 + close + 1].to_owned()));
        } else {
            out.push(Segment::Placeholder(name.to_owned()));
        }
        rest = &after[close + 1..];
    }
    if !rest.is_empty() {
        out.push(Segment::Text(rest.to_owned()));
    }
    out
}

/// Lay out the catalog message for `key` using `args` for placeholders.
///
/// Under a left-to-right language the segments run left to right in template order.
/// Under right to left the segment order is reversed, and each placeholder value is
/// drawn in a left-to-right layout so names and numbers stay in reading order.
/// Each segment is drawn through `rich` so callers can set size and colour.
pub fn show_styled(
    ui: &mut Ui,
    catalog: &Catalog,
    key: &str,
    args: &[(&str, &str)],
    mut rich: impl FnMut(&str) -> egui::RichText,
) {
    let template = catalog.get(key);
    let mut parts = segments(&template);
    if catalog.direction() == Direction::Rtl {
        parts.reverse();
    }
    ui.horizontal(|ui| {
        for part in parts {
            match part {
                Segment::Text(text) => {
                    ui.label(rich(&text));
                }
                Segment::Placeholder(name) => {
                    let value = args
                        .iter()
                        .find(|(n, _)| *n == name)
                        .map(|(_, v)| *v)
                        .unwrap_or("");
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.label(rich(value));
                    });
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_kit::testing::{context, frame};
    use pcbcraft_text::FIXTURE_RTL_TAG;
    use std::sync::Arc;

    fn painted_text(out: &egui::FullOutput) -> Vec<(f32, String)> {
        let mut seen = Vec::new();
        for shape in &out.shapes {
            if let egui::Shape::Text(t) = &shape.shape {
                seen.push((t.pos.x, t.galley.text().to_owned()));
            }
        }
        seen.sort_by(|a, b| a.0.total_cmp(&b.0));
        seen
    }

    #[test]
    fn a_template_splits_into_text_and_placeholder_segments_in_order() {
        assert_eq!(
            segments("Net {name} ties {count} pads"),
            vec![
                Segment::Text("Net ".to_owned()),
                Segment::Placeholder("name".to_owned()),
                Segment::Text(" ties ".to_owned()),
                Segment::Placeholder("count".to_owned()),
                Segment::Text(" pads".to_owned()),
            ]
        );
        assert_eq!(segments("plain"), vec![Segment::Text("plain".to_owned())]);
        assert_eq!(segments(""), Vec::<Segment>::new());
    }

    #[test]
    fn under_rtl_the_segments_are_placed_right_to_left_and_each_value_stays_left_to_right()
    -> Result<(), String> {
        let catalog = Arc::new(Catalog::for_language(FIXTURE_RTL_TAG));
        assert_eq!(catalog.direction(), Direction::Rtl);
        let ctx = context(true);
        pcbcraft_text::activate(&catalog);
        let mut lines = Vec::new();
        for _ in 0..2 {
            let out = frame(&ctx, vec![], |ui| {
                show_styled(
                    ui,
                    &catalog,
                    "mixed_line.net_sentence",
                    &[("name", "NET_VCC")],
                    |text| egui::RichText::new(text),
                );
            });
            lines = painted_text(&out);
            if lines.len() >= 3 {
                break;
            }
        }
        if lines.len() < 3 {
            return Err(format!("expected three text pieces, got {lines:?}"));
        }
        let left = &lines[0].1;
        let mid = &lines[1].1;
        let right = &lines[2].1;
        assert!(
            left.contains("teN"),
            "the leftmost segment is the first template piece reversed: {left:?}"
        );
        assert_eq!(mid, "NET_VCC", "the net name sits in the middle");
        assert!(
            right.contains("ereh"),
            "the rightmost segment ends the RTL sentence: {right:?}"
        );
        assert!(
            lines[2].0 > lines[0].0 + 4.0,
            "segments spread sideways: {lines:?}"
        );
        Ok(())
    }
}
