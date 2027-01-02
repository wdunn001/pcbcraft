//! Bottom-mount footprint silk survives import on the back legend.
use pcbcraft_doc::Layer;
use pcbcraft_io::{
    FabLayer, assembly_drawing_svg, gerber_silk, layer_shapes, load_text_for_open,
    read_board_interchange,
};
use pcbcraft_library::Graphic;

const BOTTOM_SILK: &str = include_str!("fixtures/board_import_bottom_silk.kicad_pcb");
const BOTTOM_FRONT_SILK: &str = include_str!("fixtures/board_import_bottom_front_silk.kicad_pcb");

fn silk_line_layer(project: &pcbcraft_doc::Project) -> Result<&str, String> {
    let c = project.components.first().ok_or("missing component")?;
    let lib = c.library_footprint.as_ref().ok_or("missing footprint")?;
    let layer = match lib.definition.graphics.first().ok_or("missing graphic")? {
        Graphic::Line { layer, .. } => layer.as_str(),
        other => return Err(format!("expected a line, got {other:?}")),
    };
    Ok(layer)
}

fn silk_line_graphic(project: &pcbcraft_doc::Project) -> Result<Graphic, String> {
    Ok(project.components[0]
        .library_footprint
        .as_ref()
        .ok_or("footprint")?
        .definition
        .graphics[0]
        .clone())
}

#[test]
fn imported_bottom_silk_is_top_authored_in_the_library() -> Result<(), String> {
    let project = read_board_interchange(BOTTOM_SILK)?;
    assert_eq!(silk_line_layer(&project)?, "F.SilkS");
    let fp = project
        .board
        .footprints
        .first()
        .ok_or("missing footprint")?;
    assert_eq!(fp.board_side(), Layer::Back);
    Ok(())
}

#[test]
fn imported_bottom_silk_stays_on_the_back_legend_at_the_board_position() -> Result<(), String> {
    let project = read_board_interchange(BOTTOM_SILK)?;
    let front = gerber_silk(&project, Layer::Front)?;
    let back = gerber_silk(&project, Layer::Back)?;
    for token in [
        "X17000000Y14000000",
        "X17000000Y16000000",
        "X12000000Y14000000",
        "X12000000Y16000000",
        "X13000000Y14000000",
        "X13000000Y16000000",
    ] {
        assert!(
            !front.contains(token),
            "front legend must not carry the imported bottom silk at {token}: {front}"
        );
    }
    assert!(
        back.contains("X17000000Y14000000"),
        "the board-space start of the line stays on bottom silk: {back}"
    );
    Ok(())
}

#[test]
fn imported_bottom_silk_reaches_raster_legend_and_assembly_outputs() -> Result<(), String> {
    let project = read_board_interchange(BOTTOM_SILK)?;
    project.validate()?;
    let legend = layer_shapes(&project, FabLayer::LegendBottom)?;
    assert!(
        !legend.shapes.is_empty(),
        "bottom raster legend must include the imported silk line"
    );
    let svg = assembly_drawing_svg(&project, "assembly-bottom")?;
    assert!(
        svg.contains("path") || svg.contains("line"),
        "bottom assembly drawing must include footprint silk"
    );
    Ok(())
}

#[test]
fn bottom_silk_round_trip_keeps_top_authored_graphics() -> Result<(), String> {
    let first = read_board_interchange(BOTTOM_SILK)?;
    let exported = pcbcraft_io::kicad_board(&first)?;
    let second = read_board_interchange(&exported)?;
    assert_eq!(silk_line_layer(&first)?, "F.SilkS");
    assert_eq!(silk_line_layer(&second)?, "F.SilkS");
    assert_eq!(
        silk_line_graphic(&first)?,
        silk_line_graphic(&second)?,
        "board export rewrote the library silk"
    );
    Ok(())
}

#[test]
fn imported_bottom_front_silk_is_stored_on_b_and_prints_on_top_legend() -> Result<(), String> {
    let project = read_board_interchange(BOTTOM_FRONT_SILK)?;
    assert_eq!(silk_line_layer(&project)?, "B.SilkS");
    let front = gerber_silk(&project, Layer::Front)?;
    let back = gerber_silk(&project, Layer::Back)?;
    assert!(
        front.contains("X17000000Y14000000"),
        "board-file F. silk on a bottom part must land on top legend: {front}"
    );
    assert!(
        !back.contains("X17000000Y14000000"),
        "the same line must not duplicate on bottom legend"
    );
    Ok(())
}

#[test]
fn format_four_reload_keeps_bottom_b_silk_graphics() -> Result<(), String> {
    let mut project = read_board_interchange(BOTTOM_FRONT_SILK)?;
    project.validate()?;
    assert_eq!(project.version, pcbcraft_io::CURRENT_VERSION);
    let saved = silk_line_graphic(&project)?;
    for version in [4, pcbcraft_io::CURRENT_VERSION] {
        project.version = version;
        let text = serde_json::to_string(&project).map_err(|e| e.to_string())?;
        let loaded = load_text_for_open(&text)?;
        assert_eq!(silk_line_layer(&loaded)?, "B.SilkS", "format {version}");
        assert_eq!(silk_line_graphic(&loaded)?, saved, "format {version}");
    }
    Ok(())
}
