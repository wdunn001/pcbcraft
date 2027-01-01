//! LCSC catalogue drawings: link to the product page, preview a download, import by hand.
//!
//! # Rules
//! - Nothing here opens a network connection. Live stock search is `lcsc.rs`.
//! - Drawings are not in the documented Open API; the person downloads them on the site.
//! - Automated download is not used; see `documented_terms_url` on the tracking issue.
//!
//! # Dependencies
//! - crates/library/src/part_services.rs
//! - crates/library/src/part_archive.rs
//!
//! # Do not
//! - Call undocumented converter endpoints or fetch archive bytes from a host.

use crate::part_archive::read_part_archive;
use crate::part_services::{PartService, part_service};

/// Where the assembly-house catalogue terms are published (section VII covers automation).
pub const DOCUMENTED_TERMS_URL: &str = "https://easyeda.com/legal";

/// Documented LCSC partner interface (product data only, no drawings).
pub const DOCUMENTED_INTERFACE_URL: &str = "https://www.lcsc.com/docs/openapi/index.html";

/// Stable id stored on `library.import_part_archive` for this service.
pub const SERVICE_ID: &str = "lcsc";

/// Short reminder kept with imported definitions.
const LICENCE_LINE: &str =
    "Check the catalogue terms before sharing symbol or footprint files from the site.";

/// What a hand-imported archive would add, before the person confirms.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LcscImportPreview {
    /// Symbol names that read cleanly from the archive.
    pub symbols: Vec<String>,
    /// Footprint names that read cleanly from the archive.
    pub footprints: Vec<String>,
    /// Notice to store on the project library after import.
    pub notice: String,
    /// Licence line shown beside the preview.
    pub licence: String,
}

/// The LCSC row in the part-services table.
pub fn service() -> Option<&'static PartService> {
    part_service(SERVICE_ID)
}

/// Link recorded on the issue for terms review.
pub fn documented_terms_url() -> &'static str {
    DOCUMENTED_TERMS_URL
}

/// Link recorded on the issue for the documented interface.
pub fn documented_interface_url() -> &'static str {
    DOCUMENTED_INTERFACE_URL
}

/// Product page link when the placing dialog row came from the LCSC catalogue.
pub fn catalogue_page_for_row(
    source_name: &str,
    product_code: &str,
    product_url: &str,
) -> Option<String> {
    let from_lcsc = service().is_some_and(|s| source_name == s.name);
    if !from_lcsc {
        return None;
    }
    catalogue_page(product_code, product_url)
}

/// Product page link from a search row: prefer the URL the API gave, else build from the code.
pub fn catalogue_page(product_code: &str, product_url: &str) -> Option<String> {
    let url = product_url.trim();
    if url.starts_with("https://www.lcsc.com/product-detail/") && url.len() <= 512 {
        return Some(url.to_owned());
    }
    product_page_url(product_code)
}

/// Catalogue product page for an LCSC product code such as `C25905`.
///
/// # Rules
/// - Codes are trimmed ASCII letters and digits up to 32 bytes.
pub fn product_page_url(product_code: &str) -> Option<String> {
    let code = product_code.trim();
    if code.is_empty() || code.len() > 32 {
        return None;
    }
    if !code.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return None;
    }
    Some(format!("https://www.lcsc.com/product-detail/{code}.html"))
}

/// Default notice for an archive the person downloaded from LCSC.
pub fn default_import_notice(part_number: &str) -> String {
    let part: String = part_number
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(128)
        .collect();
    let part = if part.is_empty() { "the part" } else { &part };
    format!("{part}: downloaded by hand from LCSC. {LICENCE_LINE}")
}

/// Read an archive from disk bytes and name what would import, without writing the library.
///
/// # Rules
/// - Fails the same way as `read_part_archive` when nothing usable is inside.
pub fn preview_import(part_number: &str, bytes: &[u8]) -> Result<LcscImportPreview, String> {
    let found = read_part_archive(bytes)?;
    Ok(LcscImportPreview {
        symbols: found.symbols.into_iter().map(|s| s.name).collect(),
        footprints: found.footprints.into_iter().map(|f| f.name).collect(),
        notice: default_import_notice(part_number),
        licence: LICENCE_LINE.to_owned(),
    })
}
