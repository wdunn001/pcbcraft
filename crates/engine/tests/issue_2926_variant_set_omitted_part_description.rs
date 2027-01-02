//! Issue #2926: `variant.set_omitted_part` command description documents per-field clearing.

const COMMANDS_REFERENCE: &str = include_str!("../../../docs/guide/en/reference/commands.md");

fn command_description() -> Result<&'static str, String> {
    pcbcraft_engine::commands()
        .into_iter()
        .find(|spec| spec.id == "variant.set_omitted_part")
        .map(|spec| spec.description)
        .ok_or_else(|| "variant.set_omitted_part is not registered".into())
}

fn reference_row_description() -> Result<&'static str, String> {
    let row = COMMANDS_REFERENCE
        .lines()
        .find(|line| line.contains("`variant.set_omitted_part`"))
        .ok_or_else(|| "commands.md has no variant.set_omitted_part row".to_string())?;
    let parts: Vec<&str> = row.split('|').collect();
    if parts.len() < 4 {
        return Err(format!(
            "variant.set_omitted_part row should be a table line with description: {row}"
        ));
    }
    Ok(parts[2].trim())
}

#[test]
fn omitted_field_left_unchanged_is_in_command_description() -> Result<(), String> {
    let description = command_description()?;
    if !description.contains("omitted field is left unchanged") {
        return Err(format!(
            "description must say an omitted field is left unchanged: {description}"
        ));
    }
    Ok(())
}

#[test]
fn null_or_blank_clears_single_field_is_in_command_description() -> Result<(), String> {
    let description = command_description()?;
    if !description.contains("null or a blank string clears that field") {
        return Err(format!(
            "description must say null or a blank string clears that field: {description}"
        ));
    }
    Ok(())
}

#[test]
fn record_removed_when_no_field_has_value_still_in_command_description() -> Result<(), String> {
    let description = command_description()?;
    if !description.contains("removes the record when no field has a value") {
        return Err(format!(
            "description must say the record is removed when no field has a value: {description}"
        ));
    }
    Ok(())
}

#[test]
fn generated_reference_matches_variant_set_omitted_part_description() -> Result<(), String> {
    let engine = command_description()?;
    let reference = reference_row_description()?;
    if engine != reference {
        return Err(format!(
            "commands.md description must match the engine registration:\nengine: {engine}\nreference: {reference}"
        ));
    }
    Ok(())
}
