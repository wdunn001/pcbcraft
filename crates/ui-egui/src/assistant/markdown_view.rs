//! A reply of the assistant drawn from its Markdown: headings, lists, quotes, code with a Copy
//! button, bold, italic and links.
//!
//! Adapted from SolidCraft (MIT OR Apache-2.0), commit 32558d0a:
//! `crates/ui-egui/src/agent_chat/markdown_view.rs`.
//!
//! Rules: the parsed blocks are kept per reply and parsed again only when its text changes, so a
//! long reply does not cost time in each frame. A link shows the computer it goes to.
//! Dependencies: `crates/assistant/src/markdown.rs` reads the text.

use super::text;
use crate::fonts::{self, Role};
use crate::theme;
use crate::ui_kit::button::{self, Size};
use egui::text::{LayoutJob, TextFormat};
use pcbcraft_assistant::markdown::{self, Block, Span};
use std::hash::{Hash, Hasher};
use std::sync::Arc;

/// The parsed blocks of `source`, kept under `slot` until the text changes.
fn blocks(ctx: &egui::Context, slot: usize, source: &str) -> Arc<Vec<Block>> {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    source.hash(&mut hasher);
    let key = hasher.finish();
    let id = egui::Id::new(("assistant-markdown", slot));
    if let Some((kept, blocks)) = ctx.data(|d| d.get_temp::<(u64, Arc<Vec<Block>>)>(id))
        && kept == key
    {
        return blocks;
    }
    let parsed = Arc::new(markdown::parse(source));
    ctx.data_mut(|d| d.insert_temp(id, (key, Arc::clone(&parsed))));
    parsed
}

fn job(ui: &egui::Ui, spans: &[Span], colour: egui::Color32) -> LayoutJob {
    let t = theme::tokens(ui.ctx());
    let mut job = LayoutJob::default();
    job.wrap.max_width = ui.available_width();
    for span in spans {
        let plain = TextFormat {
            font_id: Role::Body.font(),
            color: colour,
            ..Default::default()
        };
        let (words, format) = match span {
            Span::Text(words) => (words, plain),
            Span::Bold(words) => (
                words,
                TextFormat {
                    font_id: Role::Strong.font(),
                    ..plain
                },
            ),
            Span::Italic(words) => (
                words,
                TextFormat {
                    italics: true,
                    ..plain
                },
            ),
            Span::Code(words) => (
                words,
                TextFormat {
                    font_id: Role::Mono.font(),
                    background: t.raised,
                    ..plain
                },
            ),
            Span::Link { label, .. } => (
                label,
                TextFormat {
                    underline: egui::Stroke::new(1.0, colour),
                    ..plain
                },
            ),
        };
        job.append(words, 0.0, format);
    }
    job
}

/// The computer a web address names: `example.com` for `https://example.com/a?b`.
fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    rest.split(['/', '?', '#']).next().unwrap_or(rest)
}

/// A paragraph, then its links as buttons (one laid-out text cannot be pressed in parts).
fn spans(ui: &mut egui::Ui, spans: &[Span], colour: egui::Color32) {
    ui.add(
        egui::Label::new(job(ui, spans, colour))
            .selectable(true)
            .wrap(),
    );
    if !spans.iter().any(|s| matches!(s, Span::Link { .. })) {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        for span in spans {
            if let Span::Link { label, url } = span {
                ui.hyperlink_to(fonts::caption(host(url)), url)
                    .on_hover_text(super::text::link_tip(label, url));
            }
        }
    });
}

/// Draw `source` as Markdown. `slot` is the reply's place in the conversation.
pub(super) fn show(ui: &mut egui::Ui, slot: usize, source: &str) {
    let t = theme::tokens(ui.ctx());
    for (n, block) in blocks(ui.ctx(), slot, source).iter().enumerate() {
        match block {
            Block::Paragraph(words) => spans(ui, words, t.text),
            Block::Heading { level, spans } => {
                let words = markdown::plain(spans);
                let words = if *level <= 2 {
                    fonts::title(words)
                } else {
                    fonts::strong(words)
                };
                ui.add(
                    egui::Label::new(words.color(t.text))
                        .selectable(true)
                        .wrap(),
                );
            }
            Block::Code { text: code, .. } => {
                ui.push_id((slot, n), |ui| {
                    egui::Frame::new()
                        .fill(t.raised)
                        .corner_radius(4)
                        .inner_margin(8)
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.add(
                                egui::Label::new(fonts::mono(code).color(t.text))
                                    .selectable(true)
                                    .wrap(),
                            );
                            if button::ghost_button(
                                ui,
                                None,
                                &text::copy(),
                                &text::copy_code_tip(),
                                Size::Small,
                                true,
                            )
                            .clicked()
                            {
                                ui.ctx().copy_text(code.clone());
                            }
                        });
                });
            }
            Block::List {
                ordered,
                start,
                items,
            } => {
                for (at, item) in (0u64..).zip(items) {
                    ui.horizontal_top(|ui| {
                        let mark = if *ordered {
                            format!("{}.", start.saturating_add(at))
                        } else {
                            "\u{2022}".to_string()
                        };
                        ui.label(fonts::text(Role::Body, mark).color(t.muted));
                        ui.vertical(|ui| spans(ui, item, t.text));
                    });
                }
            }
            Block::Quote(words) => {
                ui.indent(("assistant-quote", slot, n), |ui| spans(ui, words, t.muted));
            }
            Block::Pre(rows) => {
                egui::ScrollArea::horizontal()
                    .id_salt(("assistant-table", slot, n))
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(fonts::mono(rows).color(t.text))
                                .selectable(true)
                                .extend(),
                        );
                    });
            }
            Block::Rule => {
                ui.separator();
            }
        }
        ui.add_space(4.0);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_link_names_the_computer_it_goes_to() {
        assert_eq!(super::host("https://example.com/a?b#c"), "example.com");
        assert_eq!(super::host("http://localhost:8080/x"), "localhost:8080");
    }
}
