//! Manufacture isolation preview warnings and the bring-up export view (#761).

use super::super::*;
use super::support::*;
use pcbcraft_geom::Point;

fn toolpath_gap_place_from_message(message: &str) -> Result<[f64; 2], String> {
    let rest = message
        .strip_prefix("Toolpath gap near ")
        .ok_or("the gap warning should name its place")?;
    let coords = rest
        .split(" mm")
        .next()
        .ok_or("the gap warning should name millimetres")?;
    let mut parts = coords.split(',').map(str::trim);
    let x: f64 = parts
        .next()
        .ok_or("the gap warning needs an x coordinate")?
        .parse::<f64>()
        .map_err(|e| e.to_string())?;
    let y: f64 = parts
        .next()
        .ok_or("the gap warning needs a y coordinate")?
        .parse::<f64>()
        .map_err(|e| e.to_string())?;
    Ok([x, y])
}

fn walk_shapes<F: FnMut(&egui::Shape)>(shape: &egui::Shape, f: &mut F) {
    if let egui::Shape::Vec(inner) = shape {
        inner.iter().for_each(|s| walk_shapes(s, f));
    } else {
        f(shape);
    }
}

fn line_segments(output: &egui::FullOutput) -> Vec<[egui::Pos2; 2]> {
    let mut out = Vec::new();
    for clipped in &output.shapes {
        walk_shapes(&clipped.shape, &mut |shape| {
            if let egui::Shape::LineSegment { points, .. } = shape {
                out.push(*points);
            }
        });
    }
    out
}

fn near(a: egui::Pos2, b: egui::Pos2) -> bool {
    a.distance(b) < 2.0
}

fn segment_matches(segments: &[[egui::Pos2; 2]], from: egui::Pos2, to: egui::Pos2) -> bool {
    segments
        .iter()
        .any(|[a, b]| (near(*a, from) && near(*b, to)) || (near(*a, to) && near(*b, from)))
}

fn gap_cross_painted_at(app: &App, output: &egui::FullOutput, mm: [f64; 2]) -> bool {
    let p = canvas_screen(app, Point::new(mm[0], mm[1]));
    if !near(p, app.canvas_rect.center()) {
        return false;
    }
    let size = 6.0;
    let segs = line_segments(output);
    segment_matches(
        &segs,
        p + egui::vec2(-size, -size),
        p + egui::vec2(size, size),
    ) && segment_matches(
        &segs,
        p + egui::vec2(-size, size),
        p + egui::vec2(size, -size),
    )
}

/// Click the last on-screen label that contains `needle`, like [`authoring::tests::tap`]
/// but for rows that paint a full sentence.
fn tap_painted_containing(ctx: &egui::Context, app: &mut App, needle: &str) -> Result<(), String> {
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    frame(ctx, app, vec![], egui::Modifiers::NONE);
    let output = frame(ctx, app, vec![], egui::Modifiers::NONE);
    let mut pos = None;
    for shape in &output.shapes {
        if let egui::Shape::Text(text) = &shape.shape
            && text.galley.text().contains(needle)
        {
            let center = text.pos + text.galley.size() / 2.0;
            if shape.clip_rect.contains(center) {
                pos = Some(center);
            }
        }
    }
    let pos = pos.ok_or_else(|| format!("{needle} never appeared on screen"))?;
    tap_at(ctx, app, pos)
}

fn board_where_two_nets_are_closer_than_the_mill_tool(
    shared: &pcbcraft_mcp::SharedSession,
) -> Result<(), String> {
    use pcbcraft_doc::{Component, Footprint, Layer, Net, Pad, Pin, Track};
    use pcbcraft_geom::Point;
    let mut p = pcbcraft_doc::Project::default();
    p.board.width = 20.0;
    p.board.height = 20.0;
    p.nets.push(Net {
        id: 101,
        name: "A".into(),
        ..Net::default()
    });
    p.nets.push(Net {
        id: 102,
        name: "B".into(),
        ..Net::default()
    });
    p.components.push(Component {
        sourcing: Default::default(),
        id: 201,
        reference: "U1".into(),
        value: "A".into(),
        kind: "connector".into(),
        position: Point::new(5.0, 10.0),
        rotation: 0.0,
        pins: vec![Pin {
            number: "1".into(),
            name: "1".into(),
            offset: Point::default(),
            net: Some(101),
            electrical_type: "passive".into(),
            direction: None,
            unit: 1,
            appearances: vec![],
        }],
        units: vec![],
        library_symbol: None,
        library_footprint: None,
        fields: vec![],
        compliance: Default::default(),
        sheet: 0,
        include_in_bom: true,
        include_in_placement: true,
        instance: Default::default(),
        part: None,
        prototype: Default::default(),
    });
    p.components.push(Component {
        sourcing: Default::default(),
        id: 202,
        reference: "U2".into(),
        value: "B".into(),
        kind: "connector".into(),
        position: Point::new(6.05, 10.0),
        rotation: 0.0,
        pins: vec![Pin {
            number: "1".into(),
            name: "1".into(),
            offset: Point::default(),
            net: Some(102),
            electrical_type: "passive".into(),
            direction: None,
            unit: 1,
            appearances: vec![],
        }],
        units: vec![],
        library_symbol: None,
        library_footprint: None,
        fields: vec![],
        compliance: Default::default(),
        sheet: 0,
        include_in_bom: true,
        include_in_placement: true,
        instance: Default::default(),
        part: None,
        prototype: Default::default(),
    });
    let fp1 = Footprint {
        preserved: pcbcraft_doc::PreservedSource::default(),
        id: 10,
        component: 201,
        position: Point::new(5.0, 10.0),
        rotation: 0.0,
        pads: vec![Pad {
            number: "1".into(),
            offset: Point::default(),
            diameter: 2.0,
            net: Some(101),
            castellated: None,
            geometry: None,
        }],
        locked: None,
        side: None,
    };
    let fp2 = Footprint {
        preserved: pcbcraft_doc::PreservedSource::default(),
        id: 11,
        component: 202,
        position: Point::new(6.05, 10.0),
        rotation: 0.0,
        pads: vec![Pad {
            number: "1".into(),
            offset: Point::default(),
            diameter: 2.0,
            net: Some(102),
            castellated: None,
            geometry: None,
        }],
        locked: None,
        side: None,
    };
    p.board.footprints.push(fp1);
    p.board.footprints.push(fp2);
    p.board.tracks.push(Track {
        preserved: pcbcraft_doc::PreservedSource::default(),
        id: 20,
        net: 101,
        start: Point::new(6.0, 10.0),
        end: Point::new(6.02, 10.0),
        width: 0.4,
        layer: Layer::Front,
        arc: None,
    });
    let mut s = shared.lock().map_err(|e| e.to_string())?;
    s.replace(p).map_err(|e| e.to_string())?;
    s.revision += 1;
    Ok(())
}

fn board_with_narrow_isolation_gap(shared: &pcbcraft_mcp::SharedSession) -> Result<(), String> {
    let mut s = shared.lock().map_err(|e| e.to_string())?;
    s.execute(
        "board.set_outline",
        json!({"points":[[0.0,0.0],[40.0,0.0],[40.0,30.0],[0.0,30.0]]}),
        None,
    )
    .map_err(|e| e.to_string())?;
    let net = s
        .execute("net.create", json!({"name":"A"}), None)
        .map_err(|e| e.to_string())?["result"]["id"]
        .as_u64()
        .ok_or("net id")?;
    let y = 5.0 + 0.3 + 0.3;
    s.execute(
        "track.add",
        json!({"net":net,"start":[5.0,5.0],"end":[15.0,5.0],"width":0.3,"layer":"F.Cu"}),
        None,
    )
    .map_err(|e| e.to_string())?;
    s.execute(
        "track.add",
        json!({"net":net,"start":[5.0,y],"end":[15.0,y],"width":0.3,"layer":"F.Cu"}),
        None,
    )
    .map_err(|e| e.to_string())?;
    s.revision += 1;
    Ok(())
}

/// A newcomer opens the CNC isolation preview and reads the engine reason when isolation is refused.
#[test]
fn a_newcomer_reads_the_engine_reason_when_cnc_isolation_preview_fails() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    board_where_two_nets_are_closer_than_the_mill_tool(&shared)?;
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.make_dir = dir.path().to_string_lossy().into_owned();
    app.refresh();
    app.run(
        "machine.install",
        json!({"id": "snapmaker-2-a350t-200w-cnc"}),
    );
    app.refresh();
    let ctx = egui::Context::default();
    app.change_tab(Tab::PlotFiles);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "Machines")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "Snapmaker 2 A350T 200W CNC")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let reason = "less than the";
    assert!(
        paints_text(&ctx, &mut app, reason)?,
        "the CNC preview shows why isolation failed, not only the generic caption: {}",
        app.message
    );
    let generic = pcbcraft_text::Catalog::english().get("manufacture.cnc_preview.failed");
    assert!(
        !paints_text(&ctx, &mut app, &generic)?,
        "the generic failed caption must not replace the engine reason"
    );
    Ok(())
}

/// A newcomer opens the CNC isolation preview, reads a toolpath gap warning and jumps to it on the board.
#[test]
fn a_newcomer_reads_a_toolpath_gap_warning_in_the_cnc_preview() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    board_with_narrow_isolation_gap(&shared)?;
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.make_dir = dir.path().to_string_lossy().into_owned();
    app.refresh();
    app.run(
        "machine.install",
        json!({"id": "snapmaker-2-a350t-200w-cnc"}),
    );
    app.refresh();
    let ctx = egui::Context::default();
    app.change_tab(Tab::PlotFiles);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "Machines")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "Snapmaker 2 A350T 200W CNC")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let warning = "Toolpath gap near";
    assert!(
        paints_text(&ctx, &mut app, warning)?,
        "the CNC preview lists the gap: {}",
        app.message
    );
    tap_painted_containing(&ctx, &mut app, warning)?;
    let output = frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(
        app.tab,
        Tab::Pcb,
        "clicking the warning opens Layout at the place on the board"
    );
    let place = toolpath_gap_place_from_message(&app.message)?;
    assert!(
        (app.pcb.center.x - place[0]).abs() < 0.05 && (app.pcb.center.y - place[1]).abs() < 0.05,
        "clicking the warning centres the view on the gap: {}",
        app.message
    );
    assert!(
        app.pcb.zoom >= 12.0,
        "the view zooms in enough to see the gap place: {}",
        app.pcb.zoom
    );
    assert!(
        gap_cross_painted_at(&app, &output, place),
        "the layout canvas marks the gap place: {}",
        app.message
    );
    Ok(())
}

/// A newcomer picks the bring-up test plan and sees an uncovered net in the export view.
#[test]
fn a_newcomer_sees_an_uncovered_net_in_the_bring_up_export_view() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    {
        let mut s = shared.lock().map_err(|e| e.to_string())?;
        s.project.parameters.insert(
            "probe_min_pad_mm".into(),
            pcbcraft_doc::Parameter {
                value: 0.8,
                note: String::new(),
            },
        );
        s.project.nets.push(pcbcraft_doc::Net {
            id: 2,
            name: "I2C_SDA".into(),
            ..Default::default()
        });
        s.execute(
            "track.add",
            json!({"net":2,"start":[1.0,1.0],"end":[5.0,1.0],"width":0.3,"layer":"F.Cu"}),
            None,
        )
        .map_err(|e| e.to_string())?;
        s.revision += 1;
    }
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.make_dir = dir.path().to_string_lossy().into_owned();
    app.refresh();
    let ctx = egui::Context::default();
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    super::export::file_export(&ctx, &mut app, "More…")?;
    authoring::tests::tap(&ctx, &mut app, "Bring-up test plan")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text(&ctx, &mut app, "Nets without a probe pad")?,
        "the bring-up export view heads its list of uncovered nets"
    );
    let uncovered_line = "I2C_SDA has no probe pad";
    assert!(
        paints_text(&ctx, &mut app, uncovered_line)?,
        "the bring-up export view lists the uncovered net"
    );
    Ok(())
}
