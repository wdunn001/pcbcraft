//! Assumption register commands (issue #1306).

use pcbcraft_doc::{AssumptionAuthor, Project};
use pcbcraft_engine::{Error, Session, SessionActor, commands};
use pcbcraft_publication::{PrivacyOptions, scan_assumption_sources, strip_assumption_sources};
use serde_json::json;

fn component_id(session: &Session, reference: &str) -> Result<u64, String> {
    session
        .project
        .components
        .iter()
        .find(|c| c.reference == reference)
        .map(|c| c.id)
        .ok_or_else(|| format!("missing component {reference}"))
}

fn add_value_assumption(
    session: &mut Session,
    reference: &str,
    value: &str,
    source: &str,
) -> Result<(), Error> {
    let id = component_id(session, reference).map_err(Error::Invalid)?;
    session.execute(
        "assumption.add",
        json!({
            "object": {"component": id},
            "field": {"kind": "value"},
            "value": value,
            "source": source,
        }),
        None,
    )?;
    Ok(())
}

fn object_field(id: u64) -> serde_json::Value {
    json!({"object": {"component": id}, "field": {"kind": "value"}})
}

#[test]
fn records_survive_save_open_undo_and_redo() -> Result<(), String> {
    let mut session = Session::sample().map_err(|e| e.to_string())?;
    add_value_assumption(&mut session, "R1", "330 Ω", "schematic review")
        .map_err(|e| e.to_string())?;
    let saved = serde_json::to_string(&session.project).map_err(|e| e.to_string())?;
    let loaded: Project = serde_json::from_str(&saved).map_err(|e| e.to_string())?;
    loaded.validate().map_err(|e| e.to_string())?;
    assert_eq!(loaded.assumptions.len(), 1);

    session
        .execute_as(
            SessionActor::AppPerson,
            "assumption.verify",
            object_field(component_id(&session, "R1").map_err(|e| e.to_string())?),
            None,
        )
        .map_err(|e| e.to_string())?;
    let revision = session.revision;
    session
        .execute("component.value", json!({"id": component_id(&session, "R1").map_err(|e| e.to_string())?, "value": "360 Ω"}), Some(revision))
        .map_err(|e| e.to_string())?;
    session.undo().map_err(|e| e.to_string())?;
    session
        .execute("assumption.list", json!({}), None)
        .map_err(|e| e.to_string())?;
    session.redo().map_err(|e| e.to_string())?;
    let list = session
        .execute("assumption.list", json!({}), None)
        .map_err(|e| e.to_string())?;
    assert_eq!(list["result"]["count"], 1);
    Ok(())
}

#[test]
fn changing_the_field_unverifies() -> Result<(), String> {
    let mut session = Session::sample().map_err(|e| e.to_string())?;
    add_value_assumption(&mut session, "D1", "Green LED", "pick list")
        .map_err(|e| e.to_string())?;
    let id = component_id(&session, "D1").map_err(|e| e.to_string())?;
    session
        .execute_as(
            SessionActor::AppPerson,
            "assumption.verify",
            object_field(id),
            None,
        )
        .map_err(|e| e.to_string())?;
    let verified = session
        .execute("assumption.list", json!({}), None)
        .map_err(|e| e.to_string())?;
    assert_eq!(verified["result"]["records"][0]["state"], "verified");

    let rev = session.revision;
    session
        .execute(
            "component.value",
            json!({"id": id, "value": "Red LED"}),
            Some(rev),
        )
        .map_err(|e| e.to_string())?;
    let after = session
        .execute("assumption.list", json!({}), None)
        .map_err(|e| e.to_string())?;
    assert_eq!(after["result"]["records"][0]["state"], "unverified");
    Ok(())
}

#[test]
fn removing_the_object_removes_its_records() -> Result<(), String> {
    let mut session = Session::sample().map_err(|e| e.to_string())?;
    add_value_assumption(&mut session, "J1", "5V input", "harness doc")
        .map_err(|e| e.to_string())?;
    let id = component_id(&session, "J1").map_err(|e| e.to_string())?;
    session
        .execute("object.delete", json!({"id": id}), None)
        .map_err(|e| e.to_string())?;
    assert!(session.project.assumptions.is_empty());
    Ok(())
}

#[test]
fn oversized_and_unknown_input_is_rejected() -> Result<(), String> {
    let mut session = Session::sample().map_err(|e| e.to_string())?;
    let id = component_id(&session, "R1").map_err(|e| e.to_string())?;
    let huge = "x".repeat(600);
    assert!(
        session
            .execute(
                "assumption.add",
                json!({
                    "object": {"component": id},
                    "field": {"kind": "value"},
                    "value": "ok",
                    "source": huge,
                }),
                None,
            )
            .is_err()
    );
    assert!(
        session
            .execute(
                "assumption.add",
                json!({
                    "object": {"component": 999_999},
                    "field": {"kind": "value"},
                    "value": "ok",
                    "source": "s",
                }),
                None,
            )
            .is_err()
    );
    assert!(
        session
            .execute(
                "assumption.add",
                json!({
                    "object": {"component": id},
                    "field": {"kind": "pin_map"},
                    "value": "ok",
                    "source": "s",
                }),
                None,
            )
            .is_err()
    );
    Ok(())
}

#[test]
fn the_assistant_cannot_verify_or_remove() -> Result<(), String> {
    let mut session = Session::sample().map_err(|e| e.to_string())?;
    add_value_assumption(&mut session, "R1", "330 Ω", "note").map_err(|e| e.to_string())?;
    let id = component_id(&session, "R1").map_err(|e| e.to_string())?;
    let params = object_field(id);
    assert!(
        session
            .execute_as(
                SessionActor::Agent,
                "assumption.verify",
                params.clone(),
                None
            )
            .is_err()
    );
    session
        .execute("assumption.verify", params.clone(), None)
        .map_err(|e| e.to_string())?;
    assert!(
        session
            .execute_as(
                SessionActor::Agent,
                "assumption.remove",
                object_field(id),
                None
            )
            .is_err()
    );
    session
        .execute("assumption.remove", object_field(id), None)
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[test]
fn agent_authorship_and_publication_strip() -> Result<(), String> {
    let mut session = Session::sample().map_err(|e| e.to_string())?;
    let id = component_id(&session, "R1").map_err(|e| e.to_string())?;
    session
        .execute_as(
            SessionActor::Agent,
            "assumption.add",
            json!({
                "object": {"component": id},
                "field": {"kind": "value"},
                "value": "330 Ω",
                "source": "agent read table 2",
            }),
            None,
        )
        .map_err(|e| e.to_string())?;
    assert_eq!(
        session.project.assumptions[0].author,
        AssumptionAuthor::Assistant
    );
    assert!(scan_assumption_sources(&session.project, &PrivacyOptions::default()).is_empty());
    let stripped = strip_assumption_sources(&mut session.project);
    assert_eq!(stripped, 1);
    assert!(session.project.assumptions[0].source.is_empty());
    session.project.validate().map_err(|e| e.to_string())?;
    Ok(())
}

#[test]
fn clearing_a_field_does_not_block_the_edit() -> Result<(), String> {
    let mut session = Session::sample().map_err(|e| e.to_string())?;
    let id = component_id(&session, "R1").map_err(|e| e.to_string())?;
    session
        .execute(
            "component.field",
            json!({"id": id, "key": "Mfr", "value": "Yageo"}),
            None,
        )
        .map_err(|e| e.to_string())?;
    session
        .execute(
            "assumption.add",
            json!({
                "object": {"component": id},
                "field": {"kind": "named", "key": "Mfr"},
                "value": "Yageo",
                "source": "BOM",
            }),
            None,
        )
        .map_err(|e| e.to_string())?;
    let rev = session.revision;
    session
        .execute(
            "component.field",
            json!({"id": id, "key": "Mfr", "value": null}),
            None,
        )
        .map_err(|e| e.to_string())?;
    assert!(session.revision > rev);
    assert_eq!(
        session
            .execute("assumption.list", json!({}), None)
            .map_err(|e| e.to_string())?["result"]["records"][0]["state"],
        "unverified"
    );
    Ok(())
}

#[test]
fn listing_assumptions_does_not_change_revision_or_redo() -> Result<(), String> {
    let mut session = Session::sample().map_err(|e| e.to_string())?;
    add_value_assumption(&mut session, "R1", "330 Ω", "note").map_err(|e| e.to_string())?;
    let id = component_id(&session, "R1").map_err(|e| e.to_string())?;
    let rev = session.revision;
    session
        .execute(
            "component.value",
            json!({"id": id, "value": "360 Ω"}),
            Some(rev),
        )
        .map_err(|e| e.to_string())?;
    session.undo().map_err(|e| e.to_string())?;
    assert!(session.can_redo());
    let revision_before_list = session.revision;
    session
        .execute("assumption.list", json!({}), None)
        .map_err(|e| e.to_string())?;
    assert_eq!(session.revision, revision_before_list);
    session.redo().map_err(|e| e.to_string())?;
    Ok(())
}

fn pad(number: &str, x: f64) -> serde_json::Value {
    json!({
        "number": number,
        "pad_type": "smd",
        "shape": "rect",
        "position": {"x": x, "y": 0.0},
        "rotation": 0.0,
        "size": {"x": 1.0, "y": 0.6},
        "layers": ["F.Cu", "F.Paste", "F.Mask"],
        "drill": null,
        "roundrect_ratio": null,
        "raw_source": ""
    })
}

fn schematic_pin(number: &str) -> serde_json::Value {
    json!({
        "number": number,
        "name": "~",
        "position": {"x": 0.0, "y": 0.0},
        "angle": 0.0,
        "length": 2.54,
        "electrical_type": "passive",
        "unit": 1,
        "body_style": 1,
        "graphical_style": "line",
        "visible": true
    })
}

#[test]
fn pin_map_verify_accepts_a_typical_map() -> Result<(), String> {
    let mut session = Session::default();
    let pins: Vec<serde_json::Value> = (1..=10).map(|n| schematic_pin(&n.to_string())).collect();
    let pads: Vec<serde_json::Value> = (1..=10).map(|n| pad(&n.to_string(), n as f64)).collect();
    session
        .execute(
            "library.footprint.upsert",
            json!({"definition": {
                "name": "Deca_FP",
                "description": "",
                "keywords": "",
                "pads": pads,
                "graphics": [],
                "raw_source": "",
                "unsupported": [],
                "retained": []
            }}),
            None,
        )
        .map_err(|e| e.to_string())?;
    session
        .execute(
            "library.symbol.upsert",
            json!({"definition": {
                "name": "Deca",
                "reference": "U",
                "value": "Deca",
                "description": "",
                "keywords": "",
                "footprint": "Deca_FP",
                "pins": pins,
                "graphics": [],
                "raw_source": "",
                "unsupported": []
            }}),
            None,
        )
        .map_err(|e| e.to_string())?;
    session
        .execute(
            "library.pin_pad_assign",
            json!({"name": "Deca", "pin": "1", "pad": "1"}),
            None,
        )
        .map_err(|e| e.to_string())?;
    session
        .execute(
            "assumption.add",
            json!({
                "object": {"symbol": "Deca"},
                "field": {"kind": "pin_map"},
                "value": "as in datasheet table 4",
                "source": "datasheet table 4",
            }),
            None,
        )
        .map_err(|e| e.to_string())?;
    session
        .execute_as(
            SessionActor::AppPerson,
            "assumption.verify",
            json!({
                "object": {"symbol": "Deca"},
                "field": {"kind": "pin_map"},
            }),
            None,
        )
        .map_err(|e| e.to_string())?;
    let list = session
        .execute("assumption.list", json!({}), None)
        .map_err(|e| e.to_string())?;
    assert_eq!(list["result"]["records"][0]["state"], "verified");
    Ok(())
}

#[test]
fn verify_command_description_refuses_agent_and_accepts_other_callers() -> Result<(), String> {
    let description = commands()
        .into_iter()
        .find(|spec| spec.id == "assumption.verify")
        .ok_or("assumption.verify is not registered")?
        .description;
    if description.contains("verified by the app person") {
        return Err(format!(
            "description must not say only the app person can verify: {description}"
        ));
    }
    if !description.contains("refused for the agent actor") {
        return Err(format!(
            "description must refuse the agent actor: {description}"
        ));
    }
    if !description.contains("other callers accepted") {
        return Err(format!(
            "description must say other callers are accepted: {description}"
        ));
    }
    Ok(())
}
