//! Puts the cards of the Library tab in the order the library crate ranks one
//! search: exact part number, then package, then name. The same part from two
//! shop sources appears once, except a saved part record is never merged with
//! shop cards; a shop card with the same part number may stay listed beside it.
//!
//! # Rules
//! - An empty search keeps the list as it is; ranking starts when the person types.
//! - Cards are never changed, only reordered or dropped as repeats.
//! - No file access, no network, no drawing here; the cards were already read.
//!
//! # Dependencies
//! - crates/library/src/listing_search.rs
//! - crates/library/src/listing.rs
//! - crates/ui-egui/src/library_dock.rs
use pcbcraft_library::listing::{ListingSource, listing_from_result, package_key};
use pcbcraft_library::listing_search::{Found, merge};
use pcbcraft_library::sources::PartResult;
use std::collections::BTreeMap;

/// What a card knows about its part, for ranking.
pub(crate) struct CardFacts<'a> {
    pub(crate) source: ListingSource,
    pub(crate) source_id: &'a str,
    pub(crate) source_ref: &'a str,
    pub(crate) mpn: &'a str,
    pub(crate) manufacturer: &'a str,
    pub(crate) description: &'a str,
    pub(crate) package: &'a str,
}

/// The ranking record for one card.
pub(crate) fn found_for(facts: &CardFacts<'_>, result: Option<&PartResult>) -> Found {
    let blank;
    let part = match result {
        Some(p) => p,
        None => {
            blank = PartResult {
                source: facts.source_id.to_owned(),
                mpn: facts.mpn.to_owned(),
                manufacturer: facts.manufacturer.to_owned(),
                description: facts.description.to_owned(),
                kind: String::new(),
                distributor: String::new(),
                sku: facts.source_ref.to_owned(),
                stock: 0,
                price_breaks: Vec::new(),
                lifecycle: String::new(),
                datasheet_url: String::new(),
                product_url: String::new(),
                retrieved_at: 0,
                package: String::new(),
            };
            &blank
        }
    };
    let mut listing = listing_from_result(part, &BTreeMap::new());
    listing.source = facts.source;
    listing.source_id = facts.source_id.to_owned();
    listing.source_ref = facts.source_ref.to_owned();
    if !facts.package.is_empty() {
        let package = package_key(facts.package);
        listing.package_key = package.key;
        listing.package_text = package.text;
    }
    // A card says nothing about stock unless it came from a shop.
    if facts.source != ListingSource::Distributor {
        listing.stock = None;
        listing.stock_at = None;
    }
    Found {
        listing,
        licence: String::new(),
        fetched_at: result.map(|r| r.retrieved_at),
    }
}

/// Indexes of `found` in display order, repeats removed. An empty `query`
/// returns every index in the order given.
///
/// A saved part record still shows distributor cards that were folded into it
/// so a person can open the place dialog from the shop row.
pub(crate) fn order(query: &str, found: Vec<Found>) -> Vec<usize> {
    if query.trim().is_empty() {
        return (0..found.len()).collect();
    }
    let ids: Vec<String> = found
        .iter()
        .map(|f| pcbcraft_library::listing_search::stable_id(&f.listing))
        .collect();
    let distributor: Vec<bool> = found
        .iter()
        .map(|f| f.listing.source == ListingSource::Distributor)
        .collect();
    let mut order = Vec::new();
    for hit in merge(query, 0, found) {
        if let Some(i) = ids.iter().position(|id| *id == hit.id) {
            order.push(i);
        }
        if hit.listing.source_id != "part-record" {
            continue;
        }
        for alt in &hit.also_in {
            let Some(i) = ids.iter().position(|id| id == alt) else {
                continue;
            };
            if distributor[i] {
                order.push(i);
            }
        }
    }
    order
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(name: &str, source: ListingSource) -> Found {
        found_for(
            &CardFacts {
                source,
                source_id: "lib",
                source_ref: name,
                mpn: name,
                manufacturer: "",
                description: "",
                package: "",
            },
            None,
        )
    }

    #[test]
    fn an_empty_search_keeps_the_order_and_a_typed_one_ranks() {
        let cards = vec![
            card("Resistor pack", ListingSource::Project),
            card("R", ListingSource::Installed),
            card("resistor", ListingSource::OpenLibrary),
        ];
        assert_eq!(order("  ", cards.clone()), vec![0, 1, 2]);
        assert_eq!(
            order("resistor", cards),
            vec![2, 0, 1],
            "exact name, then names that start with it, then the rest"
        );
    }

    fn shop(source_id: &str, mpn: &str, sku: &str) -> Found {
        found_for(
            &CardFacts {
                source: ListingSource::Distributor,
                source_id,
                source_ref: sku,
                mpn,
                manufacturer: "Texas Instruments",
                description: "",
                package: "",
            },
            None,
        )
    }

    fn part_record(mpn: &str, record_id: &str) -> Found {
        found_for(
            &CardFacts {
                source: ListingSource::Project,
                source_id: "part-record",
                source_ref: record_id,
                mpn,
                manufacturer: "Texas Instruments",
                description: "",
                package: "SOT-23-5",
            },
            None,
        )
    }

    #[test]
    fn a_saved_part_record_keeps_its_distributor_card_right_after_it() {
        let mpn = "INA180A1IDBVR";
        let cards = vec![
            shop("Mouser", mpn, "595-INA180A1IDBVR"),
            part_record(mpn, "42"),
        ];
        assert_eq!(
            order(mpn, cards),
            vec![1, 0],
            "the record stays first and the shop row is not dropped"
        );
    }

    #[test]
    fn two_shop_sources_for_one_part_still_merge_to_one_row_without_a_record() {
        let mpn = "CRCW060310K0FKEA";
        let cards = vec![
            shop("Mouser", mpn, "71-CRCW060310K0FKEA"),
            shop("DigiKey", mpn, "311-10.0KFRCT-ND"),
        ];
        assert_eq!(order(mpn, cards).len(), 1, "unrelated repeats stay folded");
    }

    fn module_header_text() -> String {
        const SRC: &str = include_str!("library_rank.rs");
        SRC.lines()
            .take_while(|line| line.starts_with("//!"))
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn ranked_doc_block() -> Result<String, String> {
        const DOCK: &str = include_str!("library_dock.rs");
        let needle = "fn ranked(query: &str";
        let pos = DOCK
            .find(needle)
            .ok_or("ranked fn not found in library_dock.rs")?;
        let before = &DOCK[..pos];
        let mut doc_lines = Vec::new();
        for line in before.lines().rev() {
            if line.starts_with("///") {
                doc_lines.push(line.to_owned());
            } else if line.trim().is_empty() && doc_lines.is_empty() {
                continue;
            } else if !doc_lines.is_empty() {
                break;
            }
        }
        doc_lines.reverse();
        if doc_lines.is_empty() {
            return Err("ranked has no /// doc block in library_dock.rs".into());
        }
        Ok(doc_lines.join("\n"))
    }

    #[test]
    fn module_header_states_part_record_exception() -> Result<(), String> {
        let header = module_header_text();
        let lower = header.to_lowercase();
        if !lower.contains("part record") {
            return Err("module header must mention saved part records".into());
        }
        if !lower.contains("shop") {
            return Err("module header must mention shop cards".into());
        }
        if !(lower.contains("not merged") || lower.contains("never merged")) {
            return Err(
                "module header must say saved part records are not merged with shop cards".into(),
            );
        }
        if !(lower.contains("beside") || lower.contains("next")) {
            return Err(
                "module header must say a shop card with the same part number may stay beside the record"
                    .into(),
            );
        }
        if lower.contains("two sources shown once") || lower.contains("listed by two sources") {
            return Err(
                "module header must not claim every duplicate part number is one entry without the part record exception"
                    .into(),
            );
        }
        Ok(())
    }

    #[test]
    fn module_header_matches_library_dock_ranked_behavior() -> Result<(), String> {
        let header = module_header_text();
        let ranked = ranked_doc_block()?;
        let header_lower = header.to_lowercase();
        let ranked_lower = ranked.to_lowercase();
        if !ranked_lower.contains("part record") {
            return Err("ranked doc must state the part record rule".into());
        }
        if !ranked_lower.contains("never hides") {
            return Err("ranked doc must say a part record never hides matching shop cards".into());
        }
        if !header_lower.contains("part record") {
            return Err("module header must state the same part record exception as ranked".into());
        }
        if header_lower.contains("never hides") {
            return Ok(());
        }
        if header_lower.contains("never merged") || header_lower.contains("not merged") {
            return Ok(());
        }
        Err("module header must align with ranked: part records do not remove shop cards".into())
    }
}
