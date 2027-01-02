//! Regression checks for issue #3163: ODB feature key tests must not overclaim.

const FAB_LAYERS: &str = include_str!("../src/fab_layers.rs");
const LIB: &str = include_str!("../src/lib.rs");

fn test_function_names(src: &str) -> Vec<&str> {
    let mut names = Vec::new();
    let mut pending = false;
    for line in src.lines() {
        if line.trim().starts_with("#[test]") {
            pending = true;
            continue;
        }
        if pending {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("fn ") {
                if let Some(name) = rest.split('(').next() {
                    names.push(name);
                }
            }
            pending = false;
        }
    }
    names
}

fn name_overclaims_matrix_and_feature_file_agreement(name: &str) -> bool {
    name.contains("feature_file") || name.contains("matrix_and_feature")
}

#[test]
fn odb_features_key_rewrite_is_removed_or_renamed_honestly() -> Result<(), String> {
    if FAB_LAYERS.contains("odb_features_key_matrix_and_feature_file_use_same_key_after_rewrite") {
        return Err(
            "fab_layers still names a test as if it checked matrix and feature file keys".into(),
        );
    }
    Ok(())
}

#[test]
fn no_io_test_name_claims_matrix_and_feature_without_reading_them() -> Result<(), String> {
    for name in test_function_names(FAB_LAYERS)
        .into_iter()
        .chain(test_function_names(LIB))
    {
        if name_overclaims_matrix_and_feature_file_agreement(name) {
            return Err(format!(
                "io test {name} claims matrix and feature file agreement in its name only"
            ));
        }
    }
    Ok(())
}
