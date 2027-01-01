//! Generated bring-up checklist: power rails, headers, continuity and gaps.
//! Non-numeric rail expectations use prose in the what-to-check column, not a trailing V unit.
use crate::schematic_sim::build_schematic_netlist_for_dc;
use pcbcraft_doc::{Component, Id, NetTie, Project};
use pcbcraft_rules::testpoint::{self, CoverageReport, ProbeSettings};
use pcbcraft_sim::solve_dc;
use std::collections::BTreeMap;

fn csv_cell(text: &str) -> String {
    if text.contains(',') || text.contains('"') || text.contains('\n') {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_owned()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PowerKind {
    Ground,
    Rail,
}

fn power_kind(name: &str) -> Option<PowerKind> {
    let n = name.trim().to_ascii_uppercase();
    let n = n.trim_start_matches('+');
    if n.is_empty() {
        return None;
    }
    if n.starts_with("GND") || matches!(n, "VSS" | "0V" | "EARTH" | "AGND" | "DGND" | "PGND") {
        return Some(PowerKind::Ground);
    }
    let digit_v = n.chars().next().is_some_and(|c| c.is_ascii_digit())
        && n.chars().any(|c| c == 'V')
        && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '.');
    if n.starts_with("VCC")
        || n.starts_with("VDD")
        || matches!(n, "VBUS" | "VIN" | "VBAT" | "V")
        || digit_v
    {
        return Some(PowerKind::Rail);
    }
    None
}

fn power_nets(project: &Project) -> BTreeMap<Id, PowerKind> {
    let mut found = BTreeMap::new();
    for net in &project.nets {
        if let Some(kind) = power_kind(&net.name) {
            found.insert(net.id, kind);
        }
    }
    for label in project.labels.iter().filter(|l| l.kind == "power") {
        found
            .entry(label.net)
            .or_insert_with(|| power_kind(project.net_name(label.net)).unwrap_or(PowerKind::Rail));
    }
    for pin in project.components.iter().flat_map(|c| c.pins.iter()) {
        if (pin.electrical_type == "power_in" || pin.electrical_type == "power_out")
            && let Some(net) = pin.net.filter(|n| *n != 0)
        {
            found
                .entry(net)
                .or_insert_with(|| power_kind(project.net_name(net)).unwrap_or(PowerKind::Rail));
        }
    }
    found
}

fn r3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn dc_volts_by_net(project: &Project) -> BTreeMap<Id, f64> {
    let mut dc_by_net = BTreeMap::new();
    if let Ok(built) = build_schematic_netlist_for_dc(project)
        && let Ok(solution) = solve_dc(&built.net)
    {
        for (net_id, node) in &built.node_by_net {
            if *net_id == built.ground {
                continue;
            }
            let volts = solution.node_volts[node.index];
            if volts.is_finite() {
                dc_by_net.insert(*net_id, r3(volts));
            }
        }
    }
    dc_by_net
}

enum VoltageSource {
    Dc,
    Ground,
    NetName,
}

struct RailExpectation {
    volts: String,
    source: VoltageSource,
}

fn voltage_from_net_name(name: &str) -> String {
    let n = name.trim().to_ascii_uppercase();
    let n = n.trim_start_matches('+');
    if let Some(stripped) = n.strip_suffix('V') {
        let digits: String = stripped
            .chars()
            .filter(|c| c.is_ascii_digit() || *c == '.')
            .collect();
        if digits.contains('.') {
            return digits;
        }
        if digits.len() >= 2 {
            let whole = &digits[..digits.len() - 1];
            let frac = &digits[digits.len() - 1..];
            if !whole.is_empty() {
                return format!("{whole}.{frac}");
            }
        }
    }
    match n {
        "VBUS" => "5".into(),
        "VIN" | "VBAT" => "see supply".into(),
        _ => "measure".into(),
    }
}

fn expected_rail(id: Id, name: &str, kind: PowerKind, dc: &BTreeMap<Id, f64>) -> RailExpectation {
    if kind == PowerKind::Ground {
        return RailExpectation {
            volts: "0".into(),
            source: if dc.is_empty() {
                VoltageSource::Ground
            } else {
                VoltageSource::Dc
            },
        };
    }
    if let Some(v) = dc.get(&id) {
        return RailExpectation {
            volts: format!("{v:.3}"),
            source: VoltageSource::Dc,
        };
    }
    RailExpectation {
        volts: voltage_from_net_name(name),
        source: VoltageSource::NetName,
    }
}

fn source_label(source: VoltageSource) -> &'static str {
    match source {
        VoltageSource::Dc => "dc solution",
        VoltageSource::Ground => "ground reference",
        VoltageSource::NetName => "net name estimate",
    }
}

fn expected_volts_is_numeric(expected: &str) -> bool {
    expected.parse::<f64>().is_ok()
}

fn what_to_check_rail(kind: PowerKind, expected: &str) -> String {
    if kind == PowerKind::Ground {
        return "If the reading is not near 0 V, check for shorts to a supply before you continue."
            .into();
    }
    let tail = "check the regulator enable, the input supply and what is loading the rail.";
    if expected_volts_is_numeric(expected) {
        format!("If the reading is not near {expected} V, {tail}")
    } else {
        format!("If the reading is not what you expect for this rail ({expected}), {tail}")
    }
}

fn what_to_check_missing_pad(settings: ProbeSettings) -> String {
    format!(
        "If no probe pad on this net meets the minimum size, add one at least {:.3} mm across with {:.3} mm spacing to other probe sites, then re-measure.",
        settings.min_pad_mm, settings.min_spacing_mm
    )
}

fn what_to_check_header(row: &HeaderPin) -> String {
    format!(
        "If the programmer does not connect, check pin {} of {} for an open joint or a solder bridge.",
        row.pin, row.reference
    )
}

fn what_to_check_continuity(a: &str, b: &str) -> String {
    format!(
        "If there is no continuity from {a} to {b}, inspect the net tie and the copper on both sides."
    )
}

const WHAT_TO_CHECK_SENSOR: &str =
    "If the read fails, check the sensor supply, the bus pull-ups and the address.";

fn is_header_component(c: &Component) -> bool {
    let reference = c.reference.to_ascii_uppercase();
    if reference.starts_with('J') && c.pins.len() >= 2 {
        return true;
    }
    let mut text = String::new();
    if let Some(sym) = &c.library_symbol {
        text.push_str(&sym.definition.description);
        text.push(' ');
        text.push_str(&sym.definition.name);
    }
    if let Some(fp) = &c.library_footprint {
        text.push(' ');
        text.push_str(&fp.definition.name);
    }
    let upper = text.to_ascii_uppercase();
    ["HEADER", "CONN", "SWD", "TAG-CONNECT", "DEBUG", "JTAG"]
        .iter()
        .any(|k| upper.contains(k))
}

fn sensor_note(c: &Component) -> Option<String> {
    let blob = format!("{} {}", c.value, c.reference).to_ascii_uppercase();
    const KEYS: &[&str] = &[
        "IMU", "MPU", "BMI", "ICM", "BMP", "MS5611", "LIS3", "LSM", "QMC", "MAG", "BARO", "SENSOR",
    ];
    if KEYS.iter().any(|k| blob.contains(k)) {
        Some(format!(
            "Read WHO_AM_I or chip ID over the bus for {}",
            c.reference
        ))
    } else {
        None
    }
}

struct HeaderPin {
    reference: String,
    pin: String,
    net: String,
}

fn header_pins(project: &Project) -> Vec<HeaderPin> {
    let mut rows = Vec::new();
    for c in &project.components {
        if !is_header_component(c) {
            continue;
        }
        for pin in &c.pins {
            let net = pin
                .net
                .map(|id| project.net_name(id).to_string())
                .unwrap_or_else(|| "unassigned".into());
            rows.push(HeaderPin {
                reference: c.reference.clone(),
                pin: if pin.name.is_empty() {
                    pin.number.clone()
                } else {
                    format!("{} ({})", pin.number, pin.name)
                },
                net,
            });
        }
    }
    rows.sort_by(|a, b| {
        a.reference
            .cmp(&b.reference)
            .then(a.pin.cmp(&b.pin))
            .then(a.net.cmp(&b.net))
    });
    rows
}

fn continuity_pairs(project: &Project) -> Vec<(String, String)> {
    let mut pairs = Vec::new();
    for NetTie { net_a, net_b, .. } in &project.board.netties {
        pairs.push((
            project.net_name(*net_a).to_string(),
            project.net_name(*net_b).to_string(),
        ));
    }
    pairs.sort();
    pairs
}

fn plan_title(project: &Project) -> &str {
    if project.name.trim().is_empty() {
        "untitled board"
    } else {
        project.name.trim()
    }
}

fn write_rails(
    out: &mut String,
    project: &Project,
    rails: &BTreeMap<Id, PowerKind>,
    dc: &BTreeMap<Id, f64>,
) {
    out.push_str("## Power rails\n\n");
    out.push_str("| Net | Expected (V) | Source | What to check if wrong |\n");
    out.push_str("| --- | --- | --- | --- |\n");
    for (id, kind) in rails {
        let name = project.net_name(*id);
        let rail = expected_rail(*id, name, *kind, dc);
        let check = what_to_check_rail(*kind, &rail.volts);
        out.push_str(&format!(
            "| {name} | {} | {} | {check} |\n",
            rail.volts,
            source_label(rail.source)
        ));
    }
    if rails.is_empty() {
        out.push_str("| (none detected) | | | |\n");
    }
    out.push('\n');
}

fn write_headers(out: &mut String, pins: &[HeaderPin]) {
    out.push_str("## Programming and debug headers\n\n");
    if pins.is_empty() {
        out.push_str("No connector headers were detected on the schematic.\n\n");
        return;
    }
    out.push_str("| Reference | Pin | Net | What to check if wrong |\n");
    out.push_str("| --- | --- | --- | --- |\n");
    for row in pins {
        out.push_str(&format!(
            "| {} | {} | {} | {} |\n",
            row.reference,
            row.pin,
            row.net,
            what_to_check_header(row)
        ));
    }
    out.push('\n');
}

fn write_continuity(out: &mut String, pairs: &[(String, String)]) {
    out.push_str("## Continuity pairs\n\n");
    if pairs.is_empty() {
        out.push_str("No net ties were recorded on the board.\n\n");
        return;
    }
    out.push_str("| Net A | Net B | What to check if wrong |\n");
    out.push_str("| --- | --- | --- |\n");
    for (a, b) in pairs {
        let check = what_to_check_continuity(a, b);
        out.push_str(&format!("| {a} | {b} | {check} |\n"));
    }
    out.push('\n');
}

fn write_sensors(out: &mut String, notes: &[String]) {
    out.push_str("## Sensor identity reads\n\n");
    if notes.is_empty() {
        out.push_str("No sensor parts were detected by value or reference.\n\n");
        return;
    }
    for note in notes {
        out.push_str(&format!("- {note}. {WHAT_TO_CHECK_SENSOR}\n"));
    }
    out.push('\n');
}

fn write_gaps(
    out: &mut String,
    project: &Project,
    report: &CoverageReport,
    settings: ProbeSettings,
) {
    out.push_str("## Nets without a probe pad\n\n");
    out.push_str(&format!(
        "Probe minimums: {:.3} mm pad, {:.3} mm spacing between sites on different nets.\n\n",
        settings.min_pad_mm, settings.min_spacing_mm
    ));
    if report.uncovered.is_empty() {
        out.push_str("Every routed net has at least one qualifying probe site.\n\n");
        return;
    }
    out.push_str("| Net | What to check if wrong |\n");
    out.push_str("| --- | --- |\n");
    for net in &report.uncovered {
        let name = project.net_name(*net);
        let check = what_to_check_missing_pad(settings);
        out.push_str(&format!("| {name} | {check} |\n"));
    }
    out.push('\n');
}

/// Markdown bring-up checklist built from the layout and schematic.
pub fn bring_up_plan_markdown(project: &Project) -> Result<String, String> {
    project.validate()?;
    let report = testpoint::coverage_report(project)?;
    let settings = report.settings;
    let dc = dc_volts_by_net(project);
    let rails = power_nets(project);
    let pins = header_pins(project);
    let pairs = continuity_pairs(project);
    let sensors: Vec<String> = project.components.iter().filter_map(sensor_note).collect();
    let mut out = format!("# Bring-up plan for {}\n\n", plan_title(project));
    write_rails(&mut out, project, &rails, &dc);
    write_headers(&mut out, &pins);
    write_continuity(&mut out, &pairs);
    write_sensors(&mut out, &sensors);
    write_gaps(&mut out, project, &report, settings);
    Ok(out)
}

/// CSV rows mirroring the markdown sections for spreadsheets and fixtures.
pub fn bring_up_plan_csv(project: &Project) -> Result<String, String> {
    project.validate()?;
    let report = testpoint::coverage_report(project)?;
    let settings = report.settings;
    let dc = dc_volts_by_net(project);
    let rails = power_nets(project);
    let pins = header_pins(project);
    let pairs = continuity_pairs(project);
    let mut out = String::from("SECTION,FIELD1,FIELD2,FIELD3,FIELD4\n");
    out.push_str(&format!(
        "meta,probe_min_pad_mm,{:.3},probe_min_spacing_mm,{:.3}\n",
        settings.min_pad_mm, settings.min_spacing_mm
    ));
    for (id, kind) in &rails {
        let name = project.net_name(*id);
        let rail = expected_rail(*id, name, *kind, &dc);
        let check = what_to_check_rail(*kind, &rail.volts);
        out.push_str(&format!(
            "rail,{},{},{},{}\n",
            csv_cell(name),
            csv_cell(&rail.volts),
            csv_cell(source_label(rail.source)),
            csv_cell(&check)
        ));
    }
    for row in &pins {
        out.push_str(&format!(
            "header,{},{},{},{}\n",
            csv_cell(&row.reference),
            csv_cell(&row.pin),
            csv_cell(&row.net),
            csv_cell(&what_to_check_header(row))
        ));
    }
    for (a, b) in &pairs {
        out.push_str(&format!(
            "continuity,{},{},,{}\n",
            csv_cell(a),
            csv_cell(b),
            csv_cell(&what_to_check_continuity(a, b))
        ));
    }
    for c in &project.components {
        if let Some(note) = sensor_note(c) {
            out.push_str(&format!(
                "sensor,{},{},,{}\n",
                csv_cell(&c.reference),
                csv_cell(&note),
                csv_cell(WHAT_TO_CHECK_SENSOR)
            ));
        }
    }
    for net in &report.uncovered {
        out.push_str(&format!(
            "missing_testpoint,{},{},,{}\n",
            csv_cell(project.net_name(*net)),
            csv_cell(&format!(
                "min pad {:.3} mm, spacing {:.3} mm",
                settings.min_pad_mm, settings.min_spacing_mm
            )),
            csv_cell(&what_to_check_missing_pad(settings))
        ));
    }
    Ok(out)
}

/// Both bring-up files for a fabrication export job.
pub fn bring_up_export_files(project: &Project) -> Result<BTreeMap<String, String>, String> {
    let mut files = BTreeMap::new();
    files.insert("bring-up-plan.md".into(), bring_up_plan_markdown(project)?);
    files.insert("bring-up-plan.csv".into(), bring_up_plan_csv(project)?);
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pcbcraft_doc::{ComponentField, Footprint, Net, Pin};
    use pcbcraft_geom::Point;

    fn divider_with_source() -> Project {
        let mut p = Project {
            nets: vec![
                Net {
                    id: 1,
                    name: "GND".into(),
                    ..Default::default()
                },
                Net {
                    id: 2,
                    name: "MID".into(),
                    ..Default::default()
                },
                Net {
                    id: 3,
                    name: "VIN".into(),
                    ..Default::default()
                },
            ],
            ..Project::default()
        };
        let pin = |number: &str, net: Id| Pin {
            number: number.into(),
            name: number.into(),
            offset: Point::default(),
            net: Some(net),
            electrical_type: "passive".into(),
            direction: None,
            unit: 1,
            appearances: Default::default(),
        };
        p.components.push(Component {
            id: 10,
            reference: "V1".into(),
            value: "10V".into(),
            kind: "library".into(),
            position: Point::default(),
            rotation: 0.0,
            pins: vec![pin("1", 3), pin("2", 1)],
            units: vec![],
            library_symbol: None,
            library_footprint: None,
            fields: vec![
                ComponentField {
                    key: "sim.model".into(),
                    value: "V".into(),
                },
                ComponentField {
                    key: "sim.value".into(),
                    value: "10".into(),
                },
            ],
            sheet: 0,
            compliance: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
            instance: Default::default(),
            part: None,
            prototype: Default::default(),
            sourcing: Default::default(),
        });
        for (id, reference) in [(11, "R1"), (12, "R2")] {
            p.components.push(Component {
                id,
                reference: reference.into(),
                value: "1k".into(),
                kind: "resistor".into(),
                position: Point::default(),
                rotation: 0.0,
                pins: if reference == "R1" {
                    vec![pin("1", 3), pin("2", 2)]
                } else {
                    vec![pin("1", 2), pin("2", 1)]
                },
                units: vec![],
                library_symbol: None,
                library_footprint: None,
                fields: vec![ComponentField {
                    key: "sim.model".into(),
                    value: "R".into(),
                }],
                sheet: 0,
                compliance: Default::default(),
                include_in_bom: true,
                include_in_placement: true,
                instance: Default::default(),
                part: None,
                prototype: Default::default(),
                sourcing: Default::default(),
            });
        }
        p
    }

    fn divider_with_600r_inductor_on_vin_to_mid() -> Project {
        let mut p = divider_with_source();
        p.components.retain(|c| c.reference != "R1");
        p.components.push(Component {
            id: 15,
            reference: "L1".into(),
            value: "600R".into(),
            kind: "inductor".into(),
            position: Point::default(),
            rotation: 0.0,
            pins: vec![
                Pin {
                    number: "1".into(),
                    name: "1".into(),
                    offset: Point::default(),
                    net: Some(3),
                    electrical_type: "passive".into(),
                    direction: None,
                    unit: 1,
                    appearances: Default::default(),
                },
                Pin {
                    number: "2".into(),
                    name: "2".into(),
                    offset: Point::default(),
                    net: Some(2),
                    electrical_type: "passive".into(),
                    direction: None,
                    unit: 1,
                    appearances: Default::default(),
                },
            ],
            units: vec![],
            library_symbol: None,
            library_footprint: None,
            fields: vec![ComponentField {
                key: "sim.model".into(),
                value: "L".into(),
            }],
            sheet: 0,
            compliance: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
            instance: Default::default(),
            part: None,
            prototype: Default::default(),
            sourcing: Default::default(),
        });
        p
    }

    #[test]
    fn dc_readouts_still_solve_when_an_inductor_value_is_600r() -> Result<(), String> {
        let p = divider_with_600r_inductor_on_vin_to_mid();
        p.validate()?;
        let csv = bring_up_plan_csv(&p)?;
        assert!(
            csv.contains("rail,VIN,10.000,dc solution,"),
            "VIN keeps dc solution volts with a 600R inductor: {csv}"
        );
        Ok(())
    }

    #[test]
    fn ferrite_without_readable_l_bring_up_matches_si_dc_volts() -> Result<(), String> {
        let p = crate::schematic_sim::ferrite_divider_project();
        p.validate()?;
        let csv = bring_up_plan_csv(&p)?;
        if !csv.contains("rail,VIN,10.000,dc solution,") {
            return Err(format!("VIN should show 10 V from the dc solution: {csv}"));
        }
        Ok(())
    }

    #[test]
    fn expected_voltage_comes_from_the_dc_solution_when_present() -> Result<(), String> {
        let p = divider_with_source();
        p.validate()?;
        let csv = bring_up_plan_csv(&p)?;
        assert!(
            csv.contains("rail,VIN,10.000,dc solution,"),
            "VIN comes from the dc solution: {csv}"
        );
        assert!(
            csv.contains("rail,GND,0,dc solution,"),
            "GND stays at 0 V from the dc solution: {csv}"
        );
        assert!(
            csv.contains("If the reading is not near"),
            "each rail names what to check when wrong: {csv}"
        );
        Ok(())
    }

    fn field_count(row: &str) -> usize {
        let mut quoted = false;
        1 + row
            .chars()
            .filter(|c| {
                quoted ^= *c == '"';
                *c == ',' && !quoted
            })
            .count()
    }

    #[test]
    fn every_csv_row_has_the_header_field_count() -> Result<(), String> {
        let mut p = divider_with_source();
        p.board.netties.push(NetTie {
            id: 30,
            net_a: 2,
            net_b: 3,
            position: Point::default(),
            rotation: 0.0,
            diameter: 1.0,
        });
        if let Some(c) = p.components.iter_mut().find(|c| c.reference == "R1") {
            c.reference = "J1".into();
        }
        if let Some(c) = p.components.iter_mut().find(|c| c.reference == "R2") {
            c.value = "IMU".into();
        }
        p.components.push(Component {
            id: 13,
            reference: "C1".into(),
            value: "0.1u".into(),
            kind: "capacitor".into(),
            position: Point::default(),
            rotation: 0.0,
            pins: vec![
                Pin {
                    number: "1".into(),
                    name: "1".into(),
                    offset: Point::default(),
                    net: Some(2),
                    electrical_type: "passive".into(),
                    direction: None,
                    unit: 1,
                    appearances: Default::default(),
                },
                Pin {
                    number: "2".into(),
                    name: "2".into(),
                    offset: Point::default(),
                    net: Some(1),
                    electrical_type: "passive".into(),
                    direction: None,
                    unit: 1,
                    appearances: Default::default(),
                },
            ],
            units: vec![],
            library_symbol: None,
            library_footprint: None,
            fields: vec![],
            sheet: 0,
            compliance: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
            instance: Default::default(),
            part: None,
            prototype: Default::default(),
            sourcing: Default::default(),
        });
        p.board.footprints.push(Footprint {
            id: 40,
            component: 13,
            position: Point::default(),
            rotation: 0.0,
            locked: None,
            side: None,
            pads: vec![
                pcbcraft_doc::Pad {
                    number: "1".into(),
                    offset: Point::default(),
                    diameter: 0.5,
                    net: Some(2),
                    castellated: Default::default(),
                    geometry: None,
                },
                pcbcraft_doc::Pad {
                    number: "2".into(),
                    offset: Point::default(),
                    diameter: 0.5,
                    net: Some(1),
                    castellated: Default::default(),
                    geometry: None,
                },
            ],
            preserved: Default::default(),
        });
        let csv = bring_up_plan_csv(&p)?;
        let wanted = csv.lines().next().map(field_count).ok_or("no header row")?;
        for section in [
            "rail,",
            "header,",
            "continuity,",
            "sensor,",
            "missing_testpoint,",
        ] {
            assert!(
                csv.lines().any(|row| row.starts_with(section)),
                "the {section} rows are present: {csv}"
            );
        }
        for row in csv.lines() {
            assert_eq!(field_count(row), wanted, "ragged row: {row}");
        }
        for row in csv.lines().skip(2) {
            assert!(
                row.contains("If "),
                "each step names what to check when wrong: {row}"
            );
        }
        assert!(
            csv.lines()
                .any(|row| row.starts_with("missing_testpoint,MID,")),
            "the routed MID net is listed without a probe pad: {csv}"
        );
        assert!(
            csv.lines().any(|row| {
                row.starts_with("missing_testpoint,MID,")
                    && row.contains("meets the minimum size, add one at least")
            }),
            "the uncovered net names how to add a qualifying probe pad: {csv}"
        );
        Ok(())
    }

    #[test]
    fn rail_guidance_reads_cleanly_when_expected_volts_are_not_numeric() -> Result<(), String> {
        let mut p = divider_with_source();
        for c in &mut p.components {
            c.fields.clear();
        }
        p.nets.push(Net {
            id: 4,
            name: "AUX".into(),
            ..Default::default()
        });
        let aux_pin = Pin {
            number: "1".into(),
            name: "VDD".into(),
            offset: Point::default(),
            net: Some(4),
            electrical_type: "power_in".into(),
            direction: None,
            unit: 1,
            appearances: Default::default(),
        };
        p.components.push(Component {
            id: 14,
            reference: "U1".into(),
            value: "IC".into(),
            kind: "library".into(),
            position: Point::default(),
            rotation: 0.0,
            pins: vec![aux_pin],
            units: vec![],
            library_symbol: None,
            library_footprint: None,
            fields: vec![],
            sheet: 0,
            compliance: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
            instance: Default::default(),
            part: None,
            prototype: Default::default(),
            sourcing: Default::default(),
        });
        let csv = bring_up_plan_csv(&p)?;
        assert!(
            !csv.contains("see supply V"),
            "VIN guidance must not read like a voltage: {csv}"
        );
        assert!(
            !csv.contains("measure V"),
            "unparsed rail names must not read like a voltage: {csv}"
        );
        assert!(
            csv.contains("expect for this rail (see supply)"),
            "VIN names the non-numeric expectation in words: {csv}"
        );
        assert!(
            csv.contains("expect for this rail (measure)"),
            "AUX names the bench-measure expectation in words: {csv}"
        );
        Ok(())
    }

    #[test]
    fn ground_is_not_called_a_dc_solution_without_one() -> Result<(), String> {
        let mut p = divider_with_source();
        for c in &mut p.components {
            c.fields.clear();
        }
        let csv = bring_up_plan_csv(&p)?;
        assert!(csv.contains("rail,GND,0,ground reference,"), "{csv}");
        Ok(())
    }

    #[test]
    fn markdown_lists_an_uncovered_net_and_rail() -> Result<(), String> {
        let mut p = Project {
            name: "demo".into(),
            ..Project::default()
        };
        p.nets.push(Net {
            id: 1,
            name: "3V3".into(),
            ..Default::default()
        });
        p.nets.push(Net {
            id: 2,
            name: "SIG".into(),
            ..Default::default()
        });
        p.components.push(Component {
            id: 10,
            reference: "J1".into(),
            value: "DEBUG".into(),
            kind: "library".into(),
            position: Point::default(),
            rotation: 0.0,
            pins: vec![
                Pin {
                    number: "1".into(),
                    name: "SWDIO".into(),
                    offset: pcbcraft_geom::Point::default(),
                    net: Some(2),
                    electrical_type: "bidirectional".into(),
                    direction: None,
                    unit: 1,
                    appearances: Default::default(),
                },
                Pin {
                    number: "2".into(),
                    name: "GND".into(),
                    offset: pcbcraft_geom::Point::default(),
                    net: None,
                    electrical_type: "passive".into(),
                    direction: None,
                    unit: 1,
                    appearances: Default::default(),
                },
            ],
            units: vec![],
            library_symbol: None,
            library_footprint: None,
            fields: vec![],
            sheet: 0,
            compliance: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
            instance: Default::default(),
            part: None,
            prototype: Default::default(),
            sourcing: Default::default(),
        });
        p.board.footprints.push(Footprint {
            id: 20,
            component: 10,
            position: Point::default(),
            rotation: 0.0,
            locked: None,
            side: None,
            pads: vec![pcbcraft_doc::Pad {
                number: "1".into(),
                offset: Point::default(),
                diameter: 1.0,
                net: Some(2),
                castellated: Default::default(),
                geometry: None,
            }],
            preserved: Default::default(),
        });
        p.validate()?;
        let md = bring_up_plan_markdown(&p)?;
        assert!(md.contains("3V3"), "{md}");
        assert!(md.contains("SIG"), "{md}");
        assert!(md.contains("SWDIO"), "{md}");
        let csv = bring_up_plan_csv(&p)?;
        assert!(csv.contains("missing_testpoint"));
        Ok(())
    }
}
