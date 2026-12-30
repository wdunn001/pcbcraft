//! Reads whole `.SchLib` and `.PcbLib` files and checks pins, pads and drawings against the
//! values their makers wrote into them. The files and their licence are in
//! tests/fixtures/binary_library/.
use pcbcraft_library::pcblib::{PcbLibFootprint, PcbLibOptions, read_pcblib};
use pcbcraft_library::schlib::read_schlib;
use pcbcraft_library::{FootprintPad, Graphic, SymbolDefinition};

type Boxed = Box<dyn std::error::Error>;

fn file(name: &str) -> Result<Vec<u8>, Boxed> {
    Ok(std::fs::read(format!(
        "{}/tests/fixtures/binary_library/{name}",
        env!("CARGO_MANIFEST_DIR")
    ))?)
}
fn symbol(name: &str) -> Result<SymbolDefinition, Boxed> {
    let mut all = read_schlib(&file(&format!("{name}.SchLib"))?)?;
    assert_eq!(all.len(), 1);
    Ok(all.remove(0).definition)
}
fn footprint(name: &str) -> Result<PcbLibFootprint, Boxed> {
    let options = PcbLibOptions {
        mechanical: &[],
        models: true,
    };
    let mut all = read_pcblib(&file(&format!("{name}.PcbLib"))?, &options)?;
    assert_eq!(all.len(), 1);
    Ok(all.remove(0))
}
fn pads(name: &str) -> Result<Vec<FootprintPad>, Boxed> {
    Ok(footprint(name)?.read.definition.pads)
}
fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

#[test]
fn pins_keep_number_name_side_and_length() -> Result<(), Boxed> {
    let s = symbol("IC_16PIN")?;
    assert_eq!(s.name, "IC_16PIN");
    assert_eq!(s.reference, "U");
    assert_eq!(s.description, "16-pin generic IC symbol");
    assert_eq!(s.pins.len(), 16);
    let one = s.pins.iter().find(|p| p.number == "1").ok_or("no pin 1")?;
    assert_eq!(one.name, "P1");
    // The body end is at (-400, 350) mil and the stem runs 300 mil to the left.
    assert!(near(one.position.x, -17.78), "{}", one.position.x);
    assert!(near(one.position.y, -8.89), "{}", one.position.y);
    assert!(near(one.length, 7.62));
    assert!(near(one.stem_end().x, -10.16));
    Ok(())
}

#[test]
fn pins_keep_electrical_type_marks_and_visibility() -> Result<(), Boxed> {
    let s = symbol("PIN_PROPS_TEST")?;
    let facts = |number: &str| {
        s.pins
            .iter()
            .find(|p| p.number == number)
            .map(|p| {
                (
                    p.electrical_type.as_str(),
                    p.graphical_style.as_str(),
                    p.visible,
                )
            })
            .ok_or(format!("no pin {number}"))
    };
    assert_eq!(facts("1")?, ("input", "line", true));
    assert_eq!(facts("2")?, ("output", "line", true));
    assert_eq!(facts("3")?, ("bidirectional", "line", true));
    assert_eq!(facts("4")?, ("passive", "line", true));
    assert_eq!(facts("5")?, ("tri_state", "line", true));
    assert_eq!(facts("6")?, ("open_emitter", "line", true));
    assert_eq!(facts("7")?, ("open_collector", "line", true));
    assert_eq!(facts("8")?, ("power_in", "line", true));
    assert_eq!(facts("9")?, ("input", "clock", true));
    assert_eq!(facts("11")?, ("input", "output_low", true));
    assert_eq!(facts("13")?, ("power_in", "line", false));
    Ok(())
}

#[test]
fn curves_become_circles_arcs_or_outlines() -> Result<(), Boxed> {
    let s = symbol("ELLIPSE_ARC_TEST")?;
    let circles = s
        .graphics
        .iter()
        .filter(|g| matches!(g.primitive, Graphic::Circle { .. }))
        .count();
    let outlines = s
        .graphics
        .iter()
        .filter(|g| matches!(g.primitive, Graphic::Polyline { .. }))
        .count();
    // One round ellipse; four true ellipses and three elliptical arcs.
    assert_eq!((circles, outlines), (1, 7));
    Ok(())
}

#[test]
fn slots_and_square_holes_are_read() -> Result<(), Boxed> {
    let slot = pads("PAD_TH_SLOT")?;
    let drill = slot[0].drill.as_ref().ok_or("no hole")?;
    assert_eq!(slot[0].pad_type, "thru_hole");
    assert!(near(drill.size.x, 1.524) && near(drill.size.y, 0.508));
    assert!(near(slot[0].size.x, 2.54) && near(slot[0].size.y, 1.016));

    let holes = footprint("PAD_HOLE_TYPES")?;
    assert_eq!(holes.read.definition.pads.len(), 3);
    assert!(
        holes.read.notes.iter().any(|n| n.contains("square hole")),
        "{:?}",
        holes.read.notes
    );
    Ok(())
}

#[test]
fn rounded_octagonal_and_turned_pads_keep_their_shape() -> Result<(), Boxed> {
    let rounded = pads("PAD_SMD_ROUNDED")?;
    assert_eq!(rounded[0].shape, "roundrect");
    assert!(rounded[0].roundrect_ratio.is_some_and(|r| r > 0.0));
    assert!(rounded[0].layers.iter().any(|l| l == "F.Paste"));
    let cut = pads("PAD_TH_OCTAGONAL")?;
    assert_eq!(cut[0].shape, "chamfered");
    let turned = pads("PAD_ROTATED")?;
    assert!(turned.iter().any(|p| p.rotation != 0.0));
    Ok(())
}

#[test]
fn a_row_of_pads_lands_where_the_file_says() -> Result<(), Boxed> {
    let d = footprint("MULTIPIN_SOIC")?.read.definition;
    let mut numbers: Vec<&str> = d.pads.iter().map(|p| p.number.as_str()).collect();
    let count = numbers.len();
    numbers.sort_unstable();
    numbers.dedup();
    assert_eq!(numbers.len(), count);
    let find = |n: &str| d.pads.iter().find(|p| p.number == n).ok_or("no pad");
    let (one, two) = (find("1")?, find("2")?);
    let nine = find("9")?;
    // Pins 1 to 8 run left to right along the lower edge, 9 to 16 back along the upper one.
    assert!(near(one.position.y, 5.08) && near(two.position.y, 5.08));
    assert!(
        near(two.position.x - one.position.x, 1.27),
        "{one:?} {two:?}"
    );
    assert!(near(nine.position.x, 4.445) && near(nine.position.y, -5.08));
    Ok(())
}

#[test]
fn a_step_model_comes_with_its_footprint() -> Result<(), Boxed> {
    let f = footprint("BODY_3D_STEP")?;
    let step = f.step.ok_or("no model")?;
    assert!(step.starts_with(b"ISO-10303-21"));
    let model = f.read.definition.model.ok_or("no placement")?;
    assert_eq!(model.path, "BODY_3D_STEP.step");
    Ok(())
}

#[test]
fn filled_shapes_stay_on_their_layer() -> Result<(), Boxed> {
    let d = footprint("REGION_COPPER")?.read.definition;
    assert!(d.pads.is_empty());
    assert!(d.graphics.iter().all(
        |g| matches!(g, Graphic::Polyline { layer, fill, .. } if layer == "F.Cu" && fill == "solid")
    ));
    assert!(!d.graphics.is_empty());
    Ok(())
}

#[test]
fn damaged_files_are_refused_without_a_crash() -> Result<(), Boxed> {
    let symbols = file("PIN_PROPS_TEST.SchLib")?;
    let footprints = file("PAD_HOLE_TYPES.PcbLib")?;
    let options = PcbLibOptions::default();
    for at in (0..symbols.len()).step_by(41) {
        let mut copy = symbols.clone();
        copy[at] ^= 0xA5;
        let _ = read_schlib(&copy);
        let _ = read_schlib(&symbols[..at]);
    }
    for at in (0..footprints.len()).step_by(977) {
        let mut copy = footprints.clone();
        copy[at] ^= 0xA5;
        let _ = read_pcblib(&copy, &options);
        let _ = read_pcblib(&footprints[..at], &options);
    }
    assert!(read_schlib(&footprints).is_err());
    assert!(read_pcblib(&symbols, &options).is_err());
    Ok(())
}
