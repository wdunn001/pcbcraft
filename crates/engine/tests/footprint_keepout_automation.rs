//! Autorouting and polish respect footprint keepout areas.
use pcbcraft_engine::{Error, Session};
use pcbcraft_library::online_import::generic_symbol_for;
use serde_json::json;

const MODULE: &str =
    include_str!("../../library/tests/fixtures/footprint_keepout/Antenna_Module.kicad_mod");

fn gone() -> Error {
    Error::Invalid("expected object is missing".into())
}

fn antenna_board(x_antenna: f64, y_antenna: f64) -> Result<Session, Error> {
    let definition =
        pcbcraft_library::read_footprint(MODULE).map_err(|e| Error::Invalid(e.to_string()))?;
    let symbol = generic_symbol_for(&definition).map_err(|e| Error::Invalid(e.to_string()))?;
    let mut s = Session::default();
    s.project.board.width = 100.0;
    s.project.board.height = 100.0;
    s.execute(
        "library.place_online",
        json!({"symbol":symbol,"footprint":definition,"target":"layout","position":{"x":x_antenna,"y":y_antenna}}),
        None,
    )?;
    Ok(s)
}

fn keepout_errors(s: &Session) -> Vec<String> {
    pcbcraft_rules::drc(&s.project)
        .into_iter()
        .filter(|f| f.code == "keepout" && f.severity == "error")
        .map(|f| f.message)
        .collect()
}

#[test]
fn autoroute_with_footprint_keepout_stays_clear() -> Result<(), Error> {
    let mut s = antenna_board(50.0, 50.0)?;
    let net = s.execute("net.create", json!({"name":"SIG"}), None)?["result"]["id"]
        .as_u64()
        .ok_or_else(gone)?;
    let u1 = s.execute(
        "component.add",
        json!({"kind":"resistor","reference":"R1","value":"1k","position":{"x":10,"y":10}}),
        None,
    )?["result"]["id"]
        .as_u64()
        .ok_or_else(gone)?;
    let u2 = s.execute(
        "component.add",
        json!({"kind":"resistor","reference":"R2","value":"1k","position":{"x":80,"y":10}}),
        None,
    )?["result"]["id"]
        .as_u64()
        .ok_or_else(gone)?;
    s.execute(
        "net.connect",
        json!({"net":net,"pins":[{"component":u1,"pin":"1"},{"component":u2,"pin":"1"}]}),
        None,
    )?;
    s.execute("board.sync", json!({}), None)?;
    let (f1, f2) = {
        let fps = &s.project.board.footprints;
        let a = fps.iter().find(|f| f.component == u1).ok_or_else(gone)?.id;
        let b = fps.iter().find(|f| f.component == u2).ok_or_else(gone)?.id;
        (a, b)
    };
    for (fp, x) in [(f1, 30.0), (f2, 70.0)] {
        s.execute(
            "footprint.move",
            json!({"id":fp,"position":{"x":x,"y":61.0}}),
            None,
        )?;
    }
    s.execute(
        "track.route",
        json!({"from":{"footprint":f1,"pad":"1"},
               "to":{"footprint":f2,"pad":"1"},"width":0.2,"mode":"octilinear"}),
        None,
    )?;
    let found = keepout_errors(&s);
    assert!(found.is_empty(), "{found:?}");
    Ok(())
}

#[test]
fn autoplace_with_footprint_keepout_stays_clear() -> Result<(), Error> {
    let mut s = antenna_board(50.0, 50.0)?;
    let r = s.execute(
        "component.add",
        json!({"kind":"resistor","reference":"R3","value":"1k","position":{"x":10,"y":10}}),
        None,
    )?["result"]["id"]
        .as_u64()
        .ok_or_else(gone)?;
    s.execute("board.sync", json!({}), None)?;
    let fp = s
        .project
        .board
        .footprints
        .iter()
        .find(|f| f.component == r)
        .ok_or_else(gone)?
        .id;
    s.execute(
        "footprint.move",
        json!({"id":fp,"position":{"x":48.0,"y":61.0}}),
        None,
    )?;
    assert!(
        !keepout_errors(&s).is_empty(),
        "the resistor should start inside the antenna keepout"
    );
    s.execute("layout.place_polish", json!({"seed":4,"moves":1200}), None)?;
    let found = keepout_errors(&s);
    assert!(found.is_empty(), "{found:?}");
    Ok(())
}
