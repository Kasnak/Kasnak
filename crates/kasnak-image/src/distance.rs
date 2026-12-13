//! Distance transforms: exact Euclidean distance transform (separable lower-envelope method)
//! and a geodesic chamfer distance used to grow regions under the regions sewn after them.

use crate::segment::Segmentation;

/// A binary mask over a window of the working image.
#[derive(Debug, Clone)]
pub(crate) struct LocalMask {
    pub x0: usize,
    pub y0: usize,
    pub w: usize,
    pub h: usize,
    pub data: Vec<bool>,
}

impl LocalMask {
    #[inline]
    pub fn get(&self, x: isize, y: isize) -> bool {
        x >= 0
            && y >= 0
            && (x as usize) < self.w
            && (y as usize) < self.h
            && self.data[y as usize * self.w + x as usize]
    }

    /// Mask of one region within its bounding box (plus `pad` pixels).
    pub fn of_region(seg: &Segmentation, rid: u32, pad: usize) -> LocalMask {
        let r = &seg.regions[rid as usize];
        let x0 = r.x0.saturating_sub(pad);
        let y0 = r.y0.saturating_sub(pad);
        let x1 = (r.x1 + pad).min(seg.w);
        let y1 = (r.y1 + pad).min(seg.h);
        let (w, h) = (x1 - x0, y1 - y0);
        let mut data = vec![false; w * h];
        for y in 0..h {
            for x in 0..w {
                data[y * w + x] = seg.id[(y + y0) * seg.w + x + x0] == rid;
            }
        }
        LocalMask { x0, y0, w, h, data }
    }

    #[cfg(test)]
    pub fn count(&self) -> usize {
        self.data.iter().filter(|&&b| b).count()
    }
}

const INF: f64 = 1e20;

/// 1-D squared distance transform of sampled function `f` (lower envelope of parabolas).
fn dt1d(f: &[f64], d: &mut [f64], v: &mut [usize], z: &mut [f64]) {
    let n = f.len();
    if n == 0 {
        return;
    }
    let mut k = 0usize;
    v[0] = 0;
    z[0] = f64::NEG_INFINITY;
    z[1] = f64::INFINITY;
    for q in 1..n {
        let fq = f[q] + (q * q) as f64;
        loop {
            let p = v[k];
            let s = (fq - (f[p] + (p * p) as f64)) / (2.0 * (q as f64 - p as f64));
            if s <= z[k] && k > 0 {
                k -= 1;
                continue;
            }
            if s <= z[k] {
                // k == 0 and z[0] = -inf: cannot happen, kept for robustness.
                v[0] = q;
                z[1] = f64::INFINITY;
                break;
            }
            k += 1;
            v[k] = q;
            z[k] = s;
            z[k + 1] = f64::INFINITY;
            break;
        }
    }
    k = 0;
    for (q, dq) in d.iter_mut().enumerate().take(n) {
        while z[k + 1] < q as f64 {
            k += 1;
        }
        let p = v[k];
        let dx = q as f64 - p as f64;
        *dq = dx * dx + f[p];
    }
}

/// Euclidean distance (pixels) from every pixel to the nearest `feature` pixel
/// (`f32::INFINITY`-like large values when there is none).
pub(crate) fn edt(feature: &[bool], w: usize, h: usize) -> Vec<f32> {
    let n = w * h;
    let mut grid: Vec<f64> = feature.iter().map(|&b| if b { 0.0 } else { INF }).collect();
    let m = w.max(h);
    let mut f = vec![0.0; m];
    let mut d = vec![0.0; m];
    let mut v = vec![0usize; m];
    let mut z = vec![0.0; m + 1];
    // Columns.
    for x in 0..w {
        for y in 0..h {
            f[y] = grid[y * w + x];
        }
        dt1d(&f[..h], &mut d[..h], &mut v, &mut z);
        for y in 0..h {
            grid[y * w + x] = d[y];
        }
    }
    // Rows.
    for y in 0..h {
        f[..w].copy_from_slice(&grid[y * w..(y + 1) * w]);
        dt1d(&f[..w], &mut d[..w], &mut v, &mut z);
        grid[y * w..(y + 1) * w].copy_from_slice(&d[..w]);
    }
    let mut out = vec![0f32; n];
    for (o, g) in out.iter_mut().zip(&grid) {
        *o = if *g >= INF * 0.5 { 1e9 } else { g.sqrt() as f32 };
    }
    out
}

/// Grow region `rid` into neighbouring pixels: a pixel of region `q` is added when
/// `radius(q)` is `Some(r)` and its geodesic chamfer distance from `rid` (through such
/// pixels only) is ≤ r — or ≤ `pixel_limit(q, global pixel index)` when given (a per-pixel
/// limit, at most `r`). Returns the 4-connected grown mask around the region.
pub(crate) fn grow_region(
    seg: &Segmentation,
    rid: u32,
    radius: &dyn Fn(u32) -> Option<f32>,
    pixel_limit: Option<&dyn Fn(u32, usize) -> f32>,
) -> LocalMask {
    let max_r = seg
        .adj
        .get(rid as usize)
        .map(|a| a.keys().filter_map(|&q| radius(q)).fold(0f32, f32::max))
        .unwrap_or(0.0);
    let pad = max_r.ceil() as usize + 1;
    let mut m = LocalMask::of_region(seg, rid, pad);
    if max_r <= 0.0 {
        return m;
    }
    let (w, h) = (m.w, m.h);
    let mut lim = vec![-1f32; w * h]; // < 0: not allowed
    let mut dist = vec![f32::INFINITY; w * h];
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if m.data[i] {
                dist[i] = 0.0;
                lim[i] = 0.0;
            } else {
                let gi = (y + m.y0) * seg.w + x + m.x0;
                let q = seg.id[gi];
                if let Some(r) = radius(q) {
                    let r = match pixel_limit {
                        Some(f) => f(q, gi).min(r),
                        None => r,
                    };
                    lim[i] = r;
                }
            }
        }
    }
    // 5x5 chamfer (orthogonal, diagonal and knight moves): within ~2 % of the Euclidean
    // distance, so growth limits measured with an exact distance transform are met.
    const D: f32 = std::f32::consts::SQRT_2;
    const K: f32 = 2.236_068;
    let (wi, hi) = (w as isize, h as isize);
    const FWD: [(isize, isize, f32); 8] = [
        (-1, 0, 1.0),
        (0, -1, 1.0),
        (-1, -1, D),
        (1, -1, D),
        (-2, -1, K),
        (-1, -2, K),
        (1, -2, K),
        (2, -1, K),
    ];
    for _ in 0..2 {
        for y in 0..hi {
            for x in 0..wi {
                let i = (y * wi + x) as usize;
                if lim[i] <= 0.0 {
                    continue;
                }
                let mut d = dist[i];
                for &(dx, dy, c) in &FWD {
                    let (nx, ny) = (x + dx, y + dy);
                    if nx >= 0 && ny >= 0 && nx < wi && ny < hi {
                        d = d.min(dist[(ny * wi + nx) as usize] + c);
                    }
                }
                dist[i] = d;
            }
        }
        for y in (0..hi).rev() {
            for x in (0..wi).rev() {
                let i = (y * wi + x) as usize;
                if lim[i] <= 0.0 {
                    continue;
                }
                let mut d = dist[i];
                for &(dx, dy, c) in &FWD {
                    let (nx, ny) = (x - dx, y - dy);
                    if nx >= 0 && ny >= 0 && nx < wi && ny < hi {
                        d = d.min(dist[(ny * wi + nx) as usize] + c);
                    }
                }
                dist[i] = d;
            }
        }
    }
    let grown: Vec<bool> = (0..w * h).map(|i| m.data[i] || (lim[i] > 0.0 && dist[i] <= lim[i])).collect();
    // Keep the 4-connected component containing the original region.
    let mut keep = vec![false; w * h];
    let mut stack: Vec<usize> = (0..w * h).filter(|&i| m.data[i]).collect();
    for &i in &stack {
        keep[i] = true;
    }
    while let Some(i) = stack.pop() {
        let (x, y) = (i % w, i / w);
        let mut push = |j: usize| {
            if grown[j] && !keep[j] {
                keep[j] = true;
                stack.push(j);
            }
        };
        if x > 0 {
            push(i - 1);
        }
        if x + 1 < w {
            push(i + 1);
        }
        if y > 0 {
            push(i - w);
        }
        if y + 1 < h {
            push(i + w);
        }
    }
    m.data = keep;
    m
}

/// For every pixel, the region nearest to it other than its own (reached through its own
/// region, 8-connected steps), or `u32::MAX` when its region touches no other.
pub(crate) fn nearest_other(seg: &Segmentation) -> Vec<u32> {
    let (w, h) = (seg.w, seg.h);
    let mut near = vec![u32::MAX; w * h];
    let mut queue = std::collections::VecDeque::new();
    for (i, &id) in seg.id.iter().enumerate() {
        let (x, y) = (i % w, i / w);
        let other = [
            (x > 0).then(|| i - 1),
            (x + 1 < w).then(|| i + 1),
            (y > 0).then(|| i - w),
            (y + 1 < h).then(|| i + w),
        ]
        .into_iter()
        .flatten()
        .map(|j| seg.id[j])
        .find(|&q| q != id);
        if let Some(q) = other {
            near[i] = q;
            queue.push_back(i);
        }
    }
    while let Some(i) = queue.pop_front() {
        let (x, y) = (i % w, i / w);
        for yy in y.saturating_sub(1)..=(y + 1).min(h - 1) {
            for xx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                let j = yy * w + xx;
                if near[j] == u32::MAX && seg.id[j] == seg.id[i] {
                    near[j] = near[i];
                    queue.push_back(j);
                }
            }
        }
    }
    near
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quantize::BG;
    use crate::segment::segment;

    #[test]
    fn nearest_other_region_splits_at_a_junction() {
        // Regions 0 (left) and 1 (right) above region 2 (bottom).
        let (w, h) = (8, 6);
        let l: Vec<u16> = (0..w * h)
            .map(|i| {
                if i / w >= 3 {
                    2
                } else if i % w < 4 {
                    0
                } else {
                    1
                }
            })
            .collect();
        let s = segment(&l, w, h);
        let near = nearest_other(&s);
        let id = |x: usize, y: usize| s.id[y * w + x];
        assert_eq!(near[5 * w + 1], id(0, 0), "bottom left is nearest the left region");
        assert_eq!(near[5 * w + 6], id(7, 0), "bottom right is nearest the right region");
        assert_eq!(near[0], id(0, 5), "the top left corner is nearer the bottom region");
        assert_eq!(near[w + 3], id(7, 0), "next to the right region");
    }

    #[test]
    fn edt_matches_brute_force() {
        let (w, h) = (13, 9);
        let mut feat = vec![false; w * h];
        for &(x, y) in &[(1, 1), (10, 2), (6, 7), (12, 8)] {
            feat[y * w + x] = true;
        }
        let d = edt(&feat, w, h);
        for y in 0..h {
            for x in 0..w {
                let mut best = f64::MAX;
                for &(fx, fy) in &[(1, 1), (10, 2), (6, 7), (12, 8)] {
                    best = best.min((((x as i64 - fx).pow(2) + (y as i64 - fy).pow(2)) as f64).sqrt());
                }
                assert!((d[y * w + x] as f64 - best).abs() < 1e-4, "({x},{y}) {} vs {best}", d[y * w + x]);
            }
        }
    }

    #[test]
    fn edt_without_features_is_large() {
        let d = edt(&[false; 6], 3, 2);
        assert!(d.iter().all(|&v| v > 1e6));
    }

    #[test]
    fn grow_only_into_allowed_regions() {
        // Region 0 (left) next to region 1 (right); background row at the bottom.
        let (w, h) = (10, 4);
        let mut l = vec![0u16; w * h];
        for y in 0..h {
            for x in 5..w {
                l[y * w + x] = 1;
            }
        }
        for x in 0..w {
            l[3 * w + x] = BG;
        }
        let s = segment(&l, w, h);
        let left = s.id[0];
        let right = s.id[9];
        let grown = grow_region(&s, left, &|q| (q == right).then_some(2.0), None);
        // Grew two columns into region 1, nothing into the background.
        assert_eq!(grown.count(), 7 * 3);
        let gx = |x: usize, y: usize| grown.get((x - grown.x0) as isize, (y - grown.y0) as isize);
        assert!(gx(6, 1) && !gx(7, 1));
        assert!(!gx(2, 3));
    }
}
