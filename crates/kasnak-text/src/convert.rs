//! TrueType / OpenType → `.kasfont` embroidery font conversion (LT-04, D-55).
//!
//! Every glyph outline is merged into overlap-free polygons, split into satin columns along
//! its skeleton ([`strokify`]: centre lines with width profiles, joints, free ends extended
//! to the outline) and fitted with cubic curves ([`fit`]). Accented letters stay composites
//! (base letter + mark) when the font builds them that way; accented letters the font lacks
//! are built from its own base letters and marks. Pair kerning is measured by shaping
//! letter pairs. The recommended size range follows the stroke widths (`info.rs` rule).
//!
//! The same converter builds the built-in fonts (`fonts::registry`) with per-font tuning.
//! See `docs/engine/lettering.md`, section "Fonts".

mod fit;
pub(crate) mod strokify;
mod ttf;

use std::collections::{HashMap, HashSet};

use kasnak_core::{Error, Point, Result};
use kasnak_geom::{FillRule, Polygon};
use rustybuzz::ttf_parser::{GlyphId, name_id};

use crate::fonts::kasfont::{self, AreaData, FontData, GlyphData, LayoutData, PRIVATE_BASE, Style, VMetrics};
use crate::fonts::latin;
use strokify::Params;
use ttf::Source;

/// File extension of Kasnak embroidery fonts.
pub const KASFONT_EXTENSION: &str = "kasfont";

/// Largest font file accepted by [`convert_font`] (bytes).
pub const MAX_FONT_BYTES: usize = 32 * 1024 * 1024;

/// Note always given first for user fonts (D-55).
pub const LICENCE_NOTE: &str = "You are responsible for the licence of this font: make sure it allows \
embedding in your designs and conversion into an embroidery font.";

/// Result of [`convert_font`].
#[derive(Debug, Clone, PartialEq)]
pub struct ConvertedFont {
    /// The `.kasfont` bytes (store them as a design asset or a file).
    pub kasfont: Vec<u8>,
    /// Font name (family and style) shown to the user.
    pub name: String,
    /// What the conversion did and which glyphs may need a look, in plain language. The
    /// first note always says that the licence of a user font is the user's responsibility.
    pub notes: Vec<String>,
}

/// Convert a TrueType / OpenType font (`.ttf`, `.otf`, first face of a `.ttc`) into a Kasnak
/// embroidery font. `file_name` is only used for the name when the font has none.
///
/// Converted characters: printable ASCII, Latin-1, Latin Extended-A and -B, Greek, Cyrillic,
/// common punctuation and currency signs — those the font has. Errors: not a font
/// (`Error::Parse`), larger than [`MAX_FONT_BYTES`], no convertible letters.
pub fn convert_font(file_name: &str, bytes: &[u8]) -> Result<ConvertedFont> {
    if bytes.len() > MAX_FONT_BYTES {
        return Err(Error::Invalid(format!("the font file is larger than {} MB", MAX_FONT_BYTES >> 20)));
    }
    let opts = Options::user(file_name);
    let (mut data, notes) = convert_with(bytes, &opts)?;
    add_routes(&mut data)?;
    Ok(ConvertedFont { kasfont: kasfont::encode(&data), name: data.name, notes })
}

/// Glyphs with fewer strokes are routed at run time (the search is trivial for them).
const MIN_STORED_ROUTE_STROKES: usize = 3;

/// Plan the sewing route of every glyph (both parities: satin over the lettering underlay,
/// and running stitch) and store it, so the first use of the font rebuilds the routes instead
/// of searching them. Planned on the font exactly as it is read back, so the stored routes give
/// the same stitches as planning at run time. Routes already stored (glyphs kept from an earlier
/// build of the font) stay.
pub(crate) fn add_routes(data: &mut FontData) -> Result<()> {
    use crate::builtin::Parity;
    let font = crate::fonts::model::KasFont::from_bytes(&kasfont::encode(data))?;
    let stored: HashSet<char> = data.routes.iter().map(|r| r.0).collect();
    // A font with shaping rules sews the glyphs it stores by glyph id; its characters only name them.
    let sewn: Vec<char> = if data.layout.is_some() {
        data.glyphs.iter().map(|g| g.ch).filter(|&c| kasfont::is_private(c)).collect()
    } else {
        font.chars()
    };
    for c in sewn {
        let Some(g) = font.any_glyph(c).filter(|_| !stored.contains(&c)) else { continue };
        if g.glyph.strokes.len() < MIN_STORED_ROUTE_STROKES {
            continue;
        }
        data.routes.push((c, [Parity::Return, Parity::Far].map(|p| Some(g.glyph.search_plan(p)))));
    }
    data.routes.sort_by_key(|r| r.0);
    Ok(())
}

/// Display name of a font asset (`.kasfont` or TrueType / OpenType), or `None` if the bytes
/// are not a font Kasnak can read.
pub fn font_asset_name(bytes: &[u8]) -> Option<String> {
    if kasfont::is_kasfont(bytes) {
        return kasfont::decode(bytes).ok().map(|f| f.name);
    }
    let face = rustybuzz::ttf_parser::Face::parse(bytes, 0).ok()?;
    crate::fonts::face_name(&face)
}

/// Conversion options (the built-in fonts are tuned through these).
#[derive(Debug, Clone)]
pub(crate) struct Options {
    /// Font name; `None` = from the font's name table (or the file name).
    pub name: Option<String>,
    /// Licence of a bundled font; empty for user fonts.
    pub license: String,
    /// Provenance line; `None` = from the font's name table.
    pub source: Option<String>,
    /// Characters to convert (those the font has or that can be built from its marks).
    pub chars: Vec<char>,
    pub params: Params,
    /// Per-character overrides of the conversion settings.
    pub per_char: HashMap<char, Params>,
    /// Sewing style; `None` = derived from the stroke widths.
    pub style: Option<Style>,
    /// File name used when the font has no name.
    pub file_name: String,
    /// User font: start the notes with [`LICENCE_NOTE`].
    pub user: bool,
    /// Picker category; `None` = from the font's OS/2 classification.
    pub category: Option<crate::info::FontCategory>,
    /// Chinese, Japanese or Korean font: the height of its characters (not its capitals) is the
    /// letter height, and the forms for vertical text are converted too.
    pub east_asian: bool,
    /// Characters that height is measured on (empty = `chars`).
    pub body: Vec<char>,
    /// Keep the font's own shaping rules and convert every glyph (D-117: Arabic, Hebrew, Thai,
    /// Devanagari…): the characters are those the font maps, and `chars` is ignored.
    pub layout: bool,
    /// The letter height is the height of these letters (the alef, the Thai consonants…); empty =
    /// the capitals.
    pub height_of: Vec<char>,
}

/// Characters converted from user fonts.
fn user_chars() -> Vec<char> {
    let ranges: [(u32, u32); 10] = [
        (0x20, 0x7E),
        (0xA0, 0x24F),
        (0x370, 0x3FF),
        (0x400, 0x45F),
        (0x490, 0x4FF),
        (0x2010, 0x2027),
        (0x2030, 0x205E),
        (0x20A0, 0x20C0),
        (0x2116, 0x2122),
        (0x0300, 0x0328),
    ];
    ranges.iter().flat_map(|&(a, b)| (a..=b).filter_map(char::from_u32)).filter(|c| !c.is_control()).collect()
}

impl Options {
    pub(crate) fn user(file_name: &str) -> Options {
        Options {
            name: None,
            license: String::new(),
            source: None,
            chars: user_chars(),
            params: Params::default(),
            per_char: HashMap::new(),
            style: None,
            file_name: file_name.to_string(),
            user: true,
            category: None,
            east_asian: false,
            body: Vec::new(),
            layout: false,
            height_of: Vec::new(),
        }
    }
}

/// Glyphs being converted: `GlyphId` → the character it is stored under.
struct Names {
    of: HashMap<u16, char>,
    next_private: u32,
}

impl Names {
    fn char_for(&mut self, g: GlyphId) -> char {
        if let Some(&c) = self.of.get(&g.0) {
            return c;
        }
        let c = char::from_u32(PRIVATE_BASE + self.next_private).unwrap_or('\u{F0000}');
        self.next_private += 1;
        self.of.insert(g.0, c);
        c
    }
}

/// Overlap-free polygons of a glyph (Y up, `.kasfont` units).
/// The outer contours of a glyph as drawn (before merging), when it has several that overlap
/// (fonts made from variable masters keep overlapping strokes): each one is usually a whole
/// stroke, used when the merged shape cannot be split into columns.
fn glyph_strokes_as_drawn(src: &Source, g: GlyphId) -> Vec<Polygon> {
    let rings = src.outline(g);
    let areas: Vec<f64> = rings.iter().map(|r| kasnak_geom::polyline::signed_area(r)).collect();
    let Some(main) = areas.iter().copied().max_by(|a, b| a.abs().total_cmp(&b.abs())) else {
        return Vec::new();
    };
    rings
        .iter()
        .zip(&areas)
        .filter(|(_, a)| a.signum() == main.signum())
        .map(|(r, _)| Polygon::from_ring(r.clone()))
        .collect()
}

fn glyph_polys(src: &Source, g: GlyphId) -> Vec<Polygon> {
    let rings = src.outline(g);
    if rings.is_empty() {
        return Vec::new();
    }
    kasnak_geom::boolean::simplify_rings(&rings, FillRule::NonZero)
}

fn pt(p: Point) -> [i32; 2] {
    [p.x.round() as i32, p.y.round() as i32]
}

fn areas_of(polys: &[Polygon]) -> Vec<AreaData> {
    polys
        .iter()
        .map(|p| {
            let simple =
                |r: &[Point]| kasnak_geom::simplify_ring(r, 0.8).into_iter().map(pt).collect::<Vec<_>>();
            let mut rings = vec![simple(&p.outer)];
            rings.extend(p.holes.iter().map(|h| simple(h)));
            AreaData { rings: rings.into_iter().filter(|r| r.len() >= 3).collect() }
        })
        .filter(|a| !a.rings.is_empty())
        .collect()
}

/// Bounding box of polygons `(min, max)`.
fn bbox(polys: &[Polygon]) -> Option<(Point, Point)> {
    let b = kasnak_geom::polygon::bounds(polys);
    (!b.is_empty() && b.min.is_finite()).then_some((b.min, b.max))
}

struct Converter<'a> {
    src: Source<'a>,
    opts: &'a Options,
    names: Names,
    glyphs: HashMap<char, GlyphData>,
    problems: Vec<(char, String)>,
    widths: Vec<f64>,
    /// Glyphs of letters stored under glyph ids (`Options::layout`): their widths set the style.
    letters: HashSet<char>,
}

impl Converter<'_> {
    fn params_for(&self, c: char) -> Params {
        self.opts.per_char.get(&c).copied().unwrap_or(self.opts.params)
    }

    /// Convert glyph `g` stored as `c` (and its components), once.
    fn convert_glyph(&mut self, c: char, g: GlyphId, depth: usize) {
        if self.glyphs.contains_key(&c) || depth > 4 {
            return;
        }
        let advance = self.src.advance(g).round() as i32;
        if let Some(comps) = self.src.components(g) {
            let mut list = Vec::with_capacity(comps.len());
            for (cg, dx, dy) in comps {
                let cc = self.names.char_for(cg);
                list.push((cc, dx.round() as i32, dy.round() as i32));
                self.convert_glyph(cc, cg, depth + 1);
            }
            self.glyphs.insert(
                c,
                GlyphData { ch: c, advance, components: list, strokes: Vec::new(), areas: Vec::new() },
            );
            return;
        }
        let polys = glyph_polys(&self.src, g);
        let raw = glyph_strokes_as_drawn(&self.src, g);
        let glyph = self.strokes_glyph(c, advance, &polys, &raw);
        self.glyphs.insert(c, glyph);
    }

    fn strokes_glyph(&mut self, c: char, advance: i32, polys: &[Polygon], raw: &[Polygon]) -> GlyphData {
        let mut p = self.params_for(c);
        if self.opts.layout {
            p.edges = Some((0.0, f64::from(advance)));
        }
        let s = strokify::strokify(polys, raw, &p);
        for msg in s.problems {
            self.problems.push((c, msg));
        }
        let strokes: Vec<_> = s.strokes.iter().filter_map(|s| fit::fit_stroke(s, p.fit)).collect();
        if (c.is_alphanumeric() && !kasfont::is_private(c)) || self.letters.contains(&c) {
            for st in &strokes {
                self.widths.extend(st.widths.iter().map(|&(_, w)| f64::from(w)));
            }
        }
        GlyphData { ch: c, advance, components: Vec::new(), strokes, areas: areas_of(&s.areas) }
    }

    /// Outline polygons of a character (composites resolved).
    fn polys_of(&self, c: char) -> Vec<Polygon> {
        self.src.glyph(c).map(|g| glyph_polys(&self.src, g)).unwrap_or_default()
    }

    /// Build a missing accented letter from the font's base letter and mark.
    fn synthesize(&mut self, c: char) -> Option<String> {
        let (base, mark) = latin::decompose(c)?;
        // Dotless i / j: fall back to the dotted letter without its dot.
        let base_char = if self.src.glyph(base).is_some() {
            base
        } else {
            match base {
                'ı' if self.src.glyph('i').is_some() => {
                    self.make_dotless('ı', 'i')?;
                    'ı'
                }
                'ȷ' if self.src.glyph('j').is_some() => {
                    self.make_dotless('ȷ', 'j')?;
                    'ȷ'
                }
                _ => return None,
            }
        };
        let (_, candidates) = latin::MARKS.iter().find(|m| m.0 == mark)?;
        let mark_char =
            std::iter::once(mark).chain(candidates.iter().copied()).find(|&m| self.src.glyph(m).is_some())?;
        let base_polys = if base_char == base && self.src.glyph(base).is_some() {
            self.polys_of(base)
        } else {
            self.dotless_polys(match base_char {
                'ȷ' => 'j',
                _ => 'i',
            })
        };
        let mark_polys = self.polys_of(mark_char);
        let (bmin, bmax) = bbox(&base_polys)?;
        let (mmin, mmax) = bbox(&mark_polys)?;
        let below = latin::is_below(mark);
        let (dx, dy) = if below {
            let x =
                if mark == '\u{0328}' { bmax.x - (mmax.x - mmin.x) * 0.6 } else { (bmin.x + bmax.x) / 2.0 };
            let target_top = if mark == '\u{0328}' { 30.0 } else { 15.0 };
            (x - (mmin.x + mmax.x) / 2.0, self.src.rise + target_top - mmax.y)
        } else {
            let gap = self.accent_gap(bmax.y > self.src.metrics().0 + 100.0);
            let top_x = self.top_centre(&base_polys).unwrap_or((bmin.x + bmax.x) / 2.0);
            (top_x - (mmin.x + mmax.x) / 2.0, bmax.y + gap - mmin.y)
        };
        let base_g = self.src.glyph(base_char).or_else(|| self.src.glyph(base));
        let advance = base_g.map(|g| self.src.advance(g)).unwrap_or(bmax.x + 50.0).round() as i32;
        if let Some(g) = self.src.glyph(base_char) {
            self.convert_glyph(base_char, g, 0);
        }
        let mg = self.src.glyph(mark_char)?;
        self.convert_glyph(mark_char, mg, 0);
        self.glyphs.insert(
            c,
            GlyphData {
                ch: c,
                advance,
                components: vec![(base_char, 0, 0), (mark_char, dx.round() as i32, dy.round() as i32)],
                strokes: Vec::new(),
                areas: Vec::new(),
            },
        );
        Some(format!("{c} (built from {base_char} and {mark_char})"))
    }

    /// Gap between a letter and an accent above it, measured on letters the font has.
    fn accent_gap(&self, upper: bool) -> f64 {
        let pairs: &[(char, char)] = if upper {
            &[('É', 'E'), ('Á', 'A'), ('Ó', 'O')]
        } else {
            &[('é', 'e'), ('á', 'a'), ('ó', 'o')]
        };
        for &(acc, base) in pairs {
            let (a, b) = (self.polys_of(acc), self.polys_of(base));
            if let (Some((_, bmax)), false) = (bbox(&b), a.is_empty()) {
                // The accent: parts of the accented letter above the base letter.
                let marks: Vec<Polygon> = a.into_iter().filter(|p| p.bounds().min.y > bmax.y - 5.0).collect();
                if let Some((mmin, _)) = bbox(&marks) {
                    return (mmin.y - bmax.y).clamp(10.0, 200.0);
                }
            }
        }
        if upper { 70.0 } else { 60.0 }
    }

    /// x of the middle of the top quarter of a shape (accents sit there, also on slanted
    /// letters).
    fn top_centre(&self, polys: &[Polygon]) -> Option<f64> {
        let (min, max) = bbox(polys)?;
        let y0 = max.y - (max.y - min.y) * 0.25;
        let xs: Vec<f64> =
            polys.iter().flat_map(|p| p.outer.iter()).filter(|q| q.y >= y0).map(|q| q.x).collect();
        if xs.is_empty() {
            return None;
        }
        let (lo, hi) = xs.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &x| (a.min(x), b.max(x)));
        Some((lo + hi) / 2.0)
    }

    /// Polygons of `i` / `j` without the dot (the parts whose bottom is below mid x-height).
    fn dotless_polys(&self, dotted: char) -> Vec<Polygon> {
        let xh = self.src.metrics().0;
        self.polys_of(dotted).into_iter().filter(|p| p.bounds().min.y < xh * 0.5).collect()
    }

    fn make_dotless(&mut self, c: char, dotted: char) -> Option<()> {
        if self.glyphs.contains_key(&c) {
            return Some(());
        }
        let polys = self.dotless_polys(dotted);
        if polys.is_empty() {
            return None;
        }
        let g = self.src.glyph(dotted)?;
        let advance = self.src.advance(g).round() as i32;
        let glyph = self.strokes_glyph(c, advance, &polys, &[]);
        self.glyphs.insert(c, glyph);
        Some(())
    }
}

/// Convert with options: the font data and the notes.
pub(crate) fn convert_with(bytes: &[u8], opts: &Options) -> Result<(FontData, Vec<String>)> {
    let mut src = Source::new(bytes)?;
    if opts.east_asian {
        src.fit_body(if opts.body.is_empty() { &opts.chars } else { &opts.body });
    }
    if !opts.height_of.is_empty() {
        src.fit_height(&opts.height_of);
    }
    let mut notes: Vec<String> = Vec::new();
    if opts.user {
        notes.push(LICENCE_NOTE.into());
    }
    // Characters the font maps directly.
    let wanted: Vec<char> = if opts.layout { src.mapped_chars() } else { opts.chars.clone() };
    let mut names = Names { of: HashMap::new(), next_private: 0 };
    if opts.layout {
        // Every glyph under its glyph id: the shaper picks them (positional forms, ligatures, marks).
        for gid in 1..src.face.number_of_glyphs() {
            names.of.insert(gid, kasfont::glyph_id_char(gid));
        }
    }
    let mut present: Vec<char> = Vec::new();
    for &c in &wanted {
        if let Some(g) = src.glyph(c) {
            names.of.entry(g.0).or_insert(c);
            present.push(c);
        }
    }
    if !present.iter().any(|c| c.is_alphabetic()) {
        return Err(Error::Invalid("the font has no letters Kasnak can convert".into()));
    }
    let letters: HashSet<char> = present
        .iter()
        .filter(|c| opts.layout && c.is_alphabetic())
        .filter_map(|&c| src.glyph(c).map(|g| kasfont::glyph_id_char(g.0)))
        .collect();
    let mut cv = Converter {
        src,
        opts,
        names,
        glyphs: HashMap::new(),
        problems: Vec::new(),
        widths: Vec::new(),
        letters,
    };
    for &c in &present {
        if let Some(g) = cv.src.glyph(c) {
            // A glyph shared by several characters is converted once per character name.
            let stored = cv.names.of.get(&g.0).copied().unwrap_or(c);
            if stored != c {
                cv.convert_glyph(stored, g, 0);
                let adv = cv.src.advance(g).round() as i32;
                cv.glyphs.insert(
                    c,
                    GlyphData {
                        ch: c,
                        advance: adv,
                        components: vec![(stored, 0, 0)],
                        strokes: vec![],
                        areas: vec![],
                    },
                );
            } else {
                cv.convert_glyph(c, g, 0);
            }
        }
    }
    if opts.layout {
        for gid in 1..cv.src.face.number_of_glyphs() {
            cv.convert_glyph(kasfont::glyph_id_char(gid), GlyphId(gid), 0);
        }
    }
    if opts.east_asian {
        for (c, g) in cv.src.vertical_forms(&present) {
            cv.convert_glyph(kasfont::vertical_form(c), g, 0);
        }
    }
    // Missing accented letters built from the font's own letters and marks.
    let mut built = Vec::new();
    for &c in &wanted {
        if !opts.layout
            && !cv.glyphs.contains_key(&c)
            && latin::decompose(c).is_some()
            && let Some(msg) = cv.synthesize(c)
        {
            built.push(msg);
        }
    }
    // Ĳ ĳ Ŀ ŀ: two glyphs side by side.
    for (c, a, b) in [('Ĳ', 'I', 'J'), ('ĳ', 'i', 'j'), ('Ŀ', 'L', '·'), ('ŀ', 'l', '·')] {
        if !wanted.contains(&c) || cv.glyphs.contains_key(&c) {
            continue;
        }
        let (Some(ga), Some(gb)) = (cv.glyphs.get(&a), cv.glyphs.get(&b)) else { continue };
        let (aa, ab) = (ga.advance, gb.advance);
        let (dx, advance) =
            if b == '·' { ((aa as f64 * 0.8) as i32 - ab / 2, aa + ab / 3) } else { (aa, aa + ab) };
        cv.glyphs.insert(
            c,
            GlyphData {
                ch: c,
                advance,
                components: vec![(a, 0, 0), (b, dx, 0)],
                strokes: vec![],
                areas: vec![],
            },
        );
        built.push(format!("{c} (built from {a} and {b})"));
    }
    if !built.is_empty() {
        notes.push(format!(
            "Built {} accented letters the font lacks from its own letters and accents: {}.",
            built.len(),
            built.join(", ")
        ));
    }

    // Kerning.
    let kern_chars: Vec<char> =
        "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789.,:;-'\"!?()/&«»‘’“”"
            .chars()
            .chain(('А'..='я').chain('Α'..='Ω').chain('α'..='ω')) // Russian, Greek (D-115)
            .filter(|c| cv.glyphs.contains_key(c))
            .collect();
    // Fonts with shaping rules kern by them (GPOS).
    let kerning = if opts.layout { Vec::new() } else { cv.src.kerning(&kern_chars, 4.0) };
    let mut kern_base: Vec<(char, char)> = cv
        .glyphs
        .keys()
        .filter_map(|&c| latin::kern_base(c).filter(|b| cv.glyphs.contains_key(b)).map(|b| (c, b)))
        .collect();
    kern_base.sort_unstable();

    // Metrics and style.
    let (xh, asc, desc) = cv.src.metrics();
    let metrics = VMetrics {
        x_height: xh.round() as i32,
        ascender: asc.round() as i32,
        descender: desc.round() as i32,
    };
    let mut style = match opts.style {
        Some(s) => s,
        None => derived_style(&cv.widths),
    };
    let category = opts.category.unwrap_or_else(|| crate::fonts::detect_category(&cv.src.face));
    style.flags = (style.flags & !7) | kasfont::category_code(category);
    if opts.east_asian {
        style.flags |= kasfont::EAST_ASIAN;
    }

    // Names.
    let family = crate::fonts::face_name(&cv.src.face);
    let name = opts.name.clone().or(family.clone()).unwrap_or_else(|| {
        let stem = opts.file_name.rsplit(['/', '\\']).next().unwrap_or(&opts.file_name);
        stem.rsplit_once('.').map_or(stem, |(s, _)| s).to_string()
    });
    let source = opts.source.clone().unwrap_or_else(|| {
        let version = cv.src.name(name_id::VERSION).unwrap_or_default();
        let copyright = cv.src.name(name_id::COPYRIGHT_NOTICE).unwrap_or_default();
        let mut s = format!("Converted from {}", family.clone().unwrap_or_else(|| opts.file_name.clone()));
        if !version.is_empty() {
            s.push_str(&format!(" ({version})"));
        }
        if !copyright.is_empty() {
            s.push_str(&format!(". {copyright}"));
        }
        s
    });

    // Notes about the result.
    let letters = cv.glyphs.keys().filter(|c| !kasfont::is_private(**c)).count();
    notes.push(format!("Converted {letters} characters into satin columns along their centre lines."));
    let mut problems: Vec<(char, String)> =
        cv.problems.iter().filter(|p| opts.layout || !kasfont::is_private(p.0)).cloned().collect();
    problems.sort_by_key(|p| p.0);
    problems.dedup_by_key(|p| p.0);
    if !problems.is_empty() {
        let list: Vec<String> =
            problems.iter().take(16).map(|(c, why)| format!("{} ({why})", glyph_label(*c))).collect();
        let more =
            if problems.len() > 16 { format!(" and {} more", problems.len() - 16) } else { String::new() };
        notes.push(format!(
            "Some parts could not be split into satin columns and are filled instead; check them in the preview: {}{more}.",
            list.join(", ")
        ));
    }
    let required: HashSet<char> = latin::required_chars().into_iter().collect();
    let mut missing: Vec<char> = required.iter().copied().filter(|c| !cv.glyphs.contains_key(c)).collect();
    missing.sort_unstable();
    if opts.layout {
        // Fonts for other scripts: the Latin letters they lack are no news.
    } else if !missing.is_empty() && missing.len() < 120 {
        let list: String = missing.iter().filter(|c| !c.is_whitespace()).collect();
        if !list.is_empty() {
            notes.push(format!("The font has no glyphs for: {list} (they are sewn as a box)."));
        }
    } else if !missing.is_empty() {
        notes.push(format!(
            "The font lacks {} of the Latin characters Kasnak expects (they are sewn as a box).",
            missing.len()
        ));
    }
    notes.push(format!(
        "Recommended capital height: {:.1}–{:.0} mm. Thin strokes are widened to {:.1} mm at small sizes.",
        style.min_height_mm, style.max_height_mm, style.min_width_mm
    ));

    let layout = opts.layout.then(|| LayoutData {
        scale: cv.src.scale,
        rise: cv.src.rise.round() as i32,
        tables: cv.src.shaping_tables(),
    });
    let mut glyphs: Vec<GlyphData> = cv.glyphs.into_values().collect();
    glyphs.sort_by_key(|g| g.ch);
    let data = FontData {
        name,
        license: opts.license.clone(),
        source,
        metrics,
        style,
        glyphs,
        kerning,
        kern_base,
        routes: Vec::new(),
        median_width: None,
        layout,
    };
    Ok((data, notes))
}

/// A character for the notes; a glyph without one by its number.
fn glyph_label(c: char) -> String {
    if kasfont::is_private(c) { format!("glyph {}", c as u32 - PRIVATE_BASE) } else { c.to_string() }
}

/// Size range and widths from the measured stroke widths (`info.rs` rule).
fn derived_style(widths: &[f64]) -> Style {
    let mut w: Vec<f64> = widths.iter().copied().filter(|w| *w > 0.0).collect();
    w.sort_by(f64::total_cmp);
    let pct =
        |q: f64| -> f64 { if w.is_empty() { 91.0 } else { w[((w.len() - 1) as f64 * q).round() as usize] } };
    let cap = f64::from(kasfont::CAP);
    let (min, max) = crate::info::stroke_size_range(pct(0.10) / cap, pct(0.90) / cap);
    Style {
        min_height_mm: min,
        max_height_mm: max,
        pull_comp_mm: 0.2,
        min_width_mm: 0.8,
        run_below_mm: (min * 0.7).clamp(3.0, 6.0),
        flags: 0,
    }
}

/// Overlap-free polygons of characters of a font file (design aid).
#[cfg(test)]
pub(crate) fn debug_source(bytes: &[u8]) -> impl Fn(char) -> Vec<Polygon> + '_ {
    move |c| {
        let src = Source::new(bytes).expect("font");
        src.glyph(c).map(|g| glyph_polys(&src, g)).unwrap_or_default()
    }
}

/// Signed areas of a character's contours as drawn (design aid).
#[cfg(test)]
pub(crate) fn debug_rings(bytes: &[u8], c: char) -> Vec<f64> {
    let src = Source::new(bytes).expect("font");
    src.glyph(c)
        .map(|g| src.outline(g).iter().map(|r| kasnak_geom::polyline::signed_area(r)).collect())
        .unwrap_or_default()
}
