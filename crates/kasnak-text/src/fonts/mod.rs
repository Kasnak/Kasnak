//! Font resolution for lettering and the converted embroidery fonts (`.kasfont`).
//!
//! [`shape`] is the single entry point the expansion uses for every [`FontRef`]:
//! - `Builtin` → the original stroke fonts (`kasnak-sans`, `kasnak-block`, unchanged), or one
//!   of the built-in converted embroidery fonts ([`registry`]);
//! - `System` → the outline path (desktop only);
//! - `Embedded { asset }` → the design asset's bytes: a `.kasfont` (sewn like the built-in
//!   converted fonts) or a plain TrueType / OpenType file (sewn exactly like a system font).

pub(crate) mod kasfont;
pub(crate) mod latin;
pub(crate) mod model;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod recipes;
pub(crate) mod registry;
pub(crate) mod sew;
#[cfg(test)]
mod tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod tools;

use std::sync::{Arc, Mutex};

use kasnak_core::{Error, FontRef, Result, TextSpec, Underlay};

use crate::info::FontCategory;
use crate::layout::ShapedLine;
use model::KasFont;

/// Asset lookup of a design: asset name → bytes (`None` = missing).
pub(crate) type AssetLookup<'a> = &'a dyn Fn(&str) -> Option<Arc<Vec<u8>>>;

/// Shape `text` (lines separated by `\n`) with any font reference, as designs of `defaults_version` sew it.
pub(crate) fn shape(
    font: &FontRef,
    text: &str,
    spec: &TextSpec,
    underlay: &Underlay,
    assets: AssetLookup,
    defaults_version: u32,
) -> Result<Vec<ShapedLine>> {
    match font {
        FontRef::Builtin { name } => {
            if let Some(f) = crate::builtin::font(name) {
                let joined = defaults_version >= crate::JOINED_STROKES_VERSION;
                return Ok(crate::stroke::shape_lines(f, text, spec, underlay, joined));
            }
            match registry::font(name) {
                Some(f) => Ok(sew::shape_lines(f, text, spec, underlay, defaults_version)),
                None => Err(registry::not_available(name)),
            }
        }
        FontRef::System { family, bold, italic } => crate::shape_system(family, *bold, *italic, text, spec),
        FontRef::Embedded { asset } => match embedded(asset, assets)? {
            Embedded::Kas(f) => Ok(sew::shape_lines(&f, text, spec, underlay, defaults_version)),
            Embedded::Outline(bytes) => crate::outline::shape_lines(&bytes, 0, false, text, spec),
        },
    }
}

/// An embedded font asset, resolved.
enum Embedded {
    Kas(Arc<KasFont>),
    Outline(Arc<Vec<u8>>),
}

/// Recently used embedded `.kasfont`s, keyed by an FNV-1a hash and the length of the bytes.
static KAS_CACHE: Mutex<Vec<(u64, usize, Arc<KasFont>)>> = Mutex::new(Vec::new());
const KAS_CACHE_SIZE: usize = 8;

fn fnv(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// Decode a `.kasfont` (cached).
pub(crate) fn load_kasfont(bytes: &[u8]) -> Result<Arc<KasFont>> {
    let key = (fnv(bytes), bytes.len());
    if let Ok(cache) = KAS_CACHE.lock()
        && let Some(f) = cache.iter().find(|e| (e.0, e.1) == key).map(|e| e.2.clone())
    {
        return Ok(f);
    }
    let font = Arc::new(KasFont::from_bytes(bytes)?);
    if let Ok(mut cache) = KAS_CACHE.lock() {
        if cache.len() >= KAS_CACHE_SIZE {
            cache.remove(0);
        }
        cache.push((key.0, key.1, font.clone()));
    }
    Ok(font)
}

fn embedded(asset: &str, assets: AssetLookup) -> Result<Embedded> {
    let bytes = assets(asset)
        .ok_or_else(|| Error::Invalid(format!("font asset \"{asset}\" is missing from the design")))?;
    if kasfont::is_kasfont(&bytes) {
        return Ok(Embedded::Kas(load_kasfont(&bytes)?));
    }
    if rustybuzz::ttf_parser::Face::parse(&bytes, 0).is_err() {
        return Err(Error::Parse(format!(
            "font asset \"{asset}\" is neither a .kasfont nor a TrueType / OpenType font"
        )));
    }
    Ok(Embedded::Outline(bytes))
}

/// A `name` table entry (first readable one: Unicode / Windows records).
pub(crate) fn name_entry(face: &rustybuzz::ttf_parser::Face, id: u16) -> Option<String> {
    face.names()
        .into_iter()
        .filter(|n| n.name_id == id)
        .filter_map(|n| n.to_string())
        .map(|s| s.trim().to_string())
        .find(|s| !s.is_empty())
}

/// "Family Style" of a TrueType / OpenType face ("Regular" style omitted).
pub(crate) fn face_name(face: &rustybuzz::ttf_parser::Face) -> Option<String> {
    use rustybuzz::ttf_parser::name_id;
    let family =
        name_entry(face, name_id::TYPOGRAPHIC_FAMILY).or_else(|| name_entry(face, name_id::FAMILY))?;
    let style =
        name_entry(face, name_id::TYPOGRAPHIC_SUBFAMILY).or_else(|| name_entry(face, name_id::SUBFAMILY));
    Some(match style {
        Some(s) if !s.eq_ignore_ascii_case("regular") => format!("{family} {s}"),
        _ => family,
    })
}

/// Picker category of a TrueType / OpenType face from its OS/2 classification
/// (`sFamilyClass`, else PANOSE): scripts and handwriting, serif classes, sans; `Other` when
/// the font does not say (many fonts leave both empty).
pub(crate) fn detect_category(face: &rustybuzz::ttf_parser::Face) -> FontCategory {
    let Some(os2) = face.raw_face().table(rustybuzz::ttf_parser::Tag::from_bytes(b"OS/2")) else {
        return FontCategory::Other;
    };
    let class = os2.get(30).copied().unwrap_or(0);
    match class {
        1..=5 | 7 => return FontCategory::Serif,
        8 => return FontCategory::Sans,
        10 => return FontCategory::Script,
        _ => {}
    }
    match (os2.get(32).copied(), os2.get(33).copied()) {
        (Some(3), _) => FontCategory::Script,
        (Some(2), Some(11..=13)) => FontCategory::Sans,
        (Some(2), Some(2..=10)) => FontCategory::Serif,
        _ => FontCategory::Other,
    }
}

/// Kind of a font for the lettering UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FontKindFacts {
    /// Sewn as satin columns / runs along centre lines.
    Stroke,
    /// Sewn from glyph outlines (fills and automatic satin).
    Outline,
}

/// Facts about a converted / embedded font (`font_info`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FontFacts {
    pub name: String,
    pub kind: FontKindFacts,
    /// Licence of a bundled font (e.g. `SIL OFL 1.1`), `None` for user fonts.
    pub license: Option<String>,
    /// Recommended capital height range (mm).
    pub min_height_mm: f64,
    pub max_height_mm: f64,
    /// Characters the font has (sorted).
    pub chars: Vec<char>,
    /// Style group for pickers.
    pub category: FontCategory,
}

fn kas_facts(f: &KasFont) -> FontFacts {
    FontFacts {
        name: f.name.clone(),
        kind: FontKindFacts::Stroke,
        license: (!f.license.is_empty()).then(|| f.license.clone()),
        min_height_mm: f.style.min_height_mm,
        max_height_mm: f.style.max_height_mm.max(f.style.min_height_mm + 1.0),
        chars: f.chars(),
        category: kasfont::category_of(f.style.flags).unwrap_or(FontCategory::Other),
    }
}

/// Facts about the converted built-in fonts and embedded fonts. The original stroke fonts
/// and system fonts are answered by `info.rs`.
pub(crate) fn facts(font: &FontRef, assets: AssetLookup) -> Result<FontFacts> {
    match font {
        FontRef::Builtin { name } => match registry::font(name) {
            Some(f) => Ok(kas_facts(f)),
            None => Err(registry::not_available(name)),
        },
        FontRef::System { family, .. } => {
            Err(Error::Unsupported(format!("system font \"{family}\" is described by font_info")))
        }
        FontRef::Embedded { asset } => match embedded(asset, assets)? {
            Embedded::Kas(f) => Ok(kas_facts(&f)),
            Embedded::Outline(bytes) => {
                let info = crate::info::outline_info(asset, &bytes, 0, None)?;
                Ok(FontFacts {
                    name: info.name,
                    kind: FontKindFacts::Outline,
                    license: None,
                    min_height_mm: info.min_height_mm,
                    max_height_mm: info.max_height_mm,
                    chars: info.chars,
                    category: info.category.unwrap_or(FontCategory::Other),
                })
            }
        },
    }
}
