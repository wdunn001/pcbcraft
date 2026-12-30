//! The files a person adds to a shared library for a part made in this app.
//!
//! # Rules
//! - Only a part drawn from its datasheet can be shared: it needs an https datasheet address.
//! - Nothing is sent and nothing is overwritten; the caller hands the files to the person.
//!
//! # Dependencies
//! - crates/library/src/part_draft/draft.rs
use super::{RECORD_FILE, SharedPart};
use crate::part_draft::{DraftFamily, DraftedPart, PackageField as F, PartDraft};
use serde_json::{Value, json};
use std::collections::BTreeSet;

/// The files of one part, by path below the repository root.
pub type SharedFiles = Vec<(String, String)>;

/// A name as the library writes folders and files.
fn folder(text: &str) -> String {
    let mut out = String::new();
    for c in text.trim().to_ascii_lowercase().chars() {
        match c {
            'a'..='z' | '0'..='9' | '.' | '_' => out.push(c),
            _ if !out.ends_with('-') => out.push('-'),
            _ => {}
        }
    }
    out.trim_matches(['-', '.']).to_owned()
}

/// The files of a reviewed part. `symbol_text` and `footprint_text` are the library files of
/// `made`; `packages` is how the distributor writes the package.
pub fn share(
    made: &DraftedPart,
    draft: &PartDraft,
    symbol_text: String,
    footprint_text: String,
    packages: &[String],
) -> Result<SharedFiles, String> {
    let (maker, number) = (folder(&draft.manufacturer), folder(&draft.mpn));
    let package = folder(&made.footprint.name);
    if maker.is_empty() || number.is_empty() || package.is_empty() {
        return Err("the part needs a maker, a part number and a package name".into());
    }
    if !draft.sheet.url.starts_with("https://") {
        return Err("the part needs the https address of its datasheet".into());
    }
    let size = |f: F| draft.size(f);
    let height = draft.field(F::Height).found().and_then(|s| s.most());
    let body = json!({"length": size(F::BodyY), "width": size(F::BodyX), "height": height});
    let shape = match draft.package.family.found() {
        Some(DraftFamily::Sot) => "sot",
        Some(DraftFamily::DualLead) => "soic",
        Some(DraftFamily::QuadLead) => "qfp",
        Some(DraftFamily::DualFlat | DraftFamily::QuadFlat) => "qfn",
        Some(DraftFamily::Dip) => "dip",
        Some(DraftFamily::Module) => "module",
        None => return Err("the part has no package shape".into()),
    };
    let mut model = body.clone();
    model["type"] = json!(shape);
    let pages = |fields: &mut dyn Iterator<Item = Option<u32>>| -> Value {
        json!(fields.flatten().collect::<BTreeSet<u32>>())
    };
    let mut notes = Vec::new();
    if draft.size(F::LandSpanX).is_none() && draft.size(F::LandSpanY).is_none() {
        notes.push(
            "The datasheet's land pattern was not used: the pads were calculated from the lead sizes with the standard land pattern method.",
        );
    }
    let record = json!({
        "manufacturer": draft.manufacturer.trim(),
        "part_number": draft.mpn.trim(),
        "description": draft.description.trim(),
        "category": "",
        "aliases": [],
        "class": "part",
        "characteristics": {},
        "package": {
            "name": made.footprint.name,
            "distributor_strings": packages,
            "body": body,
            "pitch": size(F::Pitch),
            "pins": made.footprint.pads.len(),
            "exposed_pad": draft.exposed_pin().is_some(),
        },
        "model_3d": model,
        "structure": {"integral": [], "positions": []},
        "design": {"rules": []},
        "source": {
            "datasheet_url": draft.sheet.url,
            "revision": draft.sheet.name,
            "pages": {
                "pinout": pages(&mut draft.pins.iter().map(|p| p.page)),
                "package": pages(
                    &mut F::PACKAGE
                        .into_iter()
                        .chain(F::LAND)
                        .map(|f| draft.field(f).page)
                        .chain([draft.package.family.page]),
                ),
                "application": [],
            },
            "generator": format!(
                "PCBCraft {}, {}",
                env!("CARGO_PKG_VERSION"),
                if draft.reader.is_empty() {
                    "values typed in from the datasheet".to_owned()
                } else {
                    format!("values read by {}", draft.reader)
                }
            ),
        },
        "state": "generated",
        "notes": notes,
    });
    let mut record = serde_json::to_string_pretty(&record).map_err(|e| e.to_string())?;
    record.push('\n');
    // What is written must be a part this app would take back.
    SharedPart::read(&record, &symbol_text, &footprint_text)?;
    let at = |name: &str| format!("parts/{maker}/{number}/{name}");
    Ok(vec![
        (at(RECORD_FILE), record),
        (at(&format!("{number}.kicad_sym")), symbol_text),
        (at(&format!("{package}.kicad_mod")), footprint_text),
    ])
}
