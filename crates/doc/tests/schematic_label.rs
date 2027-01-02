//! Oracle tests for schematic net label placement.
use pcbcraft_doc::{
    Component, Label, Net, Project, component_template,
    schematic_label::{Anchor, View, label_audit_rect, label_spot},
};
use pcbcraft_geom::Point;

type T = Result<(), String>;

const AUDIT_ZOOM: f64 = 2.69;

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
        zoom_px_per_mm: AUDIT_ZOOM,
        mirror: false,
        turns: 0,
        up: false,
    }
}

fn legacy_center_above(name: &str, at: Point) -> (f64, f64, f64, f64) {
    const FONT: f64 = 12.0;
    let w = name.chars().count() as f64 * 0.6 * FONT / AUDIT_ZOOM;
    let h = FONT * 1.2 / AUDIT_ZOOM;
    (at.x - w / 2.0, at.y - h, at.x + w / 2.0, at.y)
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

fn pin_label(
    p: &mut Project,
    reference: &str,
    at: Point,
    rot: f64,
    net_name: &str,
) -> Result<(Label, pcbcraft_doc::schematic_label::LabelSpot), String> {
    let net = net_id(p, net_name);
    let idx = p.components.len();
    let c = place_resistor(p, reference, at, rot)?;
    let pin_at = c.pin_position("1").ok_or("pin 1")?;
    p.components[idx]
        .pins
        .iter_mut()
        .find(|q| q.number == "1")
        .ok_or("pin 1")?
        .net = Some(net);
    let l = label_on_net(p, net, pin_at);
    let spot = label_spot(p, &l, showcase_audit_view());
    Ok((l, spot))
}

#[test]
fn showcase_audit_pin_label_uses_label_spot_anchor_not_stored_centre() -> T {
    let mut p = Project::default();
    let (_, spot) = pin_label(&mut p, "R1", Point::new(20.0, 30.0), 0.0, "SIG")?;
    assert!(matches!(
        spot.anchor,
        Anchor::LeftBottom | Anchor::RightBottom
    ));
    let legacy = legacy_center_above("SIG", p.labels[0].position);
    let audit = label_audit_rect("SIG", spot, AUDIT_ZOOM);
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
    let audit = label_audit_rect("OFF", spot, AUDIT_ZOOM);
    assert_eq!(legacy, audit);
    Ok(())
}

#[test]
fn showcase_audit_pin_label_audit_rect_matches_sideways_and_vertical_pins() -> T {
    let mut p = Project::default();
    const NAME: &str = "LONGNET";
    let char_count = NAME.chars().count() as f64;

    let (_, h_spot) = pin_label(&mut p, "R1", Point::new(0.0, 0.0), 0.0, NAME)?;
    assert!(matches!(
        h_spot.anchor,
        Anchor::LeftBottom | Anchor::RightBottom
    ));
    let h_rect = label_audit_rect(NAME, h_spot, AUDIT_ZOOM);
    let h_w = h_rect.2 - h_rect.0;
    assert!(
        (h_w - h_spot.at.distance(h_spot.end)).abs() < 1e-6,
        "sideways pin label width should follow label_spot length"
    );
    assert!(
        h_w > char_count * 0.5,
        "multi-character sideways label should be wider than one letter step"
    );

    let (_, v_spot) = pin_label(&mut p, "R2", Point::new(40.0, 0.0), 90.0, NAME)?;
    assert!(matches!(
        v_spot.anchor,
        Anchor::CenterTop | Anchor::CenterBottom
    ));
    let v_rect = label_audit_rect(NAME, v_spot, AUDIT_ZOOM);
    let v_w = v_rect.2 - v_rect.0;
    let along_pin = v_spot.at.distance(v_spot.end);
    assert!(
        v_w > along_pin * 2.0,
        "vertical pin label width must use character count, not the along-pin span"
    );
    assert!(
        (v_rect.0 - (v_spot.at.x - v_w / 2.0)).abs() < 1e-6
            && (v_rect.2 - (v_spot.at.x + v_w / 2.0)).abs() < 1e-6,
        "vertical pin label should stay centred on the anchor"
    );
    Ok(())
}
