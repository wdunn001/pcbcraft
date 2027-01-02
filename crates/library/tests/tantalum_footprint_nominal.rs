//! Tantalum molded land patterns match IPC nominal CAPMP references (issues #1868, #2680).

use pcbcraft_library::{
    FootprintDefinition, Graphic, LandPatternDensity, LandPatternParams, POLAR_CAP_PINOUTS,
    TANTALUM_CASES, generate_footprint, generate_tantalum,
};

const FOOTPRINT_GENERATE_SRC: &str = include_str!("../src/footprint_generate.rs");

/// IPC-7351 fabrication text prefix for moulded polarised chip capacitors.
const MOLDED_POLARISED_CAP_FAB_PREFIX: &str = "CAPMP";

const TOL: f64 = 0.01;
const RATIO_TOL: f64 = 1e-6;

/// One IPC-7351B nominal CAPMP row: pattern name, body size, pad geometry, roundrect, height hundredths.
type IpcNominalCapmpRow = (&'static str, f64, f64, f64, f64, f64, f64, u32);

/// IPC-7351B nominal CAPMP land patterns (density level B) for cases A to D.
const IPC_NOMINAL_CAPMP: [IpcNominalCapmpRow; 4] = [
    ("CAPMP3216X18N", 3.2, 1.6, 1.35, 1.4, 1.35, 0.185185, 180),
    (
        "CAPMP3528X21N",
        3.5,
        2.8,
        1.5375,
        1.325,
        2.35,
        0.188679,
        210,
    ),
    (
        "CAPMP6032X28N",
        6.0,
        3.2,
        2.4625,
        2.075,
        2.35,
        0.120482,
        280,
    ),
    (
        "CAPMP7343X31N",
        7.3,
        4.3,
        3.1125,
        2.075,
        2.55,
        0.120482,
        310,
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

fn footprint_matches_ipc_row(row: usize) -> Result<(), String> {
    let (pattern, body_l, body_w, cx, pl, pw, rr, height_hundredths) = IPC_NOMINAL_CAPMP[row];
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
    if !doc.contains("IPC-7351B") {
        return Err("tantalum_nominal_pads doc must name IPC-7351B".into());
    }
    for (pattern, ..) in IPC_NOMINAL_CAPMP {
        if !doc.contains(pattern) {
            return Err(format!(
                "tantalum_nominal_pads doc must cite the {pattern} land pattern"
            ));
        }
    }
    Ok(())
}

#[test]
fn tantalum_case_a_pads_match_cited_source() -> Result<(), String> {
    footprint_matches_ipc_row(0)
}

#[test]
fn tantalum_case_b_pads_match_cited_source() -> Result<(), String> {
    footprint_matches_ipc_row(1)
}

#[test]
fn tantalum_case_c_pads_match_cited_source() -> Result<(), String> {
    footprint_matches_ipc_row(2)
}

#[test]
fn tantalum_case_d_pads_match_cited_source() -> Result<(), String> {
    footprint_matches_ipc_row(3)
}

#[test]
fn tantalum_pad_deltas_are_documented_when_not_equal_to_source() -> Result<(), String> {
    let doc = doc_before("fn tantalum_nominal_pads(")?;
    let implementation = FOOTPRINT_GENERATE_SRC
        .split("fn tantalum_nominal_pads(")
        .nth(1)
        .ok_or_else(|| "missing tantalum_nominal_pads body".to_string())?;
    for (pattern, .., cx, pl, pw, rr, _) in IPC_NOMINAL_CAPMP {
        let cited = format!("({cx}, {pl}, {pw}, {rr})");
        let cited_alt = format!("({cx}, {pl}, {pw}, {rr}) // {pattern}");
        if implementation.contains(&cited) || implementation.contains(&cited_alt) {
            continue;
        }
        if !doc.contains("differs") && !doc.contains("exception") {
            return Err(format!(
                "{pattern} pad tuple in code does not match cited IPC values and the doc does not explain a delta"
            ));
        }
    }
    Ok(())
}

#[test]
fn every_tantalum_case_matches_ipc_nominal_pads_and_polarised_cap_fab_text() -> Result<(), String> {
    for i in 0..IPC_NOMINAL_CAPMP.len() {
        footprint_matches_ipc_row(i)?;
    }
    Ok(())
}

#[test]
fn each_tantalum_case_a_to_d_uses_its_own_height_in_fabrication_text() -> Result<(), String> {
    for (_, body_l, body_w, _, _, _, _, height_hundredths) in IPC_NOMINAL_CAPMP {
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
