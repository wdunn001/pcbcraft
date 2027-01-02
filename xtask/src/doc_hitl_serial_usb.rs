//! Content checks for docs/adr-0002-hitl-serial-usb.md.
//!
//! # Rules
//! - Checks are pure over file text; `check` is the only place that reads the repo root.
//!
//! # Dependencies
//! - docs/adr-0002-hitl-serial-usb.md
//! - docs/doc-standard.md
//!
//! # Do not
//! - Call the network from CI; match on fixed substrings from the decision record.
use std::path::Path;

const ADR: &str = "docs/adr-0002-hitl-serial-usb.md";

/// Validates the hardware in the loop serial and USB ADR against the SIM-7-01 acceptance list.
pub fn check(root: &Path) -> Result<(), String> {
    let text = read(root, ADR)?;
    let errors = check_text(&text);
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}

fn read(root: &Path, rel: &str) -> Result<String, String> {
    std::fs::read_to_string(root.join(rel)).map_err(|e| format!("{rel}: {e}"))
}

fn status_line(text: &str) -> Option<&str> {
    text.lines()
        .find(|line| line.trim_start().starts_with("Status:"))
}

/// Lowercases and collapses separators so retired phrase guards ignore case, line breaks,
/// blockquote markers, and hyphens written as word breaks.
fn fold_for_retired_phrase(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut prev_space = false;
    for ch in text.chars() {
        let separator = ch.is_whitespace() || ch == '>' || ch == '-';
        if separator {
            if !prev_space && !out.is_empty() {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.extend(ch.to_lowercase());
            prev_space = false;
        }
    }
    out
}

fn check_text(text: &str) -> Vec<String> {
    let folded = fold_for_retired_phrase(text);
    let mut errors = Vec::new();
    let need = |errors: &mut Vec<String>, ok: bool, msg: &str| {
        if !ok {
            errors.push(format!("{ADR}: {msg}"));
        }
    };
    let status_pins = status_line(text).is_some_and(|line| {
        line.contains("Part of #469")
            && line.contains("SIM-7-01")
            && line.contains("Depends on: #562")
    });
    need(
        &mut errors,
        status_pins,
        "expected status line to tie SIM-7-01 to epic #469 and dependency #562",
    );
    need(
        &mut errors,
        text.contains("Version one adds one native dependency"),
        "expected version one native dependency statement",
    );
    need(
        &mut errors,
        !folded.contains("first release ships native only"),
        "must not use retired first-release-native-only wording",
    );
    need(
        &mut errors,
        !folded.contains("browser when apis land"),
        "must not use retired browser-when-APIs-land wording",
    );
    need(
        &mut errors,
        text.contains("SerialPort") && text.contains("UsbDevice"),
        "expected trait names SerialPort and UsbDevice",
    );
    need(
        &mut errors,
        text.contains("WebSerial") && text.contains("WebUSB"),
        "expected WebSerial and WebUSB sections",
    );
    need(
        &mut errors,
        text.contains("| WebSerial | 89 |") && text.contains("| WebUSB | 61 |"),
        "expected browser support table rows for WebSerial 89 and WebUSB 61",
    );
    need(
        &mut errors,
        text.contains("Firefox") && text.contains("151"),
        "expected Firefox 151 for WebSerial in the support table",
    );
    need(
        &mut errors,
        text.contains("Unavailable"),
        "expected fallback Unavailable when the API is missing",
    );
    need(
        &mut errors,
        text.contains("navigator.serial") && text.contains("navigator.usb"),
        "expected navigator.serial and navigator.usb in the fallback section",
    );
    need(
        &mut errors,
        text.contains("serialport") && text.contains("MPL-2.0"),
        "expected serialport with MPL-2.0 licence",
    );
    need(
        &mut errors,
        text.contains("4.10.1"),
        "expected serialport crate version 4.10.1",
    );
    need(
        &mut errors,
        text.contains("default-features = false"),
        "expected default-features = false on the serialport dependency line",
    );
    need(
        &mut errors,
        text.contains("libudev"),
        "expected libudev default feature note",
    );
    need(
        &mut errors,
        text.contains("browser-compat-data/blob/main/api/Serial.json")
            && text.contains("browser-compat-data/blob/main/api/USB.json"),
        "expected MDN browser-compat-data URLs for Serial and USB APIs",
    );
    need(
        &mut errors,
        text.contains("CDC-ACM") && text.contains("nusb"),
        "expected CDC-ACM and nusb native USB guidance",
    );
    need(
        &mut errors,
        text.contains("tests for the object, not the browser name"),
        "expected feature detection rule (object, not the browser name)",
    );
    need(
        &mut errors,
        text.contains("no native USB dependency"),
        "expected version one adds no native USB dependency",
    );
    need(
        &mut errors,
        !folded.contains("usb syscalls"),
        "must not claim native USB syscalls in version one",
    );
    need(
        &mut errors,
        !folded.contains("chrome 63"),
        "must not repeat the wrong Chrome 63 WebSerial version",
    );
    errors
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_adr_pins() -> &'static str {
        "Status: Proposed. Part of #469 SIM-7-01 Depends on: #562\n\
         Version one adds one native dependency\n\
         SerialPort UsbDevice WebSerial WebUSB\n\
         | WebSerial | 89 |\n| WebUSB | 61 |\nFirefox 151\n\
         Unavailable navigator.serial navigator.usb\n\
         serialport 4.10.1 MPL-2.0 default-features = false libudev\n\
         no native USB dependency\n\
         browser-compat-data/blob/main/api/Serial.json \
         browser-compat-data/blob/main/api/USB.json\n\
         CDC-ACM nusb tests for the object, not the browser name\n"
    }

    #[test]
    fn missing_unavailable_fails() -> Result<(), String> {
        let sample = sample_adr_pins().replace("Unavailable", "");
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("Unavailable")) {
            Ok(())
        } else {
            Err(format!("expected Unavailable error, got {errs:?}"))
        }
    }

    #[test]
    fn pinned_serial_version_fails() -> Result<(), String> {
        let sample = sample_adr_pins().replace("4.10.1", "4.10.0");
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("4.10.1")) {
            Ok(())
        } else {
            Err(format!("expected 4.10.1 error, got {errs:?}"))
        }
    }

    #[test]
    fn usb_syscalls_reports_phrase_in_any_letter_case() -> Result<(), String> {
        let sample = format!("{} usb SYSCALLS", sample_adr_pins());
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("USB syscalls")) {
            Ok(())
        } else {
            Err(format!("expected USB syscalls error, got {errs:?}"))
        }
    }

    #[test]
    fn usb_syscalls_reports_phrase_wrapped_across_line_break() -> Result<(), String> {
        let sample = format!("{} USB\nsyscalls", sample_adr_pins());
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("USB syscalls")) {
            Ok(())
        } else {
            Err(format!("expected USB syscalls error, got {errs:?}"))
        }
    }

    #[test]
    fn chrome_63_reports_phrase_in_any_letter_case() -> Result<(), String> {
        let sample = format!("{} chrome 63", sample_adr_pins());
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("Chrome 63")) {
            Ok(())
        } else {
            Err(format!("expected Chrome 63 error, got {errs:?}"))
        }
    }

    #[test]
    fn chrome_63_reports_phrase_wrapped_across_line_break() -> Result<(), String> {
        let sample = format!("{} Chrome\n63", sample_adr_pins());
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("Chrome 63")) {
            Ok(())
        } else {
            Err(format!("expected Chrome 63 error, got {errs:?}"))
        }
    }

    #[test]
    fn current_decision_record_still_passes_check() -> Result<(), String> {
        let text = read(&crate::root()?, ADR)?;
        let errs = check_text(&text);
        if errs.is_empty() {
            Ok(())
        } else {
            Err(errs.join("\n"))
        }
    }

    #[test]
    fn check_reads_adr_from_disk() -> Result<(), String> {
        check(&crate::root()?)
    }

    #[test]
    fn missing_status_epic_fails() -> Result<(), String> {
        let sample = sample_adr_pins().replace("Part of #469", "");
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("epic #469")) {
            Ok(())
        } else {
            Err(format!("expected epic status error, got {errs:?}"))
        }
    }

    #[test]
    fn status_pins_only_in_body_fails() -> Result<(), String> {
        let sample = sample_adr_pins().replacen(
            "Status: Proposed. Part of #469 SIM-7-01 Depends on: #562\n",
            "Status: Proposed.\nPart of #469 SIM-7-01 Depends on: #562\n",
            1,
        );
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("epic #469")) {
            Ok(())
        } else {
            Err(format!(
                "expected status line epic error when pins are only in the body, got {errs:?}"
            ))
        }
    }

    #[test]
    fn missing_sim_7_01_fails() -> Result<(), String> {
        let sample = sample_adr_pins().replace("SIM-7-01", "");
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("SIM-7-01")) {
            Ok(())
        } else {
            Err(format!("expected SIM-7-01 status error, got {errs:?}"))
        }
    }

    #[test]
    fn missing_depends_on_562_fails() -> Result<(), String> {
        let sample = sample_adr_pins().replace("Depends on: #562", "");
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("#562")) {
            Ok(())
        } else {
            Err(format!("expected dependency #562 error, got {errs:?}"))
        }
    }

    #[test]
    fn missing_version_one_native_dependency_fails() -> Result<(), String> {
        let sample = sample_adr_pins().replace("Version one adds one native dependency", "");
        let errs = check_text(&sample);
        if errs
            .iter()
            .any(|e| e.contains("version one native dependency"))
        {
            Ok(())
        } else {
            Err(format!(
                "expected version one native dependency error, got {errs:?}"
            ))
        }
    }

    #[test]
    fn missing_serial_port_trait_fails() -> Result<(), String> {
        let sample = sample_adr_pins().replace("SerialPort", "");
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("SerialPort and UsbDevice")) {
            Ok(())
        } else {
            Err(format!("expected SerialPort trait error, got {errs:?}"))
        }
    }

    #[test]
    fn missing_usb_device_trait_fails() -> Result<(), String> {
        let sample = sample_adr_pins().replace("UsbDevice", "");
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("SerialPort and UsbDevice")) {
            Ok(())
        } else {
            Err(format!("expected UsbDevice trait error, got {errs:?}"))
        }
    }

    #[test]
    fn missing_web_serial_section_fails() -> Result<(), String> {
        let sample = sample_adr_pins().replace("WebSerial", "");
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("WebSerial and WebUSB")) {
            Ok(())
        } else {
            Err(format!("expected WebSerial section error, got {errs:?}"))
        }
    }

    #[test]
    fn missing_web_usb_section_fails() -> Result<(), String> {
        let sample = sample_adr_pins().replace("WebUSB", "");
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("WebSerial and WebUSB")) {
            Ok(())
        } else {
            Err(format!("expected WebUSB section error, got {errs:?}"))
        }
    }

    #[test]
    fn missing_webserial_support_table_row_fails() -> Result<(), String> {
        let sample = sample_adr_pins().replace("| WebSerial | 89 |", "");
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("WebSerial 89")) {
            Ok(())
        } else {
            Err(format!("expected WebSerial 89 table error, got {errs:?}"))
        }
    }

    #[test]
    fn missing_webusb_support_table_row_fails() -> Result<(), String> {
        let sample = sample_adr_pins().replace("| WebUSB | 61 |", "");
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("WebUSB 61")) {
            Ok(())
        } else {
            Err(format!("expected WebUSB 61 table error, got {errs:?}"))
        }
    }

    #[test]
    fn missing_firefox_fails() -> Result<(), String> {
        let sample = sample_adr_pins().replace("Firefox", "");
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("Firefox 151")) {
            Ok(())
        } else {
            Err(format!("expected Firefox 151 error, got {errs:?}"))
        }
    }

    #[test]
    fn missing_151_fails() -> Result<(), String> {
        let sample = sample_adr_pins().replace(" 151", "");
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("Firefox 151")) {
            Ok(())
        } else {
            Err(format!("expected Firefox 151 error, got {errs:?}"))
        }
    }

    #[test]
    fn missing_navigator_serial_fails() -> Result<(), String> {
        let sample = sample_adr_pins().replace("navigator.serial", "");
        let errs = check_text(&sample);
        if errs
            .iter()
            .any(|e| e.contains("navigator.serial and navigator.usb"))
        {
            Ok(())
        } else {
            Err(format!("expected navigator.serial error, got {errs:?}"))
        }
    }

    #[test]
    fn missing_navigator_usb_fails() -> Result<(), String> {
        let sample = sample_adr_pins().replace("navigator.usb", "");
        let errs = check_text(&sample);
        if errs
            .iter()
            .any(|e| e.contains("navigator.serial and navigator.usb"))
        {
            Ok(())
        } else {
            Err(format!("expected navigator.usb error, got {errs:?}"))
        }
    }

    #[test]
    fn missing_serialport_crate_name_fails() -> Result<(), String> {
        let sample = sample_adr_pins().replace("serialport", "");
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("serialport with MPL-2.0")) {
            Ok(())
        } else {
            Err(format!(
                "expected serialport crate name error, got {errs:?}"
            ))
        }
    }

    #[test]
    fn missing_serialport_licence_fails() -> Result<(), String> {
        let sample = sample_adr_pins().replace("MPL-2.0", "");
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("MPL-2.0")) {
            Ok(())
        } else {
            Err(format!("expected serialport MPL-2.0 error, got {errs:?}"))
        }
    }

    #[test]
    fn missing_default_features_false_fails() -> Result<(), String> {
        let sample = sample_adr_pins().replace("default-features = false", "");
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("default-features")) {
            Ok(())
        } else {
            Err(format!("expected default-features error, got {errs:?}"))
        }
    }

    #[test]
    fn missing_libudev_fails() -> Result<(), String> {
        let sample = sample_adr_pins().replace("libudev", "");
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("libudev")) {
            Ok(())
        } else {
            Err(format!("expected libudev error, got {errs:?}"))
        }
    }

    #[test]
    fn missing_browser_compat_data_urls_fails() -> Result<(), String> {
        let sample = sample_adr_pins().replace("browser-compat-data/blob/main/api/Serial.json", "");
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("browser-compat-data")) {
            Ok(())
        } else {
            Err(format!("expected browser-compat-data error, got {errs:?}"))
        }
    }

    #[test]
    fn missing_usb_browser_compat_data_url_fails() -> Result<(), String> {
        let sample = sample_adr_pins().replace("browser-compat-data/blob/main/api/USB.json", "");
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("browser-compat-data")) {
            Ok(())
        } else {
            Err(format!(
                "expected USB browser-compat-data error, got {errs:?}"
            ))
        }
    }

    #[test]
    fn missing_cdc_acm_nusb_fails() -> Result<(), String> {
        let sample = sample_adr_pins().replace("CDC-ACM", "");
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("CDC-ACM and nusb")) {
            Ok(())
        } else {
            Err(format!("expected CDC-ACM nusb error, got {errs:?}"))
        }
    }

    #[test]
    fn missing_nusb_fails() -> Result<(), String> {
        let sample = sample_adr_pins().replace("nusb", "");
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("CDC-ACM and nusb")) {
            Ok(())
        } else {
            Err(format!("expected nusb error, got {errs:?}"))
        }
    }

    #[test]
    fn missing_feature_detection_rule_fails() -> Result<(), String> {
        let sample = sample_adr_pins().replace("tests for the object, not the browser name", "");
        let errs = check_text(&sample);
        if errs
            .iter()
            .any(|e| e.contains("object, not the browser name"))
        {
            Ok(())
        } else {
            Err(format!(
                "expected feature detection rule error, got {errs:?}"
            ))
        }
    }

    #[test]
    fn missing_no_native_usb_dependency_fails() -> Result<(), String> {
        let sample = sample_adr_pins().replace("no native USB dependency", "");
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("no native USB dependency")) {
            Ok(())
        } else {
            Err(format!(
                "expected no native USB dependency error, got {errs:?}"
            ))
        }
    }

    #[test]
    fn obsolete_first_release_wording_fails() -> Result<(), String> {
        let sample = format!("{} first release ships native only", sample_adr_pins());
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("first-release-native-only")) {
            Ok(())
        } else {
            Err(format!(
                "expected retired first-release wording error, got {errs:?}"
            ))
        }
    }

    #[test]
    fn obsolete_browser_when_apis_wording_fails() -> Result<(), String> {
        let sample = format!("{} browser when APIs land", sample_adr_pins());
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("browser-when-APIs-land")) {
            Ok(())
        } else {
            Err(format!(
                "expected retired browser-when-APIs error, got {errs:?}"
            ))
        }
    }

    #[test]
    fn missing_sim_id_on_the_status_line_fails() -> Result<(), String> {
        let sample = sample_adr_pins().replace("SIM-7-01", "");
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("epic #469")) {
            Ok(())
        } else {
            Err(format!("expected status pin error, got {errs:?}"))
        }
    }

    #[test]
    fn missing_dependency_on_the_status_line_fails() -> Result<(), String> {
        let sample = sample_adr_pins().replace("Depends on: #562", "");
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("dependency #562")) {
            Ok(())
        } else {
            Err(format!("expected dependency status error, got {errs:?}"))
        }
    }

    #[test]
    fn missing_native_dependency_sentence_fails() -> Result<(), String> {
        let sample = sample_adr_pins().replace("Version one adds one native dependency", "");
        let errs = check_text(&sample);
        if errs
            .iter()
            .any(|e| e.contains("version one native dependency"))
        {
            Ok(())
        } else {
            Err(format!(
                "expected version one native dependency error, got {errs:?}"
            ))
        }
    }

    #[test]
    fn recapitalised_retired_wording_fails() -> Result<(), String> {
        let sample = format!("{} FIRST RELEASE SHIPS NATIVE ONLY", sample_adr_pins());
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("first-release-native-only")) {
            Ok(())
        } else {
            Err(format!(
                "expected retired first-release wording error, got {errs:?}"
            ))
        }
    }

    #[test]
    fn obsolete_first_release_wording_fails_when_cased() -> Result<(), String> {
        let sample = format!("{} First Release Ships Native Only", sample_adr_pins());
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("first-release-native-only")) {
            Ok(())
        } else {
            Err(format!(
                "expected retired first-release wording error, got {errs:?}"
            ))
        }
    }

    #[test]
    fn obsolete_first_release_wording_fails_across_lines() -> Result<(), String> {
        let sample = format!("{} first release\nships native\nonly", sample_adr_pins());
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("first-release-native-only")) {
            Ok(())
        } else {
            Err(format!(
                "expected retired first-release wording error, got {errs:?}"
            ))
        }
    }

    #[test]
    fn obsolete_browser_when_apis_wording_fails_when_cased() -> Result<(), String> {
        let sample = format!("{} Browser When APIs Land", sample_adr_pins());
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("browser-when-APIs-land")) {
            Ok(())
        } else {
            Err(format!(
                "expected retired browser-when-APIs error, got {errs:?}"
            ))
        }
    }

    #[test]
    fn obsolete_browser_when_apis_wording_fails_across_lines() -> Result<(), String> {
        let sample = format!("{} browser when\nAPIs land", sample_adr_pins());
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("browser-when-APIs-land")) {
            Ok(())
        } else {
            Err(format!(
                "expected retired browser-when-APIs error, got {errs:?}"
            ))
        }
    }

    #[test]
    fn a_retired_phrase_split_across_two_blockquote_lines_is_reported() -> Result<(), String> {
        let sample = format!("{} > first release ships\n> native only", sample_adr_pins());
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("first-release-native-only")) {
            Ok(())
        } else {
            Err(format!(
                "expected retired first-release wording error, got {errs:?}"
            ))
        }
    }

    #[test]
    fn a_retired_phrase_with_hyphen_instead_of_space_is_reported() -> Result<(), String> {
        let sample = format!("{} first-release ships native only", sample_adr_pins());
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("first-release-native-only")) {
            Ok(())
        } else {
            Err(format!(
                "expected retired first-release wording error, got {errs:?}"
            ))
        }
    }

    #[test]
    fn a_retired_phrase_broken_at_line_hyphen_is_reported() -> Result<(), String> {
        let sample = format!("{} first-\nrelease ships native only", sample_adr_pins());
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("first-release-native-only")) {
            Ok(())
        } else {
            Err(format!(
                "expected retired first-release wording error, got {errs:?}"
            ))
        }
    }

    #[test]
    fn a_retired_browser_phrase_split_across_two_blockquote_lines_is_reported() -> Result<(), String>
    {
        let sample = format!("{} > browser when APIs\n> land", sample_adr_pins());
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("browser-when-APIs-land")) {
            Ok(())
        } else {
            Err(format!(
                "expected retired browser-when-APIs error, got {errs:?}"
            ))
        }
    }

    #[test]
    fn a_retired_browser_phrase_with_hyphen_instead_of_space_is_reported() -> Result<(), String> {
        let sample = format!("{} browser-when-APIs land", sample_adr_pins());
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("browser-when-APIs-land")) {
            Ok(())
        } else {
            Err(format!(
                "expected retired browser-when-APIs error, got {errs:?}"
            ))
        }
    }

    #[test]
    fn a_retired_browser_phrase_broken_at_line_hyphen_is_reported() -> Result<(), String> {
        let sample = format!("{} browser when-\nAPIs land", sample_adr_pins());
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("browser-when-APIs-land")) {
            Ok(())
        } else {
            Err(format!(
                "expected retired browser-when-APIs error, got {errs:?}"
            ))
        }
    }

    #[test]
    fn the_current_decision_record_still_passes_retired_wording_check() -> Result<(), String> {
        let root = crate::root()?;
        let text = read(&root, ADR)?;
        let folded = fold_for_retired_phrase(&text);
        if folded.contains("first release ships native only") {
            return Err(format!(
                "decision record must not contain retired first-release wording, folded={folded:?}"
            ));
        }
        if folded.contains("browser when apis land") {
            return Err(format!(
                "decision record must not contain retired browser-when-APIs wording, folded={folded:?}"
            ));
        }
        Ok(())
    }

    #[test]
    fn status_pins_only_off_status_line_fails() -> Result<(), String> {
        let without_pins = sample_adr_pins().replace(
            "Status: Proposed. Part of #469 SIM-7-01 Depends on: #562",
            "Status: Proposed.",
        );
        let sample = format!("Part of #469 SIM-7-01 Depends on: #562\n{without_pins}");
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("epic #469")) {
            Ok(())
        } else {
            Err(format!(
                "expected status line pin error when pins are elsewhere, got {errs:?}"
            ))
        }
    }
}
