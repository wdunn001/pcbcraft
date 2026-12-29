//! `part.place` must keep separate library symbols when two polar capacitor pinouts differ.

use pcbcraft_engine::Session;
use pcbcraft_library::{POLAR_CAP_PINOUTS, generate_electrolytic};
use serde_json::json;

fn place_on_schematic(
    s: &mut Session,
    part: &pcbcraft_library::GeneratedPolarCap,
    x: f64,
) -> Result<(), String> {
    let symbol = serde_json::to_value(&part.symbol).map_err(|e| e.to_string())?;
    let footprint = serde_json::to_value(&part.footprint).map_err(|e| e.to_string())?;
    s.execute(
        "part.place",
        json!({
            "target": "schematic",
            "position": {"x": x, "y": 20.0},
            "symbol": symbol,
            "footprint": footprint,
        }),
        None,
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

fn pin_one_name(symbol: &pcbcraft_library::SymbolDefinition) -> Result<&str, String> {
    symbol
        .pins
        .iter()
        .find(|p| p.number == "1")
        .map(|p| p.name.as_str())
        .ok_or_else(|| "symbol pin 1 is missing".into())
}

#[test]
fn placing_both_electrolytic_pinouts_keeps_two_library_symbols_and_footprints() -> Result<(), String>
{
    let first = generate_electrolytic(10e-6, "16 V", "P2.5", POLAR_CAP_PINOUTS[0].id)?;
    let second = generate_electrolytic(10e-6, "16 V", "P2.5", POLAR_CAP_PINOUTS[1].id)?;
    assert_ne!(
        first.generic_name, second.generic_name,
        "each pinout needs its own library name"
    );

    let mut s = Session::default();
    place_on_schematic(&mut s, &first, 20.0)?;
    place_on_schematic(&mut s, &second, 40.0)?;

    assert_eq!(
        s.project.library.symbols.len(),
        2,
        "the second place must not replace the first symbol"
    );
    assert_eq!(
        s.project.library.footprints.len(),
        2,
        "the second place must not replace the first footprint"
    );

    let sym_a = s
        .project
        .library
        .symbols
        .iter()
        .find(|sym| sym.name == first.generic_name)
        .ok_or("the positive-on-pad-1 symbol is missing from the library")?;
    let sym_b = s
        .project
        .library
        .symbols
        .iter()
        .find(|sym| sym.name == second.generic_name)
        .ok_or("the positive-on-pad-2 symbol is missing from the library")?;

    assert_eq!(pin_one_name(sym_a)?, "+");
    assert_eq!(pin_one_name(sym_b)?, "-");
    Ok(())
}
