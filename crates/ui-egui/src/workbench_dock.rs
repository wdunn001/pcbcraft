//! Central workbench documents shown as closable dock tabs (`egui_dock`).
//!
//! # Rules
//! - `Doc` mirrors `Tab`, with one document for 2D and 3D Layout; its ids match the `shell.tab.*` anchors.
//! - `App::tab` decides which document is in front. The dock follows it every frame, never the reverse.
//! - `App` holds `DockState<Doc>` and lends it to `DockArea` through `std::mem::replace`.
//! - The tab row is a full-width `tab-nav` top panel via `ui_kit::tab_bar`; the centre paints tab bodies only.
//!
//! # Dependencies
//! - crates/ui-egui/src/lib.rs (`App`, `Tab`, `document_page`)
//! - crates/ui-egui/src/theme.rs

use super::{App, Tab};
use crate::ui_kit::tab_bar::{self, TabItem, TabSize};
use egui::{Id, Ui, WidgetText};
use egui_dock::{DockArea, DockState, Style, TabViewer};
use pcbcraft_text::t;
use serde::{Deserialize, Serialize};

/// A workbench document open in the central dock.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Doc {
    Files,
    Schematic,
    Pcb,
    Analyze,
    Settings,
    PlotFiles,
    Library,
}

/// Stable egui id suffix for each document; never rename across releases.
pub(crate) fn stable_doc_id(doc: Doc) -> &'static str {
    match doc {
        Doc::Files => "shell.tab.files",
        Doc::Schematic => "shell.tab.schematic",
        Doc::Pcb => "shell.tab.layout",
        Doc::Analyze => "shell.tab.analyze",
        Doc::Settings => "shell.tab.settings",
        Doc::PlotFiles => "shell.tab.manufacture",
        Doc::Library => "shell.tab.library",
    }
}

impl From<Tab> for Doc {
    fn from(tab: Tab) -> Self {
        match tab {
            Tab::Files => Doc::Files,
            Tab::Schematic => Doc::Schematic,
            Tab::Pcb | Tab::Board3d => Doc::Pcb,
            Tab::Analyze => Doc::Analyze,
            Tab::Settings => Doc::Settings,
            Tab::PlotFiles => Doc::PlotFiles,
            Tab::Library => Doc::Library,
        }
    }
}

impl From<Doc> for Tab {
    fn from(doc: Doc) -> Self {
        match doc {
            Doc::Files => Tab::Files,
            Doc::Schematic => Tab::Schematic,
            Doc::Pcb => Tab::Pcb,
            Doc::Analyze => Tab::Analyze,
            Doc::Settings => Tab::Settings,
            Doc::PlotFiles => Tab::PlotFiles,
            Doc::Library => Tab::Library,
        }
    }
}

fn doc_title(doc: Doc) -> String {
    match doc {
        Doc::Files => t!("docks.workbench_tabs.files"),
        Doc::Schematic => t!("docks.workbench_tabs.schematic"),
        Doc::Pcb => t!("docks.workbench_tabs.layout"),
        Doc::Analyze => t!("docks.workbench_tabs.analyze"),
        Doc::Settings => t!("menu.view.board_settings"),
        Doc::PlotFiles => t!("docks.workbench_tabs.manufacture"),
        Doc::Library => t!("docks.workbench_tabs.library"),
    }
}

fn doc_tip(doc: Doc) -> String {
    let label = doc_title(doc);
    t!(
        "docks.workbench_tabs.switch_to_the_label_view2",
        label = label
    )
}

/// Builds the initial dock with the six main nav tabs and focuses `tab`.
pub(crate) fn initial_dock_state(tab: Tab) -> DockState<Doc> {
    let mut dock = DockState::new(vec![
        Doc::Files,
        Doc::Schematic,
        Doc::Pcb,
        Doc::Analyze,
        Doc::PlotFiles,
        Doc::Library,
    ]);
    focus_document(&mut dock, tab);
    dock
}

/// Opens the document of `tab` if it is closed and puts it in front.
fn focus_document(dock: &mut DockState<Doc>, tab: Tab) {
    let doc = Doc::from(tab);
    if dock.find_tab(&doc).is_none() {
        dock.push_to_focused_leaf(doc);
    }
    if let Some(path) = dock.find_tab(&doc) {
        // The path was found in this dock a moment ago, so it is valid.
        let _ = dock.set_active_tab(path);
    }
}

struct Viewer<'a> {
    app: &'a mut App,
}

/// Main workbench documents in tab order, one leaf per surface today.
fn main_nav_docs(dock: &DockState<Doc>) -> Vec<Doc> {
    let mut out = Vec::new();
    for node in dock.main_surface().iter() {
        if let Some(tabs) = node.tabs() {
            out.extend(tabs.iter().copied());
        }
    }
    out
}

impl TabViewer for Viewer<'_> {
    type Tab = Doc;

    fn id(&mut self, tab: &mut Self::Tab) -> Id {
        Id::new(stable_doc_id(*tab))
    }

    fn title(&mut self, tab: &mut Self::Tab) -> WidgetText {
        doc_title(*tab).into()
    }

    fn ui(&mut self, ui: &mut Ui, tab: &mut Self::Tab) {
        let shown = if Doc::from(self.app.tab) == *tab {
            self.app.tab
        } else {
            Tab::from(*tab)
        };
        self.app.document_page(ui, shown);
    }

    /// The centre column already paints the page background.
    fn clear_background(&self, _tab: &Self::Tab) -> bool {
        false
    }

    /// Pages scroll themselves.
    fn scroll_bars(&self, _tab: &Self::Tab) -> [bool; 2] {
        [false, false]
    }
}

impl App {
    /// View menu entries that bring back a main document the user closed.
    pub(crate) fn reopen_document_buttons(&mut self, ui: &mut Ui) {
        for tab in [
            Tab::Files,
            Tab::Schematic,
            Tab::Pcb,
            Tab::PlotFiles,
            Tab::Library,
        ] {
            let doc = Doc::from(tab);
            if self.documents.find_tab(&doc).is_some() {
                continue;
            }
            if ui
                .button(doc_title(doc))
                .on_hover_text(t!("docks.workbench_tabs.open_this_view_again.tip"))
                .clicked()
            {
                self.change_tab(tab);
                ui.close();
            }
        }
    }

    /// Full-width document tab row above the tool bar, per `docs/page-layouts.md`.
    ///
    /// # Rules
    /// - Closing the document in front brings its neighbour forward.
    /// - The last open document cannot be closed.
    /// - A right-to-left shell paints the row in reverse; the dock keeps its own order.
    pub(crate) fn show_document_tab_nav(&mut self, ui: &mut Ui) {
        focus_document(&mut self.documents, self.tab);
        let mut docs = main_nav_docs(&self.documents);
        if self.shell_rtl {
            docs.reverse();
        }
        let labels: Vec<String> = docs.iter().map(|d| doc_title(*d)).collect();
        let tips: Vec<String> = docs.iter().map(|d| doc_tip(*d)).collect();
        let items: Vec<TabItem<'_>> = labels
            .iter()
            .zip(&tips)
            .map(|(label, tip)| TabItem::new(label, tip))
            .collect();
        let anchors: Vec<&str> = docs.iter().map(|d| stable_doc_id(*d)).collect();
        let front = Doc::from(self.tab);
        let was = docs.iter().position(|d| *d == front).unwrap_or(usize::MAX);
        let mut current = was;
        let mut close_ix = None;
        let mut close_menu = |i: usize| -> Vec<crate::ui_kit::menu::Entry<usize>> {
            vec![
                crate::ui_kit::menu::Item::new(
                    i,
                    t!("docks.workbench_tabs.close"),
                    t!("docks.workbench_tabs.close.tip"),
                )
                .into(),
            ]
        };
        let tokens = crate::theme::tokens(ui.ctx());
        egui::Panel::top("tab-nav")
            .exact_size(crate::theme::BAR_HEIGHT)
            .frame(
                egui::Frame::NONE
                    .fill(tokens.ground)
                    .inner_margin(egui::Margin::symmetric(8, 0)),
            )
            .show(ui, |ui| {
                tab_bar::tab_bar(
                    ui,
                    "workbench-tabs",
                    &mut current,
                    &items,
                    TabSize::Nav,
                    tab_bar::TabBarExtras {
                        tour_anchors: Some(&anchors),
                        context_pick: &mut close_ix,
                        context_menu: Some(&mut close_menu),
                    },
                );
            });
        if let Some(doc) = close_ix.and_then(|i| docs.get(i)) {
            self.close_document(*doc);
        } else if current != was
            && let Some(doc) = docs.get(current)
        {
            self.show_document(*doc);
        }
    }

    /// Closes `doc`, unless it is the only document open.
    fn close_document(&mut self, doc: Doc) {
        let docs = main_nav_docs(&self.documents);
        let Some(i) = docs.iter().position(|d| *d == doc) else {
            return;
        };
        let neighbour = docs.get(i + 1).or_else(|| docs.get(i.checked_sub(1)?));
        let (Some(neighbour), Some(path)) = (neighbour, self.documents.find_tab(&doc)) else {
            return;
        };
        self.documents.remove_tab(path);
        if Doc::from(self.tab) == doc {
            self.show_document(*neighbour);
        }
    }

    /// Goes to a document. The Layout workspace remembers whether it was in 3D.
    fn show_document(&mut self, doc: Doc) {
        let remembered_3d = doc == Doc::Pcb
            && self
                .preferences
                .layouts
                .get("layout")
                .is_some_and(|l| l.view_3d);
        self.change_tab(if remembered_3d {
            Tab::Board3d
        } else {
            Tab::from(doc)
        });
    }

    /// Paints the document in front in the centre column, without a tab row.
    ///
    /// # Do not
    /// - Paint the dock in an enabled `Ui`: its hidden tab bar adds two unnamed stops to the
    ///   Tab key order. The page itself gets a fresh, enabled `Ui` from the dock.
    pub(crate) fn show_document_dock(&mut self, ui: &mut Ui) {
        focus_document(&mut self.documents, self.tab);
        let mut dock = std::mem::replace(&mut self.documents, initial_dock_state(self.tab));
        for node in dock.main_surface_mut().iter_mut() {
            node.set_tab_bar_hidden(true);
        }
        let mut style = Style::from_egui(ui.style().as_ref());
        style.tab.tab_body.inner_margin = egui::Margin::ZERO;
        style.tab.tab_body.stroke = egui::Stroke::NONE;
        style.tab.tab_body.hidden_tab_bar_drag_height = Some(0.0);
        style.buttons.show_tab_bar_size = 0.0;
        style.buttons.show_tab_bar_hover_expand = 0.0;
        ui.add_enabled_ui(false, |ui| {
            DockArea::new(&mut dock)
                .id(Id::new("workbench-document-dock"))
                .style(style)
                .hidable_tab_bars(true)
                .tab_context_menus(false)
                .draggable_tabs(false)
                .show_inside(ui, &mut Viewer { app: self });
        });
        self.documents = dock;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Id;

    #[test]
    fn doc_ids_are_stable() {
        let expected = [
            (Doc::Files, "shell.tab.files"),
            (Doc::Schematic, "shell.tab.schematic"),
            (Doc::Pcb, "shell.tab.layout"),
            (Doc::Analyze, "shell.tab.analyze"),
            (Doc::Settings, "shell.tab.settings"),
            (Doc::PlotFiles, "shell.tab.manufacture"),
            (Doc::Library, "shell.tab.library"),
        ];
        for (doc, want) in expected {
            assert_eq!(stable_doc_id(doc), want);
            assert_eq!(Id::new(want), Id::new(stable_doc_id(doc)));
        }
    }
}
