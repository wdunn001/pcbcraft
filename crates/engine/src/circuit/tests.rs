//! Stories of a current-sense amplifier with the shunt and capacitors its datasheet asks for.
use super::*;
use crate::Session;
use pcbcraft_doc::{Footprint, Layer, Pad, Track};
use pcbcraft_library::part_draft::{PartDraft, preview};
use pcbcraft_rules::{Finding, circuit_board_findings, circuit_findings};

const DRAFT: &str = include_str!("../../../library/fixtures/part_draft/ina180a1.json");
const CIRCUIT: &str = include_str!("../../../library/fixtures/part_draft/ina180a1-circuit.json");

fn bad(why: impl ToString) -> Error {
    Error::Invalid(why.to_string())
}

/// A design with the amplifier placed and nothing around it.
fn placed() -> Result<(Session, Id), Error> {
    let draft: PartDraft = serde_json::from_str(DRAFT).map_err(bad)?;
    let circuit: Circuit = serde_json::from_str(CIRCUIT).map_err(bad)?;
    let (symbol, footprint) = preview(&draft);
    let mut s = Session::default();
    s.execute(
        "library.place_online",
        json!({
            "symbol": symbol.ok_or_else(missing)?,
            "footprint": footprint.ok_or_else(missing)?,
            "target": "schematic",
            "position": {"x": 50.0, "y": 50.0},
            "part": {
                "id": 0, "manufacturer": "Texas Instruments", "mpn": "INA180A1IDBVR",
                "symbol": "x", "footprint": "x", "footprint_source": "generated",
                "package_key": {"family": "sot", "pin_count": 5, "pitch_mm": 0.95,
                    "body_length_mm": 2.9, "body_width_mm": 1.6, "lead_span_mm": 2.8},
                "circuit": circuit,
            },
        }),
        None,
    )?;
    let id = s.project.components.first().ok_or_else(missing)?.id;
    Ok((s, id))
}

fn codes(found: &[Finding]) -> Vec<(&str, &str)> {
    found
        .iter()
        .map(|f| (f.code, f.severity.as_str()))
        .collect()
}

fn value<'a>(s: &'a Session, reference: &str) -> Result<&'a str, Error> {
    s.project
        .components
        .iter()
        .find(|c| c.reference == reference)
        .map(|c| c.value.as_str())
        .ok_or_else(missing)
}

#[test]
fn a_bare_amplifier_is_reported_and_its_circuit_settles_it() -> Result<(), Error> {
    let (mut s, chip) = placed()?;
    let before = circuit_findings(&s.project);
    assert_eq!(
        codes(&before),
        [
            ("missing_companion", "error"),
            ("missing_companion", "error"),
            ("missing_companion", "info"),
            ("missing_companion", "info"),
        ]
    );
    assert!(before.iter().all(|f| f.message.contains("datasheet page")));
    let wires_before = s.project.wires.clone();
    let nets_before = s.project.nets.clone();
    let pins_before = s.project.component(chip).ok_or_else(missing)?.pins.clone();
    s.execute(
        "library.add_circuit",
        json!({"component": chip, "inputs": {"i_max": 5.0, "p_max": 0.25}}),
        None,
    )?;
    // 0.25 W at 5 A allows 10 milliohm.
    assert_eq!(value(&s, "R1")?, "0.01");
    assert_eq!(value(&s, "C1")?, "100nF");
    assert_eq!(codes(&circuit_findings(&s.project)), []);
    let amplifier = s.project.component(chip).ok_or_else(missing)?;
    assert!(amplifier.pins.iter().all(|p| p.net.is_some()));
    assert_eq!(s.project.wires.len(), 7, "each end is drawn to its pin");
    // One undo takes the whole circuit back.
    s.undo()?;
    assert_eq!(s.project.components.len(), 1);
    assert_eq!(s.project.wires, wires_before, "undo removes support wires");
    assert_eq!(s.project.nets, nets_before, "undo removes support nets");
    assert_eq!(
        s.project.component(chip).ok_or_else(missing)?.pins,
        pins_before,
        "undo restores the amplifier pin nets"
    );
    Ok(())
}

#[test]
fn only_the_picked_parts_are_added_and_none_twice() -> Result<(), Error> {
    let (mut s, chip) = placed()?;
    let ask = json!({"component": chip, "parts": ["shunt", "bypass"]});
    s.execute("library.add_circuit", ask.clone(), None)?;
    assert_eq!(s.project.components.len(), 3);
    assert!(s.execute("library.add_circuit", ask, None).is_err());
    assert_eq!(s.project.components.len(), 3);
    assert_eq!(
        codes(&circuit_findings(&s.project)),
        [("missing_companion", "info"), ("missing_companion", "info")]
    );
    for wrong in [
        json!({"component": chip, "parts": ["antenna"]}),
        json!({"component": chip, "inputs": {"volume": 1.0}}),
        json!({"component": chip, "inputs": {"i_max": 0.0}}),
        json!({"component": 9999}),
    ] {
        assert!(s.execute("library.add_circuit", wrong, None).is_err());
    }
    Ok(())
}

#[test]
fn a_wrong_shunt_and_a_small_one_are_reported_until_resized() -> Result<(), Error> {
    let (mut s, chip) = placed()?;
    s.execute("library.add_circuit", json!({"component": chip}), None)?;
    let shunt = s
        .project
        .components
        .iter_mut()
        .find(|c| c.reference == "R1")
        .ok_or_else(missing)?;
    shunt.value = "0.05".into();
    let found = circuit_findings(&s.project);
    assert_eq!(
        codes(&found),
        [("companion_value", "error"), ("companion_value", "error")],
        "the value is wrong and it would overheat: {found:?}"
    );
    s.execute(
        "library.add_circuit",
        json!({"component": chip, "inputs": {"i_max": 20.0}, "resize": true}),
        None,
    )?;
    assert_eq!(value(&s, "R1")?, "0.001");
    assert_eq!(codes(&circuit_findings(&s.project)), []);
    Ok(())
}

/// The board of a finished circuit: the amplifier at the origin, the shunt 5 mm to its left.
fn on_board(s: &mut Session, chip: Id) -> Result<(Id, Id), Error> {
    let project = &mut s.project;
    let find = |r: &str| {
        project
            .components
            .iter()
            .find(|c| c.reference == r)
            .cloned()
    };
    let (amp, shunt, bypass) = (
        project.component(chip).cloned().ok_or_else(missing)?,
        find("R1").ok_or_else(missing)?,
        find("C1").ok_or_else(missing)?,
    );
    let pad = |number: &str, at: (f64, f64), net: Option<Id>| Pad {
        number: number.into(),
        offset: Point::new(at.0, at.1),
        net,
        ..Pad::default()
    };
    let net = |c: &pcbcraft_doc::Component, n: &str| {
        c.pins.iter().find(|p| p.number == n).and_then(|p| p.net)
    };
    let mut put = |id: Id, c: &pcbcraft_doc::Component, at: Point, pads: &[(&str, f64, f64)]| {
        project.board.footprints.push(Footprint {
            id,
            component: c.id,
            position: at,
            pads: pads
                .iter()
                .map(|(n, x, y)| pad(n, (*x, *y), net(c, n)))
                .collect(),
            ..Footprint::default()
        });
    };
    put(
        9001,
        &amp,
        Point::new(0.0, 0.0),
        &[
            ("3", -1.3, 1.0),
            ("4", -1.3, -1.0),
            ("2", 1.3, -1.0),
            ("5", 1.3, 1.0),
        ],
    );
    put(
        9002,
        &shunt,
        Point::new(-6.0, 0.0),
        &[("1", 0.0, 2.0), ("2", 0.0, -2.0)],
    );
    put(
        9003,
        &bypass,
        Point::new(3.0, 0.0),
        &[("1", 0.0, 1.0), ("2", 0.0, -1.0)],
    );
    Ok((
        net(&amp, "3").ok_or_else(missing)?,
        net(&amp, "4").ok_or_else(missing)?,
    ))
}

fn track(id: Id, net: Id, from: Point, to: Point) -> Track {
    Track {
        id,
        net,
        start: from,
        end: to,
        width: 0.2,
        layer: Layer::Front,
        arc: None,
        preserved: Default::default(),
    }
}

#[test]
fn sense_tracks_must_be_their_own_and_alike() -> Result<(), Error> {
    let (mut s, chip) = placed()?;
    s.execute(
        "library.add_circuit",
        json!({"component": chip, "parts": ["shunt", "bypass"]}),
        None,
    )?;
    let (plus, minus) = on_board(&mut s, chip)?;
    let place = |s: &Session, component: &str, pin: &str| {
        let id = s
            .project
            .components
            .iter()
            .find(|c| c.reference == component)
            .map(|c| c.id);
        s.project
            .board
            .footprints
            .iter()
            .find(|f| Some(f.component) == id)
            .and_then(|f| f.pad_position(pin))
            .ok_or_else(missing)
    };
    let (a, a_far) = (place(&s, "U1", "3")?, place(&s, "R1", "1")?);
    let (b, b_far) = (place(&s, "U1", "4")?, place(&s, "R1", "2")?);
    s.project.board.tracks = vec![track(9101, plus, a, a_far), track(9102, minus, b_far, b)];
    let clean = circuit_board_findings(&s.project);
    assert_eq!(codes(&clean), [], "{clean:?}");
    // A detour on one side.
    let detour = Point::new(a.x - 1.0, a.y + 4.0);
    s.project.board.tracks = vec![
        track(9101, plus, a, detour),
        track(9103, plus, detour, a_far),
        track(9102, minus, b, b_far),
    ];
    assert_eq!(
        codes(&circuit_board_findings(&s.project)),
        [("sense_mismatch", "warning")]
    );
    // A connector fed from the middle of the sense track instead of from the shunt.
    let middle = Point::new((a.x + a_far.x) / 2.0, (a.y + a_far.y) / 2.0);
    s.project.board.tracks = vec![
        track(9101, plus, a, middle),
        track(9103, plus, middle, a_far),
        track(9102, minus, b, b_far),
    ];
    s.project.board.footprints.push(Footprint {
        id: 9004,
        component: 777,
        position: middle,
        pads: vec![Pad {
            number: "1".into(),
            net: Some(plus),
            ..Pad::default()
        }],
        ..Footprint::default()
    });
    assert_eq!(
        codes(&circuit_board_findings(&s.project)),
        [("sense_shared", "error")]
    );
    // The bypass capacitor carried off.
    if let Some(far) = s.project.board.footprints.iter_mut().find(|f| f.id == 9003) {
        far.position = Point::new(30.0, 0.0);
    }
    assert!(
        circuit_board_findings(&s.project)
            .iter()
            .any(|f| f.code == "companion_far" && f.message.contains("page 27"))
    );
    Ok(())
}

#[test]
fn copper_under_an_antenna_is_reported_on_a_turned_module() -> Result<(), Error> {
    let (mut s, chip) = placed()?;
    s.execute("library.add_circuit", json!({"component": chip}), None)?;
    on_board(&mut s, chip)?;
    let radio: Circuit = serde_json::from_str(include_str!(
        "../../../library/fixtures/part_draft/esp32-wroom-32e-circuit.json"
    ))
    .map_err(bad)?;
    if let Some(part) = s.project.library.parts.first_mut() {
        part.circuit = Some(Circuit {
            layout: radio.layout,
            ..Circuit::default()
        });
    }
    for rotation in [0.0, 90.0] {
        s.project.board.tracks.clear();
        let module = s
            .project
            .board
            .footprints
            .iter_mut()
            .find(|f| f.component == chip)
            .ok_or_else(missing)?;
        module.rotation = rotation;
        let under = module.place(Point::new(0.0, -10.0));
        let beside = module.place(Point::new(0.0, 5.0));
        let end = module.place(Point::new(1.0, 5.0));
        s.project.board.tracks.push(track(9201, 1, beside, end));
        assert_eq!(codes(&circuit_board_findings(&s.project)), []);
        s.project.board.tracks.push(track(9202, 1, end, under));
        assert_eq!(
            codes(&circuit_board_findings(&s.project)),
            [("part_keepout", "error")]
        );
    }
    Ok(())
}
