//! Lifecycle on built-in part library listings.
use pcbcraft_library::listing::Lifecycle;
use pcbcraft_library::{library_listings, load_builtin, parse_part_file};

#[test]
fn builtin_library_listings_leave_lifecycle_unknown_without_a_cited_field() -> Result<(), String> {
    let rows = library_listings()?;
    assert!(!rows.is_empty(), "built-in catalog should list parts");
    for row in rows {
        assert_eq!(
            row.lifecycle,
            Lifecycle::Unknown,
            "{} should not claim a lifecycle without a cited source",
            row.source_ref
        );
        assert!(
            row.lifecycle_raw.is_empty(),
            "{} lifecycle_raw should stay empty",
            row.source_ref
        );
    }
    Ok(())
}

#[test]
fn lifecycle_without_source_url_is_refused() -> Result<(), String> {
    let mut text = include_str!("../data/parts/cp2102n.toml").to_string();
    text = text.replace(
        "dock_category = \"ic_logic\"",
        "dock_category = \"ic_logic\"\nlifecycle = \"Not recommended for new designs\"",
    );
    let err = parse_part_file(&text)
        .err()
        .ok_or("expected lifecycle without a source url to be refused")?;
    assert!(
        err.contains("lifecycle source url"),
        "unexpected error: {err}"
    );
    Ok(())
}

#[test]
fn lifecycle_with_source_url_is_accepted() -> Result<(), String> {
    let mut text = include_str!("../data/parts/cp2102n.toml").to_string();
    text = text.replace(
        "dock_category = \"ic_logic\"",
        "dock_category = \"ic_logic\"\nlifecycle = \"Not recommended for new designs\"\n\
         lifecycle_source_url = \"https://example.com/cp2102n-lifecycle\"",
    );
    let file = parse_part_file(&text)?;
    assert_eq!(
        file.part.lifecycle, "Not recommended for new designs",
        "optional lifecycle field parses under [part]"
    );
    assert_eq!(
        file.part.lifecycle_source_url, "https://example.com/cp2102n-lifecycle",
        "lifecycle source url parses under [part]"
    );
    let baseline = load_builtin("cp2102n")?;
    assert!(
        baseline.part.lifecycle.is_empty(),
        "embedded parts omit lifecycle until cited"
    );
    assert!(
        baseline.part.lifecycle_source_url.is_empty(),
        "embedded parts omit lifecycle source url until cited"
    );
    Ok(())
}

#[test]
fn neither_lifecycle_nor_source_loads_as_unknown() -> Result<(), String> {
    let file = load_builtin("cp2102n")?;
    assert!(file.part.lifecycle.trim().is_empty());
    assert!(file.part.lifecycle_source_url.trim().is_empty());
    let row = library_listings()?
        .into_iter()
        .find(|r| r.source_ref == "cp2102n")
        .ok_or("cp2102n should appear in library listings")?;
    assert_eq!(row.lifecycle, Lifecycle::Unknown);
    assert!(row.lifecycle_raw.is_empty());
    Ok(())
}
