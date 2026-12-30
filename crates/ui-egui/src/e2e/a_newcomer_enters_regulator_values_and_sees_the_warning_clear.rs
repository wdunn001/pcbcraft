//! Regulator thermal fields in Properties and the checks sheet.

use super::super::bottom_sheet::SeverityFilter;
use super::super::*;
use super::support::*;
use pcbcraft_doc::{FIELD_ILOAD, FIELD_VIN};

#[test]
fn a_newcomer_enters_regulator_values_and_sees_the_warning_clear() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = App::create(shared, Preferences::default(), None, None);
    app.refresh();
    app.run(
        "component.add",
        json!({
            "kind": "ldo",
            "reference": "U1",
            "value": "3.3 V LDO",
            "position": {"x": 30.0, "y": 30.0}
        }),
    );
    app.refresh();
    let id = app
        .project
        .components
        .iter()
        .find(|c| c.reference == "U1")
        .map(|c| c.id)
        .ok_or("U1 exists")?;
    app.select(Some(id));
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    assert!(
        scrolled_to(&ctx, &mut app, "REGULATOR")?,
        "the Regulator section is visible in Properties"
    );

    for (field, value) in [
        ("Regulator input voltage", "12"),
        ("Regulator output voltage", "3.3"),
        ("Regulator load current", "1"),
        ("Regulator quiescent current", "0.005"),
        ("Regulator ambient temperature", "25"),
        ("Regulator thermal resistance", "65"),
        ("Regulator maximum junction temperature", "125"),
        ("Regulator rated output current", "1.5"),
    ] {
        type_into(&ctx, &mut app, &format!("textinput:{field}"), value)?;
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    }
    app.refresh();
    assert_eq!(
        app.project.component(id).and_then(|c| c.field(FIELD_VIN)),
        Some("12"),
        "the input voltage field saved from Properties"
    );
    let hot = if waits_until(&ctx, &mut app, |app| {
        app.refresh();
        app.findings()
            .visible(SeverityFilter::All)
            .any(|r| r.code == "regulator_overheat")
    }) {
        app.findings()
            .visible(SeverityFilter::All)
            .find(|r| r.code == "regulator_overheat")
            .map(|r| r.message.clone())
    } else {
        None
    }
    .ok_or("a heavy load shows junction temperature in findings")?;
    assert!(
        hot.contains("junction temperature"),
        "the finding names junction temperature: {}",
        hot
    );

    type_into(&ctx, &mut app, "textinput:Regulator load current", "0.01")?;
    frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
    app.refresh();
    assert!(
        !app.findings()
            .visible(SeverityFilter::All)
            .any(|r| r.code == "regulator_overheat"),
        "a light load clears the warning"
    );
    assert!(
        app.project
            .component(id)
            .is_some_and(|c| c.field(FIELD_ILOAD) == Some("0.01")),
        "the load field kept the lighter value"
    );
    Ok(())
}
