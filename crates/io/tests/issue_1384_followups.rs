//! Regression checks from the review follow-ups in issue #1384.

#[test]
fn footprint_handedness_keeps_pad_length_before_thermal_size() -> Result<(), String> {
    let src = include_str!("footprint_handedness.rs");
    if src.contains("thermal_size: 0.0,\n        pad_length:") {
        return Err(
            "pad_length must appear before thermal_size in LandPatternParams literals".into(),
        );
    }
    if !src.contains("pad_length: 0.0") {
        return Err("footprint_handedness should set pad_length on generated family params".into());
    }
    let pad = src
        .find("pad_length: 0.0")
        .ok_or("pad_length field not found")?;
    let thermal = src
        .find("thermal_size: 0.0")
        .ok_or("thermal_size field not found")?;
    if pad > thermal {
        return Err("pad_length must come before thermal_size in the source file".into());
    }
    Ok(())
}
