//! Built-in single-line ("stroke") fonts: original work of the Kasnak project (AGPL).
//!
//! A stroke font stores the **centre line** of every pen stroke. Each stroke becomes one
//! open-path satin column (or a running stitch for tiny text), which is the classic way of
//! building embroidery lettering from a monoline design.
//!
//! Glyphs are authored in font units (cap height 700, Y up, baseline 0) with the small path
//! language in [`dsl`]. When the font is built, every stroke end is classified (free end,
//! T-junction on another stroke, corner with another stroke end) and given an *end
//! extension* as a fraction of the stroke width; the layout code extends the centre line
//! by that amount so satin columns meet cleanly and stems sit exactly on the baseline.

use kasnak_core::fmath::KMath as _;
mod block;
pub(crate) mod dsl;
pub(crate) mod route;
mod sans;

use std::collections::HashMap;
use std::sync::OnceLock;

use kasnak_core::{Path, PathNode, Point, SubPath};

pub(crate) use dsl::{Seg, Stroke};
pub(crate) use route::{Parity, Route, RoutePlan};

/// Vertical metrics of a stroke font (font units, Y up).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Metrics {
    pub cap_height: f64,
    pub x_height: f64,
    pub ascender: f64,
    pub descender: f64,
    /// Baseline of accents above lowercase letters.
    pub mark_zone_lower: f64,
    /// Baseline of accents above capitals.
    pub mark_zone_upper: f64,
    /// Vertical scale of accents above capitals (they are a little flatter).
    pub mark_scale_upper: f64,
}

/// One glyph of a stroke font.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Glyph {
    /// Advance width (font units) of the skeleton; layout adds the stroke width.
    pub advance: f64,
    /// Strokes in sewing order.
    pub strokes: Vec<Stroke>,
    /// End extension `[start, end]` of every stroke as a fraction of the stroke width.
    pub ext: Vec<[f64; 2]>,
    /// x of the anchor for accents above.
    pub top_x: f64,
    /// x of the anchor for marks below (cedilla).
    pub bottom_x: f64,
    /// Sewing routes, computed on first use. Index: the maths they were searched with
    /// (`fmath::portable()` as usize, D-120: distances differ in the last bit), then [`Parity`].
    routes: [[OnceLock<Route>; 2]; 2],
    /// Stored plans of the routes (converted fonts): rebuilt instead of searched.
    plans: [Option<RoutePlan>; 2],
}

/// How one end of a stroke is sewn from defaults v8 on ([`Glyph::ends`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum StrokeEnd {
    /// The stroke was cut here to route the glyph: its other half goes on.
    Cut,
    /// Its own end, extended by this fraction of the stroke width; `joint`: on or at another stroke.
    Own { ext: f64, joint: bool },
}

/// The halves of a cut stroke run into each other by this share of the width, at most
/// [`MAX_CUT_OVERLAP_MM`] each, so push compensation opens no gap between them.
const CUT_OVERLAP: f64 = 0.1;
const MAX_CUT_OVERLAP_MM: f64 = 0.25;

impl StrokeEnd {
    /// Extension past the end (mm) of a stroke `width` mm wide there.
    pub(crate) fn extension(self, width: f64) -> f64 {
        match self {
            StrokeEnd::Cut => (CUT_OVERLAP * width).min(MAX_CUT_OVERLAP_MM),
            StrokeEnd::Own { ext, .. } => ext * width,
        }
    }

    /// Length (mm) at the extended end where other strokes of the glyph carry the stitching: edge
    /// underlay stays out of it.
    pub(crate) fn supported(self, width: f64) -> f64 {
        match self {
            StrokeEnd::Own { joint: false, .. } => 0.0,
            _ => width / 2.0 + self.extension(width),
        }
    }
}

impl Glyph {
    /// The ends of the strokes a route refers to (the pieces when it split them).
    ///
    /// The halves of a cut stroke just meet, and a stroke that ends on another one's body is not
    /// extended when that body covers its end (`width(stroke, point)`, font units): not a thin serif,
    /// which leaves the corners of a stem to the stem. v7 and older judge the pieces by themselves (`Split::ext`, kept for every other end): that takes a
    /// crossing for four strokes ending at one point and runs each half a width past it, four columns
    /// on one spot, up to 13 thread layers in a `t`.
    pub(crate) fn ends(&self, route: &Route, width: &dyn Fn(usize, Point) -> f64) -> Vec<[StrokeEnd; 2]> {
        let polys: Vec<Vec<Point>> = self.strokes.iter().map(|s| s.flatten(0.5)).collect();
        let own = |i: usize, end: usize, ext: f64| {
            let p = if end == 0 { self.strokes[i].start } else { self.strokes[i].end() };
            let joint = (0..polys.len()).filter(|&j| j != i).any(|j| {
                let s = &self.strokes[j];
                s.start.dist(p) <= JOIN_TOL
                    || s.end().dist(p) <= JOIN_TOL
                    || on_body(&polys[j], p, JOIN_TOL, 2.0 * JOIN_TOL)
            });
            let w = width(i, p);
            let covered = (0..polys.len())
                .any(|j| j != i && width(j, p) >= 0.8 * w && on_body(&polys[j], p, JOIN_TOL, w / 2.0));
            StrokeEnd::Own { ext: if covered { self.ext[i][end] } else { ext }, joint }
        };
        match &route.split {
            None => {
                (0..polys.len()).map(|i| [own(i, 0, self.ext[i][0]), own(i, 1, self.ext[i][1])]).collect()
            }
            Some(s) => (0..s.origin.len())
                .map(|k| {
                    let i = s.origin[k];
                    // The other half of a cut stroke; a loose stub too short to fill the corner is none.
                    let end = |other: Option<usize>, e: usize| match other
                        .filter(|&o| s.origin.get(o) == Some(&i))
                    {
                        None => own(i, e, s.ext[k][e]),
                        Some(o) => {
                            let p = if e == 0 { s.strokes[k].start } else { s.strokes[k].end() };
                            let len: f64 =
                                s.strokes[o].flatten(0.5).windows(2).map(|w| w[0].dist(w[1])).sum();
                            let far = if e == 0 { o.checked_sub(1) } else { Some(o + 1) };
                            let loose = far.is_none_or(|f| s.origin.get(f) != Some(&i))
                                && matches!(own(i, e, 0.0), StrokeEnd::Own { joint: false, .. });
                            if loose && len < width(i, p) / 2.0 {
                                StrokeEnd::Own { ext: s.ext[k][e], joint: true }
                            } else {
                                StrokeEnd::Cut
                            }
                        }
                    };
                    [end(k.checked_sub(1), 0), end(Some(k + 1), 1)]
                })
                .collect(),
        }
    }

    pub(crate) fn new(advance: f64, strokes: Vec<Stroke>) -> Glyph {
        let ext = analyse_ends(&strokes);
        let (min_x, max_x) = strokes
            .iter()
            .flat_map(|s| s.flatten(2.0))
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| (a.min(p.x), b.max(p.x)));
        let centre = if min_x.is_finite() { (min_x + max_x) / 2.0 } else { advance / 2.0 };
        Glyph {
            advance,
            strokes,
            ext,
            top_x: centre,
            bottom_x: centre,
            routes: Default::default(),
            plans: Default::default(),
        }
    }

    /// The glyph with stored route plans (index: [`Parity`] as usize): the first [`Glyph::route`]
    /// rebuilds a stored plan instead of searching (same result).
    pub(crate) fn with_plans(mut self, plans: [Option<RoutePlan>; 2]) -> Glyph {
        self.plans = plans;
        self
    }

    /// Sewing order of the strokes for columns of the given parity (cached). A stored plan
    /// that does not fit the strokes is ignored.
    pub(crate) fn route(&self, parity: Parity) -> &Route {
        self.routes[kasnak_core::fmath::portable() as usize][parity as usize].get_or_init(|| {
            self.plans[parity as usize]
                .as_ref()
                .and_then(|p| route::replay(&self.strokes, parity, p))
                .unwrap_or_else(|| route::route(&self.strokes, parity, self.advance))
        })
    }

    /// The plan of the route for `parity` (searched; for storing in a `.kasfont`).
    pub(crate) fn search_plan(&self, parity: Parity) -> RoutePlan {
        route::route_planned(&self.strokes, parity, self.advance).1
    }

    /// Highest y of the skeleton (font units), or 0 for empty glyphs.
    pub(crate) fn top(&self) -> f64 {
        self.strokes.iter().flat_map(|s| s.flatten(2.0)).map(|p| p.y).fold(0.0, f64::max)
    }
}

/// Diacritical marks used to build accented letters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Mark {
    Acute,
    Grave,
    Circumflex,
    Caron,
    Tilde,
    Macron,
    Breve,
    DotAbove,
    Diaeresis,
    Ring,
    DoubleAcute,
    Cedilla,
}

impl Mark {
    /// Mark shape: x centred on the anchor, y from the mark zone baseline upwards
    /// (below-marks: relative to the base glyph's baseline).
    fn source(self) -> &'static str {
        match self {
            Mark::Acute => "M -45,0 L 55,105",
            Mark::Grave => "M -55,105 L 45,0",
            Mark::Circumflex => "M -105,0 L 0,95 ; M 0,95 L 105,0",
            Mark::Caron => "M -105,95 L 0,0 ; M 0,0 L 105,95",
            Mark::Tilde => "M -125,10 C -110,55 -85,75 -55,75 C -15,75 15,5 55,5 C 85,5 110,25 125,70",
            Mark::Macron => "M -110,45 L 110,45",
            Mark::Breve => "A 0,100 110,100 195,345",
            Mark::DotAbove => "M 0,0 L 0,30",
            Mark::Diaeresis => "M -95,0 L -95,30 ; M 95,0 L 95,30",
            Mark::Ring => "A 0,70 70,70 270,630",
            Mark::DoubleAcute => "M -100,0 L -30,105 ; M 40,0 L 110,105",
            Mark::Cedilla => "M 15,-10 L 15,-85 C 15,-130 -10,-165 -60,-195",
        }
    }

    fn is_below(self) -> bool {
        matches!(self, Mark::Cedilla)
    }

    /// Mark for a Unicode combining character (U+0300 block), if supported.
    pub(crate) fn from_combining(c: char) -> Option<Mark> {
        Some(match c {
            '\u{0300}' => Mark::Grave,
            '\u{0301}' => Mark::Acute,
            '\u{0302}' => Mark::Circumflex,
            '\u{0303}' => Mark::Tilde,
            '\u{0304}' => Mark::Macron,
            '\u{0306}' => Mark::Breve,
            '\u{0307}' => Mark::DotAbove,
            '\u{0308}' => Mark::Diaeresis,
            '\u{030A}' => Mark::Ring,
            '\u{030B}' => Mark::DoubleAcute,
            '\u{030C}' => Mark::Caron,
            '\u{0327}' => Mark::Cedilla,
            _ => return None,
        })
    }

    fn strokes(self) -> Vec<Stroke> {
        dsl::parse(self.source()).unwrap_or_default()
    }
}

/// True for Unicode combining diacritical marks (U+0300–U+036F).
pub(crate) fn is_combining(c: char) -> bool {
    ('\u{0300}'..='\u{036F}').contains(&c)
}

/// A complete stroke font.
#[derive(Debug)]
pub(crate) struct StrokeFont {
    pub metrics: Metrics,
    glyphs: HashMap<char, Glyph>,
    notdef: Glyph,
    kerning: HashMap<(char, char), f64>,
    /// Composite letter → base letter, so `Á` kerns like `A`.
    kern_base: HashMap<char, char>,
    /// Problems found while building the font (bad glyph sources); empty for a good font.
    #[cfg_attr(not(test), allow(dead_code))]
    pub build_errors: Vec<String>,
}

impl StrokeFont {
    /// Glyph for `c`, if the font has one.
    pub(crate) fn glyph(&self, c: char) -> Option<&Glyph> {
        self.glyphs.get(&c)
    }

    /// The fallback glyph (an empty box) used for characters the font does not cover.
    pub(crate) fn notdef(&self) -> &Glyph {
        &self.notdef
    }

    /// Kerning adjustment between two characters (font units, negative = tighter).
    pub(crate) fn kern(&self, a: char, b: char) -> f64 {
        let a = self.kern_base.get(&a).copied().unwrap_or(a);
        let b = self.kern_base.get(&b).copied().unwrap_or(b);
        self.kerning.get(&(a, b)).copied().unwrap_or(0.0)
    }

    /// All characters with a glyph, sorted.
    pub(crate) fn chars(&self) -> Vec<char> {
        let mut v: Vec<char> = self.glyphs.keys().copied().collect();
        v.sort_unstable();
        v
    }

    /// Glyph for a base character followed by combining marks. Precomposed glyphs are used
    /// when the font has them; otherwise the marks are attached to the base glyph.
    pub(crate) fn cluster_glyph(&self, base: char, combining: &[char]) -> Glyph {
        let marks: Vec<Mark> = combining.iter().filter_map(|&c| Mark::from_combining(c)).collect();
        if marks.is_empty() {
            return self.glyph(base).cloned().unwrap_or_else(|| self.notdef.clone());
        }
        // Dotted base letters lose their dot under accents above (i + ́ = í).
        let base = match base {
            'i' if marks.iter().any(|m| !m.is_below()) => 'ı',
            'j' if marks.iter().any(|m| !m.is_below()) => 'ȷ',
            other => other,
        };
        let Some(base_glyph) = self.glyph(base) else { return self.notdef.clone() };
        let upper = base_glyph.top() > self.metrics.x_height + 100.0;
        compose(&self.metrics, base_glyph, &marks, upper)
    }
}

/// Place marks on a base glyph.
fn compose(m: &Metrics, base: &Glyph, marks: &[Mark], upper: bool) -> Glyph {
    let mut strokes = base.strokes.clone();
    let mut above = 0usize;
    for &mark in marks {
        let (ax, ay, sy) = if mark.is_below() {
            (base.bottom_x, below_mark_offset(base, base.bottom_x + 15.0), 1.0)
        } else {
            let lift = above as f64 * 150.0;
            above += 1;
            if upper {
                (base.top_x, m.mark_zone_upper + lift, m.mark_scale_upper)
            } else {
                (base.top_x, m.mark_zone_lower + lift, 1.0)
            }
        };
        let block: Vec<Stroke> = mark
            .strokes()
            .iter()
            .map(|s| {
                let mut s = s.map(&|p| Point::new(ax + p.x, ay + p.y * sy));
                s.lift = !mark.is_below();
                s
            })
            .collect();
        insert_block(&mut strokes, block);
    }
    let mut g = Glyph::new(base.advance, strokes);
    g.top_x = base.top_x;
    g.bottom_x = base.bottom_x;
    g
}

/// Insert a block of strokes (one mark) where it adds the least pen-up travel, drawn
/// forwards or backwards.
fn insert_block(strokes: &mut Vec<Stroke>, block: Vec<Stroke>) {
    if block.is_empty() {
        return;
    }
    let reversed: Vec<Stroke> = block.iter().rev().map(Stroke::reversed).collect();
    let mut best: Option<(f64, usize, bool)> = None;
    for (rev, b) in [(false, &block), (true, &reversed)] {
        let (b_start, b_end) = (b[0].start, b[b.len() - 1].end());
        for i in 0..=strokes.len() {
            let before = (i > 0).then(|| strokes[i - 1].end());
            let after = strokes.get(i).map(|s| s.start);
            let cost = before.map_or(0.0, |p| p.dist(b_start)) + after.map_or(0.0, |p| b_end.dist(p))
                - match (before, after) {
                    (Some(p), Some(q)) => p.dist(q),
                    _ => 0.0,
                };
            if best.is_none_or(|(c, _, _)| cost < c - 1e-9) {
                best = Some((cost, i, rev));
            }
        }
    }
    let (_, at, rev) = best.unwrap_or((0.0, strokes.len(), false));
    let chosen = if rev { reversed } else { block };
    strokes.splice(at..at, chosen);
}

/// Vertical offset of a mark below (cedilla) so that its top (authored at y = -10, the
/// overshoot of round bottoms) lands exactly on the lowest stroke of the base at `x`; the
/// mark then joins the letter (no pen-up move) on flat bottoms too.
fn below_mark_offset(base: &Glyph, x: f64) -> f64 {
    let mut lowest: Option<f64> = None;
    for s in &base.strokes {
        for w in s.flatten(0.5).windows(2) {
            let (a, b) = (w[0], w[1]);
            if (a.x - x) * (b.x - x) <= 0.0 && (a.x - b.x).abs() > 1e-9 {
                let y = a.y + (b.y - a.y) * (x - a.x) / (b.x - a.x);
                lowest = Some(lowest.map_or(y, |l: f64| l.min(y)));
            }
        }
    }
    match lowest {
        Some(y) if y < 120.0 => y + 10.0,
        _ => 0.0,
    }
}

/// Collects glyph definitions and builds a [`StrokeFont`].
pub(crate) struct FontBuilder {
    metrics: Metrics,
    glyphs: HashMap<char, Glyph>,
    kerning: HashMap<(char, char), f64>,
    kern_base: HashMap<char, char>,
    errors: Vec<String>,
}

impl FontBuilder {
    pub(crate) fn new(metrics: Metrics) -> Self {
        FontBuilder {
            metrics,
            glyphs: HashMap::new(),
            kerning: HashMap::new(),
            kern_base: HashMap::new(),
            errors: Vec::new(),
        }
    }

    fn parse(&mut self, c: char, src: &str) -> Vec<Stroke> {
        match dsl::parse(src) {
            Ok(s) => s,
            Err(e) => {
                self.errors.push(format!("glyph {c:?}: {e}"));
                Vec::new()
            }
        }
    }

    /// Define a glyph from path source.
    pub(crate) fn glyph(&mut self, c: char, advance: f64, src: &str) {
        let strokes = self.parse(c, src);
        self.glyphs.insert(c, Glyph::new(advance, strokes));
    }

    /// Define a glyph from path source mapped through `f` (derived shapes).
    pub(crate) fn glyph_mapped(&mut self, c: char, advance: f64, src: &str, f: impl Fn(Point) -> Point) {
        let strokes: Vec<Stroke> = self.parse(c, src).iter().map(|s| s.map(&f)).collect();
        self.glyphs.insert(c, Glyph::new(advance, strokes));
    }

    /// Append strokes to an already defined glyph.
    pub(crate) fn extend(&mut self, c: char, src: &str) {
        self.extend_mapped(c, src, |p| p);
    }

    /// Append strokes mapped through `f` to an already defined glyph.
    pub(crate) fn extend_mapped(&mut self, c: char, src: &str, f: impl Fn(Point) -> Point) {
        let extra: Vec<Stroke> = self.parse(c, src).iter().map(|s| s.map(&f)).collect();
        match self.glyphs.get(&c) {
            Some(g) => {
                let mut strokes = g.strokes.clone();
                strokes.extend(extra);
                let advance = g.advance;
                self.glyphs.insert(c, Glyph::new(advance, strokes));
            }
            None => self.errors.push(format!("extend: missing glyph {c:?}")),
        }
    }

    /// Override the accent anchors of an already defined glyph.
    pub(crate) fn anchors(&mut self, c: char, top_x: Option<f64>, bottom_x: Option<f64>) {
        match self.glyphs.get_mut(&c) {
            Some(g) => {
                if let Some(x) = top_x {
                    g.top_x = x;
                }
                if let Some(x) = bottom_x {
                    g.bottom_x = x;
                }
            }
            None => self.errors.push(format!("anchors for missing glyph {c:?}")),
        }
    }

    /// Define an accented letter from a base glyph and marks.
    pub(crate) fn composite(&mut self, c: char, base: char, marks: &[Mark]) {
        let Some(base_glyph) = self.glyphs.get(&base) else {
            self.errors.push(format!("composite {c:?}: missing base {base:?}"));
            return;
        };
        let upper = base_glyph.top() > self.metrics.x_height + 100.0;
        let g = compose(&self.metrics, base_glyph, marks, upper);
        self.glyphs.insert(c, g);
        let kb = self.kern_base.get(&base).copied().unwrap_or(base);
        self.kern_base.insert(c, kb);
    }

    /// Use the kerning of `base` for `c` (e.g. dotless i kerns like i).
    pub(crate) fn kern_like(&mut self, c: char, base: char) {
        self.kern_base.insert(c, base);
    }

    /// Kerning for every pair `(a, b)` with `a` in `left` and `b` in `right`.
    pub(crate) fn kern(&mut self, left: &str, right: &str, value: f64) {
        for a in left.chars() {
            for b in right.chars() {
                self.kerning.insert((a, b), value);
            }
        }
    }

    pub(crate) fn build(mut self, notdef_advance: f64, notdef_src: &str) -> StrokeFont {
        let notdef_strokes = self.parse('\u{FFFD}', notdef_src);
        StrokeFont {
            metrics: self.metrics,
            glyphs: self.glyphs,
            notdef: Glyph::new(notdef_advance, notdef_strokes),
            kerning: self.kerning,
            kern_base: self.kern_base,
            build_errors: self.errors,
        }
    }
}

// ---------------------------------------------------------------------------------------
// End analysis
// ---------------------------------------------------------------------------------------

/// Distance (font units) within which stroke ends are considered joined.
const JOIN_TOL: f64 = 4.0;

/// Stroke width (font units) the built-in fonts are designed for: the default satin width
/// (13 % of the cap height) relative to the skeleton (87 % of the cap height of 700 units).
pub(crate) const REFERENCE_WIDTH_UNITS: f64 = 105.0;

struct End {
    stroke: usize,
    at_end: bool,
    p: Point,
    /// Unit direction pointing away from the stroke (the extension direction).
    out: Point,
    line: bool,
}

fn is_axis_aligned(d: Point) -> bool {
    let s = 5f64.to_radians().k_sin();
    d.x.abs() < s || d.y.abs() < s
}

/// True if `p` lies on the polyline more than `clear` from its two ends.
fn on_body(poly: &[Point], p: Point, tol: f64, clear: f64) -> bool {
    let total: f64 = poly.windows(2).map(|w| w[0].dist(w[1])).sum();
    let mut acc = 0.0;
    for w in poly.windows(2) {
        let (a, b) = (w[0], w[1]);
        let d = b - a;
        let len = d.length();
        let t = if len > 1e-12 { ((p - a).dot(d) / (len * len)).clamp(0.0, 1.0) } else { 0.0 };
        let q = a + d * t;
        let u = acc + len * t;
        if q.dist(p) <= tol && u > clear && u < total - clear {
            return true;
        }
        acc += len;
    }
    false
}

/// Classify every stroke end and return extension factors (fraction of stroke width).
///
/// - explicit `X` values win;
/// - an end lying on the body of another stroke (T-junction) is not extended: the other
///   column covers it;
/// - two ends meeting at a corner: if exactly one of them is horizontal/vertical it gets a
///   square cap (0.5) and the other none — the square covers the other end completely;
///   otherwise both get the mitre length `0.5 / tan(angle / 2)`, capped at 0.5, except at
///   acute vertices between diagonals (A, V, W), which get a bevel
///   `0.5 (1 - sin(angle / 2)) / cos(angle / 2)` so the strokes do not cross into spikes;
/// - three or more ends: axis-aligned ends get 0.5, others 0 (or 0.25 if none is
///   axis-aligned);
/// - free ends: straight ends get a square cap (0.5, so stems end exactly on the baseline
///   or cap line), curved ends none (a radial cut looks better on terminals).
pub(crate) fn analyse_ends(strokes: &[Stroke]) -> Vec<[f64; 2]> {
    let polys: Vec<Vec<Point>> = strokes.iter().map(|s| s.flatten(0.5)).collect();
    let lengths: Vec<f64> = polys.iter().map(|p| p.windows(2).map(|w| w[0].dist(w[1])).sum()).collect();
    let mut ends = Vec::with_capacity(strokes.len() * 2);
    for (i, s) in strokes.iter().enumerate() {
        ends.push(End {
            stroke: i,
            at_end: false,
            p: s.start,
            out: -s.start_tangent(),
            line: s.is_line_at(false),
        });
        ends.push(End {
            stroke: i,
            at_end: true,
            p: s.end(),
            out: s.end_tangent(),
            line: s.is_line_at(true),
        });
    }
    let mut out = vec![[0.0f64; 2]; strokes.len()];
    for (ei, e) in ends.iter().enumerate() {
        let slot = &mut out[e.stroke][usize::from(e.at_end)];
        if let Some(v) = strokes[e.stroke].ext[usize::from(e.at_end)] {
            *slot = v;
            continue;
        }
        let t_junction = polys
            .iter()
            .enumerate()
            .any(|(j, poly)| j != e.stroke && on_body(poly, e.p, JOIN_TOL, 2.0 * JOIN_TOL));
        if t_junction {
            *slot = 0.0;
            continue;
        }
        let group: Vec<&End> = ends
            .iter()
            .enumerate()
            .filter(|(oi, o)| {
                *oi != ei
                    && o.p.dist(e.p) <= JOIN_TOL
                    && (o.stroke != e.stroke || lengths[o.stroke] > 2.0 * JOIN_TOL)
            })
            .map(|(_, o)| o)
            .collect();
        *slot = match group.len() {
            0 => {
                if e.line {
                    0.5
                } else {
                    0.0
                }
            }
            1 => {
                let o = group[0];
                let phi = e.out.dot(o.out).clamp(-1.0, 1.0).k_acos();
                let mitre = (0.5 / (phi / 2.0).k_tan().max(1e-9)).min(0.5);
                let (ea, oa) = (is_axis_aligned(e.out), is_axis_aligned(o.out));
                if phi >= 150f64.to_radians() {
                    mitre
                } else if ea != oa {
                    if ea { 0.5 } else { 0.0 }
                } else if ea || phi >= std::f64::consts::FRAC_PI_2 {
                    mitre
                } else {
                    // Acute vertex (A, V, W): bevel so the joint reaches half a stroke width
                    // past the vertex along the bisector, like a square stem end would.
                    let half = phi / 2.0;
                    0.5 * (1.0 - half.k_sin()) / half.k_cos()
                }
            }
            _ => {
                let any_axis = is_axis_aligned(e.out) || group.iter().any(|o| is_axis_aligned(o.out));
                if !any_axis {
                    0.25
                } else if is_axis_aligned(e.out) {
                    0.5
                } else {
                    0.0
                }
            }
        };
    }
    out
}

// ---------------------------------------------------------------------------------------
// Font registry and conversion to millimetres
// ---------------------------------------------------------------------------------------

// One copy per maths mode (index: `fmath::portable()` as usize, D-120): the arcs of the letters and
// the analysis of their stroke ends use sin / cos, so a font built for a v10 design must not serve an
// older design opened later in the same session, or the other way round.
static SANS: [OnceLock<StrokeFont>; 2] = [OnceLock::new(), OnceLock::new()];
static BLOCK: [OnceLock<StrokeFont>; 2] = [OnceLock::new(), OnceLock::new()];

/// Name of the squared second style.
pub(crate) const BLOCK_FONT: &str = "kasnak-block";

/// Names of the built-in fonts, default first.
pub(crate) const FONT_NAMES: &[&str] = &[kasnak_core::DEFAULT_BUILTIN_FONT, BLOCK_FONT];

/// Look up a built-in font by name (case-insensitive). Fonts are built on first use.
pub(crate) fn font(name: &str) -> Option<&'static StrokeFont> {
    let name = name.trim();
    if name.eq_ignore_ascii_case(kasnak_core::DEFAULT_BUILTIN_FONT) {
        Some(SANS[kasnak_core::fmath::portable() as usize].get_or_init(sans::build))
    } else if name.eq_ignore_ascii_case(BLOCK_FONT) {
        Some(BLOCK[kasnak_core::fmath::portable() as usize].get_or_init(block::build))
    } else {
        None
    }
}

/// How skeleton units map to millimetres for one text object.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct StrokeScale {
    /// mm per font unit.
    pub scale: f64,
    /// Stroke (satin column) width in mm; 0 for running stitch.
    pub width: f64,
    /// Minimum length (mm) of a stroke; shorter strokes (dots) are lengthened.
    pub min_len: f64,
    /// Halves of a cut stroke just meet (`Split::joined`, defaults v8).
    pub joined: bool,
}

impl StrokeScale {
    /// Skeleton scale for a cap height in mm and a stroke width in mm: the outer edges of
    /// the stitched letters span exactly `cap_height_mm`.
    pub(crate) fn new(font: &StrokeFont, cap_height_mm: f64, width_mm: f64, min_len: f64) -> Self {
        let skeleton = (cap_height_mm - width_mm).max(cap_height_mm * 0.25);
        StrokeScale { scale: skeleton / font.metrics.cap_height, width: width_mm, min_len, joined: true }
    }

    /// Font units (Y up) → glyph-local millimetres (Y down, origin at the pen on the baseline).
    fn map(&self, p: Point) -> Point {
        Point::new(p.x * self.scale + self.width / 2.0, -(p.y * self.scale + self.width / 2.0))
    }

    /// Extra height (font units) for accents above letters: the glyphs are designed for a
    /// stroke of [`REFERENCE_WIDTH_UNITS`]; heavier strokes would close the gap otherwise.
    fn mark_lift(&self) -> f64 {
        if self.scale > 0.0 { (self.width / self.scale - REFERENCE_WIDTH_UNITS).max(0.0) } else { 0.0 }
    }

    /// Advance in mm.
    pub(crate) fn advance(&self, units: f64) -> f64 {
        units * self.scale + self.width
    }
}

/// One sewing element of a glyph in glyph-local millimetres.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Piece {
    /// A pen stroke. `closed_loop`: a closed centre line (O, 0, rings), sewn as a border loop.
    /// `supported`: [`StrokeEnd::supported`] at its start and end (mm; 0 before defaults v8).
    Stroke { path: Path, closed_loop: bool, supported: [f64; 2] },
    /// A hidden travel run under strokes that are sewn later.
    Travel { path: Path },
}

/// Shortest travel run worth emitting (mm); shorter gaps are left to the planner.
const MIN_TRAVEL_MM: f64 = 0.1;

/// A glyph's strokes in sewing order (route for `parity`), with hidden travel runs between
/// them, in glyph-local millimetres.
pub(crate) fn glyph_sequence(glyph: &Glyph, sc: &StrokeScale, parity: Parity) -> Vec<Piece> {
    let mut out = Vec::with_capacity(glyph.strokes.len() * 2);
    // Where the pen is after the previous stroke (mm).
    let mut pen: Option<Point> = None;
    // The same position on the skeleton (font units).
    let mut pen_node: Option<Point> = None;
    let route = glyph.route(parity);
    let (strokes, exts) = match &route.split {
        Some(split) => (&split.strokes, &split.ext),
        None => (&glyph.strokes, &glyph.ext),
    };
    let ends =
        if sc.joined && sc.width > 0.0 { glyph.ends(route, &|_, _| sc.width / sc.scale) } else { Vec::new() };
    for step in &route.steps {
        let Some(stroke) = strokes.get(step.stroke) else { continue };
        if stroke.segs.is_empty() {
            continue;
        }
        let (mut ext, mut supported) = (exts[step.stroke], [0.0; 2]);
        if let Some(e) = ends.get(step.stroke) {
            ext = e.map(|e| e.extension(sc.width) / sc.width);
            supported = e.map(|e| e.supported(sc.width));
        }
        if step.reversed {
            supported.reverse();
        }
        let (s, ext) =
            if step.reversed { (stroke.reversed(), [ext[1], ext[0]]) } else { (stroke.clone(), ext) };
        let closed_loop = s.is_loop(JOIN_TOL);
        let path = stroke_path(&s, ext, sc, closed_loop);
        let first = path.subpaths[0].nodes[0].p;
        let last = path.subpaths[0].nodes[path.subpaths[0].nodes.len() - 1].p;
        let lift = if s.lift { sc.mark_lift() } else { 0.0 };
        let to_mm = |p: Point| sc.map(Point::new(p.x, p.y + lift));
        // Skeleton points the route walks through to get here: the travel, or (for strokes
        // that start where the previous one ended) the shared node, so the needle also
        // crosses the gap between their end extensions under the new stroke.
        let via: Vec<Point> = if !step.travel.is_empty() {
            step.travel.clone()
        } else {
            match pen_node {
                Some(node) if node.dist(s.start) <= JOIN_TOL => vec![s.start],
                _ => Vec::new(),
            }
        };
        if let Some(from) = pen
            && !via.is_empty()
        {
            let mut pts: Vec<Point> = Vec::with_capacity(via.len() + 2);
            pts.push(from);
            pts.extend(via.iter().map(|&p| to_mm(p)));
            pts.push(first);
            pts.dedup_by(|a, b| a.dist(*b) < 1e-6);
            let len: f64 = pts.windows(2).map(|w| w[0].dist(w[1])).sum();
            if pts.len() >= 2 && len >= MIN_TRAVEL_MM {
                out.push(Piece::Travel { path: Path::polyline(&pts, false) });
            }
        }
        let returns = closed_loop || parity == Parity::Return;
        pen = Some(if returns { first } else { last });
        pen_node = Some(if returns { s.start } else { s.end() });
        out.push(Piece::Stroke { path, closed_loop, supported });
    }
    out
}

/// Centre line of one stroke in glyph-local millimetres. Closed loops become closed paths
/// (no end extensions); other strokes are open and extended at their ends.
fn stroke_path(s: &Stroke, ext: [f64; 2], sc: &StrokeScale, closed_loop: bool) -> Path {
    let lifted;
    let s = if s.lift && sc.mark_lift() > 0.0 {
        let dy = sc.mark_lift();
        lifted = s.map(&|p| Point::new(p.x, p.y + dy));
        &lifted
    } else {
        s
    };
    if closed_loop {
        return closed_path(s, sc);
    }
    let to_mm_dir = |d: Point| Point::new(d.x, -d.y).normalized();
    let mut nodes: Vec<PathNode> = vec![PathNode::corner(sc.map(s.start))];
    for seg in &s.segs {
        match *seg {
            Seg::Line(p) => nodes.push(PathNode::corner(sc.map(p))),
            Seg::Cubic(a, b, p) => {
                if let Some(last) = nodes.last_mut() {
                    last.h_out = Some(sc.map(a));
                }
                let mut n = PathNode::corner(sc.map(p));
                n.h_in = Some(sc.map(b));
                nodes.push(n);
            }
        }
    }
    let t0 = to_mm_dir(s.start_tangent());
    let t1 = to_mm_dir(s.end_tangent());
    let mut e0 = ext[0] * sc.width;
    let mut e1 = ext[1] * sc.width;
    if sc.min_len > 0.0 {
        let len = approx_len(s) * sc.scale + e0 + e1;
        if len < sc.min_len {
            let extra = (sc.min_len - len) / 2.0;
            e0 += extra;
            e1 += extra;
        }
    }
    if e0 > 1e-9 {
        let p = nodes[0].p - t0 * e0;
        nodes.insert(0, PathNode::corner(p));
    }
    if e1 > 1e-9 {
        let last = nodes[nodes.len() - 1].p;
        nodes.push(PathNode::corner(last + t1 * e1));
    }
    Path { subpaths: vec![SubPath { nodes, closed: false }] }
}

fn approx_len(s: &Stroke) -> f64 {
    s.flatten(1.0).windows(2).map(|w| w[0].dist(w[1])).sum()
}

/// A loop stroke (ends where it starts) as a closed subpath: the last node is dropped and
/// its incoming handle moves to the first node, so the closing segment is the loop's last
/// segment.
fn closed_path(s: &Stroke, sc: &StrokeScale) -> Path {
    let mut nodes: Vec<PathNode> = vec![PathNode::corner(sc.map(s.start))];
    for seg in &s.segs {
        match *seg {
            Seg::Line(p) => nodes.push(PathNode::corner(sc.map(p))),
            Seg::Cubic(a, b, p) => {
                if let Some(last) = nodes.last_mut() {
                    last.h_out = Some(sc.map(a));
                }
                let mut n = PathNode::corner(sc.map(p));
                n.h_in = Some(sc.map(b));
                nodes.push(n);
            }
        }
    }
    if nodes.len() > 2
        && let Some(last) = nodes.pop()
    {
        nodes[0].h_in = last.h_in;
    }
    Path { subpaths: vec![SubPath { nodes, closed: true }] }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ext_of(src: &str) -> Vec<[f64; 2]> {
        analyse_ends(&dsl::parse(src).unwrap())
    }

    #[test]
    fn free_line_ends_get_square_caps() {
        assert_eq!(ext_of("M 0 0 L 0 700"), vec![[0.5, 0.5]]);
        // Curved free ends are cut radially (no extension).
        assert_eq!(ext_of("A 0 0 100 100 0 90"), vec![[0.0, 0.0]]);
    }

    #[test]
    fn t_junction_is_not_extended() {
        // T: stem ends on the middle of the bar.
        let e = ext_of("M 0 0 L 0 700 ; M -200 700 L 200 700");
        assert_eq!(e[0], [0.5, 0.0]);
        assert_eq!(e[1], [0.5, 0.5]);
    }

    #[test]
    fn right_angle_corner_is_square() {
        let e = ext_of("M 0 700 L 0 0 ; M 0 0 L 400 0");
        assert_eq!(e[0][1], 0.5);
        assert_eq!(e[1][0], 0.5);
    }

    #[test]
    fn axis_stroke_dominates_diagonal() {
        // N: stem up, diagonal down.
        let e = ext_of("M 0 0 L 0 700 ; M 0 700 L 400 0");
        assert_eq!(e[0][1], 0.5);
        assert_eq!(e[1][0], 0.0);
    }

    #[test]
    fn closed_loop_seam_is_not_extended() {
        let e = ext_of("A 0 0 200 200 180 540");
        assert!(e[0][0] < 0.01 && e[0][1] < 0.01, "{e:?}");
    }

    #[test]
    fn explicit_extension_wins() {
        assert_eq!(ext_of("M 0 0 L 0 700 X 0.1 -1"), vec![[0.1, 0.5]]);
    }

    #[test]
    fn stroke_path_maps_and_extends() {
        let font = font("kasnak-sans").unwrap();
        let sc = StrokeScale::new(font, 10.0, 1.0, 0.0);
        let g = Glyph::new(200.0, dsl::parse("M 100 0 L 100 700").unwrap());
        let pieces = glyph_sequence(&g, &sc, Parity::Return);
        let [Piece::Stroke { path, closed_loop: false, .. }] = &pieces[..] else { panic!("{pieces:?}") };
        let b = path.bounds();
        // Stem spans the full cap height (baseline 0 to -10 mm, Y down).
        assert!((b.min.y + 10.0).abs() < 1e-9 && b.max.y.abs() < 1e-9, "{b:?}");
        assert!((b.min.x - (100.0 * sc.scale + 0.5)).abs() < 1e-9);
        assert!(!path.is_closed());
    }

    #[test]
    fn loops_become_closed_paths_and_travel_is_emitted() {
        let font = font("kasnak-sans").unwrap();
        let sc = StrokeScale::new(font, 10.0, 1.3, 0.0);
        let o = font.glyph('O').unwrap();
        let pieces = glyph_sequence(o, &sc, Parity::Return);
        let [Piece::Stroke { path, closed_loop: true, .. }] = &pieces[..] else { panic!("{pieces:?}") };
        assert!(path.is_closed());
        // E: four columns joined by travel along the stem, which is sewn last.
        let e = font.glyph('E').unwrap();
        let pieces = glyph_sequence(e, &sc, Parity::Return);
        let travels = pieces.iter().filter(|p| matches!(p, Piece::Travel { .. })).count();
        assert!(travels >= 2, "{pieces:#?}");
        assert!(matches!(pieces.last(), Some(Piece::Stroke { .. })));
    }
}
