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
use super::support::{TALL_SCREEN, create_app, frame, with_worker_answer_limit};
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
    let mut app = create_app(shared, Preferences::default(), None, tab);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app
}

fn settle(ctx: &egui::Context, app: &mut App) {
    for _ in 0..3 {
        frame(ctx, app, vec![], egui::Modifiers::NONE);
    }
}

/// Hover the control for two frames and say whether a tooltip appeared.
/// The control is looked up again after the pointer leaves, because panels
/// can still be moving when the page is first listed. The hover runs on a
/// screen tall enough for the whole page, so a control below the usual fold
/// still has an area to hover (#520).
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

/// Hover `control` without taking the pointer off the page first. `true` is proof of its
/// tooltip; `false` only means the control must be hovered again from a clean page.
///
/// # Rules
/// - Stops at the first frame that shows the tooltip. The second frame is for a control whose
///   tooltip waits until the one of the control before has closed.
fn shows_tooltip_straight_away(ctx: &egui::Context, app: &mut App, control: &Control) -> bool {
    let Some(before) = same_control(ctx, app, control) else {
        return false;
    };
    let pos = before.rect.center();
    for _ in 0..2 {
        frame(
            ctx,
            app,
            vec![egui::Event::PointerMoved(pos)],
            egui::Modifiers::NONE,
        );
        if tooltip_is_open(ctx, control.widget)
            && same_control(ctx, app, control).is_some_and(|after| after.rect.contains(pos))
        {
            return true;
        }
    }
    false
}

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
    for _ in 0..2 {
        frame(
            ctx,
            app,
            vec![egui::Event::PointerMoved(rect.center())],
            egui::Modifiers::NONE,
        );
    }
    tooltip_is_open(ctx, control.widget)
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
    Files,
    Schematic,
    SchematicRest,
    Pcb,
    Board,
    Checks,
    AnalyzeScope,
    AnalyzeRest,
    Library,
    Preferences,
}

impl WalkShard {
    pub(crate) const ALL: [Self; 10] = [
        Self::Files,
        Self::Schematic,
        Self::SchematicRest,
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
            Self::Files => &[("files", None, Some(Tab::Files))],
            Self::Schematic | Self::SchematicRest => &[("schematic", None, Some(Tab::Schematic))],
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

    /// Which share of enabled named controls on a page this shard hovers for tooltips.
    pub(crate) fn hover_part(self) -> (u32, u32) {
        match self {
            Self::Schematic => (0, 2),
            Self::SchematicRest => (1, 2),
            _ => (0, 1),
        }
    }
}

/// Enabled named control ids, sorted and de-duplicated.
fn distinct_enabled_named_control_ids(controls: &[Control]) -> Vec<String> {
    let mut ids = BTreeSet::new();
    for control in controls {
        if !control.enabled {
            continue;
        }
        let Some(id) = control.id.as_ref() else {
            continue;
        };
        ids.insert(id.clone());
    }
    ids.into_iter().collect()
}

/// Ids this shard hovers: `index % count == part` after de-duplication and sorting.
fn control_ids_to_hover(ids: &[String], part: u32, count: u32) -> BTreeSet<String> {
    ids.iter()
        .enumerate()
        .filter(|(index, _)| (*index as u32) % count == part)
        .map(|(_, id)| id.clone())
        .collect()
}

pub(crate) fn walk_page_specs() -> Vec<(&'static str, Option<&'static str>, Option<Tab>)> {
    WalkShard::ALL
        .iter()
        .flat_map(|shard| shard.pages().iter().copied())
        .collect()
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

/// Lists the enabled interactive controls the audit walk paints on one page.
pub(crate) fn listed_walk_controls(
    ctx: &egui::Context,
    app: &mut App,
    name: &str,
) -> Result<Vec<Control>, String> {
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
    let mut listed = controls(ctx, app);
    TALL_SCREEN.with(|tall| tall.set(false));
    if dialog {
        let layer = listed
            .iter()
            .find(|c| c.id.as_deref() == Some("tab:Appearance"))
            .map(|c| c.layer);
        listed.retain(|c| Some(c.layer) == layer);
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
        let listed = listed_walk_controls(&ctx, &mut app, name)?;
        let (hover_part, hover_count) = shard.hover_part();
        let hover_ids = control_ids_to_hover(
            &distinct_enabled_named_control_ids(&listed),
            hover_part,
            hover_count,
        );
        let mut checked = BTreeSet::new();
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
            painted.entry(id.clone()).or_insert(*name);
            if !hover_ids.contains(&id) {
                continue;
            }
            if !checked.insert(id.clone()) || no_tip.contains_key(&id) {
                continue;
            }
            if !shows_tooltip(&ctx, &mut app, &control) {
                no_tip.insert(id, (*name).to_owned());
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
    let mut painted_pages = BTreeSet::new();
    for (name, arg, tab) in walk_page_specs() {
        if !painted_pages.insert(name) {
            continue;
        }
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
            if control.kind != "button" {
                continue;
            }
            let Some(id) = control.id.as_ref() else {
                continue;
            };
            let Some(label) = id.strip_prefix("button:") else {
                continue;
            };
            if !seen.insert(id.clone()) {
                continue;
            }
            button_ids.push(id.clone());
            if button_label_exempt(&exempt, id) {
                continue;
            }
            let words = button_label_words(label);
            if words > 3 {
                problems.push(format!("button:{label} on {name} has {words} words"));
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
            "{} long button labels; shorten each or add `id | reason` to button-label-exemptions.txt:\n{}",
            problems.len(),
            problems.join("\n")
        ))
    }
}

fn e2e_audit_walk_shard(shard: WalkShard) -> Result<(), String> {
    if let Some(path) = std::env::var_os("PCBCRAFT_E2E_WALK_LOG") {
        walk_shard(Path::new(&path), shard)?;
    }
    Ok(())
}

/// Part of `cargo xtask e2e`: Files. Target under 90 s on hosted runners.
#[test]
fn e2e_audit_walk_files() -> Result<(), String> {
    e2e_audit_walk_shard(WalkShard::Files)
}

/// Part of `cargo xtask e2e`: Schematic. Target under 90 s on hosted runners.
#[test]
fn e2e_audit_walk_schematic() -> Result<(), String> {
    e2e_audit_walk_shard(WalkShard::Schematic)
}

/// Part of `cargo xtask e2e`: Schematic (second hover half). Target under 90 s on hosted runners.
#[test]
fn e2e_audit_walk_schematic_rest() -> Result<(), String> {
    e2e_audit_walk_shard(WalkShard::SchematicRest)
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
        let frames_before = ctx.cumulative_frame_nr();
        let quick = shows_tooltip_straight_away(&ctx, &mut app, control);
        let frames_between = ctx.cumulative_frame_nr();
        let full = shows_tooltip_from_a_clean_page(&ctx, &mut app, control);
        let quick_frames = frames_between - frames_before;
        let full_frames = ctx.cumulative_frame_nr() - frames_between;
        if quick {
            quick_hits += 1;
            if quick_frames >= full_frames {
                problems.push(format!(
                    "the quick tooltip check of {:?} took {quick_frames} frames and the full check {full_frames}, so it saves the page walks no time",
                    control.id
                ));
            }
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
fn walk_hover_halves_partition_distinct_control_ids_without_overlap() -> Result<(), String> {
    let controls_paint_order = [
        sample_walk_control("button:One", true),
        sample_walk_control("button:Two", true),
        sample_walk_control("button:One", true),
        sample_walk_control("button:Three", false),
        sample_walk_control("button:Four", true),
    ];
    let controls_reversed = [
        sample_walk_control("button:Four", true),
        sample_walk_control("button:Two", true),
        sample_walk_control("button:One", true),
        sample_walk_control("button:Three", false),
        sample_walk_control("button:One", true),
    ];
    let ids_paint = distinct_enabled_named_control_ids(&controls_paint_order);
    let ids_reversed = distinct_enabled_named_control_ids(&controls_reversed);
    if ids_paint != ids_reversed {
        return Err("distinct ids should not depend on paint order".into());
    }
    let first = control_ids_to_hover(&ids_paint, 0, 2);
    let second = control_ids_to_hover(&ids_paint, 1, 2);
    for (part, label) in [(0, "first"), (1, "second")] {
        let from_reversed = control_ids_to_hover(&ids_reversed, part, 2);
        let from_paint = control_ids_to_hover(&ids_paint, part, 2);
        if from_paint != from_reversed {
            return Err(format!(
                "{label} hover half changed with control list order"
            ));
        }
    }
    let ids = ids_paint;
    for id in &first {
        if second.contains(id) {
            return Err(format!("hover half overlap on {id}"));
        }
    }
    let covered: BTreeSet<_> = first.iter().chain(second.iter()).cloned().collect();
    let distinct: BTreeSet<_> = ids.iter().cloned().collect();
    if covered != distinct {
        return Err("hover halves should cover every distinct enabled named id".into());
    }
    let gap = first.len().abs_diff(second.len());
    if gap > 1 {
        return Err(format!(
            "hover half sizes should differ by at most one ({gap})"
        ));
    }
    Ok(())
}

fn sample_walk_control(id: &str, enabled: bool) -> Control {
    Control {
        id: Some(id.to_owned()),
        kind: "button".to_owned(),
        widget: egui::Id::NULL,
        layer: egui::LayerId::background(),
        rect: Rect::NOTHING,
        enabled,
    }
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
