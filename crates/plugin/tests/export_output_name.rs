use pcbcraft_plugin::{ExportTemplateEntry, PluginManifest, export_output_name};
use std::path::PathBuf;

#[test]
fn export_output_name_falls_back_when_output_name_missing() -> Result<(), String> {
    let manifest = PluginManifest {
        id: "test-plugin".into(),
        name: "Test".into(),
        version: "0.1.0".into(),
        license: "MIT".into(),
        root: PathBuf::from("."),
        export_templates: vec![ExportTemplateEntry {
            id: "bare-template".into(),
            path: "templates/x.toml".into(),
            description: String::new(),
            output_name: String::new(),
        }],
        rule_set_bundles: vec![],
        importers: vec![],
    };
    assert_eq!(
        export_output_name(&manifest, "bare-template")?,
        "bare-template.txt",
        "an empty output_name must fall back to template_id.txt"
    );
    Ok(())
}
