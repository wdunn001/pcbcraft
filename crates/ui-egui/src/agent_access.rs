//! "Let AI agents connect": opens and closes the window's channel for outside agents while the
//! app runs, and answers the calls that change which design the window shows.
//!
//! Context: adapted from SolidCraft (MIT OR Apache-2.0), commit ca999a7d,
//! `crates/ui-egui/src/control_switch.rs`. The channel is `pcbcraft_mcp::LiveServer`.
//!
//! # Rules
//! - Off until the person turns it on in Preferences, Assistant.
//! - Nothing starts unless the desktop app asked for it ([`App::with_agent_access`]), so tests and
//!   picture runs open no port.
//! - Open, save and new run here, on the window's side, so the path and title follow.
//!
//! # Dependencies
//! - crates/mcp/src/live.rs (`LiveServer`, `WINDOW_TOOLS`)
//! - crates/engine/src/user_config.rs (`subfolder`)
//! - crates/ui-egui/src/files_home.rs (`DEFAULT_PROJECT_PATH`)
//!
//! # Do not
//! - Open a dialog for an agent's call.
use crate::App;
use crate::fonts;
use crate::theme;
use crate::ui_kit::button::{Size, secondary_button};
use crate::ui_kit::card::card;
use crate::ui_kit::checkbox::checkbox;
use crate::ui_kit::form_row::{FormWidth, form_row};
use pcbcraft_text::t;

#[cfg(target_arch = "wasm32")]
pub(crate) use browser::State;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use desktop::State;

/// What the settings card says about the channel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Status {
    /// Nothing listens.
    Off,
    /// Agents on this computer can reach the window.
    Listening,
    /// The channel did not start, and why.
    Failed(String),
}

impl App {
    /// The Preferences card with the "Let AI agents connect" switch.
    ///
    /// # Do not
    /// - Show it in the browser; a page cannot listen for programs on the computer.
    ///
    /// # Dependencies
    /// - crates/ui-egui/src/preferences/mod.rs (Assistant tab)
    pub(crate) fn agent_access_card(&mut self, ui: &mut egui::Ui) {
        let t = theme::tokens(ui.ctx());
        card(
            ui,
            &t!("agents.access.title"),
            None,
            |_| {},
            |ui| {
                form_row(
                    ui,
                    FormWidth::Page,
                    &t!("agents.access.allow"),
                    Some(&t!("agents.access.allow.hint")),
                    None,
                    |ui| {
                        checkbox(
                            ui,
                            &mut self.preferences.let_agents_connect,
                            &t!("agents.access.allow"),
                            &t!("agents.access.allow.tip"),
                        );
                    },
                );
                form_row(
                    ui,
                    FormWidth::Page,
                    &t!("agents.apps.allow"),
                    Some(&t!("agents.apps.allow.hint")),
                    None,
                    |ui| {
                        checkbox(
                            ui,
                            &mut self.preferences.connect_ai_apps,
                            &t!("agents.apps.allow"),
                            &t!("agents.apps.allow.tip"),
                        );
                    },
                );
                let failed = matches!(self.agent_access.status(), Status::Failed(_));
                let (words, colour) = match self.agent_access.status() {
                    Status::Off => (t!("agents.access.off"), t.muted),
                    Status::Listening => (t!("agents.access.on"), t.muted),
                    Status::Failed(why) => (t!("agents.access.failed", why = why), t.red),
                };
                ui.add(egui::Label::new(fonts::caption(words).color(colour)).wrap());
                #[cfg(not(target_arch = "wasm32"))]
                if failed {
                    ui.add_space(theme::SPACE[1]);
                    if secondary_button(
                        ui,
                        None,
                        &t!("agents.access.retry"),
                        &t!("agents.access.retry.tip"),
                        Size::Normal,
                        true,
                    )
                    .clicked()
                    {
                        self.retry_agent_channel(ui.ctx());
                    }
                }
            },
        );
    }
}

#[cfg(target_arch = "wasm32")]
mod browser {
    /// The browser build has no channel.
    #[derive(Default)]
    pub(crate) struct State;

    impl State {
        pub(crate) fn status(&self) -> super::Status {
            super::Status::Off
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod desktop {
    use super::Status;
    use crate::{App, files_home};
    use pcbcraft_mcp::{LiveServer, WindowCall, picture_result, tool_reply};
    use pcbcraft_text::t;
    use serde_json::{Value, json};
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::mpsc::{Receiver, Sender, channel};
    use std::time::Duration;

    /// Frames drawn before a picture is taken, so an edit made just before it is on screen.
    const SETTLE_FRAMES: u32 = 3;
    /// How long a picture may take. The channel itself waits longer, so this answer arrives.
    const PICTURE_TIMEOUT: Duration = Duration::from_secs(8);
    /// The longest side of a picture, in pixels; a larger window is scaled down to it.
    const PICTURE_SIDE: u32 = 2000;

    /// A picture of the window an agent waits for.
    struct Picture {
        reply: Sender<Value>,
        asked: pcbcraft_clock::Instant,
        frames: u32,
        /// Marks the frame egui hands back as this one's.
        mark: Arc<()>,
    }

    /// The channel as the window holds it.
    #[derive(Default)]
    pub(crate) struct State {
        /// Where connection files go; `None` until the desktop app asks for the channel.
        folder: Option<PathBuf>,
        running: Option<(LiveServer, Receiver<WindowCall>)>,
        /// The setting as last acted on, so a failed start is not tried again every frame.
        applied: bool,
        error: Option<String>,
        /// The file and the revision in it that agents were last told.
        saved: (String, Option<u64>),
        pictures: Vec<Picture>,
    }

    impl State {
        pub(crate) fn status(&self) -> Status {
            match (&self.error, &self.running) {
                (Some(why), _) => Status::Failed(why.clone()),
                (None, Some(_)) => Status::Listening,
                (None, None) => Status::Off,
            }
        }

        /// The port the channel listens on, for tests.
        #[cfg(test)]
        pub(crate) fn port(&self) -> Option<u16> {
            self.running.as_ref().map(|(server, _)| server.port())
        }
    }

    /// The window's frame as a PNG no longer than [`PICTURE_SIDE`].
    fn png(frame: &egui::ColorImage) -> Result<Vec<u8>, String> {
        let side = |n: usize| u32::try_from(n).map_err(|e| e.to_string());
        let (w, h) = (side(frame.size[0])?, side(frame.size[1])?);
        let bytes = frame.pixels.iter().flat_map(|p| p.to_array()).collect();
        let whole = image::RgbaImage::from_raw(w, h, bytes).ok_or("the frame is incomplete")?;
        let mut picture = image::DynamicImage::from(whole);
        if w.max(h) > PICTURE_SIDE {
            picture = picture.thumbnail(PICTURE_SIDE, PICTURE_SIDE);
        }
        let mut out = std::io::Cursor::new(vec![]);
        picture
            .write_to(&mut out, image::ImageFormat::Png)
            .map_err(|e| e.to_string())?;
        Ok(out.into_inner())
    }

    impl App {
        /// Let this window open its channel for agents when the setting is on.
        ///
        /// # Rules
        /// - A picture run (`--capture`) never opens it.
        ///
        /// # Dependencies
        /// - apps/pcbcraft/src/main.rs
        pub fn with_agent_access(mut self) -> Self {
            if self.capture.is_none() {
                self.agent_access.folder = self.user_config().subfolder("control").ok();
            }
            self
        }

        /// Follow the setting and answer waiting calls. Runs before each frame, and while the
        /// window is hidden.
        pub(crate) fn agent_access_tick(&mut self, ctx: &egui::Context) {
            self.follow_agent_setting(ctx);
            self.tell_agents_the_file();
            loop {
                let next = match &self.agent_access.running {
                    Some((_, calls)) => calls.try_recv(),
                    None => return,
                };
                let Ok(call) = next else { break };
                // Withdrawn while the window was busy: the agent was told it did not run.
                if !call.begin() {
                    continue;
                }
                if call.name == "screenshot" {
                    self.agent_access.pictures.push(Picture {
                        reply: call.reply,
                        asked: pcbcraft_clock::instant_now(),
                        frames: 0,
                        mark: Arc::new(()),
                    });
                    continue;
                }
                let answer = tool_reply(self.window_call(&call.name, &call.args));
                self.tell_agents_the_file();
                let _ = call.reply.send(answer);
            }
            self.take_pictures(ctx);
        }

        /// Ask for the pictures that are due and answer the ones whose frame came.
        ///
        /// # Rules
        /// - A minimised or covered window draws nothing, and the agent is told at once.
        fn take_pictures(&mut self, ctx: &egui::Context) {
            if self.agent_access.pictures.is_empty() {
                return;
            }
            let (hidden, frames) = ctx.input(|i| {
                let frames: Vec<_> = i
                    .events
                    .iter()
                    .filter_map(|e| match e {
                        egui::Event::Screenshot {
                            user_data, image, ..
                        } => Some((user_data.data.clone()?, image.clone())),
                        _ => None,
                    })
                    .collect();
                (i.viewport().visible() == Some(false), frames)
            });
            let revision = self.revision;
            self.agent_access.pictures.retain_mut(|picture| {
                let mine = frames.iter().find(|(mark, _)| {
                    mark.downcast_ref::<Arc<()>>()
                        .is_some_and(|m| Arc::ptr_eq(m, &picture.mark))
                });
                let answer = if let Some((_, image)) = mine {
                    let caption = format!("the PCBCraft window; revision {revision}");
                    match png(image) {
                        Ok(bytes) => picture_result(&bytes, &caption),
                        Err(e) => tool_reply(Err(e)),
                    }
                } else if hidden || picture.asked.elapsed() > PICTURE_TIMEOUT {
                    tool_reply(Err("the PCBCraft window is minimised or covered, so it draws nothing to picture; use view schematic or pcb".into()))
                } else {
                    picture.frames += 1;
                    if picture.frames == SETTLE_FRAMES {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(
                            egui::UserData::new(picture.mark.clone()),
                        ));
                    }
                    return true;
                };
                let _ = picture.reply.send(answer);
                false
            });
            ctx.request_repaint_after(Duration::from_millis(16));
        }

        /// Pass on the window's file and saved revision when they changed.
        fn tell_agents_the_file(&mut self) {
            let path = if self.project_never_saved() {
                String::new()
            } else {
                self.path.clone()
            };
            let saved = (path, self.saved_revision);
            let state = &mut self.agent_access;
            if let Some((server, _)) = &state.running
                && state.saved != saved
            {
                server.set_saved(&saved.0, saved.1);
                state.saved = saved;
            }
        }

        /// Try once more to open the channel while the switch stays on.
        pub(crate) fn retry_agent_channel(&mut self, ctx: &egui::Context) {
            if !self.preferences.let_agents_connect || self.agent_access.error.is_none() {
                return;
            }
            self.agent_access.applied = false;
            self.follow_agent_setting(ctx);
        }

        fn follow_agent_setting(&mut self, ctx: &egui::Context) {
            let Some(folder) = self.agent_access.folder.clone() else {
                return;
            };
            let wanted = self.preferences.let_agents_connect;
            if self.agent_access.applied == wanted {
                return;
            }
            self.agent_access.applied = wanted;
            self.agent_access.error = None;
            self.agent_access.saved = Default::default();
            // Dropping the old one closes it and removes its file.
            self.agent_access.running = None;
            self.agent_access.pictures.clear();
            if !wanted {
                return;
            }
            let (tx, rx) = channel();
            let ctx = ctx.clone();
            match LiveServer::start(&folder, self.session.clone(), tx, move || {
                ctx.request_repaint();
            }) {
                Ok(server) => self.agent_access.running = Some((server, rx)),
                Err(e) => self.agent_access.error = Some(e.to_string()),
            }
        }

        /// Run one of `pcbcraft_mcp::WINDOW_TOOLS` as the File menu would.
        ///
        /// # Rules
        /// - A design that does not open leaves the window's path as it was.
        ///
        /// # Do not
        /// - Leave the design setup window open; an agent cannot answer it.
        fn window_call(&mut self, name: &str, args: &Value) -> Result<Value, String> {
            let path = args.get("path").and_then(Value::as_str).unwrap_or_default();
            let done = match name {
                "open" | "save" => {
                    // The recent list takes the window's path, so the new one goes in first.
                    let before = std::mem::replace(&mut self.path, path.to_owned());
                    let mut args = args.clone();
                    if name == "save"
                        && before != path
                        && let Some(map) = args.as_object_mut()
                    {
                        map.entry("previous_path").or_insert_with(|| json!(&before));
                    }
                    let done = self.tool_call(name, args);
                    if !done {
                        self.path = before;
                    }
                    done
                }
                _ => {
                    let wizard = self.setup_wizard.open;
                    let done = self.tool_call(name, args.clone());
                    self.setup_wizard.open = wizard;
                    if done {
                        self.path = files_home::DEFAULT_PROJECT_PATH.into();
                        self.saved_revision = None;
                    }
                    done
                }
            };
            if !done {
                return Err(if self.message.is_empty() {
                    t!("dialogs.tool_call.operation_failed")
                } else {
                    self.message.clone()
                });
            }
            if name != "save" {
                self.select(None);
                self.home_open = false;
            }
            Ok(json!({
                "revision": self.revision,
                "name": self.project.name,
                "path": if name == "save" || name == "open" { path } else { "" },
            }))
        }
    }

    #[cfg(all(test, not(target_arch = "wasm32")))]
    mod retry_tests {
        use super::Status;
        use crate::App;
        use crate::Preferences;
        use crate::e2e_session::{private_config, session_with};

        #[test]
        fn retry_after_start_failure_reaches_listening_state() -> Result<(), String> {
            let (config, home) = private_config("agent-retry")?;
            let control = config.subfolder("control")?;
            if control.exists() {
                if control.is_dir() {
                    std::fs::remove_dir_all(&control).map_err(|e| e.to_string())?;
                } else {
                    std::fs::remove_file(&control).map_err(|e| e.to_string())?;
                }
            }
            std::fs::write(&control, "block").map_err(|e| e.to_string())?;
            let mut app = App::create(
                session_with(&config),
                Preferences {
                    setup_wizard_seen: true,
                    let_agents_connect: true,
                    ..Preferences::default()
                },
                None,
                None,
            )
            .with_agent_access();
            let ctx = egui::Context::default();
            app.agent_access_tick(&ctx);
            assert!(
                matches!(app.agent_access.status(), Status::Failed(_)),
                "start should fail when the control path is not a folder"
            );
            assert!(app.agent_access.port().is_none());
            for _ in 0..5 {
                app.agent_access_tick(&ctx);
            }
            assert!(
                matches!(app.agent_access.status(), Status::Failed(_)),
                "the channel should not retry on its own each frame"
            );
            std::fs::remove_file(&control).map_err(|e| e.to_string())?;
            std::fs::create_dir(&control).map_err(|e| e.to_string())?;
            app.retry_agent_channel(&ctx);
            assert!(app.agent_access.port().is_some());
            assert_eq!(app.agent_access.status(), Status::Listening);
            drop(app);
            let _ = std::fs::remove_dir_all(&home);
            Ok(())
        }
    }
}
