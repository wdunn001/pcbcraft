//! GPU screenshot of the colour swatch gallery page in both themes.
//!
//! # Rules
//! - Renders `ui_kit::gallery::swatches` through egui_kittest; no full-app shell.
//!
//! # Dependencies
//! - crates/ui-egui/src/ui_kit/gallery.rs
//! - crates/ui-egui/src/theme.rs

#[cfg(test)]
mod tests {
    use crate::theme;
    use crate::ui_kit::gallery::{self, GalleryState, Page};
    use egui::{CentralPanel, Frame, Vec2};
    use egui_kittest::Harness;
    use image::RgbaImage;

    const PANEL_INNER_MARGIN: f32 = 24.0;
    const SIZE: Vec2 = Vec2::new(
        gallery::SWATCH_ROW_MIN_WIDTH + 2.0 * PANEL_INNER_MARGIN,
        1400.0,
    );
    const FONT_WARMUP_ID: &str = "swatch-shot-fonts-installed";

    fn render_swatch_page(dark: bool) -> Result<RgbaImage, String> {
        let renderer = super::super::record_renderer_from_fresh_state()?;
        let mut state = GalleryState::new(dark);
        state.page = Page::Swatches;
        let tokens = state.tokens;
        let mut harness = Harness::builder()
            .renderer(renderer)
            .with_size(SIZE)
            .with_pixels_per_point(1.0)
            .with_step_dt(1.0 / 60.0)
            .with_os(egui::os::OperatingSystem::Nix)
            .build_ui(|ui| {
                theme::apply(ui.ctx(), &tokens);
                let fonts_ready = ui.ctx().data(|d| {
                    d.get_temp::<bool>(egui::Id::new(FONT_WARMUP_ID))
                        .unwrap_or(false)
                });
                if !fonts_ready {
                    crate::fonts::install(ui.ctx());
                    ui.ctx().data_mut(|d| {
                        d.insert_temp(egui::Id::new(FONT_WARMUP_ID), true);
                    });
                    // Font families bind on the next pass; title text needs Plex SemiBold now.
                    ui.ctx().request_discard("fonts installed");
                    return;
                }
                CentralPanel::default()
                    .frame(
                        Frame::new()
                            .fill(tokens.ground)
                            .inner_margin(PANEL_INNER_MARGIN),
                    )
                    .show(ui, |ui| gallery::show(ui, &mut state));
            });
        for _ in 0..12 {
            harness.step();
        }
        super::super::render_wait::harness_render(&mut harness)
    }

    fn count_exact_rgb(image: &RgbaImage, color: egui::Color32) -> usize {
        image
            .pixels()
            .filter(|p| p[0] == color.r() && p[1] == color.g() && p[2] == color.b())
            .count()
    }

    /// The swatch gallery page produces a GPU image in both themes.
    #[test]
    fn swatch_page_renders_both_themes() -> Result<(), String> {
        let dark_img = render_swatch_page(true)?;
        let light_img = render_swatch_page(false)?;
        if dark_img.as_raw() == light_img.as_raw() {
            return Err("dark and light swatch renders should differ".into());
        }
        for (dark, image) in [(true, &dark_img), (false, &light_img)] {
            let t = theme::Tokens::for_dark(dark);
            let min_swatch = 800;
            let panel = count_exact_rgb(image, t.panel);
            let copper = count_exact_rgb(image, t.copper);
            let ground = count_exact_rgb(image, t.ground);
            if panel < min_swatch {
                return Err(format!(
                    "theme dark={dark}: expected many panel pixels, got {panel}"
                ));
            }
            if copper < min_swatch {
                return Err(format!(
                    "theme dark={dark}: expected many copper swatch pixels, got {copper}"
                ));
            }
            if ground < min_swatch {
                return Err(format!(
                    "theme dark={dark}: expected many ground pixels, got {ground}"
                ));
            }
        }
        Ok(())
    }
}
