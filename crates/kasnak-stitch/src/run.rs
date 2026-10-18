//! Running stitch and bean (triple) stitch along lines (PLAN.md §6.2), run styles and
//! passes (wave K2, D-45: OS-04 backstitch, OS-05 stem, OS-06 blanket / E-stitch, OS-08
//! alternating single / triple, DE-02 hand-made look, IN-11 passes).
//!
//! `RunStyle::Plain` with one pass takes the legacy path ([`run_lines`]) unchanged, so designs
//! saved before wave K2 sew bit-identically. Every other style works on one line at a time
//! ([`styled_points`]) and the line is then repeated for the passes: open lines alternate
//! direction (forward, back, forward…), closed lines go round again; later passes reuse the
//! first pass's needle points.

use crate::common::{CORNER_DEG, DIRECT_GAP, Env, Link, Plan, gap_link, num};
use crate::rng::Rng;
use crate::shape::Line;
use kasnak_core::{Point, RunParams, RunStyle};
use kasnak_geom::polyline::{ring_start_near, signed_area, turn_angle};
use kasnak_geom::{ArcPolyline, SegmentIndex, corner_flags, resample};

/// Maximum number of passes over a line (IN-11).
pub(crate) const MAX_PASSES: usize = 9;
/// Random-sequence salt of the hand-made style (per line: `SALT_HANDMADE ^ line index`).
const SALT_HANDMADE: u64 = 0x4841_4e44_4d41_4445;

/// Number of passes per segment: 0 → 1, even counts are rounded up to the next odd
/// number, capped at 9.
pub(crate) fn normalise_repeats(r: u8) -> usize {
    let r = (r as usize).clamp(1, 9);
    if r.is_multiple_of(2) { r + 1 } else { r }
}

/// Resample a line every `length` mm keeping corners; closed lines return to the start.
pub(crate) fn run_points(points: &[Point], closed: bool, length: f64) -> Vec<Point> {
    let mut pts = resample(points, closed, length, CORNER_DEG);
    if closed && pts.len() > 1 {
        pts.push(pts[0]);
    }
    pts
}

/// Bean stitch: each segment sewn `repeats` times (forward, back, forward, ...).
pub(crate) fn bean(pts: &[Point], repeats: usize) -> Vec<Point> {
    if repeats <= 1 || pts.len() < 2 {
        return pts.to_vec();
    }
    let mut out = Vec::with_capacity(pts.len() * repeats);
    out.push(pts[0]);
    for w in pts.windows(2) {
        for k in 0..repeats {
            out.push(if k % 2 == 0 { w[1] } else { w[0] });
        }
    }
    out
}

/// Orient one line for sewing: closed lines start at the point nearest `start_near`
/// (or end there if only `end_near` is given); open lines are reversed when that brings
/// their start closer to `start_near` (or their end closer to `end_near`).
pub(crate) fn orient(line: &Line, start_near: Option<Point>, end_near: Option<Point>) -> Vec<Point> {
    let pts = &line.points;
    if pts.is_empty() {
        return Vec::new();
    }
    if line.closed {
        match start_near.or(end_near) {
            Some(p) => ring_start_near(pts, p),
            None => pts.clone(),
        }
    } else {
        let first = pts[0];
        let last = pts[pts.len() - 1];
        let reverse = match (start_near, end_near) {
            (Some(s), _) => s.dist(last) < s.dist(first),
            (None, Some(e)) => e.dist(first) < e.dist(last),
            (None, None) => false,
        };
        let mut v = pts.clone();
        if reverse {
            v.reverse();
        }
        v
    }
}

/// Generate running / bean stitches along all lines (given order, connected by direct
/// stitches when contiguous, else jumps) in the object's run style. `seed` comes from the
/// object id (hand-made randomness).
pub(crate) fn generate(
    lines: &[Line],
    params: &RunParams,
    entry: Option<Point>,
    exit: Option<Point>,
    env: &Env,
    seed: u64,
) -> Plan {
    let length = env.stitch_len(params.length, 2.5);
    let repeats = normalise_repeats(params.repeats);
    let passes = normalise_passes(params.passes);
    let style = Style::resolve(&params.style, repeats);
    if style == (Style::Plain { repeats }) && passes == 1 {
        // Legacy path (D-45): bit-identical to the output before wave K2.
        return run_lines(lines, length, repeats, entry, exit);
    }
    styled_lines(lines, &style, length, passes, entry, exit, env, seed)
}

/// Number of passes over a line: 0 → 1, capped at [`MAX_PASSES`].
pub(crate) fn normalise_passes(p: u8) -> usize {
    (p as usize).clamp(1, MAX_PASSES)
}

/// A run style with its parameters sanitised.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Style {
    /// Running stitch; every stitch sewn `repeats` times (bean).
    Plain { repeats: usize },
    /// Backstitch: forward one stitch length, back half of it.
    Back,
    /// Stem stitch: overlapping slanted stitches across a band of `width`.
    Stem { width: f64 },
    /// Blanket / E-stitch: base line with teeth of `tooth` mm every `spacing` mm. `flip`
    /// moves the teeth to the other side (default: left of an open line's drawing direction,
    /// inside a closed line).
    Blanket { tooth: f64, spacing: f64, flip: bool },
    /// Every `every`-th stitch is sewn `repeats` times (at least 3).
    Alternating { every: usize, repeats: usize },
    /// Random stitch length and sideways wobble, `randomness` in 0..=1.
    Handmade { randomness: f64 },
}

impl Style {
    /// Resolve a [`RunStyle`]; `repeats` is the normalised `RunParams::repeats`.
    pub fn resolve(style: &RunStyle, repeats: usize) -> Style {
        match style {
            RunStyle::Plain => Style::Plain { repeats },
            RunStyle::Back => Style::Back,
            RunStyle::Stem { width } => Style::Stem { width: num(*width, 0.2, 10.0, 1.2) },
            RunStyle::Blanket { tooth_length, spacing, flip } => Style::Blanket {
                tooth: num(*tooth_length, 0.0, 20.0, 2.5),
                spacing: num(*spacing, 0.5, 50.0, 2.5),
                flip: *flip,
            },
            RunStyle::Alternating { every } => Style::Alternating {
                every: if *every == 0 { 2 } else { (*every as usize).min(50) },
                repeats: repeats.max(3),
            },
            RunStyle::Handmade { randomness } => {
                Style::Handmade { randomness: num(*randomness, 0.0, 1.0, 0.5) }
            }
        }
    }
}

/// Needle points of one line in a style, starting at the line's first point (styles that
/// sew beside the line start next to it). Closed lines end where they start.
pub(crate) fn styled_points(
    pts: &[Point],
    closed: bool,
    style: &Style,
    length: f64,
    min_stitch: f64,
    rng: &mut Rng,
) -> Vec<Point> {
    if pts.len() < 2 {
        return pts.to_vec();
    }
    match *style {
        Style::Plain { repeats } => bean(&run_points(pts, closed, length), repeats),
        Style::Back => backstitch(&run_points(pts, closed, (length / 2.0).max(min_stitch.max(0.3)))),
        Style::Stem { width } => stem(pts, closed, width, length),
        Style::Blanket { tooth, spacing, flip } => {
            // Default side: left of an open line, inside a closed one (outer rings run
            // clockwise on screen when their signed area is positive: inside = right).
            let mut side = if closed && signed_area(pts) > 0.0 { -1.0 } else { 1.0 };
            if flip {
                side = -side;
            }
            blanket(pts, closed, tooth, spacing, length, side, min_stitch)
        }
        Style::Alternating { every, repeats } => {
            alternating(&run_points(pts, closed, length), every, repeats)
        }
        Style::Handmade { randomness } => handmade(pts, closed, length, randomness, rng),
    }
}

/// True if the polyline turns by more than the corner angle at `i`.
fn is_corner(pts: &[Point], i: usize) -> bool {
    i > 0 && i + 1 < pts.len() && turn_angle(pts[i - 1], pts[i], pts[i + 1]) > CORNER_DEG.to_radians()
}

/// Backstitch over points sampled every half stitch: on each span between corners the needle
/// goes forward two samples and back one (`q0, q2, q1, q3, q2, …, qm`), so every stitch steps
/// back over half of the previous one. Corners are never cut.
pub(crate) fn backstitch(pts: &[Point]) -> Vec<Point> {
    if pts.len() < 3 {
        return pts.to_vec();
    }
    let mut out = vec![pts[0]];
    let mut s = 0;
    while s + 1 < pts.len() {
        let mut e = s + 1;
        while e + 1 < pts.len() && !is_corner(pts, e) {
            e += 1;
        }
        let m = e - s;
        if m == 1 {
            out.push(pts[e]);
        } else {
            for j in 2..=m {
                out.push(pts[s + j]);
                if j < m {
                    out.push(pts[s + j - 1]);
                }
            }
        }
        s = e;
    }
    out
}

/// Stem stitch: slanted stitches from one side of a band of `width` to the other, each one
/// stitch length long along the line and overlapping the previous one by half; short return
/// stitches link them. Open lines start on one side at the start and end on the other side at
/// the end; closed lines return to their first point.
fn stem(pts: &[Point], closed: bool, width: f64, length: f64) -> Vec<Point> {
    let fallback = || run_points(pts, closed, length);
    let Some(col) = crate::satin::from_centre_line(pts, width, closed) else { return fallback() };
    let n = col.len();
    if n < 2 {
        return fallback();
    }
    let mut a: Vec<Point> = col.a[..n].to_vec();
    let mut b: Vec<Point> = col.b[..n].to_vec();
    let centre = col.centre();
    let mut c = centre[..n].to_vec();
    if col.closed {
        a.push(a[0]);
        b.push(b[0]);
        c.push(c[0]);
    }
    let mut cum = Vec::with_capacity(c.len());
    cum.push(0.0);
    for i in 1..c.len() {
        cum.push(cum[i - 1] + c[i - 1].dist(c[i]));
    }
    let total = cum[cum.len() - 1];
    if total < 1e-6 || !total.is_finite() {
        return fallback();
    }
    let pair = |s: f64| -> (Point, Point) {
        let s = if col.closed { s.rem_euclid(total) } else { s.clamp(0.0, total) };
        let i = cum.partition_point(|x| *x <= s).saturating_sub(1).min(cum.len() - 2);
        let seg = cum[i + 1] - cum[i];
        let t = if seg > 0.0 { ((s - cum[i]) / seg).clamp(0.0, 1.0) } else { 0.0 };
        (a[i].lerp(a[i + 1], t), b[i].lerp(b[i + 1], t))
    };
    let half = length / 2.0;
    let mut out = Vec::new();
    if col.closed {
        let k = ((total / half).round() as usize).clamp(3, 2_000_000);
        let d = total / k as f64;
        for i in 0..k {
            out.push(pair(i as f64 * d).0);
            out.push(pair(i as f64 * d + length).1);
        }
        out.push(pair(0.0).0);
    } else if total <= length {
        out.push(pair(0.0).0);
        out.push(pair(total).1);
    } else {
        let k = (((total - length) / half).round() as usize + 1).clamp(2, 2_000_000);
        let d = (total - length) / (k - 1) as f64;
        for i in 0..k {
            out.push(pair(i as f64 * d).0);
            out.push(pair(i as f64 * d + length).1);
        }
    }
    out
}

/// Blanket / E-stitch along a line: base stitches (at most ~`length`) with a tooth of `tooth`
/// mm every `spacing` mm, sewn out and back on the same line. Teeth sit at every corner
/// (pointing along the corner bisector) and are spread evenly between corners. `side` = +1
/// puts the teeth on the left of the direction of travel (as seen on screen, Y down), -1 on
/// the right. Teeth are shortened where they would cross a neighbouring tooth or the base line
/// (tight inner corners), and dropped when that leaves less than `min_stitch`.
pub(crate) fn blanket(
    pts: &[Point],
    closed: bool,
    tooth: f64,
    spacing: f64,
    length: f64,
    side: f64,
    min_stitch: f64,
) -> Vec<Point> {
    let mut base = resample(pts, closed, spacing, CORNER_DEG);
    if base.len() < 2 {
        return base;
    }
    if closed {
        base.push(base[0]);
    }
    let n = base.len();
    // Unit tangent into / out of base point i.
    let t_in = |i: usize| -> Point {
        if i > 0 {
            (base[i] - base[i - 1]).normalized()
        } else if closed {
            (base[0] - base[n - 2]).normalized()
        } else {
            Point::ZERO
        }
    };
    let t_out = |i: usize| -> Point {
        if i + 1 < n {
            (base[i + 1] - base[i]).normalized()
        } else if closed {
            (base[1] - base[0]).normalized()
        } else {
            Point::ZERO
        }
    };
    let teeth_n = if closed { n - 1 } else { n };
    let mut tips: Vec<Option<Point>> = (0..teeth_n)
        .map(|i| {
            if tooth < 1e-6 {
                return None;
            }
            let (ti, to) = (t_in(i), t_out(i));
            let mut t = (ti + to).normalized();
            if t == Point::ZERO {
                t = if ti != Point::ZERO { ti } else { to };
            }
            if t == Point::ZERO {
                return None;
            }
            // Left normal on screen (Y down) of direction t is (t.y, -t.x).
            let nrm = Point::new(t.y, -t.x) * side;
            Some(base[i] + nrm * tooth)
        })
        .collect();
    // Shorten teeth that would cross another tooth or the base line anywhere (narrow parts
    // bring teeth of far-apart parts of the line together); a tooth that would lose more than
    // half its length is left out (sharp tips).
    let min_tooth = min_stitch.max(0.3);
    let base_index = SegmentIndex::new(base.windows(2).map(|w| (w[0], w[1])).collect());
    let tooth_ids: Vec<usize> = (0..teeth_n).filter(|&i| tips[i].is_some()).collect();
    let tooth_index =
        SegmentIndex::new(tooth_ids.iter().map(|&i| (base[i], tips[i].unwrap_or(base[i]))).collect());
    let original = tips.clone();
    for i in 0..teeth_n {
        let Some(tip) = original[i] else { continue };
        let b = base[i];
        let mut best = 1.0f64;
        for c in base_index.crossings(b, tip) {
            // Base segment s joins base[s] and base[s + 1]; skip the two touching base point i.
            let touches =
                c.segment == i || c.segment + 1 == i || (closed && i == 0 && c.segment + 1 == n - 1);
            if !touches && c.t > 1e-6 {
                best = best.min(c.t * 0.85);
            }
        }
        for c in tooth_index.crossings(b, tip) {
            if tooth_ids[c.segment] != i && c.t > 1e-6 {
                best = best.min(c.t * 0.85);
            }
        }
        if best < 1.0 {
            let short = b.lerp(tip, best);
            tips[i] = if best >= 0.5 && b.dist(short) >= min_tooth { Some(short) } else { None };
        }
    }
    let mut out = Vec::with_capacity(n * 4);
    for i in 0..n {
        let p = base[i];
        if i == 0 {
            out.push(p);
        } else {
            let q = base[i - 1];
            let parts = ((q.dist(p) / length - 0.2).ceil() as usize).clamp(1, 100_000);
            for k in 1..parts {
                out.push(q.lerp(p, k as f64 / parts as f64));
            }
            out.push(p);
        }
        if i < teeth_n
            && let Some(tip) = tips[i]
        {
            out.push(tip);
            out.push(p);
        }
    }
    out
}

/// Alternating single / multiple stitches: stitch `k` (from 0) is sewn `repeats` times
/// (forward, back, forward…) when `(k + 1)` is a multiple of `every`, else once.
fn alternating(pts: &[Point], every: usize, repeats: usize) -> Vec<Point> {
    if pts.len() < 2 {
        return pts.to_vec();
    }
    let every = every.max(1);
    let mut out = vec![pts[0]];
    for (k, w) in pts.windows(2).enumerate() {
        let r = if (k + 1).is_multiple_of(every) { repeats } else { 1 };
        for j in 0..r {
            out.push(if j % 2 == 0 { w[1] } else { w[0] });
        }
    }
    out
}

/// Hand-made look: on each span between corners the stitches vary in length (±60 % ×
/// randomness around `length`) and the needle points wobble sideways (up to 0.3 mm or
/// 12 % of the length, × randomness). Corners and line ends stay exact.
fn handmade(pts: &[Point], closed: bool, length: f64, randomness: f64, rng: &mut Rng) -> Vec<Point> {
    if randomness <= 0.0 {
        return run_points(pts, closed, length);
    }
    let flags = corner_flags(pts, closed, CORNER_DEG);
    let mut seq: Vec<Point> = pts.to_vec();
    if closed {
        seq.push(pts[0]);
    }
    let m = seq.len();
    let is_break = |i: usize| i == 0 || i == m - 1 || flags.get(i).copied().unwrap_or(false);
    let wobble = randomness * 0.3f64.min(0.12 * length);
    let mut out = vec![seq[0]];
    let mut s = 0;
    while s + 1 < m {
        let mut e = s + 1;
        while e + 1 < m && !is_break(e) {
            e += 1;
        }
        let arc = ArcPolyline::new(&seq[s..=e], false);
        let total = arc.length();
        let k = ((total / length).round() as usize).clamp(1, 1_000_000);
        if k > 1 {
            let w: Vec<f64> = (0..k).map(|_| 1.0 + 0.6 * randomness * rng.signed()).collect();
            let sum: f64 = w.iter().sum();
            let mut acc = 0.0;
            for wi in &w[..k - 1] {
                acc += wi;
                let at = total * acc / sum;
                let t = arc.tangent_at(at);
                let side = Point::new(t.y, -t.x) * (wobble * rng.signed());
                out.push(arc.point_at(at) + side);
            }
        }
        out.push(seq[e]);
        s = e;
    }
    out
}

/// Repeat a styled line for the passes: open lines alternate direction, closed lines go
/// round again (later passes reuse the same needle points).
fn with_passes(seq: Vec<Point>, closed: bool, passes: usize) -> Vec<Point> {
    if passes <= 1 || seq.len() < 2 {
        return seq;
    }
    let mut out = Vec::with_capacity(seq.len() * passes);
    out.extend_from_slice(&seq);
    for k in 1..passes {
        if closed || k % 2 == 0 {
            out.extend_from_slice(&seq[1..]);
        } else {
            out.extend(seq.iter().rev().skip(1));
        }
    }
    out
}

/// Styled running stitches along all lines (same order and joining rules as [`run_lines`]).
/// Open lines are styled in their drawing direction and reversed afterwards when needed, so
/// the look of a line (tooth side, hand-made variation) never depends on the sewing direction.
#[allow(clippy::too_many_arguments)]
pub(crate) fn styled_lines(
    lines: &[Line],
    style: &Style,
    length: f64,
    passes: usize,
    entry: Option<Point>,
    exit: Option<Point>,
    env: &Env,
    seed: u64,
) -> Plan {
    let mut plan = Plan::new();
    let mut cur: Option<Point> = entry;
    let n = lines.len();
    for (i, line) in lines.iter().enumerate() {
        if line.points.is_empty() {
            continue;
        }
        let mut rng = Rng::new(seed, SALT_HANDMADE ^ i as u64);
        let start_near = if i == 0 { entry.or(cur) } else { cur };
        let end_near = if i + 1 == n { exit } else { None };
        let closed = line.closed && line.points.len() >= 3;
        let mut seq = if closed {
            let ring = match start_near.or(end_near) {
                Some(p) => ring_start_near(&line.points, p),
                None => line.points.clone(),
            };
            styled_points(&ring, true, style, length, env.min_stitch, &mut rng)
        } else {
            let seq = styled_points(&line.points, false, style, length, env.min_stitch, &mut rng);
            let (first, last) = (seq[0], seq[seq.len() - 1]);
            // Where the passes end when sewn forward / reversed.
            let (end_fwd, end_rev) = if passes % 2 == 1 { (last, first) } else { (first, last) };
            let reverse = if i == 0 {
                match (start_near, end_near) {
                    (Some(s), _) => s.dist(last) < s.dist(first),
                    (None, Some(e)) => e.dist(end_rev) < e.dist(end_fwd),
                    (None, None) => false,
                }
            } else {
                cur.is_some_and(|c| c.dist(last) + 1e-9 < c.dist(first) && c.dist(last) <= DIRECT_GAP)
            };
            let mut seq = seq;
            if reverse {
                seq.reverse();
            }
            seq
        };
        if seq.len() > 1 {
            seq = with_passes(seq, closed, passes);
        }
        let link = if plan.is_empty() { Link::Jump } else { gap_link(plan.end(), seq[0]) };
        if link == Link::Stitch && plan.end().is_some_and(|e| e.dist(seq[0]) < 1e-9) {
            seq.remove(0);
        }
        cur = seq.last().copied().or(cur);
        plan.push(link, seq);
    }
    plan
}

/// Shared implementation (also used as the fallback for area stitches on open paths).
pub(crate) fn run_lines(
    lines: &[Line],
    length: f64,
    repeats: usize,
    entry: Option<Point>,
    exit: Option<Point>,
) -> Plan {
    let mut plan = Plan::new();
    let mut cur: Option<Point> = entry;
    let n = lines.len();
    for (i, line) in lines.iter().enumerate() {
        let start_near = if i == 0 { entry.or(cur) } else { cur };
        let end_near = if i + 1 == n { exit } else { None };
        // For later open lines keep the drawn direction unless reversing removes a jump.
        let pts = if i > 0 && !line.closed {
            let first = line.points[0];
            let last = line.points[line.points.len() - 1];
            match cur {
                Some(c)
                    if c.dist(last) + 1e-9 < c.dist(first) && c.dist(last) <= crate::common::DIRECT_GAP =>
                {
                    line.points.iter().rev().copied().collect()
                }
                _ => line.points.clone(),
            }
        } else if line.closed || i == 0 {
            orient(line, start_near, if start_near.is_none() { end_near } else { None })
        } else {
            line.points.clone()
        };
        let mut sewn =
            if pts.len() == 1 { pts } else { bean(&run_points(&pts, line.closed, length), repeats) };
        if sewn.is_empty() {
            continue;
        }
        let link = if i == 0 { Link::Jump } else { gap_link(plan.end(), sewn[0]) };
        if link == Link::Stitch && plan.end().is_some_and(|e| e.dist(sewn[0]) < 1e-9) {
            sewn.remove(0);
        }
        cur = sewn.last().copied().or(cur);
        plan.push(link, sewn);
    }
    plan
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    #[test]
    fn repeats_are_odd() {
        assert_eq!(normalise_repeats(0), 1);
        assert_eq!(normalise_repeats(1), 1);
        assert_eq!(normalise_repeats(2), 3);
        assert_eq!(normalise_repeats(3), 3);
        assert_eq!(normalise_repeats(200), 9);
    }

    #[test]
    fn bean_pattern() {
        let b = bean(&[p(0., 0.), p(1., 0.), p(2., 0.)], 3);
        assert_eq!(b, vec![p(0., 0.), p(1., 0.), p(0., 0.), p(1., 0.), p(2., 0.), p(1., 0.), p(2., 0.)]);
    }

    #[test]
    fn closed_run_returns_to_start_and_honours_entry() {
        let line = Line { points: vec![p(0., 0.), p(10., 0.), p(10., 10.), p(0., 10.)], closed: true };
        let plan = run_lines(&[line], 2.5, 1, Some(p(10.0, 5.0)), None);
        assert_eq!(plan.start(), Some(p(10.0, 5.0)));
        assert_eq!(plan.end(), Some(p(10.0, 5.0)));
    }

    #[test]
    fn open_run_reversed_for_entry() {
        let line = Line { points: vec![p(0., 0.), p(10., 0.)], closed: false };
        let plan = run_lines(std::slice::from_ref(&line), 2.5, 1, Some(p(11.0, 0.0)), None);
        assert_eq!(plan.start(), Some(p(10.0, 0.0)));
        let plan = run_lines(&[line], 2.5, 1, None, Some(p(-1.0, 0.0)));
        assert_eq!(plan.end(), Some(p(0.0, 0.0)));
    }
}
