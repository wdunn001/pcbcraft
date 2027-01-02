//! Regression checks for issue #3683: built-in land tests share one support module.

#[path = "support/builtin_land_match.rs"]
mod builtin_land_match;

use builtin_land_match::{assert_at, assert_land_matches_drawing, assert_size};
use pcbcraft_library::{generate_builtin_part, load_builtin};

const OPAMP_SRC: &str = include_str!("builtin_part_opamp.rs");
const PIC_SRC: &str = include_str!("builtin_part_pic.rs");

fn source_defines_helper(src: &str, name: &str) -> bool {
    src.contains(&format!("fn {name}"))
}

#[test]
fn op_amp_test_files_have_no_duplicate_assert_helpers() -> Result<(), String> {
    for name in ["assert_at", "assert_size", "assert_land_matches_drawing"] {
        if source_defines_helper(OPAMP_SRC, name) {
            return Err(format!("builtin_part_opamp.rs still defines fn {name}"));
        }
    }
    Ok(())
}

#[test]
fn op_amp_uses_shared_helpers_for_pad_position_size_and_land() -> Result<(), String> {
    if !OPAMP_SRC.contains("support/builtin_land_match.rs") {
        return Err("builtin_part_opamp.rs must include the shared land module".into());
    }
    if !OPAMP_SRC.contains("builtin_land_match::assert_land_matches_drawing") {
        return Err("op amp tests must call shared assert_land_matches_drawing".into());
    }
    Ok(())
}

#[test]
fn pic_uses_shared_helpers_for_pad_position_size_and_land() -> Result<(), String> {
    if source_defines_helper(PIC_SRC, "assert_at") {
        return Err("builtin_part_pic.rs still defines fn assert_at".into());
    }
    if !PIC_SRC.contains("builtin_land_match::assert_at") {
        return Err("PIC tests must import assert_at from the shared land module".into());
    }
    if !PIC_SRC.contains("builtin_land_match::assert_size") {
        return Err("PIC tests must import assert_size from the shared land module".into());
    }
    if !PIC_SRC.contains("builtin_land_match::assert_land_matches_drawing") {
        return Err("PIC tests must use shared assert_land_matches_drawing".into());
    }
    Ok(())
}

#[test]
fn dip_and_soic_pad_values_still_checked_for_op_amps_and_comparators() -> Result<(), String> {
    for (id, pkg) in [
        ("lm358", "dip8"),
        ("lm358", "soic8"),
        ("lm324", "dip14"),
        ("lm324", "soic14"),
    ] {
        let file = load_builtin(id)?;
        let pkg_row = file
            .package
            .iter()
            .find(|p| p.id == pkg)
            .ok_or_else(|| format!("{id} has no {pkg}"))?;
        let part = generate_builtin_part(&file, pkg)?;
        assert_land_matches_drawing(id, pkg_row, &part)?;
        if pkg.starts_with("dip") {
            assert_size(&part, "1", 1.6, 1.6)?;
            assert_at(&part, "1", -3.81, -3.81)?;
        } else if pkg == "soic8" {
            assert_size(&part, "1", 1.55, 0.6)?;
            assert_at(&part, "1", -2.7, -1.905)?;
        } else {
            assert_size(&part, "1", 1.55, 0.6)?;
            assert_at(&part, "1", -2.7, -3.81)?;
        }
    }
    Ok(())
}
