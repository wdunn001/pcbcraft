//! The match table: distributor text for common parts against the names a
//! public symbol and footprint collection holds. Rows say whether their text
//! was seen on a distributor page or written for the table.
use pcbcraft_library::distributor_place::{PartShape, suggest};
use pcbcraft_library::package_text::{Context, read_package, read_packages};
use pcbcraft_library::part_match::{
    Ranking, Wanted, generated_footprint_confident, mpn_score, rank_footprints, rank_symbols,
};
use pcbcraft_library::sources::PartResult;

const TABLE: &str = include_str!("fixtures/match/parts.tsv");
const FOOTPRINTS: &str = include_str!("fixtures/match/footprint_names.txt");
const SYMBOLS: &str = include_str!("fixtures/match/symbol_names.txt");

struct Row {
    id: &'static str,
    description: &'static str,
    attribute: &'static str,
    mpn: &'static str,
    standard: &'static str,
    footprint: &'static str,
    symbol: &'static str,
}

fn rows() -> impl Iterator<Item = Row> {
    TABLE
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .filter_map(|line| {
            let mut c = line.split('\t');
            let id = c.next()?;
            c.next()?;
            Some(Row {
                id,
                description: c.next()?,
                attribute: c.next()?,
                mpn: c.next()?,
                standard: c.next()?,
                footprint: c.next()?,
                symbol: c.next()?,
            })
        })
}

fn names(list: &'static str) -> impl Iterator<Item = (&'static str, &'static str)> {
    list.lines().filter_map(|l| l.split_once('/'))
}

fn wanted(row: &Row) -> Wanted {
    let part = PartResult {
        source: "Mouser".into(),
        mpn: row.mpn.into(),
        manufacturer: String::new(),
        description: row.description.into(),
        kind: String::new(),
        distributor: String::new(),
        sku: String::new(),
        stock: 0,
        price_breaks: vec![],
        lifecycle: String::new(),
        datasheet_url: String::new(),
        product_url: String::new(),
        retrieved_at: 0,
        package: row.attribute.into(),
    };
    let s = suggest(&part);
    Wanted {
        mpn: part.mpn,
        package: s.package,
        shape: s.shape,
    }
}

fn path(ranking: &Ranking, at: usize) -> String {
    ranking
        .candidates
        .get(at)
        .map(|c| format!("{}/{}", c.library, c.name))
        .unwrap_or_default()
}

fn holds(ranking: &Ranking, wanted: &str) -> bool {
    (0..ranking.candidates.len()).any(|i| path(ranking, i) == wanted)
}

#[test]
fn every_row_gets_its_footprint_and_never_a_wrong_one() {
    let mut wrong = Vec::new();
    let (mut preselected, mut offered, mut picks) = (0, 0, 0);
    for row in rows() {
        let w = wanted(&row);
        let ranking = rank_footprints(&w, names(FOOTPRINTS));
        let (pick, want) = match row.footprint.strip_prefix("pick:") {
            Some(want) => (true, want),
            None => (false, row.footprint),
        };
        let top = path(&ranking, 0);
        println!(
            "{:12} {:28} confident={} top={top}",
            row.id,
            w.package.as_ref().map(|p| p.label()).unwrap_or_default(),
            ranking.confident
        );
        if !ranking.confident {
            println!(
                "      offered {:?}",
                ranking
                    .candidates
                    .iter()
                    .take(5)
                    .map(|c| &c.name)
                    .collect::<Vec<_>>()
            );
        }
        if ranking.confident && (pick || top != want) {
            wrong.push(format!("{}: preselects {top}", row.id));
        }
        let generated = w.package.as_ref().and_then(|p| p.footprint());
        if !ranking.confident
            && generated.is_some()
            && w.package.as_ref().map(|p| p.label()).as_deref() != Some(row.standard)
        {
            wrong.push(format!("{}: makes another package", row.id));
        }
        preselected += usize::from(ranking.confident && top == want);
        picks += usize::from(pick);
        if holds(&ranking, want) {
            offered += 1;
        } else {
            wrong.push(format!(
                "{}: {want} is not offered among {:?}",
                row.id,
                (0..8).map(|i| path(&ranking, i)).collect::<Vec<_>>()
            ));
        }
    }
    let total = rows().count();
    println!(
        "footprints: {preselected} preselected, {offered} offered, {picks} left to pick, of {total}"
    );
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn every_row_with_a_library_symbol_is_offered_it() {
    let mut wrong = Vec::new();
    let (mut preselected, mut total) = (0, 0);
    for row in rows().filter(|r| r.symbol != "-") {
        total += 1;
        let ranking = rank_symbols(&wanted(&row), names(SYMBOLS));
        preselected += usize::from(ranking.confident && path(&ranking, 0) == row.symbol);
        if ranking.confident && path(&ranking, 0) != row.symbol {
            wrong.push(format!("{}: preselects {}", row.id, path(&ranking, 0)));
        }
        if !holds(&ranking, row.symbol) {
            wrong.push(format!("{}: {} is not offered", row.id, row.symbol));
        }
    }
    println!("symbols: {preselected} preselected of {total}");
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_module_never_takes_the_bare_chips_symbol() {
    assert_eq!(mpn_score("ESP32-S3", "ESP32-S3-WROOM-1-N8R2"), 0);
    assert!(mpn_score("ESP32-S3-WROOM-1", "ESP32-S3-WROOM-1-N8R2") > 0);
    assert!(
        mpn_score("LM358", "LM3580") == 0,
        "a longer number is another part"
    );
    assert!(mpn_score("STM32F103C8Tx", "STM32F103C8T6") > 0);
    assert!(mpn_score("STM32F103C8Tx", "STM32F103CBT6") == 0);
}

fn ic_context() -> Context {
    Context {
        chip: false,
        diode: false,
        header: false,
        crystal: false,
    }
}

#[test]
fn eight_pin_soic_without_stated_width_may_preselect_generated() -> Result<(), String> {
    let package = read_package("8-SOIC", ic_context()).ok_or("8-SOIC package")?;
    let wanted = Wanted {
        mpn: "U".into(),
        package: Some(package),
        shape: Some(PartShape::Numbered),
    };
    assert!(generated_footprint_confident(&wanted, []));
    Ok(())
}

#[test]
fn sixteen_pin_soic_without_stated_width_does_not_preselect_generated() -> Result<(), String> {
    let package = read_package("16-SOIC", ic_context()).ok_or("16-SOIC package")?;
    let wanted = Wanted {
        mpn: "U".into(),
        package: Some(package),
        shape: Some(PartShape::Numbered),
    };
    assert!(!generated_footprint_confident(&wanted, []));
    Ok(())
}

#[test]
fn sixteen_pin_soic_with_stated_narrow_width_may_preselect_generated() -> Result<(), String> {
    let package =
        read_package("16-SOIC (3.90mm Width)", ic_context()).ok_or("16-SOIC narrow package")?;
    let wanted = Wanted {
        mpn: "U".into(),
        package: Some(package),
        shape: Some(PartShape::Numbered),
    };
    assert!(generated_footprint_confident(&wanted, []));
    Ok(())
}

#[test]
fn merged_sixteen_pin_soic_with_no_stated_width_anywhere_is_not_confident() -> Result<(), String> {
    let package = read_packages("16-SOIC", "IC SHIFT REGISTER 8BIT 16SOIC", ic_context())
        .ok_or("merged 16-SOIC package")?;
    assert!(package.standard_body, "neither text states a body width");
    let wanted = Wanted {
        mpn: "U".into(),
        package: Some(package),
        shape: Some(PartShape::Numbered),
    };
    assert!(!generated_footprint_confident(&wanted, []));
    Ok(())
}

#[test]
fn merged_soic_attribute_without_pins_and_sixteen_soic_description_is_not_confident()
-> Result<(), String> {
    let package = read_packages("SOIC", "IC SHIFT REGISTER 8BIT 16SOIC", ic_context())
        .ok_or("merged SOIC and 16SOIC package")?;
    assert!(package.standard_body, "neither text states a body width");
    let wanted = Wanted {
        mpn: "U".into(),
        package: Some(package),
        shape: Some(PartShape::Numbered),
    };
    assert!(!generated_footprint_confident(&wanted, []));
    Ok(())
}

#[test]
fn merged_eight_pin_sop_and_soic_text_does_not_preselect_generated() -> Result<(), String> {
    let package =
        read_packages("8-SOP", "8SOIC", ic_context()).ok_or("merged 8-SOP and 8SOIC package")?;
    assert!(
        package.width.is_none(),
        "SOP keeps no borrowed standard width"
    );
    let wanted = Wanted {
        mpn: "U".into(),
        package: Some(package),
        shape: Some(PartShape::Numbered),
    };
    assert!(!generated_footprint_confident(&wanted, []));
    Ok(())
}

#[test]
fn merged_sixteen_pin_soic_uses_width_stated_only_in_the_description() -> Result<(), String> {
    let package = read_packages("16-SOIC", "16-SOIC (0.295\", 7.50mm Width)", ic_context())
        .ok_or("merged wide 16-SOIC package")?;
    assert!(
        !package.standard_body,
        "the description states the wide body"
    );
    assert_eq!(package.width, Some(7.5));
    let wanted = Wanted {
        mpn: "U".into(),
        package: Some(package),
        shape: Some(PartShape::Numbered),
    };
    assert!(!generated_footprint_confident(&wanted, []));
    Ok(())
}

#[test]
fn sop_without_stated_width_does_not_preselect_generated() -> Result<(), String> {
    let package = read_package("SOP-8", ic_context()).ok_or("SOP-8 package")?;
    assert!(package.width.is_none(), "SOP has no standard width");
    let wanted = Wanted {
        mpn: "U".into(),
        package: Some(package),
        shape: Some(PartShape::Numbered),
    };
    assert!(!generated_footprint_confident(&wanted, []));
    Ok(())
}

#[test]
fn generated_soic_is_not_preselected_when_installed_patterns_disagree() -> Result<(), String> {
    let package = read_package("16-SOIC", ic_context()).ok_or("16-SOIC package")?;
    let wanted = Wanted {
        mpn: "U".into(),
        package: Some(package),
        shape: Some(PartShape::Numbered),
    };
    let names = [
        ("local", "SOIC-16_3.9x9.9mm_P1.27mm"),
        ("local", "SOIC-16W_7.5x10.3mm_P1.27mm"),
    ];
    assert_eq!(
        rank_footprints(&wanted, names).candidates.len(),
        2,
        "both body widths are offered"
    );
    assert!(!generated_footprint_confident(&wanted, names));
    Ok(())
}

#[test]
fn eight_pin_soic_without_stated_width_takes_the_installed_narrow_pattern() -> Result<(), String> {
    let package = read_package("8-SOIC", ic_context()).ok_or("8-SOIC package")?;
    let wanted = Wanted {
        mpn: "U".into(),
        package: Some(package),
        shape: Some(PartShape::Numbered),
    };
    let names = [
        ("local", "SOIC-8_3.9x4.9mm_P1.27mm"),
        ("local", "SOIC-8_5.3x5.3mm_P1.27mm"),
    ];
    let ranking = rank_footprints(&wanted, names);
    assert_eq!(path(&ranking, 0), "local/SOIC-8_3.9x4.9mm_P1.27mm");
    assert!(ranking.confident, "the wider body is not a rival");
    Ok(())
}
