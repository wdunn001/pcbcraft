//! Built-in rows from `library_listings` name a symbol and footprint for placement.
use pcbcraft_library::listing::{ListingSource, package_key};
use pcbcraft_library::{
    DropInPart, drop_in_check, generate_builtin_from_listing, library_listings, load_builtin,
};

#[test]
fn every_builtin_library_listing_names_symbol_footprint_and_package() -> Result<(), String> {
    for listing in library_listings()? {
        assert_eq!(listing.source, ListingSource::Generated);
        assert_eq!(listing.source_id, "builtin-part");
        assert!(
            !listing.package_key.is_empty(),
            "{} has no default package",
            listing.source_ref
        );
        let sym = listing
            .symbol
            .as_deref()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| format!("{} has no symbol name", listing.source_ref))?;
        let fp = listing
            .footprint
            .as_deref()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| format!("{} has no footprint name", listing.source_ref))?;
        let generated = generate_builtin_from_listing(&listing)?;
        assert_eq!(generated.symbol.name, sym);
        assert_eq!(generated.footprint.name, fp);
        load_builtin(&listing.source_ref)?;
    }
    Ok(())
}

#[test]
fn every_builtin_library_listing_uses_a_canonical_package_key() -> Result<(), String> {
    for listing in library_listings()? {
        if listing.package_key.is_empty() {
            continue;
        }
        let file = load_builtin(&listing.source_ref)?;
        let default = file
            .package
            .first()
            .ok_or_else(|| format!("{} has no package", listing.source_ref))?;
        let canonical = package_key(&default.label).key;
        assert_eq!(
            listing.package_key, canonical,
            "{}: package_key should match default label {}",
            listing.source_ref, default.label
        );
    }
    Ok(())
}

#[test]
fn a_builtin_listing_passes_drop_in_footprint_check_against_a_canonical_package_key()
-> Result<(), String> {
    let listing = library_listings()?
        .into_iter()
        .find(|l| l.source_ref == "attiny85")
        .ok_or("attiny85 listing missing")?;
    let generated = generate_builtin_from_listing(&listing)?;
    let incumbent =
        DropInPart::from_listing(&listing).with_geometry(&generated.symbol, &generated.footprint);
    let mut candidate = incumbent.clone();
    candidate.package_key = package_key("PDIP-8").key;
    let report = drop_in_check(&incumbent, &candidate)?;
    let footprint = report
        .findings
        .iter()
        .find(|f| f.code == "footprint")
        .ok_or("footprint finding missing")?;
    assert!(
        footprint.pass,
        "expected matching canonical keys, got: {}",
        footprint.message
    );
    Ok(())
}
