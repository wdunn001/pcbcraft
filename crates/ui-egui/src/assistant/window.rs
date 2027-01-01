//! The assistant in a window of its own, and the way back to the side panel.
//!
//! Rules: the choice, the place and the size are kept in the preferences. The place is read back
//! only from a real window: the browser and the stories draw it inside the app.
//! Dependencies: `pane.rs` draws the conversation in either place.

use super::{pane, text};
use crate::App;
use crate::a11y::Named;

/// Where the window was last: left, top, width, height.
pub(crate) type Place = [f32; 4];

/// Size of the window the first time.
const FIRST_SIZE: [f32; 2] = [460.0, 720.0];
const LEAST_SIZE: [f32; 2] = [340.0, 420.0];

/// The window as it opens at `place`.
fn builder(place: Option<Place>) -> egui::ViewportBuilder {
    let size = place.map_or(FIRST_SIZE, |[_, _, width, height]| [width, height]);
    let window = egui::ViewportBuilder::default()
        .with_title(text::window_title())
        .with_min_inner_size(LEAST_SIZE)
        .with_inner_size(size);
    match place {
        Some([left, top, ..]) => window.with_position([left, top]),
        None => window,
    }
}

impl App {
    /// Move the conversation to its own window, or back to the side panel.
    pub(crate) fn assistant_set_window(&mut self, open: bool) {
        self.preferences.assistant_window = open;
        // The window keeps the place it opened at as its request; moving it is up to the user.
        self.assistant.window_from = self.preferences.assistant_window_place;
        self.assistant.pane = None;
        if !open {
            self.preferences.aside_lower_tab = 1;
        }
    }

    /// Once per frame: draw the assistant's own window while it is open.
    pub(crate) fn assistant_window_frame(&mut self, ctx: &egui::Context) {
        if !self.preferences.assistant_window || !super::shown(self) {
            return;
        }
        if self.assistant.window_from.is_none() {
            self.assistant.window_from = self.preferences.assistant_window_place;
        }
        let close = ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("assistant-window"),
            builder(self.assistant.window_from),
            |ui, class| {
                if class == egui::ViewportClass::EmbeddedWindow {
                    ui.set_min_size(LEAST_SIZE.into());
                    pane::show(self, ui);
                    return false;
                }
                egui::CentralPanel::default()
                    .frame(
                        egui::Frame::new()
                            .fill(self.surface())
                            .inner_margin(crate::theme::aside_margin()),
                    )
                    .show(ui, |ui| pane::show(self, ui));
                // Its place is measured in its own window, so nothing else may compare with it.
                self.assistant.pane = None;
                let (place, close) = ui.input(|i| {
                    let window = i.viewport();
                    let place = window.inner_rect.map(|inner| {
                        let corner = window.outer_rect.unwrap_or(inner).min;
                        [corner.x, corner.y, inner.width(), inner.height()]
                    });
                    (place, window.close_requested())
                });
                if place.is_some() {
                    self.preferences.assistant_window_place = place;
                }
                close
            },
        );
        if close {
            self.assistant_set_window(false);
        }
    }

    /// What the side panel shows while the conversation is in its own window.
    pub(crate) fn assistant_elsewhere(&mut self, ui: &mut egui::Ui) {
        ui.add(egui::Label::new(text::window_elsewhere()).wrap());
        ui.add_space(6.0);
        if ui
            .button(text::window_back())
            .on_hover_text(text::window_back_tip())
            .clicked()
        {
            self.assistant_set_window(false);
        }
    }
}

/// The header button that moves the conversation.
pub(super) fn button(app: &mut App, ui: &mut egui::Ui) {
    let open = app.preferences.assistant_window;
    let (word, tip) = if open {
        (text::window_back(), text::window_back_tip())
    } else {
        (text::window_out(), text::window_out_tip())
    };
    if ui.button(&word).named(&word).on_hover_text(tip).clicked() {
        app.assistant_set_window(!open);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_opens_at_its_last_place_and_size() {
        let again = builder(Some([40.0, 60.0, 500.0, 800.0]));
        assert_eq!(again.position, Some(egui::pos2(40.0, 60.0)));
        assert_eq!(again.inner_size, Some(egui::vec2(500.0, 800.0)));
        let first = builder(None);
        assert_eq!(first.position, None);
        assert_eq!(first.inner_size, Some(FIRST_SIZE.into()));
    }
}
