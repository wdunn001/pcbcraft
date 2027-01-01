//! Stackup text export for fabrication (issue #652).
use pcbcraft_doc::{LayerRecord, Project};
use pcbcraft_io::stackup_text;

fn row(name: &str, kind: &str, thickness: f64) -> LayerRecord {
    LayerRecord {
        name: name.into(),
        kind: kind.into(),
        thickness,
        ..Default::default()
    }
}

#[test]
fn the_stackup_sheet_lists_the_new_rows_and_the_copper_they_cover() -> Result<(), String> {
    let mut p = Project::default();
    p.board.layer_records = vec![
        row("F.Mask", "soldermask", 0.02),
        row("F.Silk", "silkscreen", 0.015),
        row("F.Cu", "copper", 0.035),
        row("Flex adhesive", "adhesive", 0.025),
        row("Core", "core", 1.2),
        row("B.Cu", "copper", 0.035),
        row("Cover", "coverlay", 0.03),
        row("Stiffener", "stiffener", 0.5),
        row("B.Peel", "peelable_mask", 0.01),
        row("B.Paste", "paste", 0.01),
    ];
    p.validate()?;
    let text = stackup_text(&p)?;
    assert!(
        text.contains("Flex adhesive,adhesive,0.025,")
            && text.contains("Stiffener,stiffener,0.500,")
            && text.contains("B.Peel,peelable_mask,0.010,B.Cu"),
        "new rows appear on the sheet: {text}"
    );
    assert!(
        text.contains("F.Mask,soldermask,0.020,F.Cu")
            && text.contains("B.Paste,paste,0.010,B.Cu")
            && text.contains("F.Silk,silkscreen,0.015,F.Cu")
            && text.contains("Cover,coverlay,0.030,B.Cu"),
        "mask, paste and silk rows name the copper they sit on: {text}"
    );
    assert!(
        !text.contains("Core,core,1.200,F.") && !text.contains("Stiffener,stiffener,0.500,F."),
        "dielectric and stiffener rows leave ON_COPPER blank"
    );
    Ok(())
}

#[test]
fn the_fabrication_table_quotes_gerber_function_so_rows_match_the_header() -> Result<(), String> {
    let mut p = Project::default();
    p.board.layer_records = vec![
        row("F.Cu", "copper", 0.035),
        row("In1.Cu", "copper", 0.018),
        row("B.Cu", "copper", 0.035),
    ];
    p.validate()?;
    let text = stackup_text(&p)?;
    let table = text
        .split("Copper layers for fabrication:\n")
        .nth(1)
        .ok_or("missing copper fabrication table")?;
    let body = table.split("\n\n").next().ok_or("missing table body")?;
    for line in body.lines().skip(1) {
        if line.is_empty() {
            continue;
        }
        let fields = parse_csv_line(line);
        assert_eq!(
            fields.len(),
            4,
            "each row has four columns: {line:?} -> {fields:?}"
        );
        assert!(
            fields[3].starts_with("Copper,"),
            "gerber function is the fourth field: {fields:?}"
        );
    }
    assert!(text.contains("\"Copper,L1,Top\""));
    assert!(text.contains("\"Copper,L2,Inr,Signal\""));
    assert!(text.contains("\"Copper,L3,Bot\""));
    Ok(())
}

fn parse_csv_line(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    current.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                current.push(ch);
            }
        } else if ch == '"' {
            in_quotes = true;
        } else if ch == ',' {
            fields.push(std::mem::take(&mut current));
        } else {
            current.push(ch);
        }
    }
    fields.push(current);
    fields
}
