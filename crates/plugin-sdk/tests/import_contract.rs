//! Import plugin contract checks on the SDK test stub.
use pcbcraft_doc::Project;
use pcbcraft_plugin_sdk::{
    ImportOutcome, ImportPlugin, ImportResultItem, PluginImportKind, PluginManifest,
    check_import_plugin,
    empty_truncated_and_oversized_bytes_are_errors as check_empty_truncated_and_oversized,
    import_kinds_are_stable_and_unique, unknown_import_kinds_are_refused,
};

static MANIFEST: PluginManifest = PluginManifest {
    id: "sdk-import-stub",
    name: "SDK import stub",
    version: "0.0.0",
    license: "MIT",
    description: "Contract harness",
};

static KINDS: [PluginImportKind; 1] = [PluginImportKind {
    id: "ping",
    title: "Ping",
    summary: "Echo bytes as results",
    contract_truncated: b"partial",
    contract_valid: b"ok",
}];

struct Stub;

impl ImportPlugin for Stub {
    fn manifest(&self) -> &PluginManifest {
        &MANIFEST
    }

    fn import_kinds(&self) -> &[PluginImportKind] {
        &KINDS
    }

    fn import(
        &self,
        kind: &str,
        bytes: &[u8],
        _project: &Project,
    ) -> Result<ImportOutcome, String> {
        if kind != "ping" {
            return Err(format!("unknown import kind {kind}"));
        }
        if bytes.len() > pcbcraft_plugin_sdk::MAX_IMPORT_INPUT_BYTES {
            return Err("input is too large".into());
        }
        if bytes.is_empty() || bytes == b"partial" {
            return Err("input is too short".into());
        }
        let text = std::str::from_utf8(bytes).map_err(|error| error.to_string())?;
        Ok(ImportOutcome::Results(vec![ImportResultItem {
            key: "body".into(),
            value: text.into(),
        }]))
    }
}

#[test]
fn import_kinds_are_stable_and_unique_on_stub() -> Result<(), String> {
    import_kinds_are_stable_and_unique(&Stub)
}

#[test]
fn unknown_kinds_are_refused() -> Result<(), String> {
    unknown_import_kinds_are_refused(&Stub, &Project::default())
}

#[test]
fn stub_rejects_empty_truncated_and_oversized_bytes() -> Result<(), String> {
    check_empty_truncated_and_oversized(&Stub, &Project::default())
}

#[test]
fn check_import_contract_on_stub() -> Result<(), String> {
    check_import_plugin(&Stub, &Project::default())
}

static KINDS_EMPTY_TRUNCATED: [PluginImportKind; 1] = [PluginImportKind {
    id: "ping",
    title: "Ping",
    summary: "Echo bytes as results",
    contract_truncated: b"",
    contract_valid: b"ok",
}];

struct StubMissingTruncated;

impl ImportPlugin for StubMissingTruncated {
    fn manifest(&self) -> &PluginManifest {
        &MANIFEST
    }

    fn import_kinds(&self) -> &[PluginImportKind] {
        &KINDS_EMPTY_TRUNCATED
    }

    fn import(
        &self,
        kind: &str,
        bytes: &[u8],
        _project: &Project,
    ) -> Result<ImportOutcome, String> {
        let _ = (kind, bytes);
        Err("not used".into())
    }
}

#[test]
fn empty_contract_truncated_fails_contract_check() -> Result<(), String> {
    match check_empty_truncated_and_oversized(&StubMissingTruncated, &Project::default()) {
        Err(message) if message.contains("contract_truncated") => Ok(()),
        Err(message) => Err(format!("unexpected error: {message}")),
        Ok(()) => Err("empty contract_truncated should fail".into()),
    }
}

static KINDS_EMPTY_VALID: [PluginImportKind; 1] = [PluginImportKind {
    id: "ping",
    title: "Ping",
    summary: "Echo bytes as results",
    contract_truncated: b"partial",
    contract_valid: b"",
}];

struct StubMissingValid;

impl ImportPlugin for StubMissingValid {
    fn manifest(&self) -> &PluginManifest {
        &MANIFEST
    }

    fn import_kinds(&self) -> &[PluginImportKind] {
        &KINDS_EMPTY_VALID
    }

    fn import(
        &self,
        kind: &str,
        bytes: &[u8],
        _project: &Project,
    ) -> Result<ImportOutcome, String> {
        let _ = (kind, bytes);
        Err("not used".into())
    }
}

#[test]
fn empty_contract_valid_fails_contract_check() -> Result<(), String> {
    match check_import_plugin(&StubMissingValid, &Project::default()) {
        Err(message) if message.contains("contract_valid") => Ok(()),
        Err(message) => Err(format!("unexpected error: {message}")),
        Ok(()) => Err("empty contract_valid should fail".into()),
    }
}

static BAD_KINDS: [PluginImportKind; 1] = [PluginImportKind {
    id: "too-many",
    title: "Too many",
    summary: "Returns more result rows than allowed",
    contract_truncated: b"partial",
    contract_valid: b"ok",
}];

struct TooManyResultsStub;

impl ImportPlugin for TooManyResultsStub {
    fn manifest(&self) -> &PluginManifest {
        &MANIFEST
    }

    fn import_kinds(&self) -> &[PluginImportKind] {
        &BAD_KINDS
    }

    fn import(
        &self,
        kind: &str,
        bytes: &[u8],
        _project: &Project,
    ) -> Result<ImportOutcome, String> {
        if kind != "too-many" {
            return Err(format!("unknown import kind {kind}"));
        }
        if bytes.len() > pcbcraft_plugin_sdk::MAX_IMPORT_INPUT_BYTES {
            return Err("input is too large".into());
        }
        if bytes.is_empty() || bytes == b"partial" {
            return Err("input is too short".into());
        }
        let limit = pcbcraft_plugin_sdk::MAX_IMPORT_RESULT_ITEMS.saturating_add(1);
        let items = (0..limit)
            .map(|index| ImportResultItem {
                key: format!("row{index}"),
                value: "x".into(),
            })
            .collect();
        Ok(ImportOutcome::Results(items))
    }
}

fn out_of_bounds_import_fails_with_result_count_error() -> Result<(), String> {
    match check_import_plugin(&TooManyResultsStub, &Project::default()) {
        Err(message) if message.contains("import results must be") => Ok(()),
        Err(message) => Err(format!("unexpected error: {message}")),
        Ok(()) => Err("out of bounds import outcome should fail contract".into()),
    }
}

#[test]
fn contract_rejects_out_of_bounds_import_outcomes() -> Result<(), String> {
    out_of_bounds_import_fails_with_result_count_error()
}

#[test]
fn contract_out_of_bounds_import_error_is_result_count_mismatch() -> Result<(), String> {
    out_of_bounds_import_fails_with_result_count_error()
}

struct UnrelatedValidImportErrStub;

impl ImportPlugin for UnrelatedValidImportErrStub {
    fn manifest(&self) -> &PluginManifest {
        &MANIFEST
    }

    fn import_kinds(&self) -> &[PluginImportKind] {
        &KINDS
    }

    fn import(
        &self,
        kind: &str,
        bytes: &[u8],
        _project: &Project,
    ) -> Result<ImportOutcome, String> {
        if kind != "ping" {
            return Err(format!("unknown import kind {kind}"));
        }
        if bytes.len() > pcbcraft_plugin_sdk::MAX_IMPORT_INPUT_BYTES {
            return Err("input is too large".into());
        }
        if bytes.is_empty() || bytes == b"partial" {
            return Err("input is too short".into());
        }
        Err("unrelated import failure".into())
    }
}

#[test]
fn contract_out_of_bounds_import_error_is_not_generic_err() -> Result<(), String> {
    match check_import_plugin(&UnrelatedValidImportErrStub, &Project::default()) {
        Err(message) if message.contains("import results must be") => {
            Err("unrelated import error must not match result count message".into())
        }
        Err(_) => Ok(()),
        Ok(()) => Err("contract should fail for unrelated import error".into()),
    }
}
