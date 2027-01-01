//! Headless GPU renders of the real desktop shell for the shot catalog.
//!
//! # Rules
//! - Renders call `App::show` through egui_kittest with no window and no display server.
//! - Each render settles when two consecutive frames match byte for byte (120 frame cap).
//! - The wgpu adapter name and driver string are stored after every render.
//!
//! # Dependencies
//! - crates/ui-egui/src/lib.rs (`App::show`)
//! - crates/ui-egui/src/e2e_session.rs (`private_config`, `session_with`)
//! - crates/ui-egui/src/shots/render_wait.rs (`harness_render`)
//! - docs/shots/catalog.toml
//!
//! # Do not
//! - Read the user's real settings folder or library paths; callers use `shot_app`.
//! - Pull this module into default builds; gate it with the `shots` feature.

mod render_wait;

mod catalog;
mod gates;
mod hashes;
mod run;
mod runner;

#[cfg(test)]
mod catalog_tests;
#[cfg(test)]
mod docs;
#[cfg(test)]
mod site_catalog;
#[cfg(test)]
mod swatch_page;

pub use catalog::{Shot, parse_catalog};
pub use run::run_cli;

use super::App;
use egui::Vec2;
use egui_kittest::Harness;
use image::RgbaImage;
use std::sync::Mutex;

const FRAME_DT: f32 = 1.0 / 60.0;
const SETTLE_CAP: usize = 120;
const FONT_WARMUP_ID: &str = "design-fonts-installed";

/// Software GPU identity recorded with the most recent `render_shot` call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RendererId {
    /// Adapter name from `wgpu::AdapterInfo`.
    pub adapter: String,
    /// Driver string from `wgpu::AdapterInfo`.
    pub driver: String,
}

static LAST_RENDERER_ID: Mutex<Option<RendererId>> = Mutex::new(None);

/// The renderer id stored by the latest `render_shot`, if any.
pub fn last_renderer_id() -> Option<RendererId> {
    LAST_RENDERER_ID.lock().ok().and_then(|guard| guard.clone())
}

fn store_renderer(id: RendererId) {
    if let Ok(mut guard) = LAST_RENDERER_ID.lock() {
        *guard = Some(id);
    }
}

fn record_renderer_from_fresh_state() -> Result<egui_kittest::wgpu::WgpuTestRenderer, String> {
    let setup = egui_kittest::wgpu::default_wgpu_setup();
    let state =
        egui_kittest::wgpu::create_render_state(setup, egui_wgpu::RendererOptions::PREDICTABLE);
    let info = state.adapter.get_info();
    store_renderer(RendererId {
        adapter: info.name,
        driver: info.driver,
    });
    Ok(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
        state,
    ))
}

/// Build the app with an isolated settings folder and stable defaults for shot scripts.
pub fn shot_app() -> Result<(App, std::path::PathBuf), String> {
    let (config, folder) = crate::e2e_session::private_config("shot")?;
    let shared = crate::e2e_session::session_with(&config);
    let mut app =
        App::create_with_recovery(shared, crate::Preferences::default(), None, None, None);
    app.recent_designs.clear();
    app.preferences.offer_tours = false;
    app.tour.set_unprompted_offers(false);
    app.refresh();
    Ok((app, folder))
}

/// Render `app` at `size` in points and `pixels_per_point` until the frame is stable.
pub fn render_shot(app: &mut App, size: Vec2, pixels_per_point: f32) -> Result<RgbaImage, String> {
    let renderer = record_renderer_from_fresh_state()?;
    let mut harness = Harness::builder()
        .renderer(renderer)
        .with_size(size)
        .with_pixels_per_point(pixels_per_point)
        .with_step_dt(FRAME_DT)
        .with_max_steps(SETTLE_CAP as u64)
        .with_os(egui::os::OperatingSystem::Nix)
        .build_ui(|ui| app.show(ui));

    let fonts_ready = harness.ctx.data(|d| {
        d.get_temp::<bool>(egui::Id::new(FONT_WARMUP_ID))
            .unwrap_or(false)
    });
    if !fonts_ready {
        harness.step();
    }

    let mut previous: Option<RgbaImage> = None;
    for _ in 0..SETTLE_CAP {
        harness.step();
        let image = render_wait::harness_render(&mut harness)?;
        if previous
            .as_ref()
            .is_some_and(|prev| prev.as_raw() == image.as_raw())
        {
            return Ok(image);
        }
        previous = Some(image);
    }
    Err(format!(
        "render did not settle within {SETTLE_CAP} frames at {} by {}",
        size.x, size.y
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHOT_SIZE: Vec2 = Vec2::new(1440.0, 940.0);

    #[test]
    fn a_render_is_byte_identical_twice() -> Result<(), String> {
        let (mut app, _folder) = shot_app()?;
        let first = render_shot(&mut app, SHOT_SIZE, 1.0)?;
        let second = render_shot(&mut app, SHOT_SIZE, 1.0)?;
        if first.as_raw() != second.as_raw() {
            return Err("two renders of the same state differ".into());
        }
        Ok(())
    }

    #[test]
    fn a_2x_render_has_twice_the_pixels() -> Result<(), String> {
        let (mut app, _folder) = shot_app()?;
        let one_x = render_shot(&mut app, SHOT_SIZE, 1.0)?;
        let two_x = render_shot(&mut app, SHOT_SIZE, 2.0)?;
        let expected_w = (SHOT_SIZE.x * 2.0).round() as u32;
        let expected_h = (SHOT_SIZE.y * 2.0).round() as u32;
        if one_x.dimensions() != (1440, 940) {
            return Err(format!(
                "1x render is {} by {}, expected 1440 by 940",
                one_x.width(),
                one_x.height()
            ));
        }
        if two_x.dimensions() != (expected_w, expected_h) {
            return Err(format!(
                "2x render is {} by {}, expected {expected_w} by {expected_h}",
                two_x.width(),
                two_x.height()
            ));
        }
        Ok(())
    }

    #[test]
    fn a_render_never_reads_user_state() -> Result<(), String> {
        let (mut app, temp_folder) = shot_app()?;
        let user_config = app.user_config();
        let app_folder = user_config
            .folder()
            .ok_or("shot app has no configuration folder")?;
        if app_folder != temp_folder.as_path() {
            return Err("shot app must keep settings in its isolated temp folder".into());
        }
        let host = pcbcraft_engine::user_config::UserConfig::from_environment();
        if let Some(host_folder) = host.folder() {
            if app_folder == host_folder {
                return Err("shot app must not use the host user configuration folder".into());
            }
        }
        let _image = render_shot(&mut app, SHOT_SIZE, 1.0)?;
        Ok(())
    }

    #[test]
    fn a_render_records_the_renderer_id() -> Result<(), String> {
        let (mut app, _folder) = shot_app()?;
        let _image = render_shot(&mut app, SHOT_SIZE, 1.0)?;
        let id = last_renderer_id().ok_or("renderer id was not recorded")?;
        if id.adapter.is_empty() {
            return Err("adapter name is empty".into());
        }
        if id.driver.is_empty() {
            return Err("driver string is empty".into());
        }
        Ok(())
    }

    #[test]
    fn render_wait_retries_after_poll_timeout() -> Result<(), String> {
        let mut calls = 0usize;
        let image = render_wait::render_with_gpu_wait_retry(
            || {
                calls += 1;
                if calls == 1 {
                    Err("PollError: The requested Wait timed out before the submission was completed.".into())
                } else {
                    Ok(RgbaImage::new(1, 1))
                }
            },
            render_wait::GPU_WAIT_TIMEOUT_RETRIES,
        )?;
        if calls != 2 {
            return Err(format!("expected 2 render calls, got {calls}"));
        }
        if image.dimensions() != (1, 1) {
            return Err("expected the retried image".into());
        }
        Ok(())
    }

    #[test]
    fn render_wait_fails_without_retry_on_render_error() -> Result<(), String> {
        let mut calls = 0usize;
        let err = render_wait::render_with_gpu_wait_retry(
            || {
                calls += 1;
                Err("PollError: device lost".into())
            },
            render_wait::GPU_WAIT_TIMEOUT_RETRIES,
        )
        .err()
        .ok_or("expected a render error")?;
        if calls != 1 {
            return Err(format!("expected 1 render call, got {calls}"));
        }
        if err.contains("device lost") {
            Ok(())
        } else {
            Err(format!("unexpected error: {err}"))
        }
    }
}
