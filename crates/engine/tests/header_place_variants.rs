//! Two generated header choices keep separate library entries when placed.

use pcbcraft_engine::Session;
use pcbcraft_library::{HeaderConnectorKind, HeaderGeneratorInput, HeaderPinout, generate_header};
use serde_json::json;

fn header_part(pinout: HeaderPinout) -> Result<pcbcraft_library::GeneratedHeader, String> {
    generate_header(&HeaderGeneratorInput {
        kind: HeaderConnectorKind::PinHeader,
        pitch_mm: 2.54,
        rows: 1,
        positions_per_row: 5,
        pinout,
        voltage_rating: None,
        current_rating: None,
        pin_pad_map: None,
    })
}

#[test]
fn placing_two_header_pinout_choices_keeps_both_symbols_and_footprints() -> Result<(), String> {
    let linear = header_part(HeaderPinout::Linear)?;
    let reverse = header_part(HeaderPinout::LinearReverse)?;
    assert_ne!(linear.name, reverse.name);

    let mut session = Session::default();
    let mut place = |part: &pcbcraft_library::GeneratedHeader| -> Result<(), String> {
        session
            .execute(
                "part.place",
                json!({
                    "target": "schematic",
                    "position": {"x": 20, "y": 20},
                    "symbol": part.symbol,
                    "footprint": part.footprint,
                }),
                None,
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    };
    place(&linear)?;
    place(&reverse)?;
    assert_eq!(
        session.project.library.symbols.len(),
        2,
        "each choice should keep its own symbol"
    );
    assert_eq!(
        session.project.library.footprints.len(),
        2,
        "each choice should keep its own footprint"
    );
    let names: Vec<_> = session
        .project
        .library
        .symbols
        .iter()
        .map(|s| s.name.clone())
        .collect();
    assert!(names.contains(&linear.name));
    assert!(names.contains(&reverse.name));
    Ok(())
}
