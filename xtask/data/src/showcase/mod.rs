//! `cargo xtask showcase` builds `examples/` from `design.rs` with byte-stable engine commands.
//! # Rules
//! - Only engine commands mutate the project. The final save is the sole file write.
//! - Output ignores time, environment and hash-map iteration order.
//! # Dependencies
//! - xtask/data/src/showcase/design.rs
//! - xtask/data/src/showcase/parts.rs
//! - xtask/data/src/showcase/board.rs
//! - xtask/data/src/showcase/schematic.rs
//! - xtask/data/src/showcase/simulation.rs
//! - crates/engine/src/lib.rs
//! - crates/io/src/lib.rs
//! # Do not
//! - Read a third-party library file; every part is defined in `parts.rs`.
mod board;
mod copper;
mod design;
mod finish;
mod layout;
mod parts;
mod routes;
mod schematic;
mod simulation;

use design::{PARTS, PINS, SHEETS};
use parts::{BoxUnit, PinSpec};
use pcbcraft_engine::Session;
use pcbcraft_geom::Point;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;

/// Engine session plus the lookups the generator needs while it builds.
pub struct Gen {
    pub s: Session,
    pub comp: BTreeMap<&'static str, u64>,
    pub nets: BTreeMap<String, u64>,
}

type Res<T> = Result<T, String>;

impl Gen {
    /// Run one engine command and return its `result` object.
    pub fn cmd(&mut self, id: &str, params: Value) -> Res<Value> {
        let out = self
            .s
            .execute(id, params, None)
            .map_err(|e| format!("{id}: {e}"))?;
        Ok(out["result"].clone())
    }

    pub fn id_of(&self, reference: &str) -> Res<u64> {
        self.comp
            .get(reference)
            .copied()
            .ok_or_else(|| format!("unknown reference {reference}"))
    }
}

fn pin(number: &'static str, name: &'static str, kind: &'static str) -> PinSpec {
    (number, name, kind)
}

/// Every library symbol the design uses.
fn symbols() -> Vec<pcbcraft_library::SymbolDefinition> {
    let io = "bidirectional";
    let pw = "power_in";
    vec![
        parts::resistor("R_0402", "10 k", "Chip_0402_N"),
        parts::resistor("R_0603", "1 k", "Chip_0603_N"),
        parts::capacitor("C_0402", "100 nF", "Chip_0402_N"),
        parts::capacitor("C_0603", "10 uF", "Chip_0603_N"),
        parts::diode("LED_0603", "D", "LED", "LED_0603_N", true),
        parts::diode("TVS_SOD323", "D", "TVS", "SOD-323_N", false),
        parts::fuse("FUSE_1206", "500 mA", "Chip_1206_N"),
        parts::switch("SW_TACT", "Button", "Tact_4p5_N"),
        parts::crystal("XTAL_3225", "16 MHz", "Crystal_3225_N"),
        parts::test_point("TP_PAD", "TP", "Test_Pad_N"),
        parts::boxed(
            "USB_C_PWR",
            "J",
            "USB-C",
            "Power and USB 2.0 receptacle",
            "USB_C_Receptacle_N",
            &[BoxUnit {
                unit: 1,
                width: 25.4,
                pitch: 5.08,
                column: 5.08,
                left: vec![
                    pin("1", "GND", pw),
                    pin("8", "GND", pw),
                    pin("9", "SHELL", "passive"),
                    pin("10", "SHELL", "passive"),
                    pin("11", "SHELL", "passive"),
                    pin("12", "SHELL", "passive"),
                ],
                right: vec![
                    pin("2", "VBUS", "power_out"),
                    pin("7", "VBUS", "power_out"),
                    pin("3", "CC1", io),
                    pin("6", "CC2", io),
                    pin("4", "D+", io),
                    pin("5", "D-", io),
                ],
                top: vec![],
                bottom: vec![],
            }],
        ),
        parts::boxed(
            "BATT_2",
            "J",
            "Battery",
            "Two-pin battery connector",
            "Battery_2P_N",
            &[BoxUnit {
                unit: 1,
                width: 10.16,
                pitch: 5.08,
                column: 5.08,
                left: vec![],
                right: vec![pin("1", "+", "passive"), pin("2", "-", pw)],
                top: vec![],
                bottom: vec![],
            }],
        ),
        parts::boxed(
            "CHG_SOT23_5",
            "U",
            "Charger",
            "Single-cell linear charger",
            "SOT-23-5_N",
            &[BoxUnit {
                unit: 1,
                width: 25.4,
                pitch: 5.08,
                column: 10.16,
                left: vec![pin("", "", pw), pin("4", "PROG", "input")],
                right: vec![
                    pin("3", "VBAT", "power_out"),
                    pin("5", "STAT", "open_collector"),
                ],
                top: vec![pin("1", "VDD", pw)],
                bottom: vec![pin("2", "VSS", pw)],
            }],
        ),
        parts::boxed(
            "LDO_SOT23_5",
            "U",
            "Regulator",
            "Low-dropout regulator",
            "SOT-23-5_N",
            &[BoxUnit {
                unit: 1,
                width: 25.4,
                pitch: 5.08,
                column: 10.16,
                left: vec![pin("3", "EN", "input")],
                right: vec![pin("5", "OUT", "power_out"), pin("4", "NC", "no_connect")],
                top: vec![pin("1", "IN", pw)],
                bottom: vec![pin("2", "GND", pw)],
            }],
        ),
        parts::boxed(
            "SWITCH_SOT23_5",
            "U",
            "Load switch",
            "High-side load switch",
            "SOT-23-5_N",
            &[BoxUnit {
                unit: 1,
                width: 25.4,
                pitch: 5.08,
                column: 10.16,
                left: vec![pin("3", "EN", "input")],
                right: vec![pin("5", "OUT", "power_out"), pin("4", "NC", "no_connect")],
                top: vec![pin("1", "IN", pw)],
                bottom: vec![pin("2", "GND", pw)],
            }],
        ),
        parts::boxed(
            "MCU_QFN32",
            "U",
            "Microcontroller",
            "32-bit microcontroller with USB device",
            "QFN-32_N",
            &[
                BoxUnit {
                    unit: 1,
                    width: 40.64,
                    pitch: 5.08,
                    column: 5.08,
                    left: vec![
                        pin("29", "SWDIO", io),
                        pin("28", "SWCLK", "input"),
                        pin("27", "UART_TX", "output"),
                        pin("26", "UART_RX", "input"),
                    ],
                    right: vec![
                        pin("24", "SPI_CS", "output"),
                        pin("23", "SPI_SCK", "output"),
                        pin("22", "SPI_MOSI", "output"),
                        pin("21", "SPI_MISO", "input"),
                    ],
                    top: vec![],
                    bottom: vec![],
                },
                BoxUnit {
                    unit: 2,
                    width: 20.32,
                    pitch: 5.08,
                    column: 5.08,
                    left: vec![],
                    right: vec![
                        pin("19", "I2C_SCL", io),
                        pin("18", "I2C_SDA", io),
                        pin("17", "SENSOR_EN", "output"),
                        pin("7", "USB_DP", io),
                        pin("6", "USB_DM", io),
                        pin("20", "BTN1", "input"),
                        pin("5", "BTN2", "input"),
                        pin("4", "PA0", io),
                    ],
                    top: vec![],
                    bottom: vec![],
                },
                BoxUnit {
                    unit: 3,
                    width: 10.16,
                    pitch: 5.08,
                    column: 5.08,
                    left: vec![],
                    right: vec![
                        pin("9", "LED0", "output"),
                        pin("10", "LED1", "output"),
                        pin("11", "LED2", "output"),
                        pin("12", "LED3", "output"),
                        pin("13", "LED4", "output"),
                        pin("14", "LED5", "output"),
                    ],
                    top: vec![],
                    bottom: vec![],
                },
                BoxUnit {
                    unit: 4,
                    width: 25.4,
                    pitch: 5.08,
                    column: 7.62,
                    left: vec![
                        pin("25", "NRST", "input"),
                        pin("3", "XIN", "input"),
                        pin("2", "XOUT", "output"),
                    ],
                    right: vec![
                        pin("1", "VDD", pw),
                        pin("8", "VDDUSB", pw),
                        pin("15", "VDD", pw),
                        pin("30", "VDD", pw),
                        pin("32", "VDDA", pw),
                    ],
                    top: vec![],
                    bottom: vec![
                        pin("16", "VSS", pw),
                        pin("31", "VSS", pw),
                        pin("33", "EP", pw),
                    ],
                },
            ],
        ),
        parts::boxed(
            "FLASH_SOIC8",
            "U",
            "SPI flash",
            "Serial flash memory",
            "SOIC-8_N",
            &[BoxUnit {
                unit: 1,
                width: 25.4,
                pitch: 5.08,
                column: 5.08,
                left: vec![
                    pin("1", "CS", "input"),
                    pin("2", "SCK", "input"),
                    pin("3", "DI", "input"),
                    pin("4", "DO", "output"),
                ],
                right: vec![pin("6", "WP", "input"), pin("7", "HOLD", "input")],
                top: vec![pin("8", "VCC", pw)],
                bottom: vec![pin("5", "GND", pw)],
            }],
        ),
        parts::boxed(
            "ENV_DFN8",
            "U",
            "Climate sensor",
            "Temperature, humidity and pressure sensor",
            "DFN-8_N",
            &[BoxUnit {
                unit: 1,
                width: 40.64,
                pitch: 5.08,
                column: 12.7,
                left: vec![pin("2", "SCL", io), pin("4", "SDA", io)],
                right: vec![],
                top: vec![
                    pin("1", "VDDIO", pw),
                    pin("6", "CSB", "input"),
                    pin("8", "VDD", pw),
                ],
                bottom: vec![
                    pin("3", "GND", pw),
                    pin("5", "SDO", "passive"),
                    pin("7", "GND", pw),
                ],
            }],
        ),
        parts::boxed(
            "LIGHT_SOT23_6",
            "U",
            "Light sensor",
            "Ambient light sensor",
            "SOT-23-6_N",
            &[BoxUnit {
                unit: 1,
                width: 25.4,
                pitch: 5.08,
                column: 10.16,
                left: vec![pin("1", "SCL", io), pin("3", "SDA", io)],
                right: vec![pin("5", "INT", "output")],
                top: vec![pin("6", "VDD", pw)],
                bottom: vec![pin("2", "GND", pw), pin("4", "ADDR", "passive")],
            }],
        ),
        parts::boxed(
            "HDR_1X7",
            "J",
            "Debug",
            "Seven-pin programming and serial header",
            "Header_1x7_1.27_N",
            &[BoxUnit {
                unit: 1,
                width: 15.24,
                pitch: 5.08,
                column: 5.08,
                left: vec![],
                right: vec![
                    pin("1", "3V3", pw),
                    pin("3", "SWDIO", io),
                    pin("4", "SWCLK", "output"),
                    pin("5", "RX", "input"),
                    pin("6", "TX", "output"),
                    pin("7", "NRST", io),
                    pin("2", "GND", pw),
                ],
                top: vec![],
                bottom: vec![],
            }],
        ),
    ]
}

/// Every library footprint the design uses.
fn footprints() -> Vec<pcbcraft_library::FootprintDefinition> {
    vec![
        parts::chip("Chip_0402_N", 0.48, (0.56, 0.62), (1.0, 0.5), 0.5, false),
        parts::chip("Chip_0603_N", 0.8, (0.8, 0.9), (1.6, 0.8), 1.0, false),
        parts::chip("Chip_1206_N", 1.5, (1.1, 1.7), (3.2, 1.6), 0.6, false),
        parts::chip("LED_0603_N", 0.8, (0.8, 0.9), (1.6, 0.8), 0.7, true),
        parts::chip("SOD-323_N", 1.05, (0.8, 0.7), (1.7, 1.25), 1.0, true),
        parts::sot23("SOT-23-5_N", 5),
        parts::sot23("SOT-23-6_N", 6),
        parts::soic8("SOIC-8_N"),
        parts::qfn32("QFN-32_N"),
        parts::dfn8("DFN-8_N"),
        parts::crystal_3225("Crystal_3225_N"),
        parts::tact("Tact_4p5_N"),
        parts::header("Header_1x7_1.27_N", 7, 1.27, 0.95, 0.55),
        parts::battery_jst("Battery_2P_N"),
        parts::test_pad("Test_Pad_N"),
        parts::usb_c("USB_C_Receptacle_N"),
    ]
}

fn pt(p: Point) -> Value {
    json!({"x": p.x, "y": p.y})
}

/// Outward direction of a pin in schematic space, as a unit vector.
fn outward(g: &Gen, reference: &str, number: &str) -> Res<Point> {
    let id = g.id_of(reference)?;
    let c = g.s.project.component(id).ok_or("missing component")?;
    let p = c
        .pins
        .iter()
        .find(|p| p.number == number)
        .ok_or("missing pin")?;
    let angle = p.direction.unwrap_or(0.0).to_radians();
    let (_, rot) = c.unit_placement(p.unit).ok_or("missing unit")?;
    let v = Point::new(-angle.cos(), angle.sin());
    let r = v.rotate(-rot);
    Ok(Point::new(r.x.round(), r.y.round()))
}

/// Build the whole project into `g`.
pub fn build(g: &mut Gen) -> Res<()> {
    g.cmd("project.rename", json!({"name": "Showcase sensor node"}))?;
    // The demo board is placed loosely; its bypass capacitors sit within 15 mm of their pins.
    g.cmd("rules.decoupling_set", json!({"max_distance_mm": 15.0}))?;
    for (key, value) in [
        ("title", "Showcase sensor node"),
        ("revision", "A"),
        ("company", "PCBCraft examples"),
        ("licence", "CC BY-SA 4.0"),
        ("date", "2026-10-29"),
        ("paper", "A4"),
        (
            "notes",
            "Original battery powered environment sensor node. Generated by cargo xtask showcase.",
        ),
    ] {
        g.cmd("project.set_meta", json!({"key": key, "value": value}))?;
    }
    for sym in symbols() {
        g.cmd(
            "library.symbol.upsert",
            json!({"definition": sym, "notice": "Original showcase symbol"}),
        )?;
    }
    for fp in footprints() {
        let name = fp.name.clone();
        g.cmd(
            "library.footprint.upsert",
            json!({"definition": fp, "notice": "Original showcase footprint"}),
        )?;
        // Every courtyard is the pads and artwork grown by the margin the
        // library checks ask for, snapped to the 0.01 mm grid.
        g.cmd(
            "library.footprint.generate_courtyard",
            json!({"name": name, "margin": 0.25}),
        )?;
    }
    // Pages.
    let mut sheet_ids = vec![0_u64];
    for name in &SHEETS[1..] {
        let r = g.cmd("schematic.new_sheet", json!({"name": name}))?;
        sheet_ids.push(r["id"].as_u64().ok_or("sheet id")?);
    }
    g.cmd("schematic.rename_sheet", json!({"id": 0, "name": "Power"}))?;
    // Components.
    for p in PARTS {
        let at = schematic::spot_of(p.reference)
            .ok_or_else(|| format!("{} has no schematic spot", p.reference))?;
        let r = g.cmd(
            "component.place_custom",
            json!({"name": p.symbol, "position": {"x": at.x * schematic::GRID, "y": at.y * schematic::GRID}, "reference": p.reference, "value": p.value, "rotation": at.rot}),
        )?;
        let id = r["id"].as_u64().ok_or("component id")?;
        g.comp.insert(p.reference, id);
        if at.sheet != 0 {
            g.cmd(
                "schematic.move_component",
                json!({"id": id, "sheet": sheet_ids[at.sheet]}),
            )?;
        }
        g.cmd(
            "footprint.assign_custom",
            json!({"id": id, "name": p.footprint}),
        )?;
        g.cmd(
            "component.field",
            json!({"id": id, "key": "description", "value": p.note}),
        )?;
        g.cmd(
            "component.field",
            json!({"id": id, "key": "height", "value": format!("{}", p.height)}),
        )?;
    }
    // The other units of the microcontroller sit on their own spots of the page.
    let u3 = g.id_of("U3")?;
    g.cmd(
        "component.move",
        json!({"id": u3, "unit": 2, "position": {"x": 195.58, "y": 81.28}}),
    )?;
    for (unit, x, y) in schematic::U3_UNITS {
        g.cmd(
            "component.move",
            json!({"id": u3, "unit": unit, "position": {"x": x * schematic::GRID, "y": y * schematic::GRID}}),
        )?;
    }
    // Nets.
    let mut by_net: BTreeMap<&str, Vec<(&str, &str)>> = BTreeMap::new();
    for (r, pins) in PINS {
        for (n, net) in *pins {
            by_net.entry(net).or_default().push((r, n));
        }
    }
    let mut list = Vec::new();
    for (net, pins) in &by_net {
        let pins: Vec<Value> = pins
            .iter()
            .map(|(r, n)| json!({"reference": r, "pin": n}))
            .collect();
        list.push(json!({"name": net, "pins": pins}));
    }
    g.cmd("netlist.import", json!({"nets": list}))?;
    for n in &g.s.project.nets {
        g.nets.insert(n.name.clone(), n.id);
    }
    for r in ["U2", "U3", "U6", "U7"] {
        let id = g.id_of(r)?;
        g.cmd("pins.set_all_no_connect", json!({"component": id}))?;
    }
    let made = schematic::draw(g, &sheet_ids)?;
    schematic::drop_stale_pin_labels(g)?;
    schematic::check_pages(g, &sheet_ids, &made)?;
    let wiring = pcbcraft_doc::schematic_wiring_breaks(&g.s.project);
    if !wiring.is_empty() {
        return Err(format!("showcase schematic wiring breaks: {wiring:?}"));
    }
    g.cmd("board.sync", json!({}))?;
    board::build(g)?;
    simulation::add(g)?;
    // Loading a file adopts free-form MPN and manufacturer fields into the typed record and
    // records one output per output job entry, so the generated project already holds both and
    // a save, load and save round trip is stable.
    pcbcraft_io::migrate_loaded_project(&mut g.s.project, None)?;
    Ok(())
}

/// The same design with three known findings, for the Checks page: two
/// missing connections (warnings) and one piece of silkscreen over a pad
/// (an error).
pub fn findings_variant(base: &pcbcraft_doc::Project) -> Res<pcbcraft_doc::Project> {
    let mut g = Gen {
        s: Session::default(),
        comp: BTreeMap::new(),
        nets: BTreeMap::new(),
    };
    g.s.replace(base.clone()).map_err(|e| e.to_string())?;
    for net in ["LED0_A", "LED1_A"] {
        let id = base
            .nets
            .iter()
            .find(|n| n.name == net)
            .map(|n| n.id)
            .ok_or("net")?;
        let tracks: Vec<u64> = base
            .board
            .tracks
            .iter()
            .filter(|t| t.net == id)
            .map(|t| t.id)
            .collect();
        for t in tracks {
            g.cmd("object.delete", json!({"id": t}))?;
        }
    }
    g.cmd(
        "text.place",
        json!({"text": "HOT", "position": {"x": 3.0, "y": board::up(44.4)}, "size": 1.4, "layer": "F.Cu"}),
    )?;
    g.cmd(
        "project.rename",
        json!({"name": "Showcase sensor node with findings"}),
    )?;
    Ok(g.s.project.clone())
}

/// Entry point: `cargo xtask showcase [--out DIR]`.
pub fn run(root: &Path) -> Res<()> {
    let mut g = Gen {
        s: Session::default(),
        comp: BTreeMap::new(),
        nets: BTreeMap::new(),
    };
    build(&mut g)?;
    let out = root.join("examples").join("showcase.pcbcraft");
    pcbcraft_io::save(&g.s.project, &out)?;
    let p = &g.s.project;
    println!(
        "wrote {}: {} parts, {} nets, {} tracks, {} vias, {} zones",
        out.display(),
        p.components.len(),
        p.nets.len(),
        p.board.tracks.len(),
        p.board.vias.len(),
        p.board.zones.len()
    );
    let variant = findings_variant(&g.s.project)?;
    let out2 = root
        .join("examples")
        .join("showcase-with-findings.pcbcraft");
    pcbcraft_io::save(&variant, &out2)?;
    println!("wrote {}", out2.display());
    for line in schematic::audit(&g.s.project) {
        eprintln!("audit: {line}");
    }
    let checks = g.s.checks();
    println!(
        "erc {} drc {} airwires {}",
        checks["erc"].as_array().map_or(0, Vec::len),
        checks["drc"].as_array().map_or(0, Vec::len),
        checks["airwires"].as_array().map_or(0, Vec::len)
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use pcbcraft_doc::Project;
    use std::sync::OnceLock;

    /// The generated project, built once per test process: a full build runs
    /// the checks many times, so every test shares one.
    fn shared() -> Result<&'static Project, String> {
        static CELL: OnceLock<Result<Project, String>> = OnceLock::new();
        CELL.get_or_init(|| {
            let mut g = Gen {
                s: Session::default(),
                comp: BTreeMap::new(),
                nets: BTreeMap::new(),
            };
            build(&mut g)?;
            Ok(g.s.project.clone())
        })
        .as_ref()
        .map_err(Clone::clone)
    }

    fn examples() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("examples")
    }

    fn saved_bytes(project: &Project) -> Result<Vec<u8>, String> {
        let dir = std::env::temp_dir().join(format!("showcase-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let path = dir.join("out.pcbcraft");
        pcbcraft_io::save(project, &path)?;
        std::fs::read(&path).map_err(|e| e.to_string())
    }

    /// Every finding the app counts for this project: the engine's checks
    /// (wiring, board, peripheral and compliance) plus the library footprint
    /// checks over the project library, the same set the status strip reads.
    fn severity_counts(project: &Project) -> Result<(usize, usize, usize), String> {
        let mut errors = 0;
        let mut warnings = 0;
        let mut other = 0;
        let mut count = |severity: &str| match severity {
            "error" => errors += 1,
            "warning" => warnings += 1,
            _ => other += 1,
        };
        let mut session = Session::default();
        session
            .replace(project.clone())
            .map_err(|e| e.to_string())?;
        let checks = session.checks();
        for key in ["erc", "drc", "peripheral", "compliance"] {
            for f in checks[key].as_array().into_iter().flatten() {
                count(f["severity"].as_str().unwrap_or("note"));
            }
        }
        for def in &project.library.footprints {
            for f in pcbcraft_library::check_footprint(def)
                .into_iter()
                .chain(pcbcraft_library::check_footprint_drawing_view(def))
            {
                count(match f.severity {
                    pcbcraft_library::FindingSeverity::Error => "error",
                    pcbcraft_library::FindingSeverity::Warning => "warning",
                });
            }
        }
        Ok((errors, warnings, other))
    }

    /// The library findings alone, as `code: footprint` lines, for messages.
    fn library_findings(project: &Project) -> Vec<String> {
        let mut out = Vec::new();
        for def in &project.library.footprints {
            for f in pcbcraft_library::check_footprint(def)
                .into_iter()
                .chain(pcbcraft_library::check_footprint_drawing_view(def))
            {
                out.push(format!("{} {}", def.name, f.code));
            }
        }
        out
    }

    /// The netlist as text: one line per net, pins sorted, nets sorted by name.
    fn netlist_text(p: &Project) -> String {
        let mut by_net: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for c in &p.components {
            for pin in &c.pins {
                if let Some(net) = pin.net {
                    by_net
                        .entry(p.net_name(net).to_string())
                        .or_default()
                        .push(format!("{}.{}", c.reference, pin.number));
                }
            }
        }
        let mut out = String::new();
        for (net, mut pins) in by_net {
            pins.sort();
            pins.dedup();
            out.push_str(&format!("{net}: {}\n", pins.join(" ")));
        }
        out
    }

    /// The board with every id replaced by the name it points at, so a change
    /// in how many schematic objects were created before the board does not
    /// count as a board change.
    fn board_text(p: &Project) -> Result<String, String> {
        fn walk(v: &mut Value, p: &Project) {
            match v {
                Value::Object(map) => {
                    map.remove("id");
                    for (key, value) in map.iter_mut() {
                        if let Some(n) = value.as_u64() {
                            if key == "net" {
                                *value = Value::String(p.net_name(n).to_string());
                            } else if key == "component" {
                                let name = p.component(n).map_or("?", |c| c.reference.as_str());
                                *value = Value::String(name.to_string());
                            }
                        } else {
                            walk(value, p);
                        }
                    }
                }
                Value::Array(items) => items.iter_mut().for_each(|i| walk(i, p)),
                _ => {}
            }
        }
        let mut v = serde_json::to_value(&p.board).map_err(|e| e.to_string())?;
        walk(&mut v, p);
        serde_json::to_string(&v).map_err(|e| e.to_string())
    }

    fn fnv(text: &str) -> u64 {
        text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
        })
    }

    /// The netlist the sample shipped with before its schematic pages were
    /// redrawn: redrawing must not change a single connection.
    fn showcase_netlist_is_unchanged() -> Result<(), String> {
        assert_eq!(
            netlist_text(shared()?),
            include_str!("netlist.golden.txt"),
            "the schematic drawing changed the netlist"
        );
        Ok(())
    }

    /// The board as it shipped before the schematic pages were redrawn, as a
    /// hash of its id-free text: redrawing must not move a part or a track.
    fn showcase_board_is_unchanged() -> Result<(), String> {
        let text = board_text(shared()?)?;
        assert_eq!(
            (fnv(&text), text.len()),
            (0x869e_6aca_56c6_112b, 107_217),
            "the schematic drawing changed the board"
        );
        Ok(())
    }

    fn showcase_schematic_is_clean() -> Result<(), String> {
        let problems = schematic::audit(shared()?);
        assert!(problems.is_empty(), "schematic problems: {problems:#?}");
        Ok(())
    }

    fn showcase_title_block_is_filled() -> Result<(), String> {
        let p = shared()?;
        for key in ["title", "revision", "company", "date", "paper"] {
            let value = p.meta.get(key).map_or("", String::as_str);
            assert!(!value.trim().is_empty(), "project meta {key} is empty");
        }
        Ok(())
    }

    fn showcase_is_reproducible() -> Result<(), String> {
        let built = saved_bytes(shared()?)?;
        let again = {
            let mut g = Gen {
                s: Session::default(),
                comp: BTreeMap::new(),
                nets: BTreeMap::new(),
            };
            g.s.replace(shared()?.clone()).map_err(|e| e.to_string())?;
            saved_bytes(&g.s.project)?
        };
        assert_eq!(
            built, again,
            "saving the same project twice must give identical bytes"
        );
        let checked_in =
            std::fs::read(examples().join("showcase.pcbcraft")).map_err(|e| e.to_string())?;
        assert_eq!(
            built, checked_in,
            "examples/showcase.pcbcraft is out of date; run cargo xtask showcase"
        );
        let variant = std::fs::read(examples().join("showcase-with-findings.pcbcraft"))
            .map_err(|e| e.to_string())?;
        assert_eq!(
            saved_bytes(&findings_variant(shared()?)?)?,
            variant,
            "examples/showcase-with-findings.pcbcraft is out of date"
        );
        Ok(())
    }

    fn showcase_schematic_counts_are_stable() -> Result<(), String> {
        let p = shared()?;
        assert_eq!(p.sheets.len() + 1, 3, "root page plus two named pages");
        assert!((40..=60).contains(&p.components.len()), "40 to 60 parts");
        assert_eq!(p.components.len(), 55);
        assert_eq!(p.nets.len(), 41);
        Ok(())
    }

    fn showcase_root_page_has_a_name() -> Result<(), String> {
        let p = shared()?;
        assert_eq!(
            p.root_sheet_name.as_deref(),
            Some("Power"),
            "the root page has a name like the other pages"
        );
        Ok(())
    }

    fn showcase_ships_clean() -> Result<(), String> {
        let p = shared()?;
        assert_eq!(
            library_findings(p),
            Vec::<String>::new(),
            "every library footprint passes its quality checks"
        );
        assert_eq!(
            severity_counts(p)?,
            (0, 0, 0),
            "no finding of any severity, as the app counts them"
        );
        assert!(
            pcbcraft_rules::airwires(p).is_empty(),
            "every connection is made"
        );
        Ok(())
    }

    fn showcase_probes_read_inside_their_expected_ranges() -> Result<(), String> {
        let mut session = Session::default();
        session
            .replace(shared()?.clone())
            .map_err(|e| e.to_string())?;
        let out = session
            .execute("probe.read", json!({}), None)
            .map_err(|e| e.to_string())?;
        let rows = out["result"]["probes"]
            .as_array()
            .ok_or("probe rows")?
            .clone();
        let read: Vec<(&str, f64, &str)> = rows
            .iter()
            .map(|r| {
                (
                    r["label"].as_str().unwrap_or_default(),
                    r["volts"].as_f64().unwrap_or(f64::NAN),
                    r["status"].as_str().unwrap_or_default(),
                )
            })
            .collect();
        assert_eq!(
            read,
            vec![
                ("USB supply", 4.95, "pass"),
                ("Battery", 3.7, "pass"),
                ("3V3 rail", 3.3, "pass"),
                ("Sensor rail", 3.3, "pass"),
                ("I2C clock idle", 3.3, "pass"),
                ("Reset line", 3.3, "pass"),
            ]
        );
        Ok(())
    }

    fn showcase_findings_variant_has_two_warnings_and_one_error() -> Result<(), String> {
        let v = findings_variant(shared()?)?;
        assert_eq!(
            severity_counts(&v)?,
            (1, 2, 0),
            "one error, two warnings, nothing else"
        );
        Ok(())
    }

    fn showcase_board_counts_are_stable() -> Result<(), String> {
        let b = &shared()?.board;
        assert_eq!(b.footprints.len(), 55, "parts on the board");
        assert_eq!(b.zones.len(), 5, "four pours and the sensor rail");
        assert_eq!(b.holes.len(), 4, "mounting holes");
        assert_eq!(b.tracks.len(), 231, "tracks");
        assert_eq!(b.vias.len(), 173, "vias");
        assert_eq!(shared()?.copper_layer_count(), 4, "four copper layers");
        assert_eq!(shared()?.variants.len(), 2, "two builds");
        assert_eq!(shared()?.output_jobs.len(), 3, "three output jobs");
        Ok(())
    }

    /// A machine follows every cut-out and cut layer, so the sample holds none
    /// that the board does not need.
    fn showcase_has_no_cuts_inside_the_outline() -> Result<(), String> {
        let b = &shared()?.board;
        assert!(b.cutouts.is_empty(), "cut-outs: {:?}", b.cutouts);
        let cut: Vec<&str> = b
            .user_layers
            .iter()
            .filter(|l| {
                matches!(
                    l.kind,
                    pcbcraft_doc::ArtKind::Cut | pcbcraft_doc::ArtKind::Perforation
                )
            })
            .map(|l| l.name.as_str())
            .collect();
        assert!(cut.is_empty(), "cut layers: {cut:?}");
        Ok(())
    }

    fn showcase_copper_runs_at_multiples_of_45_degrees() -> Result<(), String> {
        for t in &shared()?.board.tracks {
            let (dx, dy) = ((t.end.x - t.start.x).abs(), (t.end.y - t.start.y).abs());
            assert!(
                dx < 1e-6 || dy < 1e-6 || (dx - dy).abs() < 1e-3,
                "track {} is not at a multiple of 45 degrees",
                t.id
            );
        }
        Ok(())
    }

    fn showcase_labels_do_not_overlap() -> Result<(), String> {
        let problems = layout::audit(shared()?);
        assert!(problems.is_empty(), "label problems: {problems:?}");
        Ok(())
    }

    fn compute_page(p: &Project) -> Result<u64, String> {
        p.sheets
            .iter()
            .find(|s| s.name == "Compute")
            .map(|s| s.id)
            .ok_or_else(|| "the showcase has a Compute page".to_string())
    }

    fn rects_close(a: schematic::Rect, b: schematic::Rect) -> bool {
        const EPS: f64 = 1e-4;
        (a.0 - b.0).abs() < EPS
            && (a.1 - b.1).abs() < EPS
            && (a.2 - b.2).abs() < EPS
            && (a.3 - b.3).abs() < EPS
    }

    fn showcase_audit_off_pin_label_still_measured_at_stored_position() -> Result<(), String> {
        let p = shared()?;
        let page = compute_page(p)?;
        let rect = schematic::audit_net_label_rect(p, page, "SWDIO")
            .ok_or("SWDIO label on the Compute page")?;
        let label = p
            .labels
            .iter()
            .find(|l| l.kind == "label" && p.net_name(l.net) == "SWDIO")
            .ok_or("SWDIO label")?;
        let legacy = schematic::legacy_center_above_label_rect("SWDIO", label);
        assert!(
            rects_close(rect, legacy),
            "off-pin SWDIO should keep the stored position box: {rect:?} vs {legacy:?}"
        );
        Ok(())
    }

    fn showcase_audit_every_net_label_uses_label_spot() -> Result<(), String> {
        let p = shared()?;
        for l in &p.labels {
            if l.kind != "label" {
                continue;
            }
            let expected = schematic::net_label_audit_rect_for_label(p, l);
            let name = p.net_name(l.net);
            let page = p.schematic_label_page(l);
            let from_collect = schematic::audit_net_label_rect_by_id(p, page, l.id)
                .ok_or_else(|| format!("collect should list label {name} id {}", l.id))?;
            assert!(
                rects_close(expected, from_collect),
                "label {name} audit box should match label_spot: {expected:?} vs {from_collect:?}"
            );
        }
        Ok(())
    }

    /// The test runner starts a process per test, so separate tests would each build
    /// the showcase again, about a minute apiece. One test builds it once.
    #[test]
    fn showcase_meets_every_rule() -> Result<(), String> {
        showcase_netlist_is_unchanged()?;
        showcase_board_is_unchanged()?;
        showcase_schematic_is_clean()?;
        showcase_title_block_is_filled()?;
        showcase_is_reproducible()?;
        showcase_schematic_counts_are_stable()?;
        showcase_root_page_has_a_name()?;
        showcase_ships_clean()?;
        showcase_probes_read_inside_their_expected_ranges()?;
        showcase_findings_variant_has_two_warnings_and_one_error()?;
        showcase_board_counts_are_stable()?;
        showcase_copper_runs_at_multiples_of_45_degrees()?;
        showcase_labels_do_not_overlap()?;
        showcase_has_no_cuts_inside_the_outline()?;
        showcase_audit_off_pin_label_still_measured_at_stored_position()?;
        showcase_audit_every_net_label_uses_label_spot()?;
        Ok(())
    }
}
