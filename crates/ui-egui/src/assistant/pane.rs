//! The Assistant pane body: header, conversation, composer.
//!
//! Context: drawn in the right aside's lower tab; a self-contained function so the dockable
//! workbench can host it as a tab without changes.
//! Rules: 16 px margins, 12 px between groups, every control has a tooltip, the state is a word
//! beside the dot, never colour alone. Nothing here sends a request; it calls `App::assistant_*`.

use super::cards::{self, Pressed};
use super::{Phase, text};
use crate::App;
use crate::a11y::Named;
use pcbcraft_assistant::{Item, StepState};

/// Draw the pane into `ui`.
pub(crate) fn show(app: &mut App, ui: &mut egui::Ui) {
    let muted = app.muted();
    let pane = ui.available_rect_before_wrap().intersect(ui.clip_rect());
    app.assistant.pane = Some(pane);
    #[cfg(not(target_arch = "wasm32"))]
    if app.assistant_drop_here(ui.ctx()) {
        for file in ui.input_mut(|i| std::mem::take(&mut i.raw.dropped_files)) {
            app.assistant_attach_path(file.path());
        }
    }
    egui::Frame::new()
        .inner_margin(egui::Margin::ZERO)
        .show(ui, |ui| {
            header(app, ui);
            sign_in_box(app, ui);
            if app.assistant.confirm_forget {
                forget_bar(app, ui);
            }
            if app.assistant.confirm_new {
                new_chat_bar(app, ui);
            }
            ui.add_space(12.0);
            if app.assistant.phase() == Phase::Off {
                off_state(app, ui);
            }
            // As drawn last time: its buttons take more rows in a narrow panel.
            let foot = app.assistant.composer_height.max(110.0);
            let waiting = app.assistant.waiting();
            // Questions waiting for an answer sit below the conversation so they are never
            // scrolled out of sight.
            let waiting_height = if waiting == 0 {
                0.0
            } else {
                (ui.available_height() - 90.0 - foot).clamp(140.0, 600.0)
            };
            let queued = app
                .assistant
                .transcript
                .items
                .iter()
                .filter(|i| matches!(i, Item::Queued { .. }))
                .count();
            let queue_height = (queued as f32 * QUEUED_ROW).min(3.0 * QUEUED_ROW);
            let height = (ui.available_height() - foot - waiting_height - queue_height).max(40.0);
            let mut pressed = None;
            let history = app.session.lock().map_or(0, |s| s.history_len());
            let live = app.assistant.live_undo(history);
            let phase = app.assistant.phase();
            egui::ScrollArea::vertical()
                .max_height(height)
                .stick_to_bottom(true)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let items = &app.assistant.transcript.items;
                    let view = cards::View {
                        muted,
                        undo_live: false,
                        at: 0,
                        list_all: app.assistant.list_all,
                    };
                    let working = matches!(phase, Phase::Working | Phase::Waiting);
                    let mut n = 0;
                    while n < items.len() {
                        let it = &items[n];
                        if cards::waits(it) || matches!(it, Item::Queued { .. }) {
                            n += 1;
                            continue;
                        }
                        if matches!(it, Item::Step { .. }) {
                            // Consecutive steps are one run; a waiting approval does not break it.
                            let mut run: Vec<&Item> = Vec::new();
                            while n < items.len()
                                && matches!(
                                    items[n],
                                    Item::Step { .. }
                                        | Item::ToolCall { .. }
                                        | Item::Approval { answer: None, .. }
                                        | Item::Permission { answer: None, .. }
                                )
                            {
                                if matches!(items[n], Item::Step { .. }) {
                                    run.push(&items[n]);
                                }
                                n += 1;
                            }
                            let first = match run.first() {
                                Some(Item::Step { id, .. }) => *id,
                                _ => 0,
                            };
                            let last_run = n >= items.len()
                                || !items[n..].iter().any(|i| matches!(i, Item::Step { .. }));
                            let live = working
                                && last_run
                                && run.iter().any(|i| {
                                    matches!(
                                        i,
                                        Item::Step {
                                            state: StepState::Waiting | StepState::Running,
                                            ..
                                        }
                                    )
                                });
                            let open = app.assistant.open_runs.contains(&first);
                            if let Some(p) = cards::run(ui, &run, live, open) {
                                pressed = Some(p);
                            }
                            ui.add_space(8.0);
                            continue;
                        }
                        if let Item::Suggestions(cards_list) = it {
                            let fresh = n + 1 == items.len() && phase == Phase::Ready;
                            if let Some(p) = cards::suggestions(ui, cards_list, fresh) {
                                pressed = Some(p);
                            }
                            n += 1;
                            continue;
                        }
                        let v = cards::View {
                            undo_live: live == Some(n),
                            at: n,
                            ..view
                        };
                        if let Some(p) = cards::item(ui, it, &v) {
                            pressed = Some(p);
                        }
                        let quiet = matches!(
                            it,
                            Item::Note { .. } | Item::ToolCall { .. } | Item::Plan(_)
                        );
                        ui.add_space(if quiet { 2.0 } else { 8.0 });
                        n += 1;
                    }
                    // Follow new rows, and the window growing or shrinking around them.
                    let marker = (app.assistant.transcript.items.len(), height as i32);
                    if app.assistant.seen != marker {
                        app.assistant.seen = marker;
                        ui.scroll_to_cursor(Some(egui::Align::BOTTOM));
                    }
                });
            if waiting > 0 {
                egui::ScrollArea::vertical()
                    .id_salt("assistant-waiting")
                    .max_height(waiting_height)
                    .show(ui, |ui| {
                        for it in &app.assistant.transcript.items {
                            if cards::waits(it)
                                && let Some(p) = cards::item(
                                    ui,
                                    it,
                                    &cards::View {
                                        muted,
                                        undo_live: false,
                                        at: 0,
                                        list_all: app.assistant.list_all,
                                    },
                                )
                            {
                                pressed = Some(p);
                            }
                        }
                    });
            }
            if queued > 0
                && let Some(p) = queue(app, ui, queue_height)
            {
                pressed = Some(p);
            }
            match pressed {
                Some(Pressed::Allow(id)) => app.assistant_answer(id, true, false),
                Some(Pressed::AlwaysAllow(id)) => app.assistant_answer(id, true, true),
                Some(Pressed::Deny(id)) => app.assistant_answer(id, false, false),
                Some(Pressed::ApplyEach(id)) => app.assistant_answer_each(id),
                Some(Pressed::Permission(key, option)) => {
                    app.assistant_answer_permission(key, &option);
                }
                Some(Pressed::QueuedNow(at)) => app.assistant_queued_now(at),
                Some(Pressed::QueuedEdit(at)) => app.assistant_edit_queued(at),
                Some(Pressed::QueuedRemove(at)) => {
                    app.assistant_unqueue(at);
                }
                Some(Pressed::Undo) => app.assistant_undo(),
                Some(Pressed::ToggleRun(id)) => {
                    if !app.assistant.open_runs.remove(&id) {
                        app.assistant.open_runs.insert(id);
                    }
                }
                Some(Pressed::ToggleList) => app.assistant.list_all = !app.assistant.list_all,
                Some(Pressed::Pick(title)) => app.assistant_pick(title),
                None => {}
            }
            let top = ui.cursor().top();
            composer(app, ui);
            let drawn = ui.cursor().top() - top;
            if (drawn - app.assistant.composer_height).abs() > 0.5 {
                app.assistant.composer_height = drawn;
                ui.ctx().request_repaint();
            }
        });
}

/// Height of the row of files above the message box.
const FILES_ROW: f32 = 34.0;

/// The files that go with the next message; pressing one takes it off.
fn file_chips(app: &mut App, ui: &mut egui::Ui) {
    if app.assistant.files.is_empty() {
        return;
    }
    let mut remove = None;
    egui::ScrollArea::horizontal()
        .id_salt("assistant-files")
        .max_height(FILES_ROW)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                for (at, file) in app.assistant.files.iter().enumerate() {
                    if ui
                        .button(text::file_chip(&file.name))
                        .on_hover_text(text::file_chip_tip(&file.name))
                        .clicked()
                    {
                        remove = Some(at);
                    }
                }
            });
        });
    if let Some(at) = remove {
        app.assistant.files.remove(at);
    }
}

/// Height of one waiting message above the message box.
const QUEUED_ROW: f32 = 30.0;

/// The messages waiting for their turn, just above the message box, each with what can be done.
fn queue(app: &App, ui: &mut egui::Ui, height: f32) -> Option<Pressed> {
    use crate::ui_kit::button::{self, Size};
    let mut pressed = None;
    egui::ScrollArea::vertical()
        .id_salt("assistant-queue")
        .max_height(height)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            for (at, item) in app.assistant.transcript.items.iter().enumerate() {
                let Item::Queued { text, files } = item else {
                    continue;
                };
                ui.push_id(at, |ui| {
                    ui.horizontal(|ui| {
                        for (word, tip, press) in [
                            (
                                text::queued_now(),
                                text::queued_now_tip(),
                                Pressed::QueuedNow(at),
                            ),
                            (
                                text::queued_edit(),
                                text::queued_edit_tip(),
                                Pressed::QueuedEdit(at),
                            ),
                            (
                                text::queued_remove(),
                                text::queued_remove_tip(),
                                Pressed::QueuedRemove(at),
                            ),
                        ] {
                            if button::ghost_button(ui, None, &word, &tip, Size::Small, true)
                                .clicked()
                            {
                                pressed = Some(press);
                            }
                        }
                        let mut line = crate::t!("assistant.queued_line", text = text.as_str());
                        for file in files {
                            line.push_str(&format!(" [{}]", file.name));
                        }
                        ui.add(egui::Label::new(crate::fonts::caption(line)).truncate())
                            .on_hover_text(text.as_str())
                            .on_hover_text(text::queued_tip());
                    });
                });
            }
        });
    pressed
}

/// The empty state: connect an installed coding agent with one press, copy an install command
/// when there is none, or go to Preferences for a model connection.
fn off_state(app: &mut App, ui: &mut egui::Ui) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        agent_offers(app, ui);
        ui.add_space(12.0);
    }
    let blocked = pcbcraft_assistant::can_send(
        app.preferences.assistant_enabled,
        app.assistant_has_target(),
        app.assistant.host.http.is_some() || app.assistant.host.transport.is_some(),
        false,
    );
    ui.label(crate::fonts::strong(text::no_model_title()));
    ui.add_space(6.0);
    let body = match blocked {
        Err(pcbcraft_assistant::Blocked::NoHttp) => text::no_http_body(),
        Err(pcbcraft_assistant::Blocked::Disabled) => text::switched_off_body(),
        _ => text::no_model_body(),
    };
    ui.add(egui::Label::new(body).wrap());
    if blocked != Err(pcbcraft_assistant::Blocked::NoHttp)
        && ui
            .button(text::open_settings())
            .on_hover_text(text::open_settings_tip())
            .clicked()
    {
        app.open_preferences(crate::preferences::TAB_ASSISTANT);
    }
    ui.add_space(12.0);
}

/// The coding agents of this computer, each with its Connect button; with none, how to install one.
///
/// # Rules
/// - Nothing starts before the user presses Connect.
#[cfg(not(target_arch = "wasm32"))]
fn agent_offers(app: &mut App, ui: &mut egui::Ui) {
    use super::agents;
    use crate::ui_kit::button::{self, Size};
    let muted = app.muted();
    let searching = app.assistant.detecting.is_some();
    let mut rows = agents::entries(
        app.assistant.agent_detection.as_ref(),
        &app.assistant.agent_prefs,
    );
    // OpenCode first: it answers without an account.
    rows.sort_by_key(|row| row.id != "opencode");
    ui.label(crate::fonts::strong(text::connect_title()));
    ui.add_space(6.0);
    let mut connect = None;
    if !rows.is_empty() {
        ui.add(egui::Label::new(text::connect_body()).wrap());
        ui.add_space(6.0);
        for (at, row) in rows.iter().enumerate() {
            ui.horizontal_wrapped(|ui| {
                let word = text::connect(&row.name);
                let tip = text::connect_tip(&row.name);
                let pressed = if at == 0 {
                    button::primary_button(ui, None, &word, &tip, Size::Normal, true)
                } else {
                    button::secondary_button(ui, None, &word, &tip, Size::Normal, true)
                };
                if pressed.clicked() {
                    connect = Some(row.id.clone());
                }
                let login = super::agents_settings::login_label(row.login);
                ui.label(crate::fonts::caption(login).color(muted));
            });
        }
    } else if searching {
        ui.label(crate::fonts::caption(text::detecting()).color(muted));
    } else {
        ui.add(egui::Label::new(text::connect_none()).wrap());
        ui.add_space(6.0);
        let mut missing = app
            .assistant
            .agent_detection
            .as_ref()
            .map(agents::missing_installs)
            .unwrap_or_default();
        missing.sort_by_key(|(id, ..)| *id != "opencode");
        let mut missing = missing.into_iter();
        if let Some((_, name, install)) = missing.next() {
            install_row(ui, name, install);
        }
        if missing.len() > 0 {
            ui.menu_button(text::other_agents(), |ui| {
                for (_, name, install) in missing {
                    install_row(ui, name, install);
                }
            })
            .response
            .on_hover_text(text::other_agents_tip());
        }
        if button::secondary_button(
            ui,
            None,
            &text::refresh_agents(),
            &text::refresh_agents_tip(),
            Size::Normal,
            true,
        )
        .clicked()
        {
            app.assistant_refresh_agents();
        }
    }
    if let Some(id) = connect {
        app.assistant_connect_agent(id);
    }
}

/// An agent that is not installed, with the command that installs it.
fn install_row(ui: &mut egui::Ui, name: &str, install: &str) {
    use crate::ui_kit::button::{self, Size};
    ui.label(crate::fonts::strong(name));
    ui.horizontal_wrapped(|ui| {
        let (word, tip) = (text::copy(), text::copy_install_tip());
        if button::secondary_button(ui, None, &word, &tip, Size::Small, true).clicked() {
            ui.ctx().copy_text(install.to_string());
        }
        ui.add(egui::Label::new(crate::fonts::mono(install)).wrap());
    });
}

/// The state dot: painted, because no bundled font carries a dot glyph. Grey is off or stopped,
/// amber starting, working or waiting, green ready, red after the endpoint failed. The word beside
/// it and the tooltip say the same in text.
fn state_dot(ui: &mut egui::Ui, phase: Phase, failed: bool, word: &str) {
    let t = crate::theme::tokens(ui.ctx());
    let colour = if failed {
        t.red
    } else {
        match phase {
            Phase::Off | Phase::Stopped => t.muted,
            Phase::Starting | Phase::SignIn | Phase::Working | Phase::Waiting => t.gold,
            Phase::Ready => t.mask,
        }
    };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(12.0, 16.0), egui::Sense::hover());
    ui.painter().circle_filled(rect.center(), 4.0, colour);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, word));
    response.on_hover_text(format!("{0}. {1}", word, text::state_tip()));
}

fn header(app: &mut App, ui: &mut egui::Ui) {
    let phase = app.assistant.phase();
    let word = match phase {
        Phase::Off => text::state_off(),
        Phase::Starting => text::state_starting(),
        Phase::SignIn => text::state_sign_in(),
        Phase::Ready => text::state_ready(),
        Phase::Working => text::state_working(),
        Phase::Waiting => text::state_waiting(),
        Phase::Stopped => text::state_stopped(),
    };
    ui.horizontal_wrapped(|ui| {
        state_dot(ui, phase, app.assistant.failed, &word);
        ui.label(word).on_hover_text(text::state_tip());
        picker_switcher(app, ui);
        model_picker(app, ui);
        mode_picker(app, ui);
        if ui
            .add_enabled(phase != Phase::Off, egui::Button::new(text::new_chat()))
            .on_hover_text(text::new_chat_tip())
            .clicked()
        {
            if app.assistant.transcript.items.is_empty() {
                app.assistant_new_chat();
            } else {
                app.assistant.confirm_new = true;
            }
        }
        if app.assistant_uses_agent()
            && phase != Phase::Off
            && ui
                .button(text::disconnect())
                .on_hover_text(text::disconnect_tip())
                .clicked()
        {
            app.assistant_disconnect();
        }
        if ui
            .add_enabled(phase != Phase::Off, egui::Button::new(text::clear()))
            .on_hover_text(text::clear_tip())
            .clicked()
        {
            app.assistant.confirm_forget = true;
        }
        if ui
            .add_enabled(
                !app.assistant.transcript.items.is_empty(),
                egui::Button::new(text::export()),
            )
            .on_hover_text(text::export_tip())
            .clicked()
        {
            app.assistant_export();
        }
        super::window::button(app, ui);
    });
}

fn composer(app: &mut App, ui: &mut egui::Ui) {
    if !app.assistant.last_note.is_empty() {
        egui::CollapsingHeader::new(text::show_sent())
            .id_salt("assistant-sent")
            .show(ui, |ui| {
                ui.add(
                    egui::Label::new(crate::fonts::caption(app.assistant.last_note.as_str()))
                        .wrap(),
                );
            })
            .header_response
            .on_hover_text(text::show_sent_tip());
    }
    let off = !app.assistant_can_type();
    file_chips(app, ui);
    let next = matches!(
        app.assistant.transcript.items.last(),
        Some(Item::Suggestions(_))
    );
    let hint = if next {
        text::input_hint_next()
    } else {
        text::input_hint()
    };
    // A fixed id keeps the keyboard here when rows above come and go.
    let message_id = ui.make_persistent_id("assistant-message");
    let edit = ui.add_enabled(
        !off,
        egui::TextEdit::multiline(&mut app.assistant.input)
            .id(message_id)
            .desired_rows(2)
            .return_key(egui::KeyboardShortcut::new(
                egui::Modifiers::SHIFT,
                egui::Key::Enter,
            ))
            .desired_width(f32::INFINITY)
            .hint_text(&hint),
    );
    use crate::a11y::Named;
    let typing = edit.has_focus();
    app.assistant.typing = typing;
    // Escape takes the focus away before the box is drawn.
    let left = edit.lost_focus();
    edit.named(&hint).on_hover_text(if off {
        text::disabled_tip()
    } else {
        text::input_tip()
    });
    let (send_key, now_key, stop_key) = ui.input(|i| {
        let enter = i.key_pressed(egui::Key::Enter);
        (
            typing && enter && i.modifiers.matches_exact(egui::Modifiers::NONE),
            enter && i.modifiers.command,
            (typing || left) && i.key_pressed(egui::Key::Escape),
        )
    });
    ui.horizontal_wrapped(|ui| {
        ui.checkbox(&mut app.assistant.attach, text::attach())
            .on_hover_text(text::attach_tip());
        #[cfg(not(target_arch = "wasm32"))]
        if ui
            .add_enabled(!off, egui::Button::new(text::add_file()))
            .on_hover_text(text::add_file_tip())
            .clicked()
        {
            app.open_chooser(crate::path_chooser::Purpose::AssistantFile);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if app.assistant.host.clipboard.is_some() {
            let asked = ui
                .add_enabled(!off, egui::Button::new(text::paste_file()))
                .on_hover_text(text::paste_file_tip())
                .clicked();
            // The window sends no paste event for a copied picture; only the key coming up shows.
            let key = typing
                && ui.input(|i| {
                    let pasted = |e: &egui::Event| match e {
                        egui::Event::Key {
                            key: egui::Key::V,
                            pressed: false,
                            modifiers,
                            ..
                        } => modifiers.command,
                        _ => false,
                    };
                    i.events.iter().any(pasted)
                });
            let words = ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Paste(_))));
            // Text went into the box when the key went down.
            if words {
                app.assistant.pasted_words = true;
            }
            let picture = key && !std::mem::take(&mut app.assistant.pasted_words);
            if asked || picture {
                app.assistant_paste(asked);
            }
        }
        permission_picker(app, ui);
    });
    ui.horizontal(|ui| {
        let busy = matches!(app.assistant.phase(), Phase::Working | Phase::Waiting);
        if ui
            .add_enabled(!off, egui::Button::new(text::send()))
            .on_hover_text(if off {
                text::disabled_tip()
            } else {
                text::send_tip()
            })
            .clicked()
            || send_key
        {
            app.assistant_send();
        }
        if now_key {
            app.assistant_send_now();
        }
        if app.assistant.failed
            && ui
                .button(text::retry())
                .on_hover_text(text::retry_tip())
                .clicked()
        {
            app.assistant_retry();
        }
        if ui
            .add_enabled(busy, egui::Button::new(text::stop()))
            .on_hover_text(text::stop_tip())
            .clicked()
            || stop_key && busy
        {
            app.assistant_stop();
        }
    });
}

/// Start a new row when a drop-down showing `words` would not fit in this one: it does not wrap
/// by itself, and would make the panel wider.
fn row_for(ui: &mut egui::Ui, words: &str) {
    let text = egui::WidgetText::from(words).into_galley(
        ui,
        Some(egui::TextWrapMode::Extend),
        f32::INFINITY,
        egui::TextStyle::Button,
    );
    let space = ui.spacing();
    let around = space.icon_width + space.icon_spacing + 2.0 * space.button_padding.x;
    let width = text.size().x.max(space.combo_width) + around;
    if width > ui.available_size_before_wrap().x {
        ui.end_row();
    }
}

/// What the running agent or connection may do without asking.
fn permission_picker(app: &mut App, ui: &mut egui::Ui) {
    use pcbcraft_assistant::Mode;
    let Some(now) = app.assistant_shown_mode() else {
        return;
    };
    let mut chosen = None;
    row_for(ui, now.label());
    egui::ComboBox::from_id_salt("assistant-permission")
        .selected_text(now.label())
        .show_ui(ui, |ui| {
            for mode in Mode::ALL {
                let tip = match mode {
                    Mode::Ask => text::mode_ask_tip(),
                    Mode::Edits => text::mode_edits_tip(),
                    Mode::All => text::mode_all_tip(),
                };
                if ui
                    .selectable_label(mode == now, mode.label())
                    .on_hover_text(tip)
                    .clicked()
                {
                    chosen = Some(mode);
                }
            }
        })
        .response
        .named(&text::permission_pick())
        .on_hover_text(text::permission_pick_tip());
    if let Some(mode) = chosen {
        app.assistant_choose_mode(mode);
    }
}

/// The question before a conversation is deleted. Escape keeps it.
fn forget_bar(app: &mut App, ui: &mut egui::Ui) {
    ui.label(text::forget_question());
    ui.horizontal(|ui| {
        if ui
            .button(text::forget())
            .on_hover_text(text::forget_tip())
            .clicked()
        {
            app.assistant_forget();
            app.assistant.confirm_forget = false;
        }
        let keep = ui.button(text::keep()).on_hover_text(text::keep_tip());
        if keep.clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            app.assistant.confirm_forget = false;
        }
    });
}

/// The question before New chat clears the conversation. Escape keeps it.
fn new_chat_bar(app: &mut App, ui: &mut egui::Ui) {
    ui.label(text::new_chat_question());
    ui.horizontal(|ui| {
        if ui
            .button(text::new_chat_start())
            .on_hover_text(text::new_chat_tip())
            .clicked()
        {
            app.assistant_new_chat();
            app.assistant.confirm_new = false;
        }
        let keep = ui.button(text::keep()).on_hover_text(text::keep_tip());
        if keep.clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            app.assistant.confirm_new = false;
        }
    });
}

fn picker_switcher(app: &mut App, ui: &mut egui::Ui) {
    if app.assistant_uses_agent() {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let rows = super::agents::entries(
                app.assistant.agent_detection.as_ref(),
                &app.assistant.agent_prefs,
            );
            if rows.len() <= 1 {
                return;
            }
            let current = super::agents::current(
                app.assistant.agent_detection.as_ref(),
                &app.assistant.agent_prefs,
                app.assistant.agent_pick.as_deref(),
            )
            .map(|e| e.name)
            .unwrap_or_default();
            let mut chosen = None;
            row_for(ui, &current);
            egui::ComboBox::from_id_salt("assistant-agent")
                .selected_text(current)
                .show_ui(ui, |ui| {
                    for row in &rows {
                        let picked = app.assistant.agent_pick.as_deref() == Some(row.id.as_str());
                        if ui.selectable_label(picked, &row.name).clicked() {
                            chosen = Some(row.id.clone());
                        }
                    }
                })
                .response
                .named(&text::agent_switch())
                .on_hover_text(text::agent_switch_tip());
            if let Some(id) = chosen {
                app.assistant.agent_pick = Some(id);
                app.assistant_reconnect();
            }
        }
        return;
    }
    if app.preferences.assistant_connections.len() > 1 {
        let current = app
            .preferences
            .assistant_connections
            .iter()
            .find(|c| c.id == app.preferences.assistant_default)
            .map_or_else(String::new, |c| c.name.clone());
        let mut chosen = None;
        row_for(ui, &current);
        egui::ComboBox::from_id_salt("assistant-connection")
            .selected_text(current)
            .show_ui(ui, |ui| {
                for c in &app.preferences.assistant_connections {
                    if ui
                        .selectable_label(c.id == app.preferences.assistant_default, &c.name)
                        .clicked()
                    {
                        chosen = Some(c.id.clone());
                    }
                }
            })
            .response
            .named(&text::connection())
            .on_hover_text(text::switch_tip());
        if let Some(id) = chosen {
            app.preferences.assistant_default = id;
            app.assistant_reconnect();
        }
    }
}

/// A list longer than this gets a box to type part of the name into.
const FILTER_FROM: usize = 12;

/// Width of the model drop-down; longer names are cut.
const MODEL_WIDTH: f32 = 180.0;

/// The models the running agent offers, when it reports some.
fn model_picker(app: &mut App, ui: &mut egui::Ui) {
    if app.assistant.models.is_empty() {
        return;
    }
    let mut chosen = None;
    if ui.available_size_before_wrap().x < MODEL_WIDTH {
        ui.end_row();
    }
    let state = &mut app.assistant;
    let shown = state
        .models
        .iter()
        .find(|m| m.id == state.model)
        .map_or(state.model.as_str(), |m| m.name.as_str());
    egui::ComboBox::from_id_salt("assistant-model")
        .selected_text(egui::RichText::new(shown))
        .truncate()
        .width(MODEL_WIDTH)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show_ui(ui, |ui| {
            if state.models.len() > FILTER_FROM {
                ui.add(
                    egui::TextEdit::singleline(&mut state.model_filter)
                        .hint_text(text::model_filter()),
                )
                .named(&text::model_filter())
                .on_hover_text(text::model_filter_tip());
            }
            let wanted = state.model_filter.trim().to_lowercase();
            for model in state.models.iter().filter(|m| {
                m.name.to_lowercase().contains(&wanted) || m.id.to_lowercase().contains(&wanted)
            }) {
                let tip = if model.description.is_empty() {
                    &model.id
                } else {
                    &model.description
                };
                if ui
                    .selectable_label(model.id == state.model, &model.name)
                    .on_hover_text(tip)
                    .clicked()
                {
                    chosen = Some(model.id.clone());
                    ui.close();
                }
            }
        })
        .response
        .named(&text::model_pick())
        .on_hover_text(text::model_pick_tip());
    if let Some(model) = chosen {
        app.assistant.model_filter.clear();
        app.assistant_set_model(&model);
    }
}

/// The running agent's own modes, when it reports some.
fn mode_picker(app: &mut App, ui: &mut egui::Ui) {
    if app.assistant.modes.is_empty() {
        return;
    }
    let mut chosen = None;
    let state = &app.assistant;
    let shown = state
        .modes
        .iter()
        .find(|(id, _)| *id == state.mode)
        .map_or(state.mode.as_str(), |(_, name)| name.as_str());
    row_for(ui, shown);
    egui::ComboBox::from_id_salt("assistant-agent-mode")
        .selected_text(shown)
        .show_ui(ui, |ui| {
            for (id, name) in &state.modes {
                if ui.selectable_label(*id == state.mode, name).clicked() {
                    chosen = Some(id.clone());
                }
            }
        })
        .response
        .named(&text::mode_pick())
        .on_hover_text(text::mode_pick_tip());
    if let Some(mode) = chosen {
        app.assistant_set_agent_mode(&mode);
    }
}

/// The agent needs a sign-in: each way it offers, and Try again once that is done.
fn sign_in_box(app: &mut App, ui: &mut egui::Ui) {
    use pcbcraft_assistant::AuthKind;
    if app.assistant.phase() != Phase::SignIn {
        return;
    }
    ui.add_space(8.0);
    ui.label(crate::fonts::strong(text::sign_in_title()));
    ui.add(egui::Label::new(text::sign_in_body()).wrap());
    let mut method = None;
    for auth in &app.assistant.auth_methods {
        ui.horizontal_wrapped(|ui| {
            ui.label(auth.name.as_str());
            match &auth.kind {
                AuthKind::Agent => {
                    if ui
                        .button(text::sign_in_agent())
                        .on_hover_text(text::sign_in_agent_tip())
                        .clicked()
                    {
                        method = Some(auth.id.clone());
                    }
                }
                AuthKind::EnvVar { vars } => {
                    ui.label(crate::fonts::mono(vars.join(", ")));
                }
                AuthKind::Terminal { args, command } => {
                    let line = match command {
                        Some((program, args)) => command_line(program, args),
                        None => command_line(&app.assistant_agent_program(), args),
                    };
                    if ui
                        .button(text::copy())
                        .on_hover_text(text::sign_in_copy_tip())
                        .clicked()
                    {
                        ui.ctx().copy_text(line.clone());
                    }
                    ui.add(egui::Label::new(crate::fonts::mono(line)).wrap());
                }
            }
        });
    }
    if ui
        .button(text::sign_in_again())
        .on_hover_text(text::sign_in_again_tip())
        .clicked()
    {
        app.assistant_sign_in_again();
    }
    if let Some(id) = method {
        app.assistant_authenticate(&id);
    }
}

/// A command to paste into a terminal; words with spaces are quoted.
fn command_line(program: &str, args: &[String]) -> String {
    std::iter::once(program)
        .chain(args.iter().map(String::as_str))
        .filter(|word| !word.is_empty())
        .map(|word| {
            if word.contains(char::is_whitespace) {
                format!("\"{word}\"")
            } else {
                word.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}
