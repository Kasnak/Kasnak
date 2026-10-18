//! Segmentation: 4-connected regions of equal label, region adjacency and merging of regions
//! below the minimum area into their dominant neighbour (the one sharing the longest border).

use crate::color::{Lab, ciede2000};

/// Minimum color difference (ΔE00) of a small region to its surroundings to count as a
/// salient detail.
const SALIENT_DE00: f64 = 20.0;
use crate::quantize::BG;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

/// A connected region of one label.
#[derive(Debug, Clone)]
pub(crate) struct Region {
    /// Color cluster index or [`BG`].
    pub color: u16,
    /// Pixel count.
    pub area: u32,
    /// Bounding box `[x0, x1) × [y0, y1)`.
    pub x0: usize,
    pub y0: usize,
    pub x1: usize,
    pub y1: usize,
    /// Raw moments (pixel centres): Σx, Σy, Σx², Σy², Σxy.
    pub sx: f64,
    pub sy: f64,
    pub sxx: f64,
    pub syy: f64,
    pub sxy: f64,
    /// Touches the image border.
    pub touches_edge: bool,
}

impl Region {
    pub fn is_bg(&self) -> bool {
        self.color == BG
    }

    pub fn centroid(&self) -> (f64, f64) {
        let n = self.area.max(1) as f64;
        (self.sx / n, self.sy / n)
    }

    /// Principal axis angle (radians, Y down) and the axis ratio sqrt(λ1/λ2) ≥ 1.
    pub fn principal_axis(&self) -> (f64, f64) {
        let n = self.area.max(1) as f64;
        let (mx, my) = self.centroid();
        // +1/12 per axis: each pixel is a unit square, not a point.
        let cxx = self.sxx / n - mx * mx + 1.0 / 12.0;
        let cyy = self.syy / n - my * my + 1.0 / 12.0;
        let cxy = self.sxy / n - mx * my;
        let angle = 0.5 * (2.0 * cxy).atan2(cxx - cyy);
        let tr = cxx + cyy;
        let disc = ((cxx - cyy).powi(2) + 4.0 * cxy * cxy).sqrt();
        let l1 = 0.5 * (tr + disc);
        let l2 = (0.5 * (tr - disc)).max(1e-9);
        (angle, (l1 / l2).sqrt())
    }
}

/// Regions of a label image.
pub(crate) struct Segmentation {
    pub w: usize,
    pub h: usize,
    /// Region index per pixel.
    pub id: Vec<u32>,
    pub regions: Vec<Region>,
    /// Shared border length (pixel edges) between neighbouring regions.
    pub adj: Vec<BTreeMap<u32, u32>>,
}

/// Connected components (4-connectivity) of equal labels, in scan order.
pub(crate) fn segment(labels: &[u16], w: usize, h: usize) -> Segmentation {
    let n = w * h;
    let mut id = vec![u32::MAX; n];
    let mut regions: Vec<Region> = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    for start in 0..n {
        if id[start] != u32::MAX {
            continue;
        }
        let rid = regions.len() as u32;
        let color = labels[start];
        let mut r = Region {
            color,
            area: 0,
            x0: usize::MAX,
            y0: usize::MAX,
            x1: 0,
            y1: 0,
            sx: 0.0,
            sy: 0.0,
            sxx: 0.0,
            syy: 0.0,
            sxy: 0.0,
            touches_edge: false,
        };
        id[start] = rid;
        stack.push(start);
        while let Some(p) = stack.pop() {
            let (x, y) = (p % w, p / w);
            r.area += 1;
            r.x0 = r.x0.min(x);
            r.y0 = r.y0.min(y);
            r.x1 = r.x1.max(x + 1);
            r.y1 = r.y1.max(y + 1);
            let (fx, fy) = (x as f64 + 0.5, y as f64 + 0.5);
            r.sx += fx;
            r.sy += fy;
            r.sxx += fx * fx;
            r.syy += fy * fy;
            r.sxy += fx * fy;
            if x == 0 || y == 0 || x + 1 == w || y + 1 == h {
                r.touches_edge = true;
            }
            let mut visit = |q: usize| {
                if id[q] == u32::MAX && labels[q] == color {
                    id[q] = rid;
                    stack.push(q);
                }
            };
            if x > 0 {
                visit(p - 1);
            }
            if x + 1 < w {
                visit(p + 1);
            }
            if y > 0 {
                visit(p - w);
            }
            if y + 1 < h {
                visit(p + w);
            }
        }
        regions.push(r);
    }
    let mut adj = vec![BTreeMap::new(); regions.len()];
    for y in 0..h {
        for x in 0..w {
            let a = id[y * w + x];
            if x + 1 < w {
                let b = id[y * w + x + 1];
                if a != b {
                    *adj[a as usize].entry(b).or_insert(0) += 1;
                    *adj[b as usize].entry(a).or_insert(0) += 1;
                }
            }
            if y + 1 < h {
                let b = id[(y + 1) * w + x];
                if a != b {
                    *adj[a as usize].entry(b).or_insert(0) += 1;
                    *adj[b as usize].entry(a).or_insert(0) += 1;
                }
            }
        }
    }
    Segmentation { w, h, id, regions, adj }
}

/// Merge regions smaller than `min_px` pixels into the neighbour sharing the longest border.
/// Foreground specks whose dominant neighbour is the background are dropped (become
/// background); enclosed background specks (holes) are filled by their surrounding region.
/// Background touching the image border is never merged. Returns the new label image.
/// Region color lookup and the smallest salient region (pixels) for [`merge_small`].
pub(crate) type Salient<'a> = (&'a dyn Fn(u16) -> Option<Lab>, f64);

/// With `salient = Some((color_of, min_salient_px))`, a small foreground region of at least
/// `min_salient_px` pixels whose color differs from its dominant neighbour by ΔE00 ≥ 20 (an
/// eye, a button) is kept.
pub(crate) fn merge_small(
    labels: &[u16],
    seg: &Segmentation,
    min_px: f64,
    salient: Option<Salient<'_>>,
) -> Vec<u16> {
    let n = seg.regions.len();
    let mut area: Vec<u64> = seg.regions.iter().map(|r| r.area as u64).collect();
    let color: Vec<u16> = seg.regions.iter().map(|r| r.color).collect();
    let mut edge: Vec<bool> = seg.regions.iter().map(|r| r.touches_edge).collect();
    let mut adj = seg.adj.clone();
    let mut parent: Vec<u32> = (0..n as u32).collect();
    let mut alive = vec![true; n];
    let small = |a: u64| (a as f64) < min_px;
    let mut heap: BinaryHeap<Reverse<(u64, u32)>> = BinaryHeap::new();
    for (i, &a) in area.iter().enumerate() {
        if small(a) {
            heap.push(Reverse((a, i as u32)));
        }
    }
    while let Some(Reverse((a, r))) = heap.pop() {
        let ri = r as usize;
        if !alive[ri] || !small(area[ri]) {
            continue;
        }
        if a != area[ri] {
            heap.push(Reverse((area[ri], r)));
            continue;
        }
        let is_bg = color[ri] == BG;
        if is_bg && edge[ri] {
            continue;
        }
        let mut best: Option<(u32, u32)> = None;
        for (&nb, &len) in &adj[ri] {
            if is_bg && color[nb as usize] == BG {
                continue;
            }
            if best.is_none_or(|b| len > b.0) {
                best = Some((len, nb));
            }
        }
        let Some((_, t)) = best else { continue };
        if let Some((color_of, min_salient)) = salient
            && !is_bg
            && area[ri] as f64 >= min_salient
            && let (Some(c), Some(ct)) = (color_of(color[ri]), color_of(color[t as usize]))
            && ciede2000(c, ct) >= SALIENT_DE00
        {
            continue;
        }
        let ti = t as usize;
        alive[ri] = false;
        parent[ri] = t;
        area[ti] += area[ri];
        edge[ti] |= edge[ri];
        let radj = std::mem::take(&mut adj[ri]);
        for (nb, len) in radj {
            let nbi = nb as usize;
            adj[nbi].remove(&r);
            if nb == t {
                continue;
            }
            *adj[nbi].entry(t).or_insert(0) += len;
            *adj[ti].entry(nb).or_insert(0) += len;
        }
        if small(area[ti]) && !(color[ti] == BG && edge[ti]) {
            heap.push(Reverse((area[ti], t)));
        }
    }
    // Resolve final owners.
    let root: Vec<u32> = (0..n as u32)
        .map(|mut r| {
            while parent[r as usize] != r {
                r = parent[r as usize];
            }
            r
        })
        .collect();
    let mut out = labels.to_vec();
    for (p, l) in out.iter_mut().enumerate() {
        *l = color[root[seg.id[p] as usize] as usize];
    }
    out
}

/// Is `c` a blend of `a` and `b` (on the segment between them, away from both ends)?
pub(crate) fn is_blend(c: Lab, a: Lab, b: Lab) -> bool {
    let ab = (b.l - a.l, b.a - a.a, b.b - a.b);
    let len2 = ab.0 * ab.0 + ab.1 * ab.1 + ab.2 * ab.2;
    if len2 < 100.0 {
        return false;
    }
    let t = ((c.l - a.l) * ab.0 + (c.a - a.a) * ab.1 + (c.b - a.b) * ab.2) / len2;
    if !(0.02..=0.98).contains(&t) {
        return false;
    }
    let proj = Lab::new(a.l + ab.0 * t, a.a + ab.1 * t, a.b + ab.2 * t);
    let tol = (0.15 * len2.sqrt()).max(3.0);
    c.dist2(proj) <= tol * tol
}

/// Merge anti-aliasing *fringes*: thin regions (area / border length ≤ `max_half_width_px`)
/// lying between two differently colored regions whose color is a blend of those two
/// colors. They go to the neighbour with the closer color. A real outline (e.g. black
/// between red and blue) is not a blend and is kept. `color_of(BG)` is the color-keyed
/// background color, if any. Returns `None` when nothing changed.
pub(crate) fn merge_fringes(
    labels: &[u16],
    seg: &Segmentation,
    color_of: &dyn Fn(u16) -> Option<Lab>,
    max_half_width_px: f64,
) -> Option<Vec<u16>> {
    let mut target: Vec<Option<u16>> = vec![None; seg.regions.len()];
    let mut changed = false;
    for (rid, r) in seg.regions.iter().enumerate() {
        if r.is_bg() {
            continue;
        }
        let perim: u32 = seg.adj[rid].values().sum();
        if perim == 0 || r.area as f64 / perim as f64 > max_half_width_px {
            continue;
        }
        let mut nbs: Vec<(u32, u32)> = seg.adj[rid].iter().map(|(&k, &v)| (v, k)).collect();
        if nbs.len() < 2 {
            continue;
        }
        nbs.sort_by(|x, y| y.0.cmp(&x.0).then(x.1.cmp(&y.1)));
        let ((la, a), (lb, b)) = (nbs[0], nbs[1]);
        if ((la + lb) as f64) < 0.8 * perim as f64 || (lb as f64) < 0.25 * perim as f64 {
            continue;
        }
        let (ca, cb) = (seg.regions[a as usize].color, seg.regions[b as usize].color);
        if ca == cb {
            continue;
        }
        let (Some(pa), Some(pb), Some(pc)) = (color_of(ca), color_of(cb), color_of(r.color)) else {
            continue;
        };
        if is_blend(pc, pa, pb) {
            target[rid] = Some(if pc.dist2(pa) <= pc.dist2(pb) { ca } else { cb });
            changed = true;
        }
    }
    if !changed {
        return None;
    }
    Some(labels.iter().zip(&seg.id).map(|(&l, &id)| target[id as usize].unwrap_or(l)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fringe_between_two_colors_is_merged_but_outline_kept() {
        // Columns: 0 = red, 1 = blend (orange-ish), 2 = yellow; a black line (3) between 0 and 2 below.
        let red = Lab::new(50.0, 70.0, 50.0);
        let yellow = Lab::new(90.0, 0.0, 80.0);
        let blend = Lab::new(70.0, 35.0, 65.0);
        let black = Lab::new(5.0, 0.0, 0.0);
        let colors = [red, blend, yellow, black];
        let (l, w, h) = grid(&["0000122222", "0000122222", "0000122222", "0000322222", "0000322222"]);
        let s = segment(&l, w, h);
        let out = merge_fringes(&l, &s, &|c| colors.get(c as usize).copied(), 1.5).expect("changed");
        assert_eq!(out[4], 0, "blend goes to the closer color (red)");
        assert_eq!(out[3 * w + 4], 3, "black outline is kept");
        assert!(is_blend(blend, red, yellow) && !is_blend(black, red, yellow));
    }

    fn grid(rows: &[&str]) -> (Vec<u16>, usize, usize) {
        let h = rows.len();
        let w = rows[0].len();
        let mut v = Vec::new();
        for r in rows {
            for ch in r.chars() {
                v.push(match ch {
                    '.' => BG,
                    c => c as u16 - '0' as u16,
                });
            }
        }
        (v, w, h)
    }

    #[test]
    fn components_and_adjacency() {
        let (l, w, h) = grid(&["0011", "0011", "2200", "2200"]);
        let s = segment(&l, w, h);
        // Two separate regions of color 0 (4-connectivity: diagonal does not connect).
        assert_eq!(s.regions.len(), 4);
        assert_eq!(s.regions.iter().filter(|r| r.color == 0).count(), 2);
        assert!(s.regions.iter().all(|r| r.area == 4));
        assert_eq!(s.adj[0].get(&1), Some(&2));
    }

    #[test]
    fn small_regions_merge_into_dominant_neighbour() {
        let (l, w, h) = grid(&["......", ".0000.", ".0100.", ".0000.", "......", "..2..."]);
        let s = segment(&l, w, h);
        let out = merge_small(&l, &s, 2.0, None);
        // Speck "1" merged into "0"; isolated "2" next to background dropped.
        assert_eq!(out[2 * w + 2], 0);
        assert_eq!(out[5 * w + 2], BG);
        // Outer background untouched.
        assert_eq!(out[0], BG);
    }

    #[test]
    fn enclosed_background_specks_are_filled() {
        let (l, w, h) = grid(&["......", ".0000.", ".0.00.", ".0000.", "......"]);
        let s = segment(&l, w, h);
        let out = merge_small(&l, &s, 2.0, None);
        assert_eq!(out[2 * w + 2], 0);
        let out = merge_small(&l, &s, 1.0, None);
        assert_eq!(out[2 * w + 2], BG);
    }

    #[test]
    fn principal_axis_of_horizontal_bar() {
        let mut l = vec![BG; 20 * 10];
        for y in 4..6 {
            for x in 2..18 {
                l[y * 20 + x] = 0;
            }
        }
        let s = segment(&l, 20, 10);
        let bar = s.regions.iter().find(|r| r.color == 0).unwrap();
        let (a, ratio) = bar.principal_axis();
        assert!(a.abs() < 1e-6, "{a}");
        assert!(ratio > 5.0);
    }
}
