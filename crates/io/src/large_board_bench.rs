//! Synthetic board with five thousand identical placed parts (10k pads) for
//! large-board performance benchmarks.

use pcbcraft_doc::{Component, Footprint, Id, Net, Pad, Project};
use pcbcraft_geom::Point;
use pcbcraft_library::FootprintDefinition;

const PARTS: usize = 5000;
const COLS: usize = 100;
const PITCH_MM: f64 = 3.0;
const ORIGIN_X: f64 = 8.0;
const ORIGIN_Y: f64 = 8.0;

fn chip_pad(number: &str, x: f64, y: f64) -> Pad {
    Pad {
        number: number.into(),
        offset: Point::new(x, y),
        diameter: 0.5,
        net: (number == "1").then_some(1),
        castellated: None,
        geometry: Some(pcbcraft_library::FootprintPad {
            number: number.into(),
            pad_type: "smd".into(),
            shape: "roundrect".into(),
            position: Point::new(x, y),
            rotation: 0.0,
            size: Point::new(0.5, 0.8),
            layers: vec!["F.Cu".into()],
            drill: None,
            roundrect_ratio: None,
            raw_source: String::new(),
            chamfer: None,
            polygon: Vec::new(),
        }),
    }
}

/// A square board carrying five thousand identical two-pad footprints (10k pads).
pub fn bench_project_10k_pads() -> Project {
    let mut p = Project::default();
    p.board.width = ORIGIN_X * 2.0 + PITCH_MM * (COLS as f64 - 1.0) + 8.0;
    p.board.height = ORIGIN_Y * 2.0 + PITCH_MM * ((PARTS / COLS) as f64 - 1.0) + 8.0;
    p.board.thickness = 1.6;
    p.nets.push(Net {
        id: 1,
        name: "GND".into(),
        ..Net::default()
    });
    let definition = FootprintDefinition {
        name: "R_0402".into(),
        description: String::new(),
        keywords: String::new(),
        pads: vec![
            pcbcraft_library::FootprintPad {
                number: "1".into(),
                pad_type: "smd".into(),
                shape: "roundrect".into(),
                position: Point::new(-0.3, 0.0),
                rotation: 0.0,
                size: Point::new(0.5, 0.8),
                layers: vec!["F.Cu".into()],
                drill: None,
                roundrect_ratio: None,
                raw_source: String::new(),
                chamfer: None,
                polygon: Vec::new(),
            },
            pcbcraft_library::FootprintPad {
                number: "2".into(),
                pad_type: "smd".into(),
                shape: "roundrect".into(),
                position: Point::new(0.3, 0.0),
                rotation: 0.0,
                size: Point::new(0.5, 0.8),
                layers: vec!["F.Cu".into()],
                drill: None,
                roundrect_ratio: None,
                raw_source: String::new(),
                chamfer: None,
                polygon: Vec::new(),
            },
        ],
        graphics: vec![],
        model: None,
        rules: None,
        raw_source: String::new(),
        unsupported: vec![],
        box_body: Default::default(),
        source: None,
        retained: Default::default(),
    };
    for index in 0..PARTS {
        let row = index / COLS;
        let col = index % COLS;
        let component_id: Id = 100 + index as u64;
        let footprint_id: Id = 10_000 + index as u64;
        let reference = format!("R{}", index + 1);
        p.components.push(Component {
            id: component_id,
            reference: reference.clone(),
            value: "10k".into(),
            kind: "resistor".into(),
            position: Point::new(0.0, 0.0),
            rotation: 0.0,
            pins: vec![
                pcbcraft_doc::Pin {
                    number: "1".into(),
                    name: "1".into(),
                    offset: Point::new(0.0, 0.0),
                    net: Some(1),
                    electrical_type: "passive".into(),
                    direction: None,
                    unit: 1,
                    appearances: Default::default(),
                },
                pcbcraft_doc::Pin {
                    number: "2".into(),
                    name: "2".into(),
                    offset: Point::new(0.0, 0.0),
                    net: None,
                    electrical_type: "passive".into(),
                    direction: None,
                    unit: 1,
                    appearances: Default::default(),
                },
            ],
            units: vec![],
            library_symbol: None,
            library_footprint: Some(pcbcraft_doc::LibraryFootprint {
                library: "bench".into(),
                definition: definition.clone(),
            }),
            fields: vec![],
            sourcing: Default::default(),
            sheet: 0,
            compliance: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
            instance: Default::default(),
            part: None,
            prototype: Default::default(),
        });
        p.board.footprints.push(Footprint {
            id: footprint_id,
            component: component_id,
            position: Point::new(
                ORIGIN_X + PITCH_MM * col as f64,
                ORIGIN_Y + PITCH_MM * row as f64,
            ),
            rotation: 0.0,
            locked: None,
            side: None,
            pads: vec![chip_pad("1", -0.3, 0.0), chip_pad("2", 0.3, 0.0)],
            preserved: Default::default(),
        });
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ten_thousand_pad_board_is_valid_and_has_ten_thousand_pads() -> Result<(), String> {
        let project = bench_project_10k_pads();
        // Five thousand parts is above the schematic item cap, so the cap is the
        // only complaint validation may raise; any other message is a defect.
        match project.validate() {
            Ok(()) => {}
            Err(message) if message.contains("schematic unit limit") => {}
            Err(message) => return Err(message),
        }
        assert_eq!(project.components.len(), 5000);
        assert_eq!(project.board.footprints.len(), 5000);
        let pads: usize = project.board.footprints.iter().map(|f| f.pads.len()).sum();
        assert_eq!(pads, 10_000);
        Ok(())
    }
}
