//! Integration tests for part-model terminals that link power with input or output,
//! ground, or no-connection properties.
//!
//! Ground and no-connection links are covered on their own and together with a power link
//! on the same terminal.
use pcbcraft_library::part_model::read_part_model;

type Boxed = Box<dyn std::error::Error>;

const PROPS: &str = r#"
  <Properties><ID>supply</ID><Power><DC/></Power></Properties>
  <Properties><ID>in</ID><Direction><Input/></Direction></Properties>
  <Properties><ID>out</ID><Direction><Output/></Direction></Properties>
  <Properties><ID>ground</ID><Ground/></Properties>
  <Properties><ID>nc</ID><NoDieConnection/></Properties>
"#;

fn part_model(electrical_maps: &str, terminals: &str) -> String {
    format!(
        r#"<?xml version="1.0"?>
<PartModel>
  <ManufacturerPartNumbers><OrderablePartNumber><PartNumber>T</PartNumber></OrderablePartNumber></ManufacturerPartNumbers>
  <Properties-Array>{PROPS}</Properties-Array>
  {electrical_maps}
  <PackageTerminalMap>{terminals}</PackageTerminalMap>
</PartModel>"#
    )
}

fn pin_kind(xml: &str, number: &str) -> Result<String, Boxed> {
    let part = read_part_model(xml)?;
    let pin = part
        .symbols
        .first()
        .ok_or("no symbol")?
        .pins
        .iter()
        .find(|p| p.number == number)
        .ok_or("pin missing")?;
    Ok(pin.electrical_type.clone())
}

#[test]
fn power_and_input_link_imports_as_unspecified() -> Result<(), Boxed> {
    let xml = part_model(
        r#"<ElectricalMap><Terminal><TerminalMapID>t1</TerminalMapID></Terminal><PropertyID>supply</PropertyID></ElectricalMap>
           <ElectricalMap><Terminal><TerminalMapID>t1</TerminalMapID></Terminal><PropertyID>in</PropertyID></ElectricalMap>"#,
        r#"<TerminalMap><ID>t1</ID><TerminalName>P</TerminalName><TerminalNumber>1</TerminalNumber></TerminalMap>"#,
    );
    assert_eq!(pin_kind(&xml, "1")?, "unspecified");
    Ok(())
}

#[test]
fn power_and_output_link_imports_as_unspecified_either_order() -> Result<(), Boxed> {
    let maps_ab = r#"<ElectricalMap><Terminal><TerminalMapID>t1</TerminalMapID></Terminal><PropertyID>supply</PropertyID></ElectricalMap>
        <ElectricalMap><Terminal><TerminalMapID>t1</TerminalMapID></Terminal><PropertyID>out</PropertyID></ElectricalMap>"#;
    let maps_ba = r#"<ElectricalMap><Terminal><TerminalMapID>t1</TerminalMapID></Terminal><PropertyID>out</PropertyID></ElectricalMap>
        <ElectricalMap><Terminal><TerminalMapID>t1</TerminalMapID></Terminal><PropertyID>supply</PropertyID></ElectricalMap>"#;
    let terminals = r#"<TerminalMap><ID>t1</ID><TerminalName>P</TerminalName><TerminalNumber>1</TerminalNumber></TerminalMap>"#;
    assert_eq!(
        pin_kind(&part_model(maps_ab, terminals), "1")?,
        "unspecified"
    );
    assert_eq!(
        pin_kind(&part_model(maps_ba, terminals), "1")?,
        "unspecified"
    );
    Ok(())
}

#[test]
fn import_notes_say_pin_type_left_unspecified() -> Result<(), Boxed> {
    let xml = part_model(
        r#"<ElectricalMap><Terminal><TerminalMapID>t1</TerminalMapID></Terminal><PropertyID>supply</PropertyID><PropertyID>in</PropertyID></ElectricalMap>"#,
        r#"<TerminalMap><ID>t1</ID><TerminalName>P</TerminalName><TerminalNumber>1</TerminalNumber></TerminalMap>"#,
    );
    let part = read_part_model(&xml)?;
    assert!(
        part.missing
            .iter()
            .any(|m| m.contains("Their type is unspecified")),
        "{:?}",
        part.missing
    );
    Ok(())
}

#[test]
fn ground_and_no_connection_pins_keep_current_types() -> Result<(), Boxed> {
    let ground = part_model(
        r#"<ElectricalMap><Terminal><TerminalMapID>tg</TerminalMapID></Terminal><PropertyID>ground</PropertyID></ElectricalMap>"#,
        r#"<TerminalMap><ID>tg</ID><TerminalName>G</TerminalName><TerminalNumber>1</TerminalNumber></TerminalMap>"#,
    );
    assert_eq!(pin_kind(&ground, "1")?, "power_in");
    let nc = part_model(
        r#"<ElectricalMap><Terminal><TerminalMapID>tn</TerminalMapID></Terminal><PropertyID>nc</PropertyID></ElectricalMap>"#,
        r#"<TerminalMap><ID>tn</ID><TerminalName>N</TerminalName><TerminalNumber>2</TerminalNumber></TerminalMap>"#,
    );
    assert_eq!(pin_kind(&nc, "2")?, "no_connect");
    Ok(())
}

#[test]
fn terminal_with_power_and_ground_links_imports_as_power_in() -> Result<(), Boxed> {
    let xml = part_model(
        r#"<ElectricalMap><Terminal><TerminalMapID>tg</TerminalMapID></Terminal><PropertyID>supply</PropertyID></ElectricalMap>
           <ElectricalMap><Terminal><TerminalMapID>tg</TerminalMapID></Terminal><PropertyID>ground</PropertyID></ElectricalMap>"#,
        r#"<TerminalMap><ID>tg</ID><TerminalName>G</TerminalName><TerminalNumber>1</TerminalNumber></TerminalMap>"#,
    );
    assert_eq!(pin_kind(&xml, "1")?, "power_in");
    Ok(())
}

#[test]
fn terminal_with_power_and_no_connect_links_imports_as_no_connect() -> Result<(), Boxed> {
    let xml = part_model(
        r#"<ElectricalMap><Terminal><TerminalMapID>tn</TerminalMapID></Terminal><PropertyID>supply</PropertyID></ElectricalMap>
           <ElectricalMap><Terminal><TerminalMapID>tn</TerminalMapID></Terminal><PropertyID>nc</PropertyID></ElectricalMap>"#,
        r#"<TerminalMap><ID>tn</ID><TerminalName>N</TerminalName><TerminalNumber>2</TerminalNumber></TerminalMap>"#,
    );
    assert_eq!(pin_kind(&xml, "2")?, "no_connect");
    Ok(())
}
