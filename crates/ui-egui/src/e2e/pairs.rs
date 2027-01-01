//! Differential pair routing: one drag lays both sides, bending at 45 degrees
//! unless 90 degree corners are selected in the Route tool.

use super::super::*;
use super::support::*;
use pcbcraft_geom::Point;
use pcbcraft_library::FootprintPad;

/// Two parts joined by a declared pair, pads stacked so the sides run
/// side by side. Returns the app plus both footprints' ids.
fn pair_board(right_angles: bool) -> Result<(App, Id, Id), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.run("project.set_auto_sync", json!({"auto_sync": false}));
    for (reference, y) in [("R1", 20.0), ("R2", 34.0)] {
        let x = if reference == "R1" { 10.0 } else { 50.0 };
        app.run(
            "component.add",
            json!({"kind":"resistor","reference":reference,"value":"1 k","position":{"x":x,"y":y}}),
        );
    }
    for pin in ["1", "2"] {
        app.run(
            "wire.connect",
            json!({"from":{"component":1,"pin":pin},"to":{"component":2,"pin":pin}}),
        );
    }
    let nets: Vec<Id> = app
        .project
        .components
        .first()
        .ok_or("the first part exists")?
        .pins
        .iter()
        .filter_map(|p| p.net)
        .collect();
    let (net_p, net_n) = (
        *nets.first().ok_or("pin 1 has a net")?,
        *nets.get(1).ok_or("pin 2 has a net")?,
    );
    app.run(
        "board.set_diffpair",
        json!({"name":"USB","net_p":net_p,"net_n":net_n,"gap":0.3}),
    );
    app.run("board.sync", json!({}));
    let ids: Vec<Id> = app.project.board.footprints.iter().map(|f| f.id).collect();
    // Right-angle pairs nest cleanly when the start pads stack vertically
    // and the end pads sit side by side, running upward; 45 degree pairs use
    // stacked pads at both ends running downward.
    let spots = if right_angles {
        [(10.0, 34.0), (50.0, 20.0)]
    } else {
        [(10.0, 20.0), (50.0, 34.0)]
    };
    for (k, (id, (x, y))) in ids.iter().zip(spots).enumerate() {
        let stacked = !right_angles || k == 0;
        let turns: &[f64] = if stacked {
            &[90.0, 270.0]
        } else {
            &[0.0, 180.0]
        };
        for degrees in turns {
            app.run("footprint.rotate", json!({"id":id,"degrees":degrees}));
            app.run("footprint.move", json!({"id":id,"position":{"x":x,"y":y}}));
            app.refresh();
            let at = |n: &str| app.project.footprint(*id).and_then(|f| f.pad_position(n));
            let (one, two) = (
                at("1").ok_or("pad 1 exists")?,
                at("2").ok_or("pad 2 exists")?,
            );
            let wanted = if stacked {
                two.y > one.y
            } else {
                two.x > one.x
            };
            if wanted {
                break;
            }
        }
    }
    app.refresh();
    let first = *ids.first().ok_or("a footprint was placed")?;
    let second = *ids.get(1).ok_or("two footprints were placed")?;
    Ok((app, first, second))
}

/// Small front SMD circle pad for pair-routing aim tests (leaves room for pair tracks).
fn repeated_pad_pair_smd_pad(number: &str, position: Point) -> FootprintPad {
    FootprintPad {
        number: number.into(),
        pad_type: "smd".into(),
        shape: "circle".into(),
        position,
        rotation: 0.0,
        size: Point::new(0.3, 0.3),
        layers: vec!["F.Cu".into()],
        drill: None,
        roundrect_ratio: None,
        chamfer: None,
        polygon: vec![],
        raw_source: String::new(),
    }
}

/// Connector footprint with two pads numbered `1` for pair-routing aim tests.
fn repeated_pad_pair_conn(pitch: f64) -> pcbcraft_library::FootprintDefinition {
    pcbcraft_library::FootprintDefinition {
        name: "PairConn".into(),
        description: String::new(),
        keywords: String::new(),
        pads: vec![
            repeated_pad_pair_smd_pad("1", Point::new(0.0, -pitch / 2.0)),
            repeated_pad_pair_smd_pad("1", Point::new(0.0, -12.0)),
            repeated_pad_pair_smd_pad("2", Point::new(0.0, pitch / 2.0)),
        ],
        graphics: vec![],
        model: None,
        rules: None,
        box_body: None,
        source: None,
        raw_source: String::new(),
        unsupported: vec![],
        retained: vec![],
    }
}

fn align_footprint_to_component(app: &mut App, component: Id) -> Result<(), String> {
    let position = app
        .project
        .component(component)
        .ok_or("the component exists")?
        .position;
    let footprint = app
        .project
        .board
        .footprints
        .iter()
        .find(|f| f.component == component)
        .ok_or("the board has a footprint for the component")?
        .id;
    app.run(
        "footprint.move",
        json!({"id": footprint, "position": {"x": position.x, "y": position.y}}),
    );
    app.refresh();
    Ok(())
}

/// Two connectors on a declared pair, each with duplicated pad number `1`.
fn repeated_pad_pair_board() -> Result<(App, Id, Id, Id, Id), String> {
    let gap = 0.3;
    // The route takes the board's default 0.35 mm track width, so the legs
    // need more than 0.65 mm between centres to keep the pair gap.
    let pitch = 0.8;
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.run("project.set_auto_sync", json!({"auto_sync": false}));
    app.run(
        "library.footprint.upsert",
        json!({"definition": repeated_pad_pair_conn(pitch)}),
    );
    let j1 = app.run_and_keep(
        "component.add",
        json!({"kind":"connector","reference":"J1","position":{"x":10.0,"y":20.0}}),
    )["id"]
        .as_u64()
        .ok_or("J1 was placed")?;
    // `run_and_keep` leaves the app on the old revision, which the engine
    // refuses for the next command.
    app.refresh();
    let j2 = app.run_and_keep(
        "component.add",
        json!({"kind":"connector","reference":"J2","position":{"x":50.0,"y":20.0}}),
    )["id"]
        .as_u64()
        .ok_or("J2 was placed")?;
    app.refresh();
    for pin in ["1", "2"] {
        app.run(
            "wire.connect",
            json!({"from":{"component":j1,"pin":pin},"to":{"component":j2,"pin":pin}}),
        );
    }
    let j1_pins = app
        .project
        .components
        .iter()
        .find(|c| c.id == j1)
        .ok_or("J1 exists")?;
    let net_p = j1_pins
        .pins
        .first()
        .ok_or("J1 pin 1")?
        .net
        .ok_or("pin 1 is netted")?;
    let net_n = j1_pins
        .pins
        .get(1)
        .ok_or("J1 pin 2")?
        .net
        .ok_or("pin 2 is netted")?;
    app.run(
        "board.set_diffpair",
        json!({"name":"USB","net_p":net_p,"net_n":net_n,"gap":gap}),
    );
    app.run("board.sync", json!({}));
    for component in [j1, j2] {
        app.run(
            "footprint.assign_custom",
            json!({"id": component, "name": "PairConn"}),
        );
        align_footprint_to_component(&mut app, component)?;
    }
    let fp_j1 = app
        .project
        .board
        .footprints
        .iter()
        .find(|f| f.component == j1)
        .ok_or("J1 footprint")?
        .id;
    let fp_j2 = app
        .project
        .board
        .footprints
        .iter()
        .find(|f| f.component == j2)
        .ok_or("J2 footprint")?
        .id;
    Ok((app, fp_j1, fp_j2, net_p, net_n))
}

fn drag_pair(app: &mut App, from: Id, to: Id) -> Result<(), String> {
    app.tab = Tab::Pcb;
    app.tool = Tool::Route(None);
    let start = app
        .project
        .footprint(from)
        .and_then(|f| f.pad_position("1"))
        .ok_or("the first part has pad 1")?;
    let end = app
        .project
        .footprint(to)
        .and_then(|f| f.pad_position("1"))
        .ok_or("the second part has pad 1")?;
    app.canvas_click(start, 1.0);
    app.canvas_click(end, 1.0);
    Ok(())
}

fn leans(t: &pcbcraft_doc::Track) -> bool {
    let (dx, dy) = ((t.end.x - t.start.x).abs(), (t.end.y - t.start.y).abs());
    dx > 1e-6 && dy > 1e-6
}

#[test]
fn a_newcomer_routes_a_pair_in_one_drag() -> Result<(), String> {
    let (mut app, from, to) = pair_board(false)?;
    drag_pair(&mut app, from, to)?;
    let pair = app
        .project
        .board
        .diff_pairs
        .first()
        .ok_or("a declared pair")?
        .clone();
    for net in [pair.net_p, pair.net_n] {
        assert!(
            app.project.board.tracks.iter().any(|t| t.net == net),
            "both sides get copper from one drag: {}",
            app.message
        );
    }
    let rows = pair_rows(&app.project, pair.net_p);
    assert!(
        rows.iter().any(|(k, v)| k == "Pair" && v.contains("USB")),
        "the properties name the pair"
    );
    assert!(
        rows.iter().any(|(k, _)| k == "Pair skew"),
        "and show the skew"
    );
    Ok(())
}

#[test]
fn a_newcomer_sees_a_pair_bend_at_45_degrees_by_default() -> Result<(), String> {
    let (mut app, from, to) = pair_board(false)?;
    assert!(
        app.preferences.chamfer_corners,
        "45 degree corners start on"
    );
    drag_pair(&mut app, from, to)?;
    let tracks = &app.project.board.tracks;
    assert!(!tracks.is_empty(), "the pair was routed: {}", app.message);
    for t in tracks.iter().filter(|t| leans(t)) {
        let (dx, dy) = ((t.end.x - t.start.x).abs(), (t.end.y - t.start.y).abs());
        assert!(
            (dx - dy).abs() < 1e-6,
            "slanted runs are exactly 45 degrees"
        );
    }
    assert!(
        tracks.iter().any(leans),
        "the pair bends through a slanted run: {} {:?}",
        app.message,
        tracks
            .iter()
            .map(|t| (t.net, t.start, t.end))
            .collect::<Vec<_>>()
    );
    Ok(())
}

#[test]
fn a_newcomer_turns_chamfer_corners_off_for_right_angles() -> Result<(), String> {
    let (mut app, from, to) = pair_board(true)?;
    // The Corners switch lives on the Layout tool bar.
    app.change_tab(Tab::Pcb);
    app.tool = Tool::Route(None);
    app.refresh();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    super::toolbar::tap_toolbar_corner(&ctx, &mut app, false)?;
    assert!(
        !app.preferences.chamfer_corners,
        "the 90 choice switches to right angles"
    );
    drag_pair(&mut app, from, to)?;
    let tracks = &app.project.board.tracks;
    assert!(!tracks.is_empty(), "the pair was routed: {}", app.message);
    assert!(
        !tracks.iter().any(leans),
        "with the setting off every corner is a right angle"
    );
    Ok(())
}

#[test]
fn a_newcomer_routes_a_pair_to_the_pointed_at_pad_when_numbers_repeat() -> Result<(), String> {
    let (mut app, fp_j1, fp_j2, net_p, net_n) = repeated_pad_pair_board()?;
    let footprint = app.project.footprint(fp_j1).ok_or("J1 footprint exists")?;
    let mut on_j1: Vec<Point> = footprint
        .pads_numbered("1")
        .map(|pad| footprint.pad_world_position(pad))
        .collect();
    assert_eq!(on_j1.len(), 2, "two pads share number 1");
    let to_at = app
        .project
        .footprint(fp_j2)
        .ok_or("J2 footprint exists")?
        .pad_position("1")
        .ok_or("J2 has pad 1")?;
    on_j1.sort_by(|a, b| a.distance(to_at).total_cmp(&b.distance(to_at)));
    let pointed_at = *on_j1.get(1).ok_or("the duplicate pad exists")?;
    assert!(
        pointed_at.distance(on_j1[0]) > 1.0,
        "the duplicate pad is far enough apart to tell apart"
    );
    app.tab = Tab::Pcb;
    app.tool = Tool::Route(None);
    let start = app
        .pick_route_end(pointed_at, 40.0)
        .ok_or("the start pad is under the pointer")?;
    let end = app
        .pick_route_end(to_at, 40.0)
        .ok_or("the end pad is under the pointer")?;
    assert_eq!(start.position(&app.project), Some(pointed_at));
    app.finish_route(&start, &end);
    app.refresh();
    let ends: Vec<Point> = app
        .project
        .board
        .tracks
        .iter()
        .filter(|t| t.net == net_p || t.net == net_n)
        .flat_map(|t| [t.start, t.end])
        .collect();
    assert!(
        ends.iter().any(|p| p.distance(pointed_at) < 1e-6),
        "the pair starts on the pad the pointer aimed at, not the nearer duplicate: {}",
        app.message
    );
    // Without `near` the far duplicate on J2 would win, being level with the start.
    assert!(
        ends.iter().any(|p| p.distance(to_at) < 1e-6),
        "the pair ends on the pad the pointer aimed at on the second connector: {}",
        app.message
    );
    Ok(())
}
