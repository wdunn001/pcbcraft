//! Reads the hand written PartModel files in tests/fixtures/part_model/.
use pcbcraft_library::Error;
use pcbcraft_library::Graphic;
use pcbcraft_library::part_model::{is_part_model, read_part_model};

type Boxed = Box<dyn std::error::Error>;
const CURRENT: &str = include_str!("fixtures/part_model/current.xml");
const FIRST: &str = include_str!("fixtures/part_model/first_edition.xml");
const SHAPE_CENTER_MISSING_X: &str = include_str!("fixtures/part_model/shape_center_missing_x.xml");
const SHAPE_CENTER_MISSING_Y: &str = include_str!("fixtures/part_model/shape_center_missing_y.xml");
const SHAPE_CENTER_UNREADABLE_X: &str =
    include_str!("fixtures/part_model/shape_center_unreadable_x.xml");
const SHAPE_CENTER_UNREADABLE_Y: &str =
    include_str!("fixtures/part_model/shape_center_unreadable_y.xml");
const NO_SHAPE_CENTER: &str = include_str!("fixtures/part_model/no_shape_center.xml");

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn a_pin_table_becomes_a_symbol_laid_out_as_the_file_draws_it() -> Result<(), Boxed> {
    assert!(is_part_model(CURRENT));
    let part = read_part_model(CURRENT)?;
    // The supply pin is the one thing the file leaves open.
    assert_eq!(
        part.missing,
        ["Some pins have no clear direction, or are power pins. Their type is unspecified."]
    );
    let s = part.symbols.first().ok_or("no symbol")?;
    assert_eq!((s.name.as_str(), s.footprint.as_str()), ("TEST100", "DR5"));
    assert_eq!(s.description, "Test buffer");
    let pin = |n: &str| s.pins.iter().find(|p| p.number == n).ok_or("no pin");
    let kinds: Vec<&str> = ["1", "4", "5", "2", "3"]
        .iter()
        .map(|n| pin(n).map(|p| p.electrical_type.as_str()))
        .collect::<Result<_, _>>()?;
    assert_eq!(
        kinds,
        ["input", "output", "unspecified", "power_in", "power_in"]
    );
    assert_eq!(pin("3")?.name, "GND");
    // Each stem ends nearer the body than its free end.
    let (a, y, v, g) = (pin("1")?, pin("4")?, pin("5")?, pin("2")?);
    assert!(a.position.x < 0.0 && a.stem_end().x > a.position.x);
    assert!(y.position.x > 0.0 && y.stem_end().x < y.position.x);
    assert!(v.position.y < 0.0 && v.stem_end().y > v.position.y);
    assert!(g.position.y > 0.0 && g.stem_end().y < g.position.y);
    Ok(())
}

#[test]
fn a_recommended_land_pattern_becomes_a_footprint() -> Result<(), Boxed> {
    let part = read_part_model(CURRENT)?;
    let f = part.footprints.first().ok_or("no footprint")?;
    assert_eq!(f.pads.len(), 5);
    let pad = |n: &str| f.pads.iter().find(|p| p.number == n).ok_or("no pad");
    let one = pad("1")?;
    // The front row is stated at y = -1300 um, which is down on a board.
    assert!(near(one.position.x, -0.95) && near(one.position.y, 1.3));
    assert!(near(one.size.x, 0.6) && near(one.size.y, 1.1));
    assert_eq!(one.shape, "roundrect");
    assert!(one.roundrect_ratio.is_some_and(|r| near(r, 0.25)));
    assert!(near(pad("3")?.position.x, 0.95));
    assert_eq!(pad("4")?.shape, "rect");
    let post = pad("5")?;
    assert_eq!(post.pad_type, "thru_hole");
    assert!(post.drill.as_ref().is_some_and(|d| near(d.size.x, 0.5)));
    let body = f.box_body.as_ref().ok_or("no body")?;
    assert!(near(body.width, 3.1) && near(body.depth, 1.7) && near(body.height, 1.45));
    Ok(())
}

#[test]
fn an_older_file_gives_its_pins_and_names_what_it_lacks() -> Result<(), Boxed> {
    let part = read_part_model(FIRST)?;
    assert!(part.footprints.is_empty());
    let s = part.symbols.first().ok_or("no symbol")?;
    let pins: Vec<(&str, &str, &str)> = s
        .pins
        .iter()
        .map(|p| {
            (
                p.number.as_str(),
                p.name.as_str(),
                p.electrical_type.as_str(),
            )
        })
        .collect();
    assert_eq!(pins, [("1", "IN", "input"), ("2", "OUT", "unspecified")]);
    let missing = part.missing.join("\n");
    for expected in [
        "No footprint for package X2: the file states no recommended land pattern.",
        "no drawn symbol",
        "no clear direction",
    ] {
        assert!(missing.contains(expected), "{expected} in {missing}");
    }
    Ok(())
}

#[test]
fn a_land_pattern_that_is_not_complete_gives_no_footprint() -> Result<(), Boxed> {
    let detail = "<TerminalDetail><TerminalNumber>2</TerminalNumber><TerminalCenter><x>0</x><y>-1200</y></TerminalCenter></TerminalDetail>";
    let cases = [
        (detail, "", "not every recommended pad has a number"),
        (
            "<TerminalNumber>2</TerminalNumber><TerminalCenter>",
            "<TerminalNumber>1</TerminalNumber><TerminalCenter>",
            "",
        ),
        (
            "<x>0</x><y>-1200</y>",
            "<x>475</x><y>-1200</y>",
            "terminal 2 does not stand on one recommended pad",
        ),
        ("<DimensionUOM>um</DimensionUOM>", "", "no unit"),
        (
            "<dy></dy><Angle>0</Angle>",
            "<dy></dy><Angle>90</Angle>",
            "turned rows",
        ),
        (
            "<OppositeSidePad><Circle><Diameter><Nominal>900",
            "<OppositeSidePad><Circle><Diameter><Nominal>800",
            "differ between front and back",
        ),
    ];
    for (from, to, why) in cases {
        assert!(CURRENT.contains(from), "{from}");
        let part = read_part_model(&CURRENT.replacen(from, to, 1))?;
        assert_eq!(part.symbols.len(), 1);
        if why.is_empty() {
            // Two pads of one number are what the file states.
            assert_eq!(part.footprints.len(), 1);
            continue;
        }
        assert!(part.footprints.is_empty(), "{why}");
        assert!(
            part.missing.iter().any(|m| m.contains(why)),
            "{why} in {:?}",
            part.missing
        );
    }
    Ok(())
}

#[test]
fn definitions_that_share_a_name_in_the_file_are_all_kept() -> Result<(), Boxed> {
    let table = "<PackageTerminalMap><TerminalMap><TerminalName>A</TerminalName><TerminalNumber>1</TerminalNumber></TerminalMap></PackageTerminalMap>";
    let part = read_part_model(&format!(
        "<PartModel><OrderablePartNumber><PartNumber>TWO</PartNumber></OrderablePartNumber>{table}{table}</PartModel>"
    ))?;
    let names: Vec<&str> = part.symbols.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["TWO", "TWO 2"]);

    let (head, rest) = CURRENT.split_once("<Package>").ok_or("no package")?;
    let (package, tail) = rest.split_once("</Package>").ok_or("no package end")?;
    let second = package.replacen("<ID>p</ID>", "<ID>q</ID>", 1);
    let part = read_part_model(&format!(
        "{head}<Package>{package}</Package><Package>{second}</Package>{tail}"
    ))?;
    let names: Vec<&str> = part.footprints.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["DR5", "DR5 2"]);
    let symbol = part.symbols.first().ok_or("no symbol")?;
    assert_eq!(symbol.footprint, "DR5");
    Ok(())
}

#[test]
fn partmodel_plain_import_yields_pin_table_and_footprint_from_stated_data_only() -> Result<(), Boxed>
{
    let part = read_part_model(CURRENT)?;
    assert_eq!(part.symbols.len(), 1);
    assert_eq!(part.footprints.len(), 1);
    assert_eq!(part.symbols[0].pins.len(), 5);
    assert_eq!(part.footprints[0].pads.len(), 5);
    Ok(())
}

#[test]
fn partmodel_import_lists_missing_fields_without_guessing() -> Result<(), Boxed> {
    let part = read_part_model(FIRST)?;
    assert!(part.footprints.is_empty());
    assert!(
        part.missing
            .iter()
            .any(|m| m.contains("no recommended land pattern")),
        "{:?}",
        part.missing
    );
    Ok(())
}

#[test]
fn partmodel_fixtures_are_hand_authored_or_licence_allowed_in_repo() {
    assert!(CURRENT.contains("Written by hand"));
    assert!(FIRST.contains("Written by hand"));
}

const MINIMAL_BODY: &str = "<OrderablePartNumber><PartNumber>T</PartNumber></OrderablePartNumber>";
/// Must match `MAX_ELEMENT_DEPTH` in `crates/library/src/part_model.rs`.
const PART_MODEL_MAX_ELEMENT_DEPTH: usize = 64;

fn wrap_depth(depth: usize, inner: &str) -> String {
    let open = "<w>".repeat(depth);
    let close = "</w>".repeat(depth);
    format!("<PartModel>{open}{inner}{close}</PartModel>")
}

#[test]
fn deep_nesting_within_node_limit_is_read_without_crashing() -> Result<(), Boxed> {
    let xml = wrap_depth(48, MINIMAL_BODY);
    let _ = read_part_model(&xml)?;
    Ok(())
}

#[test]
fn read_part_model_returns_result_or_error_for_very_deep_nesting() {
    let xml = wrap_depth(10_000, MINIMAL_BODY);
    assert!(read_part_model(&xml).is_err());
}

#[test]
fn depth_limit_rejects_over_deep_file_before_parse_when_overflow_observed() -> Result<(), Boxed> {
    let xml = wrap_depth(PART_MODEL_MAX_ELEMENT_DEPTH + 1, MINIMAL_BODY);
    match read_part_model(&xml) {
        Err(Error::Limit("element nesting depth")) => Ok(()),
        other => Err(format!("expected element depth limit, got {other:?}").into()),
    }
}

#[test]
fn depth_limit_is_not_bypassed_by_a_quote_inside_a_processing_instruction() -> Result<(), Boxed> {
    let nested = format!(
        "{}{}{}",
        "<w>".repeat(10_000),
        MINIMAL_BODY,
        "</w>".repeat(10_000)
    );
    let xml = format!("<?a '?><PartModel>{nested}</PartModel>");
    match read_part_model(&xml) {
        Err(Error::Limit("element nesting depth")) => Ok(()),
        other => Err(format!("expected element depth limit, got {other:?}").into()),
    }
}

#[test]
fn depth_limit_is_not_bypassed_by_greater_than_inside_a_processing_instruction() -> Result<(), Boxed>
{
    let mut xml = String::from("<PartModel>");
    for _ in 0..PART_MODEL_MAX_ELEMENT_DEPTH + 1 {
        xml.push_str("<w><?b > </w> ?>");
    }
    xml.push_str(MINIMAL_BODY);
    xml.push_str(&"</w>".repeat(PART_MODEL_MAX_ELEMENT_DEPTH + 1));
    xml.push_str("</PartModel>");
    match read_part_model(&xml) {
        Err(Error::Limit("element nesting depth")) => Ok(()),
        other => Err(format!("expected element depth limit, got {other:?}").into()),
    }
}

fn repeat_pin_notes(missing: &[String]) -> Vec<&str> {
    missing
        .iter()
        .filter(|m| m.contains("repeats pin number"))
        .map(String::as_str)
        .collect()
}

fn repeat_pin_note(missing: &[String]) -> Option<&str> {
    repeat_pin_notes(missing).into_iter().next()
}

fn minimal_pin_table(rows: &str) -> String {
    format!(
        r#"<PartModel>
      <OrderablePartNumber><PartNumber>T</PartNumber></OrderablePartNumber>
      <PackageTerminalMap>{rows}</PackageTerminalMap>
    </PartModel>"#
    )
}

#[test]
fn repeated_pin_note_names_ignored_terminal() -> Result<(), Boxed> {
    let xml = minimal_pin_table(
        r#"<TerminalMap><TerminalName>A</TerminalName><TerminalNumber>1</TerminalNumber></TerminalMap>
        <TerminalMap><TerminalName>B</TerminalName><TerminalNumber>1</TerminalNumber></TerminalMap>"#,
    );
    let part = read_part_model(&xml)?;
    let note = repeat_pin_note(&part.missing).ok_or("no repeat pin note")?;
    assert!(note.contains('1'));
    assert!(note.contains("terminal B"));
    assert!(note.contains("that use is ignored"));
    Ok(())
}

#[test]
fn repeated_pin_note_lists_number_and_terminal_together() -> Result<(), Boxed> {
    let xml = minimal_pin_table(
        r#"<TerminalMap><TerminalName>A</TerminalName><TerminalNumber>1</TerminalNumber></TerminalMap>
        <TerminalMap><TerminalName>B</TerminalName><TerminalNumber>1</TerminalNumber></TerminalMap>"#,
    );
    let part = read_part_model(&xml)?;
    let note = repeat_pin_note(&part.missing).ok_or("no repeat pin note")?;
    assert!(note.contains("pin number 1 at terminal B"));
    Ok(())
}

#[test]
fn repeated_pin_note_names_package_id_when_present() -> Result<(), Boxed> {
    let rows = r#"<TerminalMap><TerminalName>A</TerminalName><TerminalNumber>1</TerminalNumber></TerminalMap>
        <TerminalMap><TerminalName>B</TerminalName><TerminalNumber>1</TerminalNumber></TerminalMap>"#;
    let xml = format!(
        r#"<PartModel>
      <OrderablePartNumber><PartNumber>T</PartNumber></OrderablePartNumber>
      <PackageTerminalMap><PackageID>PKG1</PackageID>{rows}</PackageTerminalMap>
    </PartModel>"#
    );
    let part = read_part_model(&xml)?;
    let note = repeat_pin_note(&part.missing).ok_or("no repeat pin note")?;
    assert!(note.contains("package PKG1"));
    assert!(note.contains("terminal B"));
    Ok(())
}

#[test]
fn two_package_tables_same_number_yield_two_notes() -> Result<(), Boxed> {
    let row_a = r#"<TerminalMap><TerminalName>A</TerminalName><TerminalNumber>1</TerminalNumber></TerminalMap>
        <TerminalMap><TerminalName>B</TerminalName><TerminalNumber>1</TerminalNumber></TerminalMap>"#;
    let xml = format!(
        r#"<PartModel>
      <OrderablePartNumber><PartNumber>T</PartNumber></OrderablePartNumber>
      <PackageTerminalMap><PackageID>P1</PackageID>{row_a}</PackageTerminalMap>
      <PackageTerminalMap><PackageID>P2</PackageID>{row_a}</PackageTerminalMap>
    </PartModel>"#
    );
    let part = read_part_model(&xml)?;
    let notes = repeat_pin_notes(&part.missing);
    assert_eq!(notes.len(), 2);
    assert!(
        notes
            .iter()
            .any(|n| n.contains("package P1") && n.contains("terminal B"))
    );
    assert!(
        notes
            .iter()
            .any(|n| n.contains("package P2") && n.contains("terminal B"))
    );
    Ok(())
}

#[test]
fn repeated_pin_number_in_one_table_adds_note_naming_that_number() -> Result<(), Boxed> {
    let xml = minimal_pin_table(
        r#"<TerminalMap><TerminalName>A</TerminalName><TerminalNumber>1</TerminalNumber></TerminalMap>
        <TerminalMap><TerminalName>B</TerminalName><TerminalNumber>1</TerminalNumber></TerminalMap>"#,
    );
    let part = read_part_model(&xml)?;
    let note = repeat_pin_note(&part.missing).ok_or("no repeat pin note")?;
    assert!(note.contains('1'));
    assert!(note.contains("that use is ignored"));
    assert!(!note.contains("row is dropped"));
    Ok(())
}

#[test]
fn repeat_pin_plural_note_ignores_numbers_not_rows() -> Result<(), Boxed> {
    let xml = minimal_pin_table(
        r#"<TerminalMap><TerminalName>A</TerminalName><TerminalNumber>1</TerminalNumber></TerminalMap>
        <TerminalMap><TerminalName>B</TerminalName><TerminalNumber>2</TerminalNumber></TerminalMap>
        <TerminalMap><TerminalName>C</TerminalName><TerminalNumber>1</TerminalNumber></TerminalMap>
        <TerminalMap><TerminalName>D</TerminalName><TerminalNumber>2</TerminalNumber></TerminalMap>"#,
    );
    let part = read_part_model(&xml)?;
    let notes = repeat_pin_notes(&part.missing);
    assert_eq!(notes.len(), 2);
    assert!(
        notes
            .iter()
            .any(|n| n.contains("pin number 1 at terminal C"))
    );
    assert!(
        notes
            .iter()
            .any(|n| n.contains("pin number 2 at terminal D"))
    );
    assert!(!notes.iter().any(|n| n.contains("row is dropped")));
    Ok(())
}

fn minimal_terminal_map_array(maps: &str) -> String {
    format!(
        r#"<PartModel>
      <OrderablePartNumber><PartNumber>T</PartNumber></OrderablePartNumber>
      <TerminalMap-Array>{maps}</TerminalMap-Array>
    </PartModel>"#
    )
}

#[test]
fn repeated_pin_number_in_terminal_map_array_adds_the_same_note() -> Result<(), Boxed> {
    let xml = minimal_terminal_map_array(
        r#"<TerminalMap><Map><TerminalName>A</TerminalName><TerminalNumber>1</TerminalNumber></Map></TerminalMap>
        <TerminalMap><Map><TerminalName>B</TerminalName><TerminalNumber>1</TerminalNumber></Map></TerminalMap>"#,
    );
    let part = read_part_model(&xml)?;
    let note = repeat_pin_note(&part.missing).ok_or("no repeat pin note")?;
    assert!(note.contains('1'));
    assert!(note.contains("that use is ignored"));
    assert!(note.contains("terminal B"));
    assert!(!note.contains("row is dropped"));
    let pins: Vec<&str> = part
        .symbols
        .first()
        .ok_or("no symbol")?
        .pins
        .iter()
        .map(|p| p.number.as_str())
        .collect();
    assert_eq!(pins, ["1"]);
    Ok(())
}

#[test]
fn later_row_with_other_numbers_still_keeps_that_row() -> Result<(), Boxed> {
    let xml = minimal_pin_table(
        r#"<TerminalMap><TerminalName>A</TerminalName><TerminalNumber>1</TerminalNumber></TerminalMap>
        <TerminalMap><TerminalName>B</TerminalName><TerminalNumber>1</TerminalNumber><TerminalNumber>2</TerminalNumber></TerminalMap>"#,
    );
    let part = read_part_model(&xml)?;
    let note = repeat_pin_note(&part.missing).ok_or("no repeat pin note")?;
    assert!(note.contains("that use is ignored"));
    assert!(!note.contains("row is dropped"));
    let pin = |n: &str| {
        part.symbols
            .first()
            .ok_or("no symbol")?
            .pins
            .iter()
            .find(|p| p.number == n)
            .ok_or("no pin")
    };
    assert_eq!(pin("2")?.name, "B");
    Ok(())
}

#[test]
fn later_row_with_only_the_repeated_number_adds_the_same_note() -> Result<(), Boxed> {
    let xml = minimal_pin_table(
        r#"<TerminalMap><TerminalName>A</TerminalName><TerminalNumber>1</TerminalNumber></TerminalMap>
        <TerminalMap><TerminalName>B</TerminalName><TerminalNumber>1</TerminalNumber></TerminalMap>"#,
    );
    let part = read_part_model(&xml)?;
    let note = repeat_pin_note(&part.missing).ok_or("no repeat pin note")?;
    assert!(note.contains("that use is ignored"));
    assert!(!note.contains("row is dropped"));
    let pins: Vec<&str> = part
        .symbols
        .first()
        .ok_or("no symbol")?
        .pins
        .iter()
        .map(|p| p.number.as_str())
        .collect();
    assert_eq!(pins, ["1"]);
    Ok(())
}

#[test]
fn one_row_that_lists_the_same_pin_number_twice_adds_the_same_note() -> Result<(), Boxed> {
    let xml = minimal_pin_table(
        r#"<TerminalMap><TerminalName>A</TerminalName><TerminalNumber>1</TerminalNumber><TerminalNumber>1</TerminalNumber></TerminalMap>"#,
    );
    let part = read_part_model(&xml)?;
    let note = repeat_pin_note(&part.missing).ok_or("no repeat pin note")?;
    assert!(note.contains("that use is ignored"));
    assert!(note.contains("terminal A"));
    assert!(!note.contains("row is dropped"));
    let pins: Vec<&str> = part
        .symbols
        .first()
        .ok_or("no symbol")?
        .pins
        .iter()
        .map(|p| p.number.as_str())
        .collect();
    assert_eq!(pins, ["1"]);
    Ok(())
}

#[test]
fn repeated_pin_notes_stop_after_limit_with_summary_line() -> Result<(), Boxed> {
    let mut rows = String::from(
        r#"<TerminalMap><TerminalName>A</TerminalName><TerminalNumber>1</TerminalNumber></TerminalMap>"#,
    );
    for i in 0..40 {
        rows.push_str(&format!(
            r#"<TerminalMap><TerminalName>T{i}</TerminalName><TerminalNumber>1</TerminalNumber></TerminalMap>"#
        ));
    }
    let part = read_part_model(&minimal_pin_table(&rows))?;
    let notes = repeat_pin_notes(&part.missing);
    assert_eq!(notes.len(), 32);
    assert!(
        part.missing
            .iter()
            .any(|m| m.contains("further repeated pin numbers that are not listed"))
    );
    Ok(())
}

#[test]
fn repeated_pin_note_shortens_a_long_terminal_name() -> Result<(), Boxed> {
    let long = "x".repeat(200);
    let xml = minimal_pin_table(&format!(
        r#"<TerminalMap><TerminalName>A</TerminalName><TerminalNumber>1</TerminalNumber></TerminalMap>
        <TerminalMap><TerminalName>{long}</TerminalName><TerminalNumber>1</TerminalNumber></TerminalMap>"#
    ));
    let part = read_part_model(&xml)?;
    let note = repeat_pin_note(&part.missing).ok_or("no repeat pin note")?;
    assert!(note.contains("..."));
    assert!(!note.contains(&long));
    Ok(())
}

#[test]
fn table_without_repeated_pin_numbers_adds_no_duplicate_pin_note() -> Result<(), Boxed> {
    let part = read_part_model(CURRENT)?;
    assert!(
        !part
            .missing
            .iter()
            .any(|m| m.contains("repeats pin number")),
        "{:?}",
        part.missing
    );
    Ok(())
}

#[test]
fn damaged_and_foreign_files_are_refused() {
    assert!(read_part_model("<PartModel>").is_err());
    assert!(read_part_model("<Other/>").is_err());
    assert!(read_part_model("<PartModel/>").is_err());
    assert!(read_part_model("<!DOCTYPE a [<!ENTITY b \"c\">]><PartModel/>").is_err());
    assert!(!is_part_model("<svg/>"));
}

fn body_left_out_note(part: &pcbcraft_library::part_model::PartModel) -> Option<&str> {
    part.missing
        .iter()
        .find(|n| n.contains("3D body was left out"))
        .map(String::as_str)
}

fn fab_body_rectangles(fp: &pcbcraft_library::FootprintDefinition) -> usize {
    fp.graphics
        .iter()
        .filter(|g| {
            matches!(
                g,
                Graphic::Rectangle {
                    layer,
                    ..
                } if layer == "F.Fab"
            )
        })
        .count()
}

fn assert_no_box_body_or_fab(fp: &pcbcraft_library::FootprintDefinition) {
    assert!(fp.box_body.is_none());
    assert_eq!(fab_body_rectangles(fp), 0);
}

#[test]
fn part_height_absent_note_still_says_height_missing() -> Result<(), Boxed> {
    let xml = CURRENT.replacen("<PartHeight><Maximum>1450</Maximum></PartHeight>", "", 1);
    let part = read_part_model(&xml)?;
    let fp = part.footprints.first().ok_or("no fp")?;
    assert!(fp.box_body.is_none());
    assert!(fp.unsupported.is_empty(), "{:?}", fp.unsupported);
    let note = body_left_out_note(&part).ok_or("no body note")?;
    assert!(note.contains("DR5"), "{note}");
    assert!(note.contains("height is missing"), "{note}");
    Ok(())
}

#[test]
fn part_height_minimum_only_note_says_no_usable_height() -> Result<(), Boxed> {
    let xml = CURRENT.replacen(
        "<PartHeight><Maximum>1450</Maximum></PartHeight>",
        "<PartHeight><Minimum>1450</Minimum></PartHeight>",
        1,
    );
    let part = read_part_model(&xml)?;
    let fp = part.footprints.first().ok_or("no fp")?;
    assert!(fp.box_body.is_none());
    assert!(fp.unsupported.is_empty(), "{:?}", fp.unsupported);
    let note = body_left_out_note(&part).ok_or("no body note")?;
    assert!(note.contains("DR5"), "{note}");
    assert!(note.contains("no usable height"), "{note}");
    assert!(!note.contains("height is missing"), "{note}");
    Ok(())
}

#[test]
fn missing_package_shape_gets_shape_reason_with_height_present() -> Result<(), Boxed> {
    let xml = CURRENT.replacen(
        r#"        <PackageShape>
          <Rectangle>
            <Dimension1><Minimum>2900</Minimum><Maximum>3100</Maximum></Dimension1>
            <Dimension2><Minimum>1500</Minimum><Maximum>1700</Maximum></Dimension2>
            <Angle>0</Angle>
          </Rectangle>
          <ShapeCenter><x>0</x><y>0</y></ShapeCenter>
        </PackageShape>
"#,
        "",
        1,
    );
    let part = read_part_model(&xml)?;
    assert!(part.footprints.first().ok_or("no fp")?.box_body.is_none());
    let note = body_left_out_note(&part).ok_or("no body note")?;
    assert!(note.contains("shape is missing"), "{note}");
    assert!(!note.contains("height is missing"), "{note}");
    Ok(())
}

#[test]
fn non_rectangular_outline_gets_outline_reason_with_height_present() -> Result<(), Boxed> {
    let xml = CURRENT.replacen(
        r#"<Rectangle>
            <Dimension1><Minimum>2900</Minimum><Maximum>3100</Maximum></Dimension1>
            <Dimension2><Minimum>1500</Minimum><Maximum>1700</Maximum></Dimension2>
            <Angle>0</Angle>
          </Rectangle>"#,
        r#"<Circle><Diameter><Maximum>3000</Maximum></Diameter></Circle>"#,
        1,
    );
    let part = read_part_model(&xml)?;
    assert!(part.footprints.first().ok_or("no fp")?.box_body.is_none());
    let note = body_left_out_note(&part).ok_or("no body note")?;
    assert!(note.contains("not a rectangle"), "{note}");
    assert!(!note.contains("height is missing"), "{note}");
    Ok(())
}

#[test]
fn unusable_dimension1_or_dimension2_gets_size_reason_with_height_present() -> Result<(), Boxed> {
    let xml = CURRENT.replacen(
        "<Dimension1><Minimum>2900</Minimum><Maximum>3100</Maximum></Dimension1>",
        "<Dimension1><Maximum>0</Maximum></Dimension1>",
        1,
    );
    let part = read_part_model(&xml)?;
    assert!(part.footprints.first().ok_or("no fp")?.box_body.is_none());
    let note = body_left_out_note(&part).ok_or("no body note")?;
    assert!(note.contains("no usable outline size"), "{note}");
    assert!(!note.contains("height is missing"), "{note}");
    Ok(())
}

#[test]
fn negative_outline_dimension_shows_no_usable_outline_note() -> Result<(), Boxed> {
    let xml = CURRENT.replacen(
        "<Dimension1><Minimum>2900</Minimum><Maximum>3100</Maximum></Dimension1>",
        "<Dimension1><Maximum>-100</Maximum></Dimension1>",
        1,
    );
    let part = read_part_model(&xml)?;
    assert!(part.footprints.first().ok_or("no fp")?.box_body.is_none());
    let note = body_left_out_note(&part).ok_or("no body note")?;
    assert!(note.contains("no usable outline size"), "{note}");
    assert!(!note.contains("height is missing"), "{note}");
    Ok(())
}

#[test]
fn minimum_only_outline_shows_no_usable_outline_note() -> Result<(), Boxed> {
    let xml = CURRENT.replacen(
        "<Dimension1><Minimum>2900</Minimum><Maximum>3100</Maximum></Dimension1>",
        "<Dimension1><Minimum>2900</Minimum></Dimension1>",
        1,
    );
    let part = read_part_model(&xml)?;
    assert!(part.footprints.first().ok_or("no fp")?.box_body.is_none());
    let note = body_left_out_note(&part).ok_or("no body note")?;
    assert!(note.contains("no usable outline size"), "{note}");
    assert!(!note.contains("height is missing"), "{note}");
    Ok(())
}

#[test]
fn footprint_without_body_note_turned_outline() -> Result<(), Boxed> {
    let xml = CURRENT.replacen("<Angle>0</Angle>", "<Angle>90</Angle>", 1);
    let part = read_part_model(&xml)?;
    let fp = part.footprints.first().ok_or("no fp")?;
    assert!(fp.box_body.is_none());
    assert!(fp.unsupported.is_empty(), "{:?}", fp.unsupported);
    let note = body_left_out_note(&part).ok_or("no body note")?;
    assert!(note.contains("DR5"), "{note}");
    assert!(note.contains("outline is turned"), "{note}");
    Ok(())
}

#[test]
fn footprint_without_body_note_off_centre_outline() -> Result<(), Boxed> {
    let xml = CURRENT.replacen("<x>0</x><y>0</y>", "<x>100</x><y>0</y>", 1);
    let part = read_part_model(&xml)?;
    let fp = part.footprints.first().ok_or("no fp")?;
    assert!(fp.box_body.is_none());
    assert!(fp.unsupported.is_empty(), "{:?}", fp.unsupported);
    let note = body_left_out_note(&part).ok_or("no body note")?;
    assert!(note.contains("DR5"), "{note}");
    assert!(note.contains("not centred on the origin"), "{note}");
    Ok(())
}

#[test]
fn footprint_with_body_adds_no_body_left_out_note() -> Result<(), Boxed> {
    let part = read_part_model(CURRENT)?;
    let fp = part.footprints.first().ok_or("no fp")?;
    assert!(fp.box_body.is_some());
    assert!(body_left_out_note(&part).is_none());
    Ok(())
}

#[test]
fn shape_center_missing_x_leaves_out_box_body_and_fab_rectangle() -> Result<(), Boxed> {
    let part = read_part_model(SHAPE_CENTER_MISSING_X)?;
    let fp = part.footprints.first().ok_or("no fp")?;
    assert_no_box_body_or_fab(fp);
    let note = body_left_out_note(&part).ok_or("no body note")?;
    assert!(note.contains("x coordinate is missing"), "{note}");
    Ok(())
}

#[test]
fn shape_center_missing_y_leaves_out_box_body_and_fab_rectangle() -> Result<(), Boxed> {
    let part = read_part_model(SHAPE_CENTER_MISSING_Y)?;
    let fp = part.footprints.first().ok_or("no fp")?;
    assert_no_box_body_or_fab(fp);
    let note = body_left_out_note(&part).ok_or("no body note")?;
    assert!(note.contains("y coordinate is missing"), "{note}");
    Ok(())
}

#[test]
fn shape_center_unreadable_x_leaves_out_box_body_and_fab_rectangle() -> Result<(), Boxed> {
    let part = read_part_model(SHAPE_CENTER_UNREADABLE_X)?;
    let fp = part.footprints.first().ok_or("no fp")?;
    assert_no_box_body_or_fab(fp);
    let note = body_left_out_note(&part).ok_or("no body note")?;
    assert!(note.contains("x coordinate is unreadable"), "{note}");
    Ok(())
}

#[test]
fn shape_center_unreadable_y_leaves_out_box_body_and_fab_rectangle() -> Result<(), Boxed> {
    let part = read_part_model(SHAPE_CENTER_UNREADABLE_Y)?;
    let fp = part.footprints.first().ok_or("no fp")?;
    assert_no_box_body_or_fab(fp);
    let note = body_left_out_note(&part).ok_or("no body note")?;
    assert!(note.contains("y coordinate is unreadable"), "{note}");
    Ok(())
}

#[test]
fn missing_note_explains_shape_center_body_left_out() -> Result<(), Boxed> {
    let part = read_part_model(SHAPE_CENTER_MISSING_X)?;
    let note = body_left_out_note(&part).ok_or("no body note")?;
    assert_eq!(
        note,
        "Package DR5: the 3D body was left out because the shape centre x coordinate is missing."
    );
    Ok(())
}

#[test]
fn no_shape_center_keeps_existing_box_body_behaviour() -> Result<(), Boxed> {
    let part = read_part_model(NO_SHAPE_CENTER)?;
    let fp = part.footprints.first().ok_or("no fp")?;
    assert!(fp.box_body.is_some());
    assert_eq!(fab_body_rectangles(fp), 1);
    assert!(body_left_out_note(&part).is_none());
    Ok(())
}
