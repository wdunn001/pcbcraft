//! Stories for cloud open, share invites, save conflicts and read-only saves.

use super::super::{App, Preferences};
use super::support::{
    TallScope, frame, painted_text_at, paints_text, tap_at, tap_named_holding, type_into,
    waits_until,
};
use crate::cloud::{
    Account, CloudBackend, Event, Fault, Job, Post, READ_ONLY_SAVE_REFUSAL_MARK, has_target,
    open_entry, origin, save, start, status,
};
use crate::files_home::Command;
use craft_cloud::{Capability, Entry, EntryKind, Share, ShareTarget};
use craft_ui::share::{Answer, Replier, Request, ShareBackend};
use pcbcraft_io::{OpenKind, open_document, save_bytes};
use serde_json::json;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

fn sample_bytes() -> Result<Vec<u8>, String> {
    save_bytes(
        &pcbcraft_engine::Session::sample()
            .map_err(|e| e.to_string())?
            .project,
    )
}

/// The fake service: jobs it ran and shared rows only its SharedWithMe handler reads.
#[derive(Clone, Default)]
struct CloudLog {
    jobs: Arc<Mutex<Vec<Job>>>,
    server_shares: Arc<Mutex<Vec<Entry>>>,
}

impl CloudLog {
    fn push_share_on_server(&self, target: &ShareTarget) {
        let path = match target {
            ShareTarget::Email(addr) => format!("/shared/for-{addr}/design.pcbcraft"),
            _ => "/shared/design.pcbcraft".to_owned(),
        };
        if let Ok(mut list) = self.server_shares.lock() {
            list.push(entry(&path, false, Some("Owner")));
        }
    }
}

impl CloudBackend for CloudLog {
    fn submit(&self, job: Job, post: Post) {
        let answer = match &job {
            Job::Account => Some(Event::Account(Ok(Account {
                display: "Owner".to_owned(),
                capabilities: vec![
                    Capability::Files,
                    Capability::SharedWithMe,
                    Capability::Etags,
                    Capability::Sharing,
                    Capability::Contacts,
                    Capability::ShareNotify,
                ],
                provider_linked: true,
                git: None,
            }))),
            Job::List(_) => Some(Event::Listed {
                path: String::new(),
                entries: Ok(vec![entry("/mine/owned.pcbcraft", true, None)]),
            }),
            Job::SharedWithMe => Some(Event::Shared(Ok(self
                .server_shares
                .lock()
                .map(|rows| rows.clone())
                .unwrap_or_default()))),
            Job::Read { entry, into } => Some(Event::Read {
                entry: entry.clone(),
                into: *into,
                bytes: sample_bytes().map_err(Fault::Refused),
            }),
            Job::Write { uid, entry, .. } => {
                let saved = if entry.writable {
                    Ok(entry.clone())
                } else {
                    Err(Fault::Refused("reading only".to_owned()))
                };
                Some(Event::Saved {
                    uid: *uid,
                    entry: saved,
                })
            }
            Job::Create {
                uid, folder, name, ..
            } => {
                let path = if folder.is_empty() {
                    format!("/mine/{name}")
                } else {
                    format!("{folder}/{name}")
                };
                Some(Event::Saved {
                    uid: *uid,
                    entry: Ok(entry(&path, true, None)),
                })
            }
            _ => None,
        };
        if let Ok(mut log) = self.jobs.lock() {
            log.push(job);
        }
        if let Some(event) = answer {
            post.send(event);
        }
    }
}

/// Fake cloud storage keyed by path, with etags that move on when somebody else saves.
#[derive(Clone, Default)]
struct EtagCloudLog {
    jobs: Arc<Mutex<Vec<Job>>>,
    etags: Arc<Mutex<HashMap<String, String>>>,
    files: Arc<Mutex<HashMap<String, Vec<u8>>>>,
}

impl EtagCloudLog {
    fn etag_on_server(&self, path: &str, seed: Option<&str>) -> String {
        let Ok(mut map) = self.etags.lock() else {
            return seed.unwrap_or("v1").to_owned();
        };
        map.entry(path.to_owned())
            .or_insert_with(|| seed.unwrap_or("v1").to_owned())
            .clone()
    }

    fn set_etag_on_server(&self, path: &str, etag: &str) {
        if let Ok(mut map) = self.etags.lock() {
            map.insert(path.to_owned(), etag.to_owned());
        }
    }

    fn bump_server_after_somebody_else_saved(&self, path: &str) {
        let current = self.etag_on_server(path, Some("v1"));
        let next = Self::next_etag(&current);
        self.set_etag_on_server(path, &next);
    }

    fn next_etag(current: &str) -> String {
        match current {
            "v1" => "v2".to_owned(),
            rest if let Some(n) = rest
                .strip_prefix('v')
                .and_then(|digits| digits.parse::<u32>().ok()) =>
            {
                format!("v{}", n + 1)
            }
            other => format!("{other}-next"),
        }
    }

    fn stored_bytes(&self, path: &str) -> Option<Vec<u8>> {
        self.files
            .lock()
            .ok()
            .and_then(|map| map.get(path).cloned())
    }

    fn set_stored_bytes(&self, path: &str, bytes: Vec<u8>) {
        if let Ok(mut map) = self.files.lock() {
            map.insert(path.to_owned(), bytes);
        }
    }

    fn read_bytes(&self, path: &str) -> Result<Vec<u8>, Fault> {
        if let Some(bytes) = self.stored_bytes(path) {
            return Ok(bytes);
        }
        sample_bytes().map_err(Fault::Refused)
    }

    fn write_bytes(&self, entry: &Entry, bytes: &[u8]) -> Result<Entry, Fault> {
        let wanted = entry.etag.as_deref();
        let on_server = self.etag_on_server(&entry.path, Some("v1"));
        if wanted != Some(on_server.as_str()) {
            return Err(Fault::Conflict);
        }
        let next = Self::next_etag(&on_server);
        self.set_etag_on_server(&entry.path, &next);
        self.set_stored_bytes(&entry.path, bytes.to_vec());
        let mut saved = entry.clone();
        saved.etag = Some(next);
        Ok(saved)
    }
}

impl CloudBackend for EtagCloudLog {
    fn submit(&self, job: Job, post: Post) {
        let answer = match &job {
            Job::Account => Some(Event::Account(Ok(Account {
                display: "Owner".to_owned(),
                capabilities: vec![
                    Capability::Files,
                    Capability::SharedWithMe,
                    Capability::Etags,
                ],
                provider_linked: true,
                git: None,
            }))),
            Job::Read { entry, into } => {
                let mut at_server = entry.clone();
                at_server.etag = Some(self.etag_on_server(&entry.path, entry.etag.as_deref()));
                Some(Event::Read {
                    entry: at_server,
                    into: *into,
                    bytes: self.read_bytes(&entry.path),
                })
            }
            Job::Write { uid, entry, bytes } => {
                let saved = self.write_bytes(entry, bytes);
                Some(Event::Saved {
                    uid: *uid,
                    entry: saved,
                })
            }
            _ => None,
        };
        etag_log_finish(self, job, post, answer);
    }
}

fn design_has_resistor_at(bytes: &[u8], x: f64, y: f64) -> Result<bool, String> {
    let OpenKind::Project(project) = open_document(bytes, "design.pcbcraft")? else {
        return Err("stored cloud bytes should decode as a design".into());
    };
    Ok(project.components.iter().any(|component| {
        component.kind == "resistor"
            && (component.position.x - x).abs() < 0.01
            && (component.position.y - y).abs() < 0.01
    }))
}

#[test]
fn accepted_write_keeps_bytes_per_path() -> Result<(), String> {
    const PATH: &str = "/mine/stored.pcbcraft";
    let cloud = EtagCloudLog::default();
    let payload = sample_bytes()?;
    cloud
        .write_bytes(&entry(PATH, true, None), &payload)
        .map_err(|fault| format!("write should succeed: {fault:?}"))?;
    let kept = cloud
        .stored_bytes(PATH)
        .ok_or("accepted write should keep bytes for the path")?;
    if kept != payload {
        return Err("stored bytes should match the written payload".into());
    }
    let read_back = cloud
        .read_bytes(PATH)
        .map_err(|fault| format!("read should serve stored bytes: {fault:?}"))?;
    if read_back != payload {
        return Err("read should return the last accepted bytes for the path".into());
    }
    Ok(())
}

#[test]
fn refused_write_does_not_change_stored_bytes() -> Result<(), String> {
    const PATH: &str = "/mine/locked.pcbcraft";
    let cloud = EtagCloudLog::default();
    let kept = sample_bytes()?;
    cloud.set_stored_bytes(PATH, kept.clone());
    cloud.set_etag_on_server(PATH, "v2");
    let stale = entry(PATH, true, None);
    if cloud.write_bytes(&stale, b"replacement").is_ok() {
        return Err("write with a stale etag should be refused".into());
    }
    let still = cloud
        .stored_bytes(PATH)
        .ok_or("stored bytes should remain after a refused write")?;
    if still != kept {
        return Err("a refused write must not replace stored bytes".into());
    }
    Ok(())
}

fn etag_log_finish(log: &EtagCloudLog, job: Job, post: Post, answer: Option<Event>) {
    if let Ok(mut jobs) = log.jobs.lock() {
        jobs.push(job);
    }
    if let Some(event) = answer {
        post.send(event);
    }
}

fn app_with_etag_cloud() -> Result<(App, egui::Context, EtagCloudLog), String> {
    let _tall = TallScope::enter();
    let shared =
        pcbcraft_mcp::shared(pcbcraft_engine::Session::sample().map_err(|e| e.to_string())?);
    let mut app = App::create(
        shared,
        Preferences {
            setup_wizard_seen: true,
            ..Preferences::default()
        },
        None,
        None,
    );
    let cloud = EtagCloudLog::default();
    app.cloud.connect(cloud.clone());
    start(&mut app);
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    crate::fonts::install(&ctx);
    Ok((app, ctx, cloud))
}

fn entry(path: &str, writable: bool, shared_by: Option<&str>) -> Entry {
    Entry {
        id: path.to_owned(),
        room: format!("room:{path}"),
        name: path.rsplit('/').next().unwrap_or(path).to_owned(),
        path: path.to_owned(),
        kind: EntryKind::File,
        size: Some(1024),
        modified: None,
        mime: Some("application/x-pcbcraft".into()),
        etag: Some("v1".to_owned()),
        writable,
        shared_by: shared_by.map(str::to_owned),
    }
}

#[derive(Clone)]
struct ShareLog {
    seen: Arc<Mutex<Vec<Request>>>,
    access: Arc<Mutex<Vec<Share>>>,
    server: CloudLog,
}

impl ShareLog {
    fn new(server: CloudLog) -> ShareLog {
        ShareLog {
            seen: Arc::default(),
            access: Arc::default(),
            server,
        }
    }
}

impl ShareBackend for ShareLog {
    fn submit(&self, request: Request, reply: Replier) {
        if let Ok(mut seen) = self.seen.lock() {
            seen.push(request.clone());
        }
        match request {
            Request::Capabilities => reply.answer(Answer::Capabilities {
                capabilities: vec![
                    Capability::Sharing,
                    Capability::Contacts,
                    Capability::ShareNotify,
                ],
                linked: true,
            }),
            Request::Access { .. } => {
                let list = self
                    .access
                    .lock()
                    .map(|guard| guard.clone())
                    .unwrap_or_default();
                reply.answer(Answer::Access(list));
            }
            Request::Lookup { .. } => reply.answer(Answer::Lookup(vec![])),
            Request::Grant(grant) => {
                reply.answer(Answer::Granted {
                    shared: vec![],
                    failed: vec![],
                });
                if let Ok(mut list) = self.access.lock() {
                    for target in &grant.targets {
                        let id = format!("share-{}", list.len() + 1);
                        list.push(Share {
                            id,
                            target: target.clone(),
                            display: None,
                            permission: grant.permission,
                            url: None,
                            note: grant.note.clone(),
                            created: None,
                        });
                        self.server.push_share_on_server(target);
                    }
                }
            }
            _ => {}
        }
    }
}

fn app_with_cloud() -> Result<(App, egui::Context, ShareLog, CloudLog), String> {
    let _tall = TallScope::enter();
    let shared =
        pcbcraft_mcp::shared(pcbcraft_engine::Session::sample().map_err(|e| e.to_string())?);
    let mut app = App::create(
        shared,
        Preferences {
            setup_wizard_seen: true,
            ..Preferences::default()
        },
        None,
        None,
    );
    let cloud = CloudLog::default();
    let share = ShareLog::new(cloud.clone());
    app.cloud.connect(cloud.clone());
    app.share.connect(share.clone());
    start(&mut app);
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    crate::fonts::install(&ctx);
    Ok((app, ctx, share, cloud))
}

fn pumped(app: &mut App, ctx: &egui::Context) {
    frame(ctx, app, vec![], egui::Modifiers::NONE);
}

/// Press the default Save chord (Cmd/Ctrl+S) like the shell shortcut handlers.
fn press_save_shortcut(ctx: &egui::Context, app: &mut App) {
    let mods = egui::Modifiers::COMMAND;
    let key = |pressed: bool| egui::Event::Key {
        key: egui::Key::S,
        physical_key: Some(egui::Key::S),
        pressed,
        repeat: false,
        modifiers: mods,
    };
    frame(ctx, app, vec![egui::Event::ModifiersChanged(mods)], mods);
    for pressed in [true, false] {
        frame(ctx, app, vec![key(pressed)], mods);
    }
    frame(
        ctx,
        app,
        vec![egui::Event::ModifiersChanged(egui::Modifiers::NONE)],
        egui::Modifiers::NONE,
    );
}

fn shared_invite_row(report: &serde_json::Value) -> Result<bool, String> {
    let shared = report["shared"].as_array().ok_or("shared list missing")?;
    Ok(shared.iter().any(|row| {
        row["writable"].as_bool() == Some(false)
            && row["sharedBy"].as_str() == Some("Owner")
            && row["name"]
                .as_str()
                .is_some_and(|name| name.contains("design"))
    }))
}

/// Cloud Open rows are painted, not accessibility buttons with `button:` ids.
fn tap_cloud_file_name(ctx: &egui::Context, app: &mut App, name: &str) -> Result<(), String> {
    let top_left = painted_text_at(ctx, app, name)?
        .ok_or_else(|| format!("{name} is not listed on the cloud Open page"))?;
    tap_at(ctx, app, top_left + egui::vec2(24.0, 12.0))
}

fn wait_for_shared_on_open(app: &mut App, ctx: &egui::Context) -> Result<(), String> {
    app.home_open = true;
    app.cloud_browse = false;
    crate::authoring::tests::tap(ctx, app, "Browse cloud files")?;
    let ready = waits_until(ctx, app, |app| {
        shared_invite_row(&status(app)).unwrap_or(false)
            && paints_text(ctx, app, "design.pcbcraft").unwrap_or(false)
    });
    if ready {
        Ok(())
    } else {
        Err(
            "the invited person should see the shared design on the start-screen cloud Open page after sharing"
                .into(),
        )
    }
}

fn share_recipient_field() -> &'static str {
    "textinput:Share with"
}

fn recovery_temp_dir() -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "pcbcraft-e2e-cloud-recovery-{}",
        std::process::id()
    ))
}

fn orphan_recovery_id(dir: &Path) -> Result<String, String> {
    let _ = std::fs::remove_dir_all(dir);
    let mut session = pcbcraft_engine::Session::default();
    session
        .execute("net.create", json!({"name": "RECOVERY"}), None)
        .map_err(|e| e.to_string())?;
    let mut slot = pcbcraft_engine::recovery::Autosaver::new(dir)?;
    slot.tick(&session, None)?;
    let id = slot.id().to_owned();
    drop(slot);
    if pcbcraft_engine::recovery::orphans(dir).is_empty() {
        return Err("the fake crash should leave one recovery snapshot".into());
    }
    Ok(id)
}

#[test]
fn a_newcomer_shares_a_design_and_the_other_person_finds_it() -> Result<(), String> {
    let (mut app, ctx, share, cloud) = app_with_cloud()?;
    let mine = entry("/mine/owned.pcbcraft", true, None);
    open_entry(&mut app, mine, None);
    for _ in 0..4 {
        pumped(&mut app, &ctx);
    }
    crate::authoring::tests::tap(&ctx, &mut app, "File")?;
    crate::authoring::tests::tap(&ctx, &mut app, "Share…")?;
    for _ in 0..4 {
        pumped(&mut app, &ctx);
    }
    type_into(
        &ctx,
        &mut app,
        share_recipient_field(),
        "friend@example.com",
    )?;
    for _ in 0..3 {
        pumped(&mut app, &ctx);
    }
    tap_named_holding(&ctx, &mut app, "Button Share", egui::Modifiers::NONE)?;
    for _ in 0..4 {
        pumped(&mut app, &ctx);
    }
    let requests = share
        .seen
        .lock()
        .map_err(|_| "share log unavailable".to_string())?;
    let granted = requests.iter().any(|request| {
        matches!(
            request,
            Request::Grant(grant) if grant.targets.iter().any(|target| matches!(target, ShareTarget::Email(addr) if addr.contains("friend")))
        )
    });
    if !granted {
        return Err("sharing should send a Grant request for the recipient".into());
    }
    drop(requests);
    tap_named_holding(&ctx, &mut app, "Button Close", egui::Modifiers::NONE)?;
    for _ in 0..4 {
        pumped(&mut app, &ctx);
    }
    wait_for_shared_on_open(&mut app, &ctx)?;
    let jobs = cloud
        .jobs
        .lock()
        .map_err(|_| "cloud job log unavailable".to_string())?;
    if !jobs.iter().any(|job| matches!(job, Job::SharedWithMe)) {
        return Err("Open should ask the service for Shared with me after sharing".into());
    }
    if cloud.server_shares.lock().is_ok_and(|rows| rows.is_empty()) {
        return Err("SharedWithMe should list rows the grant stored on the service".into());
    }
    let report = status(&app);
    let shared_rows = report["shared"]
        .as_array()
        .ok_or("shared list missing after pump")?;
    if shared_rows.iter().any(|row| {
        row["name"].as_str() == Some("owned.pcbcraft") && row["writable"].as_bool() == Some(true)
    }) {
        return Err("Shared with me should list the invite, not the owner's copy".into());
    }
    drop(jobs);
    tap_cloud_file_name(&ctx, &mut app, "design.pcbcraft")?;
    Ok(())
}

#[test]
fn a_read_only_shared_design_saves_as_a_copy() -> Result<(), String> {
    let (mut app, ctx, _share, cloud) = app_with_cloud()?;
    let theirs = entry("/shared/team.pcbcraft", false, Some("Owner"));
    open_entry(&mut app, theirs, None);
    pumped(&mut app, &ctx);
    if craft_ui::cloud::has_target(&app) {
        return Err("Save should not target a read-only share".into());
    }
    let refused = save(&mut app);
    if refused.is_ok() {
        return Err("a read-only shared design must not save in place".into());
    }
    press_save_shortcut(&ctx, &mut app);
    let refusal_in_message = app.message.matches(READ_ONLY_SAVE_REFUSAL_MARK).count();
    if refusal_in_message != 1 {
        return Err(format!(
            "Save on a read-only share should show the cloud refusal once (saw {refusal_in_message}): {}",
            app.message
        ));
    }
    if !app.cloud_save_window {
        return Err(
            "Save on a read-only share should open the cloud copy window after the refusal".into(),
        );
    }
    for _ in 0..12 {
        pumped(&mut app, &ctx);
    }
    tap_named_holding(
        &ctx,
        &mut app,
        "Button Save to the cloud",
        egui::Modifiers::NONE,
    )?;
    for _ in 0..24 {
        pumped(&mut app, &ctx);
    }
    let jobs = cloud
        .jobs
        .lock()
        .map_err(|_| "cloud job log unavailable".to_string())?;
    if jobs.iter().any(|job| {
        matches!(
            job,
            Job::Write { entry, .. } if entry.path.contains("/shared/team")
        )
    }) {
        return Err("Save as a copy must not overwrite the read-only shared file".into());
    }
    if !jobs.iter().any(|job| matches!(job, Job::Create { .. })) {
        return Err("Save as a copy should upload under a new cloud name".into());
    }
    drop(jobs);
    let origin = craft_ui::cloud::origin(&app)
        .ok_or("after Save as a copy the design should have a writable cloud target")?;
    if !origin.entry.writable || origin.entry.path.contains("/shared/team") {
        return Err("the saved copy must not stay on the read-only share path".into());
    }
    app.tool_call("new_design", serde_json::json!({}));
    if craft_ui::cloud::origin(&app).is_some() {
        return Err("a new design must not keep the old cloud entry".into());
    }
    Ok(())
}

#[test]
fn a_read_only_share_save_tool_offers_save_as_a_copy() -> Result<(), String> {
    let (mut app, ctx, _share, cloud) = app_with_cloud()?;
    let theirs = entry("/shared/team.pcbcraft", false, Some("Owner"));
    open_entry(&mut app, theirs, None);
    pumped(&mut app, &ctx);
    let path = app.path.clone();
    if app.tool_call("save", serde_json::json!({"path": path})) {
        return Err("the save tool must not succeed on a read-only cloud share".into());
    }
    if !app.message.contains(READ_ONLY_SAVE_REFUSAL_MARK) {
        return Err(format!(
            "the save tool on a read-only share should show the cloud refusal: {}",
            app.message
        ));
    }
    if !app.cloud_save_window {
        return Err("the save tool on a read-only share should open the cloud copy window".into());
    }
    let jobs = cloud
        .jobs
        .lock()
        .map_err(|_| "cloud job log unavailable".to_string())?;
    if jobs.iter().any(|job| {
        matches!(
            job,
            Job::Write { entry, .. } if entry.path.contains("/shared/team")
        )
    }) {
        return Err("the save tool must not write the read-only share path in place".into());
    }
    Ok(())
}

#[test]
fn a_read_only_share_on_close_offers_save_as_a_copy() -> Result<(), String> {
    let (mut app, ctx, _share, cloud) = app_with_cloud()?;
    let theirs = entry("/shared/team.pcbcraft", false, Some("Owner"));
    open_entry(&mut app, theirs, None);
    pumped(&mut app, &ctx);
    if app.saved_revision != Some(app.revision) {
        return Err("the open share should start saved".into());
    }
    if app.revision == 0 {
        return Err("the sample project should have a nonzero revision".into());
    }
    app.saved_revision = Some(app.revision - 1);
    app.files_run(Command::Close);
    pumped(&mut app, &ctx);
    tap_named_holding(
        &ctx,
        &mut app,
        "Button Save and close",
        egui::Modifiers::NONE,
    )?;
    for _ in 0..8 {
        pumped(&mut app, &ctx);
    }
    if !app.cloud_save_window {
        return Err(format!(
            "Close should offer save as a copy on a read-only share: {}",
            app.message
        ));
    }
    if app.home_open {
        return Err("Close must not discard or save locally without a copy".into());
    }
    let jobs = cloud
        .jobs
        .lock()
        .map_err(|_| "cloud job log unavailable".to_string())?;
    if jobs.iter().any(|job| {
        matches!(
            job,
            Job::Write { entry, .. } if entry.path.contains("/shared/team")
        )
    }) {
        return Err("Close must not write the read-only share path in place".into());
    }
    Ok(())
}

#[test]
fn a_newcomer_reloads_after_a_cloud_save_conflict_and_saves_again() -> Result<(), String> {
    const CLOUD_PATH: &str = "/mine/owned.pcbcraft";
    let (mut app, ctx, cloud) = app_with_etag_cloud()?;
    let mine = entry(CLOUD_PATH, true, None);
    open_entry(&mut app, mine, None);
    for _ in 0..4 {
        pumped(&mut app, &ctx);
    }
    if !has_target(&app) {
        return Err("the open design should target its cloud entry".into());
    }
    app.tool_call(
        "component.add",
        json!({"kind": "resistor", "position": {"x": 12.0, "y": 8.0}}),
    );
    cloud.bump_server_after_somebody_else_saved(CLOUD_PATH);
    save(&mut app).map_err(|e| format!("save should start a cloud upload: {e}"))?;
    for _ in 0..12 {
        pumped(&mut app, &ctx);
    }
    if app.cloud.conflict.is_none() {
        return Err("the service should refuse the write with a version conflict".into());
    }
    tap_named_holding(
        &ctx,
        &mut app,
        "Button Reload from the cloud",
        egui::Modifiers::NONE,
    )?;
    let reloaded = waits_until(&ctx, &mut app, |app| {
        has_target(app) && app.cloud.conflict.is_none() && app.cloud.busy.is_none()
    });
    if !reloaded {
        return Err(
            "reloading after a conflict should reopen the stored copy on the same cloud entry"
                .into(),
        );
    }
    let entry_after_reload = origin(&app)
        .ok_or("reload should keep a cloud origin for Save")?
        .entry
        .path
        .clone();
    if entry_after_reload != CLOUD_PATH {
        return Err(format!(
            "reload should keep the same cloud entry, not {entry_after_reload}"
        ));
    }
    app.tool_call(
        "component.add",
        json!({"kind": "resistor", "position": {"x": 20.0, "y": 9.0}}),
    );
    save(&mut app).map_err(|e| format!("save after reload should start: {e}"))?;
    for _ in 0..12 {
        pumped(&mut app, &ctx);
    }
    if app.cloud.conflict.is_some() {
        return Err("the second save after reload should land on the cloud entry".into());
    }
    let jobs = cloud
        .jobs
        .lock()
        .map_err(|_| "cloud job log unavailable".to_string())?;
    let writes_to_entry = jobs
        .iter()
        .filter(|job| {
            matches!(
                job,
                Job::Write { entry, .. } if entry.path == CLOUD_PATH
            )
        })
        .count();
    if writes_to_entry < 2 {
        return Err(format!(
            "Save should hit {CLOUD_PATH} once before the conflict and again after reload, saw {writes_to_entry} writes"
        ));
    }
    if !has_target(&app) {
        return Err("a successful save should keep the cloud target".into());
    }
    let stored = cloud
        .stored_bytes(CLOUD_PATH)
        .ok_or("the fake cloud should keep the bytes from the successful save after reload")?;
    if !design_has_resistor_at(&stored, 20.0, 9.0)? {
        return Err("the stored cloud copy should include the resistor placed after reload".into());
    }
    Ok(())
}

#[test]
fn a_newcomer_recovering_a_snapshot_drops_the_cloud_save_link() -> Result<(), String> {
    let (mut app, ctx, _share, _cloud) = app_with_cloud()?;
    let mine = entry("/mine/owned.pcbcraft", true, None);
    open_entry(&mut app, mine, None);
    pumped(&mut app, &ctx);
    if craft_ui::cloud::origin(&app).is_none() {
        return Err("the open design should keep its cloud target before recovery".into());
    }
    let dir = recovery_temp_dir();
    let id = orphan_recovery_id(&dir)?;
    app.recover_orphan_snapshot(&dir, &id);
    pumped(&mut app, &ctx);
    if craft_ui::cloud::has_target(&app) || craft_ui::cloud::origin(&app).is_some() {
        return Err("recovery must not keep the previous cloud entry for Save".into());
    }
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn sharing_stays_off_the_menu_without_a_cloud_design() -> Result<(), String> {
    let (mut app, ctx, _share, _cloud) = app_with_cloud()?;
    pumped(&mut app, &ctx);
    if app.cloud_share_document_id().is_some() {
        return Err("a local design should not look like a cloud document".into());
    }
    crate::authoring::tests::tap(&ctx, &mut app, "File")?;
    if crate::authoring::tests::tap(&ctx, &mut app, "Share…").is_ok() {
        return Err(
            "File > Share should stay off the menu until the open design is stored in the cloud"
                .into(),
        );
    }
    Ok(())
}

#[test]
fn without_a_service_url_no_share_control_appears() -> Result<(), String> {
    let _tall = TallScope::enter();
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    crate::fonts::install(&ctx);
    if status(&app)["available"].as_bool() == Some(true) {
        return Err("cloud should stay unavailable until a backend is wired".into());
    }
    if app.share.available() {
        return Err("File > Share is drawn only when sharing is available".into());
    }
    crate::authoring::tests::tap(&ctx, &mut app, "File")?;
    if crate::authoring::tests::tap(&ctx, &mut app, "Share…").is_ok() {
        return Err("the File menu should not list Share without a cloud service".into());
    }
    Ok(())
}
