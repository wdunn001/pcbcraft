//! Stories for what the browser build promises and what it hides (issue #752).
//!
//! A newcomer in the browser is told that edits are kept in this browser. The page storage
//! is a test double here: it records what the app saves, and the web entry point reads the
//! same key back at start. The Manufacture page hides the plot folder box because a
//! browser has no folder to read.
//!
//! # Dependencies
//! - crates/ui-egui/src/browser.rs
//! - crates/ui-egui/src/workspace.rs
//! - apps/pcbcraft-web/src/main.rs
//! - crates/ui-egui/src/browser_recovery.rs
use super::super::browser_recovery::{
    apply_browser_recovery_banner, demo_session, opening_session, recovery_project_from_storage,
};
use super::super::*;
use super::support::*;
use eframe::Storage as _;
use pcbcraft_mcp::{MemHost, ProjectHost};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

#[derive(Clone)]
struct BytesHost(Rc<RefCell<MemHost>>);

/// Contract: crates/mcp/src/project_host.rs
impl ProjectHost for BytesHost {
    fn takes_bytes(&self) -> bool {
        true
    }
    fn pick_open(&mut self) -> Option<(String, Vec<u8>)> {
        self.0.borrow_mut().pick_open()
    }
    fn save_download(&mut self, filename: &str, bytes: &[u8]) -> Result<(), String> {
        self.0.borrow_mut().save_download(filename, bytes)
    }
}

/// Page storage kept in memory, standing in for the browser's local storage.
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

/// Page storage that accepts preferences but refuses the `recovery` write.
#[derive(Default)]
struct RefusingRecoveryStorage(BTreeMap<String, String>);

impl eframe::Storage for RefusingRecoveryStorage {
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

fn app_in(browser: bool) -> App {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.browser = browser;
    app.refresh();
    app
}

#[test]
fn a_newcomer_in_the_browser_reads_the_status_bar_without_desktop_only_wording()
-> Result<(), String> {
    let start = browser::start_message();
    assert!(
        !start.to_ascii_lowercase().contains("desktop app"),
        "the opening status line: {start}"
    );
    let refusal = browser::refusal();
    assert!(
        !refusal.to_ascii_lowercase().contains("desktop app"),
        "the export refusal line: {refusal}"
    );
    let mut app = app_in(true);
    assert!(
        app.library.refuse_installed_roots,
        "browser stories must refuse installed library folders"
    );
    let ctx = egui::Context::default();
    for _ in 0..2 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        !paints_text(&ctx, &mut app, "desktop app")?,
        "the status strip at start: {}",
        app.message
    );
    app.tool_call("export", json!({"path": "x.pcbcraft"}));
    assert!(
        paints_text(&ctx, &mut app, "cannot be used in the browser yet")?,
        "export refusal on screen: {}",
        app.message
    );
    let installed = pcbcraft_text::Catalog::english()
        .get("library.request.installed_library_browsing_is_available");
    assert!(
        !installed.to_ascii_lowercase().contains("desktop app"),
        "the installed-library line: {installed}"
    );
    app.open_library_sources();
    let ready = waits_until(&ctx, &mut app, |app| {
        app.library.sources.is_some() && app.library.pending.is_none()
    });
    if !ready {
        return Err("the Sources page never settled".into());
    }
    for _ in 0..2 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        paints_text(&ctx, &mut app, &installed)?,
        "installed-library notice on the Sources page: {}",
        app.library.error
    );
    assert!(
        !paints_text(&ctx, &mut app, "desktop app")?,
        "the Sources page does not send people to the desktop app"
    );
    Ok(())
}

#[test]
fn a_newcomer_in_the_browser_downloads_a_project_library_export() -> Result<(), String> {
    let inner = Rc::new(RefCell::new(MemHost::new()));
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None)
        .with_project_host(Box::new(BytesHost(inner.clone())));
    app.browser = true;
    assert!(
        app.tool_call("sample_design", json!({})),
        "sample design loads: {}",
        app.message
    );
    assert!(
        app.tool_call(
            "library.footprint.generate",
            json!({
                "family": "chip_2terminal",
                "name": "R_export_test",
                "pitch": 1.0,
                "pin_count": 2,
                "body_x": 2.0,
                "body_y": 1.25,
                "body_z": 0.5
            }),
        ),
        "a footprint is added to the project library: {}",
        app.message
    );
    app.refresh();
    app.open_library_sources();
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        paints_text_tall(&ctx, &mut app, "R_export_test")?,
        "the project library lists the generated footprint"
    );
    // The row sits below the fold, so press it on a screen tall enough for the whole page.
    tap_id(&ctx, &mut app, "button:Export")?;
    for _ in 0..2 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        !paints_text(&ctx, &mut app, "desktop app")?,
        "library export must not send people to the desktop app"
    );
    let downloads = inner.borrow().downloads.clone();
    assert!(
        downloads
            .iter()
            .any(|(name, bytes)| name == "R_export_test.kicad_mod" && !bytes.is_empty()),
        "library export should hand R_export_test.kicad_mod to the host for download: {:?}",
        app.library.editor.notice
    );
    Ok(())
}

#[test]
fn a_newcomer_in_the_browser_is_told_the_truth_about_where_edits_go() -> Result<(), String> {
    let said = browser::start_message();
    assert!(
        said.contains("edits are kept in this browser until the storage is cleared"),
        "the opening line says where edits stay: {said}"
    );
    let mut app = app_in(true);
    app.tool_call(
        "component.add",
        json!({"kind":"resistor","position":{"x":99,"y":88}}),
    );
    assert!(
        app.project
            .components
            .iter()
            .any(|c| (c.position.x - 99.0).abs() < 0.01),
        "the edit is made: {}",
        app.message
    );
    let mut storage = MemoryStorage::default();
    eframe::App::save(&mut app, &mut storage);
    let saved = storage
        .get_string("recovery")
        .ok_or("the browser build saves a copy of the project in page storage")?;
    let project: pcbcraft_doc::Project =
        serde_json::from_str(&saved).map_err(|e| format!("the saved copy reads back: {e}"))?;
    assert!(
        project
            .components
            .iter()
            .any(|c| (c.position.x - 99.0).abs() < 0.01),
        "the saved copy holds the edit"
    );
    Ok(())
}

#[test]
fn the_desktop_build_does_not_write_a_project_copy_into_page_storage() -> Result<(), String> {
    let mut app = app_in(false);
    app.tool_call(
        "component.add",
        json!({"kind":"resistor","position":{"x":99,"y":88}}),
    );
    let mut storage = MemoryStorage::default();
    eframe::App::save(&mut app, &mut storage);
    assert!(
        storage.get_string("recovery").is_none(),
        "the desktop build keeps its copy in the recovery folder"
    );
    Ok(())
}

#[test]
fn a_newcomer_in_the_browser_is_not_offered_a_plot_folder_that_cannot_open() -> Result<(), String> {
    for (browser, shown) in [(false, true), (true, false)] {
        let mut app = app_in(browser);
        app.tool_call("sample_design", json!({}));
        app.change_tab(Tab::PlotFiles);
        let ctx = egui::Context::default();
        for _ in 0..3 {
            frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        }
        assert_eq!(
            paints_text(&ctx, &mut app, "Plot folder")?,
            shown,
            "the plot folder box on the Manufacture page, browser build {browser}"
        );
    }
    Ok(())
}

#[test]
fn a_newcomer_is_told_when_the_browser_refuses_to_save_recovery_for_a_small_design()
-> Result<(), String> {
    let mut app = app_in(true);
    app.tool_call("sample_design", json!({}));
    let mut storage = RefusingRecoveryStorage::default();
    eframe::App::save(&mut app, &mut storage);
    assert!(
        storage.get_string("recovery").is_none(),
        "recovery storage stays empty when the browser refuses the write"
    );
    let failed = pcbcraft_text::Catalog::english().get("web.recovery.off.failed");
    let ctx = egui::Context::default();
    for _ in 0..2 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        paints_text(&ctx, &mut app, &failed)?,
        "the persistent warning tells them recovery did not save: {}",
        app.message
    );
    let unrelated = "sample status unrelated to recovery";
    app.message = unrelated.into();
    for _ in 0..2 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        paints_text(&ctx, &mut app, &failed)?,
        "the top warning still shows recovery did not save when the status line says something else"
    );
    eframe::App::save(&mut app, &mut storage);
    assert_eq!(
        app.message, unrelated,
        "a second failed save must not replace another status message"
    );
    Ok(())
}

#[test]
fn a_newcomer_is_told_when_recovery_is_off_because_the_design_is_too_large() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared.clone(), Preferences::default(), None, None);
    app.browser = true;
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let chunk = "x".repeat(256 * 1024);
    {
        let mut session = shared.lock().map_err(|e| e.to_string())?;
        for index in 0..32 {
            session.project.files.push(pcbcraft_doc::EmbeddedFile {
                name: format!("f{index:02}"),
                data: chunk.clone(),
                encoding: String::new(),
            });
        }
        session.revision += 1;
    }
    app.refresh();
    let mut storage = MemoryStorage::default();
    eframe::App::save(&mut app, &mut storage);
    assert!(
        storage.get_string("recovery").is_none(),
        "recovery storage stays empty when the design is too large"
    );
    let too_large = pcbcraft_text::Catalog::english().get("web.recovery.off.too_large");
    let ctx = egui::Context::default();
    for _ in 0..2 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        paints_text(&ctx, &mut app, &too_large)?,
        "the persistent warning tells them recovery is off for size: {}",
        app.message
    );
    let unrelated = "sample status unrelated to recovery";
    app.message = unrelated.into();
    for _ in 0..2 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        paints_text(&ctx, &mut app, &too_large)?,
        "the top warning still shows recovery is off for size when the status line says something else"
    );
    Ok(())
}

/// A newcomer edits in the browser, the page saves to its storage, and after a reload the
/// edit is back. The reload is a new app whose session is filled from the stored copy, the
/// same read the web entry point makes at start (`opening_session` in `apps/pcbcraft-web`).
#[test]
fn a_newcomer_reloads_the_browser_page_and_finds_the_edit() -> Result<(), String> {
    let mut before = app_in(true);
    before.tool_call("sample_design", json!({}));
    before.tool_call(
        "component.add",
        json!({"kind":"resistor","position":{"x":99,"y":88}}),
    );
    let mut storage = MemoryStorage::default();
    eframe::App::save(&mut before, &mut storage);
    drop(before);

    let session = opening_session(Some(&storage));
    let mut after = App::create(
        pcbcraft_mcp::shared(session),
        Preferences::default(),
        None,
        None,
    );
    after.browser = true;
    apply_browser_recovery_banner(&mut after, Some(&storage));
    after.refresh();
    assert!(
        after
            .project
            .components
            .iter()
            .any(|c| (c.position.x - 99.0).abs() < 0.01 && (c.position.y - 88.0).abs() < 0.01),
        "the part added before the reload is where it was left"
    );
    Ok(())
}

fn app_after_reload(storage: &MemoryStorage) -> Result<App, String> {
    let session = opening_session(Some(storage));
    let mut app = App::create(
        pcbcraft_mcp::shared(session),
        Preferences::default(),
        None,
        None,
    );
    app.browser = true;
    apply_browser_recovery_banner(&mut app, Some(storage));
    app.refresh();
    Ok(app)
}

/// When storage holds garbage, the banner stays off even though a key is set.
#[test]
fn a_newcomer_is_not_told_their_last_session_came_back_from_garbage_storage() -> Result<(), String>
{
    let demo = pcbcraft_engine::Session::sample().map_err(|e| e.to_string())?;
    let mut storage = MemoryStorage::default();
    storage.set_string("recovery", "not a design".into());
    let mut app = App::create(
        pcbcraft_mcp::shared(demo),
        Preferences::default(),
        None,
        None,
    );
    app.browser = true;
    apply_browser_recovery_banner(&mut app, Some(&storage));
    app.refresh();
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        !app.browser_recovery_banner,
        "garbage in storage must not turn the banner on"
    );
    assert!(
        !paints_text(&ctx, &mut app, "Recovered your last session")?,
        "garbage in storage must not show the banner text"
    );
    Ok(())
}

/// After a reload, the browser tells the person their last session came back and lets them
/// discard it. After Discard, edits must survive two saves and a reload without bringing the
/// old design back.
#[test]
fn a_newcomer_is_told_their_last_session_came_back() -> Result<(), String> {
    let mut before = app_in(true);
    before.tool_call("sample_design", json!({}));
    before.tool_call(
        "component.add",
        json!({"kind":"resistor","position":{"x":99,"y":88}}),
    );
    let mut storage = MemoryStorage::default();
    eframe::App::save(&mut before, &mut storage);
    assert!(
        recovery_project_from_storage(&storage).is_some(),
        "recovery storage is present before the reload"
    );

    let mut app = app_after_reload(&storage)?;
    assert!(
        app.project
            .components
            .iter()
            .any(|c| (c.position.x - 99.0).abs() < 0.01),
        "the reloaded design still has the part that was added"
    );

    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        paints_text(&ctx, &mut app, "Recovered your last session")?,
        "the recovery banner is on screen"
    );
    authoring::tests::tap(&ctx, &mut app, "Discard")?;
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        app.project.components.is_empty(),
        "Discard leaves an empty design"
    );
    assert!(
        !app.browser_recovery_banner,
        "the banner goes away after Discard"
    );
    app.tool_call(
        "component.add",
        json!({"kind":"resistor","position":{"x":12,"y":34}}),
    );
    eframe::App::save(&mut app, &mut storage);
    let after_first = recovery_project_from_storage(&storage)
        .ok_or("the first save after Discard should store the edit, not only clear the old copy")?;
    assert!(
        after_first
            .components
            .iter()
            .any(|c| (c.position.x - 12.0).abs() < 0.01),
        "the first save after Discard must keep the new edit in storage"
    );
    eframe::App::save(&mut app, &mut storage);
    let stored = recovery_project_from_storage(&storage)
        .ok_or("the second save should still leave storage readable")?;
    assert!(
        stored
            .components
            .iter()
            .any(|c| (c.position.x - 12.0).abs() < 0.01 && (c.position.y - 34.0).abs() < 0.01),
        "storage should hold the edit made after Discard, not the old part"
    );
    assert!(
        !stored
            .components
            .iter()
            .any(|c| (c.position.x - 99.0).abs() < 0.01),
        "storage should not bring the discarded design back"
    );

    let after = app_after_reload(&storage)?;
    assert!(
        after
            .project
            .components
            .iter()
            .any(|c| (c.position.x - 12.0).abs() < 0.01),
        "a reload after Discard should open the post-discard edit"
    );
    Ok(())
}

/// After recovery reload, starting another design must not keep the recovery strip up.
#[test]
fn a_newcomer_opening_another_design_hides_the_recovery_banner() -> Result<(), String> {
    let mut before = app_in(true);
    before.tool_call("sample_design", json!({}));
    before.tool_call(
        "component.add",
        json!({"kind":"resistor","position":{"x":1,"y":2}}),
    );
    let mut storage = MemoryStorage::default();
    eframe::App::save(&mut before, &mut storage);

    let mut app = app_after_reload(&storage)?;
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        paints_text(&ctx, &mut app, "Recovered your last session")?,
        "the recovery banner should show after reload"
    );

    app.tool_call("new_design", json!({}));
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        !app.browser_recovery_banner,
        "new_design should hide the recovery banner"
    );
    assert!(
        !paints_text(&ctx, &mut app, "Recovered your last session")?,
        "the recovery banner text should leave the screen"
    );
    Ok(())
}

/// Discard clears storage; a reload must not show the recovery banner.
#[test]
fn a_newcomer_sees_no_recovery_banner_after_discard_and_reload() -> Result<(), String> {
    let mut before = app_in(true);
    before.tool_call("sample_design", json!({}));
    let mut storage = MemoryStorage::default();
    eframe::App::save(&mut before, &mut storage);
    let mut app = app_after_reload(&storage)?;
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        paints_text(&ctx, &mut app, "Recovered your last session")?,
        "the recovery banner should be on before Discard"
    );
    authoring::tests::tap(&ctx, &mut app, "Discard")?;
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    eframe::App::save(&mut app, &mut storage);
    assert!(
        recovery_project_from_storage(&storage).is_none(),
        "storage should be empty after Discard and save"
    );
    let mut after = app_after_reload(&storage)?;
    assert!(
        !after.browser_recovery_banner,
        "a reload after Discard must not turn the banner on"
    );
    for _ in 0..3 {
        frame(&ctx, &mut after, vec![], egui::Modifiers::NONE);
    }
    assert!(
        !paints_text(&ctx, &mut after, "Recovered your last session")?,
        "the banner text must stay off after Discard and reload"
    );
    Ok(())
}

/// Discard with no further edits reloads to the demo board through `opening_session`.
#[test]
fn a_newcomer_gets_the_demo_board_after_discard_and_reload() -> Result<(), String> {
    let mut before = app_in(true);
    before.tool_call("sample_design", json!({}));
    before.tool_call(
        "component.add",
        json!({"kind":"resistor","position":{"x":99,"y":88}}),
    );
    let mut storage = MemoryStorage::default();
    eframe::App::save(&mut before, &mut storage);
    let mut app = app_after_reload(&storage)?;
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    authoring::tests::tap(&ctx, &mut app, "Discard")?;
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    eframe::App::save(&mut app, &mut storage);
    assert!(
        recovery_project_from_storage(&storage).is_none(),
        "Discard with no edit must not leave recovery in storage"
    );
    let session = opening_session(Some(&storage));
    let demo = demo_session();
    assert!(
        !session.project.components.is_empty(),
        "opening_session should open the demo board with parts"
    );
    assert!(
        !session
            .project
            .components
            .iter()
            .any(|c| (c.position.x - 99.0).abs() < 0.01),
        "the discarded design must not come back"
    );
    assert_eq!(
        session.project.components.len(),
        demo.project.components.len(),
        "reload should match the demo board the web entry opens with"
    );
    Ok(())
}
