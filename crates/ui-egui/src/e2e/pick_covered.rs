//! End-to-end tests for picking an item buried in the canvas stack (#1197).
//!
//! # Rules
//! - A board track under a part is covered by clicking again, the right-click list,
//!   the keyboard and the Layers tree.
//! - A schematic wire under a symbol is covered only by the right-click list.
//!
//! # Dependencies
//! - crates/ui-egui/src/e2e/support.rs

use super::super::*;
use super::board::right_click;
use super::modifiers::{click, drag, sample, screen_of};
use super::support::*;
use crate::authoring;
use egui::Modifiers;
use pcbcraft_geom::Point;

const ALT: Modifiers = Modifiers {
    alt: true,
    ..Modifiers::NONE
};

/// A spot where a track runs under a part, clear of its pads and of the
/// track's ends, with the part and the track.
fn covered(app: &mut App, ctx: &egui::Context) -> Result<(Point, Id, Id), String> {
    let part = app
        .project
        .board
        .footprints
        .iter()
        .find(|f| {
            app.project
                .component(f.component)
                .is_some_and(|c| c.reference == "R1")
        })
        .ok_or("the sample has R1")?
        .clone();
    let (lo, hi) = app.bounds_of(part.id).ok_or("R1 has a box on the board")?;
    let at = Point::new((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0);
    app.run("net.create", json!({"name":"UNDER"}));
    let net = app.project.nets.last().ok_or("a net")?.id;
    app.run(
        "track.add",
        json!({"net":net,"width":0.3,
               "start":Point::new(at.x - 8.0, at.y),"end":Point::new(at.x + 8.0, at.y)}),
    );
    let track = app
        .project
        .board
        .tracks
        .iter()
        .find(|t| t.net == net)
        .ok_or_else(|| format!("a track: {}", app.message))?
        .id;
    // Zoomed in, the middle of the part is clear of the reach of its pads.
    app.needs_fit = false;
    app.pcb.center = at;
    app.pcb.zoom *= 3.0;
    for _ in 0..3 {
        frame(ctx, app, vec![], Modifiers::NONE);
    }
    assert!(
        app.pick_pad(at, app.pcb.zoom).is_none(),
        "clear of the pads"
    );
    let here = app.items_under(at, app.pcb.zoom);
    if !here.contains(&part.id) || !here.contains(&track) {
        return Err(format!(
            "the stack at R1 should list the part and the track, not {here:?}"
        ));
    }
    Ok((at, part.id, track))
}

/// A track through a pad on R1 so the pad and the track share the stack.
fn covered_by_pad(app: &mut App, ctx: &egui::Context) -> Result<(Point, Id, Id), String> {
    let part = app
        .project
        .board
        .footprints
        .iter()
        .find(|f| {
            app.project
                .component(f.component)
                .is_some_and(|c| c.reference == "R1")
        })
        .ok_or("the sample has R1")?
        .clone();
    let pad_no = part
        .pads
        .iter()
        .find(|p| p.number == "1")
        .map(|p| p.number.clone())
        .ok_or("R1 has pad 1")?;
    let at = part
        .pad_position(&pad_no)
        .ok_or("pad 1 has a place on the board")?;
    app.run("net.create", json!({"name":"PADHIDE"}));
    let net = app.project.nets.last().ok_or("a net")?.id;
    app.run(
        "track.add",
        json!({"net":net,"width":0.25,
               "start":Point::new(at.x - 6.0, at.y),"end":Point::new(at.x + 6.0, at.y)}),
    );
    let track = app
        .project
        .board
        .tracks
        .iter()
        .find(|t| t.net == net)
        .ok_or_else(|| format!("a track: {}", app.message))?
        .id;
    app.needs_fit = false;
    app.pcb.center = at;
    app.pcb.zoom *= 4.0;
    for _ in 0..3 {
        frame(ctx, app, vec![], Modifiers::NONE);
    }
    assert!(
        app.pick_pad(at, app.pcb.zoom).is_some(),
        "the stack sits on a pad"
    );
    let here = app.items_under(at, app.pcb.zoom);
    if !here.contains(&part.id) || !here.contains(&track) {
        return Err(format!(
            "the stack on pad 1 should list the part and the track, not {here:?}"
        ));
    }
    Ok((at, part.id, track))
}

/// A wire through the body of R1 on the schematic so the symbol and the wire
/// share the stack.
fn schematic_covered(app: &mut App, ctx: &egui::Context) -> Result<(Point, Id, Id), String> {
    let part = app
        .project
        .components
        .iter()
        .find(|c| c.reference == "R1")
        .ok_or("the sample has R1")?
        .clone();
    let (lo, hi) = app
        .bounds_of(part.id)
        .ok_or("R1 has a box on the schematic")?;
    let at = Point::new((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0);
    app.run("net.create", json!({"name":"UNDER"}));
    let net = app.project.nets.last().ok_or("a net")?.id;
    app.run(
        "wire.draw",
        json!({"net":net,"points":[Point::new(at.x - 8.0, at.y), Point::new(at.x + 8.0, at.y)]}),
    );
    let wire = app
        .project
        .drawn_wires
        .iter()
        .find(|w| w.net == Some(net))
        .ok_or_else(|| format!("a wire: {}", app.message))?
        .id;
    app.needs_fit = false;
    app.schematic.center = at;
    app.schematic.zoom *= 3.0;
    for _ in 0..3 {
        frame(ctx, app, vec![], Modifiers::NONE);
    }
    let zoom = app.schematic.zoom;
    let here = app.items_under(at, zoom);
    if !here.contains(&part.id) || !here.contains(&wire) {
        return Err(format!(
            "the stack at R1 should list the part and the wire, not {here:?}"
        ));
    }
    Ok((at, part.id, wire))
}

/// Where on screen a world point lands, clamped inside the canvas.
fn screen_for_click(app: &App, world: Point) -> Result<egui::Pos2, String> {
    let rect = app.canvas_rect;
    if rect.width() < 40.0 || rect.height() < 40.0 {
        return Err(format!(
            "the canvas should have a size before a click: {rect:?}"
        ));
    }
    let mut at = screen_of(app, world);
    at.x = at.x.clamp(rect.min.x + 5.0, rect.max.x - 5.0);
    at.y = at.y.clamp(rect.min.y + 5.0, rect.max.y - 5.0);
    let back = app.pcb.world(at, rect);
    if back.distance(world) * f64::from(app.pcb.zoom) > 6.0 {
        return Err(format!(
            "the click should land on the stack, not {back:?} (wanted {world:?})"
        ));
    }
    Ok(at)
}

/// Like [`screen_for_click`] on the schematic tab.
fn schematic_screen_for_click(app: &App, world: Point) -> Result<egui::Pos2, String> {
    let rect = app.canvas_rect;
    if rect.width() < 40.0 || rect.height() < 40.0 {
        return Err(format!(
            "the canvas should have a size before a click: {rect:?}"
        ));
    }
    let mut at = screen_of(app, world);
    at.x = at.x.clamp(rect.min.x + 5.0, rect.max.x - 5.0);
    at.y = at.y.clamp(rect.min.y + 5.0, rect.max.y - 5.0);
    let back = app.schematic.world(at, rect);
    if back.distance(world) * f64::from(app.schematic.zoom) > 6.0 {
        return Err(format!(
            "the click should land on the stack, not {back:?} (wanted {world:?})"
        ));
    }
    Ok(at)
}

/// Click a world point with the pointer, keeping the hit on the canvas.
fn click_world(
    ctx: &egui::Context,
    app: &mut App,
    world: Point,
    m: Modifiers,
) -> Result<(), String> {
    let at = screen_for_click(app, world)?;
    click(ctx, app, at, m);
    Ok(())
}

fn open_list(ctx: &egui::Context, app: &mut App) -> Result<(), String> {
    for letter in "select what".chars() {
        frame(
            ctx,
            app,
            vec![egui::Event::Text(letter.to_string())],
            Modifiers::NONE,
        );
    }
    key(ctx, app, egui::Key::ArrowRight);
    frame(ctx, app, vec![], Modifiers::NONE);
    Ok(())
}

#[test]
fn a_newcomer_does_not_cycle_after_selecting_the_part_from_elsewhere() -> Result<(), String> {
    let (mut app, ctx) = sample(Tab::Pcb);
    let (spot, part, track) = covered(&mut app, &ctx)?;
    click_world(&ctx, &mut app, spot, Modifiers::NONE)?;
    click_world(&ctx, &mut app, spot, Modifiers::NONE)?;
    assert_eq!(app.selected, Some(track), "the track is under the part");
    app.select(Some(part));
    click_world(&ctx, &mut app, spot, Modifiers::NONE)?;
    assert_eq!(
        app.selected,
        Some(part),
        "the first click after a non-canvas selection should keep the top item, not cycle"
    );
    click_world(&ctx, &mut app, spot, Modifiers::NONE)?;
    assert_eq!(app.selected, Some(track), "{}", app.message);
    Ok(())
}

#[test]
fn a_newcomer_clicks_again_to_reach_the_track_under_a_part() -> Result<(), String> {
    let (mut app, ctx) = sample(Tab::Pcb);
    let (spot, part, track) = covered(&mut app, &ctx)?;
    click_world(&ctx, &mut app, spot, Modifiers::NONE)?;
    assert_eq!(app.selected, Some(part), "the part on top is first");
    click_world(&ctx, &mut app, spot, Modifiers::NONE)?;
    assert_eq!(app.selected, Some(track), "{}", app.message);
    Ok(())
}

#[test]
fn a_newcomer_picks_the_covered_track_from_the_right_click_list() -> Result<(), String> {
    let (mut app, ctx) = sample(Tab::Pcb);
    let (spot, part, track) = covered(&mut app, &ctx)?;
    let at = screen_for_click(&app, spot)?;
    right_click(&ctx, &mut app, at);
    assert_eq!(
        app.selected,
        Some(part),
        "right-click keeps the part on top selected"
    );
    assert!(paints_text(&ctx, &mut app, "Select what is here")?);
    open_list(&ctx, &mut app)?;
    assert!(paints_text(&ctx, &mut app, "track on UNDER")?);
    authoring::tests::tap(&ctx, &mut app, "track on UNDER")?;
    assert_eq!(app.selected, Some(track), "{}", app.message);
    assert!(
        app.message.contains("Picked object 2 of 2"),
        "the menu pick should name the stack place: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_picks_a_track_hidden_under_a_pad_from_the_list() -> Result<(), String> {
    let (mut app, ctx) = sample(Tab::Pcb);
    let (spot, part, track) = covered_by_pad(&mut app, &ctx)?;
    let at = screen_for_click(&app, spot)?;
    right_click(&ctx, &mut app, at);
    assert_eq!(
        app.selected,
        Some(part),
        "right-click on the pad keeps the part on top selected"
    );
    assert!(paints_text(&ctx, &mut app, "Select what is here")?);
    open_list(&ctx, &mut app)?;
    assert!(paints_text(&ctx, &mut app, "track on PADHIDE")?);
    authoring::tests::tap(&ctx, &mut app, "track on PADHIDE")?;
    assert_eq!(app.selected, Some(track), "{}", app.message);
    assert!(
        app.message.contains("Picked object 2 of 2"),
        "the menu pick should name the stack place: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_picks_the_covered_wire_from_the_right_click_list_on_the_schematic()
-> Result<(), String> {
    let (mut app, ctx) = sample(Tab::Schematic);
    let (spot, part, wire) = schematic_covered(&mut app, &ctx)?;
    let at = schematic_screen_for_click(&app, spot)?;
    right_click(&ctx, &mut app, at);
    assert_eq!(
        app.selected,
        Some(part),
        "right-click keeps the part on top selected"
    );
    assert!(paints_text(&ctx, &mut app, "Select what is here")?);
    open_list(&ctx, &mut app)?;
    assert!(paints_text(&ctx, &mut app, "wire on UNDER")?);
    authoring::tests::tap(&ctx, &mut app, "wire on UNDER")?;
    assert_eq!(app.selected, Some(wire), "{}", app.message);
    assert!(
        app.message.contains("Picked object 2 of 2"),
        "the menu pick should name the stack place: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_picks_the_covered_track_from_the_menu_with_the_pointer_alone() -> Result<(), String> {
    let (mut app, ctx) = sample(Tab::Pcb);
    let (spot, part, track) = covered(&mut app, &ctx)?;
    let at = screen_for_click(&app, spot)?;
    right_click(&ctx, &mut app, at);
    assert_eq!(
        app.selected,
        Some(part),
        "right-click keeps the part on top selected"
    );
    authoring::tests::tap(&ctx, &mut app, "Select what is here")?;
    authoring::tests::tap(&ctx, &mut app, "track on UNDER")?;
    assert_eq!(app.selected, Some(track), "{}", app.message);
    click_world(&ctx, &mut app, spot, Modifiers::NONE)?;
    assert_eq!(
        app.selected,
        Some(part),
        "after the menu pick, another click on the same spot should cycle back to the part on top"
    );
    Ok(())
}

#[test]
fn a_newcomer_picks_the_covered_track_with_the_keyboard_alone() -> Result<(), String> {
    let (mut app, ctx) = sample(Tab::Pcb);
    let (spot, part, track) = covered(&mut app, &ctx)?;
    app.select(Some(part));
    frame(
        &ctx,
        &mut app,
        vec![egui::Event::Key {
            key: egui::Key::F10,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::SHIFT,
        }],
        Modifiers::SHIFT,
    );
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], Modifiers::NONE);
    }
    assert!(app.canvas_menu.is_some(), "Shift+F10 opens the canvas menu");
    assert_eq!(
        app.selected,
        Some(part),
        "Shift+F10 keeps the part on top selected"
    );
    assert!(
        paints_text(&ctx, &mut app, "Select what is here")?,
        "the covered-item list is visible"
    );
    open_list(&ctx, &mut app)?;
    let row = app
        .items_under(spot, app.pcb.zoom)
        .iter()
        .position(|id| *id == track)
        .ok_or("the track is listed")?;
    key(&ctx, &mut app, egui::Key::Home);
    for _ in 0..row {
        key(&ctx, &mut app, egui::Key::ArrowDown);
    }
    key(&ctx, &mut app, egui::Key::Enter);
    assert_eq!(app.selected, Some(track), "{}", app.message);
    Ok(())
}

#[test]
fn a_newcomer_opens_the_covered_list_with_shift_f10_on_the_selection_alone() -> Result<(), String> {
    let (mut app, ctx) = sample(Tab::Pcb);
    let (spot, part, track) = covered(&mut app, &ctx)?;
    app.select(Some(track));
    frame(
        &ctx,
        &mut app,
        vec![egui::Event::Key {
            key: egui::Key::F10,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::SHIFT,
        }],
        Modifiers::SHIFT,
    );
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], Modifiers::NONE);
    }
    assert!(app.canvas_menu.is_some(), "Shift+F10 opens the canvas menu");
    assert!(
        app.items_under(spot, app.pcb.zoom).contains(&track),
        "the track sits under the selection centre in this fixture"
    );
    assert!(
        app.items_under(spot, app.pcb.zoom).contains(&part),
        "the part on top is in the stack at the selection centre"
    );
    assert!(
        paints_text(&ctx, &mut app, "Select what is here")?,
        "the covered-item list is visible"
    );
    let row = app
        .items_under(spot, app.pcb.zoom)
        .iter()
        .position(|id| *id == part)
        .ok_or("the part on top is listed")?;
    key(&ctx, &mut app, egui::Key::Home);
    for _ in 0..row {
        key(&ctx, &mut app, egui::Key::ArrowDown);
    }
    key(&ctx, &mut app, egui::Key::Enter);
    assert_eq!(
        app.selected,
        Some(part),
        "the keyboard can reach the item on top from the selection-centre menu"
    );
    Ok(())
}

#[test]
fn a_newcomer_uses_alt_click_to_reach_the_track_under_a_part() -> Result<(), String> {
    let (mut app, ctx) = sample(Tab::Pcb);
    let (spot, part, track) = covered(&mut app, &ctx)?;
    click_world(&ctx, &mut app, spot, Modifiers::NONE)?;
    assert_eq!(app.selected, Some(part), "the part on top is first");
    click_world(&ctx, &mut app, spot, ALT)?;
    assert_eq!(app.selected, Some(track), "{}", app.message);
    Ok(())
}

#[test]
fn a_newcomer_cycles_with_a_plain_click_after_alt_reached_the_track_under_a_part()
-> Result<(), String> {
    let (mut app, ctx) = sample(Tab::Pcb);
    let (spot, part, track) = covered(&mut app, &ctx)?;
    click_world(&ctx, &mut app, spot, Modifiers::NONE)?;
    assert_eq!(app.selected, Some(part), "the part on top is first");
    click_world(&ctx, &mut app, spot, ALT)?;
    assert_eq!(app.selected, Some(track), "{}", app.message);
    click_world(&ctx, &mut app, spot, Modifiers::NONE)?;
    assert_eq!(
        app.selected,
        Some(part),
        "a plain click on the same spot should cycle after Alt reached the covered track"
    );
    Ok(())
}

#[test]
fn a_newcomer_uses_alt_click_at_a_stack_when_something_else_is_selected() -> Result<(), String> {
    let (mut app, ctx) = sample(Tab::Pcb);
    let (spot, part, track) = covered(&mut app, &ctx)?;
    let other = app
        .project
        .board
        .footprints
        .iter()
        .find(|f| f.id != part)
        .ok_or("another footprint on the sample board")?
        .id;
    app.select(Some(other));
    click_world(&ctx, &mut app, spot, ALT)?;
    assert_eq!(
        app.selected,
        Some(part),
        "Alt+click at the stack picks the top item when the prior selection is not in the stack"
    );
    click_world(&ctx, &mut app, spot, ALT)?;
    assert_eq!(app.selected, Some(track), "{}", app.message);
    Ok(())
}

#[test]
fn a_newcomer_drags_the_selected_track_even_with_a_part_on_top() -> Result<(), String> {
    let (mut app, ctx) = sample(Tab::Pcb);
    let (spot, part, track) = covered(&mut app, &ctx)?;
    let part_y = app
        .project
        .board
        .footprints
        .iter()
        .find(|f| f.id == part)
        .ok_or("the part")?
        .position
        .y;
    let at = screen_for_click(&app, spot)?;
    click_world(&ctx, &mut app, spot, Modifiers::NONE)?;
    click_world(&ctx, &mut app, spot, Modifiers::NONE)?;
    assert_eq!(app.selected, Some(track), "the track is selected");
    let before = app
        .project
        .board
        .tracks
        .iter()
        .find(|t| t.id == track)
        .ok_or("the track")?
        .start
        .y;
    drag(
        &ctx,
        &mut app,
        at,
        at + egui::vec2(0.0, 48.0),
        Modifiers::NONE,
    );
    let after = app
        .project
        .board
        .tracks
        .iter()
        .find(|t| t.id == track)
        .ok_or("the track")?
        .start
        .y;
    assert_ne!(before, after, "the track moved");
    let still = app
        .project
        .board
        .footprints
        .iter()
        .find(|f| f.id == part)
        .ok_or("the part")?
        .position
        .y;
    assert_eq!(still, part_y, "the part on top did not move");
    Ok(())
}

#[test]
fn a_newcomer_finds_a_covered_track_listed_under_its_net_in_the_layers_tree() -> Result<(), String>
{
    let (mut app, ctx) = sample(Tab::Pcb);
    let (spot, part, track) = covered(&mut app, &ctx)?;
    let net = app
        .project
        .board
        .tracks
        .iter()
        .find(|t| t.id == track)
        .ok_or("the track")?
        .net;
    click_world(&ctx, &mut app, spot, Modifiers::NONE)?;
    assert_eq!(
        app.selected,
        Some(part),
        "the part on top is picked first on the canvas"
    );
    for key in [
        "side:top/copper".to_owned(),
        format!("side:top/copper/net:{net}"),
    ] {
        app.tree.expanded.insert(key);
    }
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    assert!(
        paints_text(&ctx, &mut app, "UNDER")?,
        "the net stays visible in the tree while the part covers the track on the canvas"
    );
    let width = app
        .project
        .board
        .tracks
        .iter()
        .find(|t| t.id == track)
        .ok_or("the track")?
        .width;
    let track_label = format!("Track {width:.2} mm");
    assert!(
        // The row sits below the fold now that the tree has more rows above it.
        paints_text_tall(&ctx, &mut app, &track_label)?,
        "the covered track stays listed under its net without a tree search"
    );
    tap_left(&ctx, &mut app, &track_label)?;
    frame(&ctx, &mut app, vec![], Modifiers::NONE);
    assert_eq!(
        app.selected,
        Some(track),
        "picking the covered track in the tree selects it even when a part sits on top on the canvas"
    );
    assert_eq!(
        app.tree.cursor.as_deref(),
        Some(format!("side:top/copper/net:{net}/track:{track}").as_str()),
        "the covered track stays under its net in the tree"
    );
    Ok(())
}

fn pick_covered_file_doc() -> Result<String, String> {
    let src = include_str!("pick_covered.rs");
    let mut doc_lines = Vec::new();
    for line in src.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("//!") {
            doc_lines.push(rest.trim_start());
        } else if doc_lines.is_empty() {
            if trimmed.is_empty() {
                continue;
            }
            return Err("pick_covered.rs has no file doc comment".into());
        } else {
            break;
        }
    }
    Ok(doc_lines.join("\n"))
}

/// True when `src` defines an e2e story function named `story`.
fn e2e_story_defined(src: &str, story: &str) -> bool {
    let needle = format!("fn {story}(");
    src.contains(&needle)
}

#[test]
fn pick_covered_header_schematic_wire_lists_right_click_only() -> Result<(), String> {
    let doc = pick_covered_file_doc()?;
    let schematic_bullet = doc
        .lines()
        .find(|line| line.contains("schematic wire"))
        .ok_or_else(|| format!("header must document schematic wire coverage: {doc}"))?;
    if schematic_bullet.contains("only") && schematic_bullet.contains("right-click list") {
        Ok(())
    } else {
        Err(format!(
            "schematic wire bullet must say covered only via the right-click list: {schematic_bullet}"
        ))
    }
}

#[test]
fn pick_covered_header_board_track_methods_have_matching_stories() -> Result<(), String> {
    let doc = pick_covered_file_doc()?;
    let src = include_str!("pick_covered.rs");
    let board_methods = [
        (
            "clicking again",
            "a_newcomer_clicks_again_to_reach_the_track_under_a_part",
        ),
        (
            "right-click list",
            "a_newcomer_picks_the_covered_track_from_the_right_click_list",
        ),
        (
            "keyboard",
            "a_newcomer_picks_the_covered_track_with_the_keyboard_alone",
        ),
        (
            "Layers tree",
            "a_newcomer_finds_a_covered_track_listed_under_its_net_in_the_layers_tree",
        ),
    ];
    for (phrase, story) in board_methods {
        if !doc.contains(phrase) {
            return Err(format!("header should name board coverage for {phrase}"));
        }
        if !e2e_story_defined(src, story) {
            return Err(format!("missing story {story} for {phrase}"));
        }
    }
    let schematic_story =
        "a_newcomer_picks_the_covered_wire_from_the_right_click_list_on_the_schematic";
    if !e2e_story_defined(src, schematic_story) {
        return Err(format!("missing schematic story {schematic_story}"));
    }
    Ok(())
}
