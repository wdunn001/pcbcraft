//! Shared part libraries: git repositories of finished parts that the place dialog asks before
//! it looks anywhere else, and the files for adding a part made here to one of them.
//!
//! # Rules
//! - A person's own saved part comes before a shared one.
//! - A shared part made by a tool shows that, and the person ticks the pins before placing it.
//! - A footprint found by package text is offered and never picked for the person.
//! - Nothing is sent to a repository. The person adds the files with a pull request.
//!
//! # Dependencies
//! - crates/library/src/shared_parts.rs
//! - crates/ui-egui/src/distributor_place.rs
//! - crates/ui-egui/src/sources.rs (transport and file store)
//! - crates/ui-egui/src/path_chooser.rs
use crate::a11y::Named;
use crate::circuit_offer::Offer;
use crate::library_dock::{Reply, spawn_read};
use crate::path_chooser::Purpose;
use crate::ui_kit::dialog::{self, Dialog, Outcome};
use crate::{App, t};
use eframe::egui;
use pcbcraft_library::open_library::FetchError;
use pcbcraft_library::shared_parts::{
    Repository, ReviewState, SharedFiles, SharedLibrary, SharedPart, share,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::mpsc::TryRecvError;
use std::time::Duration;

/// The library a new installation asks. A person can remove it or add others.
const FIRST_LIBRARY: &str = "https://github.com/wdunn001/pcbcraft-parts";
/// Most libraries asked for one part.
const MAX_LIBRARIES: usize = 8;
const WIDTH: f32 = 560.0;

/// The libraries of a new installation, for the preferences.
pub(crate) fn first_libraries() -> Vec<String> {
    vec![FIRST_LIBRARY.to_owned()]
}

/// What the shared libraries hold for one distributor part.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Answer {
    /// The browser is still fetching; ask again.
    pending: bool,
    /// Library that answered, as `owner/name`.
    pub(crate) library: String,
    /// The part itself.
    pub(crate) part: Option<SharedPart>,
    /// Another part in the same package, for its footprint.
    pub(crate) same_package: Option<SharedPart>,
    /// Why a library could not answer.
    trouble: String,
}

/// The question to the shared libraries and its answer, kept by the place dialog.
#[derive(Default)]
pub(crate) struct Lookup {
    package: String,
    running: Option<Reply>,
    pub(crate) answer: Option<Answer>,
}

#[derive(Default)]
pub(crate) struct State {
    pub(crate) window: bool,
    pub(crate) typed: String,
    pub(crate) error: String,
    /// Files waiting for the folder the person is choosing.
    files: SharedFiles,
}

impl App {
    /// Ask the shared libraries for a part. The answer arrives through [`App::shared_poll`].
    pub(crate) fn shared_ask(
        &self,
        ctx: &egui::Context,
        manufacturer: &str,
        mpn: &str,
        package: String,
    ) -> Lookup {
        Lookup {
            running: self.shared_start(ctx, manufacturer, mpn, &package),
            package,
            answer: None,
        }
    }

    fn shared_start(
        &self,
        ctx: &egui::Context,
        manufacturer: &str,
        mpn: &str,
        package: &str,
    ) -> Option<Reply> {
        let source = self.part_sources.open()?;
        let libraries: Vec<Repository> = self
            .preferences
            .shared_libraries
            .iter()
            .filter_map(|address| Repository::parse(address))
            .take(MAX_LIBRARIES)
            .collect();
        if libraries.is_empty() {
            return None;
        }
        let (manufacturer, mpn, package) =
            (manufacturer.to_owned(), mpn.to_owned(), package.to_owned());
        Some(spawn_read(ctx, move || {
            let mut answer = Answer::default();
            for repository in &libraries {
                let library = SharedLibrary {
                    repository,
                    fetcher: source.fetcher(),
                    cache: source.cache(),
                    now: pcbcraft_clock::unix_secs(),
                };
                let name = repository.name();
                let found = library.find(&manufacturer, &mpn).unwrap_or_else(|why| {
                    note_shared_fetch_trouble(&mut answer, name, why);
                    None
                });
                let same_package = match &found {
                    Some(_) => None,
                    None => library.find_package(&package).unwrap_or_else(|why| {
                        note_shared_fetch_trouble(&mut answer, name, why);
                        None
                    }),
                };
                if found.is_some() {
                    answer.library = repository.name().to_owned();
                    answer.part = found;
                    answer.same_package = None;
                    break;
                }
                if answer.same_package.is_none() && same_package.is_some() {
                    answer.library = repository.name().to_owned();
                    answer.same_package = same_package;
                }
            }
            serde_json::to_value(answer).map_err(|e| e.to_string())
        }))
    }

    fn shared_lookup_label(&self) -> String {
        match self.preferences.shared_libraries.first() {
            Some(address) => Repository::parse(address)
                .map(|repository| repository.name().to_owned())
                .unwrap_or_else(|| t!("library.shared.menu")),
            None => t!("library.shared.menu"),
        }
    }

    /// Take the answer when it is there. True on the frame it arrives.
    pub(crate) fn shared_poll(
        &self,
        ctx: &egui::Context,
        lookup: &mut Lookup,
        manufacturer: &str,
        mpn: &str,
    ) -> bool {
        const AGAIN: Duration = Duration::from_millis(100);
        let Some(running) = &lookup.running else {
            return false;
        };
        let label = self.shared_lookup_label();
        let answer = match running.try_recv() {
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(AGAIN);
                return false;
            }
            Ok(Ok(value)) => decode_shared_answer(&label, value),
            Ok(Err(why)) => lookup_poll_trouble(&label, why),
            Err(TryRecvError::Disconnected) => {
                lookup_poll_trouble(&label, t!("library.shared.lookup_stopped"))
            }
        };
        if answer.pending {
            lookup.running = self.shared_start(ctx, manufacturer, mpn, &lookup.package);
            ctx.request_repaint_after(AGAIN);
            return false;
        }
        lookup.running = None;
        lookup.answer = Some(answer);
        true
    }

    /// Hand the person the files that add a part they made to a shared library.
    ///
    /// # Rules
    /// - The browser downloads one archive; the desktop writes below a folder the person picks.
    pub(crate) fn shared_export(&mut self, saved: &crate::part_draft::Saved, package: &str) {
        let made = &saved.made;
        let files = pcbcraft_io::symbol_library_text(&made.symbol)
            .and_then(|symbol| {
                Ok((
                    symbol,
                    pcbcraft_io::footprint_library_text(&made.footprint)?,
                ))
            })
            .and_then(|(symbol, footprint)| {
                let packages: Vec<String> = Some(package.to_owned())
                    .filter(|p| !p.is_empty())
                    .into_iter()
                    .collect();
                share(made, &saved.draft, symbol, footprint, &packages)
            });
        let files = match files {
            Ok(files) => files,
            Err(why) => {
                self.message = t!("library.shared.not_written", why = why);
                return;
            }
        };
        if !self.host.takes_bytes() {
            self.shared_library.files = files;
            self.open_chooser(Purpose::SharedPart);
            return;
        }
        let entries: Vec<(String, Vec<u8>)> = files
            .into_iter()
            .map(|(path, text)| (path, text.into_bytes()))
            .collect();
        let name = format!("{}.zip", made.part.mpn.to_lowercase().replace('/', "-"));
        self.message = match self.host.save_zip(&name, &entries) {
            Ok(()) => t!("library.shared.written", place = name),
            Err(why) => t!("library.shared.not_written", why = why),
        };
    }

    /// Write the waiting files below the folder the person picked.
    ///
    /// # Rules
    /// - A part that is already in that folder is left alone.
    pub(crate) fn shared_write(&mut self, folder: &str) {
        let files = std::mem::take(&mut self.shared_library.files);
        let write = || -> Result<(), String> {
            for (path, text) in &files {
                let to = std::path::Path::new(folder).join(path);
                if let Some(parent) = to.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&to)
                    .and_then(|mut file| std::io::Write::write_all(&mut file, text.as_bytes()))
                    .map_err(|e| format!("{}: {e}", to.display()))?;
            }
            Ok(())
        };
        let place = files
            .first()
            .and_then(|(path, _)| path.rsplit_once('/'))
            .map(|(parent, _)| std::path::Path::new(folder).join(parent))
            .unwrap_or_default();
        self.message = match write() {
            Ok(()) => t!("library.shared.written", place = place.display()),
            Err(why) => t!("library.shared.not_written", why = why),
        };
    }

    /// The menu entry that opens the list of shared libraries.
    pub(crate) fn shared_menu(&mut self, ui: &mut egui::Ui) {
        if ui
            .button(t!("library.shared.menu"))
            .on_hover_text(t!("library.shared.menu.tip"))
            .clicked()
        {
            self.shared_library.window = true;
            self.shared_library.error.clear();
            ui.close();
        }
    }

    /// The window that lists, adds and removes shared libraries.
    pub(crate) fn shared_window(&mut self, ctx: &egui::Context) {
        if !self.shared_library.window {
            return;
        }
        let title = t!("library.shared.title");
        let (done, done_tip) = (t!("library.shared.done"), t!("library.shared.done.tip"));
        let spec = Dialog {
            id: "shared-libraries",
            title: &title,
            width: WIDTH.min(ctx.content_rect().width() - 24.0),
            tabs: &[],
            note: None,
            cancel: None,
            primary: (&done, &done_tip),
        };
        let muted = self.muted();
        let mut tab = 0;
        let mut remove = None;
        let mut add = false;
        let state = &mut self.shared_library;
        let libraries = &self.preferences.shared_libraries;
        let outcome = dialog::show(ctx, &spec, &mut tab, |ui, _| {
            ui.add(
                egui::Label::new(crate::fonts::caption(t!("library.shared.about")).color(muted))
                    .wrap(),
            );
            ui.add_space(8.0);
            for (at, address) in libraries.iter().enumerate() {
                ui.horizontal(|ui| {
                    let name = address.trim_start_matches("https://");
                    if ui
                        .button(t!("library.shared.remove"))
                        .named(&t!("library.shared.remove.name", name = name))
                        .on_hover_text(t!("library.shared.remove.tip"))
                        .clicked()
                    {
                        remove = Some(at);
                    }
                    ui.hyperlink_to(name, address)
                        .on_hover_text(t!("library.shared.open.tip"));
                });
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let field = ui
                    .add(
                        crate::targets::text_field(&mut state.typed)
                            .hint_text(t!("library.shared.address.hint"))
                            .desired_width(360.0),
                    )
                    .named(&t!("library.shared.address"))
                    .on_hover_text(t!("library.shared.address.tip"));
                let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                add = ui
                    .button(t!("library.shared.add"))
                    .on_hover_text(t!("library.shared.add.tip"))
                    .clicked()
                    || enter;
            });
            if !state.error.is_empty() {
                let red = crate::theme::tokens(ui.ctx()).red;
                ui.add(
                    egui::Label::new(
                        crate::fonts::text(crate::fonts::Role::Body, &state.error).color(red),
                    )
                    .wrap(),
                );
            }
        });
        if let Some(at) = remove {
            self.preferences.shared_libraries.remove(at);
        }
        if add {
            self.shared_add();
        }
        if !matches!(outcome, Outcome::Open) {
            self.shared_library.window = false;
        }
    }

    fn shared_add(&mut self) {
        let state = &mut self.shared_library;
        let kept = &mut self.preferences.shared_libraries;
        let Some(repository) = Repository::parse(&state.typed) else {
            state.error = t!("library.shared.bad_address");
            return;
        };
        let address = repository.address();
        if kept.contains(&address) {
            state.error = t!("library.shared.twice");
        } else if kept.len() >= MAX_LIBRARIES {
            state.error = t!("library.shared.too_many", count = MAX_LIBRARIES);
        } else {
            kept.push(address);
            state.typed.clear();
            state.error.clear();
        }
    }
}

/// What the place dialog says about the shared libraries' answer.
pub(crate) fn answer_ui(
    ui: &mut egui::Ui,
    lookup: &Lookup,
    offer: Option<&Offer>,
    muted: egui::Color32,
) {
    let line = |ui: &mut egui::Ui, text: String| {
        ui.add(egui::Label::new(crate::fonts::caption(text).color(muted)).wrap());
    };
    if lookup.running.is_some() {
        line(ui, t!("library.shared.asking"));
        return;
    }
    let Some(answer) = &lookup.answer else {
        return;
    };
    if !answer.trouble.is_empty() {
        line(ui, answer.trouble.clone());
    }
    let Some(part) = &answer.part else {
        if let Some(other) = &answer.same_package {
            line(
                ui,
                t!(
                    "library.shared.no_exact_part",
                    name = answer.library,
                    other = other.made.part.mpn
                ),
            );
            ui.add(
                egui::Label::new(match other.state {
                    ReviewState::Generated => t!("library.shared.same_package.generated"),
                    ReviewState::Checked => t!("library.shared.same_package.checked"),
                })
                .wrap(),
            );
        }
        return;
    };
    ui.add(
        egui::Label::new(match part.state {
            ReviewState::Generated => t!("library.shared.generated", name = answer.library),
            ReviewState::Checked => t!("library.shared.checked", name = answer.library),
        })
        .wrap(),
    );
    if !part.datasheet_url.is_empty() {
        ui.hyperlink_to(t!("library.shared.datasheet"), &part.datasheet_url)
            .on_hover_text(t!("library.shared.datasheet.tip"));
    }
    for (required, heading) in [
        (true, t!("library.shared.needs")),
        (false, t!("library.shared.better_with")),
    ] {
        let mut rows = part
            .positions
            .iter()
            // The offer has its own row for a part that can be placed.
            .filter(|p| p.required == required && !offer.is_some_and(|o| o.covers(&p.role)))
            .peekable();
        if rows.peek().is_some() {
            line(ui, heading);
        }
        for row in rows {
            line(ui, format!("\u{2022} {}: {}", row.role, row.line()));
        }
    }
    if !part.inside.is_empty() {
        line(
            ui,
            t!("library.shared.inside", what = part.inside.join(", ")),
        );
    }
    for note in &part.notes {
        line(ui, note.clone());
    }
}

/// The label of a pick that came from a shared library.
pub(crate) fn pick_label(answer: &Answer) -> String {
    t!("library.place.from_shared", name = answer.library)
}

/// Remember why one library could not answer. Offline is left quiet on purpose.
fn note_shared_fetch_trouble(answer: &mut Answer, name: &str, why: FetchError) {
    match why {
        FetchError::Pending => answer.pending = true,
        FetchError::Offline(_) => {}
        FetchError::NotFound => {
            answer.trouble = t!("library.shared.no_index", name = name);
        }
        FetchError::RateLimited { .. } => {
            answer.trouble = t!("library.shared.busy", name = name);
        }
        FetchError::Failed(why) => {
            answer.trouble = t!("library.shared.trouble", name = name, why = why);
        }
    }
}

fn lookup_poll_trouble(label: &str, why: String) -> Answer {
    Answer {
        trouble: t!("library.shared.trouble", name = label, why = why),
        ..Default::default()
    }
}

fn decode_shared_answer(label: &str, value: Value) -> Answer {
    match serde_json::from_value::<Answer>(value) {
        Ok(answer) => answer,
        Err(_) => lookup_poll_trouble(label, t!("library.shared.bad_reply")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Preferences;
    use egui::Color32;
    use std::sync::mpsc::channel;

    fn app() -> App {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        App::create(shared, Preferences::default(), None, None)
    }

    fn lookup_with_reply(value: Result<Value, String>) -> Lookup {
        let (sender, receiver) = channel();
        let _ = sender.send(value);
        Lookup {
            running: Some(receiver),
            package: String::new(),
            answer: None,
        }
    }

    fn trouble_in_place_dialog(lookup: &Lookup) -> bool {
        let ctx = crate::ui_kit::testing::context(false);
        let muted = Color32::from_gray(128);
        crate::ui_kit::testing::frame(&ctx, vec![], |ui| {
            answer_ui(ui, lookup, None, muted);
        });
        lookup
            .answer
            .as_ref()
            .is_some_and(|answer| !answer.trouble.is_empty())
    }

    #[test]
    fn error_reply_sets_trouble_the_place_dialog_can_show() -> Result<(), String> {
        let mut lookup = lookup_with_reply(Err("the reader could not start".into()));
        let ctx = egui::Context::default();
        let app = app();
        assert!(app.shared_poll(&ctx, &mut lookup, "", ""));
        assert!(trouble_in_place_dialog(&lookup));
        Ok(())
    }

    #[test]
    fn undecodable_reply_sets_trouble_the_place_dialog_can_show() -> Result<(), String> {
        let mut lookup = lookup_with_reply(Ok(Value::String("not an answer".into())));
        let ctx = egui::Context::default();
        let app = app();
        assert!(app.shared_poll(&ctx, &mut lookup, "", ""));
        assert!(trouble_in_place_dialog(&lookup));
        Ok(())
    }

    #[test]
    fn real_library_miss_still_shows_no_error() -> Result<(), String> {
        let body = serde_json::to_value(Answer::default()).map_err(|e| e.to_string())?;
        let mut lookup = lookup_with_reply(Ok(body));
        let ctx = egui::Context::default();
        let app = app();
        assert!(app.shared_poll(&ctx, &mut lookup, "", ""));
        assert!(!trouble_in_place_dialog(&lookup));
        Ok(())
    }

    #[test]
    fn offline_switch_still_shows_no_error() -> Result<(), String> {
        let mut answer = Answer::default();
        note_shared_fetch_trouble(
            &mut answer,
            "owner/repo",
            FetchError::Offline("offline".into()),
        );
        assert!(answer.trouble.is_empty());
        Ok(())
    }
}
