//! Tantalum molded land patterns match IPC nominal references (issue #1868).

use pcbcraft_geom::Point;
use pcbcraft_library::{
    FootprintDefinition, Graphic, LandPatternDensity, LandPatternParams, POLAR_CAP_PINOUTS,
    TANTALUM_CASES, generate_footprint, generate_tantalum,
};

/// IPC-7351 fabrication text prefix for moulded polarised chip capacitors.
const MOLDED_POLARISED_CAP_FAB_PREFIX: &str = "CAPMP";

const TOL: f64 = 0.01;

fn tantalum_params(body_l: f64, body_w: f64) -> LandPatternParams {
    LandPatternParams {
        name: "GEN-TANT-TEST".into(),
        body_length: body_l,
        body_width: body_w,
        ..LandPatternParams::default()
    }
}

fn footprint_with_fab_text(text: &str) -> FootprintDefinition {
    FootprintDefinition {
        graphics: vec![Graphic::Text {
            position: Point::new(0.0, 0.0),
            angle: 0.0,
            text: text.into(),
            size: Point::new(0.5, 0.5),
            layer: "F.Fab".into(),
        }],
        ..FootprintDefinition::default()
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

/// First fabrication name label on `F.Fab`, without checking the IPC prefix.
fn fab_ipc_name(def: &FootprintDefinition) -> Option<&str> {
    def.graphics.iter().find_map(|g| {
        if let Graphic::Text { text, layer, .. } = g
            && layer == "F.Fab"
        {
            Some(text.as_str())
        } else {
            None
        }
    })
}

fn assert_molded_polarised_cap_fab_label(label: &str, context: &str) -> Result<(), String> {
    if label.starts_with("CAPC") {
        return Err(format!(
            "{context} fab text must not use the unpolarised chip capacitor prefix, got {label}"
        ));
    }
    if label.contains("RESC") {
        return Err(format!(
            "{context} fab text must not name a resistor, got {label}"
        ));
    }
    if !label.starts_with(MOLDED_POLARISED_CAP_FAB_PREFIX) {
        return Err(format!(
            "{context} fab text should start with {MOLDED_POLARISED_CAP_FAB_PREFIX}, got {label}"
        ));
    }
    if !label.contains('X') {
        return Err(format!(
            "{context} fab text should follow moulded polarised capacitor metric pattern, got {label}"
        ));
    }
    if label.contains("X70") {
        return Err(format!(
            "{context} must not use the chip resistor height placeholder, got {label}"
        ));
    }
    Ok(())
}

fn assert_pad_nominal(
    def: &FootprintDefinition,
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
fn fab_ipc_name_returns_fabrication_text_without_capmp_filter() {
    let def = footprint_with_fab_text("CAPC1608X70N");
    assert_eq!(fab_ipc_name(&def), Some("CAPC1608X70N"));
}

#[test]
fn label_with_capc_prefix_fails_assertion_and_shows_actual_text() -> Result<(), String> {
    let label = "CAPC3216X18N";
    let err = match assert_molded_polarised_cap_fab_label(label, "case A") {
        Ok(()) => return Err("prefix check should fail for CAPC fabrication text".into()),
        Err(e) => e,
    };
    if !err.contains(label) {
        return Err(format!("error should show the fabrication text, got {err}"));
    }
    if !err.contains("unpolarised chip capacitor") {
        return Err(format!("error should name the CAPC rule, got {err}"));
    }
    Ok(())
}

#[test]
fn label_with_resc_prefix_fails_assertion_and_shows_actual_text() -> Result<(), String> {
    let label = "RESC1608X70N";
    let err = match assert_molded_polarised_cap_fab_label(label, "case A") {
        Ok(()) => return Err("prefix check should fail for RESC fabrication text".into()),
        Err(e) => e,
    };
    if !err.contains(label) {
        return Err(format!("error should show the fabrication text, got {err}"));
    }
    if !err.contains("resistor") {
        return Err(format!("error should name the RESC rule, got {err}"));
    }
    Ok(())
}

#[test]
fn every_tantalum_case_matches_ipc_nominal_pads_and_polarised_cap_fab_text() -> Result<(), String> {
    let refs: [(&str, f64, f64, f64, f64, f64, u32); 4] = [
        ("A", 3.2, 1.6, 1.35, 1.4, 1.35, 180),
        ("B", 3.5, 2.8, 1.5375, 1.325, 2.35, 210),
        ("C", 6.0, 3.2, 2.4625, 2.075, 2.35, 280),
        ("D", 7.3, 4.3, 3.1125, 2.075, 2.55, 310),
    ];
    for (case, body_l, body_w, cx, pl, pw, height_hundredths) in refs {
        let def = generate_footprint(
            "tantalum_molded",
            LandPatternDensity::Nominal,
            &tantalum_params(body_l, body_w),
        )?;
        assert_pad_nominal(&def, cx, pl, pw)?;
        let label = fab_ipc_name(&def)
            .ok_or_else(|| format!("case {case} missing F.Fab fabrication name text"))?;
        assert_molded_polarised_cap_fab_label(label, &format!("case {case}"))?;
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
        let label =
            fab_ipc_name(&def).ok_or_else(|| "missing F.Fab fabrication name text".to_string())?;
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
        let label = fab_ipc_name(&part.footprint)
            .ok_or_else(|| format!("case {case} missing F.Fab fabrication name text"))?;
        assert_molded_polarised_cap_fab_label(label, &format!("case {case}"))?;
    }
    Ok(())
}
