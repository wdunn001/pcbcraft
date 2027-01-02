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
/// - `crates/ui-egui/src/workspace.rs` for `FilesWorkspace`
/// - `crates/ui-egui/src/workspace.rs` for `LibraryWorkspace`
/// - `crates/ui-egui/src/workspace.rs` for `SchematicWorkspace`
/// - `crates/ui-egui/src/workspace.rs` for `LayoutWorkspace`
/// - `crates/ui-egui/src/workspace.rs` for `AnalyzeWorkspace`
/// - `crates/ui-egui/src/workspace.rs` for `ManufactureWorkspace`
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
const MANUFACTURE_BOTTOM_TABS: [RegionTab; 2] = [BOTTOM_TABS[0], BOTTOM_TABS[1]];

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
        app.tool_strip(ui);
    }
    fn left_tabs(&self) -> &'static [RegionTab] {
        &DRAWING_TABS
    }
    fn left_body(&self, app: &mut App, tab: &str, ui: &mut egui::Ui) {
        drawing_left(app, tab, ui);
    }
    fn center(&self, app: &mut App, ui: &mut egui::Ui) {
        if app.tab == Tab::Board3d {
            // Tab order: the lower right buttons come before the bottom sheet
            // (`App::show`), then the viewport, the angle presets and the view card.
            let ctx = ui.ctx().clone();
            let placed_on = app.view3d.rect;
            app.board3d_tab(ui);
            if app.view3d.rect != placed_on {
                ctx.request_repaint();
            }
            app.view3d_angle_presets(&ctx);
            let chrome_rect = app.drawing_rect_for_layout_chrome(&ctx);
            app.layout_view_toggles(&ctx, chrome_rect);
        } else {
            let ctx = ui.ctx().clone();
            app.canvas(ui);
            let chrome_rect = app.drawing_rect_for_layout_chrome(&ctx);
            app.layout_view_toggles(&ctx, chrome_rect);
        }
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
    fn toolbar(&self, app: &mut App, ui: &mut egui::Ui) {
        app.manufacture_toolbar(ui);
    }
    fn left_tabs(&self) -> &'static [RegionTab] {
        &MANUFACTURE_TABS
    }
    fn bottom_tabs(&self) -> &'static [RegionTab] {
        &MANUFACTURE_BOTTOM_TABS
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
            App::page_margins(ui, |ui| {
                // Tables and text keep the readable column; the plot viewer below them may use
                // the whole width of the centre.
                let machine_shown = ui
                    .scope(|ui| {
                        ui.set_max_width(ui.available_width().min(App::PAGE_COLUMN_MAX));
                        if machines && app.machine_view(ui) {
                            return true;
                        }
                        app.drill_table_section(ui);
                        app.artifact_outputs_section(ui);
                        app.artifact_text_preview_ui(ui);
                        app.sync_artifact_plot_preview();
                        false
                    })
                    .inner;
                if machine_shown || app.browser {
                    return;
                }
                ui.add_space(12.0);
                let theme = plot_viewer::Theme {
                    surface: app.surface(),
                    muted: app.muted(),
                    accent: app.accent(),
                };
                if app.plot_viewer.show_preview {
                    plot_viewer::ui(
                        &mut app.plot_viewer,
                        ui,
                        theme,
                        &app.catalog,
                        &mut app.message,
                        app.make_dir.trim(),
                    );
                }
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

/// Bring saved region layouts up to date after tab lists change.
///
/// Files: the left aside no longer lists Layers or Library, so a saved left tab
/// outside the current Files tabs shows the project files tree.
///
/// Manufacture: a saved bottom tab that Manufacture no longer shows resets to
/// the workspace default bottom tab.
///
/// # Rules
/// - Only Files and Manufacture layouts change; other workspaces keep what they saved.
pub(crate) fn migrate_layouts(layouts: &mut std::collections::BTreeMap<String, RegionLayout>) {
    if let Some(layout) = layouts.get_mut(FILES.id())
        && !FILES_TABS.iter().any(|t| t.id == layout.left_tab)
    {
        layout.left_tab = FILES_TABS[0].id.to_owned();
    }
    if let Some(layout) = layouts.get_mut(MANUFACTURE.id())
        && !MANUFACTURE_BOTTOM_TABS
            .iter()
            .any(|t| t.id == layout.bottom_tab)
    {
        layout.bottom_tab = MANUFACTURE.default_layout().bottom_tab;
    }
}

/// The workspace that owns a tab, or `None` for the pages (Settings) that are
/// not work areas.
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

    /// Last frame's drawing rect, or the content rect on the first pass.
    ///
    /// Why: the floating cards are placed on the drawing, which has no size yet on
    /// the first pass.
    fn drawing_rect_for_layout_chrome(&self, ctx: &egui::Context) -> egui::Rect {
        let stored = if self.tab == Tab::Board3d {
            self.view3d.rect
        } else {
            self.canvas_rect
        };
        if stored.is_finite() && stored.width() > 1.0 && stored.height() > 1.0 {
            stored
        } else {
            ctx.content_rect()
        }
    }

    /// The full-width tool bar under the tab nav, for the workspaces that have one.
    ///
    /// # Rules
    /// - Every work area tab has one row. Pages such as Settings have none and get no panel.
    ///
    /// # Dependencies
    /// - crates/ui-egui/src/toolbar.rs
    pub(crate) fn toolbar_panel(&mut self, ui: &mut egui::Ui) {
        if !matches!(
            self.tab,
            Tab::Files
                | Tab::Library
                | Tab::Analyze
                | Tab::Schematic
                | Tab::Pcb
                | Tab::Board3d
                | Tab::PlotFiles
        ) {
            return;
        }
        let tokens = crate::theme::tokens(ui.ctx());
        let frame = egui::Frame::NONE
            .fill(tokens.panel)
            .stroke(Stroke::new(crate::theme::BORDER, tokens.line));
        let on_3d = self.tab == Tab::Board3d;
        egui::Panel::top("tool-bar")
            .frame(frame)
            .exact_size(crate::theme::BAR_HEIGHT)
            .show(ui, |ui| {
                if on_3d {
                    self.view3d_controls(ui);
                } else {
                    self.workspace().toolbar(self, ui);
                }
            });
    }

    /// The 2D | 3D toggle plus, in 2D only, Top | Bottom, rotate and reset on a
    /// floating kit card inset from the rulers. In 3D the angle presets sit top
    /// left; when they would collide with this card it drops to a second row
    /// under the presets.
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
        let (mut view_idx, mut side_idx) = (
            usize::from(view_3d),
            usize::from(!view_3d && self.pcb.mirror),
        );
        let (was_view, was_side) = (view_idx, side_idx);
        let (view_2d_label, view_3d_label) = (t!("workspace.view_2d"), t!("workspace.view_3d"));
        let (view_2d_tip, view_3d_tip) = (t!("workspace.view_2d.tip"), t!("workspace.view_3d.tip"));
        let (top_label, bottom_label) = (t!("workspace.side_top"), t!("workspace.side_bottom"));
        let (top_tip, bottom_tip) = (
            t!("workspace.side_top.tip"),
            t!("workspace.side_bottom.tip"),
        );
        let (rotate_left_tip, rotate_right_tip, reset_tip) = (
            t!("view.rotate_left.tip"),
            t!("view.rotate_right.tip"),
            t!("view.reset.tip"),
        );
        let (mut turn, mut reset, mut unpin) = (0i8, false, false);
        let pinned_name = self.pinned_view.map(|target| {
            let saved = std::mem::replace(&mut self.target, target);
            let name = self.target_label();
            self.target = saved;
            name
        });
        let tokens = crate::theme::tokens(ctx);
        let inset = crate::canvas::RULER_SIZE + crate::theme::SPACE[2];
        let viewport_3d = view_3d.then(|| {
            let r = self.view3d.rect;
            if r.is_finite() && r.width() > 1.0 && r.height() > 1.0 {
                r
            } else {
                rect
            }
        });
        let toggles = egui::Id::new("layout-view-toggles");
        let last_size = ctx.memory(|m| m.area_rect(toggles)).map(|r| r.size());
        const ANGLE_AREA: &str = "layout-3d-view-angle-card";
        let angle_rect = view_3d
            .then(|| {
                ctx.memory(|m| m.area_rect(egui::Id::new(ANGLE_AREA)))
                    .filter(|r| r.is_positive())
            })
            .flatten();
        let toggle_right = viewport_3d.map(|v| v.right()).unwrap_or(rect.right());
        let toggle_w = last_size
            .map(|s| s.x)
            .unwrap_or(if view_3d { 160.0 } else { 280.0 });
        let stack_toggles_below_presets = angle_rect.is_some_and(|angle| {
            let toggle_left = toggle_right - inset - toggle_w;
            angle.right() > toggle_left + 1.0
        });
        let stack_key = egui::Id::new("layout-view-toggles-stacked");
        let was_stacked = ctx.data(|d| d.get_temp::<bool>(stack_key)).unwrap_or(false);
        if was_stacked != stack_toggles_below_presets {
            ctx.data_mut(|d| d.insert_temp(stack_key, stack_toggles_below_presets));
            ctx.request_discard("view toggles stack changed");
        }
        let toggle_top = viewport_3d.map(|v| v.top()).unwrap_or(rect.top());
        let toggle_pos = if let Some(angle) = angle_rect.filter(|_| stack_toggles_below_presets) {
            egui::pos2(
                toggle_right - inset,
                angle.bottom() + crate::theme::SPACE[1],
            )
        } else {
            egui::pos2(toggle_right - inset, toggle_top + inset)
        };
        let shown = egui::Area::new(toggles)
            .pivot(egui::Align2::RIGHT_TOP)
            .fixed_pos(toggle_pos)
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
                            if !view_3d {
                                segmented(
                                    ui,
                                    "layout-view-side",
                                    &mut side_idx,
                                    &[
                                        Segment::text(&top_label, &top_tip),
                                        Segment::text(&bottom_label, &bottom_tip),
                                    ],
                                );
                            }
                            if view_idx == 0 {
                                if crate::icons::icon_button(
                                    ui,
                                    "rotate-ccw",
                                    &rotate_left_tip,
                                    false,
                                )
                                .clicked()
                                {
                                    turn = -1;
                                }
                                if crate::icons::icon_button(ui, "rotate", &rotate_right_tip, false)
                                    .clicked()
                                {
                                    turn = 1;
                                }
                                if crate::icons::icon_button(ui, "fit", &reset_tip, false).clicked()
                                {
                                    reset = true;
                                }
                                if let Some(pinned) = pinned_name.as_deref() {
                                    let chip = t!("view.viewing", layer = pinned);
                                    ui.label(crate::fonts::caption(chip).color(tokens.muted));
                                    if crate::icons::icon_button(
                                        ui,
                                        "close",
                                        &t!("view.unpin"),
                                        false,
                                    )
                                    .clicked()
                                    {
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
            if side_idx != was_side && !view_3d {
                self.set_view_side(side_idx == 1);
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

    /// Isometric, Top, Bottom and Front presets as a floating card on the viewport.
    ///
    /// # Dependencies
    /// - crates/ui-egui/src/ui_kit/segmented.rs
    ///
    /// # Do not
    /// - Call this before the side docks. Tab would jump down to it from the tool bar
    ///   and back up to the first dock control.
    fn view3d_angle_presets(&mut self, ctx: &egui::Context) {
        use crate::ui_kit::segmented::{Segment, SegmentedStyle, segmented_styled};
        const ANGLE_AREA: &str = "layout-3d-view-angle-card";
        const NO_VIEW_PRESET: usize = 4;
        let chrome_rect = self.drawing_rect_for_layout_chrome(ctx);
        let viewport = if self.view3d.rect.is_finite()
            && self.view3d.rect.width() > 1.0
            && self.view3d.rect.height() > 1.0
        {
            self.view3d.rect
        } else {
            chrome_rect
        };
        let inset = crate::canvas::RULER_SIZE + crate::theme::SPACE[2];
        let tokens = crate::theme::tokens(ctx);
        let group = t!("board.board3d.view_angle");
        let (iso_label, iso_tip, top_angle_tip, bottom_angle_tip, front_angle_tip) = (
            t!("board.board3d.view_isometric"),
            t!("board.board3d.view_isometric.tip"),
            t!("board.board3d.view_top_angle.tip"),
            t!("board.board3d.view_bottom_angle.tip"),
            t!("board.board3d.view_front_angle.tip"),
        );
        let (top_label, bottom_label, front_label) = (
            t!("workspace.side_top"),
            t!("workspace.side_bottom"),
            t!("workspace.front"),
        );
        let mut angle_idx = self.view3d.view_angle_preset().unwrap_or(NO_VIEW_PRESET);
        let was_angle = angle_idx;
        let mut angle_preset_changed = false;
        egui::Area::new(egui::Id::new(ANGLE_AREA))
            .pivot(egui::Align2::LEFT_TOP)
            .fixed_pos(viewport.left_top() + egui::vec2(inset, inset))
            .constrain_to(viewport)
            .order(egui::Order::Background)
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(tokens.panel)
                    .stroke(Stroke::new(crate::theme::BORDER, tokens.edge))
                    .corner_radius(egui::CornerRadius::same(crate::theme::RADIUS_CARD))
                    .inner_margin(egui::Margin::same(4))
                    .show(ui, |ui| {
                        ui.set_max_width((viewport.width() - inset - 10.0).max(0.0));
                        let r = segmented_styled(
                            ui,
                            "layout-3d-view-angle",
                            &mut angle_idx,
                            &[
                                Segment {
                                    label: &iso_label,
                                    tip: &iso_tip,
                                    icon: Some("view-3d"),
                                    count: None,
                                    disabled: None,
                                },
                                Segment {
                                    label: &top_label,
                                    tip: &top_angle_tip,
                                    icon: Some("view-top"),
                                    count: None,
                                    disabled: None,
                                },
                                Segment {
                                    label: &bottom_label,
                                    tip: &bottom_angle_tip,
                                    icon: Some("view-bottom"),
                                    count: None,
                                    disabled: None,
                                },
                                Segment {
                                    label: &front_label,
                                    tip: &front_angle_tip,
                                    icon: Some("view-front"),
                                    count: None,
                                    disabled: None,
                                },
                            ],
                            SegmentedStyle {
                                full_width: false,
                                group_name: Some(&group),
                                none_selected: Some(NO_VIEW_PRESET),
                                reselectable: true,
                            },
                        );
                        angle_preset_changed = r.changed();
                    });
            });
        if angle_idx < NO_VIEW_PRESET && (angle_idx != was_angle || angle_preset_changed) {
            self.view3d.set_view_angle(angle_idx);
        }
    }

    /// The 3D controls that replace the Layout toolbar in 3D: one checkbox per
    /// layer and the part marking button. A window too narrow for the row keeps
    /// them in a menu under one button.
    ///
    /// # Dependencies
    /// - crates/ui-egui/src/ui_kit/checkbox.rs
    /// - crates/ui-egui/src/ui_kit/button.rs
    /// - crates/ui-egui/src/icons.rs (`icon_button_named`; icon `text` for part marking)
    fn view3d_controls(&mut self, ui: &mut egui::Ui) {
        use crate::ui_kit::button::{Size, secondary_button};
        const GAP: f32 = 12.0;
        let title = t!("board.board3d.show_layers");
        let row_width = [
            t!("board.board3d.show_parts"),
            t!("board.board3d.show_silk"),
            t!("board.board3d.show_copper"),
            t!("board.board3d.show_mask"),
        ]
        .iter()
        .map(|label| crate::ui_kit::checkbox::labeled_width(ui, label) + GAP)
        .sum::<f32>()
            + ui.painter()
                .layout_no_wrap(
                    title.clone(),
                    crate::fonts::Role::Body.font(),
                    egui::Color32::PLACEHOLDER,
                )
                .size()
                .x
            + GAP
            + crate::theme::CONTROL_HEIGHT
            + GAP
            + Self::PAGE_GUTTER;
        ui.horizontal_centered(|ui| {
            ui.add_space(Self::PAGE_GUTTER - 8.0);
            ui.spacing_mut().item_spacing.x = GAP;
            if row_width <= ui.max_rect().width() {
                ui.label(title);
                self.view3d_layer_toggles(ui);
            } else {
                let tip = t!("board.board3d.show_layers.tip");
                let button = secondary_button(ui, None, &title, &tip, Size::Normal, true);
                egui::Popup::menu(&button)
                    .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                    .show(|ui| self.view3d_layer_toggles(ui));
            }
        });
    }

    /// The layer checkboxes and the part marking button, laid out by the caller.
    ///
    /// # Dependencies
    /// - crates/ui-egui/src/board3d.rs (`View3d` layer flags)
    fn view3d_layer_toggles(&mut self, ui: &mut egui::Ui) {
        use crate::ui_kit::checkbox::labeled_checkbox;
        let v = &mut self.view3d;
        for (field, label, tip) in [
            (
                &mut v.show_bodies,
                t!("board.board3d.show_parts"),
                t!("board.board3d.show_parts.tip"),
            ),
            (
                &mut v.show_silk,
                t!("board.board3d.show_silk"),
                t!("board.board3d.show_silk.tip"),
            ),
            (
                &mut v.show_copper,
                t!("board.board3d.show_copper"),
                t!("board.board3d.show_copper.tip"),
            ),
            (
                &mut v.show_mask,
                t!("board.board3d.show_mask"),
                t!("board.board3d.show_mask.tip"),
            ),
        ] {
            labeled_checkbox(ui, field, &label, &tip);
        }
        let marking_tip = t!("board.board3d.part_marking.tip");
        if crate::icons::icon_button_named(
            ui,
            "text",
            &t!("board.board3d.part_marking"),
            &marking_tip,
            v.show_marking,
        )
        .clicked()
        {
            v.show_marking = !v.show_marking;
        }
    }

    /// Turn, Fit and zoom at the lower right of the 3D viewport, and the drag hint.
    ///
    /// Why: this is built before the bottom sheet, on the last viewport rect, so Tab
    /// goes from the properties down to these buttons and on to the sheet below them.
    ///
    /// # Dependencies
    /// - crates/ui-egui/src/board3d.rs (`View3d::orbit`, `fit`, `zoom`)
    /// - crates/ui-egui/src/icons.rs
    pub(crate) fn view3d_viewport_chrome(&mut self, ctx: &egui::Context, rect: Rect) {
        use std::f64::consts::FRAC_PI_2;
        if !rect.is_finite() || rect.width() < 1.0 || rect.height() < 1.0 {
            return;
        }
        let tokens = crate::theme::tokens(ctx);
        if !self.view3d.hint_seen {
            let hint = t!("board.board3d.drag_to_turn_the_board");
            let fab_reserve = 200.0;
            let max_hint_w = (rect.width() - fab_reserve - 32.0).max(120.0);
            egui::Area::new(egui::Id::new("board3d-drag-hint"))
                .pivot(egui::Align2::LEFT_BOTTOM)
                .fixed_pos(egui::pos2(rect.left() + 16.0, rect.bottom() - 12.0))
                .constrain_to(rect)
                .order(egui::Order::Background)
                .interactable(false)
                .show(ctx, |ui| {
                    ui.set_max_width(max_hint_w);
                    ui.label(
                        egui::RichText::new(hint)
                            .font(crate::fonts::Role::Caption.font())
                            .color(tokens.muted),
                    );
                });
        }
        let mut turn = false;
        let mut fit = false;
        let mut zoom_out = false;
        let mut zoom_in = false;
        egui::Area::new(egui::Id::new("board3d-view-fab"))
            .pivot(egui::Align2::RIGHT_BOTTOM)
            .fixed_pos(rect.right_bottom() + egui::vec2(-16.0, -16.0))
            .constrain_to(rect)
            .order(egui::Order::Background)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style())
                    .inner_margin(egui::Margin::same(4))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if {
                                let r = crate::icons::icon_button_named(
                                    ui,
                                    "rotate",
                                    &t!("workspace.turn"),
                                    &t!("workspace.turn.tip"),
                                    false,
                                );
                                self.record_icon("board3d-turn", r.rect);
                                r
                            }
                            .clicked()
                            {
                                turn = true;
                            }
                            if {
                                let r = crate::icons::icon_button_named(
                                    ui,
                                    "zoom-out",
                                    &t!("board.canvas.zoom_out"),
                                    &t!("board.canvas.text2.tip"),
                                    false,
                                );
                                self.record_icon("board3d-zoom-out", r.rect);
                                r
                            }
                            .clicked()
                            {
                                zoom_out = true;
                            }
                            ui.label(
                                crate::fonts::caption(format!(
                                    "{}%",
                                    (self.view3d.fit_dist / self.view3d.dist.max(1.0) * 100.0)
                                        .round() as i32
                                ))
                                .color(tokens.muted),
                            );
                            if {
                                let r = crate::icons::icon_button_named(
                                    ui,
                                    "zoom-in",
                                    &t!("board.canvas.zoom_in"),
                                    &t!("board.canvas.text.tip"),
                                    false,
                                );
                                self.record_icon("board3d-zoom-in", r.rect);
                                r
                            }
                            .clicked()
                            {
                                zoom_in = true;
                            }
                            if {
                                let r = crate::icons::icon_button_named(
                                    ui,
                                    "fit",
                                    &t!("board.board3d.fit_view"),
                                    &t!("board.board3d.reset_view.tip"),
                                    false,
                                );
                                self.record_icon("board3d-fit", r.rect);
                                r
                            }
                            .clicked()
                            {
                                fit = true;
                            }
                        });
                    });
            });
        if turn {
            self.view3d.yaw = (self.view3d.yaw + FRAC_PI_2).rem_euclid(std::f64::consts::TAU);
        }
        if fit {
            self.view3d.fit();
        }
        if zoom_in {
            self.view3d.zoom(120.0);
        }
        if zoom_out {
            self.view3d.zoom(-120.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn manufacture_bottom_sheet_lists_findings_and_output_only() {
        let tabs = Workspace::bottom_tabs(&MANUFACTURE);
        let ids: Vec<_> = tabs.iter().map(|t| t.id).collect();
        assert_eq!(ids, vec!["findings", "output"]);
    }

    #[test]
    fn manufacture_layout_migration_drops_other_bottom_tabs() {
        let mut layouts = BTreeMap::new();
        layouts.insert(
            "manufacture".into(),
            RegionLayout::new("outputs", "console"),
        );
        migrate_layouts(&mut layouts);
        assert_eq!(layouts["manufacture"].bottom_tab, "output");
    }

    mod migrate_layouts_doc {
        fn production_source() -> &'static str {
            let all = include_str!("workspace.rs");
            match all.split_once("\n#[cfg(test)]") {
                Some((before, _)) => before,
                None => all,
            }
        }

        fn migrate_layouts_doc_comment() -> Result<String, String> {
            let src = production_source();
            let marker = "pub(crate) fn migrate_layouts";
            let Some(idx) = src.find(marker) else {
                return Err(format!("{marker} missing from workspace.rs"));
            };
            let head = &src[..idx];
            let mut doc_lines = Vec::new();
            for line in head.lines().rev() {
                let trimmed = line.trim();
                if let Some(rest) = trimmed.strip_prefix("///") {
                    doc_lines.push(rest.trim_start());
                } else if trimmed.is_empty() {
                    continue;
                } else {
                    break;
                }
            }
            doc_lines.reverse();
            Ok(doc_lines.join("\n"))
        }

        #[test]
        fn migrate_layouts_doc_mentions_files_left_tab_migration() -> Result<(), String> {
            let doc = migrate_layouts_doc_comment()?;
            if doc.contains("Files") && doc.contains("left") && doc.contains("project files tree") {
                Ok(())
            } else {
                Err(format!("doc must describe Files left tab migration: {doc}"))
            }
        }

        #[test]
        fn migrate_layouts_doc_mentions_manufacture_bottom_tab_migration() -> Result<(), String> {
            let doc = migrate_layouts_doc_comment()?;
            if doc.contains("Manufacture") && doc.contains("bottom tab") && doc.contains("default")
            {
                Ok(())
            } else {
                Err(format!(
                    "doc must describe Manufacture bottom tab migration: {doc}"
                ))
            }
        }

        #[test]
        fn migrate_layouts_doc_rule_limits_changes_to_files_and_manufacture() -> Result<(), String>
        {
            let doc = migrate_layouts_doc_comment()?;
            if doc.contains("Files and Manufacture") && doc.contains("other workspaces") {
                Ok(())
            } else {
                Err(format!(
                    "doc rule must name Files and Manufacture as the only layouts that change: {doc}"
                ))
            }
        }
    }
}
