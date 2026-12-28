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

fn check_text(text: &str) -> Vec<String> {
    let mut errors = Vec::new();
    let need = |errors: &mut Vec<String>, ok: bool, msg: &str| {
        if !ok {
            errors.push(format!("{ADR}: {msg}"));
        }
    };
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
        "expected feature detection rule (object, not browser name)",
    );
    need(
        &mut errors,
        text.contains("no native USB dependency"),
        "expected version one adds no native USB dependency",
    );
    need(
        &mut errors,
        !text.contains("USB syscalls"),
        "must not claim native USB syscalls in version one",
    );
    need(
        &mut errors,
        !text.contains("Chrome 63"),
        "must not repeat the wrong Chrome 63 WebSerial version",
    );
    errors
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn docs_check_serial_usb_traits() -> Result<(), String> {
        let root = crate::root()?;
        check(&root)
    }

    fn sample_adr_pins() -> &'static str {
        "SerialPort UsbDevice WebSerial WebUSB\n\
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
        if errs.is_empty() {
            return Err("expected missing Unavailable to fail".into());
        }
        Ok(())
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
    fn usb_syscalls_fail() -> Result<(), String> {
        let sample = format!("{} USB syscalls", sample_adr_pins());
        let errs = check_text(&sample);
        if errs.iter().any(|e| e.contains("USB syscalls")) {
            Ok(())
        } else {
            Err(format!("expected USB syscalls error, got {errs:?}"))
        }
    }

    #[test]
    fn check_reads_adr_from_disk() -> Result<(), String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .ok_or("no parent")?;
        check(root)
    }
}
