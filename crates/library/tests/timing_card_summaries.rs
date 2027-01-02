//! Library timing card summaries must match generator frequency limits (issue #1897).

use pcbcraft_library::{
    CrystalPinout, OscillatorPinout, TIMING_FREQUENCY_MAX_HZ, TIMING_FREQUENCY_MIN_HZ, TimingKind,
    TimingPackage, generate_timing_part,
};

const EN: &str = include_str!("../../text/strings/en.json");
const DE: &str = include_str!("../../text/strings/de.txt");
const ES: &str = include_str!("../../text/strings/es.txt");
const FR: &str = include_str!("../../text/strings/fr.txt");
const JA: &str = include_str!("../../text/strings/ja.txt");
const PT_BR: &str = include_str!("../../text/strings/pt-BR.txt");

const TIMING_SUMMARY_KEYS: [&str; 2] = [
    "library.dock.timing.crystal.summary",
    "library.dock.timing.osc.summary",
];

type TimingSummaryLoader = fn(&str, &str) -> Result<String, String>;

fn english_timing_summary(key: &str) -> Result<String, String> {
    json_timing_summary(EN, key)
}

fn json_timing_summary(blob: &str, key: &str) -> Result<String, String> {
    let catalog: serde_json::Value =
        serde_json::from_str(blob).map_err(|e| format!("JSON catalog must parse: {e}"))?;
    catalog
        .get(key)
        .and_then(|v| v.as_str())
        .map(str::to_owned)
        .ok_or_else(|| format!("catalog must define {key}"))
}

fn txt_timing_summary(blob: &str, key: &str) -> Result<String, String> {
    for line in blob.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((found, value)) = line.split_once('=') else {
            continue;
        };
        if found.trim() == key {
            return Ok(value.trim().to_string());
        }
    }
    Err(format!("catalog must define {key}"))
}

fn timing_frequency_labels() -> (String, String) {
    let min_khz = (TIMING_FREQUENCY_MIN_HZ / 1_000.0).round() as u64;
    let max_mhz = (TIMING_FREQUENCY_MAX_HZ / 1_000_000.0).round() as u64;
    (format!("{min_khz} kHz"), format!("{max_mhz} MHz"))
}

fn summary_includes_frequency_band(
    summary: &str,
    joiner: &str,
    min_label: &str,
    max_label: &str,
) -> Result<(), String> {
    let band = format!("{min_label} {joiner} {max_label}");
    if summary.contains(&band) {
        Ok(())
    } else {
        Err(format!(
            "summary must include the frequency band `{band}`, got: {summary}"
        ))
    }
}

fn shipped_timing_summary_catalogs() -> [(&'static str, TimingSummaryLoader); 6] {
    [
        ("en.json", json_timing_summary),
        ("de.txt", txt_timing_summary),
        ("es.txt", txt_timing_summary),
        ("fr.txt", txt_timing_summary),
        ("ja.txt", txt_timing_summary),
        ("pt-BR.txt", txt_timing_summary),
    ]
}

fn shipped_timing_summary_blob(name: &str) -> &'static str {
    match name {
        "en.json" => EN,
        "de.txt" => DE,
        "es.txt" => ES,
        "fr.txt" => FR,
        "ja.txt" => JA,
        "pt-BR.txt" => PT_BR,
        _ => "",
    }
}

fn frequency_band_joiner(catalog_name: &str) -> &'static str {
    match catalog_name {
        "en.json" | "ja.txt" => "to",
        "de.txt" => "bis",
        "es.txt" | "pt-BR.txt" => "a",
        "fr.txt" => "à",
        _ => "to",
    }
}

#[test]
fn crystal_and_osc_summaries_checked_in_every_shipped_language() -> Result<(), String> {
    let (min_label, max_label) = timing_frequency_labels();
    for (catalog_name, load) in shipped_timing_summary_catalogs() {
        let blob = shipped_timing_summary_blob(catalog_name);
        let joiner = frequency_band_joiner(catalog_name);
        for key in TIMING_SUMMARY_KEYS {
            let summary = load(blob, key).map_err(|e| format!("{catalog_name}: {e}"))?;
            summary_includes_frequency_band(&summary, joiner, &min_label, &max_label)
                .map_err(|e| format!("{catalog_name} {key}: {e}"))?;
        }
    }
    Ok(())
}

#[test]
fn each_summary_includes_min_and_max_from_constants_with_locale_joiner() -> Result<(), String> {
    let (min_label, max_label) = timing_frequency_labels();
    for (joiner, sample) in [
        ("to", "part, 32 kHz to 200 MHz, end"),
        ("bis", "Teil, 32 kHz bis 200 MHz, Ende"),
        ("a", "pieza, 32 kHz a 200 MHz, fin"),
        ("à", "pièce, 32 kHz à 200 MHz, fin"),
    ] {
        summary_includes_frequency_band(sample, joiner, &min_label, &max_label)?;
    }
    Ok(())
}

#[test]
fn wrong_maximum_in_any_translated_summary_fails() {
    let (min_label, max_label) = timing_frequency_labels();
    let wrong = format!("Crystal, 3225 to HC-49, {min_label} to 100 MHz, generic part");
    assert!(
        summary_includes_frequency_band(&wrong, "to", &min_label, &max_label)
            .is_err_and(|err| err.contains(&max_label)),
        "a translated summary with the wrong maximum must fail and name the expected maximum ({max_label})"
    );
}

#[test]
fn timing_card_summaries_agree_with_the_generator_frequency_limits() -> Result<(), String> {
    let (min_label, max_label) = timing_frequency_labels();
    let band = format!("{min_label} to {max_label}");
    for key in TIMING_SUMMARY_KEYS {
        let summary = english_timing_summary(key)?;
        assert!(
            summary.contains(&band),
            "the English summary for {key} must mention {band}, got: {summary}"
        );
    }
    generate_timing_part(
        TimingKind::Crystal,
        TIMING_FREQUENCY_MAX_HZ,
        TimingPackage::Chip3225,
        "18 pF",
        "",
        CrystalPinout::CaseOn13,
        OscillatorPinout::VddOnPin1,
    )?;
    generate_timing_part(
        TimingKind::Oscillator,
        TIMING_FREQUENCY_MAX_HZ,
        TimingPackage::Chip3225,
        "",
        "3.3 V",
        CrystalPinout::CaseOn13,
        OscillatorPinout::VddOnPin1,
    )?;
    Ok(())
}
