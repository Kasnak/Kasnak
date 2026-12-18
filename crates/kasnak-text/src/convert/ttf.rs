//! Reading a TrueType / OpenType face for conversion: outlines (flattened, in the `.kasfont`
//! grid: cap height 700, Y up), composite glyphs (accented letters as base + mark), metrics,
//! names and pair kerning (measured by shaping letter pairs with `rustybuzz`).

use kasnak_core::{Error, Point, Result};
use rustybuzz::ttf_parser::{self, GlyphId, OutlineBuilder, Tag};

use crate::fonts::kasfont::CAP;

/// Flattening tolerance of outlines (`.kasfont` units).
const OUTLINE_TOL: f64 = 0.8;

/// A parsed face and the scale to the `.kasfont` grid.
pub(crate) struct Source<'a> {
    pub face: ttf_parser::Face<'a>,
    data: &'a [u8],
    /// Font units → `.kasfont` units.
    pub scale: f64,
    /// Added to every y (`.kasfont` units): where the baseline of the source font is.
    pub rise: f64,
    loca: Option<Vec<u32>>,
    glyf: Option<&'a [u8]>,
}

/// Collects contours as polylines.
struct Flatten {
    scale: f64,
    rise: f64,
    rings: Vec<Vec<Point>>,
    cur: Vec<Point>,
}

impl Flatten {
    fn p(&self, x: f32, y: f32) -> Point {
        Point::new(f64::from(x) * self.scale, f64::from(y) * self.scale + self.rise)
    }
    fn cubic(&mut self, c1: Point, c2: Point, p: Point) {
        let Some(&p0) = self.cur.last() else { return };
        let len = p0.dist(c1) + c1.dist(c2) + c2.dist(p);
        let n = ((len / 6.0).sqrt().ceil() as usize).clamp(1, 64);
        // Subdivide uniformly, enough for the tolerance on glyph-sized curves.
        let n = n.max(((len / (OUTLINE_TOL * 40.0)).ceil()) as usize).min(96);
        for i in 1..=n {
            let t = i as f64 / n as f64;
            let u = 1.0 - t;
            let q = p0 * (u * u * u) + c1 * (3.0 * u * u * t) + c2 * (3.0 * u * t * t) + p * (t * t * t);
            self.cur.push(q);
        }
    }
    fn flush(&mut self) {
        let mut r = std::mem::take(&mut self.cur);
        if r.len() > 1 && r[0].dist(r[r.len() - 1]) < 1e-9 {
            r.pop();
        }
        r.dedup_by(|a, b| a.dist(*b) < 1e-9);
        if r.len() >= 3 {
            self.rings.push(r);
        }
    }
}

impl OutlineBuilder for Flatten {
    fn move_to(&mut self, x: f32, y: f32) {
        self.flush();
        let p = self.p(x, y);
        self.cur.push(p);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let p = self.p(x, y);
        self.cur.push(p);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let Some(&p0) = self.cur.last() else { return };
        let (q, p) = (self.p(x1, y1), self.p(x, y));
        self.cubic(p0 + (q - p0) * (2.0 / 3.0), p + (q - p) * (2.0 / 3.0), p);
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (a, b, p) = (self.p(x1, y1), self.p(x2, y2), self.p(x, y));
        self.cubic(a, b, p);
    }
    fn close(&mut self) {
        self.flush();
    }
}

fn be16(d: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*d.get(o)?, *d.get(o + 1)?]))
}

fn be32(d: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_be_bytes([*d.get(o)?, *d.get(o + 1)?, *d.get(o + 2)?, *d.get(o + 3)?]))
}

impl<'a> Source<'a> {
    pub(crate) fn new(data: &'a [u8]) -> Result<Source<'a>> {
        let face = ttf_parser::Face::parse(data, 0)
            .map_err(|e| Error::Parse(format!("the font file could not be read ({e})")))?;
        let upem = f64::from(face.units_per_em().max(16));
        let cap = cap_height(&face).unwrap_or(upem * 0.7);
        let scale = f64::from(CAP) / cap.max(1.0);
        let raw = face.raw_face();
        let glyf = raw.table(Tag::from_bytes(b"glyf"));
        let loca = raw.table(Tag::from_bytes(b"loca")).and_then(|l| {
            let n = usize::from(face.number_of_glyphs()) + 1;
            let long = matches!(
                face.tables().head.index_to_location_format,
                ttf_parser::head::IndexToLocationFormat::Long
            );
            (0..n)
                .map(|i| if long { be32(l, i * 4) } else { be16(l, i * 2).map(|v| u32::from(v) * 2) })
                .collect::<Option<Vec<u32>>>()
        });
        Ok(Source { face, data, scale, rise: 0.0, loca, glyf })
    }

    /// Scale and shift the font so that its Chinese, Japanese or Korean characters (those of
    /// `chars`) stand on the baseline and are as tall as capitals are in other fonts. Single
    /// characters may stand out a little: the body is the 20th to 80th percentile.
    pub(crate) fn fit_body(&mut self, chars: &[char]) {
        let boxes = chars.iter().filter(|&&c| is_full_character(c)).filter_map(|&c| self.glyph(c));
        let (mut low, mut high): (Vec<i16>, Vec<i16>) =
            boxes.filter_map(|g| self.face.glyph_bounding_box(g)).map(|b| (b.y_min, b.y_max)).unzip();
        if low.is_empty() {
            return;
        }
        low.sort_unstable();
        high.sort_unstable();
        let (bottom, top) = (f64::from(low[low.len() / 5]), f64::from(high[high.len() * 4 / 5]));
        self.scale = f64::from(CAP) / (top - bottom).max(1.0);
        self.rise = -bottom * self.scale;
    }

    /// Scale the font so that the median top of `chars` is the letter height (700); the baseline
    /// stays (D-117: the alef, Hebrew letters, Thai consonants, the Devanagari headline).
    pub(crate) fn fit_height(&mut self, chars: &[char]) {
        let mut tops: Vec<i16> = chars
            .iter()
            .filter_map(|&c| self.glyph(c))
            .filter_map(|g| self.face.glyph_bounding_box(g))
            .map(|b| b.y_max)
            .filter(|&t| t > 0)
            .collect();
        if tops.is_empty() {
            return;
        }
        tops.sort_unstable();
        self.scale = f64::from(CAP) / f64::from(tops[tops.len() / 2]);
    }

    /// Every character the font maps (no controls), sorted.
    pub(crate) fn mapped_chars(&self) -> Vec<char> {
        let mut out: Vec<char> = Vec::new();
        if let Some(cmap) = self.face.tables().cmap {
            for t in cmap.subtables.into_iter().filter(|t| t.is_unicode()) {
                t.codepoints(|cp| {
                    if let Some(c) = char::from_u32(cp).filter(|c| !c.is_control()) {
                        out.push(c);
                    }
                });
            }
        }
        out.retain(|&c| self.glyph(c).is_some());
        out.sort_unstable();
        out.dedup();
        out
    }

    /// A TrueType file with only the tables text shaping needs (D-117): no outlines and no names,
    /// so no Reserved Font Name travels with it.
    pub(crate) fn shaping_tables(&self) -> Vec<u8> {
        // In tag order, as the table directory wants them.
        const TAGS: [&[u8; 4]; 10] =
            [b"GDEF", b"GPOS", b"GSUB", b"OS/2", b"cmap", b"head", b"hhea", b"hmtx", b"kern", b"maxp"];
        let raw = self.face.raw_face();
        let tables: Vec<(&[u8; 4], &[u8])> =
            TAGS.iter().filter_map(|&t| raw.table(Tag::from_bytes(t)).map(|d| (t, d))).collect();
        let n = tables.len() as u16;
        let selector = 15 - n.leading_zeros() as u16;
        let range = 16u16 << selector;
        let mut out: Vec<u8> = Vec::new();
        out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        for v in [n, range, selector, n * 16 - range] {
            out.extend_from_slice(&v.to_be_bytes());
        }
        let mut body: Vec<u8> = Vec::new();
        let start = 12 + 16 * usize::from(n);
        for (tag, data) in &tables {
            let sum = data.chunks(4).fold(0u32, |s, c| {
                let mut w = [0u8; 4];
                w[..c.len()].copy_from_slice(c);
                s.wrapping_add(u32::from_be_bytes(w))
            });
            out.extend_from_slice(*tag);
            out.extend_from_slice(&sum.to_be_bytes());
            out.extend_from_slice(&((start + body.len()) as u32).to_be_bytes());
            out.extend_from_slice(&(data.len() as u32).to_be_bytes());
            body.extend_from_slice(data);
            body.resize(body.len().next_multiple_of(4), 0);
        }
        out.extend_from_slice(&body);
        out
    }

    /// Characters drawn differently in vertical text (punctuation, brackets, the long vowel mark,
    /// small kana), by the font's own rules.
    pub(crate) fn vertical_forms(&self, chars: &[char]) -> Vec<(char, GlyphId)> {
        let Some(face) = rustybuzz::Face::from_slice(self.data, 0) else { return Vec::new() };
        let form = |c: char| {
            let mut buf = rustybuzz::UnicodeBuffer::new();
            buf.push_str(c.encode_utf8(&mut [0; 4]));
            buf.set_direction(rustybuzz::Direction::TopToBottom);
            let shaped = rustybuzz::shape(&face, &[], buf);
            let id = u16::try_from(shaped.glyph_infos().first()?.glyph_id).ok()?;
            (id != 0 && self.glyph(c) != Some(GlyphId(id))).then_some((c, GlyphId(id)))
        };
        chars.iter().filter(|&&c| !is_full_character(c) && !c.is_ascii()).filter_map(|&c| form(c)).collect()
    }

    pub(crate) fn glyph(&self, c: char) -> Option<GlyphId> {
        self.face.glyph_index(c).filter(|g| g.0 != 0)
    }

    /// Advance width (`.kasfont` units).
    pub(crate) fn advance(&self, g: GlyphId) -> f64 {
        f64::from(self.face.glyph_hor_advance(g).unwrap_or(0)) * self.scale
    }

    /// Outline contours (`.kasfont` units, Y up), composites resolved.
    pub(crate) fn outline(&self, g: GlyphId) -> Vec<Vec<Point>> {
        let mut f = Flatten { scale: self.scale, rise: self.rise, rings: Vec::new(), cur: Vec::new() };
        self.face.outline_glyph(g, &mut f);
        f.flush();
        f.rings
    }

    /// Components of a TrueType composite glyph when every component is only moved (no
    /// scaling, offsets as x/y values): `(glyph, dx, dy)` in `.kasfont` units.
    pub(crate) fn components(&self, g: GlyphId) -> Option<Vec<(GlyphId, f64, f64)>> {
        let (loca, glyf) = (self.loca.as_ref()?, self.glyf?);
        let i = usize::from(g.0);
        let (start, end) = (*loca.get(i)? as usize, *loca.get(i + 1)? as usize);
        if end <= start || end > glyf.len() {
            return None;
        }
        let d = &glyf[start..end];
        let contours = be16(d, 0)? as i16;
        if contours >= 0 {
            return None;
        }
        const ARG_WORDS: u16 = 0x0001;
        const ARGS_XY: u16 = 0x0002;
        const HAVE_SCALE: u16 = 0x0008;
        const MORE: u16 = 0x0020;
        const XY_SCALE: u16 = 0x0040;
        const TWO_BY_TWO: u16 = 0x0080;
        let mut o = 10;
        let mut out = Vec::new();
        loop {
            let flags = be16(d, o)?;
            let gid = GlyphId(be16(d, o + 2)?);
            o += 4;
            let (dx, dy) = if flags & ARG_WORDS != 0 {
                let v = (be16(d, o)? as i16, be16(d, o + 2)? as i16);
                o += 4;
                (f64::from(v.0), f64::from(v.1))
            } else {
                let v = (*d.get(o)? as i8, *d.get(o + 1)? as i8);
                o += 2;
                (f64::from(v.0), f64::from(v.1))
            };
            if flags & ARGS_XY == 0 || flags & (HAVE_SCALE | XY_SCALE | TWO_BY_TWO) != 0 {
                return None;
            }
            out.push((gid, dx * self.scale, dy * self.scale));
            if flags & MORE == 0 || out.len() > 8 {
                break;
            }
        }
        Some(out)
    }

    /// x-height, ascender, descender (`.kasfont` units).
    pub(crate) fn metrics(&self) -> (f64, f64, f64) {
        let x = self
            .face
            .x_height()
            .map(f64::from)
            .filter(|&h| h > 0.0)
            .or_else(|| {
                self.glyph('x').and_then(|g| self.face.glyph_bounding_box(g)).map(|b| f64::from(b.y_max))
            })
            .unwrap_or(f64::from(self.face.units_per_em()) * 0.5);
        (
            x * self.scale + self.rise,
            f64::from(self.face.ascender()) * self.scale + self.rise,
            f64::from(self.face.descender()) * self.scale + self.rise,
        )
    }

    /// Pair kerning between the given characters (`.kasfont` units), measured by shaping each
    /// pair with the font's own layout rules. Pairs the shaper substitutes are skipped.
    pub(crate) fn kerning(&self, chars: &[char], min_abs: f64) -> Vec<(char, char, i32)> {
        let Some(face) = rustybuzz::Face::from_slice(self.data, 0) else { return Vec::new() };
        let ids: Vec<(char, GlyphId)> = chars.iter().filter_map(|&c| self.glyph(c).map(|g| (c, g))).collect();
        let mut out = Vec::new();
        let mut text = String::with_capacity(8);
        for &(a, ga) in &ids {
            for &(b, gb) in &ids {
                text.clear();
                text.push(a);
                text.push(b);
                let mut buf = rustybuzz::UnicodeBuffer::new();
                buf.push_str(&text);
                buf.set_direction(rustybuzz::Direction::LeftToRight);
                let shaped = rustybuzz::shape(&face, &[], buf);
                let infos = shaped.glyph_infos();
                if infos.len() != 2
                    || infos[0].glyph_id != u32::from(ga.0)
                    || infos[1].glyph_id != u32::from(gb.0)
                {
                    continue;
                }
                let pos = shaped.glyph_positions();
                let total = f64::from(pos[0].x_advance) + f64::from(pos[1].x_offset)
                    - f64::from(self.face.glyph_hor_advance(ga).unwrap_or(0));
                let v = total * self.scale;
                if v.abs() >= min_abs {
                    out.push((a, b, v.round() as i32));
                }
            }
        }
        out
    }

    /// A `name` table string.
    pub(crate) fn name(&self, id: u16) -> Option<String> {
        crate::fonts::name_entry(&self.face, id)
    }
}

/// Chinese characters and Korean syllables: the characters that fill the whole body.
fn is_full_character(c: char) -> bool {
    matches!(c, '\u{3400}'..='\u{9FFF}' | '\u{AC00}'..='\u{D7A3}' | '\u{F900}'..='\u{FAFF}')
}

/// Cap height in font units: the OS/2 value when it agrees with the top of `H` (within
/// 15 %), else the top of `H` (some fonts carry a wrong OS/2 value), else the OS/2 value.
fn cap_height(face: &ttf_parser::Face) -> Option<f64> {
    let os2 = face.capital_height().filter(|&h| h > 0).map(f64::from);
    let measured = face
        .glyph_index('H')
        .and_then(|g| face.glyph_bounding_box(g))
        .filter(|b| b.y_max > 0)
        .map(|b| f64::from(b.y_max));
    match (os2, measured) {
        (Some(o), Some(m)) if (o - m).abs() <= 0.15 * m => Some(o),
        (_, Some(m)) => Some(m),
        (o, None) => o,
    }
}
