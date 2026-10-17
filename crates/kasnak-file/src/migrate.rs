//! Migrations of `design.json` between format versions.
//!
//! Migrations work on the raw JSON ([`serde_json::Value`]) **before** it is deserialised, so
//! they can rename, move or restructure members freely. `MIGRATIONS[n]` upgrades version `n`
//! to `n + 1`; [`migrate`] runs the chain from the file's version up to [`KAS_VERSION`].
//!
//! Version 0 is the legacy development format: a bare `Design` JSON document without a zip
//! container (written by early placeholder builds).
//!
//! To add version 2: bump [`KAS_VERSION`] (and `kasnak_core::DESIGN_FORMAT_VERSION`), append
//! `v1_to_v2` here, add a test with a v1 fixture, and document the change in
//! `docs/formats/kas.md`.

use crate::KAS_VERSION;
use kasnak_core::{Error, Result};
use serde_json::Value;

type Migration = fn(&mut Value) -> Result<()>;

/// `MIGRATIONS[n]` migrates `design.json` from version `n` to `n + 1`.
const MIGRATIONS: &[Migration] = &[v0_to_v1];

/// Run all migrations from `from` up to [`KAS_VERSION`].
pub(crate) fn migrate(value: &mut Value, from: u32) -> Result<()> {
    if from > KAS_VERSION {
        return Err(Error::Unsupported(format!("cannot migrate design.json from version {from}")));
    }
    for v in from..KAS_VERSION {
        let step = MIGRATIONS
            .get(v as usize)
            .ok_or_else(|| Error::Other(format!("missing .kas migration from version {v}")))?;
        step(value)?;
    }
    Ok(())
}

/// v0 (bare design JSON) → v1 (zip container). The schema of the design itself is unchanged;
/// only check that the document is a JSON object that looks like a design.
fn v0_to_v1(value: &mut Value) -> Result<()> {
    let obj = value
        .as_object()
        .ok_or_else(|| Error::Parse("not a Kasnak design: the JSON document is not an object".into()))?;
    const KNOWN: [&str; 4] = ["meta", "settings", "palette", "objects"];
    if !KNOWN.iter().any(|k| obj.contains_key(*k)) {
        return Err(Error::Parse(
            "not a Kasnak design: the JSON document has none of meta, settings, palette, objects".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn chain_matches_version() {
        assert_eq!(MIGRATIONS.len(), KAS_VERSION as usize);
        assert_eq!(KAS_VERSION, kasnak_core::DESIGN_FORMAT_VERSION);
    }

    #[test]
    fn v0_checks_shape() {
        let mut ok = json!({"objects": []});
        migrate(&mut ok, 0).unwrap();
        assert_eq!(ok, json!({"objects": []}));
        assert!(migrate(&mut json!([1, 2]), 0).is_err());
        assert!(migrate(&mut json!({"foo": 1}), 0).is_err());
        // Current version: nothing to do.
        let mut any = json!({"foo": 1});
        migrate(&mut any, KAS_VERSION).unwrap();
        assert!(migrate(&mut any, KAS_VERSION + 1).is_err());
    }
}
