//! The part services that publish symbol, footprint and 3D files and do not let
//! an app fetch them. The app opens a service's search page for the person and
//! imports the archive they download (`part_archive.rs`).
//!
//! # Rules
//! - Nothing here contacts a service. A search address is only handed to the
//!   person's browser, on their request.
//! - A service is listed here because its terms forbid automated access or it
//!   publishes no interface for its drawings. Servers the person runs
//!   themselves are `sources.rs` `PartSource` plugins, not rows here.
//!
//! # Dependencies
//! - crates/library/src/part_archive.rs
//! - crates/library/src/sources.rs
//! - crates/library/src/snapmagic.rs
//! - crates/library/src/lcsc_drawings.rs (LCSC catalogue drawings)
//!
//! # Do not
//! - Add a fetch of any address in this table.

use crate::snapmagic;

/// Longest part number put into a search address.
const MAX_PART_NUMBER_BYTES: usize = 128;

/// One service the person downloads from by hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PartService {
    /// Short stable identifier, stored in import notices.
    pub id: &'static str,
    /// The service's own name.
    pub name: &'static str,
    /// True when the service offers the part as an archive `part_archive.rs` reads.
    pub archive: bool,
    /// Search page address up to the query text.
    search_prefix: &'static str,
}

/// Every download-by-hand service, in the order they are offered.
pub const PART_SERVICES: [PartService; 4] = [
    PartService {
        id: "component-search-engine",
        name: "Component Search Engine",
        archive: true,
        search_prefix: "https://componentsearchengine.com/search?term=",
    },
    PartService {
        id: snapmagic::ID,
        name: snapmagic::NAME,
        archive: true,
        search_prefix: snapmagic::SEARCH_PREFIX,
    },
    PartService {
        id: "ultra-librarian",
        name: "Ultra Librarian",
        archive: true,
        search_prefix: "https://app.ultralibrarian.com/search?queryText=",
    },
    PartService {
        id: "lcsc",
        name: "LCSC",
        archive: false,
        search_prefix: "https://www.lcsc.com/search?q=",
    },
];

/// The service with this identifier.
pub fn part_service(id: &str) -> Option<&'static PartService> {
    PART_SERVICES.iter().find(|s| s.id == id)
}

impl PartService {
    /// The address of this service's search for `part_number`, or `None` when
    /// there is nothing usable to search for.
    ///
    /// # Rules
    /// - Every byte outside letters, digits, `-`, `.`, `_` and `~` is percent encoded.
    pub fn search_url(&self, part_number: &str) -> Option<String> {
        let text = part_number.trim();
        if text.is_empty()
            || text.len() > MAX_PART_NUMBER_BYTES
            || text.chars().any(char::is_control)
        {
            return None;
        }
        let mut url = String::from(self.search_prefix);
        for byte in text.bytes() {
            if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
                url.push(char::from(byte));
            } else {
                url.push_str(&format!("%{byte:02X}"));
            }
        }
        Some(url)
    }
}
