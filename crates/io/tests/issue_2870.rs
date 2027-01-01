//! Regression checks for issue #2870: waveform CSV module rules document line endings.

const SRC: &str = include_str!("../src/wave_csv.rs");

fn module_rules_section() -> Result<&'static str, String> {
    let start = SRC
        .find("# Rules")
        .ok_or("wave_csv.rs module header is missing # Rules")?;
    let end = SRC
        .find("# Dependencies")
        .ok_or("wave_csv.rs module header is missing # Dependencies")?;
    if end <= start {
        return Err("# Dependencies must follow # Rules in the module header".into());
    }
    Ok(&SRC[start..end])
}

#[test]
fn module_rules_document_writer_uses_lf() -> Result<(), String> {
    let rules = module_rules_section()?;
    if !rules.contains("writer ends each line with LF") {
        return Err("module rules must say the writer ends each line with LF".into());
    }
    Ok(())
}

#[test]
fn module_rules_document_reader_accepts_lf_crlf_and_cr() -> Result<(), String> {
    let rules = module_rules_section()?;
    if !rules.contains("LF, CRLF and lone CR") {
        return Err(
            "module rules must say the reader accepts LF, CRLF and lone CR outside quotes".into(),
        );
    }
    if rules.contains("Lines end with LF. A reader") {
        return Err("module rules must not imply the reader only accepts LF".into());
    }
    Ok(())
}

#[test]
fn module_rules_document_quoted_cells_keep_internal_line_breaks() -> Result<(), String> {
    let rules = module_rules_section()?;
    if !rules.contains("inside a quoted cell stay part of that cell") {
        return Err(
            "module rules must say line breaks inside a quoted cell stay in the cell".into(),
        );
    }
    Ok(())
}
