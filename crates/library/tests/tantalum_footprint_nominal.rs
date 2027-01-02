//! Tantalum molded land patterns cite checkable reference footprints (issues #1868, #2680).

use pcbcraft_library::{
    FootprintDefinition, Graphic, LandPatternDensity, LandPatternParams, POLAR_CAP_PINOUTS,
    TANTALUM_CASES, generate_footprint, generate_tantalum, read_footprint,
};

const FOOTPRINT_GENERATE_SRC: &str = include_str!("../src/footprint_generate.rs");

/// IPC-7351 fabrication text prefix for moulded polarised chip capacitors.
const MOLDED_POLARISED_CAP_FAB_PREFIX: &str = "CAPMP";

const TOL: f64 = 0.01;
const RATIO_TOL: f64 = 1e-6;
const REF_TOL: f64 = 1e-9;

/// Fabrication label stem (without density suffix), body size, and height hundredths for each case.
type DocumentedFabRow = (&'static str, f64, f64, u32);

const DOCUMENTED_FAB: [DocumentedFabRow; 4] = [
    ("CAPMP03200160X180", 3.2, 1.6, 180),
    ("CAPMP03500280X210", 3.5, 2.8, 210),
    ("CAPMP06000320X280", 6.0, 3.2, 280),
    ("CAPMP07300430X310", 7.3, 4.3, 310),
];

const REFERENCE_FIXTURES: [(&str, &str); 4] = [
    (
        "a",
        include_str!("fixtures/tantalum_molded_reference_case_a.kicad_mod"),
    ),
    (
        "b",
        include_str!("fixtures/tantalum_molded_reference_case_b.kicad_mod"),
    ),
    (
        "c",
        include_str!("fixtures/tantalum_molded_reference_case_c.kicad_mod"),
    ),
    (
        "d",
        include_str!("fixtures/tantalum_molded_reference_case_d.kicad_mod"),
    ),
];

fn tantalum_params(body_l: f64, body_w: f64) -> LandPatternParams {
    LandPatternParams {
        name: "GEN-TANT-TEST".into(),
        body_length: body_l,
        body_width: body_w,
        ..LandPatternParams::default()
    }
}

fn fab_height_hundredths(label: &str) -> Option<u32> {
    let after_x = label.split('X').nth(1)?;
    let digits: String = after_x.chars().take_while(|c| c.is_ascii_digit()).collect();
    if (2..=3).contains(&digits.len()) {
        digits.parse().ok()
    } else {
        None
    }
}

fn fab_ipc_name(def: &FootprintDefinition) -> Option<&str> {
    def.graphics.iter().find_map(|g| {
        if let Graphic::Text { text, layer, .. } = g
            && layer == "F.Fab"
            && text.starts_with(MOLDED_POLARISED_CAP_FAB_PREFIX)
        {
            Some(text.as_str())
        } else {
            None
        }
    })
}

fn doc_before(needle: &str) -> Result<&'static str, String> {
    let idx = FOOTPRINT_GENERATE_SRC
        .find(needle)
        .ok_or_else(|| format!("could not find {needle}"))?;
    let head = &FOOTPRINT_GENERATE_SRC[..idx];
    let start = head.rfind("\n\n").map(|i| i + 2).unwrap_or(0);
    Ok(&head[start..])
}

fn pad_tuple_from_reference(source: &str) -> Result<(f64, f64, f64, f64), String> {
    let def = read_footprint(source).map_err(|e| e.to_string())?;
    assert_eq!(def.pads.len(), 2, "reference footprint needs two pads");
    let pad = def
        .pads
        .iter()
        .find(|p| p.number == "1")
        .ok_or_else(|| "reference footprint missing pad 1".to_string())?;
    let center_x = pad.position.x.abs();
    let pad_l = pad.size.x;
    let pad_w = pad.size.y;
    let roundrect = pad.roundrect_ratio.ok_or_else(|| {
        "reference footprint pad 1 must carry a roundrect corner ratio".to_string()
    })?;
    Ok((center_x, pad_l, pad_w, roundrect))
}

fn assert_pad_nominal(
    def: &FootprintDefinition,
    center_x: f64,
    pad_l: f64,
    pad_w: f64,
    roundrect: f64,
) -> Result<(), String> {
    assert_eq!(def.pads.len(), 2, "tantalum footprint needs two pads");
    for (pad, sign) in [(0, -1.0_f64), (1, 1.0)] {
        let p = &def.pads[pad];
        let cx = sign * center_x;
        if (p.position.x - cx).abs() > TOL {
            return Err(format!(
                "pad {} centre x expected {cx} got {}",
                p.number, p.position.x
            ));
        }
        if (p.size.x - pad_l).abs() > TOL {
            return Err(format!(
                "pad {} length expected {pad_l} got {}",
                p.number, p.size.x
            ));
        }
        if (p.size.y - pad_w).abs() > TOL {
            return Err(format!(
                "pad {} width expected {pad_w} got {}",
                p.number, p.size.y
            ));
        }
        let ratio = p
            .roundrect_ratio
            .ok_or_else(|| format!("pad {} must carry a roundrect corner ratio", p.number))?;
        if (ratio - roundrect).abs() > RATIO_TOL {
            return Err(format!(
                "pad {} roundrect ratio expected {roundrect} got {ratio}",
                p.number
            ));
        }
    }
    Ok(())
}

fn footprint_matches_reference_row(row: usize) -> Result<(), String> {
    let (fab_stem, body_l, body_w, height_hundredths) = DOCUMENTED_FAB[row];
    let (_, source) = REFERENCE_FIXTURES[row];
    let (cx, pl, pw, rr) = pad_tuple_from_reference(source)?;
    let pattern = format!("{fab_stem}N");
    let def = generate_footprint(
        "tantalum_molded",
        LandPatternDensity::Nominal,
        &tantalum_params(body_l, body_w),
    )?;
    assert_pad_nominal(&def, cx, pl, pw, rr)?;
    let label = fab_ipc_name(&def)
        .ok_or_else(|| format!("{pattern} missing {MOLDED_POLARISED_CAP_FAB_PREFIX} fab text"))?;
    assert!(
        label.starts_with(MOLDED_POLARISED_CAP_FAB_PREFIX),
        "{pattern} fab text should start with {MOLDED_POLARISED_CAP_FAB_PREFIX}"
    );
    assert!(!label.contains("RESC"), "fab text must not name a resistor");
    assert!(
        !label.starts_with("CAPC"),
        "fab text must not use the unpolarised chip capacitor prefix"
    );
    assert!(
        label.starts_with(fab_stem),
        "{pattern} fab text should start with {fab_stem}"
    );
    let height = fab_height_hundredths(label)
        .ok_or_else(|| format!("{pattern} fab text missing height field after X"))?;
    if height != height_hundredths {
        return Err(format!(
            "{pattern} height field expected {height_hundredths:02} got {height:02}"
        ));
    }
    Ok(())
}

#[test]
fn tantalum_nominal_pads_doc_cites_table_source() -> Result<(), String> {
    let doc = doc_before("fn tantalum_nominal_pads(")?;
    if !doc.contains("tantalum_molded_reference_case_a.kicad_mod") {
        return Err(
            "tantalum_nominal_pads doc must cite tantalum_molded_reference_case_a.kicad_mod".into(),
        );
    }
    if !doc.contains("match") {
        return Err(
            "tantalum_nominal_pads doc must state that pad values match the reference footprints"
                .into(),
        );
    }
    for (fab_stem, ..) in DOCUMENTED_FAB {
        if !doc.contains(fab_stem) {
            return Err(format!(
                "tantalum_nominal_pads doc must cite fabrication label {fab_stem}"
            ));
        }
    }
    Ok(())
}

#[test]
fn tantalum_case_a_pads_match_cited_source() -> Result<(), String> {
    footprint_matches_reference_row(0)
}

#[test]
fn tantalum_case_b_pads_match_cited_source() -> Result<(), String> {
    footprint_matches_reference_row(1)
}

#[test]
fn tantalum_case_c_pads_match_cited_source() -> Result<(), String> {
    footprint_matches_reference_row(2)
}

#[test]
fn tantalum_case_d_pads_match_cited_source() -> Result<(), String> {
    footprint_matches_reference_row(3)
}

#[test]
fn tantalum_pad_deltas_are_documented_when_not_equal_to_source() -> Result<(), String> {
    let doc = doc_before("fn tantalum_nominal_pads(")?;
    let implementation = FOOTPRINT_GENERATE_SRC
        .split("fn tantalum_nominal_pads(")
        .nth(1)
        .ok_or_else(|| "missing tantalum_nominal_pads body".to_string())?;
    for (i, (letter, source)) in REFERENCE_FIXTURES.iter().enumerate() {
        let (ref_cx, ref_pl, ref_pw, ref_rr) = pad_tuple_from_reference(source)?;
        let (_, body_l, body_w, _) = DOCUMENTED_FAB[i];
        let def = generate_footprint(
            "tantalum_molded",
            LandPatternDensity::Nominal,
            &tantalum_params(body_l, body_w),
        )?;
        let pad = def
            .pads
            .iter()
            .find(|p| p.number == "1")
            .ok_or_else(|| "generated footprint missing pad 1".to_string())?;
        let cx = pad.position.x.abs();
        let pl = pad.size.x;
        let pw = pad.size.y;
        let rr = pad
            .roundrect_ratio
            .ok_or_else(|| "generated pad 1 must carry a roundrect corner ratio".to_string())?;
        let differs = (ref_cx - cx).abs() > REF_TOL
            || (ref_pl - pl).abs() > REF_TOL
            || (ref_pw - pw).abs() > REF_TOL
            || (ref_rr - rr).abs() > REF_TOL;
        if !differs {
            continue;
        }
        let cited = format!("({cx}, {pl}, {pw}, {rr})");
        let cited_alt = format!("({cx}, {pl}, {pw}, {rr}) //");
        if implementation.contains(&cited) || implementation.contains(&cited_alt) {
            if !doc.contains("differs") {
                return Err(format!(
                    "reference case {letter} pad tuple differs from implementation but the doc does not say differs"
                ));
            }
            continue;
        }
        if !doc.contains("differs") && !doc.contains("exception") {
            return Err(format!(
                "reference case {letter} pad tuple differs and the doc does not explain it"
            ));
        }
    }
    Ok(())
}

#[test]
fn every_tantalum_case_matches_ipc_nominal_pads_and_polarised_cap_fab_text() -> Result<(), String> {
    for i in 0..DOCUMENTED_FAB.len() {
        footprint_matches_reference_row(i)?;
    }
    Ok(())
}

#[test]
fn each_tantalum_case_a_to_d_uses_its_own_height_in_fabrication_text() -> Result<(), String> {
    for (_, body_l, body_w, height_hundredths) in DOCUMENTED_FAB {
        let def = generate_footprint(
            "tantalum_molded",
            LandPatternDensity::Nominal,
            &tantalum_params(body_l, body_w),
        )?;
        let label = fab_ipc_name(&def)
            .ok_or_else(|| format!("missing {MOLDED_POLARISED_CAP_FAB_PREFIX} fab text"))?;
        let height = fab_height_hundredths(label).ok_or("missing height field in fab text")?;
        if height != height_hundredths {
            return Err(format!(
                "body {body_l} x {body_w} expected height {height_hundredths:02} got {height:02}"
            ));
        }
    }
    Ok(())
}

#[test]
fn generated_tantalum_parts_use_molded_lands_not_resistor_chip() -> Result<(), String> {
    for case in TANTALUM_CASES {
        let part = generate_tantalum(2.2e-6, "10 V", case, POLAR_CAP_PINOUTS[0].id)?;
        let label = fab_ipc_name(&part.footprint).ok_or_else(|| {
            format!("case {case} missing {MOLDED_POLARISED_CAP_FAB_PREFIX} fab text")
        })?;
        assert!(label.starts_with(MOLDED_POLARISED_CAP_FAB_PREFIX));
    }
    Ok(())
}
