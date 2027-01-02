//! Tantalum molded land patterns match IPC nominal references (issue #1868).

use pcbcraft_library::{
    Graphic, LandPatternDensity, LandPatternParams, POLAR_CAP_PINOUTS, TANTALUM_CASES,
    generate_footprint, generate_tantalum,
};

/// IPC-7351 fabrication text prefix for moulded polarised chip capacitors.
const MOLDED_POLARISED_CAP_FAB_PREFIX: &str = "CAPMP";

const TOL: f64 = 0.01;

fn tantalum_case_nominals() -> [(&'static str, f64, f64, f64, f64, f64, u32); 4] {
    [
        ("A", 3.2, 1.6, 1.35, 1.4, 1.35, 180),
        ("B", 3.5, 2.8, 1.5375, 1.325, 2.35, 210),
        ("C", 6.0, 3.2, 2.4625, 2.075, 2.35, 280),
        ("D", 7.3, 4.3, 3.1125, 2.075, 2.55, 310),
    ]
}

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

fn fab_ipc_name(def: &pcbcraft_library::FootprintDefinition) -> Option<&str> {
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

fn assert_pad_nominal(
    def: &pcbcraft_library::FootprintDefinition,
    center_x: f64,
    pad_l: f64,
    pad_w: f64,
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
    }
    Ok(())
}

#[test]
fn every_tantalum_case_matches_ipc_nominal_pads_and_polarised_cap_fab_text() -> Result<(), String> {
    for (case, body_l, body_w, cx, pl, pw, height_hundredths) in tantalum_case_nominals() {
        let def = generate_footprint(
            "tantalum_molded",
            LandPatternDensity::Nominal,
            &tantalum_params(body_l, body_w),
        )?;
        assert_pad_nominal(&def, cx, pl, pw)?;
        let label = fab_ipc_name(&def).ok_or_else(|| {
            format!("case {case} missing {MOLDED_POLARISED_CAP_FAB_PREFIX} fab text")
        })?;
        assert!(
            label.starts_with(MOLDED_POLARISED_CAP_FAB_PREFIX),
            "case {case} fab text should start with {MOLDED_POLARISED_CAP_FAB_PREFIX}"
        );
        assert!(
            label.contains('X'),
            "fab text should follow moulded polarised capacitor metric pattern"
        );
        assert!(!label.contains("RESC"), "fab text must not name a resistor");
        assert!(
            !label.starts_with("CAPC"),
            "fab text must not use the unpolarised chip capacitor prefix"
        );
        assert!(
            !label.contains("X70"),
            "case {case} must not use the chip resistor height placeholder"
        );
        let height = fab_height_hundredths(label)
            .ok_or_else(|| format!("case {case} fab text missing height field after X"))?;
        if height != height_hundredths {
            return Err(format!(
                "case {case} height field expected {height_hundredths:02} got {height:02}"
            ));
        }
    }
    Ok(())
}

#[test]
fn each_tantalum_case_a_to_d_uses_its_own_height_in_fabrication_text() -> Result<(), String> {
    let cases: [(f64, f64, u32); 4] = [
        (3.2, 1.6, 180),
        (3.5, 2.8, 210),
        (6.0, 3.2, 280),
        (7.3, 4.3, 310),
    ];
    for (body_l, body_w, height_hundredths) in cases {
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
    for (case, _, _, cx, pl, pw, _) in tantalum_case_nominals() {
        let part = generate_tantalum(2.2e-6, "10 V", case, POLAR_CAP_PINOUTS[0].id)?;
        assert_pad_nominal(&part.footprint, cx, pl, pw)?;
        let label = fab_ipc_name(&part.footprint).ok_or_else(|| {
            format!("case {case} missing {MOLDED_POLARISED_CAP_FAB_PREFIX} fab text")
        })?;
        assert!(label.starts_with(MOLDED_POLARISED_CAP_FAB_PREFIX));
    }
    Ok(())
}

#[test]
fn generated_tantalum_part_footprint_pad_centres_and_sizes_are_checked() -> Result<(), String> {
    for (case, _, _, cx, pl, pw, _) in tantalum_case_nominals() {
        let part = generate_tantalum(2.2e-6, "10 V", case, POLAR_CAP_PINOUTS[0].id)?;
        assert_pad_nominal(&part.footprint, cx, pl, pw)?;
    }
    Ok(())
}

#[test]
fn generated_tantalum_cases_a_through_d_are_covered() -> Result<(), String> {
    assert_eq!(TANTALUM_CASES.len(), tantalum_case_nominals().len());
    for (case, _, _, cx, pl, pw, _) in tantalum_case_nominals() {
        if !TANTALUM_CASES.contains(&case) {
            return Err(format!(
                "nominal table includes case {case} missing from TANTALUM_CASES"
            ));
        }
        let part = generate_tantalum(2.2e-6, "10 V", case, POLAR_CAP_PINOUTS[0].id)?;
        assert_pad_nominal(&part.footprint, cx, pl, pw)?;
    }
    Ok(())
}

#[test]
fn wrong_case_body_size_fails_pad_nominal_check() -> Result<(), String> {
    let part = generate_tantalum(2.2e-6, "10 V", "A", POLAR_CAP_PINOUTS[0].id)?;
    let b_nominals = tantalum_case_nominals()
        .into_iter()
        .find(|(case, ..)| *case == "B")
        .ok_or("missing case B in nominal table")?;
    let (_, _, _, cx, pl, pw, _) = b_nominals;
    if assert_pad_nominal(&part.footprint, cx, pl, pw).is_ok() {
        return Err("case A footprint must not match case B pad centres and sizes".to_string());
    }
    Ok(())
}
