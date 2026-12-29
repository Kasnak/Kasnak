//! Glasses of the Portrait style. The person-segmentation model marks frames as "others" only in
//! fragments (a frame is 1–2 of its 256 pixels wide), so they are found again in the photo, at
//! up to its full resolution, around each face ([`Crop`]):
//!
//! 1. **Evidence**: frames are dark thin lines of the lightness at a few scales
//!    ([`ridges`]: scale-normalised Hessian, both sides lighter so a step edge does not count);
//!    the dark lenses of sunglasses are steps from dark inside to light outside ([`steps`]).
//! 2. **Rims**: two lens rims as superellipses (ellipse to rounded rectangle) of one height on
//!    one line. Each has its own width and the pair may lie off the face's centre (a turned
//!    head), at a price, so a faint side still follows the strong one on a face seen from the
//!    front; searched coarsely over the eye band, then refined.
//! 3. **Shape**: the superellipse only finds the lenses. Their outline is then pulled onto the
//!    frame in the photo ([`outline`]), the same way on both sides, so a pair of glasses keeps
//!    its own shape (square corners, a flat brow, a drop) and stays symmetric.
//! 4. **Bridge and temple arms**: the best-supported bridge between the rims' inner sides, and
//!    an arm from each rim's outer side towards the ear.
//! 5. **Confidence**: both rims, every side of the stronger rim and the bridge must be supported,
//!    else there are no glasses. Dark lenses must also be darker than the cheeks all over.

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
/// Lens half-width and half-height and the gap between the lenses, as shares of the face width.
const LENS_A: (f64, f64) = (0.09, 0.30);
const LENS_B: (f64, f64) = (0.06, 0.24);
const LENS_GAP: (f64, f64) = (0.03, 0.24);
/// Lens height over width, and superellipse exponents (ellipse to rounded rectangle).
const LENS_ASPECT: (f64, f64) = (0.4, 1.2);
const LENS_N: [f64; 3] = [2.0, 3.0, 5.0];
/// A lens this narrow could be an eye with make-up (shares of the face width): then, and for a
/// pair of unequal rims or one off the face's centre line, both rims need full support.
const EYE_A: f64 = 0.14;
/// The glasses' centre line lies within this share of the face width of the face's own; the
/// price per share beyond [`CENTRE_FREE`], and of unequal lens widths (per ln of their ratio, at
/// most [`RATIO_MAX`]): a head seen from the front has equal lenses about its centre.
const CENTRE_SLACK: f64 = 0.35;
const CENTRE_FREE: f64 = 0.05;
const CENTRE_PRICE: f64 = 0.8;
const RATIO_PRICE: f64 = 0.4;
const RATIO_MAX: f64 = 2.0;
/// Largest height difference of the lens centres (share of the face width; a tilted head).
const TILT: f64 = 0.16;
/// The bridge's weight next to a rim when two candidates are compared.
const BRIDGE_WEIGHT: f64 = 0.5;
/// The lens outline may leave the superellipse by this share of the face width; the price of a
/// pixel's step between two samples, and of leaving it at all (a brow is close to a rim).
const OUTLINE_REACH: f64 = 0.05;
const OUTLINE_STEP: f32 = 0.25;
const OUTLINE_AWAY: f32 = 0.25;
/// ... and the times its shift is smoothed (1-2-1), so eyebrows and shine leave no waves.
const OUTLINE_SMOOTH: usize = 24;
/// Scale (Gaussian σ, share of the face width) of the edges of dark lenses.
const LENS_EDGE: f64 = 0.008;
/// Dark lenses: this much darker (ΔL*) than the cheeks in the median, and [`TINT_ALL`] of the
/// lens darker than the cheeks by half as much (an eye in the shade is dark in its middle only).
const TINT_DL: f32 = 14.0;
const TINT_ALL: f64 = 0.8;
/// Coarse search grid: about this many cells across the face.
const COARSE_CELLS: f64 = 50.0;
/// Candidates of the coarse search refined at full resolution.
const REFINE: usize = 12;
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
/// ... the bridge of an unusual pair (small, unequal or off the centre): eyes with make-up have
/// strong rims all round but only half a bridge between them (measured 0.56, real frames 1.0).
const BRIDGE_UNUSUAL: f64 = 0.75;
/// Dark lenses show no dark bridge when the frame is light; every quarter of both must show.
const LENS_MIN: f64 = 0.75;
const LENS_QUARTER: f64 = 0.5;
const UNHINTED_MARGIN: f64 = 0.15;
/// Temple arms: supported share, and shortest / longest (face width).
const ARM_MIN: f64 = 0.5;
const ARM_LEN: (f64, f64) = (0.03, 0.5);
/// ... and largest angle to the lenses' line (degrees), with the support a degree costs.
const ARM_DEG: i32 = 15;
const ARM_PRICE: f64 = 0.02;
/// Length (face widths) of an arm that is hard to see (light metal, or hair over it).
const ARM_UNSEEN: f64 = 0.15;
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
    /// Width of the narrower lens, and the lens height (on the rims' centre lines).
    pub lens_px: (f64, f64),
    /// Colour of dark lenses (sunglasses).
    pub tint: Option<Lab>,
}

/// Evidence per pixel: contrast (ΔL*), unit normal and scale. Dark thin lines have no side
/// (`signed` false); a step's normal points to its light side.
struct Ridges {
    w: usize,
    h: usize,
    c: Vec<f32>,
    n: Vec<(f32, f32)>,
    sigma: Vec<f32>,
    signed: bool,
}

/// Steps from dark to light at one scale (the edge of a dark lens).
fn steps(l: &[f32], w: usize, h: usize, sigma: f32) -> Ridges {
    let b = blur(l, w, h, sigma);
    let mut r = Ridges {
        w,
        h,
        c: vec![0.0; w * h],
        n: vec![(1.0, 0.0); w * h],
        sigma: vec![sigma; w * h],
        signed: true,
    };
    for y in 1..h.max(1) - 1 {
        for x in 1..w.max(1) - 1 {
            let i = y * w + x;
            let (gx, gy) = (0.5 * (b[i + 1] - b[i - 1]), 0.5 * (b[i + w] - b[i - w]));
            let g = gx.hypot(gy);
            if g > 1e-6 {
                // A blurred step of height H has the slope H / (σ·√2π).
                (r.c[i], r.n[i]) = (g * sigma * (std::f32::consts::TAU).sqrt(), (gx / g, gy / g));
            }
        }
    }
    r
}

fn ridges(l: &[f32], w: usize, h: usize, max_sigma: f32) -> Ridges {
    let mut r = Ridges {
        w,
        h,
        c: vec![0.0; w * h],
        n: vec![(1.0, 0.0); w * h],
        sigma: vec![0.0; w * h],
        signed: false,
    };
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

impl Ridges {
    /// How well the evidence at pixel `i` runs along a curve with the outward normal `nrm`
    /// (0–1): cos² of the angle, nothing for a step whose light side is inside.
    fn along(&self, i: usize, nrm: (f64, f64)) -> f32 {
        let cos = self.n[i].0 * nrm.0 as f32 + self.n[i].1 * nrm.1 as f32;
        if self.signed && cos < 0.0 { 0.0 } else { cos * cos }
    }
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
        let g = r.c[i] * r.along(i, nrm);
        if g > best.0 {
            best = (g, Some(i));
        }
    }
    best
}

/// Two lens rims on one line through `(mx, cy)` at `roll` (radians): their inner sides `gap`
/// from it, half-widths `a` (left, right), half-height `b`, superellipse exponent `n`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Pair {
    mx: f64,
    cy: f64,
    roll: f64,
    gap: f64,
    a: [f64; 2],
    b: f64,
    n: f64,
}

/// A sample of a curve: point, unit normal and (rims) quarter: 0 outer, 1 inner, 2 top, 3 bottom.
type Sample = ((f64, f64), (f64, f64), usize);
/// A temple arm: its ends, supported share, and the rim height and angle it starts at.
type Arm = ([(f64, f64); 2], f64, f64, f64);

/// What a pair around `mx` costs for being off the face's centre.
fn off_centre(mx: f64, face: &Face) -> f64 {
    CENTRE_PRICE * ((mx - face.centre_x).abs() / face.width - CENTRE_FREE).max(0.0)
}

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
    fn half_width(&self, side: f64) -> f64 {
        self.a[usize::from(side > 0.0)]
    }
    /// Distance of the lens centre on `side` (−1 left, +1 right) from the centre line.
    fn centre(&self, side: f64) -> f64 {
        self.gap + self.half_width(side)
    }
    /// Ratio of the wider to the narrower lens.
    fn ratio(&self) -> f64 {
        self.a[0].max(self.a[1]) / self.a[0].min(self.a[1]).max(1e-9)
    }
    /// What an unlikely pair costs: unequal lenses, off the face's centre.
    fn price(&self, face: &Face) -> f64 {
        RATIO_PRICE * self.ratio().ln() + off_centre(self.mx, face)
    }
    /// `k` samples evenly spaced along the rim on `side` (−1 left, +1 right).
    fn rim(&self, side: f64, k: usize) -> Vec<Sample> {
        self.rim_local(side, k).iter().map(|&(p, n, q)| (self.place(p), self.turn(n), q)).collect()
    }
    /// [`Self::rim`] in the pair's own frame.
    fn rim_local(&self, side: f64, k: usize) -> Vec<Sample> {
        let m = 4 * k;
        let e = 2.0 / self.n;
        let (a, d) = (self.half_width(side), self.centre(side));
        let dense: Vec<Sample> = (0..m)
            .map(|j| {
                let t = TAU * j as f64 / m as f64;
                let (ct, st) = (t.cos(), t.sin());
                let (u, v) = (a * ct.signum() * ct.abs().powf(e), self.b * st.signum() * st.abs().powf(e));
                let gu = (u / a).abs().powf(self.n - 1.0) * u.signum() / a;
                let gv = (v / self.b).abs().powf(self.n - 1.0) * v.signum() / self.b;
                let g = gu.hypot(gv).max(1e-12);
                let quarter =
                    if gu.abs() >= gv.abs() { usize::from(gu < 0.0) } else { 2 + usize::from(gv > 0.0) };
                ((side * (d + u), v), (side * gu / g, gv / g), quarter)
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

/// The evidence pooled into coarse cells: per cell the strongest contrast along each of 16
/// normal directions (a line counts both ways).
struct Pooled {
    w: usize,
    h: usize,
    m: Vec<[f32; 16]>,
}

fn pool(r: &Ridges, cell: usize) -> Pooled {
    let (w, h) = (r.w.div_ceil(cell), r.h.div_ceil(cell));
    let mut m = vec![[0f32; 16]; w * h];
    let dirs: Vec<(f64, f64)> =
        (0..16).map(|k| (k as f64 * PI / 8.0).sin_cos()).map(|(s, c)| (c, s)).collect();
    for y in 0..r.h {
        for x in 0..r.w {
            let i = y * r.w + x;
            if r.c[i] < 0.5 * SUPPORT_DL {
                continue;
            }
            for (v, &d) in m[(y / cell) * w + x / cell].iter_mut().zip(&dirs) {
                *v = v.max(r.c[i] * r.along(i, d));
            }
        }
    }
    Pooled { w, h, m }
}

fn bin(nrm: (f64, f64)) -> usize {
    ((nrm.1.atan2(nrm.0).rem_euclid(TAU) / (PI / 8.0)).round() as usize) % 16
}

/// The most promising distinct pairs of rims on a coarse grid.
fn search(r: &Ridges, face: &Face) -> Vec<Pair> {
    let cell = ((face.width / COARSE_CELLS).ceil() as usize).max(1);
    let c = cell as f64;
    let pooled = pool(r, cell);
    let share = |s: f64| s * face.width / c;
    let range = |s: (f64, f64), min: isize| {
        ((share(s.0).floor() as isize).max(min), (share(s.1).ceil() as isize).max(min))
    };
    let ((a0, a1), (b0, b1), (g0, g1)) = (range(LENS_A, 2), range(LENS_B, 2), range(LENS_GAP, 1));
    let tilt = share(0.5 * TILT).ceil() as isize;
    let mx0 = face.centre_x / c;
    // Columns of the rims' inner sides, rows of their centres.
    let slack = share(CENTRE_SLACK + 0.5 * LENS_GAP.1);
    let (x0, x1) = ((mx0 - slack).floor() as isize, (mx0 + slack).ceil() as isize);
    let (cy0, cy1) = ((face.band.0 / c).floor() as isize, (face.band.1 / c).ceil() as isize);
    let y0 = cy0 - tilt;
    let (cols, rows) = ((x1 - x0 + 1) as usize, (cy1 + tilt - y0 + 1) as usize);
    let mut best: Vec<(f64, Pair)> = Vec::new();
    for &n in &LENS_N {
        for b in b0..=b1 {
            let widths: Vec<isize> = (a0..=a1)
                .filter(|&a| (LENS_ASPECT.0..=LENS_ASPECT.1).contains(&(b as f64 / a as f64)))
                .collect();
            // Score of a rim of each width by the place of its inner side: left rims, right rims.
            let maps: Vec<[Vec<f32>; 2]> = widths
                .iter()
                .map(|&a| {
                    let shape = Pair {
                        mx: 0.0,
                        cy: 0.0,
                        roll: 0.0,
                        gap: -(a as f64),
                        a: [a as f64; 2],
                        b: b as f64,
                        n,
                    };
                    let samples: Vec<(isize, isize, usize)> = shape
                        .rim(1.0, COARSE_SAMPLES)
                        .iter()
                        .map(|&(p, nrm, _)| (p.0.round() as isize, p.1.round() as isize, bin(nrm)))
                        .collect();
                    [-1, 1].map(|side: isize| {
                        let mut map = vec![0f32; cols * rows];
                        for (j, v) in map.iter_mut().enumerate() {
                            let x = x0 + (j % cols) as isize + side * a;
                            let y = y0 + (j / cols) as isize;
                            for &(dx, dy, k) in &samples {
                                let (xx, yy) = (x + dx, y + dy);
                                if xx >= 0 && yy >= 0 && (xx as usize) < pooled.w && (yy as usize) < pooled.h
                                {
                                    let e = pooled.m[yy as usize * pooled.w + xx as usize][k];
                                    *v += (e / FULL_DL).min(1.0);
                                }
                            }
                            *v /= samples.len() as f32;
                        }
                        map
                    })
                })
                .collect();
            let top = [0, 1].map(|s: usize| -> Vec<f32> {
                (0..cols * rows).map(|j| maps.iter().map(|m| m[s][j]).fold(0.0, f32::max)).collect()
            });
            for cy in cy0..=cy1 {
                for t in -tilt..=tilt {
                    let (row_l, row_r) = (((cy - t - y0) as usize) * cols, ((cy + t - y0) as usize) * cols);
                    for xl in 0..cols {
                        for gap in g0..=g1 {
                            let xr = xl + gap as usize;
                            if xr >= cols {
                                break;
                            }
                            // What a pair here must beat: the list's last one and its own price.
                            let mx = (x0 as f64 + 0.5 * (xl + xr) as f64 + 0.5) * c;
                            let floor = if best.len() < 2 * REFINE { 0.0 } else { best[best.len() - 1].0 }
                                + off_centre(mx, face);
                            if (top[0][row_l + xl] + top[1][row_r + xr]) as f64 <= floor {
                                continue;
                            }
                            for (i, &al) in widths.iter().enumerate() {
                                for (j, &ar) in widths.iter().enumerate() {
                                    let sum = (maps[i][0][row_l + xl] + maps[j][1][row_r + xr]) as f64;
                                    if sum <= floor {
                                        continue;
                                    }
                                    let apart = (gap + al + ar) as f64;
                                    let p = Pair {
                                        mx,
                                        cy: (cy as f64 + 0.5) * c,
                                        roll: (2.0 * t as f64 / apart).atan(),
                                        gap: 0.5 * gap as f64 * c,
                                        a: [al as f64 * c, ar as f64 * c],
                                        b: b as f64 * c,
                                        n,
                                    };
                                    if p.ratio() <= RATIO_MAX {
                                        keep(&mut best, sum - p.price(face), p, face.width);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    best.truncate(REFINE);
    best.into_iter().map(|b| b.1).collect()
}

/// Put a candidate into the best list (highest first), one per place and size.
fn keep(best: &mut Vec<(f64, Pair)>, score: f64, p: Pair, fw: f64) {
    let close = |q: &Pair| {
        (p.mx - q.mx).abs()
            + (p.cy - q.cy).abs()
            + (p.gap - q.gap).abs()
            + (p.b - q.b).abs()
            + (p.a[0] - q.a[0]).abs()
            + (p.a[1] - q.a[1]).abs()
            + 0.4 * fw * (p.roll - q.roll).abs()
            < 0.08 * fw
    };
    if let Some(k) = best.iter().position(|b| close(&b.1)) {
        if best[k].0 >= score {
            return;
        }
        best.remove(k);
    }
    let k = best.partition_point(|e| e.0 >= score);
    best.insert(k, (score, p));
    best.truncate(2 * REFINE);
}

/// A pair of rims with its evidence: fit per rim (left, right), lens outlines (local frame),
/// bridge (points, supported share).
struct Candidate {
    p: Pair,
    fits: [Fit; 2],
    lens: [Vec<(f64, f64)>; 2],
    bridge: (Vec<(f64, f64)>, f64),
}

/// The best pair of rims on the evidence `r`, their bridge on the dark lines `dark`; `None` when
/// it is not credible.
fn best_pair(r: &Ridges, dark: &Ridges, face: &Face) -> Option<Candidate> {
    let fw = face.width;
    let score = |p: &Pair| {
        let a = p.a[0].min(p.a[1]);
        if a < LENS_A.0 * fw
            || p.a[0].max(p.a[1]) > 1.1 * LENS_A.1 * fw
            || p.gap < 0.5 * LENS_GAP.0 * fw
            || p.b < LENS_B.0 * fw
            || p.b > LENS_ASPECT.1 * a
            || p.ratio() > RATIO_MAX
            || !(1.6..=8.0).contains(&p.n)
        {
            return f64::MIN;
        }
        [-1.0, 1.0].map(|side| fit(r, &p.rim(side, RIM_SAMPLES / 2), 1).score).iter().sum::<f64>()
            - p.price(face)
    };
    let (_, best) = search(r, face)
        .into_iter()
        .map(|p| {
            let (s, p) = refine(p, fw, &score);
            let lens = outline(r, &p, fw);
            let bridge = bridge(dark, &p, &lens, fw);
            let fits = [-1.0, 1.0].map(|side| fit(r, &p.rim(side, RIM_SAMPLES), 1));
            (s + BRIDGE_WEIGHT * bridge.1, Candidate { p, fits, lens, bridge })
        })
        .max_by(|x, y| x.0.total_cmp(&y.0))?;
    let [left, right] = &best.fits;
    let (strong, weak) = if left.covered >= right.covered { (left, right) } else { (right, left) };
    let m = if face.hinted { 0.0 } else { UNHINTED_MARGIN };
    let p = &best.p;
    let unusual = p.a[0].min(p.a[1]) < EYE_A * fw
        || p.ratio() > 1.15
        || (p.mx - face.centre_x).abs() > 1.5 * CENTRE_FREE * fw;
    let quarters = |f: &Fit| f.quarters.iter().all(|&q| q >= QUARTER_MIN + m);
    let credible = if r.signed {
        weak.covered >= LENS_MIN
            && best.fits.iter().all(|f| f.quarters.iter().all(|&q| q >= LENS_QUARTER))
            && p.a[0].min(p.a[1]) >= EYE_A * fw
    } else if unusual {
        weak.covered >= STRONG_RIM + m
            && quarters(strong)
            && quarters(weak)
            && best.bridge.1 >= BRIDGE_UNUSUAL
    } else {
        strong.covered >= STRONG_RIM + m
            && quarters(strong)
            && weak.covered >= WEAK_RIM + m
            && best.bridge.1 >= BRIDGE_MIN + m
    };
    credible.then_some(best)
}

/// The lens outlines (local frame; left, right): the rims' superellipses pulled across
/// themselves onto the frame, by the same distances on both sides (the evidence of both rims
/// together), with small steps from sample to sample (a closed shortest path) and smoothed.
fn outline(r: &Ridges, p: &Pair, fw: f64) -> [Vec<(f64, f64)>; 2] {
    let reach = (OUTLINE_REACH * fw).round().max(1.0) as i32;
    let m = (2 * reach + 1) as usize;
    let k = RIM_SAMPLES;
    let rims = [-1.0, 1.0].map(|side| p.rim_local(side, k));
    let shifted = |s: &Sample, o: f64| (s.0.0 + o * s.1.0, s.0.1 + o * s.1.1);
    let gain: Vec<f32> = (0..k * m)
        .map(|j| {
            let o = (j % m) as i32 - reach;
            let away = o as f32 / reach as f32;
            let g: f32 = rims
                .iter()
                .map(|rim| {
                    let s = &rim[j / m];
                    (support(r, p.place(shifted(s, o as f64)), p.turn(s.1), 0).0 / FULL_DL).min(1.0)
                })
                .sum();
            g - OUTLINE_AWAY * away * away
        })
        .collect();
    // Twice around, so the middle lap closes on itself.
    let laps = 2 * k;
    let mut cost = vec![0f32; m];
    let mut from: Vec<Vec<usize>> = Vec::with_capacity(laps);
    for j in 0..laps {
        let mut next = vec![f32::MIN; m];
        let mut back = vec![0; m];
        for o in 0..m {
            for (q, c) in cost.iter().enumerate().take(o + 4).skip(o.saturating_sub(3)) {
                let d = o.abs_diff(q) as f32;
                let v = c - OUTLINE_STEP * d * d;
                if v > next[o] {
                    (next[o], back[o]) = (v, q);
                }
            }
            next[o] += gain[(j % k) * m + o];
        }
        cost = next;
        from.push(back);
    }
    let mut at = (0..m).max_by(|&x, &y| cost[x].total_cmp(&cost[y])).unwrap_or(reach as usize);
    let mut shift = vec![0f64; k];
    for j in (0..laps).rev() {
        if (k / 2..k / 2 + k).contains(&j) {
            shift[j % k] = at as f64 - reach as f64;
        }
        at = from[j][at];
    }
    for _ in 0..OUTLINE_SMOOTH {
        shift =
            (0..k).map(|j| 0.25 * (shift[(j + k - 1) % k] + 2.0 * shift[j] + shift[(j + 1) % k])).collect();
    }
    rims.map(|rim| rim.iter().zip(&shift).map(|(s, &o)| shifted(s, o)).collect())
}

/// x (local frame) of a lens outline on `side` at height `v`: its outer or its inner side.
fn side_x(lens: &[(f64, f64)], side: f64, v: f64, outer: bool) -> Option<f64> {
    let n = lens.len();
    let xs = (0..n).filter_map(|k| {
        let (a, b) = (lens[k], lens[(k + 1) % n]);
        ((a.1 <= v) != (b.1 <= v)).then_some(side * (a.0 + (b.0 - a.0) * (v - a.1) / (b.1 - a.1)))
    });
    let x = if outer { xs.max_by(f64::total_cmp) } else { xs.min_by(f64::total_cmp) };
    x.map(|x| side * x)
}

/// Colour of dark lenses (sunglasses): both lenses darker than the cheeks under them, all over.
fn tint(crop: &Crop, p: &Pair, face: &Face) -> Option<Lab> {
    let (mut cheeks, mut lens) = (Vec::new(), [Vec::new(), Vec::new()]);
    let (sin, cos) = p.roll.sin_cos();
    for i in 0..crop.w * crop.h {
        let (dx, dy) = ((i % crop.w) as f64 - p.mx, (i / crop.w) as f64 - p.cy);
        let (x, y) = (cos * dx + sin * dy, cos * dy - sin * dx);
        let side = usize::from(x > 0.0);
        let u = (x.abs() - p.gap - p.a[side]) / p.a[side];
        let v = y / p.b;
        if u.abs().powf(p.n) + v.abs().powf(p.n) <= 0.7 {
            lens[side].push(crop.lab[i]);
        } else if u.abs() <= 0.8 && (1.25 * p.b..1.25 * p.b + 0.15 * face.width).contains(&y) && face.head[i]
        {
            cheeks.push(crop.lab[i].l);
        }
    }
    if cheeks.len() < 20 {
        return None;
    }
    let cheek = super::pct(&mut cheeks, 0.5);
    let dark = lens.iter().all(|px| {
        let mut l: Vec<f32> = px.iter().map(|c| c.l).collect();
        let below = l.iter().filter(|&&v| v < cheek - 0.5 * TINT_DL).count();
        !l.is_empty()
            && super::pct(&mut l, 0.5) <= cheek - TINT_DL
            && below as f64 >= TINT_ALL * l.len() as f64
    });
    let all: Vec<Lab> = lens.concat();
    // Skin shines through dark glass: half the chroma, or the skin's own line shade is closest.
    let color = dark.then(|| super::robust_color(&all, 0..all.len(), 0.35)).flatten()?;
    Some(Lab::new(color.l, 0.5 * color.a, 0.5 * color.b))
}

/// The glasses on a crop, or `None` when no credible pair of rims is there.
pub(crate) fn detect(crop: &Crop, face: &Face) -> Option<Found> {
    let (w, h, fw) = (crop.w, crop.h, face.width);
    if fw < 0.5 * MIN_FACE_PX || w < 8 || h < 8 {
        return None;
    }
    let l: Vec<f32> = crop.lab.iter().map(|c| c.l).collect();
    let r = ridges(&l, w, h, (MAX_SIGMA_SHARE * fw) as f32);
    // Frames first; without one, dark lenses.
    let (Candidate { p, fits, lens, bridge }, tint, framed) = match best_pair(&r, &r, face) {
        Some(c) => {
            let t = tint(crop, &c.p, face);
            (c, t, true)
        }
        None => {
            let edges = steps(&l, w, h, (LENS_EDGE * fw).max(1.0) as f32);
            let c = best_pair(&edges, &r, face)?;
            let t = tint(crop, &c.p, face)?;
            (c, Some(t), false)
        }
    };

    // Frame width and colour from the supporting pixels; dark lenses are their own frame.
    let px: Vec<usize> = fits.iter().flat_map(|f| &f.pixels).copied().collect();
    let (width, color) = match tint {
        Some(t) if !framed => (0.0, t),
        _ => {
            let mut widths: Vec<f32> = px.iter().map(|&i| line_width(&r, &l, i)).collect();
            let color = super::robust_color(&crop.lab, px.iter().copied(), 0.25)?;
            (super::pct(&mut widths, 0.5) as f64, color)
        }
    };

    let piece = |pts: Vec<(f64, f64)>, closed: bool| LinePiece { pts, closed, width_px: width };
    let rim = |lens: &[(f64, f64)]| lens.iter().map(|&q| p.place(q)).collect();
    let mut pieces = vec![piece(rim(&lens[0]), true), piece(rim(&lens[1]), true), piece(bridge.0, false)];
    pieces.extend(arms(&r, &p, &lens, face).into_iter().map(|a| piece(a.to_vec(), false)));
    let lens_px = (2.0 * p.a[0].min(p.a[1]), 2.0 * p.b);
    Some(Found { pieces, thick: width >= THICK_SHARE * fw, color, lens_px, tint })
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
    let mut step = [0.02 * fw, 0.02 * fw, 0.03, 0.02 * fw, 0.02 * fw, 0.02 * fw, 0.02 * fw, 0.5];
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
                        3 => &mut q.gap,
                        4 => &mut q.a[0],
                        5 => &mut q.a[1],
                        6 => &mut q.b,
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
fn bridge(r: &Ridges, p: &Pair, lens: &[Vec<(f64, f64)>; 2], fw: f64) -> (Vec<(f64, f64)>, f64) {
    let mut best = (Vec::new(), -1.0);
    for k in 0..=8 {
        let v = -0.9 * p.b * k as f64 / 8.0;
        let (Some(xl), Some(xr)) = (side_x(&lens[0], -1.0, v, false), side_x(&lens[1], 1.0, v, false)) else {
            continue;
        };
        for arch in [0.0, 0.03, 0.06] {
            let dense: Vec<Sample> = (0..=32)
                .map(|j| {
                    let t = j as f64 / 32.0;
                    let lift = arch * fw * 4.0 * t * (1.0 - t);
                    // Tangent of the arch: (its width, −lift'); normal across it.
                    let dl = arch * fw * 4.0 * (1.0 - 2.0 * t);
                    let (tx, ty) = (xr - xl, -dl);
                    let tl = tx.hypot(ty).max(1e-9);
                    (p.place((xl + (xr - xl) * t, v - lift)), p.turn((-ty / tl, tx / tl)), 0)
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

/// Temple arms: from each rim's outer side (upper half) outwards, the best-supported nearly
/// straight-out line, as far as the frame shows and at most to the head's edge; on a head seen
/// from the front one found on a single side only is mirrored to the other.
fn arms(r: &Ridges, p: &Pair, lens: &[Vec<(f64, f64)>; 2], face: &Face) -> Vec<[(f64, f64); 2]> {
    let fw = face.width;
    let on = |m: &[bool], q: (f64, f64)| {
        let (x, y) = (q.0.round(), q.1.round());
        x >= 0.0 && y >= 0.0 && x < r.w as f64 && y < r.h as f64 && m[y as usize * r.w + x as usize]
    };
    // An arm on `side` from rim height `v` at `angle` (radians from straight out, + = down): its
    // end (with `seen`, the last supported point) and supported share.
    let arm = |side: f64, v: f64, angle: f64, seen: bool| -> Option<([(f64, f64); 2], f64)> {
        let start = p.place((side_x(&lens[usize::from(side > 0.0)], side, v, true)?, v));
        let dir = p.turn((side * angle.cos(), angle.sin()));
        let nrm = (-dir.1, dir.0);
        let at = |len: f64| (start.0 + len * dir.0, start.1 + len * dir.1);
        let mut len = 0.0;
        while len < fw * if seen { ARM_LEN.1 } else { ARM_UNSEEN } && on(face.mask, at(len + 1.0)) {
            len += 1.0;
        }
        let supported = |len: f64| support(r, at(len), nrm, 1).0 >= SUPPORT_DL;
        while len > 0.0 && !(on(face.head, at(len)) && (!seen || supported(len))) {
            len -= 1.0;
        }
        if len < ARM_LEN.0 * fw {
            return None;
        }
        let k = ((len / 2.0) as usize).max(3);
        let hit = (1..=k).filter(|&j| supported(len * j as f64 / k as f64)).count();
        Some(([start, at(len)], hit as f64 / k as f64))
    };
    let best = |side: f64| -> Option<Arm> {
        let mut best: Option<(f64, Arm)> = None;
        for k in 0..=4 {
            let v = -0.8 * p.b * k as f64 / 4.0;
            for deg in (-ARM_DEG..=ARM_DEG).step_by(3) {
                let angle = (deg as f64).to_radians();
                if let Some((seg, cov)) = arm(side, v, angle, true) {
                    // A long supported arm beats a short one.
                    let len = (seg[1].0 - seg[0].0).hypot(seg[1].1 - seg[0].1) / fw;
                    let score = cov + len - ARM_PRICE * deg.abs() as f64;
                    if best.as_ref().is_none_or(|b| score > b.0) {
                        best = Some((score, (seg, cov, v, angle)));
                    }
                }
            }
        }
        best.map(|b| b.1)
    };
    let (l, rt) = (best(-1.0), best(1.0));
    let found = |b: &Option<Arm>| b.as_ref().is_some_and(|b| b.1 >= ARM_MIN);
    let mut out = Vec::new();
    for (side, own, other) in [(-1.0, &l, &rt), (1.0, &rt, &l)] {
        if found(own) {
            out.push(own.as_ref().map(|b| b.0).unwrap_or_default());
        } else if side * (p.mx - face.centre_x) < 2.0 * CENTRE_FREE * fw {
            // Glasses have two arms: only a turned head hides the far one. An unseen arm
            // mirrors the seen one, or goes straight back.
            let (v, angle) =
                other.as_ref().filter(|_| found(other)).map_or((-0.4 * p.b, 0.0), |o| (o.2, o.3));
            out.extend(arm(side, v, angle, false).map(|a| a.0));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const DARK: Lab = Lab { l: 15.0, a: 1.0, b: 1.0 };

    /// A skin-coloured face ellipse on a light wall with eyes and brows, and `paint` over it.
    fn face_crop(paint: &dyn Fn(f64, f64) -> Option<Lab>) -> (Crop, Vec<bool>) {
        let (w, h) = (260, 300);
        let skin = Lab::new(70.0, 14.0, 18.0);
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
                if let Some(c) = paint(xf, yf).filter(|_| mask[y * w + x]) {
                    lab[y * w + x] = c;
                }
            }
        }
        (Crop { w, h, lab, origin: (0.0, 0.0), step: (1.0, 1.0) }, mask)
    }

    /// Distance measure of a lens: 1 on its outline (superellipse exponent `n`).
    fn lens(x: f64, y: f64, (cx, cy): (f64, f64), (a, b): (f64, f64), n: f64) -> f64 {
        (((x - cx) / a).abs().powf(n) + ((y - cy) / b).abs().powf(n)).powf(1.0 / n)
    }

    /// Two rims (exponent `n`), a bridge and arms, the frame `t` px wide.
    fn frame(t: f64, n: f64) -> impl Fn(f64, f64) -> Option<Lab> {
        move |x, y| {
            let ring = |cx| (lens(x, y, (cx, 140.0), (38.0, 25.0), n) - 1.0).abs() * 31.0 <= 0.5 * t;
            let bridge = (118.0..142.0).contains(&x) && (y - 128.0).abs() <= 0.5 * t;
            let arm = !(50.0..210.0).contains(&x) && (y - 130.0).abs() <= 0.5 * t;
            (ring(86.0) || ring(174.0) || bridge || arm).then_some(DARK)
        }
    }

    /// Smallest and largest x and y of a rim.
    fn bounds(rim: &LinePiece) -> [f64; 4] {
        rim.pts.iter().fold([f64::MAX, f64::MIN, f64::MAX, f64::MIN], |b, p| {
            [b[0].min(p.0), b[1].max(p.0), b[2].min(p.1), b[3].max(p.1)]
        })
    }

    fn find(paint: &dyn Fn(f64, f64) -> Option<Lab>) -> Option<Found> {
        let (crop, mask) = face_crop(paint);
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
            let g = find(&frame(t, 2.0)).expect("glasses");
            assert_eq!(g.thick, thick, "{t}");
            let rims: Vec<&LinePiece> = g.pieces.iter().filter(|p| p.closed).collect();
            assert_eq!(rims.len(), 2);
            // Each rim lies on its ring: centre and size.
            for (rim, cx) in rims.iter().zip([86.0, 174.0]) {
                let [x0, x1, y0, y1] = bounds(rim);
                assert!(
                    ((x0 + x1) / 2.0 - cx).abs() < 3.0 && ((y0 + y1) / 2.0 - 140.0).abs() < 3.0,
                    "{x0} {x1} {y0} {y1}"
                );
                assert!((x1 - x0 - 76.0).abs() < 6.0 && (y1 - y0 - 50.0).abs() < 6.0, "{x0} {x1} {y0} {y1}");
            }
            assert!(g.pieces.iter().filter(|p| !p.closed).count() >= 3, "bridge and both arms");
            assert!(g.color.l < 40.0, "{:?}", g.color);
            assert!(g.tint.is_none(), "clear lenses");
        }
    }

    #[test]
    fn square_lenses_keep_their_corners() {
        let g = find(&frame(4.0, 8.0)).expect("glasses");
        // How far the rim reaches into the corners: 1.41 on an ellipse, 2 on a rectangle.
        let corner = |p: &(f64, f64)| (p.0 - 86.0).abs() / 38.0 + (p.1 - 140.0).abs() / 25.0;
        let reach = g.pieces[0].pts.iter().map(corner).fold(0.0, f64::max);
        assert!(reach > 1.6, "{reach}");
    }

    #[test]
    fn a_turned_head_has_unequal_round_rims_off_the_centre() {
        let rims = [((130.0, 136.0), (30.0, 30.0)), ((192.0, 144.0), (25.0, 30.0))];
        let g = find(&|x, y| {
            let ring = rims.iter().any(|&(c, r)| (lens(x, y, c, r, 2.0) - 1.0).abs() * 28.0 <= 2.5);
            let bridge = (158.0..169.0).contains(&x) && (y - 132.0).abs() <= 2.5;
            let arm = x < 101.0 && (y - 126.0).abs() <= 2.5;
            (ring || bridge || arm).then_some(DARK)
        })
        .expect("glasses");
        for (rim, ((cx, cy), (rx, ry))) in g.pieces.iter().zip(rims) {
            let b = bounds(rim);
            for (got, want) in b.into_iter().zip([cx - rx, cx + rx, cy - ry, cy + ry]) {
                assert!((got - want).abs() < 5.0, "{b:?}");
            }
        }
        let arm = g.pieces.iter().skip(3).map(bounds).find(|b| b[1] < 130.0).expect("the near arm");
        assert!(arm[1] - arm[0] > 40.0, "all the way to the ear: {arm:?}");
    }

    #[test]
    fn dark_lenses_without_a_dark_frame_are_sunglasses() {
        let glass = Lab::new(18.0, 2.0, 3.0);
        let g = find(&|x, y| {
            [86.0, 174.0].iter().any(|&cx| lens(x, y, (cx, 140.0), (36.0, 24.0), 2.5) <= 1.0).then_some(glass)
        })
        .expect("glasses");
        assert!(g.tint.is_some_and(|t| t.l < 30.0), "{:?}", g.tint);
        let [x0, x1, y0, y1] = bounds(&g.pieces[0]);
        assert!((x1 - x0 - 72.0).abs() < 8.0 && (y1 - y0 - 48.0).abs() < 8.0, "{x0} {x1} {y0} {y1}");
    }

    #[test]
    fn eyes_with_make_up_are_not_glasses() {
        let g = find(&|x, y| {
            let line = |cx| (lens(x, y, (cx, 140.0), (22.0, 13.0), 2.0) - 1.0).abs() * 16.0 <= 2.0;
            (line(86.0) || line(174.0)).then_some(DARK)
        });
        assert!(g.is_none());
    }

    #[test]
    fn a_face_without_rings_has_no_glasses() {
        assert!(find(&|_, _| None).is_none());
    }
}
