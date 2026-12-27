//! `library.compare` with `kind: parts` returns diff rows for two to five listings.
use pcbcraft_engine::library::read_tool;
use pcbcraft_engine::user_config::UserConfig;
use serde_json::{Value, json};

fn listing(name: &str, package: &str, stock: u64) -> Value {
    json!({
        "label": name,
        "pins": 2,
        "listing": {
            "source": "fixture",
            "source_id": "sample",
            "source_ref": name,
            "manufacturer": "",
            "mpn": name,
            "description": "",
            "category": "resistor",
            "source_category": "",
            "package_key": "",
            "package_text": package,
            "price_breaks": [{"quantity": 1, "unit_price": 0.1, "currency": "USD"}],
            "lifecycle": "unknown",
            "lifecycle_raw": "",
            "stock": stock,
        }
    })
}

#[test]
fn compare_parts_marks_diff_rows_for_two_to_five_listings() -> Result<(), String> {
    let config = UserConfig::detached();
    let out = read_tool(
        &config,
        "library.compare",
        &json!({
            "kind": "parts",
            "parts": [listing("A", "1206", 5), listing("B", "0603", 9)],
            "quantity": 1
        }),
    )?;
    assert_eq!(out["kind"], "parts");
    let rows = out["table"]["rows"].as_array().ok_or("rows missing")?;
    let package = rows
        .iter()
        .find(|r| r["label"] == "Package")
        .ok_or("package row missing")?;
    assert_eq!(package["differs"], true);
    let five = (0..5)
        .map(|i| listing(&format!("P{i}"), if i == 0 { "1206" } else { "0603" }, 5))
        .collect::<Vec<_>>();
    let max = read_tool(
        &config,
        "library.compare",
        &json!({"kind":"parts","parts": five, "quantity": 100}),
    )?;
    assert!(
        max["table"]["differing_rows"].as_u64().unwrap_or(0) >= 1,
        "five parts still return a table with at least one differing row"
    );
    assert!(
        read_tool(
            &config,
            "library.compare",
            &json!({"kind":"parts","parts":[listing("A","1206",5)]})
        )
        .is_err(),
        "one part is below the minimum"
    );
    assert!(
        read_tool(
            &config,
            "library.compare",
            &json!({"kind":"parts","parts":[
                listing("A","1206",5),
                listing("B","1206",5),
                listing("C","1206",5),
                listing("D","1206",5),
                listing("E","1206",5),
                listing("F","1206",5),
            ]})
        )
        .is_err(),
        "six parts exceed the maximum"
    );
    assert!(
        read_tool(
            &config,
            "library.compare",
            &json!({
                "kind": "parts",
                "parts": [listing("A", "1206", 5), listing("B", "0603", 9)],
                "quantity": 50
            })
        )
        .is_err(),
        "quantity must be 1, 100, or 1000"
    );
    Ok(())
}
