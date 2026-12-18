//! Reading the needle points: sequences between jumps, triple stitches folded, straight passes
//! and the spans of passes that go back and forth side by side (satin columns and fills).

use kasnak_core::{CmdKind, Point, StitchCmd};

/// Needle points closer than this are the same point (machine formats store 0.1 mm steps).
pub(crate) const SAME: f64 = 0.06;
/// The stitches of one pass go on within this angle of the line so far (degrees).
const PASS_DEG: f64 = 20.0;
/// Most stitches in one pass; longer straight lines start a new pass.
const MAX_PASS: usize = 64;
/// A pass at least this long can be a satin stitch or a fill row (mm).
pub(crate) const LONG: f64 = 0.7;
/// Short passes between two rows of a fill (the turn at the edge): at most this many …
const TURN_PASSES: usize = 2;
/// … and at most this long together (mm).
const TURN_MAX: f64 = 2.0;
/// Back and forth: consecutive long passes at most this far from opposite directions (degrees).
const REVERSE_DEG: f64 = 60.0;
/// At least this many long passes make a span.
pub(crate) const MIN_PASSES: usize = 4;

/// A needle point after triple stitches are folded.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Node {
    pub p: Point,
    /// Index of its command in the input.
    pub at: usize,
    /// How often the stitch into this point is sewn: 1, or 3 for a triple (bean) stitch; 0 for
    /// the first point of a sequence.
    pub count: u8,
}

/// The stitches between jumps and trims, as `(point, command index)`; repeated points dropped.
pub(crate) fn sequences(stitches: &[StitchCmd]) -> Vec<Vec<(Point, usize)>> {
    let mut out: Vec<Vec<(Point, usize)>> = vec![Vec::new()];
    for (i, c) in stitches.iter().enumerate() {
        let cur = out.last_mut().expect("never empty");
        match c.kind {
            CmdKind::Stitch if c.pos().is_finite() => {
                if cur.last().is_none_or(|(q, _)| q.dist(c.pos()) > 1e-9) {
                    cur.push((c.pos(), i));
                }
            }
            CmdKind::Stitch => {}
            _ => {
                if !cur.is_empty() {
                    out.push(Vec::new());
                }
            }
        }
    }
    out.retain(|s| s.len() >= 2);
    out
}

/// Fold triple stitches (forward, back, forward over the same two points) into one stitch sewn
/// three times. Tie-ins and tie-offs that go back and forth fold the same way.
pub(crate) fn fold(seq: &[(Point, usize)]) -> Vec<Node> {
    let same = |a: Point, b: Point| a.dist(b) <= SAME;
    let mut out = vec![Node { p: seq[0].0, at: seq[0].1, count: 0 }];
    let mut i = 0;
    while i + 1 < seq.len() {
        if i + 3 < seq.len() && same(seq[i + 2].0, seq[i].0) && same(seq[i + 3].0, seq[i + 1].0) {
            out.push(Node { p: seq[i + 3].0, at: seq[i + 3].1, count: 3 });
            i += 3;
        } else {
            out.push(Node { p: seq[i + 1].0, at: seq[i + 1].1, count: 1 });
            i += 1;
        }
    }
    out
}

/// Stitches that go on in a straight line: nodes `a..=b`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Pass {
    pub a: usize,
    pub b: usize,
}

impl Pass {
    pub fn start(&self, n: &[Node]) -> Point {
        n[self.a].p
    }
    pub fn end(&self, n: &[Node]) -> Point {
        n[self.b].p
    }
    pub fn len(&self, n: &[Node]) -> f64 {
        n[self.a].p.dist(n[self.b].p)
    }
    pub fn dir(&self, n: &[Node]) -> Point {
        (n[self.b].p - n[self.a].p).normalized()
    }
    pub fn mid(&self, n: &[Node]) -> Point {
        n[self.a].p.lerp(n[self.b].p, 0.5)
    }
    /// Sewn three times (triple stitches)?
    pub fn triple(&self, n: &[Node]) -> bool {
        n[self.b].count == 3
    }
}

/// Split the nodes into passes: each next stitch goes on within [`PASS_DEG`] of the line so far.
/// (Where a fill row turns at the edge, the needle point is shared by both rows and lies a
/// little off each, so the first and last stitch of a row may be a few degrees off.) Stitches
/// sewn a different number of times never share a pass.
pub(crate) fn passes(nodes: &[Node]) -> Vec<Pass> {
    let cos = PASS_DEG.to_radians().cos();
    let mut out = Vec::new();
    let mut a = 0;
    while a + 1 < nodes.len() {
        let mut b = a + 1;
        while b + 1 < nodes.len() && b - a < MAX_PASS && nodes[b + 1].count == nodes[a + 1].count {
            let (chord, next) = (nodes[b].p - nodes[a].p, nodes[b + 1].p - nodes[b].p);
            let (lc, ln) = (chord.length(), next.length());
            if lc < 1e-9 || ln < 1e-9 || chord.dot(next) < cos * lc * ln {
                break;
            }
            b += 1;
        }
        out.push(Pass { a, b });
        a = b;
    }
    out
}

/// Do long passes `x` then `y` go back and forth side by side?
fn reverses(n: &[Node], x: &Pass, y: &Pass) -> bool {
    let (dx, dy) = (x.dir(n), y.dir(n));
    if dx.dot(-dy) < REVERSE_DEG.to_radians().cos() {
        return false;
    }
    let u = (dx - dy).normalized();
    let span = |p: &Pass| {
        let (s, e) = (p.start(n).dot(u), p.end(n).dot(u));
        (s.min(e), s.max(e))
    };
    let ((x0, x1), (y0, y1)) = (span(x), span(y));
    let overlap = x1.min(y1) - x0.max(y0);
    overlap >= 0.5 * (x1 - x0).min(y1 - y0)
}

/// A run of long passes that go back and forth side by side: indices into the pass list.
#[derive(Debug, Clone)]
pub(crate) struct Span {
    pub rows: Vec<usize>,
}

impl Span {
    /// Node range: from the start of the first row to the end of the last.
    pub fn nodes(&self, passes: &[Pass]) -> (usize, usize) {
        (passes[self.rows[0]].a, passes[self.rows[self.rows.len() - 1]].b)
    }
}

/// Find the spans of a sequence's passes.
pub(crate) fn spans(n: &[Node], passes: &[Pass]) -> Vec<Span> {
    let mut out = Vec::new();
    let mut cur: Vec<usize> = Vec::new();
    // Short passes since the last row: (count, length).
    let mut turn = (0usize, 0.0f64);
    let close = |cur: &mut Vec<usize>, out: &mut Vec<Span>| {
        if cur.len() >= MIN_PASSES {
            out.push(Span { rows: std::mem::take(cur) });
        } else {
            cur.clear();
        }
    };
    for (i, p) in passes.iter().enumerate() {
        if p.triple(n) {
            close(&mut cur, &mut out);
            turn = (0, 0.0);
            continue;
        }
        let len = p.len(n);
        if len < LONG {
            turn = (turn.0 + 1, turn.1 + len);
            if turn.0 > TURN_PASSES || turn.1 > TURN_MAX {
                close(&mut cur, &mut out);
            }
            continue;
        }
        let joins = cur.last().is_some_and(|&l| reverses(n, &passes[l], p));
        if !joins {
            close(&mut cur, &mut out);
        }
        cur.push(i);
        turn = (0, 0.0);
    }
    close(&mut cur, &mut out);
    out.into_iter().flat_map(|sp| split_open(n, passes, sp)).collect()
}

/// Where a row lies across `u`: the median of its needle points (a shared turn point lies off the
/// row), or the stitch's middle for a single stitch.
fn across(n: &[Node], r: &Pass, u: Point) -> f64 {
    if r.b - r.a >= 2 {
        median((r.a..=r.b).map(|k| n[k].p.cross(u)).collect()).unwrap_or(0.0)
    } else {
        r.mid(n).cross(u)
    }
}

/// Gaps between consecutive rows.
fn gaps(n: &[Node], rows: &[&Pass]) -> Vec<f64> {
    rows.windows(2)
        .map(|w| {
            let u = (w[0].dir(n) - w[1].dir(n)).normalized();
            (across(n, w[1], u) - across(n, w[0], u)).abs()
        })
        .collect()
}

/// Split a span where it changes between open and dense (a satin's zig-zag underlay sewn straight
/// into its top stitching): each part is measured on its own. Parts too short to be spans are left
/// to the runs.
fn split_open(n: &[Node], passes: &[Pass], span: Span) -> Vec<Span> {
    let rows: Vec<&Pass> = span.rows.iter().map(|&i| &passes[i]).collect();
    let g = gaps(n, &rows);
    // Open where the gaps around are wide (median of five, so one odd gap changes nothing).
    let open: Vec<bool> = (0..g.len())
        .map(|k| {
            let w = g[k.saturating_sub(2)..(k + 3).min(g.len())].to_vec();
            median(w).unwrap_or(0.0) > 0.5 * crate::OPEN_SPACING
        })
        .collect();
    let mut out = Vec::new();
    let mut cur = vec![span.rows[0]];
    for k in 0..g.len() {
        if k > 0 && open[k] != open[k - 1] {
            if cur.len() >= MIN_PASSES {
                out.push(Span { rows: std::mem::take(&mut cur) });
            }
            cur.clear();
        }
        cur.push(span.rows[k + 1]);
    }
    if cur.len() >= MIN_PASSES {
        out.push(Span { rows: cur });
    }
    out
}

/// What a span measures.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Measure {
    /// Distance between rows sewn in the same direction (twice the median row gap, PLAN D-33).
    pub spacing: f64,
    /// Median gap between consecutive rows.
    pub gap: f64,
    /// Mean row direction, undirected (radians, in (-π/2, π/2]).
    pub axis: f64,
    /// All rows parallel (a fill, or a satin at a fixed angle)?
    pub parallel: bool,
    /// Rows of several stitches on average?
    pub multi: bool,
}

pub(crate) fn median(mut v: Vec<f64>) -> Option<f64> {
    if v.is_empty() {
        return None;
    }
    v.sort_by(f64::total_cmp);
    Some(v[v.len() / 2])
}

/// Undirected angle difference (radians, 0 ..= π/2).
pub(crate) fn axis_diff(a: f64, b: f64) -> f64 {
    let d = (a - b).rem_euclid(std::f64::consts::PI);
    d.min(std::f64::consts::PI - d)
}

pub(crate) fn measure(n: &[Node], passes: &[Pass], span: &Span) -> Measure {
    let rows: Vec<&Pass> = span.rows.iter().map(|&i| &passes[i]).collect();
    let gap = median(gaps(n, &rows)).unwrap_or(0.0);
    // Mean of the doubled angles, weighted by length.
    let (mut s, mut c) = (0.0, 0.0);
    for r in &rows {
        // A row of three or more stitches: between its inner points (its ends are shared turns).
        let d = if r.b - r.a >= 3 { n[r.b - 1].p - n[r.a + 1].p } else { r.end(n) - r.start(n) };
        let a = d.y.atan2(d.x);
        s += d.length() * (2.0 * a).sin();
        c += d.length() * (2.0 * a).cos();
    }
    let mut axis = 0.5 * s.atan2(c);
    if axis <= -std::f64::consts::FRAC_PI_2 + 1e-12 {
        axis += std::f64::consts::PI;
    }
    // A row is off the axis when it turns more than the 0.1 mm steps of the file and a shared turn
    // point (up to about 0.3 mm off the row) explain.
    let off = rows
        .iter()
        .filter(|r| {
            let d = r.end(n) - r.start(n);
            let tol = (2.0f64.to_radians()).max((0.35 / d.length()).atan()) + 1f64.to_radians();
            axis_diff(d.y.atan2(d.x), axis) > tol
        })
        .count();
    let stitches: usize = rows.iter().map(|r| r.b - r.a).sum();
    let parallel = off * 10 <= rows.len();
    // Parallel rows: the mean gap over the whole span (rounding to 0.1 mm makes single gaps noisy).
    let gap = if parallel {
        let u = Point::new(axis.cos(), axis.sin());
        let ys: Vec<f64> = rows.iter().map(|r| across(n, r, u)).collect();
        let (lo, hi) = ys.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &y| (a.min(y), b.max(y)));
        let mean = (hi - lo) / (rows.len() - 1) as f64;
        // Only when the rows go one after another across the span (a fill cell does).
        if mean <= 1.5 * gap { mean } else { gap }
    } else {
        gap
    };
    Measure { spacing: 2.0 * gap, gap, axis, parallel, multi: stitches as f64 >= 1.5 * rows.len() as f64 }
}
