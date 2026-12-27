use pcbcraft_doc::{Component, Net, Pin, Project};
use pcbcraft_geom::Point;
use pcbcraft_plugin::{load_export_template, render_pin_map};
use std::path::PathBuf;

fn project_with_one_pin(net_name: &str, reference: &str, pin: &str) -> Result<Project, String> {
    let mut p = Project::default();
    p.nets.push(Net {
        id: 1,
        name: net_name.into(),
        ..Default::default()
    });
    p.components.push(Component {
        sheet: 0,
        id: 10,
        reference: reference.into(),
        value: "1k".into(),
        kind: "resistor".into(),
        position: Point::new(0.0, 0.0),
        rotation: 0.0,
        pins: vec![Pin {
            number: pin.into(),
            name: String::new(),
            offset: Point::new(0.0, 0.0),
            net: Some(1),
            electrical_type: "passive".into(),
            direction: None,
            unit: 1,
            appearances: Default::default(),
        }],
        units: vec![],
        library_symbol: None,
        library_footprint: None,
        fields: vec![],
        compliance: Default::default(),
        include_in_bom: true,
        include_in_placement: true,
        instance: Default::default(),
        part: None,
        prototype: Default::default(),
        sourcing: Default::default(),
    });
    p.validate().map_err(|e| e.to_string())?;
    Ok(p)
}

fn parse_csv_fields(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    current.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                current.push(c);
            }
        } else if c == ',' {
            fields.push(current.clone());
            current.clear();
        } else if c == '"' {
            in_quotes = true;
        } else {
            current.push(c);
        }
    }
    fields.push(current);
    fields
}

#[test]
fn a_net_name_that_contains_a_placeholder_token_is_not_expanded_again() -> Result<(), String> {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/placeholder-net");
    let template = load_export_template(&fixtures.join("templates/row.toml"))?;
    let p = project_with_one_pin("SIG-{reference}-end", "R1", "1")?;
    let text = render_pin_map(&p, &template)?;
    assert_eq!(text, "SIG-{reference}-end,R1,1\n");
    Ok(())
}

#[test]
fn csv_escape_keeps_three_columns_when_names_hold_commas_quotes_or_newlines() -> Result<(), String>
{
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/csv-escape");
    let template = load_export_template(&fixtures.join("templates/row.toml"))?;
    let p = project_with_one_pin("A,B", "R\"1", "2\n3")?;
    let text = render_pin_map(&p, &template)?;
    const EXPECTED: &str = "\"A,B\",\"R\"\"1\",\"2\n3\"\n";
    assert_eq!(text, EXPECTED);
    let fields = parse_csv_fields(text.trim_end());
    assert_eq!(fields.len(), 3);
    assert_eq!(fields[0], "A,B");
    assert_eq!(fields[1], "R\"1");
    assert_eq!(fields[2], "2\n3");
    Ok(())
}

#[test]
fn a_row_with_literal_braces_around_a_placeholder_substitutes_only_the_placeholder()
-> Result<(), String> {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/literal-braces");
    let template = load_export_template(&fixtures.join("templates/row.toml"))?;
    let p = project_with_one_pin("GND", "R1", "1")?;
    let text = render_pin_map(&p, &template)?;
    assert_eq!(text, "{\"net\":\"GND\"}\n");
    Ok(())
}

#[test]
fn csv_escape_quotes_a_value_that_contains_a_carriage_return() -> Result<(), String> {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/csv-escape");
    let template = load_export_template(&fixtures.join("templates/row.toml"))?;
    let p = project_with_one_pin("line\rcarriage", "R1", "1")?;
    let text = render_pin_map(&p, &template)?;
    assert_eq!(text, "\"line\rcarriage\",R1,1\n");
    let fields = parse_csv_fields(text.trim_end());
    assert_eq!(fields.len(), 3);
    assert_eq!(fields[0], "line\rcarriage");
    Ok(())
}

#[test]
fn tsv_escape_quotes_a_net_name_that_contains_a_tab() -> Result<(), String> {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tsv-escape");
    let template = load_export_template(&fixtures.join("templates/row.toml"))?;
    let p = project_with_one_pin("N\tET", "R1", "1")?;
    let text = render_pin_map(&p, &template)?;
    assert_eq!(text, "\"N\tET\"\tR1\t1\n");
    Ok(())
}
