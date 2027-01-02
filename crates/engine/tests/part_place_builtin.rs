//! Embedded cited parts place through `library.builtin.place` and `part.place`.

use pcbcraft_engine::Error;
use pcbcraft_engine::Session;
use pcbcraft_engine::library::read_tool;
use pcbcraft_engine::user_config::UserConfig;
use pcbcraft_library::listing::{ListingSource, PartListing, package_key};
use pcbcraft_library::{
    builtin_ids, generate_builtin_part, load_builtin, pin_electrical_type_for_kind,
};
use serde_json::json;

fn placed_footprint_name(session: &Session, mpn: &str) -> Result<String, String> {
    let placed = session
        .project
        .components
        .iter()
        .find(|c| c.value == mpn)
        .ok_or_else(|| format!("{mpn} is not on the schematic"))?;
    placed
        .library_footprint
        .as_ref()
        .map(|f| f.definition.name.clone())
        .ok_or_else(|| format!("{mpn} has no library footprint"))
}

fn place_builtin_on_schematic(
    session: &mut Session,
    part_id: &str,
    package_id: Option<&str>,
) -> Result<(), String> {
    let mut args = json!({
        "part_id": part_id,
        "target": "schematic",
        "position": {"x": 25.0, "y": 25.0},
    });
    if let Some(id) = package_id {
        args["package_id"] = json!(id);
    }
    session
        .execute("library.builtin.place", args, None)
        .map_err(|e| format!("{part_id}: {e}"))?;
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
fn places_builtin_with_non_default_package_variant_id() -> Result<(), String> {
    let part_id = "lm358";
    let variant = "soic8";
    let file = load_builtin(part_id)?;
    let default_id = file
        .package
        .first()
        .map(|p| p.id.as_str())
        .ok_or("lm358 has no package")?;
    assert_ne!(
        variant, default_id,
        "the test needs a non-default package variant"
    );
    let want = generate_builtin_part(&file, variant)?;
    let mpn = file.part.mpn;
    let mut session = Session::default();
    place_builtin_on_schematic(&mut session, part_id, Some(variant))?;
    assert_eq!(
        placed_footprint_name(&session, &mpn)?,
        want.footprint.name,
        "the placed footprint must match package {variant}"
    );
    Ok(())
}

#[test]
fn places_builtin_with_canonical_package_key() -> Result<(), String> {
    let part_id = "lm358";
    let file = load_builtin(part_id)?;
    let pkg = file
        .package
        .iter()
        .find(|p| p.id == "soic8")
        .ok_or("lm358 has no soic8 package")?;
    let key = package_key(&pkg.label).key;
    assert_eq!(key, "soic-8", "SOIC-8 label should key as soic-8");
    let want = generate_builtin_part(&file, "soic8")?;
    let mpn = file.part.mpn;
    let mut session = Session::default();
    place_builtin_on_schematic(&mut session, part_id, Some(&key))?;
    assert_eq!(
        placed_footprint_name(&session, &mpn)?,
        want.footprint.name,
        "the placed footprint must match canonical key {key}"
    );
    Ok(())
}

#[test]
fn single_undo_after_builtin_place_removes_component_symbol_and_footprint() -> Result<(), Error> {
    let part_id = "lm7805";
    let file = load_builtin(part_id).map_err(|e| Error::Invalid(e))?;
    let want = generate_builtin_part(&file, &file.package[0].id).map_err(|e| Error::Invalid(e))?;
    let symbol_name = want.symbol.name.clone();
    let footprint_name = want.footprint.name.clone();
    let mpn = file.part.mpn;
    let mut session = Session::default();
    let components_before = session.project.components.len();
    let library_before = session.project.library.clone();
    session
        .execute(
            "library.builtin.place",
            json!({
                "part_id": part_id,
                "target": "schematic",
                "position": {"x": 25.0, "y": 25.0},
            }),
            None,
        )
        .map_err(|e| Error::Invalid(format!("{part_id}: {e}")))?;
    assert_eq!(
        session.project.components.len(),
        components_before + 1,
        "placement adds one component"
    );
    assert!(
        session.project.components.iter().any(|c| c.value == mpn),
        "the part is on the schematic before undo"
    );
    assert!(
        session
            .project
            .library
            .symbols
            .iter()
            .any(|s| s.name == symbol_name),
        "the symbol is in the library before undo"
    );
    assert!(
        session
            .project
            .library
            .footprints
            .iter()
            .any(|f| f.name == footprint_name),
        "the footprint is in the library before undo"
    );
    session.undo()?;
    assert_eq!(
        session.project.components.len(),
        components_before,
        "one undo removes the component"
    );
    assert!(
        !session.project.components.iter().any(|c| c.value == mpn),
        "the part is gone from the schematic after undo"
    );
    assert_eq!(
        session.project.library, library_before,
        "one undo removes the imported symbol and footprint"
    );
    assert!(
        !session
            .project
            .library
            .symbols
            .iter()
            .any(|s| s.name == symbol_name),
        "the imported symbol is gone after undo"
    );
    assert!(
        !session
            .project
            .library
            .footprints
            .iter()
            .any(|f| f.name == footprint_name),
        "the imported footprint is gone after undo"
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
