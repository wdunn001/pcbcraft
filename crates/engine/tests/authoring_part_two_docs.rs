//! Regression checks for issue #173: part two doc blocks on `authoring.rs`.

const SRC: &str = include_str!("../src/authoring.rs");

const PARAMETER_STRUCTS: &[&str] = &[
    "PinRemoveParams",
    "PinMoveParams",
    "PinTurnParams",
    "GraphicAddParams",
    "GraphicClearParams",
    "SymbolGraphicAddParams",
    "SymbolGraphicClearParams",
    "GraphicSetParams",
    "GraphicRemoveParams",
    "GraphicMoveParams",
    "GraphicTurnParams",
    "GraphicScaleParams",
    "SetPropertyParams",
    "RenameParams",
    "SetSymbolExtendsParams",
    "ClearSymbolExtendsParams",
    "GeometryParams",
    "RecenterParams",
    "ScaleParams",
    "Place",
    "Assign",
];

const HELPERS: &[&str] = &[
    "import_footprint",
    "import_symbol",
    "graphic_layer",
    "shift_graphic",
    "scale_graphic",
    "rot",
    "turn",
    "flip_angle",
    "rotate_graphic",
    "mirror_graphic",
    "rotate_symbol",
    "mirror_symbol",
    "rotate_footprint",
    "mirror_footprint",
];

fn window_before<'a>(src: &'a str, needle: &str) -> Result<&'a str, String> {
    let idx = src
        .find(needle)
        .ok_or_else(|| format!("could not find {needle}"))?;
    let head = &src[..idx];
    let start = head.rfind("\n\n").map(|i| i + 2).unwrap_or(0);
    Ok(&head[start..])
}

fn assert_standard_block(window: &str, item: &str) -> Result<(), String> {
    if !window.contains("///") {
        return Err(format!("{item} has no doc comment"));
    }
    if !window.contains("# Rules") {
        return Err(format!("{item} doc is missing a Rules section"));
    }
    Ok(())
}

#[test]
fn part_two_parameter_structs_have_rules_in_their_doc_blocks() -> Result<(), String> {
    for name in PARAMETER_STRUCTS {
        let needle = format!("struct {name} {{");
        let window = window_before(SRC, &needle)?;
        assert_standard_block(window, name)?;
        if !window.contains("# Dependencies") {
            return Err(format!("{name} doc is missing a Dependencies section"));
        }
    }
    Ok(())
}

#[test]
fn part_two_geometry_helpers_document_rules() -> Result<(), String> {
    for name in HELPERS {
        let needle = format!("fn {name}(");
        let window = window_before(SRC, &needle)?;
        assert_standard_block(window, name)?;
    }
    Ok(())
}

#[test]
fn flip_x_keeps_a_one_line_helper_doc() -> Result<(), String> {
    let window = window_before(SRC, "fn flip_x(")?;
    if !window.contains("/// Mirror a point across the y axis.") {
        return Err("flip_x doc comment is missing or changed".into());
    }
    if window.contains("# Rules") {
        return Err("flip_x should stay a one-line trivial doc".into());
    }
    Ok(())
}
