//! Assistant approval for design rules, net classes and check severity (issue #1339).

use pcbcraft_assistant::{Mode, RULES_EDIT_REASON, Verdict, request, tool_rules_edit_detail};
use pcbcraft_engine::{Command, Session};
use serde_json::{Value, json};

#[test]
fn assistant_rule_change_shows_old_and_new_values_before_apply() -> Result<(), String> {
    let session = Session::sample().map_err(|e| e.to_string())?;
    let args = json!({
        "command": "board.clearance.set",
        "params": {"clearance": session.project.board.clearance + 0.05},
    });
    assert_eq!(
        request("execute", &args, Mode::Edits, 0, &[]),
        Verdict::Ask(RULES_EDIT_REASON.into())
    );
    let detail =
        tool_rules_edit_detail("execute", &args, &session).ok_or("rules detail missing")?;
    assert!(detail.contains("clearance"));
    assert!(detail.contains("->"));
    Ok(())
}

#[test]
fn assistant_net_class_change_requires_approval_before_apply() -> Result<(), String> {
    let mut session = Session::sample().map_err(|e| e.to_string())?;
    let class = session
        .execute(
            "netclass.add",
            json!({"name": "APR1339", "clearance": 0.2, "width": 0.25}),
            None,
        )
        .map_err(|e| e.to_string())?["result"]["id"]
        .as_u64()
        .ok_or("class id")?;
    let args = json!({
        "command": "netclass.set",
        "params": {"class": class, "width": 0.5},
    });
    assert!(matches!(
        request("execute", &args, Mode::Edits, 0, &[]),
        Verdict::Ask(_)
    ));
    let before = session.project.clone();
    let detail = tool_rules_edit_detail("execute", &args, &session).unwrap_or_default();
    assert!(detail.contains("width"));
    assert_eq!(session.project, before, "reject leaves the board unchanged");
    session
        .execute("netclass.set", json!({"class": class, "width": 0.5}), None)
        .map_err(|e| e.to_string())?;
    let width = session
        .project
        .net_classes
        .iter()
        .find(|c| c.id == class)
        .ok_or("class")?
        .width;
    assert!((width - 0.5).abs() < 1e-9);
    Ok(())
}

#[test]
fn assistant_class_pair_clearance_requires_approval_before_apply() -> Result<(), String> {
    let mut session = Session::sample().map_err(|e| e.to_string())?;
    let class_a = session
        .execute(
            "netclass.add",
            json!({"name": "A", "clearance": 0.2, "width": 0.25}),
            None,
        )
        .map_err(|e| e.to_string())?["result"]["id"]
        .as_u64()
        .ok_or("class a")?;
    let class_b = session
        .execute(
            "netclass.add",
            json!({"name": "B", "clearance": 0.2, "width": 0.25}),
            None,
        )
        .map_err(|e| e.to_string())?["result"]["id"]
        .as_u64()
        .ok_or("class b")?;
    let args = json!({
        "command": "rules.class_pair_set",
        "params": {"class_a": class_a, "class_b": class_b, "clearance": 0.35},
    });
    assert_eq!(
        request("execute", &args, Mode::Edits, 0, &[]),
        Verdict::Ask(RULES_EDIT_REASON.into())
    );
    let detail = tool_rules_edit_detail("execute", &args, &session).ok_or("rules detail")?;
    assert!(detail.contains("class pair"));
    assert!(detail.contains("0.35"));
    Ok(())
}

#[test]
fn assistant_profile_apply_detail_lists_classes_pairs_and_numbers() -> Result<(), String> {
    let session = with_nets(&["USB_D+", "USB_D-"])?;
    let lines = profile_detail(&session, json!({"id": "usb2"}))?;
    for line in [
        "interface profile: none -> usb2",
        "class USB nets: none -> USB_D+, USB_D-",
        "class USB width: not set -> 0.2 mm",
        "pair USB net_p: not set -> USB_D+",
        "pair USB target_impedance: not set -> 90 ohm",
        "pair USB impedance_tolerance: not set -> 10%",
        "pair USB skew_limit_ps: not set -> 50 ps",
        "nets USB_D+ / USB_D- clearance: not set -> 0.15 mm",
    ] {
        has(&lines, line);
    }
    Ok(())
}

/// A design holding only the named nets.
fn with_nets(names: &[&str]) -> Result<Session, String> {
    let mut session = Session::default();
    for name in names {
        session
            .execute("net.create", json!({"name": name}), None)
            .map_err(|e| e.to_string())?;
    }
    Ok(session)
}

/// The approval lines of one `rules.profile_apply` call.
fn profile_detail(session: &Session, params: Value) -> Result<Vec<String>, String> {
    let args = json!({"command": "rules.profile_apply", "params": params});
    let detail = tool_rules_edit_detail("execute", &args, session).ok_or("rules detail")?;
    Ok(detail.lines().map(str::to_string).collect())
}

fn has(lines: &[String], line: &str) {
    assert!(
        lines.iter().any(|l| l == line),
        "the card must say {line:?}: {lines:#?}"
    );
}

#[test]
fn profile_apply_detail_shows_requested_limits_and_cleared_class_values() -> Result<(), String> {
    let mut session = with_nets(&["KEEP", "USB_D+", "USB_D-"])?;
    let keep = session.project.nets.first().ok_or("net")?.id;
    let class = session
        .execute(
            "netclass.add",
            json!({"name": "USB", "clearance": 0.3, "width": 0.2, "nets": [keep]}),
            None,
        )
        .map_err(|e| e.to_string())?["result"]["id"]
        .as_u64()
        .ok_or("class id")?;
    session
        .execute(
            "netclass.length_rules",
            json!({"class": class, "target_length": 20.0, "length_tolerance": 1.0}),
            None,
        )
        .map_err(|e| e.to_string())?;
    let before = session.project.clone();
    let lines = profile_detail(
        &session,
        json!({"id": "usb2", "limits": {
            "impedance_ohm": 88.0, "skew_budget_ps": 12.0, "max_stub_mm": 2.0,
            "max_vias": 4, "reference_plane": "recommended",
        }}),
    )?;
    for line in [
        "class USB nets: KEEP -> KEEP, USB_D+, USB_D-",
        "class USB clearance: 0.3 mm -> 0.15 mm",
        "class USB target_length: 20 mm -> not set",
        "class USB length_tolerance: 1 mm -> not set",
        "class USB max_stub: not set -> 2 mm",
        "class USB max_vias: not set -> 4",
        "pair USB target_impedance: not set -> 88 ohm",
        "pair USB skew_limit_ps: not set -> 12 ps",
        "profile usb2 bus reference_plane: required -> recommended",
    ] {
        has(&lines, line);
    }
    assert!(
        !lines.iter().any(|l| l.contains("90 ohm")),
        "the profile default is not what gets written: {lines:#?}"
    );
    assert!(
        !lines.iter().any(|l| l.starts_with("class USB width")),
        "an unchanged width is not a change: {lines:#?}"
    );
    assert_eq!(session.project, before, "a preview leaves the design alone");
    Ok(())
}

#[test]
fn profile_apply_detail_shows_bus_impedance_written_to_the_class() -> Result<(), String> {
    let session = with_nets(&["CAN_H", "CAN_L"])?;
    let lines = profile_detail(&session, json!({"id": "can"}))?;
    has(&lines, "class CAN target_impedance: not set -> 120 ohm");
    Ok(())
}

#[test]
fn profile_apply_detail_lists_no_change_when_aliased_nets_are_applied_again() -> Result<(), String>
{
    let mut session = with_nets(&["USB_DP", "USB_DM"])?;
    let lines = profile_detail(&session, json!({"id": "usb2"}))?;
    has(&lines, "pair USB net_p: not set -> USB_DP");
    session
        .execute("rules.profile_apply", json!({"id": "usb2"}), None)
        .map_err(|e| e.to_string())?;
    let again = profile_detail(&session, json!({"id": "usb2"}))?;
    assert_eq!(again, ["interface profile: usb2 -> usb2"]);
    Ok(())
}

#[test]
fn profile_apply_detail_shows_what_changes_in_an_existing_area_and_pair() -> Result<(), String> {
    let profile = |clearance: f64, width: f64, extra: &str, equal_vias: bool| {
        format!(
            r#"
schema = 1

[profile]
id = "area-test"
name = "Area test"
category = "test"
summary = "One rule area and one pair."

[[pair]]
name = "TX"
net_p = "TXP"
net_n = "TXN"
gap = 0.2
equal_vias = {equal_vias}

[[rule_area]]
name = "Quiet"
clearance = {clearance:?}
x = 1.0
y = 2.0
width = {width:?}
height = 4.0
{extra}
"#
        )
    };
    let mut session = with_nets(&["TXP", "TXN"])?;
    session
        .execute(
            "rules.profile_apply",
            json!({"text": profile(0.3, 5.0, "", false)}),
            None,
        )
        .map_err(|e| e.to_string())?;
    let lines = profile_detail(
        &session,
        json!({"text": profile(0.5, 6.0, "forbid = \"tracks\"", true)}),
    )?;
    assert_eq!(
        lines,
        [
            "interface profile: area-test -> area-test",
            "pair TX equal_vias: false -> true",
            "area Quiet clearance: 0.3 mm -> 0.5 mm",
            "area Quiet forbid: not set -> tracks",
            "area Quiet region: 5 x 4 mm at 1, 2 -> 6 x 4 mm at 1, 2",
        ]
    );
    Ok(())
}

#[test]
fn profile_apply_detail_in_a_batch_sees_the_nets_created_before_it() -> Result<(), String> {
    let session = Session::default();
    let args = json!({"commands": [
        {"command": "net.create", "params": {"name": "USB_D+"}},
        {"command": "net.create", "params": {"name": "USB_D-"}},
        {"command": "rules.profile_apply", "params": {"id": "usb2"}},
    ]});
    let detail = tool_rules_edit_detail("batch", &args, &session).ok_or("rules detail")?;
    let lines: Vec<String> = detail.lines().map(str::to_string).collect();
    has(&lines, "class USB nets: none -> USB_D+, USB_D-");
    has(&lines, "pair USB target_impedance: not set -> 90 ohm");
    Ok(())
}

/// Class id that `netclass.add` with `params` would allocate on `session`.
fn netclass_id_after_preview_add(session: &Session, params: Value) -> Result<u64, String> {
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .ok_or("class name")?
        .to_string();
    let project = session
        .preview(&[Command {
            command: "netclass.add".into(),
            params,
        }])
        .map_err(|e| e.to_string())?;
    project
        .net_classes
        .iter()
        .find(|c| c.name == name)
        .map(|c| c.id)
        .ok_or("class missing after preview add".to_string())
}

#[test]
fn each_command_is_previewed_after_prior_commands_in_batch() -> Result<(), String> {
    let session = Session::sample().map_err(|e| e.to_string())?;
    let add = json!({"name": "BATCH3770", "clearance": 0.2, "width": 0.25});
    let class = netclass_id_after_preview_add(&session, add.clone())?;
    let args = json!({"commands": [
        {"command": "netclass.add", "params": add},
        {"command": "netclass.set", "params": {"class": class, "width": 0.5}},
    ]});
    let detail = tool_rules_edit_detail("batch", &args, &session).ok_or("rules detail")?;
    assert!(
        !detail.contains("unknown"),
        "the second command must see the new class: {detail}"
    );
    Ok(())
}

#[test]
fn add_class_then_set_width_shows_class_name_and_old_and_new_width() -> Result<(), String> {
    let session = Session::sample().map_err(|e| e.to_string())?;
    let add = json!({"name": "BATCH3770", "clearance": 0.2, "width": 0.25});
    let class = netclass_id_after_preview_add(&session, add.clone())?;
    let args = json!({"commands": [
        {"command": "netclass.add", "params": add},
        {"command": "netclass.set", "params": {"class": class, "width": 0.5}},
    ]});
    let detail = tool_rules_edit_detail("batch", &args, &session).ok_or("rules detail")?;
    assert!(detail.contains("BATCH3770"), "class name: {detail}");
    assert!(
        detail.contains("width") && detail.contains("0.25") && detail.contains("0.5"),
        "old and new width: {detail}"
    );
    Ok(())
}

#[test]
fn two_edits_of_same_value_second_starts_from_first_new_value() -> Result<(), String> {
    let session = Session::sample().map_err(|e| e.to_string())?;
    let first = session.project.board.clearance + 0.05;
    let second = first + 0.05;
    let args = json!({"commands": [
        {"command": "board.clearance.set", "params": {"clearance": first}},
        {"command": "board.clearance.set", "params": {"clearance": second}},
    ]});
    let detail = tool_rules_edit_detail("batch", &args, &session).ok_or("rules detail")?;
    let lines: Vec<&str> = detail.lines().filter(|l| l.contains("clearance")).collect();
    assert_eq!(lines.len(), 2, "one line per edit: {detail}");
    assert!(
        lines[1].contains(&format!("{first}")),
        "second edit starts from the first new value: {}",
        lines[1]
    );
    Ok(())
}

#[test]
fn building_the_preview_does_not_change_the_design() -> Result<(), String> {
    let session = Session::sample().map_err(|e| e.to_string())?;
    let add = json!({"name": "BATCH3770", "clearance": 0.2, "width": 0.25});
    let class = netclass_id_after_preview_add(&session, add.clone())?;
    let args = json!({"commands": [
        {"command": "netclass.add", "params": add},
        {"command": "netclass.set", "params": {"class": class, "width": 0.5}},
    ]});
    let before = session.project.clone();
    let revision = session.revision;
    let _ = tool_rules_edit_detail("batch", &args, &session);
    assert_eq!(session.project, before, "preview must not edit the design");
    assert_eq!(session.revision, revision, "preview must not bump revision");
    Ok(())
}

#[test]
fn assistant_finding_severity_change_requires_approval_before_apply() -> Result<(), String> {
    let session = Session::sample().map_err(|e| e.to_string())?;
    let args = json!({
        "command": "rules.severity",
        "params": {"code": "track_width", "severity": "info"},
    });
    assert_eq!(
        request("execute", &args, Mode::Ask, 0, &[]),
        Verdict::Ask(RULES_EDIT_REASON.into())
    );
    let detail = tool_rules_edit_detail("execute", &args, &session).ok_or("rules detail")?;
    assert!(detail.contains("track_width severity"));
    Ok(())
}
