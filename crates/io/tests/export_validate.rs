//! Export validation for fabrication packages (issue #415).

use pcbcraft_doc::Project;
use pcbcraft_geom::Point;
use pcbcraft_io::{
    ipc2581_text, odb_package, stored_zip_entry, stored_zip_entry_names,
    validate_fabrication_package_file, validate_ipc2581_document, validate_odb_package,
    zip_entries,
};

const BROKEN_IPC2581: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<IPC-2581 revision="C" xmlns="http://webstds.ipc.org/2581">
  <Content roleRef="Owner">
    <FunctionMode mode="NOT_A_MODE"/>
  </Content>
</IPC-2581>"#;

fn sample_odb_project() -> Result<Project, String> {
    let mut project = Project {
        name: "sample_board".into(),
        ..Project::default()
    };
    project.nets.push(pcbcraft_doc::Net {
        id: 500,
        name: "GND".into(),
        ..Default::default()
    });
    project.board.tracks.push(pcbcraft_doc::Track {
        id: 501,
        net: 500,
        start: Point::new(5.0, 5.0),
        end: Point::new(40.0, 30.0),
        width: 0.3,
        layer: pcbcraft_doc::Layer::Front,
        arc: None,
        preserved: Default::default(),
    });
    project.board.vias.push(pcbcraft_doc::Via {
        id: 502,
        net: 500,
        position: Point::new(12.0, 12.0),
        diameter: 0.6,
        drill: 0.3,
        from_layer: None,
        to_layer: None,
        covering: None,
        backdrill: Default::default(),
        covering_bottom: Default::default(),
        preserved: Default::default(),
    });
    project.validate()?;
    Ok(project)
}

#[test]
fn ipc2581_schema_rejects_a_deliberately_broken_document() -> Result<(), String> {
    let err = ipc2581::validate(BROKEN_IPC2581)
        .err()
        .ok_or("invalid mode must fail schema validation")?
        .to_string();
    assert!(
        err.to_ascii_lowercase().contains("schema"),
        "schema errors are reported: {err}"
    );
    Ok(())
}

#[test]
fn sample_board_odb_package_passes_layout_validation() -> Result<(), String> {
    let bytes = odb_package(&sample_odb_project()?)?;
    validate_odb_package(&bytes)?;
    validate_fabrication_package_file("odb", "board.odb.zip", &bytes)?;
    Ok(())
}

fn odb_zip_without_entries(bytes: &[u8], drop: &[&str]) -> Result<Vec<u8>, String> {
    let names = stored_zip_entry_names(bytes)?;
    let entries: Vec<(String, Vec<u8>)> = names
        .iter()
        .filter(|name| !drop.contains(&name.as_str()))
        .map(|name| stored_zip_entry(bytes, name).map(|body| (name.clone(), body)))
        .collect::<Result<_, _>>()?;
    zip_entries(&entries)
}

fn odb_zip_with_edited_matrix(bytes: &[u8], matrix: &[u8]) -> Result<Vec<u8>, String> {
    let prefix = job_prefix(bytes)?;
    let matrix_path = format!("{prefix}matrix/matrix");
    let entries: Vec<(String, Vec<u8>)> = stored_zip_entry_names(bytes)?
        .into_iter()
        .map(|name| {
            if name == matrix_path {
                Ok((name, matrix.to_vec()))
            } else {
                stored_zip_entry(bytes, &name).map(|body| (name, body))
            }
        })
        .collect::<Result<_, _>>()?;
    zip_entries(&entries)
}

fn stored_zip_with_duplicate_entry(bytes: &[u8], target: &str) -> Result<Vec<u8>, String> {
    let eocd = bytes
        .windows(22)
        .rposition(|w| w.starts_with(b"PK\x05\x06"))
        .ok_or_else(|| "archive has no central directory".to_string())?;
    let read_u16 = |at: usize| -> u16 { u16::from_le_bytes([bytes[at], bytes[at + 1]]) };
    let read_u32 = |at: usize| -> u32 {
        u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
    };
    let entries = read_u16(eocd + 10) as usize;
    let cd_start = read_u32(eocd + 16) as usize;
    let mut at = cd_start;
    let mut local_offset = None;
    let mut cd_record = None;
    for _ in 0..entries {
        if !bytes[at..].starts_with(b"PK\x01\x02") || at + 46 > bytes.len() {
            return Err("corrupt archive directory entry".into());
        }
        let name_len = read_u16(at + 28) as usize;
        let extra_len = read_u16(at + 30) as usize;
        let comment_len = read_u16(at + 32) as usize;
        if name_len == 0 || at + 46 + name_len > bytes.len() {
            return Err("corrupt archive directory entry".into());
        }
        let name = std::str::from_utf8(&bytes[at + 46..at + 46 + name_len])
            .map_err(|_| "archive entry name is not UTF-8".to_string())?;
        if name == target {
            local_offset = Some(read_u32(at + 42) as usize);
            cd_record = Some((at, 46 + name_len + extra_len + comment_len));
        }
        at += 46 + name_len + extra_len + comment_len;
    }
    let local_at = local_offset.ok_or_else(|| format!("archive holds no entry named {target}"))?;
    let (cd_at, cd_len) =
        cd_record.ok_or_else(|| format!("archive holds no entry named {target}"))?;
    if local_at + 30 > bytes.len() || !bytes[local_at..].starts_with(b"PK\x03\x04") {
        return Err("corrupt archive entry header".into());
    }
    let local_name_len = read_u16(local_at + 26) as usize;
    let local_extra = read_u16(local_at + 28) as usize;
    let size = read_u32(local_at + 18) as usize;
    let local_len = 30 + local_name_len + local_extra + size;
    if local_at + local_len > cd_start {
        return Err("unexpected archive layout".into());
    }
    let local_copy = bytes[local_at..local_at + local_len].to_vec();
    let new_local_offset =
        u32::try_from(cd_start).map_err(|_| "archive is too large".to_string())?;
    let old_cd_size = eocd - cd_start;
    let mut out = bytes[..cd_start].to_vec();
    out.extend_from_slice(&local_copy);
    out.extend_from_slice(&bytes[cd_start..eocd]);
    let new_cd_start = cd_start + local_copy.len();
    let mut extra_cd = bytes[cd_at..cd_at + cd_len].to_vec();
    extra_cd[42..46].copy_from_slice(&new_local_offset.to_le_bytes());
    out.extend_from_slice(&extra_cd);
    let new_count =
        u16::try_from(entries + 1).map_err(|_| "archive has too many entries".to_string())?;
    let new_cd_size = u32::try_from(old_cd_size + extra_cd.len())
        .map_err(|_| "archive directory is too large".to_string())?;
    out.extend_from_slice(b"PK\x05\x06");
    out.extend_from_slice(&[0, 0, 0, 0]);
    out.extend_from_slice(&new_count.to_le_bytes());
    out.extend_from_slice(&new_count.to_le_bytes());
    out.extend_from_slice(&new_cd_size.to_le_bytes());
    out.extend_from_slice(
        &(u32::try_from(new_cd_start).map_err(|_| "archive is too large".to_string())?)
            .to_le_bytes(),
    );
    out.extend_from_slice(&[0, 0]);
    Ok(out)
}

fn odb_zip_with_renamed_feature(bytes: &[u8], from: &str, to: &str) -> Result<Vec<u8>, String> {
    let names = stored_zip_entry_names(bytes)?;
    let body = stored_zip_entry(bytes, from)?;
    let entries: Vec<(String, Vec<u8>)> = names
        .iter()
        .filter(|name| name.as_str() != from)
        .map(|name| stored_zip_entry(bytes, name).map(|body| (name.clone(), body)))
        .chain(std::iter::once(Ok((to.to_string(), body))))
        .collect::<Result<_, _>>()?;
    zip_entries(&entries)
}

fn job_prefix(bytes: &[u8]) -> Result<String, String> {
    let names = stored_zip_entry_names(bytes)?;
    let job = names[0]
        .split('/')
        .next()
        .filter(|s| !s.is_empty())
        .ok_or("ODB package has no job folder")?;
    Ok(format!("{job}/"))
}

fn four_layer_odb_project() -> Result<Project, String> {
    let mut project = Project::default();
    project.board.layer_records = vec![
        pcbcraft_doc::LayerRecord {
            name: "F.Cu".into(),
            kind: "copper".into(),
            thickness: 0.035,
            copper_role: Some("signal".into()),
            ..Default::default()
        },
        pcbcraft_doc::LayerRecord {
            name: "In1.Cu".into(),
            kind: "copper".into(),
            thickness: 0.0175,
            copper_role: Some("plane".into()),
            ..Default::default()
        },
        pcbcraft_doc::LayerRecord {
            name: "In2.Cu".into(),
            kind: "copper".into(),
            thickness: 0.0175,
            copper_role: None,
            ..Default::default()
        },
        pcbcraft_doc::LayerRecord {
            name: "B.Cu".into(),
            kind: "copper".into(),
            thickness: 0.035,
            copper_role: Some("signal".into()),
            ..Default::default()
        },
    ];
    project.validate()?;
    Ok(project)
}

#[test]
fn odb_validation_rejects_a_package_when_a_copper_feature_file_is_missing() -> Result<(), String> {
    let bytes = odb_package(&sample_odb_project()?)?;
    let prefix = job_prefix(&bytes)?;
    let missing = format!("{prefix}features/top");
    let trimmed = odb_zip_without_entries(&bytes, &[missing.as_str()])?;
    let err = validate_odb_package(&trimmed)
        .err()
        .ok_or("a copper layer file is required for every matrix row")?;
    assert!(
        err.contains(&missing),
        "missing layer files are named in the error: {err}"
    );
    Ok(())
}

#[test]
fn odb_validation_rejects_a_package_when_an_inner_copper_feature_file_is_missing()
-> Result<(), String> {
    let bytes = odb_package(&four_layer_odb_project()?)?;
    validate_odb_package(&bytes)?;
    let prefix = job_prefix(&bytes)?;
    let missing = format!("{prefix}features/in1_cu");
    let trimmed = odb_zip_without_entries(&bytes, &[missing.as_str()])?;
    let err = validate_odb_package(&trimmed)
        .err()
        .ok_or("a copper layer file is required for every matrix row")?;
    assert!(
        err.contains(&missing),
        "missing inner layer files are named in the error: {err}"
    );
    Ok(())
}

#[test]
fn rejects_copper_layer_replaced_by_unrelated_features_entry() -> Result<(), String> {
    let bytes = odb_package(&sample_odb_project()?)?;
    let prefix = job_prefix(&bytes)?;
    let top = format!("{prefix}features/top");
    let bottom = format!("{prefix}features/bottom");
    let bottom_body = stored_zip_entry(&bytes, &bottom)?;
    let unrelated = format!("{prefix}features/unrelated_layer");
    let entries: Vec<(String, Vec<u8>)> = stored_zip_entry_names(&bytes)?
        .into_iter()
        .filter(|name| name != &top)
        .map(|name| stored_zip_entry(&bytes, &name).map(|body| (name, body)))
        .collect::<Result<_, _>>()?;
    let mut entries = entries;
    entries.push((unrelated.clone(), bottom_body));
    let bad = zip_entries(&entries)?;
    let err = validate_odb_package(&bad)
        .err()
        .ok_or("an unrelated features entry must be rejected")?;
    assert!(
        err.contains(&top) || err.contains(&unrelated),
        "the error names the missing or unexpected file: {err}"
    );
    Ok(())
}

#[test]
fn rejects_copper_layer_replaced_by_duplicate_other_layer_features_entry() -> Result<(), String> {
    let bytes = odb_package(&four_layer_odb_project()?)?;
    let prefix = job_prefix(&bytes)?;
    let in1 = format!("{prefix}features/in1_cu");
    let in2 = format!("{prefix}features/in2_cu");
    let in2_body = stored_zip_entry(&bytes, &in2)?;
    let duplicate = format!("{prefix}features/in2_cu_extra");
    let entries: Vec<(String, Vec<u8>)> = stored_zip_entry_names(&bytes)?
        .into_iter()
        .filter(|name| name != &in1)
        .map(|name| stored_zip_entry(&bytes, &name).map(|body| (name, body)))
        .collect::<Result<_, _>>()?;
    let mut entries = entries;
    entries.push((duplicate.clone(), in2_body));
    let bad = zip_entries(&entries)?;
    let err = validate_odb_package(&bad)
        .err()
        .ok_or("a duplicate of another layer features tree must be rejected")?;
    assert!(
        err.contains(&in1) || err.contains(&duplicate),
        "the error names the missing or unexpected file: {err}"
    );
    Ok(())
}

#[test]
fn odb_validation_rejects_duplicate_copper_keys_in_the_matrix() -> Result<(), String> {
    let bytes = odb_package(&sample_odb_project()?)?;
    let prefix = job_prefix(&bytes)?;
    let matrix_path = format!("{prefix}matrix/matrix");
    let bottom = format!("{prefix}features/bottom");
    let matrix_text = String::from_utf8(stored_zip_entry(&bytes, &matrix_path)?)
        .map_err(|_| "matrix file is not UTF-8".to_string())?;
    let matrix_text = matrix_text.replace(".Layer bottom GBL", ".Layer top GBL");
    let bad = odb_zip_with_edited_matrix(
        &odb_zip_without_entries(&bytes, &[bottom.as_str()])?,
        matrix_text.as_bytes(),
    )?;
    let err = validate_odb_package(&bad)
        .err()
        .ok_or("two copper rows for the same key must be rejected")?;
    assert!(
        err.contains("top") && err.contains("more than once"),
        "the error names the repeated copper layer: {err}"
    );
    Ok(())
}

#[test]
fn odb_validation_rejects_duplicate_copper_feature_entry_names() -> Result<(), String> {
    let bytes = odb_package(&sample_odb_project()?)?;
    let prefix = job_prefix(&bytes)?;
    let top = format!("{prefix}features/top");
    let bad = stored_zip_with_duplicate_entry(&bytes, &top)?;
    let names = stored_zip_entry_names(&bad)?;
    let dup_count = names
        .iter()
        .filter(|name| name.as_str() == top.as_str())
        .count();
    if dup_count != 2 {
        return Err(format!(
            "test archive must list {top} twice, saw {dup_count}"
        ));
    }
    let err = validate_odb_package(&bad)
        .err()
        .ok_or("a duplicated feature entry name must be rejected")?;
    assert!(
        err.contains(&top) && err.contains("more than once"),
        "the error names the repeated feature file: {err}"
    );
    Ok(())
}

#[test]
fn odb_validation_rejects_nested_copper_feature_paths() -> Result<(), String> {
    let bytes = odb_package(&sample_odb_project()?)?;
    let names = stored_zip_entry_names(&bytes)?;
    let prefix = names[0]
        .split('/')
        .next()
        .filter(|s| !s.is_empty())
        .ok_or("sample package should name a job folder")?;
    let mut entries: Vec<(String, Vec<u8>)> = names
        .iter()
        .map(|name| stored_zip_entry(&bytes, name).map(|body| (name.clone(), body)))
        .collect::<Result<_, _>>()?;
    let nested = format!("{prefix}/features/gnd/pwr");
    entries.push((
        nested.clone(),
        b"UnitsType=MM\n.Features\n\t.EndFeatures\n".to_vec(),
    ));
    let bad = zip_entries(&entries)?;
    let err = validate_odb_package(&bad)
        .err()
        .ok_or("nested feature paths must fail layout validation")?;
    assert!(
        err.contains("nests copper features") && err.contains(&nested),
        "nested paths are reported: {err}"
    );
    Ok(())
}

#[test]
fn error_message_names_missing_or_unexpected_feature_file() -> Result<(), String> {
    let bytes = odb_package(&sample_odb_project()?)?;
    let prefix = job_prefix(&bytes)?;
    let top = format!("{prefix}features/top");
    let bad =
        odb_zip_with_renamed_feature(&bytes, &top, &format!("{prefix}features/not_in_matrix"))?;
    let err = validate_odb_package(&bad)
        .err()
        .ok_or("renamed feature files must fail validation")?;
    assert!(
        err.contains(&top) || err.contains("not_in_matrix"),
        "the error names the missing or unexpected file: {err}"
    );
    Ok(())
}

#[test]
fn two_layer_package_from_odb_package_passes_validate_odb_package() -> Result<(), String> {
    let bytes = odb_package(&sample_odb_project()?)?;
    validate_odb_package(&bytes)?;
    Ok(())
}

#[test]
fn four_layer_package_from_odb_package_passes_validate_odb_package() -> Result<(), String> {
    let bytes = odb_package(&four_layer_odb_project()?)?;
    validate_odb_package(&bytes)?;
    Ok(())
}

#[test]
fn odb_validation_rejects_an_archive_without_the_job_tree() -> Result<(), String> {
    let err = validate_odb_package(b"PK\x03\x04not-a-tree")
        .err()
        .ok_or("random bytes are not an ODB++ package")?;
    assert!(
        err.contains("ZIP") || err.contains("corrupt") || err.contains("directory"),
        "zip problems are reported: {err}"
    );
    Ok(())
}

#[test]
fn legacy_ipc2581_export_is_rejected_for_fabrication_packages() -> Result<(), String> {
    // The one exporter writes the schema revision C document, so it passes.
    let text = ipc2581_text(&Project::default())?;
    validate_ipc2581_document(&text)?;
    validate_fabrication_package_file("ipc2581", "board.xml", text.as_bytes())?;
    // A document in the old custom shape is refused, alone and as a package file.
    let legacy =
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<EDA3D version=\"IPC-2581\"></EDA3D>\n";
    assert!(
        validate_ipc2581_document(legacy).is_err(),
        "the legacy root element is not schema-valid"
    );
    assert!(
        validate_fabrication_package_file("ipc2581", "board.xml", legacy.as_bytes()).is_err(),
        "packages refuse legacy IPC-2581 output"
    );
    Ok(())
}
