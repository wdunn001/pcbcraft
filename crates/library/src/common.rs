//! Embeds the first common symbol pack and serves it through [`CadSource`].
//!
//! # Rules
//! - Files are byte copies from the upstream symbol collection at a pinned commit.
//! - Parent symbols needed for `extends` ship in the same pack and load through
//!   [`crate::symbol_inherit::read_symbol_with_parents`].
//! - No disk or network access; bytes come from `include_str!`.
//! - Symbol paths and digests in `EMBEDDED` must match the symbol rows in
//!   `library/common/manifest.toml`; CI tests enforce this.
//!
//! # Dependencies
//! - library/common/manifest.toml (hashes and upstream revision)
//! - library/common/symbols/ (embedded symbol files)
//! - crates/library/src/cad.rs
//! - crates/library/src/symbol_inherit.rs
//!
//! # Do not
//! - Edit embedded files without updating manifest.toml and ATTRIBUTION.md.
use crate::SymbolDefinition;
use crate::cad::{CadFile, CadKind, CadRef, CadSource, LicenseInfo, Provenance};
use crate::sources::{Attribution, SourceError};
use crate::static_registry::sha256_hex;
use crate::symbol_inherit::read_symbol_with_parents;
use serde::Deserialize;

/// Stable id for cache keys and provenance.
pub const COMMON_SYMBOLS_ID: &str = "common-symbols";
/// Human-readable source name on cards and notices.
pub const COMMON_SYMBOLS_NAME: &str = "Common symbols pack";
/// Upstream collection tag this pack was taken from.
pub const COMMON_SYMBOLS_TAG: &str = "10.0.9";
/// Upstream collection commit this pack was taken from.
pub const COMMON_SYMBOLS_COMMIT: &str = "63659d9742145fe38f5a04081971d3ca3944c313";
/// Licence title shown beside these files.
const LICENSE_NAME: &str = "CC-BY-SA 4.0 with design-output exception";
/// Licence link carried on notices.
const LICENSE_URL: &str = "https://creativecommons.org/licenses/by-sa/4.0/";
/// Largest on-disk tree under `library/common/` allowed for this pack.
pub const MAX_COMMON_DIRECTORY_BYTES: usize = 512 * 1024;

/// One symbol file embedded at compile time.
#[derive(Clone, Copy, Debug)]
struct EmbeddedSymbol {
    library: &'static str,
    name: &'static str,
    upstream_path: &'static str,
    sha256: &'static str,
    text: &'static str,
}

const EMBEDDED: &[EmbeddedSymbol] = &[
    EmbeddedSymbol {
        library: "Amplifier_Operational",
        name: "LM2902",
        upstream_path: "symbols/Amplifier_Operational.kicad_symdir/LM2902.kicad_sym",
        sha256: "d07067b1587475266c94c0692ff632d93c0f885ce54e7c8ce43c07fceb455cf4",
        text: include_str!(
            "../../../library/common/symbols/Amplifier_Operational.kicad_symdir/LM2902.kicad_sym"
        ),
    },
    EmbeddedSymbol {
        library: "Amplifier_Operational",
        name: "LM2904",
        upstream_path: "symbols/Amplifier_Operational.kicad_symdir/LM2904.kicad_sym",
        sha256: "29ee56ff220ad1a341943f0bc181bae1ba7d1f5b69ed63c5cf64b137ea414abf",
        text: include_str!(
            "../../../library/common/symbols/Amplifier_Operational.kicad_symdir/LM2904.kicad_sym"
        ),
    },
    EmbeddedSymbol {
        library: "Amplifier_Operational",
        name: "LM324",
        upstream_path: "symbols/Amplifier_Operational.kicad_symdir/LM324.kicad_sym",
        sha256: "3ec15bc67463da8ddcfee7ae3f744333b08ae87c50497f03182098e6729b0175",
        text: include_str!(
            "../../../library/common/symbols/Amplifier_Operational.kicad_symdir/LM324.kicad_sym"
        ),
    },
    EmbeddedSymbol {
        library: "Amplifier_Operational",
        name: "LM358",
        upstream_path: "symbols/Amplifier_Operational.kicad_symdir/LM358.kicad_sym",
        sha256: "8f1c5305cd5f1b0fa886834aadc33a9c5b87238e5ec1189ab8b68f893683dedc",
        text: include_str!(
            "../../../library/common/symbols/Amplifier_Operational.kicad_symdir/LM358.kicad_sym"
        ),
    },
    EmbeddedSymbol {
        library: "Comparator",
        name: "LM2903",
        upstream_path: "symbols/Comparator.kicad_symdir/LM2903.kicad_sym",
        sha256: "4bf0f362db42378dffedf55c2e6601626807c774c144b1374a94687a0530d5f6",
        text: include_str!(
            "../../../library/common/symbols/Comparator.kicad_symdir/LM2903.kicad_sym"
        ),
    },
    EmbeddedSymbol {
        library: "Comparator",
        name: "LM393",
        upstream_path: "symbols/Comparator.kicad_symdir/LM393.kicad_sym",
        sha256: "5b65d0aa0fd859771d2558418ed42e6cdec3d065b4c13e3bc149b38d866e3e37",
        text: include_str!(
            "../../../library/common/symbols/Comparator.kicad_symdir/LM393.kicad_sym"
        ),
    },
    EmbeddedSymbol {
        library: "Connector_Generic",
        name: "Conn_01x02",
        upstream_path: "symbols/Connector_Generic.kicad_symdir/Conn_01x02.kicad_sym",
        sha256: "0fa71012f16ff9329d578174b763d6aee9b64f3b5112db4416a0cf5df7491fdc",
        text: include_str!(
            "../../../library/common/symbols/Connector_Generic.kicad_symdir/Conn_01x02.kicad_sym"
        ),
    },
    EmbeddedSymbol {
        library: "Connector_Generic",
        name: "Conn_01x03",
        upstream_path: "symbols/Connector_Generic.kicad_symdir/Conn_01x03.kicad_sym",
        sha256: "a003707c4adf3349fe70f8eb7bacdadb306b7f66aef90b1dcec1f0be01f33b0a",
        text: include_str!(
            "../../../library/common/symbols/Connector_Generic.kicad_symdir/Conn_01x03.kicad_sym"
        ),
    },
    EmbeddedSymbol {
        library: "Connector_Generic",
        name: "Conn_01x04",
        upstream_path: "symbols/Connector_Generic.kicad_symdir/Conn_01x04.kicad_sym",
        sha256: "6047a81578c35a3eb39e5bb055d85acb20523327c75cf327fa436cb33acbd69b",
        text: include_str!(
            "../../../library/common/symbols/Connector_Generic.kicad_symdir/Conn_01x04.kicad_sym"
        ),
    },
    EmbeddedSymbol {
        library: "Connector_Generic",
        name: "Conn_01x06",
        upstream_path: "symbols/Connector_Generic.kicad_symdir/Conn_01x06.kicad_sym",
        sha256: "fb6e672a9de615bc9825439ebde56a262e2e82ab22eec217f6b4dbf2604d950e",
        text: include_str!(
            "../../../library/common/symbols/Connector_Generic.kicad_symdir/Conn_01x06.kicad_sym"
        ),
    },
    EmbeddedSymbol {
        library: "Connector_Generic",
        name: "Conn_01x08",
        upstream_path: "symbols/Connector_Generic.kicad_symdir/Conn_01x08.kicad_sym",
        sha256: "f72dd6cae20d581232b86e09036d308a00ba95dc9f9fb8f52b61180ff6b48503",
        text: include_str!(
            "../../../library/common/symbols/Connector_Generic.kicad_symdir/Conn_01x08.kicad_sym"
        ),
    },
    EmbeddedSymbol {
        library: "Connector_Generic",
        name: "Conn_02x03_Odd_Even",
        upstream_path: "symbols/Connector_Generic.kicad_symdir/Conn_02x03_Odd_Even.kicad_sym",
        sha256: "a03cb0dda91b54170f08e2a132bebfad397fef08be6aa199c72d2df3fdd709ca",
        text: include_str!(
            "../../../library/common/symbols/Connector_Generic.kicad_symdir/Conn_02x03_Odd_Even.kicad_sym"
        ),
    },
    EmbeddedSymbol {
        library: "Connector_Generic",
        name: "Conn_02x05_Odd_Even",
        upstream_path: "symbols/Connector_Generic.kicad_symdir/Conn_02x05_Odd_Even.kicad_sym",
        sha256: "ba0684eb07e4ad6d3e324330579fcb7c1750738ad2892f348845829a2dc8c96c",
        text: include_str!(
            "../../../library/common/symbols/Connector_Generic.kicad_symdir/Conn_02x05_Odd_Even.kicad_sym"
        ),
    },
    EmbeddedSymbol {
        library: "Device",
        name: "C",
        upstream_path: "symbols/Device.kicad_symdir/C.kicad_sym",
        sha256: "533df5a016c224a83701e2e66b767864f39fc44c972a2a4f821987f1fd99573e",
        text: include_str!("../../../library/common/symbols/Device.kicad_symdir/C.kicad_sym"),
    },
    EmbeddedSymbol {
        library: "Device",
        name: "C_Polarized",
        upstream_path: "symbols/Device.kicad_symdir/C_Polarized.kicad_sym",
        sha256: "e0371fff515df9a22bc5e6d82a2164943da1d389e2ccf0d220ff03d7d77cc87a",
        text: include_str!(
            "../../../library/common/symbols/Device.kicad_symdir/C_Polarized.kicad_sym"
        ),
    },
    EmbeddedSymbol {
        library: "Device",
        name: "Crystal",
        upstream_path: "symbols/Device.kicad_symdir/Crystal.kicad_sym",
        sha256: "f3e250c89e52deccef0f88cd5f8e19e2aa2a242a9ec2ea2da7f89f84c6f39e55",
        text: include_str!("../../../library/common/symbols/Device.kicad_symdir/Crystal.kicad_sym"),
    },
    EmbeddedSymbol {
        library: "Device",
        name: "D",
        upstream_path: "symbols/Device.kicad_symdir/D.kicad_sym",
        sha256: "9bf9e22fee54e2fcea26a44840ae21c4567ef428be930c507e48d8bd533a9db1",
        text: include_str!("../../../library/common/symbols/Device.kicad_symdir/D.kicad_sym"),
    },
    EmbeddedSymbol {
        library: "Device",
        name: "D_Schottky",
        upstream_path: "symbols/Device.kicad_symdir/D_Schottky.kicad_sym",
        sha256: "4618d1d395991ad2eecf6d39b27d42b447347fb69aeafcb02d741552bb5dc70f",
        text: include_str!(
            "../../../library/common/symbols/Device.kicad_symdir/D_Schottky.kicad_sym"
        ),
    },
    EmbeddedSymbol {
        library: "Device",
        name: "D_Zener",
        upstream_path: "symbols/Device.kicad_symdir/D_Zener.kicad_sym",
        sha256: "138a686e82ce947e4209933f52e036ed5613027e4b8d3d02c685990ec0fd59fe",
        text: include_str!("../../../library/common/symbols/Device.kicad_symdir/D_Zener.kicad_sym"),
    },
    EmbeddedSymbol {
        library: "Device",
        name: "L",
        upstream_path: "symbols/Device.kicad_symdir/L.kicad_sym",
        sha256: "ea666fa611b3d896b47a0d12a8f2975511f696384535d3cc85bd039fb9259042",
        text: include_str!("../../../library/common/symbols/Device.kicad_symdir/L.kicad_sym"),
    },
    EmbeddedSymbol {
        library: "Device",
        name: "LED",
        upstream_path: "symbols/Device.kicad_symdir/LED.kicad_sym",
        sha256: "e85b6faf1f41fab98385fbaf44f9cbb87ca7f79c4948d6dba92c73a733db5982",
        text: include_str!("../../../library/common/symbols/Device.kicad_symdir/LED.kicad_sym"),
    },
    EmbeddedSymbol {
        library: "Device",
        name: "R",
        upstream_path: "symbols/Device.kicad_symdir/R.kicad_sym",
        sha256: "db1dd3eb60dbcc9e239d107e2d123ee253aefdd841186076e9df39444d4e11c7",
        text: include_str!("../../../library/common/symbols/Device.kicad_symdir/R.kicad_sym"),
    },
    EmbeddedSymbol {
        library: "Diode",
        name: "1N4001",
        upstream_path: "symbols/Diode.kicad_symdir/1N4001.kicad_sym",
        sha256: "344b1e29dd03b2df38f31cdd4c44adf4a2623c594d08c5a740f8026d70660d95",
        text: include_str!("../../../library/common/symbols/Diode.kicad_symdir/1N4001.kicad_sym"),
    },
    EmbeddedSymbol {
        library: "Diode",
        name: "1N4007",
        upstream_path: "symbols/Diode.kicad_symdir/1N4007.kicad_sym",
        sha256: "fcf4d65cc82a85f2b0001dc787e01547e5a6b1fc871db5221127baba94d94a8f",
        text: include_str!("../../../library/common/symbols/Diode.kicad_symdir/1N4007.kicad_sym"),
    },
    EmbeddedSymbol {
        library: "Diode",
        name: "1N4148W",
        upstream_path: "symbols/Diode.kicad_symdir/1N4148W.kicad_sym",
        sha256: "305682d8d0791ad765002dae1248e8d09ffb483a4c7f9eb6edb5ee2df4d7e620",
        text: include_str!("../../../library/common/symbols/Diode.kicad_symdir/1N4148W.kicad_sym"),
    },
    EmbeddedSymbol {
        library: "Diode",
        name: "SB120",
        upstream_path: "symbols/Diode.kicad_symdir/SB120.kicad_sym",
        sha256: "c90276110eb99eff8d64cbc6a4892872f67447a32c35537222a87f0ff062d1a3",
        text: include_str!("../../../library/common/symbols/Diode.kicad_symdir/SB120.kicad_sym"),
    },
    EmbeddedSymbol {
        library: "Diode",
        name: "SS14",
        upstream_path: "symbols/Diode.kicad_symdir/SS14.kicad_sym",
        sha256: "ec33d5d07426cc2ac44801667dc1fea6666048773931751a179c2ac78522fd3c",
        text: include_str!("../../../library/common/symbols/Diode.kicad_symdir/SS14.kicad_sym"),
    },
    EmbeddedSymbol {
        library: "Regulator_Linear",
        name: "AMS1117-3.3",
        upstream_path: "symbols/Regulator_Linear.kicad_symdir/AMS1117-3.3.kicad_sym",
        sha256: "d5d0e2a664b0f5a5bfadc07b821cc7796d0592283cff5a39eb7faac79fd25f8b",
        text: include_str!(
            "../../../library/common/symbols/Regulator_Linear.kicad_symdir/AMS1117-3.3.kicad_sym"
        ),
    },
    EmbeddedSymbol {
        library: "Regulator_Linear",
        name: "AP1117-15",
        upstream_path: "symbols/Regulator_Linear.kicad_symdir/AP1117-15.kicad_sym",
        sha256: "96e109b8667b858a9bd64177b19f858fc2894b9393fcf04d9ecacf3f0e5c154c",
        text: include_str!(
            "../../../library/common/symbols/Regulator_Linear.kicad_symdir/AP1117-15.kicad_sym"
        ),
    },
    EmbeddedSymbol {
        library: "Regulator_Linear",
        name: "L7805",
        upstream_path: "symbols/Regulator_Linear.kicad_symdir/L7805.kicad_sym",
        sha256: "914752c784fe6cec8995789f16ea83c34f0c78cc35cf14583a4eb1b65d9ed499",
        text: include_str!(
            "../../../library/common/symbols/Regulator_Linear.kicad_symdir/L7805.kicad_sym"
        ),
    },
    EmbeddedSymbol {
        library: "Switch",
        name: "SW_Push",
        upstream_path: "symbols/Switch.kicad_symdir/SW_Push.kicad_sym",
        sha256: "650beb4ee58eda52928926b1eb0ad8b11dedaacc9ad1334bb4d3a920c38c9814",
        text: include_str!("../../../library/common/symbols/Switch.kicad_symdir/SW_Push.kicad_sym"),
    },
    EmbeddedSymbol {
        library: "Timer",
        name: "NE555D",
        upstream_path: "symbols/Timer.kicad_symdir/NE555D.kicad_sym",
        sha256: "40b6f3455dea99ec9308e5a0eaffc20c41e6affed2e3647c306bda7d92c49242",
        text: include_str!("../../../library/common/symbols/Timer.kicad_symdir/NE555D.kicad_sym"),
    },
    EmbeddedSymbol {
        library: "Timer",
        name: "NE555P",
        upstream_path: "symbols/Timer.kicad_symdir/NE555P.kicad_sym",
        sha256: "c60a085301cf2afff8041a5ea01ef3600a885f1eff92f6c250f6be973dfb3526",
        text: include_str!("../../../library/common/symbols/Timer.kicad_symdir/NE555P.kicad_sym"),
    },
    EmbeddedSymbol {
        library: "Transistor_BJT",
        name: "MMBT3904",
        upstream_path: "symbols/Transistor_BJT.kicad_symdir/MMBT3904.kicad_sym",
        sha256: "71f89bd19f4a50d4983176933edfa82ea50f10686291c6ef98dd9382317e6ae6",
        text: include_str!(
            "../../../library/common/symbols/Transistor_BJT.kicad_symdir/MMBT3904.kicad_sym"
        ),
    },
    EmbeddedSymbol {
        library: "Transistor_BJT",
        name: "MMBT3906",
        upstream_path: "symbols/Transistor_BJT.kicad_symdir/MMBT3906.kicad_sym",
        sha256: "2d672d4bc32b30389f4040909981b7f813859cf9fbf81d4338acfe10b3fc348d",
        text: include_str!(
            "../../../library/common/symbols/Transistor_BJT.kicad_symdir/MMBT3906.kicad_sym"
        ),
    },
    EmbeddedSymbol {
        library: "Transistor_BJT",
        name: "Q_NPN_BEC",
        upstream_path: "symbols/Transistor_BJT.kicad_symdir/Q_NPN_BEC.kicad_sym",
        sha256: "759b9e634d5feee670543ba94ab905638c0b6ab68e1e7bcb88b1bf06d8274516",
        text: include_str!(
            "../../../library/common/symbols/Transistor_BJT.kicad_symdir/Q_NPN_BEC.kicad_sym"
        ),
    },
    EmbeddedSymbol {
        library: "Transistor_BJT",
        name: "Q_PNP_BEC",
        upstream_path: "symbols/Transistor_BJT.kicad_symdir/Q_PNP_BEC.kicad_sym",
        sha256: "ff789ffd945a968f94a77f5f4f7524d1fbe68d1070a3883eef318c37fd5510f3",
        text: include_str!(
            "../../../library/common/symbols/Transistor_BJT.kicad_symdir/Q_PNP_BEC.kicad_sym"
        ),
    },
    EmbeddedSymbol {
        library: "Transistor_FET",
        name: "2N7002",
        upstream_path: "symbols/Transistor_FET.kicad_symdir/2N7002.kicad_sym",
        sha256: "12f0895ef64e148ef00c1a7a696b014105081928729db65a5fd50cf84d6fb442",
        text: include_str!(
            "../../../library/common/symbols/Transistor_FET.kicad_symdir/2N7002.kicad_sym"
        ),
    },
    EmbeddedSymbol {
        library: "Transistor_FET",
        name: "AO3401A",
        upstream_path: "symbols/Transistor_FET.kicad_symdir/AO3401A.kicad_sym",
        sha256: "4364013951113ff79177b2f38b9a4b544ee3dc2d9ce7218a05a849324501a4c4",
        text: include_str!(
            "../../../library/common/symbols/Transistor_FET.kicad_symdir/AO3401A.kicad_sym"
        ),
    },
    EmbeddedSymbol {
        library: "Transistor_FET",
        name: "Q_NMOS_GSD",
        upstream_path: "symbols/Transistor_FET.kicad_symdir/Q_NMOS_GSD.kicad_sym",
        sha256: "00e9d626faf0e7630687d29a091eb4ce05b128e996476b57980d6c873bc411c7",
        text: include_str!(
            "../../../library/common/symbols/Transistor_FET.kicad_symdir/Q_NMOS_GSD.kicad_sym"
        ),
    },
    EmbeddedSymbol {
        library: "Transistor_FET",
        name: "TP0610T",
        upstream_path: "symbols/Transistor_FET.kicad_symdir/TP0610T.kicad_sym",
        sha256: "fefd6d6119f6401e36903d15db2828afd61514052ab749748c8118095199a04e",
        text: include_str!(
            "../../../library/common/symbols/Transistor_FET.kicad_symdir/TP0610T.kicad_sym"
        ),
    },
];

const MANIFEST: &str = include_str!("../../../library/common/manifest.toml");
const LICENSE_TEXT: &str = include_str!("../../../library/common/LICENSE.md");

/// Every user-facing symbol in pack one, as library and name pairs.
pub const COMMON_SYMBOL_SET: &[(&str, &str)] = &[
    ("Device", "R"),
    ("Device", "C"),
    ("Device", "C_Polarized"),
    ("Device", "L"),
    ("Device", "LED"),
    ("Device", "D"),
    ("Device", "D_Schottky"),
    ("Device", "D_Zener"),
    ("Device", "Crystal"),
    ("Switch", "SW_Push"),
    ("Connector_Generic", "Conn_01x02"),
    ("Connector_Generic", "Conn_01x03"),
    ("Connector_Generic", "Conn_01x04"),
    ("Connector_Generic", "Conn_01x06"),
    ("Connector_Generic", "Conn_01x08"),
    ("Connector_Generic", "Conn_02x03_Odd_Even"),
    ("Connector_Generic", "Conn_02x05_Odd_Even"),
    ("Transistor_BJT", "MMBT3904"),
    ("Transistor_BJT", "MMBT3906"),
    ("Transistor_FET", "2N7002"),
    ("Transistor_FET", "AO3401A"),
    ("Diode", "1N4148W"),
    ("Diode", "1N4007"),
    ("Diode", "SS14"),
    ("Regulator_Linear", "AMS1117-3.3"),
    ("Regulator_Linear", "L7805"),
    ("Amplifier_Operational", "LM358"),
    ("Amplifier_Operational", "LM324"),
    ("Comparator", "LM393"),
    ("Timer", "NE555D"),
    ("Timer", "NE555P"),
];

/// One row from `library/common/manifest.toml`.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct CommonManifestFile {
    /// Path relative to `library/common/`.
    pub path: String,
    /// SHA-256 hex digest of the file bytes.
    pub sha256: String,
}

/// Parsed `library/common/manifest.toml`.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct CommonManifest {
    /// Upstream collection tag.
    pub tag: String,
    /// Upstream collection commit.
    pub commit: String,
    /// Every shipped file and its digest.
    pub files: Vec<CommonManifestFile>,
}

/// The manifest file bytes embedded with the pack.
pub fn manifest_text() -> &'static str {
    MANIFEST
}

/// Read and parse the embedded manifest.
pub fn parse_manifest() -> Result<CommonManifest, SourceError> {
    toml::from_str(MANIFEST).map_err(|e| SourceError::Invalid(e.to_string()))
}

/// Path relative to `library/common/` and SHA-256 hex for each embedded symbol row.
pub fn embedded_symbol_manifest_rows() -> Vec<(&'static str, &'static str)> {
    EMBEDDED
        .iter()
        .map(|entry| (entry.upstream_path, entry.sha256))
        .collect()
}

/// Upstream licence text that ships beside the symbol files.
pub fn license_text() -> &'static str {
    LICENSE_TEXT
}

fn find_embedded(library: &str, name: &str) -> Option<&'static EmbeddedSymbol> {
    EMBEDDED
        .iter()
        .find(|e| e.library == library && e.name == name)
}

fn upstream_path(library: &str, name: &str) -> String {
    format!("symbols/{library}.kicad_symdir/{name}.kicad_sym")
}

fn provenance(entry: &EmbeddedSymbol) -> Provenance {
    Provenance {
        source_id: COMMON_SYMBOLS_ID.into(),
        source_name: COMMON_SYMBOLS_NAME.into(),
        kind: CadKind::Symbol,
        upstream_path: entry.upstream_path.into(),
        blob_id: entry.sha256.into(),
        commit_id: COMMON_SYMBOLS_COMMIT.into(),
        license_name: LICENSE_NAME.into(),
        license_url: LICENSE_URL.into(),
        attribution: "KiCad library contributors".into(),
    }
}

/// Serves embedded common symbols with no network or disk reads.
#[derive(Clone, Copy, Debug, Default)]
pub struct CommonSymbolsSource;

/// A shared [`CommonSymbolsSource`] for callers that only need read access.
pub fn common_symbols_source() -> CommonSymbolsSource {
    CommonSymbolsSource
}

impl CommonSymbolsSource {
    /// Load one symbol from the pack, joining parent files when the source declares `extends`.
    pub fn load_symbol(
        &self,
        library: &str,
        name: &str,
    ) -> Result<(SymbolDefinition, Vec<Provenance>), SourceError> {
        let reference = CadRef::new(CadKind::Symbol, library, name)?;
        read_symbol_with_parents(self, &reference)
    }
}

/// Contract: crates/library/src/cad.rs
impl CadSource for CommonSymbolsSource {
    fn id(&self) -> &str {
        COMMON_SYMBOLS_ID
    }

    fn name(&self) -> &str {
        COMMON_SYMBOLS_NAME
    }

    fn license(&self) -> LicenseInfo {
        LicenseInfo {
            name: LICENSE_NAME.into(),
            url: LICENSE_URL.into(),
            terms_note: "Boards and project files that use these parts carry no licence duty. \
                Sharing the library files themselves needs this credit and the licence text."
                .into(),
        }
    }

    fn attribution(&self) -> Attribution {
        Attribution {
            text: "Common symbols pack: KiCad library contributors, CC-BY-SA 4.0".into(),
            url: LICENSE_URL.into(),
        }
    }

    fn list_libraries(&self, kind: CadKind) -> Result<Vec<String>, SourceError> {
        if kind != CadKind::Symbol {
            return Ok(Vec::new());
        }
        let mut libs: Vec<String> = COMMON_SYMBOL_SET
            .iter()
            .map(|(library, _)| (*library).to_owned())
            .collect();
        libs.sort();
        libs.dedup();
        Ok(libs)
    }

    fn list_entries(&self, kind: CadKind, library: &str) -> Result<Vec<CadRef>, SourceError> {
        if kind != CadKind::Symbol {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        for (lib, name) in COMMON_SYMBOL_SET {
            if *lib != library {
                continue;
            }
            out.push(CadRef::new(CadKind::Symbol, lib, name)?);
        }
        Ok(out)
    }

    fn search(&self, kind: CadKind, query: &str) -> Result<Vec<CadRef>, SourceError> {
        if kind != CadKind::Symbol {
            return Ok(Vec::new());
        }
        let q = query.trim().to_ascii_lowercase();
        if q.is_empty() {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        for (library, name) in COMMON_SYMBOL_SET {
            if name.to_ascii_lowercase().contains(&q) || library.to_ascii_lowercase().contains(&q) {
                out.push(CadRef::new(CadKind::Symbol, library, name)?);
            }
        }
        Ok(out)
    }

    fn fetch(&self, cad_ref: &CadRef) -> Result<CadFile, SourceError> {
        cad_ref.check()?;
        if cad_ref.kind != CadKind::Symbol {
            return Err(SourceError::Invalid(
                "only symbols are embedded in this pack".into(),
            ));
        }
        let entry = find_embedded(&cad_ref.library, &cad_ref.name).ok_or_else(|| {
            SourceError::NotFound(format!("{} {}", cad_ref.library, cad_ref.name))
        })?;
        let digest = sha256_hex(entry.text.as_bytes());
        if digest != entry.sha256 {
            return Err(SourceError::Invalid(
                "an embedded symbol no longer matches its manifest hash".into(),
            ));
        }
        let path = upstream_path(&cad_ref.library, &cad_ref.name);
        if path != entry.upstream_path {
            return Err(SourceError::Invalid("embedded path mismatch".into()));
        }
        let resolved = cad_ref.clone().with_revision(entry.sha256)?;
        Ok(CadFile {
            cad_ref: resolved,
            bytes: entry.text.as_bytes().to_vec(),
            provenance: provenance(entry),
        })
    }
}
