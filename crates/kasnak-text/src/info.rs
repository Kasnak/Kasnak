//! Font facts for the lettering UI (LT-15): name, kind, licence, characters and the
//! recommended cap-height range in which the font sews well.
//!
//! ## Size-range rule
//! A satin column narrower than [`MIN_COLUMN_MM`] sews poorly (the quality bar of D-47:
//! no columns below ~0.8 mm at 5 mm caps), and every lettering stroke should stay a satin
//! column, not a fill, inside the range. With `thin` / `thick` = the font's thinnest /
//! thickest stroke width as a fraction of the cap height (at weight 1):
//!
//! | kind | `min_height_mm` | `max_height_mm` |
//! |---|---|---|
//! | stroke (built-in satin fonts) | `max(TINY_STROKE_TEXT_MM, MIN_COLUMN_MM / thin)`, up to 0.5 mm | `MAX_SATIN_WIDTH_MM / thick`, down to 1 mm |
//! | outline (TrueType / OpenType) | `max(TINY_OUTLINE_TEXT_MM, MIN_COLUMN_MM / thin)`, up to 0.5 mm | `AUTO_SATIN_MAX_WIDTH_MM / thick`, down to 1 mm |
//!
//! The maximum is never below `min + 1`. Below the minimum the thinnest strokes become too
//! narrow (built-in fonts: wider than designed, closing counters; outline fonts: hairlines
//! become runs); above the maximum the widest strokes exceed the satin limit (built-in fonts:
//! columns stop growing; outline fonts: those strokes are filled with tatami).
//!
//! - Built-in stroke fonts `kasnak-sans` / `kasnak-block`: one stroke width,
//!   `SATIN_WIDTH_RATIO` (0.13) of the cap height → 6.5–53 mm.
//! - Outline fonts: stroke widths are measured on the skeleton of `H I O o n l e i` at a
//!   100 mm cap height (`kasnak_geom::skeleton`, radii along the middle 60 % of each branch,
//!   length weighted); `thin` = 10th percentile, `thick` = 90th percentile.

use std::sync::Arc;

use kasnak_core::{Error, FontRef, Result};
use serde::{Deserialize, Serialize};

use crate::outline::{AUTO_SATIN_MAX_WIDTH_MM, TINY_OUTLINE_TEXT_MM};
use crate::stroke::{MAX_SATIN_WIDTH_MM, SATIN_WIDTH_RATIO, TINY_STROKE_TEXT_MM};

/// Narrowest satin column (mm) the size-range rule allows (D-47 quality bar).
pub const MIN_COLUMN_MM: f64 = 0.8;

/// Cap height (mm) at which outline fonts are measured.
const MEASURE_CAP_MM: f64 = 100.0;
/// Skeleton grid cell for the measurement (mm at [`MEASURE_CAP_MM`]).
const MEASURE_CELL_MM: f64 = 0.5;
/// Characters whose stems are measured (those the font has).
const MEASURE_CHARS: &str = "HIOonlei";

/// How a font is sewn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FontKind {
    /// Centre-line strokes sewn as satin columns / runs (built-in embroidery fonts).
    Stroke,
    /// Glyph outlines sewn as fills and satin (TrueType / OpenType).
    Outline,
}

/// Style group of a font for pickers (TS `FontInfo.category`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FontCategory {
    Script,
    Serif,
    Sans,
    Block,
    /// Made for small text (4–6 mm capitals).
    Small,
    Other,
}

/// Facts about a font for the lettering UI (TS `FontInfo` in `@kasnak/engine-api`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FontInfo {
    pub name: String,
    /// Recommended capital height range (mm) for good sew-outs (see the module docs).
    pub min_height_mm: f64,
    pub max_height_mm: f64,
    /// Characters the font has (sorted).
    pub chars: Vec<char>,
    pub kind: FontKind,
    /// Licence of a bundled font (e.g. `SIL OFL 1.1`), `None` for system and user fonts.
    pub license: Option<String>,
    /// Style group for pickers: set for every built-in font; for system and user fonts guessed
    /// from the font's OS/2 classification (`Other` when it says nothing useful). `None` only
    /// in data from older engines.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<FontCategory>,
}

/// Facts about a font: name, kind, licence, characters and recommended size range.
///
/// Errors: unknown built-in font, system font not installed (`Error::Invalid`), system fonts
/// on the web and embedded fonts without the design assets (`Error::Unsupported` /
/// `Error::Invalid`; use [`font_info_with_assets`]).
pub fn font_info(font: &FontRef) -> Result<FontInfo> {
    font_info_with_assets(font, &|_| None)
}

/// [`font_info`] with the design's assets (`asset name → bytes`), needed for
/// `FontRef::Embedded`.
pub fn font_info_with_assets(
    font: &FontRef,
    assets: &dyn Fn(&str) -> Option<Arc<Vec<u8>>>,
) -> Result<FontInfo> {
    if let FontRef::Builtin { name } = font
        && let Some(f) = crate::builtin::font(name)
    {
        let canonical = crate::builtin::FONT_NAMES
            .iter()
            .find(|n| n.eq_ignore_ascii_case(name.trim()))
            .map_or_else(|| name.trim().to_string(), |n| n.to_string());
        let (min, max) = stroke_size_range(SATIN_WIDTH_RATIO, SATIN_WIDTH_RATIO);
        let category =
            if canonical == crate::builtin::BLOCK_FONT { FontCategory::Block } else { FontCategory::Sans };
        return Ok(FontInfo {
            name: canonical,
            min_height_mm: min,
            max_height_mm: max,
            chars: f.chars(),
            kind: FontKind::Stroke,
            license: Some("GPL-3.0-or-later".into()),
            category: Some(category),
        });
    }
    if let FontRef::System { family, bold, italic } = font {
        return system_info(family, *bold, *italic);
    }
    let facts = crate::fonts::facts(font, assets)?;
    Ok(FontInfo {
        name: facts.name,
        min_height_mm: facts.min_height_mm,
        max_height_mm: facts.max_height_mm,
        chars: facts.chars,
        kind: match facts.kind {
            crate::fonts::FontKindFacts::Stroke => FontKind::Stroke,
            crate::fonts::FontKindFacts::Outline => FontKind::Outline,
        },
        license: facts.license,
        category: Some(facts.category),
    })
}

/// System font facts, measured once per (family, bold, italic) per session (D-64: the stem
/// measurement costs ~20 ms).
#[cfg(not(target_arch = "wasm32"))]
fn system_info(family: &str, bold: bool, italic: bool) -> Result<FontInfo> {
    use std::collections::HashMap;
    use std::sync::Mutex;
    type Facts = HashMap<(String, bool, bool), FontInfo>;
    static CACHE: Mutex<Option<Facts>> = Mutex::new(None);
    let key = (family.trim().to_lowercase(), bold, italic);
    if let Ok(guard) = CACHE.lock()
        && let Some(hit) = guard.as_ref().and_then(|m| m.get(&key))
    {
        return Ok(hit.clone());
    }
    let face = crate::system::load(family, bold, italic)?;
    let mut info = outline_info(family.trim(), &face.bytes, face.index, None)?;
    if face.synthetic_italic && !info.name.to_lowercase().contains("italic") {
        info.name.push_str(" Italic");
    }
    if let Ok(mut guard) = CACHE.lock() {
        guard.get_or_insert_with(HashMap::new).insert(key, info.clone());
    }
    Ok(info)
}

#[cfg(target_arch = "wasm32")]
fn system_info(family: &str, _bold: bool, _italic: bool) -> Result<FontInfo> {
    Err(Error::Unsupported(format!(
        "system fonts are not available in the web edition (font \"{family}\"); use a built-in font"
    )))
}

fn round_up_half(v: f64) -> f64 {
    (v * 2.0 - 1e-9).ceil() / 2.0
}

/// Size range of a stroke (satin) font from its thinnest and thickest column widths as
/// fractions of the cap height (weight 1). See the module docs.
pub(crate) fn stroke_size_range(thinnest_ratio: f64, thickest_ratio: f64) -> (f64, f64) {
    size_range(thinnest_ratio, thickest_ratio, TINY_STROKE_TEXT_MM, MAX_SATIN_WIDTH_MM)
}

fn size_range(thin: f64, thick: f64, floor: f64, widest: f64) -> (f64, f64) {
    let thin = if thin.is_finite() && thin > 1e-4 { thin } else { 0.1 };
    let thick = if thick.is_finite() && thick >= thin { thick } else { thin };
    let min = round_up_half(floor.max(MIN_COLUMN_MM / thin));
    let max = (widest / thick + 1e-9).floor().max(min + 1.0);
    (min, max)
}

/// Facts about a TrueType / OpenType face given as bytes (system fonts, embedded font files).
/// `name` is used when the face has no readable name.
pub(crate) fn outline_info(
    name: &str,
    bytes: &[u8],
    index: u32,
    license: Option<String>,
) -> Result<FontInfo> {
    let face = rustybuzz::Face::from_slice(bytes, index)
        .ok_or_else(|| Error::Parse("the font file could not be parsed".into()))?;
    let (thin, thick) = measure_stems(&face);
    let (min, max) = size_range(thin, thick, TINY_OUTLINE_TEXT_MM, AUTO_SATIN_MAX_WIDTH_MM);
    Ok(FontInfo {
        name: crate::fonts::face_name(&face).unwrap_or_else(|| name.to_string()),
        min_height_mm: min,
        max_height_mm: max,
        chars: face_chars(&face),
        kind: FontKind::Outline,
        license,
        category: Some(crate::fonts::detect_category(&face)),
    })
}

/// Characters mapped by the face's Unicode cmap subtables (control characters excluded).
fn face_chars(face: &rustybuzz::Face) -> Vec<char> {
    let mut out: Vec<char> = Vec::new();
    if let Some(cmap) = face.tables().cmap {
        for sub in cmap.subtables {
            if !sub.is_unicode() {
                continue;
            }
            sub.codepoints(|cp| {
                if let Some(c) = char::from_u32(cp)
                    && !c.is_control()
                    && sub.glyph_index(cp).is_some_and(|g| g.0 != 0)
                {
                    out.push(c);
                }
            });
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// Thinnest and thickest stroke widths (fractions of the cap height): 10th and 90th
/// percentiles of the skeleton widths of [`MEASURE_CHARS`].
fn measure_stems(face: &rustybuzz::Face) -> (f64, f64) {
    let mut samples: Vec<(f64, f64)> = Vec::new(); // (width, weight)
    let opts = kasnak_geom::SkeletonOptions { cell: MEASURE_CELL_MM, ..Default::default() };
    for c in MEASURE_CHARS.chars() {
        let Some(path) = crate::outline::char_outline(face, c, MEASURE_CAP_MM) else { continue };
        let polys = kasnak_geom::polygons_from_path(&path, 0.1);
        if polys.is_empty() {
            continue;
        }
        let sk = kasnak_geom::skeleton(&polys, &opts);
        for b in &sk.branches {
            let n = b.points.len();
            if n < 3 {
                continue;
            }
            let len = b.length();
            let max_r = b.radii.iter().copied().fold(0.0, f64::max);
            if len < max_r {
                continue; // a stub, not a stem
            }
            let mut acc = 0.0;
            for i in 1..n {
                let seg = b.points[i - 1].dist(b.points[i]);
                let mid = acc + seg / 2.0;
                acc += seg;
                if mid >= 0.2 * len && mid <= 0.8 * len {
                    let r = (b.radii[i - 1] + b.radii[i]) / 2.0;
                    samples.push((2.0 * r / MEASURE_CAP_MM, seg));
                }
            }
        }
    }
    if samples.is_empty() {
        return (0.1, 0.1);
    }
    samples.sort_by(|a, b| a.0.total_cmp(&b.0));
    let total: f64 = samples.iter().map(|s| s.1).sum();
    let quantile = |q: f64| {
        let mut acc = 0.0;
        for s in &samples {
            acc += s.1;
            if acc >= q * total {
                return s.0;
            }
        }
        samples[samples.len() - 1].0
    };
    (quantile(0.1), quantile(0.9))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_fonts_have_a_size_range() {
        for name in crate::builtin_font_names() {
            let Ok(info) = font_info(&FontRef::Builtin { name: name.to_uppercase() }) else {
                continue; // a converted built-in answered by `fonts::facts`
            };
            if crate::builtin::font(&name).is_none() {
                continue;
            }
            assert_eq!(info.name, name);
            assert_eq!(info.kind, FontKind::Stroke);
            assert_eq!((info.min_height_mm, info.max_height_mm), (6.5, 53.0));
            assert!(info.chars.contains(&'A') && info.chars.contains(&'ğ'));
        }
        assert!(font_info(&FontRef::Builtin { name: "nope".into() }).is_err());
    }

    #[test]
    fn serde_matches_the_ts_type() {
        let info = FontInfo {
            name: "x".into(),
            min_height_mm: 6.5,
            max_height_mm: 53.0,
            chars: vec!['A', 'ğ'],
            kind: FontKind::Outline,
            license: None,
            category: None,
        };
        let v = serde_json::to_value(&info).unwrap();
        assert_eq!(
            v,
            serde_json::json!({"name": "x", "min_height_mm": 6.5, "max_height_mm": 53.0,
                "chars": ["A", "ğ"], "kind": "outline", "license": null})
        );
        let back: FontInfo = serde_json::from_value(v).unwrap();
        assert_eq!(back, info);
        let script = FontInfo { category: Some(FontCategory::Script), ..info };
        let v = serde_json::to_value(&script).unwrap();
        assert_eq!(v["category"], "script");
        assert_eq!(serde_json::from_value::<FontInfo>(v).unwrap(), script);
    }

    #[test]
    fn size_range_rule() {
        assert_eq!(stroke_size_range(0.13, 0.13), (6.5, 53.0));
        // Hairlines push the minimum up; thick stems pull the maximum down.
        let (min, max) = size_range(0.04, 0.2, TINY_OUTLINE_TEXT_MM, AUTO_SATIN_MAX_WIDTH_MM);
        assert_eq!((min, max), (20.0, 30.0));
        // Never an empty range; garbage ratios fall back to something sane.
        let (min, max) = size_range(0.01, 0.9, 4.0, 6.0);
        assert!(max >= min + 1.0);
        let (min, max) = size_range(f64::NAN, f64::NAN, 4.0, 6.0);
        assert!(min.is_finite() && max > min);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn system_font_info() {
        let fams = crate::system_font_families();
        let Some(family) = ["Arial", "Segoe UI", "DejaVu Sans", "Liberation Sans", "Helvetica", "Noto Sans"]
            .into_iter()
            .find(|f| fams.iter().any(|g| g == f))
        else {
            return;
        };
        let t = std::time::Instant::now();
        let info = font_info(&FontRef::System { family: family.into(), bold: false, italic: false }).unwrap();
        eprintln!("{family}: {} - {} mm in {:?}", info.min_height_mm, info.max_height_mm, t.elapsed());
        assert_eq!(info.kind, FontKind::Outline);
        assert!(info.chars.contains(&'A') && info.chars.contains(&'ş'));
        // Sans-serif text fonts sew from roughly 5-10 mm up.
        assert!((4.0..=12.0).contains(&info.min_height_mm), "{info:?}");
        assert!(info.max_height_mm > info.min_height_mm + 10.0, "{info:?}");
        if fams.iter().any(|f| f == "Times New Roman") {
            let serif =
                font_info(&FontRef::System { family: "Times New Roman".into(), bold: false, italic: false })
                    .unwrap();
            eprintln!("serif: {} - {}", serif.min_height_mm, serif.max_height_mm);
            assert!(serif.min_height_mm > info.min_height_mm, "hairlines need a larger size");
        }
        assert!(
            font_info(&FontRef::System { family: "No Such Font 123".into(), bold: false, italic: false })
                .is_err()
        );
    }
}
