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
fn a_cited_lifecycle_on_part_data_is_stored_in_the_parsed_file() -> Result<(), String> {
    let mut text = include_str!("../data/parts/cp2102n.toml").to_string();
    text = text.replace(
        "dock_category = \"ic_logic\"",
        "dock_category = \"ic_logic\"\nlifecycle = \"Not recommended for new designs\"",
    );
    let file = parse_part_file(&text)?;
    assert_eq!(
        file.part.lifecycle, "Not recommended for new designs",
        "optional lifecycle field parses under [part]"
    );
    let baseline = load_builtin("cp2102n")?;
    assert!(
        baseline.part.lifecycle.is_empty(),
        "embedded parts omit lifecycle until cited"
    );
    Ok(())
}
