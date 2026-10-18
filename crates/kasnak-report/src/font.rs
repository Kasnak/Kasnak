//! The embedded fonts: Noto Sans Regular and Bold (SIL OFL 1.1), reduced to Latin, Latin-1,
//! Latin Extended-A (Turkish ğ ş ı İ …) and common punctuation by `tools/subset-font.mjs`.
//! Every PDF embeds a further subset with only the glyphs it uses (`subsetter`).

use kasnak_core::{Error, Result};
use std::collections::BTreeMap;
use subsetter::GlyphRemapper;
use ttf_parser::{Face, GlyphId};

/// Noto Sans Regular 2.015 (subset; see `assets/fonts/OFL.txt`).
pub(crate) const REGULAR_TTF: &[u8] = include_bytes!("../assets/fonts/NotoSans-Regular.ttf");
/// Noto Sans Bold 2.008 (subset; see `assets/fonts/OFL.txt`).
pub(crate) const BOLD_TTF: &[u8] = include_bytes!("../assets/fonts/NotoSans-Bold.ttf");

/// Font weight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Weight {
    Regular,
    Bold,
}

/// One embedded font and the glyphs a document uses from it.
pub(crate) struct Font {
    pub(crate) data: &'static [u8],
    pub(crate) face: Face<'static>,
    pub(crate) postscript_name: &'static str,
    upem: f64,
    /// Glyph shown for characters the font does not have.
    fallback: GlyphId,
    /// Old glyph id → new (PDF CID) mapping of the glyphs used so far.
    pub(crate) remapper: GlyphRemapper,
    /// New glyph id → text it stands for (ToUnicode).
    pub(crate) unicode: BTreeMap<u16, char>,
}

impl Font {
    pub(crate) fn load(weight: Weight) -> Result<Font> {
        let (data, postscript_name) = match weight {
            Weight::Regular => (REGULAR_TTF, "NotoSans-Regular"),
            Weight::Bold => (BOLD_TTF, "NotoSans-Bold"),
        };
        let face = Face::parse(data, 0).map_err(|e| Error::Other(format!("embedded font: {e}")))?;
        let upem = f64::from(face.units_per_em());
        let fallback = face.glyph_index('?').unwrap_or(GlyphId(0));
        Ok(Font {
            data,
            face,
            postscript_name,
            upem,
            fallback,
            remapper: GlyphRemapper::new(),
            unicode: BTreeMap::new(),
        })
    }

    /// Glyph for a character (the fallback `?` when the font has none).
    fn glyph(&self, c: char) -> GlyphId {
        self.face.glyph_index(c).unwrap_or(self.fallback)
    }

    /// Advance of a glyph in em.
    pub(crate) fn advance_em(&self, g: GlyphId) -> f64 {
        f64::from(self.face.glyph_hor_advance(g).unwrap_or(0)) / self.upem
    }

    /// Width of `text` in em (multiply by the font size).
    pub(crate) fn width_em(&self, text: &str) -> f64 {
        text.chars().filter(|c| !c.is_control()).map(|c| self.advance_em(self.glyph(c))).sum()
    }

    /// Encode `text` as 2-byte CIDs (Identity-H), registering the glyphs for the subset.
    pub(crate) fn encode(&mut self, text: &str) -> Vec<u8> {
        let mut out = Vec::with_capacity(text.len() * 2);
        for c in text.chars().filter(|c| !c.is_control()) {
            let g = self.glyph(c);
            let cid = self.remapper.remap(g.0);
            let shown = if g == self.fallback && c != '?' { '?' } else { c };
            self.unicode.entry(cid).or_insert(shown);
            out.extend_from_slice(&cid.to_be_bytes());
        }
        out
    }

    /// Ascender / descender / cap height in em.
    pub(crate) fn metrics_em(&self) -> (f64, f64, f64) {
        let cap = self.face.capital_height().map(f64::from).unwrap_or(0.714 * self.upem);
        (
            f64::from(self.face.ascender()) / self.upem,
            f64::from(self.face.descender()) / self.upem,
            cap / self.upem,
        )
    }

    /// Font bounding box in em.
    pub(crate) fn bbox_em(&self) -> [f64; 4] {
        let b = self.face.global_bounding_box();
        [
            f64::from(b.x_min) / self.upem,
            f64::from(b.y_min) / self.upem,
            f64::from(b.x_max) / self.upem,
            f64::from(b.y_max) / self.upem,
        ]
    }

    /// Was any glyph used?
    pub(crate) fn used(&self) -> bool {
        self.remapper.num_gids() > 1
    }

    /// Advance widths (1/1000 em) of the new glyph ids 0, 1, 2, …
    pub(crate) fn subset_widths(&self) -> Vec<f32> {
        self.remapper.remapped_gids().map(|old| (self.advance_em(GlyphId(old)) * 1000.0) as f32).collect()
    }

    /// The font program with only the used glyphs (TrueType, for `FontFile2`).
    pub(crate) fn subset(&self) -> Result<Vec<u8>> {
        subsetter::subset(self.data, 0, &self.remapper)
            .map_err(|e| Error::Other(format!("font subsetting failed: {e}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turkish_and_english_characters_are_covered() {
        for w in [Weight::Regular, Weight::Bold] {
            let f = Font::load(w).unwrap();
            for c in "AaZz09 ğĞşŞıİöÖüÜçÇ ×°±–—•…“”‘’€₺№µ".chars() {
                assert!(f.face.glyph_index(c).is_some(), "{w:?} lacks {c:?}");
            }
            // Advance widths are sane: "i" narrower than "W", "ı" about as wide as "i".
            let (i, wide) = (f.width_em("i"), f.width_em("W"));
            assert!(i > 0.1 && i < wide && wide < 1.2, "{i} {wide}");
            assert!((f.width_em("ı") - i).abs() < 0.05);
        }
    }

    #[test]
    fn encoding_registers_glyphs_and_unicode() {
        let mut f = Font::load(Weight::Regular).unwrap();
        assert!(!f.used());
        let bytes = f.encode("Iğne İ");
        assert_eq!(bytes.len(), 12);
        assert!(f.used());
        let chars: String = f.unicode.values().collect();
        for c in "Iğne İ".chars() {
            assert!(chars.contains(c));
        }
        // Unknown characters print as "?".
        let mut g = Font::load(Weight::Regular).unwrap();
        let q = g.encode("?");
        assert_eq!(g.encode("漢"), q);
        let sub = f.subset().unwrap();
        assert!(sub.len() < 8_000, "subset of 5 glyphs is small ({} bytes)", sub.len());
        assert_eq!(f.subset_widths().len(), usize::from(f.remapper.num_gids()));
    }
}
