//! A decoded `.kasfont` ready for sewing: glyphs with their strokes (centre lines as
//! [`Stroke`]s, so the built-in fonts' joint analysis and sewing router apply unchanged),
//! width profiles and fill areas.

use std::collections::HashMap;

use kasnak_core::{Error, Point, Result};

use super::kasfont::{self, FontData, GlyphData, SegData, StrokeData};
use crate::builtin::{Glyph, Seg, Stroke};

/// Deepest component nesting followed.
const MAX_COMPONENT_DEPTH: usize = 4;
/// Flattening tolerance of centre lines (font units).
pub(crate) const FLATTEN_TOL: f64 = 0.6;
/// Longest step (font units) between samples of a centre line, so width changes along
/// straight strokes (round dots, tapers) are followed.
pub(crate) const SAMPLE_STEP: f64 = 5.0;

/// Width along one stroke: its centre line flattened, with the width at every point.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct WidthProfile {
    pts: Vec<Point>,
    w: Vec<f64>,
}

impl WidthProfile {
    fn new(stroke: &Stroke, knots: &[(u8, u32)]) -> WidthProfile {
        let pts = kasnak_geom::densify(&stroke.flatten(FLATTEN_TOL), false, SAMPLE_STEP);
        let mut cum = Vec::with_capacity(pts.len());
        let mut acc = 0.0;
        cum.push(0.0);
        for w in pts.windows(2) {
            acc += w[0].dist(w[1]);
            cum.push(acc);
        }
        let total = acc.max(1e-9);
        let w = cum.iter().map(|&s| knot_width(knots, s / total)).collect();
        WidthProfile { pts, w }
    }

    /// Width at the point of the centre line nearest to `p`.
    pub(crate) fn at(&self, p: Point) -> f64 {
        if self.pts.len() < 2 {
            return self.w.first().copied().unwrap_or(0.0);
        }
        let mut best = (f64::INFINITY, self.w[0]);
        for i in 0..self.pts.len() - 1 {
            let (a, b) = (self.pts[i], self.pts[i + 1]);
            let d = b - a;
            let l2 = d.dot(d);
            let t = if l2 > 1e-12 { ((p - a).dot(d) / l2).clamp(0.0, 1.0) } else { 0.0 };
            let dist = (a + d * t).dist(p);
            if dist < best.0 {
                best = (dist, self.w[i] + (self.w[i + 1] - self.w[i]) * t);
            }
        }
        best.1
    }
}

/// Linear interpolation of width knots at the arc-length fraction `f`.
fn knot_width(knots: &[(u8, u32)], f: f64) -> f64 {
    let Some(first) = knots.first() else { return 0.0 };
    let pos = f * 255.0;
    if pos <= f64::from(first.0) {
        return f64::from(first.1);
    }
    for w in knots.windows(2) {
        let (p0, w0) = (f64::from(w[0].0), f64::from(w[0].1));
        let (p1, w1) = (f64::from(w[1].0), f64::from(w[1].1));
        if pos <= p1 {
            return if p1 - p0 > 1e-9 { w0 + (w1 - w0) * (pos - p0) / (p1 - p0) } else { w1 };
        }
    }
    f64::from(knots[knots.len() - 1].1)
}

/// One glyph of a converted font.
#[derive(Debug)]
pub(crate) struct KGlyph {
    /// Strokes (centre lines with end extensions) and the cached sewing routes.
    pub glyph: Glyph,
    /// Width profile of every stroke of `glyph`.
    pub profiles: Vec<WidthProfile>,
    /// Filled areas: rings in font units (outer first, then holes).
    pub areas: Vec<Vec<Vec<Point>>>,
}

impl KGlyph {
    fn new(
        advance: f64,
        strokes: Vec<Stroke>,
        knots: Vec<Vec<(u8, u32)>>,
        areas: Vec<Vec<Vec<Point>>>,
    ) -> Self {
        let profiles = strokes.iter().zip(&knots).map(|(s, k)| WidthProfile::new(s, k)).collect();
        KGlyph { glyph: Glyph::new(advance, strokes), profiles, areas }
    }
}

/// A decoded `.kasfont`.
#[derive(Debug)]
pub(crate) struct KasFont {
    pub name: String,
    /// Licence of a bundled font; empty for user fonts.
    pub license: String,
    /// Provenance (source font, version, package).
    #[cfg_attr(not(test), allow(dead_code))]
    pub source: String,
    pub style: kasfont::Style,
    glyphs: HashMap<char, KGlyph>,
    notdef: KGlyph,
    kerning: HashMap<(char, char), f64>,
    kern_base: HashMap<char, char>,
    /// Median stroke width of the letters (font units).
    pub median_width: f64,
}

fn pt(p: [i32; 2]) -> Point {
    Point::new(f64::from(p[0]), f64::from(p[1]))
}

fn to_stroke(s: &StrokeData, dx: f64, dy: f64) -> Stroke {
    let m = |p: [i32; 2]| Point::new(f64::from(p[0]) + dx, f64::from(p[1]) + dy);
    let segs = s
        .segs
        .iter()
        .map(|seg| match *seg {
            SegData::Line(p) => Seg::Line(m(p)),
            SegData::Cubic(a, b, p) => Seg::Cubic(m(a), m(b), m(p)),
        })
        .collect();
    let ext = s.ext.map(|e| e.map(|v| f64::from(v) / 100.0));
    Stroke { start: m(s.start), segs, ext, lift: s.lift }
}

/// Collect the strokes / areas of a glyph and its components (recursively).
#[allow(clippy::type_complexity)]
fn collect(
    by_char: &HashMap<char, &GlyphData>,
    g: &GlyphData,
    dx: f64,
    dy: f64,
    depth: usize,
    lift: bool,
    out: &mut (Vec<Stroke>, Vec<Vec<(u8, u32)>>, Vec<Vec<Vec<Point>>>),
) {
    for s in &g.strokes {
        let mut st = to_stroke(s, dx, dy);
        st.lift |= lift;
        out.0.push(st);
        out.1.push(s.widths.clone());
    }
    for a in &g.areas {
        out.2.push(a.rings.iter().map(|r| r.iter().map(|&p| pt(p) + Point::new(dx, dy)).collect()).collect());
    }
    if depth >= MAX_COMPONENT_DEPTH {
        return;
    }
    for (k, &(c, cx, cy)) in g.components.iter().enumerate() {
        if let Some(sub) = by_char.get(&c) {
            // Components after the first that sit above the base are accents.
            let above = k > 0 && cy > 0;
            collect(by_char, sub, dx + f64::from(cx), dy + f64::from(cy), depth + 1, lift || above, out);
        }
    }
}

impl KasFont {
    /// Decode and prepare a font.
    pub(crate) fn from_bytes(bytes: &[u8]) -> Result<KasFont> {
        Self::from_data(&kasfont::decode(bytes)?)
    }

    pub(crate) fn from_data(data: &FontData) -> Result<KasFont> {
        if data.glyphs.is_empty() {
            return Err(Error::Parse("the .kasfont file has no glyphs".into()));
        }
        let by_char: HashMap<char, &GlyphData> = data.glyphs.iter().map(|g| (g.ch, g)).collect();
        let mut glyphs = HashMap::with_capacity(data.glyphs.len());
        let mut widths: Vec<f64> = Vec::new();
        for g in &data.glyphs {
            if kasfont::is_private(g.ch) {
                continue;
            }
            let mut acc = (Vec::new(), Vec::new(), Vec::new());
            collect(&by_char, g, 0.0, 0.0, 0, false, &mut acc);
            let (strokes, knots, areas) = acc;
            if g.ch.is_alphabetic() {
                widths.extend(knots.iter().flatten().map(|k| f64::from(k.1)));
            }
            glyphs.insert(g.ch, KGlyph::new(f64::from(g.advance), strokes, knots, areas));
        }
        widths.sort_by(f64::total_cmp);
        let median_width = widths.get(widths.len() / 2).copied().unwrap_or(80.0).max(1.0);
        let notdef = notdef_glyph(median_width);
        Ok(KasFont {
            name: data.name.clone(),
            license: data.license.clone(),
            source: data.source.clone(),
            style: data.style,
            glyphs,
            notdef,
            kerning: data.kerning.iter().map(|&(a, b, v)| ((a, b), f64::from(v))).collect(),
            kern_base: data.kern_base.iter().copied().collect(),
            median_width,
        })
    }

    pub(crate) fn glyph(&self, c: char) -> Option<&KGlyph> {
        self.glyphs.get(&c)
    }

    pub(crate) fn notdef(&self) -> &KGlyph {
        &self.notdef
    }

    /// Kerning between two characters (font units, negative = tighter).
    pub(crate) fn kern(&self, a: char, b: char) -> f64 {
        let a = self.kern_base.get(&a).copied().unwrap_or(a);
        let b = self.kern_base.get(&b).copied().unwrap_or(b);
        self.kerning.get(&(a, b)).copied().unwrap_or(0.0)
    }

    /// Characters with a glyph (sorted).
    pub(crate) fn chars(&self) -> Vec<char> {
        let mut v: Vec<char> = self.glyphs.keys().copied().collect();
        v.sort_unstable();
        v
    }
}

/// The box drawn for characters the font lacks.
fn notdef_glyph(width: f64) -> KGlyph {
    let w = (width as u32).clamp(40, 120);
    let (x0, x1, y1) = (60.0, 440.0, 700.0);
    let corner =
        |a: Point, b: Point| Stroke { start: a, segs: vec![Seg::Line(b)], ext: [None, None], lift: false };
    let strokes = vec![
        corner(Point::new(x0, 0.0), Point::new(x0, y1)),
        corner(Point::new(x0, y1), Point::new(x1, y1)),
        corner(Point::new(x1, y1), Point::new(x1, 0.0)),
        corner(Point::new(x1, 0.0), Point::new(x0, 0.0)),
    ];
    let knots = vec![vec![(0u8, w)]; 4];
    KGlyph::new(500.0, strokes, knots, Vec::new())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fonts::kasfont::{AreaData, Style, VMetrics};

    fn data() -> FontData {
        let stem = |x: i32| StrokeData {
            start: [x, 0],
            segs: vec![SegData::Line([x, 700])],
            widths: vec![(0, 60), (255, 120)],
            ext: [Some(50), Some(50)],
            lift: false,
        };
        let dot = StrokeData {
            start: [0, 0],
            segs: vec![SegData::Line([0, 40])],
            widths: vec![(0, 80)],
            ext: [Some(50), Some(50)],
            lift: false,
        };
        FontData {
            name: "T".into(),
            license: String::new(),
            source: String::new(),
            metrics: VMetrics { x_height: 500, ascender: 750, descender: -200 },
            style: Style::default(),
            glyphs: vec![
                GlyphData {
                    ch: 'I',
                    advance: 300,
                    components: vec![],
                    strokes: vec![stem(150)],
                    areas: vec![],
                },
                GlyphData {
                    ch: '\u{F0000}',
                    advance: 0,
                    components: vec![],
                    strokes: vec![dot],
                    areas: vec![],
                },
                GlyphData {
                    ch: 'İ',
                    advance: 300,
                    components: vec![('I', 0, 0), ('\u{F0000}', 150, 800)],
                    strokes: vec![],
                    areas: vec![AreaData { rings: vec![vec![[0, 0], [10, 0], [10, 10]]] }],
                },
            ],
            kerning: vec![('I', 'I', -20)],
            kern_base: vec![('İ', 'I')],
        }
    }

    #[test]
    fn components_and_profiles() {
        let f = KasFont::from_data(&data()).unwrap();
        assert_eq!(f.chars(), vec!['I', 'İ'], "private helper glyphs are not characters");
        let g = f.glyph('İ').unwrap();
        assert_eq!(g.glyph.strokes.len(), 2);
        assert!(g.glyph.strokes[1].lift, "the dot is an accent");
        assert!((g.glyph.strokes[1].start.y - 800.0).abs() < 1e-9);
        assert_eq!(g.areas.len(), 1);
        // Width grows linearly along the stem.
        let p = &g.profiles[0];
        assert!((p.at(Point::new(150.0, 0.0)) - 60.0).abs() < 1e-6);
        assert!((p.at(Point::new(150.0, 350.0)) - 90.0).abs() < 1.0);
        assert!((p.at(Point::new(150.0, 700.0)) - 120.0).abs() < 1e-6);
        assert_eq!(f.kern('İ', 'I'), -20.0);
        assert_eq!(f.kern('I', 'x'), 0.0);
        assert!(f.glyph('x').is_none());
        assert!(!f.notdef().glyph.strokes.is_empty());
    }
}
