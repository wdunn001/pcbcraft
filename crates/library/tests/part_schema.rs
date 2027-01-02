//! `SCHEMA.md` documents the built-in part file fields authors must follow.

const PART_SCHEMA: &str = include_str!("../data/parts/SCHEMA.md");

fn part_section() -> Result<&'static str, String> {
    let start = PART_SCHEMA
        .find("## Part\n")
        .ok_or_else(|| "SCHEMA.md should have a Part section".to_string())?;
    let rest = &PART_SCHEMA[start..];
    let end = rest[1..].find("\n## ").map(|i| i + 1).unwrap_or(rest.len());
    Ok(&rest[..end])
}

#[test]
fn part_schema_lists_lifecycle_as_optional() -> Result<(), String> {
    let section = part_section()?;
    assert!(
        section.contains("optional `lifecycle`"),
        "the [part] entry should list lifecycle as optional"
    );
    Ok(())
}

#[test]
fn part_schema_lifecycle_requires_maker_or_distributor_citation() -> Result<(), String> {
    let section = part_section()?;
    assert!(
        section.contains("maker or distributor"),
        "lifecycle should be cited from a maker or distributor page"
    );
    assert!(
        section.contains("lifecycle_source_url"),
        "lifecycle should name the lifecycle_source_url field"
    );
    Ok(())
}

#[test]
fn part_schema_omitted_lifecycle_documents_unknown_display() -> Result<(), String> {
    let section = part_section()?;
    assert!(
        section.contains("when `lifecycle` is omitted"),
        "SCHEMA.md should say what happens when lifecycle is omitted"
    );
    assert!(
        section.contains("Unknown"),
        "omitted lifecycle should document Unknown display"
    );
    Ok(())
}
