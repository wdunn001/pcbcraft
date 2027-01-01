//! Whole-library turns must swing pin and pad facings through half revolutions (#885).
//! Symbol mirrors must turn pin facings the same way as single-pin mirror (#2168).
use pcbcraft_engine::{Error, Session};
use pcbcraft_geom::Point;
use serde_json::json;

fn pin_at(x: f64, y: f64, angle: f64) -> serde_json::Value {
    json!({
        "number": "1",
        "name": "~",
        "position": {"x": x, "y": y},
        "angle": angle,
        "length": 2.54,
        "electrical_type": "passive",
        "unit": 1,
        "body_style": 1,
        "graphical_style": "line",
        "visible": true
    })
}

fn pad_at(x: f64, y: f64, rotation: f64) -> serde_json::Value {
    json!({
        "number": "1",
        "pad_type": "smd",
        "shape": "rect",
        "position": {"x": x, "y": y},
        "rotation": rotation,
        "size": {"x": 1.0, "y": 0.6},
        "layers": ["F.Cu", "F.Paste", "F.Mask"],
        "drill": null,
        "roundrect_ratio": null,
        "raw_source": ""
    })
}

fn mini_symbol() -> Result<Session, Error> {
    mini_symbol_with_pins([pin_at(2.0, 0.0, 30.0)])
}

fn mini_symbol_with_pins<const N: usize>(pins: [serde_json::Value; N]) -> Result<Session, Error> {
    let pins: Vec<serde_json::Value> = pins.into_iter().collect();
    let mut s = Session::default();
    s.execute(
        "library.symbol.upsert",
        json!({"definition": {
            "name": "TurnProbe",
            "reference": "U",
            "value": "TurnProbe",
            "description": "",
            "keywords": "",
            "footprint": "",
            "pins": pins,
            "graphics": [],
            "raw_source": "",
            "unsupported": []
        }}),
        None,
    )?;
    Ok(s)
}

fn mini_footprint() -> Result<Session, Error> {
    let mut s = Session::default();
    s.execute(
        "library.footprint.upsert",
        json!({"definition": {
            "name": "TurnProbe_FP",
            "description": "",
            "keywords": "",
            "pads": [pad_at(0.0, 3.0, 45.0)],
            "graphics": [],
            "raw_source": "",
            "unsupported": [],
            "retained": []
        }}),
        None,
    )?;
    Ok(s)
}

fn near(got: f64, want: f64) -> Result<(), Error> {
    if (got - want).abs() > 1e-9 {
        return Err(Error::Invalid(format!("expected {want}, got {got}")));
    }
    Ok(())
}

fn near_degrees(got: f64, want: f64) -> Result<(), Error> {
    let delta = (got - want).rem_euclid(360.0);
    let delta = if delta > 180.0 { 360.0 - delta } else { delta };
    if delta > 1e-9 {
        return Err(Error::Invalid(format!("expected {want}, got {got}")));
    }
    Ok(())
}

fn near_point(got: Point, want: Point) -> Result<(), Error> {
    near(got.x, want.x)?;
    near(got.y, want.y)?;
    Ok(())
}

#[test]
fn a_symbol_mirror_moves_a_left_facing_pin_to_the_right_side() -> Result<(), Error> {
    let mut s = mini_symbol_with_pins([pin_at(-2.0, 0.0, 180.0)])?;
    s.execute(
        "library.symbol.mirror",
        json!({"name": "TurnProbe", "axis": "y"}),
        None,
    )?;
    let pin = &s.project.library.symbols[0].pins[0];
    near_point(pin.position, Point::new(2.0, 0.0))
        .map_err(|e| Error::Invalid(format!("mirrored pin position: {e}")))?;
    near_degrees(pin.angle, 0.0)
        .map_err(|e| Error::Invalid(format!("mirrored pin faces right: {e}")))?;
    Ok(())
}

#[test]
fn a_symbol_turn_updates_pin_position_and_angle_for_quarter_half_and_three_quarter_turns()
-> Result<(), Error> {
    let cases = [
        (90.0, Point::new(0.0, 2.0), 120.0, "a quarter turn"),
        (180.0, Point::new(-2.0, 0.0), 210.0, "a half turn"),
        (270.0, Point::new(0.0, -2.0), 300.0, "a three quarter turn"),
    ];
    for (degrees, want_pos, want_angle, label) in cases {
        let mut s = mini_symbol()?;
        s.execute(
            "library.symbol.rotate",
            json!({"name": "TurnProbe", "degrees": degrees}),
            None,
        )?;
        let pin = &s.project.library.symbols[0].pins[0];
        near_point(pin.position, want_pos)
            .map_err(|e| Error::Invalid(format!("{label} position: {}", e)))?;
        near_degrees(pin.angle, want_angle)
            .map_err(|e| Error::Invalid(format!("{label} angle: {}", e)))?;
    }
    Ok(())
}

#[test]
fn a_footprint_turn_updates_pad_position_and_rotation_for_quarter_half_and_three_quarter_turns()
-> Result<(), Error> {
    let cases = [
        (90.0, Point::new(-3.0, 0.0), 135.0, "a quarter turn"),
        (180.0, Point::new(0.0, -3.0), 225.0, "a half turn"),
        (270.0, Point::new(3.0, 0.0), 315.0, "a three quarter turn"),
    ];
    for (degrees, want_pos, want_rotation, label) in cases {
        let mut s = mini_footprint()?;
        s.execute(
            "library.footprint.rotate",
            json!({"name": "TurnProbe_FP", "degrees": degrees}),
            None,
        )?;
        let pad = &s.project.library.footprints[0].pads[0];
        near_point(pad.position, want_pos)
            .map_err(|e| Error::Invalid(format!("{label} position: {}", e)))?;
        near_degrees(pad.rotation, want_rotation)
            .map_err(|e| Error::Invalid(format!("{label} rotation: {}", e)))?;
    }
    Ok(())
}
