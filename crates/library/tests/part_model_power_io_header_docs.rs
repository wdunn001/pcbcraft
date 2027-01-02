//! Regression checks for issue #3648: file header on `part_model_power_io` tests.

const SRC: &str = include_str!("part_model_power_io.rs");

fn normalize_module_doc(raw: &str) -> Result<String, String> {
    let mut lines = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("//!") {
            if !rest.trim().is_empty() {
                lines.push(rest.trim().to_string());
            }
        } else if !trimmed.is_empty() {
            break;
        }
    }
    Ok(lines.join(" "))
}

#[test]
fn header_documents_input_output_ground_and_no_connection_coverage() -> Result<(), String> {
    let doc = normalize_module_doc(SRC)?;
    let lower = doc.to_ascii_lowercase();
    if !lower.contains("input or output") {
        return Err("header must mention input or output links".into());
    }
    if !lower.contains("ground") {
        return Err("header must mention ground links".into());
    }
    if !lower.contains("no-connection") {
        return Err("header must mention no-connection links".into());
    }
    if !lower.contains("on their own") || !lower.contains("power link") {
        return Err(
            "header must say ground and no-connection are covered alone and with a power link"
                .into(),
        );
    }
    Ok(())
}
