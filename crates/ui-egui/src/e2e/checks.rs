//! End-to-end stories for design checks: findings in the bottom sheet, silencing, custom rules
//! and jumps to the copper named in a row. Each `a_newcomer_*` test drives the real window
//! like a first-time user.
//!
//! # Rules
//! - Tests act through the helpers in `support` and the shared session; they assert on what
//!   the user would see.
//!
//! # Dependencies
//! - crates/ui-egui/src/e2e/support.rs
use super::super::bottom_sheet::{SeverityFilter, SheetTab};
use super::super::*;
use super::support::*;

#[test]
fn a_newcomer_sees_findings_as_rows_in_the_bottom_sheet() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        !app.region().bottom_open,
        "the sheet starts collapsed to its tab strip"
    );
    assert!(
        paints_text(&ctx, &mut app, "Console")?,
        "the collapsed sheet still shows its tabs"
    );
    authoring::tests::open_page(&ctx, &mut app, "Checks")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(app.region().bottom_open, "View > Checks opens the sheet");
    for word in ["Run checks", "All findings", "Show", "Hide", "Mute"] {
        assert!(
            paints_text(&ctx, &mut app, word)?,
            "the Findings tab offers {word}: {}",
            app.message
        );
    }
    let first = app
        .checks
        .get("erc")
        .and_then(Value::as_array)
        .and_then(|v| v.first())
        .or_else(|| {
            app.checks
                .get("drc")
                .and_then(Value::as_array)
                .and_then(|v| v.first())
        })
        .and_then(|f| f.get("message"))
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or("the practice board should have findings")?;
    assert!(
        paints_text(&ctx, &mut app, &first)?,
        "a finding is one row with its message: {first}"
    );
    Ok(())
}
#[test]
fn a_newcomer_quiets_a_check_that_nags() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::open_page(&ctx, &mut app, "Rules")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        scrolled_to_at(&ctx, &mut app, "HOW STRICT TO BE", 720.0)?,
        "the rules dock should also say how loud each check is: {}",
        app.message
    );
    assert!(
        scrolled_to_at(&ctx, &mut app, "missing footprint", 720.0)?,
        "the last automatic check row is on screen: {}",
        app.message
    );
    authoring::tests::tap(&ctx, &mut app, "off")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.refresh();
    assert!(
        app.project.rule_disabled("missing_footprint"),
        "the bottom check is silenced by one click: {}",
        app.message
    );
    assert!(
        scrolled_to_at(&ctx, &mut app, "missing footprint", 720.0)?,
        "the same row stays on screen for Auto: {}",
        app.message
    );
    authoring::tests::tap(&ctx, &mut app, "Auto")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.refresh();
    assert!(
        !app.project.rule_severity.contains_key("missing_footprint"),
        "Auto hands the choice back to the built-in default: {}",
        app.message
    );
    Ok(())
}
#[test]
fn a_newcomer_silences_a_check_around_a_spot() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let total = |app: &App| -> usize {
        ["erc", "drc"]
            .iter()
            .map(|k| {
                app.checks
                    .get(*k)
                    .and_then(Value::as_array)
                    .map_or(0, |v| v.len())
            })
            .sum()
    };
    let before = total(&app);
    assert!(
        before > 0,
        "the practice board has findings to quiet: {}",
        app.message
    );
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::open_page(&ctx, &mut app, "Checks")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text(&ctx, &mut app, "Mute")?,
        "every finding offers to quiet its corner of the board: {}",
        app.message
    );
    authoring::tests::tap(&ctx, &mut app, "Mute")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.refresh();
    let code = app
        .project
        .rule_regions
        .keys()
        .next()
        .cloned()
        .ok_or("one click should draw a quiet zone")?;
    assert!(
        total(&app) < before,
        "the finding inside that zone stops nagging: {}",
        app.message
    );
    assert!(
        paints_text(&ctx, &mut app, "Quiet zones")?,
        "the quiet zones are listed so they can be cleared: {}",
        app.message
    );
    authoring::tests::tap(&ctx, &mut app, &format!("Clear {code} zones"))?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.refresh();
    assert!(
        app.project
            .rule_regions
            .get(&code)
            .is_none_or(|v| v.is_empty()),
        "clearing hands the whole board back to the check: {}",
        app.message
    );
    Ok(())
}
#[test]
fn a_newcomer_hides_a_finding_they_have_checked() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    app.tool_call(
        "component.add",
        json!({"kind":"resistor","position":{"x":20.0,"y":20.0},"reference":"R9"}),
    );
    let r9 = |app: &App| -> usize {
        app.checks
            .get("erc")
            .and_then(Value::as_array)
            .map(|rows| {
                rows.iter()
                    .filter(|r| {
                        r.get("message")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .contains("R9")
                    })
                    .count()
            })
            .unwrap_or(0)
    };
    let total = |app: &App| -> usize {
        ["erc", "drc"]
            .iter()
            .map(|k| {
                app.checks
                    .get(*k)
                    .and_then(Value::as_array)
                    .map_or(0, |v| v.len())
            })
            .sum()
    };
    assert!(
        r9(&app) == 2 && total(&app) > 2,
        "the stray part adds two findings to a board that already has some copper to flag: {}",
        app.message
    );
    let before = total(&app);
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::open_page(&ctx, &mut app, "Checks")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text(&ctx, &mut app, "Hide")?,
        "every finding offers to be hidden: {}",
        app.message
    );
    authoring::tests::tap(&ctx, &mut app, "Hide")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.refresh();
    assert!(
        total(&app) < before,
        "hiding one finding takes it out of the list: {}",
        app.message
    );
    let code = app
        .project
        .rule_exclusions
        .keys()
        .next()
        .cloned()
        .ok_or("a hidden finding should be remembered by its check")?;
    let label = format!("Bring back {code}");
    assert!(
        paints_text(&ctx, &mut app, &label)?,
        "the app keeps a way back for everything hidden: {}",
        app.message
    );
    authoring::tests::tap(&ctx, &mut app, &label)?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.refresh();
    assert_eq!(
        total(&app),
        before,
        "bringing it back shows every hidden finding again: {}",
        app.message
    );
    Ok(())
}
#[test]
fn a_newcomer_writes_their_own_check() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::open_page(&ctx, &mut app, "Rules")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        scrolled_to_at(&ctx, &mut app, "CHECKS YOU WRITE", 720.0)?,
        "the rules dock invites a check of your own: {}",
        app.message
    );
    app.custom_name = "keep it small".into();
    app.custom_measure = 2;
    app.custom_limit = 2.0;
    app.custom_loud = true;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::tap(&ctx, &mut app, "Add this check")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.refresh();
    assert!(
        app.project
            .custom_checks
            .iter()
            .any(|c| c.name == "keep it small"),
        "the check is written into the design: {}",
        app.message
    );
    authoring::tests::open_page(&ctx, &mut app, "Checks")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let named = app
        .checks
        .get("drc")
        .and_then(Value::as_array)
        .into_iter()
        .chain(app.checks.get("erc").and_then(Value::as_array))
        .flatten()
        .find(|f| {
            f.get("code")
                .and_then(Value::as_str)
                .is_some_and(|c| c.starts_with("custom_"))
        })
        .and_then(|f| f.get("message"))
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or("the custom check should fire on the practice board")?;
    assert!(
        paints_text(&ctx, &mut app, &named)?,
        "the sheet lists the check's finding: {}",
        app.message
    );
    assert!(
        paints_text(&ctx, &mut app, "1 error")?,
        "a breach of a must-fix check lands in the footer count: {}",
        app.message
    );
    authoring::tests::open_page(&ctx, &mut app, "Rules")?;
    scrolled_to_at(&ctx, &mut app, "Remove this check", 700.0)?;
    authoring::tests::tap(&ctx, &mut app, "Remove this check")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.refresh();
    assert!(
        app.project.custom_checks.is_empty(),
        "one click takes the check away again: {}",
        app.message
    );
    Ok(())
}

#[test]
fn a_newcomer_jumps_from_a_finding_to_the_copper_it_names() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let ctx = egui::Context::default();
    for name in ["GND", "LED", "VCC"] {
        app.open_sheet(SheetTab::Findings);
        app.selected = None;
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        authoring::tests::tap(
            &ctx,
            &mut app,
            &format!("{name} has disconnected copper islands"),
        )?;
        assert_eq!(app.tab, Tab::Pcb, "{name}: the finding opens the board");
        assert!(
            app.selected.is_some(),
            "{name}: the finding picks its copper"
        );
    }
    Ok(())
}

/// A newcomer opens the sample board that carries three known problems and
/// reads them on the Checks sheet: one error and two warnings.
#[test]
fn a_newcomer_reads_the_showcase_findings() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("examples")
        .join("showcase-with-findings.pcbcraft");
    let path = path.to_str().ok_or("the example path is text")?.to_owned();
    assert!(
        app.tool_call("open", json!({ "path": path })),
        "the example opens: {}",
        app.message
    );
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let level = |name: &str| -> usize {
        ["erc", "drc"]
            .iter()
            .filter_map(|key| app.checks.get(*key).and_then(serde_json::Value::as_array))
            .flatten()
            .filter(|f| f.get("severity").and_then(serde_json::Value::as_str) == Some(name))
            .count()
    };
    assert_eq!(level("error"), 1, "one error is waiting");
    assert_eq!(level("warning"), 2, "two warnings are waiting");
    authoring::tests::open_page(&ctx, &mut app, "Checks")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let error_message = ["erc", "drc"]
        .iter()
        .filter_map(|key| app.checks.get(*key).and_then(serde_json::Value::as_array))
        .flatten()
        .find(|f| f.get("severity").and_then(serde_json::Value::as_str) == Some("error"))
        .and_then(|f| f.get("message"))
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
        .ok_or("the error finding has a message")?;
    assert!(
        paints_text(&ctx, &mut app, &error_message)?,
        "the error is named on the Checks sheet: {error_message}"
    );
    Ok(())
}

fn decoupling_distance_findings(app: &App) -> usize {
    app.checks
        .get("drc")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|f| f.get("code").and_then(Value::as_str) == Some("decoupling_distance"))
        .count()
}

/// A newcomer tightens the decoupling limit on a net class and sees the
/// distance finding appear, then undoes the edit and sees it clear.
#[test]
fn a_newcomer_changes_the_decoupling_limit_and_sees_the_findings_change() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    {
        let mut s = shared.lock().map_err(|e| e.to_string())?;
        s.project.auto_sync = false;
        fn exec(
            s: &mut pcbcraft_engine::Session,
            command: &str,
            params: Value,
        ) -> Result<Value, String> {
            s.execute(command, params, None).map_err(|e| e.to_string())
        }
        let id = |v: &Value| -> Result<u64, String> {
            v["result"]["id"]
                .as_u64()
                .ok_or_else(|| "command returned no id".into())
        };
        let u1 = id(&exec(
            &mut s,
            "component.add",
            json!({"kind":"resistor","reference":"U1","value":"MCU","position":{"x":10,"y":10}}),
        )?)?;
        let c1 = id(&exec(
            &mut s,
            "component.add",
            json!({"kind":"capacitor","reference":"C1","value":"100n","position":{"x":40,"y":10}}),
        )?)?;
        let vcc = id(&exec(&mut s, "net.create", json!({"name":"VCC"}))?)?;
        let gnd = id(&exec(&mut s, "net.create", json!({"name":"GND"}))?)?;
        for (net, a, ap, b, bp) in [(vcc, u1, "1", c1, "1"), (gnd, c1, "2", u1, "2")] {
            exec(
                &mut s,
                "wire.connect",
                json!({"net":net,"from":{"component":a,"pin":ap},"to":{"component":b,"pin":bp}}),
            )?;
        }
        for c in s.project.components.iter_mut().filter(|c| c.id == u1) {
            for p in c.pins.iter_mut().filter(|p| p.number == "1") {
                p.electrical_type = "power_in".into();
            }
        }
        exec(&mut s, "board.sync", json!({}))?;
        exec(
            &mut s,
            "rules.decoupling_set",
            json!({"max_distance_mm": 50.0}),
        )?;
        let fp_u1 = s
            .project
            .board
            .footprints
            .iter()
            .find(|f| f.component == u1)
            .map(|f| f.id)
            .ok_or("U1 has no footprint")?;
        let fp_c1 = s
            .project
            .board
            .footprints
            .iter()
            .find(|f| f.component == c1)
            .map(|f| f.id)
            .ok_or("C1 has no footprint")?;
        exec(
            &mut s,
            "footprint.move",
            json!({"id":fp_u1,"position":{"x":40.0,"y":40.0}}),
        )?;
        let u1_at = s
            .project
            .footprint(fp_u1)
            .and_then(|f| f.pad_position("1"))
            .ok_or("U1 supply pad moved")?;
        let c1_fp = s.project.footprint(fp_c1).ok_or("C1 footprint")?;
        let c1_pad = c1_fp.pad_position("1").ok_or("C1 supply pad")?;
        let c1_pos = c1_fp.position;
        let target_y = u1_at.y - 5.0;
        exec(
            &mut s,
            "footprint.move",
            json!({
                "id":fp_c1,
                "position":{
                    "x":c1_pos.x + u1_at.x - c1_pad.x,
                    "y":c1_pos.y + target_y - c1_pad.y,
                }
            }),
        )?;
        exec(
            &mut s,
            "track.add",
            json!({
                "net":vcc,
                "start":{"x":u1_at.x,"y":u1_at.y},
                "end":{"x":u1_at.x,"y":target_y},
                "width":0.2
            }),
        )?;
        let class = id(&exec(
            &mut s,
            "netclass.add",
            json!({"name":"Supply","clearance":0.2,"width":0.3}),
        )?)?;
        exec(&mut s, "netclass.assign", json!({"net":vcc,"class":class}))?;
    }
    let mut app = App::create(shared.clone(), Preferences::default(), None, None);
    app.refresh();
    assert_eq!(
        decoupling_distance_findings(&app),
        0,
        "a loose project limit leaves a 5 mm path clean"
    );
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::open_page(&ctx, &mut app, "Rules")?;
    authoring::tests::tap(&ctx, &mut app, "Net classes")?;
    authoring::tests::tap(&ctx, &mut app, "Supply")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text(&ctx, &mut app, "Decoupling distance limit")?,
        "the class editor shows the decoupling limit"
    );
    type_into(&ctx, &mut app, "spinbutton:Decoupling distance limit", "3")?;
    app.refresh();
    assert_eq!(
        decoupling_distance_findings(&app),
        1,
        "tightening the class limit reports the far capacitor: {}",
        app.message
    );
    app.tool_call("undo", json!({}));
    app.refresh();
    assert_eq!(
        decoupling_distance_findings(&app),
        0,
        "one undo restores the loose project default: {}",
        app.message
    );
    Ok(())
}

/// A newcomer types a class decoupling limit below 0.1 mm and reads why it was refused.
#[test]
fn a_newcomer_sees_why_a_decoupling_limit_below_0_1_mm_was_refused() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    {
        let mut s = shared.lock().map_err(|e| e.to_string())?;
        let class = s
            .execute(
                "netclass.add",
                json!({"name":"Supply","clearance":0.2,"width":0.3}),
                None,
            )
            .map_err(|e| e.to_string())?;
        let class_id = class["result"]["id"]
            .as_u64()
            .ok_or("netclass.add returned no id")?;
        s.execute(
            "rules.decoupling_set",
            json!({"class": class_id, "max_distance_mm": 5.0}),
            None,
        )
        .map_err(|e| e.to_string())?;
    }
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    let ctx = egui::Context::default();
    authoring::tests::open_page(&ctx, &mut app, "Rules")?;
    authoring::tests::tap(&ctx, &mut app, "Net classes")?;
    authoring::tests::tap(&ctx, &mut app, "Supply")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let before = app.revision;
    type_into(
        &ctx,
        &mut app,
        "spinbutton:Decoupling distance limit",
        "0.05",
    )?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert_eq!(
        before, app.revision,
        "a limit below 0.1 mm must not run rules.decoupling_set: {}",
        app.message
    );
    assert!(
        paints_text(&ctx, &mut app, "Enter a value from 0.100 to 50.000 mm.")?,
        "the refusal is painted under the field: {}",
        app.message
    );
    Ok(())
}

/// A newcomer presses Use default on a net class decoupling limit and the
/// class no longer overrides the project distance.
#[test]
fn a_newcomer_clears_a_class_decoupling_limit_with_use_default() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let class_id = {
        let mut s = shared.lock().map_err(|e| e.to_string())?;
        let class = s
            .execute(
                "netclass.add",
                json!({"name":"Supply","clearance":0.2,"width":0.3}),
                None,
            )
            .map_err(|e| e.to_string())?;
        let class_id = class["result"]["id"]
            .as_u64()
            .ok_or("netclass.add returned no id")?;
        s.execute(
            "rules.decoupling_set",
            json!({"class": class_id, "max_distance_mm": 5.0}),
            None,
        )
        .map_err(|e| e.to_string())?;
        class_id
    };
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    assert!(
        app.project.decoupling.class_max_mm.contains_key(&class_id),
        "the session should start with a class decoupling limit"
    );
    let ctx = egui::Context::default();
    authoring::tests::open_page(&ctx, &mut app, "Rules")?;
    authoring::tests::tap(&ctx, &mut app, "Net classes")?;
    authoring::tests::tap(&ctx, &mut app, "Supply")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text(&ctx, &mut app, "Use default")?,
        "a class limit should offer Use default: {}",
        app.message
    );
    authoring::tests::tap(&ctx, &mut app, "Use default")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.refresh();
    assert!(
        !app.project.decoupling.class_max_mm.contains_key(&class_id),
        "Use default should remove the class limit: {}",
        app.message
    );
    assert!(
        paints_text(
            &ctx,
            &mut app,
            "project default by capacitor value: 2, 5 or 20 mm"
        )?,
        "the field should follow the project default after clear: {}",
        app.message
    );
    Ok(())
}

/// A newcomer turns the practice resistor into a chip that draws power, gives
/// it a bypass capacitor, then deletes the capacitor and reads the new finding
/// on the Checks sheet. The finding names the pin and the value to add.
#[test]
fn a_newcomer_sees_a_decoupling_finding_when_the_capacitor_is_removed() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared.clone(), Preferences::default(), None, None);
    app.refresh();
    assert!(app.tool_call("sample_design", json!({})), "{}", app.message);
    {
        let mut s = shared.lock().map_err(|e| e.to_string())?;
        let r1 = s
            .project
            .components
            .iter_mut()
            .find(|c| c.reference == "R1")
            .ok_or("the sample has R1")?;
        // The check is about integrated circuits, so the stand-in part becomes one.
        r1.kind = "ic".into();
        for pin in r1.pins.iter_mut().filter(|p| p.number == "1") {
            pin.electrical_type = "power_in".into();
            pin.name = "VDD".into();
        }
    }
    let run = |app: &mut App, command: &str, params: Value| -> Result<Value, String> {
        let s = shared.clone();
        let out = s
            .lock()
            .map_err(|e| e.to_string())?
            .execute(command, params, None)
            .map_err(|e| e.to_string())?;
        app.refresh();
        Ok(out)
    };
    let ids = |app: &App, reference: &str| -> Result<u64, String> {
        app.project
            .components
            .iter()
            .find(|c| c.reference == reference)
            .map(|c| c.id)
            .ok_or_else(|| format!("no {reference}"))
    };
    let net = |app: &App, name: &str| -> Result<u64, String> {
        app.project
            .nets
            .iter()
            .find(|n| n.name == name)
            .map(|n| n.id)
            .ok_or_else(|| format!("no net {name}"))
    };
    let (r1, d1) = (ids(&app, "R1")?, ids(&app, "D1")?);
    let (vcc, gnd) = (net(&app, "VCC")?, net(&app, "GND")?);
    let added = run(
        &mut app,
        "component.add",
        json!({"kind":"capacitor","reference":"C1","value":"100n","position":{"x":40,"y":30}}),
    )?;
    let c1 = added["result"]["id"]
        .as_u64()
        .ok_or("the capacitor has an id")?;
    run(
        &mut app,
        "wire.connect",
        json!({"net":vcc,"from":{"component":r1,"pin":"1"},"to":{"component":c1,"pin":"1"}}),
    )?;
    run(
        &mut app,
        "wire.connect",
        json!({"net":gnd,"from":{"component":d1,"pin":"2"},"to":{"component":c1,"pin":"2"}}),
    )?;
    let found = |app: &App| -> Vec<String> {
        app.checks
            .get("erc")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|f| f.get("code").and_then(Value::as_str) == Some("missing_decoupling"))
            .filter_map(|f| f.get("message").and_then(Value::as_str).map(str::to_owned))
            .collect()
    };
    run(
        &mut app,
        "rules.decoupling_set",
        json!({"max_distance_mm": 50.0}),
    )?;
    assert!(
        found(&app).is_empty(),
        "with a capacitor on the supply there is no finding: {:?}",
        found(&app)
    );
    run(&mut app, "object.delete", json!({"id": c1}))?;
    let messages = found(&app);
    assert_eq!(
        messages.len(),
        1,
        "removing the capacitor brings one finding: {messages:?}"
    );
    assert!(messages[0].contains("R1 pin 1 (VDD)") && messages[0].contains("100 nF"));
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::open_page(&ctx, &mut app, "Checks")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    assert!(
        paints_text(&ctx, &mut app, &messages[0])?,
        "the Checks sheet shows the finding: {}",
        messages[0]
    );
    Ok(())
}

/// A newcomer writes a firmware design with two functions on the same pin and
/// reads the instance conflict on the Findings sheet.
#[test]
fn a_newcomer_sees_a_pin_conflict_in_the_findings_list() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared.clone(), Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    {
        let mut s = shared.lock().map_err(|e| e.to_string())?;
        let net_id = s
            .project
            .nets
            .first()
            .map(|n| n.id)
            .ok_or("the sample has a net")?;
        let u1 = s
            .project
            .components
            .iter_mut()
            .find(|c| c.kind == "resistor")
            .ok_or("the sample has a part to turn into the microcontroller")?;
        u1.reference = "U1".into();
        u1.value = "STM32F405".into();
        u1.kind = "ic_mcu".into();
        u1.pins = vec![pcbcraft_doc::Pin {
            number: "PA5".into(),
            name: "PA5".into(),
            offset: pcbcraft_geom::Point { x: 0.0, y: 0.0 },
            net: Some(net_id),
            electrical_type: "bidirectional".into(),
            direction: None,
            unit: 1,
            appearances: Default::default(),
        }];
        let n10 = s
            .project
            .nets
            .iter_mut()
            .find(|n| n.id == net_id)
            .ok_or("the sample has the net")?;
        n10.name = "SIG".into();
        let design_text =
            include_str!("../../../library/tests/fixtures/firmware-design.toml").to_string();
        let mcu_text =
            include_str!("../../../library/tests/fixtures/stm32f405-fixture.mcu.toml").to_string();
        let conflicting = design_text
            .replace("function = \"SPI1_SCK\"", "function = \"USART1_TX\"")
            .replace("pin = \"PA9\"", "pin = \"PA5\"");
        s.project.files.push(pcbcraft_doc::EmbeddedFile {
            name: "firmware-design.toml".into(),
            data: conflicting,
            encoding: String::new(),
        });
        s.project.files.push(pcbcraft_doc::EmbeddedFile {
            name: "stm32f405-fixture.mcu.toml".into(),
            data: mcu_text,
            encoding: String::new(),
        });
        // The app only recomputes its findings when the revision moves.
        s.revision += 1;
    }
    app.refresh();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::open_page(&ctx, &mut app, "Checks")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let conflict = app
        .checks
        .get("peripheral")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|f| f.get("code").and_then(Value::as_str) == Some("peripheral_instance_conflict"))
        .ok_or("the peripheral check found the conflict")?;
    let message = conflict
        .get("message")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or("the finding has a message")?;
    assert!(
        message.contains("PA5"),
        "the finding names the conflicted pin: {}",
        message
    );
    assert!(
        paints_text(&ctx, &mut app, &message)?,
        "the Findings sheet shows the conflict: {}",
        message
    );
    Ok(())
}

/// A newcomer asks for probe coverage on a design whose only pad is a small
/// surface mount pad and reads the uncovered net on the Findings sheet.
#[test]
fn a_newcomer_sees_an_uncovered_net_in_the_findings_list() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared.clone(), Preferences::default(), None, None);
    app.refresh();
    {
        let mut s = shared.lock().map_err(|e| e.to_string())?;
        let geometry = pcbcraft_library::FootprintPad {
            number: "1".into(),
            pad_type: "smd".into(),
            shape: "circle".into(),
            position: pcbcraft_geom::Point::default(),
            rotation: 0.0,
            size: pcbcraft_geom::Point::new(0.6, 0.6),
            layers: vec!["F.Cu".into()],
            drill: None,
            roundrect_ratio: None,
            chamfer: None,
            polygon: vec![],
            raw_source: String::new(),
        };
        s.project.nets.push(pcbcraft_doc::Net {
            id: 2,
            name: "I2C_SDA".into(),
            ..Default::default()
        });
        s.project.components.push(pcbcraft_doc::Component {
            id: 11,
            reference: "U1".into(),
            value: "U".into(),
            kind: "library".into(),
            position: pcbcraft_geom::Point::default(),
            rotation: 0.0,
            pins: vec![pcbcraft_doc::Pin {
                number: "1".into(),
                net: Some(2),
                ..Default::default()
            }],
            units: vec![],
            library_symbol: None,
            library_footprint: Some(pcbcraft_doc::LibraryFootprint {
                library: "test".into(),
                definition: pcbcraft_library::FootprintDefinition {
                    name: "TP".into(),
                    pads: vec![geometry.clone()],
                    ..Default::default()
                },
            }),
            fields: vec![],
            sheet: 0,
            compliance: Default::default(),
            part: None,
            sourcing: Default::default(),
            instance: Default::default(),
            prototype: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
        });
        s.project.board.footprints.push(pcbcraft_doc::Footprint {
            id: 21,
            component: 11,
            position: pcbcraft_geom::Point::new(5.0, 5.0),
            rotation: 0.0,
            locked: None,
            side: None,
            pads: vec![pcbcraft_doc::Pad {
                number: "1".into(),
                offset: pcbcraft_geom::Point::default(),
                diameter: 0.6,
                net: Some(2),
                castellated: None,
                geometry: Some(geometry),
            }],
            preserved: Default::default(),
        });
        s.project.parameters.insert(
            "probe_min_pad_mm".into(),
            pcbcraft_doc::Parameter {
                value: 0.8,
                note: String::new(),
            },
        );
        // The app only recomputes its findings when the revision moves.
        s.revision += 1;
    }
    app.refresh();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    authoring::tests::open_page(&ctx, &mut app, "Checks")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let message = app
        .checks
        .get("drc")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|f| f.get("code").and_then(Value::as_str) == Some("testpoint_coverage"))
        .and_then(|f| f.get("message").and_then(Value::as_str).map(str::to_owned))
        .ok_or("the board checks list the uncovered net")?;
    assert!(message.contains("I2C_SDA"), "{message}");
    assert!(
        paints_text(&ctx, &mut app, &message)?,
        "the Findings sheet shows the uncovered net: {message}"
    );
    Ok(())
}

#[test]
fn a_newcomer_opens_about_these_checks_and_reads_what_is_not_covered() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.open_sheet(SheetTab::Findings);
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    let scope_bit = "pins with no connection";
    scrolled_to_at(&ctx, &mut app, "About these checks", 720.0)?;
    assert!(
        paints_text(&ctx, &mut app, "About these checks")?,
        "the disclosure header is visible while collapsed"
    );
    assert!(
        !paints_text(&ctx, &mut app, scope_bit)?,
        "the scope paragraph stays hidden until the header opens"
    );
    authoring::tests::tap(&ctx, &mut app, "About these checks")?;
    scrolled_to_at(&ctx, &mut app, scope_bit, 720.0)?;
    assert!(
        paints_text(&ctx, &mut app, scope_bit)?,
        "opening the disclosure paints what the electrical checks cover"
    );
    assert!(
        paints_text(
            &ctx,
            &mut app,
            &t!("checks.checks_view.electrical_does_not_cover")
        )?,
        "the disclosure also says what the electrical checks skip"
    );
    scrolled_to_at(
        &ctx,
        &mut app,
        &t!("checks.checks_view.board_does_not_cover"),
        720.0,
    )?;
    assert!(
        paints_text(
            &ctx,
            &mut app,
            &t!("checks.checks_view.board_does_not_cover")
        )?,
        "the disclosure also says what the board checks skip"
    );
    Ok(())
}

#[test]
fn a_newcomer_narrows_the_findings_to_warnings_and_back() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.tool_call("sample_design", json!({}));
    let ctx = egui::Context::default();
    app.open_sheet(SheetTab::Findings);
    for (entry, want) in [
        (t!("sheet.filter_warnings"), SeverityFilter::Warnings),
        (t!("sheet.filter_all"), SeverityFilter::All),
    ] {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        tap_id(&ctx, &mut app, "combobox:Filter findings")?;
        for _ in 0..3 {
            frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        }
        let found = ["button", "radiobutton", "menuitem", "selectable"]
            .iter()
            .any(|role| tap_id(&ctx, &mut app, &format!("{role}:{entry}")).is_ok());
        if !found {
            authoring::tests::tap(&ctx, &mut app, &entry)?;
        }
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        assert!(
            app.sheet.filter == want,
            "picking {entry} sets the filter the list uses"
        );
    }
    Ok(())
}
