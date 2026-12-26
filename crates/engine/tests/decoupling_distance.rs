//! Engine tests for `decoupling_distance` and `decoupling_ground_via`.
use pcbcraft_engine::{Error, Session};
use serde_json::{Value, json};

fn id(v: &Value) -> Result<u64, Error> {
    v["result"]["id"]
        .as_u64()
        .ok_or_else(|| Error::Invalid("no id".into()))
}

struct Rig {
    s: Session,
    u1: u64,
    c1: u64,
    vcc: u64,
    gnd: u64,
}

fn part(s: &mut Session, kind: &str, reference: &str, value: &str, x: f64) -> Result<u64, Error> {
    id(&s.execute(
        "component.add",
        json!({"kind":kind,"reference":reference,"value":value,"position":{"x":x,"y":10}}),
        None,
    )?)
}

fn wire(s: &mut Session, net: u64, a: (u64, &str), b: (u64, &str)) -> Result<(), Error> {
    s.execute(
        "wire.connect",
        json!({"net":net,"from":{"component":a.0,"pin":a.1},"to":{"component":b.0,"pin":b.1}}),
        None,
    )?;
    Ok(())
}

/// U1 with its supply pin on VCC, and a 100 nF C1 between VCC and GND.
fn rig() -> Result<Rig, Error> {
    let mut s = Session::default();
    s.project.auto_sync = false;
    let u1 = part(&mut s, "resistor", "U1", "MCU", 10.0)?;
    let c1 = part(&mut s, "capacitor", "C1", "100n", 20.0)?;
    let vcc = id(&s.execute("net.create", json!({"name":"VCC"}), None)?)?;
    let gnd = id(&s.execute("net.create", json!({"name":"GND"}), None)?)?;
    wire(&mut s, vcc, (u1, "1"), (c1, "1"))?;
    wire(&mut s, gnd, (c1, "2"), (u1, "2"))?;
    for c in s.project.components.iter_mut().filter(|c| c.id == u1) {
        for p in c.pins.iter_mut().filter(|p| p.number == "1") {
            p.electrical_type = "power_in".into();
        }
    }
    s.execute("board.sync", json!({}), None)?;
    Ok(Rig {
        s,
        u1,
        c1,
        vcc,
        gnd,
    })
}

fn footprint(s: &Session, component: u64) -> Result<u64, Error> {
    s.project
        .board
        .footprints
        .iter()
        .find(|f| f.component == component)
        .map(|f| f.id)
        .ok_or_else(|| Error::Invalid("no footprint".into()))
}

fn pad(s: &Session, component: u64, number: &str) -> Result<(f64, f64), Error> {
    let fp = footprint(s, component)?;
    s.project
        .footprint(fp)
        .and_then(|f| f.pad_position(number))
        .map(|p| (p.x, p.y))
        .ok_or_else(|| Error::Invalid("no pad".into()))
}

/// Moves `component` so that its pad `number` lands on `at`.
fn put_pad(s: &mut Session, component: u64, number: &str, at: (f64, f64)) -> Result<(), Error> {
    let fp = footprint(s, component)?;
    let origin = s
        .project
        .footprint(fp)
        .map(|f| (f.position.x, f.position.y))
        .ok_or_else(|| Error::Invalid("no footprint".into()))?;
    let now = pad(s, component, number)?;
    s.execute(
        "footprint.move",
        json!({"id":fp,"position":{"x":origin.0 + at.0 - now.0,"y":origin.1 + at.1 - now.1}}),
        None,
    )?;
    Ok(())
}

/// Puts capacitor `cap` so its supply pad is `mm` above the supply pad of U1,
/// and joins the two with a straight track. Returns the track id.
fn route(rig: &mut Rig, cap: u64, mm: f64) -> Result<u64, Error> {
    put_pad(&mut rig.s, rig.u1, "1", (40.0, 40.0))?;
    let a = pad(&rig.s, rig.u1, "1")?;
    put_pad(&mut rig.s, cap, "1", (a.0, a.1 - mm))?;
    id(&rig.s.execute(
        "track.add",
        json!({"net":rig.vcc,"start":{"x":a.0,"y":a.1},"end":{"x":a.0,"y":a.1 - mm},"width":0.2}),
        None,
    )?)
}

fn found(s: &Session, code: &str) -> Vec<(String, Vec<u64>)> {
    pcbcraft_rules::drc(&s.project)
        .into_iter()
        .filter(|f| f.code == code)
        .map(|f| (f.message, f.objects))
        .collect()
}

#[test]
fn a_near_capacitor_is_clean_and_a_far_one_is_reported_with_both_parts() -> Result<(), Error> {
    let mut rig = rig()?;
    let c1 = rig.c1;
    let track = route(&mut rig, c1, 1.0)?;
    assert!(found(&rig.s, "decoupling_distance").is_empty());
    rig.s.execute("object.delete", json!({"id":track}), None)?;
    let c1 = rig.c1;
    let track = route(&mut rig, c1, 5.0)?;
    let far = found(&rig.s, "decoupling_distance");
    assert_eq!(far.len(), 1, "{far:?}");
    assert_eq!(far[0].1, vec![rig.u1, rig.c1]);
    assert!(
        far[0].0.contains("5.0 mm") && far[0].0.contains("2.0 mm"),
        "{}",
        far[0].0
    );
    rig.s.execute("object.delete", json!({"id":track}), None)?;
    let c1 = rig.c1;
    route(&mut rig, c1, 1.0)?;
    assert!(found(&rig.s, "decoupling_distance").is_empty());
    Ok(())
}

#[test]
fn the_nearest_of_two_capacitors_decides() -> Result<(), Error> {
    let mut rig = rig()?;
    let c2 = part(&mut rig.s, "capacitor", "C2", "100n", 30.0)?;
    wire(&mut rig.s, rig.vcc, (rig.c1, "1"), (c2, "1"))?;
    wire(&mut rig.s, rig.gnd, (rig.c1, "2"), (c2, "2"))?;
    rig.s.execute("board.sync", json!({}), None)?;
    let c1 = rig.c1;
    route(&mut rig, c1, 1.0)?;
    let a = pad(&rig.s, rig.u1, "1")?;
    put_pad(&mut rig.s, c2, "1", (a.0, a.1 + 12.0))?;
    rig.s.execute(
        "track.add",
        json!({"net":rig.vcc,"start":{"x":a.0,"y":a.1},"end":{"x":a.0,"y":a.1 + 12.0},"width":0.2}),
        None,
    )?;
    assert!(found(&rig.s, "decoupling_distance").is_empty());
    Ok(())
}

#[test]
fn a_capacitor_with_no_copper_is_unrouted_and_has_no_distance() -> Result<(), Error> {
    let mut rig = rig()?;
    put_pad(&mut rig.s, rig.u1, "1", (40.0, 40.0))?;
    put_pad(&mut rig.s, rig.c1, "1", (40.0, 15.0))?;
    assert!(found(&rig.s, "decoupling_distance").is_empty());
    assert!(
        found(&rig.s, "unrouted")
            .iter()
            .any(|f| f.1.contains(&rig.vcc) || f.0.contains("VCC")),
        "{:?}",
        found(&rig.s, "unrouted")
    );
    Ok(())
}

#[test]
fn a_ground_pad_wants_a_via_beside_it() -> Result<(), Error> {
    let mut rig = rig()?;
    let c1 = rig.c1;
    route(&mut rig, c1, 1.0)?;
    let lone = found(&rig.s, "decoupling_ground_via");
    assert_eq!(lone.len(), 1, "{lone:?}");
    assert_eq!(lone[0].1, vec![rig.c1]);
    let g = pad(&rig.s, rig.c1, "2")?;
    rig.s.execute(
        "via.place",
        json!({"net":rig.gnd,"position":{"x":g.0,"y":g.1},"diameter":0.6,"drill":0.3}),
        None,
    )?;
    assert!(found(&rig.s, "decoupling_ground_via").is_empty());
    Ok(())
}

#[test]
fn severity_and_exclusion_apply_to_both_codes() -> Result<(), Error> {
    let mut rig = rig()?;
    let c1 = rig.c1;
    route(&mut rig, c1, 5.0)?;
    for code in ["decoupling_distance", "decoupling_ground_via"] {
        let objects = found(&rig.s, code)
            .first()
            .map(|f| f.1.clone())
            .ok_or_else(|| Error::Invalid(format!("no {code}")))?;
        rig.s.execute(
            "rules.severity",
            json!({"code":code,"severity":"error"}),
            None,
        )?;
        assert!(
            pcbcraft_rules::drc(&rig.s.project)
                .iter()
                .any(|f| f.code == code && f.severity == "error")
        );
        rig.s
            .execute("rules.exclude", json!({"code":code,"ids":objects}), None)?;
        assert!(found(&rig.s, code).is_empty(), "{code} is excluded");
    }
    Ok(())
}

#[test]
fn a_net_class_limit_loosens_the_distance_and_goes_with_its_class() -> Result<(), Error> {
    let mut rig = rig()?;
    let c1 = rig.c1;
    route(&mut rig, c1, 5.0)?;
    let class = id(&rig.s.execute(
        "netclass.add",
        json!({"name":"Supply","clearance":0.2,"width":0.3}),
        None,
    )?)?;
    rig.s.execute(
        "netclass.assign",
        json!({"net":rig.vcc,"class":class}),
        None,
    )?;
    assert_eq!(found(&rig.s, "decoupling_distance").len(), 1);
    rig.s.execute(
        "rules.decoupling_set",
        json!({"class":class,"max_distance_mm":8.0}),
        None,
    )?;
    assert!(found(&rig.s, "decoupling_distance").is_empty());
    let text = serde_json::to_string(&rig.s.project).map_err(|e| Error::Invalid(e.to_string()))?;
    let loaded: pcbcraft_doc::Project =
        serde_json::from_str(&text).map_err(|e| Error::Invalid(e.to_string()))?;
    loaded.validate()?;
    assert_eq!(loaded.decoupling.class_max_mm.get(&class), Some(&8.0));
    for bad in [
        json!({"class":class,"max_distance_mm":0.0}),
        json!({"class":999999,"max_distance_mm":3.0}),
        json!({"class":class,"suggested_value":"1 uF"}),
        json!({"max_distance_mm":null}),
        json!({"class":class}),
    ] {
        assert!(
            rig.s
                .execute("rules.decoupling_set", bad.clone(), None)
                .is_err(),
            "{bad}"
        );
    }
    rig.s.execute(
        "rules.decoupling_set",
        json!({"class":class,"max_distance_mm":null}),
        None,
    )?;
    assert_eq!(found(&rig.s, "decoupling_distance").len(), 1);
    rig.s.execute(
        "rules.decoupling_set",
        json!({"class":class,"max_distance_mm":8.0}),
        None,
    )?;
    rig.s
        .execute("netclass.remove", json!({"class":class}), None)?;
    assert!(rig.s.project.decoupling.class_max_mm.is_empty());
    Ok(())
}

#[test]
fn a_neighbouring_ground_pad_is_not_a_ground_via() -> Result<(), Error> {
    let mut rig = rig()?;
    let c1 = rig.c1;
    route(&mut rig, c1, 1.0)?;
    let g = pad(&rig.s, c1, "2")?;
    rig.s.execute(
        "pad.add",
        json!({"position":{"x":g.0 + 1.2,"y":g.1},"shape":"rect","width":1.0,"height":1.0,"net":rig.gnd}),
        None,
    )?;
    assert_eq!(found(&rig.s, "decoupling_ground_via").len(), 1);
    Ok(())
}

#[test]
fn a_ground_pour_counts_only_on_the_capacitor_side() -> Result<(), Error> {
    let mut rig = rig()?;
    let c1 = rig.c1;
    route(&mut rig, c1, 1.0)?;
    let g = pad(&rig.s, c1, "2")?;
    let outline: Vec<Value> = [
        (-2.0, -2.0),
        (2.0, -2.0),
        (2.0, 2.0),
        (-2.0, 2.0),
        (-2.0, -2.0),
    ]
    .iter()
    .map(|d| json!({"x":g.0 + d.0,"y":g.1 + d.1}))
    .collect();
    let zone = id(&rig.s.execute(
        "zone.place",
        json!({"net":rig.gnd,"layer":"B.Cu","outline":outline}),
        None,
    )?)?;
    assert_eq!(found(&rig.s, "decoupling_ground_via").len(), 1);
    rig.s
        .execute("zone.set_layer", json!({"id":zone,"layer":"F.Cu"}), None)?;
    assert!(found(&rig.s, "decoupling_ground_via").is_empty());
    Ok(())
}
