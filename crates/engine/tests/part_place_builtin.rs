//! Embedded cited parts place through `library.builtin.place` and `part.place`.

use pcbcraft_engine::Session;
use pcbcraft_engine::library::read_tool;
use pcbcraft_engine::user_config::UserConfig;
use pcbcraft_library::listing::{ListingSource, PartListing};
use pcbcraft_library::{
    builtin_ids, generate_builtin_part, load_builtin, pin_electrical_type_for_kind,
};
use serde_json::json;

fn builtin_datasheet_url(part_id: &str) -> Result<String, String> {
    let file = load_builtin(part_id)?;
    Ok(file.datasheet.url)
}

#[test]
fn default_notice_includes_part_id_and_datasheet_link() -> Result<(), String> {
    let id = "lm7805";
    let datasheet = builtin_datasheet_url(id)?;
    let mut session = Session::default();
    session
        .execute(
            "library.builtin.place",
            json!({
                "part_id": id,
                "target": "schematic",
                "position": {"x": 10.0, "y": 10.0},
            }),
            None,
        )
        .map_err(|e| format!("{id}: {e}"))?;
    assert_eq!(session.project.library.notices.len(), 1, "{id}: one notice");
    let notice = &session.project.library.notices[0];
    assert!(
        notice.contains(id),
        "{id}: notice names the catalog id: {notice}"
    );
    assert!(
        notice.contains(datasheet.trim()),
        "{id}: notice includes the datasheet link: {notice}"
    );
    Ok(())
}

#[test]
fn caller_supplied_notice_is_unchanged() -> Result<(), String> {
    let id = "lm7805";
    let custom = "From the lab stock bin.";
    let mut session = Session::default();
    session
        .execute(
            "library.builtin.place",
            json!({
                "part_id": id,
                "target": "schematic",
                "position": {"x": 15.0, "y": 15.0},
                "notice": custom,
            }),
            None,
        )
        .map_err(|e| format!("{id}: {e}"))?;
    assert_eq!(
        session.project.library.notices,
        [custom.to_owned()],
        "{id}: caller notice must not be modified"
    );
    Ok(())
}

#[test]
fn default_notice_is_recorded_when_notice_omitted() -> Result<(), String> {
    let id = "lm317";
    let mut session = Session::default();
    session
        .execute(
            "library.builtin.place",
            json!({
                "part_id": id,
                "target": "schematic",
                "position": {"x": 12.0, "y": 12.0},
            }),
            None,
        )
        .map_err(|e| format!("{id}: {e}"))?;
    assert_eq!(
        session.project.library.notices.len(),
        1,
        "{id}: default notice must be recorded"
    );
    assert!(
        session.project.library.notices[0].starts_with("embedded part "),
        "{id}: default notice wording: {}",
        session.project.library.notices[0]
    );
    Ok(())
}

#[test]
fn library_builtin_place_puts_a_regulator_on_the_schematic() -> Result<(), String> {
    let id = "lm7805";
    let mpn = load_builtin(id)?.part.mpn;
    let mut session = Session::default();
    session
        .execute(
            "library.builtin.place",
            json!({
                "part_id": id,
                "target": "schematic",
                "position": {"x": 25.0, "y": 25.0},
            }),
            None,
        )
        .map_err(|e| format!("{id}: {e}"))?;
    let placed = session
        .project
        .components
        .iter()
        .find(|c| c.value == mpn)
        .ok_or_else(|| format!("{id}: the part is not on the schematic"))?;
    assert!(
        placed.library_footprint.is_some(),
        "{id}: the placed part has no footprint"
    );
    Ok(())
}

#[test]
fn every_built_in_part_places_in_every_package_with_its_pin_types() -> Result<(), String> {
    for id in builtin_ids() {
        let file = load_builtin(id)?;
        for package in &file.package {
            let at = format!("{id} {}", package.id);
            let part = generate_builtin_part(&file, &package.id)?;
            let mut session = Session::default();
            let out = session
                .execute(
                    "part.place",
                    json!({
                        "target": "schematic",
                        "position": {"x": 20.0, "y": 20.0},
                        "symbol": part.symbol,
                        "footprint": part.footprint,
                    }),
                    None,
                )
                .map_err(|e| format!("{at}: {e}"))?;
            let placed = out["result"]["id"]
                .as_u64()
                .and_then(|n| session.project.component(n))
                .ok_or_else(|| format!("{at}: the part is not on the schematic"))?;
            let got: Vec<(&str, &str)> = placed
                .pins
                .iter()
                .map(|p| (p.number.as_str(), p.electrical_type.as_str()))
                .collect();
            let want: Vec<(&str, &str)> = package
                .pin
                .iter()
                .map(|p| (p.number.as_str(), pin_electrical_type_for_kind(p.kind)))
                .collect();
            assert_eq!(got, want, "{at}: the placed pins carry the wrong types");
            assert!(
                placed.library_footprint.is_some(),
                "{at}: the placed part has no footprint"
            );
        }
    }
    Ok(())
}

#[test]
fn library_list_names_every_built_in_part() -> Result<(), String> {
    let config = UserConfig::detached();
    for id in builtin_ids() {
        let mpn = load_builtin(id)?.part.mpn;
        let out = read_tool(&config, "library.list", &json!({"filter": {"text": mpn}}))
            .map_err(|e| format!("{id}: {e}"))?;
        assert!(
            out.to_string().contains(&format!("\"{mpn}\"")),
            "{id} is not listed: {out}"
        );
    }
    Ok(())
}

#[test]
fn a_built_in_part_from_library_list_places_on_the_schematic() -> Result<(), String> {
    let id = "lm7805";
    let config = UserConfig::detached();
    let mpn = load_builtin(id)?.part.mpn;
    let listed = read_tool(&config, "library.list", &json!({"filter": {"text": mpn}}))
        .map_err(|e| format!("{id}: {e}"))?;
    let row = listed["items"]
        .as_array()
        .and_then(|items| {
            items.iter().find(|item| {
                item.get("source_ref").and_then(|v| v.as_str()) == Some(id)
                    && item.get("source_id").and_then(|v| v.as_str()) == Some("builtin-part")
            })
        })
        .ok_or_else(|| format!("{id} not in library.list: {listed}"))?;
    assert!(
        row.get("symbol").and_then(|v| v.as_str()).is_some(),
        "{id} listing has no symbol"
    );
    assert!(
        row.get("footprint").and_then(|v| v.as_str()).is_some(),
        "{id} listing has no footprint"
    );
    let listing: PartListing =
        serde_json::from_value(row.clone()).map_err(|e| format!("{id}: {e}"))?;
    assert_eq!(listing.source, ListingSource::Generated);
    let generated = read_tool(
        &config,
        "library.builtin.generate",
        &json!({"listing": listing}),
    )
    .map_err(|e| format!("{id}: {e}"))?;
    let mut session = Session::default();
    session
        .execute(
            "part.place",
            json!({
                "target": "schematic",
                "position": {"x": 30.0, "y": 30.0},
                "symbol": generated["symbol"],
                "footprint": generated["footprint"],
                "value": mpn,
            }),
            None,
        )
        .map_err(|e| format!("{id}: {e}"))?;
    assert!(
        session.project.components.iter().any(|c| c.value == mpn),
        "{id} did not land on the schematic"
    );
    Ok(())
}

#[test]
fn library_list_finds_a_regulator_by_its_category() -> Result<(), String> {
    let config = UserConfig::detached();
    for id in ["lm7805", "lm1117-33", "lm317", "ap2112k-33"] {
        let mpn = load_builtin(id)?.part.mpn;
        let listed = |category: &str| {
            read_tool(
                &config,
                "library.list",
                &json!({"filter": {"text": mpn, "categories": [category]}}),
            )
            .map(|out| out.to_string().contains(&format!("\"{mpn}\"")))
            .map_err(|e| format!("{id}: {e}"))
        };
        assert!(listed("ic_regulator")?, "{id} is not under regulators");
        assert!(!listed("ic_mcu")?, "{id} is listed as a microcontroller");
    }
    Ok(())
}

#[test]
fn library_list_finds_lm358_and_lm393_from_the_builtin_parts() -> Result<(), String> {
    let config = UserConfig::detached();
    for (id, mpn) in [("lm358", "LM358"), ("lm393", "LM393")] {
        let out = read_tool(&config, "library.list", &json!({"filter": {"text": mpn}}))
            .map_err(|e| format!("{id}: {e}"))?;
        assert!(
            out.to_string().contains(&format!("\"{mpn}\"")),
            "{mpn} is not listed: {out}"
        );
    }
    Ok(())
}
