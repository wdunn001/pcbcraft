//! Oracle tests for schematic net label placement.
use pcbcraft_doc::{
    Component, Label, Net, Project, component_template,
    schematic_label::{Anchor, View, label_spot},
};
use pcbcraft_geom::Point;

type T = Result<(), String>;

fn net_id(p: &mut Project, name: &str) -> u64 {
    let id = p.nets.iter().map(|n| n.id).max().unwrap_or(0) + 1;
    p.nets.push(Net {
        id,
        name: name.into(),
        ..Default::default()
    });
    id
}

fn label_on_net(p: &mut Project, net: u64, at: Point) -> Label {
    let id = p.labels.iter().map(|l| l.id).max().unwrap_or(0) + 1;
    let l = Label {
        id,
        kind: "label".into(),
        net,
        text: String::new(),
        position: at,
        rotation: 0.0,
        style: String::new(),
    };
    p.labels.push(l.clone());
    l
}

fn showcase_audit_view() -> View {
    View {
        zoom_px_per_mm: 2.69,
        mirror: false,
        turns: 0,
        up: false,
    }
}

fn legacy_center_above(name: &str, at: Point) -> (f64, f64, f64, f64) {
    const PX: f64 = 2.69;
    const FONT: f64 = 12.0;
    let w = name.chars().count() as f64 * 0.6 * FONT / PX;
    let h = FONT * 1.2 / PX;
    (at.x - w / 2.0, at.y - h, at.x + w / 2.0, at.y)
}

fn audit_rect(name: &str, spot: pcbcraft_doc::schematic_label::LabelSpot) -> (f64, f64, f64, f64) {
    const PX: f64 = 2.69;
    const FONT: f64 = 12.0;
    let h = FONT * 1.2 / PX;
    let w = if spot.at.distance(spot.end) > 1e-6 {
        spot.at.distance(spot.end)
    } else {
        name.chars().count() as f64 * 0.6 * FONT / PX
    };
    let (x, y) = (spot.at.x, spot.at.y);
    match spot.anchor {
        Anchor::CenterBottom => (x - w / 2.0, y - h, x + w / 2.0, y),
        Anchor::LeftBottom => (x, y - h, x + w, y),
        Anchor::RightBottom => (x - w, y - h, x, y),
        Anchor::CenterTop => (x - w / 2.0, y, x + w / 2.0, y + h),
    }
}

fn place_resistor(
    p: &mut Project,
    reference: &str,
    at: Point,
    rot: f64,
) -> Result<Component, String> {
    let id = p.components.iter().map(|c| c.id).max().unwrap_or(0) + 1;
    let mut c = component_template("resistor", id, reference.into(), at).ok_or("template")?;
    c.rotation = rot;
    p.components.push(c.clone());
    Ok(c)
}

#[test]
fn showcase_audit_pin_label_uses_label_spot_anchor_not_stored_centre() -> T {
    let mut p = Project::default();
    let net = net_id(&mut p, "SIG");
    let c = place_resistor(&mut p, "R1", Point::new(20.0, 30.0), 0.0)?;
    let pin_at = c.pin_position("1").ok_or("pin 1")?;
    p.components[0]
        .pins
        .iter_mut()
        .find(|q| q.number == "1")
        .ok_or("pin 1 on R1")?
        .net = Some(net);
    let l = label_on_net(&mut p, net, pin_at);
    let view = showcase_audit_view();
    let spot = label_spot(&p, &l, view);
    assert!(matches!(
        spot.anchor,
        Anchor::LeftBottom | Anchor::RightBottom
    ));
    let legacy = legacy_center_above("SIG", l.position);
    let audit = audit_rect("SIG", spot);
    assert_ne!(
        legacy, audit,
        "pin label should not use centre-above the stored point"
    );
    Ok(())
}

#[test]
fn showcase_audit_off_pin_label_still_measured_at_stored_position() -> T {
    let mut p = Project::default();
    let net = net_id(&mut p, "OFF");
    let at = Point::new(50.0, 40.0);
    let l = label_on_net(&mut p, net, at);
    let spot = label_spot(&p, &l, showcase_audit_view());
    assert_eq!(spot.anchor, Anchor::CenterBottom);
    assert!((spot.at.x - at.x).abs() < 1e-9 && (spot.at.y - at.y).abs() < 1e-9);
    let legacy = legacy_center_above("OFF", at);
    let audit = audit_rect("OFF", spot);
    assert_eq!(legacy, audit);
    Ok(())
}

#[test]
fn showcase_audit_pin_label_sideways_and_vertical_axis_cases() -> T {
    let mut p = Project::default();
    let view = showcase_audit_view();
    let h_net = net_id(&mut p, "HORZ");
    let hres = place_resistor(&mut p, "R1", Point::new(0.0, 0.0), 0.0)?;
    let h_pin = hres.pin_position("1").ok_or("pin 1")?;
    p.components[0]
        .pins
        .iter_mut()
        .find(|q| q.number == "1")
        .ok_or("pin 1 on R1")?
        .net = Some(h_net);
    let h_label = label_on_net(&mut p, h_net, h_pin);
    let h_spot = label_spot(&p, &h_label, view);
    assert!(matches!(
        h_spot.anchor,
        Anchor::LeftBottom | Anchor::RightBottom
    ));

    let v_net = net_id(&mut p, "VERT");
    let vres = place_resistor(&mut p, "R2", Point::new(40.0, 0.0), 90.0)?;
    let v_pin = vres.pin_position("1").ok_or("pin 1")?;
    p.components[1]
        .pins
        .iter_mut()
        .find(|q| q.number == "1")
        .ok_or("pin 1 on R2")?
        .net = Some(v_net);
    let v_label = label_on_net(&mut p, v_net, v_pin);
    let v_spot = label_spot(&p, &v_label, view);
    assert!(matches!(
        v_spot.anchor,
        Anchor::CenterTop | Anchor::CenterBottom
    ));
    assert!(v_spot.at.distance(v_spot.end) > 1e-6);
    Ok(())
}
