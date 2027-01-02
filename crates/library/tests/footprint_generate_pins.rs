//! Pad positions and sizes per pin number, against the maker drawings named on each test.
//! Seen from the top. Footprint coordinates are y down, so negative y is the top.
use pcbcraft_library::{
    FootprintDefinition, Graphic, LandPatternDensity, LandPatternParams, check_footprint,
    generate_footprint,
};

/// Half a grid step of the generator.
const TOL: f64 = 0.005;

fn build(
    family: &str,
    pitch: f64,
    pin_count: u32,
    body: (f64, f64),
    span: f64,
) -> Result<FootprintDefinition, String> {
    let params = LandPatternParams {
        name: "PinTest".into(),
        pitch,
        pin_count,
        body_length: body.0,
        body_width: body.1,
        row_spacing: span,
        ..LandPatternParams::default()
    };
    generate_footprint(family, LandPatternDensity::Nominal, &params)
}

/// Check pad `number` sits at `at` and measures `size`.
fn pad(
    def: &FootprintDefinition,
    number: &str,
    at: (f64, f64),
    size: (f64, f64),
) -> Result<(), String> {
    let found = def
        .pads
        .iter()
        .find(|p| p.number == number)
        .ok_or_else(|| format!("there is no pad {number}"))?;
    let got = [
        found.position.x,
        found.position.y,
        found.size.x,
        found.size.y,
    ];
    let want = [at.0, at.1, size.0, size.1];
    if got.iter().zip(want).all(|(g, w)| (g - w).abs() <= TOL) {
        Ok(())
    } else {
        Err(format!(
            "pad {number} is {got:?}, the drawing says {want:?}"
        ))
    }
}

/// Check every pad of a two row package, listed in pin order.
fn pads(def: &FootprintDefinition, size: (f64, f64), at: &[(f64, f64)]) -> Result<(), String> {
    assert_eq!(def.pads.len(), at.len(), "one pad per pin");
    for (index, position) in at.iter().enumerate() {
        pad(def, &(index + 1).to_string(), *position, size)?;
    }
    Ok(())
}

/// Microchip PIC12F675 PDIP drawing C04-018B.
#[test]
fn a_dip_counts_along_one_row_and_back_along_the_other() -> Result<(), String> {
    let def = build("dip", 2.54, 8, (9.27, 6.35), 0.0)?;
    pads(
        &def,
        (1.6, 1.6),
        &[
            (-3.81, -3.81),
            (-3.81, -1.27),
            (-3.81, 1.27),
            (-3.81, 3.81),
            (3.81, 3.81),
            (3.81, 1.27),
            (3.81, -1.27),
            (3.81, -3.81),
        ],
    )
}

/// TI D0008A.
#[test]
fn soic8_matches_the_d0008a_land_pattern() -> Result<(), String> {
    let def = build("soic", 1.27, 8, (4.9, 3.9), 0.0)?;
    pads(
        &def,
        (1.55, 0.6),
        &[
            (-2.7, -1.905),
            (-2.7, -0.635),
            (-2.7, 0.635),
            (-2.7, 1.905),
            (2.7, 1.905),
            (2.7, 0.635),
            (2.7, -0.635),
            (2.7, -1.905),
        ],
    )
}

/// TI DBZ0003A: 1.3 by 0.6 pads, 2.1 between the rows.
#[test]
fn sot23_has_two_pins_below_and_one_above() -> Result<(), String> {
    let def = build("sot", 0.95, 3, (2.9, 1.3), 0.0)?;
    pads(
        &def,
        (1.3, 0.6),
        &[(-1.05, -0.95), (-1.05, 0.95), (1.05, 0.0)],
    )
}

/// TI DBV0005A.
#[test]
fn sot23_5_matches_the_dbv0005a_land_pattern() -> Result<(), String> {
    let def = build("sot", 0.95, 5, (2.9, 1.6), 0.0)?;
    pads(
        &def,
        (1.1, 0.6),
        &[
            (-1.3, -0.95),
            (-1.3, 0.0),
            (-1.3, 0.95),
            (1.3, 0.95),
            (1.3, -0.95),
        ],
    )
}

/// TI DBV0006A.
#[test]
fn sot23_6_matches_the_dbv0006a_land_pattern() -> Result<(), String> {
    let def = build("sot", 0.95, 6, (2.9, 1.6), 0.0)?;
    pads(
        &def,
        (1.1, 0.6),
        &[
            (-1.3, -0.95),
            (-1.3, 0.0),
            (-1.3, 0.95),
            (1.3, 0.95),
            (1.3, 0.0),
            (1.3, -0.95),
        ],
    )
}

/// TI DCK0005A.
#[test]
fn sc70_5_matches_the_dck0005a_land_pattern() -> Result<(), String> {
    let def = build("sot", 0.65, 5, (2.0, 1.25), 0.0)?;
    pads(
        &def,
        (0.95, 0.4),
        &[
            (-1.1, -0.65),
            (-1.1, 0.0),
            (-1.1, 0.65),
            (1.1, 0.65),
            (1.1, -0.65),
        ],
    )
}

/// TI PW0014A.
#[test]
fn tssop14_matches_the_pw0014a_land_pattern() -> Result<(), String> {
    let def = build("tssop", 0.65, 14, (5.0, 4.4), 0.0)?;
    pad(&def, "1", (-2.9, -1.95), (1.5, 0.45))?;
    pad(&def, "7", (-2.9, 1.95), (1.5, 0.45))?;
    pad(&def, "8", (2.9, 1.95), (1.5, 0.45))?;
    pad(&def, "14", (2.9, -1.95), (1.5, 0.45))
}

/// TI DGK0008A.
#[test]
fn msop8_matches_the_dgk0008a_land_pattern() -> Result<(), String> {
    let def = build("msop", 0.65, 8, (3.0, 3.0), 0.0)?;
    pad(&def, "1", (-2.2, -0.975), (1.4, 0.45))?;
    pad(&def, "4", (-2.2, 0.975), (1.4, 0.45))?;
    pad(&def, "5", (2.2, 0.975), (1.4, 0.45))?;
    pad(&def, "8", (2.2, -0.975), (1.4, 0.45))
}

/// TI DB0014A.
#[test]
fn ssop14_matches_the_db0014a_land_pattern() -> Result<(), String> {
    let def = build("ssop", 0.65, 14, (6.2, 5.3), 0.0)?;
    pad(&def, "1", (-3.5, -1.95), (1.85, 0.45))?;
    pad(&def, "8", (3.5, 1.95), (1.85, 0.45))
}

/// ST 5V_FP_V2 (DS12991 Figure 31, LQFP32 at 0.8 mm pitch on a 7 mm body).
#[test]
fn lqfp32_matches_its_datasheet_footprint() -> Result<(), String> {
    let def = build("qfp", 0.8, 32, (7.0, 7.0), 0.0)?;
    assert_eq!(
        def.pads.len(),
        32,
        "LQFP32 land pattern has one pad per pin"
    );
    let side = (1.2, 0.5);
    let end = (0.5, 1.2);
    let expected: [((f64, f64), (f64, f64)); 32] = [
        ((-4.25, -2.8), side),
        ((-4.25, -2.0), side),
        ((-4.25, -1.2), side),
        ((-4.25, -0.4), side),
        ((-4.25, 0.4), side),
        ((-4.25, 1.2), side),
        ((-4.25, 2.0), side),
        ((-4.25, 2.8), side),
        ((-2.8, 4.25), end),
        ((-2.0, 4.25), end),
        ((-1.2, 4.25), end),
        ((-0.4, 4.25), end),
        ((0.4, 4.25), end),
        ((1.2, 4.25), end),
        ((2.0, 4.25), end),
        ((2.8, 4.25), end),
        ((4.25, 2.8), side),
        ((4.25, 2.0), side),
        ((4.25, 1.2), side),
        ((4.25, 0.4), side),
        ((4.25, -0.4), side),
        ((4.25, -1.2), side),
        ((4.25, -2.0), side),
        ((4.25, -2.8), side),
        ((2.8, -4.25), end),
        ((2.0, -4.25), end),
        ((1.2, -4.25), end),
        ((0.4, -4.25), end),
        ((-0.4, -4.25), end),
        ((-1.2, -4.25), end),
        ((-2.0, -4.25), end),
        ((-2.8, -4.25), end),
    ];
    for (index, (at, size)) in expected.iter().enumerate() {
        pad(&def, &(index + 1).to_string(), *at, *size)?;
    }
    Ok(())
}

/// ST LQFP48 footprint example, turned so pin 1 is at the top of the left side.
#[test]
fn lqfp48_matches_the_st_footprint() -> Result<(), String> {
    let def = build("qfp", 0.5, 48, (7.0, 7.0), 9.0)?;
    let (side, end) = ((1.2, 0.3), (0.3, 1.2));
    pad(&def, "1", (-4.25, -2.75), side)?;
    pad(&def, "12", (-4.25, 2.75), side)?;
    pad(&def, "13", (-2.75, 4.25), end)?;
    pad(&def, "24", (2.75, 4.25), end)?;
    pad(&def, "25", (4.25, 2.75), side)?;
    pad(&def, "36", (4.25, -2.75), side)?;
    pad(&def, "37", (2.75, -4.25), end)?;
    pad(&def, "48", (-2.75, -4.25), end)
}

/// TI RHB0032E.
#[test]
fn qfn32_matches_the_rhb0032e_land_pattern() -> Result<(), String> {
    let def = build("qfn", 0.5, 32, (5.0, 5.0), 0.0)?;
    let (side, end) = ((0.6, 0.25), (0.25, 0.6));
    pad(&def, "1", (-2.4, -1.75), side)?;
    pad(&def, "8", (-2.4, 1.75), side)?;
    pad(&def, "9", (-1.75, 2.4), end)?;
    pad(&def, "16", (1.75, 2.4), end)?;
    pad(&def, "17", (2.4, 1.75), side)?;
    pad(&def, "24", (2.4, -1.75), side)?;
    pad(&def, "25", (1.75, -2.4), end)?;
    pad(&def, "32", (-1.75, -2.4), end)
}

/// TI DSG0008A.
#[test]
fn dfn8_matches_the_dsg0008a_land_pattern() -> Result<(), String> {
    let def = build("dfn", 0.5, 8, (2.0, 2.0), 0.0)?;
    pads(
        &def,
        (0.5, 0.25),
        &[
            (-0.95, -0.75),
            (-0.95, -0.25),
            (-0.95, 0.25),
            (-0.95, 0.75),
            (0.95, 0.75),
            (0.95, 0.25),
            (0.95, -0.25),
            (0.95, -0.75),
        ],
    )
}

#[test]
fn pads_of_neighbouring_sides_never_touch() -> Result<(), String> {
    let def = build("qfn", 0.65, 16, (3.0, 3.0), 0.0)?;
    for a in &def.pads {
        for b in def.pads.iter().filter(|b| b.number > a.number) {
            let apart_x = (a.position.x - b.position.x).abs() - (a.size.x + b.size.x) / 2.0;
            let apart_y = (a.position.y - b.position.y).abs() - (a.size.y + b.size.y) / 2.0;
            assert!(
                apart_x > 0.0 || apart_y > 0.0,
                "pads {} and {} overlap",
                a.number,
                b.number
            );
        }
    }
    Ok(())
}

#[test]
fn the_pin_one_dot_is_not_hidden_under_the_body() -> Result<(), String> {
    for (family, pitch, count, body) in [
        ("qfn", 0.5, 32, (5.0, 5.0)),
        ("qfp", 0.5, 48, (7.0, 7.0)),
        ("dfn", 0.5, 8, (2.0, 2.0)),
    ] {
        let def = build(family, pitch, count, body, 0.0)?;
        let (at, ink) = def
            .graphics
            .iter()
            .find_map(|graphic| match graphic {
                Graphic::Circle {
                    center,
                    radius,
                    width,
                    ..
                } => Some((*center, radius + width / 2.0)),
                _ => None,
            })
            .ok_or("there is no pin 1 dot")?;
        assert!(
            at.x.abs() - ink > body.0 / 2.0 || at.y.abs() - ink > body.1 / 2.0,
            "{family}: the dot is under the body"
        );
        assert!(at.x < 0.0 && at.y < 0.0, "{family}: the dot is by pin 1");
        for p in &def.pads {
            let x = ((at.x - p.position.x).abs() - p.size.x / 2.0).max(0.0);
            let y = ((at.y - p.position.y).abs() - p.size.y / 2.0).max(0.0);
            assert!(
                x.hypot(y) - ink >= 0.2,
                "{family}: the dot crowds pad {}",
                p.number
            );
        }
    }
    Ok(())
}

/// The library check asks for pin 1 and its mark in the top left quadrant.
#[test]
fn pin_one_is_where_the_library_check_looks_for_it() -> Result<(), String> {
    for (family, pitch, count, body) in [
        ("dip", 2.54, 8, (9.27, 6.35)),
        ("sot", 0.95, 3, (2.9, 1.3)),
        ("sot", 0.95, 6, (2.9, 1.6)),
        ("soic", 1.27, 8, (4.9, 3.9)),
        ("tssop", 0.65, 14, (5.0, 4.4)),
        ("ssop", 0.65, 14, (6.2, 5.3)),
        ("msop", 0.65, 8, (3.0, 3.0)),
        ("qfp", 0.5, 48, (7.0, 7.0)),
        ("qfn", 0.5, 32, (5.0, 5.0)),
        ("dfn", 0.5, 8, (2.0, 2.0)),
    ] {
        let def = build(family, pitch, count, body, 0.0)?;
        let found = check_footprint(&def);
        assert!(
            !found.iter().any(|f| f.code.starts_with("lib_pin1")),
            "{family}: {found:?}"
        );
    }
    Ok(())
}

#[test]
fn no_generated_footprint_runs_clockwise() -> Result<(), String> {
    for (family, pitch, count, body, span) in [
        ("dip", 2.54, 8, (9.27, 6.35), 0.0),
        ("sot", 0.95, 3, (2.9, 1.3), 0.0),
        ("sot", 0.95, 5, (2.9, 1.6), 0.0),
        ("soic", 1.27, 8, (4.9, 3.9), 0.0),
        ("tssop", 0.65, 14, (5.0, 4.4), 0.0),
        ("ssop", 0.65, 14, (6.2, 5.3), 0.0),
        ("msop", 0.65, 8, (3.0, 3.0), 0.0),
        ("qfp", 0.5, 48, (7.0, 7.0), 9.0),
        ("qfn", 0.5, 32, (5.0, 5.0), 0.0),
        ("dfn", 0.5, 8, (2.0, 2.0), 0.0),
    ] {
        let def = build(family, pitch, count, body, span)?;
        assert!(
            !check_footprint(&def)
                .iter()
                .any(|f| f.code == "lib_pin_order_clockwise"),
            "{family}"
        );
    }
    let mut p = LandPatternParams {
        name: "PinOrderTest".into(),
        ..LandPatternParams::default()
    };
    p.body_length = 2.0;
    p.body_width = 1.25;
    let chip = generate_footprint("chip_2terminal", LandPatternDensity::Nominal, &p)?;
    assert!(
        !check_footprint(&chip)
            .iter()
            .any(|f| f.code == "lib_pin_order_clockwise")
    );
    p.pitch = 2.54;
    p.pin_count = 6;
    let header = generate_footprint("header_single", LandPatternDensity::Nominal, &p)?;
    assert!(
        !check_footprint(&header)
            .iter()
            .any(|f| f.code == "lib_pin_order_clockwise")
    );
    p.pin_count = 10;
    p.row_spacing = 2.54;
    let dual = generate_footprint("header_double", LandPatternDensity::Nominal, &p)?;
    assert!(
        !check_footprint(&dual)
            .iter()
            .any(|f| f.code == "lib_pin_order_clockwise")
    );
    p.pitch = 0.8;
    p.grid_rows = 10;
    p.grid_cols = 10;
    p.body_length = 8.0;
    p.body_width = 8.0;
    let bga = generate_footprint("bga", LandPatternDensity::Nominal, &p)?;
    assert!(
        !check_footprint(&bga)
            .iter()
            .any(|f| f.code == "lib_pin_order_clockwise")
    );
    Ok(())
}

#[test]
fn a_lead_span_inside_the_body_is_refused() {
    let refused = build("soic", 1.27, 8, (4.9, 3.9), 3.0);
    assert!(
        matches!(&refused, Err(message) if message.contains("lead span")),
        "a span narrower than the body cannot be right"
    );
}
