//! Vectorisation: crack-following contour tracing (with holes), Douglas–Peucker
//! simplification and Catmull-Rom smoothing into cubic Bezier nodes.
//!
//! Contours follow the pixel edges between inside and outside pixels with the inside on the
//! right, so outer rings run clockwise on screen (positive shoelace area with Y down) and
//! holes counter-clockwise. At saddle vertices the tracer turns right, which keeps
//! diagonally touching pixels apart (4-connectivity, matching the segmentation). Ring
//! vertices are the *midpoints* of the pixel edges, which turns pixel staircases into
//! straight sub-pixel diagonals.

use crate::distance::LocalMask;
use kasnak_core::{NodeKind, PathNode, Point, SubPath};

/// Directions: right, down, left, up (Y down).
const DIRS: [(isize, isize); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];

/// Does the directed crack edge starting at vertex `(x, y)` in direction `d` exist
/// (inside pixel on its right, outside pixel on its left)?
#[inline]
fn edge_exists(m: &LocalMask, x: isize, y: isize, d: usize) -> bool {
    match d {
        0 => m.get(x, y) && !m.get(x, y - 1),
        1 => m.get(x - 1, y) && !m.get(x, y),
        2 => m.get(x - 1, y - 1) && !m.get(x - 1, y),
        _ => m.get(x, y - 1) && !m.get(x - 1, y - 1),
    }
}

/// Trace all boundary rings of the mask. Points are in working-image pixel coordinates
/// (pixel `(x, y)` covers `[x, x+1] × [y, y+1]`).
pub(crate) fn trace_rings(m: &LocalMask) -> Vec<Vec<(f64, f64)>> {
    let vw = m.w + 1;
    let vh = m.h + 1;
    let mut visited = vec![0u8; vw * vh];
    let mut rings = Vec::new();
    for y in 0..m.h {
        for x in 0..m.w {
            let (xi, yi) = (x as isize, y as isize);
            if !edge_exists(m, xi, yi, 0) || visited[y * vw + x] & 1 != 0 {
                continue;
            }
            let mut ring = Vec::new();
            let (mut cx, mut cy, mut d) = (xi, yi, 0usize);
            loop {
                visited[cy as usize * vw + cx as usize] |= 1 << d;
                let (dx, dy) = DIRS[d];
                ring.push((
                    m.x0 as f64 + cx as f64 + 0.5 * dx as f64,
                    m.y0 as f64 + cy as f64 + 0.5 * dy as f64,
                ));
                cx += dx;
                cy += dy;
                // Prefer right turn, then straight, then left.
                let mut next = None;
                for nd in [(d + 1) % 4, d, (d + 3) % 4] {
                    if edge_exists(m, cx, cy, nd) {
                        next = Some(nd);
                        break;
                    }
                }
                let Some(nd) = next else { break };
                d = nd;
                if cx == xi && cy == yi && d == 0 {
                    break;
                }
                if visited[cy as usize * vw + cx as usize] & (1 << d) != 0 {
                    break;
                }
            }
            if ring.len() >= 4 {
                rings.push(ring);
            }
        }
    }
    rings
}

/// Signed shoelace area (positive = clockwise on screen, Y down).
pub(crate) fn signed_area(r: &[(f64, f64)]) -> f64 {
    let n = r.len();
    let mut a = 0.0;
    for i in 0..n {
        let (x0, y0) = r[i];
        let (x1, y1) = r[(i + 1) % n];
        a += x0 * y1 - x1 * y0;
    }
    0.5 * a
}

fn seg_dist2(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
    let (qx, qy) = (a.0 + dx * t - p.0, a.1 + dy * t - p.1);
    qx * qx + qy * qy
}

/// Douglas–Peucker on an open polyline (keeps both ends).
pub(crate) fn simplify_open(pts: &[(f64, f64)], tol: f64) -> Vec<(f64, f64)> {
    let n = pts.len();
    if n <= 2 {
        return pts.to_vec();
    }
    let mut keep = vec![false; n];
    keep[0] = true;
    keep[n - 1] = true;
    let tol2 = tol * tol;
    let mut stack = vec![(0usize, n - 1)];
    while let Some((a, b)) = stack.pop() {
        if b <= a + 1 {
            continue;
        }
        let mut best = (0.0, a);
        for i in a + 1..b {
            let d = seg_dist2(pts[i], pts[a], pts[b]);
            if d > best.0 {
                best = (d, i);
            }
        }
        if best.0 > tol2 {
            keep[best.1] = true;
            stack.push((a, best.1));
            stack.push((best.1, b));
        }
    }
    pts.iter().zip(keep).filter(|(_, k)| *k).map(|(p, _)| *p).collect()
}

/// Douglas–Peucker on a closed ring: split at the leftmost-topmost point and the point
/// farthest from it, simplify both halves.
pub(crate) fn simplify_closed(pts: &[(f64, f64)], tol: f64) -> Vec<(f64, f64)> {
    let n = pts.len();
    if n <= 4 {
        return pts.to_vec();
    }
    let a = (0..n)
        .min_by(|&i, &j| pts[i].0.total_cmp(&pts[j].0).then(pts[i].1.total_cmp(&pts[j].1)))
        .unwrap_or(0);
    let b = (0..n)
        .max_by(|&i, &j| {
            let di = (pts[i].0 - pts[a].0).powi(2) + (pts[i].1 - pts[a].1).powi(2);
            let dj = (pts[j].0 - pts[a].0).powi(2) + (pts[j].1 - pts[a].1).powi(2);
            di.total_cmp(&dj).then(j.cmp(&i))
        })
        .unwrap_or(n / 2);
    let rot: Vec<(f64, f64)> = (0..=n).map(|k| pts[(a + k) % n]).collect();
    let bi = (b + n - a) % n;
    let mut first = simplify_open(&rot[..=bi], tol);
    let second = simplify_open(&rot[bi..], tol);
    first.pop();
    first.extend_from_slice(&second[..second.len() - 1]);
    first
}

/// Corner-preserving smoothing of a traced contour or centre line.
///
/// Corners are vertices where the direction over `k` samples on each side turns by more
/// than `corner_deg` (local maxima only); they stay fixed. All other vertices are smoothed
/// with `iterations` passes of a [1 2 1]/4 kernel (≈ Gaussian), which removes pixel-staircase
/// noise so straight edges become straight and curves fair. Ends of open lines and `pinned`
/// points (e.g. on the image frame) stay fixed.
pub(crate) fn smooth_contour(
    pts: &[(f64, f64)],
    closed: bool,
    corner_deg: f64,
    iterations: usize,
    pinned: &dyn Fn((f64, f64)) -> bool,
) -> Vec<(f64, f64)> {
    let n = pts.len();
    const K: usize = 4;
    if n < 2 * K + 3 || iterations == 0 {
        return pts.to_vec();
    }
    let at = |i: isize| -> Option<(f64, f64)> {
        if closed {
            Some(pts[i.rem_euclid(n as isize) as usize])
        } else if i >= 0 && (i as usize) < n {
            Some(pts[i as usize])
        } else {
            None
        }
    };
    // Turning angle (degrees) at each vertex over a ±K window.
    let turn: Vec<f64> = (0..n as isize)
        .map(|i| {
            let (Some(a), Some(p), Some(b)) = (at(i - K as isize), at(i), at(i + K as isize)) else {
                return 0.0;
            };
            let (ux, uy) = (p.0 - a.0, p.1 - a.1);
            let (vx, vy) = (b.0 - p.0, b.1 - p.1);
            let (lu, lv) = (ux.hypot(uy), vx.hypot(vy));
            if lu < 1e-9 || lv < 1e-9 {
                return 0.0;
            }
            ((ux * vx + uy * vy) / (lu * lv)).clamp(-1.0, 1.0).acos().to_degrees()
        })
        .collect();
    let mut fixed = vec![false; n];
    for i in 0..n {
        if turn[i] <= corner_deg {
            continue;
        }
        let mut is_max = true;
        for d in 1..=K as isize {
            for j in [i as isize - d, i as isize + d] {
                let jj = if closed {
                    j.rem_euclid(n as isize) as usize
                } else if j >= 0 && (j as usize) < n {
                    j as usize
                } else {
                    continue;
                };
                // Strictly greater neighbour, or an equal one earlier in the ring, wins.
                if turn[jj] > turn[i] || (turn[jj] == turn[i] && jj < i) {
                    is_max = false;
                }
            }
        }
        fixed[i] = is_max;
    }
    if !closed {
        fixed[0] = true;
        fixed[n - 1] = true;
    }
    for (f, p) in fixed.iter_mut().zip(pts) {
        if pinned(*p) {
            *f = true;
        }
    }
    let mut cur = pts.to_vec();
    let mut next = cur.clone();
    for _ in 0..iterations {
        for i in 0..n {
            if fixed[i] {
                next[i] = cur[i];
                continue;
            }
            let a = cur[(i + n - 1) % n];
            let b = cur[(i + 1) % n];
            let p = cur[i];
            next[i] = ((a.0 + 2.0 * p.0 + b.0) * 0.25, (a.1 + 2.0 * p.1 + b.1) * 0.25);
        }
        std::mem::swap(&mut cur, &mut next);
    }
    cur
}

/// Turn a polygon into Bezier nodes: vertices whose turning angle exceeds `corner_deg` stay
/// sharp corners (as do `pinned` vertices), the others get Catmull-Rom tangent handles (⅓ of
/// the adjacent segment).
pub(crate) fn smooth_nodes(pts: &[Point], closed: bool, corner_deg: f64, pinned: &[bool]) -> SubPath {
    let n = pts.len();
    let cos_limit = corner_deg.to_radians().cos();
    let mut nodes = Vec::with_capacity(n);
    for i in 0..n {
        let p = pts[i];
        let has_prev = closed || i > 0;
        let has_next = closed || i + 1 < n;
        if !(has_prev && has_next) || n < 3 || pinned.get(i).copied().unwrap_or(false) {
            nodes.push(PathNode::corner(p));
            continue;
        }
        let prev = pts[(i + n - 1) % n];
        let next = pts[(i + 1) % n];
        let v1 = p - prev;
        let v2 = next - p;
        let (l1, l2) = (v1.length(), v2.length());
        if l1 < 1e-9 || l2 < 1e-9 {
            nodes.push(PathNode::corner(p));
            continue;
        }
        let cos_turn = v1.dot(v2) / (l1 * l2);
        if cos_turn < cos_limit {
            nodes.push(PathNode::corner(p));
            continue;
        }
        let t = (next - prev).normalized();
        nodes.push(PathNode {
            p,
            h_in: Some(p - t * (l1 / 3.0)),
            h_out: Some(p + t * (l2 / 3.0)),
            kind: NodeKind::Smooth,
        });
    }
    SubPath { nodes, closed }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mask(rows: &[&str]) -> LocalMask {
        let h = rows.len();
        let w = rows[0].len();
        let data = rows.iter().flat_map(|r| r.chars().map(|c| c == '#')).collect();
        LocalMask { x0: 0, y0: 0, w, h, data }
    }

    #[test]
    fn single_pixel_ring() {
        let m = mask(&["#"]);
        let rings = trace_rings(&m);
        assert_eq!(rings.len(), 1);
        assert_eq!(rings[0], vec![(0.5, 0.0), (1.0, 0.5), (0.5, 1.0), (0.0, 0.5)]);
        assert!(signed_area(&rings[0]) > 0.0);
    }

    #[test]
    fn square_with_hole_has_two_rings_with_opposite_winding() {
        let m = mask(&["#####", "#####", "##.##", "#####", "#####"]);
        let rings = trace_rings(&m);
        assert_eq!(rings.len(), 2);
        let mut areas: Vec<f64> = rings.iter().map(|r| signed_area(r)).collect();
        areas.sort_by(f64::total_cmp);
        assert!(areas[0] < 0.0 && areas[1] > 0.0);
        // Midpoint rings: outer 25 - 4 * 1/8 corners, hole 1 - 4 * 1/8.
        assert!((areas[1] - 24.5).abs() < 1e-9, "{areas:?}");
        assert!((areas[0] + 0.5).abs() < 1e-9, "{areas:?}");
    }

    #[test]
    fn diagonal_pixels_are_separate_rings() {
        let m = mask(&["#.", ".#"]);
        let rings = trace_rings(&m);
        assert_eq!(rings.len(), 2);
        assert!(rings.iter().all(|r| r.len() == 4));
    }

    #[test]
    fn simplification_keeps_corners() {
        let m = mask(&["########", "########", "########", "########"]);
        let rings = trace_rings(&m);
        let s = simplify_closed(&rings[0], 0.3);
        // Rectangle with chamfered corners (midpoints): 8 vertices.
        assert_eq!(s.len(), 8, "{s:?}");
        let open = simplify_open(&[(0.0, 0.0), (1.0, 0.05), (2.0, 0.0), (3.0, 2.0)], 0.1);
        assert_eq!(open, vec![(0.0, 0.0), (2.0, 0.0), (3.0, 2.0)]);
    }

    #[test]
    fn smoothing_marks_corners_and_smooth_nodes() {
        let sq = [Point::new(0.0, 0.0), Point::new(10.0, 0.0), Point::new(10.0, 10.0), Point::new(0.0, 10.0)];
        let sp = smooth_nodes(&sq, true, 50.0, &[]);
        assert!(sp.nodes.iter().all(|n| n.h_in.is_none() && n.kind == NodeKind::Corner));
        let oct: Vec<Point> = (0..12)
            .map(|i| {
                let a = i as f64 / 12.0 * std::f64::consts::TAU;
                Point::new(a.cos() * 10.0, a.sin() * 10.0)
            })
            .collect();
        let sp = smooth_nodes(&oct, true, 50.0, &[]);
        assert!(sp.nodes.iter().all(|n| n.kind == NodeKind::Smooth));
        assert!(sp.closed);
    }
}
