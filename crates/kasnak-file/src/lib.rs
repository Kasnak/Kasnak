//! # kasnak-file
//!
//! Kasnak's native files (owned by the **io team**): `.kas` design files (zip container with
//! `manifest.json`, `design.json`, `preview.png`, `assets/`), versioning and migrations.
//! See `PLAN.md` §8.
//!
//! ## Frozen public API (do not change signatures without the PM)
//! - [`save_kas`], [`load_kas`]

use kasnak_core::{Design, Result};

/// Serialise a design to `.kas` bytes. `preview_png` is stored as `preview.png` when given.
pub fn save_kas(design: &Design, preview_png: Option<&[u8]>) -> Result<Vec<u8>> {
    // PLACEHOLDER: plain JSON until the io team implements the zip container.
    let _ = preview_png;
    Ok(serde_json::to_vec_pretty(design)?)
}

/// Load a design from `.kas` bytes (runs migrations for older versions).
pub fn load_kas(bytes: &[u8]) -> Result<Design> {
    Ok(serde_json::from_slice(bytes)?)
}
