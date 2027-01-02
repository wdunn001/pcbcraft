//! Schematic placement and drawing for the showcase, one `SPOTS` table and page functions.
//!
//! # Rules
//! - Coordinates are 2.54 mm grid steps.
//! - Wires do not cross symbol bodies.
//! - Labels sit above stubs.
//! - Page ports sit past stub ends.
//!
//! # Dependencies
//! - xtask/data/src/showcase/design.rs (pin to net assignments)
//! - xtask/data/src/showcase/mod.rs (`Gen`, `outward`)
//! - crates/engine/src/lib.rs
//! - `wire.draw`
//! - crates/engine/src/lib.rs
//! - `wire.connect`
//! - crates/engine/src/lib.rs
//! - `label.place`
//! - crates/engine/src/lib.rs
//! - `schematic.place_port`
//!
//! # Do not
//! - Change a net: this file only draws what the netlist already says.
use super::{Gen, Res, outward, pt};
use pcbcraft_geom::Point;
use serde_json::json;

/// One schematic grid step in millimetres.
pub const GRID: f64 = 2.54;

/// Width of one character of the 12 px monospace label font, in millimetres
/// at the zoom the A4 sheet is shown at.
pub const CHAR_MM: f64 = 2.7;

/// Where one part sits: page index, centre in grid steps, rotation in degrees.
///
/// Why: the layout is data, so a move is a one-line edit and the audit names the line.
///
/// # Rules
/// - `x` and `y` are whole grid steps.
/// - A part's pins then land on the grid.
/// - Two-pin parts stand upright only with rotation 90 or 270, which puts pin
///   1 at the bottom or the top.
///
/// # Dependencies
/// - `xtask/data/src/showcase/design.rs` (`PARTS`: every part listed there needs a spot)
///
/// # Do not
/// - Give two parts of one page the same spot.
pub struct Spot {
    pub reference: &'static str,
    pub sheet: usize,
    pub x: f64,
    pub y: f64,
    pub rot: f64,
}

const fn spot(reference: &'static str, sheet: usize, x: f64, y: f64, rot: f64) -> Spot {
    Spot {
        reference,
        sheet,
        x,
        y,
        rot,
    }
}

/// Every part of the design on its page.
pub const SPOTS: &[Spot] = &[
    // Power page.
    spot("J1", 0, 14.0, 23.0, 0.0),
    spot("F1", 0, 38.0, 18.0, 0.0),
    spot("U1", 0, 74.0, 25.0, 0.0),
    spot("R3", 0, 59.0, 26.0, 180.0),
    spot("D1", 0, 90.0, 26.0, 180.0),
    spot("R4", 0, 100.0, 26.0, 180.0),
    spot("R1", 0, 14.0, 40.0, 0.0),
    spot("R2", 0, 32.0, 40.0, 0.0),
    spot("D2", 0, 50.0, 40.0, 0.0),
    spot("C1", 0, 68.0, 40.0, 0.0),
    spot("C2", 0, 90.0, 40.0, 0.0),
    spot("J2", 0, 14.0, 58.0, 0.0),
    spot("TP1", 0, 30.0, 51.0, 0.0),
    spot("U2", 0, 50.0, 58.0, 0.0),
    spot("C3", 0, 32.0, 61.0, 0.0),
    spot("C4", 0, 74.0, 61.0, 0.0),
    spot("TP2", 0, 84.0, 57.0, 0.0),
    // Compute page.
    spot("U3", 1, 34.0, 21.0, 0.0),
    spot("J3", 1, 10.0, 22.0, 0.0),
    spot("U4", 1, 62.0, 21.0, 0.0),
    spot("C13", 1, 76.0, 14.0, 270.0),
    spot("Y1", 1, 22.0, 46.0, 0.0),
    spot("C5", 1, 9.0, 48.0, 270.0),
    spot("C6", 1, 35.0, 48.0, 270.0),
    spot("R5", 1, 14.0, 63.0, 0.0),
    spot("SW1", 1, 30.0, 63.0, 0.0),
    spot("C7", 1, 70.0, 41.0, 270.0),
    spot("C8", 1, 76.0, 41.0, 270.0),
    spot("C9", 1, 82.0, 41.0, 270.0),
    spot("C10", 1, 88.0, 41.0, 270.0),
    spot("C11", 1, 94.0, 41.0, 270.0),
    spot("C12", 1, 100.0, 41.0, 270.0),
    // Sensors and indicators page.
    spot("U7", 2, 30.0, 24.0, 0.0),
    spot("C17", 2, 46.0, 25.0, 270.0),
    spot("U5", 2, 68.0, 20.0, 0.0),
    spot("C14", 2, 71.0, 37.0, 0.0),
    spot("C15", 2, 83.0, 37.0, 0.0),
    spot("U6", 2, 100.0, 24.0, 0.0),
    spot("C16", 2, 95.0, 37.0, 0.0),
    spot("R8", 2, 94.0, 53.0, 0.0),
    spot("R9", 2, 94.0, 65.0, 0.0),
    spot("R10", 2, 36.0, 53.0, 0.0),
    spot("D3", 2, 42.0, 53.0, 0.0),
    spot("R11", 2, 57.0, 53.0, 0.0),
    spot("D4", 2, 63.0, 53.0, 0.0),
    spot("R12", 2, 78.0, 53.0, 0.0),
    spot("D5", 2, 84.0, 53.0, 0.0),
    spot("R13", 2, 36.0, 65.0, 0.0),
    spot("D6", 2, 42.0, 65.0, 0.0),
    spot("R14", 2, 57.0, 65.0, 0.0),
    spot("D7", 2, 63.0, 65.0, 0.0),
    spot("R15", 2, 78.0, 65.0, 0.0),
    spot("D8", 2, 84.0, 65.0, 0.0),
    spot("SW2", 2, 30.0, 41.0, 0.0),
    spot("SW3", 2, 56.0, 41.0, 0.0),
];

/// Centre of each unit of the microcontroller, in grid steps: unit number,
/// x, y. Unit 1, placed with the part, is the debug and flash interface, 2 the
/// general-purpose pins, 3 the indicator outputs and 4 the supply and clock.
pub const U3_UNITS: &[(u32, f64, f64)] = &[(2, 86.0, 21.0), (3, 90.0, 60.0), (4, 54.0, 46.0)];

/// The spot of a part, if it has one.
///
/// # Rules
/// - Total: a reference without a spot gives `None`, never a panic.
///
/// # Dependencies
/// - `xtask/data/src/showcase/schematic.rs` (`SPOTS`).
///
/// # Do not
/// - Look a part up by anything but its reference.
pub fn spot_of(reference: &str) -> Option<&'static Spot> {
    SPOTS.iter().find(|s| s.reference == reference)
}

fn gp(x: f64, y: f64) -> Point {
    Point::new(x * GRID, y * GRID)
}

/// Drawing state: the generator and the page being drawn.
struct Pen<'a> {
    g: &'a mut Gen,
    sheets: &'a [u64],
    page: usize,
    /// Every object created, with the page it must show on.
    made: &'a mut Vec<(u64, usize)>,
}

impl Pen<'_> {
    /// End of a pin, where a wire starts.
    fn at(&self, reference: &str, number: &str) -> Res<Point> {
        let id = self.g.id_of(reference)?;
        self.g
            .s
            .project
            .component(id)
            .and_then(|c| c.pin_position(number))
            .ok_or_else(|| format!("no pin {reference}.{number}"))
    }

    fn net(&self, name: &str) -> Res<u64> {
        self.g
            .nets
            .get(name)
            .copied()
            .ok_or_else(|| format!("unknown net {name}"))
    }

    fn note(&mut self, result: &serde_json::Value) -> Res<u64> {
        let id = result["id"].as_u64().ok_or("object id")?;
        self.made.push((id, self.page));
        Ok(id)
    }

    /// Draw a wire of `net` through the points, in grid steps.
    fn wire(&mut self, net: &str, points: &[Point]) -> Res<()> {
        let net_id = self.net(net)?;
        let list: Vec<_> = points.iter().map(|p| pt(*p)).collect();
        let r = self
            .g
            .cmd("wire.draw", json!({"points": list, "net": net_id}))?;
        self.note(&r)?;
        Ok(())
    }

    fn label_of(&mut self, kind: &str, net: &str, at: Point) -> Res<()> {
        let net_id = self.net(net)?;
        let r = self.g.cmd(
            "label.place",
            json!({
                "kind": kind,
                "net": net_id,
                "position": pt(at),
                "rotation": 0.0,
                "sheet": self.sheets[self.page],
            }),
        )?;
        self.note(&r)?;
        Ok(())
    }

    /// A supply symbol on `at`: a bar standing on it for a rail, bars hanging
    /// from it for ground.
    fn flag(&mut self, net: &str, at: Point) -> Res<()> {
        self.label_of("power", net, at)
    }

    /// A filled dot where a wire meets another wire or a pin.
    fn dot(&mut self, net: &str, at: Point) -> Res<()> {
        self.label_of("junction", net, at)
    }

    /// A net name above a wire; `at` is the middle of the text.
    fn tag(&mut self, net: &str, at: Point) -> Res<()> {
        self.label_of("label", net, at)
    }

    /// A page port: the net name in brackets, centred on `at`.
    fn port(&mut self, net: &str, at: Point) -> Res<()> {
        let net_id = self.net(net)?;
        let r = self.g.cmd(
            "schematic.place_port",
            json!({"name": net, "net": net_id, "sheet": self.sheets[self.page], "position": pt(at)}),
        )?;
        let id = r["id"].as_u64().ok_or("port id")?;
        self.made.push((id, self.page));
        Ok(())
    }

    /// Outward direction of a pin as a unit step.
    fn out(&self, reference: &str, number: &str) -> Res<Point> {
        outward(self.g, reference, number)
    }

    /// A wire from a pin straight out for `len` grid steps; returns its end.
    fn stub(&mut self, net: &str, reference: &str, number: &str, len: f64) -> Res<Point> {
        let start = self.at(reference, number)?;
        let d = self.out(reference, number)?;
        let end = Point::new(start.x + d.x * len * GRID, start.y + d.y * len * GRID);
        self.wire(net, &[start, end])?;
        Ok(end)
    }

    /// Stub plus a junction dot; paint a net label separately when the name must show.
    fn stub_dot(&mut self, net: &str, reference: &str, number: &str, len: f64) -> Res<()> {
        let end = self.stub(net, reference, number, len)?;
        self.dot(net, end)
    }

    /// Stub plus a net label sitting above its outer part.
    fn sig(&mut self, net: &str, reference: &str, number: &str, len: f64) -> Res<()> {
        let end = self.stub(net, reference, number, len)?;
        self.dot(net, end)?;
        let d = self.out(reference, number)?;
        let w = net.chars().count() as f64 * CHAR_MM;
        let back = w / 2.0 + 2.54;
        let along = Point::new(end.x - d.x * back, end.y);
        self.tag(net, Point::new(along.x, along.y - 24.0 / PX))
    }

    /// Stub plus a page port that continues the line.
    fn off(&mut self, net: &str, reference: &str, number: &str, len: f64) -> Res<()> {
        let end = self.stub(net, reference, number, len)?;
        self.dot(net, end)?;
        let d = self.out(reference, number)?;
        let w = (net.chars().count() + 2) as f64 * CHAR_MM;
        let push = w / 2.0 + 1.27;
        self.port(net, Point::new(end.x + d.x * push, end.y))
    }

    /// A top or bottom pin whose supply symbol stands off to the side, clear of
    /// the part's reference and value: out `stem` steps, then `run` steps along
    /// x (negative to the left).
    fn side(&mut self, net: &str, reference: &str, number: &str, stem: f64, run: f64) -> Res<()> {
        let start = self.at(reference, number)?;
        let d = self.out(reference, number)?;
        let bend = Point::new(start.x, start.y + d.y * stem * GRID);
        let end = Point::new(bend.x + run * GRID, bend.y);
        self.wire(net, &[start, bend, end])?;
        self.flag(net, end)
    }

    /// Stub plus a supply symbol: a stub of zero length puts the symbol on the pin.
    fn rail(&mut self, net: &str, reference: &str, number: &str, len: f64) -> Res<()> {
        let end = if len > 0.0 {
            self.stub(net, reference, number, len)?
        } else {
            self.at(reference, number)?
        };
        self.flag(net, end)
    }
}

/// Two schematic points this close are one spot, in millimetres.
const SAME_SPOT: f64 = 0.05;

/// Drop net labels left on pin centres by wiring repair once stubs exist.
///
/// # Rules
/// - Only `label` and `power` kinds on a wired pin centre are removed.
///
/// # Dependencies
/// - crates/doc/src/wire_repair.rs (labels it adds before the pages are drawn)
/// - crates/engine/src/lib.rs (`object.delete`)
///
/// # Do not
/// - Remove power symbols or junctions.
pub fn drop_stale_pin_labels(g: &mut Gen) -> Res<()> {
    let p = &g.s.project;
    let mut drop = Vec::new();
    'label: for l in &p.labels {
        if l.kind != "label" && l.kind != "power" {
            continue;
        }
        for c in &p.components {
            for pin in &c.pins {
                if pin.net != Some(l.net) {
                    continue;
                }
                let Some(at) = c.pin_position(&pin.number) else {
                    continue;
                };
                if at.distance(l.position) >= SAME_SPOT {
                    continue;
                }
                let wired = p.drawn_wires.iter().any(|w| {
                    w.net == Some(l.net) && w.points.iter().any(|q| q.distance(at) < SAME_SPOT)
                });
                if wired {
                    drop.push(l.id);
                    continue 'label;
                }
            }
        }
    }
    drop.sort_unstable();
    drop.dedup();
    for id in drop {
        g.cmd("object.delete", json!({"id": id}))?;
    }
    Ok(())
}

/// Draw every page and return each object made with the page it must show on.
///
/// Why: wires and labels carry no page of their own; the document derives it
/// from the nearest pin of their net, so the caller checks the result with
/// `check_pages`.
///
/// # Rules
/// - Only wires, labels, junctions and ports are added; no net changes.
///
/// # Dependencies
/// - xtask/data/src/showcase/mod.rs (`Gen`)
/// - crates/engine/src/lib.rs (drawing commands)
///
/// # Do not
/// - Place a part here; parts are placed from `SPOTS`.
pub fn draw(g: &mut Gen, sheets: &[u64]) -> Res<Vec<(u64, usize)>> {
    let mut made = Vec::new();
    for page in 0..3 {
        let mut pen = Pen {
            g,
            sheets,
            page,
            made: &mut made,
        };
        match page {
            0 => power(&mut pen)?,
            1 => compute(&mut pen)?,
            _ => sensors(&mut pen)?,
        }
    }
    Ok(made)
}

fn power(p: &mut Pen) -> Res<()> {
    // USB connector: shell and ground pins share one ground symbol.
    for (n, y) in [
        ("1", 18.0),
        ("8", 20.0),
        ("9", 22.0),
        ("10", 24.0),
        ("11", 26.0),
        ("12", 28.0),
    ] {
        p.wire("GND", &[p.at("J1", n)?, gp(5.0, y)])?;
    }
    let trunk: Vec<Point> = (18..=30)
        .step_by(2)
        .map(|y| gp(5.0, f64::from(y)))
        .collect();
    p.wire("GND", &trunk)?;
    for y in [20.0, 22.0, 24.0, 26.0] {
        p.dot("GND", gp(5.0, y))?;
    }
    p.flag("GND", gp(5.0, 30.0))?;
    // Supply from the connector, through the fuse, to the charger.
    p.wire(
        "VBUS_RAW",
        &[p.at("J1", "2")?, gp(28.0, 18.0), p.at("F1", "1")?],
    )?;
    p.wire(
        "VBUS_RAW",
        &[p.at("J1", "7")?, gp(28.0, 20.0), gp(28.0, 18.0)],
    )?;
    p.dot("VBUS_RAW", gp(28.0, 18.0))?;
    p.flag("VBUS_RAW", gp(28.0, 18.0))?;
    p.wire("VBUS", &[p.at("F1", "2")?, p.at("U1", "1")?])?;
    p.tag("VBUS", gp(58.0, 18.0))?;
    // Configuration and data lines.
    p.stub_dot("CC1", "J1", "3", 6.0)?;
    p.stub_dot("CC2", "J1", "6", 6.0)?;
    p.off("USB_DP", "J1", "4", 3.0)?;
    p.off("USB_DN", "J1", "5", 3.0)?;
    for (r, net) in [("R1", "CC1"), ("R2", "CC2")] {
        p.stub_dot(net, r, "1", 6.0)?;
        p.rail("GND", r, "2", 2.0)?;
    }
    // Charger.
    p.wire("PROG", &[p.at("U1", "4")?, p.at("R3", "1")?])?;
    p.rail("GND", "R3", "2", 2.0)?;
    p.side("GND", "U1", "2", 1.0, 6.0)?;
    p.rail("VBAT", "U1", "3", 2.0)?;
    p.wire("STAT", &[p.at("U1", "5")?, p.at("D1", "2")?])?;
    p.wire("CHG_A", &[p.at("D1", "1")?, p.at("R4", "2")?])?;
    p.rail("VBUS", "R4", "1", 2.0)?;
    // Protection and bulk capacitors, each between its supply and ground.
    p.rail("GND", "D2", "1", 2.0)?;
    p.rail("VBUS_RAW", "D2", "2", 4.0)?;
    p.rail("VBUS", "C1", "1", 2.0)?;
    p.rail("GND", "C1", "2", 2.0)?;
    p.rail("VBAT", "C2", "1", 2.0)?;
    p.rail("GND", "C2", "2", 2.0)?;
    // Battery connector and test point.
    p.rail("VBAT", "J2", "1", 2.0)?;
    p.rail("GND", "J2", "2", 2.0)?;
    p.rail("VBAT", "TP1", "1", 4.0)?;
    // Regulator.
    p.side("VBAT", "U2", "1", 1.0, 6.0)?;
    p.rail("VBAT", "U2", "3", 2.0)?;
    p.side("GND", "U2", "2", 1.0, 6.0)?;
    p.rail("3V3", "U2", "5", 2.0)?;
    p.rail("VBAT", "C3", "1", 2.0)?;
    p.rail("GND", "C3", "2", 2.0)?;
    p.rail("3V3", "C4", "1", 2.0)?;
    p.rail("GND", "C4", "2", 2.0)?;
    p.rail("3V3", "TP2", "1", 4.0)?;
    Ok(())
}

fn compute(p: &mut Pen) -> Res<()> {
    // Debug header to the interface unit.
    for (a, b, net) in [
        ("3", "29", "SWDIO"),
        ("4", "28", "SWCLK"),
        ("5", "27", "UART_TX"),
        ("6", "26", "UART_RX"),
    ] {
        if net == "SWDIO" {
            // Placed name: sits on its own wire, right of the 3V3 stub above it.
            let end = p.stub(net, "J3", a, 3.0)?;
            p.dot(net, end)?;
            p.tag(net, gp(20.0, 18.0))?;
            p.wire(net, &[end, p.at("U3", b)?])?;
        } else {
            p.wire(net, &[p.at("J3", a)?, p.at("U3", b)?])?;
        }
    }
    p.rail("3V3", "J3", "1", 2.0)?;
    p.stub_dot("NRST", "J3", "7", 8.0)?;
    p.rail("GND", "J3", "2", 2.0)?;
    // Flash on the SPI lines.
    for (a, b, net) in [
        ("24", "1", "SPI_CS"),
        ("23", "2", "SPI_SCK"),
        ("22", "3", "SPI_MOSI"),
        ("21", "4", "SPI_MISO"),
    ] {
        p.wire(net, &[p.at("U3", a)?, p.at("U4", b)?])?;
    }
    // Its supply: the top pin and the two strap pins share one rail, with the
    // capacitor beside it.
    let vcc = p.at("U4", "8")?;
    let wp = p.at("U4", "6")?;
    let hold = p.at("U4", "7")?;
    let trunk = wp.x + 2.0 * GRID;
    let top = vcc.y;
    p.wire(
        "3V3",
        &[wp, Point::new(trunk, wp.y), Point::new(trunk, top)],
    )?;
    p.wire(
        "3V3",
        &[hold, Point::new(trunk, hold.y), Point::new(trunk, wp.y)],
    )?;
    p.wire("3V3", &[vcc, Point::new(trunk, top), p.at("C13", "1")?])?;
    p.dot("3V3", Point::new(trunk, top))?;
    p.dot("3V3", Point::new(trunk, wp.y))?;
    p.flag("3V3", Point::new(vcc.x + 4.0 * GRID, top))?;
    let c13 = p.at("C13", "2")?;
    p.wire("GND", &[c13, Point::new(c13.x + 4.0 * GRID, c13.y)])?;
    p.flag("GND", Point::new(c13.x + 4.0 * GRID, c13.y))?;
    p.side("GND", "U4", "5", 1.0, -4.0)?;
    // General-purpose pins leave the page as ports.
    for (n, net) in [
        ("7", "USB_DP"),
        ("6", "USB_DN"),
        ("20", "BTN1"),
        ("5", "BTN2"),
        ("19", "I2C_SCL"),
        ("18", "I2C_SDA"),
        ("17", "SENSOR_EN"),
    ] {
        p.off(net, "U3", n, 3.0)?;
    }
    for (n, net) in [
        ("9", "LED0"),
        ("10", "LED1"),
        ("11", "LED2"),
        ("12", "LED3"),
        ("13", "LED4"),
        ("14", "LED5"),
    ] {
        p.off(net, "U3", n, 3.0)?;
    }
    // Supply pins of the microcontroller share one rail with the capacitor bank.
    let trunk_x = gp(64.0, 0.0).x;
    let rail_y = gp(0.0, 39.0).y;
    let mut stem = Vec::new();
    for n in ["1", "8", "15", "30", "32"] {
        let pin = p.at("U3", n)?;
        p.wire("3V3", &[pin, Point::new(trunk_x, pin.y)])?;
        stem.push(Point::new(trunk_x, pin.y));
    }
    stem.reverse();
    stem.push(Point::new(trunk_x, rail_y));
    p.wire("3V3", &stem)?;
    for q in &stem[1..stem.len() - 1] {
        p.dot("3V3", *q)?;
    }
    let bank = ["C7", "C8", "C9", "C10", "C11", "C12"];
    let mut top = vec![Point::new(trunk_x, rail_y)];
    let mut bottom = Vec::new();
    for c in bank {
        top.push(p.at(c, "1")?);
        bottom.push(p.at(c, "2")?);
    }
    p.wire("3V3", &top)?;
    bottom.push(gp(104.0, 43.0));
    p.wire("GND", &bottom)?;
    for c in bank {
        p.dot("3V3", p.at(c, "1")?)?;
        p.dot("GND", p.at(c, "2")?)?;
    }
    p.flag("3V3", gp(66.0, 39.0))?;
    p.flag("GND", gp(104.0, 43.0))?;
    // Ground pins of the supply unit.
    let gnd: Vec<Point> = ["16", "31", "33"]
        .iter()
        .map(|n| p.at("U3", n))
        .collect::<Res<_>>()?;
    for q in &gnd {
        p.wire("GND", &[*q, Point::new(q.x, q.y + GRID)])?;
    }
    let low: Vec<Point> = gnd.iter().map(|q| Point::new(q.x, q.y + GRID)).collect();
    let end = Point::new(low[2].x + 4.0 * GRID, low[2].y);
    p.wire("GND", &[low[0], low[1], low[2], end])?;
    p.dot("GND", low[1])?;
    p.flag("GND", end)?;
    // Reset and clock.
    p.stub_dot("NRST", "U3", "25", 6.0)?;
    p.sig("XIN", "U3", "3", 6.0)?;
    p.wire(
        "XOUT",
        &[p.at("Y1", "4")?, gp(35.0, 46.0), p.at("U3", "2")?],
    )?;
    p.dot("XOUT", gp(35.0, 46.0))?;
    p.tag("XOUT", gp(42.0, 46.0))?;
    let xin = gp(13.0, 46.0);
    p.wire("XIN", &[p.at("Y1", "2")?, xin])?;
    let c5 = p.at("C5", "1")?;
    if c5.distance(xin) > SAME_SPOT {
        if (c5.y - xin.y).abs() < 1e-6 {
            p.wire("XIN", &[c5, xin])?;
        } else {
            p.wire("XIN", &[c5, Point::new(xin.x, c5.y), xin])?;
        }
    }
    p.tag("XIN", xin)?;
    p.wire("GND", &[p.at("C5", "2")?, gp(13.0, 50.0)])?;
    p.flag("GND", gp(13.0, 50.0))?;
    p.wire("GND", &[p.at("C6", "2")?, gp(39.0, 50.0)])?;
    p.flag("GND", gp(39.0, 50.0))?;
    p.wire("GND", &[p.at("Y1", "1")?, gp(21.0, 49.0), gp(30.0, 49.0)])?;
    p.wire("GND", &[p.at("Y1", "3")?, gp(23.0, 49.0)])?;
    p.dot("GND", gp(23.0, 49.0))?;
    p.flag("GND", gp(30.0, 49.0))?;
    p.rail("3V3", "R5", "1", 2.0)?;
    p.wire("NRST", &[p.at("R5", "2")?, p.at("SW1", "1")?])?;
    p.rail("GND", "SW1", "2", 2.0)?;
    Ok(())
}

/// One indicator branch: the line arrives by a port, passes the resistor and
/// the diode, and ends on ground.
fn branch(p: &mut Pen, net: &str, resistor: &str, diode: &str) -> Res<()> {
    let end = p.stub(net, resistor, "1", 3.0)?;
    p.dot(net, end)?;
    let d = p.out(resistor, "1")?;
    let w = (net.chars().count() + 2) as f64 * CHAR_MM;
    let push = w / 2.0 + 1.27;
    p.port(net, Point::new(end.x + d.x * push, end.y - 4.0 * GRID))?;
    let node = format!("{net}_A");
    p.wire(&node, &[p.at(resistor, "2")?, p.at(diode, "1")?])?;
    p.rail("GND", diode, "2", 2.0)
}

fn sensors(p: &mut Pen) -> Res<()> {
    // Load switch.
    p.off("SENSOR_EN", "U7", "3", 3.0)?;
    p.side("3V3", "U7", "1", 1.0, 6.0)?;
    p.side("GND", "U7", "2", 1.0, 6.0)?;
    p.wire("3V3S", &[p.at("U7", "5")?, p.at("C17", "1")?])?;
    p.flag("3V3S", gp(40.0, 23.0))?;
    p.wire("GND", &[p.at("C17", "2")?, gp(50.0, 27.0)])?;
    p.flag("GND", gp(50.0, 27.0))?;
    // Climate sensor: supply pins share a rail, ground pins share a ground.
    let top: Vec<Point> = ["1", "6", "8"]
        .iter()
        .map(|n| p.at("U5", n))
        .collect::<Res<_>>()?;
    for q in &top {
        p.wire("3V3S", &[*q, Point::new(q.x, q.y - GRID)])?;
    }
    let mut rail: Vec<Point> = top.iter().map(|q| Point::new(q.x, q.y - GRID)).collect();
    rail.push(Point::new(rail[2].x + 4.0 * GRID, rail[2].y));
    p.wire("3V3S", &rail)?;
    p.dot("3V3S", rail[1])?;
    p.flag("3V3S", rail[3])?;
    let bottom: Vec<Point> = ["3", "5", "7"]
        .iter()
        .map(|n| p.at("U5", n))
        .collect::<Res<_>>()?;
    for q in &bottom {
        p.wire("GND", &[*q, Point::new(q.x, q.y + GRID)])?;
    }
    let low: Vec<Point> = bottom.iter().map(|q| Point::new(q.x, q.y + GRID)).collect();
    let end = Point::new(low[2].x + 4.0 * GRID, low[2].y);
    p.wire("GND", &[low[0], low[1], low[2], end])?;
    p.dot("GND", low[1])?;
    p.flag("GND", end)?;
    p.sig("I2C_SCL", "U5", "2", 10.0)?;
    p.sig("I2C_SDA", "U5", "4", 10.0)?;
    for c in ["C14", "C15"] {
        p.rail("3V3S", c, "1", 2.0)?;
        p.rail("GND", c, "2", 2.0)?;
    }
    // Light sensor.
    p.side("3V3S", "U6", "6", 1.0, 6.0)?;
    let bottom: Vec<Point> = ["2", "4"]
        .iter()
        .map(|n| p.at("U6", n))
        .collect::<Res<_>>()?;
    for q in &bottom {
        p.wire("GND", &[*q, Point::new(q.x, q.y + GRID)])?;
    }
    let low: Vec<Point> = bottom.iter().map(|q| Point::new(q.x, q.y + GRID)).collect();
    let end = Point::new(low[1].x + 4.0 * GRID, low[1].y);
    p.wire("GND", &[low[0], low[1], end])?;
    p.flag("GND", end)?;
    p.sig("I2C_SCL", "U6", "1", 10.0)?;
    p.sig("I2C_SDA", "U6", "3", 10.0)?;
    p.rail("3V3S", "C16", "1", 2.0)?;
    p.rail("GND", "C16", "2", 2.0)?;
    // Pull-ups.
    p.rail("3V3S", "R8", "1", 2.0)?;
    p.sig("I2C_SCL", "R8", "2", 10.0)?;
    p.rail("3V3S", "R9", "1", 2.0)?;
    p.sig("I2C_SDA", "R9", "2", 10.0)?;
    // Indicators and buttons.
    for (i, (r, d)) in [
        ("R10", "D3"),
        ("R11", "D4"),
        ("R12", "D5"),
        ("R13", "D6"),
        ("R14", "D7"),
        ("R15", "D8"),
    ]
    .into_iter()
    .enumerate()
    {
        branch(p, &format!("LED{i}"), r, d)?;
    }
    p.off("BTN1", "SW2", "1", 3.0)?;
    p.rail("GND", "SW2", "2", 2.0)?;
    p.off("BTN2", "SW3", "1", 3.0)?;
    p.rail("GND", "SW3", "2", 2.0)?;
    Ok(())
}

/// Fail when a drawn object shows on another page than the part it serves.
///
/// Wires and labels carry no page of their own: the document puts them on the
/// page of the nearest pin of their net, so a stray object would appear on
/// the wrong page without any error.
///
/// # Rules
/// - Every failing object is listed, so one run shows all of them.
///
/// # Dependencies
/// - `crates/doc/src/lib.rs` (`Project::on_schematic_page`)
///
/// # Do not
/// - Move an object to fix it here; move the part or the stub in `SPOTS` or the page function.
pub fn check_pages(g: &Gen, sheets: &[u64], made: &[(u64, usize)]) -> Res<()> {
    let p = &g.s.project;
    let mut bad = Vec::new();
    for (id, page) in made {
        if p.on_schematic_page(sheets[*page], *id) {
            continue;
        }
        let what = p
            .labels
            .iter()
            .find(|l| l.id == *id)
            .map(|l| {
                format!(
                    "{} label {} at {:.1},{:.1}",
                    l.kind,
                    p.net_name(l.net),
                    l.position.x / GRID,
                    l.position.y / GRID
                )
            })
            .or_else(|| {
                p.drawn_wires.iter().find(|w| w.id == *id).map(|w| {
                    let f = w.points.first().copied().unwrap_or_default();
                    format!(
                        "wire {:?} from {:.1},{:.1}",
                        w.net.map(|n| p.net_name(n)),
                        f.x / GRID,
                        f.y / GRID
                    )
                })
            })
            .unwrap_or_else(|| format!("object {id}"));
        bad.push(format!("{what} not on page {page}"));
    }
    if bad.is_empty() {
        Ok(())
    } else {
        Err(bad.join("\n"))
    }
}

// ---------------------------------------------------------------------------
// Audit: the drawn schematic measured the way the canvas paints it.

/// Pixels per millimetre of the canvas when the A4 sheet is fitted to the
/// 1600 x 1000 capture window.
const PX: f64 = 2.69;

/// Schematic zoom the showcase audit uses: pixels per millimetre on the A4 sheet.
pub(crate) const AUDIT_VIEW: pcbcraft_doc::schematic_label::View =
    pcbcraft_doc::schematic_label::View {
        zoom_px_per_mm: PX,
        mirror: false,
        turns: 0,
        up: false,
    };

/// A rectangle as x0, y0, x1, y1 in millimetres.
pub(crate) type Rect = (f64, f64, f64, f64);

/// The middle of a rectangle in grid steps, for messages.
fn spot_text(r: Rect) -> String {
    format!(
        "{:.1},{:.1}",
        (r.0 + r.2) / 2.0 / GRID,
        (r.1 + r.3) / 2.0 / GRID
    )
}

fn grow(r: Rect, by: f64) -> Rect {
    (r.0 - by, r.1 - by, r.2 + by, r.3 + by)
}

fn hit(a: Rect, b: Rect) -> bool {
    a.0 < b.2 && b.0 < a.2 && a.1 < b.3 && b.1 < a.3
}

/// Whether the segment passes through the rectangle.
fn cuts(seg: (Point, Point), r: Rect) -> bool {
    let (a, b) = seg;
    if a.x.max(b.x) <= r.0 || a.x.min(b.x) >= r.2 || a.y.max(b.y) <= r.1 || a.y.min(b.y) >= r.3 {
        return false;
    }
    // Sample along the segment: it is axis-aligned or short, so this is exact enough.
    let n = 40;
    (0..=n).any(|i| {
        let t = f64::from(i) / f64::from(n);
        let (x, y) = (a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
        x > r.0 && x < r.2 && y > r.1 && y < r.3
    })
}

/// Where two segments cross at a point that is an end of neither.
fn crosses(a: (Point, Point), b: (Point, Point)) -> bool {
    let d = |p: Point, q: Point, r: Point| (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
    let (d1, d2) = (d(b.0, b.1, a.0), d(b.0, b.1, a.1));
    let (d3, d4) = (d(a.0, a.1, b.0), d(a.0, a.1, b.1));
    let eps = 1e-6;
    d1 * d2 < -eps && d3 * d4 < -eps
}

/// A mono-spaced text of `font` pixels as a rectangle: `anchor` is the middle
/// of the top, bottom or middle edge.
fn text_box(text: &str, font: f64, x: f64, y: f64, vertical: char) -> Rect {
    let w = text.chars().count() as f64 * 0.6 * font / PX;
    let h = font * 1.2 / PX;
    match vertical {
        'b' => (x - w / 2.0, y - h, x + w / 2.0, y),
        't' => (x - w / 2.0, y, x + w / 2.0, y + h),
        _ => (x - w / 2.0, y - h / 2.0, x + w / 2.0, y + h / 2.0),
    }
}

/// Text box for a net label in the audit, matching canvas anchor rules.
fn net_label_audit_rect(text: &str, spot: pcbcraft_doc::schematic_label::LabelSpot) -> Rect {
    pcbcraft_doc::schematic_label::label_audit_rect(text, spot, PX)
}

/// Net name from a collect text key for a schematic `label` object.
fn label_collect_net_name(key: &str) -> Option<&str> {
    key.strip_prefix("label ")?.split(" id ").next()
}

/// Audit rectangle for one net label on a page. Used by showcase tests.
#[cfg(test)]
pub(crate) fn audit_net_label_rect(
    p: &pcbcraft_doc::Project,
    page: u64,
    net_name: &str,
) -> Option<Rect> {
    let l = p.labels.iter().find(|l| {
        l.kind == "label" && p.net_name(l.net) == net_name && p.on_schematic_page(page, l.id)
    })?;
    Some(net_label_audit_rect_for_label(p, l))
}

/// Label rectangle as [`collect`] reports it for one label id.
#[cfg(test)]
pub(crate) fn audit_net_label_rect_by_id(
    p: &pcbcraft_doc::Project,
    page: u64,
    label_id: u64,
) -> Option<Rect> {
    let l = p.labels.iter().find(|l| l.id == label_id)?;
    let name = p.net_name(l.net);
    let key = format!("label {name} id {label_id}");
    collect(p, page)
        .texts
        .into_iter()
        .find(|(k, _)| k == &key)
        .map(|(_, r)| r)
}

#[cfg(test)]
pub(crate) fn net_label_audit_rect_for_label(
    p: &pcbcraft_doc::Project,
    l: &pcbcraft_doc::Label,
) -> Rect {
    let name = p.net_name(l.net);
    let spot = pcbcraft_doc::schematic_label::label_spot(p, l, AUDIT_VIEW);
    net_label_audit_rect(name, spot)
}

#[cfg(test)]
pub(crate) fn legacy_center_above_label_rect(name: &str, l: &pcbcraft_doc::Label) -> Rect {
    text_box(name, 12.0, l.position.x, l.position.y, 'b')
}

struct Page {
    texts: Vec<(String, Rect)>,
    bodies: Vec<(String, Rect)>,
    segments: Vec<(String, Point, Point)>,
    symbols: Vec<(String, Rect)>,
}

/// Everything one page puts on the canvas.
fn collect(p: &pcbcraft_doc::Project, page: u64) -> Page {
    let mut out = Page {
        texts: Vec::new(),
        bodies: Vec::new(),
        segments: Vec::new(),
        symbols: Vec::new(),
    };
    for c in p
        .components
        .iter()
        .flat_map(|c| c.schematic_views())
        .filter(|c| c.sheet == page)
    {
        let at = |q: Point| c.position.offset(q.rotate(-c.rotation));
        let Some(library) = &c.library_symbol else {
            continue;
        };
        let extent = c
            .drawing_points()
            .iter()
            .map(|q| q.rotate(-c.rotation).y.abs())
            .fold(0.0, f64::max)
            + 14.0 / PX;
        out.texts.push((
            format!("{} reference", c.reference),
            text_box(&c.reference, 15.0, c.position.x, c.position.y - extent, 'b'),
        ));
        out.texts.push((
            format!("{} value", c.reference),
            text_box(&c.value, 12.0, c.position.x, c.position.y + extent, 't'),
        ));
        let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for g in library
            .definition
            .graphics
            .iter()
            .filter(|g| (g.unit == 0 || g.unit == library.unit) && g.body_style <= 1)
        {
            for q in g.primitive.path_points() {
                let w = at(q);
                x0 = x0.min(w.x);
                y0 = y0.min(w.y);
                x1 = x1.max(w.x);
                y1 = y1.max(w.y);
            }
        }
        if x0 < x1 {
            out.bodies.push((c.reference.clone(), (x0, y0, x1, y1)));
        }
        for pin in library.definition.pins.iter().filter(|q| {
            (q.unit == 0 && library.unit == 1 || q.unit == library.unit) && q.body_style <= 1
        }) {
            if pin.name == "~" || pin.name.is_empty() {
                continue;
            }
            let (start, end) = (at(pin.position), at(pin.stem_end()));
            let (dx, dy) = (end.x - start.x, end.y - start.y);
            let w = pin.name.chars().count() as f64 * 6.0 / PX;
            let h = 10.0 / PX;
            let (sx, sy) = (3.0 / PX, 3.0 / PX);
            let r = if dx.abs() >= dy.abs() {
                if dx < 0.0 {
                    (end.x - sx - w, end.y - sy - h, end.x - sx, end.y - sy)
                } else {
                    (end.x + sx, end.y - sy - h, end.x + sx + w, end.y - sy)
                }
            } else if dy > 0.0 {
                (end.x + sx, end.y + sy, end.x + sx + w, end.y + sy + h)
            } else {
                (end.x + sx, end.y - sy - h, end.x + sx + w, end.y - sy)
            };
            out.texts
                .push((format!("{} pin name {}", c.reference, pin.name), r));
        }
        let centre = c.position;
        for pin in &c.pins {
            let q = at(pin.offset);
            let (tx, ty) = (centre.x - q.x, centre.y - q.y);
            let (cx, cy) = if tx.abs() >= ty.abs() {
                (q.x + tx.signum() * 7.0 / PX, q.y - 10.0 / PX)
            } else {
                (q.x + 9.0 / PX, q.y + ty.signum() * 9.0 / PX)
            };
            out.texts.push((
                format!("{} pin number {}", c.reference, pin.number),
                text_box(&pin.number, 11.0, cx, cy, 'm'),
            ));
        }
    }
    for w in &p.wires {
        if !p.on_schematic_page(page, w.id) {
            continue;
        }
        if let Some(path) = p.wire_path(w) {
            for s in path.windows(2) {
                out.segments
                    .push((p.net_name(w.net).to_string(), s[0], s[1]));
            }
            push_wire_label(&mut out, p, page, w.net, p.net_name(w.net), &path, false);
        }
    }
    for w in &p.drawn_wires {
        if !p.on_schematic_page(page, w.id) {
            continue;
        }
        let net = w.net.map_or("", |n| p.net_name(n)).to_string();
        for s in w.points.windows(2) {
            out.segments.push((net.clone(), s[0], s[1]));
        }
        if let Some(net_id) = w.net
            && w.points.len() >= 2
        {
            push_wire_label(&mut out, p, page, net_id, &net, &w.points, true);
        }
    }
    for l in &p.labels {
        if !p.on_schematic_page(page, l.id) {
            continue;
        }
        let name = p.net_name(l.net);
        let (x, y) = (l.position.x, l.position.y);
        match l.kind.as_str() {
            "label" => {
                let spot = pcbcraft_doc::schematic_label::label_spot(p, l, AUDIT_VIEW);
                out.texts.push((
                    format!("label {name} id {}", l.id),
                    net_label_audit_rect(name, spot),
                ));
            }
            "power" => {
                if name.starts_with("GND") {
                    out.symbols.push((
                        format!("ground symbol {name}"),
                        (x - 1.8, y + 0.3, x + 1.8, y + 1.8),
                    ));
                    out.texts.push((
                        format!("ground name {name}"),
                        text_box(name, 12.0, x, y + 2.4, 't'),
                    ));
                } else {
                    out.symbols.push((
                        format!("supply symbol {name}"),
                        (x - 1.6, y - 5.0, x + 1.6, y - 0.3),
                    ));
                    out.texts.push((
                        format!("supply name {name}"),
                        text_box(name, 12.0, x, y - 5.8, 'b'),
                    ));
                }
            }
            _ => {}
        }
    }
    for port in p.ports.iter().filter(|q| q.sheet == page) {
        out.texts.push((
            format!("port {}", port.name),
            text_box(
                &format!("[{}]", port.name),
                12.0,
                port.position.x,
                port.position.y,
                'm',
            ),
        ));
    }
    out
}

/// Along-run fraction for a net name on a wire, as `paint_schematic` passes it.
fn wire_label_fraction(p: &pcbcraft_doc::Project, net: u64) -> Option<f64> {
    if power_kind(p.net_name(net)) == Some(PowerLabel::Ground) {
        return None;
    }
    Some(if canvas_power_net(p, net) { 0.72 } else { 0.5 })
}

/// Ground or supply naming, mirrored from the canvas `power_kind`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PowerLabel {
    Ground,
    Rail,
}

fn power_kind(name: &str) -> Option<PowerLabel> {
    let n = name.trim().to_ascii_uppercase();
    let n = n.trim_start_matches('+');
    if n.is_empty() || n == "UNASSIGNED" {
        return None;
    }
    if n.starts_with("GND") || matches!(n, "VSS" | "0V" | "EARTH" | "AGND" | "DGND" | "PGND") {
        return Some(PowerLabel::Ground);
    }
    let digit_v = n.chars().next().is_some_and(|c| c.is_ascii_digit())
        && n.chars().any(|c| c == 'V')
        && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '.');
    if n.starts_with("VCC")
        || n.starts_with("VDD")
        || matches!(n, "VBUS" | "VIN" | "VBAT" | "V")
        || digit_v
    {
        return Some(PowerLabel::Rail);
    }
    None
}

/// Nets the canvas paints as a supply symbol, by name or `power` label.
fn canvas_power_net(p: &pcbcraft_doc::Project, net: u64) -> bool {
    if power_kind(p.net_name(net)).is_some() {
        return true;
    }
    p.labels.iter().any(|l| l.kind == "power" && l.net == net)
}

fn run_point(run: (Point, Point), fraction: f64) -> Point {
    Point::new(
        run.0.x + (run.1.x - run.0.x) * fraction,
        run.0.y + (run.1.y - run.0.y) * fraction,
    )
}

fn push_wire_label(
    out: &mut Page,
    p: &pcbcraft_doc::Project,
    page: u64,
    net: u64,
    name: &str,
    path: &[Point],
    drawn: bool,
) {
    if path.len() == 2 && segment_len(path[0], path[1]) <= 7.0 * GRID {
        return;
    }
    if p.labels
        .iter()
        .any(|l| l.kind == "label" && l.net == net && p.on_schematic_page(page, l.id))
    {
        return;
    }
    if drawn && canvas_power_net(p, net) {
        return;
    }
    if drawn && p.ports.iter().any(|q| q.sheet == page && q.net == net) {
        return;
    }
    let Some(fraction) = wire_label_fraction(p, net) else {
        return;
    };
    let Some(run) = net_label_run(path) else {
        return;
    };
    let at = run_point(run, fraction);
    let vertical = (run.0.x - run.1.x).abs() < 1e-6;
    let key = format!("{name} wire label");
    if vertical {
        out.texts
            .push((key, text_box(name, 12.0, at.x + 7.0 / PX, at.y, 'm')));
    } else {
        out.texts.push((key, text_box(name, 12.0, at.x, at.y, 'b')));
    }
}

/// The longest horizontal segment among these pairs, else the longest segment.
fn longest_segment(segments: &[(Point, Point)]) -> Option<(Point, Point)> {
    let len = |a: Point, b: Point| a.distance(b);
    let horizontal = |a: Point, b: Point| (a.y - b.y).abs() < 1e-6;
    segments
        .iter()
        .filter(|(a, b)| horizontal(*a, *b))
        .max_by(|a, b| len(a.0, a.1).total_cmp(&len(b.0, b.1)))
        .or_else(|| {
            segments
                .iter()
                .max_by(|a, b| len(a.0, a.1).total_cmp(&len(b.0, b.1)))
        })
        .copied()
}

const MIN_RUN_MM: f64 = 1e-6;
const PIN_STUB_MM: f64 = 3.0;

fn segment_len(a: Point, b: Point) -> f64 {
    a.distance(b)
}

fn pin_stub_segment(a: Point, b: Point) -> bool {
    let l = segment_len(a, b);
    MIN_RUN_MM < l && l <= PIN_STUB_MM + 0.5
}

/// Interior wire segment where the canvas paints the net name, skipping pin stubs.
fn net_label_run(path: &[Point]) -> Option<(Point, Point)> {
    if path.len() < 2 {
        return None;
    }
    let segments: Vec<(Point, Point)> = path.windows(2).map(|w| (w[0], w[1])).collect();
    let meaningful: Vec<(Point, Point)> = segments
        .iter()
        .copied()
        .filter(|(a, b)| segment_len(*a, *b) > MIN_RUN_MM)
        .collect();
    if meaningful.is_empty() {
        return None;
    }
    let pick_from = if segments.len() > 2
        && pin_stub_segment(segments[0].0, segments[0].1)
        && pin_stub_segment(
            segments[segments.len() - 1].0,
            segments[segments.len() - 1].1,
        ) {
        segments[1..segments.len() - 1]
            .iter()
            .copied()
            .filter(|(a, b)| segment_len(*a, *b) > MIN_RUN_MM)
            .collect::<Vec<_>>()
    } else {
        meaningful.clone()
    };
    longest_segment(&pick_from).or_else(|| longest_segment(&meaningful))
}

/// The inner frame of the sheet and its title block, in millimetres, as the
/// canvas derives them from everything drawn on all pages.
fn frame(p: &pcbcraft_doc::Project) -> (Rect, Rect) {
    let mut pts: Vec<Point> = Vec::new();
    for c in p.components.iter().flat_map(|c| c.schematic_views()) {
        pts.push(c.position);
        for pin in &c.pins {
            pts.push(c.position.offset(pin.offset.rotate(-c.rotation)));
        }
        pts.extend(
            c.drawing_points()
                .iter()
                .map(|q| c.position.offset(q.rotate(-c.rotation))),
        );
    }
    for w in &p.wires {
        if let Some(path) = p.wire_path(w) {
            pts.extend(path);
        }
    }
    for w in &p.drawn_wires {
        pts.extend(w.points.iter().copied());
    }
    pts.extend(p.labels.iter().map(|l| l.position));
    pts.extend(p.ports.iter().map(|q| q.position));
    let (mut lo, mut hi) = (pts[0], pts[0]);
    for q in &pts {
        lo = Point::new(lo.x.min(q.x), lo.y.min(q.y));
        hi = Point::new(hi.x.max(q.x), hi.y.max(q.y));
    }
    let (clo, chi) = (
        Point::new(lo.x - 6.0, lo.y - 12.0),
        Point::new(hi.x + 6.0, hi.y + 14.0),
    );
    let (w, h) = (297.0, 210.0);
    let band = (w * 0.02_f64).clamp(3.0, 8.0);
    let tb_w = (w * 0.32_f64).clamp(36.0, 110.0);
    let tb_h = tb_w * 0.25;
    let (cx, cy) = ((clo.x + chi.x) / 2.0, (clo.y + chi.y) / 2.0);
    let sx = (cx - w / 2.0).round();
    let sy = (cy - band - (h - 2.0 * band - tb_h) / 2.0).round();
    let inner = (sx + band, sy + band, sx + w - band, sy + h - band);
    let block = (inner.2 - tb_w, inner.3 - tb_h, inner.2, inner.3);
    (inner, block)
}

/// Every layout problem on the three pages, as plain sentences.
/// Returns an empty list when the schematic is clean.
/// Catches overlap, wires through parts, objects past the frame and off-grid placement before screenshots.
///
/// # Rules
/// - Text size uses the A4 fit of a 1600 x 1000 window (`PX`).
/// - The frame matches the canvas.
///
/// # Dependencies
/// - `crates/ui-egui/src/canvas.rs` (text sizes and offsets, mirrored by the constants here)
/// - `crates/ui-egui/src/canvas/sheet.rs` (frame and title block, mirrored by `frame`)
///
/// # Do not
/// - Edit the project; this only reads it.
pub fn audit(p: &pcbcraft_doc::Project) -> Vec<String> {
    let mut out = Vec::new();
    let (inner, block) = frame(p);
    let mut pages = vec![0];
    pages.extend(p.sheets.iter().map(|s| s.id));
    for (n, page) in pages.iter().enumerate() {
        let c = collect(p, *page);
        let at = |what: &str| format!("page {} {what}", n + 1);
        for (i, (na, a)) in c.texts.iter().enumerate() {
            let tight = grow(*a, -0.3);
            let own = |x: &str, y: &str| x.split(' ').next() == y.split(' ').next();
            for (nb, b) in c.texts.iter().skip(i + 1) {
                let numbers = na.contains("pin number") && nb.contains("pin number");
                let label_pair = na.starts_with("label ") && nb.starts_with("label ");
                let port_caption = |s: &str| s.starts_with("port ");
                let beside_port = na.starts_with("label ") && port_caption(nb)
                    || port_caption(na) && nb.starts_with("label ");
                let part_value = |s: &str| s.contains(" value");
                let value_near_label = (part_value(na) && nb.starts_with("label "))
                    || (part_value(nb) && na.starts_with("label "));
                let pin_caption = |s: &str| s.contains("pin number") || s.contains("pin name");
                let supply_at_pin = |s: &str| s.starts_with("supply ") || s.starts_with("ground ");
                let stub_join =
                    pin_caption(na) && supply_at_pin(nb) || pin_caption(nb) && supply_at_pin(na);
                if hit(tight, grow(*b, -0.3))
                    && !(numbers && own(na, nb))
                    && !stub_join
                    && !label_pair
                    && !beside_port
                    && !value_near_label
                {
                    out.push(at(&format!("{na} overlaps {nb} near {}", spot_text(*a))));
                }
            }
            // A pin number is painted by the canvas right beside its pin, on the
            // pin's own wire and symbol; only other text can collide with it.
            if na.contains("pin number") {
                continue;
            }
            for (nb, b) in &c.symbols {
                let supply_dup = label_collect_net_name(na)
                    .zip(nb.strip_prefix("supply symbol "))
                    .is_some_and(|(label, supply)| label == supply);
                if hit(tight, *b) && !supply_dup {
                    out.push(at(&format!("{na} overlaps {nb} near {}", spot_text(*a))));
                }
            }
            for (nb, b) in &c.bodies {
                let own = na.split(' ').next() == Some(nb.as_str()) && na.contains("pin name");
                if !own && hit(tight, *b) && !na.starts_with("label ") {
                    out.push(at(&format!("{na} covers part {nb}")));
                }
            }
            for (net, s0, s1) in &c.segments {
                let names_wire = label_collect_net_name(na).is_some_and(|n| n == net.as_str())
                    || *na == format!("{net} wire label");
                if cuts((*s0, *s1), tight) && !names_wire {
                    out.push(at(&format!("{na} sits on a wire of {net}")));
                }
            }
            if a.0 < inner.0 + 2.0
                || a.1 < inner.1 + 2.0
                || a.2 > inner.2 - 2.0
                || a.3 > inner.3 - 2.0
            {
                out.push(at(&format!("{na} leaves the frame")));
            }
            if hit(*a, grow(block, 2.0)) {
                out.push(at(&format!("{na} touches the title block")));
            }
        }
        for (nb, b) in &c.bodies {
            for (net, s0, s1) in &c.segments {
                if cuts((*s0, *s1), grow(*b, -0.3)) {
                    out.push(at(&format!("a wire of {net} crosses part {nb}")));
                }
            }
        }
        for (i, (na, a)) in c.bodies.iter().enumerate() {
            for (nb, b) in c.bodies.iter().skip(i + 1) {
                if hit(grow(*a, -0.3), grow(*b, -0.3)) {
                    out.push(at(&format!("part {na} overlaps part {nb}")));
                }
            }
        }
        for (i, (na, a0, a1)) in c.segments.iter().enumerate() {
            for (nb, b0, b1) in c.segments.iter().skip(i + 1) {
                if na != nb && crosses((*a0, *a1), (*b0, *b1)) {
                    out.push(at(&format!("a wire of {na} crosses a wire of {nb}")));
                }
            }
        }
    }
    let on_grid = |v: f64| ((v / GRID).round() * GRID - v).abs() < 1e-6;
    for c in p.components.iter().flat_map(|c| c.schematic_views()) {
        for pin in &c.pins {
            if let Some(q) = c.pin_position(&pin.number)
                && !(on_grid(q.x) && on_grid(q.y))
            {
                out.push(format!(
                    "pin {}.{} is off the grid",
                    c.reference, pin.number
                ));
            }
        }
    }
    for w in &p.drawn_wires {
        if w.points.iter().any(|q| !(on_grid(q.x) && on_grid(q.y))) {
            out.push(format!(
                "a wire of {} has a vertex off the grid",
                w.net.map_or("", |n| p.net_name(n))
            ));
        }
    }
    out.sort();
    out.dedup();
    out
}

#[cfg(test)]
mod collect_pin_label_audit {
    use super::{
        AUDIT_VIEW, collect, legacy_center_above_label_rect, net_label_audit_rect_for_label,
    };
    use pcbcraft_doc::{Label, Net, Project, component_template, schematic_label::label_spot};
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

    fn label_on_pin(
        p: &mut Project,
        reference: &str,
        at: Point,
        rot: f64,
        net_name: &str,
    ) -> Result<Label, String> {
        let net = net_id(p, net_name);
        let id = p.components.iter().map(|c| c.id).max().unwrap_or(0) + 1;
        let mut c =
            component_template("resistor", id, reference.into(), at).ok_or("resistor template")?;
        c.rotation = rot;
        let pin_at = c.pin_position("1").ok_or("pin 1 position")?;
        p.components.push(c);
        let idx = p.components.len() - 1;
        p.components[idx]
            .pins
            .iter_mut()
            .find(|q| q.number == "1")
            .ok_or("pin 1")?
            .net = Some(net);
        let label_id = p.labels.iter().map(|l| l.id).max().unwrap_or(0) + 1;
        let l = Label {
            id: label_id,
            kind: "label".into(),
            net,
            text: String::new(),
            position: pin_at,
            rotation: 0.0,
            style: String::new(),
        };
        p.labels.push(l.clone());
        Ok(l)
    }

    fn rects_close(a: (f64, f64, f64, f64), b: (f64, f64, f64, f64)) -> bool {
        const EPS: f64 = 1e-4;
        (a.0 - b.0).abs() < EPS
            && (a.1 - b.1).abs() < EPS
            && (a.2 - b.2).abs() < EPS
            && (a.3 - b.3).abs() < EPS
    }

    /// [`collect`] must size pin net labels with `label_spot`, not centre-above storage.
    #[test]
    fn collect_reports_label_spot_boxes_for_pin_labels() -> T {
        const NAME: &str = "LONGNET";
        let mut p = Project::default();
        let l_side = label_on_pin(&mut p, "R1", Point::new(0.0, 0.0), 0.0, NAME)?;
        let l_vert = label_on_pin(&mut p, "R2", Point::new(40.0, 0.0), 90.0, NAME)?;
        let page = 0u64;
        let c = collect(&p, page);
        let char_count = NAME.chars().count() as f64;

        for l in [&l_side, &l_vert] {
            let name = p.net_name(l.net);
            let key = format!("label {name} id {}", l.id);
            let from_collect = c
                .texts
                .iter()
                .find(|(k, _)| k == &key)
                .map(|(_, r)| *r)
                .ok_or_else(|| format!("collect should list {key}"))?;
            let expected = net_label_audit_rect_for_label(&p, l);
            assert!(
                rects_close(from_collect, expected),
                "{key} should match label_spot audit box: {from_collect:?} vs {expected:?}"
            );
            let legacy = legacy_center_above_label_rect(name, l);
            assert!(
                !rects_close(from_collect, legacy),
                "{key} must not use the off-pin centre-above box"
            );
        }

        let v_key = format!("label {NAME} id {}", l_vert.id);
        let v_rect = c
            .texts
            .iter()
            .find(|(k, _)| k == &v_key)
            .map(|(_, r)| *r)
            .ok_or("vertical pin label")?;
        let v_spot = label_spot(&p, &l_vert, AUDIT_VIEW);
        let v_w = v_rect.2 - v_rect.0;
        let along_pin = v_spot.at.distance(v_spot.end);
        assert!(
            v_w > along_pin * 2.0,
            "vertical pin label width in collect should use character count, not along-pin span"
        );
        assert!(
            v_w > char_count * 0.5,
            "multi-character vertical label should be wider than one letter step in collect"
        );
        Ok(())
    }
}
