//! # kasnak-text
//!
//! Lettering (owned by the **text team**): resolves fonts installed on the user's system,
//! shapes text, places glyphs on baselines (straight, arc, circle, path) and converts glyph
//! outlines into embroidery objects (satin for narrow strokes, fill for wide areas, run for
//! tiny text). See `PLAN.md` §6.11.
//!
//! Fonts are never bundled or redistributed by this crate; user fonts are converted locally.
//!
//! ## Frozen public API (do not change signatures without the PM)
//! - [`expand_text`], [`system_font_families`]

use kasnak_core::{Error, Object, Result};

/// Expand a `Shape::Text` object into glyph objects.
///
/// Returned objects use the text object's `thread`, `locks` and `transform`, and are in the
/// text object's local coordinates (the transform is applied later by the stitch generator).
/// The text is laid out so its baseline anchor is at the origin.
pub fn expand_text(object: &Object) -> Result<Vec<Object>> {
    let _ = object;
    Err(Error::NotImplemented("kasnak-text::expand_text"))
}

/// Font family names available on this system, sorted and de-duplicated.
/// Always empty on `wasm32` (no system font access in browsers).
pub fn system_font_families() -> Vec<String> {
    Vec::new()
}

/// Names of the built-in Kasnak fonts (`FontRef::Builtin { name }`), default first
/// (`kasnak_core::DEFAULT_BUILTIN_FONT`).
pub fn builtin_font_names() -> Vec<String> {
    vec![kasnak_core::DEFAULT_BUILTIN_FONT.to_string()]
}
