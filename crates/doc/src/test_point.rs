//! Fields and parsing for in-circuit test points on the board.
//!
//! # Rules
//! - `Expected reading` names one voltage in volts on a test point part.
//! - The value is a finite number from minus one thousand to plus one thousand volts, with an
//!   optional `V` suffix and surrounding spaces allowed.
//!
//! # Dependencies
//! - crates/doc/src/probe.rs (`MAX_PROBE_VOLTS`)
//!
//! # Do not
//! - Store a measured voltage here; only what a person expects at the pad.

use crate::Component;
use crate::probe::MAX_PROBE_VOLTS;

/// Component field key for the voltage a person expects when probing this test point.
pub const EXPECTED_READING_FIELD: &str = "Expected reading";

/// True when the part is a bare test point by kind.
pub fn is_test_point_kind(kind: &str) -> bool {
    kind == "test_point"
}

/// True when the part is a test point by kind or by library description and naming.
pub fn component_is_test_point(c: &Component) -> bool {
    if is_test_point_kind(&c.kind) {
        return true;
    }
    if let Some(sym) = &c.library_symbol {
        if sym
            .definition
            .description
            .eq_ignore_ascii_case("test point")
        {
            return true;
        }
        if sym.definition.reference == "TP" {
            return true;
        }
    }
    if let Some(fp) = &c.library_footprint {
        let name = fp.definition.name.as_str();
        if name.starts_with("Test_") || name.contains("TestPoint") {
            return true;
        }
    }
    false
}

/// Parse one expected reading in volts from field text.
pub fn parse_expected_reading_volts(text: &str) -> Result<f64, String> {
    let mut t = text.trim();
    if t.len() >= 2 {
        let upper = t.to_ascii_uppercase();
        if upper.ends_with('V') {
            t = t[..t.len() - 1].trim();
        }
    }
    if t.is_empty() {
        return Err("expected reading must be a voltage in volts".into());
    }
    let volts: f64 = t
        .parse()
        .map_err(|_| "expected reading must be a voltage in volts".to_string())?;
    if !volts.is_finite() || volts.abs() > MAX_PROBE_VOLTS {
        return Err(format!(
            "expected reading must be a number from -{MAX_PROBE_VOLTS} to {MAX_PROBE_VOLTS} volts"
        ));
    }
    Ok(volts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expected_reading_parses_plain_numbers_and_optional_v_suffix() -> Result<(), String> {
        assert!((parse_expected_reading_volts("3.3")? - 3.3).abs() < 1e-9);
        assert!((parse_expected_reading_volts(" 5 V ")? - 5.0).abs() < 1e-9);
        assert!((parse_expected_reading_volts("-1.25v")? + 1.25).abs() < 1e-9);
        Ok(())
    }

    #[test]
    fn expected_reading_refuses_empty_or_non_numeric_text() {
        for bad in ["", "   ", "abc", "1.2.3", "1001"] {
            assert!(
                parse_expected_reading_volts(bad).is_err(),
                "should refuse {bad:?}"
            );
        }
    }
}
