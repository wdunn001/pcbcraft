//! Typed sourcing commands: undo, bounds, a property test on supplier edits, loading
//! old files, and the bill of materials columns (#227, #804).
use pcbcraft_engine::{Error, Session};
use serde_json::{Value, json};

fn missing() -> Error {
    Error::Invalid("missing field".into())
}

fn session_with_part() -> Result<(Session, u64), Error> {
    let mut s = Session::default();
    let id = s.execute(
        "component.add",
        json!({"kind":"resistor","reference":"R1","value":"10k","position":{"x":10.0,"y":10.0}}),
        None,
    )?["result"]["id"]
        .as_u64()
        .ok_or_else(missing)?;
    Ok((s, id))
}

fn sourcing_of(s: &Session, id: u64) -> Result<pcbcraft_doc::Sourcing, Error> {
    s.project
        .component(id)
        .map(|c| c.sourcing.clone())
        .ok_or_else(missing)
}

#[test]
fn set_sourcing_sets_clears_and_undoes_in_one_step() -> Result<(), Error> {
    let (mut s, id) = session_with_part()?;
    s.execute(
        "component.set_sourcing",
        json!({"id":id,"manufacturer":"Yageo","mpn":"RC0603","description":"10 k",
               "lifecycle":"last_time_buy","moisture_level":3,"rohs":true,"reach":false}),
        None,
    )?;
    let set = sourcing_of(&s, id)?;
    assert_eq!(set.manufacturer, "Yageo");
    assert_eq!(set.moisture_level, Some(3));
    assert_eq!(set.rohs, Some(true));
    assert_eq!(set.reach, Some(false));
    assert_eq!(set.halogen_free, None);
    s.execute(
        "component.set_sourcing",
        json!({"id":id,"mpn":null,"rohs":null}),
        None,
    )?;
    let cleared = sourcing_of(&s, id)?;
    assert_eq!(cleared.mpn, "");
    assert_eq!(cleared.rohs, None);
    assert_eq!(cleared.manufacturer, "Yageo", "a key left out stays");
    s.undo()?;
    assert_eq!(sourcing_of(&s, id)?, set);
    s.undo()?;
    assert!(sourcing_of(&s, id)?.is_empty());
    Ok(())
}

#[test]
fn bad_sourcing_is_refused_and_changes_nothing() -> Result<(), Error> {
    let (mut s, id) = session_with_part()?;
    s.execute("component.set_sourcing", json!({"id":id,"mpn":"A"}), None)?;
    let before = sourcing_of(&s, id)?;
    for bad in [
        json!({"id":id,"moisture_level":7}),
        json!({"id":id,"moisture_level":0}),
        json!({"id":id,"manufacturer":"x".repeat(257)}),
        json!({"id":id,"description":"line\nbreak"}),
        json!({"id":id,"lifecycle":"mostly alive"}),
        json!({"id":id,"colour":"red"}),
    ] {
        assert!(
            s.execute("component.set_sourcing", bad.clone(), None)
                .is_err(),
            "{bad}"
        );
    }
    assert_eq!(sourcing_of(&s, id)?, before);
    Ok(())
}

#[test]
fn suppliers_replace_by_name_ignoring_case_and_remove() -> Result<(), Error> {
    let (mut s, id) = session_with_part()?;
    let set = |s: &mut Session, name: &str, pn: Value| {
        s.execute(
            "component.set_supplier",
            json!({"id":id,"supplier":name,"part_number":pn,"url":"https://example.test/a"}),
            None,
        )
    };
    set(&mut s, "Digi-Key", json!("A1"))?;
    set(&mut s, "Mouser", json!("B2"))?;
    set(&mut s, "DIGI-KEY", json!("A9"))?;
    let list = sourcing_of(&s, id)?.suppliers;
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].supplier, "Digi-Key", "the first spelling stays");
    assert_eq!(list[0].part_number, "A9");
    set(&mut s, "mouser", Value::Null)?;
    assert_eq!(sourcing_of(&s, id)?.suppliers.len(), 1);
    assert!(set(&mut s, "Nobody", Value::Null).is_err());
    assert!(set(&mut s, "", json!("1")).is_err());
    assert!(set(&mut s, "X", json!("")).is_err());
    Ok(())
}

/// Small seeded generator so the property run is reproducible.
struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }
}

#[test]
fn property_random_supplier_edits_match_a_plain_model_and_undo_one_by_one() -> Result<(), Error> {
    let names = [
        "Digi-Key", "digi-key", "Mouser", "LCSC", "House", "Farnell", "RS", "TME",
    ];
    let (mut s, id) = session_with_part()?;
    let mut g = Lcg(227);
    // Model: (lowercase name, number) in insertion order, replaced in place, at most 16.
    let mut model: Vec<(String, String)> = vec![];
    let mut history: Vec<Vec<(String, String)>> = vec![model.clone()];
    for step in 0..400u64 {
        let name = names[(g.next() % names.len() as u64) as usize];
        let remove = g.next().is_multiple_of(3);
        let number = format!("PN{step}");
        let params = if remove {
            json!({"id":id,"supplier":name,"part_number":null})
        } else {
            json!({"id":id,"supplier":name,"part_number":number})
        };
        let key = name.to_ascii_lowercase();
        let at = model.iter().position(|(n, _)| *n == key);
        let expect_ok = match (remove, at) {
            (true, None) => false,
            (true, Some(_)) | (false, Some(_)) => true,
            (false, None) => model.len() < 16,
        };
        let outcome = s.execute("component.set_supplier", params, None);
        assert_eq!(
            outcome.is_ok(),
            expect_ok,
            "step {step} {name} remove={remove}"
        );
        if expect_ok {
            match (remove, at) {
                (true, Some(i)) => {
                    model.remove(i);
                }
                (false, Some(i)) => model[i].1 = number,
                (false, None) => model.push((key, number)),
                (true, None) => {}
            }
            history.push(model.clone());
        }
        let now: Vec<(String, String)> = sourcing_of(&s, id)?
            .suppliers
            .iter()
            .map(|p| (p.supplier.to_ascii_lowercase(), p.part_number.clone()))
            .collect();
        assert_eq!(now, model, "step {step}");
        let sourcing = sourcing_of(&s, id)?;
        assert!(sourcing.validate().is_ok());
    }
    // Undo walks the history back one accepted edit at a time, as far as the session
    // keeps steps (32).
    for _ in 0..32 {
        history.pop();
        s.undo()?;
        let now: Vec<(String, String)> = sourcing_of(&s, id)?
            .suppliers
            .iter()
            .map(|p| (p.supplier.to_ascii_lowercase(), p.part_number.clone()))
            .collect();
        assert_eq!(Some(&now), history.last());
    }
    Ok(())
}

#[test]
fn the_seventeenth_supplier_is_refused() -> Result<(), Error> {
    let (mut s, id) = session_with_part()?;
    for i in 0..16 {
        s.execute(
            "component.set_supplier",
            json!({"id":id,"supplier":format!("S{i}"),"part_number":"1"}),
            None,
        )?;
    }
    assert!(
        s.execute(
            "component.set_supplier",
            json!({"id":id,"supplier":"S16","part_number":"1"}),
            None
        )
        .is_err()
    );
    Ok(())
}

#[test]
fn an_old_file_loads_with_typed_fields_adopted_and_free_form_kept() -> Result<(), String> {
    let (mut s, id) = session_with_part().map_err(|e| e.to_string())?;
    for (k, v) in [
        ("MPN", "RC0603"),
        ("Manufacturer", "Yageo"),
        ("Digi-Key PN", "311-ND"),
    ] {
        s.execute("component.field", json!({"id":id,"key":k,"value":v}), None)
            .map_err(|e| e.to_string())?;
    }
    assert!(
        s.project
            .component(id)
            .is_some_and(|c| c.sourcing.is_empty())
    );
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let path = dir.path().join("old.pcbcraft");
    // A file saved before typed fields has no sourcing key anywhere.
    let mut text: Value = serde_json::to_value(&s.project).map_err(|e| e.to_string())?;
    if let Some(list) = text["components"].as_array_mut() {
        for c in list {
            if let Some(o) = c.as_object_mut() {
                o.remove("sourcing");
            }
        }
    }
    std::fs::write(&path, text.to_string()).map_err(|e| e.to_string())?;
    let loaded = pcbcraft_io::load(&path)?;
    let c = loaded.component(id).ok_or("part missing")?;
    assert_eq!(c.sourcing.mpn, "RC0603");
    assert_eq!(c.sourcing.manufacturer, "Yageo");
    assert_eq!(c.sourcing.supplier_number("Digi-Key"), Some("311-ND"));
    assert_eq!(
        c.field("MPN"),
        Some("RC0603"),
        "the original stays readable"
    );
    assert_eq!(c.fields.len(), 3);
    Ok(())
}

#[test]
fn bom_export_reads_typed_fields_and_supplier_columns() -> Result<(), Error> {
    let (mut s, id) = session_with_part()?;
    s.execute(
        "component.set_sourcing",
        json!({"id":id,"manufacturer":"Yageo","mpn":"RC0603","description":"10 k 1%"}),
        None,
    )?;
    s.execute(
        "component.set_supplier",
        json!({"id":id,"supplier":"Digi-Key","part_number":"311-ND"}),
        None,
    )?;
    let out = s.execute(
        "bom.export",
        json!({"fields":["MPN","Manufacturer","Description","Suppliers","Supplier:digi-key"]}),
        None,
    )?;
    let row = &out["result"]["items"][0]["fields"];
    assert_eq!(row["MPN"], "RC0603");
    assert_eq!(row["Description"], "10 k 1%");
    assert_eq!(row["Suppliers"], "Digi-Key: 311-ND");
    assert_eq!(row["Supplier:digi-key"], "311-ND");
    Ok(())
}

#[test]
fn attaching_a_source_part_fills_the_typed_record() -> Result<(), Error> {
    let (mut s, id) = session_with_part()?;
    s.execute(
        "part.attach_source",
        json!({"id":id,"manufacturer":"Yageo","mpn":"RC0603","datasheet":"","distributor":"Mouser",
               "sku":"603-RC0603","description":"10 k 1% 0603","lifecycle":"Active",
               "product_url":"https://example.test/m"}),
        None,
    )?;
    let sourcing = sourcing_of(&s, id)?;
    assert_eq!(sourcing.mpn, "RC0603");
    assert_eq!(sourcing.description, "10 k 1% 0603");
    assert_eq!(sourcing.supplier_number("Mouser"), Some("603-RC0603"));
    assert_eq!(
        sourcing.suppliers[0].url.as_deref(),
        Some("https://example.test/m")
    );
    assert_eq!(
        sourcing.lifecycle,
        Some(pcbcraft_library::listing::Lifecycle::Active)
    );
    Ok(())
}

#[test]
fn attach_source_appears_in_ungrouped_parts_table_csv() -> Result<(), Error> {
    let (mut s, id) = session_with_part()?;
    s.execute(
        "part.attach_source",
        json!({"id":id,"manufacturer":"Yageo","mpn":"RC0603","datasheet":"https://example.test/d.pdf",
               "distributor":"Mouser","sku":"603-RC0603"}),
        None,
    )?;
    let csv = pcbcraft_io::parts_table_csv(
        &s.project,
        &[
            "Manufacturer".into(),
            "MPN".into(),
            "Datasheet".into(),
            "Supplier:Mouser".into(),
        ],
        None,
        false,
    )
    .map_err(Error::Invalid)?;
    assert!(csv.contains("Yageo"), "manufacturer column: {csv}");
    assert!(csv.contains("RC0603"), "mpn column: {csv}");
    assert!(
        csv.contains("https://example.test/d.pdf"),
        "datasheet column: {csv}"
    );
    assert!(csv.contains("603-RC0603"), "supplier column: {csv}");
    Ok(())
}

#[test]
fn exports_follow_make_orderable_and_make_generic_after_an_attach() -> Result<(), Error> {
    let (mut s, id) = session_with_part()?;
    // Attaching part B first leaves its orderable record in the project library.
    s.execute(
        "part.attach_source",
        json!({"id":id,"manufacturer":"Beta Parts","mpn":"B-200","datasheet":"https://example.test/b.pdf",
               "distributor":"Depot","sku":"DEP-B","lifecycle":"Obsolete"}),
        None,
    )?;
    let orderable_id = s
        .project
        .library
        .orderable_parts
        .iter()
        .find(|o| o.mpn == "B-200")
        .map(|o| o.id.clone())
        .ok_or_else(missing)?;
    s.execute(
        "part.attach_source",
        json!({"id":id,"manufacturer":"Alpha Parts","mpn":"A-100","datasheet":"https://example.test/a.pdf",
               "distributor":"Mouser","sku":"MOU-A","lifecycle":"Active","stock":4200,
               "retrieved_at":1_790_000_000u64,"checked_at":1_790_000_600u64}),
        None,
    )?;
    let attached = sourcing_of(&s, id)?;
    let export = |s: &Session| {
        let columns = [
            "Manufacturer",
            "MPN",
            "Datasheet",
            "Suppliers",
            "Lifecycle",
            "Stock",
        ]
        .map(String::from);
        pcbcraft_io::parts_table_csv(&s.project, &columns, None, false).map_err(Error::Invalid)
    };
    let of_a = ["Alpha Parts", "A-100", "a.pdf", "MOU-A", "active", "4200"];
    let of_b = ["Beta Parts", "B-200", "b.pdf", "Depot: DEP-B", "obsolete"];
    let csv = export(&s)?;
    for text in of_a {
        assert!(csv.contains(text), "{text} is exported after attach: {csv}");
    }

    s.execute(
        "part.make_orderable",
        json!({"id":id,"orderable_id":orderable_id}),
        None,
    )?;
    let csv = export(&s)?;
    for text in of_b {
        assert!(csv.contains(text), "{text} is exported for part B: {csv}");
    }
    for text in of_a {
        assert!(!csv.contains(text), "{text} of part A is gone: {csv}");
    }
    s.undo()?;
    assert_eq!(
        sourcing_of(&s, id)?,
        attached,
        "one undo brings part A back"
    );
    s.redo()?;

    s.execute("part.make_generic", json!({"id":id}), None)?;
    let csv = export(&s)?;
    for text in of_a.into_iter().chain(of_b) {
        assert!(!csv.contains(text), "{text} is gone when generic: {csv}");
    }
    assert!(sourcing_of(&s, id)?.is_empty());
    Ok(())
}

#[test]
fn attach_source_expands_bound_board_text_tokens() -> Result<(), Error> {
    let (mut s, id) = session_with_part()?;
    s.execute(
        "part.attach_source",
        json!({"id":id,"manufacturer":"Yageo","mpn":"RC0603","distributor":"Mouser","sku":"603-RC0603"}),
        None,
    )?;
    let text_id = s.execute(
        "text.place",
        json!({"text":"${MPN}","position":{"x":1.0,"y":1.0},"size":1.0}),
        None,
    )?["result"]["id"]
        .as_u64()
        .ok_or_else(missing)?;
    s.execute("text.bind", json!({"id":text_id,"component":id}), None)?;
    s.execute("text.expand", json!({}), None)?;
    let text = s
        .project
        .board
        .texts
        .iter()
        .find(|t| t.id == text_id)
        .ok_or_else(missing)?;
    assert_eq!(text.text, "RC0603");
    Ok(())
}

#[test]
fn attaching_a_source_keeps_stock_and_both_dates() -> Result<(), Error> {
    let (mut s, id) = session_with_part()?;
    s.execute(
        "part.attach_source",
        json!({"id":id,"manufacturer":"Yageo","mpn":"RC0603","distributor":"Mouser",
               "sku":"603-RC0603","stock":4200,"retrieved_at":1_790_000_000u64,
               "checked_at":1_790_000_600u64}),
        None,
    )?;
    let sourcing = sourcing_of(&s, id)?;
    assert_eq!(sourcing.stock, Some(4200));
    assert_eq!(sourcing.retrieved_at, Some(1_790_000_000));
    assert_eq!(sourcing.checked_at, Some(1_790_000_600));
    let component = s.project.component(id).ok_or_else(missing)?;
    assert_eq!(component.bom_value("Stock"), "4200");
    assert_eq!(component.bom_value("Retrieved at"), "1790000000");
    assert_eq!(component.bom_value("Checked at"), "1790000600");
    let saved = serde_json::to_string(&sourcing).map_err(|e| Error::Invalid(e.to_string()))?;
    assert!(saved.contains("\"stock\":4200"));
    Ok(())
}

#[test]
fn attaching_a_source_refuses_bad_stock_and_dates() -> Result<(), Error> {
    let (mut s, id) = session_with_part()?;
    for bad in [
        json!({"stock":-1}),
        json!({"stock":1.5}),
        json!({"stock":"many"}),
        json!({"stock":1_000_000_000_001u64}),
        json!({"retrieved_at":0}),
        json!({"retrieved_at":5_000_000_000u64}),
        json!({"checked_at":-3}),
        json!({"checked_at":10}),
    ] {
        let mut params = json!({"id":id,"manufacturer":"Yageo","mpn":"RC0603"});
        if let (Some(base), Some(more)) = (params.as_object_mut(), bad.as_object()) {
            base.extend(more.clone());
        }
        assert!(
            s.execute("part.attach_source", params, None).is_err(),
            "{bad}"
        );
        assert!(
            sourcing_of(&s, id)?.is_empty(),
            "{bad} left the record alone"
        );
    }
    Ok(())
}

#[test]
fn unset_stock_and_dates_stay_out_of_the_saved_record() -> Result<(), Error> {
    let (mut s, id) = session_with_part()?;
    s.execute(
        "part.attach_source",
        json!({"id":id,"manufacturer":"Yageo","mpn":"RC0603"}),
        None,
    )?;
    let sourcing = sourcing_of(&s, id)?;
    assert_eq!(sourcing.stock, None);
    let saved = serde_json::to_string(&sourcing).map_err(|e| Error::Invalid(e.to_string()))?;
    for key in ["stock", "retrieved_at", "checked_at"] {
        assert!(!saved.contains(key), "{key} must be absent: {saved}");
    }
    let old: pcbcraft_doc::Sourcing =
        serde_json::from_str(&saved).map_err(|e| Error::Invalid(e.to_string()))?;
    assert_eq!(old, sourcing, "a record without them still loads");
    Ok(())
}

#[test]
fn attach_source_writes_typed_part_fields() -> Result<(), Error> {
    let (mut s, id) = session_with_part()?;
    s.execute(
        "part.attach_source",
        json!({"id":id,"manufacturer":"Yageo","mpn":"RC0603","datasheet":"https://example.test/d.pdf",
               "distributor":"Mouser","sku":"603-RC0603","lifecycle":"Active",
               "retrieved_at":1_790_000_000u64,"checked_at":1_790_000_100u64}),
        None,
    )?;
    let c = s.project.component(id).ok_or_else(missing)?;
    assert!(c.fields.is_empty(), "attach writes typed facts only");
    assert_eq!(c.sourcing.manufacturer, "Yageo");
    assert_eq!(c.sourcing.mpn, "RC0603");
    assert_eq!(
        c.sourcing.datasheet_url.as_deref(),
        Some("https://example.test/d.pdf")
    );
    assert_eq!(c.sourcing.retrieved_at, Some(1_790_000_000));
    assert_eq!(c.sourcing.checked_at, Some(1_790_000_100));
    assert_eq!(
        c.sourcing.lifecycle,
        Some(pcbcraft_library::listing::Lifecycle::Active)
    );
    assert_eq!(c.sourcing.supplier_number("Mouser"), Some("603-RC0603"));
    let orderable = &s.project.library.orderable_parts[0];
    assert_eq!(orderable.manufacturer, "Yageo");
    assert_eq!(orderable.mpn, "RC0603");
    assert_eq!(orderable.datasheet_url, "https://example.test/d.pdf");
    assert_eq!(orderable.supplier_skus[0].distributor, "Mouser");
    assert_eq!(orderable.supplier_skus[0].sku, "603-RC0603");
    Ok(())
}

#[test]
fn old_property_style_projects_load_into_typed_fields() -> Result<(), Error> {
    let (mut s, id) = session_with_part()?;
    s.execute(
        "component.field",
        json!({"id":id,"key":"Manufacturer","value":"Yageo"}),
        None,
    )?;
    s.execute(
        "component.field",
        json!({"id":id,"key":"MPN","value":"RC0603"}),
        None,
    )?;
    s.execute(
        "component.field",
        json!({"id":id,"key":"Mouser SKU","value":"603-RC"}),
        None,
    )?;
    assert!(sourcing_of(&s, id)?.is_empty());
    pcbcraft_io::migrate_loaded_project(&mut s.project, None).map_err(Error::Invalid)?;
    let sourcing = sourcing_of(&s, id)?;
    assert_eq!(sourcing.manufacturer, "Yageo");
    assert_eq!(sourcing.mpn, "RC0603");
    assert_eq!(sourcing.supplier_number("Mouser"), Some("603-RC"));
    assert_eq!(
        s.project
            .component(id)
            .ok_or_else(missing)?
            .field("Manufacturer"),
        Some("Yageo"),
        "the original fields stay for old files"
    );
    Ok(())
}

#[test]
fn attach_source_undoes_in_one_step() -> Result<(), Error> {
    let (mut s, id) = session_with_part()?;
    let before = s.inspect()["history"]["undo"].as_u64().unwrap_or(0);
    s.execute(
        "part.attach_source",
        json!({"id":id,"manufacturer":"Yageo","mpn":"RC0603","distributor":"Mouser","sku":"603-RC0603"}),
        None,
    )?;
    assert_eq!(
        s.inspect()["history"]["undo"].as_u64().unwrap_or(0),
        before + 1
    );
    let attached = sourcing_of(&s, id)?.clone();
    assert!(!attached.is_empty());
    s.undo()?;
    assert!(sourcing_of(&s, id)?.is_empty());
    assert!(s.project.library.orderable_parts.is_empty());
    assert!(!s.project.part_links.contains_key(&id));
    s.redo()?;
    assert_eq!(sourcing_of(&s, id)?, attached);
    Ok(())
}
