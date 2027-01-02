//! Regression checks for issue #3052: capacitor fab prefix doc comments.

const SRC: &str = include_str!("../src/footprint_generate.rs");

fn doc_before(needle: &str) -> Result<&'static str, String> {
    let idx = SRC
        .find(needle)
        .ok_or_else(|| format!("could not find {needle}"))?;
    let head = &SRC[..idx];
    let start = head.rfind("\n\n").map(|i| i + 2).unwrap_or(0);
    Ok(&head[start..])
}

fn prefix_constant_doc() -> Result<&'static str, String> {
    doc_before("const MOLDED_POLARISED_CAP_FAB_PREFIX")
}

fn tantalum_molded_doc() -> Result<&'static str, String> {
    doc_before("fn tantalum_molded(")
}

#[test]
fn constant_comment_describes_capmp_for_moulded_polarised() -> Result<(), String> {
    let doc = prefix_constant_doc()?;
    if !doc.contains("CAPMP") {
        return Err("MOLDED_POLARISED_CAP_FAB_PREFIX doc must name CAPMP".into());
    }
    if !doc.contains("moulded polarised") {
        return Err(
            "MOLDED_POLARISED_CAP_FAB_PREFIX doc must describe moulded polarised capacitors".into(),
        );
    }
    if !SRC.contains(r#"const MOLDED_POLARISED_CAP_FAB_PREFIX: &str = "CAPMP""#) {
        return Err("MOLDED_POLARISED_CAP_FAB_PREFIX must remain CAPMP".into());
    }
    Ok(())
}

#[test]
fn constant_comment_describes_capm_and_capc_for_unpolarised() -> Result<(), String> {
    let doc = prefix_constant_doc()?;
    if !doc.contains("CAPM") {
        return Err(
            "MOLDED_POLARISED_CAP_FAB_PREFIX doc must state unpolarised moulded use CAPM".into(),
        );
    }
    if !doc.contains("CAPC") {
        return Err(
            "MOLDED_POLARISED_CAP_FAB_PREFIX doc must state unpolarised chip use CAPC".into(),
        );
    }
    if doc.contains("unpolarised uses CAPC") || doc.contains("(unpolarised uses CAPC)") {
        return Err(
            "MOLDED_POLARISED_CAP_FAB_PREFIX doc must not imply all unpolarised parts use CAPC"
                .into(),
        );
    }
    Ok(())
}

#[test]
fn tantalum_molded_doc_matches_prefix_constant() -> Result<(), String> {
    let constant = prefix_constant_doc()?;
    let molded = tantalum_molded_doc()?;
    for token in ["CAPMP", "CAPM", "CAPC"] {
        if !constant.contains(token) {
            return Err(format!(
                "prefix constant doc missing {token} (sync with tantalum_molded)"
            ));
        }
        if !molded.contains(token) {
            return Err(format!(
                "tantalum_molded doc missing {token} (must match prefix constant rules)"
            ));
        }
    }
    if molded.contains("chip capacitors, not") && molded.contains("unpolarised `CAPC`") {
        return Err("tantalum_molded doc must not describe unpolarised parts as CAPC only".into());
    }
    Ok(())
}
