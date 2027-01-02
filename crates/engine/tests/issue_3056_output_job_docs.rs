//! Issue #3056: output job docs state where directly rendered Gerber layers are written.

const MCP_MD: &str = include_str!("../../../docs/mcp.md");
const COMMANDS_REFERENCE: &str = include_str!("../../../docs/guide/en/reference/commands.md");

fn fabrication_output_jobs_section() -> Result<&'static str, String> {
    let marker = "## Fabrication and output jobs";
    let start = MCP_MD
        .find(marker)
        .ok_or_else(|| "docs/mcp.md has no Fabrication and output jobs section".to_string())?;
    let after = &MCP_MD[start + marker.len()..];
    let end = after.find("\n## ").unwrap_or(after.len());
    Ok(&after[..end])
}

fn output_job_run_command_row() -> Result<&'static str, String> {
    COMMANDS_REFERENCE
        .lines()
        .find(|line| line.contains("`output_job.run`"))
        .ok_or_else(|| "commands.md has no output_job.run row".to_string())
}

fn assert_default_gerber_write_location(label: &str, text: &str) -> Result<(), String> {
    if !text.contains("Directly rendered Gerber") {
        return Err(format!(
            "{label} must say directly rendered Gerber layers are written somewhere"
        ));
    }
    if !(text.contains("root of that output folder") || text.contains("at the folder root")) {
        return Err(format!(
            "{label} must say Gerber layers go at the root of the output folder in the normal case"
        ));
    }
    Ok(())
}

fn assert_gerber_subfolder_when_linked_record(label: &str, text: &str) -> Result<(), String> {
    if !text.contains("`gerber/`") {
        return Err(format!("{label} must name the gerber/ folder path"));
    }
    if !(text.contains("linked artifact record for another export kind")
        || text.contains("linked record of another kind"))
    {
        return Err(format!(
            "{label} must say another kind of linked record can own the gerber/ path"
        ));
    }
    if !(text.contains("under `gerber/`") || text.contains("go under `gerber/`")) {
        return Err(format!(
            "{label} must say layers are written under gerber/ when that record is present"
        ));
    }
    Ok(())
}

#[test]
fn output_job_docs_state_default_gerber_write_location() -> Result<(), String> {
    let mcp = fabrication_output_jobs_section()?;
    assert_default_gerber_write_location("docs/mcp.md fabrication section", mcp)?;
    let row = output_job_run_command_row()?;
    assert_default_gerber_write_location(
        "docs/guide/en/reference/commands.md output_job.run row",
        row,
    )
}

#[test]
fn output_job_docs_state_gerber_subfolder_when_linked_record_uses_gerber_path() -> Result<(), String>
{
    let mcp = fabrication_output_jobs_section()?;
    assert_gerber_subfolder_when_linked_record("docs/mcp.md fabrication section", mcp)?;
    let row = output_job_run_command_row()?;
    assert_gerber_subfolder_when_linked_record(
        "docs/guide/en/reference/commands.md output_job.run row",
        row,
    )
}
