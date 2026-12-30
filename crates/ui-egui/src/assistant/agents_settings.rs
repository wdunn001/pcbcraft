//! Settings card for coding agents over the Agent Client Protocol (desktop only).
//!
//! Context: listed under Assistant preferences beside model connections.
//! Rules: every control has a tooltip; install hints are copyable; tests run on a thread.
//! Do not: store agent credentials in preferences.

use super::agents;
use super::settings::text_input;
use super::text;
use crate::ui_kit::button::{self, Size};
use crate::ui_kit::card::card;
use crate::ui_kit::form_row::{FormWidth, form_row};
use crate::ui_kit::icons;
use crate::{App, fonts, theme};
use pcbcraft_assistant::{AssistantBackend, CustomAgent, test_agent};
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum AgentTest {
    #[default]
    Idle,
    Running,
    Done(Result<String, String>),
}

pub(crate) struct AgentDialog {
    pub name: String,
    pub command: String,
    pub error: String,
}

impl AgentDialog {
    fn new() -> Self {
        Self {
            name: String::new(),
            command: String::new(),
            error: String::new(),
        }
    }
}

/// Agents found on this computer and ones the user added.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn agents_card(app: &mut App, ui: &mut egui::Ui) {
    let t = theme::tokens(ui.ctx());
    card(
        ui,
        &text::agents_title(),
        None,
        |_| {},
        |ui| {
            if app.assistant.detecting.is_some() {
                ui.label(fonts::text(fonts::Role::Body, text::detecting()).color(t.muted));
            }
            let detection = app.assistant.agent_detection.as_ref();
            let rows = agents::entries(detection, &app.assistant.agent_prefs);
            if rows.is_empty() && detection.is_some() {
                ui.label(fonts::text(fonts::Role::Body, text::no_agents()).color(t.muted));
            }
            let mut pick = None;
            let mut remove = None;
            let mut test_row = None;
            for row in &rows {
                ui.horizontal_wrapped(|ui| {
                    let in_use = match &app.assistant.agent_prefs.backend {
                        AssistantBackend::Agent { id } => id == &row.id,
                        _ => false,
                    };
                    let use_label = if in_use {
                        text::agent_in_use()
                    } else {
                        text::agent_use()
                    };
                    if button::secondary_button(
                        ui,
                        None,
                        &use_label,
                        &text::agent_use_tip(),
                        Size::Small,
                        !in_use,
                    )
                    .clicked()
                    {
                        pick = Some(row.id.clone());
                    }
                    if button::secondary_button(
                        ui,
                        None,
                        &text::test_agent(),
                        &text::test_agent_tip(),
                        Size::Small,
                        !row.argv.is_empty(),
                    )
                    .clicked()
                    {
                        test_row = Some(row.argv.clone());
                    }
                    if !row.found
                        && button::ghost_button(
                            ui,
                            None,
                            &text::remove(),
                            &text::remove_tip(),
                            Size::Small,
                            true,
                        )
                        .clicked()
                    {
                        remove = Some(row.id.clone());
                    }
                    ui.label(fonts::strong(&row.name).color(t.text));
                    ui.label(fonts::caption(row.detail()).color(t.muted));
                    ui.label(fonts::caption(login_label(row.login)).color(t.muted));
                });
                ui.add_space(theme::SPACE[0]);
            }
            if let Some(d) = detection {
                for (id, name, install) in agents::missing_installs(d) {
                    let line = format!("{name}: {install}");
                    ui.horizontal_wrapped(|ui| {
                        ui.add(egui::Label::new(fonts::caption(&line).color(t.muted)).wrap());
                        if button::secondary_button(
                            ui,
                            None,
                            &text::copy_install(),
                            &text::copy_install_tip(),
                            Size::Small,
                            true,
                        )
                        .clicked()
                        {
                            ui.ctx().copy_text(install.to_string());
                        }
                        let _ = id;
                    });
                }
            }
            ui.horizontal(|ui| {
                if button::secondary_button(
                    ui,
                    Some(icons::PLUS),
                    &text::add_agent(),
                    &text::add_agent_tip(),
                    Size::Normal,
                    app.assistant.agent_dialog.is_none(),
                )
                .clicked()
                {
                    app.assistant.agent_dialog = Some(AgentDialog::new());
                }
                if button::secondary_button(
                    ui,
                    None,
                    &text::refresh_agents(),
                    &text::refresh_agents_tip(),
                    Size::Normal,
                    app.assistant.detecting.is_none(),
                )
                .clicked()
                {
                    app.assistant_refresh_agents();
                }
            });
            if let Some(id) = pick {
                app.assistant.agent_pick = None;
                app.assistant.agent_prefs.backend = AssistantBackend::Agent { id };
                app.assistant_save_agent_prefs();
                app.assistant_reconnect();
            }
            if let Some(id) = remove {
                app.assistant.agent_prefs.custom.retain(|a| a.id != id);
                app.assistant_save_agent_prefs();
            }
            if let Some(argv) = test_row {
                let work = app.assistant_work_dir();
                let slot = Arc::new(Mutex::new(AgentTest::Running));
                let shared = slot.clone();
                std::thread::spawn(move || {
                    let result = test_agent(&argv, &work);
                    match shared.lock() {
                        Ok(mut g) => *g = AgentTest::Done(result),
                        Err(e) => {
                            let mut g = e.into_inner();
                            *g = AgentTest::Done(Err("test state busy".into()));
                        }
                    }
                });
                app.assistant.agent_test = Some(slot);
            }
            if let Some(slot) = app.assistant.agent_test.as_ref()
                && let Ok(g) = slot.lock()
            {
                match &*g {
                    AgentTest::Running => {
                        ui.label(fonts::text(fonts::Role::Body, text::testing()).color(t.muted));
                    }
                    AgentTest::Done(Ok(line)) => {
                        ui.label(fonts::text(fonts::Role::Body, line).color(t.mask));
                    }
                    AgentTest::Done(Err(e)) => {
                        ui.label(fonts::text(fonts::Role::Body, e).color(t.red));
                    }
                    AgentTest::Idle => {}
                }
            }
        },
    );
}

fn login_label(login: pcbcraft_assistant::Login) -> String {
    match login {
        pcbcraft_assistant::Login::LooksLoggedIn => text::signed_in(),
        pcbcraft_assistant::Login::KeyInEnvironment => text::key_in_env(),
        pcbcraft_assistant::Login::NotLoggedIn => text::signed_out(),
        pcbcraft_assistant::Login::Unknown => String::new(),
    }
}

/// The form behind "Add custom command", a card in the page like "Add connection".
///
/// # Do not
/// - Open it as a window: Preferences is modal, so a window below it takes no clicks.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn agent_add_form(app: &mut App, ui: &mut egui::Ui) {
    let Some(mut dialog) = app.assistant.agent_dialog.take() else {
        return;
    };
    let t = theme::tokens(ui.ctx());
    let mut save = false;
    let mut cancel = false;
    card(
        ui,
        &text::add_agent_title(),
        None,
        |_| {},
        |ui| {
            form_row(ui, FormWidth::Page, &text::agent_name(), None, None, |ui| {
                text_input(
                    ui,
                    "prefs-agent-name",
                    &mut dialog.name,
                    320.0,
                    &text::agent_name(),
                    &text::agent_name_tip(),
                    false,
                );
            });
            form_row(
                ui,
                FormWidth::Page,
                &text::agent_command(),
                None,
                None,
                |ui| {
                    text_input(
                        ui,
                        "prefs-agent-command",
                        &mut dialog.command,
                        320.0,
                        &text::agent_command(),
                        &text::agent_command_tip(),
                        false,
                    );
                },
            );
            if !dialog.error.is_empty() {
                ui.label(fonts::text(fonts::Role::Body, dialog.error.as_str()).color(t.red));
            }
            ui.horizontal(|ui| {
                if button::primary_button(
                    ui,
                    None,
                    &text::add_agent_save(),
                    &text::add_agent_save_tip(),
                    Size::Normal,
                    true,
                )
                .clicked()
                {
                    save = true;
                }
                if button::ghost_button(
                    ui,
                    None,
                    &text::cancel(),
                    &text::cancel_tip(),
                    Size::Normal,
                    true,
                )
                .clicked()
                {
                    cancel = true;
                }
            });
        },
    );
    if save {
        let command = dialog.command.trim();
        if command.is_empty() {
            dialog.error = text::agent_command_missing();
            app.assistant.agent_dialog = Some(dialog);
            return;
        }
        let id = agents::next_custom_id(&app.assistant.agent_prefs.custom);
        let name = if dialog.name.trim().is_empty() {
            command.to_string()
        } else {
            dialog.name.trim().to_string()
        };
        app.assistant.agent_prefs.custom.push(CustomAgent {
            id: id.clone(),
            name,
            command: command.to_string(),
        });
        app.assistant.agent_pick = None;
        app.assistant.agent_prefs.backend = AssistantBackend::Agent { id };
        app.assistant_save_agent_prefs();
        app.assistant_reconnect();
    } else if !cancel {
        app.assistant.agent_dialog = Some(dialog);
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn agents_card(_app: &mut App, _ui: &mut egui::Ui) {}
