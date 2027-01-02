//! Embedded Samtec connector series catalog for the first library slice.
//!
//! # Rules
//! - Records are hand-entered from public manufacturer pages; no vendor CAD files ship in the repo.
//! - Listings represent a configurable series, not a fully built part number.
//! - Listing lifecycle is Unknown unless the series row cites a lifecycle phrase
//!   and a `lifecycle_source_url` web address.
//!
//! # Dependencies
//! - crates/library/data/connectors/catalog.toml
//! - crates/library/src/listing.rs
use crate::listing::{Category, Lifecycle, ListingSource, PartListing, lifecycle_from};
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

const CATALOG_TOML: &str = include_str!("../data/connectors/catalog.toml");

/// One connector family offered as a per-series configurator entry.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConnectorSeriesRecord {
    pub id: String,
    pub prefix: String,
    pub description: String,
    pub family: String,
    pub pitch_mm: f64,
    pub drawing_url: String,
    /// Lifecycle phrase when cited from a distributor or manufacturer page.
    #[serde(default)]
    pub lifecycle: String,
    /// Public page URL where the lifecycle phrase was read.
    #[serde(default)]
    pub lifecycle_source_url: String,
    /// ISO date when the lifecycle phrase was checked on that page.
    #[serde(default)]
    pub lifecycle_source_checked: String,
}

/// Samtec connector catalog embedded in the library crate.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConnectorCatalog {
    pub manufacturer: String,
    pub source_id: String,
    pub verify_note: String,
    pub permission_status: String,
    pub series: Vec<ConnectorSeriesRecord>,
}

fn lifecycle_source_is_web_address(source: &str) -> bool {
    if source.eq_ignore_ascii_case("n/a") {
        return false;
    }
    source.starts_with("http://") || source.starts_with("https://")
}

fn validate_series_lifecycle(series: &ConnectorSeriesRecord) -> Result<(), String> {
    if series.lifecycle.trim().is_empty() {
        return Ok(());
    }
    let source = series.lifecycle_source_url.trim();
    if source.is_empty() {
        return Err(format!(
            "connector series {} needs a lifecycle source url when lifecycle is set",
            series.id
        ));
    }
    if !lifecycle_source_is_web_address(source) {
        return Err(format!(
            "connector series {} lifecycle source must be a web address (http:// or https://)",
            series.id
        ));
    }
    Ok(())
}

fn validate_connector_catalog(catalog: &ConnectorCatalog) -> Result<(), String> {
    for series in &catalog.series {
        validate_series_lifecycle(series)?;
    }
    Ok(())
}

impl ConnectorCatalog {
    pub(crate) fn parse_connector_catalog_text(text: &str) -> Result<Self, String> {
        let catalog: ConnectorCatalog =
            toml::from_str(text).map_err(|e| format!("connector catalog parse error: {e}"))?;
        validate_connector_catalog(&catalog)?;
        Ok(catalog)
    }

    fn parse(text: &str) -> Result<Self, String> {
        Self::parse_connector_catalog_text(text)
    }

    /// Load the embedded first-slice catalog.
    pub fn embedded() -> Result<&'static Self, String> {
        static CACHE: OnceLock<Result<ConnectorCatalog, String>> = OnceLock::new();
        match CACHE.get_or_init(|| Self::parse(CATALOG_TOML)) {
            Ok(catalog) => Ok(catalog),
            Err(message) => Err(message.clone()),
        }
    }

    /// Library listings for each configurable series.
    pub fn listings() -> Result<Vec<PartListing>, String> {
        let catalog = Self::embedded()?;
        Ok(catalog
            .series
            .iter()
            .map(|series| listing_for_series(catalog, series))
            .collect())
    }

    /// Summary for `library.catalog` and MCP clients.
    pub fn summary_json() -> Result<serde_json::Value, String> {
        let catalog = Self::embedded()?;
        serde_json::to_value(catalog).map_err(|e| e.to_string())
    }
}

fn lifecycle_from_series(series: &ConnectorSeriesRecord) -> (Lifecycle, String) {
    let raw = series.lifecycle.trim();
    if raw.is_empty() {
        return (Lifecycle::Unknown, String::new());
    }
    (lifecycle_from(raw), raw.to_string())
}

fn listing_for_series(catalog: &ConnectorCatalog, series: &ConnectorSeriesRecord) -> PartListing {
    let description = join_description(&series.description, &catalog.verify_note);
    let (lifecycle, lifecycle_raw) = lifecycle_from_series(series);
    PartListing {
        source: ListingSource::Generated,
        source_id: catalog.source_id.clone(),
        source_ref: series.id.clone(),
        manufacturer: catalog.manufacturer.clone(),
        mpn: series.prefix.clone(),
        description,
        category: Category::Connector,
        source_category: "connector".into(),
        package_key: String::new(),
        package_text: format!("{} pitch", format_pitch(series.pitch_mm)),
        value: None,
        value_unit: None,
        tolerance_pct: None,
        rated_voltage_v: None,
        temp_min_c: None,
        temp_max_c: None,
        power_w: None,
        stock: None,
        stock_at: None,
        price_breaks: vec![],
        min_order_qty: None,
        order_multiple: None,
        packaging: None,
        lifecycle,
        lifecycle_raw,
        rohs: None,
        reach: None,
        halogen_free: None,
        moisture_level: None,
        datasheet_url: Some(series.drawing_url.clone()),
        symbol: None,
        footprint: None,
        model3d: None,
        attribution: None,
    }
}

fn join_description(body: &str, verify_note: &str) -> String {
    let body = body.trim();
    let note = verify_note.trim();
    match (body.is_empty(), note.is_empty()) {
        (true, true) => String::new(),
        (true, false) => note.to_string(),
        (false, true) => body.to_string(),
        (false, false) => format!("{body} {note}"),
    }
}

fn format_pitch(pitch_mm: f64) -> String {
    if pitch_mm > 0.0 && (pitch_mm - 2.54).abs() < f64::EPSILON {
        "0.100 in".into()
    } else if pitch_mm > 0.0 {
        format!("{pitch_mm} mm")
    } else {
        String::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::listing::PartFilter;

    #[test]
    fn embedded_catalog_lists_three_first_slice_series() -> Result<(), String> {
        let catalog = ConnectorCatalog::embedded()?;
        assert_eq!(catalog.manufacturer, "Samtec");
        assert_eq!(catalog.series.len(), 3);
        let prefixes: Vec<_> = catalog.series.iter().map(|s| s.prefix.as_str()).collect();
        assert!(prefixes.contains(&"TSW"));
        assert!(prefixes.contains(&"SSW"));
        assert!(prefixes.contains(&"BTH"));
        Ok(())
    }

    #[test]
    fn series_listings_match_samtec_text_search() -> Result<(), String> {
        let listings = ConnectorCatalog::listings()?;
        let filter = PartFilter {
            text: Some("samtec".into()),
            ..PartFilter::default()
        };
        let matched: Vec<_> = listings
            .iter()
            .filter(|listing| filter.matches(listing))
            .collect();
        assert_eq!(matched.len(), 3);
        Ok(())
    }

    #[test]
    fn connector_series_without_cited_lifecycle_lists_as_unknown() -> Result<(), String> {
        let catalog = ConnectorCatalog::embedded()?;
        let series = catalog
            .series
            .iter()
            .find(|s| s.id == "tsw")
            .ok_or_else(|| "embedded catalog should include tsw".to_string())?;
        assert!(
            series.lifecycle.is_empty(),
            "embedded series rows omit lifecycle until cited"
        );
        let listing = listing_for_series(catalog, series);
        assert_eq!(listing.lifecycle, Lifecycle::Unknown);
        assert!(listing.lifecycle_raw.is_empty());
        Ok(())
    }

    #[test]
    fn connector_series_lifecycle_follows_cited_catalog_data() {
        let catalog = ConnectorCatalog {
            manufacturer: "Example".into(),
            source_id: "example-connectors".into(),
            verify_note: String::new(),
            permission_status: "not_requested".into(),
            series: vec![ConnectorSeriesRecord {
                id: "demo".into(),
                prefix: "DEM".into(),
                description: "demo series".into(),
                family: "demo".into(),
                pitch_mm: 2.54,
                drawing_url: "https://example.test/drawing".into(),
                lifecycle: "Not recommended for new designs".into(),
                lifecycle_source_url: "https://example.test/lifecycle".into(),
                lifecycle_source_checked: String::new(),
            }],
        };
        let listing = listing_for_series(&catalog, &catalog.series[0]);
        assert_eq!(listing.lifecycle, Lifecycle::Nrnd);
        assert_eq!(listing.lifecycle_raw, "Not recommended for new designs");
    }

    #[test]
    fn connector_listings_expose_lifecycle_in_test() -> Result<(), String> {
        let listings = ConnectorCatalog::listings()?;
        assert_eq!(listings.len(), 3);
        for listing in &listings {
            assert_eq!(
                listing.lifecycle,
                Lifecycle::Unknown,
                "{} should not claim Active without a cited lifecycle",
                listing.source_ref
            );
            assert!(
                !matches!(listing.lifecycle, Lifecycle::Active),
                "{} must not be forced to Active",
                listing.source_ref
            );
        }
        Ok(())
    }

    #[test]
    fn a_series_with_lifecycle_records_its_source_url() -> Result<(), String> {
        let text = r#"
manufacturer = "Example"
source_id = "example-connectors"
verify_note = ""
permission_status = "not_requested"

[[series]]
id = "demo"
prefix = "DEM"
description = "demo"
family = "demo"
pitch_mm = 2.54
drawing_url = "https://example.test/drawing"
lifecycle = "Active"
lifecycle_source_url = "https://example.test/lifecycle"
lifecycle_source_checked = "2026-01-01"
"#;
        let catalog = ConnectorCatalog::parse_connector_catalog_text(text)?;
        let series = &catalog.series[0];
        assert_eq!(
            series.lifecycle_source_url,
            "https://example.test/lifecycle"
        );
        assert_eq!(series.lifecycle_source_checked, "2026-01-01");
        let listing = listing_for_series(&catalog, series);
        assert_eq!(listing.lifecycle, Lifecycle::Active);
        assert_eq!(listing.lifecycle_raw, "Active");
        Ok(())
    }

    #[test]
    fn a_series_with_lifecycle_and_no_source_is_rejected_or_lists_source_as_unknown()
    -> Result<(), String> {
        let text = r#"
manufacturer = "Example"
source_id = "example-connectors"
verify_note = ""
permission_status = "not_requested"

[[series]]
id = "demo"
prefix = "DEM"
description = "demo"
family = "demo"
pitch_mm = 2.54
drawing_url = "https://example.test/drawing"
lifecycle = "Obsolete"
"#;
        match ConnectorCatalog::parse_connector_catalog_text(text) {
            Ok(_) => {
                return Err("lifecycle without source url should be rejected".into());
            }
            Err(err) => {
                assert!(
                    err.contains("lifecycle source url"),
                    "unexpected error: {err}"
                );
            }
        }
        Ok(())
    }

    #[test]
    fn a_series_with_no_lifecycle_still_loads_and_lists_as_unknown() -> Result<(), String> {
        let text = r#"
manufacturer = "Example"
source_id = "example-connectors"
verify_note = ""
permission_status = "not_requested"

[[series]]
id = "demo"
prefix = "DEM"
description = "demo"
family = "demo"
pitch_mm = 2.54
drawing_url = "https://example.test/drawing"
"#;
        let catalog = ConnectorCatalog::parse_connector_catalog_text(text)?;
        let series = &catalog.series[0];
        assert!(series.lifecycle.trim().is_empty());
        assert!(series.lifecycle_source_url.trim().is_empty());
        let listing = listing_for_series(&catalog, series);
        assert_eq!(listing.lifecycle, Lifecycle::Unknown);
        assert!(listing.lifecycle_raw.is_empty());
        Ok(())
    }

    #[test]
    fn a_series_prefix_finds_one_configurable_entry() -> Result<(), String> {
        let listings = ConnectorCatalog::listings()?;
        let filter = PartFilter {
            text: Some("TSW".into()),
            ..PartFilter::default()
        };
        let matched: Vec<_> = listings
            .iter()
            .filter(|listing| filter.matches(listing))
            .collect();
        assert_eq!(matched.len(), 1);
        assert_eq!(matched[0].mpn, "TSW");
        assert_eq!(matched[0].source, ListingSource::Generated);
        Ok(())
    }
}
