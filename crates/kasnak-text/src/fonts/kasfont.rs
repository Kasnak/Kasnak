//! The `.kasfont` file format: a compact, versioned embroidery font.
//!
//! All coordinates are integer font units with the **cap height = 700**, Y up, baseline 0
//! (the grid of the built-in stroke fonts). A glyph is a list of
//! - **strokes**: centre lines (lines and cubic Béziers) with a **width profile** — each
//!   stroke is sewn as one satin column (variable width = `Shape::Column`) or, for tiny
//!   text, as a running stitch along the centre line;
//! - **areas**: closed outlines (outer ring + holes) sewn as tatami fill, for shapes that
//!   are not strokes (rare: blobs, ornaments);
//! - **components**: other glyphs placed with an offset (accented letters = base + mark).
//!
//! ## Layout (version 1)
//! ```text
//! magic   "KASFONT" (7 bytes), version u8 = 1
//! strings name, licence ("" = user font), source (provenance)       [varint len + UTF-8]
//! metrics x_height, ascender, descender (zigzag varints; cap height is 700)
//! style   min_height, max_height (varint, 0.1 mm), pull_comp (varint, 0.01 mm),
//!         min_width (varint, 0.01 mm), run_below (varint, 0.1 mm), flags u8
//! glyphs  count, then per glyph (sorted by code point):
//!         code point (varint delta from the previous glyph), advance (varint),
//!         n_components, n_strokes, n_areas (varints),
//!         components: code point (varint), dx, dy (zigzag)
//!         strokes:    flags u8 (bit 0 lift: accent raised at heavy weights),
//!                     ext start, ext end (u8 percent of the end width, 255 = automatic),
//!                     n_segs, segment kinds (bit per segment, 1 = cubic, LSB first),
//!                     start point, then per segment its points as deltas (zigzag) from
//!                     the previous point, n_knots, knots (u8 position along the stroke
//!                     0..=255, varint width)
//!         areas:      n_rings, per ring n_points and points as deltas
//! kerning count, pairs sorted by (left, right): left (varint delta), right (zigzag delta
//!         from the previous right of the same left, else absolute), value (zigzag)
//! kernbase count, pairs (char, base char) as varints
//! optional sections, each a tag byte and its data (readers stop at an unknown tag; files
//! without them, and readers that predate them, plan at run time):
//!   'R' sewing routes: count, per glyph (sorted) code point (varint delta), then the plan for
//!       parity Return and for parity Far: kind u8 (0 none, 1 authored, 2 whole-stroke
//!       search, 3 split search, 4 split walk) and for kinds 2 / 3 the order: count, steps
//!       as varint `stroke << 1 | reversed`
//!   'W' median stroke width of the letters (varint, font units), stored when a font gains letters
//!       after its first release, so its accents stay where they were (D-115); without it the
//!       reader measures the letters
//!   'L' shaping rules (D-117, after 'R' and 'W'): scale (varint: the bits of an f64, source units → .kasfont units),
//!       rise (zigzag), length (varint) and the bytes of a TrueType file with the tables
//!       `cmap GDEF GSUB GPOS head hhea hmtx maxp OS/2 kern` of the source font (those it has)
//! ```
//! Point deltas run through the whole glyph (one cursor), so most numbers fit in one byte.
//! Unencoded helper glyphs (marks used by components) use code points from U+F0000
//! (plane 15 private use); they are never listed as characters of the font. Glyphs for vertical
//! text (East Asian fonts) are stored the same way at U+100000 + code point. A font with shaping
//! rules stores every glyph at U+F0000 + its glyph id, and each character as a component of it.

use kasnak_core::{Error, Result};

use crate::builtin::RoutePlan;
use crate::info::FontCategory;

/// File signature.
pub(crate) const MAGIC: &[u8; 7] = b"KASFONT";
/// Current format version.
pub(crate) const VERSION: u8 = 1;
/// Cap height of the font grid.
pub(crate) const CAP: i32 = 700;
/// First code point of unencoded helper glyphs.
pub(crate) const PRIVATE_BASE: u32 = 0xF0000;

/// Limits that keep hostile files from exhausting memory.
const MAX_GLYPHS: usize = 20_000;
const MAX_ITEMS: usize = 4_096;
const MAX_STRING: usize = 4_096;
const MAX_KERN: usize = 200_000;
const MAX_COORD: i64 = 30_000;

/// Category code stored in `Style::flags` (bits 0–2).
pub(crate) fn category_code(c: FontCategory) -> u8 {
    match c {
        FontCategory::Script => 1,
        FontCategory::Serif => 2,
        FontCategory::Sans => 3,
        FontCategory::Block => 4,
        FontCategory::Small => 5,
        FontCategory::Other => 6,
    }
}

/// Category stored in `Style::flags`, if any.
pub(crate) fn category_of(flags: u8) -> Option<FontCategory> {
    Some(match flags & 7 {
        1 => FontCategory::Script,
        2 => FontCategory::Serif,
        3 => FontCategory::Sans,
        4 => FontCategory::Block,
        5 => FontCategory::Small,
        6 => FontCategory::Other,
        _ => return None,
    })
}

/// `Style::flags` bit: a Chinese, Japanese or Korean font (its characters fill square cells, and
/// vertical columns run from right to left).
pub(crate) const EAST_ASIAN: u8 = 8;

/// The helper glyph that holds the form of `c` for vertical text (plane 16 private use).
pub(crate) fn vertical_form(c: char) -> char {
    char::from_u32(0x10_0000 + (c as u32 & 0xFFFF)).unwrap_or(c)
}

/// Is `c` an unencoded helper glyph?
pub(crate) fn is_private(c: char) -> bool {
    (c as u32) >= PRIVATE_BASE
}

/// Font-wide sewing settings tuned per font.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Style {
    /// Recommended capital height range (mm).
    pub min_height_mm: f64,
    pub max_height_mm: f64,
    /// Pull compensation of the satin columns (mm per side).
    pub pull_comp_mm: f64,
    /// Narrowest satin column (mm); thinner strokes are widened to this.
    pub min_width_mm: f64,
    /// `GlyphStitch::Auto` sews running stitches below this capital height (mm).
    pub run_below_mm: f64,
    /// Bit flags: bits 0–2 = picker category (0 = unknown, see [`category_of`]); bit 3 =
    /// [`EAST_ASIAN`]; the other bits are reserved (0).
    pub flags: u8,
}

impl Default for Style {
    fn default() -> Self {
        Style {
            min_height_mm: 8.0,
            max_height_mm: 60.0,
            pull_comp_mm: 0.2,
            min_width_mm: 0.9,
            run_below_mm: 4.0,
            flags: 0,
        }
    }
}

/// Vertical metrics (font units, cap height 700).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct VMetrics {
    pub x_height: i32,
    pub ascender: i32,
    pub descender: i32,
}

/// One segment of a stroke centre line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SegData {
    Line([i32; 2]),
    Cubic([i32; 2], [i32; 2], [i32; 2]),
}

/// A stroke: centre line plus width profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StrokeData {
    pub start: [i32; 2],
    pub segs: Vec<SegData>,
    /// Width knots `(position 0..=255 along the stroke, width)`, sorted by position.
    pub widths: Vec<(u8, u32)>,
    /// End extensions in percent of the end width; `None` = automatic (joints).
    pub ext: [Option<u8>; 2],
    /// Accent above a letter.
    pub lift: bool,
}

/// A filled area: outer ring first, then holes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AreaData {
    pub rings: Vec<Vec<[i32; 2]>>,
}

/// One glyph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GlyphData {
    pub ch: char,
    pub advance: i32,
    /// Other glyphs drawn as part of this one: `(glyph, dx, dy)`.
    pub components: Vec<(char, i32, i32)>,
    pub strokes: Vec<StrokeData>,
    pub areas: Vec<AreaData>,
}

/// A whole `.kasfont`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FontData {
    pub name: String,
    /// Licence of a bundled font (`SIL OFL 1.1 …`); empty for user fonts.
    pub license: String,
    /// Provenance: source font, version, authors, package.
    pub source: String,
    pub metrics: VMetrics,
    pub style: Style,
    pub glyphs: Vec<GlyphData>,
    pub kerning: Vec<(char, char, i32)>,
    pub kern_base: Vec<(char, char)>,
    /// Stored sewing routes `(glyph, [plan for Parity::Return, plan for Parity::Far])`
    /// (optional; glyphs without a plan are routed at run time).
    pub routes: Vec<(char, [Option<RoutePlan>; 2])>,
    /// Median stroke width of the letters (font units); `None` = measured when the font is read.
    pub median_width: Option<u32>,
    /// The source font's own shaping rules (D-117, optional): text is shaped by them, and every
    /// glyph of the font is stored at [`glyph_id_char`].
    pub layout: Option<LayoutData>,
}

/// Shaping rules of a font for Arabic, Hebrew, Thai, Devanagari… (D-117): a TrueType file with only
/// the tables shaping needs (`cmap`, `GDEF`, `GSUB`, `GPOS`, metrics; no outlines, no names), and
/// how its units map to the `.kasfont` grid.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LayoutData {
    /// Source font units → `.kasfont` units.
    pub scale: f64,
    /// Added to every y (`.kasfont` units).
    pub rise: i32,
    pub tables: Vec<u8>,
}

/// Where the drawing of glyph id `gid` of a font with [`LayoutData`] is stored.
pub(crate) fn glyph_id_char(gid: u16) -> char {
    char::from_u32(PRIVATE_BASE + u32::from(gid)).unwrap_or('\u{F0000}')
}

/// Tags of the optional sections, in this order (a reader stops at the first it does not know):
/// sewing routes, median width (D-115), shaping rules (D-117).
const ROUTES_TAG: u8 = b'R';
const WIDTH_TAG: u8 = b'W';
const LAYOUT_TAG: u8 = b'L';
/// Largest shaping section accepted (bytes).
const MAX_LAYOUT: usize = 8 << 20;

fn plan_kind(p: &Option<RoutePlan>) -> u8 {
    match p {
        None => 0,
        Some(RoutePlan::Authored) => 1,
        Some(RoutePlan::Whole(_)) => 2,
        Some(RoutePlan::SplitSearch(_)) => 3,
        Some(RoutePlan::SplitWalk) => 4,
    }
}

// ---------------------------------------------------------------------------------------
// Writer
// ---------------------------------------------------------------------------------------

struct W(Vec<u8>);

impl W {
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn var(&mut self, mut v: u64) {
        loop {
            let b = (v & 0x7f) as u8;
            v >>= 7;
            if v == 0 {
                self.0.push(b);
                return;
            }
            self.0.push(b | 0x80);
        }
    }
    fn zig(&mut self, v: i64) {
        self.var(((v << 1) ^ (v >> 63)) as u64);
    }
    fn string(&mut self, s: &str) {
        self.var(s.len() as u64);
        self.0.extend_from_slice(s.as_bytes());
    }
    fn mm(&mut self, v: f64, unit: f64) {
        self.var((v / unit).round().max(0.0) as u64);
    }
    fn point(&mut self, p: [i32; 2], cursor: &mut [i32; 2]) {
        self.zig(i64::from(p[0]) - i64::from(cursor[0]));
        self.zig(i64::from(p[1]) - i64::from(cursor[1]));
        *cursor = p;
    }
}

/// Encode a font.
pub(crate) fn encode(f: &FontData) -> Vec<u8> {
    let mut w = W(Vec::with_capacity(16 * 1024));
    w.0.extend_from_slice(MAGIC);
    w.u8(VERSION);
    w.string(&f.name);
    w.string(&f.license);
    w.string(&f.source);
    w.zig(i64::from(f.metrics.x_height));
    w.zig(i64::from(f.metrics.ascender));
    w.zig(i64::from(f.metrics.descender));
    w.mm(f.style.min_height_mm, 0.1);
    w.mm(f.style.max_height_mm, 0.1);
    w.mm(f.style.pull_comp_mm, 0.01);
    w.mm(f.style.min_width_mm, 0.01);
    w.mm(f.style.run_below_mm, 0.1);
    w.u8(f.style.flags);

    let mut glyphs: Vec<&GlyphData> = f.glyphs.iter().collect();
    glyphs.sort_by_key(|g| g.ch);
    w.var(glyphs.len() as u64);
    let mut prev = 0u32;
    for g in glyphs {
        w.var(u64::from(g.ch as u32 - prev));
        prev = g.ch as u32;
        w.var(g.advance.max(0) as u64);
        w.var(g.components.len() as u64);
        w.var(g.strokes.len() as u64);
        w.var(g.areas.len() as u64);
        for &(c, dx, dy) in &g.components {
            w.var(u64::from(c as u32));
            w.zig(i64::from(dx));
            w.zig(i64::from(dy));
        }
        let mut cursor = [0i32; 2];
        for s in &g.strokes {
            w.u8(u8::from(s.lift));
            w.u8(s.ext[0].unwrap_or(255));
            w.u8(s.ext[1].unwrap_or(255));
            w.var(s.segs.len() as u64);
            for chunk in s.segs.chunks(8) {
                let mut bits = 0u8;
                for (k, seg) in chunk.iter().enumerate() {
                    if matches!(seg, SegData::Cubic(..)) {
                        bits |= 1 << k;
                    }
                }
                w.u8(bits);
            }
            w.point(s.start, &mut cursor);
            for seg in &s.segs {
                match *seg {
                    SegData::Line(p) => w.point(p, &mut cursor),
                    SegData::Cubic(a, b, p) => {
                        w.point(a, &mut cursor);
                        w.point(b, &mut cursor);
                        w.point(p, &mut cursor);
                    }
                }
            }
            w.var(s.widths.len() as u64);
            for &(pos, width) in &s.widths {
                w.u8(pos);
                w.var(u64::from(width));
            }
        }
        for a in &g.areas {
            w.var(a.rings.len() as u64);
            for ring in &a.rings {
                w.var(ring.len() as u64);
                for &p in ring {
                    w.point(p, &mut cursor);
                }
            }
        }
    }

    let mut kern = f.kerning.clone();
    kern.sort_by_key(|&(a, b, _)| (a, b));
    w.var(kern.len() as u64);
    let (mut pl, mut pr) = (0u32, 0u32);
    for (a, b, v) in kern {
        let (a, b) = (a as u32, b as u32);
        if a != pl {
            pr = 0;
        }
        w.var(u64::from(a - pl));
        w.zig(i64::from(b) - i64::from(pr));
        w.zig(i64::from(v));
        pl = a;
        pr = b;
    }
    w.var(f.kern_base.len() as u64);
    for &(c, b) in &f.kern_base {
        w.var(u64::from(c as u32));
        w.var(u64::from(b as u32));
    }
    if !f.routes.is_empty() {
        let mut routes: Vec<&(char, [Option<RoutePlan>; 2])> = f.routes.iter().collect();
        routes.sort_by_key(|r| r.0);
        w.u8(ROUTES_TAG);
        w.var(routes.len() as u64);
        let mut prev = 0u32;
        for (c, plans) in routes {
            w.var(u64::from(*c as u32 - prev));
            prev = *c as u32;
            for p in plans {
                w.u8(plan_kind(p));
                if let Some(RoutePlan::Whole(order) | RoutePlan::SplitSearch(order)) = p {
                    w.var(order.len() as u64);
                    for &(k, rev) in order {
                        w.var(((k as u64) << 1) | u64::from(rev));
                    }
                }
            }
        }
    }
    if let Some(m) = f.median_width {
        w.u8(WIDTH_TAG);
        w.var(u64::from(m));
    }
    if let Some(l) = &f.layout {
        w.u8(LAYOUT_TAG);
        w.var(l.scale.to_bits());
        w.zig(i64::from(l.rise));
        w.var(l.tables.len() as u64);
        w.0.extend_from_slice(&l.tables);
    }
    w.0
}

// ---------------------------------------------------------------------------------------
// Reader
// ---------------------------------------------------------------------------------------

struct R<'a> {
    b: &'a [u8],
    i: usize,
}

fn bad(what: &str) -> Error {
    Error::Parse(format!("invalid .kasfont file: {what}"))
}

impl R<'_> {
    fn u8(&mut self) -> Result<u8> {
        let v = *self.b.get(self.i).ok_or_else(|| bad("unexpected end"))?;
        self.i += 1;
        Ok(v)
    }
    fn var(&mut self) -> Result<u64> {
        let mut v = 0u64;
        for shift in (0..64).step_by(7) {
            let b = self.u8()?;
            v |= u64::from(b & 0x7f) << shift;
            if b & 0x80 == 0 {
                return Ok(v);
            }
        }
        Err(bad("number too long"))
    }
    fn count(&mut self, max: usize) -> Result<usize> {
        let n = self.var()?;
        if n > max as u64 {
            return Err(bad("count too large"));
        }
        Ok(n as usize)
    }
    fn zig(&mut self) -> Result<i64> {
        let v = self.var()?;
        Ok(((v >> 1) as i64) ^ -((v & 1) as i64))
    }
    fn coord(&mut self, base: i32) -> Result<i32> {
        let v = i64::from(base) + self.zig()?;
        if v.abs() > MAX_COORD {
            return Err(bad("coordinate out of range"));
        }
        Ok(v as i32)
    }
    fn small(&mut self) -> Result<i32> {
        let v = self.zig()?;
        if v.abs() > MAX_COORD {
            return Err(bad("value out of range"));
        }
        Ok(v as i32)
    }
    fn string(&mut self) -> Result<String> {
        let n = self.count(MAX_STRING)?;
        let end = self.i.checked_add(n).filter(|&e| e <= self.b.len()).ok_or_else(|| bad("string"))?;
        let s = std::str::from_utf8(&self.b[self.i..end]).map_err(|_| bad("text is not UTF-8"))?;
        self.i = end;
        Ok(s.to_string())
    }
    fn mm(&mut self, unit: f64) -> Result<f64> {
        let v = self.var()?;
        if v > 1_000_000 {
            return Err(bad("setting out of range"));
        }
        Ok(v as f64 * unit)
    }
    fn point(&mut self, cursor: &mut [i32; 2]) -> Result<[i32; 2]> {
        let p = [self.coord(cursor[0])?, self.coord(cursor[1])?];
        *cursor = p;
        Ok(p)
    }
    fn ch(&mut self, v: u64) -> Result<char> {
        u32::try_from(v).ok().and_then(char::from_u32).ok_or_else(|| bad("invalid character"))
    }
}

/// True if the bytes start with the `.kasfont` signature.
pub(crate) fn is_kasfont(bytes: &[u8]) -> bool {
    bytes.len() >= 8 && &bytes[..7] == MAGIC
}

/// Decode a font. Never panics on bad input.
pub(crate) fn decode(bytes: &[u8]) -> Result<FontData> {
    if !is_kasfont(bytes) {
        return Err(bad("missing KASFONT signature"));
    }
    if bytes[7] != VERSION {
        return Err(Error::Unsupported(format!(
            ".kasfont version {} is newer than this Kasnak (reads version {VERSION})",
            bytes[7]
        )));
    }
    let mut r = R { b: bytes, i: 8 };
    let name = r.string()?;
    let license = r.string()?;
    let source = r.string()?;
    let metrics = VMetrics { x_height: r.small()?, ascender: r.small()?, descender: r.small()? };
    let style = Style {
        min_height_mm: r.mm(0.1)?,
        max_height_mm: r.mm(0.1)?,
        pull_comp_mm: r.mm(0.01)?,
        min_width_mm: r.mm(0.01)?,
        run_below_mm: r.mm(0.1)?,
        flags: r.u8()?,
    };
    let n = r.count(MAX_GLYPHS)?;
    let mut glyphs = Vec::with_capacity(n);
    let mut prev = 0u64;
    for _ in 0..n {
        let cp = prev + r.var()?;
        prev = cp;
        let ch = r.ch(cp)?;
        let advance = i32::try_from(r.var()?)
            .ok()
            .filter(|&a| i64::from(a) <= MAX_COORD)
            .ok_or_else(|| bad("advance"))?;
        let (nc, ns, na) = (r.count(MAX_ITEMS)?, r.count(MAX_ITEMS)?, r.count(MAX_ITEMS)?);
        let mut components = Vec::with_capacity(nc);
        for _ in 0..nc {
            let c = r.var()?;
            components.push((r.ch(c)?, r.small()?, r.small()?));
        }
        let mut cursor = [0i32; 2];
        let mut strokes = Vec::with_capacity(ns);
        for _ in 0..ns {
            let flags = r.u8()?;
            let e0 = r.u8()?;
            let e1 = r.u8()?;
            let nseg = r.count(MAX_ITEMS)?;
            let mut kinds = Vec::with_capacity(nseg);
            for k in 0..nseg.div_ceil(8) {
                let bits = r.u8()?;
                for j in 0..8 {
                    if k * 8 + j < nseg {
                        kinds.push(bits & (1 << j) != 0);
                    }
                }
            }
            let start = r.point(&mut cursor)?;
            let mut segs = Vec::with_capacity(nseg);
            for cubic in kinds {
                segs.push(if cubic {
                    let a = r.point(&mut cursor)?;
                    let b = r.point(&mut cursor)?;
                    SegData::Cubic(a, b, r.point(&mut cursor)?)
                } else {
                    SegData::Line(r.point(&mut cursor)?)
                });
            }
            let nk = r.count(256)?;
            let mut widths = Vec::with_capacity(nk);
            for _ in 0..nk {
                let pos = r.u8()?;
                let w = u32::try_from(r.var()?)
                    .ok()
                    .filter(|&w| i64::from(w) <= MAX_COORD)
                    .ok_or_else(|| bad("width"))?;
                widths.push((pos, w));
            }
            let pick = |v: u8| if v == 255 { None } else { Some(v) };
            strokes.push(StrokeData { start, segs, widths, ext: [pick(e0), pick(e1)], lift: flags & 1 != 0 });
        }
        let mut areas = Vec::with_capacity(na);
        for _ in 0..na {
            let nr = r.count(MAX_ITEMS)?;
            let mut rings = Vec::with_capacity(nr);
            for _ in 0..nr {
                let np = r.count(MAX_ITEMS * 4)?;
                let mut ring = Vec::with_capacity(np);
                for _ in 0..np {
                    ring.push(r.point(&mut cursor)?);
                }
                rings.push(ring);
            }
            areas.push(AreaData { rings });
        }
        glyphs.push(GlyphData { ch, advance, components, strokes, areas });
    }
    let nk = r.count(MAX_KERN)?;
    let mut kerning = Vec::with_capacity(nk);
    let (mut pl, mut pr) = (0u64, 0i64);
    for _ in 0..nk {
        let a = pl + r.var()?;
        if a != pl {
            pr = 0;
        }
        let b = pr + r.zig()?;
        let v = r.small()?;
        kerning.push((r.ch(a)?, r.ch(u64::try_from(b).map_err(|_| bad("kerning"))?)?, v));
        pl = a;
        pr = b;
    }
    let nb = r.count(MAX_GLYPHS)?;
    let mut kern_base = Vec::with_capacity(nb);
    for _ in 0..nb {
        let (c, b) = (r.var()?, r.var()?);
        kern_base.push((r.ch(c)?, r.ch(b)?));
    }
    let mut routes = Vec::new();
    if r.i < r.b.len() && r.b[r.i] == ROUTES_TAG {
        r.i += 1;
        let n = r.count(MAX_GLYPHS)?;
        routes.reserve(n);
        let mut prev = 0u64;
        for _ in 0..n {
            let cp = prev + r.var()?;
            prev = cp;
            let c = r.ch(cp)?;
            let mut plans: [Option<RoutePlan>; 2] = [None, None];
            for slot in &mut plans {
                *slot = match r.u8()? {
                    0 => None,
                    1 => Some(RoutePlan::Authored),
                    kind @ (2 | 3) => {
                        let m = r.count(64)?;
                        let mut order = Vec::with_capacity(m);
                        for _ in 0..m {
                            let v = r.var()?;
                            order.push(((v >> 1).min(1 << 16) as usize, v & 1 == 1));
                        }
                        Some(if kind == 2 { RoutePlan::Whole(order) } else { RoutePlan::SplitSearch(order) })
                    }
                    4 => Some(RoutePlan::SplitWalk),
                    _ => return Err(bad("unknown route kind")),
                };
            }
            routes.push((c, plans));
        }
    }
    let mut median_width = None;
    if r.i < r.b.len() && r.b[r.i] == WIDTH_TAG {
        r.i += 1;
        let w = u32::try_from(r.var()?).ok().filter(|&w| i64::from(w) <= MAX_COORD);
        median_width = Some(w.ok_or_else(|| bad("width"))?);
    }
    let mut layout = None;
    if r.i < r.b.len() && r.b[r.i] == LAYOUT_TAG {
        r.i += 1;
        let scale = f64::from_bits(r.var()?);
        let rise = r.small()?;
        let n = r.count(MAX_LAYOUT)?;
        let end = r.i.checked_add(n).filter(|&e| e <= r.b.len()).ok_or_else(|| bad("shaping rules"))?;
        if !(scale > 0.0 && scale < 1000.0) {
            return Err(bad("shaping scale"));
        }
        layout = Some(LayoutData { scale, rise, tables: r.b[r.i..end].to_vec() });
    }
    Ok(FontData {
        name,
        license,
        source,
        metrics,
        style,
        glyphs,
        kerning,
        kern_base,
        routes,
        median_width,
        layout,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> FontData {
        FontData {
            name: "Test Font".into(),
            license: "SIL OFL 1.1".into(),
            source: "unit test".into(),
            metrics: VMetrics { x_height: 500, ascender: 760, descender: -220 },
            style: Style::default(),
            glyphs: vec![
                GlyphData {
                    ch: 'I',
                    advance: 240,
                    components: vec![],
                    strokes: vec![StrokeData {
                        start: [120, 0],
                        segs: vec![SegData::Line([120, 700])],
                        widths: vec![(0, 100)],
                        ext: [Some(50), Some(50)],
                        lift: false,
                    }],
                    areas: vec![],
                },
                GlyphData {
                    ch: 'O',
                    advance: 700,
                    components: vec![],
                    strokes: vec![StrokeData {
                        start: [350, 0],
                        segs: vec![
                            SegData::Cubic([600, 0], [650, 700], [350, 700]),
                            SegData::Cubic([50, 700], [100, 0], [350, 0]),
                            SegData::Line([351, 1]),
                        ],
                        widths: vec![(0, 60), (128, 110), (255, 60)],
                        ext: [None, None],
                        lift: false,
                    }],
                    areas: vec![AreaData {
                        rings: vec![vec![[0, 0], [10, 0], [10, -10]], vec![[2, -2], [3, -3], [2, -3]]],
                    }],
                },
                GlyphData {
                    ch: 'Í',
                    advance: 240,
                    components: vec![('I', 0, 0), ('\u{F0000}', 120, 760)],
                    strokes: vec![],
                    areas: vec![],
                },
            ],
            kerning: vec![('A', 'V', -40), ('A', 'W', -30), ('V', 'A', -40)],
            kern_base: vec![('Í', 'I')],
            routes: vec![
                ('I', [Some(RoutePlan::Whole(vec![(0, true)])), None]),
                (
                    'O',
                    [Some(RoutePlan::SplitSearch(vec![(1, false), (0, true)])), Some(RoutePlan::SplitWalk)],
                ),
                ('Í', [Some(RoutePlan::Authored), None]),
            ],
            median_width: Some(95),
            layout: Some(LayoutData { scale: 0.341_796_875, rise: -12, tables: vec![0, 1, 0, 0, 7, 9] }),
        }
    }

    #[test]
    fn round_trip() {
        let f = sample();
        let bytes = encode(&f);
        assert!(is_kasfont(&bytes));
        let back = decode(&bytes).unwrap();
        let mut sorted = f.clone();
        sorted.glyphs.sort_by_key(|g| g.ch);
        assert_eq!(back, sorted);
        assert_eq!(glyph_id_char(7), '\u{F0007}');
    }

    #[test]
    fn truncated_and_garbage_input_is_an_error() {
        let bytes = encode(&sample());
        // Without its optional sections, or the later ones, the file is still complete (older writers).
        let base = encode(&FontData { routes: Vec::new(), median_width: None, layout: None, ..sample() });
        let routed = encode(&FontData { median_width: None, layout: None, ..sample() });
        let widths = encode(&FontData { layout: None, ..sample() });
        assert!(bytes.len() > widths.len() && bytes.starts_with(&widths));
        assert!(widths.starts_with(&routed) && routed.starts_with(&base));
        for n in 0..bytes.len() {
            if n == base.len() || n == routed.len() || n == widths.len() {
                let d = decode(&bytes[..n]).unwrap();
                assert_eq!(d.routes.is_empty(), n == base.len());
                assert_eq!(d.median_width.is_some(), n == widths.len());
                assert!(d.layout.is_none());
                continue;
            }
            assert!(decode(&bytes[..n]).is_err(), "prefix {n} decoded");
        }
        // An unknown section is ignored (newer writers).
        let mut later = base.clone();
        later.extend_from_slice(b"Zfuture");
        assert!(decode(&later).unwrap().routes.is_empty());
        assert!(decode(b"not a font at all").is_err());
        let mut newer = bytes.clone();
        newer[7] = 99;
        assert!(matches!(decode(&newer), Err(Error::Unsupported(_))));
        // Flipping bytes never panics.
        for i in 8..bytes.len() {
            let mut b = bytes.clone();
            b[i] ^= 0xA5;
            let _ = decode(&b);
        }
    }
}
