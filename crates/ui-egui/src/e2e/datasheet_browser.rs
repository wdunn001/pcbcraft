//! Browser datasheet reader: drop, link-out and page storage cache.

use super::super::browser::{
    clear_test_page_store, load_by_digest, load_by_url, store_pdf, test_datasheet_cache_blob_keys,
    test_datasheet_cache_keys, use_test_page_store,
};
use super::super::library_workspace::Page;
use super::super::*;
use super::support::{WORKER_ANSWER_LIMIT, create_app, frame, waits_for_text};
use super::workbench::centre_of;
use eframe::Storage as _;
use pcbcraft_datasheet::{BrowserCacheError, browser_cache::CACHE_CAP_BYTES, fixture_pdf, gate};

fn map_cache_err<T>(result: Result<T, BrowserCacheError>) -> Result<T, String> {
    result.map_err(|e| e.to_string())
}

fn map_page_store_err<T>(
    result: Result<T, pcbcraft_datasheet::PageStoreError>,
) -> Result<T, String> {
    result.map_err(|e| e.to_string())
}

use pcbcraft_mcp::{MemHost, ProjectHost};
use pcbcraft_text::t;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

#[derive(Default)]
struct MemoryStorage(BTreeMap<String, String>);

impl eframe::Storage for MemoryStorage {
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

/// Refuse recovery writes while datasheet blob keys remain (simulates a tight page quota).
struct RecoveryFailsWhileDatasheetBlobsStorage(BTreeMap<String, String>);

impl eframe::Storage for RecoveryFailsWhileDatasheetBlobsStorage {
    fn get_string(&self, key: &str) -> Option<String> {
        self.0.get(key).cloned()
    }
    fn set_string(&mut self, key: &str, value: String) {
        if key == "recovery" {
            let refuse = map_page_store_err(test_datasheet_cache_blob_keys())
                .map(|keys| !keys.is_empty())
                .unwrap_or(false);
            if refuse {
                return;
            }
        }
        self.0.insert(key.to_owned(), value);
    }
    fn remove_string(&mut self, key: &str) {
        self.0.remove(key);
    }
    fn flush(&mut self) {}
}

/// Simulate page storage that never keeps a recovery write.
struct RecoveryNeverSticksStorage(BTreeMap<String, String>);

impl eframe::Storage for RecoveryNeverSticksStorage {
    fn get_string(&self, key: &str) -> Option<String> {
        self.0.get(key).cloned()
    }
    fn set_string(&mut self, key: &str, value: String) {
        if key == "recovery" {
            return;
        }
        self.0.insert(key.to_owned(), value);
    }
    fn remove_string(&mut self, key: &str) {
        self.0.remove(key);
    }
    fn flush(&mut self) {}
}

/// Browser recovery shares page storage with the datasheet cache; refuse recovery until yield clears cache keys.
struct RecoveryAfterYieldStorage {
    map: BTreeMap<String, String>,
    recovery_attempts_while_blobs: std::cell::Cell<u32>,
}

impl eframe::Storage for RecoveryAfterYieldStorage {
    fn get_string(&self, key: &str) -> Option<String> {
        self.map.get(key).cloned()
    }
    fn set_string(&mut self, key: &str, value: String) {
        if key == "recovery" {
            let blobs_still_present = test_datasheet_cache_blob_keys()
                .map(|keys| !keys.is_empty())
                .unwrap_or(true);
            if blobs_still_present {
                self.recovery_attempts_while_blobs
                    .set(self.recovery_attempts_while_blobs.get().saturating_add(1));
                return;
            }
        }
        self.map.insert(key.to_owned(), value);
    }
    fn remove_string(&mut self, key: &str) {
        self.map.remove(key);
    }
    fn flush(&mut self) {}
}

fn is_datasheet_page_texture_name(name: &str) -> bool {
    name.starts_with("datasheet-page-")
        || name.starts_with("library-datasheet-page-")
        || name.starts_with("datasheet-TileKey")
}

fn datasheet_page_texture_ids(ctx: &egui::Context) -> HashSet<egui::TextureId> {
    let tex_mngr = ctx.tex_manager();
    let mngr = tex_mngr.read();
    mngr.allocated()
        .filter(|(_, meta)| is_datasheet_page_texture_name(&meta.name))
        .map(|(id, _)| *id)
        .collect()
}

fn output_paints_datasheet_page(ctx: &egui::Context, output: &egui::FullOutput) -> bool {
    let page_ids = datasheet_page_texture_ids(ctx);
    if page_ids.is_empty() {
        return false;
    }
    output.shapes.iter().any(|shape| {
        let id = match &shape.shape {
            egui::Shape::Rect(rect) => rect.fill_texture_id(),
            egui::Shape::Mesh(mesh) => mesh.texture_id,
            _ => return false,
        };
        page_ids.contains(&id)
    })
}

fn waits_for_page_texture(ctx: &egui::Context, app: &mut App) -> Result<bool, String> {
    let started = pcbcraft_clock::instant_now();
    loop {
        let out = frame(ctx, app, vec![], egui::Modifiers::NONE);
        if output_paints_datasheet_page(ctx, &out) {
            return Ok(true);
        }
        if started.elapsed() > WORKER_ANSWER_LIMIT {
            return Ok(false);
        }
    }
}

/// A dropped PDF as egui hands it to the app in a story frame.
#[derive(Debug)]
struct DroppedPdf(Vec<u8>);

impl egui::DroppedFile for DroppedPdf {
    fn path(&self) -> &Path {
        Path::new("dropped.pdf")
    }
    fn bytes(&self) -> Result<Vec<u8>, String> {
        Ok(self.0.clone())
    }
}

fn drop_pdf_on_app(ctx: &egui::Context, app: &mut App, bytes: Vec<u8>) {
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    let file: egui::DroppedFileHandle = Arc::new(DroppedPdf(bytes));
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1440.0, 940.0),
            )),
            dropped_files: vec![file],
            ..Default::default()
        },
        |ui| app.show(ui),
    );
    output.textures_delta.clear();
    let _ = frame(ctx, app, vec![], egui::Modifiers::NONE);
}

/// File > Import > More…, then the entry named `entry`.
fn open_import_dialog(ctx: &egui::Context, app: &mut App, entry: &str) -> Result<(), String> {
    click_label(ctx, app, "File")?;
    click_label(ctx, app, "Import")?;
    click_label(ctx, app, "More…")?;
    click_label(ctx, app, entry)
}

fn click_label(ctx: &egui::Context, app: &mut App, label: &str) -> Result<(), String> {
    let out = frame(ctx, app, vec![], egui::Modifiers::NONE);
    let at =
        centre_of(&out, label, f32::MAX).ok_or_else(|| format!("{label} should be visible"))?;
    for pressed in [true, false] {
        frame(
            ctx,
            app,
            vec![
                egui::Event::PointerMoved(at),
                egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            egui::Modifiers::NONE,
        );
    }
    Ok(())
}

/// The middle of the painted letters of `label`. A link that follows other words in a
/// wrapped row starts indented inside its own galley, so the galley's middle misses it.
fn centre_of_ink(output: &egui::FullOutput, label: &str) -> Option<egui::Pos2> {
    output.shapes.iter().find_map(|shape| match &shape.shape {
        egui::Shape::Text(t) if t.galley.text() == label => {
            Some(t.pos + t.galley.mesh_bounds.center().to_vec2())
        }
        _ => None,
    })
}

/// A file the user will choose through File > Open.
type Picked = (String, Vec<u8>);

/// Shares the in-memory host with the story and stages picks until the app requests Open.
#[derive(Clone)]
struct SharedMemHost {
    host: Rc<RefCell<MemHost>>,
    staged: Rc<RefCell<Vec<Picked>>>,
}

/// Contract: crates/mcp/src/project_host.rs
impl ProjectHost for SharedMemHost {
    fn takes_bytes(&self) -> bool {
        true
    }
    fn request_open(&mut self) {
        let staged: Vec<_> = self.staged.borrow_mut().drain(..).collect();
        self.host.borrow_mut().open_queue.extend(staged);
    }
    fn pick_open(&mut self) -> Option<(String, Vec<u8>)> {
        self.host.borrow_mut().pick_open()
    }
    fn save_download(&mut self, filename: &str, bytes: &[u8]) -> Result<(), String> {
        self.host.borrow_mut().save_download(filename, bytes)
    }
}

fn browser_app() -> (egui::Context, App) {
    let (ctx, app, _) = browser_app_with_picker();
    (ctx, app)
}

fn browser_app_with_picker() -> (egui::Context, App, Rc<RefCell<Vec<Picked>>>) {
    let host = Rc::new(RefCell::new(MemHost::default()));
    let staged = Rc::new(RefCell::new(Vec::new()));
    let project_host = SharedMemHost {
        host: Rc::clone(&host),
        staged: Rc::clone(&staged),
    };
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = create_app(shared, Preferences::default(), None, None)
        .with_project_host(Box::new(project_host));
    app.browser = true;
    app.datasheet.browser = true;
    app.refresh();
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    (ctx, app, staged)
}

fn pick_via_file_open_menu(
    ctx: &egui::Context,
    app: &mut App,
    staged: &Rc<RefCell<Vec<Picked>>>,
    name: &str,
    bytes: Vec<u8>,
) -> Result<(), String> {
    staged.borrow_mut().push((name.to_owned(), bytes));
    authoring::tests::tap(ctx, app, "File")?;
    authoring::tests::tap(ctx, app, &t!("menu.file.open"))?;
    for _ in 0..8 {
        frame(ctx, app, vec![], egui::Modifiers::NONE);
    }
    Ok(())
}

#[test]
fn a_newcomer_drops_a_pdf_and_sees_page_one() -> Result<(), String> {
    let (ctx, mut app) = browser_app();
    use_test_page_store(BTreeMap::new());
    let bytes = std::fs::read(crate::datasheet_reader::fixture_pdf_path())
        .map_err(|e| format!("read fixture pdf: {e}"))?;
    drop_pdf_on_app(&ctx, &mut app, bytes.clone());
    assert!(
        app.datasheet_pane.has_document(),
        "a PDF dropped on the app should open in the reader pane"
    );
    assert!(
        waits_for_text(&ctx, &mut app, "of 1")?,
        "the reader window should show page one of one"
    );
    assert!(
        waits_for_page_texture(&ctx, &mut app)?,
        "the reader pane should paint a page texture"
    );
    let digest = gate::sha256_hex(&bytes);
    assert!(
        map_cache_err(load_by_digest(&digest))?.is_none(),
        "a drop without a blocked link should not use page storage"
    );
    clear_test_page_store();
    Ok(())
}

#[test]
fn a_newcomer_sees_the_datasheet_link_when_fetch_is_blocked() -> Result<(), String> {
    let (ctx, mut app) = browser_app();
    use_test_page_store(BTreeMap::new());
    let url = "https://example.com/maker.pdf";
    app.open_datasheet(&ctx, url.to_owned());
    assert!(
        app.datasheet.open,
        "the reader should open to explain the blocked fetch"
    );
    assert_eq!(
        app.datasheet.link_out_url(),
        Some(url),
        "the reader should offer the blocked datasheet link"
    );
    assert!(
        waits_for_text(&ctx, &mut app, "cannot be read here")?,
        "the library reader should paint the link-out message"
    );
    let out = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let at = centre_of_ink(&out, url).ok_or("link-out URL should be visible")?;
    let mut opened_new_tab = false;
    for pressed in [true, false] {
        let out = frame(
            &ctx,
            &mut app,
            vec![
                egui::Event::PointerMoved(at),
                egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            egui::Modifiers::NONE,
        );
        opened_new_tab |= out
            .platform_output
            .commands
            .iter()
            .any(|c| matches!(c, egui::OutputCommand::OpenUrl(u) if u.new_tab));
    }
    assert!(opened_new_tab, "the link-out URL should open in a new tab");
    clear_test_page_store();
    Ok(())
}

#[test]
fn a_newcomer_sees_a_spaced_datasheet_url_when_fetch_is_blocked() -> Result<(), String> {
    let (ctx, mut app) = browser_app();
    use_test_page_store(BTreeMap::new());
    let url = "https://example.com/my part.pdf";
    app.open_datasheet(&ctx, url.to_owned());
    assert_eq!(
        app.datasheet.link_out_url(),
        Some(url),
        "whitespace in the URL should still show link-out"
    );
    assert!(
        waits_for_text(&ctx, &mut app, "cannot be read here")?,
        "the library reader should paint the link-out message for a spaced URL"
    );
    assert!(
        map_page_store_err(test_datasheet_cache_keys())?.is_empty(),
        "link-out on a spaced URL must not create datasheet cache keys"
    );
    clear_test_page_store();
    Ok(())
}

#[test]
fn a_newcomer_opens_a_spaced_url_drop_without_caching_it() -> Result<(), String> {
    let (ctx, mut app) = browser_app();
    use_test_page_store(BTreeMap::new());
    let url = "https://example.com/my part.pdf";
    let bytes = std::fs::read(crate::datasheet_reader::fixture_pdf_path())
        .map_err(|e| format!("read fixture pdf: {e}"))?;
    app.open_datasheet(&ctx, url.to_owned());
    let digest = gate::sha256_hex(&bytes);
    drop_pdf_on_app(&ctx, &mut app, bytes);
    assert!(
        map_cache_err(load_by_digest(&digest))?.is_none(),
        "a spaced URL drop must not store PDF bytes in page storage"
    );
    assert!(
        map_page_store_err(test_datasheet_cache_keys())?.is_empty(),
        "a spaced URL drop must not create datasheet cache keys"
    );
    assert!(
        app.datasheet.has_document(),
        "the dropped PDF should still open in the library reader"
    );
    assert!(
        app.message.contains("not saved"),
        "attach on a spaced URL should explain the PDF was not cached, got: {}",
        app.message
    );
    assert!(
        waits_for_text(&ctx, &mut app, "of 1")?,
        "the library reader should render page one after a spaced-url drop"
    );
    clear_test_page_store();
    Ok(())
}

#[test]
fn a_newcomer_cannot_attach_a_drop_after_leaving_the_library_reader() -> Result<(), String> {
    let (ctx, mut app) = browser_app();
    use_test_page_store(BTreeMap::new());
    let url = "https://example.com/maker.pdf";
    let bytes = std::fs::read(crate::datasheet_reader::fixture_pdf_path())
        .map_err(|e| format!("read fixture pdf: {e}"))?;
    app.open_datasheet(&ctx, url.to_owned());
    assert!(
        app.library_link_out_on_screen(),
        "link-out attach should be allowed before leaving the reader"
    );
    app.library.editor.mode = 0;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        !app.library_link_out_on_screen(),
        "leaving the library reader should stop link-out attach"
    );
    app.webfs_open_bytes("maker.pdf", &bytes, &ctx);
    assert!(
        map_cache_err(load_by_url(url))?.is_none(),
        "a PDF dropped after the library reader closes should not cache under the old link"
    );
    clear_test_page_store();
    Ok(())
}

#[test]
fn a_newcomer_leaves_the_library_reader_from_the_library_menu() -> Result<(), String> {
    let (ctx, mut app) = browser_app();
    use_test_page_store(BTreeMap::new());
    app.open_datasheet(&ctx, "https://example.com/maker.pdf".to_owned());
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        app.library_link_out_on_screen(),
        "the reader covers the Sources page"
    );
    authoring::tests::open_page(&ctx, &mut app, "Library sources")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        app.libws.page == Page::Sources && !app.library_link_out_on_screen(),
        "Library > Library sources shows the sources in place of the reader"
    );
    clear_test_page_store();
    Ok(())
}

#[test]
fn a_newcomer_cannot_attach_a_drop_after_switching_to_schematic() -> Result<(), String> {
    let (ctx, mut app) = browser_app();
    use_test_page_store(BTreeMap::new());
    let url = "https://example.com/maker.pdf";
    let bytes = std::fs::read(crate::datasheet_reader::fixture_pdf_path())
        .map_err(|e| format!("read fixture pdf: {e}"))?;
    app.open_datasheet(&ctx, url.to_owned());
    assert!(
        app.library_link_out_on_screen(),
        "link-out attach should be allowed on the library tab"
    );
    app.change_tab(Tab::Schematic);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        !app.library_link_out_on_screen(),
        "switching to schematic should stop link-out attach"
    );
    app.webfs_open_bytes("maker.pdf", &bytes, &ctx);
    assert!(
        map_cache_err(load_by_url(url))?.is_none(),
        "a PDF dropped on another tab should not attach to a blocked link behind the library tab"
    );
    clear_test_page_store();
    Ok(())
}

#[test]
fn a_newcomer_cannot_attach_a_drop_while_the_import_window_is_open() -> Result<(), String> {
    let (ctx, mut app) = browser_app();
    use_test_page_store(BTreeMap::new());
    let url = "https://example.com/maker.pdf";
    let bytes = std::fs::read(crate::datasheet_reader::fixture_pdf_path())
        .map_err(|e| format!("read fixture pdf: {e}"))?;
    // The import window blocks link-out attach even when menus stay visible.
    open_import_dialog(&ctx, &mut app, "DXF drawing")?;
    app.open_datasheet(&ctx, url.to_owned());
    assert_eq!(
        app.datasheet.link_out_url(),
        Some(url),
        "the reader behind the window should be showing the blocked link"
    );
    assert!(
        !app.library_link_out_on_screen(),
        "an open import window should block link-out attach"
    );
    drop_pdf_on_app(&ctx, &mut app, bytes.clone());
    assert!(
        !app.datasheet_pane.has_document(),
        "the reader pane should not open a PDF taken by the import window"
    );
    let picked = app
        .edit
        .dialog
        .picked
        .as_ref()
        .ok_or("the import window should hold the dropped PDF")?;
    assert_eq!(
        picked.0, "dropped.pdf",
        "the import window should keep the dropped file name"
    );
    assert_eq!(
        picked.1, bytes,
        "the import window should keep the dropped bytes"
    );
    assert!(
        map_cache_err(load_by_url(url))?.is_none(),
        "a PDF dropped while import is open should not cache under the link behind the window"
    );
    clear_test_page_store();
    Ok(())
}

#[test]
fn a_newcomer_cannot_attach_a_drop_after_switching_library_page() -> Result<(), String> {
    let (ctx, mut app) = browser_app();
    use_test_page_store(BTreeMap::new());
    let url = "https://example.com/maker.pdf";
    let bytes = std::fs::read(crate::datasheet_reader::fixture_pdf_path())
        .map_err(|e| format!("read fixture pdf: {e}"))?;
    app.open_datasheet(&ctx, url.to_owned());
    assert!(
        app.library_link_out_on_screen(),
        "link-out attach should be allowed on the collections reader"
    );
    app.libws.page = Page::Overview;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        !app.library_link_out_on_screen(),
        "switching library page should stop link-out attach"
    );
    app.webfs_open_bytes("maker.pdf", &bytes, &ctx);
    assert!(
        map_cache_err(load_by_url(url))?.is_none(),
        "a PDF dropped after leaving collections should not cache under the old link"
    );
    clear_test_page_store();
    Ok(())
}

#[test]
fn a_newcomer_attaches_a_dropped_pdf_to_a_blocked_datasheet_link() -> Result<(), String> {
    let (ctx, mut app) = browser_app();
    use_test_page_store(BTreeMap::new());
    let url = "https://example.com/maker.pdf";
    let bytes = std::fs::read(crate::datasheet_reader::fixture_pdf_path())
        .map_err(|e| format!("read fixture pdf: {e}"))?;
    app.open_datasheet(&ctx, url.to_owned());
    assert_eq!(
        app.datasheet.link_out_url(),
        Some(url),
        "the blocked link should be showing before the drop"
    );
    drop_pdf_on_app(&ctx, &mut app, bytes.clone());
    let cached = map_cache_err(load_by_url(url))?
        .ok_or("the dropped PDF should be cached under the blocked link")?;
    assert_eq!(cached, bytes);
    assert_eq!(
        app.datasheet.link_out_url(),
        None,
        "after attach the library reader should load from cache instead of link-out"
    );
    assert!(
        !app.datasheet_pane.has_document(),
        "attach should load only the library reader, not the floating pane"
    );
    assert!(
        app.datasheet.has_document(),
        "the library reader should show the cached PDF without reopening the link"
    );
    assert!(
        waits_for_text(&ctx, &mut app, "of 1")?,
        "after the drop the cached link should render page one in the library reader"
    );
    assert!(
        waits_for_page_texture(&ctx, &mut app)?,
        "the library reader should paint a page texture after attach"
    );
    clear_test_page_store();
    Ok(())
}

#[test]
fn a_newcomer_can_clear_a_wrong_datasheet_attachment() -> Result<(), String> {
    let (ctx, mut app) = browser_app();
    use_test_page_store(BTreeMap::new());
    let url = "https://example.com/maker.pdf";
    let bytes = std::fs::read(crate::datasheet_reader::fixture_pdf_path())
        .map_err(|e| format!("read fixture pdf: {e}"))?;
    let other = fixture_pdf::padded_one_page_labeled(4096, "other");
    app.open_datasheet(&ctx, url.to_owned());
    app.webfs_open_bytes("maker.pdf", &bytes, &ctx);
    assert!(
        map_cache_err(load_by_url(url))?.is_some(),
        "the first drop should cache under the maker link"
    );
    click_label(&ctx, &mut app, &t!("library.datasheet_reader.forget_cache"))?;
    assert_eq!(
        app.datasheet.link_out_url(),
        Some(url),
        "clearing the saved copy should bring link-out back"
    );
    assert!(
        map_cache_err(load_by_url(url))?.is_none(),
        "the saved copy should be gone from page storage"
    );
    app.webfs_open_bytes("other.pdf", &other, &ctx);
    let cached = map_cache_err(load_by_url(url))?
        .ok_or("a second drop after clear should cache the new file")?;
    assert_eq!(cached, other);
    clear_test_page_store();
    Ok(())
}

fn label_visible(ctx: &egui::Context, app: &mut App, label: &str) -> Result<bool, String> {
    let out = frame(ctx, app, vec![], egui::Modifiers::NONE);
    Ok(centre_of(&out, label, f32::MAX).is_some())
}

#[test]
fn a_newcomer_still_opens_an_oversize_attach_in_the_library_reader() -> Result<(), String> {
    let (ctx, mut app) = browser_app();
    use_test_page_store(BTreeMap::new());
    let url = "https://example.com/maker.pdf";
    let border = (CACHE_CAP_BYTES * 3).div_ceil(4) as usize + 4096;
    let bytes = fixture_pdf::padded_one_page(border);
    app.open_datasheet(&ctx, url.to_owned());
    app.webfs_open_bytes("big.pdf", &bytes, &ctx);
    assert!(
        map_cache_err(load_by_url(url))?.is_none(),
        "an oversize attach should not be written to page storage"
    );
    assert!(
        app.datasheet.has_document(),
        "the library reader should still open an oversize dropped PDF"
    );
    assert!(
        waits_for_text(&ctx, &mut app, "of 1")?,
        "the oversize attach should render page one in the library reader"
    );
    assert!(
        !label_visible(&ctx, &mut app, &t!("library.datasheet_reader.forget_cache"))?,
        "an oversize attach that was not cached should not offer clear saved copy"
    );
    clear_test_page_store();
    Ok(())
}

#[test]
fn a_newcomer_is_refused_an_oversize_pdf_on_attach() -> Result<(), String> {
    let (ctx, mut app) = browser_app();
    use_test_page_store(BTreeMap::new());
    let url = "https://example.com/maker.pdf";
    let bytes = fixture_pdf::padded_one_page(gate::MAX_PDF_BYTES + 1);
    app.open_datasheet(&ctx, url.to_owned());
    app.webfs_open_bytes("huge.pdf", &bytes, &ctx);
    assert!(
        map_cache_err(load_by_url(url))?.is_none(),
        "a PDF over the byte limit should not be cached"
    );
    assert!(
        !app.datasheet.has_document(),
        "a PDF over the byte limit should not open in the library reader"
    );
    assert!(
        app.message.contains("too large"),
        "attach should report the size limit, got: {}",
        app.message
    );
    clear_test_page_store();
    Ok(())
}

#[test]
fn a_newcomer_is_refused_an_oversize_pdf_in_the_reader_pane() -> Result<(), String> {
    let (ctx, mut app) = browser_app();
    use_test_page_store(BTreeMap::new());
    let bytes = fixture_pdf::padded_one_page(gate::MAX_PDF_BYTES + 1);
    drop_pdf_on_app(&ctx, &mut app, bytes);
    assert!(
        !app.datasheet_pane.has_document(),
        "a PDF over the byte limit should not open in the floating reader pane"
    );
    assert!(
        app.message.contains("too large"),
        "the pane path should report the size limit, got: {}",
        app.message
    );
    clear_test_page_store();
    Ok(())
}

#[test]
fn a_newcomer_cannot_attach_a_drop_on_the_home_screen() -> Result<(), String> {
    let (ctx, mut app) = browser_app();
    use_test_page_store(BTreeMap::new());
    let url = "https://example.com/maker.pdf";
    let bytes = std::fs::read(crate::datasheet_reader::fixture_pdf_path())
        .map_err(|e| format!("read fixture pdf: {e}"))?;
    app.open_datasheet(&ctx, url.to_owned());
    app.home_open = true;
    drop_pdf_on_app(&ctx, &mut app, bytes);
    assert!(
        map_cache_err(load_by_url(url))?.is_none(),
        "a PDF dropped on the home screen should not attach to a blocked link behind it"
    );
    clear_test_page_store();
    Ok(())
}

#[test]
fn a_newcomer_does_not_see_clear_saved_copy_after_save_evicts_the_cache() -> Result<(), String> {
    let (ctx, mut app) = browser_app();
    use_test_page_store(BTreeMap::new());
    let url = "https://example.com/maker.pdf";
    let bytes = std::fs::read(crate::datasheet_reader::fixture_pdf_path())
        .map_err(|e| format!("read fixture pdf: {e}"))?;
    app.open_datasheet(&ctx, url.to_owned());
    app.webfs_open_bytes("maker.pdf", &bytes, &ctx);
    assert!(
        map_cache_err(load_by_url(url))?.is_some(),
        "the attach should be in page storage before save"
    );
    assert!(
        label_visible(&ctx, &mut app, &t!("library.datasheet_reader.forget_cache"))?,
        "clear saved copy should show while the cache still holds the PDF"
    );
    {
        let mut session = app
            .session
            .lock()
            .map_err(|_| "the session lock should open".to_string())?;
        session.project.library.notices.push("x".repeat(4_300_000));
    }
    let mut storage = MemoryStorage::default();
    eframe::App::save(&mut app, &mut storage);
    assert!(
        map_cache_err(load_by_url(url))?.is_none(),
        "browser save should evict the datasheet cache for a large design"
    );
    assert!(
        !label_visible(&ctx, &mut app, &t!("library.datasheet_reader.forget_cache"))?,
        "clear saved copy should hide when save evicted the cache but the PDF is still open"
    );
    assert!(
        waits_for_text(
            &ctx,
            &mut app,
            &t!("library.datasheet_reader.saved_copies_removed"),
        )?,
        "the library reader should say saved copies were removed for recovery"
    );
    clear_test_page_store();
    Ok(())
}

#[test]
fn a_newcomer_keeps_the_datasheet_cache_when_recovery_write_still_fails() -> Result<(), String> {
    use_test_page_store(BTreeMap::new());
    let url = "https://example.com/part.pdf";
    map_cache_err(store_pdf(fixture_pdf::padded_one_page(4096), Some(url), 0))?;
    map_cache_err(load_by_url(url))?.ok_or("the cache should hold the PDF before save")?;
    let (ctx, mut app) = browser_app();
    {
        let mut session = app
            .session
            .lock()
            .map_err(|_| "the session lock should open".to_string())?;
        session.project.library.notices.push("x".repeat(4_300_000));
    }
    let mut storage = RecoveryNeverSticksStorage(BTreeMap::new());
    eframe::App::save(&mut app, &mut storage);
    assert!(
        storage.get_string("recovery").is_none(),
        "page storage that refuses recovery should leave no recovery row"
    );
    assert!(
        map_cache_err(load_by_url(url))?.is_some(),
        "failed recovery save should put attached PDFs back in page storage"
    );
    let _ = ctx;
    clear_test_page_store();
    Ok(())
}

#[test]
fn a_newcomer_save_clears_the_datasheet_cache_when_recovery_write_fails() -> Result<(), String> {
    use_test_page_store(BTreeMap::new());
    let url = "https://example.com/part.pdf";
    map_cache_err(store_pdf(fixture_pdf::padded_one_page(4096), Some(url), 0))?;
    map_cache_err(load_by_url(url))?.ok_or("the cache should hold the PDF before save")?;
    let (ctx, mut app) = browser_app();
    let mut storage = RecoveryFailsWhileDatasheetBlobsStorage(BTreeMap::new());
    eframe::App::save(&mut app, &mut storage);
    assert!(
        storage.get_string("recovery").is_some(),
        "browser save should clear the datasheet cache and retry when recovery did not stick"
    );
    assert!(
        map_cache_err(load_by_url(url))?.is_none(),
        "retry should clear cached PDFs so recovery can be stored"
    );
    let _ = ctx;
    clear_test_page_store();
    Ok(())
}

#[test]
fn a_newcomer_save_yields_datasheet_cache_before_writing_recovery() -> Result<(), String> {
    use_test_page_store(BTreeMap::new());
    let url = "https://example.com/part.pdf";
    map_cache_err(store_pdf(
        fixture_pdf::padded_one_page(900 * 1024),
        Some(url),
        0,
    ))?;
    map_cache_err(load_by_url(url))?.ok_or("the cache should hold the PDF before save")?;
    let (ctx, mut app) = browser_app();
    {
        let mut session = app
            .session
            .lock()
            .map_err(|_| "the session lock should open".to_string())?;
        session.project.library.notices.push("x".repeat(3_100_000));
    }
    let mut storage = RecoveryAfterYieldStorage {
        map: BTreeMap::new(),
        recovery_attempts_while_blobs: std::cell::Cell::new(0),
    };
    eframe::App::save(&mut app, &mut storage);
    assert_eq!(
        storage.recovery_attempts_while_blobs.get(),
        0,
        "browser save should yield datasheet cache before the first recovery write"
    );
    assert!(
        map_cache_err(load_by_url(url))?.is_none(),
        "browser save should yield datasheet cache before writing recovery"
    );
    assert!(
        storage.get_string("recovery").is_some(),
        "recovery JSON should still be written after yield"
    );
    let _ = ctx;
    clear_test_page_store();
    Ok(())
}

#[test]
fn a_newcomer_loads_a_cached_datasheet_from_browser_storage() -> Result<(), String> {
    let (ctx, mut app) = browser_app();
    use_test_page_store(BTreeMap::new());
    let url = "https://example.com/cached.pdf";
    let bytes = std::fs::read(crate::datasheet_reader::fixture_pdf_path())
        .map_err(|e| format!("read fixture pdf: {e}"))?;
    map_cache_err(store_pdf(bytes, Some(url), 0))?;
    app.open_datasheet(&ctx, url.to_owned());
    assert!(
        waits_for_text(&ctx, &mut app, "of 1")?,
        "a cached web datasheet should render page one in the library reader"
    );
    assert_eq!(
        app.datasheet.link_out_url(),
        None,
        "a cached document should show the source link instead of link-out"
    );
    let out = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let at = centre_of(&out, url, f32::MAX).ok_or("cached source URL should be visible")?;
    let mut opened_new_tab = false;
    for pressed in [true, false] {
        let out = frame(
            &ctx,
            &mut app,
            vec![
                egui::Event::PointerMoved(at),
                egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            egui::Modifiers::NONE,
        );
        opened_new_tab |= out
            .platform_output
            .commands
            .iter()
            .any(|c| matches!(c, egui::OutputCommand::OpenUrl(u) if u.new_tab));
    }
    assert!(
        opened_new_tab,
        "the cached source URL should open in a new tab"
    );
    clear_test_page_store();
    Ok(())
}

#[test]
fn a_newcomer_picks_a_pdf_with_the_web_file_picker() -> Result<(), String> {
    let (ctx, mut app, staged) = browser_app_with_picker();
    use_test_page_store(BTreeMap::new());
    let bytes = std::fs::read(crate::datasheet_reader::fixture_pdf_path())
        .map_err(|e| format!("read fixture pdf: {e}"))?;
    pick_via_file_open_menu(&ctx, &mut app, &staged, "datasheet.pdf", bytes)?;
    assert!(
        app.datasheet_pane.has_document(),
        "a PDF from the file picker should open in the floating reader pane"
    );
    assert!(
        waits_for_text(&ctx, &mut app, "of 1")?,
        "the picker PDF should render page one"
    );
    assert!(
        app.message.contains("datasheet.pdf"),
        "the status line should name the opened PDF, got: {}",
        app.message
    );
    clear_test_page_store();
    Ok(())
}

#[test]
fn a_newcomer_picks_a_pdf_from_the_file_menu_while_the_library_datasheet_reader_shows()
-> Result<(), String> {
    let (ctx, mut app, staged) = browser_app_with_picker();
    use_test_page_store(BTreeMap::new());
    let url = "https://example.com/maker.pdf";
    app.open_datasheet(&ctx, url.to_owned());
    assert!(
        label_visible(&ctx, &mut app, "File")?,
        "the File menu should stay visible while the library datasheet reader shows"
    );
    let bytes = std::fs::read(crate::datasheet_reader::fixture_pdf_path())
        .map_err(|e| format!("read fixture pdf: {e}"))?;
    pick_via_file_open_menu(&ctx, &mut app, &staged, "maker.pdf", bytes.clone())?;
    let cached = map_cache_err(load_by_url(url))?
        .ok_or("the picked PDF should cache under the blocked link")?;
    assert_eq!(cached, bytes);
    assert_eq!(
        app.datasheet.link_out_url(),
        None,
        "after attach the library reader should load from cache instead of link-out"
    );
    assert!(
        waits_for_text(&ctx, &mut app, "of 1")?,
        "the picked PDF should render page one in the library reader"
    );
    clear_test_page_store();
    Ok(())
}
