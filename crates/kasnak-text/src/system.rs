//! System font discovery and loading (desktop only; not compiled for `wasm32`).
//!
//! The font database is built once (`fontdb::Database::load_system_fonts`, which scans the
//! platform font directories) and kept for the life of the process. Font files are read
//! once per resolved face and cached in memory; parsing a face from cached bytes is cheap.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use kasnak_core::{Error, Result};

/// Raw bytes of one font face plus how to use it.
#[derive(Debug)]
pub(crate) struct FaceData {
    pub bytes: Vec<u8>,
    pub index: u32,
    /// Italic was requested but the family has no italic face: slant the outlines.
    pub synthetic_italic: bool,
}

fn database() -> &'static fontdb::Database {
    static DB: OnceLock<fontdb::Database> = OnceLock::new();
    DB.get_or_init(|| {
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        db
    })
}

/// Sorted (case-insensitively), de-duplicated family names of the installed fonts.
pub(crate) fn families() -> Vec<String> {
    static FAMILIES: OnceLock<Vec<String>> = OnceLock::new();
    FAMILIES
        .get_or_init(|| {
            let mut names: Vec<String> = database()
                .faces()
                .filter_map(|f| f.families.first().map(|(name, _)| name.trim().to_string()))
                .filter(|n| !n.is_empty() && !n.starts_with('.'))
                .collect();
            names.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b)));
            names.dedup();
            names
        })
        .clone()
}

type CacheKey = (String, bool, bool);

fn cache() -> &'static Mutex<HashMap<CacheKey, Arc<FaceData>>> {
    static CACHE: OnceLock<Mutex<HashMap<CacheKey, Arc<FaceData>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Resolve a family (case-insensitive) and style to the best matching installed face.
pub(crate) fn load(family: &str, bold: bool, italic: bool) -> Result<Arc<FaceData>> {
    let key = (family.trim().to_lowercase(), bold, italic);
    if let Some(hit) = cache().lock().ok().and_then(|c| c.get(&key).cloned()) {
        return Ok(hit);
    }
    let db = database();
    let wanted = family.trim();
    // fontdb matches family names exactly; find the canonical spelling first.
    let canonical = db
        .faces()
        .flat_map(|f| f.families.iter().map(|(n, _)| n.as_str()))
        .find(|n| *n == wanted)
        .or_else(|| {
            db.faces()
                .flat_map(|f| f.families.iter().map(|(n, _)| n.as_str()))
                .find(|n| n.eq_ignore_ascii_case(wanted) || n.to_lowercase() == wanted.to_lowercase())
        })
        .ok_or_else(|| Error::Invalid(format!("font family \"{wanted}\" is not installed on this system")))?;
    let query = fontdb::Query {
        families: &[fontdb::Family::Name(canonical)],
        weight: if bold { fontdb::Weight::BOLD } else { fontdb::Weight::NORMAL },
        stretch: fontdb::Stretch::Normal,
        style: if italic { fontdb::Style::Italic } else { fontdb::Style::Normal },
    };
    let id = db
        .query(&query)
        .ok_or_else(|| Error::Invalid(format!("no usable face in font family \"{wanted}\"")))?;
    let info = db.face(id).ok_or_else(|| Error::Other("font database lookup failed".into()))?;
    let synthetic_italic = italic && info.style == fontdb::Style::Normal;
    let (bytes, index) = db
        .with_face_data(id, |data, index| (data.to_vec(), index))
        .ok_or_else(|| Error::Io(format!("could not read the font file for \"{wanted}\"")))?;
    let face = Arc::new(FaceData { bytes, index, synthetic_italic });
    if let Ok(mut c) = cache().lock() {
        c.insert(key, face.clone());
    }
    Ok(face)
}
