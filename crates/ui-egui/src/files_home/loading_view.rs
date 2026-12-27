//! Full-area loading view shown while a project opens.
//!
//! Context: ticket #622. A centred column with a spinner, a progress bar and one
//! plain status line. The view takes a zero-based step index and a total step count
//! and draws from them; the background step work lives in a separate issue.
//!
//! Local rules:
//! - Every string comes from `crates/text/strings/en.json` under `open.loading.*`.
//! - Colours and spacing come from `theme`; text styles come from `fonts`.
//! - The container carries an accessible name and the status line is announced
//!   politely to screen readers via `a11y::announce_status`.
//!
//! # Dependencies
//! - crates/ui-egui/src/a11y.rs (`Named`, `announce_status`)
//! - crates/ui-egui/src/fonts.rs (`Role`, `text`)
//! - crates/ui-egui/src/theme.rs (`SPACE`, `tokens`)
//!
//! # Do not
//! - Start or drive file I/O from here; this module only draws from `(step, count)`.

use crate::a11y::{self, Named};
use crate::fonts;
use crate::theme;
use pcbcraft_text::t;

/// Diameter of the loading spinner in points.
const SPINNER_SIZE: f32 = 28.0;
/// Width of the progress bar in points.
const BAR_WIDTH: f32 = 260.0;
/// Approximate height of the stacked spinner, bar and status line for vertical centering.
const CONTENT_HEIGHT: f32 = 76.0;

/// Fraction of finished steps in `0.0..=1.0`, or `0.0` when `count` is zero.
pub(super) fn progress_value(step: usize, count: usize) -> f32 {
    if count == 0 {
        return 0.0;
    }
    (step as f32 / count as f32).clamp(0.0, 1.0)
}

/// Plain status line for `step` in order: Reading the file, Building the design,
/// Preparing the board, Drawing.
pub(super) fn status_line(step: usize) -> String {
    match step {
        0 => t!("open.loading.step.reading"),
        1 => t!("open.loading.step.building"),
        2 => t!("open.loading.step.preparing"),
        _ => t!("open.loading.step.drawing"),
    }
}

/// Draw the full-area loading view for `step` out of `count` total steps.
pub(super) fn show(ui: &mut egui::Ui, step: usize, count: usize) {
    let ctx = ui.ctx().clone();
    let tokens = theme::tokens(&ctx);
    let available = ui.available_size();
    let progress = progress_value(step, count);
    let status = status_line(step);
    let bar_width = BAR_WIDTH.min((available.x - theme::SPACE[4] * 2.0).max(80.0));

    let scope = ui.scope_builder(egui::UiBuilder::new(), |ui| {
        ui.allocate_ui_with_layout(
            available,
            egui::Layout::top_down(egui::Align::Center),
            |ui| {
                let top_pad = ((available.y - CONTENT_HEIGHT) * 0.5).max(theme::SPACE[4]);
                ui.add_space(top_pad);
                ui.add(egui::Spinner::new().size(SPINNER_SIZE).color(tokens.copper));
                ui.add_space(theme::SPACE[2]);
                let bar_resp = ui.add(
                    egui::ProgressBar::new(progress)
                        .desired_width(bar_width)
                        .fill(tokens.copper),
                );
                let bar_resp = ui.interact(bar_resp.rect, bar_resp.id, egui::Sense::hover());
                ctx.accesskit_node_builder(bar_resp.id, |node| {
                    node.set_role(egui::accesskit::Role::ProgressIndicator);
                    node.set_min_numeric_value(0.0);
                    node.set_max_numeric_value(1.0);
                    node.set_numeric_value(f64::from(progress));
                    node.set_label(status.clone());
                });
                ui.add_space(theme::SPACE[1]);
                let status_resp =
                    ui.label(fonts::text(fonts::Role::Body, &status).color(tokens.muted));
                a11y::announce_status(&ctx, &status_resp, &status);
            },
        );
    });
    let _ = scope.response.named(&t!("open.loading.name"));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loading_view_steps_through_all_four_states() -> Result<(), String> {
        let expected = [
            (0.0_f32, "Reading the file"),
            (0.25_f32, "Building the design"),
            (0.5_f32, "Preparing the board"),
            (0.75_f32, "Drawing"),
        ];
        assert_eq!(progress_value(0, 0), 0.0);

        let ctx = egui::Context::default();
        ctx.enable_accesskit();

        for (step, (expected_value, expected_line)) in expected.iter().enumerate() {
            assert_eq!(progress_value(step, 4), *expected_value);
            assert_eq!(status_line(step), *expected_line);

            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 600.0),
                )),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    show(ui, step, 4);
                });
            });
            output.textures_delta.clear();

            let access = output
                .platform_output
                .accesskit_update
                .as_ref()
                .ok_or_else(|| format!("missing accesskit update at step {step}"))?;
            let has_name = access
                .nodes
                .iter()
                .any(|(_, node)| node.label() == Some("Opening project"));
            assert!(
                has_name,
                "step {step} should expose the view accessible name"
            );

            let has_status = access.nodes.iter().any(|(_, node)| {
                node.label() == Some(*expected_line)
                    && node.live() == Some(egui::accesskit::Live::Polite)
            });
            assert!(
                has_status,
                "step {step} should announce status line '{expected_line}'"
            );

            let bar_value = access
                .nodes
                .iter()
                .find_map(|(_, node)| {
                    (node.role() == egui::accesskit::Role::ProgressIndicator)
                        .then(|| node.numeric_value())
                        .flatten()
                })
                .ok_or_else(|| format!("missing progress indicator at step {step}"))?;
            assert!(
                (bar_value - f64::from(*expected_value)).abs() < 1e-4,
                "step {step} progress bar expected {expected_value}, got {bar_value}"
            );
        }
        Ok(())
    }
}
