//! Drafts of four real parts, with facts copied from their public datasheets.
//!
//! # Rules
//! - The page text here is a list of the facts, not the makers' text.
//!
//! # Dependencies
//! - crates/library/fixtures/part_draft/
use super::{
    AcceptError, DraftFamily, IssueLevel, PackageField as F, PartDraft, ReplyError, Review,
    Section, SheetText, Span, Topic, accept, check, draft_footprint, pick_pages, preview, question,
    take_reply, uses_maker_land,
};
use crate::{FootprintDefinition, PinKind};

type Outcome = Result<(), String>;

const INA180: &str = include_str!("../../fixtures/part_draft/ina180a1.json");
const LM358: &str = include_str!("../../fixtures/part_draft/lm358.json");
const TPS62130: &str = include_str!("../../fixtures/part_draft/tps62130.json");
const WROOM: &str = include_str!("../../fixtures/part_draft/esp32-wroom-32e.json");

fn read(json: &str) -> Result<PartDraft, String> {
    serde_json::from_str(json).map_err(|e| e.to_string())
}

/// The plain text of each page, with the draft's facts on the page they cite.
fn fact_page_text(draft: &PartDraft) -> Vec<String> {
    let mut pages = vec![String::new(); draft.sheet.pages as usize];
    let mut put = |page: Option<u32>, text: String| {
        if let Some(slot) = page.and_then(|p| pages.get_mut(p as usize - 1)) {
            slot.push_str(&text);
            slot.push('\n');
        }
    };
    for pin in &draft.pins {
        put(pin.page, format!("{} {}", pin.number, pin.name));
    }
    put(
        draft.package.family.page,
        draft.package.family.quote.clone(),
    );
    put(
        draft.package.pin_count.page,
        format!("{} pins", draft.package.pin_count.value.unwrap_or(0)),
    );
    for field in F::PACKAGE.into_iter().chain(F::LAND) {
        let fact = draft.field(field);
        let words: Vec<String> = fact
            .value
            .iter()
            .flat_map(Span::numbers)
            .map(|n| n.to_string())
            .collect();
        put(fact.page, words.join(" "));
    }
    if let Some(circuit) = &draft.circuit {
        for part in &circuit.parts {
            put(Some(part.page), part.quote.clone());
        }
        for input in &circuit.inputs {
            put(input.page, input.value.to_string());
        }
    }
    pages
}

fn stamp_heading(pages: &mut [String], page: Option<u32>, heading: &str) {
    let Some(slot) = page.and_then(|p| pages.get_mut(p as usize - 1)) else {
        return;
    };
    let key = heading.trim().to_lowercase();
    if !slot.to_lowercase().contains(&key) {
        slot.insert_str(0, &format!("{heading}\n"));
    }
}

/// Stand-in datasheet pages sent to `question`, with titles `pick_pages` can score.
fn datasheet_pages(draft: &PartDraft) -> Vec<String> {
    let mut pages = fact_page_text(draft);
    for pin in &draft.pins {
        stamp_heading(&mut pages, pin.page, "Pin Configuration and Functions");
    }
    stamp_heading(&mut pages, draft.package.family.page, "Package outline");
    stamp_heading(&mut pages, draft.package.pin_count.page, "Package outline");
    stamp_heading(&mut pages, draft.package.sides.page, "Package outline");
    for field in F::PACKAGE {
        stamp_heading(&mut pages, draft.field(field).page, "Package outline");
    }
    for field in F::LAND {
        stamp_heading(&mut pages, draft.field(field).page, "Land pattern");
    }
    pages
}

/// Page text that holds exactly the facts of a draft on the pages it names.
pub(crate) fn facts(draft: &PartDraft) -> SheetText {
    SheetText::new(fact_page_text(draft))
}

pub(crate) fn all_ticked(draft: &PartDraft) -> Review {
    let mut review = Review::default();
    for section in Section::ALL {
        review.set(draft, section, true);
    }
    review
}

fn blocks(draft: &PartDraft, text: &SheetText) -> Vec<&'static str> {
    check(draft, text)
        .into_iter()
        .filter(|i| i.level == IssueLevel::Block)
        .map(|i| i.code)
        .collect()
}

fn pad(footprint: &FootprintDefinition, number: &str) -> Result<(f64, f64, f64, f64), String> {
    let round = |v: f64| (v * 1000.0).round() / 1000.0;
    footprint
        .pads
        .iter()
        .find(|p| p.number == number)
        .map(|p| {
            (
                round(p.position.x),
                round(p.position.y),
                round(p.size.x),
                round(p.size.y),
            )
        })
        .ok_or_else(|| format!("no pad {number}"))
}

/// Drop the maker's land pattern, so the pads are worked out.
fn without_land(mut draft: PartDraft) -> PartDraft {
    draft.land = Default::default();
    draft
}

#[test]
fn four_real_parts_pass_every_check_and_are_accepted() -> Outcome {
    for (json, pads) in [(INA180, 5), (LM358, 8), (TPS62130, 17), (WROOM, 39)] {
        let draft = read(json)?;
        let text = facts(&draft);
        let issues = check(&draft, &text);
        assert!(issues.is_empty(), "{}: {issues:#?}", draft.mpn);
        let part = accept(&draft, &text, &all_ticked(&draft)).map_err(|e| e.to_string())?;
        assert_eq!(part.footprint.pads.len(), pads);
        assert_eq!(part.symbol.pins.len(), pads);
        assert_eq!(part.part.footprint, part.footprint.name);
        let mut numbered = part.part.clone();
        numbered.id = 1;
        numbered.validate().map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[test]
fn maker_patterns_land_where_the_drawings_put_them() -> Outcome {
    let sot = draft_footprint(&read(INA180)?)?;
    assert_eq!(pad(&sot, "1")?, (-1.3, -0.95, 1.1, 0.6));
    assert_eq!(pad(&sot, "3")?, (-1.3, 0.95, 1.1, 0.6));
    assert_eq!(pad(&sot, "4")?, (1.3, 0.95, 1.1, 0.6));
    assert_eq!(pad(&sot, "5")?, (1.3, -0.95, 1.1, 0.6));
    let soic = draft_footprint(&read(LM358)?)?;
    assert_eq!(pad(&soic, "4")?, (-2.7, 1.905, 1.55, 0.6));
    assert_eq!(pad(&soic, "8")?, (2.7, -1.905, 1.55, 0.6));
    let qfn = draft_footprint(&read(TPS62130)?)?;
    assert_eq!(pad(&qfn, "5")?, (-0.75, 1.4, 0.24, 0.6));
    assert_eq!(pad(&qfn, "13")?, (0.75, -1.4, 0.24, 0.6));
    assert_eq!(pad(&qfn, "EP")?, (0.0, 0.0, 1.68, 1.68));
    // The drawing states 17.5 mm between the columns, 16.51 mm along them and 3.285 mm from the
    // left edge to the first bottom pad.
    let module = draft_footprint(&read(WROOM)?)?;
    assert_eq!(pad(&module, "1")?, (-8.75, -5.26, 1.5, 0.9));
    assert_eq!(pad(&module, "14")?, (-8.75, 11.25, 1.5, 0.9));
    assert_eq!(pad(&module, "15")?, (3.285 - 9.0, 12.5, 0.9, 1.5));
    assert_eq!(pad(&module, "25")?, (8.75, 11.25, 1.5, 0.9));
    assert_eq!(pad(&module, "38")?, (8.75, -5.26, 1.5, 0.9));
    assert_eq!(pad(&module, "39")?, (-1.5, 2.46, 3.7, 3.7));
    Ok(())
}

#[test]
fn a_missing_land_pattern_is_worked_out_close_to_the_makers() -> Outcome {
    for (json, outer) in [(INA180, 3.7), (LM358, 6.95), (TPS62130, 3.4)] {
        let draft = without_land(read(json)?);
        assert!(!uses_maker_land(&draft));
        let issues = check(&draft, &facts(&draft));
        assert!(issues.is_empty(), "{}: {issues:#?}", draft.mpn);
        let (x, _, length, width) = pad(&draft_footprint(&draft)?, "1")?;
        let reach = 2.0 * x.abs() + length;
        assert!((reach - outer).abs() < 0.35, "{} {reach}", draft.mpn);
        assert!(width >= 0.2, "{} {width}", draft.mpn);
    }
    Ok(())
}

#[test]
fn nothing_is_accepted_before_every_section_is_ticked() -> Outcome {
    let mut draft = read(INA180)?;
    let text = facts(&draft);
    assert!(matches!(
        accept(&draft, &text, &Review::default()),
        Err(AcceptError::NotReviewed(open)) if open.len() == 3
    ));
    let review = all_ticked(&draft);
    // A change after the tick reopens that section and the pads that follow from it.
    draft.package.body_x.quote = "changed".into();
    assert!(matches!(
        accept(&draft, &text, &review),
        Err(AcceptError::NotReviewed(open)) if open == [Section::Package, Section::Land]
    ));
    Ok(())
}

#[test]
fn a_value_without_a_page_or_not_on_its_page_blocks() -> Outcome {
    let mut draft = read(INA180)?;
    let text = facts(&draft);
    draft.package.pitch.page = None;
    assert!(blocks(&draft, &text).contains(&"no_page"));
    let mut draft = read(INA180)?;
    draft.package.pitch.value = Some(Span::exact(0.9));
    draft.package.pitch.page = Some(41);
    assert_eq!(blocks(&draft, &text), ["not_on_page"]);
    // A person who has looked can overrule the text search; the note stays.
    draft.package.pitch.confirmed = true;
    assert!(blocks(&draft, &text).is_empty());
    assert_eq!(check(&draft, &text).len(), 1);
    draft.package.pitch.page = Some(99);
    assert_eq!(blocks(&draft, &text), ["page_missing"]);
    Ok(())
}

#[test]
fn pin_pad_pitch_must_agree_before_accept() -> Outcome {
    let mut draft = read(INA180)?;
    let text = facts(&draft);
    draft.pins.pop();
    let Err(AcceptError::Issues(issues)) = accept(&draft, &text, &all_ticked(&draft)) else {
        return Err("expected pin count to block accept".into());
    };
    assert!(issues.iter().any(|i| i.code == "pin_count"), "{issues:#?}");
    assert!(
        issues
            .iter()
            .any(|i| i.message.contains("5 leads") && i.message.contains("pin")),
        "{issues:#?}"
    );
    let mut draft = read(LM358)?;
    draft.field_mut(F::Pitch).value = Some(Span::exact(2.54));
    let text = facts(&draft);
    assert!(blocks(&draft, &text).contains(&"pitch_too_long"));
    let Err(AcceptError::Issues(pitch_issues)) = accept(&draft, &text, &all_ticked(&draft)) else {
        return Err("expected pitch to block accept".into());
    };
    assert!(
        pitch_issues.iter().any(|i| i.code == "pitch_too_long"),
        "{pitch_issues:#?}"
    );
    Ok(())
}

#[test]
fn pins_that_disagree_with_the_package_block() -> Outcome {
    let mut draft = read(INA180)?;
    let text = facts(&draft);
    let last = draft.pins.pop().ok_or("pins")?;
    assert!(blocks(&draft, &text).contains(&"pin_count"));
    draft.pins.push(last.clone());
    draft.pins.push(last);
    assert!(blocks(&draft, &text).contains(&"pin_twice"));
    let mut draft = read(TPS62130)?;
    draft.pins.pop();
    let text = facts(&draft);
    assert!(blocks(&draft, &text).contains(&"no_exposed_pin"));
    Ok(())
}

#[test]
fn sizes_that_contradict_each_other_block() -> Outcome {
    let wrong = |json: &str, field: F, value: f64| -> Result<Vec<&'static str>, String> {
        let mut draft = read(json)?;
        draft.field_mut(field).value = Some(Span::exact(value));
        Ok(blocks(&draft, &facts(&draft)))
    };
    assert!(wrong(LM358, F::Pitch, 2.54)?.contains(&"pitch_too_long"));
    assert!(wrong(LM358, F::LeadSpanX, 3.0)?.contains(&"span_inside_body"));
    assert!(wrong(LM358, F::LandSpanX, 3.0)?.contains(&"pads_miss_leads"));
    assert!(wrong(LM358, F::PadWidth, 1.4)?.contains(&"footprint"));
    assert!(wrong(TPS62130, F::LandExposedX, 3.2)?.contains(&"exposed_too_big"));
    assert!(wrong(TPS62130, F::Height, 0.0)?.contains(&"bad_size"));
    Ok(())
}

#[test]
fn a_ground_pin_marked_as_input_is_pointed_out() -> Outcome {
    let mut draft = read(INA180)?;
    draft.pins[1].kind = PinKind::Input;
    let issues = check(&draft, &facts(&draft));
    assert_eq!(issues.len(), 1);
    assert_eq!((issues[0].code, issues[0].pin), ("power_kind", Some(1)));
    Ok(())
}

#[test]
fn a_dip_gets_holes_that_fit_its_leads() -> Outcome {
    let mut draft = without_land(read(LM358)?);
    draft.package.family.value = Some(DraftFamily::Dip);
    for (field, size) in [
        (F::Pitch, 2.54),
        (F::BodyX, 6.35),
        (F::BodyY, 9.6),
        (F::LeadSpanX, 7.62),
        (F::LeadWidth, 0.53),
    ] {
        draft.field_mut(field).value = Some(Span::exact(size));
    }
    let issues = check(&draft, &facts(&draft));
    assert!(issues.is_empty(), "{issues:#?}");
    let footprint = draft_footprint(&draft)?;
    assert_eq!(pad(&footprint, "1")?, (-3.81, -3.81, 1.4, 1.4));
    assert_eq!(
        footprint.pads[0].drill.as_ref().map(|d| d.size.x),
        Some(0.8)
    );
    Ok(())
}

#[test]
fn an_empty_draft_previews_nothing_and_does_not_fail() {
    let draft = PartDraft::default();
    assert_eq!(preview(&draft), (None, None));
    assert!(!blocks(&draft, &SheetText::default()).is_empty());
}

#[test]
fn a_typed_size_reads_back_as_it_is_shown() {
    for (typed, shown) in [
        ("0.95", "0.95"),
        ("1,45 - 1,75", "1.45 to 1.75"),
        ("up to 1.75", "up to 1.75"),
        ("1.75 max", "up to 1.75"),
        ("0.8 / 0.9 / 1", "0.8 to 0.9 to 1"),
    ] {
        let span = Span::parse(typed);
        assert_eq!(span.map(|s| s.text()).as_deref(), Some(shown), "{typed}");
        assert_eq!(Span::parse(shown), span);
    }
    assert_eq!(Span::parse("wide"), None);
    assert_eq!(Span::parse("1 2 3 4"), None);
}

const REPLIES: [(&str, &str, &str); 4] = [
    (
        INA180,
        include_str!("../../fixtures/part_draft/replies/ina180a1-pins.txt"),
        include_str!("../../fixtures/part_draft/replies/ina180a1-package.txt"),
    ),
    (
        LM358,
        include_str!("../../fixtures/part_draft/replies/lm358-pins.txt"),
        include_str!("../../fixtures/part_draft/replies/lm358-package.txt"),
    ),
    (
        TPS62130,
        include_str!("../../fixtures/part_draft/replies/tps62130-pins.txt"),
        include_str!("../../fixtures/part_draft/replies/tps62130-package.txt"),
    ),
    (
        WROOM,
        include_str!("../../fixtures/part_draft/replies/esp32-wroom-32e-pins.txt"),
        include_str!("../../fixtures/part_draft/replies/esp32-wroom-32e-package.txt"),
    ),
];

/// A draft as the window opens it: the part number and nothing else.
fn blank(draft: &PartDraft) -> PartDraft {
    PartDraft {
        manufacturer: draft.manufacturer.clone(),
        mpn: draft.mpn.clone(),
        sheet: draft.sheet.clone(),
        ..PartDraft::default()
    }
}

#[test]
fn written_answers_fill_in_four_parts_that_pass_the_checks() -> Outcome {
    for (json, pins, package) in REPLIES {
        let wanted = read(json)?;
        let pages = datasheet_pages(&wanted);
        let mut draft = blank(&wanted);
        let pins_sent = question(Topic::Pins, &draft, &pages).pages;
        take_reply(Topic::Pins, pins, &pins_sent, &mut draft).map_err(|e| e.to_string())?;
        let package_sent = question(Topic::Package, &draft, &pages).pages;
        for page in [
            wanted.package.family.page,
            wanted.package.pin_count.page,
            wanted.package.sides.page,
        ] {
            if let Some(p) = page {
                assert!(
                    package_sent.contains(&p),
                    "{} package question must send page {p}",
                    wanted.mpn
                );
            }
        }
        take_reply(Topic::Package, package, &package_sent, &mut draft)
            .map_err(|e| e.to_string())?;
        assert_eq!(draft.pins, wanted.pins, "{}", wanted.mpn);
        assert_eq!(
            draft.package.family.page, wanted.package.family.page,
            "{} family page",
            wanted.mpn
        );
        assert_eq!(
            draft.package.pin_count.page, wanted.package.pin_count.page,
            "{} pin_count page",
            wanted.mpn
        );
        assert_eq!(
            draft.package.sides.page, wanted.package.sides.page,
            "{} sides page",
            wanted.mpn
        );
        for field in F::PACKAGE.into_iter().chain(F::LAND) {
            assert_eq!(
                draft.field(field).value,
                wanted.field(field).value,
                "{} {field:?}",
                wanted.mpn
            );
        }
        let open = check(&draft, &facts(&draft));
        assert!(
            open.iter().all(|i| i.level != IssueLevel::Block),
            "{} {open:?}",
            wanted.mpn
        );
        // An answer never counts as the person's own comparison.
        assert!(matches!(
            accept(&draft, &facts(&draft), &Review::default()),
            Err(AcceptError::NotReviewed(_))
        ));
    }
    Ok(())
}

#[test]
fn replay_fails_when_question_omits_page_cited_by_saved_reply() -> Outcome {
    let (json, pins, _) = REPLIES[0];
    let wanted = read(json)?;
    let pages = datasheet_pages(&wanted);
    let mut draft = blank(&wanted);
    let mut sent = question(Topic::Pins, &draft, &pages).pages;
    assert!(
        sent.contains(&4),
        "fixture pins must cite a page question selects"
    );
    sent.retain(|p| *p != 4);
    take_reply(Topic::Pins, pins, &sent, &mut draft).map_err(|e| e.to_string())?;
    assert_ne!(draft.pins, wanted.pins);
    assert!(draft.pins.iter().any(|p| p.page.is_none()));
    Ok(())
}

#[test]
fn a_value_from_a_page_that_was_not_sent_is_dropped() -> Outcome {
    let (json, pins, package) = REPLIES[0];
    let mut draft = blank(&read(json)?);
    take_reply(Topic::Pins, pins, &[9], &mut draft).map_err(|e| e.to_string())?;
    assert!(draft.pins.iter().all(|p| p.page.is_none()));
    let before = draft.clone();
    assert_eq!(
        take_reply(Topic::Package, package, &[9], &mut draft),
        Err(ReplyError::Empty)
    );
    assert_eq!(draft, before);
    Ok(())
}

const MIN_PINS_FORM: &str = r#"{"package": "SOT-23-5", "pins": [{"number": "1", "name": "OUT", "kind": "output", "unit": 1, "page": 4}]}"#;

const MIN_PACKAGE_FORM: &str =
    r#"{"label": "SOT-23-5", "package": {"body_x": {"nom": 1.6, "page": 40}}}"#;

const MIN_CIRCUIT_FORM: &str = r#"{"parts": [{"id": "bypass", "label": "Bypass", "kind": "capacitor", "from": "VS", "to": "GND",
 "value": "100e-9", "required": true, "page": 21, "quote": "bypass"}]}"#;

#[test]
fn empty_object_in_prose_before_filled_pins_form_is_read() -> Outcome {
    let mut draft = blank(&read(INA180)?);
    let reply = format!("Here is the form: {{}}\n{MIN_PINS_FORM}");
    take_reply(Topic::Pins, &reply, &[4], &mut draft).map_err(|e| e.to_string())?;
    assert_eq!(draft.pins[0].name, "OUT");
    Ok(())
}

#[test]
fn empty_object_in_prose_before_filled_package_form_is_read() -> Outcome {
    let mut draft = blank(&read(INA180)?);
    let reply = format!("{{}}\n{MIN_PACKAGE_FORM}");
    take_reply(Topic::Package, &reply, &[40], &mut draft).map_err(|e| e.to_string())?;
    assert!(draft.field(F::BodyX).value.is_some());
    Ok(())
}

#[test]
fn empty_object_in_prose_before_filled_circuit_form_is_read() -> Outcome {
    let wanted = read(INA180)?;
    let mut draft = wanted.clone();
    let reply = format!("{{}}\n{MIN_CIRCUIT_FORM}");
    take_reply(Topic::Circuit, &reply, &[21], &mut draft).map_err(|e| e.to_string())?;
    assert_eq!(draft.circuit.as_ref().ok_or("no circuit")?.parts.len(), 1);
    Ok(())
}

#[test]
fn fenced_example_object_before_real_form_reads_real_form() -> Outcome {
    let mut draft = blank(&read(INA180)?);
    let reply = format!(
        "Example:\n```json\n{{\"package\": \"SOT-23-5\"}}\n```\nAnswer:\n```json\n{MIN_PINS_FORM}\n```"
    );
    take_reply(Topic::Pins, &reply, &[4], &mut draft).map_err(|e| e.to_string())?;
    assert_eq!(draft.pins.len(), 1);
    assert_eq!(draft.pins[0].name, "OUT");
    Ok(())
}

#[test]
fn only_object_with_none_of_asked_values_leaves_draft_unchanged() -> Outcome {
    let wanted = read(INA180)?;
    let mut draft = wanted.clone();
    assert_eq!(
        take_reply(Topic::Pins, r#"{"package": "SOT-23-5"}"#, &[4], &mut draft),
        Err(ReplyError::Empty)
    );
    assert_eq!(draft, wanted);
    Ok(())
}

#[test]
fn valid_object_then_prose_with_braces_is_read() -> Outcome {
    let wanted = read(INA180)?;
    let mut draft = blank(&wanted);
    let reply = format!("{MIN_PINS_FORM}\nNote: keepout region {{x}} on page 4.");
    take_reply(Topic::Pins, &reply, &[4], &mut draft).map_err(|e| e.to_string())?;
    assert_eq!(draft.pins.len(), 1);
    assert_eq!(draft.pins[0].name, "OUT");
    Ok(())
}

#[test]
fn prose_with_braces_before_valid_object_is_read() -> Outcome {
    valid_json_form_surrounded_by_prose_with_braces_still_reads()
}

#[test]
fn valid_json_form_surrounded_by_prose_with_braces_still_reads() -> Outcome {
    let wanted = read(INA180)?;
    let mut draft = blank(&wanted);
    let reply = format!("Symbols like {{A}} and }}junk{{\n{MIN_PINS_FORM}");
    take_reply(Topic::Pins, &reply, &[4], &mut draft).map_err(|e| e.to_string())?;
    assert_eq!(draft.pins[0].number, "1");
    Ok(())
}

#[test]
fn prose_braces_on_both_sides_of_a_valid_form_still_allow_read() -> Outcome {
    let wanted = read(INA180)?;
    let mut draft = blank(&wanted);
    let reply = format!("Use {{ to open.\n{MIN_PINS_FORM}\nand }} to close.");
    take_reply(Topic::Pins, &reply, &[4], &mut draft).map_err(|e| e.to_string())?;
    assert_eq!(draft.pins.len(), 1);
    assert_eq!(draft.pins[0].name, "OUT");
    Ok(())
}

#[test]
fn braces_in_prose_before_and_after_a_valid_form_still_allow_read() -> Outcome {
    let wanted = read(INA180)?;
    let mut draft = blank(&wanted);
    let reply = format!(
        "Symbols like {{A}} and }}junk{{\n{MIN_PINS_FORM}\nNote: keepout region {{x}} on page 4."
    );
    take_reply(Topic::Pins, &reply, &[4], &mut draft).map_err(|e| e.to_string())?;
    assert_eq!(draft.pins.len(), 1);
    assert_eq!(draft.pins[0].name, "OUT");
    Ok(())
}

const TRAILING_COMMA_PINS: &str = r#"{"package": "SOT-23-5", "pins": [{"number": "1", "name": "OUT", "kind": "output", "unit": 1, "page": 4},]}"#;

#[test]
fn a_trailing_comma_with_nested_objects_returns_not_a_form() -> Outcome {
    let wanted = read(INA180)?;
    let mut draft = wanted.clone();
    assert_eq!(
        take_reply(Topic::Pins, TRAILING_COMMA_PINS, &[4], &mut draft),
        Err(ReplyError::NotAForm)
    );
    assert_eq!(draft, wanted);
    Ok(())
}

const CUT_OFF_AFTER_INNER: &str = r#"{"package": "SOT-23-5", "pins": [{"number": "1", "name": "OUT", "kind": "output", "unit": 1, "page": 4}]"#;

#[test]
fn a_form_cut_off_after_a_complete_inner_object_returns_not_a_form() -> Outcome {
    let wanted = read(INA180)?;
    let mut draft = wanted.clone();
    assert_eq!(
        take_reply(Topic::Pins, CUT_OFF_AFTER_INNER, &[4], &mut draft),
        Err(ReplyError::NotAForm)
    );
    assert_eq!(draft, wanted);
    Ok(())
}

#[test]
fn prose_with_inch_mark_before_valid_object_is_read() -> Outcome {
    let wanted = read(INA180)?;
    let mut draft = blank(&wanted);
    let reply = format!(r#"The body is 0.15" wide. {MIN_PINS_FORM}"#);
    take_reply(Topic::Pins, &reply, &[4], &mut draft).map_err(|e| e.to_string())?;
    assert_eq!(draft.pins.len(), 1);
    assert_eq!(draft.pins[0].name, "OUT");
    Ok(())
}

#[test]
fn prose_with_stray_brace_and_inch_mark_before_valid_object_is_read() -> Outcome {
    let wanted = read(INA180)?;
    let mut draft = blank(&wanted);
    let reply = format!(r#"{{ 5" wide {MIN_PINS_FORM}"#);
    take_reply(Topic::Pins, &reply, &[4], &mut draft).map_err(|e| e.to_string())?;
    assert_eq!(draft.pins.len(), 1);
    assert_eq!(draft.pins[0].name, "OUT");
    Ok(())
}

fn unmatched_braces_near_limit_parse_time() -> Result<std::time::Duration, String> {
    let wanted = read(INA180)?;
    let mut draft = wanted.clone();
    let reply = "{".repeat(256 * 1024);
    let start = pcbcraft_clock::instant_now();
    let result = take_reply(Topic::Pins, &reply, &[4], &mut draft);
    let elapsed = start.elapsed();
    if result != Err(ReplyError::NotAForm) {
        return Err(format!("expected NotAForm, got {result:?}"));
    }
    if draft != wanted {
        return Err("draft changed on unmatched reply".to_owned());
    }
    Ok(elapsed)
}

#[test]
fn unmatched_braces_near_256_kib_finishes_quickly_with_error() -> Outcome {
    let elapsed = unmatched_braces_near_limit_parse_time()?;
    assert!(
        elapsed.as_secs() < 2,
        "parse took {elapsed:?}; quadratic scanning would take many seconds"
    );
    Ok(())
}

#[test]
fn json_object_in_work_bounded_linear_scan_or_fixed_attempt_cap() -> Outcome {
    let elapsed = unmatched_braces_near_limit_parse_time()?;
    assert!(
        elapsed.as_millis() < 1500,
        "parse took {elapsed:?}; work must stay linear in reply length"
    );
    Ok(())
}

#[test]
fn object_inside_code_fence_is_still_read() -> Outcome {
    let pins = include_str!("../../fixtures/part_draft/replies/ina180a1-pins.txt");
    let mut draft = blank(&read(INA180)?);
    take_reply(Topic::Pins, pins, &[4], &mut draft).map_err(|e| e.to_string())?;
    assert_eq!(draft.pins.len(), 5);
    Ok(())
}

#[test]
fn answer_with_no_valid_object_is_refused_and_draft_unchanged() -> Outcome {
    let wanted = read(INA180)?;
    let mut draft = wanted.clone();
    let bad = "Set {{foo}} then }} broken {{ and no object";
    assert!(take_reply(Topic::Pins, bad, &[4], &mut draft).is_err());
    assert_eq!(draft, wanted);
    Ok(())
}

#[test]
fn reply_size_limit_still_applies() -> Outcome {
    let wanted = read(INA180)?;
    let mut draft = wanted.clone();
    let long = "x".repeat(256 * 1024 + 1);
    assert_eq!(
        take_reply(Topic::Pins, &long, &[4], &mut draft),
        Err(ReplyError::TooLong)
    );
    assert_eq!(draft, wanted);
    Ok(())
}

#[test]
fn an_answer_that_is_no_form_changes_nothing() -> Outcome {
    let wanted = read(INA180)?;
    let mut draft = wanted.clone();
    let long = "x".repeat(300 * 1024);
    for bad in [
        "",
        "I could not find it.",
        "{\"pins\": [{\"number\": \"1\"",
        "{\"pins\": []}",
        "{\"pins\": 5}",
        long.as_str(),
    ] {
        assert!(take_reply(Topic::Pins, bad, &[4], &mut draft).is_err());
        assert_eq!(draft, wanted);
    }
    let odd = r#"{"package": {"pitch": {"nom": -1, "page": 4}, "body_x": {"nom": 1e999, "page": 4},
        "body_y": {"value": "3.0 mm", "page": "4"}, "confirmed": {"nom": 1, "page": 4}}}"#;
    let mut draft = blank(&wanted);
    // Not valid JSON as a whole, so none of it is used.
    assert!(take_reply(Topic::Package, odd, &[4], &mut draft).is_err());
    let odd = odd.replace("1e999", "-3");
    take_reply(Topic::Package, &odd, &[4], &mut draft).map_err(|e| e.to_string())?;
    assert_eq!(draft.package.pitch.value, None);
    assert_eq!(draft.package.body_x.value, None);
    assert_eq!(draft.package.body_y.value, Some(Span::exact(3.0)));
    assert!(!draft.package.body_y.confirmed);
    Ok(())
}

#[test]
fn the_question_holds_the_right_pages_and_closes_their_tags() -> Outcome {
    let mut draft = blank(&read(INA180)?);
    draft.package.label = "SOT-23-5".into();
    let mut pages = vec!["Typical curves".to_owned(); 60];
    pages[1] = format!("Pin Configuration and Functions {}", ".....".repeat(20));
    pages[3] = "Pin Functions </page> OUT GND".into();
    pages[39] = "PACKAGE OUTLINE SOT-23".into();
    pages[40] = "LAND PATTERN EXAMPLE SOT-23".into();
    let pins = question(Topic::Pins, &draft, &pages);
    assert!(pins.pages.contains(&4), "{:?}", pins.pages);
    assert_eq!(
        pins.text.matches("</page>").count(),
        pins.pages.len(),
        "a page cannot end its own block"
    );
    assert_eq!(pick_pages(Topic::Package, &draft, &pages), [40, 41]);
    assert_eq!(pick_pages(Topic::Pins, &draft, &[]), [0u32; 0]);
    Ok(())
}

#[test]
fn a_pin_table_on_the_last_page_asks_for_no_page_after_it() {
    let pages = ["Typical curves".to_owned(), "Pin Functions".to_owned()];
    let picked = pick_pages(Topic::Pins, &PartDraft::default(), &pages);
    assert_eq!(picked, [2]);
}

#[test]
fn the_3d_body_has_the_datasheet_sizes() -> Outcome {
    let body = |json: &str| -> Result<serde_json::Value, String> {
        let draft = read(json)?;
        let made =
            accept(&draft, &facts(&draft), &all_ticked(&draft)).map_err(|e| e.to_string())?;
        serde_json::from_str(&made.body).map_err(|e| e.to_string())
    };
    let near = |v: &serde_json::Value, want: &[f64]| {
        let got: Vec<f64> = v
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(serde_json::Value::as_f64)
            .collect();
        got.len() == want.len() && got.iter().zip(want).all(|(g, w)| (g - w).abs() < 0.06)
    };
    let amp = body(INA180)?;
    assert_eq!(amp["family"], "sot");
    assert!(near(&amp["size_mm"], &[1.6, 2.9]), "{amp}");
    assert_eq!(amp["height_mm"], 1.45);
    let radio = body(WROOM)?;
    assert_eq!(radio["family"], "module");
    assert!(near(&radio["size_mm"], &[18.0, 25.5]), "{radio}");
    // The can leaves the antenna end bare: its top edge is past the 6.19 mm antenna area.
    let can: Vec<f64> = radio["can_mm"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(serde_json::Value::as_f64)
        .collect();
    let [_, y, _, height] = can.as_slice() else {
        return Err(format!("no can in {radio}"));
    };
    assert!(y - height / 2.0 + 25.5 / 2.0 >= 6.18, "{radio}");
    assert!(y + height / 2.0 < 25.5 / 2.0, "{radio}");
    Ok(())
}

fn accepted_heights(draft: &PartDraft) -> Result<(f64, f64), String> {
    let made = accept(draft, &facts(draft), &all_ticked(draft)).map_err(|e| e.to_string())?;
    let body: serde_json::Value = serde_json::from_str(&made.body).map_err(|e| e.to_string())?;
    let record = made.part.package_key.height_mm;
    let body_mm = body["height_mm"]
        .as_f64()
        .ok_or_else(|| format!("no body height in {body}"))?;
    Ok((record, body_mm))
}

#[test]
fn accept_uses_maximum_height_in_part_record_and_body_when_max_exceeds_typical() -> Outcome {
    let draft = read(INA180)?;
    let (record, body) = accepted_heights(&draft)?;
    assert_eq!(record, 1.45);
    assert_eq!(body, 1.45);
    assert_eq!(record, body);
    Ok(())
}

#[test]
fn accept_uses_single_height_in_part_record_and_body_when_only_one_is_given() -> Outcome {
    let mut draft = read(INA180)?;
    draft.package.height.value = Some(Span::exact(2.1));
    let (record, body) = accepted_heights(&draft)?;
    assert_eq!(record, 2.1);
    assert_eq!(body, 2.1);
    assert_eq!(record, body);
    Ok(())
}

#[test]
fn accept_checks_part_record_height_and_body_height_for_typical_and_maximum_draft() -> Outcome {
    let mut draft = read(INA180)?;
    draft.package.height.value = Some(Span {
        min: Some(1.0),
        nom: Some(1.5),
        max: Some(2.0),
    });
    let (record, body) = accepted_heights(&draft)?;
    assert_eq!(record, 2.0);
    assert_eq!(body, 2.0);
    assert_eq!(record, body);
    Ok(())
}

#[test]
fn a_written_circuit_answer_is_checked_against_its_pages() -> Outcome {
    for (json, circuit, parts) in [
        (
            INA180,
            include_str!("../../fixtures/part_draft/ina180a1-circuit.json"),
            4,
        ),
        (
            WROOM,
            include_str!("../../fixtures/part_draft/esp32-wroom-32e-circuit.json"),
            3,
        ),
    ] {
        let mut draft = read(json)?;
        let without = facts(&draft);
        let every: Vec<u32> = (1..=draft.sheet.pages).collect();
        take_reply(Topic::Circuit, circuit, &every, &mut draft).map_err(|e| e.to_string())?;
        let held = draft.circuit.clone().ok_or("no circuit")?;
        assert_eq!(held.parts.len(), parts);
        assert_eq!(draft.circuit_left_out, 0);
        assert!(blocks(&draft, &facts(&draft)).is_empty(), "{}", draft.mpn);
        assert!(blocks(&draft, &without).contains(&"not_on_page"));
        let made =
            accept(&draft, &facts(&draft), &all_ticked(&draft)).map_err(|e| e.to_string())?;
        assert_eq!(made.part.circuit, Some(held));
        // Changing the circuit takes back its own tick only.
        let review = all_ticked(&draft);
        if let Some(circuit) = &mut draft.circuit {
            circuit.parts[0].required = !circuit.parts[0].required;
        }
        assert!(matches!(
            accept(&draft, &facts(&draft), &review),
            Err(AcceptError::NotReviewed(open)) if open == [Section::Circuit]
        ));
    }
    Ok(())
}

#[test]
fn circuit_rows_without_a_sent_page_are_left_out_and_said() -> Outcome {
    let mut draft = read(INA180)?;
    let reply = r##"{"name": "x", "inputs": [],
        "parts": [
          {"id": "good", "label": "Good", "kind": "capacitor", "from": "VS", "to": "GND",
           "value": "1e-7", "required": true, "page": 21, "quote": "words"},
          {"id": "far", "label": "Far", "kind": "capacitor", "from": "VS", "to": "GND",
           "value": "1e-7", "required": true, "page": 33, "quote": "words"},
          {"id": "odd", "label": "Odd", "kind": "relay", "page": 21}],
        "layout": [{"rule": "near", "part": "far", "pin": "VS", "max_mm": 5, "page": 21}]}"##;
    take_reply(Topic::Circuit, reply, &[21], &mut draft).map_err(|e| e.to_string())?;
    let circuit = draft.circuit.as_ref().ok_or("no circuit")?;
    assert_eq!((circuit.parts.len(), circuit.layout.len()), (1, 0));
    assert_eq!(draft.circuit_left_out, 3);
    let codes: Vec<_> = check(&draft, &facts(&draft))
        .iter()
        .map(|i| i.code)
        .collect();
    assert!(codes.contains(&"circuit_rows"), "{codes:?}");
    // A wrong pin name stops the save.
    if let Some(circuit) = &mut draft.circuit {
        circuit.parts[0].from = "VDD".into();
    }
    assert!(blocks(&draft, &facts(&draft)).contains(&"circuit_pin"));
    // Nothing around the part is a full answer too.
    let nothing = r#"{"parts": []}"#;
    take_reply(Topic::Circuit, nothing, &[21], &mut draft).map_err(|e| e.to_string())?;
    assert_eq!(draft.circuit, None);
    Ok(())
}
