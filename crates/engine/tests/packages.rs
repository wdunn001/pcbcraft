//! Export package tests on the sample design (issue #224).
//!
//! Golden files live in `tests/golden/`; set `PCBCRAFT_BLESS=1` to rewrite them after a
//! deliberate change and review the diff.
use pcbcraft_engine::Session;
use serde_json::json;
use std::path::{Path, PathBuf};

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pcbcraft-pkg-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// Names of the entries of a stored ZIP, in archive order.
fn zip_names(bytes: &[u8]) -> Vec<String> {
    let mut names = Vec::new();
    let mut at = 0;
    while at + 30 <= bytes.len() && bytes[at..at + 4] == [0x50, 0x4b, 0x03, 0x04] {
        let size = u32::from_le_bytes([
            bytes[at + 18],
            bytes[at + 19],
            bytes[at + 20],
            bytes[at + 21],
        ]) as usize;
        let name_len = u16::from_le_bytes([bytes[at + 26], bytes[at + 27]]) as usize;
        let extra = u16::from_le_bytes([bytes[at + 28], bytes[at + 29]]) as usize;
        names.push(String::from_utf8_lossy(&bytes[at + 30..at + 30 + name_len]).into_owned());
        at += 30 + name_len + extra + size;
    }
    names
}

fn golden(name: &str, actual: &str) -> Result<(), String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name);
    if pcbcraft_testkit::blessing() {
        std::fs::write(&path, actual).map_err(|e| e.to_string())?;
    }
    let want = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    assert_eq!(want, actual, "golden {name} differs");
    Ok(())
}

fn export(s: &mut Session, id: &str, dir: &Path) -> Result<serde_json::Value, String> {
    s.execute(
        "package.export",
        json!({"id": id, "directory": dir.to_string_lossy()}),
        None,
    )
    .map(|v| v["result"].clone())
    .map_err(|e| e.to_string())
}

#[test]
fn the_prototype_fab_package_matches_its_golden_file_list() -> Result<(), String> {
    // The files carry a creation time; pin the clock so two exports never straddle a second.
    pcbcraft_io::with_fixed_clock(1_800_000_000, the_prototype_fab_package_body)?;
    Ok(())
}

fn the_prototype_fab_package_body() -> Result<(), String> {
    let mut s = Session::sample().map_err(|e| e.to_string())?;
    let dir = scratch("fab");
    let r = export(&mut s, "fab_prototype", &dir)?;
    let zip = r["written"][0]
        .as_str()
        .ok_or("no archive written")?
        .to_string();
    assert_eq!(zip, "LED_indicator-fab-A.zip");
    let bytes = std::fs::read(dir.join(&zip)).map_err(|e| e.to_string())?;
    let names = zip_names(&bytes);
    assert_eq!(names.first().map(String::as_str), Some("manifest.json"));
    golden("fab_prototype.txt", &format!("{}\n", names.join("\n")))?;
    // The manifest lists every file and nothing else.
    let listed: Vec<String> = r["files"]
        .as_array()
        .ok_or("no files")?
        .iter()
        .filter_map(|v| v.as_str().map(String::from))
        .collect();
    assert_eq!(&names[1..], listed.as_slice());
    // Two exports of one design are byte-identical.
    let dir2 = scratch("fab2");
    export(&mut s, "fab_prototype", &dir2)?;
    assert_eq!(
        bytes,
        std::fs::read(dir2.join(&zip)).map_err(|e| e.to_string())?
    );
    // The run is recorded with revision and hash.
    assert_eq!(s.project.package_runs.len(), 1);
    assert_eq!(
        s.project.package_runs[0].hash,
        r["hash"].as_str().ok_or("hash")?
    );
    Ok(())
}

#[test]
fn the_prototype_assembly_package_matches_its_golden_files() -> Result<(), String> {
    let mut s = Session::sample().map_err(|e| e.to_string())?;
    let dir = scratch("asm");
    let r = export(&mut s, "assembly_prototype", &dir)?;
    let mut written: Vec<String> = r["written"]
        .as_array()
        .ok_or("written")?
        .iter()
        .filter_map(|v| v.as_str().map(String::from))
        .collect();
    written.sort();
    assert_eq!(
        written,
        [
            "LED_indicator-bom-A.csv",
            "LED_indicator-cpl-A.csv",
            "manifest.json"
        ]
    );
    let bom =
        std::fs::read_to_string(dir.join("LED_indicator-bom-A.csv")).map_err(|e| e.to_string())?;
    let cpl =
        std::fs::read_to_string(dir.join("LED_indicator-cpl-A.csv")).map_err(|e| e.to_string())?;
    assert!(cpl.starts_with("Designator,Mid X,Mid Y,Rotation,Layer\n"));
    golden("assembly_prototype_bom.csv", &bom)?;
    golden("assembly_prototype_cpl.csv", &cpl)?;
    let manifest = std::fs::read_to_string(dir.join("manifest.json")).map_err(|e| e.to_string())?;
    assert!(
        manifest.contains("LED_indicator-bom-A.csv")
            && manifest.contains("LED_indicator-cpl-A.csv")
    );
    Ok(())
}

#[test]
fn a_package_with_a_missing_writer_refuses_and_writes_nothing() -> Result<(), String> {
    let mut s = Session::sample().map_err(|e| e.to_string())?;
    let list = s
        .query("package.list", json!({}), None)
        .map_err(|e| e.to_string())?;
    let all = list["result"]["packages"].as_array().ok_or("packages")?;
    assert_eq!(all.len(), 12);
    let flags: Vec<(&str, bool)> = all
        .iter()
        .filter_map(|p| Some((p["id"].as_str()?, p["available"].as_bool()?)))
        .collect();
    assert!(
        flags.contains(&("fab_prototype", true))
            && flags.contains(&("stencil", true))
            && flags.contains(&("fab_quickturn", true))
    );
    // Any package still waiting on a writer refuses by number and writes nothing.
    for (id, available) in flags.iter().filter(|(_, a)| !a) {
        let dir = scratch(id);
        let err = s
            .execute(
                "package.export",
                json!({"id": id, "directory": dir.to_string_lossy()}),
                None,
            )
            .err()
            .ok_or("a package with a missing writer must refuse")?
            .to_string();
        assert!(err.contains('#'), "the refusal names the issue: {err}");
        assert!(!dir.exists(), "{id} wrote nothing, available {available}");
    }
    Ok(())
}

#[test]
fn a_project_package_is_saved_validated_and_exported() -> Result<(), String> {
    let mut s = Session::sample().map_err(|e| e.to_string())?;
    let mine = json!({"id":"mine","name":"Mine","audience":"me","container":"file",
        "files":[{"kind":"bom","format":"bom_csv","name":"{project}-parts.csv"}]});
    s.execute("package.save", json!({"package": mine}), None)
        .map_err(|e| e.to_string())?;
    let bad = json!({"id":"fab_prototype","name":"x","audience":"","container":"file",
        "files":[{"kind":"bom","format":"bom_csv","name":"a.csv"}]});
    assert!(
        s.execute("package.save", json!({"package": bad}), None)
            .is_err(),
        "bundled id"
    );
    for name in ["../a.csv", "/a.csv", "a/b.csv", "{nope}.csv"] {
        let p = json!({"id":"x","name":"x","audience":"","container":"file",
            "files":[{"kind":"bom","format":"bom_csv","name":name}]});
        assert!(
            s.execute("package.save", json!({"package": p}), None)
                .is_err(),
            "{name}"
        );
    }
    let unknown = json!({"id":"y","name":"y","audience":"","container":"file",
        "files":[{"kind":"bom","format":"made_up","name":"a.csv"}]});
    assert!(
        s.execute("package.save", json!({"package": unknown}), None)
            .is_err()
    );
    let plain_list = json!({"id":"plain_list","name":"Bad","audience":"test","container":"file",
        "files":[{"kind":"bom","format":"bom_csv","name":"{project}-bom.{ext}",
            "options":{"flavour":"plain","dnp":"list"}}]});
    assert!(
        s.execute("package.save", json!({"package": plain_list}), None)
            .is_err(),
        "plain bill with dnp: list is refused when the package is saved"
    );
    let legacy: pcbcraft_doc::PackageDef =
        serde_json::from_value(plain_list.clone()).map_err(|e| e.to_string())?;
    s.project.packages.push(legacy);
    let list = s
        .query("package.list", json!({}), None)
        .map_err(|e| e.to_string())?;
    let all = list["result"]["packages"].as_array().ok_or("packages")?;
    assert_eq!(
        all.len(),
        14,
        "bundled packages, the saved mine record, and the bad legacy record"
    );
    assert!(
        all.iter()
            .any(|p| p["id"] == "fab_prototype" && p["source"] == "bundled"),
        "bundled packages still appear"
    );
    let bad = all
        .iter()
        .find(|p| p["id"] == "plain_list")
        .ok_or("plain_list not in list")?;
    assert_eq!(bad["source"], "project");
    assert!(
        !bad["available"].as_bool().ok_or("available")?,
        "the legacy record is marked unavailable"
    );
    let reasons = bad["reasons"]
        .as_array()
        .ok_or("reasons")?
        .iter()
        .filter_map(|v| v.as_str())
        .collect::<Vec<_>>();
    assert!(
        reasons
            .iter()
            .any(|r| r.contains("plain") && r.contains("list")),
        "the list names the refused pair: {reasons:?}"
    );
    let dir = scratch("mine");
    let r = export(&mut s, "mine", &dir)?;
    assert_eq!(r["written"][0], "LED_indicator-parts.csv");
    // It round-trips through the project file.
    let text = serde_json::to_string(&s.project).map_err(|e| e.to_string())?;
    let back: pcbcraft_doc::Project = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    back.validate()?;
    assert_eq!(back.packages, s.project.packages);
    Ok(())
}

#[test]
fn a_package_is_duplicated_under_a_new_id() -> Result<(), String> {
    let mut s = Session::sample().map_err(|e| e.to_string())?;
    let r = s
        .execute(
            "package.duplicate",
            json!({"id": "fab_prototype", "new_id": "my_fab", "name": "My fab"}),
            None,
        )
        .map_err(|e| e.to_string())?;
    assert_eq!(r["result"]["id"], "my_fab");
    assert_eq!(r["result"]["source"], "fab_prototype");
    // The duplicate appears in the list with source "project" and the right name.
    let list = s
        .query("package.list", json!({}), None)
        .map_err(|e| e.to_string())?;
    let all = list["result"]["packages"].as_array().ok_or("packages")?;
    assert_eq!(all.len(), 13);
    let mine = all
        .iter()
        .find(|p| p["id"] == "my_fab")
        .ok_or("my_fab not in list")?;
    assert_eq!(mine["source"], "project");
    assert_eq!(mine["name"], "My fab");
    assert!(mine["available"].as_bool().ok_or("available")?);
    let original = all
        .iter()
        .find(|p| p["id"] == "fab_prototype")
        .ok_or("fab_prototype not in list")?;
    assert_eq!(
        mine["contents"].as_array().ok_or("contents")?.len(),
        original["contents"].as_array().ok_or("contents")?.len()
    );
    // Duplicating to a bundled id errors and leaves the list unchanged.
    let err = s
        .execute(
            "package.duplicate",
            json!({"id": "my_fab", "new_id": "fab_prototype"}),
            None,
        )
        .err()
        .ok_or("bundled id must error")?
        .to_string();
    assert!(err.contains("bundled"), "error names the issue: {err}");
    // Duplicating a non-existent id errors.
    let err = s
        .execute(
            "package.duplicate",
            json!({"id": "nope", "new_id": "foo"}),
            None,
        )
        .err()
        .ok_or("missing id must error")?
        .to_string();
    assert!(err.contains("nope"), "error names the id: {err}");
    // The list still has exactly 13 packages after the errors.
    let list2 = s
        .query("package.list", json!({}), None)
        .map_err(|e| e.to_string())?;
    let all2 = list2["result"]["packages"].as_array().ok_or("packages")?;
    assert_eq!(all2.len(), 13);
    Ok(())
}

#[test]
fn duplicating_a_package_with_a_refused_option_pair_is_refused() -> Result<(), String> {
    let mut s = Session::sample().map_err(|e| e.to_string())?;
    let plain_list = json!({"id":"plain_list","name":"Bad","audience":"test","container":"file",
        "files":[{"kind":"bom","format":"bom_csv","name":"{project}-bom.{ext}",
            "options":{"flavour":"plain","dnp":"list"}}]});
    let legacy: pcbcraft_doc::PackageDef =
        serde_json::from_value(plain_list).map_err(|e| e.to_string())?;
    s.project.packages.push(legacy);
    let before = s.project.packages.len();
    let err = s
        .execute(
            "package.duplicate",
            json!({"id": "plain_list", "new_id": "plain_copy"}),
            None,
        )
        .err()
        .ok_or("duplicate must refuse a record with a refused option pair")?
        .to_string();
    assert!(
        err.contains("plain") && err.contains("list"),
        "the refusal names the option pair: {err}"
    );
    assert_eq!(
        s.project.packages.len(),
        before,
        "a refused duplicate does not add a package"
    );
    Ok(())
}

const COMMANDS_REFERENCE: &str = include_str!("../../../docs/guide/en/reference/commands.md");

fn package_duplicate_registered_description() -> Result<&'static str, String> {
    pcbcraft_engine::commands()
        .into_iter()
        .find(|c| c.id == "package.duplicate")
        .map(|c| c.description)
        .ok_or_else(|| "package.duplicate is not registered".into())
}

fn package_duplicate_reference_description() -> Result<String, String> {
    let line = COMMANDS_REFERENCE
        .lines()
        .find(|l| l.contains("`package.duplicate`"))
        .ok_or_else(|| "commands.md has no package.duplicate row".to_string())?;
    let parts: Vec<&str> = line.split('|').collect();
    if parts.len() < 4 {
        return Err(format!("malformed package.duplicate row: {line}"));
    }
    Ok(parts[2].trim().to_string())
}

#[test]
fn package_duplicate_description_mentions_refused_invalid_options() -> Result<(), String> {
    let desc = package_duplicate_registered_description()?;
    if !desc.contains("invalid options") || !desc.contains("refused") {
        return Err(format!(
            "description must refuse invalid options on the source: {desc}"
        ));
    }
    if !desc.contains("invalid option pair") {
        return Err(format!(
            "description must refuse an invalid option pair on the source: {desc}"
        ));
    }
    if !desc.contains("bundled id") || !desc.contains("'<old name> copy'") {
        return Err(format!(
            "description must still document new id and default name rules: {desc}"
        ));
    }
    Ok(())
}

#[test]
fn generated_artifacts_match_package_duplicate_description() -> Result<(), String> {
    let registered = package_duplicate_registered_description()?;
    let reference = package_duplicate_reference_description()?;
    if registered != reference {
        return Err(format!(
            "commands.md must match the registered description; engine: {registered}; reference: {reference}"
        ));
    }
    Ok(())
}

#[test]
fn the_workbook_package_writes_a_valid_spreadsheet_and_a_grouped_list() -> Result<(), String> {
    let mut s = Session::sample().map_err(|e| e.to_string())?;
    let dir = scratch("workbook");
    let r = export(&mut s, "assembly_workbook", &dir)?;
    let mut written: Vec<String> = r["written"]
        .as_array()
        .ok_or("written")?
        .iter()
        .filter_map(|v| v.as_str().map(String::from))
        .collect();
    written.sort();
    assert_eq!(
        written,
        [
            "LED_indicator-bom-A.xlsx",
            "LED_indicator-bom-grouped-A.csv",
            "manifest.json"
        ]
    );
    let book = std::fs::read(dir.join("LED_indicator-bom-A.xlsx")).map_err(|e| e.to_string())?;
    let names = zip_names(&book);
    for part in [
        "[Content_Types].xml",
        "_rels/.rels",
        "xl/workbook.xml",
        "xl/_rels/workbook.xml.rels",
        "xl/styles.xml",
        "xl/worksheets/sheet1.xml",
    ] {
        assert!(names.iter().any(|n| n == part), "the workbook has {part}");
    }
    let grouped = std::fs::read_to_string(dir.join("LED_indicator-bom-grouped-A.csv"))
        .map_err(|e| e.to_string())?;
    assert!(
        grouped.starts_with("Designator,Quantity,Value,Footprint,"),
        "the grouped list has the artifact columns: {grouped}"
    );
    assert!(grouped.contains("# "), "and the summary line");
    Ok(())
}
