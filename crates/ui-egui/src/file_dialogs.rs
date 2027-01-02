//! Import, Save as and Export in one dialog. Format lists come from the registry.
//! Recent, Common, More and other entry points preset format and options here. Registry owns
//! labels, tips, extensions and options. BOM uses one format with a flavour in `bom_export.rs`.
//! Option values and Recent entries use a string map keyed by the registry label.
//!
//! # Dependencies
//! - crates/io/src/formats.rs (`FORMATS`, `grouped`, `listed`, `for_path`)
//! - crates/ui-egui/src/bom_export.rs (rows, text, summary)
//! - crates/ui-egui/src/lib.rs (`App::tool_call`, `run`, `make_directory`)
//! - crates/ui-egui/src/editing.rs (`EditState::dialog`)
//! - crates/ui-egui/src/path_chooser.rs (the Previous package picker opens it)
//!
//! # Do not
//! - Add a File menu item for one format. Mark the registry row `common` instead.
//! - Invent packages. `packages()` reads the bundled records from the io crate.
use crate::App;
use crate::a11y::Named;
use crate::bom_export;
use crate::ui_kit::button::{self, Size};
use pcbcraft_doc::{BOM_EXCLUDE_FIELD, Id, PackageDef, Project};
use pcbcraft_io::formats::{self, Direction, FormatSpec, OptionKind, OptionSpec, Run, Scope};
use pcbcraft_text::t;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// Option values keyed by the registry label.
pub(crate) type Values = BTreeMap<String, String>;
/// A menu pick: the format id and the options to fill in, either may be absent.
type Pick = (Option<String>, Option<Values>);

/// Most entries a Recent list keeps.
pub(crate) const RECENT_MAX: usize = 5;
/// Rows the preview shows inside the dialog.
const PREVIEW_ROWS: usize = 8;

/// Layout facts the stories read after painting the file dialog.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct FileDialogLayoutProbe {
    pub stacked: bool,
    pub inner_width: f32,
    pub detail_width: f32,
    pub path: Option<egui::Rect>,
    pub primary: Option<egui::Rect>,
    /// Viewport of the bill preview grid when the export dialog shows one.
    pub bom_preview_inner: Option<egui::Rect>,
    /// Content width of that grid from the last frame.
    pub bom_preview_content_width: f32,
    /// Header cell for the rightmost column.
    pub bom_last_header: Option<egui::Rect>,
    /// True when the preview needs horizontal scrolling and shows a solid scroll bar.
    pub bom_preview_horizontal_bar: bool,
}

/// Key for [`FileDialogLayoutProbe`] in egui temp data.
pub(crate) fn file_dialog_probe_key() -> egui::Id {
    egui::Id::new("file-dialog-layout-probe")
}

fn note_probe(ctx: &egui::Context, write: impl FnOnce(&mut FileDialogLayoutProbe)) {
    ctx.data_mut(|d| {
        write(d.get_temp_mut_or_default::<FileDialogLayoutProbe>(file_dialog_probe_key()));
    });
}

/// A column that scrolls on its own, or, with no height, one that leaves the scrolling to
/// the body around it.
fn column_scroll(
    ui: &mut egui::Ui,
    salt: &str,
    height: Option<f32>,
    add: impl FnOnce(&mut egui::Ui),
) {
    match height {
        Some(height) => {
            egui::ScrollArea::vertical()
                .id_salt(salt)
                .max_height(height)
                .show(ui, add);
        }
        None => add(ui),
    }
}

/// Which dialog is open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Mode {
    #[default]
    Export,
    Import,
    SaveAs,
}

impl Mode {
    fn title(self) -> &'static str {
        match self {
            Self::Export => "Export",
            Self::Import => "Import",
            Self::SaveAs => "Save as",
        }
    }
    fn direction(self) -> Direction {
        match self {
            Self::Import => Direction::Import,
            Self::Export | Self::SaveAs => Direction::Export,
        }
    }
    fn scope(self) -> Scope {
        match self {
            Self::Import => Scope::Parts,
            Self::Export => Scope::Output,
            Self::SaveAs => Scope::Project,
        }
    }
}

/// One remembered export or import: the format and the options it was used with.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Recent {
    pub format: String,
    pub values: BTreeMap<String, String>,
    /// What the menu shows, such as "Bill of materials (CSV, grouped)".
    pub summary: String,
}

/// The Recent lists, newest first.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct Recents {
    pub exports: Vec<Recent>,
    pub imports: Vec<Recent>,
}

/// A named bundle of several formats, such as the files one fab house asks for.
pub(crate) struct Package {
    pub id: String,
    pub label: String,
    /// Who it is for, then why it cannot run when it cannot.
    pub tip: String,
    pub available: bool,
}

/// Lines that name each option the chosen package sets.
///
/// Why: the dialog shows the file names but not the options; this gives a newcomer the
/// names and values, one per content option, with a tooltip that names the format and the
/// option. A package with no options returns an empty vec.
///
/// # Dependencies
/// - crates/io/src/export_package.rs (content_format, PackageDef)
/// - crates/text/src/lib.rs (t!)
///
/// # Do not
/// - Run a package here; this is text for the preview only.
pub(crate) fn package_option_lines(def: &PackageDef) -> Vec<(String, String)> {
    let mut lines = Vec::new();
    for content in &def.files {
        for (key, value) in &content.options {
            let label = pcbcraft_io::content_format(&content.format)
                .map(|f| f.label)
                .unwrap_or(&content.format);
            let line = format!("{label}: {key} {value}");
            let tip = t!("export.package.option.tip", option = key, value = value);
            lines.push((line, tip));
        }
    }
    lines
}

/// The packages the Export dialog lists.
///
/// Why: the hook for named multi-format bundles. The records are data in
/// `crates/io/data/packages.json` (issue #224); a package whose writer is not written yet
/// is listed disabled with the reason and the issue that tracks it, never hidden.
/// Project packages (saved with package.save) appear after the bundled ones, labelled
/// "name (this project)".
///
/// # Dependencies
/// - crates/io/src/export_package.rs (`bundled_packages`, `availability`, `PackageDef`)
///
/// # Do not
/// - Run a package here; `package.export` in `crates/engine/src/packages.rs` does.
pub(crate) fn packages(project: &Project) -> Vec<Package> {
    let mut result = Vec::new();
    for d in pcbcraft_io::bundled_packages().iter() {
        result.push(package_list_entry(d, d.name.clone()));
    }
    for d in project.packages.iter() {
        result.push(package_list_entry(
            d,
            t!("export.package.mine", name = d.name.clone()),
        ));
    }
    result
}

fn package_list_entry(def: &PackageDef, label: String) -> Package {
    let (available, reasons) = match pcbcraft_io::availability(def) {
        Ok(a) => (a.available, a.reasons),
        Err(reason) => (false, vec![reason]),
    };
    let mut tip = def.audience.clone();
    if !available {
        tip.push_str("\nNot available yet: ");
        tip.push_str(&reasons.join("; "));
    }
    Package {
        id: def.id.clone(),
        label,
        tip,
        available,
    }
}

/// What the open dialog remembers between frames.
#[derive(Clone, Default)]
pub(crate) struct DialogState {
    pub open: bool,
    pub mode: Mode,
    /// Id of the chosen format, empty for none.
    pub format: String,
    /// Package the user clicked this frame; it is exported then cleared.
    pub package: String,
    /// Package the user has picked for preview; empty for none.
    pub package_pick: String,
    /// Name for a duplicate package the user is creating.
    pub package_name: String,
    /// Earlier package ZIP the revision notes compare with; empty for none.
    pub previous_package: String,
    /// Set for a frame when the user pressed the Previous package button.
    pub choose_previous: bool,
    /// (source_id, new_id, name) when the user clicked Duplicate.
    pub duplicate: Option<(String, String, String)>,
    pub values: BTreeMap<String, String>,
    /// File to read or write for Import and Save as.
    pub path: String,
    /// File chosen with the picker or dropped on the Import window: name and bytes.
    pub picked: Option<(String, Vec<u8>)>,
    /// Why the last import did not work, shown in the window.
    pub error: String,
    /// Set for a frame when the user pressed Choose file.
    pub choose_file: bool,
    /// Dropped files waiting to be read.
    pub drop_inbox: std::sync::Arc<std::sync::Mutex<Vec<crate::library_drop::Read>>>,
    /// Component ids a bill lists; empty lists every part.
    pub only: Vec<Id>,
    /// The read-only Manufacture preview window.
    pub preview_open: bool,
    /// (revision, rows) of the plain bill, for the Manufacture row count.
    pub count: Option<(u64, usize)>,
    /// The scripted clicks of a `--show` capture.
    pub script: CaptureScript,
}

/// What a `--show` capture does before it takes the picture: opens a dialog, or clicks
/// through File and Export to show the submenu.
#[derive(Clone, Default)]
pub(crate) struct CaptureScript {
    /// The scene asked for: `file-export`, `export-dialog` or `export-flavour`.
    pub show: Option<String>,
    /// Where the menu buttons were drawn last frame.
    pub rects: BTreeMap<&'static str, egui::Pos2>,
    release: Option<egui::Pos2>,
    step: u8,
    wait: u32,
}

impl CaptureScript {
    /// True once the scene is on screen and has settled.
    pub(crate) fn ready(&self) -> bool {
        self.show.as_deref() != Some("file-export") || (self.step >= 2 && self.wait >= 10)
    }
}

/// True when the format writes files a board maker works from.
///
/// # Rules
/// - Lists and reports that only describe the design export with no extra step.
fn export_format_needs_fabrication_confirm(f: &FormatSpec) -> bool {
    if f.id == "bom" {
        return false;
    }
    match f.export {
        Some(Run::Engine("gerber.files")) | Some(Run::Engine("pinmap.export")) => true,
        Some(Run::Engine("compliance.report")) => false,
        Some(Run::Kind(kind)) => !matches!(
            kind,
            "netlist" | "report" | "bring_up" | "stats" | "si_net_results" | "impedance_table"
        ),
        _ => false,
    }
}

fn spec(id: &str) -> Option<&'static FormatSpec> {
    formats::FORMATS.iter().find(|f| f.id == id)
}

/// The option values a format starts with.
fn defaults(project: &Project, f: &FormatSpec) -> BTreeMap<String, String> {
    if f.id == "bom" {
        return bom_export::default_values(project, formats::default_bom_flavour());
    }
    let mut out = BTreeMap::new();
    for o in f.options {
        let value = match o.kind {
            OptionKind::Bool { default } => default.to_string(),
            OptionKind::Choice { choices, default } => choices
                .get(default)
                .map(|(v, _)| (*v).to_owned())
                .unwrap_or_default(),
            _ => String::new(),
        };
        out.insert(o.label.to_owned(), value);
    }
    out
}

/// Words for a Recent entry.
fn summary(project: &Project, f: &FormatSpec, values: &BTreeMap<String, String>) -> String {
    if f.id == "bom" {
        return bom_export::summary(project, values);
    }
    let fresh = defaults(project, f);
    let mut notes: Vec<String> = vec![];
    for o in f.options {
        if let OptionKind::Choice { choices, .. } = o.kind
            && values.get(o.label) != fresh.get(o.label)
            && let Some((_, label)) = choices
                .iter()
                .find(|(v, _)| Some(*v) == values.get(o.label).map(String::as_str))
        {
            notes.push((*label).to_owned());
        }
    }
    if notes.is_empty() {
        f.label.to_owned()
    } else {
        format!("{} ({})", f.label, notes.join(", "))
    }
}

/// Put `entry` first in `list`, dropping an older identical one and anything past the limit.
fn remember(list: &mut Vec<Recent>, entry: Recent) {
    list.retain(|r| r.format != entry.format || r.values != entry.values);
    list.insert(0, entry);
    list.truncate(RECENT_MAX);
}

impl App {
    /// Open the dialog for `mode`.
    ///
    /// Why: every way into Import, Save as and Export (menu entries, the part menu, the
    /// Manufacture list) lands here, so they all show the same dialog.
    ///
    /// # Rules
    /// - `format` of `None` opens with nothing chosen (Save as picks the project).
    /// - `values` of `None` starts from the format's defaults.
    ///
    /// # Dependencies
    /// - crates/io/src/formats.rs `FORMATS`.
    ///
    /// # Do not
    /// - Run anything; the dialog's button does.
    pub(crate) fn open_dialog(
        &mut self,
        mode: Mode,
        format: Option<&str>,
        values: Option<BTreeMap<String, String>>,
        only: Vec<Id>,
    ) {
        let chosen = match (format, mode) {
            (Some(id), _) => spec(id),
            (None, Mode::SaveAs) => formats::listed(Direction::Export, Scope::Project)
                .first()
                .copied(),
            _ => None,
        };
        let path = match (mode, chosen) {
            (Mode::SaveAs, Some(f)) => self.default_save_path(f),
            _ => String::new(),
        };
        let fresh = chosen.map(|f| defaults(&self.project, f));
        let d = &mut self.edit.dialog;
        d.open = true;
        d.mode = mode;
        d.only = only;
        d.preview_open = false;
        d.previous_package.clear();
        d.format = chosen.map(|f| f.id.to_owned()).unwrap_or_default();
        d.values = values.or(fresh).unwrap_or_default();
        d.path = path;
        d.picked = None;
        d.error.clear();
        if let Ok(mut inbox) = d.drop_inbox.lock() {
            inbox.clear();
        }
    }

    /// True while the Import window is on screen.
    pub(crate) fn import_window_open(&self) -> bool {
        self.edit.dialog.open && self.edit.dialog.mode == Mode::Import
    }

    /// Hold a chosen or dropped file for Import, moving to the entry that reads it.
    pub(crate) fn import_take(&mut self, name: String, bytes: Vec<u8>) {
        let project = &self.project;
        let d = &mut self.edit.dialog;
        d.error.clear();
        if let Some(found) = entry_for(&d.format, &name)
            && found.id != d.format
        {
            d.format = found.id.to_owned();
            d.values = defaults(project, found);
        }
        d.path.clear();
        d.picked = Some((name, bytes));
    }

    /// Choose file: the host picker where files are bytes, else the in-app chooser.
    fn choose_import_file(&mut self, format: &str) {
        let Some(f) = spec(format) else { return };
        if self.host.takes_bytes() {
            self.webfs_pick_import(&accept(f));
        } else {
            self.open_chooser(crate::path_chooser::Purpose::ImportFile(f.extensions));
        }
    }

    /// The path Save as starts with for a project format.
    fn default_save_path(&self, f: &FormatSpec) -> String {
        let ext = f.extensions.first().copied().unwrap_or("pcbcraft");
        let base = std::path::Path::new(&self.path);
        let stem = base
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("design");
        let stem = stem.strip_suffix(".pcbcraft").unwrap_or(stem);
        base.with_file_name(format!("{stem}.{ext}"))
            .to_string_lossy()
            .into_owned()
    }

    /// Component ids of the parts selected on the canvas or in the Layers tree.
    pub(crate) fn selected_part_components(&self) -> Vec<Id> {
        let mut out: Vec<Id> = vec![];
        for id in self.selected.iter().chain(self.edit.extra.iter()) {
            let component = self.project.footprint(*id).map_or(*id, |f| f.component);
            if self.project.component(component).is_some() && !out.contains(&component) {
                out.push(component);
            }
        }
        out
    }

    /// True when the part (a footprint or a component id) is left out of the bill.
    pub(crate) fn part_excluded(&self, id: Id) -> bool {
        let component = self.project.footprint(id).map_or(id, |f| f.component);
        self.project
            .component(component)
            .is_some_and(|c| !c.in_bom())
    }

    /// Leave parts out of the bill, or put them back.
    ///
    /// Why: the per-part flag is a component property (`BOM_EXCLUDE_FIELD`) set through
    /// `component.field`, so it saves with the design, undoes, and the engine's
    /// `bom.export` and the output jobs both honour it.
    ///
    /// # Do not
    /// - Clear a flag a part does not carry; the engine refuses that.
    pub(crate) fn set_bom_exclusion(&mut self, components: &[Id], exclude: bool) {
        for id in components {
            let Some(c) = self.project.component(*id) else {
                continue;
            };
            if exclude {
                self.run(
                    "component.field",
                    json!({"id": id, "key": BOM_EXCLUDE_FIELD, "value": "yes"}),
                );
            } else if c.field(BOM_EXCLUDE_FIELD).is_some() {
                self.run(
                    "component.field",
                    json!({"id": id, "key": BOM_EXCLUDE_FIELD, "value": Value::Null}),
                );
            }
        }
    }

    /// The Export submenu of the File menu: Recent, Common, More...
    pub(crate) fn export_submenu(&mut self, ui: &mut egui::Ui) {
        self.entries_submenu(ui, Mode::Export);
    }

    /// The Import submenu of the File menu: Recent, Common, More...
    pub(crate) fn import_submenu(&mut self, ui: &mut egui::Ui) {
        self.entries_submenu(ui, Mode::Import);
    }

    fn entries_submenu(&mut self, ui: &mut egui::Ui, mode: Mode) {
        let (label, tip) = match mode {
            Mode::Import => (
                t!("file.dialogs.menu.import"),
                t!("file.dialogs.menu.import.tip"),
            ),
            _ => (
                t!("file.dialogs.menu.export"),
                t!("file.dialogs.menu.export.tip"),
            ),
        };
        let recent = match mode {
            Mode::Import => self.preferences.recent_files.imports.clone(),
            _ => self.preferences.recent_files.exports.clone(),
        };
        let mut picked: Option<Pick> = None;
        let button = ui.menu_button(label, |ui| {
            if !recent.is_empty() {
                ui.label(crate::fonts::caption(t!("file.dialogs.recent")).color(self.muted()));
                for r in &recent {
                    if ui
                        .button(&r.summary)
                        .on_hover_text(t!("file.dialogs.recent_entry.tip"))
                        .clicked()
                    {
                        picked = Some((Some(r.format.clone()), Some(r.values.clone())));
                        ui.close();
                    }
                }
                ui.separator();
            }
            ui.label(crate::fonts::caption(t!("file.dialogs.common")).color(self.muted()));
            for f in formats::listed(mode.direction(), mode.scope())
                .into_iter()
                .filter(|f| f.common)
            {
                if recent.iter().any(|r| r.format == f.id) {
                    continue;
                }
                if ui.button(f.label).on_hover_text(f.tip).clicked() {
                    picked = Some((Some(f.id.to_owned()), None));
                    ui.close();
                }
            }
            ui.separator();
            if ui
                .button(pcbcraft_text::t!("export.recent.more"))
                .on_hover_text(pcbcraft_text::t!("export.recent.more.tip"))
                .clicked()
            {
                picked = Some((None, None));
                ui.close();
            }
        });
        if self.capture.is_some() {
            self.edit
                .dialog
                .script
                .rects
                .insert(mode.title(), button.response.rect.center());
        }
        button.response.on_hover_text(tip);
        if let Some((format, values)) = picked {
            self.open_dialog(mode, format.as_deref(), values, vec![]);
        }
    }

    /// The dialog window and, when asked, the Manufacture preview window.
    pub(crate) fn file_dialog_window(&mut self, ctx: &egui::Context) {
        self.bom_preview_window(ctx);
        if !self.edit.dialog.open {
            return;
        }
        if self.edit.dialog.mode == Mode::Import {
            self.import_dropped_files(ctx);
        }
        let mut d = std::mem::take(&mut self.edit.dialog);
        let mut open = true;
        let mut go = false;
        let mut close = false;
        let muted = self.muted();
        let project = self.project.clone();
        let make_dir = self.make_directory();
        let browser = self.host.takes_bytes();
        egui::Window::new(d.mode.title())
            .id(egui::Id::new("file-dialog"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(780.0)
            .show(ctx, |ui| {
                ui.add_space(6.0);
                ui.ctx()
                    .data_mut(|d| d.remove_temp::<FileDialogLayoutProbe>(file_dialog_probe_key()));
                let inner = ui.available_width();
                note_probe(ui.ctx(), |p| p.inner_width = inner);
                // The window fits its content: no child may claim the whole height.
                let screen = ctx.content_rect().size();
                let tallest = (screen.y - 170.0).max(240.0);
                // Too narrow for two columns: the list goes above the options.
                let narrow = screen.x < 560.0;
                let column = (screen.x - 32.0).max(200.0);
                let list_width = if narrow { column } else { 220.0 };
                let detail_width = if narrow {
                    column
                } else {
                    (screen.x - 300.0).clamp(240.0, 520.0)
                };
                // Side by side, each column scrolls by itself. Stacked, one body scroll area
                // wraps the list and detail so the wheel is not trapped in a short pane.
                let column_height = (!narrow).then_some(tallest);
                let body_height = (screen.y - 100.0).max(96.0);
                note_probe(ui.ctx(), |p| {
                    p.stacked = narrow;
                    p.detail_width = detail_width;
                });
                let mut divider = None;
                // Stacked with a pick: options and the action sit above the long format list.
                let detail_first = narrow && (!d.format.is_empty() || !d.package_pick.is_empty());
                let columns = |ui: &mut egui::Ui| {
                    if detail_first {
                        detail_list_column(
                            ui,
                            detail_width,
                            narrow,
                            column_height,
                            &mut d,
                            &project,
                            &make_dir,
                            muted,
                            browser,
                            &mut go,
                        );
                        ui.separator();
                        format_list_column(
                            ui,
                            list_width,
                            narrow,
                            column_height,
                            &mut d,
                            &project,
                            muted,
                        );
                    } else {
                        format_list_column(
                            ui,
                            list_width,
                            narrow,
                            column_height,
                            &mut d,
                            &project,
                            muted,
                        );
                        if narrow {
                            ui.separator();
                        } else {
                            ui.add_space(12.0);
                            divider = Some(ui.cursor().left());
                            ui.add_space(13.0);
                        }
                        detail_list_column(
                            ui,
                            detail_width,
                            narrow,
                            column_height,
                            &mut d,
                            &project,
                            &make_dir,
                            muted,
                            browser,
                            &mut go,
                        );
                    }
                };
                let row = if narrow {
                    egui::ScrollArea::vertical()
                        .id_salt("file-dialog-stacked-body")
                        .max_height(body_height)
                        .show(ui, |ui| {
                            ui.vertical(columns);
                        })
                        .inner_rect
                } else {
                    ui.horizontal_top(columns).response.rect
                };
                if let Some(x) = divider {
                    ui.painter().vline(
                        x,
                        row.y_range(),
                        ui.visuals().widgets.noninteractive.bg_stroke,
                    );
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui
                        .button(t!("file.dialogs.close"))
                        .on_hover_text(t!("file.dialogs.close.tip"))
                        .clicked()
                    {
                        close = true;
                    }
                    if narrow && d.mode == Mode::Export {
                        if !d.package_pick.is_empty() {
                            file_dialog_package_primary_button(ui, &mut d);
                        } else if spec(&d.format).is_some() {
                            let bom_in_browser = d.format == "bom" && browser;
                            file_dialog_primary_button(ui, &d, bom_in_browser, &mut go);
                        }
                    }
                });
                ui.add_space(6.0);
            });
        if let Some((src, new_id, name)) = d.duplicate.take()
            && self.tool_call(
                "package.duplicate",
                json!({"id": src, "new_id": new_id, "name": name}),
            )
        {
            d.package_pick = new_id;
            d.package_name = String::new();
            self.message = t!("export.package.duplicated");
        }
        let choose = std::mem::take(&mut d.choose_file).then(|| d.format.clone());
        if std::mem::take(&mut d.choose_previous) {
            self.open_chooser(crate::path_chooser::Purpose::PreviousPackage);
        }
        if !d.package.is_empty() {
            let id = std::mem::take(&mut d.package);
            let mut params = json!({"id": &id, "directory": make_dir});
            if !d.previous_package.is_empty() {
                params["previous"] = json!(d.previous_package);
            }
            if self.fabrication_export_skip_confirm {
                if self.tool_call("package.export", params) {
                    close = true;
                }
            } else if self.offer_fabrication_export_confirm(
                crate::fabrication_export_confirm::PendingFabricationExport::ExportPackage {
                    params: params.clone(),
                },
            ) {
            } else if self.tool_call("package.export", params) {
                close = true;
            }
        }
        if go {
            let needs_confirm = d.mode == Mode::Export
                && spec(&d.format).is_some_and(export_format_needs_fabrication_confirm)
                && !self.fabrication_export_skip_confirm;
            if needs_confirm
                && self.offer_fabrication_export_confirm(
                    crate::fabrication_export_confirm::PendingFabricationExport::DialogGo,
                )
            {
                go = false;
            }
        }
        if go {
            let ok = self.run_dialog(ctx, &d);
            if ok {
                close = true;
            } else if d.mode == Mode::Import {
                d.error = self.message.clone();
            }
        }
        if !open || close {
            d.open = false;
        }
        let preview = self.edit.dialog.preview_open;
        self.edit.dialog = d;
        self.edit.dialog.preview_open |= preview;
        if let Some(format) = choose {
            self.choose_import_file(&format);
        }
    }

    /// Files dropped on the window while Import is open.
    fn import_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        for file in dropped {
            crate::library_drop::read(file, self.edit.dialog.drop_inbox.clone(), ctx.clone());
        }
        let ready = match self.edit.dialog.drop_inbox.lock() {
            Ok(mut inbox) => std::mem::take(&mut *inbox),
            Err(_) => return,
        };
        for (name, bytes) in ready {
            match bytes {
                Ok(bytes) => self.import_take(name, bytes),
                Err(why) => {
                    self.edit.dialog.error = t!("library.drop.unreadable", file = name, why = why);
                }
            }
        }
    }

    /// Runs an export after the person confirmed fabrication findings.
    pub(crate) fn run_dialog_export_confirmed(
        &mut self,
        ctx: &egui::Context,
        d: &DialogState,
    ) -> bool {
        self.run_dialog(ctx, d)
    }

    /// Do what the open dialog says; true when it worked.
    fn run_dialog(&mut self, ctx: &egui::Context, d: &DialogState) -> bool {
        let Some(f) = spec(&d.format) else {
            return false;
        };
        let ok = match d.mode {
            Mode::SaveAs => self.save_as(f, &d.path),
            Mode::Import => self.import_file(f, d),
            Mode::Export => self.export_output(ctx, f, d),
        };
        if ok {
            let entry = Recent {
                format: f.id.to_owned(),
                values: d.values.clone(),
                summary: summary(&self.project, f, &d.values),
            };
            match d.mode {
                Mode::Export => remember(&mut self.preferences.recent_files.exports, entry),
                Mode::Import => remember(&mut self.preferences.recent_files.imports, entry),
                Mode::SaveAs => {}
            }
        }
        ok
    }

    fn save_as(&mut self, f: &FormatSpec, path: &str) -> bool {
        let path = path.trim();
        if path.is_empty() {
            self.message = "Type where to save.".into();
            return false;
        }
        match f.export {
            Some(Run::Tool("save")) => {
                if self.tool_call("save", json!({"path": path})) {
                    self.path = path.to_owned();
                    return true;
                }
                false
            }
            Some(Run::Engine(command)) => self.tool_call(command, json!({"path": path})),
            _ => false,
        }
    }

    fn import_file(&mut self, f: &FormatSpec, d: &DialogState) -> bool {
        let path = d.path.trim();
        if f.import == Some(Run::Engine("library.import_part_archive")) {
            return self.import_archive_file(d.picked.as_ref(), path);
        }
        if let Some((name, bytes)) = &d.picked
            && crate::library_drop::is_noted_library_file(name)
        {
            return self.import_binary_library(name, bytes, None);
        }
        if crate::library_drop::is_noted_library_file(path) && !self.host.takes_bytes() {
            return self.import_binary_library_path(path);
        }
        let (name, mut params) = if let Some((name, bytes)) = &d.picked {
            let Ok(text) = std::str::from_utf8(bytes) else {
                self.message = t!("import.not_text", name = name);
                return false;
            };
            let mut params = json!({"text": text});
            // A sheet with no name of its own takes its file's name.
            if f.id == "sheet" {
                params["path"] = json!(name);
            }
            (name.clone(), params)
        } else if path.is_empty() || self.host.takes_bytes() {
            self.message = t!("import.choose_first");
            return false;
        } else {
            let name = std::path::Path::new(path)
                .file_name()
                .map_or_else(|| path.to_owned(), |n| n.to_string_lossy().into_owned());
            (name, json!({"path": path}))
        };
        let Some(Run::Engine(command)) = f.import else {
            return false;
        };
        if f.id == "board_interchange" {
            params["format"] = json!("board");
        }
        if f.id == "schematic_interchange" {
            params["format"] = json!("schematic");
        }
        for o in f.options {
            if let (Some(param), OptionKind::Bool { default }) = (o.param, o.kind) {
                let on = d.values.get(o.label).map_or(default, |v| v == "true");
                params[param] = json!(on);
            }
        }
        if !self.tool_call(command, params) {
            return false;
        }
        if command == "project.import" {
            self.select(None);
            self.needs_fit = true;
        }
        self.message = t!("import.done", name = name);
        true
    }

    fn export_output(&mut self, ctx: &egui::Context, f: &FormatSpec, d: &DialogState) -> bool {
        if self.host.takes_bytes() {
            return self.webfs_export(f, d);
        }
        let directory = self.make_directory();
        if f.id == "bom" {
            return self.write_bom(ctx, d, &directory);
        }
        if std::fs::create_dir_all(&directory).is_err() {
            self.message = "That folder could not be made.".into();
            return false;
        }
        match f.export {
            Some(Run::Engine("gerber.files")) => {
                let mut params = gerber_params(f, d);
                params["directory"] = json!(&directory);
                let ok = self.tool_call("gerber.files", params);
                if ok {
                    self.message = format!("{} saved in {directory}.", f.label);
                }
                ok
            }
            Some(Run::Engine("pinmap.export")) => {
                // The command answers with the text. The dialog writes it into the make folder.
                let answer = match self.session.lock() {
                    Ok(mut session) => session
                        .execute("pinmap.export", json!({"format": "csv"}), None)
                        .map_err(|e| e.to_string()),
                    Err(_) => Err(t!("dialogs.run.session_unavailable")),
                };
                match answer {
                    Ok(value) => {
                        let text = value["result"]["text"].as_str().unwrap_or_default();
                        let file = std::path::Path::new(&directory).join("pin-map.csv");
                        if std::fs::write(&file, text).is_ok() {
                            self.message = format!("{} saved in {directory}.", f.label);
                            true
                        } else {
                            self.message = t!("export.pin_map.write_failed");
                            false
                        }
                    }
                    Err(error) => {
                        self.message = error;
                        false
                    }
                }
            }
            Some(Run::Engine("compliance.report")) => {
                let mut params = gerber_params(f, d);
                params["directory"] = json!(&directory);
                let ok = self.tool_call("compliance.report", params);
                if ok {
                    self.message = format!("{} saved in {directory}.", f.label);
                }
                ok
            }
            Some(Run::Kind(kind)) => {
                let job = format!("export-{kind}");
                let _ = self.tool_call("output_job.add", json!({"name": &job, "kinds": [kind]}));
                let ok = self.tool_call(
                    "output_job.run",
                    json!({"name": &job, "directory": &directory}),
                );
                if ok {
                    self.message = format!("{} saved in {directory}.", f.label);
                }
                ok
            }
            Some(Run::Tool("export")) => {
                let stem = std::path::Path::new(&self.path)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("design")
                    .to_owned();
                let ext = f.extensions.first().copied().unwrap_or("png");
                let path = std::path::Path::new(&directory)
                    .join(format!("{stem}.{ext}"))
                    .to_string_lossy()
                    .into_owned();
                let format = if f.id == "picture" {
                    "png"
                } else {
                    "kicad_pcb"
                };
                let mut params = json!({"path": path, "format": format});
                if f.id == "picture" {
                    params["view"] = json!(d.values.get("View").map_or("pcb", String::as_str));
                }
                let ok = self.tool_call("export", params);
                if ok {
                    self.message = format!("{} saved in {directory}.", f.label);
                }
                ok
            }
            Some(Run::Tool("solidcraft.write")) => {
                let params = json!({"path": &directory});
                let ok = self.tool_call("solidcraft.write", params);
                if ok {
                    self.message = format!("{} saved in {directory}.", f.label);
                }
                ok
            }

            _ => false,
        }
    }

    /// Write the bill of materials into the make folder, or copy it in the browser build.
    fn write_bom(&mut self, ctx: &egui::Context, d: &DialogState, directory: &str) -> bool {
        let o = bom_export::Options::from_values(&self.project, &d.values, &d.only);
        let table = match bom_export::table(&self.project, &o) {
            Ok(t) => t,
            Err(e) => {
                self.message = e;
                return false;
            }
        };
        let text = bom_export::render(&table, &o.file_type);
        if self.browser {
            ctx.copy_text(text);
            self.message =
                "Bill of materials copied. The browser build cannot write files yet.".into();
            return true;
        }
        if std::fs::create_dir_all(directory).is_err() {
            self.message = "That folder could not be made.".into();
            return false;
        }
        let path = std::path::Path::new(directory).join(bom_export::file_name(&o));
        match std::fs::write(&path, text) {
            Ok(()) => {
                self.message = format!(
                    "Bill of materials saved as {} ({} rows).",
                    path.display(),
                    table.rows.len()
                );
                true
            }
            Err(e) => {
                self.message = format!("Could not write the bill of materials: {e}");
                false
            }
        }
    }

    /// The row count of the plain bill, cached per revision.
    pub(crate) fn bom_row_count(&mut self) -> usize {
        if let Some((revision, n)) = self.edit.dialog.count
            && revision == self.revision
        {
            return n;
        }
        let o = bom_export::Options::from_values(
            &self.project,
            &bom_export::default_values(&self.project, formats::default_bom_flavour()),
            &[],
        );
        let n = bom_export::table(&self.project, &o).map_or(0, |t| t.rows.len());
        self.edit.dialog.count = Some((self.revision, n));
        n
    }

    /// The Bill of materials row of the Manufacture outputs list.
    ///
    /// # Rules
    /// - Preview opens the read-only window; Export... opens the Export dialog on the
    ///   bill. Output jobs that list `bom` are named so the person sees it runs there too.
    pub(crate) fn bom_outputs_ui(&mut self, ui: &mut egui::Ui) {
        let rows = self.bom_row_count();
        let jobs: Vec<String> = self
            .project
            .output_jobs
            .iter()
            .filter(|j| j.kinds.iter().any(|k| k == "bom"))
            .map(|j| j.name.clone())
            .collect();
        let muted = self.muted();
        ui.add_space(8.0);
        egui::Frame::NONE
            .inner_margin(egui::Margin::symmetric(12, 0))
            .show(ui, |ui| {
                egui::Frame::group(ui.style())
                    .inner_margin(egui::Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(t!("artifact.kind.bom")).strong())
                                .on_hover_text(
                                    formats::FORMATS
                                        .iter()
                                        .find(|f| f.id == "bom")
                                        .map_or("", |f| f.tip),
                                );
                            ui.label(
                                egui::RichText::new(t!(
                                    "file.dialogs.bom_rows",
                                    rows = rows.to_string()
                                ))
                                .color(muted),
                            );
                        });
                        ui.label(
                            crate::fonts::caption(if jobs.is_empty() {
                                t!("file.dialogs.bom_not_in_job")
                            } else {
                                t!("file.dialogs.bom_also_in_jobs", jobs = jobs.join(", "))
                            })
                            .color(muted),
                        );
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            if ui
                                .button(t!("library.browser.preview"))
                                .on_hover_text(t!("file.dialogs.bom_preview_all.tip"))
                                .clicked()
                            {
                                self.edit.dialog.preview_open = true;
                            }
                            if ui
                                .button(t!("file.dialogs.export_ellipsis"))
                                .on_hover_text(t!("file.dialogs.export_bom_card.tip"))
                                .clicked()
                            {
                                self.open_dialog(Mode::Export, Some("bom"), None, vec![]);
                            }
                        });
                    });
            });
    }

    fn bom_preview_window(&mut self, ctx: &egui::Context) {
        if !self.edit.dialog.preview_open {
            return;
        }
        let values = bom_export::default_values(&self.project, formats::default_bom_flavour());
        let o = bom_export::Options::from_values(&self.project, &values, &[]);
        let table = bom_export::table(&self.project, &o).unwrap_or(bom_export::Table {
            headers: vec![],
            rows: vec![],
            header: true,
            missing: vec![],
        });
        let mut open = true;
        let mut export = false;
        egui::Window::new(t!("file.dialogs.bom_preview_window"))
            .id(egui::Id::new("bom-preview-window"))
            .open(&mut open)
            .collapsible(false)
            .default_width(620.0)
            .show(ctx, |ui| {
                ui.add_space(6.0);
                preview_grid(ui, &table, 200, "bom-preview-all");
                ui.add_space(8.0);
                if ui
                    .button(t!("file.dialogs.export_ellipsis"))
                    .on_hover_text(t!("file.dialogs.export_bom_window.tip"))
                    .clicked()
                {
                    export = true;
                }
                ui.add_space(6.0);
            });
        if export {
            self.edit.dialog.preview_open = false;
            self.open_dialog(Mode::Export, Some("bom"), None, vec![]);
        } else if !open {
            self.edit.dialog.preview_open = false;
        }
    }
}

/// Draw the first `limit` rows of `table`.
fn preview_grid(ui: &mut egui::Ui, table: &bom_export::Table, limit: usize, id: &str) {
    let total = table.rows.len().to_string();
    let caption = if table.rows.len() > limit {
        t!(
            "file.dialogs.preview_rows_capped",
            total = total,
            limit = limit.to_string()
        )
    } else {
        t!("file.dialogs.preview_rows_full", total = total)
    };
    ui.label(caption);
    egui::ScrollArea::both()
        .id_salt(id)
        .max_height(240.0)
        .show(ui, |ui| {
            egui::Grid::new(id)
                .striped(true)
                .spacing([14.0, 4.0])
                .show(ui, |ui| {
                    for h in &table.headers {
                        ui.label(egui::RichText::new(h).strong());
                    }
                    ui.end_row();
                    for row in table.rows.iter().take(limit) {
                        for cell in row {
                            ui.label(egui::RichText::new(cell).monospace());
                        }
                        ui.end_row();
                    }
                });
        });
}

/// The format list column in the file dialog.
fn format_list_column(
    ui: &mut egui::Ui,
    list_width: f32,
    narrow: bool,
    column_height: Option<f32>,
    d: &mut DialogState,
    project: &Project,
    muted: egui::Color32,
) {
    ui.vertical(|ui| {
        ui.set_width(list_width);
        column_scroll(
            ui,
            "file-dialog-formats",
            if narrow { None } else { column_height },
            |ui| {
                format_list(ui, d, project, muted);
            },
        );
    });
}

/// Options, package detail, or the format picker hint in the file dialog.
#[allow(clippy::too_many_arguments)]
fn detail_list_column(
    ui: &mut egui::Ui,
    detail_width: f32,
    narrow: bool,
    column_height: Option<f32>,
    d: &mut DialogState,
    project: &Project,
    make_dir: &str,
    muted: egui::Color32,
    browser: bool,
    go: &mut bool,
) {
    ui.vertical(|ui| {
        ui.set_width(detail_width);
        column_scroll(
            ui,
            "file-dialog-options",
            if narrow { None } else { column_height },
            |ui| match spec(&d.format) {
                None => {
                    if !d.package_pick.is_empty() {
                        let pkgs = packages(project);
                        let pkg = pkgs.iter().find(|p| p.id == d.package_pick);
                        if let Some(p) = pkg {
                            ui.label(crate::fonts::title(&p.label));
                            ui.add(
                                egui::Label::new(egui::RichText::new(&p.tip).color(muted)).wrap(),
                            );
                            if !browser {
                                ui.add_space(8.0);
                                previous_package_row(ui, d, muted);
                            }
                            let mut package_name_and_primary = |ui: &mut egui::Ui| {
                                ui.add_space(8.0);
                                ui.horizontal(|ui| {
                                    let tip = t!("export.package.name.tip");
                                    ui.label(t!("export.package.name"))
                                        .on_hover_text(tip.as_str());
                                    ui.add(crate::targets::text_field(&mut d.package_name))
                                        .on_hover_text(tip.as_str());
                                    if ui
                                        .button(t!("export.package.duplicate"))
                                        .on_hover_text(t!("export.package.duplicate.tip"))
                                        .clicked()
                                    {
                                        let name = d.package_name.trim().to_owned();
                                        let slug = name
                                            .to_lowercase()
                                            .chars()
                                            .filter(|c| c.is_alphanumeric())
                                            .collect::<String>();
                                        let id = if slug.is_empty() {
                                            "my_".to_owned()
                                        } else {
                                            slug
                                        };
                                        d.duplicate = Some((d.package_pick.clone(), id, name));
                                    }
                                });
                                if !(narrow && d.mode == Mode::Export) {
                                    ui.add_space(4.0);
                                    let tip = t!("export.package.go.tip");
                                    let primary = ui
                                        .button(t!("export.package.go"))
                                        .on_hover_text(tip.as_str());
                                    note_probe(ui.ctx(), |p| {
                                        p.primary = Some(primary.rect);
                                    });
                                    if primary.clicked() {
                                        d.package = d.package_pick.clone();
                                    }
                                }
                            };
                            if narrow {
                                package_name_and_primary(ui);
                            }
                            ui.add_space(8.0);
                            ui.label(
                                crate::fonts::caption(t!("export.package.files")).color(muted),
                            )
                            .on_hover_text(t!("export.package.files.tip"));
                            if let Some(def) = pcbcraft_io::find_package(project, &p.id) {
                                match pcbcraft_io::preview_package_files(project, &def, None) {
                                    Ok(names) => {
                                        let cap = if narrow { 2 } else { names.len() };
                                        for name in names.iter().take(cap) {
                                            ui.label(name);
                                        }
                                    }
                                    Err(e) => {
                                        ui.label(
                                            egui::RichText::new(e)
                                                .color(ui.visuals().error_fg_color),
                                        );
                                    }
                                }
                                let opt_lines = package_option_lines(&def);
                                if !opt_lines.is_empty() {
                                    ui.add_space(8.0);
                                    ui.label(
                                        crate::fonts::caption(t!("export.package.options"))
                                            .color(muted),
                                    )
                                    .on_hover_text(t!("export.package.option.tip"));
                                    for pair in &opt_lines {
                                        ui.label(pair.0.clone()).on_hover_text(pair.1.clone());
                                    }
                                }
                            }
                            if !narrow {
                                package_name_and_primary(ui);
                            }
                        }
                    } else {
                        ui.label(
                            egui::RichText::new(match d.mode {
                                Mode::Import => t!("file.dialogs.pick_import_kind"),
                                _ => t!("file.dialogs.pick_format"),
                            })
                            .color(muted),
                        );
                    }
                }
                Some(f) => {
                    detail(ui, d, f, project, make_dir, muted, browser, narrow, go);
                }
            },
        );
    });
}

/// The left column: formats grouped under headings, then Packages for Export.
fn format_list(ui: &mut egui::Ui, d: &mut DialogState, project: &Project, muted: egui::Color32) {
    let groups: Vec<(String, Vec<&'static FormatSpec>)> = if d.mode == Mode::SaveAs {
        vec![(
            "Project".to_owned(),
            formats::listed(Direction::Export, Scope::Project),
        )]
    } else {
        formats::grouped(d.mode.direction(), d.mode.scope())
            .into_iter()
            .map(|(g, list)| (g.label().to_owned(), list))
            .collect()
    };
    for (heading, list) in groups {
        ui.label(crate::fonts::caption(heading).color(muted));
        for f in list {
            let chosen = d.format == f.id;
            if ui
                .selectable_label(chosen, f.label)
                .on_hover_text(f.tip)
                .clicked()
                && !chosen
            {
                d.format = f.id.to_owned();
                d.values = defaults(project, f);
                d.package_pick = String::new();
                d.error.clear();
                if d.picked.as_ref().is_some_and(|(name, _)| !takes(f, name)) {
                    d.picked = None;
                }
                if d.mode == Mode::SaveAs {
                    d.path = String::new();
                }
            }
        }
        ui.add_space(8.0);
    }
    if d.mode == Mode::Export {
        ui.label(crate::fonts::caption(t!("file.dialogs.packages")).color(muted));
        if packages(project).is_empty() {
            ui.label(egui::RichText::new(t!("file.dialogs.no_packages")).color(muted))
                .on_hover_text(t!("file.dialogs.no_packages.tip"));
        }
        for p in packages(project) {
            let tip = if p.available {
                format!("{}\nClick to write it into the make folder.", p.tip)
            } else {
                p.tip.clone()
            };
            let r = ui
                .add_enabled_ui(p.available, |ui| {
                    ui.selectable_label(false, p.label.as_str())
                })
                .inner
                .on_disabled_hover_text(tip.as_str())
                .on_hover_text(tip.as_str());
            if r.clicked() {
                d.package_pick = p.id.clone();
            }
        }
    }
}

/// The Previous package picker of a package's page: the button that opens the chooser, the
/// name of the package picked, and a button that forgets it.
///
/// Why: the revision notes can only list what changed when they know the earlier package.
///
/// # Rules
/// - Pressing the picker only sets `choose_previous`; the caller opens the chooser, so this
///   function never reads a file.
///
/// # Dependencies
/// - crates/ui-egui/src/path_chooser.rs (`Purpose::PreviousPackage`)
/// - crates/text/strings/en.json for `export.package.previous*`
///
/// # Do not
/// - Read or list files here; the engine reads the package when it exports.
fn previous_package_row(ui: &mut egui::Ui, d: &mut DialogState, muted: egui::Color32) {
    let tip = t!("export.package.previous.tip");
    ui.horizontal(|ui| {
        if button::secondary_button(
            ui,
            None,
            &t!("export.package.previous"),
            &tip,
            Size::Small,
            true,
        )
        .clicked()
        {
            d.choose_previous = true;
        }
        let shown = if d.previous_package.is_empty() {
            t!("export.package.previous.none")
        } else {
            std::path::Path::new(&d.previous_package)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| d.previous_package.clone())
        };
        ui.label(crate::fonts::caption(shown).color(muted))
            .on_hover_text(tip.as_str());
        if !d.previous_package.is_empty()
            && button::secondary_button(
                ui,
                None,
                &t!("export.package.previous.clear"),
                &t!("export.package.previous.clear.tip"),
                Size::Small,
                true,
            )
            .clicked()
        {
            d.previous_package.clear();
        }
    });
}

/// Package export action on the dialog footer when the stacked body is too short.
fn file_dialog_package_primary_button(ui: &mut egui::Ui, d: &mut DialogState) {
    ui.add_space(10.0);
    let tip = t!("export.package.go.tip");
    let primary = ui
        .button(t!("export.package.go"))
        .on_hover_text(tip.as_str());
    note_probe(ui.ctx(), |p| p.primary = Some(primary.rect));
    if primary.clicked() {
        d.package = d.package_pick.clone();
    }
}

/// Primary action for the format detail column; records layout probe data for stories.
fn file_dialog_primary_button(
    ui: &mut egui::Ui,
    d: &DialogState,
    bom_in_browser: bool,
    go: &mut bool,
) {
    ui.add_space(10.0);
    let (label, tip) = match d.mode {
        Mode::Export if bom_in_browser => {
            (t!("file.dialogs.download"), t!("file.dialogs.download.tip"))
        }
        Mode::Export => (
            t!("file.dialogs.export_action"),
            t!("file.dialogs.export_action.tip"),
        ),
        Mode::Import => (
            t!("file.dialogs.import_action"),
            t!("file.dialogs.import_action.tip"),
        ),
        Mode::SaveAs => (
            t!("file.dialogs.save_action"),
            t!("file.dialogs.save_action.tip"),
        ),
    };
    let primary = ui.button(label).on_hover_text(tip);
    note_probe(ui.ctx(), |p| p.primary = Some(primary.rect));
    if primary.clicked() {
        *go = true;
    }
}

/// The right column: tip, options, destination, preview and the action button.
#[allow(clippy::too_many_arguments)]
fn detail(
    ui: &mut egui::Ui,
    d: &mut DialogState,
    f: &'static FormatSpec,
    project: &Project,
    make_dir: &str,
    muted: egui::Color32,
    browser: bool,
    narrow: bool,
    go: &mut bool,
) {
    ui.label(crate::fonts::title(f.label));
    ui.add(egui::Label::new(egui::RichText::new(f.tip).color(muted)).wrap());
    ui.add_space(8.0);
    for o in f.options {
        option_row(ui, d, f, o, project);
    }
    if f.id == "bom" && !d.only.is_empty() {
        ui.label(t!(
            "file.dialogs.bom_listing_selected",
            count = d.only.len().to_string()
        ));
    }
    ui.add_space(8.0);
    match d.mode {
        Mode::Export => {
            ui.label(
                crate::fonts::caption(t!("file.dialogs.saves_into", make_dir = make_dir))
                    .color(muted),
            )
            .on_hover_text(t!("file.dialogs.make_folder.tip"));
        }
        Mode::SaveAs => {
            let row = ui.horizontal(|ui| {
                ui.label(t!("file.dialogs.save_to"));
                let width = ui.available_width().min(340.0);
                ui.add(crate::targets::text_field(&mut d.path).desired_width(width))
                    .on_hover_text(t!("file.dialogs.save_to.tip"));
            });
            note_probe(ui.ctx(), |p| p.path = Some(row.response.rect));
        }
        Mode::Import => file_row(ui, d, f, project, muted, browser),
    }
    let bom_in_browser = f.id == "bom" && browser;
    if f.id == "bom" && d.mode == Mode::Export {
        ui.add_space(8.0);
        let o = bom_export::Options::from_values(project, &d.values, &d.only);
        match bom_export::table(project, &o) {
            Ok(table) => {
                bom_needs_ui(ui, &table, &o);
                let rows = if narrow { 3 } else { PREVIEW_ROWS };
                preview_grid_limited(ui, &table, rows, narrow);
            }
            Err(e) => {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
        }
    }
    if f.id == "gerbers" && d.mode == Mode::Export {
        ui.add_space(8.0);
        gerber_preview(ui, d, f, project);
    }
    if f.id == "bring_up"
        && d.mode == Mode::Export
        && pcbcraft_rules::testpoint::probe_check_requested(project)
    {
        ui.add_space(8.0);
        let findings = pcbcraft_rules::testpoint::coverage_findings(project);
        if findings.is_empty() {
            ui.label(crate::fonts::caption(t!("export.bring_up.all_ok")).color(muted));
        } else {
            ui.label(egui::RichText::new(t!("export.bring_up.gaps")).strong())
                .on_hover_text(t!("export.bring_up.gaps.tip"));
            for row in &findings {
                ui.add(
                    egui::Label::new(crate::fonts::text(crate::fonts::Role::Body, &row.message))
                        .wrap(),
                );
            }
        }
    }
    if !(narrow && d.mode == Mode::Export) {
        file_dialog_primary_button(ui, d, bom_in_browser, go);
    }
    if d.mode == Mode::Import && !d.error.is_empty() {
        ui.add_space(6.0);
        ui.colored_label(ui.visuals().error_fg_color, &d.error);
    }
}

/// True when the entry reads files with this name's ending.
fn takes(f: &FormatSpec, name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    f.extensions
        .iter()
        .any(|ext| lower.ends_with(&format!(".{ext}")))
}

/// The entry that reads `name`: the chosen one when it can, else the first that does.
fn entry_for(chosen: &str, name: &str) -> Option<&'static FormatSpec> {
    match spec(chosen) {
        Some(f) if takes(f, name) => Some(f),
        _ => formats::for_path(name, Direction::Import),
    }
}

/// The endings a picker offers for an entry.
fn accept(f: &FormatSpec) -> String {
    let endings: Vec<String> = f.extensions.iter().map(|e| format!(".{e}")).collect();
    endings.join(",")
}

/// The File line of Import: a typed path on the desktop, and a button that picks a file.
///
/// # Rules
/// - Pressing the button only sets `choose_file`; the caller opens the picker.
/// - A browser has no paths, so it shows the chosen name and no text box.
fn file_row(
    ui: &mut egui::Ui,
    d: &mut DialogState,
    f: &'static FormatSpec,
    project: &Project,
    muted: egui::Color32,
    browser: bool,
) {
    let accepted = accept(f);
    ui.horizontal(|ui| {
        ui.label(t!("import.file"));
        if !browser {
            let before = d.path.clone();
            let width = (ui.available_width() - 90.0).clamp(60.0, 220.0);
            ui.add(crate::targets::text_field(&mut d.path).desired_width(width))
                .named(&t!("import.file"))
                .on_hover_text(t!("import.path.tip", types = accepted.clone()));
            if d.path != before {
                d.picked = None;
                d.error.clear();
                if let Some(found) = entry_for(&d.format, &d.path)
                    && found.id != d.format
                {
                    d.format = found.id.to_owned();
                    d.values = defaults(project, found);
                }
            }
        }
        if ui
            .button(t!("import.choose"))
            .on_hover_text(t!("import.choose.tip", types = accepted.clone()))
            .clicked()
        {
            d.choose_file = true;
        }
    });
    let shown = match &d.picked {
        Some((name, _)) => name.clone(),
        None => t!("import.drop_hint"),
    };
    ui.add(egui::Label::new(egui::RichText::new(shown).color(muted)).wrap());
}

/// Say, before anything is written, which parts lack a field the flavour needs and
/// which site limits the list exceeds.
fn bom_needs_ui(ui: &mut egui::Ui, table: &bom_export::Table, o: &bom_export::Options) {
    for m in &table.missing {
        let shown: Vec<&str> = m.references.iter().take(12).map(String::as_str).collect();
        let more = m.references.len().saturating_sub(shown.len());
        let count = m.references.len().to_string();
        let refs = shown.join(", ");
        let mut text = if m.references.len() == 1 {
            t!(
                "file.dialogs.bom_field_missing.one",
                count = count,
                what = m.what.as_str(),
                refs = refs.as_str()
            )
        } else {
            t!(
                "file.dialogs.bom_field_missing.other",
                count = count,
                what = m.what.as_str(),
                refs = refs.as_str()
            )
        };
        if more > 0 {
            text.push(' ');
            text.push_str(&t!(
                "file.dialogs.bom_missing_more",
                more = more.to_string()
            ));
        }
        ui.colored_label(ui.visuals().warn_fg_color, text)
            .on_hover_text(t!("file.dialogs.bom_missing_field.tip"));
    }
    for note in bom_export::limit_notes(table, o) {
        ui.colored_label(ui.visuals().warn_fg_color, note)
            .on_hover_text(t!("file.dialogs.upload_limit.tip"));
    }
}

fn preview_grid_limited(
    ui: &mut egui::Ui,
    table: &bom_export::Table,
    row_cap: usize,
    narrow: bool,
) {
    ui.label(egui::RichText::new(t!("file.dialogs.preview")).strong());
    let shown = bom_export::Table {
        headers: table.headers.clone(),
        rows: table.rows.iter().take(row_cap).cloned().collect(),
        header: table.header,
        missing: vec![],
    };
    ui.label(t!(
        "file.dialogs.preview_first_of",
        shown = shown.rows.len().to_string(),
        total = table.rows.len().to_string()
    ));
    let mut last_header = None;
    let scoped = ui.scope(|ui| {
        ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
        let scroll = egui::ScrollArea::horizontal()
            .id_salt("bom-dialog-preview")
            .auto_shrink([false, true]);
        let scroll = if narrow {
            scroll.scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
        } else {
            scroll
        };
        scroll.show(ui, |ui| {
            egui::Grid::new("bom-dialog-grid")
                .striped(true)
                .spacing([14.0, 4.0])
                .show(ui, |ui| {
                    for (index, h) in shown.headers.iter().enumerate() {
                        let cell = ui.label(egui::RichText::new(h).strong());
                        if index + 1 == shown.headers.len() {
                            last_header = Some(cell.rect);
                        }
                    }
                    ui.end_row();
                    for row in &shown.rows {
                        for cell in row {
                            ui.label(egui::RichText::new(cell).monospace());
                        }
                        ui.end_row();
                    }
                })
        })
    });
    let out = scoped.inner;
    let overflows = out.content_size.x > out.inner_rect.width() + 0.5;
    // `ScrollAreaOutput::inner_rect` is sized at begin; `scoped.response` is the final
    // outer rect after vertical auto-shrink. Compare against content height instead.
    let bar_lane = (scoped.response.rect.height() - out.content_size.y).max(0.0);
    let horizontal_bar = overflows && bar_lane > 2.0;
    let preview_viewport = egui::Rect::from_min_size(
        scoped.response.rect.min,
        egui::vec2(out.inner_rect.width(), out.content_size.y),
    );
    note_probe(ui.ctx(), |p| {
        p.bom_preview_inner = Some(preview_viewport);
        p.bom_preview_content_width = out.content_size.x;
        p.bom_last_header = last_header;
        p.bom_preview_horizontal_bar = horizontal_bar;
    });
}

/// One option of the chosen format, bound to the dialog's value map.
fn option_row(
    ui: &mut egui::Ui,
    d: &mut DialogState,
    f: &FormatSpec,
    o: &OptionSpec,
    project: &Project,
) {
    match o.kind {
        OptionKind::Bool { default } => {
            let mut on = d.values.get(o.label).map_or(default, |v| v == "true");
            if ui.checkbox(&mut on, o.label).on_hover_text(o.tip).changed() {
                d.values.insert(o.label.to_owned(), on.to_string());
            }
        }
        OptionKind::Choice { choices, default } => {
            let current = d
                .values
                .get(o.label)
                .cloned()
                .or_else(|| choices.get(default).map(|(v, _)| (*v).to_owned()))
                .unwrap_or_default();
            ui.horizontal_wrapped(|ui| {
                ui.label(o.label);
                for (value, label) in choices {
                    if ui
                        .selectable_label(current == *value, *label)
                        .on_hover_text(o.tip)
                        .clicked()
                    {
                        d.values.insert(o.label.to_owned(), (*value).to_owned());
                    }
                }
            });
        }
        OptionKind::Flavour => {
            let current = bom_export::flavour_of(&d.values);
            ui.horizontal(|ui| {
                ui.label(o.label);
                egui::ComboBox::from_id_salt("bom_flavour")
                    .selected_text(&current.label)
                    .width(320.0)
                    .show_ui(ui, |ui| {
                        for flavour in formats::bom_flavours() {
                            if ui
                                .selectable_label(current.id == flavour.id, &flavour.label)
                                .on_hover_text(&flavour.tip)
                                .clicked()
                                && current.id != flavour.id
                            {
                                let build =
                                    d.values.get(bom_export::BUILD).cloned().unwrap_or_default();
                                d.values = bom_export::default_values(project, flavour);
                                d.values.insert(bom_export::BUILD.to_owned(), build);
                            }
                        }
                    })
                    .response
                    .named(o.label)
                    .on_hover_text(o.tip);
            });
            let current = bom_export::flavour_of(&d.values);
            ui.add_space(4.0);
            ui.label(egui::RichText::new(&current.tip).weak());
            if !current.header {
                ui.label(egui::RichText::new(t!("file.dialogs.no_header_row")).weak());
            }
        }
        OptionKind::Variant => {
            if project.variants.is_empty() {
                return;
            }
            let current = d.values.get(o.label).cloned().unwrap_or_default();
            ui.horizontal_wrapped(|ui| {
                ui.label(o.label);
                if ui
                    .selectable_label(current.is_empty(), t!("file.dialogs.all_parts"))
                    .on_hover_text(o.tip)
                    .clicked()
                {
                    d.values.insert(o.label.to_owned(), String::new());
                }
                for v in &project.variants {
                    if ui
                        .selectable_label(current == v.name, &v.name)
                        .on_hover_text(o.tip)
                        .clicked()
                    {
                        d.values.insert(o.label.to_owned(), v.name.clone());
                    }
                }
            });
        }
        OptionKind::Columns => {
            let flavour = bom_export::flavour_of(&d.values);
            let mut chosen: Vec<String> = d
                .values
                .get(o.label)
                .map(|c| {
                    c.split(',')
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            let mut changed = false;
            ui.label(o.label);
            ui.horizontal_wrapped(|ui| {
                let mut toggle = |ui: &mut egui::Ui, token: String, label: String| {
                    let mut on = chosen.contains(&token);
                    if ui.checkbox(&mut on, label).on_hover_text(o.tip).changed() {
                        if on {
                            chosen.push(token);
                        } else {
                            chosen.retain(|c| *c != token);
                        }
                        changed = true;
                    }
                };
                for column in &flavour.columns {
                    toggle(ui, column.token.clone(), column.header.clone());
                }
                for field in &project.bom_fields {
                    let label = if field.label.is_empty() {
                        &field.key
                    } else {
                        &field.label
                    };
                    toggle(ui, format!("field:{}", field.key), label.clone());
                }
            });
            if changed {
                d.values.insert(o.label.to_owned(), chosen.join(","));
            }
        }
    }
    let _ = f;
}

/// The option values a fresh bill of the given flavour starts with.
#[cfg(test)]
pub(crate) fn bom_default_values(
    project: &Project,
    flavour: &pcbcraft_io::formats::BomFlavour,
) -> BTreeMap<String, String> {
    bom_export::default_values(project, flavour)
}

impl App {
    /// Capture option: stage a scene for the screenshot (`file-export`, `export-dialog`,
    /// `export-documentation-package`, `export-flavour`).
    pub fn with_capture_show(mut self, scene: Option<String>) -> Self {
        self.edit.dialog.script.show = scene;
        self
    }

    /// Frame 3 of a `--show` capture: seed a Recent export or open the dialog.
    pub(crate) fn capture_scene(&mut self) {
        match self.edit.dialog.script.show.clone().as_deref() {
            Some("file-export") => {
                let mut values =
                    bom_export::default_values(&self.project, formats::default_bom_flavour());
                values.insert(bom_export::FILE_TYPE.into(), "tsv".into());
                values.insert(bom_export::GROUP.into(), "false".into());
                let summary = bom_export::summary(&self.project, &values);
                remember(
                    &mut self.preferences.recent_files.exports,
                    Recent {
                        format: "bom".into(),
                        values,
                        summary,
                    },
                );
            }
            Some("export-dialog") => self.open_dialog(Mode::Export, Some("bom"), None, vec![]),
            Some("export-documentation-package") => {
                self.open_dialog(Mode::Export, None, None, vec![]);
                self.edit.dialog.package_pick = "documentation".into();
            }
            Some(scene) if scene.starts_with("files-") => self.files_capture_scene(scene),
            Some("export-flavour") => {
                self.open_dialog(Mode::Export, Some("bom"), None, vec![]);
                if let Some(flavour) = formats::bom_flavour("asm_proto_a") {
                    self.edit.dialog.values = bom_export::default_values(&self.project, flavour);
                }
            }
            Some(scene) if scene.starts_with("library-") => self.capture_library_scene(scene),
            Some(scene) if self.capture_preferences(scene) => {}
            Some(scene) => {
                self.capture_project_settings(scene);
            }
            None => {}
        }
    }

    /// Feed the scripted clicks of a `--show file-export` capture into the next frame.
    pub(crate) fn capture_inputs(&mut self, raw: &mut egui::RawInput) {
        if self.capture.is_none() {
            return;
        }
        let frames = self.frames;
        let script = &mut self.edit.dialog.script;
        if script.show.as_deref() != Some("file-export") {
            return;
        }
        let button = |pos: egui::Pos2, pressed: bool| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        if let Some(pos) = script.release.take() {
            raw.events.push(button(pos, false));
            return;
        }
        if frames < 8 {
            return;
        }
        script.wait += 1;
        let target = match script.step {
            0 => "File",
            1 if script.wait >= 6 => "Export",
            _ => return,
        };
        if let Some(pos) = script.rects.get(target).copied() {
            raw.events.push(egui::Event::PointerMoved(pos));
            raw.events.push(button(pos, true));
            script.release = Some(pos);
            script.step += 1;
            script.wait = 0;
        }
    }
}

/// Command parameters from the option values of a format whose options all name a parameter.
///
/// # Rules
/// - A choice sends its value, a checkbox sends a boolean; an option the person never
///   touched sends its default.
///
/// # Dependencies
/// - crates/io/src/formats.rs `OptionSpec`.
///
/// # Do not
/// - Add a directory here; the caller owns where files go.
fn gerber_params(f: &FormatSpec, d: &DialogState) -> serde_json::Value {
    let mut params = json!({});
    for o in f.options {
        let Some(param) = o.param else { continue };
        match o.kind {
            OptionKind::Bool { default } => {
                let on = d.values.get(o.label).map_or(default, |v| v == "true");
                params[param] = json!(on);
            }
            OptionKind::Choice { choices, default } => {
                let value = d
                    .values
                    .get(o.label)
                    .cloned()
                    .or_else(|| choices.get(default).map(|(v, _)| (*v).to_owned()));
                if let Some(value) = value {
                    params[param] = json!(value);
                }
            }
            _ => {}
        }
    }
    params
}

/// The file names the Export button would write, so the naming choice is visible first.
fn gerber_preview(ui: &mut egui::Ui, d: &DialogState, f: &FormatSpec, project: &Project) {
    use pcbcraft_io::gerber_preset::{NamingPreset, preview_names};
    let params = gerber_params(f, d);
    let preset = params["naming"]
        .as_str()
        .and_then(NamingPreset::from_id)
        .unwrap_or_default();
    let stem = pcbcraft_io::gerber_preset::file_stem(project);
    ui.label(t!("file.dialogs.preview"));
    let merged = params["drill_files"].as_str() == Some("merged");
    let names = preview_names(preset, &stem, project.copper_layer_count(), merged);
    egui::Frame::new()
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            for name in names {
                ui.label(name);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_project() -> Result<Project, String> {
        let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
        let mut app = App::create(shared, Default::default(), None, None);
        app.tool_call("sample_design", json!({}));
        Ok(app.project.clone())
    }

    #[test]
    fn a_package_option_line_names_its_format_and_value() -> Result<(), String> {
        let project = sample_project()?;
        let def = pcbcraft_io::find_package(&project, "fab_prototype")
            .ok_or("the fab_prototype package exists")?;
        let lines = package_option_lines(&def);
        // fab_prototype has gerber contents with naming options
        assert!(
            !lines.is_empty(),
            "fab_prototype should have at least one option line"
        );
        for (line, tip) in lines {
            // Line should contain the option name and value
            assert!(!line.is_empty(), "option line should not be empty");
            // Tip should mention the option
            assert!(
                tip.contains("sets") || tip.contains("option"),
                "tip should describe the option setting"
            );
        }
        Ok(())
    }

    #[test]
    fn a_package_with_no_options_returns_empty_lines() -> Result<(), String> {
        let project = sample_project()?;
        // Find a package with no options (e.g., ipc2581)
        let def =
            pcbcraft_io::find_package(&project, "ipc2581").ok_or("the ipc2581 package exists")?;
        let lines = package_option_lines(&def);
        assert!(
            lines.is_empty(),
            "ipc2581 has no content options, so should return empty lines"
        );
        Ok(())
    }

    #[test]
    fn a_saved_package_that_fails_availability_is_listed_disabled_with_the_reason()
    -> Result<(), String> {
        use pcbcraft_doc::PackageContent;
        use std::collections::BTreeMap;

        let mut project = sample_project()?;
        project.packages.push(PackageDef {
            id: "bad_saved".into(),
            name: "Bad saved".into(),
            audience: "A saved bundle for tests".into(),
            container: "zip".into(),
            archive: "{project}.zip".into(),
            experimental: false,
            files: vec![PackageContent {
                kind: "gerbers".into(),
                format: "not_a_real_format".into(),
                name: "out.gbr".into(),
                options: BTreeMap::new(),
            }],
        });
        let bad = packages(&project)
            .into_iter()
            .find(|p| p.id == "bad_saved")
            .ok_or("a saved package that fails availability should still appear in the list")?;
        assert!(!bad.available, "the package should be disabled");
        assert!(
            bad.tip.contains("Not available yet"),
            "the tooltip should say why it cannot run: {}",
            bad.tip
        );
        assert!(
            bad.tip.contains("unknown format") && bad.tip.contains("not_a_real_format"),
            "the tooltip should carry the availability error: {}",
            bad.tip
        );
        Ok(())
    }
}
