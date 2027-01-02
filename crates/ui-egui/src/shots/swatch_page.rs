//! GPU screenshot of the colour swatch gallery page in both themes.
//!
//! # Rules
//! - Renders `ui_kit::gallery::swatches` through egui_kittest; no full-app shell.
//! - `swatch_page_renders_both_themes` requires the full ninth swatch tile in each row shot.
//!
//! # Dependencies
//! - crates/ui-egui/src/ui_kit/gallery.rs
//! - crates/ui-egui/src/theme.rs

#[cfg(test)]
mod tests {
    use crate::theme::{self, Tokens};
    use crate::ui_kit::gallery::{self, GalleryState, Page};
    use egui::{CentralPanel, Color32, Frame, Vec2};
    use egui_kittest::Harness;
    use image::{Rgba, RgbaImage};

    const PANEL_INNER_MARGIN: f32 = 24.0;
    const SIZE: Vec2 = Vec2::new(
        gallery::SWATCH_ROW_MIN_WIDTH + 2.0 * PANEL_INNER_MARGIN,
        1400.0,
    );
    const FONT_WARMUP_ID: &str = "swatch-shot-fonts-installed";
    const SWATCH_TILE_HEIGHT: u32 = 40;
    /// Viewport width that used to clip the ninth tile in the first row.
    const CLIPPED_VIEWPORT_WIDTH: f32 = 920.0;
    /// Inset when sampling swatch fill; clears the 4px corner radius and 1px inside stroke.
    const SWATCH_FILL_INSET: u32 = 6;

    fn render_swatch_page_sized(dark: bool, viewport: Vec2) -> Result<RgbaImage, String> {
        let renderer = super::super::record_renderer_from_fresh_state()?;
        let mut state = GalleryState::new(dark);
        state.page = Page::Swatches;
        let tokens = state.tokens;
        let mut harness = Harness::builder()
            .renderer(renderer)
            .with_size(viewport)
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

    fn render_swatch_page(dark: bool) -> Result<RgbaImage, String> {
        render_swatch_page_sized(dark, SIZE)
    }

    fn count_exact_rgb(image: &RgbaImage, color: Color32) -> usize {
        image
            .pixels()
            .filter(|p| p[0] == color.r() && p[1] == color.g() && p[2] == color.b())
            .count()
    }

    fn pixel_rgb(p: &Rgba<u8>) -> Color32 {
        Color32::from_rgb(p[0], p[1], p[2])
    }

    fn matches_rgb(p: &Rgba<u8>, color: Color32) -> bool {
        p[0] == color.r() && p[1] == color.g() && p[2] == color.b()
    }

    /// Horizontal pixel range of the ninth tile in the first swatch row.
    fn ninth_swatch_horizontal_range() -> (u32, u32) {
        let gap = theme::SPACE[1];
        let tile = gallery::SWATCH_TILE_WIDTH;
        let index = (gallery::SWATCHES_PER_ROW - 1) as f32;
        let left = PANEL_INNER_MARGIN + index * (tile + gap);
        let right = left + tile;
        (left.floor() as u32, right.ceil() as u32)
    }

    /// The ninth role swatch in the first row is copper and must fit entirely in the image.
    fn assert_first_row_ninth_swatch_fully_visible(
        image: &RgbaImage,
        swatch: Color32,
    ) -> Result<(), String> {
        let w = image.width();
        let h = image.height();
        let (x_left, x_right) = ninth_swatch_horizontal_range();
        if x_right > w {
            return Err(format!(
                "ninth swatch needs x<{x_right} but image width is {w}"
            ));
        }
        let x_scan_right = x_right.min(w.saturating_sub(1));
        let x_band_left = x_left + SWATCH_FILL_INSET;
        let x_band_right = x_scan_right.saturating_sub(SWATCH_FILL_INSET);
        let mut ymin = h;
        let mut ymax = 0u32;
        for y in 0..h {
            for x in x_band_left..=x_band_right {
                if matches_rgb(image.get_pixel(x, y), swatch) {
                    ymin = ymin.min(y);
                    ymax = ymax.max(y);
                }
            }
        }
        if ymin > ymax {
            return Err("no pixels of the ninth swatch colour in its tile band".into());
        }
        let band = ymax - ymin + 1;
        if band < SWATCH_TILE_HEIGHT.saturating_sub(4) {
            return Err(format!(
                "ninth swatch colour band is {band}px tall, expected about {SWATCH_TILE_HEIGHT}px"
            ));
        }
        let row_y1 = ymax.min(ymin.saturating_add(SWATCH_TILE_HEIGHT - 1));
        let mut probe_x_left = None::<u32>;
        let mut probe_x_right = None::<u32>;
        for x in x_left..=x_scan_right {
            let has_copper = (ymin..=row_y1).any(|y| matches_rgb(image.get_pixel(x, y), swatch));
            if has_copper {
                probe_x_left = Some(probe_x_left.map_or(x, |left| left.min(x)));
                probe_x_right = Some(probe_x_right.map_or(x, |right| right.max(x)));
            }
        }
        let (Some(tile_x_left), Some(tile_x_right)) = (probe_x_left, probe_x_right) else {
            return Err("no ninth swatch colour in the expected horizontal band".into());
        };
        let x_in_left = tile_x_left + SWATCH_FILL_INSET;
        let x_last = tile_x_right.saturating_sub(SWATCH_FILL_INSET);
        if x_in_left > x_last {
            return Err("ninth swatch tile is too narrow to probe after inset".into());
        }
        let ymin_at = |x: u32| -> Result<u32, String> {
            (ymin..=row_y1)
                .find(|&y| matches_rgb(image.get_pixel(x, y), swatch))
                .ok_or_else(|| format!("no ninth swatch colour on column {x}"))
        };
        let ymin_left = ymin_at(x_in_left)?;
        let ymin_right = ymin_at(x_last)?;
        let y_top_left = ymin_left + SWATCH_FILL_INSET;
        let y_bot_left = ymin_left + SWATCH_TILE_HEIGHT - SWATCH_FILL_INSET - 1;
        let y_top_right = ymin_right + SWATCH_FILL_INSET;
        let y_bot_right = ymin_right + SWATCH_TILE_HEIGHT - SWATCH_FILL_INSET - 1;
        for (x, y) in [
            (x_in_left, y_top_left),
            (x_last, y_top_right),
            (x_in_left, y_bot_left),
            (x_last, y_bot_right),
        ] {
            if y >= h {
                return Err(format!("ninth swatch tile row {y} is outside the image"));
            }
            if !matches_rgb(image.get_pixel(x, y), swatch) {
                return Err(format!(
                    "ninth swatch tile corner ({x},{y}) is not the expected colour (got {:?})",
                    pixel_rgb(image.get_pixel(x, y))
                ));
            }
        }
        Ok(())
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
            let t = Tokens::for_dark(dark);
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
            assert_first_row_ninth_swatch_fully_visible(image, t.copper)?;
        }
        Ok(())
    }

    /// A 920 px viewport clips the ninth swatch; the bounds check must fail.
    #[test]
    fn swatch_page_ninth_swatch_fails_when_viewport_is_920_px() -> Result<(), String> {
        let img = render_swatch_page_sized(false, Vec2::new(CLIPPED_VIEWPORT_WIDTH, SIZE.y))?;
        let copper = Tokens::for_dark(false).copper;
        match assert_first_row_ninth_swatch_fully_visible(&img, copper) {
            Ok(()) => Err("920px viewport should clip the ninth swatch".into()),
            Err(_) => Ok(()),
        }
    }
}
