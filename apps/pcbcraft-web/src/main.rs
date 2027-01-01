//! Browser entry: starts egui on the page canvas.
//! Page copy in `index.html` and `webgpu-check.js` must match `web.needs_webgpu`,
//! `web.crashed`, `web.reload`, `web.reload.tip`.
//! WebGPU or WebGL 2 is checked before wasm loads. A later crash shows reload.
//! Parts: `browser_fetch.rs` and `web_transport.rs`. Distributors: `browser_http.rs` and `crates/library/src/web_http.rs`, user's key. Assistant: `browser_keys.rs`.
//! # Dependencies
//! - `apps/pcbcraft-web/src/browser_keys.rs` (assistant keys and requests, wasm only)
//! - `apps/pcbcraft-web/src/browser_fetch.rs` (the browser transport, wasm only)
//! - `apps/pcbcraft-web/src/browser_http.rs` (distributor requests, wasm only)
//! - `crates/text/strings/en.json` (message text)
//! - `apps/pcbcraft-web/index.html`
//! - `apps/pcbcraft-web/webgpu-check.js`
//! - `apps/pcbcraft-web/Trunk.toml` (the loader that waits for the check)
//! - `crates/ui-egui/src/motion.rs` (browser reduced-motion reader hook)
//! # Do not
//! - Add text literals here; read them from the catalog.

#[cfg(target_arch = "wasm32")]
mod browser_fetch;
#[cfg(target_arch = "wasm32")]
mod browser_http;
#[cfg(target_arch = "wasm32")]
mod browser_keys;

/// A native build of this crate only prints how to build the web app.
#[cfg(not(target_arch = "wasm32"))]
fn main() {
    eprintln!("Build the web app with trunk in apps/pcbcraft-web.");
}

/// Starts the app, then hides the loading view or shows the crash notice.
#[cfg(target_arch = "wasm32")]
fn main() {
    wasm_bindgen_futures::spawn_local(async {
        match start().await {
            Ok(()) => hide_loading_view(),
            Err(error) => {
                web_sys::console::error_1(&error);
                show_crash_notice();
            }
        }
    });
}

#[cfg(all(target_arch = "wasm32", feature = "cloud-web"))]
mod cloud;
#[cfg(target_arch = "wasm32")]
mod wasm_host;

/// Reads `prefers-reduced-motion` from the page so new profiles match the browser.
#[cfg(target_arch = "wasm32")]
fn browser_prefers_reduced_motion() -> bool {
    web_sys::window()
        .and_then(|window| window.match_media("(prefers-reduced-motion: reduce)").ok())
        .flatten()
        .map(|query| query.matches())
        .unwrap_or(false)
}

/// Mounts the file provider and starts eframe on the page's canvas.
#[cfg(target_arch = "wasm32")]
async fn start() -> Result<(), wasm_bindgen::JsValue> {
    use wasm_bindgen::JsCast;

    if let Some(window) = web_sys::window()
        && let Some(locale) = window.navigator().language()
        && !locale.is_empty()
    {
        pcbcraft_text::set_system_language_hint(locale);
    }
    pcbcraft_ui_egui::set_reduced_motion_reader(browser_prefers_reduced_motion);

    let document = web_sys::window()
        .and_then(|window| window.document())
        .ok_or_else(|| wasm_bindgen::JsValue::from_str("browser document unavailable"))?;
    let wasm_host = wasm_host::WasmHost::mount(&document)?;
    let canvas = document
        .get_element_by_id("pcbcraft")
        .ok_or_else(|| wasm_bindgen::JsValue::from_str("missing pcbcraft canvas"))?
        .dyn_into::<web_sys::HtmlCanvasElement>()?;
    let offline = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let transport = browser_fetch::transport(offline.clone());
    let distributors = browser_http::route(offline.clone());
    let runner = eframe::WebRunner::new();
    // eframe installs its own panic hook when the runner is made; chain after
    // it so a panic in any frame also puts the notice on the page.
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        previous(info);
        show_crash_notice();
    }));
    runner
        .start(
            canvas,
            eframe::WebOptions::default(),
            Box::new(move |cc| {
                let session = pcbcraft_mcp::shared(
                    pcbcraft_ui_egui::browser_recovery::opening_session(cc.storage),
                );
                let app = pcbcraft_ui_egui::App::new(cc, session, None, None, false)
                    .with_web_transport(transport, offline)
                    .with_distributors(
                        distributors,
                        std::sync::Arc::new(browser_keys::BrowserSourceKeys),
                    )
                    .with_host(pcbcraft_ui_egui::Host {
                        http: None,
                        transport: Some(std::sync::Arc::new(browser_keys::BrowserTransport)),
                        keys: Some(std::sync::Arc::new(browser_keys::BrowserKeys)),
                        clipboard: None,
                    })
                    .with_project_host(Box::new(wasm_host))
                    .with_cloud_open_url(Box::new(|url: &str| {
                        if let Some(window) = web_sys::window() {
                            let _ = window.open_with_url_and_target(url, "_blank");
                        }
                    }));
                #[cfg(feature = "cloud-web")]
                let app = {
                    let mut wired = app;
                    wired
                        .cloud
                        .connect(crate::cloud::Service::new(cc.egui_ctx.clone()));
                    wired
                };
                Ok(Box::new(WithFonts::new(app)))
            }),
        )
        .await
}

/// Wraps the app so selecting Japanese or Chinese, and every shipped
/// language name in the picker, fetches the right font file over HTTP,
/// exactly once per file, and installs it as a fallback. The font lives
/// beside the site as `fonts/<file>` (brotli-compressed by the build),
/// never inside the wasm. A failed fetch keeps the default fonts and says
/// so in the status line.
#[cfg(target_arch = "wasm32")]
struct WithFonts {
    inner: pcbcraft_ui_egui::App,
    /// Font files whose fetch has already started.
    started: std::collections::BTreeSet<String>,
    /// File whose fetch failed; the fetch task parks it here and the next
    /// frame turns it into a status-line sentence.
    failed: std::rc::Rc<std::cell::Cell<Option<String>>>,
}

#[cfg(target_arch = "wasm32")]
impl WithFonts {
    fn new(inner: pcbcraft_ui_egui::App) -> Self {
        Self {
            inner,
            started: std::collections::BTreeSet::new(),
            failed: std::rc::Rc::new(std::cell::Cell::new(None)),
        }
    }

    /// Start a fetch for each needed font file that is not already in flight.
    fn start_fetch(&mut self, ctx: &eframe::egui::Context) {
        let files =
            pcbcraft_ui_egui::fonts::font_files_for_shipped_and_active(&self.inner.language());
        for file in files {
            if !self.started.insert(file.to_string()) {
                continue;
            }
            let ctx = ctx.clone();
            let failed = self.failed.clone();
            let file_owned = file.to_string();
            wasm_bindgen_futures::spawn_local(async move {
                match load_font_file(&file_owned).await {
                    Ok(bytes) => {
                        pcbcraft_ui_egui::fonts::add_fallback(
                            &ctx,
                            pcbcraft_ui_egui::fonts::font_stem(&file_owned),
                            bytes,
                        );
                        ctx.request_repaint();
                    }
                    Err(_) => failed.set(Some(file_owned)),
                }
            });
        }
    }

    /// Turn a parked fetch failure into the status-line sentence. The
    /// app keeps working with the default fonts.
    fn report_failures(&mut self) {
        if let Some(file) = self.failed.take() {
            self.inner.report_missing_font(&file);
        }
    }
}

/// Fetch `fonts/<file>` and return its bytes.
#[cfg(target_arch = "wasm32")]
async fn load_font_file(file: &str) -> Result<Vec<u8>, wasm_bindgen::JsValue> {
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;
    let window = web_sys::window().ok_or_else(|| wasm_bindgen::JsValue::from_str("no window"))?;
    let response = JsFuture::from(window.fetch_with_str(&format!("fonts/{file}"))).await?;
    let response: web_sys::Response = response.dyn_into()?;
    if !response.ok() {
        return Err(wasm_bindgen::JsValue::from_str("font file not found"));
    }
    let body = response.array_buffer()?;
    let buffer = JsFuture::from(body).await?;
    let buffer: js_sys::ArrayBuffer = buffer.dyn_into()?;
    Ok(js_sys::Uint8Array::new(&buffer).to_vec())
}

#[cfg(target_arch = "wasm32")]
impl eframe::App for WithFonts {
    fn ui(&mut self, ui: &mut eframe::egui::Ui, frame: &mut eframe::Frame) {
        self.start_fetch(ui.ctx());
        self.report_failures();
        self.inner.ui(ui, frame);
    }
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        self.inner.save(storage);
    }
}

/// Take the loading view off the page: the app has started and draws its own first frame.
#[cfg(target_arch = "wasm32")]
fn hide_loading_view() {
    if let Some(view) = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.get_element_by_id("web-loading"))
    {
        let _ = view.set_attribute("hidden", "");
    }
}

/// Show the "PCBCraft stopped" notice with its reload button, hide the canvas.
///
/// Called when the app fails to start after load and from the panic hook, so a
/// crash in any frame leaves a readable page instead of a blank canvas. The
/// text is the page's own `#web-crashed` block, kept equal to catalog key
/// `web.crashed` by a test.
///
/// # Rules
/// - Best effort: a missing element is ignored, the console already has the error.
///
/// # Dependencies
/// - `apps/pcbcraft-web/index.html` (`#web-crashed`, `#pcbcraft`)
///
/// # Do not
/// - Panic or return an error; this runs on the failure path and inside the panic hook.
#[cfg(target_arch = "wasm32")]
fn show_crash_notice() {
    let Some(document) = web_sys::window().and_then(|window| window.document()) else {
        return;
    };
    if let Some(notice) = document.get_element_by_id("web-crashed") {
        let _ = notice.remove_attribute("hidden");
    }
    if let Some(canvas) = document.get_element_by_id("pcbcraft") {
        let _ = canvas.set_attribute("hidden", "");
    }
    hide_loading_view();
}

/// Largest recovery text read from browser storage, in bytes: 8 MiB.
#[allow(dead_code)]
fn pcbcraft_io_limit() -> usize {
    8 * 1024 * 1024
}

#[cfg(test)]
mod tests {
    use pcbcraft_engine::Session;
    use std::collections::BTreeMap;

    #[derive(Default)]
    struct MapStorage(BTreeMap<String, String>);

    impl eframe::Storage for MapStorage {
        fn get_string(&self, key: &str) -> Option<String> {
            self.0.get(key).cloned()
        }
        fn set_string(&mut self, key: &str, value: String) {
            self.0.insert(key.to_owned(), value);
        }
        fn remove_string(&mut self, key: &str) {
            self.0.remove(key);
        }
        fn flush(&mut self) {}
    }

    use pcbcraft_ui_egui::browser_recovery::{demo_session, opening_session};

    /// The demo opens on a board with parts and nets.
    #[test]
    fn the_demo_starts_with_a_sample() {
        let session = demo_session();
        assert!(!session.project.components.is_empty(), "no parts");
        assert!(!session.project.nets.is_empty(), "no nets");
    }

    #[test]
    fn reload_restores_a_saved_project_over_the_demo_board() -> Result<(), String> {
        let demo = Session::sample().unwrap_or_default();
        let shared = pcbcraft_mcp::shared(demo);
        let mut session = shared.lock().map_err(|_| "lock session".to_string())?;
        assert!(
            session
                .execute(
                    "component.add",
                    serde_json::json!({"kind":"resistor","position":{"x":99,"y":88}}),
                    None,
                )
                .is_ok(),
            "add part"
        );
        let saved = session.project.clone();
        drop(session);
        let recovery =
            serde_json::to_string(&saved).map_err(|e| format!("serialize recovery: {e}"))?;
        let storage = MapStorage(BTreeMap::from([("recovery".into(), recovery)]));
        let opened = opening_session(Some(&storage));
        assert!(
            opened
                .project
                .components
                .iter()
                .any(|c| (c.position.x - 99.0).abs() < 0.01),
            "recovery should replace the demo board"
        );
        Ok(())
    }

    /// After Discard clears storage, the same read at reload opens the demo board.
    #[test]
    fn after_discard_with_no_edit_opening_session_opens_the_demo_board() {
        let storage = MapStorage::default();
        let session = opening_session(Some(&storage));
        assert!(
            !session.project.components.is_empty(),
            "the demo board has parts"
        );
        assert!(!session.project.nets.is_empty(), "the demo board has nets");
    }

    /// A recovery blob written after Discard reloads through `opening_session`.
    #[test]
    fn after_discard_opening_session_restores_the_post_discard_edit() -> Result<(), String> {
        let shared = pcbcraft_mcp::shared(Session::sample().unwrap_or_default());
        let mut session = shared.lock().map_err(|_| "lock session".to_string())?;
        assert!(
            session
                .execute(
                    "component.add",
                    serde_json::json!({"kind":"resistor","position":{"x":12,"y":34}}),
                    None,
                )
                .is_ok(),
            "add part"
        );
        let recovery = serde_json::to_string(&session.project)
            .map_err(|e| format!("serialize recovery: {e}"))?;
        drop(session);
        let storage = MapStorage(BTreeMap::from([("recovery".into(), recovery)]));
        let opened = opening_session(Some(&storage));
        assert!(
            opened
                .project
                .components
                .iter()
                .any(|c| (c.position.x - 12.0).abs() < 0.01 && (c.position.y - 34.0).abs() < 0.01),
            "opening_session should read the stored edit"
        );
        Ok(())
    }

    /// The paragraph in index.html says what the catalog says.
    #[test]
    fn the_page_message_matches_the_catalog() {
        let html = include_str!("../index.html");
        let catalog = pcbcraft_text::Catalog::english();
        for key in [
            "web.needs_webgpu",
            "web.crashed",
            "web.reload",
            "web.reload.tip",
            "web.download_desktop",
            "web.download_desktop.tip",
            "web.loading.title",
            "web.loading.download",
            "web.loading.compile",
            "web.loading.start",
            "web.loading.slow",
        ] {
            assert!(catalog.defines(key), "{key} missing from the catalog");
            assert!(
                html.contains(&catalog.get(key)),
                "index.html does not carry the catalog text of {key}"
            );
        }
        let script = include_str!("../webgpu-check.js");
        assert!(script.contains("needs-webgpu"));
        assert!(script.contains("web-crashed"));
        assert!(html.contains("id=\"web-reload\""));
        // The loading view names its stages from data attributes the start script reads.
        assert!(html.contains("id=\"web-loading\""));
        assert!(html.contains("data-download="));
        assert!(html.contains("data-compile="));
        assert!(html.contains("data-start="));
        let start = include_str!("../pcbcraft-start.js");
        assert!(start.contains("web-loading"));
    }

    #[test]
    fn the_bundle_ships_every_font_the_browser_can_fetch() {
        let html = include_str!("../index.html");
        for tag in ["ja", "zh"] {
            let file = pcbcraft_ui_egui::fonts::font_file_for(tag);
            assert!(
                file.is_some_and(|file| html.contains(&format!("assets/fonts/{file}\""))),
                "index.html does not copy the font for {tag}"
            );
        }
    }

    /// The trunk config gates the wasm on the page check and drops the preloads
    /// that would download it regardless.
    #[test]
    fn the_loader_waits_for_the_graphics_check() {
        let config = include_str!("../Trunk.toml");
        assert!(config.contains("pattern_preload = \"\""));
        assert!(config.contains("window.pcbcraftGraphics"));
    }
}
