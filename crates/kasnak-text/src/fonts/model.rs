//! A decoded `.kasfont` ready for sewing: glyphs with their strokes (centre lines as
//! [`Stroke`]s, so the built-in fonts' joint analysis and sewing router apply unchanged),
//! width profiles and fill areas.

use std::collections::HashMap;
use std::sync::OnceLock;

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
    /// Bounding box of every run of [`PROFILE_CHUNK`] segments (for [`WidthProfile::at`]).
    boxes: Vec<(Point, Point)>,
}

/// Segments per bounding box of a width profile.
const PROFILE_CHUNK: usize = 16;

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
        let segs = pts.len().saturating_sub(1);
        let boxes = (0..segs.div_ceil(PROFILE_CHUNK))
            .map(|c| {
                let run = &pts[c * PROFILE_CHUNK..((c + 1) * PROFILE_CHUNK + 1).min(pts.len())];
                run.iter().fold(
                    (
                        Point::new(f64::INFINITY, f64::INFINITY),
                        Point::new(f64::NEG_INFINITY, f64::NEG_INFINITY),
                    ),
                    |(lo, hi), q| {
                        (Point::new(lo.x.min(q.x), lo.y.min(q.y)), Point::new(hi.x.max(q.x), hi.y.max(q.y)))
                    },
                )
            })
            .collect();
        WidthProfile { pts, w, boxes }
    }

    /// Distance from `p` to segment `i` and the width at its nearest point.
    fn segment(&self, i: usize, p: Point) -> (f64, f64) {
        let (a, b) = (self.pts[i], self.pts[i + 1]);
        let d = b - a;
        let l2 = d.dot(d);
        let t = if l2 > 1e-12 { ((p - a).dot(d) / l2).clamp(0.0, 1.0) } else { 0.0 };
        ((a + d * t).dist(p), self.w[i] + (self.w[i + 1] - self.w[i]) * t)
    }

    /// Width at the point of the centre line nearest to `p` (the first nearest segment).
    ///
    /// Runs of segments whose bounding box is farther than an upper bound of the nearest
    /// distance are skipped; every segment that can be (or tie) the nearest is still checked
    /// in order, so the result is exactly that of checking every segment.
    pub(crate) fn at(&self, p: Point) -> f64 {
        let segs = self.pts.len().saturating_sub(1);
        if segs == 0 {
            return self.w.first().copied().unwrap_or(0.0);
        }
        let ub = (0..self.boxes.len())
            .map(|c| self.segment((c * PROFILE_CHUNK).min(segs - 1), p).0)
            .fold(f64::INFINITY, f64::min);
        let mut best = (f64::INFINITY, self.w[0]);
        for (c, &(lo, hi)) in self.boxes.iter().enumerate() {
            let dx = (lo.x - p.x).max(p.x - hi.x).max(0.0);
            let dy = (lo.y - p.y).max(p.y - hi.y).max(0.0);
            if (dx * dx + dy * dy).sqrt() > ub + 1e-6 {
                continue;
            }
            for i in c * PROFILE_CHUNK..((c + 1) * PROFILE_CHUNK).min(segs) {
                let (dist, w) = self.segment(i, p);
                if dist < best.0 {
                    best = (dist, w);
                }
            }
        }
        best.1
    }
}

impl WidthProfile {
    /// The profile moved by `d` (its stroke moved with it).
    fn translated(&self, d: Point) -> WidthProfile {
        WidthProfile {
            pts: self.pts.iter().map(|&p| p + d).collect(),
            w: self.w.clone(),
            boxes: self.boxes.iter().map(|&(lo, hi)| (lo + d, hi + d)).collect(),
        }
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

    /// Glyphs that join their neighbours (Arabic letters, the headline of Devanagari) as one glyph,
    /// so the whole word is routed and sewn in one go (D-117). `parts`: each glyph with its offset
    /// (font units), left to right; the ends where neighbours meet ([`join_ends`]) become one point.
    pub(crate) fn joined(parts: &[(&KGlyph, Point)], advance: f64) -> KGlyph {
        let mut strokes: Vec<Stroke> = Vec::new();
        let mut profiles = Vec::new();
        let mut areas = Vec::new();
        let mut first = Vec::with_capacity(parts.len() + 1);
        for &(g, d) in parts {
            first.push(strokes.len());
            strokes.extend(g.glyph.strokes.iter().map(|s| s.map(&|p| p + d)));
            profiles.extend(g.profiles.iter().map(|p| p.translated(d)));
            areas.extend(
                g.areas.iter().map(|a| a.iter().map(|r| r.iter().map(|&p| p + d).collect()).collect()),
            );
        }
        first.push(strokes.len());
        for k in 1..parts.len() {
            let (left, right) = strokes.split_at_mut(first[k]);
            for (in_right, i, at_end, p) in
                join_ends(&left[first[k - 1]..], &right[..first[k + 1] - first[k]], parts[k].1.x)
            {
                let s = if in_right { &mut right[i] } else { &mut left[first[k - 1] + i] };
                move_end(s, at_end, p);
            }
        }
        KGlyph { glyph: Glyph::new(advance, strokes), profiles, areas }
    }
}

/// Do strokes of two glyphs cross (lam and alef of Noto Naskh Arabic are two glyphs drawn as an X)? The
/// router makes a crossing a junction, so such glyphs are sewn as one (D-117).
pub(crate) fn strokes_cross(left: &[Stroke], right: &[Stroke]) -> bool {
    let polys = |ss: &[Stroke]| -> Vec<Vec<Point>> { ss.iter().map(|s| s.flatten(2.0)).collect() };
    let (a, b) = (polys(left), polys(right));
    let cross = |p: Point, q: Point, r: Point, s: Point| {
        let side = |a: Point, b: Point, c: Point| (b - a).cross(c - a);
        side(p, q, r) * side(p, q, s) < 0.0 && side(r, s, p) * side(r, s, q) < 0.0
    };
    a.iter()
        .flat_map(|x| x.windows(2))
        .any(|u| b.iter().flat_map(|y| y.windows(2)).any(|v| cross(u[0], u[1], v[0], v[1])))
}

/// Ends of neighbouring glyphs closer than this (font units) are one joint (D-117). Fonts let joining
/// strokes overlap a little (the converter runs free ends out to the outline): 15–40 units in Noto Naskh
/// Arabic and Reem Kufi.
pub(crate) const JOIN_SNAP: f64 = 50.0;

fn end_point(s: &Stroke, at_end: bool) -> Point {
    if at_end { s.end() } else { s.start }
}

/// Move one end of a stroke to `p` (with the control point next to it, so its direction stays);
/// the end becomes an automatic joint.
fn move_end(s: &mut Stroke, at_end: bool, p: Point) {
    let d = p - end_point(s, at_end);
    if at_end {
        match s.segs.last_mut() {
            Some(Seg::Line(q)) => *q = p,
            Some(Seg::Cubic(_, b, q)) => {
                *b += d;
                *q = p;
            }
            None => s.start = p,
        }
    } else {
        s.start = p;
        if let Some(Seg::Cubic(a, _, _)) = s.segs.first_mut() {
            *a += d;
        }
    }
    s.ext[usize::from(at_end)] = None;
}

/// Where a glyph meets the glyph to its right (both placed, font units): the stroke ends to move
/// `(in the right glyph, stroke, at its end, to)` so they meet. Ends of both glyphs closer than
/// [`JOIN_SNAP`] near their common edge `edge_x` meet half-way (nearest first, each end once); an end
/// left over that lies that close to a stroke of the other glyph moves onto it (a T-joint). Empty when
/// the glyphs do not join.
pub(crate) fn join_ends(left: &[Stroke], right: &[Stroke], edge_x: f64) -> Vec<(bool, usize, bool, Point)> {
    // Ends that run across the edge towards the neighbour (`side` +1: rightwards) join, and the ends
    // of long strokes (the alef of lam-alef stands on the lam); dots, short and drawn upright, never do.
    let ends = |ss: &[Stroke], side: f64| -> Vec<(usize, bool, Point)> {
        ss.iter()
            .enumerate()
            .flat_map(|(i, s)| {
                let long = s.flatten(2.0).windows(2).map(|w| w[0].dist(w[1])).sum::<f64>() > 3.0 * JOIN_SNAP;
                [(i, false, s.start, -s.start_tangent(), long), (i, true, s.end(), s.end_tangent(), long)]
            })
            .filter(|e| {
                (e.2.x - edge_x).abs() <= 2.0 * JOIN_SNAP && (e.4 || e.3.normalized().x * side > 0.25)
            })
            .map(|e| (e.0, e.1, e.2))
            .collect()
    };
    let (l, r) = (ends(left, 1.0), ends(right, -1.0));
    let mut pairs: Vec<(f64, usize, usize)> = Vec::new();
    for (i, a) in l.iter().enumerate() {
        for (j, b) in r.iter().enumerate() {
            let d = a.2.dist(b.2);
            if d <= JOIN_SNAP {
                pairs.push((d, i, j));
            }
        }
    }
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut used_l, mut used_r) = (vec![false; l.len()], vec![false; r.len()]);
    let mut out = Vec::new();
    for (_, i, j) in pairs {
        if !used_l[i] && !used_r[j] {
            used_l[i] = true;
            used_r[j] = true;
            let mid = (l[i].2 + r[j].2) * 0.5;
            out.push((false, l[i].0, l[i].1, mid));
            out.push((true, r[j].0, r[j].1, mid));
        }
    }
    // T-joints: the nearest point of the other glyph's centre lines.
    let onto = |p: Point, ss: &[Stroke]| -> Option<Point> {
        ss.iter()
            .flat_map(|s| s.flatten(1.0).windows(2).map(|w| (w[0], w[1])).collect::<Vec<_>>())
            .map(|(a, b)| kasnak_geom::polyline::closest_point_on_segment(p, a, b).0)
            .filter(|q| q.dist(p) <= JOIN_SNAP)
            .min_by(|a, b| a.dist(p).total_cmp(&b.dist(p)))
    };
    for (e, _) in l.iter().zip(&used_l).filter(|(_, u)| !**u) {
        if let Some(q) = onto(e.2, right) {
            out.push((false, e.0, e.1, q));
        }
    }
    for (e, _) in r.iter().zip(&used_r).filter(|(_, u)| !**u) {
        if let Some(q) = onto(e.2, left) {
            out.push((true, e.0, e.1, q));
        }
    }
    out
}

/// A decoded `.kasfont`.
#[derive(Debug)]
pub(crate) struct KasFont {
    pub name: String,
    /// Licence of a bundled font; empty for user fonts.
    pub license: String,
    /// Provenance (source font, version, package).
    #[allow(dead_code)] // shown by tests and design aids only
    pub source: String,
    pub style: kasfont::Style,
    /// The decoded file: glyphs are prepared from it on first use.
    data: FontData,
    /// Every glyph (helper glyphs included) → index in `data.glyphs`.
    by_char: HashMap<char, usize>,
    /// Characters of the font (no helper glyphs), sorted.
    chars: Vec<char>,
    /// Prepared glyphs, by index in `data.glyphs`.
    built: Vec<[OnceLock<KGlyph>; 2]>,
    /// Stored route plans by character.
    plans: HashMap<char, [Option<crate::builtin::RoutePlan>; 2]>,
    notdef: KGlyph,
    kerning: HashMap<(char, char), f64>,
    kern_base: HashMap<char, char>,
    /// Median stroke width of the letters (font units).
    pub median_width: f64,
    cell: f64,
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

/// Width knots of a glyph and its components (recursively).
fn collect_widths<'a>(
    lookup: &dyn Fn(char) -> Option<&'a GlyphData>,
    g: &'a GlyphData,
    depth: usize,
    out: &mut Vec<f64>,
) {
    out.extend(g.strokes.iter().flat_map(|s| s.widths.iter().map(|k| f64::from(k.1))));
    if depth >= MAX_COMPONENT_DEPTH {
        return;
    }
    for &(c, _, _) in &g.components {
        if let Some(sub) = lookup(c) {
            collect_widths(lookup, sub, depth + 1, out);
        }
    }
}

/// Collect the strokes / areas of a glyph and its components (recursively).
#[allow(clippy::type_complexity)]
fn collect<'a>(
    by_char: &dyn Fn(char) -> Option<&'a GlyphData>,
    g: &'a GlyphData,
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
        if let Some(sub) = by_char(c) {
            // Components after the first that sit above the base are accents.
            let above = k > 0 && cy > 0;
            collect(by_char, sub, dx + f64::from(cx), dy + f64::from(cy), depth + 1, lift || above, out);
        }
    }
}

impl KasFont {
    /// Decode and prepare a font.
    pub(crate) fn from_bytes(bytes: &[u8]) -> Result<KasFont> {
        Self::from_owned(kasfont::decode(bytes)?)
    }

    #[cfg(test)]
    pub(crate) fn from_data(data: &FontData) -> Result<KasFont> {
        Self::from_owned(data.clone())
    }

    /// Prepare a decoded font. Glyphs are prepared on first use ([`KasFont::glyph`]), so
    /// loading a font costs little more than decoding it.
    pub(crate) fn from_owned(mut data: FontData) -> Result<KasFont> {
        if data.glyphs.is_empty() {
            return Err(Error::Parse("the .kasfont file has no glyphs".into()));
        }
        let routes = std::mem::take(&mut data.routes);
        let plans: HashMap<char, [Option<crate::builtin::RoutePlan>; 2]> = routes.into_iter().collect();
        let mut by_char: HashMap<char, usize> = HashMap::with_capacity(data.glyphs.len());
        for (i, g) in data.glyphs.iter().enumerate() {
            by_char.insert(g.ch, i);
        }
        let lookup = |c: char| by_char.get(&c).map(|&i| &data.glyphs[i]);
        let mut widths: Vec<f64> = Vec::new();
        let mut chars: Vec<char> = Vec::new();
        for g in &data.glyphs {
            if kasfont::is_private(g.ch) {
                continue;
            }
            chars.push(g.ch);
            if g.ch.is_alphabetic() {
                collect_widths(&lookup, g, 0, &mut widths);
            }
        }
        chars.sort_unstable();
        chars.dedup();
        widths.sort_by(f64::total_cmp);
        let measured = widths.get(widths.len() / 2).copied().unwrap_or(80.0);
        let median_width = data.median_width.map_or(measured, f64::from).max(1.0);
        let mut advances: Vec<i32> = data
            .glyphs
            .iter()
            .filter(|g| g.ch >= '\u{3400}' && !kasfont::is_private(g.ch))
            .map(|g| g.advance)
            .collect();
        advances.sort_unstable();
        let cell = advances
            .get(advances.len() / 2)
            .map_or(0.0, |&a| f64::from(a))
            .max(1.1 * f64::from(kasfont::CAP));
        let notdef = notdef_glyph(median_width);
        let kerning = data.kerning.iter().map(|&(a, b, v)| ((a, b), f64::from(v))).collect();
        let kern_base = data.kern_base.iter().copied().collect();
        Ok(KasFont {
            name: data.name.clone(),
            license: data.license.clone(),
            source: data.source.clone(),
            style: data.style,
            built: (0..data.glyphs.len()).map(|_| [OnceLock::new(), OnceLock::new()]).collect(),
            data,
            by_char,
            chars,
            plans,
            notdef,
            kerning,
            kern_base,
            median_width,
            cell,
        })
    }

    pub(crate) fn glyph(&self, c: char) -> Option<&KGlyph> {
        if kasfont::is_private(c) { None } else { self.any_glyph(c) }
    }

    /// The form of `c` for vertical text, else its normal glyph.
    pub(crate) fn vertical_glyph(&self, c: char) -> Option<&KGlyph> {
        self.any_glyph(kasfont::vertical_form(c)).or_else(|| self.glyph(c))
    }

    /// Side of the square cells of an East Asian font (font units): the usual advance of its
    /// characters, but never so small that stacked characters touch.
    pub(crate) fn cell(&self) -> Option<f64> {
        (self.style.flags & kasfont::EAST_ASIAN != 0).then_some(self.cell)
    }

    /// Any stored glyph, helper glyphs included.
    pub(crate) fn any_glyph(&self, c: char) -> Option<&KGlyph> {
        let &i = self.by_char.get(&c)?;
        // Prepared once per maths mode (D-120): the end analysis of the strokes uses sin / cos.
        Some(self.built[i][kasnak_core::fmath::portable() as usize].get_or_init(|| self.prepare(i)))
    }

    /// Strokes, width profiles, areas and stored routes of glyph `i` of the file.
    fn prepare(&self, i: usize) -> KGlyph {
        let g = &self.data.glyphs[i];
        let lookup = |c: char| self.by_char.get(&c).map(|&j| &self.data.glyphs[j]);
        let mut acc = (Vec::new(), Vec::new(), Vec::new());
        collect(&lookup, g, 0.0, 0.0, 0, false, &mut acc);
        let (strokes, knots, areas) = acc;
        let mut kg = KGlyph::new(f64::from(g.advance), strokes, knots, areas);
        if let Some(p) = self.plans.get(&g.ch) {
            kg.glyph = kg.glyph.with_plans(p.clone());
        }
        kg
    }

    /// The shaping rules of the font (D-117), if it has them.
    pub(crate) fn layout(&self) -> Option<&kasfont::LayoutData> {
        self.data.layout.as_ref()
    }

    /// The drawing of glyph id `gid` of a font with shaping rules.
    pub(crate) fn glyph_by_id(&self, gid: u16) -> Option<&KGlyph> {
        self.any_glyph(kasfont::glyph_id_char(gid))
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
        self.chars.clone()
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
            routes: Vec::new(),
            median_width: None,
            layout: None,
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

    /// A letter like a medial Arabic one: a stroke along the baseline from edge to edge, and a dot.
    fn letter(width: f64, dot: bool) -> KGlyph {
        let line = |a: Point, b: Point| Stroke {
            start: a,
            segs: vec![Seg::Line(b)],
            ext: [Some(0.0); 2],
            lift: false,
        };
        let mut strokes = vec![line(Point::new(-6.0, 0.0), Point::new(width + 6.0, 4.0))];
        if dot {
            strokes.push(line(Point::new(width / 2.0, -150.0), Point::new(width / 2.0, -100.0)));
        }
        let knots = vec![vec![(0u8, 80u32)]; strokes.len()];
        KGlyph::new(width, strokes, knots, Vec::new())
    }

    #[test]
    fn joined_letters_are_one_piece() {
        use crate::builtin::{Parity, route};
        let (a, b, c) = (letter(300.0, true), letter(200.0, false), letter(250.0, true));
        let parts = [(&a, Point::ZERO), (&b, Point::new(300.0, 0.0)), (&c, Point::new(500.0, 0.0))];
        // The overlapping ends at both edges meet.
        let left: Vec<Stroke> = a.glyph.strokes.clone();
        let right: Vec<Stroke> =
            b.glyph.strokes.iter().map(|s| s.map(&|p| p + Point::new(300.0, 0.0))).collect();
        let j = join_ends(&left, &right, 300.0);
        assert_eq!(
            j.iter().map(|e| (e.0, e.1, e.2)).collect::<Vec<_>>(),
            vec![(false, 0, true), (true, 0, false)]
        );
        assert!(j.iter().all(|e| e.3.dist(Point::new(300.0, 2.0)) < 1e-9), "{j:?}");
        // An end beside the neighbour's stroke moves onto it (a T-joint).
        let beside = vec![Stroke {
            start: Point::new(250.0, 30.0),
            segs: vec![Seg::Line(Point::new(500.0, 30.0))],
            ext: [None; 2],
            lift: false,
        }];
        let t = join_ends(&left, &beside, 300.0);
        assert!(t.contains(&(false, 0, true, Point::new(306.0, 30.0))), "{t:?}");
        // Far apart, or only a dot near the edge: no join.
        let far: Vec<Stroke> =
            b.glyph.strokes.iter().map(|s| s.map(&|p| p + Point::new(400.0, 0.0))).collect();
        assert!(join_ends(&left, &far, 400.0).is_empty());
        let j = KGlyph::joined(&parts, 750.0);
        assert_eq!(j.glyph.strokes.len(), 5);
        assert_eq!(j.profiles.len(), 5);
        assert!(j.glyph.strokes[0].end().dist(j.glyph.strokes[2].start) < 1e-9);
        assert!(j.glyph.strokes[2].end().dist(j.glyph.strokes[3].start) < 1e-9);
        assert_eq!(j.glyph.strokes[0].ext, [Some(0.0), None]);
        // The joined body sews without a pen-up move; only the two dots need one each.
        assert_eq!(route::parts(&j.glyph.strokes), 3);
        for parity in [Parity::Return, Parity::Far] {
            let r = j.glyph.route(parity);
            assert_eq!(route::jumps(&j.glyph.strokes, parity, r), 2, "{parity:?}");
        }
    }
}

#[cfg(test)]
mod profile_tests {
    use super::*;

    /// The plain search over every segment (the reference for `WidthProfile::at`).
    fn brute(p: &WidthProfile, q: Point) -> f64 {
        let mut best = (f64::INFINITY, p.w[0]);
        for i in 0..p.pts.len() - 1 {
            let (d, w) = p.segment(i, q);
            if d < best.0 {
                best = (d, w);
            }
        }
        best.1
    }

    #[test]
    fn pruned_width_lookup_is_exact() {
        for f in crate::fonts::registry::FONTS.iter().filter(|f| !f.bytes.is_empty()).take(3) {
            let font = KasFont::from_bytes(f.bytes).unwrap();
            for c in "agsQ&8ğ".chars() {
                let g = font.glyph(c).unwrap();
                for (prof, s) in g.profiles.iter().zip(&g.glyph.strokes) {
                    if prof.pts.len() < 2 {
                        continue;
                    }
                    // Points on the centre line (as sewing queries them) and around it.
                    let mut qs = s.flatten(0.3);
                    qs.extend(prof.pts.iter().map(|&p| p + Point::new(13.7, -21.3)));
                    qs.push(Point::new(-500.0, 2000.0));
                    for q in qs {
                        assert_eq!(prof.at(q).to_bits(), brute(prof, q).to_bits(), "{} {c} {q:?}", f.name);
                    }
                }
            }
        }
    }
}
