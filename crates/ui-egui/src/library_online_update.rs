//! Update checks and refresh for parts imported from online libraries.
//!
//! # Rules
//! - `library.online_status` is read on the frame thread; revision comparisons run on a worker.
//! - One listing per library folder, through the source cache; checks do not run while offline.
//!
//! # Dependencies
//! - crates/engine/src/online.rs
//! - `library.online_status`
//! - crates/engine/src/online.rs
//! - `library.import_online`
//! - crates/library/src/online_update.rs
//! - crates/ui-egui/src/library_dock.rs (`spawn_read`)
//! - crates/ui-egui/src/ui_kit/dialog.rs
use super::*;
use crate::library_dock::spawn_read;
use crate::ui_kit::dialog::{self, Dialog, Outcome};
use pcbcraft_library::cad::{CadKind, Provenance};
use pcbcraft_library::online_update::{
    blob_revision_changed, cad_ref_from_upstream, current_blob_id, open_sku_from_upstream,
};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::Ordering;

/// What a stored notice looks like after a check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum UpdateOutcome {
    Unknown,
    UpToDate,
    UpdateAvailable { sku: String },
    Failed(String),
}

/// Cached online-update answers keyed by provenance notice.
#[derive(Default)]
pub(crate) struct OnlineUpdateState {
    /// Last design revision we merged `library.online_status` for.
    revision: Option<u64>,
    by_notice: BTreeMap<String, UpdateOutcome>,
    rx: Option<library_dock::Reply>,
    refresh: Option<RefreshPrompt>,
}

/// After a library replace, the person may refresh placed copies.
#[derive(Clone, Debug)]
pub(crate) struct RefreshPrompt {
    pub(crate) symbol_name: String,
    pub(crate) footprint_name: Option<String>,
}

fn check_notices(
    source: &dyn pcbcraft_library::cad::CadSource,
    notices: &[String],
) -> BTreeMap<String, UpdateOutcome> {
    let mut out = BTreeMap::new();
    for notice in notices {
        let parsed = match Provenance::parse_notice(notice) {
            Ok(p) => p,
            Err(e) => {
                out.insert(notice.clone(), UpdateOutcome::Failed(e.to_string()));
                continue;
            }
        };
        let stored = parsed.blob_id.clone();
        let current = match current_blob_id(source, &parsed) {
            Ok(id) => id,
            Err(e) => {
                out.insert(notice.clone(), UpdateOutcome::Failed(e.to_string()));
                continue;
            }
        };
        let outcome = if blob_revision_changed(&stored, &current) {
            let sku =
                open_sku_from_upstream(parsed.kind, &parsed.upstream_path).unwrap_or_default();
            UpdateOutcome::UpdateAvailable { sku }
        } else {
            UpdateOutcome::UpToDate
        };
        out.insert(notice.clone(), outcome);
    }
    out
}

impl App {
    /// Merge `library.online_status` when the design revision changes.
    ///
    /// Keeps outcomes for notices still in the project; only new notices start as
    /// unknown. Drops an in-flight worker when the revision changes.
    pub(crate) fn sync_online_import_entries(&mut self) {
        if self.dock.online_update.revision == Some(self.revision) {
            return;
        }
        self.dock.online_update.revision = Some(self.revision);
        self.dock.online_update.rx = None;
        let Ok(mut session) = self.session.lock() else {
            return;
        };
        let Ok(out) = session.execute("library.online_status", json!({}), Some(self.revision))
        else {
            return;
        };
        drop(session);
        let Some(entries) = out.pointer("/result/entries").and_then(Value::as_array) else {
            return;
        };
        let mut live = BTreeSet::new();
        for entry in entries {
            if let Some(notice) = entry.get("notice").and_then(Value::as_str) {
                live.insert(notice.to_owned());
            }
        }
        self.dock
            .online_update
            .by_notice
            .retain(|notice, _| live.contains(notice));
        for notice in live {
            self.dock
                .online_update
                .by_notice
                .entry(notice)
                .or_insert(UpdateOutcome::Unknown);
        }
    }

    fn online_import_offline(&self) -> bool {
        self.part_sources
            .offline_flag()
            .is_some_and(|f| f.load(Ordering::SeqCst))
    }

    /// Start a worker that compares stored blob ids with the source when online.
    pub(super) fn maybe_start_online_update_check(&mut self, ctx: &egui::Context) {
        self.sync_online_import_entries();
        let has_unknown = self
            .dock
            .online_update
            .by_notice
            .values()
            .any(|o| matches!(o, UpdateOutcome::Unknown));
        if !has_unknown || self.dock.online_update.rx.is_some() {
            return;
        }
        if self.online_import_offline() || self.part_sources.open().is_none() {
            return;
        }
        let notices: Vec<String> = self
            .dock
            .online_update
            .by_notice
            .iter()
            .filter(|(_, o)| matches!(o, UpdateOutcome::Unknown))
            .map(|(n, _)| n.clone())
            .collect();
        let Some(source) = self.part_sources.open() else {
            return;
        };
        let reply = spawn_read(ctx, move || {
            let map = check_notices(source.as_ref(), &notices);
            let rows: Vec<Value> = map
                .iter()
                .map(|(notice, outcome)| {
                    let (state, sku) = match outcome {
                        UpdateOutcome::UpToDate => ("up_to_date", String::new()),
                        UpdateOutcome::UpdateAvailable { sku } => ("update", sku.clone()),
                        UpdateOutcome::Failed(why) => ("failed", why.clone()),
                        UpdateOutcome::Unknown => ("unknown", String::new()),
                    };
                    json!({"notice": notice, "state": state, "detail": sku})
                })
                .collect();
            Ok(json!({"rows": rows}))
        });
        self.dock.online_update.rx = Some(reply);
    }

    /// Take a finished online update check from the worker.
    pub(super) fn poll_online_update_check(&mut self, ctx: &egui::Context) {
        let Some(rx) = self.dock.online_update.rx.as_ref() else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(value)) => {
                if let Some(rows) = value.get("rows").and_then(Value::as_array) {
                    for row in rows {
                        let Some(notice) = row.get("notice").and_then(Value::as_str) else {
                            continue;
                        };
                        if !self.dock.online_update.by_notice.contains_key(notice) {
                            continue;
                        }
                        let outcome = match row.get("state").and_then(Value::as_str) {
                            Some("up_to_date") => UpdateOutcome::UpToDate,
                            Some("update") => UpdateOutcome::UpdateAvailable {
                                sku: row
                                    .get("detail")
                                    .and_then(Value::as_str)
                                    .unwrap_or_default()
                                    .to_owned(),
                            },
                            Some("failed") => UpdateOutcome::Failed(
                                row.get("detail")
                                    .and_then(Value::as_str)
                                    .unwrap_or_default()
                                    .to_owned(),
                            ),
                            _ => UpdateOutcome::Unknown,
                        };
                        self.dock
                            .online_update
                            .by_notice
                            .insert(notice.to_owned(), outcome);
                    }
                }
                self.dock.online_update.rx = None;
            }
            Ok(Err(why)) => {
                self.message = why;
                self.dock.online_update.rx = None;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.dock.online_update.rx = None;
            }
        }
    }

    /// Project-library footprint to refresh after replacing an online import.
    ///
    /// # Rules
    /// - Prefer the footprint already on a placed instance of `symbol_name`.
    /// - Otherwise use the symbol's footprint field when it names a project-library footprint.
    pub(super) fn resolve_refresh_footprint_name(&self, symbol_name: &str) -> Option<String> {
        for c in &self.project.components {
            let Some(sym) = c.library_symbol.as_ref() else {
                continue;
            };
            if sym.library != "project" || sym.definition.name != symbol_name {
                continue;
            }
            if let Some(fp) = c.library_footprint.as_ref() {
                let name = fp.definition.name.clone();
                if self
                    .project
                    .library
                    .footprints
                    .iter()
                    .any(|f| f.name == name)
                {
                    return Some(name);
                }
            }
        }
        let sym = self
            .project
            .library
            .symbols
            .iter()
            .find(|s| s.name == symbol_name)?;
        let field = sym.footprint.trim();
        if field.is_empty() {
            return None;
        }
        self.project
            .library
            .footprints
            .iter()
            .any(|f| f.name == field)
            .then(|| field.to_owned())
    }

    pub(super) fn footprint_name_from_import_params(value: &Value) -> Option<String> {
        value
            .get("footprint")
            .and_then(|f| f.get("name"))
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    }

    fn notice_matches_symbol(notice: &str, symbol_name: &str) -> bool {
        let Ok(parsed) = Provenance::parse_notice(notice) else {
            return false;
        };
        if parsed.kind != CadKind::Symbol {
            return false;
        }
        cad_ref_from_upstream(&parsed)
            .ok()
            .is_some_and(|r| r.name == symbol_name)
    }

    /// True when any online-import notice for this symbol reports an update.
    pub(super) fn symbol_has_online_update(&self, symbol_name: &str) -> bool {
        self.dock.online_update.by_notice.iter().any(|(notice, o)| {
            Self::notice_matches_symbol(notice, symbol_name)
                && matches!(o, UpdateOutcome::UpdateAvailable { .. })
        })
    }

    fn sku_for_symbol_update(&self, symbol_name: &str) -> Option<String> {
        self.dock
            .online_update
            .by_notice
            .iter()
            .find(|(notice, o)| {
                Self::notice_matches_symbol(notice, symbol_name)
                    && matches!(o, UpdateOutcome::UpdateAvailable { .. })
            })
            .and_then(|(notice, o)| match o {
                UpdateOutcome::UpdateAvailable { sku } if !sku.is_empty() => Some(sku.clone()),
                _ => {
                    let parsed = Provenance::parse_notice(notice).ok()?;
                    open_sku_from_upstream(parsed.kind, &parsed.upstream_path)
                }
            })
    }

    /// True when imported online parts exist and the transport is offline.
    pub(super) fn show_online_update_offline_note(&self) -> bool {
        !self.dock.online_update.by_notice.is_empty() && self.online_import_offline()
    }

    /// Fetch a fresh copy and replace the project-library entry.
    pub(crate) fn start_online_part_update(
        &mut self,
        ctx: &egui::Context,
        symbol_name: &str,
        footprint_name: Option<&str>,
    ) {
        let footprint_name = footprint_name
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .or_else(|| self.resolve_refresh_footprint_name(symbol_name));
        let Some(sku) = self.sku_for_symbol_update(symbol_name) else {
            self.message = t!("library.dock.online_update.nothing");
            return;
        };
        self.dock.online_import_params.remove(&sku);
        let Some(source) = self.part_sources.open() else {
            self.message = t!("library.dock.online_off");
            return;
        };
        let fetch_3d = self.preferences.fetch_open_library_3d;
        let sku_copy = sku.clone();
        let reply = spawn_read(ctx, move || {
            crate::library_online::import_open(source.as_ref(), &sku_copy, fetch_3d)
        });
        crate::library_dock::dock_set_pending(
            self,
            crate::library_dock::Pending {
                intent: crate::library_dock::Intent::ReplaceOnline {
                    symbol_name: symbol_name.to_owned(),
                    footprint_name,
                },
                name: symbol_name.to_owned(),
                sku: None,
                rx: reply,
            },
        );
    }

    /// After `library.import_online` replace, offer to refresh placed instances.
    pub(super) fn online_update_replace_done(
        &mut self,
        symbol_name: &str,
        footprint_name: Option<String>,
    ) {
        let placed = self.project.components.iter().any(|c| {
            c.library_symbol
                .as_ref()
                .is_some_and(|s| s.library == "project" && s.definition.name == symbol_name)
        });
        if placed {
            self.dock.online_update.refresh = Some(RefreshPrompt {
                symbol_name: symbol_name.to_owned(),
                footprint_name,
            });
        } else {
            self.message = t!("library.dock.online_update.replaced", name = symbol_name);
        }
        // What was learned about the old copy says nothing about the new one: check it again.
        self.dock
            .online_update
            .by_notice
            .retain(|notice, _| !Self::notice_matches_symbol(notice, symbol_name));
        self.dock.online_update.revision = None;
        self.sync_online_import_entries();
    }

    /// Modal that asks whether to refresh placed copies after an online update.
    pub(super) fn online_update_dialog_window(&mut self, ctx: &egui::Context) {
        let Some(prompt) = self.dock.online_update.refresh.clone() else {
            return;
        };
        let title = t!("library.dock.online_update.refresh_title");
        let body = t!(
            "library.dock.online_update.refresh_body",
            name = prompt.symbol_name
        );
        let primary = (
            t!("library.dock.online_update.refresh_yes"),
            t!("library.dock.online_update.refresh_yes.tip"),
        );
        let cancel = (
            t!("library.dock.online_update.refresh_no"),
            t!("library.dock.online_update.refresh_no.tip"),
        );
        let spec = Dialog {
            id: "online-update-refresh",
            title: &title,
            width: 420.0,
            note: None,
            tabs: &[],
            primary: (&primary.0, &primary.1),
            cancel: Some((&cancel.0, &cancel.1)),
        };
        let symbol = prompt.symbol_name.clone();
        let footprint = prompt.footprint_name.clone();
        let mut tab = 0usize;
        let outcome = dialog::show(ctx, &spec, &mut tab, |ui, _| {
            ui.label(crate::fonts::text(crate::fonts::Role::Body, body));
        });
        if outcome == Outcome::Open {
            return;
        }
        self.dock.online_update.refresh = None;
        if outcome == Outcome::Primary {
            let mut steps: Vec<(&str, Value)> = vec![("symbol.refresh", json!({"name": symbol}))];
            if let Some(fp) = footprint.as_ref() {
                steps.push(("footprint.refresh", json!({"name": fp})));
            }
            let refreshed = t!("library.dock.online_update.refreshed", name = symbol);
            self.run_command_batch(steps, refreshed);
        } else {
            self.message = t!("library.dock.online_update.replaced", name = symbol);
        }
    }

    /// Runs several engine commands as one undo step, like `run` on success or refusal.
    ///
    /// # Rules
    /// - All or none: a refusal leaves the project untouched.
    ///
    /// # Dependencies
    /// - crates/engine/src/lib.rs (`Session::batch`)
    fn run_command_batch(&mut self, steps: Vec<(&str, Value)>, success_message: String) {
        let commands: Vec<pcbcraft_engine::Command> = steps
            .into_iter()
            .map(|(command, params)| pcbcraft_engine::Command {
                command: command.to_owned(),
                params,
            })
            .collect();
        let revision = self.revision;
        let known = board_side::footprint_ids(&self.project);
        let outcome = self
            .session
            .lock()
            .map_err(|_| t!("dialogs.run.session_unavailable"))
            .and_then(|mut s| {
                s.batch(&commands, Some(revision))
                    .map_err(|e| e.to_string())
            });
        match outcome {
            Ok(_) => {
                self.canvas_refusal = None;
                self.message = success_message;
            }
            Err(e) => {
                self.canvas_refusal = Some(e.clone());
                self.message = e;
            }
        }
        self.refresh();
        self.adopt_active_layer(&known);
    }

    /// Test hook: mark one symbol as having an update without reaching a host.
    #[cfg(test)]
    pub(crate) fn online_update_force_available(&mut self, symbol_name: &str, sku: &str) {
        self.sync_online_import_entries();
        self.dock.online_update.rx = None;
        for (notice, outcome) in &mut self.dock.online_update.by_notice {
            if Self::notice_matches_symbol(notice, symbol_name) {
                *outcome = UpdateOutcome::UpdateAvailable {
                    sku: sku.to_owned(),
                };
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn online_update_settled(&self) -> bool {
        self.dock.online_update.rx.is_none()
            && !self
                .dock
                .online_update
                .by_notice
                .values()
                .any(|o| matches!(o, UpdateOutcome::Unknown))
    }
}
