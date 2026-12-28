//! Recorded open-library answers; no live host.
use pcbcraft_library::cad::{CadKind, Provenance};
use pcbcraft_library::cad_cache::CadCache;
use pcbcraft_library::online_update::{
    blob_revision_changed, cad_ref_from_upstream, current_blob_id, open_sku_from_upstream,
};
use pcbcraft_library::open_library::OpenLibrarySource;
use pcbcraft_library::sources::SourceError;
mod common;
use common::{Boxed, Recorded};

#[test]
fn open_sku_from_upstream_paths_round_trip() -> Result<(), SourceError> {
    assert_eq!(
        open_sku_from_upstream(CadKind::Symbol, "Device.kicad_symdir/R.kicad_sym").as_deref(),
        Some("Device/R")
    );
    assert_eq!(
        open_sku_from_upstream(
            CadKind::Footprint,
            "Resistor_SMD.pretty/R_0603_1608Metric.kicad_mod"
        )
        .as_deref(),
        Some("footprint:Resistor_SMD/R_0603_1608Metric")
    );
    Ok(())
}

#[test]
fn blob_revision_changed_needs_two_non_empty_ids() {
    assert!(blob_revision_changed("a", "b"));
    assert!(!blob_revision_changed("", "b"));
    assert!(!blob_revision_changed("a", ""));
    assert!(!blob_revision_changed("same", "same"));
}

#[test]
fn current_blob_id_reads_the_recorded_listing() -> Result<(), Boxed> {
    let rec = Recorded::new()?;
    let source =
        OpenLibrarySource::new(Box::new(rec), CadCache::in_memory()).with_clock(Box::new(|| 1_000));
    let mut p = Provenance {
        source_id: "open-library".into(),
        source_name: "Open library".into(),
        kind: CadKind::Symbol,
        upstream_path: "Device.kicad_symdir/R.kicad_sym".into(),
        blob_id: "stale".into(),
        commit_id: String::new(),
        license_name: "CC-BY-SA 4.0".into(),
        license_url: "https://example.com/".into(),
        attribution: String::new(),
    };
    let parsed = Provenance::parse_notice(&p.notice())?;
    let live = current_blob_id(&source, &parsed)?;
    assert_eq!(live, "7518db51e6f8580ceaae96208b4cad1e8065c66b");
    assert!(blob_revision_changed(&p.blob_id, &live));
    p.blob_id = live.clone();
    let parsed = Provenance::parse_notice(&p.notice())?;
    let again = current_blob_id(&source, &parsed)?;
    assert!(!blob_revision_changed(&p.blob_id, &again));
    assert_eq!(cad_ref_from_upstream(&parsed)?.name, "R");
    Ok(())
}
