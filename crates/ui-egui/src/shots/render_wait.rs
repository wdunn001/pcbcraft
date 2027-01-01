//! Retry egui_kittest GPU waits when a slow software renderer exceeds the library poll budget.
//!
//! # Rules
//! - Retry only when the error is a wgpu wait timeout surfaced as `PollError`.
//! - Any other render error returns immediately without a retry.
//!
//! # Dependencies
//! - crates/ui-egui/src/shots/mod.rs (`Harness` render path)
//!
//! # Do not
//! - Mask shader or validation failures by retrying non-timeout errors.

use egui_kittest::Harness;
use image::RgbaImage;

/// Extra attempts after the first when `is_gpu_wait_timeout` matches (three tries total).
pub const GPU_WAIT_TIMEOUT_RETRIES: usize = 2;

/// True when `err` is the wait timeout from egui_kittest's wgpu poll (`PollError`).
pub fn is_gpu_wait_timeout(err: &str) -> bool {
    err.contains("PollError:") && err.to_ascii_lowercase().contains("timed out")
}

/// Call `render` again only while the error is a GPU wait timeout, up to `retries` retries.
pub fn render_with_gpu_wait_retry<F>(mut render: F, retries: usize) -> Result<RgbaImage, String>
where
    F: FnMut() -> Result<RgbaImage, String>,
{
    let mut attempts = 0usize;
    loop {
        match render() {
            Ok(image) => return Ok(image),
            Err(err) => {
                if is_gpu_wait_timeout(&err) && attempts < retries {
                    attempts += 1;
                    continue;
                }
                return Err(err);
            }
        }
    }
}

/// Render one harness frame with bounded retries on GPU wait timeout only.
pub fn harness_render<S>(harness: &mut Harness<'_, S>) -> Result<RgbaImage, String> {
    render_with_gpu_wait_retry(|| harness.render(), GPU_WAIT_TIMEOUT_RETRIES)
}
