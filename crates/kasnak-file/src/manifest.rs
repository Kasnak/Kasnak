//! `manifest.json`: identifies a `.kas` container and its format version.

use crate::{FORMAT_ID, KAS_VERSION, KasMetadata};
use kasnak_core::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Contents of `manifest.json`.
///
/// ```json
/// { "format": "kasnak-design", "version": 1, "min_reader_version": 1,
///   "app": "kasnak 0.1.0", "created": "2026-10-17T12:00:00Z" }
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    /// Always `"kasnak-design"`.
    pub format: String,
    /// Format version of `design.json` (integer, see [`KAS_VERSION`]).
    pub version: u32,
    /// Oldest reader version that can open this file safely. A file with a newer `version`
    /// but `min_reader_version <= KAS_VERSION` only adds optional data and is opened (unknown
    /// fields are preserved). Missing = same as `version`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_reader_version: Option<u32>,
    /// Application that wrote the file, e.g. `"kasnak 0.1.0"`.
    #[serde(default)]
    pub app: String,
    /// When the file was written (RFC 3339, UTC), if known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created: Option<String>,
    /// Design summary for file browsers and library views (optional; see [`KasMetadata`]).
    /// A malformed section is ignored member by member instead of failing the load.
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "crate::metadata::lenient")]
    pub metadata: Option<KasMetadata>,
    /// Members this version does not know; kept so they survive load → save.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Manifest {
    /// Manifest for a file written now by this version of Kasnak.
    pub fn current(created: Option<String>) -> Manifest {
        Manifest {
            format: FORMAT_ID.into(),
            version: KAS_VERSION,
            min_reader_version: Some(KAS_VERSION),
            app: format!("kasnak {}", env!("CARGO_PKG_VERSION")),
            created,
            metadata: None,
            extra: Map::new(),
        }
    }

    /// Parse `manifest.json` bytes.
    pub fn parse(bytes: &[u8]) -> Result<Manifest> {
        serde_json::from_slice(bytes)
            .map_err(|e| Error::Parse(format!("invalid manifest.json in .kas file: {e}")))
    }

    /// Check that this manifest describes a design file this version can read and return the
    /// version whose migrations must run (`version`, or [`KAS_VERSION`] for compatible newer
    /// files).
    pub fn readable_version(&self) -> Result<u32> {
        if self.format != FORMAT_ID {
            return Err(Error::Parse(format!(
                "not a Kasnak design file (manifest format is {:?}, expected {FORMAT_ID:?})",
                self.format
            )));
        }
        if self.version == 0 {
            return Err(Error::Parse("invalid .kas manifest: format version 0".into()));
        }
        if self.version > KAS_VERSION {
            let min = self.min_reader_version.unwrap_or(self.version);
            if min > KAS_VERSION {
                let app = if self.app.is_empty() { String::new() } else { format!("{}, ", self.app) };
                return Err(Error::Unsupported(format!(
                    "this design was saved by a newer version of Kasnak ({app}file format version {}); \
                     this version reads file format version {KAS_VERSION} and older. Please update \
                     Kasnak to open it.",
                    self.version
                )));
            }
            return Ok(KAS_VERSION);
        }
        Ok(self.version)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_roundtrip() {
        let m = Manifest::current(Some("2026-10-17T00:00:00Z".into()));
        let json = serde_json::to_string(&m).unwrap();
        assert!(json.contains("\"format\":\"kasnak-design\""));
        assert!(json.contains("\"version\":1"));
        let back = Manifest::parse(json.as_bytes()).unwrap();
        assert_eq!(back, m);
        assert_eq!(back.readable_version().unwrap(), 1);
    }

    #[test]
    fn version_rules() {
        let mut m = Manifest::current(None);
        m.version = KAS_VERSION + 1;
        m.min_reader_version = None;
        let err = m.readable_version().unwrap_err();
        assert!(matches!(err, Error::Unsupported(_)), "{err}");
        assert!(err.to_string().contains("newer"), "{err}");
        m.min_reader_version = Some(KAS_VERSION);
        assert_eq!(m.readable_version().unwrap(), KAS_VERSION);
        m.version = 0;
        assert!(m.readable_version().is_err());
        let mut other = Manifest::current(None);
        other.format = "something-else".into();
        assert!(matches!(other.readable_version(), Err(Error::Parse(_))));
    }

    #[test]
    fn unknown_members_are_kept() {
        let m =
            Manifest::parse(br#"{"format":"kasnak-design","version":1,"app":"x","future":{"a":1}}"#).unwrap();
        assert_eq!(m.extra.get("future"), Some(&serde_json::json!({"a":1})));
        assert_eq!(m.created, None);
    }
}
