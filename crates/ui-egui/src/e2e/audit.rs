//! Control audit behind the e2e gate (`cargo xtask e2e`, issue #393).
//!
//! Two logs are written, only when the matching environment variable is set,
//! so ordinary test runs are unchanged:
//!
//! - `PCBCRAFT_E2E_TOUCH_LOG`: every `a_newcomer_*` story appends the id of
//!   each control it presses or types into (see [`record_touches`]).
//! - `PCBCRAFT_E2E_WALK_LOG`: the [`e2e_audit_walk_*`] tests paint each shard of
//!   pages, list controls (`P` lines), missing tooltips (`T` lines) and unnamed
//!   widgets (`N` lines). Each shard appends to the same log.
//!
//! `cargo xtask e2e` compares the two logs. A control id is the widget kind
//! plus its label with digits folded to `#`, or `icon:<id>` for tool-strip
//! icons published through `App::record_icon`.

use super::super::*;
use super::support::{TALL_SCREEN, frame, with_worker_answer_limit};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::Path;

/// One interactive widget found on screen.
#[derive(Clone, Debug)]
pub(crate) struct Control {
    /// Stable name used by both logs. `None` when the widget has no label and
    /// is not a registered icon, which the gate reports as a gap.
    pub id: Option<String>,
    pub kind: String,
    pub widget: egui::Id,
    pub layer: egui::LayerId,
    pub rect: Rect,
    pub enabled: bool,
}

/// Digits become `#` so "R12" in a story and "R3" in the walk are one control.
pub(crate) fn fold_label(label: &str) -> String {
    let mut out = String::new();
    let mut last_digit = false;
    for ch in label
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
    {
        if ch.is_ascii_digit() {
            if !last_digit {
                out.push('#');
            }
            last_digit = true;
        } else {
            out.push(ch);
            last_digit = false;
        }
        if out.chars().count() >= 60 {
            break;
        }
    }
    out
}

/// What the accessibility tree says about each widget of the last frame:
/// (role, label). egui fills it for every widget that calls `widget_info`,
/// in release and debug alike, which is why the audit reads it.
type Labels = std::collections::HashMap<u64, (egui::accesskit::Role, Option<String>, bool)>;

thread_local! {
    static LABELS: std::cell::RefCell<Labels> = std::cell::RefCell::new(Labels::new());
}

/// Called by the story `frame` helper after each frame.
pub(crate) fn remember_labels(output: &egui::FullOutput) {
    if let Some(update) = &output.platform_output.accesskit_update {
        let map: Labels = update
            .nodes
            .iter()
            .map(|(id, node)| {
                let label = node
                    .label()
                    .or_else(|| node.placeholder())
                    .map(str::to_owned);
                (id.0, (node.role(), label, node.is_disabled()))
            })
            .collect();
        LABELS.with(|labels| *labels.borrow_mut() = map);
    }
}

fn control_kind(role: egui::accesskit::Role) -> Option<String> {
    use egui::accesskit::Role as R;
    match role {
        R::Label
        | R::GenericContainer
        | R::Window
        | R::Pane
        | R::Unknown
        | R::ScrollBar
        | R::Splitter
        | R::Image
        | R::ProgressIndicator
        | R::Group
        | R::Dialog
        | R::Tooltip => None,
        R::TreeItem => Some("button".to_owned()),
        other => Some(format!("{other:?}").to_lowercase()),
    }
}

fn near(a: Rect, b: Rect) -> bool {
    (a.min - b.min).abs().max_elem() < 1.5 && (a.max - b.max).abs().max_elem() < 1.5
}

/// Every interactive widget painted in the last frame.
pub(crate) fn controls(ctx: &egui::Context, app: &App) -> Vec<Control> {
    ctx.enable_accesskit();
    let labels = LABELS.with(|labels| labels.borrow().clone());
    ctx.viewport(|viewport| {
        let widgets = &viewport.this_pass.widgets;
        let mut out = Vec::new();
        for (layer, rects) in widgets.layers() {
            for w in rects {
                if !w.sense.interactive() || w.interact_rect.width() < 1.0 {
                    continue;
                }
                let icon = app
                    .icon_rects()
                    .iter()
                    .find(|(_, rect)| near(**rect, w.rect))
                    .map(|(id, _)| id.clone());
                let node = labels.get(&w.id.value());
                let kind = node.and_then(|(role, _, _)| control_kind(*role));
                let disabled = node.is_some_and(|(_, _, off)| *off);
                let (id, kind) = if let Some(icon) = icon {
                    (Some(format!("icon:{icon}")), "icon".to_owned())
                } else if let (Some((_, label, _)), Some(kind)) = (node, kind.clone()) {
                    let label = label.clone().filter(|l| !l.trim().is_empty());
                    (label.map(|l| format!("{kind}:{}", fold_label(&l))), kind)
                } else if node.is_some() && kind.is_none() {
                    // Text, groups and panes that only sense a click because egui
                    // lets people select words. A screen reader reads their text.
                    continue;
                } else if w.sense.senses_click() && w.rect.size().max_elem() <= 48.0 {
                    let size = w.rect.size();
                    // Scrollbar arrows on the tall-screen walk have no label.
                    if TALL_SCREEN.with(std::cell::Cell::get) && size.x <= 20.0 && size.y <= 12.0 {
                        continue;
                    }
                    (None, "small".to_owned())
                } else {
                    continue;
                };
                out.push(Control {
                    id,
                    kind,
                    widget: w.id,
                    layer: *layer,
                    rect: w.interact_rect,
                    enabled: w.enabled && !disabled,
                });
            }
        }
        out
    })
}

fn append(path: &Path, lines: &[String]) {
    if lines.is_empty() {
        return;
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let mut text = lines.join("\n");
        text.push('\n');
        let _ = file.write_all(text.as_bytes());
    }
}

/// Note which controls the events act on. Called by the story `frame` helpers
/// before each frame, so ids come from the widgets of the previous frame,
/// which is what a real click lands on.
pub(crate) fn record_touches(ctx: &egui::Context, app: &App, events: &[egui::Event]) {
    if let Some(path) = std::env::var_os("PCBCRAFT_E2E_TOUCH_LOG") {
        record_touches_to(Path::new(&path), ctx, app, events);
    }
}

pub(crate) fn record_touches_to(
    path: &Path,
    ctx: &egui::Context,
    app: &App,
    events: &[egui::Event],
) {
    // Most frames only move the pointer or let the page settle. Listing every control
    // is slow, so it waits for an event that can touch one.
    let can_touch = events.iter().any(|event| {
        matches!(
            event,
            egui::Event::PointerButton { pressed: true, .. }
                | egui::Event::Text(_)
                | egui::Event::Key { pressed: true, .. }
        )
    });
    if !can_touch {
        return;
    }
    let found = controls(ctx, app);
    let mut ids = BTreeSet::new();
    for event in events {
        let hit = match event {
            egui::Event::PointerButton {
                pos, pressed: true, ..
            } => {
                let top = ctx.layer_id_at(*pos);
                found
                    .iter()
                    .rev()
                    .find(|c| c.enabled && c.rect.contains(*pos) && Some(c.layer) == top)
                    .cloned()
            }
            egui::Event::Text(_) | egui::Event::Key { pressed: true, .. } => {
                let focused = ctx.memory(|m| m.focused());
                found.iter().find(|c| Some(c.widget) == focused).cloned()
            }
            _ => None,
        };
        if let Some(Control { id: Some(id), .. }) = hit {
            ids.insert(id);
        }
    }
    append(path, &ids.into_iter().collect::<Vec<_>>());
}

fn sample_app(tab: Option<&str>) -> App {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, tab);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app
}

fn settle(ctx: &egui::Context, app: &mut App) {
    for _ in 0..3 {
        frame(ctx, app, vec![], egui::Modifiers::NONE);
    }
}

/// Hover the control and say whether a tooltip appeared. The hover runs on a
/// screen tall enough for the whole page, so a control below the usual fold
/// still has an area to hover (#520).
///
/// A frame of a whole page is slow and the walk hovers thousands of controls,
/// so a quick look comes first and only the longer look can say no.
fn shows_tooltip(ctx: &egui::Context, app: &mut App, control: &Control) -> bool {
    TALL_SCREEN.with(|tall| tall.set(true));
    let shown = shows_tooltip_on_tall_screen(ctx, app, control);
    TALL_SCREEN.with(|tall| tall.set(false));
    shown
}

/// Most controls answer when the pointer comes straight from the control before, which
/// takes half the frames. Only one that does not answer is hovered again from a clean page,
/// so a control is reported without a tooltip on the same evidence as ever.
fn shows_tooltip_on_tall_screen(ctx: &egui::Context, app: &mut App, control: &Control) -> bool {
    shows_tooltip_straight_away(ctx, app, control)
        || shows_tooltip_from_a_clean_page(ctx, app, control)
}

/// The control in the last frame with both the widget id and the name of `control`.
/// Widget ids can shift while the pointer is on a canvas, so the id alone is not enough.
fn same_control(ctx: &egui::Context, app: &App, control: &Control) -> Option<Control> {
    controls(ctx, app)
        .into_iter()
        .find(|c| c.widget == control.widget && c.id == control.id)
}

/// Whether the last frame painted a tooltip that belongs to `widget`.
fn tooltip_is_open(ctx: &egui::Context, widget: egui::Id) -> bool {
    ctx.viewport(|v| v.this_pass.tooltips.widget_tooltips.contains_key(&widget))
}

/// Paint one frame with the pointer at `pos`.
fn hover(ctx: &egui::Context, app: &mut App, pos: egui::Pos2) {
    frame(
        ctx,
        app,
        vec![egui::Event::PointerMoved(pos)],
        egui::Modifiers::NONE,
    );
}

/// Hover `control` without taking the pointer off the page first. `true` is proof of its
/// tooltip; `false` only means the control must be hovered again from a clean page.
/// The first frame can still belong to the tooltip of the control before, so there are two.
fn shows_tooltip_straight_away(ctx: &egui::Context, app: &mut App, control: &Control) -> bool {
    let Some(before) = same_control(ctx, app, control) else {
        return false;
    };
    let pos = before.rect.center();
    (0..2).any(|_| {
        hover(ctx, app, pos);
        tooltip_is_open(ctx, control.widget)
            && same_control(ctx, app, control).is_some_and(|after| after.rect.contains(pos))
    })
}

/// Hover `control` after the pointer has left the page. The control is looked up again
/// then, because panels can still be moving when the page is first listed.
fn shows_tooltip_from_a_clean_page(ctx: &egui::Context, app: &mut App, control: &Control) -> bool {
    // Clear the previous control's tooltip first: it can sit over this control.
    for _ in 0..2 {
        frame(
            ctx,
            app,
            vec![egui::Event::PointerGone],
            egui::Modifiers::NONE,
        );
    }
    let rect = controls(ctx, app)
        .into_iter()
        .find(|c| c.widget == control.widget)
        .map_or(control.rect, |c| c.rect);
    if rect.width() < 1.0 || rect.height() < 1.0 {
        return false;
    }
    // Every frame counts, as in the quick look. Most hints show in the first.
    // A button drawn only under the pointer exists after the first frame and
    // is hovered in the second, so its hint needs a third.
    (0..3).any(|_| {
        hover(ctx, app, rect.center());
        tooltip_is_open(ctx, control.widget)
    })
}

/// The Analyze entry a walk page name stands for, so each of the ten pages is listed.
pub(crate) fn analyze_entry(name: &str) -> Option<analyze::Entry> {
    use analyze::Entry;
    Some(match name {
        "analyze-scope" => Entry::Scope,
        "analyze-checks" => Entry::ElectricalChecks,
        "analyze-net-classes" => Entry::NetClasses,
        "analyze-pdn" => Entry::PdnImpedance,
        "analyze-reflections" => Entry::Reflections,
        "analyze-rf" => Entry::Rf,
        "analyze-antenna" => Entry::Antenna,
        "analyze-firmware" => Entry::Firmware,
        "analyze-hitl" => Entry::HardwareLink,
        "analyze-ide-link" => Entry::IdeLink,
        "analyze-pending" => Entry::Rails,
        "analyze-rules" => Entry::RuleSets,
        _ => return None,
    })
}

/// Which pages each walk shard paints on hosted runners. The Layout tab and the same tab
/// with the Findings sheet open are in different shards, so neither hovers both.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum WalkShard {
    Tabs,
    Pcb,
    Board,
    Checks,
    AnalyzeScope,
    AnalyzeRest,
    Library,
    Preferences,
}

impl WalkShard {
    pub(crate) const ALL: [Self; 8] = [
        Self::Tabs,
        Self::Pcb,
        Self::Board,
        Self::Checks,
        Self::AnalyzeScope,
        Self::AnalyzeRest,
        Self::Library,
        Self::Preferences,
    ];

    /// Pages in this shard; the budget test uses the counts.
    pub(crate) fn page_count(self) -> usize {
        self.pages().len()
    }

    fn pages(self) -> &'static [(&'static str, Option<&'static str>, Option<Tab>)] {
        match self {
            Self::Tabs => &[
                ("files", None, Some(Tab::Files)),
                ("schematic", None, Some(Tab::Schematic)),
            ],
            Self::Pcb => &[("pcb", None, Some(Tab::Pcb))],
            Self::Board => &[
                ("3d", None, Some(Tab::Board3d)),
                ("settings", None, Some(Tab::Settings)),
            ],
            Self::Checks => &[("checks", None, Some(Tab::Pcb))],
            Self::AnalyzeScope => &[
                ("analyze-scope", None, Some(Tab::Analyze)),
                ("analyze-checks", None, Some(Tab::Analyze)),
                ("analyze-net-classes", None, Some(Tab::Analyze)),
                ("analyze-pdn", None, Some(Tab::Analyze)),
                ("analyze-reflections", None, Some(Tab::Analyze)),
                ("analyze-rf", None, Some(Tab::Analyze)),
            ],
            Self::AnalyzeRest => &[
                ("analyze-antenna", None, Some(Tab::Analyze)),
                ("analyze-firmware", None, Some(Tab::Analyze)),
                ("analyze-hitl", None, Some(Tab::Analyze)),
                ("analyze-ide-link", None, Some(Tab::Analyze)),
                ("analyze-pending", None, Some(Tab::Analyze)),
                ("analyze-rules", None, Some(Tab::Analyze)),
            ],
            Self::Library => &[
                ("library-sources", Some("libraries"), None),
                ("library-collections", Some("project-library"), None),
                ("library-editor", Some("symbol-editor"), None),
            ],
            Self::Preferences => &[
                ("preferences-appearance", None, Some(Tab::Pcb)),
                ("preferences-language", None, Some(Tab::Pcb)),
                ("preferences-libraries", None, Some(Tab::Pcb)),
                ("preferences-keys", None, Some(Tab::Pcb)),
                ("preferences-assistant", None, Some(Tab::Pcb)),
            ],
        }
    }
}

pub(crate) fn walk_page_specs() -> Vec<(&'static str, Option<&'static str>, Option<Tab>)> {
    WalkShard::ALL
        .iter()
        .flat_map(|shard| shard.pages().iter().copied())
        .collect()
}

/// Keeps the first rectangle for each control id when combining two paint passes.
fn merge_listed_controls(mut base: Vec<Control>, extra: Vec<Control>) -> Vec<Control> {
    let mut seen: BTreeSet<String> = base.iter().filter_map(|c| c.id.clone()).collect();
    for control in extra {
        let Some(id) = control.id.as_ref() else {
            base.push(control);
            continue;
        };
        if seen.insert(id.clone()) {
            base.push(control);
        }
    }
    base
}

pub(crate) fn walk_ctx() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.all_styles_mut(|style| {
        style.interaction.tooltip_delay = 0.0;
        style.interaction.tooltip_grace_time = 0.0;
        style.interaction.show_tooltips_only_when_still = false;
    });
    ctx
}

/// Minimap preference states used on schematic and layout audit walk pages.
#[derive(Clone, Copy)]
enum MinimapWalkPhase {
    Popover,
    Pinned,
}

fn minimap_walk_tab_key(app: &App) -> Option<&'static str> {
    match app.tab {
        Tab::Pcb => Some("layout"),
        Tab::Schematic => Some("schematic"),
        _ => None,
    }
}

fn apply_minimap_walk_phase(app: &mut App, name: &str, phase: MinimapWalkPhase) {
    let Some(tab_key) = minimap_walk_tab_key(app) else {
        return;
    };
    let mut prefs = app.map_prefs();
    match phase {
        MinimapWalkPhase::Popover => {
            prefs.pinned = false;
            app.preferences
                .minimap
                .insert(tab_key.to_owned(), prefs.clamped());
            app.minimap.click_open = true;
            app.minimap.hover_open = true;
            app.minimap.ejected = false;
        }
        MinimapWalkPhase::Pinned => {
            prefs.pinned = true;
            app.preferences
                .minimap
                .insert(tab_key.to_owned(), prefs.clamped());
            app.minimap.click_open = false;
            app.minimap.hover_open = false;
            if name == "schematic" {
                app.minimap.ejected = true;
            }
        }
    }
}

/// Error text when a library audit page never finishes loading.
pub(crate) fn audit_library_page_load_error(page: &str) -> String {
    format!("library page `{page}`: the library read did not finish")
}

/// Stops the audit walk when library sources never become ready on a library page.
pub(crate) fn audit_fail_if_library_sources_not_ready(
    page: &str,
    ready: bool,
) -> Result<(), String> {
    if ready {
        Ok(())
    } else {
        Err(audit_library_page_load_error(page))
    }
}

/// Stops the audit walk when the collection browser never finishes reading.
pub(crate) fn audit_fail_if_library_read_not_ready(
    page: &str,
    read: Result<(), String>,
) -> Result<(), String> {
    read.map_err(|_| audit_library_page_load_error(page))
}

/// Puts the page into the state the walk lists, without recording controls yet.
/// Says whether the page is a dialog, or fails when a library page never loads.
fn prepare_walk_page(ctx: &egui::Context, app: &mut App, name: &str) -> Result<bool, String> {
    if name == "checks" {
        app.open_sheet(crate::bottom_sheet::SheetTab::Findings);
    }
    // The context is shared by the pages, so the last hover of the page before
    // can leave the pointer on this page's canvas. The cursor position and
    // modifier hint in the status bar exist only while it is there, and they
    // vanish (shifting the ids beside them) as soon as it leaves to hover one.
    frame(
        ctx,
        app,
        vec![egui::Event::PointerGone],
        egui::Modifiers::NONE,
    );
    // A Preferences page is the dialog over the Layout tab; only what the dialog draws counts.
    let dialog = name.starts_with("preferences-") && app.capture_preferences(name);
    if matches!(app.tab, Tab::Schematic | Tab::Pcb) {
        app.minimap.click_open = true;
    }
    TALL_SCREEN.with(|tall| tall.set(true));
    settle(ctx, app);
    // A pinned layer view paints the unpin button. Set it directly: stepping
    // with PageDown would change the status bar names the word limit reads.
    if name == "pcb" {
        app.pinned_view = Some(crate::draw_target::Target::Silk(
            crate::draw_target::Side::Top,
        ));
        settle(ctx, app);
    }
    if name == "library-collections" {
        app.open_library_browse();
        app.library.poll();
        if app.library.catalog.is_none() && app.library.pending.is_none() {
            app.library.request(ctx, "library.catalog", json!({}));
        }
        if app.library.sources.is_none() && app.library.pending.is_none() {
            app.library.request(ctx, "library.sources", json!({}));
        }
    }
    if name == "library-sources" || name == "preferences-libraries" || name == "library-collections"
    {
        audit_fail_if_library_sources_not_ready(
            name,
            super::support::waits_until(ctx, app, |app| {
                app.library.sources.is_some() && app.library.pending.is_none()
            }),
        )?;
        settle(ctx, app);
    }
    if name == "library-collections" {
        audit_fail_if_library_read_not_ready(
            name,
            super::support::waits_for_library_read(ctx, app),
        )?;
        settle(ctx, app);
    }
    Ok(dialog)
}

/// One paint pass on a walk page. Tooltip checks run while the matching phase is active.
struct WalkListPass {
    minimap: Option<MinimapWalkPhase>,
    controls: Vec<Control>,
}

fn dialog_layer_controls(listed: &mut Vec<Control>) {
    let layer = listed
        .iter()
        .find(|c| c.id.as_deref() == Some("tab:Appearance"))
        .map(|c| c.layer);
    listed.retain(|c| Some(c.layer) == layer);
}

fn listed_walk_passes(
    ctx: &egui::Context,
    app: &mut App,
    name: &str,
) -> Result<Vec<WalkListPass>, String> {
    let dialog = prepare_walk_page(ctx, app, name)?;
    // A dialog page lists only the dialog, so it has no map states to walk.
    let has_map = !dialog && crate::minimap::EJECTABLE && minimap_walk_tab_key(app).is_some();
    let mut passes = if has_map {
        apply_minimap_walk_phase(app, name, MinimapWalkPhase::Popover);
        settle(ctx, app);
        let popover = controls(ctx, app);
        apply_minimap_walk_phase(app, name, MinimapWalkPhase::Pinned);
        settle(ctx, app);
        let pinned = controls(ctx, app);
        vec![
            WalkListPass {
                minimap: Some(MinimapWalkPhase::Popover),
                controls: popover,
            },
            WalkListPass {
                minimap: Some(MinimapWalkPhase::Pinned),
                controls: pinned,
            },
        ]
    } else {
        vec![WalkListPass {
            minimap: None,
            controls: controls(ctx, app),
        }]
    };
    TALL_SCREEN.with(|tall| tall.set(false));
    if dialog {
        for pass in &mut passes {
            dialog_layer_controls(&mut pass.controls);
        }
    }
    Ok(passes)
}

/// Lists the enabled interactive controls the audit walk paints on one page.
pub(crate) fn listed_walk_controls(
    ctx: &egui::Context,
    app: &mut App,
    name: &str,
) -> Result<Vec<Control>, String> {
    let mut listed = Vec::new();
    for pass in listed_walk_passes(ctx, app, name)? {
        listed = merge_listed_controls(listed, pass.controls);
    }
    Ok(listed)
}

/// Paint each page of `shard`, record its controls and check each for a tooltip.
fn walk_shard(path: &Path, shard: WalkShard) -> Result<(), String> {
    let ctx = walk_ctx();
    let pages = shard.pages();
    let mut painted: BTreeMap<String, &str> = BTreeMap::new();
    let mut no_tip: BTreeMap<String, String> = BTreeMap::new();
    let mut unnamed: BTreeMap<String, usize> = BTreeMap::new();
    for (name, arg, tab) in pages {
        let mut app = sample_app(*arg);
        if let Some(tab) = *tab {
            app.tab = tab;
        }
        if let Some(entry) = analyze_entry(name) {
            app.analyze.entry = entry;
            if entry == analyze::Entry::NetClasses {
                app.tool_call(
                    "netclass.add",
                    json!({"name": "High speed", "clearance": 0.15, "width": 0.15}),
                );
                // The status bar item is unnamed while the message is empty.
                app.message = t!("status.done.sample_design");
            }
        }
        let passes = listed_walk_passes(&ctx, &mut app, name)?;
        let mut listed = Vec::new();
        for pass in &passes {
            listed = merge_listed_controls(listed, pass.controls.clone());
        }
        let mut tooltip_checked = BTreeSet::new();
        for control in listed {
            if !control.enabled {
                continue;
            }
            let Some(id) = control.id.clone() else {
                let key = format!(
                    "{} on {name} at {:.0},{:.0}",
                    control.kind, control.rect.min.x, control.rect.min.y
                );
                *unnamed.entry(key).or_default() += 1;
                continue;
            };
            painted.entry(id).or_insert(*name);
        }
        for pass in passes {
            if let Some(phase) = pass.minimap {
                apply_minimap_walk_phase(&mut app, name, phase);
                settle(&ctx, &mut app);
            }
            for control in pass.controls {
                if !control.enabled {
                    continue;
                }
                let Some(id) = control.id.clone() else {
                    continue;
                };
                if !tooltip_checked.insert(id.clone()) || no_tip.contains_key(&id) {
                    continue;
                }
                if !shows_tooltip(&ctx, &mut app, &control) {
                    no_tip.insert(id, (*name).to_owned());
                }
            }
        }
    }
    let mut lines: Vec<String> = painted
        .iter()
        .map(|(id, page)| format!("P\t{id}\t{page}"))
        .collect();
    lines.extend(no_tip.iter().map(|(id, page)| format!("T\t{id}\t{page}")));
    lines.extend(unnamed.keys().map(|key| format!("N\t{key}")));
    append(path, &lines);
    Ok(())
}

const BUTTON_LABEL_EXEMPTIONS: &str = include_str!("button-label-exemptions.txt");

fn button_label_exemptions() -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    for (number, line) in BUTTON_LABEL_EXEMPTIONS.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((id, reason)) = line.split_once('|') else {
            return Err(format!(
                "button-label-exemptions.txt line {}: expected `id | reason`",
                number + 1
            ));
        };
        let id = id.trim();
        let reason = reason.trim();
        if id.is_empty() || reason.is_empty() {
            return Err(format!(
                "button-label-exemptions.txt line {}: id and reason are required",
                number + 1
            ));
        }
        out.push((id.to_owned(), reason.to_owned()));
    }
    Ok(out)
}

fn button_label_matches_pattern(pattern: &str, id: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some(prefix) => id.starts_with(prefix),
        None => pattern == id,
    }
}

fn button_label_exempt(exempt: &[(String, String)], id: &str) -> bool {
    exempt
        .iter()
        .any(|(pattern, _)| button_label_matches_pattern(pattern, id))
}

fn button_label_words(label: &str) -> usize {
    label.split_whitespace().filter(|w| !w.is_empty()).count()
}

fn control_spoken_label(control: &Control) -> Option<String> {
    LABELS.with(|labels| {
        labels
            .borrow()
            .get(&control.widget.value())
            .and_then(|(_, label, _)| label.clone())
    })
}

/// Every button on audit walk pages has at most three words in its accessible name.
///
/// The walk lists controls as `button:` plus the name from `widget_info`, which can differ
/// from the glyphs painted on screen (for example two Apply buttons named Apply thickness
/// and Apply substrate).
#[test]
fn no_button_label_is_longer_than_three_words() -> Result<(), String> {
    let exempt = button_label_exemptions()?;
    let ctx = walk_ctx();
    let mut seen = BTreeSet::new();
    let mut button_ids = Vec::new();
    let mut problems = Vec::new();
    for (name, arg, tab) in walk_page_specs() {
        let mut app = sample_app(arg);
        if let Some(tab) = tab {
            app.tab = tab;
        }
        if let Some(entry) = analyze_entry(name) {
            app.analyze.entry = entry;
            if entry == analyze::Entry::NetClasses {
                app.tool_call(
                    "netclass.add",
                    json!({"name": "High speed", "clearance": 0.15, "width": 0.15}),
                );
                app.message = t!("status.done.sample_design");
            }
        }
        if name.starts_with("preferences-") {
            let _ = app.capture_preferences(name);
        }
        for control in listed_walk_controls(&ctx, &mut app, name)? {
            if control.kind != "button" && control.kind != "icon" {
                continue;
            }
            let Some(id) = control.id.as_ref() else {
                continue;
            };
            if !seen.insert(id.clone()) {
                continue;
            }
            button_ids.push(id.clone());
            let words = if control.kind == "button" {
                let Some(label) = id.strip_prefix("button:") else {
                    continue;
                };
                Some(button_label_words(label))
            } else {
                control_spoken_label(&control).map(|spoken| button_label_words(&spoken))
            };
            let Some(words) = words else {
                if control.kind == "icon" {
                    problems.push(format!(
                        "{id} on {name} has no spoken accessible name in the walk"
                    ));
                }
                continue;
            };
            if button_label_exempt(&exempt, id) {
                if words <= 3 {
                    problems.push(format!(
                        "{id} is exempt in button-label-exemptions.txt but its spoken name has only {words} words; remove the line"
                    ));
                }
                continue;
            }
            if words > 3 {
                problems.push(format!(
                    "{id} on {name} has {words} words in its spoken name"
                ));
            }
        }
    }
    for (pattern, _) in &exempt {
        if !button_ids
            .iter()
            .any(|id| button_label_matches_pattern(pattern, id))
        {
            problems.push(format!(
                "stale exemption in button-label-exemptions.txt: {pattern}"
            ));
        }
    }
    if problems.is_empty() {
        Ok(())
    } else {
        problems.sort();
        problems.dedup();
        Err(format!(
            "{} button label problems; shorten each long name, remove stale exemptions, or add `id | reason` to button-label-exemptions.txt:\n{}",
            problems.len(),
            problems.join("\n")
        ))
    }
}

#[test]
fn no_page_is_walked_by_two_shards() {
    let mut seen = BTreeSet::new();
    let twice: Vec<&str> = walk_page_specs()
        .into_iter()
        .map(|(name, _, _)| name)
        .filter(|name| !seen.insert(*name))
        .collect();
    assert!(
        twice.is_empty(),
        "each page belongs to exactly one shard, but these are listed again: {twice:?}"
    );
}

/// The walk trusts a yes of the quick look, so the longer look must agree, and
/// the quick look must answer for most controls or the walk runs out of time.
#[test]
fn the_quick_tooltip_look_agrees_with_the_longer_one() -> Result<(), String> {
    let ctx = walk_ctx();
    let mut app = sample_app(None);
    app.tab = Tab::Board3d;
    let listed: Vec<Control> = listed_walk_controls(&ctx, &mut app, "3d")?
        .into_iter()
        .filter(|c| c.enabled && c.id.is_some())
        .collect();
    let _tall = super::support::TallScope::enter();
    // Both looks at one control run back to back: part models load on a worker
    // thread, so the page can change between the first control and the last.
    let mut quick = 0usize;
    let mut wrong = Vec::new();
    for control in &listed {
        if !shows_tooltip_straight_away(&ctx, &mut app, control) {
            continue;
        }
        quick += 1;
        if !shows_tooltip_from_a_clean_page(&ctx, &mut app, control) {
            wrong.push(control.id.clone());
        }
    }
    if quick * 2 <= listed.len() {
        return Err(format!(
            "the quick look found a tooltip on only {quick} of the {} controls of the 3D page",
            listed.len()
        ));
    }
    if wrong.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "the quick look saw a tooltip the longer look does not see: {wrong:?}"
        ))
    }
}

fn control_ids_from_docs_inventory() -> Result<BTreeSet<String>, String> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/icons.md");
    let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let mut out = BTreeSet::new();
    let mut in_table = false;
    for line in text.lines() {
        if line.starts_with("## ") {
            in_table = false;
        }
        if line.contains("| Control id |") {
            in_table = true;
            continue;
        }
        if !in_table {
            continue;
        }
        let Some(rest) = line.strip_prefix('|') else {
            continue;
        };
        let cols: Vec<_> = rest.split('|').map(str::trim).collect();
        if cols.len() < 4 || cols[0] == "Control id" || cols[0].starts_with("---") {
            continue;
        }
        out.insert(cols[0].to_owned());
    }
    Ok(out)
}

/// Control ids marked `icon` in the shared-set table of `docs/icons.md`.
fn icon_only_ids_from_docs() -> Result<BTreeSet<String>, String> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/icons.md");
    let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let mut out = BTreeSet::new();
    let mut in_shared = false;
    for line in text.lines() {
        if line.starts_with("## Shared set controls") {
            in_shared = true;
            continue;
        }
        if in_shared && line.starts_with("## ") {
            break;
        }
        let Some(rest) = line.strip_prefix('|') else {
            continue;
        };
        let cols: Vec<_> = rest.split('|').map(str::trim).collect();
        if cols.len() < 4 || cols[0] == "Control id" || cols[0].starts_with("---") {
            continue;
        }
        if cols[2] == "icon" {
            out.insert(cols[0].to_owned());
        }
    }
    Ok(out)
}

fn icon_only_controls_with_tooltips(
    ctx: &egui::Context,
    app: &mut App,
    want: BTreeSet<String>,
    where_: &str,
) -> Result<(), String> {
    let missing_rects: Vec<String> = want
        .iter()
        .filter(|id| !app.icon_rects.contains_key(*id))
        .cloned()
        .collect();
    if !missing_rects.is_empty() {
        return Err(format!(
            "icon-only controls {where_} were not published through record_icon: {missing_rects:?}"
        ));
    }
    let on_screen: Vec<String> = want.into_iter().collect();
    let n_on_screen = on_screen.len();
    let mut checked = 0usize;
    let mut missing = Vec::new();
    for id in on_screen {
        let key = format!("icon:{id}");
        let listed = controls(ctx, app);
        let Some(control) = listed
            .into_iter()
            .find(|c| c.id.as_deref() == Some(key.as_str()))
        else {
            return Err(format!(
                "icon-only control {id} was painted {where_} but did not appear in the control list"
            ));
        };
        checked += 1;
        // Hover on the screen the control was found on. A button a card shows
        // only under the pointer would be somewhere else on the tall screen.
        if !shows_tooltip_from_a_clean_page(ctx, app, &control) {
            missing.push(id);
        }
    }
    assert_eq!(
        checked, n_on_screen,
        "every published icon-only control {where_} should be hover-checked"
    );
    if missing.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "icon-only controls {where_} without a hover tooltip: {missing:?}"
        ))
    }
}

fn filter_icon_ids(ids: &BTreeSet<String>, prefix: &str) -> BTreeSet<String> {
    ids.iter()
        .filter(|id| id.starts_with(prefix))
        .cloned()
        .collect()
}

fn require_icon_inventory(ids: &BTreeSet<String>, what: &str) -> Result<(), String> {
    if ids.is_empty() {
        Err(format!(
            "docs/icons.md lists no icon-only {what} controls in the shared-set table"
        ))
    } else {
        Ok(())
    }
}

fn snapshot_recorded_icons(app: &App) -> BTreeSet<String> {
    app.icon_rects.keys().cloned().collect()
}

/// Card key of the built-in resistor, which ends the ids of the buttons on its card.
const RESISTOR_KEY: &str = "built-in/resistor";

/// True for a library card button whose row in `docs/icons.md` is its id without the card key.
fn is_documented_card_control(catalog: &BTreeSet<String>, id: &str) -> bool {
    catalog
        .iter()
        .filter(|row| row.starts_with("library-card-"))
        .any(|row| {
            id.strip_prefix(row.as_str())
                .is_some_and(|key| key.starts_with('-'))
        })
}

/// Documented layout, library, and 3D icon-only controls must show a hover tooltip
/// when their ids are published during the same walk pages the audit uses.
#[test]
fn documented_icon_only_controls_on_audit_walk_pages_have_tooltips() -> Result<(), String> {
    let inventory = icon_only_ids_from_docs()?;
    let mut app = sample_app(None);
    let ctx = walk_ctx();
    ctx.enable_accesskit();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    // The copper tools are on the row only while no part is picked.
    app.select(None);
    app.change_tab(Tab::Pcb);
    settle(&ctx, &mut app);
    let mut recorded = snapshot_recorded_icons(&app);
    assert!(
        recorded.contains("tool-zone"),
        "with nothing picked the Layout tool bar shows the copper tools: {recorded:?}"
    );
    app.select(Some(app.project.components[0].id));
    app.change_tab(Tab::Pcb);
    app.minimap.click_open = true;
    for _ in 0..5 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    app.pinned_view = Some(crate::draw_target::Target::Silk(
        crate::draw_target::Side::Top,
    ));
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    recorded.extend(snapshot_recorded_icons(&app));
    let mut layout = filter_icon_ids(&inventory, "canvas-");
    layout.extend(filter_icon_ids(&inventory, "handle-"));
    layout.extend(filter_icon_ids(&inventory, "layout-"));
    require_icon_inventory(&layout, "layout canvas and overlay")?;
    icon_only_controls_with_tooltips(&ctx, &mut app, layout, "on the layout tab")?;
    recorded.extend(snapshot_recorded_icons(&app));

    app.change_tab(Tab::Library);
    app.region().left_tab = "library".to_owned();
    for _ in 0..5 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let chips = filter_icon_ids(&inventory, "library-chip-");
    require_icon_inventory(&chips, "library filter chip")?;
    icon_only_controls_with_tooltips(&ctx, &mut app, chips, "in the library dock filters")?;
    recorded.extend(snapshot_recorded_icons(&app));
    let card = controls(&ctx, &app)
        .into_iter()
        .find(|c| {
            c.id.as_deref()
                .is_some_and(|id| id.contains("Resistor, Built in"))
        })
        .ok_or("a built-in resistor card should be on the Library tab")?;
    let center = card.rect.center();
    for _ in 0..2 {
        frame(
            &ctx,
            &mut app,
            vec![egui::Event::PointerMoved(center)],
            egui::Modifiers::NONE,
        );
    }
    let mut library_card = BTreeSet::new();
    library_card.insert(format!("library-card-star-{RESISTOR_KEY}"));
    icon_only_controls_with_tooltips(
        &ctx,
        &mut app,
        library_card,
        "on a hovered library card star button",
    )?;
    recorded.extend(snapshot_recorded_icons(&app));

    app.change_tab(Tab::Schematic);
    app.region().left_tab = "library".to_owned();
    for _ in 0..5 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let card = controls(&ctx, &app)
        .into_iter()
        .find(|c| {
            c.id.as_deref()
                .is_some_and(|id| id.contains("Resistor, Built in"))
        })
        .ok_or("a built-in resistor card should appear beside the schematic")?;
    let center = card.rect.center();
    for _ in 0..2 {
        frame(
            &ctx,
            &mut app,
            vec![egui::Event::PointerMoved(center)],
            egui::Modifiers::NONE,
        );
    }
    let mut schematic_card = BTreeSet::new();
    for kind in ["star", "open", "place"] {
        schematic_card.insert(format!("library-card-{kind}-{RESISTOR_KEY}"));
    }
    icon_only_controls_with_tooltips(
        &ctx,
        &mut app,
        schematic_card,
        "on a hovered library card beside the schematic",
    )?;
    recorded.extend(snapshot_recorded_icons(&app));

    app.change_tab(Tab::Board3d);
    for _ in 0..5 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let board3d = filter_icon_ids(&inventory, "board3d-");
    require_icon_inventory(&board3d, "3D view")?;
    icon_only_controls_with_tooltips(&ctx, &mut app, board3d, "on the 3D view")?;
    recorded.extend(snapshot_recorded_icons(&app));

    let catalog = control_ids_from_docs_inventory()?;
    let mut stray: Vec<String> = recorded
        .iter()
        .filter(|id| {
            !catalog.contains(*id)
                && !is_documented_card_control(&catalog, id)
                && !id.starts_with("minimap-sheet-")
                && !id.starts_with("minimap-chip-")
        })
        .cloned()
        .collect();
    stray.sort();
    if stray.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "record_icon published ids that are missing from docs/icons.md: {stray:?}"
        ))
    }
}

fn e2e_audit_walk_shard(shard: WalkShard) -> Result<(), String> {
    if let Some(path) = std::env::var_os("PCBCRAFT_E2E_WALK_LOG") {
        walk_shard(Path::new(&path), shard)?;
    }
    Ok(())
}

/// Part of `cargo xtask e2e`: Files and Schematic. Target under 90 s on hosted runners.
#[test]
fn e2e_audit_walk_tabs() -> Result<(), String> {
    e2e_audit_walk_shard(WalkShard::Tabs)
}

/// Part of `cargo xtask e2e`: Layout canvas. Target under 90 s on hosted runners.
#[test]
fn e2e_audit_walk_pcb() -> Result<(), String> {
    e2e_audit_walk_shard(WalkShard::Pcb)
}

/// Part of `cargo xtask e2e`: 3D and Settings. Target under 90 s on hosted runners.
#[test]
fn e2e_audit_walk_board() -> Result<(), String> {
    e2e_audit_walk_shard(WalkShard::Board)
}

/// Part of `cargo xtask e2e`: Manufacture findings. Target under 90 s on hosted runners.
#[test]
fn e2e_audit_walk_checks() -> Result<(), String> {
    e2e_audit_walk_shard(WalkShard::Checks)
}

/// Part of `cargo xtask e2e`: first Analyze entry pages. Target under 90 s on hosted runners.
#[test]
fn e2e_audit_walk_analyze_scope() -> Result<(), String> {
    e2e_audit_walk_shard(WalkShard::AnalyzeScope)
}

/// Part of `cargo xtask e2e`: remaining Analyze entry pages. Target under 90 s on hosted runners.
#[test]
fn e2e_audit_walk_analyze_rest() -> Result<(), String> {
    e2e_audit_walk_shard(WalkShard::AnalyzeRest)
}

/// Part of `cargo xtask e2e`: Library dock pages. Target under 90 s on hosted runners.
#[test]
fn e2e_audit_walk_library() -> Result<(), String> {
    e2e_audit_walk_shard(WalkShard::Library)
}

/// Part of `cargo xtask e2e`: Preferences sheets. Target under 90 s on hosted runners.
#[test]
fn e2e_audit_walk_preferences() -> Result<(), String> {
    e2e_audit_walk_shard(WalkShard::Preferences)
}

fn expect_audit_library_page_load_failure(
    page: &str,
    result: Result<Vec<Control>, String>,
) -> Result<(), String> {
    match result {
        Err(msg) => {
            if !msg.contains(page) {
                return Err(format!("failure should name the page `{page}`: {msg}"));
            }
            if !msg.contains("library read did not finish") {
                return Err(format!(
                    "failure should say the library read did not finish: {msg}"
                ));
            }
            Ok(())
        }
        Ok(_) => Err(format!(
            "listed_walk_controls should fail when library waits time out on {page}"
        )),
    }
}

#[test]
fn audit_walk_stops_when_library_sources_wait_times_out_on_library_sources() -> Result<(), String> {
    let ctx = walk_ctx();
    let mut app = sample_app(Some("libraries"));
    let (release_send, release_wait) = std::sync::mpsc::channel();
    app.library.worker_send_hold = Some(release_wait);
    let result = with_worker_answer_limit(std::time::Duration::ZERO, || {
        expect_audit_library_page_load_failure(
            "library-sources",
            listed_walk_controls(&ctx, &mut app, "library-sources"),
        )
    });
    drop(release_send);
    result
}

#[test]
fn audit_walk_stops_when_library_read_wait_times_out_on_library_collections() -> Result<(), String>
{
    let ctx = walk_ctx();
    let mut app = sample_app(Some("project-library"));
    app.library.sources = Some(json!({"sources": []}));
    app.library.catalog = Some(json!({
        "symbol_libraries": [],
        "footprint_libraries": []
    }));
    with_worker_answer_limit(std::time::Duration::ZERO, || {
        expect_audit_library_page_load_failure(
            "library-collections",
            listed_walk_controls(&ctx, &mut app, "library-collections"),
        )
    })
}

#[test]
fn the_quick_tooltip_check_never_passes_a_control_the_full_check_fails() -> Result<(), String> {
    let ctx = walk_ctx();
    let mut app = sample_app(None);
    app.tab = Tab::Files;
    let listed = listed_walk_controls(&ctx, &mut app, "files")?;
    TALL_SCREEN.with(|tall| tall.set(true));
    let mut quick_hits = 0;
    let mut problems = Vec::new();
    for control in listed
        .iter()
        .filter(|c| c.enabled && c.id.is_some())
        .take(8)
    {
        let quick = shows_tooltip_straight_away(&ctx, &mut app, control);
        let full = shows_tooltip_from_a_clean_page(&ctx, &mut app, control);
        if quick {
            quick_hits += 1;
            if !full {
                problems.push(format!(
                    "{:?} passed only the quick tooltip check",
                    control.id
                ));
            }
        }
        let other = Control {
            id: Some("button:Not on this page".to_owned()),
            ..control.clone()
        };
        if shows_tooltip_straight_away(&ctx, &mut app, &other) {
            problems.push(format!(
                "the tooltip of {:?} was credited to a control with another name",
                control.id
            ));
        }
    }
    TALL_SCREEN.with(|tall| tall.set(false));
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert!(
        quick_hits > 0,
        "the quick check should find at least one tooltip on the Files page"
    );
    Ok(())
}

#[test]
fn story_run_records_touched_ids() -> Result<(), String> {
    let dir = std::env::temp_dir().join(format!("pcbcraft-touch-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let log = dir.join("touch.log");
    let _ = std::fs::remove_file(&log);
    let ctx = egui::Context::default();
    let mut app = sample_app(None);
    settle(&ctx, &mut app);
    let target = controls(&ctx, &app)
        .into_iter()
        .find(|c| c.enabled && c.id.is_some())
        .ok_or("the app painted no named control")?;
    let pos = target.rect.center();
    let press = egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    };
    record_touches_to(&log, &ctx, &app, &[egui::Event::PointerMoved(pos), press]);
    let text = std::fs::read_to_string(&log).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_dir_all(&dir);
    let want = target.id.unwrap_or_default();
    assert!(
        text.lines().any(|l| !l.is_empty()),
        "pressing {want} should log a control id"
    );
    Ok(())
}

#[test]
fn footer_zoom_readout_has_a_stable_name_on_board_tabs() -> Result<(), String> {
    let ctx = walk_ctx();
    const ZOOM_ID: &str = "button:Zoom level";
    for (tab, page) in [(Tab::Pcb, "pcb"), (Tab::Schematic, "schematic")] {
        let mut app = sample_app(None);
        app.tab = tab;
        let named = listed_walk_controls(&ctx, &mut app, page)?
            .into_iter()
            .any(|c| c.enabled && c.id.as_deref() == Some(ZOOM_ID));
        assert!(
            named,
            "the status bar zoom readout should be {ZOOM_ID} on the {page} walk page"
        );
    }
    Ok(())
}
