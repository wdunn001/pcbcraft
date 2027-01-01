//! Footprint datasheet source fields survive save, reopen and placement.
use pcbcraft_engine::{Error, Session};
use pcbcraft_library::FootprintDrawingView;
use serde_json::json;

fn smd_pad(number: &str, x: f64) -> serde_json::Value {
    json!({
        "number": number,
        "pad_type": "smd",
        "shape": "rect",
        "position": {"x": x, "y": 0.0},
        "rotation": 0.0,
        "size": {"x": 1.0, "y": 1.2},
        "layers": ["F.Cu", "F.Mask", "F.Paste"],
        "drill": null,
        "roundrect_ratio": null,
        "raw_source": ""
    })
}

#[test]
fn footprint_source_survives_save_open_and_placement() -> Result<(), Error> {
    let mut s = Session::default();
    s.execute(
        "library.footprint.upsert",
        json!({"definition": {
            "name": "Source_FP",
            "description": "",
            "keywords": "",
            "pads": [smd_pad("1", -1.0), smd_pad("2", 1.0)],
            "graphics": [],
            "source": {
                "document": "Example regulator datasheet",
                "page": 12,
                "view": "top"
            },
            "raw_source": "",
            "unsupported": [],
            "retained": []
        }}),
        None,
    )?;
    let dir = tempfile::tempdir().map_err(|e| Error::Invalid(e.to_string()))?;
    let path = dir.path().join("source.pcbcraft");
    pcbcraft_io::save(&s.project, &path).map_err(Error::Invalid)?;
    let loaded = pcbcraft_io::load(&path).map_err(Error::Invalid)?;
    let stored = loaded
        .library
        .footprints
        .iter()
        .find(|f| f.name == "Source_FP")
        .and_then(|f| f.source.as_ref())
        .ok_or_else(|| Error::Invalid("saved footprint lost its source".into()))?;
    assert_eq!(stored.document, "Example regulator datasheet");
    assert_eq!(stored.page, Some(12));
    assert_eq!(stored.view, FootprintDrawingView::Top);

    s.execute(
        "library.symbol.upsert",
        json!({"definition": {
            "name": "SourcePart",
            "reference": "U",
            "value": "SourcePart",
            "description": "",
            "keywords": "",
            "footprint": "Source_FP",
            "pins": [
                {
                    "number": "1",
                    "name": "~",
                    "position": {"x": 0.0, "y": 0.0},
                    "angle": 0.0,
                    "length": 2.54,
                    "electrical_type": "passive",
                    "unit": 1,
                    "body_style": 1,
                    "graphical_style": "line",
                    "visible": true
                },
                {
                    "number": "2",
                    "name": "~",
                    "position": {"x": 5.08, "y": 0.0},
                    "angle": 0.0,
                    "length": 2.54,
                    "electrical_type": "passive",
                    "unit": 1,
                    "body_style": 1,
                    "graphical_style": "line",
                    "visible": true
                }
            ],
            "graphics": [],
            "raw_source": "",
            "unsupported": []
        }}),
        None,
    )?;
    let out = s.execute(
        "part.place",
        json!({
            "target": "schematic",
            "name": "SourcePart",
            "position": {"x": 10.0, "y": 10.0}
        }),
        None,
    )?;
    let id = out["result"]["id"]
        .as_u64()
        .ok_or_else(|| Error::Invalid("part.place returned no id".into()))?;
    let placed = s
        .project
        .component(id)
        .and_then(|c| c.library_footprint.as_ref())
        .and_then(|lf| lf.definition.source.as_ref())
        .ok_or_else(|| Error::Invalid("placed part lost embedded footprint source".into()))?;
    assert_eq!(placed.view, FootprintDrawingView::Top);
    assert_eq!(placed.page, Some(12));
    Ok(())
}
