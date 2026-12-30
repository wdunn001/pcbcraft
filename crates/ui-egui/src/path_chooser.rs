//! A small in-app chooser for one folder, one file to read or one file to write.
//!
//! Context: owner bugs "Load library does not work" and "can't add folder on sources". Both
//! asked for a typed path, which gives no result when it is empty or wrong. The app has no
//! operating system dialog; the Open page already browses folders inside the window, and this
//! window is the same idea for the Library page: Up, Home, a typed path and a list, then one
//! button that takes the choice.
//! Local rules: the chooser never reads or writes a file; it only lists folders and hands one
//! path back. The caller runs the engine command and shows its answer. In the browser build
//! there is no disk, so callers use the project host (`webfs.rs`) and never open this window.
//! While a modal preferences or project-settings dialog is open, the chooser paints above it
//! so a click on the dialog does not hide the chooser behind the modal.
//!
//! # Dependencies
//! - crates/ui-egui/src/ui_kit (buttons, list rows)
//! - crates/ui-egui/src/library.rs (callers: Load library, Save library)
//! - crates/ui-egui/src/authoring.rs (caller: Add folder)
//! - crates/ui-egui/src/file_dialogs.rs (caller: the Previous package picker of the Export dialog)
//!
//! # Do not
//! - Read a file here, or run a command; return the path through `Pick`.
//! - Open this window in the browser build.
use crate::a11y::Named;
use crate::ui_kit::button::{self, Size};
use crate::ui_kit::rows::list_row;
use crate::{App, fonts, theme};
use pcbcraft_text::t;
use std::path::{Path, PathBuf};

/// Most rows the list shows for one folder.
const MAX_ROWS: usize = 400;

/// Why the chooser is open, so the answer goes to the right place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Purpose {
    /// Read a collection file into the project library.
    LoadLibrary,
    /// Write the project library to a collection file.
    SaveLibrary,
    /// Add a folder of collections as a library source.
    AddSource,
    /// Write selected symbols to one library file.
    ExportSymbol,
    /// Write selected footprints into a folder.
    ExportFootprint,
    /// Pick an earlier fabrication package ZIP for the revision notes.
    PreviousPackage,
    /// Pick an interface rule profile file to preview.
    RuleProfile,
    /// Pick the file the Import window reads, by the endings it may have.
    ImportFile(&'static [&'static str]),
    /// Pick the datasheet a part is made from.
    PartSheet,
    /// Pick a file that goes with a message to the assistant.
    AssistantFile,
    /// Pick the copy of a shared library a part is written into.
    SharedPart,
    /// Pick a symbol or footprint file to add to the project library.
    LibraryPart,
}

/// What the chooser takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// A folder: the one shown.
    Folder,
    /// An existing file with this extension.
    File,
    /// A file name to write in the folder shown.
    Save,
}

impl Purpose {
    fn kind(self) -> Kind {
        match self {
            Self::LoadLibrary | Self::ImportFile(_) => Kind::File,
            Self::SaveLibrary | Self::ExportSymbol => Kind::Save,
            Self::AddSource | Self::ExportFootprint | Self::SharedPart => Kind::Folder,
            Self::PreviousPackage
            | Self::RuleProfile
            | Self::PartSheet
            | Self::LibraryPart
            | Self::AssistantFile => Kind::File,
        }
    }
    /// The file name endings of which a file row must carry one to be listed.
    fn extensions(self) -> &'static [&'static str] {
        match self {
            Self::PreviousPackage => &[PACKAGE_EXTENSION],
            Self::ExportSymbol => &["kicad_sym"],
            Self::ExportFootprint => &[LIBRARY_EXTENSION],
            Self::RuleProfile => &["toml"],
            Self::ImportFile(endings) => endings,
            Self::PartSheet => &["pdf"],
            Self::AssistantFile => &[
                "png", "jpg", "jpeg", "gif", "webp", "bmp", "pdf", "txt", "md", "csv", "tsv",
                "json", "yaml", "yml", "toml", "xml", "svg", "log", "ini", "net", "cir", "sp",
                "lib",
            ],
            Self::LibraryPart => &["kicad_sym", "kicad_mod", "schlib", "pcblib"],
            _ => &[LIBRARY_EXTENSION],
        }
    }
    fn title(self) -> String {
        match self {
            Self::LoadLibrary => t!("chooser.title.load_library"),
            Self::SaveLibrary => t!("chooser.title.save_library"),
            Self::AddSource => t!("chooser.title.add_source"),
            Self::ExportSymbol => t!("chooser.title.export_symbol"),
            Self::ExportFootprint => t!("chooser.title.export_footprint"),
            Self::PreviousPackage => t!("chooser.title.previous_package"),
            Self::RuleProfile => t!("chooser.title.rule_profile"),
            Self::ImportFile(_) => t!("chooser.title.import"),
            Self::PartSheet => t!("chooser.title.part_sheet"),
            Self::AssistantFile => t!("chooser.title.assistant_file"),
            Self::SharedPart => t!("chooser.title.shared_part"),
            Self::LibraryPart => t!("chooser.title.library_part"),
        }
    }
    fn file_tip(self) -> String {
        match self {
            Self::PreviousPackage => t!("chooser.package.tip"),
            Self::ExportSymbol => t!("chooser.export_symbol.file.tip"),
            Self::LibraryPart => t!("chooser.library_part.file.tip"),
            _ => t!("chooser.file.tip"),
        }
    }
    fn empty_text(self) -> String {
        match self {
            Self::PreviousPackage => t!("chooser.empty.packages"),
            Self::ExportSymbol => t!("chooser.export_symbol.empty"),
            Self::ExportFootprint => t!("chooser.export_footprint.empty"),
            Self::RuleProfile => t!("chooser.empty.profiles"),
            Self::ImportFile(_) => t!("chooser.empty.import"),
            Self::PartSheet => t!("chooser.empty.part_sheet"),
            Self::AssistantFile => t!("chooser.empty.assistant_file"),
            Self::LibraryPart => t!("chooser.empty.library_part"),
            _ => t!("chooser.empty"),
        }
    }
    fn folder_accept_label_and_tip(self) -> (String, String) {
        match self {
            Self::ExportFootprint => (
                t!("chooser.export_footprint.folder"),
                t!("chooser.export_footprint.folder.tip"),
            ),
            _ => (t!("chooser.choose_folder"), t!("chooser.choose_folder.tip")),
        }
    }
    fn save_accept_label_and_tip(self) -> (String, String) {
        match self {
            Self::ExportSymbol => (
                t!("chooser.export_symbol.save"),
                t!("chooser.export_symbol.save.tip"),
            ),
            _ => (t!("chooser.save_here"), t!("chooser.save_here.tip")),
        }
    }
    fn accept_label_and_tip(self) -> (String, String) {
        match self {
            Self::PreviousPackage => (
                t!("chooser.choose_package"),
                t!("chooser.choose_package.tip"),
            ),
            Self::LibraryPart => (
                t!("chooser.library_part.choose"),
                t!("chooser.library_part.choose.tip"),
            ),
            _ => (t!("chooser.choose_file"), t!("chooser.choose_file.tip")),
        }
    }
}

/// The file name ending a collection file carries.
pub(crate) const LIBRARY_EXTENSION: &str = "pcbcraft-lib";
/// The file name ending a fabrication package carries.
pub(crate) const PACKAGE_EXTENSION: &str = "zip";

/// One row of the folder listing.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Entry {
    name: String,
    folder: bool,
}

/// What the chooser remembers between frames.
#[derive(Default)]
pub(crate) struct State {
    purpose: Option<Purpose>,
    dir: PathBuf,
    typed: String,
    name: String,
    entries: Vec<Entry>,
    selected: Option<usize>,
    note: String,
}

/// A finished choice, taken once by the caller.
pub(crate) struct Pick {
    pub(crate) purpose: Purpose,
    pub(crate) path: String,
}

/// List a folder: folders first, then the files this kind shows, both sorted by name.
fn list(dir: &Path, kind: Kind, extensions: &[&str]) -> Result<Vec<Entry>, String> {
    let read = std::fs::read_dir(dir).map_err(|e| e.to_string())?;
    let mut folders = Vec::new();
    let mut files = Vec::new();
    for item in read.flatten() {
        let name = item.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let is_dir = item.file_type().map(|k| k.is_dir()).unwrap_or(false);
        if is_dir {
            folders.push(Entry { name, folder: true });
        } else if kind != Kind::Folder
            && Path::new(&name)
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| extensions.iter().any(|x| e.eq_ignore_ascii_case(x)))
        {
            files.push(Entry {
                name,
                folder: false,
            });
        }
    }
    folders.sort_by_key(|e| e.name.to_lowercase());
    files.sort_by_key(|e| e.name.to_lowercase());
    folders.extend(files);
    folders.truncate(MAX_ROWS);
    Ok(folders)
}

fn home_dir() -> PathBuf {
    std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."))
}

impl State {
    /// Show a folder and its rows; an unreadable folder keeps the old one and says why.
    fn enter(&mut self, dir: PathBuf) {
        let kind = self.purpose.map_or(Kind::Folder, Purpose::kind);
        let extensions = self
            .purpose
            .map_or(&[LIBRARY_EXTENSION][..], Purpose::extensions);
        match list(&dir, kind, extensions) {
            Ok(entries) => {
                self.typed = dir.to_string_lossy().into_owned();
                self.dir = dir;
                self.entries = entries;
                self.selected = None;
                self.note.clear();
            }
            Err(_) => self.note = t!("chooser.unreadable"),
        }
    }
}

impl App {
    /// Open the chooser for one purpose, starting beside the current design or in the home folder.
    ///
    /// # Rules
    /// - Desktop only in effect: the browser build picks through the project host instead.
    ///
    /// # Dependencies
    /// - crates/ui-egui/src/path_chooser.rs (`State`)
    pub(crate) fn open_chooser(&mut self, purpose: Purpose) {
        let beside_design = Path::new(&self.path)
            .parent()
            .filter(|p| p.is_dir())
            .map(Path::to_path_buf);
        // An earlier package sits in the make folder, where exports are written.
        let make_folder = Some(PathBuf::from(self.make_directory()))
            .filter(|p| purpose == Purpose::PreviousPackage && p.is_dir());
        let start = make_folder.or(beside_design).unwrap_or_else(home_dir);
        let chooser = &mut self.chooser;
        chooser.purpose = Some(purpose);
        chooser.name = match purpose {
            Purpose::ExportSymbol => "symbols.kicad_sym".into(),
            _ => format!("library.{LIBRARY_EXTENSION}"),
        };
        chooser.enter(start);
    }

    /// True while the chooser is on screen.
    pub(crate) fn chooser_open(&self) -> bool {
        self.chooser.purpose.is_some()
    }

    /// Draw the chooser and return the choice once the person confirms it.
    ///
    /// # Rules
    /// - Cancel and the window's close button drop the request and run nothing.
    ///
    /// # Do not
    /// - Run the engine command here; the caller does, so its answer shows on its own page.
    pub(crate) fn chooser_window(&mut self, ctx: &egui::Context) -> Option<Pick> {
        let purpose = self.chooser.purpose?;
        let kind = purpose.kind();
        let tokens = theme::tokens(ctx);
        let mut open = true;
        let mut confirm: Option<String> = None;
        let mut cancel = false;
        let order =
            if self.prefs_ui.open || self.project_settings.open || self.part_draft.open.is_some() {
                egui::Order::Tooltip
            } else {
                egui::Order::Foreground
            };
        egui::Window::new(purpose.title())
            .id(egui::Id::new("path-chooser"))
            .collapsible(false)
            .resizable(true)
            .order(order)
            .default_width(520.0)
            .open(&mut open)
            .show(ctx, |ui| {
                if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                    cancel = true;
                }
                let s = &mut self.chooser;
                let mut go = false;
                ui.horizontal(|ui| {
                    let field = ui
                        .add(
                            crate::targets::text_field(&mut s.typed)
                                .hint_text(t!("chooser.path_hint"))
                                .desired_width((ui.available_width() - 80.0).max(160.0)),
                        )
                        .named(&t!("chooser.path_name"))
                        .on_hover_text(t!("chooser.path.tip"));
                    if field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        go = true;
                    }
                    if button::secondary_button(
                        ui,
                        None,
                        &t!("chooser.go"),
                        &t!("chooser.go.tip"),
                        Size::Small,
                        true,
                    )
                    .clicked()
                    {
                        go = true;
                    }
                });
                let (mut up, mut home) = (false, false);
                ui.horizontal(|ui| {
                    up = button::secondary_button(
                        ui,
                        None,
                        &t!("chooser.up"),
                        &t!("chooser.up.tip"),
                        Size::Small,
                        s.dir.parent().is_some(),
                    )
                    .clicked();
                    home = button::secondary_button(
                        ui,
                        None,
                        &t!("chooser.home"),
                        &t!("chooser.home.tip"),
                        Size::Small,
                        true,
                    )
                    .clicked();
                });
                if up && let Some(parent) = s.dir.parent() {
                    let parent = parent.to_path_buf();
                    s.enter(parent);
                }
                if home {
                    s.enter(home_dir());
                }
                if go {
                    let typed = PathBuf::from(s.typed.trim());
                    if typed.is_dir() {
                        s.enter(typed);
                    } else {
                        s.note = t!("chooser.not_a_folder");
                    }
                }
                ui.add_space(theme::SPACE[1]);
                if s.entries.is_empty() {
                    ui.label(
                        fonts::text(fonts::Role::Body, purpose.empty_text()).color(tokens.muted),
                    );
                }
                let (mut enter, mut pick) = (None, None);
                egui::ScrollArea::vertical()
                    .id_salt("path-chooser-list")
                    .max_height(280.0)
                    .show(ui, |ui| {
                        for (index, entry) in s.entries.iter().enumerate() {
                            let label = if entry.folder {
                                format!("{}/", entry.name)
                            } else {
                                entry.name.clone()
                            };
                            let tip = if entry.folder {
                                t!("chooser.folder.tip")
                            } else {
                                purpose.file_tip()
                            };
                            let response =
                                list_row(ui, s.selected == Some(index), &label, &tip, |ui| {
                                    let colour = if entry.folder {
                                        tokens.cyan
                                    } else {
                                        tokens.text
                                    };
                                    ui.label(fonts::text(fonts::Role::Body, &label).color(colour));
                                });
                            if response.double_clicked() {
                                if entry.folder {
                                    enter = Some(index);
                                } else {
                                    pick = Some(index);
                                }
                            } else if response.clicked() {
                                s.selected = Some(index);
                            }
                        }
                    });
                if let Some(index) = enter {
                    let next = s.dir.join(&s.entries[index].name);
                    s.enter(next);
                }
                if kind == Kind::Save {
                    ui.add_space(theme::SPACE[1]);
                    ui.horizontal(|ui| {
                        ui.label(fonts::caption(t!("chooser.file_name")).color(tokens.muted));
                        ui.add(
                            crate::targets::text_field(&mut s.name)
                                .desired_width((ui.available_width() - 8.0).max(120.0)),
                        )
                        .named(&t!("chooser.file_name"))
                        .on_hover_text(t!("chooser.file_name.tip"));
                    });
                }
                if !s.note.is_empty() {
                    ui.label(fonts::caption(&s.note).color(tokens.red));
                }
                ui.add_space(theme::SPACE[1]);
                let chosen_file = s
                    .selected
                    .and_then(|i| s.entries.get(i))
                    .filter(|e| !e.folder)
                    .map(|e| s.dir.join(&e.name));
                let save_name = s.name.trim().to_owned();
                let ok = match kind {
                    Kind::Folder => true,
                    Kind::File => chosen_file.is_some() || pick.is_some(),
                    Kind::Save => !save_name.is_empty(),
                };
                ui.horizontal(|ui| {
                    let (label, tip) = match kind {
                        Kind::Folder => purpose.folder_accept_label_and_tip(),
                        Kind::File => purpose.accept_label_and_tip(),
                        Kind::Save => purpose.save_accept_label_and_tip(),
                    };
                    let accepted =
                        button::primary_button(ui, None, &label, &tip, Size::Normal, ok).clicked();
                    if accepted || (pick.is_some() && ok) {
                        let path = match kind {
                            Kind::Folder => Some(s.dir.clone()),
                            Kind::File => pick
                                .and_then(|i| s.entries.get(i))
                                .map(|e| s.dir.join(&e.name))
                                .or(chosen_file.clone()),
                            Kind::Save => Some(s.dir.join(&save_name)),
                        };
                        confirm = path.map(|p| p.to_string_lossy().into_owned());
                    }
                    if button::secondary_button(
                        ui,
                        None,
                        &t!("chooser.cancel"),
                        &t!("chooser.cancel.tip"),
                        Size::Normal,
                        true,
                    )
                    .clicked()
                    {
                        cancel = true;
                    }
                });
            });
        if let Some(path) = confirm {
            self.chooser.purpose = None;
            return Some(Pick { purpose, path });
        }
        if cancel || !open {
            self.chooser.purpose = None;
        }
        None
    }
}
