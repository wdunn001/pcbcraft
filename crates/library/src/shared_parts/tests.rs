use super::*;
use crate::part_draft::tests::{all_ticked, facts};
use crate::part_draft::{PartDraft, accept};
use std::collections::BTreeMap;
use std::sync::Mutex;

type Outcome = Result<(), String>;

const SYMBOL: &str = include_str!("../../fixtures/shared_parts/opa1.kicad_sym");
const FOOTPRINT: &str = include_str!("../../fixtures/shared_parts/sot-23-5.kicad_mod");
const RECORD: &str = include_str!("../../fixtures/shared_parts/part.json");

/// A host that answers from a table and counts what it was asked.
#[derive(Default)]
struct Host {
    files: BTreeMap<String, String>,
    asked: Mutex<Vec<String>>,
}

/// Contract: crates/library/src/open_library.rs
impl Fetcher for Host {
    fn get(&self, url: &str) -> Result<Vec<u8>, FetchError> {
        if let Ok(mut asked) = self.asked.lock() {
            asked.push(url.to_owned());
        }
        match self.files.get(url) {
            Some(text) => Ok(text.clone().into_bytes()),
            None => Err(FetchError::NotFound),
        }
    }
}

const RAW: &str = "https://raw.githubusercontent.com/someone/parts/main";

fn row(number: &str, state: &str) -> Value {
    serde_json::json!({
        "manufacturer": "Sample Maker", "part_number": number, "aliases": [format!("{number}-REEL")],
        "class": "ic", "packages": ["SOT-23-5 (DBV)", "SOT-23-5"], "pins": 5, "state": state,
        "path": format!("parts/sample-maker/{}", number.to_lowercase()),
        "symbol": "opa1.kicad_sym", "footprint": "sot-23-5.kicad_mod", "sha256": format!("{number}{state}"),
    })
}

fn host(rows: &[Value]) -> Host {
    let mut host = Host::default();
    host.files.insert(
        format!("{RAW}/index.json"),
        serde_json::json!({"version": 1, "parts": rows}).to_string(),
    );
    for row in rows {
        let (folder, number) = (words(&row["path"]), words(&row["part_number"]));
        let record = RECORD.replace("SM-OPA1", &number);
        for (name, text) in [
            ("part.json", record.as_str()),
            ("opa1.kicad_sym", SYMBOL),
            ("sot-23-5.kicad_mod", FOOTPRINT),
        ] {
            host.files
                .insert(format!("{RAW}/{folder}/{name}"), text.to_owned());
        }
    }
    host
}

fn with<T>(
    host: &Host,
    cache: &CadCache,
    now: u64,
    ask: impl FnOnce(&SharedLibrary) -> Result<T, FetchError>,
) -> Result<T, String> {
    let repository = Repository::parse("https://github.com/someone/parts").ok_or("address")?;
    ask(&SharedLibrary {
        repository: &repository,
        fetcher: host,
        cache,
        now,
    })
    .map_err(|e| format!("{e:?}"))
}

#[test]
fn a_part_is_found_by_number_alias_and_package() -> Outcome {
    let (host, cache) = (
        host(&[row("SM-OPA1", "generated"), row("SM-OPA2", "checked")]),
        CadCache::in_memory(),
    );
    let found = |mpn: &str| with(&host, &cache, 10, |l| l.find("Sample", mpn));
    let part = found("sm-opa1-reel")?.ok_or("not found by alias")?;
    assert_eq!(part.made.part.mpn, "SM-OPA1");
    assert_eq!(part.state, ReviewState::Generated);
    assert_eq!(part.made.footprint.pads.len(), 5);
    assert!(found("SM-OPA3")?.is_none());
    assert!(found("")?.is_none());
    let before = host.asked.lock().map_err(|e| e.to_string())?.len();
    found("SM-OPA1")?;
    assert_eq!(
        host.asked.lock().map_err(|e| e.to_string())?.len(),
        before,
        "a part that was read once is not asked for again"
    );
    let fits = with(&host, &cache, 10, |l| l.find_package("sot23-5"))?.ok_or("no package")?;
    assert_eq!(fits.made.part.mpn, "SM-OPA2", "a checked part comes first");
    Ok(())
}

#[test]
fn a_saved_index_answers_when_the_repository_does_not() -> Outcome {
    let cache = CadCache::in_memory();
    let full = host(&[row("SM-OPA1", "generated")]);
    with(&full, &cache, 10, |l| l.find("", "SM-OPA1"))?;
    let gone = Host::default();
    let later = 10 + 30 * LISTING_TTL_SECS;
    assert!(with(&gone, &cache, later, |l| l.find("", "SM-OPA1"))?.is_some());
    assert!(with(&gone, &CadCache::in_memory(), 10, |l| l.index()).is_err());
    Ok(())
}

#[test]
fn what_must_be_added_is_kept_apart_from_what_is_inside() -> Outcome {
    let part = SharedPart::read(RECORD, SYMBOL, FOOTPRINT)?;
    let roles: Vec<(&str, bool)> = part
        .positions
        .iter()
        .map(|p| (p.role.as_str(), p.required))
        .collect();
    assert_eq!(roles, [("current shunt", true), ("output filter", false)]);
    assert_eq!(part.inside, ["2 x amplifier"]);
    let kinds: Vec<&str> = part
        .made
        .part
        .requirements
        .iter()
        .map(|r| r.kind.as_str())
        .collect();
    assert_eq!(kinds, ["current shunt", "output filter"]);
    assert_eq!(
        part.made.part.requirements[0].detail,
        "0.01 ohm, 1 W at IN+ and IN-: the amplifier measures the voltage across it (datasheet page 21)"
    );
    assert_eq!(
        part.made.part.layout_notes,
        ["Route each sense line to its own shunt pad. (datasheet page 27)"]
    );
    let body: Value = serde_json::from_str(&part.made.body).map_err(|e| e.to_string())?;
    assert_eq!(body["size_mm"], serde_json::json!([1.6, 2.9]));
    // The older list of parts, with pins by number, reads the same way.
    let mut older: Value = serde_json::from_str(RECORD).map_err(|e| e.to_string())?;
    older["structure"] = Value::Null;
    older["design"] = serde_json::json!({
        "required_parts": [{"role": "bypass", "value": "100 nF", "pins": [5, 2], "page": 21}],
        "rules": ["Keep it close."],
    });
    let part = SharedPart::read(&older.to_string(), SYMBOL, FOOTPRINT)?;
    assert_eq!(part.positions[0].pins, ["VS", "GND"]);
    assert_eq!(part.made.part.layout_notes, ["Keep it close."]);
    Ok(())
}

#[test]
fn typical_record_height_becomes_body_max_when_a_shared_part_is_read() -> Outcome {
    let mut record: Value = serde_json::from_str(RECORD).map_err(|e| e.to_string())?;
    record["package"]["body"]["height"] = serde_json::json!(1.0);
    record["model_3d"]["height"] = serde_json::json!(1.45);
    let part = SharedPart::read(&record.to_string(), SYMBOL, FOOTPRINT)?;
    assert_eq!(part.made.part.package_key.height_mm, 1.45);
    let body: Value = serde_json::from_str(&part.made.body).map_err(|e| e.to_string())?;
    assert_eq!(body["height_mm"], 1.45);
    Ok(())
}

#[test]
fn a_part_that_does_not_hold_together_is_refused() -> Outcome {
    let fewer = FOOTPRINT.replace("(pad \"5\"", "(pad \"4\"");
    assert!(SharedPart::read(RECORD, SYMBOL, &fewer).is_err());
    let nameless = RECORD.replace("SM-OPA1", "");
    assert!(SharedPart::read(&nameless, SYMBOL, FOOTPRINT).is_err());
    assert!(SharedPart::read("[]", SYMBOL, FOOTPRINT).is_err());
    let cache = CadCache::in_memory();
    for (key, wrong) in [
        ("path", "../elsewhere"),
        ("path", "parts/../../x"),
        ("symbol", "../../a.kicad_sym"),
        ("footprint", "https://example.invalid/x"),
        ("part_number", "SM-OTHER"),
    ] {
        let mut bad = row("SM-OPA1", "generated");
        let mut table = host(std::slice::from_ref(&bad));
        bad[key] = wrong.into();
        table.files.insert(
            format!("{RAW}/index.json"),
            serde_json::json!({"version": 1, "parts": [bad]}).to_string(),
        );
        let answer = with(&table, &CadCache::in_memory(), 10, |l| {
            l.find_package("SOT-23-5")
        });
        assert!(answer.is_err(), "{key} {wrong}");
    }
    let mut newer = host(&[]);
    newer.files.insert(
        format!("{RAW}/index.json"),
        r#"{"version":2,"parts":[]}"#.into(),
    );
    assert!(with(&newer, &cache, 10, |l| l.index()).is_err());
    Ok(())
}

#[test]
fn addresses_name_a_repository_on_a_known_host() {
    for (typed, url) in [
        (
            "https://github.com/someone/parts",
            "https://raw.githubusercontent.com/someone/parts/main/index.json",
        ),
        (
            " https://github.com/someone/parts.git/ ",
            "https://raw.githubusercontent.com/someone/parts/main/index.json",
        ),
        (
            "https://github.com/someone/parts/tree/next",
            "https://raw.githubusercontent.com/someone/parts/next/index.json",
        ),
        (
            "https://gitlab.com/group/sub/parts/-/tree/next",
            "https://gitlab.com/api/v4/projects/group%2Fsub%2Fparts/repository/files/index.json/raw?ref=next",
        ),
    ] {
        let read = Repository::parse(typed);
        assert_eq!(
            read.as_ref().map(|r| r.file_url("index.json")).as_deref(),
            Some(url)
        );
        assert_eq!(
            read.as_ref().and_then(|r| Repository::parse(&r.address())),
            read,
            "the kept address reads back"
        );
    }
    for wrong in [
        "",
        "http://github.com/a/b",
        "https://github.com/a",
        "https://github.com/a/b/c",
        "https://github.com/a/..",
        "https://github.com/a/b?x=1",
        "https://github.com.example.invalid/a/b",
        "https://user@github.com/a/b",
    ] {
        assert_eq!(Repository::parse(wrong), None, "{wrong}");
    }
}

#[test]
fn a_part_made_here_is_written_the_way_it_is_read() -> Outcome {
    let draft: PartDraft =
        serde_json::from_str(include_str!("../../fixtures/part_draft/ina180a1.json"))
            .map_err(|e| e.to_string())?;
    let made = accept(&draft, &facts(&draft), &all_ticked(&draft)).map_err(|e| e.to_string())?;
    let files = share(
        &made,
        &draft,
        SYMBOL.to_owned(),
        FOOTPRINT.to_owned(),
        &["SOT-23-5".to_owned()],
    )?;
    let names: Vec<&str> = files.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names[0], "parts/texas-instruments/ina180a1idbvr/part.json");
    assert_eq!(
        names[1],
        "parts/texas-instruments/ina180a1idbvr/ina180a1idbvr.kicad_sym"
    );
    let record: Value = serde_json::from_str(&files[0].1).map_err(|e| e.to_string())?;
    assert_eq!(record["state"], "generated");
    assert_eq!(record["package"]["body"]["length"], 2.9);
    assert_eq!(record["package"]["exposed_pad"], false);
    assert_eq!(record["source"]["pages"]["pinout"], serde_json::json!([4]));
    assert_eq!(record["model_3d"]["type"], "sot");
    let mut offline = draft;
    offline.sheet.url = "ina180.pdf".into();
    assert!(share(&made, &offline, SYMBOL.into(), FOOTPRINT.into(), &[]).is_err());
    Ok(())
}

#[test]
fn only_a_plain_size_becomes_a_part_to_place() -> Outcome {
    let mut record: Value = serde_json::from_str(RECORD).map_err(|e| e.to_string())?;
    let position = |id: &str, class: &str, value: &str, pins: [&str; 2], quantity: u64| {
        serde_json::json!({"id": id, "role": id, "quantity": quantity, "required": true,
            "requirement": {"class": class}, "pins": pins, "value": value, "page": 21})
    };
    record["structure"]["positions"] = serde_json::json!([
        position(
            "shunt",
            "resistor.shunt",
            "full scale / current",
            ["IN+", "IN-"],
            1
        ),
        position("Bypass 1", "capacitor", "100 nF", ["VS", "GND"], 2),
        position("range", "capacitor", "4.7 to 47 uF", ["VS", "GND"], 1),
        position("pair", "resistor", "10", ["IN+", "IN-"], 2),
        position("lost", "resistor", "10k", ["NOWHERE", "GND"], 1),
        position("crystal", "crystal", "25 MHz", ["VS", "GND"], 1),
    ]);
    let read = |record: &Value| SharedPart::read(&record.to_string(), SYMBOL, FOOTPRINT);
    let part = read(&record)?;
    assert_eq!(part.positions.len(), 6, "the rest stays readable");
    let circuit = part.made.part.circuit.ok_or("no circuit")?;
    let ids: Vec<&str> = circuit.parts.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, ["shunt", "bypass_1", "bypass_1_2"]);
    let typed = [("i_max", 10.0), ("p_max", 0.5), ("out_max", 3.0)]
        .map(|(id, value)| (id.to_owned(), value))
        .into();
    let shunt = &circuit.sizes(&typed)?[0];
    // 0.5 W at 10 A allows 5 milliohm; a gain of 20 would allow 15.
    assert!((shunt.value - 0.005).abs() < 1e-9);
    assert!(shunt.power.is_some_and(|p| (p - 0.5).abs() < 1e-9));
    assert_eq!(circuit.layout.len(), 1, "the sense rule holds the shunt");
    record["characteristics"] = Value::Null;
    let part = read(&record)?;
    let without_gain = part.made.part.circuit.ok_or("no circuit")?;
    assert!(
        without_gain.parts.iter().all(|p| p.id != "shunt"),
        "no gain, no formula, no guess"
    );
    Ok(())
}
