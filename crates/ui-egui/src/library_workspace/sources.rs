//! The Sources page of the Library tab and the Libraries tab of Preferences: where parts,
//! symbols and footprints come from. On the Library page, choosing a source in the table shows
//! its symbols and footprints under it: the project's definitions, the built in starter symbols,
//! or the search and preview of the installed libraries or one linked folder.
//!
//! Context: issue #1799 and the approved mockup `library-sources`. The same table and add
//! folder card are drawn by `library_sources_ui` on Library > Sources and in Edit >
//! Preferences > Libraries. The table lists This project, the built in parts, the installed libraries, every
//! folder the person linked, the online library and each distributor with a stored key. Each
//! row has an On switch, a kind, its contents and its state. A linked folder also has Update
//! and Remove. The Sources page alone also holds the distributor key cards.
//!
//! Local rules: a switch writes the same names the library list already reads
//! (`Preferences::library_sources_off`): `built_in`, `project`, `installed`, `online`,
//! `folder:<path>` for one linked folder and `distributor:<name>` for one distributor. A name in that list is off.
//! The Celestial library starts off, so the list holds `on:celestial` once it is on. The list is saved with the
//! other preferences. Adding and removing a folder go through the existing `library.add_folder`
//! and `library.remove_folder` reads, run on a worker, exactly as the Vendors page does.
//!
//! Not built, because no code supports it yet: git repositories, single files and a per source
//! read time. The browser build has no folder paths; there the Add folder button
//! is off and says so.
//!
//! # Dependencies
//! - crates/ui-egui/src/library.rs (`Browser::request`, `Browser::poll`)
//! - crates/ui-egui/src/distributors.rs (`distributor_setup_cards`)
//! - crates/ui-egui/src/preferences/libraries.rs (`store_library_source_prefs`)
//! - crates/ui-egui/src/library_dock.rs (`Dock::hide_*`)
//! - crates/ui-egui/src/ui_kit/table.rs
//! - crates/ui-egui/src/ui_kit/checkbox.rs
//! - crates/ui-egui/src/ui_kit/card.rs
//! - crates/ui-egui/src/ui_kit/button.rs
//!
//! # Do not
//! - Add a row that no part list reads; a switch must change what the list shows.
//! - Offer Remove for a source the app ships.
//! - Call a browser API; the browser provider is separate work.
use super::*;
use crate::ui_kit::button::ghost_button;
use crate::ui_kit::card::{card, card_flush};
use crate::ui_kit::checkbox::checkbox;
use crate::ui_kit::table::{self, Column};
use pcbcraft_doc::TEMPLATES;

/// One-line note on Library > Sources in the browser build; empty on desktop.
pub(crate) fn sources_section_text(browser: bool) -> String {
    if browser {
        t!("libws.sources.browser_note")
    } else {
        String::new()
    }
}

/// The prefix of the name a switched off linked folder keeps in `library_sources_off`.
pub(crate) const FOLDER_PREFIX: &str = "folder:";
/// The prefix of the name a switched off distributor keeps in `library_sources_off`.
pub(crate) const DISTRIBUTOR_PREFIX: &str = "distributor:";

/// Row key of the Celestial library.
pub(crate) const CELESTIAL_KEY: &str = "celestial";
/// The prefix a source that starts off keeps in `library_sources_off` once it is switched on.
/// The app ships with it off, so what has to be remembered is that the person wants it.
pub(crate) const OPTED_IN_PREFIX: &str = "on:";

/// Where the shared sources table is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LibrarySourcesSurface {
    /// Library > Sources, with Properties on the right.
    Page,
    /// Edit > Preferences > Libraries, with no aside.
    Preferences,
}

/// Console id that opens the parts page; handled by `App::run`, never sent to the engine.
pub(crate) const VIEW_LIBRARY_PARTS: &str = "view.library_parts";
/// Console id that opens the Sources page; handled by `App::run`, never sent to the engine.
pub(crate) const VIEW_LIBRARY_SOURCES: &str = "view.library_sources";

/// The two Library pages as console entries, so Ctrl+K reaches them like any command.
///
/// # Rules
/// - Each takes an empty object; `App::run` opens the page.
///
/// # Do not
/// - Send these ids to `Session::execute`; the engine does not know them.
pub(crate) fn view_commands() -> [pcbcraft_engine::CommandSpec; 2] {
    let spec = |id, description| pcbcraft_engine::CommandSpec {
        id,
        description,
        input_schema: json!({"type":"object","properties":{},"required":[],"additionalProperties":false}),
    };
    [
        spec(VIEW_LIBRARY_PARTS, "Open the parts page of the Library tab"),
        spec(
            VIEW_LIBRARY_SOURCES,
            "See where parts come from, browse their symbols and footprints, and add folders.",
        ),
    ]
}

/// A part of the Sources page another screen can send the person to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Section {
    /// The symbols and footprints of the chosen source.
    Parts,
    /// The distributor key cards.
    Keys,
}

/// One row of the sources table.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SourceRow {
    /// Stable key: `project`, `built_in`, `installed`, `online`, `celestial`, `folder:<path>` or
    /// `distributor:<name>`.
    pub(crate) key: String,
    /// What the person calls it.
    pub(crate) name: String,
    /// Plain kind, such as Folder.
    pub(crate) kind: String,
    /// Where it lives, in words or as a path.
    pub(crate) location: String,
    /// What it holds, in words.
    pub(crate) contents: String,
    /// On, Off, Ready or No libraries found.
    pub(crate) state: String,
    /// True when the source feeds the part list.
    pub(crate) on: bool,
    /// The folder path of a linked folder; only such a row can be removed.
    pub(crate) folder: Option<String>,
    /// Symbols (project) or symbol libraries (folders and installed).
    pub(crate) symbols: usize,
    /// Footprints (project) or footprint libraries (folders and installed).
    pub(crate) footprints: usize,
    /// Tooltip of the On switch.
    pub(crate) tip: String,
}

impl App {
    /// Whether a name is in the saved list of switched off sources.
    pub(crate) fn library_source_is_off(&self, name: &str) -> bool {
        self.preferences
            .library_sources_off
            .iter()
            .any(|n| n == name)
    }

    /// Whether a part at `path` sits inside a linked folder that is switched off.
    ///
    /// # Rules
    /// - Compares whole path parts, so `/a/b` does not hide `/a/bc`.
    ///
    /// # Dependencies
    /// - crates/ui-egui/src/library_dock.rs (`dock_gather_cards`)
    pub(crate) fn library_folder_off(&self, path: &str) -> bool {
        self.preferences
            .library_sources_off
            .iter()
            .filter_map(|n| n.strip_prefix(FOLDER_PREFIX))
            .any(|folder| std::path::Path::new(path).starts_with(folder))
    }

    /// Whether the person has switched the Celestial library on.
    pub(crate) fn celestial_on(&self) -> bool {
        self.library_source_is_off(&format!("{OPTED_IN_PREFIX}{CELESTIAL_KEY}"))
    }

    /// Switch a source on or off and save the choice with the other preferences.
    ///
    /// # Rules
    /// - The four app wide sources move the library list's own chips; a folder or distributor
    ///   adds or drops its own name.
    pub(crate) fn library_source_set(&mut self, key: &str, on: bool) {
        match key {
            "built_in" => self.dock.hide_built_in = !on,
            "project" => self.dock.hide_project = !on,
            "installed" => self.dock.hide_installed = !on,
            "online" => self.dock.hide_online = !on,
            CELESTIAL_KEY => {
                let name = format!("{OPTED_IN_PREFIX}{CELESTIAL_KEY}");
                let list = &mut self.preferences.library_sources_off;
                list.retain(|n| *n != name);
                if on {
                    list.push(name);
                }
            }
            name => {
                let list = &mut self.preferences.library_sources_off;
                list.retain(|n| n != name);
                if !on {
                    list.push(name.to_owned());
                }
            }
        }
        self.store_library_source_prefs();
    }

    /// Read every library folder again, so new files show up in the list.
    ///
    /// # Rules
    /// - Drops the chosen library too, so the browser picks one and lists it after the read.
    pub(crate) fn library_sources_update(&mut self) {
        self.library.catalog = None;
        self.library.sources = None;
        self.library.path.clear();
        self.library.results = None;
        self.library.preview = None;
    }

    /// Open the Library tab on its parts page.
    ///
    /// # Rules
    /// - Leaves the start screen, which has the menu bar too.
    pub(crate) fn open_library_parts(&mut self) {
        self.home_open = false;
        self.set_library_left_tab("library");
        self.libws.page = Page::Overview;
        if self.tab != Tab::Library {
            self.change_tab(Tab::Library);
        }
    }

    /// Open the Library tab on its Sources page.
    ///
    /// # Rules
    /// - Leaves the start screen, the Machines view and the datasheet reader, so the page is the
    ///   one showing. A caller that wants the reader sets `library.editor.mode` afterwards.
    /// - The menu bar item Library > Library sources opens it too.
    pub(crate) fn open_library_sources(&mut self) {
        self.home_open = false;
        self.library.editor.mode = 0;
        self.set_library_left_tab("library");
        self.libws.page = Page::Sources;
        if self.tab != Tab::Library {
            self.change_tab(Tab::Library);
        }
    }

    /// Open the Library tab on its Sources page, showing the parts of a source that holds
    /// library files, for example to choose a footprint for a part.
    ///
    /// # Rules
    /// - The source is chosen once the folder listing has arrived.
    pub(crate) fn open_library_browse(&mut self) {
        self.open_library_sources();
        self.libws.sources_want_libraries = true;
    }

    /// The rows of the sources table, read from what the app holds now.
    ///
    /// # Rules
    /// - The row order is This project, Built in parts, Installed libraries, linked folders,
    ///   Open library, Celestial library, distributors.
    /// - A distributor row exists only while its key is stored.
    /// - A folder row exists only when the folder listing names it; the browser build lists none.
    pub(crate) fn library_source_rows(&self) -> Vec<SourceRow> {
        let state_for = |on: bool, ready: String| {
            if on {
                ready
            } else {
                t!("libws.sources.state.off")
            }
        };
        let listing: Vec<(String, String, String, usize, usize)> = self
            .library
            .sources
            .as_ref()
            .and_then(|v| v.get("sources"))
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .map(|s| {
                        let text = |k: &str| {
                            s.get(k)
                                .and_then(Value::as_str)
                                .unwrap_or_default()
                                .to_owned()
                        };
                        let count = |k: &str| {
                            s.get(k)
                                .and_then(Value::as_u64)
                                .and_then(|n| usize::try_from(n).ok())
                                .unwrap_or(0)
                        };
                        (
                            text("name"),
                            text("kind"),
                            text("path"),
                            count("symbol_libraries"),
                            count("footprint_libraries"),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        let mut rows = Vec::new();
        let project_on = !self.dock.hide_project;
        rows.push(SourceRow {
            key: "project".into(),
            name: t!("libws.sources.row.project"),
            kind: t!("libws.sources.row.project.kind"),
            location: t!("libws.sources.row.project.location"),
            contents: t!(
                "libws.sources.row.project.contents",
                n = self.project.library.symbols.len()
            ),
            state: state_for(project_on, t!("libws.sources.state.on")),
            on: project_on,
            folder: None,
            symbols: self.project.library.symbols.len(),
            footprints: self.project.library.footprints.len(),
            tip: t!("libws.sources.row.project.tip"),
        });
        let built_in_on = !self.dock.hide_built_in;
        rows.push(SourceRow {
            key: "built_in".into(),
            name: t!("libws.sources.row.built_in"),
            kind: t!("libws.sources.row.built_in.kind"),
            location: t!("libws.sources.row.built_in.location"),
            contents: t!("libws.sources.row.built_in.contents", n = TEMPLATES.len()),
            state: state_for(built_in_on, t!("libws.sources.state.on")),
            on: built_in_on,
            folder: None,
            symbols: TEMPLATES.len(),
            footprints: 0,
            tip: t!("libws.sources.row.built_in.tip"),
        });
        let installed: Vec<&(String, String, String, usize, usize)> =
            listing.iter().filter(|s| s.1 != "added").collect();
        let installed_on = !self.dock.hide_installed;
        let installed_libraries: usize = installed.iter().map(|s| s.3 + s.4).sum();
        rows.push(SourceRow {
            key: "installed".into(),
            name: t!("libws.sources.row.installed"),
            kind: t!("libws.sources.row.installed.kind"),
            location: installed
                .first()
                .map_or_else(|| t!("libws.sources.row.installed.none"), |s| s.2.clone()),
            contents: t!(
                "libws.sources.row.installed.contents",
                n = installed_libraries
            ),
            state: state_for(installed_on, t!("libws.sources.state.ready")),
            on: installed_on,
            folder: None,
            symbols: installed.iter().map(|s| s.3).sum(),
            footprints: installed.iter().map(|s| s.4).sum(),
            tip: t!("libws.sources.row.installed.tip"),
        });
        for (name, _, path, symbols, footprints) in listing.iter().filter(|s| s.1 == "added") {
            let key = format!("{FOLDER_PREFIX}{path}");
            let on = !self.library_source_is_off(&key);
            let ready = if symbols + footprints > 0 {
                t!("libws.sources.state.ready")
            } else {
                t!("libws.sources.state.empty")
            };
            rows.push(SourceRow {
                key,
                name: name.clone(),
                kind: t!("libws.sources.row.folder.kind"),
                location: path.clone(),
                contents: t!(
                    "libws.sources.row.folder.contents",
                    symbols = symbols,
                    footprints = footprints
                ),
                state: state_for(on, ready),
                on,
                folder: Some(path.clone()),
                symbols: *symbols,
                footprints: *footprints,
                tip: t!("libws.sources.row.folder.tip", name = name),
            });
        }
        let online_on = !self.dock.hide_online;
        rows.push(SourceRow {
            key: "online".into(),
            name: t!("libws.sources.row.online"),
            kind: t!("libws.sources.row.online.kind"),
            location: t!("libws.sources.row.online.location"),
            contents: t!("libws.sources.row.online.contents"),
            state: state_for(online_on, t!("libws.sources.state.ready")),
            on: online_on,
            folder: None,
            symbols: 0,
            footprints: 0,
            tip: t!("libws.sources.row.online.tip"),
        });
        let celestial_on = self.celestial_on();
        rows.push(SourceRow {
            key: CELESTIAL_KEY.into(),
            name: pcbcraft_library::celestial::SOURCE_NAME.into(),
            kind: t!("libws.sources.row.online.kind"),
            location: t!("libws.sources.row.online.location"),
            contents: t!("libws.sources.row.celestial.contents"),
            state: state_for(celestial_on, t!("libws.sources.state.ready")),
            on: celestial_on,
            folder: None,
            symbols: 0,
            footprints: 0,
            tip: t!("libws.sources.row.celestial.tip"),
        });
        for (name, host) in self.configured_distributors() {
            let key = format!("{DISTRIBUTOR_PREFIX}{name}");
            let on = !self.library_source_is_off(&key);
            rows.push(SourceRow {
                key,
                name: name.to_owned(),
                kind: t!("libws.sources.row.distributor.kind"),
                location: host.to_owned(),
                contents: t!("libws.sources.row.distributor.contents"),
                state: state_for(on, t!("libws.sources.state.ready")),
                on,
                folder: None,
                symbols: 0,
                footprints: 0,
                tip: t!("libws.sources.row.distributor.tip", name = name),
            });
        }
        rows
    }

    /// The row the Properties aside shows: the picked one, else the first.
    fn library_source_selected(&self, rows: &[SourceRow]) -> Option<SourceRow> {
        self.libws
            .sources_selected
            .as_ref()
            .and_then(|key| rows.iter().find(|r| &r.key == key))
            .or_else(|| rows.first())
            .cloned()
    }

    /// Choose a source with library files when another screen asked to browse them.
    fn library_source_choose_libraries(&mut self, rows: &[SourceRow]) {
        if !self.libws.sources_want_libraries || self.library.sources.is_none() {
            return;
        }
        self.libws.sources_want_libraries = false;
        let footprints = self.library.kind;
        let holds = |r: &&SourceRow| {
            (r.key == "installed" || r.folder.is_some())
                && if footprints {
                    r.footprints > 0
                } else {
                    r.symbols > 0
                }
        };
        let own = footprints && !self.project.library.footprints.is_empty();
        let key = if own {
            "project".to_owned()
        } else {
            rows.iter()
                .find(holds)
                .map_or_else(|| "installed".to_owned(), |r| r.key.clone())
        };
        self.libws.sources_selected = Some(key);
        self.libws.sources_scroll = Some(Section::Parts);
    }

    /// The symbols and footprints of the chosen source, under the table.
    ///
    /// # Rules
    /// - This project lists its own definitions, with New symbol, New footprint and Generate
    ///   footprint, load and save, edit, place, export and remove.
    /// - The installed libraries and a linked folder use one browser, limited to that source.
    /// - The open library and the distributors are searched from the Parts list.
    ///
    /// # Dependencies
    /// - crates/ui-egui/src/authoring.rs (`project_library`)
    /// - crates/ui-egui/src/library.rs (`collection_browser`)
    fn library_source_parts(&mut self, ui: &mut egui::Ui, row: &SourceRow) {
        let t = theme::tokens(ui.ctx());
        let browses = row.key == "installed" || row.folder.is_some();
        if self.libws.sources_scroll == Some(Section::Parts) {
            ui.scroll_to_cursor(Some(egui::Align::TOP));
            // Only the browser reads the catalog; the other sources are complete at once.
            if self.library.pending.is_none() && (!browses || self.library.catalog.is_some()) {
                self.libws.sources_scroll = None;
            }
        }
        ui.separator();
        ui.label(fonts::title(t!(
            "libws.sources.parts_of",
            source = row.name
        )));
        match row.key.as_str() {
            "project" => {
                self.library_new_item_buttons(ui);
                self.project_library(ui);
            }
            "built_in" => self.library_starter_symbols(ui),
            _ if browses => self.collection_browser(ui, &row.key, row.folder.as_deref()),
            _ => {
                ui.label(fonts::caption(t!("libws.sources.parts_search_only")).color(t.muted));
            }
        }
    }

    /// Ask for the folder listing once and take in a finished read.
    pub(crate) fn library_sources_poll(&mut self, ctx: &egui::Context) {
        self.library.poll();
        if self.library.sources.is_none() && self.library.pending.is_none() {
            self.library.request(ctx, "library.sources", json!({}));
        }
    }

    /// Take a folder away from the list: Remove on a row or in Properties.
    fn library_source_remove(&mut self, ctx: &egui::Context, row: &SourceRow) {
        let Some(path) = row.folder.clone() else {
            return;
        };
        self.preferences
            .library_sources_off
            .retain(|n| n != &row.key);
        if self.libws.sources_selected.as_deref() == Some(row.key.as_str()) {
            self.libws.sources_selected = None;
        }
        self.library
            .request(ctx, "library.remove_folder", json!({"path": path}));
    }

    /// The tool bar of the Sources page: Add source and Update all.
    ///
    /// # Rules
    /// - On Edit > Preferences in the browser build and when the host loads bytes, Add source is hidden; that dialog does not write the project.
    pub(crate) fn library_sources_toolbar(
        &mut self,
        ui: &mut egui::Ui,
        surface: LibrarySourcesSurface,
    ) {
        let hide_add = (surface == LibrarySourcesSurface::Page && self.browser)
            || (surface == LibrarySourcesSurface::Preferences
                && (self.browser || self.host.takes_bytes()));
        if !hide_add
            && primary_button(
                ui,
                Some(crate::ui_kit::icons::PLUS),
                &t!("libws.sources.add_source"),
                &t!("libws.sources.add_source.tip"),
                Size::Normal,
                self.library.pending.is_none(),
            )
            .clicked()
        {
            self.open_chooser(crate::path_chooser::Purpose::AddSource);
        }
        if secondary_button(
            ui,
            None,
            &t!("libws.sources.update_all"),
            &t!("libws.sources.update_all.tip"),
            Size::Normal,
            self.library.pending.is_none(),
        )
        .clicked()
        {
            self.library_sources_update();
        }
    }

    /// The Sources page.
    ///
    /// # Rules
    /// - A switch, Update and Remove act at once; nothing waits for a Done.
    /// - Adding a folder goes only through the chooser on desktop.
    pub(crate) fn library_sources_page(&mut self, ui: &mut egui::Ui) {
        let t = theme::tokens(ui.ctx());
        self.library_sources_poll(ui.ctx());
        ui.label(fonts::display(t!("libws.sources.page_title")).color(t.text));
        ui.label(fonts::text(fonts::Role::Body, t!("libws.sources.page_caption")).color(t.muted));
        let browser_note = sources_section_text(self.browser);
        if !browser_note.is_empty() {
            ui.add_space(theme::SPACE[1]);
            ui.label(fonts::caption(&browser_note).color(t.muted));
        }
        ui.add_space(theme::SPACE[2]);
        self.library_sources_ui(ui, LibrarySourcesSurface::Page);
    }

    /// The library sources table, add folder card and fetch option.
    ///
    /// # Rules
    /// - A switch, Update and Remove act at once; nothing waits for a Done.
    /// - Call `library_sources_poll` before this when the folder list may have changed.
    ///
    /// # Dependencies
    /// - crates/ui-egui/src/preferences/libraries_tab.rs (`prefs_libraries`)
    pub(crate) fn library_sources_ui(&mut self, ui: &mut egui::Ui, surface: LibrarySourcesSurface) {
        let t = theme::tokens(ui.ctx());
        let rows = self.library_source_rows();
        let in_preferences = surface == LibrarySourcesSurface::Preferences;
        if !in_preferences {
            self.library_source_choose_libraries(&rows);
        }
        let selected = if in_preferences {
            None
        } else {
            self.library_source_selected(&rows).map(|r| r.key)
        };
        let heads = [
            t!("libws.sources.col.on"),
            t!("libws.sources.col.source"),
            t!("libws.sources.col.kind"),
            t!("libws.sources.col.contents"),
            t!("libws.sources.col.state"),
        ];
        // Narrow widths drop the Kind column; Preferences shows the kind before the location under each name.
        let total = ui.available_width();
        let wide = total >= 820.0;
        let state_w = if wide { 120.0 } else { 80.0 };
        let kind_w = if wide { 140.0 } else { 0.0 };
        let rest = (total - 48.0 - 150.0 - state_w - kind_w).max(160.0);
        let mut cols = vec![
            Column {
                title: &heads[0],
                width: 48.0,
            },
            Column {
                title: &heads[1],
                width: rest * 0.45,
            },
        ];
        if wide {
            cols.push(Column {
                title: &heads[2],
                width: kind_w,
            });
        }
        cols.push(Column {
            title: &heads[3],
            width: rest * 0.55,
        });
        cols.push(Column {
            title: &heads[4],
            width: state_w,
        });
        cols.push(Column {
            title: "",
            width: 0.0,
        });
        let mut toggle: Option<(String, bool)> = None;
        let mut pick: Option<String> = None;
        let mut update = false;
        let mut remove: Option<SourceRow> = None;
        let idle = self.library.pending.is_none();
        let caption = if in_preferences {
            t!("libws.sources.table_caption")
        } else {
            t!("libws.sources.table_caption_page")
        };
        card_flush(
            ui,
            &t!("libws.sources.table_title"),
            Some(&caption),
            |_| {},
            |ui| {
                table::head(ui, &cols);
                for row in &rows {
                    let mut on = row.on;
                    let chosen = selected.as_deref() == Some(row.key.as_str());
                    table::row(ui, &cols, |cells| {
                        cells.cell(|ui| {
                            ui.add_space(12.0);
                            checkbox(
                                ui,
                                &mut on,
                                &t!("libws.sources.on_for", source = row.name),
                                &row.tip,
                            );
                        });
                        cells.cell(|ui| {
                            let shown = ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                let colour = if chosen { t.copper } else { t.text };
                                ui.add(
                                    egui::Label::new(fonts::strong(&row.name).color(colour))
                                        .truncate(),
                                );
                                let detail = if in_preferences && !wide {
                                    format!("{} · {}", row.kind, row.location)
                                } else {
                                    row.location.clone()
                                };
                                ui.add(
                                    egui::Label::new(fonts::caption(&detail).color(t.muted))
                                        .truncate(),
                                );
                            });
                            if in_preferences {
                                return;
                            }
                            let click = ui
                                .interact(
                                    shown.response.rect,
                                    ui.id().with(("library-source", &row.key)),
                                    egui::Sense::click(),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .on_hover_text(t!("libws.sources.select.tip", name = row.name));
                            click.widget_info(|| {
                                egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &row.name)
                            });
                            if click.clicked() {
                                pick = Some(row.key.clone());
                            }
                        });
                        if wide {
                            cells.cell(|ui| {
                                ui.add(
                                    egui::Label::new(
                                        fonts::text(fonts::Role::Body, &row.kind).color(t.muted),
                                    )
                                    .truncate(),
                                );
                            });
                        }
                        cells.cell(|ui| {
                            ui.add(
                                egui::Label::new(fonts::mono(&row.contents).color(t.text))
                                    .truncate(),
                            );
                        });
                        cells.cell(|ui| {
                            ui.add(
                                egui::Label::new(
                                    fonts::text(fonts::Role::Body, &row.state).color(t.muted),
                                )
                                .truncate(),
                            );
                        });
                        cells.cell(|ui| {
                            if row.folder.is_some() {
                                if ghost_button(
                                    ui,
                                    None,
                                    &t!("libws.sources.remove"),
                                    &t!("libws.sources.remove.tip", name = row.name),
                                    Size::Small,
                                    idle,
                                )
                                .clicked()
                                {
                                    remove = Some(row.clone());
                                }
                                if ghost_button(
                                    ui,
                                    None,
                                    &t!("libws.sources.update"),
                                    &t!("libws.sources.update.tip", name = row.name),
                                    Size::Small,
                                    idle,
                                )
                                .clicked()
                                {
                                    update = true;
                                }
                            }
                        });
                    });
                    if on != row.on {
                        toggle = Some((row.key.clone(), on));
                    }
                }
            },
        );
        ui.add_space(theme::SPACE[3]);
        self.library_sources_feedback_lines(ui, &t);
        if !in_preferences && let Some(row) = self.library_source_selected(&rows) {
            self.library_source_parts(ui, &row);
            ui.add_space(theme::SPACE[3]);
        }
        if !in_preferences && !self.browser && self.has_reachable_distributor() {
            if self.libws.sources_scroll == Some(Section::Keys) {
                self.libws.sources_scroll = None;
                ui.scroll_to_cursor(Some(egui::Align::TOP));
            }
            card(
                ui,
                &t!("libws.sources.distributors.title"),
                None,
                |_| {},
                |ui| {
                    ui.label(
                        fonts::caption(t!("libws.sources.distributors.caption")).color(t.muted),
                    );
                    self.distributor_setup_cards(ui);
                },
            );
        }
        if !self.browser {
            for source in self.unreachable_distributors() {
                ui.add_space(theme::SPACE[2]);
                card(
                    ui,
                    source,
                    None,
                    |_| {},
                    |ui| {
                        ui.label(
                            fonts::text(
                                fonts::Role::Body,
                                t!("libws.sources.web_unreachable", source = source),
                            )
                            .color(t.muted),
                        );
                    },
                );
            }
        }
        let prefs_readonly = in_preferences && (self.browser || self.host.takes_bytes());
        let browser_page = !in_preferences && self.browser;
        if prefs_readonly {
            ui.label(fonts::caption(t!("prefs.libraries.read_only_add")).color(t.muted));
        } else if !browser_page {
            self.library_sources_add_card(ui);
        }
        if !self.browser {
            ui.add_space(theme::SPACE[3]);
            let fetch_3d_before = self.preferences.fetch_open_library_3d;
            card(
                ui,
                &t!("libws.sources.fetch.title"),
                None,
                |_| {},
                |ui| {
                    let name = t!("libws.sources.fetch3d");
                    form_row(
                        ui,
                        FormWidth::Page,
                        &name,
                        Some(&t!("libws.sources.fetch3d.hint")),
                        None,
                        |ui| {
                            crate::ui_kit::checkbox::checkbox(
                                ui,
                                &mut self.preferences.fetch_open_library_3d,
                                &name,
                                &t!("libws.sources.fetch3d.tip"),
                            );
                        },
                    );
                },
            );
            if self.preferences.fetch_open_library_3d != fetch_3d_before {
                self.dock.online_import_params.clear();
            }
        }
        ui.add_space(theme::SPACE[1]);
        ui.label(fonts::caption(t!("libws.sources.note")).color(t.muted));
        if let Some((key, on)) = toggle {
            self.library_source_set(&key, on);
        }
        if let Some(key) = pick {
            self.libws.sources_selected = Some(key);
        }
        if update {
            self.library_sources_update();
        }
        if let Some(row) = remove {
            self.library_source_remove(ui.ctx(), &row);
        }
    }

    /// Notice and error lines from the last library sources action.
    fn library_sources_feedback_lines(&self, ui: &mut egui::Ui, t: &theme::Tokens) {
        if !self.library.notice.is_empty() {
            ui.label(fonts::caption(&self.library.notice).color(t.muted));
        }
        if !self.library.error.is_empty() {
            ui.label(fonts::caption(&self.library.error).color(t.red));
        }
    }

    /// The Add a source card: a folder on this computer.
    ///
    /// # Rules
    /// - Add folder is off in the browser build, which has no folder paths, and says why.
    /// - The Preferences tab draws a short web note instead of this card when the host cannot add folders safely.
    fn library_sources_add_card(&mut self, ui: &mut egui::Ui) {
        let t = theme::tokens(ui.ctx());
        let web = self.host.takes_bytes();
        card(
            ui,
            &t!("libws.sources.add.title"),
            None,
            |_| {},
            |ui| {
                ui.label(fonts::strong(t!("libws.sources.add.folder")).color(t.text));
                ui.label(fonts::caption(t!("libws.sources.add.folder.caption")).color(t.muted));
                ui.add_space(theme::SPACE[1]);
                ui.horizontal(|ui| {
                    if web {
                        if secondary_button(
                            ui,
                            None,
                            &t!("libws.sources.load_file"),
                            &t!("libws.sources.load_file.tip"),
                            Size::Small,
                            true,
                        )
                        .clicked()
                        {
                            self.library_load_start(ui.ctx());
                        }
                    } else if secondary_button(
                        ui,
                        None,
                        &t!("libws.sources.choose"),
                        &t!("libws.sources.choose.tip"),
                        Size::Small,
                        self.library.pending.is_none(),
                    )
                    .clicked()
                    {
                        self.open_chooser(crate::path_chooser::Purpose::AddSource);
                    }
                });
            },
        );
    }

    /// The right aside of the Sources page: the picked source.
    ///
    /// # Rules
    /// - Read again and Remove act like the row buttons; Remove shows for linked folders only.
    pub(crate) fn library_sources_properties(&mut self, ui: &mut egui::Ui) {
        let t = theme::tokens(ui.ctx());
        let rows = self.library_source_rows();
        let Some(row) = self.library_source_selected(&rows) else {
            return;
        };
        let idle = self.library.pending.is_none();
        let mut update = false;
        let mut remove = false;
        egui::Frame::NONE
            .inner_margin(egui::Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.label(fonts::title(&row.name).color(t.text));
                ui.label(fonts::caption(&row.kind).color(t.muted));
                ui.add_space(8.0);
                let value = |ui: &mut egui::Ui, label: String, text: String| {
                    form_row(ui, FormWidth::Aside, &label, None, None, |ui| {
                        ui.add(
                            egui::Label::new(fonts::text(fonts::Role::Body, text).color(t.muted))
                                .truncate(),
                        );
                    });
                };
                value(ui, t!("libws.sources.props.name"), row.name.clone());
                value(ui, t!("libws.sources.props.location"), row.location.clone());
                value(ui, t!("libws.sources.props.state"), row.state.clone());
                // An online source is searched, not counted, so it has no numbers to show.
                let counted = row.key != "online"
                    && row.key != CELESTIAL_KEY
                    && !row.key.starts_with(DISTRIBUTOR_PREFIX);
                if counted {
                    value(
                        ui,
                        t!("libws.sources.props.symbols"),
                        row.symbols.to_string(),
                    );
                    if row.key != "built_in" {
                        value(
                            ui,
                            t!("libws.sources.props.footprints"),
                            row.footprints.to_string(),
                        );
                    }
                }
                ui.add_space(8.0);
                if row.folder.is_some() {
                    ui.horizontal(|ui| {
                        update = secondary_button(
                            ui,
                            None,
                            &t!("libws.sources.props.read_again"),
                            &t!("libws.sources.update.tip", name = row.name),
                            Size::Normal,
                            idle,
                        )
                        .clicked();
                        remove = secondary_button(
                            ui,
                            None,
                            &t!("libws.sources.props.remove"),
                            &t!("libws.sources.remove.tip", name = row.name),
                            Size::Normal,
                            idle,
                        )
                        .clicked();
                    });
                }
            });
        if update {
            self.library_sources_update();
        }
        if remove {
            self.library_source_remove(ui.ctx(), &row);
        }
    }
}
