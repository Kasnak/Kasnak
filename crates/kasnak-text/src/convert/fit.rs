//! Raw strokes (dense centre polylines with widths) → compact `.kasfont` strokes: cubic
//! Bézier centre lines (`kasnak_geom::fit`) and a piecewise-linear width profile simplified
//! to a few knots.

use kasnak_core::Point;
use kasnak_geom::fit::{fit_cubics, straightness};

use super::strokify::RawStroke;
use crate::fonts::kasfont::{SegData, StrokeData};

/// Largest distance (font units) of the fitted centre line from the samples.
const CURVE_TOL: f64 = 1.2;
/// Largest width error (font units) of the simplified width profile.
const WIDTH_TOL: f64 = 2.0;
/// Handles closer than this to the chord make a straight segment.
const STRAIGHT_TOL: f64 = 0.35;

fn round(p: Point) -> [i32; 2] {
    [p.x.round() as i32, p.y.round() as i32]
}

fn tangent(pts: &[Point], from_start: bool) -> Point {
    let n = pts.len();
    let (a, b) =
        if from_start { (pts[0], pts[(n - 1).min(3)]) } else { (pts[n.saturating_sub(4)], pts[n - 1]) };
    (b - a).normalized()
}

/// Douglas–Peucker on `(s, w)` samples: indices of the kept knots.
fn simplify_profile(s: &[f64], w: &[f64], tol: f64) -> Vec<usize> {
    fn rec(s: &[f64], w: &[f64], a: usize, b: usize, tol: f64, out: &mut Vec<usize>) {
        if b <= a + 1 {
            return;
        }
        let (sa, sb) = (s[a], s[b]);
        let mut worst = (0.0, a);
        for i in a + 1..b {
            let t = if sb - sa > 1e-12 { (s[i] - sa) / (sb - sa) } else { 0.0 };
            let e = (w[i] - (w[a] + (w[b] - w[a]) * t)).abs();
            if e > worst.0 {
                worst = (e, i);
            }
        }
        if worst.0 > tol {
            rec(s, w, a, worst.1, tol, out);
            out.push(worst.1);
            rec(s, w, worst.1, b, tol, out);
        }
    }
    let n = s.len();
    let mut out = vec![0];
    rec(s, w, 0, n - 1, tol, &mut out);
    out.push(n - 1);
    out
}

/// Fit one raw stroke, `loose` × the default tolerances. `None` for degenerate input.
pub(crate) fn fit_stroke(st: &RawStroke, loose: f64) -> Option<StrokeData> {
    let mut pts: Vec<Point> = Vec::with_capacity(st.pts.len() + 1);
    let mut ws: Vec<f64> = Vec::with_capacity(st.pts.len() + 1);
    for (p, w) in st.pts.iter().zip(&st.widths) {
        if pts.last().is_none_or(|q: &Point| q.dist(*p) > 1e-6) {
            pts.push(*p);
            ws.push(*w);
        }
    }
    if st.closed && pts.len() >= 3 {
        pts.push(pts[0]);
        ws.push(ws[0]);
    }
    if pts.len() < 2 {
        return None;
    }
    let (t0, t1) = if st.closed {
        let n = pts.len();
        let t = (pts[1] - pts[n - 2]).normalized();
        (t, t)
    } else {
        (tangent(&pts, true), tangent(&pts, false))
    };
    let cubics = fit_cubics(&pts, t0, t1, CURVE_TOL * loose);
    if cubics.is_empty() {
        return None;
    }
    let start = round(cubics[0][0]);
    let mut segs: Vec<SegData> = Vec::with_capacity(cubics.len());
    let mut cur = start;
    for c in &cubics {
        let end = round(c[3]);
        let (off, inside) = straightness(c);
        let seg = if inside && off < STRAIGHT_TOL {
            SegData::Line(end)
        } else {
            SegData::Cubic(round(c[1]), round(c[2]), end)
        };
        if end == cur && matches!(seg, SegData::Line(_)) {
            continue;
        }
        segs.push(seg);
        cur = end;
    }
    if segs.is_empty() {
        return None;
    }
    // Width knots along the arc length.
    let mut s = vec![0.0];
    for w in pts.windows(2) {
        let l = w[0].dist(w[1]);
        s.push(s[s.len() - 1] + l);
    }
    let total = s[s.len() - 1].max(1e-9);
    let keep = simplify_profile(&s, &ws, WIDTH_TOL * loose);
    let mut widths: Vec<(u8, u32)> = Vec::with_capacity(keep.len());
    for &i in &keep {
        let pos = ((s[i] / total) * 255.0).round().clamp(0.0, 255.0) as u8;
        let w = ws[i].round().max(1.0) as u32;
        match widths.last_mut() {
            Some(last) if last.0 == pos => last.1 = w,
            _ => widths.push((pos, w)),
        }
    }
    if widths.iter().all(|&(_, w)| w.abs_diff(widths[0].1) <= 1) {
        widths.truncate(1);
        widths[0].0 = 0;
    }
    let free = |f: bool| if f { Some(0) } else { None };
    Some(StrokeData {
        start,
        segs,
        widths,
        ext: if st.closed { [None, None] } else { [free(st.free[0]), free(st.free[1])] },
        lift: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn straight_strokes_become_lines_with_one_width() {
        let pts: Vec<Point> = (0..=70).map(|i| Point::new(100.0, i as f64 * 10.0)).collect();
        let st = RawStroke { widths: vec![90.0; pts.len()], pts, closed: false, free: [true, false] };
        let f = fit_stroke(&st, 1.0).unwrap();
        assert_eq!(f.start, [100, 0]);
        assert_eq!(f.segs, vec![SegData::Line([100, 700])]);
        assert_eq!(f.widths, vec![(0, 90)]);
        assert_eq!(f.ext, [Some(0), None]);
    }

    #[test]
    fn curves_and_tapers_are_kept() {
        let pts: Vec<Point> = (0..=90)
            .map(|i| {
                let a = (i as f64).to_radians();
                Point::new(300.0 * a.cos(), 300.0 * a.sin())
            })
            .collect();
        let widths: Vec<f64> = (0..=90).map(|i| 40.0 + i as f64).collect();
        let st = RawStroke { pts, widths, closed: false, free: [false, false] };
        let f = fit_stroke(&st, 1.0).unwrap();
        assert!(f.segs.iter().all(|s| matches!(s, SegData::Cubic(..))));
        assert_eq!(f.widths.first(), Some(&(0, 40)));
        assert_eq!(f.widths.last(), Some(&(255, 130)));
        assert!(f.widths.len() <= 3, "{:?}", f.widths);
    }
}
