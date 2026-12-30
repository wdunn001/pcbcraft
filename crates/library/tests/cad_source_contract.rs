//! CadSource contract checks on shipped sources.
mod common;

use common::Boxed;
use pcbcraft_library::cad::{
    CadKind, CadSourceContractProbe, check_cad_source_contract,
    check_cad_source_contract_with_probe,
};
use pcbcraft_library::cad_cache::CadCache;
use pcbcraft_library::common::common_symbols_source;
use pcbcraft_library::open_library::OpenLibrarySource;

fn open_library_source(rec: &common::Recorded) -> OpenLibrarySource {
    OpenLibrarySource::new(Box::new(rec.clone()), CadCache::in_memory())
        .with_clock(Box::new(|| 1_000))
}

#[test]
fn a_listed_cad_entry_can_be_fetched_and_is_credited() -> Result<(), Boxed> {
    check_cad_source_contract(&common_symbols_source()).map_err(|error| error.to_string())?;
    let rec = common::Recorded::new()?;
    let source = open_library_source(&rec);
    let probe = CadSourceContractProbe {
        kind: CadKind::Symbol,
        library: "Device".into(),
    };
    check_cad_source_contract_with_probe(&source, Some(&probe))
        .map_err(|error| error.to_string())?;
    Ok(())
}
