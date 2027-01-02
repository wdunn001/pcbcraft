//! The showcase board as it opens, run through every Analyze feature and every
//! manufacturing export that exists, with the results checked by value.
//!
//! Context: the board is the worked example and the proof that these features
//! work, so nothing is set up by the test that the file does not already hold.
//! The one exception is the placement machine, which belongs to a shop and not
//! to a design.
//!
//! # Dependencies
//! - examples/showcase.pcbcraft for the saved board
//! - crates/engine/src/lib.rs for the commands
//! - crates/rules/src/eye_diagram.rs for the estimate behind the Eye diagram page

use pcbcraft_engine::Session;
use serde_json::{Value, json};
use std::path::Path;

type T = Result<(), String>;

fn showcase() -> Result<Session, String> {
    let project = pcbcraft_io::load(Path::new("../../examples/showcase.pcbcraft"))?;
    let mut s = Session::default();
    s.replace(project).map_err(|e| e.to_string())?;
    Ok(s)
}

fn run(s: &mut Session, command: &str, params: Value) -> Result<Value, String> {
    s.execute(command, params, None)
        .map(|v| v["result"].clone())
        .map_err(|e| format!("{command}: {e}"))
}

fn list<'a>(value: &'a Value, key: &str) -> Result<&'a Vec<Value>, String> {
    value[key]
        .as_array()
        .ok_or_else(|| format!("no list named {key}"))
}

fn number(value: &Value) -> Result<f64, String> {
    value
        .as_f64()
        .ok_or_else(|| format!("{value} is not a number"))
}

fn read(directory: &Path, name: &str) -> Result<String, String> {
    std::fs::read_to_string(directory.join(name)).map_err(|e| format!("{name}: {e}"))
}

#[test]
fn design_rules_and_electrical_checks_are_clean() -> T {
    let s = showcase()?;
    let checks = s.checks();
    for key in ["erc", "drc", "peripheral", "compliance", "airwires"] {
        assert_eq!(list(&checks, key)?.len(), 0, "{key}: {}", checks[key]);
    }
    Ok(())
}

#[test]
fn net_classes_rules_and_fabrication_limits_are_set() -> T {
    let s = showcase()?;
    let p = &s.project;
    let limits = p.board.rules.as_ref().ok_or("no fabrication limits")?;
    assert_eq!(limits.min_track, Some(0.127));
    assert_eq!(limits.min_space, Some(0.127));
    assert_eq!(limits.min_drill, Some(0.2));
    let usb = p
        .net_classes
        .iter()
        .find(|c| c.name == "USB")
        .ok_or("no USB net class")?;
    assert_eq!(usb.impedance_target, Some(90.0));
    assert_eq!(usb.pair_width, Some(0.2));
    assert_eq!(usb.pair_gap, Some(0.3));
    assert_eq!(p.class_pairs.len(), 1, "one gap between two classes");
    assert_eq!(p.custom_checks.len(), 1, "one custom check");
    Ok(())
}

#[test]
fn every_scope_probe_reads_inside_its_range() -> T {
    let result = run(&mut showcase()?, "probe.read", json!({}))?;
    let probes = list(&result, "probes")?;
    let expected = [
        ("USB supply", 4.95),
        ("Battery", 3.7),
        ("3V3 rail", 3.3),
        ("Sensor rail", 3.3),
        ("I2C clock idle", 3.3),
        ("Reset line", 3.3),
    ];
    assert_eq!(probes.len(), expected.len());
    for (probe, (label, volts)) in probes.iter().zip(expected) {
        assert_eq!(probe["label"], label);
        assert_eq!(probe["status"], "pass", "{probe}");
        assert!((number(&probe["volts"])? - volts).abs() < 0.01, "{probe}");
    }
    Ok(())
}

#[test]
fn the_dc_solution_draws_the_load_currents() -> T {
    let result = run(&mut showcase()?, "sim.dc", json!({}))?;
    let elements = list(&result, "elements")?;
    let amps = |name: &str| -> Result<f64, String> {
        let element = elements
            .iter()
            .find(|e| e["name"] == name)
            .ok_or_else(|| format!("no element {name}"))?;
        Ok(number(&element["amps"])?.abs())
    };
    // The charger draws 100 mA through the fuse, the microcontroller 50 mA from the rail.
    assert!((amps("F1")? - 0.1).abs() < 0.001);
    assert!((amps("U2")? - 0.05).abs() < 0.001);
    Ok(())
}

/// Differential impedance from `net.impedance` on the showcase USB pair today.
const SHOWCASE_USB_DIFF_Z_OHM: f64 = 96.76;
/// Ohms; fail before a stackup or solver tweak moves the computed pair impedance by several ohms.
const SHOWCASE_USB_DIFF_Z_PINNED_TOLERANCE_OHM: f64 = 0.5;
/// USB net class target (90 ohm) at 10 percent tolerance from the saved rules.
const SHOWCASE_USB_DIFF_Z_CLASS_MIN_OHM: f64 = 81.0;
const SHOWCASE_USB_DIFF_Z_CLASS_MAX_OHM: f64 = 99.0;

#[test]
fn the_usb_pair_computes_to_its_impedance_target() -> T {
    let result = run(&mut showcase()?, "net.impedance", json!({}))?;
    let rows = list(&result, "rows")?;
    for net in ["USB_DP", "USB_DN"] {
        let row = rows
            .iter()
            .find(|r| r["net_name"] == net)
            .ok_or_else(|| format!("no impedance row for {net}"))?;
        assert!((number(&row["dielectric_mm"])? - 0.0994).abs() < 1e-6);
        let ohms = number(&row["diff"]["z_diff_ohm"])?;
        assert!(
            (ohms - SHOWCASE_USB_DIFF_Z_OHM).abs() < SHOWCASE_USB_DIFF_Z_PINNED_TOLERANCE_OHM,
            "{net}: {ohms} ohm, expected {SHOWCASE_USB_DIFF_Z_OHM} ± {SHOWCASE_USB_DIFF_Z_PINNED_TOLERANCE_OHM}"
        );
        assert!(
            (SHOWCASE_USB_DIFF_Z_CLASS_MIN_OHM..=SHOWCASE_USB_DIFF_Z_CLASS_MAX_OHM).contains(&ohms),
            "{net}: {ohms} ohm outside class band {SHOWCASE_USB_DIFF_Z_CLASS_MIN_OHM}..={SHOWCASE_USB_DIFF_Z_CLASS_MAX_OHM}"
        );
    }
    Ok(())
}

/// The Eye diagram page estimates from its own controls, not from the design.
#[test]
fn the_eye_estimate_passes_at_the_page_defaults() -> T {
    let eye = pcbcraft_rules::eye_estimate(&pcbcraft_rules::eye_input_from_default_panel())
        .map_err(|e| e.to_string())?;
    assert!(eye.passed);
    assert!(
        (0.35..0.45).contains(&eye.eye_height_v),
        "{}",
        eye.eye_height_v
    );
    Ok(())
}

#[test]
fn the_fabrication_job_writes_a_four_layer_set() -> T {
    let mut s = showcase()?;
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let out = dir.path();
    let result = run(
        &mut s,
        "output_job.run",
        json!({"name": "Fabrication", "directory": out.to_string_lossy()}),
    )?;
    assert_eq!(result["finding_counts"]["errors"], 0);
    assert_eq!(result["finding_counts"]["warnings"], 0);
    for layer in ["F.Cu", "In1.Cu", "In2.Cu", "B.Cu"] {
        let copper = read(out, &format!("gerber/pcb-{layer}.gbr"))?;
        assert!(copper.contains("G36*"), "{layer} has no poured copper");
    }
    let drills = read(out, "board-drill-tools.csv")?;
    let total = s.project.board.vias.len();
    assert!(total > 150);
    assert!(
        drills.contains(&format!("T1,0.200,0.000,yes,{total}")),
        "{drills}"
    );
    assert!(drills.contains("2.200,0.000,no,4"), "four mounting holes");
    let stackup = read(out, "board-stackup.txt")?;
    assert!(stackup.contains("Prepreg 1,prepreg,0.099"), "{stackup}");
    assert!(stackup.contains("In1.Cu,ground"), "{stackup}");
    Ok(())
}

#[test]
fn the_assembly_job_lists_every_placed_part() -> T {
    let mut s = showcase()?;
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let out = dir.path();
    run(
        &mut s,
        "output_job.run",
        json!({"name": "Assembly", "directory": out.to_string_lossy()}),
    )?;
    let bom = read(out, "bom.csv")?;
    assert!(bom.starts_with("Reference,Value,Footprint,MPN,Manufacturer,Quantity"));
    assert!(bom.lines().count() > 25, "{bom}");
    assert!(bom.contains("\"C10, C13, C14, C15, C16, C7, C8, C9\",100nF"));
    let placement = read(out, "placement.txt")?;
    let placed = placement
        .lines()
        .filter(|l| l.starts_with("SMT,\""))
        .count();
    assert!(placed > 40, "{placed} parts placed");
    let netlist = read(out, "pcb-netlist.net")?;
    assert!(netlist.contains("# nets: 41"));
    assert!(netlist.lines().any(|l| l.starts_with("3V3 ")));
    Ok(())
}

#[test]
fn the_documents_job_writes_the_drawings() -> T {
    let mut s = showcase()?;
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let out = dir.path();
    run(
        &mut s,
        "output_job.run",
        json!({"name": "Documents", "directory": out.to_string_lossy()}),
    )?;
    let pdf = std::fs::read(out.join("board.pdf")).map_err(|e| e.to_string())?;
    assert!(pdf.starts_with(b"%PDF") && pdf.len() > 10_000);
    assert!(read(out, "board.svg")?.contains("<svg"));
    assert!(!read(out, "board-report.txt")?.is_empty());
    Ok(())
}

#[test]
fn the_saved_panel_exports_four_boards() -> T {
    let mut s = showcase()?;
    assert!(s.project.panel.enabled);
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let out = dir.path();
    std::fs::create_dir_all(out.join("gerber")).map_err(|e| e.to_string())?;
    let result = run(
        &mut s,
        "panel.export",
        json!({"directory": out.to_string_lossy()}),
    )?;
    assert!(list(&result, "files")?.len() > 10, "{result}");
    let placement = read(out, "panel-placement.txt")?;
    let copies = placement.lines().filter(|l| l.contains("\"U3")).count();
    assert_eq!(copies, 4, "{placement}");
    Ok(())
}

#[test]
fn the_placement_machine_file_is_written() -> T {
    let mut s = showcase()?;
    run(&mut s, "machine.add", json!({"preset": "neoden-yy1"}))?;
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let out = dir.path();
    run(
        &mut s,
        "placement_yy1.export",
        json!({"machine": "neoden-yy1", "directory": out.to_string_lossy(), "side": "top", "layout": "native"}),
    )?;
    let job = read(out, "Top.csv")?;
    assert!(job.starts_with("NEODEN,YY1,P&P FILE"), "{job}");
    assert!(job.contains("U3"), "{job}");
    assert!(!read(out, "FeederSheet.csv")?.is_empty());
    Ok(())
}
