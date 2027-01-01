//! PCBCraft Open and Save against cloud storage through CollabCraft.
//!
//! The pages are `craft_ui::cloud` and the share dialog is `craft_ui::share`.
//! This file holds what only PCBCraft can answer: document bytes, dirty state
//! and shell hooks.

pub use craft_cloud::{Capability, Entry, EntryKind};
pub use craft_ui::cloud::{
    Account, Busy, CloudApp, CloudBackend, CloudFiles, Conflict, CopyFormat, Destination,
    DocumentKind, Event, Fault, Folder, GitView, Job, Link, Origin, Post, Source, UNAVAILABLE,
    available, browse, can_converse, conflict_modal, destination_name, has_target, link,
    open_entry, open_page, origin, parent_of, prefers_cloud, progress, pump, reload_active, save,
    save_as, save_page, share_button, shares, sign_in, sign_out, start, who,
};

use std::collections::HashMap;

use craft_ui::share::{ShareBackend, ShareDialog, ShareLabels};
use egui::{Color32, Painter, Rect, Stroke, StrokeKind, pos2};
use pcbcraft_io::{OpenKind, open_document, save_bytes};

use crate::App;
use pcbcraft_text::t;

const OPENS: [&str; 2] = ["pcbcraft", "json"];
const MIMES: [&str; 2] = ["application/x-pcbcraft", "application/json"];

/// Stable substring of [`craft_ui::cloud::save`] when the open entry is not writable.
#[cfg(test)]
pub(crate) const READ_ONLY_SAVE_REFUSAL_MARK: &str = "reading only";

/// Opens a URL in the user browser for cloud sign-in and provider linking.
pub(crate) type CloudOpenUrl = Box<dyn Fn(&str)>;

/// How PCBCraft names and recognises design files in cloud Open and Save.
pub const DESIGN: DocumentKind = DocumentKind {
    extensions: &OPENS,
    mimes: &MIMES,
    noun: "design",
    default_extension: "pcbcraft",
};

/// Last saved revision per open design uid, until cloud Save confirms it.
pub type Sent = HashMap<u64, u64>;

/// True when this cloud entry is a design file PCBCraft can open.
pub fn opens(entry: &Entry) -> bool {
    craft_ui::cloud::opens(entry, DESIGN)
}

/// Default filename for a design the user typed without an extension.
pub fn design_name(typed: &str) -> String {
    craft_ui::cloud::document_name(typed, DESIGN)
}

/// JSON snapshot of cloud connection state for diagnostics and assistant tools.
pub fn status(app: &App) -> serde_json::Value {
    craft_ui::cloud::report(app)
}

/// Export formats offered when copying a cloud design to another destination.
pub fn copies() -> Vec<CopyFormat> {
    Vec::new()
}

/// The service base URL: the first non-blank cloud variable, in one order for every caller.
pub fn service_url_from(read: impl Fn(&str) -> Option<String>) -> Option<String> {
    ["COLLABCRAFT_URL", "PCBCRAFT_CLOUD_URL", "CRAFT_CLOUD_URL"]
        .into_iter()
        .filter_map(read)
        .map(|value| value.trim().to_owned())
        .find(|value| !value.is_empty())
}

fn service_host() -> String {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window()
            .and_then(|w| w.location().host().ok())
            .unwrap_or_default()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        service_url_from(|key| std::env::var(key).ok())
            .map(|value| {
                value
                    .trim_end_matches('/')
                    .trim_start_matches("https://")
                    .trim_start_matches("http://")
                    .to_owned()
            })
            .unwrap_or_default()
    }
}

/// Shows the cloud Save As window when `App::cloud_save_window` is set.
pub fn save_window(app: &mut App, ctx: &egui::Context) {
    if !app.cloud_save_window {
        return;
    }
    let mut open = app.cloud_save_window;
    egui::Window::new(t!("cloud.save_title"))
        .open(&mut open)
        .show(ctx, |ui| {
            if save_page(app, ui) {
                app.cloud_save_window = false;
            }
        });
    app.cloud_save_window = open;
}

/// The share dialog's words from the catalog.
pub(crate) fn share_labels() -> ShareLabels {
    ShareLabels {
        title: t!("cloud.share.title"),
        share: t!("cloud.share.share"),
        send: t!("cloud.share.share"),
        shared_with: t!("cloud.share.shared_with"),
        recipients: t!("cloud.share.recipients"),
        recipient_hint: t!("cloud.share.recipient_hint"),
        save_first: t!("cloud.share.save_first"),
        ..Default::default()
    }
}

impl App {
    /// Attach the cloud and share services and look up the account. Until this
    /// runs, no cloud control is shown.
    pub fn with_cloud_service(
        mut self,
        cloud: impl CloudBackend + 'static,
        share: impl ShareBackend + 'static,
    ) -> Self {
        self.cloud.connect(cloud);
        self.share.connect(share);
        start(&mut self);
        self
    }

    /// Cloud entry id for the open design, when it is stored in the cloud.
    pub(crate) fn cloud_share_document_id(&self) -> Option<&str> {
        self.cloud
            .origins
            .get(&self.design_uid)
            .filter(|origin| !origin.entry.id.is_empty())
            .map(|origin| origin.entry.id.as_str())
    }

    /// The open design was replaced by one from elsewhere. A new uid leaves the
    /// old cloud entry behind, so Save can never write this design over it.
    pub(crate) fn cloud_document_replaced(&mut self) {
        let old = self.design_uid;
        self.cloud.origins.remove(&old);
        self.cloud_sent.remove(&old);
        self.design_uid = self.design_uid.saturating_add(1).max(1);
        self.drop_sheet_output_run();
        self.clear_part_service_pick();
    }

    /// Open the share dialog on the open cloud document.
    pub(crate) fn open_share_dialog(&mut self) {
        let Some(id) = self.cloud_share_document_id().map(str::to_owned) else {
            return;
        };
        let name = self.project.name.clone();
        self.share.open(&id, &name);
    }

    /// Draw the share dialog, with its recipient field named for screen readers.
    pub(crate) fn share_frame(&mut self, ctx: &egui::Context) {
        self.share.show(ctx);
        if self.share.is_open() {
            ctx.accesskit_node_builder(ShareDialog::query_field_id(), |node| {
                node.set_label(t!("cloud.share.recipients"));
            });
        }
    }

    /// Account badge when a service is wired, else whoever shares the room.
    pub(crate) fn cloud_title_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if self.cloud.available() {
                who(self, ui);
            }
            if self.presence_bar.shared() {
                crate::presence_bar::show_presence(ui, &mut self.presence_bar);
            }
        });
    }
}

impl CloudApp for App {
    fn cloud(&self) -> &CloudFiles {
        &self.cloud
    }

    fn cloud_mut(&mut self) -> &mut CloudFiles {
        &mut self.cloud
    }

    fn kind(&self) -> DocumentKind {
        DESIGN
    }

    fn active(&self) -> Option<u64> {
        Some(self.design_uid)
    }

    fn title(&self, _uid: u64) -> String {
        self.project.name.clone()
    }

    fn open_bytes(&mut self, name: &str, bytes: Vec<u8>) -> Result<Option<u64>, String> {
        let kind = open_document(&bytes, name)?;
        let OpenKind::Project(mut project) = kind else {
            return Err(t!("cloud.open.not_a_design", name = name));
        };
        let stem = std::path::Path::new(name)
            .file_stem()
            .map(|s| s.to_string_lossy().trim().to_owned())
            .unwrap_or_default();
        if project.name.trim().is_empty() && !stem.is_empty() {
            project.name = stem;
        }
        {
            let mut session = self
                .session
                .lock()
                .map_err(|_| "session unavailable".to_string())?;
            session.replace(*project).map_err(|e| e.to_string())?;
        }
        self.refresh();
        self.select(None);
        self.path = name.to_owned();
        self.saved_revision = Some(self.revision);
        self.cloud_document_replaced();
        self.assistant_design_opened("open");
        self.needs_fit = true;
        self.files_home.error.clear();
        self.change_tab(crate::Tab::Schematic);
        self.home_open = false;
        Ok(Some(self.design_uid))
    }

    fn encode(&mut self, uid: u64, _into: Destination<'_>) -> Result<Vec<u8>, String> {
        let project = self
            .session
            .lock()
            .map_err(|_| "session unavailable".to_string())?
            .project
            .clone();
        project.validate().map_err(|e| e.to_string())?;
        let bytes = save_bytes(&project)?;
        self.cloud_sent.insert(uid, self.revision);
        Ok(bytes)
    }

    fn close(&mut self, _uid: u64) {}

    fn mark_saved(&mut self, uid: u64) {
        if let Some(revision) = self.cloud_sent.remove(&uid) {
            self.saved_revision = Some(revision);
        }
    }

    fn drop_pending(&mut self, uid: u64) {
        self.cloud_sent.remove(&uid);
    }

    fn go_to_save_as(&mut self) {
        self.cloud_save_window = true;
    }

    fn ready_to_save(&mut self) -> bool {
        true
    }

    fn sharing(&mut self) -> &mut craft_ui::share::ShareDialog {
        &mut self.share
    }

    fn presence(&mut self) -> &mut craft_ui::presence::PresenceBar {
        &mut self.presence_bar
    }

    fn paint_icon(&self, painter: &Painter, rect: Rect, kind: EntryKind, colour: Color32) {
        let r = rect.shrink(rect.width() * 0.16);
        if kind == EntryKind::Folder {
            let tab = Rect::from_min_max(
                r.min,
                pos2(r.min.x + r.width() * 0.45, r.min.y + r.height() * 0.3),
            );
            painter.rect_filled(tab, 1.0, colour);
            let body = Rect::from_min_max(pos2(r.min.x, r.min.y + r.height() * 0.2), r.max);
            painter.rect_filled(body, 2.0, colour);
        } else {
            painter.rect_stroke(r, 2.0, Stroke::new(1.3, colour), StrokeKind::Inside);
            for i in 1..=2 {
                let y = r.min.y + r.height() * (i as f32 / 3.0);
                painter.line_segment(
                    [pos2(r.min.x + 3.0, y), pos2(r.max.x - 3.0, y)],
                    Stroke::new(1.0, colour),
                );
            }
        }
    }

    fn open_url(&self, url: &str) {
        if let Some(open) = &self.cloud_open_url {
            open(url);
        }
    }

    fn say(&mut self, text: String) {
        self.message = text;
    }

    fn toast(&mut self, text: String) {
        self.message = text;
    }

    fn app_name(&self) -> &str {
        "PCBCraft"
    }

    fn tr(&self, text: &str) -> String {
        if text.starts_with("cloud.") {
            return pcbcraft_text::lookup(text, &[]);
        }
        text.to_owned()
    }

    fn service(&self) -> String {
        service_host()
    }

    fn save_note(&self) -> Option<String> {
        Some(CloudApp::tr(self, "cloud.save_note"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use craft_ui::cloud::{CloudBackend, Event, Fault, Job, Post, origin};
    use pcbcraft_io::save_bytes;
    use serde_json::json;

    fn sample_bytes() -> Result<Vec<u8>, String> {
        save_bytes(
            &pcbcraft_engine::Session::sample()
                .map_err(|e| e.to_string())?
                .project,
        )
    }

    struct Recorder(std::sync::Arc<std::sync::Mutex<Vec<Job>>>);

    impl CloudBackend for Recorder {
        fn submit(&self, job: Job, post: Post) {
            let answer = match &job {
                Job::Account => Some(Event::Account(Ok(Account {
                    display: "Test".into(),
                    capabilities: vec![Capability::Files, Capability::Etags],
                    provider_linked: true,
                    git: None,
                }))),
                Job::Read { entry, into } => Some(Event::Read {
                    entry: entry.clone(),
                    into: *into,
                    bytes: sample_bytes().map_err(Fault::Refused),
                }),
                _ => None,
            };
            if let Ok(mut jobs) = self.0.lock() {
                jobs.push(job);
            }
            if let Some(event) = answer {
                post.send(event);
            }
        }
    }

    fn wired() -> (App, std::sync::Arc<std::sync::Mutex<Vec<Job>>>) {
        let jobs = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let mut app = crate::e2e::support::create_app(
            pcbcraft_mcp::shared(pcbcraft_engine::Session::default()),
            crate::Preferences::default(),
            None,
            None,
        );
        app.cloud.connect(Recorder(jobs.clone()));
        (app, jobs)
    }

    #[test]
    fn a_cookie_auth_backend_answers_account_without_device_flow() -> Result<(), String> {
        let (mut app, jobs) = wired();
        start(&mut app);
        let ctx = egui::Context::default();
        pump(&mut app, &ctx);
        let jobs = jobs.lock().map_err(|_| "job recorder lock".to_string())?;
        assert!(
            jobs.iter().any(|j| matches!(j, Job::Account)),
            "account job submitted"
        );
        drop(jobs);
        assert!(
            app.cloud
                .account
                .as_ref()
                .is_some_and(|a| a.provider_linked)
        );
        Ok(())
    }

    #[test]
    fn the_first_set_cloud_variable_wins() {
        let set = [("PCBCRAFT_CLOUD_URL", "b"), ("COLLABCRAFT_URL", " a ")];
        let read = |key: &str| {
            set.iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| (*v).to_owned())
        };
        assert_eq!(service_url_from(read), Some("a".to_owned()));
        assert_eq!(service_url_from(|_| Some("  ".to_owned())), None);
    }

    #[test]
    fn replacing_the_open_document_does_not_grow_cloud_origins() -> Result<(), String> {
        use craft_cloud::{Entry, EntryKind};
        use craft_ui::cloud::Origin;

        let (mut app, _) = wired();
        let file = Entry {
            id: "mine/a.pcbcraft".into(),
            room: "room:mine/a.pcbcraft".into(),
            name: "a.pcbcraft".into(),
            path: "/mine/a.pcbcraft".into(),
            kind: EntryKind::File,
            size: None,
            modified: None,
            mime: None,
            etag: None,
            writable: true,
            shared_by: None,
        };
        app.cloud
            .origins
            .insert(app.design_uid, Origin { entry: file });
        for _ in 0..10 {
            app.cloud_document_replaced();
        }
        if app.cloud.origins.is_empty() {
            return Ok(());
        }
        Err(format!(
            "replacing the document should drop stale cloud origins, still have {}",
            app.cloud.origins.len()
        ))
    }

    #[test]
    fn opening_cloud_bytes_repeatedly_does_not_grow_cloud_origins() -> Result<(), String> {
        use craft_cloud::{Entry, EntryKind};
        use craft_ui::cloud::Origin;

        let mut app = crate::e2e::support::create_app(
            pcbcraft_mcp::shared(pcbcraft_engine::Session::default()),
            crate::Preferences::default(),
            None,
            None,
        );
        app.tool_call(
            "component.add",
            json!({"kind":"resistor","position":{"x":1.0,"y":2.0}}),
        );
        let uid = app.design_uid;
        let bytes = CloudApp::encode(&mut app, uid, Destination::new("cloud.pcbcraft"))?;
        for round in 0..10u64 {
            let opened = CloudApp::open_bytes(&mut app, "cloud.pcbcraft", bytes.clone())?
                .ok_or_else(|| "open_bytes should return a new design uid".to_string())?;
            let file = Entry {
                id: format!("mine/{round}.pcbcraft"),
                room: format!("room:mine/{round}.pcbcraft"),
                name: format!("{round}.pcbcraft"),
                path: format!("/mine/{round}.pcbcraft"),
                kind: EntryKind::File,
                size: None,
                modified: None,
                mime: None,
                etag: None,
                writable: true,
                shared_by: None,
            };
            app.cloud.origins.insert(opened, Origin { entry: file });
        }
        if app.cloud.origins.len() == 1 {
            return Ok(());
        }
        Err(format!(
            "each cloud open should drop the previous origin, still have {}",
            app.cloud.origins.len()
        ))
    }

    #[test]
    fn read_only_cloud_save_refusal_stays_recognizable() -> Result<(), String> {
        use craft_cloud::{Entry, EntryKind};

        let (mut app, _) = wired();
        start(&mut app);
        let theirs = Entry {
            id: "shared/team.pcbcraft".into(),
            room: "room:shared/team.pcbcraft".into(),
            name: "team.pcbcraft".into(),
            path: "/shared/team.pcbcraft".into(),
            kind: EntryKind::File,
            size: None,
            modified: None,
            mime: None,
            etag: None,
            writable: false,
            shared_by: Some("Owner".into()),
        };
        open_entry(&mut app, theirs, None);
        let ctx = egui::Context::default();
        pump(&mut app, &ctx);
        let cloud_origin = origin(&app).ok_or("read-only cloud open should record an origin")?;
        if cloud_origin.entry.writable {
            return Err("origin should be the read-only shared entry".into());
        }
        let why = match save(&mut app) {
            Err(why) => why,
            Ok(_) => return Err("read-only cloud save should refuse".into()),
        };
        if why.contains(READ_ONLY_SAVE_REFUSAL_MARK) {
            Ok(())
        } else {
            Err(format!("read-only save should name reading only: {why}"))
        }
    }

    #[test]
    fn cloud_bytes_round_trip_marks_saved_revision() -> Result<(), String> {
        let mut app = crate::e2e::support::create_app(
            pcbcraft_mcp::shared(pcbcraft_engine::Session::default()),
            crate::Preferences::default(),
            None,
            None,
        );
        app.tool_call(
            "component.add",
            json!({"kind":"resistor","position":{"x":1.0,"y":2.0}}),
        );
        let uid = app.design_uid;
        let bytes = CloudApp::encode(&mut app, uid, Destination::new("round.pcbcraft"))?;
        CloudApp::mark_saved(&mut app, uid);
        assert_eq!(app.saved_revision, Some(app.revision));
        let opened = CloudApp::open_bytes(&mut app, "round.pcbcraft", bytes)?
            .ok_or_else(|| "open_bytes should return a new design uid".to_string())?;
        assert_ne!(opened, uid);
        Ok(())
    }
}
