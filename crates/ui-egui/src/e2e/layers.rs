//! End-to-end stories for the unified Layers tree: show and hide layers, focus, rename, inner
//! copper pairs and drawn layers. Each `a_newcomer_*` test drives the real window like a
//! first-time user.
//!
//! # Rules
//! - Tests act through the helpers in `support` and the shared session; they assert on what
//!   the user would see.
//!
//! # Dependencies
//! - crates/ui-egui/src/e2e/support.rs
//! - crates/ui-egui/src/e2e/board.rs
use super::super::*;
use super::board::right_click;
use super::support::*;

pub(crate) fn pcb_app() -> (egui::Context, App) {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.change_tab(Tab::Pcb);
    app.refresh();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    (ctx, app)
}

#[test]
fn a_newcomer_finds_anything_through_one_tree() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    assert!(
        paints_text(&ctx, &mut app, "Layer 1 · Top")?,
        "the tree opens on the top layer: {}",
        app.message
    );
    assert!(
        paints_text(&ctx, &mut app, "Tracks")?,
        "the copper sublayer is a row of the tree: {}",
        app.message
    );
    // Search a net, select it, see it highlighted.
    let net = app.project.nets[0].clone();
    app.tree.query = net.name.clone();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    press_on(
        &ctx,
        &mut app,
        &format!("nets/net:{}", net.id),
        egui::Key::Enter,
    );
    assert_eq!(
        app.highlight_net,
        Some(net.id),
        "selecting a net row lights the net on the drawing: {}",
        app.message
    );
    app.tree.query.clear();
    // Focus a layer: the others dim.
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    press_on(&ctx, &mut app, "side:top/copper", egui::Key::F);
    assert_eq!(
        app.focus_layer.as_deref(),
        Some("copper:front"),
        "F focuses the layer under the cursor: {}",
        app.message
    );
    assert!(
        paints_text(&ctx, &mut app, "FOCUSED ON Top copper")?,
        "the drawing says what is focused: {}",
        app.message
    );
    key(&ctx, &mut app, egui::Key::F);
    assert_eq!(app.focus_layer, None, "F again brings everything back");
    // The board outline row opens the board settings in Properties.
    press_on(&ctx, &mut app, "root", egui::Key::Enter);
    assert!(
        paints_text(&ctx, &mut app, "Board settings")?,
        "the board row opens board settings: {}",
        app.message
    );
    Ok(())
}

/// Visible Layout tree row keys for the current view state.
fn layout_tree_row_keys(app: &App) -> Vec<String> {
    let hidden: Vec<String> = vec![];
    let rel = crate::selection::relations(&app.project, &app.subject);
    let mut view = app.tree.clone();
    let stale = view.stale_ids(&app.project, app.revision);
    let env = layers_tree::Env {
        project: &app.project,
        tab: layers_tree::TreeTab::Layout,
        colours: app.colours(),
        hidden: &hidden,
        focus: None,
        selected: app.selected,
        subject: Some(&app.subject),
        relations: Some(&rel),
        target: app.current_target(),
        revision: app.revision,
        parts_selected: 0,
        show_empty: false,
        stale: Some(&stale),
    };
    layers_tree::rows(&env, &mut view)
        .iter()
        .map(|r| r.key.clone())
        .collect()
}

/// Reach a tree row with the keyboard cursor and settle focus.
fn focus_tree_row(ctx: &egui::Context, app: &mut App, key: &str) {
    app.tree.focus_row(key);
    for _ in 0..6 {
        frame(ctx, app, vec![], egui::Modifiers::NONE);
    }
}

/// Type text while a tree row holds focus (not the filter field).
fn type_tree(ctx: &egui::Context, app: &mut App, text: &str) {
    frame(
        ctx,
        app,
        vec![egui::Event::Text(text.to_owned())],
        egui::Modifiers::NONE,
    );
    frame(ctx, app, vec![], egui::Modifiers::NONE);
}

/// One key stroke as a real keyboard sends it: a frame with the press and the text event
/// a real key also sends, then a frame with the release.
fn key_press_with_text(ctx: &egui::Context, app: &mut App, which: egui::Key, text: &str) {
    let stroke = |pressed: bool| egui::Event::Key {
        key: which,
        physical_key: Some(which),
        pressed,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    frame(
        ctx,
        app,
        vec![stroke(true), egui::Event::Text(text.to_owned())],
        egui::Modifiers::NONE,
    );
    frame(ctx, app, vec![stroke(false)], egui::Modifiers::NONE);
}

#[test]
fn a_newcomer_walks_the_whole_tree_with_the_keyboard_alone() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    focus_tree_row(&ctx, &mut app, "root");
    assert!(
        app.tree.keyboard_focused(),
        "the tree holds focus before keys are tested: {}",
        app.message
    );
    key(&ctx, &mut app, egui::Key::Home);
    assert_eq!(
        app.tree.cursor.as_deref(),
        Some("root"),
        "Home jumps to the first row: {}",
        app.message
    );
    let rows = layout_tree_row_keys(&app);
    let last = rows.last().ok_or("the layout tree has rows")?;
    key(&ctx, &mut app, egui::Key::End);
    assert_eq!(
        app.tree.cursor.as_deref(),
        Some(last.as_str()),
        "End jumps to the last row: {}",
        app.message
    );
    key(&ctx, &mut app, egui::Key::Home);
    let rows = layout_tree_row_keys(&app);
    for step in 1..=5 {
        key(&ctx, &mut app, egui::Key::ArrowDown);
        let want = rows
            .get(step)
            .ok_or_else(|| format!("only {} rows to walk down", rows.len()))?;
        assert_eq!(
            app.tree.cursor.as_deref(),
            Some(want.as_str()),
            "arrow down visits row {step}: {}",
            app.message
        );
    }
    focus_tree_row(&ctx, &mut app, "root");
    type_tree(&ctx, &mut app, "n");
    assert_eq!(
        app.tree.cursor.as_deref(),
        Some("nets"),
        "typing n jumps to Nets: {}",
        app.message
    );
    app.tree.expanded.insert("components".to_owned());
    let fp = app.project.board.footprints[0].id;
    let part_row = format!("components/fp:{fp}");
    focus_tree_row(&ctx, &mut app, &part_row);
    key(&ctx, &mut app, egui::Key::ArrowLeft);
    assert_eq!(
        app.tree.cursor.as_deref(),
        Some("components"),
        "Left from a part row moves to the Parts group: {}",
        app.message
    );
    press_on(&ctx, &mut app, "components", egui::Key::ArrowLeft);
    assert!(
        !app.tree.expanded.contains("components"),
        "Left on the group row collapses it"
    );
    assert_eq!(
        app.tree.cursor.as_deref(),
        Some("components"),
        "collapsing Parts keeps focus on the group row: {}",
        app.message
    );
    press_on(&ctx, &mut app, "components", egui::Key::ArrowRight);
    assert!(
        app.tree.expanded.contains("components"),
        "Right on a collapsed group opens it: {}",
        app.message
    );
    assert_eq!(
        app.tree.cursor.as_deref(),
        Some("components"),
        "Right on a collapsed group stays on the row: {}",
        app.message
    );
    let rows = layout_tree_row_keys(&app);
    let last = rows.last().ok_or("the layout tree has rows")?;
    press_on(&ctx, &mut app, "components", egui::Key::End);
    assert_eq!(
        app.tree.cursor.as_deref(),
        Some(last.as_str()),
        "End still jumps to the last row after expand and collapse: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_toggles_a_layer_with_the_keyboard() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    assert!(
        !app.preferences
            .hidden_layers
            .iter()
            .any(|h| h == "group:side:top"),
        "the top layer starts visible"
    );
    focus_tree_row(&ctx, &mut app, "side:top");
    key_press_with_text(&ctx, &mut app, egui::Key::Space, " ");
    assert!(
        app.preferences
            .hidden_layers
            .iter()
            .any(|h| h == "group:side:top"),
        "Space hides the top layer row: {}",
        app.message
    );
    key_press_with_text(&ctx, &mut app, egui::Key::Space, " ");
    assert!(
        !app.preferences
            .hidden_layers
            .iter()
            .any(|h| h == "group:side:top"),
        "Space again shows the layer: {}",
        app.message
    );
    focus_tree_row(&ctx, &mut app, "side:top/copper");
    key_press_with_text(&ctx, &mut app, egui::Key::L, "l");
    assert!(
        app.tree.locked.contains("copper:front"),
        "L locks the tracks row from the keyboard: {}",
        app.message
    );
    key_press_with_text(&ctx, &mut app, egui::Key::L, "l");
    assert!(
        !app.tree.locked.contains("copper:front"),
        "L again unlocks the row: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_presses_enter_on_a_row_and_it_acts_once() {
    let (ctx, mut app) = pcb_app();
    focus_tree_row(&ctx, &mut app, "side:top");
    key(&ctx, &mut app, egui::Key::Enter);
    assert_eq!(
        app.layer_lit.as_deref(),
        Some("side:top"),
        "Enter lights the layer: {}",
        app.message
    );
    key(&ctx, &mut app, egui::Key::Enter);
    assert_eq!(
        app.layer_lit, None,
        "Enter again puts the lights back: {}",
        app.message
    );
    app.tree.expanded.remove("nets");
    focus_tree_row(&ctx, &mut app, "nets");
    key(&ctx, &mut app, egui::Key::Enter);
    assert!(
        app.tree.expanded.contains("nets"),
        "Enter opens a closed group: {}",
        app.message
    );
    key(&ctx, &mut app, egui::Key::Enter);
    assert!(
        !app.tree.expanded.contains("nets"),
        "Enter closes it again: {}",
        app.message
    );
}

#[test]
fn a_newcomer_presses_space_and_nothing_is_picked_or_opened() {
    let (ctx, mut app) = pcb_app();
    for row in ["side:top", "nets"] {
        focus_tree_row(&ctx, &mut app, row);
        let before = (
            app.tree.selected_key.clone(),
            app.tree.expanded.clone(),
            app.layer_lit.clone(),
        );
        key(&ctx, &mut app, egui::Key::Space);
        let after = (
            app.tree.selected_key.clone(),
            app.tree.expanded.clone(),
            app.layer_lit.clone(),
        );
        assert_eq!(after, before, "Space on {row}: {}", app.message);
    }
}

#[test]
fn layer_shortcuts_ignore_the_matching_text_event() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    focus_tree_row(&ctx, &mut app, "side:top");
    let before = app.tree.cursor.clone();
    assert!(
        !app.tree.locked.contains("copper:front"),
        "the top layer starts unlocked: {}",
        app.message
    );
    key_press_with_text(&ctx, &mut app, egui::Key::L, "l");
    assert!(
        app.tree.locked.contains("copper:front"),
        "L locks the layer on the first press with a text event: {}",
        app.message
    );
    assert_eq!(
        app.tree.cursor, before,
        "L must not jump to the next label starting with l: {}",
        app.message
    );
    focus_tree_row(&ctx, &mut app, "side:top/copper");
    let before = app.tree.cursor.clone();
    assert_eq!(app.focus_layer, None, "nothing is focused yet");
    key_press_with_text(&ctx, &mut app, egui::Key::F, "f");
    assert_eq!(
        app.focus_layer.as_deref(),
        Some("copper:front"),
        "F focuses the layer on the first press with a text event: {}",
        app.message
    );
    assert_eq!(
        app.tree.cursor, before,
        "F must not jump to the next label starting with f: {}",
        app.message
    );
    focus_tree_row(&ctx, &mut app, "side:top");
    let before = app.tree.cursor.clone();
    assert!(
        !app.preferences
            .hidden_layers
            .iter()
            .any(|h| h == "group:side:top"),
        "the top layer group starts visible: {}",
        app.message
    );
    key_press_with_text(&ctx, &mut app, egui::Key::Space, " ");
    assert!(
        app.preferences
            .hidden_layers
            .iter()
            .any(|h| h == "group:side:top"),
        "Space hides the layer on the first press with a text event: {}",
        app.message
    );
    assert_eq!(
        app.tree.cursor, before,
        "Space must not feed the type-ahead buffer: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_types_to_layer_one_from_another_layer_row() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    focus_tree_row(&ctx, &mut app, "side:bottom");
    key_press_with_text(&ctx, &mut app, egui::Key::L, "l");
    assert!(
        app.tree.locked.contains("copper:back"),
        "L alone on the bottom layer header locks it: {}",
        app.message
    );
    assert_eq!(
        app.tree.cursor.as_deref(),
        Some("side:bottom"),
        "L must not jump rows until search continues: {}",
        app.message
    );
    type_tree(&ctx, &mut app, "ayer 1");
    assert_eq!(
        app.tree.cursor.as_deref(),
        Some("side:top"),
        "continuing the search must type-ahead to Layer 1 and undo the lock: {}",
        app.message
    );
    assert!(
        !app.tree.locked.contains("copper:back"),
        "the lock from the first L must be undone when search continues: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_cycles_tree_rows_when_the_same_letter_is_typed_again() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    focus_tree_row(&ctx, &mut app, "side:top/copper");
    type_tree(&ctx, &mut app, "s");
    let first = app.tree.cursor.clone();
    assert!(
        first
            .as_deref()
            .is_some_and(|k| k.ends_with("/mask") || k.ends_with("/silk")),
        "s must jump to a sublayer row that starts with s: {:?}, {}",
        first,
        app.message
    );
    type_tree(&ctx, &mut app, "s");
    let second = app.tree.cursor.clone();
    assert_ne!(
        first, second,
        "typing s again must cycle to another row: {:?}, {}",
        second, app.message
    );
    assert!(
        second
            .as_deref()
            .is_some_and(|k| k.ends_with("/mask") || k.ends_with("/silk")),
        "the second match must still be a sublayer starting with s: {:?}, {}",
        second,
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_locks_the_bottom_layer_subrows_and_board_edge_with_l() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    for row in ["side:bottom", "side:bottom/copper", "edge"] {
        focus_tree_row(&ctx, &mut app, row);
        let lock_key = match row {
            "edge" => "outline",
            "side:bottom" | "side:bottom/copper" => "copper:back",
            _ => continue,
        };
        assert!(
            !app.tree.locked.contains(lock_key),
            "{row} must start unlocked: {}",
            app.message
        );
        key_press_with_text(&ctx, &mut app, egui::Key::L, "l");
        assert!(
            app.tree.locked.contains(lock_key),
            "L locks {row}: {}",
            app.message
        );
        key(&ctx, &mut app, egui::Key::L);
        assert!(
            !app.tree.locked.contains(lock_key),
            "L again unlocks {row}: {}",
            app.message
        );
    }
    Ok(())
}

#[test]
fn typeahead_finds_rows_whose_labels_start_with_l_or_f() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    let net = app.project.nets[0].clone();
    focus_tree_row(&ctx, &mut app, &format!("nets/net:{}", net.id));
    key_press_with_text(&ctx, &mut app, egui::Key::L, "l");
    assert!(
        app.tree
            .cursor
            .as_deref()
            .is_some_and(|k| k.starts_with("side:")),
        "L on a net row must type-ahead to a layer row, not act as a shortcut: {}",
        app.message
    );
    focus_tree_row(&ctx, &mut app, "side:top/copper");
    type_tree(&ctx, &mut app, "x");
    let focus_before = app.focus_layer.clone();
    key_press_with_text(&ctx, &mut app, egui::Key::F, "f");
    assert_eq!(
        app.focus_layer, focus_before,
        "F while type-ahead is active must not toggle layer focus: {}",
        app.message
    );
    Ok(())
}

#[test]
fn removing_the_focused_row_keeps_keyboard_focus_in_the_tree() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    let fp_id = app.project.board.footprints[0].id;
    let key = format!("components/fp:{fp_id}");
    focus_tree_row(&ctx, &mut app, &key);
    assert!(
        app.tree.keyboard_focused(),
        "the tree must hold focus before the row disappears: {}",
        app.message
    );
    app.project.board.footprints.retain(|f| f.id != fp_id);
    app.refresh();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        app.tree.keyboard_focused(),
        "focus must stay in the tree when the cursor row is removed: {}",
        app.message
    );
    assert!(
        app.tree.cursor.is_some(),
        "the cursor must land on a visible row: {}",
        app.message
    );
    Ok(())
}

#[test]
fn filtering_with_the_filter_field_focused_does_not_pull_focus_into_the_tree() -> Result<(), String>
{
    let (ctx, mut app) = pcb_app();
    let net = app.project.nets[0].clone();
    let row = format!("nets/net:{}", net.id);
    focus_tree_row(&ctx, &mut app, &row);
    tap_named_holding(
        &ctx,
        &mut app,
        "TextInput Filter layers and objects",
        egui::Modifiers::NONE,
    )?;
    let hide: String = if net.name == "VCC" {
        "GND".into()
    } else {
        "VCC".into()
    };
    for ch in hide.chars() {
        frame(
            &ctx,
            &mut app,
            vec![egui::Event::Text(ch.to_string())],
            egui::Modifiers::NONE,
        );
    }
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        !app.tree.keyboard_focused(),
        "typing in the filter must not move keyboard focus into the tree when the cursor row is hidden: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_hides_and_locks_a_layer_from_the_tree() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    press_on(&ctx, &mut app, "side:top", egui::Key::Space);
    assert!(
        app.preferences
            .hidden_layers
            .iter()
            .any(|h| h == "group:side:top"),
        "Space hides the layer group: {}",
        app.message
    );
    key(&ctx, &mut app, egui::Key::Space);
    assert!(
        !app.preferences
            .hidden_layers
            .iter()
            .any(|h| h == "group:side:top"),
        "Space shows it again"
    );
    app.project.board.tracks.push(pcbcraft_doc::Track {
        preserved: pcbcraft_doc::PreservedSource::default(),
        id: 9_999,
        net: app.project.nets[0].id,
        start: Point::new(10.0, 10.0),
        end: Point::new(20.0, 10.0),
        width: 0.25,
        layer: pcbcraft_doc::Layer::Front,
        arc: None,
    });
    let spot = Point::new(15.0, 10.0);
    assert_eq!(app.pick_object(spot, 10.0), Some(9_999));
    key(&ctx, &mut app, egui::Key::L);
    assert!(app.tree.locked.contains("copper:front"));
    assert_eq!(
        app.pick_object(spot, 10.0),
        None,
        "a locked layer cannot be picked on the drawing"
    );
    key(&ctx, &mut app, egui::Key::L);
    assert_eq!(app.pick_object(spot, 10.0), Some(9_999));
    Ok(())
}

#[test]
fn a_newcomer_locks_a_layer_row_and_clicks_pass_through_it() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    app.project.board.tracks.push(pcbcraft_doc::Track {
        id: 9_998,
        net: app.project.nets[0].id,
        start: Point::new(10.0, 10.0),
        end: Point::new(20.0, 10.0),
        width: 0.25,
        layer: pcbcraft_doc::Layer::Front,
        arc: None,
        preserved: pcbcraft_doc::PreservedSource::default(),
    });
    let (spot, lo, hi) = (
        Point::new(15.0, 10.0),
        Point::new(9.0, 9.0),
        Point::new(21.0, 11.0),
    );
    app.canvas_click(spot, 10.0);
    assert_eq!(app.selection(), vec![9_998], "an unlocked track is clicked");
    assert!(app.ids_in_rect(lo, hi).contains(&9_998), "and boxed");
    app.set_selection(vec![]);
    press_on(&ctx, &mut app, "side:top/copper", egui::Key::L);
    assert!(app.tree.locked.contains("copper:front"), "L locks the row");
    app.canvas_click(spot, 10.0);
    assert!(
        !app.selection().contains(&9_998),
        "a click passes through a locked row"
    );
    assert!(
        !app.ids_in_rect(lo, hi).contains(&9_998),
        "a drag box skips a locked row"
    );
    key(&ctx, &mut app, egui::Key::L);
    app.canvas_click(spot, 10.0);
    assert_eq!(app.selection(), vec![9_998], "unlocked, it is picked again");
    Ok(())
}

#[test]
fn selecting_on_the_canvas_reveals_the_row_in_the_tree() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    app.tree.expanded.remove("components");
    let id = app.project.board.footprints[0].id;
    app.select(Some(id));
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        app.tree.expanded.contains("components"),
        "the Parts group opens for a part picked on the drawing"
    );
    assert_eq!(
        app.tree.cursor.as_deref(),
        Some(format!("components/fp:{id}").as_str())
    );
    let reference = app
        .project
        .component(app.project.board.footprints[0].component)
        .map(|c| c.reference.clone())
        .ok_or("no part")?;
    assert!(
        paints_text(&ctx, &mut app, &reference)?,
        "the part's row is on screen: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_board_of_two_thousand_parts_keeps_the_tree_interactive() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    let template = app.project.board.footprints[0].clone();
    for i in 0..2000u64 {
        let mut f = template.clone();
        f.id = 1_000_000 + i;
        app.project.board.footprints.push(f);
    }
    app.revision = app.revision.wrapping_add(1);
    app.tree.expanded.insert("components".to_owned());
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let start = pcbcraft_clock::instant_now();
    for _ in 0..5 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let each = start.elapsed() / 5;
    // Machine speed is only a fair measure in an optimised build.
    if !cfg!(debug_assertions) {
        pcbcraft_clock::time_limit(
            "a frame with 2,000 parts",
            each,
            std::time::Duration::from_millis(400),
        );
    }
    Ok(())
}

/// Where the painted text `label` sits on the current frame, if anywhere.
fn text_at(ctx: &egui::Context, app: &mut App, label: &str) -> Option<egui::Pos2> {
    let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
    let mut found = None;
    for shape in &output.shapes {
        if let egui::Shape::Text(text) = &shape.shape
            && text.galley.text() == label
        {
            found.get_or_insert(text.pos + text.galley.size() / 2.0);
        }
    }
    found
}

#[test]
fn a_newcomer_hides_a_layer_from_its_right_click_menu() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let row = text_at(&ctx, &mut app, "Tracks").ok_or("the Tracks row is not on screen")?;
    right_click(&ctx, &mut app, row);
    authoring::tests::tap(&ctx, &mut app, "Hide")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        app.preferences
            .hidden_layers
            .iter()
            .any(|h| h == "sub:side:top:tracks"),
        "the menu hides tracks on the drawing: {}",
        app.message
    );
    Ok(())
}

/// Put a track, a zone and a text label on the top copper of the sample board.
fn top_with_track_zone_and_text(ctx: &egui::Context, app: &mut App) {
    let net = app.project.nets[0].id;
    app.run(
        "track.add",
        json!({"net": net, "start": {"x": 10.0, "y": 10.0}, "end": {"x": 20.0, "y": 10.0}, "width": 0.37}),
    );
    app.run(
        "zone.place",
        json!({"net": net, "layer": "F.Cu", "outline": [
            {"x": 30.0, "y": 30.0}, {"x": 40.0, "y": 30.0}, {"x": 40.0, "y": 40.0},
            {"x": 30.0, "y": 40.0}, {"x": 30.0, "y": 30.0}]}),
    );
    app.run(
        "text.place",
        json!({"text": "HELLO", "position": {"x": 25.0, "y": 25.0}, "layer": "F.Cu"}),
    );
    app.refresh();
    frame(ctx, app, vec![], egui::Modifiers::NONE);
}

/// What the canvas paints this frame as lines: the real frame, not a stored flag. Only shapes
/// clipped to the wide drawing area count, so the side tree's own row marks stay out.
fn painted_lines(ctx: &egui::Context, app: &mut App) -> usize {
    let screen = ctx.content_rect();
    frame(ctx, app, vec![], egui::Modifiers::NONE)
        .shapes
        .iter()
        .filter(|s| {
            s.clip_rect.width() > screen.width() * 0.4 && s.clip_rect.contains(screen.center())
        })
        .filter(|s| matches!(s.shape, egui::Shape::LineSegment { .. }))
        .count()
}

/// What of the top layer the painter draws, by kind.
fn top_painted(app: &App) -> crate::board_visibility::LayerCount {
    app.layer_counts(pcbcraft_doc::Layer::Front).1
}

#[test]
fn a_newcomer_cannot_click_a_track_the_hidden_layer_does_not_paint() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    top_with_track_zone_and_text(&ctx, &mut app);
    let track = app
        .project
        .board
        .tracks
        .last()
        .map(|t| t.id)
        .ok_or("no track")?;
    let spot = Point::new(15.0, 10.0);
    assert_eq!(
        app.pick_object(spot, 10.0),
        Some(track),
        "the track is clickable"
    );
    press_on(&ctx, &mut app, "side:top/copper", egui::Key::Space);
    assert_eq!(
        app.pick_object(spot, 10.0),
        None,
        "tracks off: nothing to click"
    );
    press_on(&ctx, &mut app, "side:top/copper", egui::Key::Space);
    assert_eq!(app.pick_object(spot, 10.0), Some(track), "tracks on again");
    press_on(&ctx, &mut app, "side:top", egui::Key::Space);
    assert_eq!(
        app.pick_object(spot, 10.0),
        None,
        "layer hidden: nothing to click"
    );
    press_on(&ctx, &mut app, "side:top", egui::Key::Space);
    assert_eq!(
        app.pick_object(spot, 10.0),
        Some(track),
        "layer shown again"
    );
    Ok(())
}

/// How many circles the board outline handles paint for `app` as it stands.
fn outline_handle_circles(app: &App) -> usize {
    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(1440.0, 940.0),
            )),
            ..Default::default()
        },
        |root_ui| {
            egui::CentralPanel::default().show(root_ui, |ui| {
                let rect = ui.max_rect();
                let painter = ui.painter().clone();
                app.paint_outline_handles(&painter, rect, app.pcb, None);
            });
        },
    );
    output.textures_delta.clear();
    output
        .shapes
        .iter()
        .filter(|s| matches!(s.shape, egui::Shape::Circle(_)))
        .count()
}

#[test]
fn a_newcomer_sees_the_board_outline_handles_only_on_the_board() -> Result<(), String> {
    let (_ctx, mut app) = pcb_app();
    app.tool = Tool::Select;
    app.project.board.outline = Some(vec![
        Point::new(0.0, 0.0),
        Point::new(40.0, 0.0),
        Point::new(40.0, 30.0),
        Point::new(0.0, 30.0),
    ]);
    assert!(
        outline_handle_circles(&app) > 0,
        "the Layout tab paints the outline handles"
    );
    app.change_tab(Tab::Schematic);
    assert_eq!(
        outline_handle_circles(&app),
        0,
        "the Schematic tab paints no board outline handles"
    );
    Ok(())
}

#[test]
fn a_newcomer_hides_a_layer_and_gets_it_back_as_it_was() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    top_with_track_zone_and_text(&ctx, &mut app);
    let all = top_painted(&app);
    assert!(
        all.tracks > 0 && all.pads > 0 && all.zones > 0 && all.labels > 0,
        "the top layer holds tracks, pads, zones and text: {all:?}"
    );
    let lines_all = painted_lines(&ctx, &mut app);
    // Turn off the Pads sub-layer first.
    press_on(&ctx, &mut app, "side:top/components", egui::Key::Space);
    assert!(
        !app.board_sub_effective("side:top", layer_visibility::SubLayer::Pads),
        "pads are off before the layer is hidden"
    );
    let pads_off = top_painted(&app);
    assert_eq!(pads_off.pads, 0, "no pad is painted: {pads_off:?}");
    assert_eq!(pads_off.tracks, all.tracks, "tracks are still painted");
    // Hide the whole top layer from its own eye.
    press_on(&ctx, &mut app, "side:top", egui::Key::Space);
    let hidden = top_painted(&app);
    assert_eq!(
        (
            hidden.pads,
            hidden.tracks,
            hidden.zones,
            hidden.labels,
            hidden.silkscreen,
            hidden.drawn
        ),
        (0, 0, 0, 0, 0, 0),
        "hiding the layer removes its pads, tracks, zones, text and artwork: {hidden:?}"
    );
    let lines_hidden = painted_lines(&ctx, &mut app);
    assert!(
        lines_hidden < lines_all,
        "the frame paints fewer lines with the layer hidden ({lines_hidden} against {lines_all})"
    );
    // While hidden, turn the Tracks sub-layer off and on: the canvas does not change.
    press_on(&ctx, &mut app, "side:top/copper", egui::Key::Space);
    assert!(
        !layer_visibility::sub_stored(
            &app.preferences.hidden_layers,
            "side:top",
            layer_visibility::SubLayer::Tracks
        ),
        "the stored flag of tracks changed while the layer is hidden"
    );
    assert_eq!(
        painted_lines(&ctx, &mut app),
        lines_hidden,
        "the canvas is unchanged while the layer is hidden"
    );
    press_on(&ctx, &mut app, "side:top/copper", egui::Key::Space);
    assert!(
        layer_visibility::sub_stored(
            &app.preferences.hidden_layers,
            "side:top",
            layer_visibility::SubLayer::Tracks
        ),
        "tracks are back on in storage"
    );
    assert_eq!(
        painted_lines(&ctx, &mut app),
        lines_hidden,
        "the canvas is still unchanged while the layer is hidden"
    );
    // Show the layer: every sub-layer is as it was.
    press_on(&ctx, &mut app, "side:top", egui::Key::Space);
    let back = top_painted(&app);
    assert_eq!(back.pads, 0, "pads stay off, as they were: {back:?}");
    assert_eq!(
        (back.tracks, back.zones, back.labels),
        (all.tracks, all.zones, all.labels),
        "tracks, zones and text come back because their sub-layers stayed on"
    );
    assert!(
        painted_lines(&ctx, &mut app) > lines_hidden,
        "the frame paints the lines again"
    );
    Ok(())
}

#[test]
fn a_newcomer_turns_off_tracks_then_hides_and_shows_the_layer() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    top_with_track_zone_and_text(&ctx, &mut app);
    let all = top_painted(&app);
    assert!(all.tracks > 0 && all.pads > 0, "{all:?}");
    press_on(&ctx, &mut app, "side:top/copper", egui::Key::Space);
    assert!(
        app.preferences
            .hidden_layers
            .iter()
            .any(|h| h == "sub:side:top:tracks"),
        "Space on the tracks row stores tracks off"
    );
    let tracks_off = top_painted(&app);
    assert_eq!(tracks_off.tracks, 0, "no track is painted: {tracks_off:?}");
    assert_eq!(tracks_off.pads, all.pads, "pads are still painted");
    press_on(&ctx, &mut app, "side:top", egui::Key::Space);
    assert!(
        app.preferences
            .hidden_layers
            .iter()
            .any(|h| h == "group:side:top"),
        "hiding the layer stores the layer as hidden"
    );
    assert!(
        app.preferences
            .hidden_layers
            .iter()
            .any(|h| h == "sub:side:top:tracks"),
        "the layer's eye leaves the tracks setting alone"
    );
    let hidden = top_painted(&app);
    assert_eq!(
        (hidden.pads, hidden.tracks, hidden.zones, hidden.labels),
        (0, 0, 0, 0)
    );
    press_on(&ctx, &mut app, "side:top", egui::Key::Space);
    assert!(
        app.preferences
            .hidden_layers
            .iter()
            .any(|h| h == "sub:side:top:tracks"),
        "tracks stay off in storage after hide and show"
    );
    let shown = top_painted(&app);
    assert_eq!(shown.tracks, 0, "tracks stay off on the canvas: {shown:?}");
    assert_eq!(
        (shown.pads, shown.zones, shown.labels),
        (all.pads, all.zones, all.labels),
        "everything else comes back"
    );
    Ok(())
}

/// The track and graphic counts a drawing story compares before and after.
fn drawn(app: &App) -> (usize, usize, usize) {
    (
        app.project.board.tracks.len(),
        app.project.board.zones.len(),
        app.project.graphics.len(),
    )
}

#[test]
fn a_newcomer_draws_silkscreen_by_picking_the_silkscreen_layer() -> Result<(), String> {
    use crate::draw_target::{Side, Target};
    let (ctx, mut app) = pcb_app();
    press_on(&ctx, &mut app, "side:top/silk", egui::Key::Enter);
    assert_eq!(
        app.current_target(),
        Target::Silk(Side::Top),
        "clicking Silkscreen makes it the drawing target: {}",
        app.message
    );
    assert!(
        paints_text(&ctx, &mut app, "Layer 1 of 2 · Top silkscreen")?,
        "the status bar names the target"
    );
    // Line, Box and Circle on the silkscreen make silkscreen graphics.
    for (icon, shape) in [
        ("tool-line", "line"),
        ("tool-box", "rect"),
        ("tool-circle", "circle"),
    ] {
        authoring::tests::tap_icon(&ctx, &mut app, icon)?;
        app.canvas_click(Point::new(10.0, 10.0), 10.0);
        app.canvas_click(Point::new(20.0, 14.0), 10.0);
        let made = app
            .project
            .graphics
            .iter()
            .any(|g| g.shape == shape && g.sublayer == "F.SilkS");
        assert!(
            made,
            "{icon} draws a {shape} on the silkscreen: {}",
            app.message
        );
    }
    // The same Line on Copper is a track.
    press_on(&ctx, &mut app, "side:top/copper", egui::Key::Enter);
    assert_eq!(
        app.current_target(),
        Target::Copper(pcbcraft_doc::Layer::Front)
    );
    app.highlight_net = app.project.nets.first().map(|n| n.id);
    tap_strip(&ctx, &mut app, "icon:tool-line")?;
    let before = drawn(&app);
    app.canvas_click(Point::new(30.0, 10.0), 10.0);
    app.canvas_click(Point::new(40.0, 10.0), 10.0);
    assert_eq!(
        drawn(&app).0,
        before.0 + 1,
        "Line on Copper is a track: {}",
        app.message
    );
    // Text on the silkscreen is board text on the top side.
    app.set_target(Target::Silk(Side::Top));
    tap_strip(&ctx, &mut app, "icon:tool-words")?;
    app.art_text = "REV A".into();
    app.canvas_click(Point::new(12.0, 20.0), 10.0);
    assert!(
        app.project
            .board
            .texts
            .iter()
            .any(|t| t.text == "REV A" && t.layer == pcbcraft_doc::Layer::Front),
        "Text prints on the top silkscreen: {}",
        app.message
    );
    // The Layer field changes the target and the tree follows.
    app.set_target(Target::Silk(Side::Bottom));
    assert!(
        paints_text(&ctx, &mut app, "Bottom silkscreen")?,
        "the Layer field shows the target picked elsewhere"
    );
    Ok(())
}

#[test]
fn a_newcomer_draws_the_board_edge_from_the_tree() -> Result<(), String> {
    use crate::draw_target::Target;
    let (ctx, mut app) = pcb_app();
    press_on(&ctx, &mut app, "edge", egui::Key::Enter);
    assert_eq!(
        app.current_target(),
        Target::Edge,
        "clicking Board edge makes it the target: {}",
        app.message
    );
    tap_strip(&ctx, &mut app, "icon:tool-box")?;
    app.canvas_click(Point::new(1.0, 1.0), 10.0);
    app.canvas_click(Point::new(59.0, 39.0), 10.0);
    let outline = app
        .project
        .board
        .outline
        .as_ref()
        .ok_or_else(|| format!("Box on the board edge sets the outline: {}", app.message))?;
    assert_eq!(outline.len(), 4, "a box has four corners");
    let (w, h) = app.project.board.extent_size();
    assert!(
        (w - 58.0).abs() < 0.01 && (h - 38.0).abs() < 0.01,
        "the drawn box is 58 by 38 mm: {w} {h} {}",
        app.message
    );
    assert!(
        (outline[0].x - 1.0).abs() < 0.01 && (outline[0].y - 1.0).abs() < 0.01,
        "the outline stays where it was drawn: {:?} {}",
        outline[0],
        app.message
    );
    assert!(
        (app.project.board.width - 59.0).abs() < 0.01,
        "width follows the far corner when the outline keeps its place"
    );
    assert!(
        (app.project.board.height - 39.0).abs() < 0.01,
        "height follows the far corner when the outline keeps its place"
    );
    // Line on the board edge chains corners until Enter closes the outline.
    tap_strip(&ctx, &mut app, "icon:tool-line")?;
    for (x, y) in [(1.0, 1.0), (59.0, 1.0), (59.0, 39.0), (1.0, 39.0)] {
        app.canvas_click(Point::new(x, y), 10.0);
    }
    key(&ctx, &mut app, egui::Key::Enter);
    assert_eq!(
        app.project.board.outline.as_ref().map(Vec::len),
        Some(4),
        "Line on the edge chains corners into an outline after Enter: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_adds_an_inner_copper_pair_from_the_tree() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    assert_eq!(app.project.copper_layer_count(), 2);
    let row =
        text_at(&ctx, &mut app, "Layer 1 · Top").ok_or("the top layer row is not on screen")?;
    right_click(&ctx, &mut app, row);
    authoring::tests::tap(&ctx, &mut app, "Add copper layer pair below")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(
        app.project.copper_layer_count(),
        4,
        "the menu adds two inner layers: {}",
        app.message
    );
    assert!(
        paints_text(&ctx, &mut app, "Layer 4 · Bottom")?,
        "the bottom layer is now layer 4"
    );
    assert!(
        paints_text(&ctx, &mut app, "Layer 2 · In1.Cu")?,
        "the new inner layers are rows of the tree"
    );
    // Rename the first inner layer.
    app.tree.rename = Some((
        crate::layers_tree::RenameFor::Layer("In1.Cu".into()),
        "GND".into(),
    ));
    // The row turns into a field first; Enter then keeps the new name.
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    key(&ctx, &mut app, egui::Key::Enter);
    assert!(
        app.project
            .board
            .layer_records
            .iter()
            .any(|r| r.name == "GND"),
        "Rename changes the layer name: {}",
        app.message
    );
    // One undo takes the rename back, a second takes the pair back.
    app.tool_call("undo", json!({}));
    app.tool_call("undo", json!({}));
    assert_eq!(app.project.copper_layer_count(), 2, "undo removes the pair");
    Ok(())
}

/// Save the board as a project file when `PCBCRAFT_SAMPLE_DIR` names a
/// folder, so screenshots can start from the state a story built.
fn keep_sample(app: &mut App, name: &str) {
    if let Ok(dir) = std::env::var("PCBCRAFT_SAMPLE_DIR") {
        let path = std::path::Path::new(&dir).join(format!("{name}.pcbcraft"));
        app.tool_call("save", json!({"path": path.to_string_lossy()}));
    }
}

#[test]
fn a_four_layer_board_lists_every_layer_in_the_tree() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    app.run("board.stackup_add_pair", json!({"after": "F.Cu"}));
    let net = app.project.nets.first().map(|n| n.id).ok_or("no net")?;
    app.run(
        "track.add",
        json!({"net": net, "start": {"x": 5.0, "y": 5.0}, "end": {"x": 20.0, "y": 5.0}, "width": 0.25, "layer": "In1.Cu"}),
    );
    app.tree.expanded.insert("inner:1".into());
    for label in [
        "Layer 1 · Top",
        "Layer 2 · In1.Cu",
        "Layer 3 · In2.Cu",
        "Layer 4 · Bottom",
    ] {
        assert!(
            paints_text(&ctx, &mut app, label)?,
            "the tree lists {label}: {}",
            app.message
        );
    }
    press_on(&ctx, &mut app, "inner:1/copper", egui::Key::Enter);
    assert_eq!(
        app.current_target(),
        crate::draw_target::Target::Copper(pcbcraft_doc::Layer::from_index(1)?),
        "an inner copper row is a drawing target"
    );
    keep_sample(&mut app, "four-layer");
    Ok(())
}

#[test]
fn a_silkscreen_line_drawn_on_the_layout_is_kept_for_the_capture() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    press_on(&ctx, &mut app, "side:top/silk", egui::Key::Enter);
    tap_strip(&ctx, &mut app, "icon:tool-line")?;
    app.canvas_click(Point::new(8.0, 4.0), 10.0);
    app.canvas_click(Point::new(30.0, 4.0), 10.0);
    assert!(
        app.project.graphics.iter().any(|g| g.sublayer == "F.SilkS"),
        "{}",
        app.message
    );
    keep_sample(&mut app, "silk-line");
    Ok(())
}

#[test]
fn a_newcomer_draws_on_bottom_copper_of_a_four_layer_board() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    app.run("board.stackup_add_pair", json!({"after":"F.Cu"}));
    app.refresh();
    assert_eq!(
        app.project.copper_layer_count(),
        4,
        "the board now has four copper layers: {}",
        app.message
    );
    // Layers tree > Bottom layer row.
    tap_left(&ctx, &mut app, &t!("tree.layer.bottom", n = 4))?;
    let net = app.project.nets[0].id;
    let routing_on = app.project.layer_key(app.route_layer);
    app.run(
        "track.add",
        json!({"net":net,"start":{"x":5.0,"y":5.0},"end":{"x":15.0,"y":5.0},"width":0.25,"layer":routing_on}),
    );
    app.refresh();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let track = app
        .project
        .board
        .tracks
        .last()
        .cloned()
        .ok_or("the track should exist")?;
    assert_eq!(
        track.layer,
        app.project.bottom_layer(),
        "a track drawn on Bottom lands on the last copper layer: {}",
        app.message
    );
    let rows = object_detail_rows(&app.project, track.id);
    let shown = rows
        .iter()
        .find(|(name, _)| name == &t!("schematic.object_detail_rows.layer"))
        .map(|(_, value)| value.clone())
        .ok_or("Properties lists the track's layer")?;
    assert_eq!(shown, "B.Cu", "Properties names the bottom layer");
    let gerber = pcbcraft_io::gerber_copper(&app.project, app.project.bottom_layer())?;
    assert!(
        gerber.contains("Copper,L4,Bot") && gerber.contains("D01*"),
        "the track is in the bottom Gerber file"
    );
    let inner = pcbcraft_io::gerber_copper(&app.project, pcbcraft_doc::Layer::Back)?;
    assert!(
        !inner.contains("D01*"),
        "no inner Gerber file carries the bottom track"
    );
    Ok(())
}

/// Type `text` over what the focused field holds.
fn type_over(ctx: &egui::Context, app: &mut App, text: &str) {
    frame(
        ctx,
        app,
        vec![egui::Event::Key {
            key: egui::Key::A,
            physical_key: Some(egui::Key::A),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND,
        }],
        egui::Modifiers::COMMAND,
    );
    frame(
        ctx,
        app,
        vec![egui::Event::Text(text.to_owned())],
        egui::Modifiers::NONE,
    );
}

#[test]
fn a_newcomer_presses_f2_to_rename_a_net_and_a_layer() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    // A net: F2 on its row, type, Enter.
    let net = app.project.nets[0].id;
    app.tree.expanded.insert("nets".to_owned());
    press_on(&ctx, &mut app, &format!("nets/net:{net}"), egui::Key::F2);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(app.tree.rename.is_some(), "F2 starts a rename on a net row");
    type_over(&ctx, &mut app, "SIGNAL_A");
    key(&ctx, &mut app, egui::Key::Enter);
    assert_eq!(
        app.project.net_name(net),
        "SIGNAL_A",
        "Enter renames the net: {}",
        app.message
    );
    // Escape on the same row keeps the name.
    press_on(&ctx, &mut app, &format!("nets/net:{net}"), egui::Key::F2);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    type_over(&ctx, &mut app, "OTHER");
    key(&ctx, &mut app, egui::Key::Escape);
    assert_eq!(app.project.net_name(net), "SIGNAL_A", "Escape cancels");
    // A stackup layer.
    app.tool_call("board.stackup_add_pair", json!({"after": "F.Cu"}));
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    press_on(&ctx, &mut app, "inner:1", egui::Key::F2);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    type_over(&ctx, &mut app, "PWR");
    key(&ctx, &mut app, egui::Key::Enter);
    assert!(
        app.project
            .board
            .layer_records
            .iter()
            .any(|r| r.name == "PWR"),
        "F2 renames a PCB layer: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_saves_a_four_layer_board_and_the_file_names_the_bottom_layer() -> Result<(), String> {
    let (_ctx, mut app) = pcb_app();
    app.run("board.stackup_add_pair", json!({"after":"F.Cu"}));
    app.refresh();
    assert_eq!(app.project.copper_layer_count(), 4, "{}", app.message);
    let net = app.project.nets[0].id;
    let bottom = app.project.bottom_layer();
    app.run(
        "track.add",
        json!({"net":net,"start":{"x":5.0,"y":5.0},"end":{"x":15.0,"y":5.0},"width":0.25,"layer":bottom}),
    );
    app.refresh();
    let dir = std::env::temp_dir().join(format!("pcbcraft-story-stackup-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let (one, two) = (dir.join("a.pcbcraft"), dir.join("b.pcbcraft"));
    pcbcraft_io::save(&app.project, &one)?;
    let text = std::fs::read_to_string(&one).map_err(|e| e.to_string())?;
    assert!(
        text.contains("\"layer\": \"B.Cu\""),
        "the file names the bottom copper B.Cu"
    );
    assert!(
        !text.contains("In3.Cu"),
        "the file never calls the bottom In3.Cu"
    );
    let reopened = pcbcraft_io::load(&one)?;
    let track = reopened.board.tracks.last().ok_or("the track is saved")?;
    assert_eq!(
        track.layer,
        reopened.bottom_layer(),
        "it reopens on the bottom"
    );
    pcbcraft_io::save(&reopened, &two)?;
    let first = std::fs::read(&one).map_err(|e| e.to_string())?;
    let second = std::fs::read(&two).map_err(|e| e.to_string())?;
    std::fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
    assert_eq!(first, second, "saving again changes nothing");
    Ok(())
}

#[test]
fn a_newcomer_sees_where_the_last_page_ends() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tab = Tab::Schematic;
    app.tool_call(
        "component.add",
        json!({"kind":"resistor","reference":"R1","position":{"x":10.0,"y":10.0}}),
    );
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    // Add a second page via the page switcher.
    authoring::tests::tap(&ctx, &mut app, "+")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(app.project.sheets.len(), 1, "one click adds one page");
    // Build the schematic tree rows and look for the divider.
    let hidden: Vec<String> = Vec::new();
    let colours = crate::palette::palette(true, [0, 200, 160]);
    let env = layers_tree::Env {
        project: &app.project,
        tab: layers_tree::TreeTab::Schematic,
        colours,
        hidden: &hidden,
        focus: None,
        selected: None,
        subject: None,
        relations: None,
        target: crate::draw_target::Target::Copper(pcbcraft_doc::Layer::Front),
        revision: 1,
        parts_selected: 0,
        show_empty: false,
        stale: None,
    };
    let mut view = layers_tree::TreeView::default();
    let rows = layers_tree::rows(&env, &mut view);
    // The divider should be between the last page row and the components row.
    let divider_index = rows
        .iter()
        .position(|r| r.kind == layers_tree::RowKind::Divider);
    assert!(divider_index.is_some(), "the divider row exists");
    let divider_index = match divider_index {
        Some(i) => i,
        None => return Ok(()),
    };
    // There should be a page row above the divider.
    let above_page = rows[..divider_index].iter().any(|r| r.page.is_some());
    assert!(above_page, "a page row is above the divider");
    // There should be a components row below the divider.
    let below_components = rows[divider_index..].iter().any(|r| r.key == "components");
    assert!(below_components, "the components row is below the divider");
    Ok(())
}

/// Stroke colour of one board track as the Layout canvas paints it: one solid
/// stroke on the top layer, a row of dashes from end to end on the others.
fn track_stroke_colour(
    ctx: &egui::Context,
    app: &mut App,
    track: &pcbcraft_doc::Track,
) -> Result<egui::Color32, String> {
    // Paint first: the frame may fit the view again, and the ends are looked up in that view.
    let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
    let at = |p: pcbcraft_geom::Point| app.pcb.screen(p, app.canvas_rect);
    let (from, to) = (at(track.start), at(track.end));
    let near = |a: egui::Pos2, b: egui::Pos2| a.distance(b) < 1.0;
    let matches = |a: egui::Pos2, b: egui::Pos2| {
        (near(a, from) && near(b, to)) || (near(a, to) && near(b, from))
    };
    // How far along the track a point lies, or none when it is off the track.
    let length = from.distance(to);
    let direction = (to - from).normalized();
    let along = |p: egui::Pos2| {
        let reach = (p - from).dot(direction);
        let on_track = near(p, from + direction * reach) && reach > -1.0 && reach < length + 1.0;
        on_track.then_some(reach)
    };
    let mut found = None;
    let mut dashes: Vec<(f32, f32, egui::Color32)> = Vec::new();
    fn walk(
        shape: &egui::Shape,
        matches: &dyn Fn(egui::Pos2, egui::Pos2) -> bool,
        along: &dyn Fn(egui::Pos2) -> Option<f32>,
        out: &mut Option<egui::Color32>,
        dashes: &mut Vec<(f32, f32, egui::Color32)>,
    ) {
        match shape {
            egui::Shape::Vec(inner) => inner
                .iter()
                .for_each(|s| walk(s, matches, along, out, dashes)),
            egui::Shape::LineSegment { stroke, points } if matches(points[0], points[1]) => {
                *out = Some(stroke.color);
            }
            egui::Shape::LineSegment { stroke, points } => {
                if let (Some(a), Some(b)) = (along(points[0]), along(points[1])) {
                    dashes.push((a.min(b), a.max(b), stroke.color));
                }
            }
            egui::Shape::Path(path) if path.points.len() >= 2 => {
                let first = path.points[0];
                let last = path.points[path.points.len() - 1];
                if matches(first, last)
                    && let egui::epaint::ColorMode::Solid(c) = path.stroke.color
                {
                    *out = Some(c);
                }
            }
            _ => {}
        }
    }
    for clipped in &output.shapes {
        walk(&clipped.shape, &matches, &along, &mut found, &mut dashes);
    }
    if found.is_none()
        && dashes.len() > 1
        && let Some((_, _, colour)) = dashes.first().copied()
    {
        if dashes.iter().any(|(_, _, c)| *c != colour) {
            return Err(format!(
                "the dashes of the track at y={} are not all one colour",
                track.start.y
            ));
        }
        // The last dash may stop one gap (at most 5 points) short of the end.
        let first = dashes.iter().map(|d| d.0).fold(f32::INFINITY, f32::min);
        let last = dashes.iter().map(|d| d.1).fold(0.0f32, f32::max);
        if first + (length - last) < 6.0 {
            found = Some(colour);
        }
    }
    found.ok_or_else(|| {
        format!(
            "no painted stroke for track on copper layer {} at y={}",
            track.layer.index() + 1,
            track.start.y
        )
    })
}

/// Colours of every straight line the frame paints.
fn line_colours(ctx: &egui::Context, app: &mut App) -> Vec<egui::Color32> {
    let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
    output
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::LineSegment { stroke, .. } => Some(stroke.color),
            // Copper is drawn a run at a time, as one path, so a bend can be
            // mitered instead of leaving a notch. The colour still says which
            // layer it belongs to, which is all this is reading.
            egui::Shape::Path(path) => match path.stroke.color {
                egui::epaint::ColorMode::Solid(c) => Some(c),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// Fill colours of every round dot the frame paints (vias are round).
fn dot_colours(ctx: &egui::Context, app: &mut App) -> Vec<egui::Color32> {
    let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
    let mut colours: Vec<egui::Color32> = output
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Circle(c) if c.radius >= 2.0 && c.center.x > left_aside() + 20.0 => {
                Some(c.fill)
            }
            _ => None,
        })
        .collect();
    colours.sort_by_key(|c| c.to_array());
    colours
}

/// Empty board on the Layout tab, used to read copper colours without sample routing.
fn empty_layout_app() -> Result<(egui::Context, App), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("new_design", json!({}));
    app.run(
        "board.set_rectangle",
        json!({"width": 72.0, "height": 60.0}),
    );
    app.change_tab(Tab::Pcb);
    app.needs_fit = true;
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    Ok((ctx, app))
}

#[test]
fn each_copper_layer_track_is_painted_in_the_colour_the_canvas_uses() -> Result<(), String> {
    let (ctx, mut app) = empty_layout_app()?;
    app.highlight_net = None;
    for _ in 0..2 {
        app.run("board.stackup_add_pair", json!({"after": "F.Cu"}));
        app.refresh();
    }
    let count = app.project.copper_layer_count();
    if count != 6 {
        return Err(format!(
            "six copper layers are needed to read every index, got {count}: {}",
            app.message
        ));
    }
    app.run("net.create", json!({"name": "SIG"}));
    app.refresh();
    let net = app
        .project
        .nets
        .iter()
        .find(|n| n.name == "SIG")
        .map(|n| n.id)
        .ok_or("net.create should add SIG")?;
    let inner_colours = if app.colours().dark {
        crate::palette::INNER_COPPER_DARK
    } else {
        crate::palette::INNER_COPPER_LIGHT
    };
    let mut painted = Vec::new();
    for i in 0..count {
        let layer = pcbcraft_doc::Layer::from_index(i)?;
        // The stackup name: a bare layer 1 is written as B.Cu, which is the bottom here.
        let layer_key = app.project.layer_key(layer);
        let y = 10.0 + f64::from(i) * 5.0;
        app.run(
            "track.add",
            json!({
                "net": net,
                "start": {"x": 10.0, "y": y},
                "end": {"x": 50.0, "y": y},
                "width": 0.4,
                "layer": layer_key
            }),
        );
        app.refresh();
        // A new track is selected and painted in the accent colour; let it go.
        app.select(None);
        let track = app
            .project
            .board
            .tracks
            .last()
            .cloned()
            .ok_or("track.add should leave a track")?;
        assert_eq!(
            track.layer, layer,
            "the track lands on the copper layer it was drawn on: {}",
            app.message
        );
        let stroke = track_stroke_colour(&ctx, &mut app, &track)?;
        let strength = app.stack.copper_alpha(layer) * app.lit_alpha(layer);
        // Read from the theme and the palette table, not from the lookup under test.
        let base = if i == 0 {
            app.art().top_copper
        } else if i + 1 == count {
            app.colours().canvas.back
        } else {
            inner_colours[usize::from(i) - 1]
        };
        assert_eq!(
            stroke,
            base.linear_multiply(strength),
            "the track on copper layer {} is painted in that layer's colour",
            layer.index() + 1
        );
        painted.push(stroke);
    }
    for (a, ca) in painted.iter().enumerate() {
        for (b, cb) in painted.iter().enumerate().skip(a + 1) {
            assert_ne!(
                ca,
                cb,
                "tracks on copper layers {} and {} share a colour",
                a + 1,
                b + 1
            );
        }
    }
    Ok(())
}

/// The sample board with one signal routed on both copper faces and a via
/// joining them, so a story can see each face and the through via.
fn routed_app() -> (egui::Context, App) {
    let (ctx, mut app) = pcb_app();
    app.run("net.create", json!({"name": "SIGX"}));
    app.refresh();
    if let Some(net) = app
        .project
        .nets
        .iter()
        .find(|n| n.name == "SIGX")
        .map(|n| n.id)
    {
        for layer in ["F.Cu", "B.Cu"] {
            app.run(
                "track.add",
                json!({"net": net, "start": [5.0, 5.0], "end": [15.0, 5.0], "width": 0.3, "layer": layer}),
            );
        }
        app.run(
            "via.place",
            json!({"net": net, "position": {"x": 15.0, "y": 5.0}, "diameter": 0.6, "drill": 0.3}),
        );
    }
    app.select(None);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    (ctx, app)
}

#[test]
fn a_newcomer_focuses_a_layer_and_the_rest_fades() -> Result<(), String> {
    let (ctx, mut app) = routed_app();
    let bottom = app.project.bottom_layer();
    assert!(
        app.project.board.tracks.iter().any(|t| t.layer == bottom)
            && app
                .project
                .board
                .tracks
                .iter()
                .any(|t| t.layer == pcbcraft_doc::Layer::Front),
        "the sample board has copper on both faces"
    );
    let before = line_colours(&ctx, &mut app);
    press_on(&ctx, &mut app, "side:top/copper", egui::Key::F);
    assert_eq!(app.focus_layer.as_deref(), Some("copper:front"));
    let after = line_colours(&ctx, &mut app);
    let faded = before
        .iter()
        .any(|b| after.contains(&b.linear_multiply(0.22)) && !after.contains(b));
    assert!(
        faded,
        "a bottom track is still painted, at reduced strength: {}",
        app.message
    );
    assert!(
        before.iter().any(|b| after.contains(b)),
        "the focused layer keeps its full strength"
    );
    Ok(())
}

#[test]
fn a_newcomer_focuses_either_copper_face_and_vias_stay_bright() -> Result<(), String> {
    let (ctx, mut app) = routed_app();
    assert!(!app.project.board.vias.is_empty(), "the sample has vias");
    let before = dot_colours(&ctx, &mut app);
    for (row, focus) in [
        ("side:top/copper", "copper:front"),
        ("side:bottom/copper", "copper:back"),
    ] {
        press_on(&ctx, &mut app, row, egui::Key::F);
        assert_eq!(app.focus_layer.as_deref(), Some(focus), "{}", app.message);
        let after = dot_colours(&ctx, &mut app);
        assert_eq!(
            before, after,
            "through vias keep their strength under {focus}"
        );
        key(&ctx, &mut app, egui::Key::F);
        assert_eq!(app.focus_layer, None);
    }
    Ok(())
}

#[test]
fn a_newcomer_picks_a_layer_on_the_schematic_and_its_parts_light_up() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    app.change_tab(Tab::Schematic);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(app.sheet_lit_for_test(), None, "nothing is lit at first");
    let accent = app.colours().accent;
    let lit_paths = |ctx: &egui::Context, app: &mut App| -> usize {
        frame(ctx, app, vec![], egui::Modifiers::NONE)
            .shapes
            .iter()
            .filter(|s| match &s.shape {
                egui::Shape::Path(p) => p.stroke.color == egui::epaint::ColorMode::Solid(accent),
                _ => false,
            })
            .count()
    };
    let quiet = lit_paths(&ctx, &mut app);
    tap_left(&ctx, &mut app, &t!("tree.sch.symbols"))?;
    assert_eq!(app.tab, Tab::Schematic, "picking a layer keeps the tab");
    let (parts, nets) = app
        .sheet_lit_for_test()
        .ok_or("picking Symbols lights something")?;
    assert!(
        parts > 0 && nets > 0,
        "the layer's parts ({parts}) and nets ({nets}) are lit"
    );
    assert!(
        lit_paths(&ctx, &mut app) > quiet,
        "the lit nets are painted in the accent colour"
    );
    Ok(())
}

#[test]
fn a_newcomer_focuses_a_drawn_layer_and_the_rest_fades() -> Result<(), String> {
    let (ctx, mut app) = routed_app();
    app.tool_call("board.layer_add", json!({"name": "Cut", "kind": "cut"}));
    app.refresh();
    let layer = app
        .project
        .board
        .user_layers
        .iter()
        .find(|l| l.name == "Cut")
        .map(|l| l.id)
        .ok_or("the cut layer should be added")?;
    app.tool_call(
        "board.layer_line_add",
        json!({"layer": layer, "x1": 25.0, "y1": 5.0, "x2": 35.0, "y2": 5.0}),
    );
    app.refresh();
    // Let the opening fade finish, so `before` is the settled drawing.
    for _ in 0..30 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    let before = line_colours(&ctx, &mut app);
    assert!(!before.is_empty(), "the board paints copper before focus");
    app.tree.expanded.insert("user".to_owned());
    let focus_key = format!("user/art:{layer}");
    press_on(&ctx, &mut app, &focus_key, egui::Key::F);
    let art_focus = "art:Cut".to_owned();
    assert_eq!(
        app.focus_layer.as_deref(),
        Some(art_focus.as_str()),
        "the cut layer is focused"
    );
    let after = line_colours(&ctx, &mut app);
    let faded = before
        .iter()
        .any(|b| after.contains(&b.linear_multiply(0.22)) && !after.contains(b));
    assert!(
        faded,
        "copper is still painted, at reduced strength: {}",
        app.message
    );
    press_on(&ctx, &mut app, &focus_key, egui::Key::F);
    assert!(app.focus_layer.is_none(), "focus is cleared");
    let after_clear = line_colours(&ctx, &mut app);
    let restored = before.iter().all(|b| after_clear.contains(b));
    assert!(restored, "full strength returns when focus clears");
    Ok(())
}

#[test]
fn a_newcomer_sees_attached_files_and_notes_in_the_tree() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    // Attach a file.
    let attached = app.tool_call(
        "file.attach",
        json!({"name": "datasheet.pdf", "data": "fake pdf content"}),
    );
    assert!(attached, "file.attach failed: {}", app.message);
    // Set a project note.
    let noted = app.tool_call(
        "project.set_meta",
        json!({"key": "notes", "value": "Test board for evaluation"}),
    );
    assert!(noted, "project.set_meta failed: {}", app.message);
    app.refresh();
    // The Attached files section appears.
    assert!(
        scrolled_to_left(&ctx, &mut app, "Attached files")?,
        "the Attached files section is in the tree: {}",
        app.message
    );
    // Open the group; the file row appears.
    app.tree.expanded.insert("files".to_owned());
    assert!(
        scrolled_to_left(&ctx, &mut app, "datasheet.pdf")?,
        "the attached file row is in the tree: {}",
        app.message
    );
    // The Project notes row appears.
    assert!(
        scrolled_to_left(&ctx, &mut app, "Project notes")?,
        "the Project notes row is in the tree: {}",
        app.message
    );
    // The note preview is shown.
    assert!(
        scrolled_to_left(&ctx, &mut app, "Test board for evaluation")?,
        "the note preview is shown: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_makes_a_drawn_layer_a_dotted_perforation() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    app.tool_call("board.layer_add", json!({"name": "Snap", "kind": "other"}));
    app.refresh();
    let id = app
        .project
        .board
        .user_layers
        .iter()
        .find(|l| l.name == "Snap")
        .map(|l| l.id)
        .ok_or("the Snap layer should be added")?;
    app.tree.expanded.insert("user".to_owned());
    let focus_key = format!("user/art:{id}");
    press_on(&ctx, &mut app, &focus_key, egui::Key::Enter);
    tap_properties_segment(&ctx, &mut app, "Kind", 1, 5)?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    tap_properties(&ctx, &mut app, "checkbox:Dotted")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let layer = app
        .project
        .board
        .user_layers
        .iter()
        .find(|l| l.id == id)
        .ok_or("the Snap layer should still exist")?;
    assert_eq!(
        layer.kind,
        pcbcraft_doc::ArtKind::Perforation,
        "the kind picker sets the layer kind"
    );
    assert!(layer.dotted, "the Dotted checkbox sets the dotted flag");
    app.tool_call("undo", json!({}));
    app.refresh();
    let layer = app
        .project
        .board
        .user_layers
        .iter()
        .find(|l| l.id == id)
        .ok_or("the Snap layer should still exist after undo")?;
    assert!(!layer.dotted, "undo reverses the dotted flag");
    Ok(())
}

#[test]
fn a_newcomer_deletes_a_drawn_layer_from_the_tree_and_undoes_it() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    app.tool_call("board.layer_add", json!({"name": "Snap", "kind": "other"}));
    app.refresh();
    let id = app
        .project
        .board
        .user_layers
        .iter()
        .find(|l| l.name == "Snap")
        .map(|l| l.id)
        .ok_or("the Snap layer should be added")?;
    app.tree.expanded.insert("user".to_owned());
    let focus_key = format!("user/art:{id}");
    press_on(&ctx, &mut app, &focus_key, egui::Key::Enter);
    app.tool_call("board.layer_delete", json!({"layer": id}));
    app.refresh();
    assert!(
        app.project.board.user_layers.is_empty(),
        "layer_delete removes the layer"
    );
    app.tool_call("undo", json!({}));
    app.refresh();
    assert!(
        app.project
            .board
            .user_layers
            .iter()
            .any(|l| l.name == "Snap"),
        "undo restores the layer"
    );
    Ok(())
}

#[test]
fn a_newcomer_expands_a_track_run_and_picks_one_segment() -> Result<(), String> {
    let (ctx, mut app) = pcb_app();
    app.tool_call(
        "track.route",
        json!({
            "from": {"footprint": 10, "pad": "1"},
            "to": {"footprint": 11, "pad": "1"},
            "layer": "F.Cu"
        }),
    );
    app.refresh();
    let net = app
        .project
        .board
        .tracks
        .first()
        .map(|t| t.net)
        .ok_or("routing should leave copper")?;
    let segments: Vec<Id> = app
        .project
        .board
        .tracks
        .iter()
        .filter(|t| t.net == net && t.layer == pcbcraft_doc::Layer::Front)
        .map(|t| t.id)
        .collect();
    assert!(segments.len() > 1, "the sample route bends: {:?}", segments);
    app.tree.expanded.insert("side:top".to_owned());
    app.tree.expanded.insert("side:top/copper".to_owned());
    app.tree
        .expanded
        .insert(format!("side:top/copper/net:{net}"));
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let (run_key, run_label) = {
        let env = crate::layers_tree::Env {
            project: &app.project,
            tab: crate::layers_tree::TreeTab::Layout,
            colours: app.colours(),
            hidden: &app.preferences.hidden_layers,
            focus: None,
            selected: app.selected,
            subject: Some(&app.subject),
            relations: Some(&crate::selection::relations(&app.project, &app.subject)),
            target: app.current_target(),
            revision: app.revision,
            parts_selected: 0,
            show_empty: false,
            stale: None,
        };
        let mut view = app.tree.clone();
        let rows = crate::layers_tree::rows(&env, &mut view);
        let run = rows
            .iter()
            .find(|r| {
                r.run_tracks
                    .as_ref()
                    .is_some_and(|ids| ids.len() == segments.len())
            })
            .ok_or("one run row should list the whole connection")?;
        (run.key.clone(), run.label.clone())
    };
    press_on(&ctx, &mut app, &run_key, egui::Key::Enter);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(
        app.selection().len(),
        segments.len(),
        "the run row selects every segment: {}",
        app.message
    );
    // Control ids fold digits to `#`, so J1.1 is listed as J#.#.
    let folded = super::audit::fold_label(&run_label);
    flips_to(
        &ctx,
        &mut app,
        &format!("button:Expand {folded}"),
        &format!("button:Collapse {folded}"),
    )?;
    // Back to the normal window height, so the tree scrolls to the segment row by that height.
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let one = *segments.last().ok_or("a segment id")?;
    let seg_key = {
        let env = crate::layers_tree::Env {
            project: &app.project,
            tab: crate::layers_tree::TreeTab::Layout,
            colours: app.colours(),
            hidden: &app.preferences.hidden_layers,
            focus: None,
            selected: app.selected,
            subject: Some(&app.subject),
            relations: Some(&crate::selection::relations(&app.project, &app.subject)),
            target: app.current_target(),
            revision: app.revision,
            parts_selected: 0,
            show_empty: false,
            stale: None,
        };
        crate::layers_tree::rows(&env, &mut app.tree)
            .iter()
            .find(|r| r.select == Some(one))
            .map(|r| r.key.clone())
            .ok_or("each segment has its own row under the run")?
    };
    press_on(&ctx, &mut app, &seg_key, egui::Key::Enter);
    assert_eq!(
        app.selected,
        Some(one),
        "one segment is selected on its own: {}",
        app.message
    );
    assert!(
        app.edit.extra.is_empty(),
        "the run row is no longer selected as a group"
    );
    Ok(())
}

/// Role, nesting level, selection and expansion for one Layers tree row in AccessKit.
#[derive(Debug, Clone, PartialEq, Eq)]
struct LayersTreeAccessKit {
    role: egui::accesskit::Role,
    level: Option<usize>,
    selected: Option<bool>,
    expanded: Option<bool>,
}

fn layers_tree_accesskit(
    output: &egui::FullOutput,
    tree_row_key: &str,
) -> Result<LayersTreeAccessKit, String> {
    let update = output
        .platform_output
        .accesskit_update
        .as_ref()
        .ok_or("the Layers tree should publish an accessibility tree")?;
    let target = egui::Id::new(("layers-tree-row", tree_row_key)).accesskit_id();
    let node = update
        .nodes
        .iter()
        .find(|(id, _)| id == &target)
        .map(|(_, node)| node)
        .ok_or_else(|| format!("no Layers tree row {tree_row_key:?} in the accessibility tree"))?;
    Ok(LayersTreeAccessKit {
        role: node.role(),
        level: node.level(),
        selected: node.is_selected(),
        expanded: node.is_expanded(),
    })
}

#[test]
fn a_newcomer_hears_layer_group_and_row_in_the_accessibility_tree() -> Result<(), String> {
    use egui::accesskit::Role;
    let (ctx, mut app) = pcb_app();
    let out = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let group = layers_tree_accesskit(&out, "side:top")?;
    assert_eq!(
        group,
        LayersTreeAccessKit {
            role: Role::TreeItem,
            level: Some(1),
            selected: Some(false),
            expanded: Some(true),
        },
        "the top layer group should read as an expanded tree item at level 1: {}",
        app.message
    );
    let row = layers_tree_accesskit(&out, "side:top/mask")?;
    assert_eq!(
        row,
        LayersTreeAccessKit {
            role: Role::TreeItem,
            level: Some(2),
            selected: Some(false),
            expanded: None,
        },
        "a sublayer row should read as a tree item with no expansion state: {}",
        app.message
    );
    press_on(&ctx, &mut app, "side:top/mask", egui::Key::Enter);
    let out = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let row = layers_tree_accesskit(&out, "side:top/mask")?;
    assert_eq!(
        row.selected,
        Some(true),
        "the activated sublayer row should read as selected: {}",
        app.message
    );
    Ok(())
}
