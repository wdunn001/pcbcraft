//! Workspaces: one contract per work area (Files, Library, Schematic,
//! Layout, Manufacture) that says what each region of the window holds.
//!
//! Context: issue #795, epic #758. The shell (menu bar, tab row, status bar)
//! is fixed; everything between is a region the workspace fills: toolbar,
//! left and bottom region tabs (the right aside is still drawn by
//! `App::inspector`; moving it here is a follow-up), and the center. What is right for the
//! Schematic is not right for the Layout, so each workspace declares its own
//! region tabs and its default [`RegionLayout`].
//!
//! Local rules: other branches plug in by adding a body arm for their region
//! tab id (`layers_tree.rs` under `"layers"`, `library_dock_body` under
//! `"library"`); they never edit the shell. A user's layout is stored per
//! workspace in Preferences and View > Reset layout restores the defaults.

use super::*;
use serde::{Deserialize, Serialize};

/// One tab of a region: a stable id and its words.
#[derive(Clone, Copy)]
pub(crate) struct RegionTab {
    pub(crate) id: &'static str,
    pub(crate) label: fn() -> String,
    pub(crate) tip: fn() -> String,
    /// Small icon before the label, when the tab has one.
    pub(crate) icon: Option<crate::ui_kit::icons::Icon>,
}

/// What the user chose for the regions of one workspace.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct RegionLayout {
    /// Id of the showing left tab.
    pub(crate) left_tab: String,
    /// Id of the showing bottom tab.
    pub(crate) bottom_tab: String,
    /// True when the bottom sheet body is open, false for its tab strip only.
    pub(crate) bottom_open: bool,
    /// Layout workspace only: the center shows the 3D view instead of the 2D board.
    #[serde(default)]
    pub(crate) view_3d: bool,
    /// Layout workspace only: look at the bottom side of the board in 2D.
    #[serde(default)]
    pub(crate) bottom_side: bool,
}

impl RegionLayout {
    fn new(left: &str, bottom: &str) -> Self {
        Self {
            left_tab: left.to_owned(),
            bottom_tab: bottom.to_owned(),
            bottom_open: false,
            view_3d: false,
            bottom_side: false,
        }
    }
}

/// The contract of a work area.
///
/// # Rules
/// - `left_tabs` and `bottom_tabs` list the region tabs in order; the first is the default.
/// - `left_body` draws the tab with that id and ignores ids it does not list.
/// - `center` draws everything between the toolbar and the bottom sheet.
///
/// # Implementations
/// - `crates/ui-egui/src/workspace.rs` holds `FilesWorkspace`, `LibraryWorkspace`, `SchematicWorkspace`,
///   `LayoutWorkspace`, `AnalyzeWorkspace` and `ManufactureWorkspace`.
///
/// # Do not
/// Put document logic here; call `App` methods.
pub(crate) trait Workspace: Sync {
    /// Stable key for Preferences.
    fn id(&self) -> &'static str;
    fn toolbar(&self, app: &mut App, ui: &mut egui::Ui);
    fn left_tabs(&self) -> &'static [RegionTab];
    fn bottom_tabs(&self) -> &'static [RegionTab] {
        &BOTTOM_TABS
    }
    fn left_body(&self, app: &mut App, tab: &str, ui: &mut egui::Ui);
    fn center(&self, app: &mut App, ui: &mut egui::Ui);
    fn default_layout(&self) -> RegionLayout;
}

const BOTTOM_TABS: [RegionTab; 5] = [
    RegionTab {
        id: "findings",
        label: || t!("sheet.tab_findings"),
        tip: || t!("sheet.tab_findings.tip"),
        icon: None,
    },
    RegionTab {
        id: "output",
        label: || t!("sheet.tab_output"),
        tip: || t!("sheet.tab_output.tip"),
        icon: None,
    },
    RegionTab {
        id: "console",
        label: || t!("sheet.tab_console"),
        tip: || t!("sheet.tab_console.tip"),
        icon: None,
    },
    RegionTab {
        id: "parts",
        label: || t!("sheet.tab_parts"),
        tip: || t!("sheet.tab_parts.tip"),
        icon: None,
    },
    RegionTab {
        id: "simulation",
        label: || t!("sheet.tab_simulation"),
        tip: || t!("sheet.tab_simulation.tip"),
        icon: None,
    },
];
const LAYERS_TAB: RegionTab = RegionTab {
    id: "layers",
    label: || t!("library.browser.tab_layers"),
    tip: || t!("library.browser.tab_layers.tip"),
    icon: None,
};
const LIBRARY_TAB: RegionTab = RegionTab {
    id: "library",
    label: || t!("library.browser.tab_library"),
    tip: || t!("library.browser.tab_library.tip"),
    icon: None,
};
const DRAWING_TABS: [RegionTab; 2] = [LAYERS_TAB, LIBRARY_TAB];
/// The Files page's own tabs: the project files tree, then its history.
const FILES_TABS: [RegionTab; 2] = [
    RegionTab {
        id: "files",
        label: || t!("files.tab.files"),
        tip: || t!("files.tab.files.tip"),
        icon: None,
    },
    RegionTab {
        id: "history",
        label: || t!("files.tab.history"),
        tip: || t!("files.tab.history.tip"),
        icon: None,
    },
];
/// The Library page's own tabs: the part browser, then the machine library.
const PARTS_TAB: RegionTab = RegionTab {
    id: "library",
    label: || t!("libws.view.parts"),
    tip: || t!("libws.view.parts.tip"),
    icon: Some(crate::ui_kit::icons::CHIP),
};
const LIBRARY_MACHINES_TAB: RegionTab = RegionTab {
    id: "machines",
    label: || t!("libws.view.machines"),
    tip: || t!("libws.view.machines.tip"),
    icon: Some(crate::ui_kit::icons::GEAR),
};
const LIBRARY_PAGE_TABS: [RegionTab; 2] = [PARTS_TAB, LIBRARY_MACHINES_TAB];
const ANALYZE_TABS: [RegionTab; 1] = [RegionTab {
    id: "analyses",
    label: || t!("analyze.aside.title"),
    tip: || t!("analyze.aside.title.tip"),
    icon: None,
}];
const MANUFACTURE_TABS: [RegionTab; 2] = [
    RegionTab {
        id: "outputs",
        label: || t!("workspace.tab_outputs"),
        tip: || t!("workspace.tab_outputs.tip"),
        icon: None,
    },
    RegionTab {
        id: "machines",
        label: || t!("workspace.tab_machines"),
        tip: || t!("workspace.tab_machines.tip"),
        icon: None,
    },
];

/// Left bodies shared by the drawing workspaces.
fn drawing_left(app: &mut App, tab: &str, ui: &mut egui::Ui) {
    match tab {
        "layers" => app.left_layers_tab(ui),
        "library" => app.left_library_tab(ui),
        _ => {}
    }
}

/// Files: project overview.
pub(crate) struct FilesWorkspace;
/// Library: read, compare and edit parts.
pub(crate) struct LibraryWorkspace;
/// Schematic: the sheet.
pub(crate) struct SchematicWorkspace;
/// Layout: the board, in 2D or 3D.
pub(crate) struct LayoutWorkspace;
/// Manufacture: outputs and machines.
pub(crate) struct ManufactureWorkspace;
/// Analyze: checks, signal and power analysis, instruments and rules.
pub(crate) struct AnalyzeWorkspace;

impl Workspace for FilesWorkspace {
    // Contract: this file, `Workspace`.
    fn id(&self) -> &'static str {
        "files"
    }
    fn toolbar(&self, app: &mut App, ui: &mut egui::Ui) {
        app.files_toolbar(ui);
    }
    fn left_tabs(&self) -> &'static [RegionTab] {
        &FILES_TABS
    }
    fn left_body(&self, app: &mut App, tab: &str, ui: &mut egui::Ui) {
        match tab {
            "history" => app.files_history(ui),
            _ => app.files_tree(ui),
        }
    }
    fn center(&self, app: &mut App, ui: &mut egui::Ui) {
        app.files_center(ui);
    }
    fn default_layout(&self) -> RegionLayout {
        RegionLayout::new("files", "findings")
    }
}

impl Workspace for LibraryWorkspace {
    // Contract: this file, `Workspace`. The left region is the Library browser, reused; the
    // centre is the page of the showing part; the right aside is drawn by `App::inspector`.
    fn id(&self) -> &'static str {
        "library"
    }
    fn toolbar(&self, app: &mut App, ui: &mut egui::Ui) {
        app.library_toolbar(ui);
    }
    fn left_tabs(&self) -> &'static [RegionTab] {
        &LIBRARY_PAGE_TABS
    }
    fn left_body(&self, app: &mut App, tab: &str, ui: &mut egui::Ui) {
        match tab {
            "machines" => app.library_machines_left(ui),
            _ => drawing_left(app, tab, ui),
        }
    }
    fn center(&self, app: &mut App, ui: &mut egui::Ui) {
        app.library_center(ui);
    }
    fn default_layout(&self) -> RegionLayout {
        RegionLayout::new("library", "findings")
    }
}

impl Workspace for SchematicWorkspace {
    // Contract: this file, `Workspace`.
    fn id(&self) -> &'static str {
        "schematic"
    }
    fn toolbar(&self, app: &mut App, ui: &mut egui::Ui) {
        app.tool_strip(ui);
    }
    fn left_tabs(&self) -> &'static [RegionTab] {
        &DRAWING_TABS
    }
    fn left_body(&self, app: &mut App, tab: &str, ui: &mut egui::Ui) {
        drawing_left(app, tab, ui);
    }
    fn center(&self, app: &mut App, ui: &mut egui::Ui) {
        app.canvas(ui);
    }
    fn default_layout(&self) -> RegionLayout {
        RegionLayout::new("layers", "findings")
    }
}

impl Workspace for LayoutWorkspace {
    // Contract: this file, `Workspace`. Both the 2D board and the 3D view live
    // here; `App::tab` is `Tab::Pcb` for 2D and `Tab::Board3d` for 3D.
    fn id(&self) -> &'static str {
        "layout"
    }
    fn toolbar(&self, app: &mut App, ui: &mut egui::Ui) {
        if app.tab == Tab::Board3d {
            app.view3d_controls(ui);
        } else {
            app.tool_strip(ui);
        }
    }
    fn left_tabs(&self) -> &'static [RegionTab] {
        &DRAWING_TABS
    }
    fn left_body(&self, app: &mut App, tab: &str, ui: &mut egui::Ui) {
        drawing_left(app, tab, ui);
    }
    fn center(&self, app: &mut App, ui: &mut egui::Ui) {
        let rect = ui.available_rect_before_wrap();
        if app.tab == Tab::Board3d {
            app.board3d_tab(ui);
        } else {
            app.canvas(ui);
        }
        app.layout_view_toggles(ui.ctx(), rect);
    }
    fn default_layout(&self) -> RegionLayout {
        RegionLayout::new("layers", "findings")
    }
}

impl Workspace for ManufactureWorkspace {
    // Contract: this file, `Workspace`.
    fn id(&self) -> &'static str {
        "manufacture"
    }
    fn toolbar(&self, _app: &mut App, _ui: &mut egui::Ui) {}
    fn left_tabs(&self) -> &'static [RegionTab] {
        &MANUFACTURE_TABS
    }
    fn left_body(&self, app: &mut App, tab: &str, ui: &mut egui::Ui) {
        match tab {
            "outputs" => {
                ui.label(egui::RichText::new(t!("workspace.outputs_hint")).color(app.muted()));
                app.bom_outputs_ui(ui);
                app.placement_outputs_ui(ui);
                app.plugins_outputs_ui(ui);
                app.fiber_laser_outputs_ui(ui);
            }
            "machines" => app.machines_left(ui),
            _ => {}
        }
    }
    fn center(&self, app: &mut App, ui: &mut egui::Ui) {
        let machines = app.region().left_tab == "machines";
        egui::ScrollArea::vertical().show(ui, |ui| {
            App::margined(ui, |ui| {
                if machines && app.machine_view(ui) {
                    return;
                }
                app.drill_table_section(ui);
                app.artifact_outputs_section(ui);
                if app.browser {
                    return;
                }
                ui.add_space(12.0);
                let theme = plot_viewer::Theme {
                    surface: app.surface(),
                    muted: app.muted(),
                    accent: app.accent(),
                };
                plot_viewer::ui(
                    &mut app.plot_viewer,
                    ui,
                    theme,
                    &app.catalog,
                    &mut app.message,
                    app.make_dir.trim(),
                );
            });
        });
    }
    fn default_layout(&self) -> RegionLayout {
        RegionLayout::new("outputs", "output")
    }
}

impl Workspace for AnalyzeWorkspace {
    // Contract: this file, `Workspace`. The left region lists the analyses, the centre is the page
    // of the picked one, and the right aside is drawn by `App::inspector`.
    fn id(&self) -> &'static str {
        "analyze"
    }
    fn toolbar(&self, app: &mut App, ui: &mut egui::Ui) {
        app.analyze_toolbar(ui);
    }
    fn left_tabs(&self) -> &'static [RegionTab] {
        &ANALYZE_TABS
    }
    fn left_body(&self, app: &mut App, tab: &str, ui: &mut egui::Ui) {
        if tab == "analyses" {
            app.analyze_left(ui);
        }
    }
    fn center(&self, app: &mut App, ui: &mut egui::Ui) {
        app.analyze_center(ui);
    }
    fn default_layout(&self) -> RegionLayout {
        RegionLayout::new("analyses", "findings")
    }
}

static FILES: FilesWorkspace = FilesWorkspace;
static LIBRARY: LibraryWorkspace = LibraryWorkspace;
static SCHEMATIC: SchematicWorkspace = SchematicWorkspace;
static LAYOUT: LayoutWorkspace = LayoutWorkspace;
static MANUFACTURE: ManufactureWorkspace = ManufactureWorkspace;
static ANALYZE: AnalyzeWorkspace = AnalyzeWorkspace;

/// Bring a saved layout up to date: the Files left aside no longer has the Layers or Library
/// tabs, so a saved layout that points at one of them shows the project files tree.
///
/// # Rules
/// - Only the Files layout changes; other workspaces keep what they saved.
pub(crate) fn migrate_layouts(layouts: &mut std::collections::BTreeMap<String, RegionLayout>) {
    if let Some(layout) = layouts.get_mut(FILES.id())
        && !FILES_TABS.iter().any(|t| t.id == layout.left_tab)
    {
        layout.left_tab = FILES_TABS[0].id.to_owned();
    }
}

/// The workspace that owns a tab, or `None` for the pages (Rules, Settings) that
/// are not work areas.
pub(crate) fn workspace_for(tab: Tab) -> Option<&'static dyn Workspace> {
    match tab {
        Tab::Files => Some(&FILES),
        Tab::Library => Some(&LIBRARY),
        Tab::Schematic => Some(&SCHEMATIC),
        Tab::Pcb | Tab::Board3d => Some(&LAYOUT),
        Tab::Analyze => Some(&ANALYZE),
        Tab::PlotFiles => Some(&MANUFACTURE),
        _ => None,
    }
}

impl App {
    /// The workspace whose regions are showing; pages borrow Files' regions.
    pub(crate) fn workspace(&self) -> &'static dyn Workspace {
        workspace_for(self.tab).unwrap_or(&FILES)
    }

    /// The saved region layout of the current workspace, created from the
    /// workspace default on first use.
    pub(crate) fn region(&mut self) -> &mut RegionLayout {
        let ws = self.workspace();
        self.preferences
            .layouts
            .entry(ws.id().to_owned())
            .or_insert_with(|| ws.default_layout())
    }

    /// Make `tab` the showing left tab of the Library page, whichever page is open now.
    pub(crate) fn set_library_left_tab(&mut self, tab: &str) {
        self.preferences
            .layouts
            .entry(LIBRARY.id().to_owned())
            .or_insert_with(|| LIBRARY.default_layout())
            .left_tab = tab.to_owned();
    }

    /// View > Reset layout: forget every saved region layout.
    pub(crate) fn reset_layout(&mut self) {
        self.preferences.layouts.clear();
        self.sheet = bottom_sheet::SheetState::default();
        self.message = t!("workspace.layout_reset");
    }

    /// The full-width tool bar under the tab nav, for the workspaces that have one.
    ///
    /// # Rules
    /// - Files, Library, Schematic and Layout have one; Manufacture has no tool bar and gets no panel.
    ///
    /// # Dependencies
    /// - crates/ui-egui/src/toolbar.rs
    pub(crate) fn toolbar_panel(&mut self, ui: &mut egui::Ui) {
        if !matches!(
            self.tab,
            Tab::Files | Tab::Library | Tab::Analyze | Tab::Schematic | Tab::Pcb | Tab::Board3d
        ) {
            return;
        }
        let tokens = crate::theme::tokens(ui.ctx());
        egui::Panel::top("tool-bar")
            .exact_size(crate::theme::BAR_HEIGHT)
            .frame(
                egui::Frame::NONE
                    .fill(tokens.panel)
                    .stroke(Stroke::new(crate::theme::BORDER, tokens.line)),
            )
            .show(ui, |ui| {
                self.workspace().toolbar(self, ui);
            });
    }

    /// The 2D | 3D and Top | Bottom toggles, a floating kit card at the top right
    /// inside the canvas, inset from the rulers.
    ///
    /// # Dependencies
    /// - crates/ui-egui/src/ui_kit/segmented.rs
    /// - crates/ui-egui/src/canvas.rs (`RULER_SIZE`)
    ///
    /// # Do not
    /// - Place it at the canvas corner; the rulers draw labels there.
    fn layout_view_toggles(&mut self, ctx: &egui::Context, rect: Rect) {
        use crate::ui_kit::segmented::{Segment, segmented};
        let view_3d = self.tab == Tab::Board3d;
        let bottom = if view_3d {
            self.view3d.pitch < 0.0
        } else {
            self.pcb.mirror
        };
        let (mut view_idx, mut side_idx) = (usize::from(view_3d), usize::from(bottom));
        let (was_view, was_side) = (view_idx, side_idx);
        let (view_2d_label, view_3d_label) = (t!("workspace.view_2d"), t!("workspace.view_3d"));
        let (view_2d_tip, view_3d_tip) = (t!("workspace.view_2d.tip"), t!("workspace.view_3d.tip"));
        let (top_label, bottom_label) = (t!("workspace.side_top"), t!("workspace.side_bottom"));
        let (top_tip, bottom_tip) = (
            t!("workspace.side_top.tip"),
            t!("workspace.side_bottom.tip"),
        );
        let (rotate_left_name, rotate_left_tip) =
            (t!("view.rotate_left"), t!("view.rotate_left.tip"));
        let (rotate_right_name, rotate_right_tip) =
            (t!("view.rotate_right"), t!("view.rotate_right.tip"));
        let (reset_name, reset_tip) = (t!("view.reset"), t!("view.reset.tip"));
        let (mut turn, mut reset, mut unpin) = (0i8, false, false);
        let pinned_name = self.pinned_view.map(|target| {
            let saved = std::mem::replace(&mut self.target, target);
            let name = self.target_label();
            self.target = saved;
            name
        });
        let tokens = crate::theme::tokens(ctx);
        let inset = crate::canvas::RULER_SIZE + crate::theme::SPACE[2];
        let toggles = egui::Id::new("layout-view-toggles");
        let last_size = ctx.memory(|m| m.area_rect(toggles)).map(|r| r.size());
        let shown = egui::Area::new(toggles)
            .pivot(egui::Align2::RIGHT_TOP)
            .fixed_pos(rect.right_top() + egui::vec2(-inset, inset))
            .constrain_to(rect)
            // Background: floating windows sit at Middle and menus and
            // popups at Foreground, so the toggles stay under both even
            // when clicked or when they first appear.
            .order(egui::Order::Background)
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(tokens.panel)
                    .stroke(Stroke::new(crate::theme::BORDER, tokens.edge))
                    .corner_radius(egui::CornerRadius::same(crate::theme::RADIUS_CARD))
                    .inner_margin(egui::Margin::same(4))
                    .show(ui, |ui| {
                        // A narrow canvas wraps the controls onto further rows.
                        ui.set_max_width((rect.width() - 2.0 * inset).max(0.0));
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = crate::theme::SPACE[1];
                            segmented(
                                ui,
                                "layout-view-2d3d",
                                &mut view_idx,
                                &[
                                    Segment::text(&view_2d_label, &view_2d_tip),
                                    Segment::text(&view_3d_label, &view_3d_tip),
                                ],
                            );
                            segmented(
                                ui,
                                "layout-view-side",
                                &mut side_idx,
                                &[
                                    Segment::text(&top_label, &top_tip),
                                    Segment::text(&bottom_label, &bottom_tip),
                                ],
                            );
                            if view_idx == 0 {
                                let ccw = crate::icons::icon_button(
                                    ui,
                                    "rotate-ccw",
                                    &rotate_left_name,
                                    &rotate_left_tip,
                                    false,
                                );
                                self.record_icon("layout-rotate-ccw", ccw.rect);
                                if ccw.clicked() {
                                    turn = -1;
                                }
                                let cw = crate::icons::icon_button(
                                    ui,
                                    "rotate",
                                    &rotate_right_name,
                                    &rotate_right_tip,
                                    false,
                                );
                                self.record_icon("layout-rotate", cw.rect);
                                if cw.clicked() {
                                    turn = 1;
                                }
                                let fit = crate::icons::icon_button(
                                    ui,
                                    "fit",
                                    &reset_name,
                                    &reset_tip,
                                    false,
                                );
                                self.record_icon("layout-fit", fit.rect);
                                if fit.clicked() {
                                    reset = true;
                                }
                                if let Some(pinned) = pinned_name.as_deref() {
                                    let chip = t!("view.viewing", layer = pinned);
                                    ui.label(crate::fonts::caption(chip).color(tokens.muted));
                                    let close = crate::icons::icon_button(
                                        ui,
                                        "close",
                                        &t!("view.unpin"),
                                        &t!("view.unpin.tip"),
                                        false,
                                    );
                                    self.record_icon("layout-unpin", close.rect);
                                    if close.clicked() {
                                        unpin = true;
                                    }
                                }
                            }
                        });
                    });
            });
        // The right hand pivot places the card by its size on the last pass, so a
        // card that just wrapped or unwrapped is laid out again before painting.
        if last_size.is_some_and(|size| (size - shown.response.rect.size()).length() > 0.5) {
            ctx.request_discard("view toggles changed size");
        }
        if self.tab == Tab::Pcb && self.board_behind() {
            let mut update = false;
            egui::Area::new(egui::Id::new("layout-sync-notice"))
                .pivot(egui::Align2::CENTER_TOP)
                .fixed_pos(egui::pos2(rect.center().x, rect.top() + inset))
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    egui::Frame::NONE
                        .fill(tokens.panel)
                        .stroke(Stroke::new(crate::theme::BORDER, tokens.edge))
                        .corner_radius(egui::CornerRadius::same(crate::theme::RADIUS_CARD))
                        .inner_margin(egui::Margin::same(6))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(t!("board.behind"));
                                ui.label("·");
                                use crate::ui_kit::button::{Size, secondary_button};
                                update = secondary_button(
                                    ui,
                                    None,
                                    &t!("board.behind.update"),
                                    &t!("board.behind.update.tip"),
                                    Size::Normal,
                                    true,
                                )
                                .clicked();
                            });
                        });
                });
            if update {
                self.run("board.sync", json!({}));
            }
        }
        if turn != 0 {
            self.rotate_view(turn);
        }
        if reset {
            self.reset_view();
        }
        if unpin {
            self.pinned_view = None;
        }
        if view_idx != was_view || side_idx != was_side {
            let r = self.region();
            r.view_3d = view_idx == 1;
            if side_idx != was_side {
                if view_idx == 1 {
                    // In 3D, the other side means the camera goes below the board.
                    self.view3d.pitch = if side_idx == 1 { -0.6 } else { 0.6 };
                } else {
                    self.set_view_side(side_idx == 1);
                }
            }
            if view_idx != was_view {
                self.change_tab(if view_idx == 1 {
                    Tab::Board3d
                } else {
                    Tab::Pcb
                });
            }
        }
    }

    /// The 3D controls that replace the Layout toolbar in 3D: icon buttons like
    /// the 2D rotate buttons, each with a tooltip.
    ///
    /// # Dependencies
    /// - crates/ui-egui/src/icons.rs (`icon_button`; icons `rotate`, `view-top`, `view-front`, `view-side`, `fit`)
    fn view3d_controls(&mut self, ui: &mut egui::Ui) {
        use std::f64::consts::FRAC_PI_2;
        // Like the tool strip, it scrolls sideways in a narrow window.
        egui::ScrollArea::horizontal()
            .auto_shrink([false, true])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(Self::PAGE_GUTTER);
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let turn_name = t!("workspace.turn");
                    let turn_tip = t!("workspace.turn.tip");
                    let turn =
                        crate::icons::icon_button(ui, "rotate", &turn_name, &turn_tip, false);
                    let turn_rect = turn.rect;
                    let turn_clicked = turn.clicked();
                    for (id, name, short, tip, yaw, pitch) in [
                        (
                            "view3d-top",
                            "view-top",
                            t!("board.board3d.top_view"),
                            t!("board.board3d.top_view.tip"),
                            -FRAC_PI_2,
                            1.5,
                        ),
                        (
                            "view3d-front",
                            "view-front",
                            t!("workspace.front"),
                            t!("workspace.front.tip"),
                            -FRAC_PI_2,
                            0.0,
                        ),
                        (
                            "view3d-side",
                            "view-side",
                            t!("workspace.side"),
                            t!("workspace.side.tip"),
                            0.0,
                            0.0,
                        ),
                    ] {
                        let r = crate::icons::icon_button(ui, name, &short, &tip, false);
                        let rect = r.rect;
                        let clicked = r.clicked();
                        self.record_icon(id, rect);
                        if clicked {
                            let v = &mut self.view3d;
                            v.yaw = yaw;
                            v.pitch = pitch;
                        }
                    }
                    let reset_name = t!("board.board3d.reset_view");
                    let reset_tip = t!("board.board3d.reset_view.tip");
                    let fit = crate::icons::icon_button(ui, "fit", &reset_name, &reset_tip, false);
                    let fit_rect = fit.rect;
                    let fit_clicked = fit.clicked();
                    // Part marking is a view option: flipping it makes the next refresh
                    // rebuild the mesh with or without the text on chip bodies.
                    let marking_name = t!("board.board3d.part_marking");
                    let marking_tip = t!("board.board3d.part_marking.tip");
                    let show_marking = self.view3d.show_marking;
                    let marking = crate::icons::icon_button(
                        ui,
                        "text",
                        &marking_name,
                        &marking_tip,
                        show_marking,
                    );
                    let marking_rect = marking.rect;
                    let marking_clicked = marking.clicked();
                    self.record_icon("view3d-rotate", turn_rect);
                    self.record_icon("view3d-fit", fit_rect);
                    self.record_icon("view3d-marking", marking_rect);
                    if turn_clicked {
                        self.view3d.yaw += FRAC_PI_2;
                    }
                    if fit_clicked {
                        self.view3d.fit();
                    }
                    if marking_clicked {
                        self.view3d.show_marking = !self.view3d.show_marking;
                    }
                });
            });
    }
}
