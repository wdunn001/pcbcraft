//! Import plugin contract checks on the SDK test stub.
use pcbcraft_doc::Project;
use pcbcraft_plugin_sdk::{
    ImportOutcome, ImportPlugin, ImportResultItem, PluginImportKind, PluginManifest,
    ProposedChange, check_import_plugin,
    empty_truncated_and_oversized_bytes_are_errors as check_empty_truncated_and_oversized,
    import_kinds_are_stable_and_unique, unknown_import_kinds_are_refused,
};

fn sample_proposed_change() -> ProposedChange {
    ProposedChange {
        command: "demo.change".into(),
        params_json: r#"{"marker":"ok"}"#.into(),
    }
}

fn rejects_truncated_empty_and_oversized_input(kind: &str, bytes: &[u8]) -> Result<(), String> {
    if bytes.len() > pcbcraft_plugin_sdk::MAX_IMPORT_INPUT_BYTES {
        return Err("input is too large".into());
    }
    if bytes.is_empty() || bytes == b"partial" {
        return Err("input is too short".into());
    }
    let _ = kind;
    Ok(())
}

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

#[test]
fn contract_rejects_out_of_bounds_import_outcomes() -> Result<(), String> {
    match check_import_plugin(&TooManyResultsStub, &Project::default()) {
        Err(message) if message.contains("import results must be") => Ok(()),
        Err(message) => Err(format!("unexpected error: {message}")),
        Ok(()) => Err("out of bounds import outcome should fail contract".into()),
    }
}

static KINDS_OVERSIZED_KEY: [PluginImportKind; 1] = [PluginImportKind {
    id: "oversized-key",
    title: "Oversized key",
    summary: "Returns one result row with an oversized key",
    contract_truncated: b"partial",
    contract_valid: b"ok",
}];

struct OversizedResultKeyStub;

impl ImportPlugin for OversizedResultKeyStub {
    fn manifest(&self) -> &PluginManifest {
        &MANIFEST
    }

    fn import_kinds(&self) -> &[PluginImportKind] {
        &KINDS_OVERSIZED_KEY
    }

    fn import(
        &self,
        kind: &str,
        bytes: &[u8],
        _project: &Project,
    ) -> Result<ImportOutcome, String> {
        if kind != "oversized-key" {
            return Err(format!("unknown import kind {kind}"));
        }
        rejects_truncated_empty_and_oversized_input(kind, bytes)?;
        let limit = pcbcraft_plugin_sdk::MAX_IMPORT_RESULT_FIELD_BYTES.saturating_add(1);
        Ok(ImportOutcome::Results(vec![
            ImportResultItem {
                key: "body".into(),
                value: "ok".into(),
            },
            ImportResultItem {
                key: "x".repeat(limit),
                value: "bad".into(),
            },
        ]))
    }
}

#[test]
fn contract_rejects_oversized_result_key() -> Result<(), String> {
    match check_import_plugin(&OversizedResultKeyStub, &Project::default()) {
        Err(message) if message.contains("result key must be") => Ok(()),
        Err(message) => Err(format!("unexpected error: {message}")),
        Ok(()) => Err("oversized result key should fail contract".into()),
    }
}

static KINDS_OVERSIZED_VALUE: [PluginImportKind; 1] = [PluginImportKind {
    id: "oversized-value",
    title: "Oversized value",
    summary: "Returns one result row with an oversized value",
    contract_truncated: b"partial",
    contract_valid: b"ok",
}];

struct OversizedResultValueStub;

impl ImportPlugin for OversizedResultValueStub {
    fn manifest(&self) -> &PluginManifest {
        &MANIFEST
    }

    fn import_kinds(&self) -> &[PluginImportKind] {
        &KINDS_OVERSIZED_VALUE
    }

    fn import(
        &self,
        kind: &str,
        bytes: &[u8],
        _project: &Project,
    ) -> Result<ImportOutcome, String> {
        if kind != "oversized-value" {
            return Err(format!("unknown import kind {kind}"));
        }
        rejects_truncated_empty_and_oversized_input(kind, bytes)?;
        let limit = pcbcraft_plugin_sdk::MAX_IMPORT_RESULT_FIELD_BYTES.saturating_add(1);
        Ok(ImportOutcome::Results(vec![
            ImportResultItem {
                key: "body".into(),
                value: "ok".into(),
            },
            ImportResultItem {
                key: "bad".into(),
                value: "x".repeat(limit),
            },
        ]))
    }
}

#[test]
fn contract_rejects_oversized_result_value() -> Result<(), String> {
    match check_import_plugin(&OversizedResultValueStub, &Project::default()) {
        Err(message) if message.contains("result value must be") => Ok(()),
        Err(message) => Err(format!("unexpected error: {message}")),
        Ok(()) => Err("oversized result value should fail contract".into()),
    }
}

static KINDS_TOO_MANY_CHANGES: [PluginImportKind; 1] = [PluginImportKind {
    id: "too-many-changes",
    title: "Too many changes",
    summary: "Returns more proposed changes than allowed",
    contract_truncated: b"partial",
    contract_valid: b"ok",
}];

struct TooManyChangesStub;

impl ImportPlugin for TooManyChangesStub {
    fn manifest(&self) -> &PluginManifest {
        &MANIFEST
    }

    fn import_kinds(&self) -> &[PluginImportKind] {
        &KINDS_TOO_MANY_CHANGES
    }

    fn import(
        &self,
        kind: &str,
        bytes: &[u8],
        _project: &Project,
    ) -> Result<ImportOutcome, String> {
        if kind != "too-many-changes" {
            return Err(format!("unknown import kind {kind}"));
        }
        rejects_truncated_empty_and_oversized_input(kind, bytes)?;
        let limit = pcbcraft_plugin_sdk::MAX_PROPOSED_CHANGES.saturating_add(1);
        let changes = (0..limit).map(|_| sample_proposed_change()).collect();
        Ok(ImportOutcome::Changes(changes))
    }
}

#[test]
fn contract_rejects_more_than_max_proposed_changes() -> Result<(), String> {
    match check_import_plugin(&TooManyChangesStub, &Project::default()) {
        Err(message) if message.contains("proposed changes must be") => Ok(()),
        Err(message) => Err(format!("unexpected error: {message}")),
        Ok(()) => Err("too many proposed changes should fail contract".into()),
    }
}

static KINDS_OVERSIZED_CMD: [PluginImportKind; 1] = [PluginImportKind {
    id: "oversized-cmd",
    title: "Oversized command id",
    summary: "Returns a change with an oversized command id",
    contract_truncated: b"partial",
    contract_valid: b"ok",
}];

struct OversizedChangeCommandIdStub;

impl ImportPlugin for OversizedChangeCommandIdStub {
    fn manifest(&self) -> &PluginManifest {
        &MANIFEST
    }

    fn import_kinds(&self) -> &[PluginImportKind] {
        &KINDS_OVERSIZED_CMD
    }

    fn import(
        &self,
        kind: &str,
        bytes: &[u8],
        _project: &Project,
    ) -> Result<ImportOutcome, String> {
        if kind != "oversized-cmd" {
            return Err(format!("unknown import kind {kind}"));
        }
        rejects_truncated_empty_and_oversized_input(kind, bytes)?;
        let limit = pcbcraft_plugin_sdk::MAX_PROPOSED_COMMAND_BYTES.saturating_add(1);
        Ok(ImportOutcome::Changes(vec![
            sample_proposed_change(),
            ProposedChange {
                command: "x".repeat(limit),
                params_json: r#"{}"#.into(),
            },
        ]))
    }
}

#[test]
fn contract_rejects_oversized_change_command_id() -> Result<(), String> {
    match check_import_plugin(&OversizedChangeCommandIdStub, &Project::default()) {
        Err(message) if message.contains("command id must be") => Ok(()),
        Err(message) => Err(format!("unexpected error: {message}")),
        Ok(()) => Err("oversized command id should fail contract".into()),
    }
}

static KINDS_OVERSIZED_PARAMS: [PluginImportKind; 1] = [PluginImportKind {
    id: "oversized-params",
    title: "Oversized params",
    summary: "Returns a change with oversized params_json",
    contract_truncated: b"partial",
    contract_valid: b"ok",
}];

struct OversizedChangeParamsStub;

impl ImportPlugin for OversizedChangeParamsStub {
    fn manifest(&self) -> &PluginManifest {
        &MANIFEST
    }

    fn import_kinds(&self) -> &[PluginImportKind] {
        &KINDS_OVERSIZED_PARAMS
    }

    fn import(
        &self,
        kind: &str,
        bytes: &[u8],
        _project: &Project,
    ) -> Result<ImportOutcome, String> {
        if kind != "oversized-params" {
            return Err(format!("unknown import kind {kind}"));
        }
        rejects_truncated_empty_and_oversized_input(kind, bytes)?;
        let limit = pcbcraft_plugin_sdk::MAX_PROPOSED_PARAMS_BYTES.saturating_add(1);
        let padding = "x".repeat(limit);
        Ok(ImportOutcome::Changes(vec![
            sample_proposed_change(),
            ProposedChange {
                command: "demo.change".into(),
                params_json: format!("{{\"pad\":\"{padding}\"}}"),
            },
        ]))
    }
}

#[test]
fn contract_rejects_oversized_change_params() -> Result<(), String> {
    match check_import_plugin(&OversizedChangeParamsStub, &Project::default()) {
        Err(message) if message.contains("params_json must be") => Ok(()),
        Err(message) => Err(format!("unexpected error: {message}")),
        Ok(()) => Err("oversized params_json should fail contract".into()),
    }
}

static KINDS_EMPTY_RESULTS: [PluginImportKind; 1] = [PluginImportKind {
    id: "empty-results",
    title: "Empty results",
    summary: "Returns an empty import results list",
    contract_truncated: b"partial",
    contract_valid: b"ok",
}];

struct EmptyResultsListStub;

impl ImportPlugin for EmptyResultsListStub {
    fn manifest(&self) -> &PluginManifest {
        &MANIFEST
    }

    fn import_kinds(&self) -> &[PluginImportKind] {
        &KINDS_EMPTY_RESULTS
    }

    fn import(
        &self,
        kind: &str,
        bytes: &[u8],
        _project: &Project,
    ) -> Result<ImportOutcome, String> {
        if kind != "empty-results" {
            return Err(format!("unknown import kind {kind}"));
        }
        rejects_truncated_empty_and_oversized_input(kind, bytes)?;
        Ok(ImportOutcome::Results(vec![]))
    }
}

#[test]
fn contract_rejects_empty_results_list() -> Result<(), String> {
    match check_import_plugin(&EmptyResultsListStub, &Project::default()) {
        Err(message) if message.contains("import results must be") => Ok(()),
        Err(message) => Err(format!("unexpected error: {message}")),
        Ok(()) => Err("empty import results should fail contract".into()),
    }
}

static KINDS_EMPTY_CHANGES: [PluginImportKind; 1] = [PluginImportKind {
    id: "empty-changes",
    title: "Empty changes",
    summary: "Returns an empty proposed changes list",
    contract_truncated: b"partial",
    contract_valid: b"ok",
}];

struct EmptyChangesListStub;

impl ImportPlugin for EmptyChangesListStub {
    fn manifest(&self) -> &PluginManifest {
        &MANIFEST
    }

    fn import_kinds(&self) -> &[PluginImportKind] {
        &KINDS_EMPTY_CHANGES
    }

    fn import(
        &self,
        kind: &str,
        bytes: &[u8],
        _project: &Project,
    ) -> Result<ImportOutcome, String> {
        if kind != "empty-changes" {
            return Err(format!("unknown import kind {kind}"));
        }
        rejects_truncated_empty_and_oversized_input(kind, bytes)?;
        Ok(ImportOutcome::Changes(vec![]))
    }
}

#[test]
fn contract_rejects_empty_changes_list() -> Result<(), String> {
    match check_import_plugin(&EmptyChangesListStub, &Project::default()) {
        Err(message) if message.contains("proposed changes must be") => Ok(()),
        Err(message) => Err(format!("unexpected error: {message}")),
        Ok(()) => Err("empty proposed changes should fail contract".into()),
    }
}
