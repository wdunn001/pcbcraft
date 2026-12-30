//! Stories for cloud open, share invites and read-only saves.

use super::super::{App, Preferences};
use super::support::{
    TallScope, frame, painted_text_at, paints_text, tap_at, tap_named_holding, type_into,
    waits_until,
};
use crate::cloud::{
    Account, CloudBackend, Event, Fault, Job, Post, open_entry, save, start, status,
};
use crate::files_home::Command;
use craft_cloud::{Capability, Entry, EntryKind, Share, ShareTarget};
use craft_ui::share::{Answer, Replier, Request, ShareBackend};
use pcbcraft_io::save_bytes;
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
    /// Etag per cloud path on the fake service. A save is refused when the open
    /// copy's etag no longer matches.
    server_etags: Arc<Mutex<HashMap<String, String>>>,
}

impl CloudLog {
    /// Simulates another editor saving first so the next local save conflicts.
    fn advance_server_copy(&self, path: &str) {
        if let Ok(mut etags) = self.server_etags.lock() {
            let next = match etags.get(path) {
                Some(tag) if tag == "v1" => "v2".to_owned(),
                Some(tag) => format!("{tag}-next"),
                None => "v2".to_owned(),
            };
            etags.insert(path.to_owned(), next);
        }
    }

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
            Job::Read { entry, into } => {
                let mut stored = entry.clone();
                if let Ok(mut etags) = self.server_etags.lock() {
                    let server_etag = etags
                        .entry(entry.path.clone())
                        .or_insert_with(|| entry.etag.clone().unwrap_or_else(|| "v1".to_owned()));
                    stored.etag = Some(server_etag.clone());
                }
                Some(Event::Read {
                    entry: stored,
                    into: *into,
                    bytes: sample_bytes().map_err(Fault::Refused),
                })
            }
            Job::Write { uid, entry, .. } => {
                let saved = if !entry.writable {
                    Err(Fault::Refused("reading only".to_owned()))
                } else if self.server_etags.lock().ok().is_some_and(|etags| {
                    etags
                        .get(&entry.path)
                        .is_some_and(|server| Some(server) != entry.etag.as_ref())
                }) {
                    Err(Fault::Conflict)
                } else if let Ok(mut etags) = self.server_etags.lock() {
                    let next = match etags.get(&entry.path) {
                        Some(tag) if tag == "v1" => "v2".to_owned(),
                        Some(tag) => format!("{tag}-saved"),
                        None => "v2".to_owned(),
                    };
                    etags.insert(entry.path.clone(), next.clone());
                    let mut stored = entry.clone();
                    stored.etag = Some(next);
                    Ok(stored)
                } else {
                    Ok(entry.clone())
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
    let refusal = save(&mut app)
        .err()
        .ok_or("a read-only shared design must not save in place".to_string())?;
    press_save_shortcut(&ctx, &mut app);
    if app.message != refusal {
        return Err(format!(
            "Save on a read-only share should show the cloud refusal once: {}",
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
    let refusal = save(&mut app)
        .err()
        .ok_or("a read-only shared design must not save in place".to_string())?;
    let path = app.path.clone();
    if app.tool_call("save", serde_json::json!({"path": path})) {
        return Err("the save tool must not succeed on a read-only cloud share".into());
    }
    if app.message != refusal {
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

fn tap_painted_label(ctx: &egui::Context, app: &mut App, label: &str) -> Result<(), String> {
    let top_left =
        painted_text_at(ctx, app, label)?.ok_or_else(|| format!("{label} is not on screen"))?;
    tap_at(ctx, app, top_left + egui::vec2(40.0, 10.0))
}

#[test]
fn a_newcomer_reloads_after_a_conflict_and_saves_to_the_same_entry() -> Result<(), String> {
    let (mut app, ctx, _share, cloud) = app_with_cloud()?;
    let mine = entry("/mine/owned.pcbcraft", true, None);
    open_entry(&mut app, mine, None);
    for _ in 0..6 {
        pumped(&mut app, &ctx);
    }
    let origin =
        craft_ui::cloud::origin(&app).ok_or("the open design should remember its cloud entry")?;
    let entry_id = origin.entry.id.clone();
    let entry_path = origin.entry.path.clone();
    app.tool_call(
        "component.add",
        json!({"kind":"resistor","position":{"x":10.0,"y":10.0}}),
    );
    pumped(&mut app, &ctx);
    cloud.advance_server_copy(&entry_path);
    save(&mut app)?;
    for _ in 0..8 {
        pumped(&mut app, &ctx);
    }
    let report = status(&app);
    if report["conflict"]["name"].as_str() != Some("owned.pcbcraft") {
        return Err(format!(
            "a stale etag should put up the save conflict modal: {report}"
        ));
    }
    tap_painted_label(&ctx, &mut app, "Reload from the cloud")?;
    for _ in 0..12 {
        pumped(&mut app, &ctx);
    }
    let reloaded = craft_ui::cloud::origin(&app)
        .ok_or("reload should leave a cloud target on the open design")?;
    if reloaded.entry.id != entry_id || reloaded.entry.path != entry_path {
        return Err("reload should keep the same cloud entry, not a fork".into());
    }
    if status(&app)
        .get("conflict")
        .is_some_and(|value| !value.is_null())
    {
        return Err("reload should clear the conflict prompt".into());
    }
    app.tool_call(
        "component.add",
        json!({"kind":"resistor","position":{"x":20.0,"y":10.0}}),
    );
    if let Ok(mut jobs) = cloud.jobs.lock() {
        jobs.clear();
    }
    save(&mut app)?;
    for _ in 0..12 {
        pumped(&mut app, &ctx);
    }
    let jobs = cloud
        .jobs
        .lock()
        .map_err(|_| "cloud job log unavailable".to_string())?;
    let wrote_same_path = jobs.iter().any(|job| {
        matches!(
            job,
            Job::Write { entry, .. }
                if entry.path == entry_path && entry.writable
        )
    });
    if !wrote_same_path {
        return Err("after reload, Save should write back to the same cloud path".into());
    }
    let saved_origin = craft_ui::cloud::origin(&app)
        .ok_or("a successful save should still anchor the design to the cloud entry")?;
    if saved_origin.entry.id != entry_id || saved_origin.entry.path != entry_path {
        return Err("save after reload must not move the design to a new cloud entry".into());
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
