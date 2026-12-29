//! Manufacture isolation preview warnings and the bring-up export view (#761).

use super::super::*;
use super::support::*;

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
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(
        app.tab,
        Tab::Pcb,
        "clicking the warning opens Layout at the place on the board"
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
