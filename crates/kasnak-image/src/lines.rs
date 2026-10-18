//! Line geometry for line art and contours.
//!
//! - [`mask_lines`]: centre lines of a line-art mask, per connected stroke network: one
//!   continuous trail (branches retraced) for running stitches, or strokes without retracing
//!   for satin lines; the stroke width is the median distance-transform ridge.
//! - [`boundary_lines`]: polylines along region boundaries chosen by a predicate, each shared
//!   boundary once. Boundary cracks are drawn on a 2× grid and traced with the skeleton graph
//!   (strokes joined at junctions by straightest continuation).

use crate::distance::{LocalMask, edt};
use crate::segment::Segmentation;
use crate::skeleton;

/// A centre line in working-image pixel coordinates.
pub(crate) struct LinePiece {
    pub pts: Vec<(f64, f64)>,
    pub closed: bool,
    /// Stroke width (px).
    pub width_px: f64,
}

/// Region id used for pixels outside the image in [`boundary_lines`].
pub(crate) const OUTSIDE: u32 = u32::MAX;

fn length(pts: &[(f64, f64)], closed: bool) -> f64 {
    let mut l: f64 = pts.windows(2).map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1)).sum();
    if closed && pts.len() > 2 {
        let (a, b) = (pts[pts.len() - 1], pts[0]);
        l += (b.0 - a.0).hypot(b.1 - a.1);
    }
    l
}

/// Centre lines of the strokes in `mask` (`w × h`). Strokes at least `satin_min_px` wide are
/// split into strokes without retracing (satin lines); thinner ones become one trail per
/// network (runs). Pieces shorter than `min_len_px` are dropped.
pub(crate) fn mask_lines(
    mask: &[bool],
    w: usize,
    h: usize,
    satin_min_px: f64,
    min_len_px: f64,
) -> Vec<LinePiece> {
    let n = w * h;
    let mut seen = vec![false; n];
    let mut out = Vec::new();
    let mut comp = Vec::new();
    for start in 0..n {
        if !mask[start] || seen[start] {
            continue;
        }
        comp.clear();
        comp.push(start);
        seen[start] = true;
        let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0, 0);
        let mut k = 0;
        while k < comp.len() {
            let i = comp[k];
            k += 1;
            let (x, y) = (i % w, i / w);
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x + 1);
            y1 = y1.max(y + 1);
            for yy in y.saturating_sub(1)..=(y + 1).min(h - 1) {
                for xx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                    let j = yy * w + xx;
                    if mask[j] && !seen[j] {
                        seen[j] = true;
                        comp.push(j);
                    }
                }
            }
        }
        // Local mask with a 1-px border.
        let (lx0, ly0) = (x0.saturating_sub(1), y0.saturating_sub(1));
        let (lw, lh) = ((x1 + 1).min(w) - lx0, (y1 + 1).min(h) - ly0);
        let mut data = vec![false; lw * lh];
        for &i in &comp {
            data[(i / w - ly0) * lw + (i % w - lx0)] = true;
        }
        let m = LocalMask { x0: lx0, y0: ly0, w: lw, h: lh, data };
        let outside: Vec<bool> = m.data.iter().map(|&b| !b).collect();
        let dt = edt(&outside, lw, lh);
        let mut ridge: Vec<f32> = (0..lw * lh)
            .filter(|&i| m.data[i])
            .filter(|&i| {
                let (x, y) = ((i % lw) as isize, (i / lw) as isize);
                (-1..=1).all(|dy| {
                    (-1..=1).all(|dx| {
                        !m.get(x + dx, y + dy) || dt[((y + dy) as usize) * lw + (x + dx) as usize] <= dt[i]
                    })
                })
            })
            .map(|i| dt[i])
            .collect();
        ridge.sort_by(f32::total_cmp);
        let width_px = (2.0 * ridge.get(ridge.len() / 2).copied().unwrap_or(1.0) as f64 - 1.0).max(1.0);
        let mut skel = m.clone();
        skeleton::thin(&mut skel);
        let spur = (1.5 * width_px).max(2.0);
        // Very branched networks (more branch ends than a trail or the stroke pairing handles)
        // still give their strokes.
        let all_strokes = || -> Vec<(Vec<(f64, f64)>, bool)> {
            skeleton::line_strokes(&skel, &|_| spur, &|_| 6)
                .unwrap_or_default()
                .into_iter()
                .map(|s| (s.pts, s.closed))
                .collect()
        };
        let pieces: Vec<(Vec<(f64, f64)>, bool)> = if width_px >= satin_min_px {
            skeleton::strokes(&skel, spur).unwrap_or_else(all_strokes)
        } else {
            skeleton::trails(&skel, spur)
                .or_else(|| skeleton::strokes(&skel, spur))
                .unwrap_or_else(all_strokes)
        };
        for (pts, closed) in pieces {
            if length(&pts, closed) >= min_len_px {
                out.push(LinePiece { pts, closed, width_px });
            }
        }
    }
    out
}

/// Join open pieces whose ends are within `max_gap_px` (closest pairs first, never closing a
/// piece onto itself): an outline broken by thresholding becomes one continuous line, which
/// saves a jump and usually a trim. Pieces of different stitch class (`satin_min_px`) are
/// not joined.
pub(crate) fn bridge(pieces: Vec<LinePiece>, max_gap_px: f64, satin_min_px: f64) -> Vec<LinePiece> {
    let mut pieces: Vec<Option<LinePiece>> = pieces.into_iter().map(Some).collect();
    loop {
        // Closest pair of ends between two different open pieces.
        let mut best: Option<(f64, usize, bool, usize, bool)> = None;
        for (i, a) in pieces.iter().enumerate() {
            let Some(a) = a else { continue };
            if a.closed {
                continue;
            }
            for (j, b) in pieces.iter().enumerate().skip(i + 1) {
                let Some(b) = b else { continue };
                if b.closed || (a.width_px >= satin_min_px) != (b.width_px >= satin_min_px) {
                    continue;
                }
                for (ea, pa) in [(false, a.pts[0]), (true, a.pts[a.pts.len() - 1])] {
                    for (eb, pb) in [(false, b.pts[0]), (true, b.pts[b.pts.len() - 1])] {
                        let d = (pa.0 - pb.0).hypot(pa.1 - pb.1);
                        if d <= max_gap_px && best.is_none_or(|x| d < x.0) {
                            best = Some((d, i, ea, j, eb));
                        }
                    }
                }
            }
        }
        let Some((_, i, ea, j, eb)) = best else { break };
        let (Some(mut a), Some(mut b)) = (pieces[i].take(), pieces[j].take()) else { break };
        // Orient: a ends at the joint, b starts there.
        if !ea {
            a.pts.reverse();
        }
        if eb {
            b.pts.reverse();
        }
        let la = length(&a.pts, false);
        let lb = length(&b.pts, false);
        a.width_px = (a.width_px * la + b.width_px * lb) / (la + lb).max(1e-9);
        a.pts.extend(b.pts);
        pieces[i] = Some(a);
    }
    pieces.into_iter().flatten().collect()
}

/// Polylines along the boundaries between regions `a | b` for which `draw(a, pa, b, pb)` is
/// true (`pa`, `pb`: pixel indices, `None` outside the image, region [`OUTSIDE`]). Each crack
/// is used once, so a boundary shared by two regions yields one line.
pub(crate) fn boundary_lines(
    seg: &Segmentation,
    draw: &dyn Fn(u32, Option<usize>, u32, Option<usize>) -> bool,
    min_len_px: f64,
) -> Vec<LinePiece> {
    let (w, h) = (seg.w, seg.h);
    let (gw, gh) = (2 * w + 1, 2 * h + 1);
    let mut grid = vec![false; gw * gh];
    let at = |x: isize, y: isize| -> (u32, Option<usize>) {
        if x < 0 || y < 0 || x >= w as isize || y >= h as isize {
            (OUTSIDE, None)
        } else {
            let i = y as usize * w + x as usize;
            (seg.id[i], Some(i))
        }
    };
    // Horizontal cracks: between (x, y-1) and (x, y), from vertex (x, y) to (x+1, y).
    for y in 0..=h {
        for x in 0..w {
            let (a, pa) = at(x as isize, y as isize - 1);
            let (b, pb) = at(x as isize, y as isize);
            if a != b && draw(a, pa, b, pb) {
                for k in 0..3 {
                    grid[2 * y * gw + 2 * x + k] = true;
                }
            }
        }
    }
    // Vertical cracks: between (x-1, y) and (x, y), from vertex (x, y) to (x, y+1).
    for y in 0..h {
        for x in 0..=w {
            let (a, pa) = at(x as isize - 1, y as isize);
            let (b, pb) = at(x as isize, y as isize);
            if a != b && draw(a, pa, b, pb) {
                for k in 0..3 {
                    grid[(2 * y + k) * gw + 2 * x] = true;
                }
            }
        }
    }
    if !grid.iter().any(|&g| g) {
        return Vec::new();
    }
    let mut m = LocalMask { x0: 0, y0: 0, w: gw, h: gh, data: grid };
    skeleton::thin(&mut m);
    // Boundary networks of a whole picture have many junctions: no branch-end limit.
    let strokes = skeleton::line_strokes(&m, &|_| 4.0, &|_| 6).unwrap_or_default();
    strokes
        .into_iter()
        .map(|skeleton::Stroke { pts, closed, .. }| {
            // Grid pixel centres (g + 0.5) -> working coordinates g / 2.
            let pts: Vec<(f64, f64)> = pts.iter().map(|p| ((p.0 - 0.5) * 0.5, (p.1 - 0.5) * 0.5)).collect();
            LinePiece { pts, closed, width_px: 1.0 }
        })
        .filter(|p| length(&p.pts, p.closed) >= min_len_px)
        .collect()
}

/// Typical radius of curvature (px) of a line: the 20th percentile, over the line's
/// samples, of the radius measured across ±`win_px` of arc. Sharp corners (more than 60°
/// within the window) do not count: running stitches keep corners anyway.
/// `f64::INFINITY` for straight lines.
pub(crate) fn typical_radius_px(pts: &[(f64, f64)], closed: bool, win_px: f64) -> f64 {
    let step = (0.25 * win_px).max(0.5);
    let c = crate::columns::resample(pts, closed, step);
    let m = c.len();
    let k = ((win_px / step).round() as usize).max(1);
    if m < 2 * k + 1 {
        return f64::INFINITY;
    }
    let mut radii: Vec<f64> = (0..m)
        .filter_map(|j| {
            let (j0, j1) = if closed {
                ((j + m - k) % m, (j + k) % m)
            } else if j >= k && j + k < m {
                (j - k, j + k)
            } else {
                return None;
            };
            let (a, b, q) = (c[j0], c[j], c[j1]);
            let (u, v) = ((b.0 - a.0, b.1 - a.1), (q.0 - b.0, q.1 - b.1));
            let (lu, lv) = (u.0.hypot(u.1), v.0.hypot(v.1));
            if lu < 1e-9 || lv < 1e-9 {
                return None;
            }
            let turn = ((u.0 * v.0 + u.1 * v.1) / (lu * lv)).clamp(-1.0, 1.0).acos();
            if turn > 60f64.to_radians() {
                return None;
            }
            Some(if turn < 1e-6 { f64::INFINITY } else { 0.5 * (lu + lv) / turn })
        })
        .collect();
    if radii.is_empty() {
        return f64::INFINITY;
    }
    radii.sort_by(f64::total_cmp);
    radii[radii.len() / 5]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quantize::BG;
    use crate::segment::segment;

    #[test]
    fn shared_boundary_is_one_line() {
        // Two adjacent squares (labels 0 | 1) on background.
        let (w, h) = (60, 30);
        let mut l = vec![BG; w * h];
        for y in 5..25 {
            for x in 5..55 {
                l[y * w + x] = if x < 30 { 0 } else { 1 };
            }
        }
        let s = segment(&l, w, h);
        let bg = |r: u32| r == OUTSIDE || s.regions[r as usize].is_bg();
        // Only the shared edge between the two squares.
        let lines = boundary_lines(&s, &|a, _, b, _| !bg(a) && !bg(b), 2.0);
        assert_eq!(lines.len(), 1);
        let p = &lines[0];
        assert!(p.pts.iter().all(|q| (q.0 - 30.0).abs() < 0.6), "on x = 30: {:?}", p.pts);
        let len = length(&p.pts, p.closed);
        assert!((len - 20.0).abs() < 2.0, "{len}");
        // Everything: outer silhouette + the shared edge, the shared edge once.
        let all = boundary_lines(&s, &|a, _, b, _| !(bg(a) && bg(b)), 2.0);
        let total: f64 = all.iter().map(|p| length(&p.pts, p.closed)).sum();
        assert!((total - (2.0 * 50.0 + 2.0 * 20.0 + 20.0)).abs() < 8.0, "{total}");
    }

    #[test]
    fn very_branched_line_art_still_gives_lines() {
        // A comb: spine with 80 teeth (more branch ends than a trail pairs up).
        let (w, h) = (420, 40);
        let mut m = vec![false; w * h];
        for x in 5..415 {
            m[30 * w + x] = true;
            m[31 * w + x] = true;
        }
        for t in 0..80 {
            let x = 8 + t * 5;
            for y in 10..30 {
                m[y * w + x] = true;
            }
        }
        let lines = mask_lines(&m, w, h, 100.0, 3.0);
        let total: f64 = lines.iter().map(|p| length(&p.pts, p.closed)).sum();
        // Spine (410) + teeth (80 × ~20), each once.
        assert!(total > 0.8 * (410.0 + 1600.0), "total {total}");
    }

    #[test]
    fn typical_radius_of_a_circle_and_a_line() {
        let ring: Vec<(f64, f64)> = (0..120)
            .map(|k| k as f64 / 120.0 * std::f64::consts::TAU)
            .map(|a| (20.0 * a.cos(), 20.0 * a.sin()))
            .collect();
        let r = typical_radius_px(&ring, true, 6.0);
        assert!((r - 20.0).abs() < 2.0, "{r}");
        let line: Vec<(f64, f64)> = (0..60).map(|k| (k as f64, 0.5 * k as f64)).collect();
        assert!(typical_radius_px(&line, false, 6.0) > 1e6);
    }

    #[test]
    fn mask_lines_measures_width() {
        let (w, h) = (80, 20);
        let mut m = vec![false; w * h];
        for y in 9..12 {
            for x in 5..75 {
                m[y * w + x] = true;
            }
        }
        let lines = mask_lines(&m, w, h, 100.0, 5.0);
        assert_eq!(lines.len(), 1);
        assert!((lines[0].width_px - 3.0).abs() < 0.6, "{}", lines[0].width_px);
        assert!(!lines[0].closed);
    }
}
