//! Reasonableness checks for via barrel ampacity.

use pcbcraft_calc::copper::{ViaCurrent, via_current_capacity};

type T = Result<(), String>;

#[test]
fn via_capacity_calculation_is_reasonable() -> T {
    let standard = via_current_capacity(ViaCurrent {
        drill: 0.3,
        plating: 25.0,
        length: 1.6,
        temperature_rise: 10.0,
        target_current: None,
    })
    .map_err(|e| e.to_string())?;
    assert!(
        (0.85..=1.05).contains(&standard),
        "0.3 mm drill at 10 K rise is near 1 A, got {standard}"
    );
    let larger = via_current_capacity(ViaCurrent {
        drill: 0.5,
        plating: 25.0,
        length: 1.6,
        temperature_rise: 10.0,
        target_current: None,
    })
    .map_err(|e| e.to_string())?;
    assert!(larger > standard, "a wider drill should carry more current");
    let hotter = via_current_capacity(ViaCurrent {
        temperature_rise: 20.0,
        ..Default::default()
    })
    .map_err(|e| e.to_string())?;
    assert!(
        hotter > standard,
        "a higher allowed rise should allow more current"
    );
    Ok(())
}
