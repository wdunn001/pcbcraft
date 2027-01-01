//! Connects the AI assistants on this computer to PCBCraft: adds our entry to them when the app
//! starts, and shows each one with a Connect button in Help, Connect AI assistants.
//!
//! Context: adapted from SolidCraft (MIT OR Apache-2.0), commit ca999a7d,
//! `crates/ui-egui/src/ai_connect.rs` and `crates/ui-egui/src/help.rs`.
//!
//! # Rules
//! - Nothing is read or written unless the desktop app asked for it ([`App::with_ai_apps`]), so
//!   tests and picture runs never touch an assistant's file.
//! - An assistant the person disconnected here is left out of later starts until they connect it.
//! - Connect also turns on "Let AI agents connect", and the window says so before the click.
//!
//! # Dependencies
//! - crates/mcp/src/agent_setup.rs (`AgentSetup`)
//! - crates/engine/src/user_config.rs (`ClientHomes`)
//! - crates/ui-egui/src/agent_access.rs (the window access setting)
//!
//! # Do not
//! - Read the assistants' files on the window thread at start.
use crate::ui_kit::button::{self, Size};
use crate::ui_kit::dialog::{self, Dialog, Outcome};
use crate::ui_kit::form_row::{FormWidth, form_row};
use crate::{App, fonts, theme};
use pcbcraft_engine::user_config::ClientHomes;
use pcbcraft_mcp::agent_setup::{Action, AgentSetup, Change, Client, State as Entry};
use pcbcraft_text::t;
use std::path::Path;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

/// What the app keeps between frames.
#[derive(Default)]
pub(crate) struct State {
    /// How to set assistants up, or why that is not possible here; `None` until the desktop app
    /// asks.
    setup: Option<Result<AgentSetup, String>>,
    /// Whether this run adds our entry by itself; a development build does not.
    at_start: bool,
    /// The setting as last acted on.
    applied: Option<bool>,
    /// What the worker did, once it is done.
    job: Option<Receiver<Report>>,
    /// The window, while it is open.
    view: Option<View>,
}

/// What the worker did to the assistants' settings.
#[derive(Default)]
struct Report {
    /// The id and name of each assistant that got a new entry.
    added: Vec<(&'static str, &'static str)>,
    /// One sentence for each assistant that could not be changed.
    failed: Vec<String>,
}

/// The assistants as last looked at, and what the last button did.
#[derive(Default)]
struct View {
    clients: Vec<Client>,
    result: Option<Result<String, String>>,
}

impl App {
    /// Let this run add our entry to the assistants in `homes`, naming the CLI at `cli`.
    ///
    /// # Rules
    /// - A picture run (`--capture`) never does.
    /// - With `at_start` false only the buttons write. A development build passes that, so it does
    ///   not put its own path in place of the installed app's.
    ///
    /// # Dependencies
    /// - apps/pcbcraft/src/main.rs
    pub fn with_ai_apps(mut self, homes: ClientHomes, cli: &Path, at_start: bool) -> Self {
        if self.capture.is_none() {
            let setup = if cli.is_file() {
                AgentSetup::new(homes, cli).map_err(|e| e.to_string())
            } else {
                Err(t!("agents.connect.no_cli"))
            };
            self.ai_apps.setup = Some(setup);
            self.ai_apps.at_start = at_start;
        }
        self
    }

    /// Follow the "available to AI apps" setting and report what a finished worker did.
    pub(crate) fn ai_apps_tick(&mut self, ctx: &egui::Context) {
        let Some(Ok(setup)) = &self.ai_apps.setup else {
            return;
        };
        if !self.ai_apps.at_start {
            return;
        }
        let wanted = self.preferences.connect_ai_apps;
        if self.ai_apps.job.is_none() && self.ai_apps.applied != Some(wanted) {
            // Off at the start means nothing to do, unless an entry could not be taken out before.
            let start =
                wanted || self.ai_apps.applied.is_some() || self.preferences.ai_apps_remove_again;
            self.ai_apps.applied = Some(wanted);
            if start {
                let left_out = self.preferences.ai_apps_left_out.clone();
                self.ai_apps.job = register(setup.clone(), wanted, left_out, ctx.clone());
            }
        }
        let Some(job) = &self.ai_apps.job else { return };
        let Report { added, failed } = match job.try_recv() {
            Ok(report) => report,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Report::default(),
        };
        self.ai_apps.job = None;
        if self.ai_apps.view.is_some() {
            self.look_for_ai_apps(None);
        }
        self.preferences.ai_apps_remove_again = false;
        if self.ai_apps.applied == Some(false) {
            if !failed.is_empty() {
                self.preferences.ai_apps_remove_again = true;
                self.message = failed.join(" ");
            }
            // The next time it is on, the assistants are news again.
            self.preferences.ai_apps_announced.clear();
            return;
        }
        let known = &mut self.preferences.ai_apps_announced;
        let mut names = vec![];
        for (id, label) in added {
            if !known.iter().any(|k| k == id) {
                known.push(id.to_owned());
                names.push(label);
            }
        }
        if !names.is_empty() {
            self.message = t!("agents.connect.announce", names = names.join(", "));
        }
    }

    /// Whether the worker is still going, for tests.
    #[cfg(test)]
    pub(crate) fn ai_apps_working(&self) -> bool {
        self.ai_apps.job.is_some()
    }

    /// Open Help, Connect AI assistants.
    pub(crate) fn open_ai_apps(&mut self) {
        self.look_for_ai_apps(None);
    }

    fn look_for_ai_apps(&mut self, result: Option<Result<String, String>>) {
        let clients = match &self.ai_apps.setup {
            Some(Ok(setup)) => setup.clients(),
            _ => vec![],
        };
        self.ai_apps.view = Some(View { clients, result });
    }

    /// Do what one assistant's button says, then look again so every row is current.
    fn change_ai_app(&mut self, client: &Client, action: Action) {
        let Some(Ok(setup)) = &self.ai_apps.setup else {
            return;
        };
        let changed = setup.apply(client, action, false);
        let left_out = &mut self.preferences.ai_apps_left_out;
        let result = match changed {
            Err(e) => Err(t!(
                "agents.connect.failed",
                name = client.label,
                why = e.to_string()
            )),
            Ok(Change::Custom) => Err(t!("agents.connect.own_entry", name = client.label)),
            Ok(_) if action == Action::Connect => {
                left_out.retain(|id| id != client.id);
                self.preferences.let_agents_connect = true;
                Ok(t!("agents.connect.done", name = client.label))
            }
            Ok(_) => {
                if !left_out.iter().any(|id| id == client.id) {
                    left_out.push(client.id.to_owned());
                }
                // The window stays open to the assistants that are still connected.
                if setup.clients().iter().any(|c| c.state == Entry::Connected) {
                    Ok(t!("agents.connect.removed", name = client.label))
                } else {
                    self.preferences.let_agents_connect = false;
                    Ok(t!("agents.connect.removed_last", name = client.label))
                }
            }
        };
        self.look_for_ai_apps(Some(result));
    }

    /// The Connect AI assistants window, while it is open.
    pub(crate) fn ai_apps_window(&mut self, ctx: &egui::Context) {
        let Some(view) = self.ai_apps.view.take() else {
            return;
        };
        let title = t!("agents.connect.title");
        let (done, done_tip) = (t!("agents.connect.close"), t!("agents.connect.close.tip"));
        let spec = Dialog {
            id: "connect-ai-assistants",
            title: &title,
            width: 560.0,
            tabs: &[],
            note: None,
            cancel: None,
            primary: (&done, &done_tip),
        };
        let mut pressed = None;
        let access = self.preferences.let_agents_connect;
        // The worker may be writing the same files, so the buttons wait the moment it takes.
        let idle = self.ai_apps.job.is_none();
        let outcome = dialog::show(ctx, &spec, &mut 0, |ui, _| {
            let t = theme::tokens(ui.ctx());
            let setup = match &self.ai_apps.setup {
                Some(Ok(setup)) => setup,
                Some(Err(why)) => {
                    ui.add(
                        egui::Label::new(fonts::text(fonts::Role::Body, why).color(t.red)).wrap(),
                    );
                    return;
                }
                None => return,
            };
            paragraph(ui, t!("agents.connect.note"));
            for client in &view.clients {
                if let Some(action) = row(ui, client, access, idle) {
                    pressed = Some((client.clone(), action));
                }
            }
            if view.clients.is_empty() {
                paragraph(ui, t!("agents.connect.none"));
            }
            match &view.result {
                Some(Ok(said)) => paragraph(ui, said.clone()),
                Some(Err(why)) => {
                    ui.add(
                        egui::Label::new(fonts::text(fonts::Role::Body, why).color(t.red)).wrap(),
                    );
                }
                None => {}
            }
            ui.add_space(theme::SPACE[3]);
            paragraph(ui, t!("agents.connect.other"));
            let snippet = setup.snippet();
            ui.add(egui::Label::new(egui::RichText::new(&snippet).monospace()).wrap());
            if button::secondary_button(
                ui,
                None,
                &t!("agents.connect.copy"),
                &t!("agents.connect.copy.tip"),
                Size::Small,
                true,
            )
            .clicked()
            {
                ui.ctx().copy_text(snippet);
            }
        });
        if outcome == Outcome::Open {
            self.ai_apps.view = Some(view);
        }
        if let Some((client, action)) = pressed {
            self.change_ai_app(&client, action);
        }
    }
}

fn paragraph(ui: &mut egui::Ui, words: String) {
    let muted = theme::tokens(ui.ctx()).muted;
    ui.add(egui::Label::new(fonts::text(fonts::Role::Body, words).color(muted)).wrap());
    ui.add_space(theme::SPACE[2]);
}

/// One assistant: its name, where it stands, and its buttons. Gives the action when pressed.
///
/// # Rules
/// - Connected means both halves are there: our entry, and access to this window.
/// - An entry of ours can always be taken out, without letting agents in first.
/// - The buttons are off until `idle`.
fn row(ui: &mut egui::Ui, client: &Client, access: bool, idle: bool) -> Option<Action> {
    let (add, remove) = (Some(Action::Connect), Some(Action::Disconnect));
    let (state, actions) = match (&client.state, access) {
        (Entry::Connected, true) => (t!("agents.connect.state.on"), [None, remove]),
        (Entry::Connected, false) => (t!("agents.connect.state.no_access"), [add, remove]),
        (Entry::NotConnected, _) => (t!("agents.connect.state.off"), [add, None]),
        (Entry::Outdated, _) => (t!("agents.connect.state.old"), [add, remove]),
        (Entry::Custom, _) => (t!("agents.connect.state.own"), [None, None]),
        (Entry::Unreadable(_), _) => (t!("agents.connect.state.unreadable"), [None, None]),
    };
    let file = client.file.display().to_string();
    let error = match &client.state {
        Entry::Unreadable(why) => Some(why.as_str()),
        _ => None,
    };
    form_row(
        ui,
        FormWidth::Page,
        client.label,
        Some(&state),
        error,
        |ui| {
            let mut pressed = None;
            for action in actions.into_iter().flatten() {
                let (label, tip) = match action {
                    Action::Connect => (
                        t!("agents.connect.connect", name = client.label),
                        t!("agents.connect.connect.tip", file = file),
                    ),
                    Action::Disconnect => (
                        t!("agents.connect.disconnect", name = client.label),
                        t!("agents.connect.disconnect.tip", file = file),
                    ),
                };
                if button::secondary_button(ui, None, &label, &tip, Size::Small, idle).clicked() {
                    pressed = Some(action);
                }
            }
            pressed
        },
    )
}

/// Add our entry to every assistant but `left_out`, or take it out of all, on a worker thread.
/// An assistant that fails is skipped and named in the report.
fn register(
    setup: AgentSetup,
    add: bool,
    left_out: Vec<String>,
    ctx: egui::Context,
) -> Option<Receiver<Report>> {
    let (tx, rx) = channel();
    std::thread::Builder::new()
        .name("ai-apps".into())
        .spawn(move || {
            let action = if add {
                Action::Connect
            } else {
                Action::Disconnect
            };
            let mut report = Report::default();
            for client in setup.clients() {
                if add && left_out.iter().any(|id| id == client.id) {
                    continue;
                }
                match setup.apply(&client, action, false) {
                    Ok(Change::Added) => report.added.push((client.id, client.label)),
                    Ok(_) => {}
                    Err(e) => report.failed.push(t!(
                        "agents.connect.failed",
                        name = client.label,
                        why = e.to_string()
                    )),
                }
            }
            let _ = tx.send(report);
            ctx.request_repaint();
        })
        .ok()?;
    Some(rx)
}
