//! Export plugin contract checks on the firmware target plugin.
use pcbcraft_doc::{Component, EmbeddedFile, Project};
use pcbcraft_geom::Point;
use pcbcraft_plugin_firmware_target::FirmwareTargetPlugin;
use pcbcraft_plugin_sdk::{
    check_export_plugin, export_kinds_are_stable_and_unique, unknown_export_kinds_are_refused,
};

fn firmware_fixture_project() -> Project {
    let design_text = include_str!("fixtures/firmware-design.toml");
    let mcu_text = include_str!("fixtures/stm32f405-fixture.mcu.toml");
    let mut project = Project::default();
    project.files.push(EmbeddedFile {
        name: "firmware-design.toml".into(),
        data: design_text.into(),
        encoding: String::new(),
    });
    project.files.push(EmbeddedFile {
        name: "stm32f405-fixture.mcu.toml".into(),
        data: mcu_text.into(),
        encoding: String::new(),
    });
    project.components.push(Component {
        id: 1,
        reference: "U1".into(),
        value: "STM32F405".into(),
        kind: "ic_mcu".into(),
        position: Point { x: 0.0, y: 0.0 },
        rotation: 0.0,
        pins: vec![],
        units: vec![],
        library_symbol: None,
        library_footprint: None,
        fields: vec![],
        sheet: 0,
        compliance: Default::default(),
        include_in_bom: true,
        include_in_placement: true,
        instance: Default::default(),
        part: None,
        prototype: Default::default(),
        sourcing: Default::default(),
    });
    project
}

#[test]
fn export_kinds_stay_stable_and_unique() -> Result<(), String> {
    export_kinds_are_stable_and_unique(&FirmwareTargetPlugin)
}

#[test]
fn unknown_kinds_are_refused() -> Result<(), String> {
    unknown_export_kinds_are_refused(&FirmwareTargetPlugin, &firmware_fixture_project())
}

#[test]
fn firmware_export_passes_contract() -> Result<(), String> {
    check_export_plugin(&FirmwareTargetPlugin, &firmware_fixture_project())
}
