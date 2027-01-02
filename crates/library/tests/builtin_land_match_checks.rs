//! Regression tests for full-pad coverage in built-in land pattern checks.
#[path = "support/builtin_land_match.rs"]
mod builtin_land_match;

use builtin_land_match::assert_land_matches_drawing;
use pcbcraft_library::{PackageVariant, generate_builtin_part, load_builtin};

const SUPPORT_SRC: &str = include_str!("support/builtin_land_match.rs");

fn regulator_sot223() -> Result<
    (
        String,
        PackageVariant,
        pcbcraft_library::GeneratedBuiltinPart,
    ),
    String,
> {
    let id = "lm1117-33";
    let file = load_builtin(id)?;
    let pkg = file
        .package
        .iter()
        .find(|p| p.id == "sot223")
        .cloned()
        .ok_or_else(|| "lm1117-33 has no sot223 package".to_owned())?;
    let part = generate_builtin_part(&file, &pkg.id)?;
    Ok((id.to_owned(), pkg, part))
}

fn pic_soic18() -> Result<
    (
        String,
        PackageVariant,
        pcbcraft_library::GeneratedBuiltinPart,
    ),
    String,
> {
    let id = "pic16f628a";
    let file = load_builtin(id)?;
    let pkg = file
        .package
        .iter()
        .find(|p| p.id == "soic18")
        .cloned()
        .ok_or_else(|| "pic16f628a has no soic18 package".to_owned())?;
    let part = generate_builtin_part(&file, &pkg.id)?;
    Ok((id.to_owned(), pkg, part))
}

#[test]
fn every_pad_in_checked_footprints_has_position_compared() -> Result<(), String> {
    if SUPPORT_SRC.contains("let pins = [1, row") {
        return Err("dual row helpers still assert corner pins only".into());
    }
    for needle in [
        "1..=pin_count",
        "assert_pad_count(part, 4)",
        "assert_pad_count(part, 5)",
    ] {
        if !SUPPORT_SRC.contains(needle) {
            return Err(format!("support file is missing {needle}"));
        }
    }
    Ok(())
}

#[test]
fn every_pad_in_checked_footprints_has_size_compared() -> Result<(), String> {
    if SUPPORT_SRC.contains("let pins = [1, row") {
        return Err("corner-only dual row assertion still present".into());
    }
    if !SUPPORT_SRC.contains("assert_size(part, &label, pad_l, pad_w)") {
        return Err("SOT helpers must assert every leg pad size".into());
    }
    if !SUPPORT_SRC.contains("assert_size(part, &pin.to_string(), pad_length, pad_width)") {
        return Err("dual row helpers must assert every pad size".into());
    }
    if !SUPPORT_SRC.contains("assert_size(part, &label, pad, pad)") {
        return Err("TO-220 must assert every pin size".into());
    }
    Ok(())
}

#[test]
fn land_test_fails_when_footprint_pad_count_differs_from_package_pin_count_including_tab()
-> Result<(), String> {
    let (id, pkg, mut part) = pic_soic18()?;
    part.footprint.pads.pop();
    if assert_land_matches_drawing(&id, &pkg, &part).is_ok() {
        return Err("removed pad should fail land match".into());
    }
    let (id, pkg, mut part) = regulator_sot223()?;
    if pkg.pin_count != 4 {
        return Err("sot223 pin count should include the tab as pad 4".into());
    }
    part.footprint.pads.retain(|p| p.number != "4");
    if assert_land_matches_drawing(&id, &pkg, &part).is_ok() {
        return Err("missing tab pad should fail land match".into());
    }
    Ok(())
}

#[test]
fn moving_an_inner_pad_makes_the_land_test_fail() -> Result<(), String> {
    let (id, pkg, mut part) = pic_soic18()?;
    let pad = part
        .footprint
        .pads
        .iter_mut()
        .find(|p| p.number == "5")
        .ok_or_else(|| "soic18 has no pad 5".to_owned())?;
    pad.position.x += 1.0;
    if assert_land_matches_drawing(&id, &pkg, &part).is_ok() {
        return Err("moved inner pad 5 should fail land match".into());
    }
    Ok(())
}

#[test]
fn resizing_an_inner_pad_makes_the_land_test_fail() -> Result<(), String> {
    let (id, pkg, mut part) = pic_soic18()?;
    let pad = part
        .footprint
        .pads
        .iter_mut()
        .find(|p| p.number == "5")
        .ok_or_else(|| "soic18 has no pad 5".to_owned())?;
    pad.size.x += 1.0;
    if assert_land_matches_drawing(&id, &pkg, &part).is_ok() {
        return Err("resized inner pad 5 should fail land match".into());
    }
    Ok(())
}
