//! Glasses of the Portrait style. The person-segmentation model marks frames as "others" only in
//! fragments (a frame is 1–2 of its 256 pixels wide), so they are found again in the photo, at
//! up to its full resolution, around each face ([`Crop`]):
//!
//! 1. **Ridges**: dark thin lines of the lightness at a few scales (scale-normalised Hessian,
//!    both sides lighter so a step edge does not count), with their direction and width.
//! 2. **Rims**: two lens rims as superellipses (ellipse to rounded rectangle) mirrored about a
//!    centre line near the face's, so a faint side is completed from the strong one; searched
//!    coarsely over the eye band, then refined. A rim is supported where a ridge runs along it.
//! 3. **Bridge and temple arms**: the best-supported bridge between the rims' inner sides, and
//!    an arm from each rim's outer side to the face's edge (an arm found on one side only is
//!    mirrored to the other).
//! 4. **Confidence**: both rims, every side of the stronger rim and the bridge must be supported,
//!    else there are no glasses.

use super::blur;
use crate::color::Lab;
use crate::lines::LinePiece;
use std::f64::consts::{PI, TAU};

/// The photo around a face is reduced towards this face width (pixels): a thin wire frame stays
/// about 2 px wide.
// Used only where the model runs; the unit tests build this module without it.
#[cfg_attr(not(feature = "portrait-model"), allow(dead_code))]
pub(crate) const FACE_PX: f64 = 200.0;
/// Faces narrower than this in the photo (pixels) are too small to find glasses on.
pub(crate) const MIN_FACE_PX: f64 = 60.0;
/// Ridge scales (Gaussian σ, crop pixels): a dark line of width w answers best at σ = w / 2.
const SCALES: [f32; 6] = [0.8, 1.2, 1.8, 2.7, 4.0, 6.0];
/// ... up to this share of the face width (the thickest frames).
const MAX_SIGMA_SHARE: f64 = 0.03;
/// σ²·λ of a dark bar of contrast 1 at its best scale (2·φ(1)), and its centre's darkness
/// against the blurred lightness 2σ to either side: both turn the responses into ΔL*.
const RIDGE_GAIN: f32 = 0.484;
const SIDE_GAIN: f32 = 0.52;
/// A point on a ridge of at least this contrast (ΔL*) running along the curve supports it.
const SUPPORT_DL: f32 = 8.0;
/// Ridge contrast that counts fully in the fit (darker lines, eyebrows, count no more).
const FULL_DL: f32 = 20.0;
/// Lens centres from the centre line, lens half-width (larger than an eye: an eye alone is no
/// rim) and the smallest gap between the lenses, as shares of the face width.
const LENS_D: (f64, f64) = (0.16, 0.33);
const LENS_A: (f64, f64) = (0.14, 0.30);
const LENS_GAP: f64 = 0.04;
/// Lens height over width, and superellipse exponents (ellipse to rounded rectangle).
const LENS_ASPECT: [f64; 5] = [0.45, 0.6, 0.75, 0.9, 1.0];
const LENS_N: [f64; 3] = [2.0, 3.0, 5.0];
/// The glasses' centre line lies within this share of the face width of the face's own.
const CENTRE_SLACK: f64 = 0.05;
/// Coarse search grid: about this many cells across the face.
const COARSE_CELLS: f64 = 64.0;
/// Candidates of the coarse search refined at full resolution.
const REFINE: usize = 6;
/// Samples per rim (coarse search, refinement).
const COARSE_SAMPLES: usize = 32;
const RIM_SAMPLES: usize = 96;
/// Credible glasses: the stronger rim has this share of its samples supported, each quarter of
/// it [`QUARTER_MIN`]; the weaker rim [`WEAK_RIM`]; the bridge [`BRIDGE_MIN`]. Where the model saw
/// no fragment of a frame, every share must be [`UNHINTED_MARGIN`] higher.
const STRONG_RIM: f64 = 0.6;
const QUARTER_MIN: f64 = 0.3;
const WEAK_RIM: f64 = 0.35;
const BRIDGE_MIN: f64 = 0.4;
const UNHINTED_MARGIN: f64 = 0.15;
/// Temple arms: supported share, and shortest / longest (face width).
const ARM_MIN: f64 = 0.5;
const ARM_LEN: (f64, f64) = (0.03, 0.25);
/// Frames at least this share of the face width thick are thick (satin), thinner ones wire
/// (measured: wire 0.7–0.9 %, black plastic 1.2–1.3 %).
const THICK_SHARE: f64 = 0.0105;

/// A piece of the photo around a face (CIELAB), and where it lies in the working image.
pub(crate) struct Crop {
    pub w: usize,
    pub h: usize,
    pub lab: Vec<Lab>,
    /// Working-image position of the crop's top-left corner, and working pixels per crop pixel.
    pub origin: (f64, f64),
    pub step: (f64, f64),
}

impl Crop {
    pub fn to_work(&self, p: (f64, f64)) -> (f64, f64) {
        (self.origin.0 + p.0 * self.step.0, self.origin.1 + p.1 * self.step.1)
    }
}

/// Where to look on a crop: per crop pixel the head with what lies on it (an arm may run there)
/// and the head itself, face skin or hair (an arm ends there), the face's centre line and width,
/// the rows the lens centres may lie on (crop pixels), and whether the model saw fragments of a
/// frame there.
pub(crate) struct Face<'a> {
    pub mask: &'a [bool],
    pub head: &'a [bool],
    pub centre_x: f64,
    pub width: f64,
    pub band: (f64, f64),
    pub hinted: bool,
}

/// Glasses found on a crop (crop pixels).
pub(crate) struct Found {
    /// Rims (closed), bridge and temple arms (open); `width_px` is the frame width.
    pub pieces: Vec<LinePiece>,
    pub thick: bool,
    pub color: Lab,
    /// Lens width and height (on the rims' centre lines).
    pub lens_px: (f64, f64),
}

/// Dark thin lines: contrast (ΔL*), unit normal and best scale per pixel.
struct Ridges {
    w: usize,
    h: usize,
    c: Vec<f32>,
    n: Vec<(f32, f32)>,
    sigma: Vec<f32>,
}

fn ridges(l: &[f32], w: usize, h: usize, max_sigma: f32) -> Ridges {
    let mut r = Ridges { w, h, c: vec![0.0; w * h], n: vec![(1.0, 0.0); w * h], sigma: vec![0.0; w * h] };
    if w < 3 || h < 3 {
        return r;
    }
    for &s in SCALES.iter().filter(|&&s| s <= max_sigma.max(SCALES[0])) {
        let b = blur(l, w, h, s);
        let at = |x: f32, y: f32| -> f32 {
            let (x, y) = (x.clamp(0.0, (w - 1) as f32), y.clamp(0.0, (h - 1) as f32));
            let (x0, y0) = (x.floor() as usize, y.floor() as usize);
            let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
            let (fx, fy) = (x - x0 as f32, y - y0 as f32);
            let top = b[y0 * w + x0] * (1.0 - fx) + b[y0 * w + x1] * fx;
            let bottom = b[y1 * w + x0] * (1.0 - fx) + b[y1 * w + x1] * fx;
            top * (1.0 - fy) + bottom * fy
        };
        for y in 1..h - 1 {
            for x in 1..w - 1 {
                let i = y * w + x;
                let lxx = b[i - 1] - 2.0 * b[i] + b[i + 1];
                let lyy = b[i - w] - 2.0 * b[i] + b[i + w];
                let lxy = (b[i + w + 1] - b[i + w - 1] - b[i - w + 1] + b[i - w - 1]) / 4.0;
                let (t, d) = (0.5 * (lxx + lyy), (0.5 * (lxx - lyy)).hypot(lxy));
                let (l1, l2) = (t + d, t - d);
                // Lighter on both sides across the line (λ1 > 0); a dark spot (λ2 > 0 too) counts less.
                let hess = s * s * (l1 - 0.5 * l2.max(0.0)) / RIDGE_GAIN;
                if hess <= r.c[i] {
                    continue;
                }
                let a = 0.5 * (2.0 * lxy).atan2(lxx - lyy);
                let (nx, ny) = (a.cos(), a.sin());
                let (xf, yf) = (x as f32, y as f32);
                let side = at(xf + 2.0 * s * nx, yf + 2.0 * s * ny)
                    .min(at(xf - 2.0 * s * nx, yf - 2.0 * s * ny))
                    - b[i];
                let c = hess.min(side / SIDE_GAIN);
                if c > r.c[i] {
                    (r.c[i], r.n[i], r.sigma[i]) = (c, (nx, ny), s);
                }
            }
        }
    }
    r
}

/// Best contrast of a ridge running along a curve at `p` (unit normal `nrm`) within `tol`
/// pixels across it, and that pixel.
fn support(r: &Ridges, p: (f64, f64), nrm: (f64, f64), tol: i32) -> (f32, Option<usize>) {
    let mut best = (0.0, None);
    for o in -tol..=tol {
        let (x, y) = ((p.0 + o as f64 * nrm.0).round(), (p.1 + o as f64 * nrm.1).round());
        if x < 0.0 || y < 0.0 || x >= r.w as f64 || y >= r.h as f64 {
            continue;
        }
        let i = y as usize * r.w + x as usize;
        let cos = r.n[i].0 * nrm.0 as f32 + r.n[i].1 * nrm.1 as f32;
        let g = r.c[i] * cos * cos;
        if g > best.0 {
            best = (g, Some(i));
        }
    }
    best
}

/// Two lens rims mirrored about a centre line through `(mx, cy)` at `roll` (radians): centres
/// `d` from it, half-width `a`, half-height `b`, superellipse exponent `n`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Pair {
    mx: f64,
    cy: f64,
    roll: f64,
    d: f64,
    a: f64,
    b: f64,
    n: f64,
}

/// A sample of a curve: point, unit normal and (rims) quarter: 0 outer, 1 inner, 2 top, 3 bottom.
type Sample = ((f64, f64), (f64, f64), usize);
/// A temple arm: its ends, supported share, and the rim height and angle it starts at.
type Arm = ([(f64, f64); 2], f64, f64, f64);

impl Pair {
    /// Local frame (x along the lenses, y down) to crop pixels.
    fn place(&self, p: (f64, f64)) -> (f64, f64) {
        let (c, s) = (self.roll.cos(), self.roll.sin());
        (self.mx + c * p.0 - s * p.1, self.cy + s * p.0 + c * p.1)
    }
    fn turn(&self, v: (f64, f64)) -> (f64, f64) {
        let (c, s) = (self.roll.cos(), self.roll.sin());
        (c * v.0 - s * v.1, s * v.0 + c * v.1)
    }
    /// Point of the right rim's outline (rim-local, centre at the origin) at height `v` on the
    /// side `sign` (+1 outer, −1 inner).
    fn side_point(&self, v: f64, sign: f64) -> f64 {
        sign * self.a * (1.0 - (v / self.b).abs().min(1.0).powf(self.n)).max(0.0).powf(1.0 / self.n)
    }
    /// `k` samples evenly spaced along the rim on `side` (−1 left, +1 right).
    fn rim(&self, side: f64, k: usize) -> Vec<Sample> {
        let m = 8 * k;
        let e = 2.0 / self.n;
        let dense: Vec<Sample> = (0..m)
            .map(|j| {
                let t = TAU * j as f64 / m as f64;
                let (ct, st) = (t.cos(), t.sin());
                let (u, v) =
                    (self.a * ct.signum() * ct.abs().powf(e), self.b * st.signum() * st.abs().powf(e));
                let gu = (u / self.a).abs().powf(self.n - 1.0) * u.signum() / self.a;
                let gv = (v / self.b).abs().powf(self.n - 1.0) * v.signum() / self.b;
                let g = gu.hypot(gv).max(1e-12);
                let quarter =
                    if gu.abs() >= gv.abs() { usize::from(gu < 0.0) } else { 2 + usize::from(gv > 0.0) };
                let p = self.place((side * (self.d + u), v));
                (p, self.turn((side * gu / g, gv / g)), quarter)
            })
            .collect();
        even(&dense, k, true)
    }
}

/// `k` samples evenly spaced by length along a dense polyline.
fn even(dense: &[Sample], k: usize, closed: bool) -> Vec<Sample> {
    let n = dense.len();
    let segs = if closed { n } else { n - 1 };
    let len = |j: usize| {
        let (a, b) = (dense[j].0, dense[(j + 1) % n].0);
        (b.0 - a.0).hypot(b.1 - a.1)
    };
    let total: f64 = (0..segs).map(len).sum();
    let steps = if closed { k } else { k.max(2) - 1 };
    let mut out = Vec::with_capacity(k);
    let (mut j, mut acc) = (0, 0.0);
    for q in 0..k {
        let target = total * q as f64 / steps as f64;
        while j + 1 < segs && acc + len(j) < target {
            acc += len(j);
            j += 1;
        }
        out.push(dense[if target - acc > 0.5 * len(j) { (j + 1) % n } else { j }]);
    }
    out
}

/// Supported share and score (mean contrast, saturated at [`FULL_DL`]) of curve samples, the
/// supported share per quarter, and the supporting pixels.
struct Fit {
    score: f64,
    covered: f64,
    quarters: [f64; 4],
    pixels: Vec<usize>,
}

fn fit(r: &Ridges, samples: &[Sample], tol: i32) -> Fit {
    let (mut score, mut hit, mut q_hit, mut q_all) = (0.0, 0usize, [0usize; 4], [0usize; 4]);
    let mut pixels = Vec::new();
    for &(p, nrm, q) in samples {
        let (g, i) = support(r, p, nrm, tol);
        score += (g / FULL_DL).min(1.0) as f64;
        q_all[q] += 1;
        if g >= SUPPORT_DL {
            hit += 1;
            q_hit[q] += 1;
            pixels.extend(i);
        }
    }
    let n = samples.len().max(1) as f64;
    Fit {
        score: score / n,
        covered: hit as f64 / n,
        quarters: std::array::from_fn(
            |q| if q_all[q] == 0 { 1.0 } else { q_hit[q] as f64 / q_all[q] as f64 },
        ),
        pixels,
    }
}

/// The ridges pooled into coarse cells: per cell the strongest contrast along each of 8 normal
/// directions.
struct Pooled {
    w: usize,
    h: usize,
    m: Vec<[f32; 8]>,
}

fn pool(r: &Ridges, cell: usize) -> Pooled {
    let (w, h) = (r.w.div_ceil(cell), r.h.div_ceil(cell));
    let mut m = vec![[0f32; 8]; w * h];
    for y in 0..r.h {
        for x in 0..r.w {
            let i = y * r.w + x;
            if r.c[i] < 0.5 * SUPPORT_DL {
                continue;
            }
            let a = r.n[i].1.atan2(r.n[i].0);
            let o = &mut m[(y / cell) * w + x / cell];
            for (k, v) in o.iter_mut().enumerate() {
                let cos = (a - k as f32 * std::f32::consts::PI / 8.0).cos();
                *v = v.max(r.c[i] * cos * cos);
            }
        }
    }
    Pooled { w, h, m }
}

fn bin(nrm: (f64, f64)) -> usize {
    ((nrm.1.atan2(nrm.0).rem_euclid(PI) / (PI / 8.0)).round() as usize) % 8
}

/// The glasses on a crop, or `None` when no credible pair of rims is there.
pub(crate) fn detect(crop: &Crop, face: &Face) -> Option<Found> {
    let (w, h, fw) = (crop.w, crop.h, face.width);
    if fw < 0.5 * MIN_FACE_PX || w < 8 || h < 8 {
        return None;
    }
    let l: Vec<f32> = crop.lab.iter().map(|c| c.l).collect();
    let r = ridges(&l, w, h, (MAX_SIGMA_SHARE * fw) as f32);

    // Coarse search: single-rim scores per shape and centre, then mirrored pairs.
    let cell = ((fw / COARSE_CELLS).round() as usize).max(1);
    let pooled = pool(&r, cell);
    let cf = fw / cell as f64;
    let mx0 = face.centre_x / cell as f64;
    let (cy0, cy1) =
        ((face.band.0 / cell as f64).floor() as isize, (face.band.1 / cell as f64).ceil() as isize);
    let slack = (CENTRE_SLACK * cf).ceil() as isize;
    let (d0, d1) = ((LENS_D.0 * cf).floor() as isize, (LENS_D.1 * cf).ceil() as isize);
    let (a0, a1) = ((LENS_A.0 * cf).floor() as isize, (LENS_A.1 * cf).ceil() as isize);
    let gap = (0.5 * LENS_GAP * cf).ceil() as isize;
    let x_lo = mx0.round() as isize - d1 - slack;
    let x_hi = mx0.round() as isize + d1 + slack;
    let cols = (x_hi - x_lo + 1).max(1) as usize;
    let rows = (cy1 - cy0 + 1).max(1) as usize;
    let mut best: Vec<(f64, Pair)> = Vec::new();
    for &n in &LENS_N {
        for &aspect in &LENS_ASPECT {
            for a in a0.max(2)..=a1 {
                let shape =
                    Pair { mx: 0.0, cy: 0.0, roll: 0.0, d: 0.0, a: a as f64, b: aspect * a as f64, n };
                let samples: Vec<(isize, isize, usize)> = shape
                    .rim(1.0, COARSE_SAMPLES)
                    .iter()
                    .map(|&(p, nrm, _)| (p.0.round() as isize, p.1.round() as isize, bin(nrm)))
                    .collect();
                // Score of a rim centred at (x, y) on side `s` (the left rim mirrored).
                let score = |x: isize, y: isize, s: isize| -> f64 {
                    let mut t = 0f32;
                    for &(dx, dy, b) in &samples {
                        let (xx, yy) = (x + s * dx, y + dy);
                        if xx >= 0 && yy >= 0 && (xx as usize) < pooled.w && (yy as usize) < pooled.h {
                            let k = if s < 0 { (8 - b) % 8 } else { b };
                            t += (pooled.m[yy as usize * pooled.w + xx as usize][k] / FULL_DL).min(1.0);
                        }
                    }
                    t as f64 / samples.len() as f64
                };
                let mut map = [vec![0f64; cols * rows], vec![0f64; cols * rows]];
                for (si, s) in [-1isize, 1].into_iter().enumerate() {
                    for row in 0..rows {
                        for col in 0..cols {
                            map[si][row * cols + col] = score(x_lo + col as isize, cy0 + row as isize, s);
                        }
                    }
                }
                let at = |si: usize, x: isize, y: isize| -> f64 {
                    let (col, row) = (x - x_lo, y - cy0);
                    if col < 0 || row < 0 || col as usize >= cols || row as usize >= rows {
                        return 0.0;
                    }
                    map[si][row as usize * cols + col as usize]
                };
                for mx in (mx0.round() as isize - slack)..=(mx0.round() as isize + slack) {
                    for d in d0.max(a + gap)..=d1 {
                        for cy in cy0..=cy1 {
                            for tilt in -2isize..=2 {
                                let total = at(0, mx - d, cy - tilt) + at(1, mx + d, cy + tilt);
                                if best.len() >= 4 * REFINE && total <= best[best.len() - 1].0 {
                                    continue;
                                }
                                let c = cell as f64;
                                let pair = Pair {
                                    mx: (mx as f64 + 0.5) * c,
                                    cy: (cy as f64 + 0.5) * c,
                                    roll: (tilt as f64 / d as f64).atan(),
                                    d: d as f64 * c,
                                    a: a as f64 * c,
                                    b: aspect * a as f64 * c,
                                    n,
                                };
                                let k = best.partition_point(|e| e.0 >= total);
                                best.insert(k, (total, pair));
                                best.truncate(4 * REFINE);
                            }
                        }
                    }
                }
            }
        }
    }
    // Distinct candidates, refined at full resolution.
    let mut picked: Vec<Pair> = Vec::new();
    for (_, p) in &best {
        let close = |q: &Pair| {
            (p.mx - q.mx).abs() + (p.cy - q.cy).abs() + (p.d - q.d).abs() + (p.a - q.a).abs() < 0.08 * fw
        };
        if picked.len() < REFINE && !picked.iter().any(close) {
            picked.push(*p);
        }
    }
    let tol = 1;
    let pair_score = |p: &Pair| {
        if p.a < LENS_A.0 * fw * 0.9 || p.d - p.a < 0.5 * LENS_GAP * fw || p.b < 2.0 || p.n < 1.6 || p.n > 8.0
        {
            return f64::MIN;
        }
        fit(&r, &p.rim(-1.0, RIM_SAMPLES), tol).score + fit(&r, &p.rim(1.0, RIM_SAMPLES), tol).score
    };
    let refined =
        picked.into_iter().map(|p| refine(p, fw, &pair_score)).max_by(|x, y| x.0.total_cmp(&y.0))?;
    let p = refined.1;

    // Confidence.
    let left = fit(&r, &p.rim(-1.0, RIM_SAMPLES), tol);
    let right = fit(&r, &p.rim(1.0, RIM_SAMPLES), tol);
    let (strong, weak) = if left.covered >= right.covered { (&left, &right) } else { (&right, &left) };
    let (bridge, bridge_fit) = bridge(&r, &p, fw);
    let m = if face.hinted { 0.0 } else { UNHINTED_MARGIN };
    if strong.covered < STRONG_RIM + m
        || strong.quarters.iter().any(|&q| q < QUARTER_MIN + m)
        || weak.covered < WEAK_RIM + m
        || bridge_fit < BRIDGE_MIN + m
    {
        return None;
    }

    // Frame width and colour from the supporting pixels.
    let px: Vec<usize> = left.pixels.iter().chain(&right.pixels).copied().collect();
    let mut widths: Vec<f32> = px.iter().map(|&i| line_width(&r, &l, i)).collect();
    let width = super::pct(&mut widths, 0.5) as f64;
    let mut ls: Vec<f32> = px.iter().map(|&i| crop.lab[i].l).collect();
    let mut as_: Vec<f32> = px.iter().map(|&i| crop.lab[i].a).collect();
    let mut bs: Vec<f32> = px.iter().map(|&i| crop.lab[i].b).collect();
    let color = Lab::new(super::pct(&mut ls, 0.25), super::pct(&mut as_, 0.5), super::pct(&mut bs, 0.5));

    let piece = |pts: Vec<(f64, f64)>, closed: bool| LinePiece { pts, closed, width_px: width };
    let mut pieces = vec![
        piece(p.rim(-1.0, RIM_SAMPLES).iter().map(|s| s.0).collect(), true),
        piece(p.rim(1.0, RIM_SAMPLES).iter().map(|s| s.0).collect(), true),
        piece(bridge, false),
    ];
    pieces.extend(arms(&r, &p, face).into_iter().map(|a| piece(a.to_vec(), false)));
    Some(Found { pieces, thick: width >= THICK_SHARE * fw, color, lens_px: (2.0 * p.a, 2.0 * p.b) })
}

/// Width (pixels) of the dark line through pixel `i`, across it: the run darker than halfway
/// between its centre and the darker of its two sides (4σ away).
fn line_width(r: &Ridges, l: &[f32], i: usize) -> f32 {
    let (x, y, (nx, ny)) = ((i % r.w) as f32, (i / r.w) as f32, r.n[i]);
    let at = |t: f32| {
        let (xx, yy) = ((x + t * nx).round(), (y + t * ny).round());
        let inside = xx >= 0.0 && yy >= 0.0 && (xx as usize) < r.w && (yy as usize) < r.h;
        inside.then(|| l[yy as usize * r.w + xx as usize])
    };
    let reach = (4.0 * r.sigma[i]).max(3.0);
    let (Some(a), Some(b)) = (at(reach), at(-reach)) else { return 2.0 * r.sigma[i] };
    let half = 0.5 * (l[i] + a.min(b));
    let run = |dir: f32| {
        let mut t = 0.5;
        while t < reach && at(dir * t).is_some_and(|v| v <= half) {
            t += 0.5;
        }
        t - 0.25
    };
    run(1.0) + run(-1.0)
}

/// Coordinate descent on every parameter, steps halving down to a tenth of a pixel.
fn refine(mut p: Pair, fw: f64, score: &dyn Fn(&Pair) -> f64) -> (f64, Pair) {
    let mut s = score(&p);
    let mut step = [0.02 * fw, 0.02 * fw, 0.03, 0.02 * fw, 0.02 * fw, 0.02 * fw, 0.5];
    for _ in 0..12 {
        let mut moved = true;
        let mut rounds = 0;
        while moved && rounds < 20 {
            moved = false;
            rounds += 1;
            for (k, &st) in step.iter().enumerate() {
                for dir in [-1.0, 1.0] {
                    let mut q = p;
                    let v = match k {
                        0 => &mut q.mx,
                        1 => &mut q.cy,
                        2 => &mut q.roll,
                        3 => &mut q.d,
                        4 => &mut q.a,
                        5 => &mut q.b,
                        _ => &mut q.n,
                    };
                    *v += dir * st;
                    let t = score(&q);
                    if t > s {
                        (p, s, moved) = (q, t, true);
                    }
                }
            }
        }
        for st in &mut step {
            *st *= 0.5;
        }
        if step[0] < 0.1 {
            break;
        }
    }
    (s, p)
}

/// The bridge: the best-supported line between the rims' inner sides at one height in their
/// upper half, straight or arched; its points and supported share.
fn bridge(r: &Ridges, p: &Pair, fw: f64) -> (Vec<(f64, f64)>, f64) {
    let mut best = (Vec::new(), -1.0);
    for k in 0..=8 {
        let v = -0.9 * p.b * k as f64 / 8.0;
        let x = p.d + p.side_point(v, -1.0);
        for arch in [0.0, 0.03, 0.06] {
            let dense: Vec<Sample> = (0..=32)
                .map(|j| {
                    let t = j as f64 / 32.0;
                    let lift = arch * fw * 4.0 * t * (1.0 - t);
                    // Tangent of the arch: (2x, −lift'); normal across it.
                    let dl = arch * fw * 4.0 * (1.0 - 2.0 * t);
                    let (tx, ty) = (2.0 * x, -dl);
                    let tl = tx.hypot(ty).max(1e-9);
                    (p.place((-x + 2.0 * x * t, v - lift)), p.turn((-ty / tl, tx / tl)), 0)
                })
                .collect();
            let samples = even(&dense, 16, false);
            let f = fit(r, &samples, 1);
            if f.covered > best.1 {
                best = (samples.iter().map(|s| s.0).collect(), f.covered);
            }
        }
    }
    best
}

/// Temple arms: from each rim's outer side (upper half) outwards to the face's edge, the
/// best-supported straight line; one found on a single side only is mirrored to the other.
fn arms(r: &Ridges, p: &Pair, face: &Face) -> Vec<[(f64, f64); 2]> {
    let fw = face.width;
    let on = |m: &[bool], q: (f64, f64)| {
        let (x, y) = (q.0.round(), q.1.round());
        x >= 0.0 && y >= 0.0 && x < r.w as f64 && y < r.h as f64 && m[y as usize * r.w + x as usize]
    };
    // An arm on `side` from rim height `v` at `angle` (radians from straight out, + = down):
    // its end at the head's edge (never over the background) and supported share.
    let arm = |side: f64, v: f64, angle: f64| -> Option<([(f64, f64); 2], f64)> {
        let start = p.place((side * (p.d + p.side_point(v, 1.0)), v));
        let dir = p.turn((side * angle.cos(), angle.sin()));
        let at = |len: f64| (start.0 + len * dir.0, start.1 + len * dir.1);
        let mut len = 0.0;
        while len < ARM_LEN.1 * fw && on(face.mask, at(len + 1.0)) {
            len += 1.0;
        }
        while len > 0.0 && !on(face.head, at(len)) {
            len -= 1.0;
        }
        if len < ARM_LEN.0 * fw {
            return None;
        }
        let end = (start.0 + len * dir.0, start.1 + len * dir.1);
        let nrm = (-dir.1, dir.0);
        let k = ((len / 2.0) as usize).max(3);
        let samples: Vec<Sample> = (1..=k)
            .map(|j| {
                let t = j as f64 / k as f64;
                ((start.0 + t * (end.0 - start.0), start.1 + t * (end.1 - start.1)), nrm, 0)
            })
            .collect();
        Some(([start, end], fit(r, &samples, 1).covered))
    };
    let best = |side: f64| -> Option<Arm> {
        let mut best: Option<Arm> = None;
        for k in 0..=4 {
            let v = -0.75 * p.b * k as f64 / 4.0;
            for j in -5..=5 {
                let angle = (5.0 * j as f64).to_radians();
                if let Some((seg, cov)) = arm(side, v, angle)
                    && best.as_ref().is_none_or(|b| cov > b.1)
                {
                    best = Some((seg, cov, v, angle));
                }
            }
        }
        best
    };
    let (l, rt) = (best(-1.0), best(1.0));
    let found = |b: &Option<Arm>| b.as_ref().is_some_and(|b| b.1 >= ARM_MIN);
    let mut out = Vec::new();
    for (side, own, other) in [(-1.0, &l, &rt), (1.0, &rt, &l)] {
        if found(own) {
            out.push(own.as_ref().map(|b| b.0).unwrap_or_default());
        } else if found(other)
            && let Some(o) = other
            && let Some((seg, _)) = arm(side, o.2, o.3)
        {
            out.push(seg);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A skin-coloured face ellipse on a light wall, optionally with two dark rings, a bridge
    /// and arms (frame `thick` px wide).
    fn face_crop(glasses: Option<f64>) -> (Crop, Vec<bool>) {
        let (w, h) = (260, 300);
        let skin = Lab::new(70.0, 14.0, 18.0);
        let dark = Lab::new(15.0, 1.0, 1.0);
        let mut lab = vec![Lab::new(92.0, 0.0, 0.0); w * h];
        let mut mask = vec![false; w * h];
        let e = |x: f64, y: f64, cx: f64, cy: f64, rx: f64, ry: f64| {
            ((x - cx) / rx).powi(2) + ((y - cy) / ry).powi(2)
        };
        for y in 0..h {
            for x in 0..w {
                let (xf, yf) = (x as f64, y as f64);
                if e(xf, yf, 130.0, 160.0, 100.0, 135.0) <= 1.0 {
                    lab[y * w + x] = skin;
                    mask[y * w + x] = true;
                    // Eyes and brows (no glasses: they alone must not make a rim).
                    if e(xf, yf, 86.0, 140.0, 12.0, 5.0) <= 1.0 || e(xf, yf, 174.0, 140.0, 12.0, 5.0) <= 1.0 {
                        lab[y * w + x] = Lab::new(25.0, 2.0, 2.0);
                    }
                    if e(xf, yf, 86.0, 106.0, 20.0, 4.0) <= 1.0 || e(xf, yf, 174.0, 106.0, 20.0, 4.0) <= 1.0 {
                        lab[y * w + x] = Lab::new(30.0, 6.0, 8.0);
                    }
                }
                if let Some(t) = glasses {
                    let ring = |cx: f64| {
                        let r = (((xf - cx) / 38.0).powi(2) + ((yf - 140.0) / 25.0).powi(2)).sqrt();
                        (r - 1.0).abs() * 31.0 <= 0.5 * t
                    };
                    let bridge = (118.0..142.0).contains(&xf) && (yf - 128.0).abs() <= 0.5 * t;
                    let arm = ((30.0..50.0).contains(&xf) || (210.0..230.0).contains(&xf))
                        && (yf - 130.0).abs() <= 0.5 * t
                        && mask[y * w + x];
                    if ring(86.0) || ring(174.0) || bridge || arm {
                        lab[y * w + x] = dark;
                    }
                }
            }
        }
        (Crop { w, h, lab, origin: (0.0, 0.0), step: (1.0, 1.0) }, mask)
    }

    fn find(glasses: Option<f64>) -> Option<Found> {
        let (crop, mask) = face_crop(glasses);
        let face = Face {
            mask: &mask,
            head: &mask,
            centre_x: 130.0,
            width: 200.0,
            band: (90.0, 200.0),
            hinted: false,
        };
        detect(&crop, &face)
    }

    #[test]
    fn two_rings_and_a_bridge_are_glasses() {
        for (t, thick) in [(1.5, false), (6.0, true)] {
            let g = find(Some(t)).expect("glasses");
            assert_eq!(g.thick, thick, "{t}");
            let rims: Vec<&LinePiece> = g.pieces.iter().filter(|p| p.closed).collect();
            assert_eq!(rims.len(), 2);
            // Each rim lies on its ring: centre and size.
            for (rim, cx) in rims.iter().zip([86.0, 174.0]) {
                let (x0, x1) = rim.pts.iter().fold((f64::MAX, f64::MIN), |a, p| (a.0.min(p.0), a.1.max(p.0)));
                let (y0, y1) = rim.pts.iter().fold((f64::MAX, f64::MIN), |a, p| (a.0.min(p.1), a.1.max(p.1)));
                assert!(
                    ((x0 + x1) / 2.0 - cx).abs() < 3.0 && ((y0 + y1) / 2.0 - 140.0).abs() < 3.0,
                    "{x0} {x1} {y0} {y1}"
                );
                assert!((x1 - x0 - 76.0).abs() < 6.0 && (y1 - y0 - 50.0).abs() < 6.0, "{x0} {x1} {y0} {y1}");
            }
            assert!(g.pieces.iter().filter(|p| !p.closed).count() >= 3, "bridge and both arms");
            assert!(g.color.l < 40.0, "{:?}", g.color);
        }
    }

    #[test]
    fn a_face_without_rings_has_no_glasses() {
        assert!(find(None).is_none());
    }
}
