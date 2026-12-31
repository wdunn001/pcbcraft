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

#[test]
fn odb_validation_rejects_a_package_when_a_copper_feature_file_is_missing() -> Result<(), String> {
    let bytes = odb_package(&sample_odb_project()?)?;
    let names = stored_zip_entry_names(&bytes)?;
    let missing = names
        .iter()
        .find(|name| name.contains("/features/") && !name.ends_with("/misc"))
        .ok_or("sample package should list a copper feature file")?;
    let entries: Vec<(String, Vec<u8>)> = names
        .iter()
        .filter(|name| *name != missing)
        .map(|name| stored_zip_entry(&bytes, name).map(|body| (name.clone(), body)))
        .collect::<Result<_, _>>()?;
    let trimmed = zip_entries(&entries)?;
    let err = validate_odb_package(&trimmed)
        .err()
        .ok_or("a copper layer file is required for every matrix row")?;
    assert!(
        err.contains("copper layers in the matrix") && err.contains("copper feature files"),
        "missing layer files are reported: {err}"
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
