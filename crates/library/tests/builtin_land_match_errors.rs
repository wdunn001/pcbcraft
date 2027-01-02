//! Pad mismatch helpers return errors instead of panicking.
#[path = "support/builtin_land_match_pad.rs"]
mod builtin_land_match_pad;

use builtin_land_match_pad::{assert_at, assert_size};
use pcbcraft_library::{PackageVariant, generate_builtin_part, load_builtin};

fn land_check_context(id: &str, pkg: &PackageVariant, inner: String) -> String {
    format!(
        "{id} {} ({}, basis {:?}): {inner}",
        pkg.id, pkg.drawing, pkg.land.basis
    )
}

fn message_lists_land_fields(msg: &str, id: &str, pkg: &PackageVariant) -> Result<(), String> {
    for needle in [
        id,
        pkg.id.as_str(),
        pkg.drawing.as_str(),
        "basis",
        "pad 1",
        "wanted",
    ] {
        if !msg.contains(needle) {
            return Err(format!("expected {needle:?} in {msg}"));
        }
    }
    Ok(())
}

#[test]
fn assert_at_returns_err_on_position_mismatch_without_panicking() -> Result<(), String> {
    let part = generate_builtin_part(&load_builtin("lm7805")?, "to220")?;
    let err = match assert_at(&part, "1", 9.0, 8.0) {
        Err(e) => e,
        Ok(()) => return Err("wrong pad position should fail".into()),
    };
    if !err.contains("pad 1") {
        return Err(format!("expected pad number in {err}"));
    }
    if !err.contains("wanted (9, 8)") {
        return Err(format!("expected wanted position in {err}"));
    }
    Ok(())
}

#[test]
fn assert_size_returns_err_on_dimension_mismatch_without_panicking() -> Result<(), String> {
    let part = generate_builtin_part(&load_builtin("lm7805")?, "to220")?;
    let err = match assert_size(&part, "1", 9.0, 8.0) {
        Err(e) => e,
        Ok(()) => return Err("wrong pad size should fail".into()),
    };
    if !err.contains("pad 1") || !err.contains("size") {
        return Err(format!("expected pad size label in {err}"));
    }
    if !err.contains("wanted (9, 8)") {
        return Err(format!("expected wanted dimensions in {err}"));
    }
    Ok(())
}

#[test]
fn regulator_land_failure_message_includes_part_package_drawing_basis_pad_and_values()
-> Result<(), String> {
    let id = "lm7805";
    let file = load_builtin(id)?;
    let pkg = file
        .package
        .iter()
        .find(|p| p.id == "to220")
        .ok_or_else(|| "no to220 package".to_owned())?;
    let part = generate_builtin_part(&file, "to220")?;
    let msg = match assert_at(&part, "1", 9.0, 8.0).map_err(|e| land_check_context(id, pkg, e)) {
        Err(e) => e,
        Ok(()) => return Err("wrong pad position should fail".into()),
    };
    message_lists_land_fields(&msg, id, pkg)
}

#[test]
fn pic_land_failure_message_includes_part_package_drawing_basis_pad_and_values()
-> Result<(), String> {
    let id = "pic12f675";
    let package_id = "dip8";
    let file = load_builtin(id)?;
    let pkg = file
        .package
        .iter()
        .find(|p| p.id == package_id)
        .ok_or_else(|| format!("no {package_id} package"))?;
    let part = generate_builtin_part(&file, package_id)?;
    let msg = match assert_at(&part, "1", 9.0, 8.0).map_err(|e| land_check_context(id, pkg, e)) {
        Err(e) => e,
        Ok(()) => return Err("wrong pad position should fail".into()),
    };
    message_lists_land_fields(&msg, id, pkg)
}
