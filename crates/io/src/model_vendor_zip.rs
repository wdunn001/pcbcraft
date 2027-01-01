//! Extract the first STEP file from a vendor parts archive dropped on import.
use crate::model_load::{MAX_MODEL_BYTES, ModelError};
use pcbcraft_library::zip_read::read_zip;

fn is_step_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".step") || lower.ends_with(".stp")
}

/// Read a zip archive and return the first STEP entry name and bytes, in path order.
pub fn first_step_from_vendor_zip(bytes: &[u8]) -> Result<(String, Vec<u8>), ModelError> {
    if bytes.len() > MAX_MODEL_BYTES {
        return Err(ModelError(
            "the vendor archive is over the size limit".into(),
        ));
    }
    read_zip(bytes, is_step_name)
        .map_err(ModelError)?
        .into_iter()
        .min_by(|a, b| a.name.cmp(&b.name))
        .map(|e| (e.name, e.data))
        .ok_or_else(|| ModelError("the vendor archive holds no STEP file".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::zip_entries;

    #[test]
    fn vendor_zip_returns_the_first_step_in_name_order() -> Result<(), String> {
        let zip = zip_entries(&[
            ("readme.txt".into(), b"hi".to_vec()),
            ("parts/B.stp".into(), b"STEP-B".to_vec()),
            ("parts/A.step".into(), b"STEP-A".to_vec()),
        ])
        .map_err(|e| e.to_string())?;
        let (name, body) = first_step_from_vendor_zip(&zip).map_err(|e| e.0)?;
        assert_eq!(name, "parts/A.step");
        assert_eq!(body, b"STEP-A");
        Ok(())
    }
}
