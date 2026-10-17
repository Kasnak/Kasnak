//! # kasnak-text
//!
//! Lettering (owned by the **text team**): turns a `Shape::Text` object into ordinary
//! embroidery objects (one per pen stroke or glyph outline) that `kasnak-stitch` sews.
//! See `PLAN.md` §6.11 and `docs/engine/lettering.md`.
//!
//! ## Fonts
//! - **Built-in stroke fonts** (`FontRef::Builtin`: `kasnak-sans` (default, geometric) and
//!   `kasnak-block` (squared)): original single-line designs shipped in the binary (GPL,
//!   no third-party font data; ASCII, Turkish, Latin-1 and most Latin Extended-A). Every
//!   stroke becomes an **open** `Shape::Path` (the satin centre line) sewn as
//!   `StitchKind::Satin` with `SatinParams::width` derived from the height and weight, or
//!   as a running/bean stitch for tiny text. Available on every target, including the web.
//! - **System fonts** (`FontRef::System`, desktop only): discovered with `fontdb`, shaped
//!   with `rustybuzz` (kerning, ligatures, marks), outlines converted to **closed**
//!   `Shape::Path` objects (holes as subpaths) sewn as satin, fill or run. Fonts are read
//!   locally at runtime and never bundled or redistributed.
//! - `FontRef::Embedded` is not supported yet (`Error::Unsupported`).
//!
//! ## Layout
//! Lines split at `\n`, `line_spacing × height_mm` apart; `letter_spacing` (mm) between
//! clusters; `align` relative to the origin, which is the baseline anchor of the first line.
//! Baselines: straight, arc (anchor on the arc's apex), circle (centred on the origin) and
//! any path (glyphs placed by arc length and rotated to the local direction).
//!
//! ## Output
//! Glyph objects are in the text object's local coordinates and copy its `thread`,
//! `locks`, `underlay`, `visible` flag and `transform` (the stitch generator applies the
//! transform). They get fresh ids and names like `Text "A"`.
//!
//! ## Frozen public API (do not change signatures without the PM)
//! - [`expand_text`], [`system_font_families`], [`builtin_font_names`]

mod builtin;
mod layout;
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
mod outline;
mod stroke;
#[cfg(not(target_arch = "wasm32"))]
mod system;

use kasnak_core::{Error, FontRef, Object, Result, Shape, StitchKind, TextSpec};

pub use outline::{AUTO_SATIN_MAX_WIDTH_MM, GLYPH_FILL_ANGLE_DEG, TINY_OUTLINE_TEXT_MM};
pub use stroke::{
    MAX_SATIN_WIDTH_MM, MAX_SATIN_WIDTH_RATIO, MIN_SATIN_WIDTH_MM, SATIN_WIDTH_RATIO, TINY_STROKE_TEXT_MM,
};

/// Longest text accepted by [`expand_text`] (characters).
pub const MAX_TEXT_CHARS: usize = 10_000;

/// Expand a `Shape::Text` object into glyph objects.
///
/// Returned objects use the text object's `thread`, `locks` and `transform`, and are in the
/// text object's local coordinates (the transform is applied later by the stitch generator).
/// The text is laid out so its baseline anchor is at the origin.
///
/// Empty (or white-space only) text gives `Ok(vec![])`. Characters missing from a built-in
/// font are drawn as a box. Errors: not a text object, invalid sizes or baseline,
/// unknown built-in font, system font not installed (or not available on this platform),
/// embedded fonts (not supported yet).
pub fn expand_text(object: &Object) -> Result<Vec<Object>> {
    let Shape::Text(spec) = &object.shape else {
        return Err(Error::Invalid("expand_text: the object is not a text object".into()));
    };
    validate(spec)?;
    let text: String = spec.text.chars().filter(|&c| c != '\r').collect();
    if text.trim().is_empty() {
        return Ok(Vec::new());
    }
    let lines = match &spec.font {
        FontRef::Builtin { name } => {
            let font = builtin::font(name)
                .ok_or_else(|| Error::Invalid(format!("unknown built-in font \"{name}\"")))?;
            stroke::shape_lines(font, &text, spec)
        }
        FontRef::System { family, bold, italic } => shape_system(family, *bold, *italic, &text, spec)?,
        FontRef::Embedded { asset } => {
            return Err(Error::Unsupported(format!(
                "embedded fonts are not supported yet (font asset \"{asset}\")"
            )));
        }
    };
    let placements = layout::place_lines(&lines, spec)?;

    let mut out = Vec::new();
    for (line, placed) in lines.iter().zip(&placements) {
        for (glyph, pl) in line.iter().zip(placed) {
            for part in &glyph.parts {
                let mut stitch = part.stitch.clone();
                if let StitchKind::Fill(f) = &mut stitch {
                    f.angle_deg = normalize_degrees(f.angle_deg + pl.rotation.to_degrees());
                }
                let mut o = Object::new(
                    Shape::Path { path: part.path.transform(&pl.transform) },
                    stitch,
                    object.thread,
                )
                .with_name(format!("Text \"{}\"", glyph.label));
                o.transform = object.transform;
                o.underlay = object.underlay.clone();
                o.locks = object.locks.clone();
                o.visible = object.visible;
                out.push(o);
            }
        }
    }
    Ok(out)
}

#[cfg(not(target_arch = "wasm32"))]
fn shape_system(
    family: &str,
    bold: bool,
    italic: bool,
    text: &str,
    spec: &TextSpec,
) -> Result<Vec<layout::ShapedLine>> {
    let face = system::load(family, bold, italic)?;
    outline::shape_lines(&face.bytes, face.index, face.synthetic_italic, text, spec)
}

#[cfg(target_arch = "wasm32")]
fn shape_system(
    family: &str,
    _bold: bool,
    _italic: bool,
    _text: &str,
    _spec: &TextSpec,
) -> Result<Vec<layout::ShapedLine>> {
    Err(Error::Unsupported(format!(
        "system fonts are not available in the web edition (font \"{family}\"); use a built-in font"
    )))
}

fn validate(spec: &TextSpec) -> Result<()> {
    let finite_pos = |v: f64| v.is_finite() && v > 0.0;
    if !finite_pos(spec.height_mm) || spec.height_mm > 2000.0 {
        return Err(Error::Invalid(format!(
            "text height must be between 0 and 2000 mm, got {}",
            spec.height_mm
        )));
    }
    if !finite_pos(spec.weight) || spec.weight > 10.0 {
        return Err(Error::Invalid(format!("text weight must be between 0 and 10, got {}", spec.weight)));
    }
    if !spec.letter_spacing.is_finite() || !spec.line_spacing.is_finite() {
        return Err(Error::Invalid("letter and line spacing must be finite numbers".into()));
    }
    if spec.text.chars().count() > MAX_TEXT_CHARS {
        return Err(Error::Invalid(format!("text is longer than {MAX_TEXT_CHARS} characters")));
    }
    Ok(())
}

fn normalize_degrees(a: f64) -> f64 {
    let a = a.rem_euclid(360.0);
    if a > 180.0 { a - 360.0 } else { a }
}

/// Font family names available on this system, sorted and de-duplicated.
/// Always empty on `wasm32` (no system font access in browsers).
///
/// The first call scans the system font directories (can take a moment); the result is
/// cached for the life of the process.
pub fn system_font_families() -> Vec<String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        system::families()
    }
    #[cfg(target_arch = "wasm32")]
    {
        Vec::new()
    }
}

/// Names of the built-in Kasnak fonts (`FontRef::Builtin { name }`), default first
/// (`kasnak_core::DEFAULT_BUILTIN_FONT`).
pub fn builtin_font_names() -> Vec<String> {
    builtin::FONT_NAMES.iter().map(|s| s.to_string()).collect()
}

/// Characters covered by a built-in font (sorted), or `None` for an unknown font name.
/// Other characters are drawn as a box; combining accents (U+0300 block) are attached to
/// the preceding letter.
pub fn builtin_font_chars(name: &str) -> Option<Vec<char>> {
    builtin::font(name).map(|f| f.chars())
}

#[cfg(test)]
mod tests;
