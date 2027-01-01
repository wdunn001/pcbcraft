//! Engine tests for `rules.decoupling_table`.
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

fn route(rig: &mut Rig, cap: u64, mm: f64) -> Result<(), Error> {
    put_pad(&mut rig.s, rig.u1, "1", (40.0, 40.0))?;
    let a = pad(&rig.s, rig.u1, "1")?;
    put_pad(&mut rig.s, cap, "1", (a.0, a.1 - mm))?;
    rig.s.execute(
        "track.add",
        json!({"net":rig.vcc,"start":{"x":a.0,"y":a.1},"end":{"x":a.0,"y":a.1 - mm},"width":0.2}),
        None,
    )?;
    Ok(())
}

fn table(s: &mut Session) -> Result<Vec<Value>, Error> {
    let out = s.execute("rules.decoupling_table", json!({}), None)?;
    out["result"]["rows"]
        .as_array()
        .cloned()
        .ok_or_else(|| Error::Invalid("no rows".into()))
}

#[test]
fn the_decoupling_table_lists_each_capacitor_with_pin_distance_and_return() -> Result<(), Error> {
    let mut rig = rig()?;
    let c1 = rig.c1;
    route(&mut rig, c1, 5.0)?;
    let rows = table(&mut rig.s)?;
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(row["part_reference"], "U1");
    assert_eq!(row["capacitor_reference"], "C1");
    assert_eq!(row["pin_number"], "1");
    assert_eq!(row["distance_mm"], 5.0);
    assert_eq!(row["limit_mm"], 2.0);
    assert!(row["ground_return_mm"].as_f64().is_some());
    let rev_before = rig.s.revision;
    rig.s.execute("rules.decoupling_table", json!({}), None)?;
    assert_eq!(
        rig.s.revision, rev_before,
        "the command does not change the design"
    );
    let drc: Vec<_> = pcbcraft_rules::drc(&rig.s.project)
        .into_iter()
        .filter(|f| f.code == "decoupling_distance")
        .collect();
    assert_eq!(drc.len(), 1);
    Ok(())
}

#[test]
fn the_table_lists_two_capacitors_on_one_pin() -> Result<(), Error> {
    let mut rig = rig()?;
    let c2 = part(&mut rig.s, "capacitor", "C2", "10u", 25.0)?;
    wire(&mut rig.s, rig.vcc, (rig.c1, "1"), (c2, "1"))?;
    wire(&mut rig.s, rig.gnd, (rig.c1, "2"), (c2, "2"))?;
    rig.s.execute("board.sync", json!({}), None)?;
    let c1 = rig.c1;
    route(&mut rig, c1, 2.0)?;
    let u1_pin = pad(&rig.s, rig.u1, "1")?;
    put_pad(&mut rig.s, c2, "1", (u1_pin.0, u1_pin.1 - 8.0))?;
    let a = pad(&rig.s, rig.u1, "1")?;
    rig.s.execute(
        "track.add",
        json!({"net":rig.vcc,"start":{"x":a.0,"y":a.1},"end":{"x":a.0,"y":a.1 - 8.0},"width":0.2}),
        None,
    )?;
    let rows = table(&mut rig.s)?;
    assert_eq!(rows.len(), 2);
    for row in &rows {
        assert_eq!(row["part_reference"], "U1");
        assert_eq!(row["pin_number"], "1");
    }
    let refs: Vec<_> = rows
        .iter()
        .filter_map(|r| r["capacitor_reference"].as_str())
        .collect();
    assert!(refs.contains(&"C1"));
    assert!(refs.contains(&"C2"));
    let first_loop = rows[0]["loop_mm"].as_f64();
    let second_loop = rows[1]["loop_mm"].as_f64();
    assert!(
        first_loop.is_none()
            || second_loop.is_none()
            || first_loop.unwrap_or(0.0) >= second_loop.unwrap_or(0.0)
    );
    assert_eq!(rows[0]["capacitor_reference"], "C2");
    Ok(())
}

#[test]
fn unrouted_table_lists_every_capacitor_on_the_pin() -> Result<(), Error> {
    let mut rig = rig()?;
    let c2 = part(&mut rig.s, "capacitor", "C2", "10u", 25.0)?;
    wire(&mut rig.s, rig.vcc, (rig.c1, "1"), (c2, "1"))?;
    wire(&mut rig.s, rig.gnd, (rig.c1, "2"), (c2, "2"))?;
    rig.s.execute("board.sync", json!({}), None)?;
    put_pad(&mut rig.s, rig.u1, "1", (40.0, 40.0))?;
    put_pad(&mut rig.s, rig.c1, "1", (40.0, 15.0))?;
    put_pad(&mut rig.s, c2, "1", (40.0, 10.0))?;
    let rows = table(&mut rig.s)?;
    assert_eq!(rows.len(), 2);
    for row in &rows {
        assert_eq!(row["unrouted"], true);
        assert!(row["distance_mm"].is_null());
    }
    Ok(())
}

#[test]
fn the_table_puts_the_longest_loop_first() -> Result<(), Error> {
    let mut rig = rig()?;
    let u2 = part(&mut rig.s, "resistor", "U2", "MCU", 50.0)?;
    wire(&mut rig.s, rig.vcc, (u2, "1"), (rig.c1, "1"))?;
    for c in rig.s.project.components.iter_mut().filter(|c| c.id == u2) {
        for p in c.pins.iter_mut().filter(|p| p.number == "1") {
            p.electrical_type = "power_in".into();
        }
    }
    let c2 = part(&mut rig.s, "capacitor", "C2", "100n", 60.0)?;
    wire(&mut rig.s, rig.vcc, (rig.c1, "1"), (c2, "1"))?;
    wire(&mut rig.s, rig.gnd, (rig.c1, "2"), (c2, "2"))?;
    rig.s.execute("board.sync", json!({}), None)?;
    let c1 = rig.c1;
    route(&mut rig, c1, 2.0)?;
    put_pad(&mut rig.s, u2, "1", (10.0, 40.0))?;
    let a = pad(&rig.s, u2, "1")?;
    put_pad(&mut rig.s, c2, "1", (a.0, a.1 - 8.0))?;
    rig.s.execute(
        "track.add",
        json!({"net":rig.vcc,"start":{"x":a.0,"y":a.1},"end":{"x":a.0,"y":a.1 - 8.0},"width":0.2}),
        None,
    )?;
    let rows = table(&mut rig.s)?;
    assert_eq!(rows.len(), 4);
    fn table_sort_mm(row: &Value) -> f64 {
        if row["unrouted"].as_bool() == Some(true) {
            return f64::NEG_INFINITY;
        }
        if row["ground_return_mm"]
            .as_f64()
            .is_some_and(|g| g >= pcbcraft_rules::DECOUPLING_TABLE_NO_RETURN_MM)
        {
            return f64::INFINITY;
        }
        if let Some(v) = row["loop_mm"].as_f64()
            && v.is_finite()
        {
            return v;
        }
        if row["loop_mm"].is_null() {
            return f64::INFINITY;
        }
        f64::NEG_INFINITY
    }
    for w in rows.windows(2) {
        assert!(table_sort_mm(&w[0]) >= table_sort_mm(&w[1]));
    }
    assert!(table_sort_mm(&rows[0]) > 5.0);
    Ok(())
}

#[test]
fn a_routed_capacitor_without_ground_return_sorts_above_a_longer_loop() -> Result<(), Error> {
    let mut rig = rig()?;
    let c2 = part(&mut rig.s, "capacitor", "C2", "10u", 25.0)?;
    wire(&mut rig.s, rig.vcc, (rig.c1, "1"), (c2, "1"))?;
    wire(&mut rig.s, rig.gnd, (rig.c1, "2"), (c2, "2"))?;
    rig.s.execute("board.sync", json!({}), None)?;
    let c1 = rig.c1;
    route(&mut rig, c1, 2.0)?;
    let u1_pin = pad(&rig.s, rig.u1, "1")?;
    put_pad(&mut rig.s, c2, "1", (u1_pin.0, u1_pin.1 - 5.0))?;
    let a = pad(&rig.s, rig.u1, "1")?;
    rig.s.execute(
        "track.add",
        json!({"net":rig.vcc,"start":{"x":a.0,"y":a.1},"end":{"x":a.0,"y":a.1 - 5.0},"width":0.2}),
        None,
    )?;
    let g2 = pad(&rig.s, c2, "2")?;
    rig.s.execute(
        "via.place",
        json!({"net":rig.gnd,"position":{"x":g2.0,"y":g2.1},"diameter":0.6,"drill":0.3}),
        None,
    )?;
    let rows = table(&mut rig.s)?;
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["capacitor_reference"], "C1");
    assert!(
        rows[0]["ground_return_mm"]
            .as_f64()
            .is_some_and(|g| { g >= pcbcraft_rules::DECOUPLING_TABLE_NO_RETURN_MM })
    );
    assert!(rows[0]["loop_mm"].is_null());
    assert_eq!(rows[1]["capacitor_reference"], "C2");
    assert!(rows[1]["loop_mm"].as_f64().is_some_and(|v| v.is_finite()));
    Ok(())
}

#[test]
fn a_capacitor_with_no_copper_path_is_marked_and_not_dropped() -> Result<(), Error> {
    let mut rig = rig()?;
    put_pad(&mut rig.s, rig.u1, "1", (40.0, 40.0))?;
    put_pad(&mut rig.s, rig.c1, "1", (40.0, 15.0))?;
    let rows = table(&mut rig.s)?;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["unrouted"], true);
    assert!(rows[0]["distance_mm"].is_null());
    Ok(())
}
