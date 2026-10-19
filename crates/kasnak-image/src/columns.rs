//! Line art as satin columns.
//!
//! A stroke-like region (a horn, an outline, a whole black line-art network with branches
//! and holes) is decomposed into satin columns that follow its strokes, the way a digitizer
//! would draw it:
//!
//! 1. Skeleton (Zhang–Suen) of the region; spurs shorter than ~1.3 × the local stroke
//!    radius at their junction are pruned.
//! 2. Strokes: skeleton edges joined at junctions by straightest continuation (no
//!    retracing) — each horn, each outline arc becomes its own stroke.
//! 3. Per stroke: smooth centre line, free ends extended to the tip of the shape, samples
//!    every `step`; at each sample both rails are found by casting rays along the normal to
//!    the region boundary (variable width, tapered tips). Rays that escape into a junction
//!    or another branch fall back to the distance-transform half width. Widths are smoothed
//!    and capped at the maximum column width. Rungs every few millimetres keep the stitch
//!    direction perpendicular to the centre line through turns.
//! 4. Coverage: the columns are rasterised; region parts they do not cover (wide junction
//!    blobs, parts wider than the maximum column) become small fills sewn under the columns.

use crate::distance::{LocalMask, edt};
use crate::segment::Segmentation;
use crate::skeleton;
use crate::trace;

/// Inner-edge compression (direction turn per px × half width) above which a column sample
/// fans. Variable-width columns follow the shape (a horn, a curved outline) and tolerate more
/// than constant-width satin lines, whose width does not adapt to the curve.
const FAN_COMPRESSION: f64 = 0.5;
/// Same for constant-width satin lines (an eye white around the iris fans at ~0.4).
const LINE_FAN_COMPRESSION: f64 = 0.3;
/// Inner / outer rail length ratio below which a turn is tight. With `c` = half width /
/// radius of the centre line the ratio is `(1 − c) / (1 + c)`, so 0.6 is `c` = 0.25.
pub(crate) const TIGHT_RAIL_RATIO: f64 = 0.6;

/// One satin column in working-image pixel coordinates.
#[derive(Debug, Clone)]
pub(crate) struct ColumnGeom {
    pub a: Vec<(f64, f64)>,
    pub b: Vec<(f64, f64)>,
    pub rungs: Vec<[(f64, f64); 2]>,
    pub closed: bool,
    /// Median width (px).
    pub width_px: f64,
    /// Centre-line length (px).
    pub length_px: f64,
    /// Largest width (px).
    pub max_width_px: f64,
    /// Fraction of samples where the stitches fan (direction turns faster than the column can
    /// follow).
    pub fan_fraction: f64,
}

impl ColumnGeom {
    /// Reverse the sewing direction.
    pub fn reversed(mut self) -> Self {
        self.a.reverse();
        self.b.reverse();
        self.rungs.reverse();
        self
    }

    pub fn start(&self) -> (f64, f64) {
        mid(self.a[0], self.b[0])
    }

    pub fn end(&self) -> (f64, f64) {
        mid(self.a[self.a.len() - 1], self.b[self.b.len() - 1])
    }
}

fn mid(p: (f64, f64), q: (f64, f64)) -> (f64, f64) {
    ((p.0 + q.0) * 0.5, (p.1 + q.1) * 0.5)
}

/// Columns of one region plus the parts they leave uncovered.
pub(crate) struct LineArt {
    pub columns: Vec<ColumnGeom>,
    /// Uncovered parts (grown slightly under the columns), to be filled first.
    pub leftovers: Vec<LocalMask>,
    /// Uncovered pixels (before growing the leftovers) and the region area, to judge whether
    /// the region really is line art (a star has a big uncovered core).
    pub uncovered_px: usize,
    pub area_px: usize,
    /// Region pixels covered by two or more columns (big where strokes meet in a wide core).
    pub multi_px: usize,
    /// When wide tight turns were cut out: what is sewn (`columns` / `leftovers` describe the
    /// whole columns the region is judged on).
    pub cut: Option<Sewn>,
}

/// A part of a stroke whose wide tight turns were cut out.
#[derive(Debug, Clone)]
pub(crate) enum Part {
    Column(ColumnGeom),
    /// Outline polygons of a cut stretch (working pixels).
    Turn(Vec<Vec<(f64, f64)>>),
}

/// One item of a sewing chain.
#[derive(Debug, Clone)]
pub(crate) enum SewItem {
    Column(ColumnGeom),
    /// The fill covering a cut turn, sewn between the pieces before and after it.
    Patch(Vec<LocalMask>),
}

/// What is sewn for line art with cut turns: chains of items sewn one after the other (per
/// stroke: piece, turn patch, piece, ... so the outline is sewn without jumps), and the other
/// uncovered parts (junction blobs), filled first.
#[derive(Debug, Clone)]
pub(crate) struct Sewn {
    pub chains: Vec<Vec<SewItem>>,
    pub leftovers: Vec<LocalMask>,
}

/// Parameters in working pixels.
pub(crate) struct ColumnParams {
    /// Sample spacing along the centre line.
    pub step_px: f64,
    /// Distance between rungs.
    pub rung_spacing_px: f64,
    /// Half of the widest allowed column.
    pub max_half_px: f64,
    /// Strokes shorter than this are left to the leftover fill.
    pub min_len_px: f64,
    /// Uncovered pieces with less core area than this (px²) are ignored.
    pub leftover_min_px: f64,
    /// Leftover fills reach this far under the columns.
    pub overlap_px: f64,
    /// Parts at least this wide (full width) in a tight turn are cut out of the columns and
    /// left to the leftover fill.
    pub wide_tight_px: f64,
}

/// Decompose region `rid` into satin columns. `None` when no usable stroke exists.
pub(crate) fn decompose(seg: &Segmentation, rid: u32, p: &ColumnParams) -> Option<LineArt> {
    let mask = LocalMask::of_region(seg, rid, 2);
    let (w, h) = (mask.w, mask.h);
    let outside: Vec<bool> = mask.data.iter().map(|&b| !b).collect();
    let dt = edt(&outside, w, h);
    let half_at_local = |x: isize, y: isize| -> f64 {
        if x < 0 || y < 0 || x as usize >= w || y as usize >= h {
            return 0.5;
        }
        (dt[y as usize * w + x as usize] as f64 - 0.5).max(0.5)
    };
    let mut skel = mask.clone();
    skeleton::thin(&mut skel);
    let strokes = skeleton::line_strokes(&skel, &|q| 1.3 * half_at_local(q.0, q.1) + 2.0, &|q| {
        (1.2 * half_at_local(q.0, q.1)).round().max(6.0) as usize
    })?;
    let geo = Geo { mask: &mask, dt: &dt };
    let built: Vec<(ColumnGeom, Option<Vec<Part>>)> =
        strokes.iter().filter_map(|s| build_column(s, &geo, p)).collect();
    let any_cut = built.iter().any(|(_, parts)| parts.is_some());
    let columns: Vec<ColumnGeom> = built.iter().map(|(whole, _)| whole.clone()).collect();
    if columns.is_empty() {
        return None;
    }
    let (leftovers, uncovered_px, multi_px) = leftovers(&mask, &columns, p);
    let area_px = mask.data.iter().filter(|&&b| b).count();
    // The region is judged on the whole columns; the pieces cut at wide tight turns are what is
    // sewn, each turn covered by a fill patch sewn between its pieces.
    let cut = any_cut.then(|| sew_chains(&mask, built, p));
    Some(LineArt { columns, leftovers, uncovered_px, area_px, multi_px, cut })
}

/// Sewing chains for strokes with cut turns: the uncovered parts left by the sewn pieces are
/// found as usual; each one overlapping a cut turn becomes that turn's patch, the others stay
/// leftovers.
fn sew_chains(mask: &LocalMask, built: Vec<(ColumnGeom, Option<Vec<Part>>)>, p: &ColumnParams) -> Sewn {
    let sewn_cols: Vec<ColumnGeom> = built
        .iter()
        .flat_map(|(whole, parts)| match parts {
            None => vec![whole.clone()],
            Some(parts) => parts
                .iter()
                .filter_map(|q| if let Part::Column(c) = q { Some(c.clone()) } else { None })
                .collect(),
        })
        .collect();
    let (comps, _, _) = leftovers(mask, &sewn_cols, p);
    // Turns, numbered in stroke order, and the component each overlaps most.
    let turns: Vec<&Vec<Vec<(f64, f64)>>> = built
        .iter()
        .filter_map(|(_, parts)| parts.as_ref())
        .flat_map(|parts| parts.iter().filter_map(|q| if let Part::Turn(t) = q { Some(t) } else { None }))
        .collect();
    let mut owner: Vec<Option<usize>> = vec![None; comps.len()];
    let mut best = vec![0usize; comps.len()];
    let mut cover = vec![0u8; mask.w * mask.h];
    for (ti, polys) in turns.iter().enumerate() {
        cover.iter_mut().for_each(|v| *v = 0);
        rasterize(polys, mask, &mut cover);
        for (ci, comp) in comps.iter().enumerate() {
            let n = comp.data.iter().zip(&cover).filter(|(d, c)| **d && **c > 0).count();
            if n > best[ci] {
                best[ci] = n;
                owner[ci] = Some(ti);
            }
        }
    }
    let mut patches: Vec<Vec<LocalMask>> = vec![Vec::new(); turns.len()];
    let mut rest = Vec::new();
    for (ci, comp) in comps.into_iter().enumerate() {
        match owner[ci] {
            Some(ti) => patches[ti].push(comp),
            None => rest.push(comp),
        }
    }
    let mut ti = 0;
    let mut chains: Vec<Vec<SewItem>> = Vec::new();
    for (whole, parts) in built {
        let chain: Vec<SewItem> = match parts {
            None => vec![SewItem::Column(whole)],
            Some(parts) => {
                let mut chain = Vec::new();
                for q in parts {
                    match q {
                        Part::Column(c) => chain.push(SewItem::Column(c)),
                        Part::Turn(_) => {
                            let patch = std::mem::take(&mut patches[ti]);
                            ti += 1;
                            if !patch.is_empty() {
                                chain.push(SewItem::Patch(patch));
                            }
                        }
                    }
                }
                chain
            }
        };
        if !chain.is_empty() {
            chains.push(chain);
        }
    }
    Sewn { chains, leftovers: rest }
}

/// Region geometry helpers in working coordinates.
struct Geo<'a> {
    mask: &'a LocalMask,
    dt: &'a [f32],
}

impl Geo<'_> {
    fn inside(&self, x: f64, y: f64) -> bool {
        let lx = (x - self.mask.x0 as f64).floor();
        let ly = (y - self.mask.y0 as f64).floor();
        lx.is_finite() && ly.is_finite() && self.mask.get(lx as isize, ly as isize)
    }

    /// Half-width estimate from the distance transform at a point.
    fn half(&self, x: f64, y: f64) -> f64 {
        let lx = (x - self.mask.x0 as f64).floor();
        let ly = (y - self.mask.y0 as f64).floor();
        if !(lx >= 0.0 && ly >= 0.0 && (lx as usize) < self.mask.w && (ly as usize) < self.mask.h) {
            return 0.5;
        }
        (self.dt[ly as usize * self.mask.w + lx as usize] as f64 - 0.5).max(0.5)
    }

    /// Distance from `c` along unit `d` to the region boundary (`None` beyond `lim`).
    fn ray(&self, c: (f64, f64), d: (f64, f64), lim: f64) -> Option<f64> {
        const STEP: f64 = 0.25;
        if !self.inside(c.0, c.1) {
            return Some(0.0);
        }
        let mut t = 0.0;
        while t < lim {
            let t2 = t + STEP;
            if !self.inside(c.0 + d.0 * t2, c.1 + d.1 * t2) {
                return Some(t + STEP * 0.5);
            }
            t = t2;
        }
        None
    }
}

fn dist(p: (f64, f64), q: (f64, f64)) -> f64 {
    (p.0 - q.0).hypot(p.1 - q.1)
}

fn unit(v: (f64, f64)) -> (f64, f64) {
    let l = v.0.hypot(v.1);
    if l > 1e-12 { (v.0 / l, v.1 / l) } else { (1.0, 0.0) }
}

/// Points from the end of `pts` continuing in its end direction to the region boundary.
fn tip_extension(pts: &[(f64, f64)], geo: &Geo, step: f64, max_len: f64) -> Vec<(f64, f64)> {
    let n = pts.len();
    if n < 2 {
        return Vec::new();
    }
    let k = 6.min(n - 1);
    let end = pts[n - 1];
    let d = unit((end.0 - pts[n - 1 - k].0, end.1 - pts[n - 1 - k].1));
    let mut out = Vec::new();
    let mut t = 0.0;
    let mut last_emit = 0.0;
    while t < max_len {
        let t2 = t + 0.25;
        if !geo.inside(end.0 + d.0 * t2, end.1 + d.1 * t2) {
            break;
        }
        t = t2;
        if t - last_emit >= step {
            out.push((end.0 + d.0 * t, end.1 + d.1 * t));
            last_emit = t;
        }
    }
    if t > last_emit + 0.1 {
        out.push((end.0 + d.0 * t, end.1 + d.1 * t));
    }
    out
}

/// Fraction of a constant-width satin line (centre line `pts`, half width `half_px`) whose
/// stitches fan: the direction turns by more than [`LINE_FAN_COMPRESSION`] radians per half
/// width, measured over one width so pixel noise does not count. A tight ring (an eye white
/// around the iris) fans; gentle strokes do not.
pub(crate) fn line_fan_fraction(pts: &[(f64, f64)], closed: bool, half_px: f64) -> f64 {
    let step = (0.5 * half_px).max(0.5);
    let pts = trace::smooth_contour(pts, closed, 40.0, 2, &|_| false);
    let c = resample(&pts, closed, step);
    let m = c.len();
    if m < 3 {
        return 0.0;
    }
    let tangent = |j: usize| -> (f64, f64) {
        let (i0, i1) =
            if closed { ((j + m - 1) % m, (j + 1) % m) } else { (j.saturating_sub(1), (j + 1).min(m - 1)) };
        unit((c[i1].0 - c[i0].0, c[i1].1 - c[i0].1))
    };
    let k = ((half_px / step).round() as usize).clamp(1, (m / 4).max(1));
    let fans = (0..m)
        .filter(|&j| {
            let (j0, j1) = if closed {
                ((j + m - k) % m, (j + k) % m)
            } else {
                (j.saturating_sub(k), (j + k).min(m - 1))
            };
            if j1 <= j0 && !closed {
                return false;
            }
            let (t0, t1) = (tangent(j0), tangent(j1));
            let dot = (t0.0 * t1.0 + t0.1 * t1.1).clamp(-1.0, 1.0);
            dot.acos() / dist(c[j0], c[j1]).max(1e-9) * half_px > LINE_FAN_COMPRESSION
        })
        .count();
    fans as f64 / m as f64
}

/// Resample a polyline at uniform arc-length spacing (ends kept).
pub(crate) fn resample(pts: &[(f64, f64)], closed: bool, step: f64) -> Vec<(f64, f64)> {
    let mut seq: Vec<(f64, f64)> = pts.to_vec();
    if closed && !pts.is_empty() {
        seq.push(pts[0]);
    }
    let total: f64 = seq.windows(2).map(|w| dist(w[0], w[1])).sum();
    if total <= 1e-9 {
        return pts.to_vec();
    }
    let n = (total / step).round().max(1.0) as usize;
    let ds = total / n as f64;
    let mut out = Vec::with_capacity(n + 1);
    let mut seg = 0;
    let mut seg_start = 0.0;
    for k in 0..=n {
        let s = k as f64 * ds;
        while seg + 1 < seq.len() - 1 && seg_start + dist(seq[seg], seq[seg + 1]) < s {
            seg_start += dist(seq[seg], seq[seg + 1]);
            seg += 1;
        }
        let l = dist(seq[seg], seq[seg + 1]).max(1e-12);
        let t = ((s - seg_start) / l).clamp(0.0, 1.0);
        out.push((
            seq[seg].0 + (seq[seg + 1].0 - seq[seg].0) * t,
            seq[seg].1 + (seq[seg + 1].1 - seq[seg].1) * t,
        ));
    }
    if closed {
        out.pop();
    }
    out
}

/// The column of one stroke, and what is actually sewn when wide tight turns are cut out of it:
/// column pieces and the turns between them in stroke order (`None` = the whole column).
/// `None` when the stroke gives no column.
fn build_column(
    s: &skeleton::Stroke,
    geo: &Geo,
    p: &ColumnParams,
) -> Option<(ColumnGeom, Option<Vec<Part>>)> {
    if s.pts.len() < 2 {
        return None;
    }
    let mut pts = trace::smooth_contour(&s.pts, s.closed, 40.0, 4, &|_| false);
    if !s.closed {
        let max_ext = 3.0 * p.max_half_px;
        if s.free_end {
            let ext = tip_extension(&pts, geo, p.step_px, max_ext);
            pts.extend(ext);
        }
        if s.free_start {
            pts.reverse();
            let ext = tip_extension(&pts, geo, p.step_px, max_ext);
            pts.extend(ext);
            pts.reverse();
        }
    }
    let c = resample(&pts, s.closed, p.step_px);
    let m = c.len();
    let len: f64 = c.windows(2).map(|w| dist(w[0], w[1])).sum();
    if m < 3 || len < p.min_len_px {
        return None;
    }
    // Unit normals from central differences.
    let normal = |j: usize| -> (f64, f64) {
        let (i0, i1) =
            if s.closed { ((j + m - 1) % m, (j + 1) % m) } else { (j.saturating_sub(1), (j + 1).min(m - 1)) };
        let t = unit((c[i1].0 - c[i0].0, c[i1].1 - c[i0].1));
        (-t.1, t.0)
    };
    let mut hp = vec![0.0; m];
    let mut hm = vec![0.0; m];
    let mut ns = Vec::with_capacity(m);
    for j in 0..m {
        let n = normal(j);
        ns.push(n);
        let r = geo.half(c[j].0, c[j].1);
        let lim = (1.6 * r + 2.0).min(p.max_half_px * 1.5);
        let clamp = |v: Option<f64>| -> f64 {
            match v {
                Some(v) if v <= 1.35 * r + 1.5 => v,
                _ => r,
            }
        };
        hp[j] = clamp(geo.ray(c[j], n, lim));
        hm[j] = clamp(geo.ray(c[j], (-n.0, -n.1), lim));
    }
    // Smooth the half widths (±2 samples) and cap them.
    let smooth = |v: &[f64]| -> Vec<f64> {
        (0..m)
            .map(|j| {
                let mut acc = 0.0;
                let mut wsum = 0.0;
                for (d, wgt) in [(-2isize, 1.0), (-1, 2.0), (0, 3.0), (1, 2.0), (2, 1.0)] {
                    let k = j as isize + d;
                    let k = if s.closed {
                        k.rem_euclid(m as isize) as usize
                    } else if k < 0 || k >= m as isize {
                        continue;
                    } else {
                        k as usize
                    };
                    acc += v[k] * wgt;
                    wsum += wgt;
                }
                (acc / wsum).min(p.max_half_px)
            })
            .collect()
    };
    let hp = smooth(&hp);
    let hm = smooth(&hm);
    // Turn rate of the centre line against a half width, measured over about one column width
    // so pixel noise of the centre line does not count (compression = turn per px × half
    // width).
    let compression = |j: usize, hw: f64| -> Option<f64> {
        let k = ((hp[j].max(hm[j]) / p.step_px).round() as usize).clamp(1, (m / 4).max(1));
        let (j0, j1) =
            if s.closed { ((j + m - k) % m, (j + k) % m) } else { (j.saturating_sub(k), (j + k).min(m - 1)) };
        if j1 <= j0 && !s.closed {
            return None;
        }
        let (n0, n1) = (ns[j0], ns[j1]);
        let dot = (n0.0 * n1.0 + n0.1 * n1.1).clamp(-1.0, 1.0);
        let ds = dist(c[j0], c[j1]).max(1e-9);
        Some(dot.acos() / ds * hw)
    };
    // Fanning: where the stitch direction turns fast compared with the half width, the inner
    // rail collapses and the stitches fan out.
    let fans: Vec<bool> =
        (0..m).map(|j| compression(j, hp[j].max(hm[j])).is_some_and(|v| v > FAN_COMPRESSION)).collect();
    let a: Vec<(f64, f64)> = (0..m).map(|j| (c[j].0 + ns[j].0 * hp[j], c[j].1 + ns[j].1 * hp[j])).collect();
    let b: Vec<(f64, f64)> = (0..m).map(|j| (c[j].0 - ns[j].0 * hm[j], c[j].1 - ns[j].1 * hm[j])).collect();
    // Tight turns, where the inner rail is shorter than TIGHT_RAIL_RATIO of the outer one:
    // either the centre line turns that fast for the mean half width (compression above
    // (1 − ratio) / (1 + ratio)), or the rails between two rungs (what the satin generator
    // maps onto each other) have that length ratio.
    let tight_c = (1.0 - TIGHT_RAIL_RATIO) / (1.0 + TIGHT_RAIL_RATIO);
    let kr = ((p.rung_spacing_px / p.step_px).round() as usize).max(1);
    let rung_ratio = |j: usize| -> f64 {
        let i0 = (j / kr) * kr;
        let i1 = (i0 + kr).min(m - 1);
        let (mut la, mut lb) = (0.0, 0.0);
        for i in i0..i1 {
            la += dist(a[i], a[i + 1]);
            lb += dist(b[i], b[i + 1]);
        }
        if la.max(lb) <= 1e-9 { 1.0 } else { la.min(lb) / la.max(lb) }
    };
    let tight: Vec<bool> = (0..m)
        .map(|j| {
            compression(j, 0.5 * (hp[j] + hm[j])).is_some_and(|v| v > tight_c)
                || rung_ratio(j) < TIGHT_RAIL_RATIO
        })
        .collect();
    let k = ((p.rung_spacing_px / p.step_px).round() as usize).max(1);
    // Wide parts in tight turns are not satin material (a professional digitizer sews them as
    // tatami): the column is cut there, the leftover fill covers the gap.
    let wide_tight: Vec<bool> = (0..m).map(|j| tight[j] && hp[j] + hm[j] >= p.wide_tight_px).collect();
    let whole = {
        let rungs: Vec<[(f64, f64); 2]> = if s.closed {
            (0..m).step_by(k).map(|j| [a[j], b[j]]).collect()
        } else {
            (k..m.saturating_sub(k)).step_by(k).map(|j| [a[j], b[j]]).collect()
        };
        let mut widths: Vec<f64> = (0..m).map(|j| hp[j] + hm[j]).collect();
        widths.sort_by(f64::total_cmp);
        let width_px = widths[widths.len() / 2];
        // Stubby pieces (shorter than wide, typically between nearby junctions) are left to the
        // leftover fill: a column there would only be a fan of crossing stitches.
        if !s.closed && len < 1.2 * width_px {
            return None;
        }
        let max_width_px = widths[widths.len() - 1];
        let count = |v: &[bool]| v.iter().filter(|&&x| x).count() as f64 / m as f64;
        ColumnGeom {
            a: a.clone(),
            b: b.clone(),
            rungs,
            closed: s.closed,
            width_px,
            length_px: len,
            max_width_px,
            fan_fraction: count(&fans),
        }
    };
    if !wide_tight.contains(&true) {
        return Some((whole, None));
    }
    // Cut out the wide tight parts, widened by half the local width on both sides so the
    // remaining columns do not end inside the turn; keep the pieces between them.
    let mut cut = vec![false; m];
    for j in (0..m).filter(|&j| wide_tight[j]) {
        let r = (0.5 * (hp[j] + hm[j]) / p.step_px).ceil() as isize;
        for d in -r..=r {
            let i = j as isize + d;
            if s.closed {
                cut[i.rem_euclid(m as isize) as usize] = true;
            } else if (0..m as isize).contains(&i) {
                cut[i as usize] = true;
            }
        }
    }
    // Runs of kept and of cut samples in stroke order (a closed column starts at a cut).
    let start = if s.closed { cut.iter().position(|&x| x).unwrap_or(0) } else { 0 };
    let order: Vec<usize> = (0..m).map(|i| (start + i) % m).collect();
    let mut runs: Vec<(bool, Vec<usize>)> = Vec::new();
    for &j in &order {
        match runs.last_mut() {
            Some((is_cut, run)) if *is_cut == cut[j] => run.push(j),
            _ => runs.push((cut[j], vec![j])),
        }
    }
    // The outline of a stretch of samples (one more sample on each side, so a turn overlaps
    // the pieces next to it).
    let stretch = |run: &[usize]| -> Vec<(f64, f64)> {
        let (first, last) = (run[0], run[run.len() - 1]);
        let before = if s.closed { Some((first + m - 1) % m) } else { first.checked_sub(1) };
        let after = if s.closed { Some((last + 1) % m) } else { (last + 1 < m).then_some(last + 1) };
        let idx: Vec<usize> = before.into_iter().chain(run.iter().copied()).chain(after).collect();
        idx.iter().map(|&j| a[j]).chain(idx.iter().rev().map(|&j| b[j])).collect()
    };
    let piece = |run: &[usize]| -> Option<ColumnGeom> {
        {
            let n = run.len();
            if n < 3 {
                return None;
            }
            let ra: Vec<(f64, f64)> = run.iter().map(|&j| a[j]).collect();
            let rb: Vec<(f64, f64)> = run.iter().map(|&j| b[j]).collect();
            let rlen: f64 = run.windows(2).map(|w| dist(c[w[0]], c[w[1]])).sum();
            let mut widths: Vec<f64> = run.iter().map(|&j| hp[j] + hm[j]).collect();
            widths.sort_by(f64::total_cmp);
            let width_px = widths[n / 2];
            if rlen < p.min_len_px || rlen < 1.2 * width_px {
                return None;
            }
            let rungs = (k..n.saturating_sub(k)).step_by(k).map(|i| [ra[i], rb[i]]).collect();
            let frac = |v: &[bool]| run.iter().filter(|&&j| v[j]).count() as f64 / n as f64;
            Some(ColumnGeom {
                a: ra,
                b: rb,
                rungs,
                closed: false,
                width_px,
                length_px: rlen,
                max_width_px: widths[n - 1],
                fan_fraction: frac(&fans),
            })
        }
    };
    // Pieces and turns in stroke order; a kept stretch too short for a column joins the turn.
    let mut parts: Vec<Part> = Vec::new();
    for (is_cut, run) in &runs {
        let part = match (*is_cut, piece(run)) {
            (false, Some(col)) => Part::Column(col),
            _ => Part::Turn(vec![stretch(run)]),
        };
        match (parts.last_mut(), part) {
            (Some(Part::Turn(polys)), Part::Turn(more)) => polys.extend(more),
            (_, part) => parts.push(part),
        }
    }
    // A closed stroke is sewn from its first piece round to the turn before it.
    if s.closed
        && let Some(i) = parts.iter().position(|q| matches!(q, Part::Column(_)))
    {
        parts.rotate_left(i);
    }
    Some((whole, Some(parts)))
}

/// Even-odd scanline fill of polygons (working coordinates) into a local coverage grid.
fn rasterize(polys: &[Vec<(f64, f64)>], mask: &LocalMask, covered: &mut [u8]) {
    let (x0, y0) = (mask.x0 as f64, mask.y0 as f64);
    let (mut ymin, mut ymax) = (f64::INFINITY, f64::NEG_INFINITY);
    for p in polys.iter().flatten() {
        ymin = ymin.min(p.1 - y0);
        ymax = ymax.max(p.1 - y0);
    }
    if !ymin.is_finite() {
        return;
    }
    let ys = (ymin.floor().max(0.0)) as usize;
    let ye = (ymax.ceil().max(0.0) as usize).min(mask.h);
    let mut xs: Vec<f64> = Vec::new();
    for y in ys..ye {
        let fy = y as f64 + 0.5;
        xs.clear();
        for poly in polys {
            let n = poly.len();
            for i in 0..n {
                let (a, b) = (poly[i], poly[(i + 1) % n]);
                let (ay, by) = (a.1 - y0, b.1 - y0);
                if (ay > fy) != (by > fy) {
                    xs.push(a.0 - x0 + (fy - ay) / (by - ay) * (b.0 - a.0));
                }
            }
        }
        xs.sort_by(f64::total_cmp);
        for pair in xs.chunks(2) {
            if pair.len() < 2 {
                continue;
            }
            let xa = (pair[0] - 0.5).ceil().max(0.0) as usize;
            let xb = ((pair[1] - 0.5).floor() + 1.0).max(0.0) as usize;
            for x in xa..xb.min(mask.w) {
                covered[y * mask.w + x] = 1;
            }
        }
    }
}

/// Two-pass chamfer distance (px) from `src` pixels, limited to `allowed` pixels.
fn chamfer(src: &[bool], allowed: &[bool], w: usize, h: usize) -> Vec<f32> {
    const D: f32 = std::f32::consts::SQRT_2;
    let mut d: Vec<f32> = src.iter().map(|&s| if s { 0.0 } else { f32::INFINITY }).collect();
    for _ in 0..2 {
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                if !allowed[i] || d[i] == 0.0 {
                    continue;
                }
                let mut v = d[i];
                if x > 0 {
                    v = v.min(d[i - 1] + 1.0);
                }
                if y > 0 {
                    v = v.min(d[i - w] + 1.0);
                    if x > 0 {
                        v = v.min(d[i - w - 1] + D);
                    }
                    if x + 1 < w {
                        v = v.min(d[i - w + 1] + D);
                    }
                }
                d[i] = v;
            }
        }
        for y in (0..h).rev() {
            for x in (0..w).rev() {
                let i = y * w + x;
                if !allowed[i] || d[i] == 0.0 {
                    continue;
                }
                let mut v = d[i];
                if x + 1 < w {
                    v = v.min(d[i + 1] + 1.0);
                }
                if y + 1 < h {
                    v = v.min(d[i + w] + 1.0);
                    if x + 1 < w {
                        v = v.min(d[i + w + 1] + D);
                    }
                    if x > 0 {
                        v = v.min(d[i + w - 1] + D);
                    }
                }
                d[i] = v;
            }
        }
    }
    d
}

/// Region parts not covered by the columns (ignoring slivers along the rails), each grown
/// `overlap_px` under the columns.
fn leftovers(mask: &LocalMask, columns: &[ColumnGeom], p: &ColumnParams) -> (Vec<LocalMask>, usize, usize) {
    let (w, h) = (mask.w, mask.h);
    let mut count = vec![0u8; w * h];
    let mut one = vec![0u8; w * h];
    for c in columns {
        let polys: Vec<Vec<(f64, f64)>> = if c.closed {
            vec![c.a.clone(), c.b.clone()]
        } else {
            vec![c.a.iter().copied().chain(c.b.iter().rev().copied()).collect()]
        };
        one.iter_mut().for_each(|v| *v = 0);
        rasterize(&polys, mask, &mut one);
        for (n, o) in count.iter_mut().zip(&one) {
            *n = n.saturating_add(*o);
        }
    }
    let covered: Vec<bool> = count.iter().map(|&n| n > 0).collect();
    let multi = (0..w * h).filter(|&i| mask.data[i] && count[i] >= 2).count();
    let all = vec![true; w * h];
    let d_cov = chamfer(&covered, &all, w, h);
    // Uncovered core (more than 1 px from any column; thinner slivers are rasterisation
    // noise along the rails). All of it is filled: the line art must be covered. The core is
    // grown under the columns, and pieces whose grown masks touch become one fill.
    let core: Vec<bool> = (0..w * h).map(|i| mask.data[i] && !covered[i] && d_cov[i] > 1.0).collect();
    let d = chamfer(&core, &mask.data, w, h);
    let grow = 1.5 + p.overlap_px as f32;
    let grown: Vec<bool> = (0..w * h).map(|i| mask.data[i] && d[i] <= grow).collect();
    let mut seen = vec![false; w * h];
    let mut out = Vec::new();
    let mut uncovered = 0;
    for start in 0..w * h {
        if !grown[start] || seen[start] {
            continue;
        }
        let mut comp = vec![start];
        seen[start] = true;
        let mut k = 0;
        while k < comp.len() {
            let i = comp[k];
            k += 1;
            let (x, y) = (i % w, i / w);
            let mut push = |j: usize| {
                if grown[j] && !seen[j] {
                    seen[j] = true;
                    comp.push(j);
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
        let core_px = comp.iter().filter(|&&i| core[i]).count();
        if (core_px as f64) < p.leftover_min_px {
            continue;
        }
        uncovered += core_px;
        let mut data = vec![false; w * h];
        for &i in &comp {
            data[i] = true;
        }
        out.push(LocalMask { x0: mask.x0, y0: mask.y0, w, h, data });
    }
    (out, uncovered, multi)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quantize::BG;
    use crate::segment::segment;

    fn params() -> ColumnParams {
        ColumnParams {
            step_px: 2.0,
            rung_spacing_px: 10.0,
            max_half_px: 40.0,
            min_len_px: 6.0,
            leftover_min_px: 30.0,
            overlap_px: 2.0,
            wide_tight_px: f64::INFINITY,
        }
    }

    fn seg_of(w: usize, h: usize, f: impl Fn(f64, f64) -> bool) -> crate::segment::Segmentation {
        let mut l = vec![BG; w * h];
        for y in 0..h {
            for x in 0..w {
                if f(x as f64 + 0.5, y as f64 + 0.5) {
                    l[y * w + x] = 0;
                }
            }
        }
        segment(&l, w, h)
    }

    #[test]
    fn tight_rings_fan_and_gentle_arcs_do_not() {
        let arc = |r: f64, a1: f64| -> Vec<(f64, f64)> {
            (0..=200).map(|k| a1 * k as f64 / 200.0).map(|a| (r * a.cos(), r * a.sin())).collect()
        };
        let mut ring = arc(10.0, std::f64::consts::TAU);
        ring.pop();
        // Half width 5 on radius 10: compression 0.5 everywhere.
        assert!(line_fan_fraction(&ring, true, 5.0) > 0.9);
        // Radius 100: compression 0.05.
        assert_eq!(line_fan_fraction(&arc(100.0, 1.5), false, 5.0), 0.0);
        // Straight line.
        let line: Vec<(f64, f64)> = (0..50).map(|k| (k as f64, 0.0)).collect();
        assert_eq!(line_fan_fraction(&line, false, 5.0), 0.0);
    }

    #[test]
    fn tapered_horn_becomes_one_column_with_varying_width() {
        // A curved horn: centre on an arc, width tapering from 24 px to 0.
        let s = seg_of(260, 200, |x, y| {
            let (cx, cy, r) = (130.0, 190.0, 150.0);
            let d = (x - cx).hypot(y - cy);
            let ang = (y - cy).atan2(x - cx); // -pi..0 on the upper half
            if !(-2.6..=-0.55).contains(&ang) {
                return false;
            }
            let t = (ang + 2.6) / 2.05; // 0 at the base, 1 at the tip
            (d - r).abs() <= 12.0 * (1.0 - t)
        });
        let rid = s.regions.iter().position(|r| !r.is_bg()).unwrap() as u32;
        let la = decompose(&s, rid, &params()).expect("columns");
        assert_eq!(la.columns.len(), 1, "{:?}", la.columns.len());
        let c = &la.columns[0];
        let widths: Vec<f64> = c.a.iter().zip(&c.b).map(|(a, b)| dist(*a, *b)).collect();
        let max = widths.iter().copied().fold(0.0, f64::max);
        let min = widths.iter().copied().fold(f64::INFINITY, f64::min);
        assert!(max > 18.0 && max < 28.0, "max width {max}");
        assert!(min < 4.0, "tapered tip, min width {min}");
        assert!(!c.rungs.is_empty());
        let left: usize = la.leftovers.iter().map(|l| l.data.iter().filter(|&&b| b).count()).sum();
        let area = s.regions[rid as usize].area as usize;
        assert!(left * 20 < area, "the horn is (nearly) fully covered: {left} of {area} px left");
    }

    #[test]
    fn ring_with_two_horns_gives_separate_columns() {
        let s = seg_of(300, 300, |x, y| {
            let d = (x - 150.0).hypot(y - 170.0);
            let ring = (100.0..=114.0).contains(&d);
            let horn = |bx: f64| {
                let (hx, hy) = (x - bx, y - 60.0);
                // Vertical horns rising from the ring top, 12 px wide.
                hx.abs() <= 6.0 && (-50.0..=6.0).contains(&hy)
            };
            ring || horn(110.0) || horn(190.0)
        });
        let rid = s.regions.iter().position(|r| !r.is_bg()).unwrap() as u32;
        let la = decompose(&s, rid, &params()).expect("columns");
        let closed = la.columns.iter().filter(|c| c.closed).count();
        assert_eq!(closed, 1, "the ring is one closed column");
        assert_eq!(la.columns.len(), 3, "ring + two horns");
    }
}
