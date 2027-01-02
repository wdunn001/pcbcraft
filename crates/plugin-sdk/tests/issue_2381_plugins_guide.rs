//! Issue #2381: `docs/plugins.md` states what compiled and manifest plugins wire today.

const PLUGINS_MD: &str = include_str!("../../../docs/plugins.md");
const PLUGIN_SDK_LIB: &str = include_str!("../src/lib.rs");

fn import_plugin_doc_block() -> Result<&'static str, String> {
    let end = PLUGIN_SDK_LIB
        .find("pub trait ImportPlugin")
        .ok_or_else(|| "plugin-sdk lib.rs has no ImportPlugin trait".to_string())?;
    Ok(&PLUGIN_SDK_LIB[..end])
}

fn import_plugin_has_no_implementations() -> Result<(), String> {
    let doc = import_plugin_doc_block()?;
    if !doc.contains("# Implementations") || !doc.contains("none yet") {
        return Err(
            "ImportPlugin doc must list # Implementations with none yet until a crate ships"
                .to_string(),
        );
    }
    Ok(())
}

#[test]
fn plugins_guide_matches_import_plugin_implementations_list() -> Result<(), String> {
    import_plugin_has_no_implementations()?;
    if !PLUGINS_MD.contains("No compiled import plugin ships yet") {
        return Err("docs/plugins.md must say no compiled import plugin ships yet".to_string());
    }
    if !PLUGINS_MD.contains("does not register import kinds") {
        return Err(
            "docs/plugins.md must say the engine does not register import kinds".to_string(),
        );
    }
    Ok(())
}

#[test]
fn plugins_guide_documents_export_feature_wiring() -> Result<(), String> {
    if !PLUGINS_MD.contains("plugin-firmware-target") {
        return Err(
            "docs/plugins.md must name plugin-firmware-target for the shipped export plugin"
                .to_string(),
        );
    }
    if PLUGINS_MD.contains("registers at startup") {
        return Err("docs/plugins.md must not claim plugins register at startup".to_string());
    }
    Ok(())
}
