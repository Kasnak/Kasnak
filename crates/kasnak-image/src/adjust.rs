//! Image preparation before color analysis (wave K1, AD-03 / AD-04): crop to a pixel
//! rectangle, brightness, contrast and sharpening.
//!
//! - **Crop** cuts the decoded image (pixel space after EXIF orientation) before anything
//!   else; fractional edges round outwards, parts outside the image are ignored.
//! - The adjustments work in CIELAB on the **denoised** working image (after the bilateral
//!   filter), so compression noise and grain are smoothed before contrast or sharpening could
//!   amplify them — the usual "denoise, then adjust, then sharpen" order:
//!   - **Brightness** `b ∈ [-1, 1]` is a mid-tone (gamma) curve on lightness,
//!     `L' = 100 · (L / 100)^(3^-b)`: white stays white and black stays black, so a paper
//!     background and black line art keep their colors while the mid-tones lighten or darken.
//!   - **Contrast** `c ∈ [-1, 1]` scales lightness and chroma by `k = (1 + c) / (1 − c)`
//!     around the middle of the artwork's own lightness range (pivot = mean of the 5th and
//!     95th percentile of L\* over the foreground): `L' = p + (L − p) · k`, `a' = a · k`,
//!     `b' = b · k` (chroma capped at 110, `c = 1` capped at `k ≈ 200`, `c = −1` is flat
//!     grey). On faded artwork (a printout photographed on grey paper) it brings the inks back
//!     to dark, saturated colors whatever the overall brightness.
//!   - **Sharpen** `s ∈ [0, 1]` is an unsharp mask on L\*, a\*, b\*: `v' = v + 2s · w · d`,
//!     `d = v − gauss(v)` over opaque pixels (Gaussian σ = 1 pixel of the working image, or
//!     the enlargement of a small image up to 3 px; truncated at 2σ). Coring `w = min(1,
//!     |d| / 4)²` leaves differences of a few ΔE (left-over noise) alone; edges get the full
//!     gain, so blurred color borders become narrow.
//! - The adjustments **recolor** the artwork; its structure is decided on the colors before
//!   them: the background (and the content box), the line art and the automatic color count
//!   (`max_colors` 0). So a contrast slider makes faded colors right without splitting the
//!   artwork into extra colors or turning compression noise into line art. The background and
//!   line-art colors follow the tone curve.
//!
//! With every value at 0 nothing runs, and the output is exactly that of the code before these
//! options existed.

use crate::CropRect;
use crate::color::Lab;
use crate::raster::{Decoded, PxRect};
use kasnak_core::{Error, Result};

/// Validate a crop rectangle against a `w × h` image and convert it to a pixel box.
pub(crate) fn crop_box(c: &CropRect, w: usize, h: usize) -> Result<PxRect> {
    if ![c.x, c.y, c.width, c.height].iter().all(|v| v.is_finite()) || c.width <= 0.0 || c.height <= 0.0 {
        return Err(Error::Invalid(format!(
            "invalid crop rectangle (x {}, y {}, width {}, height {}): width and height must be positive",
            c.x, c.y, c.width, c.height
        )));
    }
    let x0 = c.x.floor().max(0.0);
    let y0 = c.y.floor().max(0.0);
    let x1 = (c.x + c.width).ceil().min(w as f64);
    let y1 = (c.y + c.height).ceil().min(h as f64);
    if x1 - x0 < 1.0 || y1 - y0 < 1.0 {
        return Err(Error::Invalid(format!("the crop rectangle is outside the {w}×{h} image")));
    }
    Ok(PxRect { x0: x0 as usize, y0: y0 as usize, x1: x1 as usize, y1: y1 as usize })
}

/// Copy the pixels of `r` (inside the image) into a new image.
pub(crate) fn crop(img: &Decoded, r: PxRect) -> Decoded {
    let (cw, ch) = (r.width(), r.height());
    let mut rgba = Vec::with_capacity(cw * ch * 4);
    for y in r.y0..r.y1 {
        let s = (y * img.width + r.x0) * 4;
        rgba.extend_from_slice(&img.rgba[s..s + cw * 4]);
    }
    Decoded { width: cw, height: ch, rgba }
}

/// Size of the lightness lookup table (entries over L\* 0..=100, linearly interpolated).
const LUT_SIZE: usize = 1024;
/// Largest contrast before the curve becomes a hard threshold.
const MAX_CONTRAST: f64 = 0.99;
/// Largest chroma after the contrast (keeps colors within reach of sRGB threads).
const MAX_CHROMA: f32 = 110.0;
/// Unsharp-mask gain at `sharpen = 1`.
const SHARPEN_GAIN: f32 = 2.0;
/// Largest Gaussian σ of the unsharp mask (pixels).
const MAX_SIGMA: f64 = 3.0;
/// Unsharp-mask coring (ΔE): differences below this get less than full gain (quadratic ramp).
const SHARPEN_CORE: f32 = 4.0;

/// Brightness / contrast / sharpen settings; `None` from [`Adjust::new`] when they are all 0.
#[derive(Clone)]
pub(crate) struct Adjust {
    /// Brightness gamma (1 = unchanged).
    gamma: f64,
    /// Contrast factor (1 = unchanged).
    k: f64,
    /// Unsharp-mask amount (0 = off).
    sharpen: f32,
}

/// The color curve of one image: brightness, then contrast around the middle of the
/// artwork's lightness range.
pub(crate) struct Tone {
    /// Lightness after brightness and contrast over L\* 0..=100.
    lut: Vec<f32>,
    /// Chroma factor.
    k: f32,
}

impl Tone {
    /// A color after brightness and contrast.
    #[inline]
    pub fn apply(&self, c: Lab) -> Lab {
        let x = (c.l / 100.0).clamp(0.0, 1.0) * LUT_SIZE as f32;
        let i = (x as usize).min(LUT_SIZE - 1);
        let l = self.lut[i] + (self.lut[i + 1] - self.lut[i]) * (x - i as f32);
        let (mut a, mut b) = (c.a * self.k, c.b * self.k);
        let chroma = a.hypot(b);
        if chroma > MAX_CHROMA {
            a *= MAX_CHROMA / chroma;
            b *= MAX_CHROMA / chroma;
        }
        Lab::new(l, a, b)
    }
}

/// Clamp an option value; non-finite means 0 (unchanged).
fn clean(v: f64, lo: f64, hi: f64) -> f64 {
    if v.is_finite() { v.clamp(lo, hi) } else { 0.0 }
}

impl Adjust {
    /// Settings from the option values (`brightness`, `contrast` in -1..1, `sharpen` in 0..1;
    /// out-of-range values are clamped, non-finite ones ignored). `None` = nothing to do.
    pub fn new(brightness: f64, contrast: f64, sharpen: f64) -> Option<Adjust> {
        let b = clean(brightness, -1.0, 1.0);
        let c = clean(contrast, -1.0, MAX_CONTRAST);
        let s = clean(sharpen, 0.0, 1.0);
        if b == 0.0 && c == 0.0 && s == 0.0 {
            return None;
        }
        Some(Adjust { gamma: 3f64.powf(-b), k: (1.0 + c) / (1.0 - c), sharpen: s as f32 * SHARPEN_GAIN })
    }

    /// Lightness after the brightness curve.
    fn bright(&self, l: f64) -> f64 {
        100.0 * (l / 100.0).clamp(0.0, 1.0).powf(self.gamma)
    }

    /// The tone curve for an artwork whose lightness (after brightness) spans `lo..hi` (5th and
    /// 95th percentile): contrast pivots at the middle of that range, so it stretches the
    /// artwork's own tones whether it is light or dark overall. `None` when brightness and
    /// contrast are 0.
    pub fn tone(&self, lo: f64, hi: f64) -> Option<Tone> {
        if self.gamma == 1.0 && self.k == 1.0 {
            return None;
        }
        let pivot = if lo.is_finite() && hi.is_finite() && lo <= hi { 0.5 * (lo + hi) } else { 50.0 };
        let lut = (0..=LUT_SIZE)
            .map(|i| {
                let l = self.bright(100.0 * i as f64 / LUT_SIZE as f64);
                ((l - pivot) * self.k + pivot).clamp(0.0, 100.0) as f32
            })
            .collect();
        Some(Tone { lut, k: self.k as f32 })
    }

    /// Adjust the denoised working colors in place (opaque pixels; the lightness range for the
    /// contrast pivot is measured over `fg`, the artwork without its background). `scale` =
    /// working pixels per source pixel (sets the sharpening radius). Returns the tone curve
    /// used (the background color follows it).
    pub fn apply(
        &self,
        lab: &mut [Lab],
        opaque: &[bool],
        fg: &[bool],
        w: usize,
        h: usize,
        scale: f64,
    ) -> Option<Tone> {
        let (lo, hi) = self.range(lab, fg);
        let tone = self.tone(lo, hi);
        if let Some(t) = &tone {
            for (c, &o) in lab.iter_mut().zip(opaque) {
                if o {
                    *c = t.apply(*c);
                }
            }
        }
        if self.sharpen > 0.0 {
            let sigma = if scale.is_finite() { scale.clamp(1.0, MAX_SIGMA) } else { 1.0 };
            unsharp(lab, opaque, w, h, self.sharpen, sigma);
        }
        tone
    }

    /// 5th and 95th percentile of the lightness after brightness over `mask` (0.1 L\* bins);
    /// (50, 50) when the mask is empty.
    fn range(&self, lab: &[Lab], mask: &[bool]) -> (f64, f64) {
        const BINS: usize = 1001;
        let mut hist = vec![0usize; BINS];
        let mut n = 0usize;
        for (c, &m) in lab.iter().zip(mask) {
            if m {
                hist[((c.l.clamp(0.0, 100.0) * 10.0).round() as usize).min(BINS - 1)] += 1;
                n += 1;
            }
        }
        if n == 0 {
            return (50.0, 50.0);
        }
        let at = |q: f64| {
            let target = (q * n as f64).ceil().max(1.0) as usize;
            let mut acc = 0;
            for (i, &k) in hist.iter().enumerate() {
                acc += k;
                if acc >= target {
                    return self.bright(i as f64 / 10.0);
                }
            }
            self.bright(100.0)
        };
        (at(0.05), at(0.95))
    }
}

/// Normalised Gaussian kernel of standard deviation `sigma` (radius ⌈2σ⌉: enough for an
/// unsharp mask).
fn gaussian(sigma: f64) -> Vec<f32> {
    let r = (2.0 * sigma).ceil() as isize;
    let k: Vec<f64> = (-r..=r).map(|i| (-((i * i) as f64) / (2.0 * sigma * sigma)).exp()).collect();
    let sum: f64 = k.iter().sum();
    k.iter().map(|v| (v / sum) as f32).collect()
}

/// Unsharp mask on L\*, a\*, b\* of the opaque pixels (blur over opaque pixels only, edges
/// replicated).
fn unsharp(lab: &mut [Lab], opaque: &[bool], w: usize, h: usize, amount: f32, sigma: f64) {
    if w == 0 || h == 0 {
        return;
    }
    let k = gaussian(sigma);
    let rad = (k.len() / 2) as isize;
    let clampi = |v: isize, n: usize| v.clamp(0, n as isize - 1) as usize;
    // Channels l, a, b and the opacity weight, blurred separably.
    let px: Vec<[f32; 4]> =
        lab.iter().zip(opaque).map(|(c, &o)| if o { [c.l, c.a, c.b, 1.0] } else { [0.0; 4] }).collect();
    let mut tmp = vec![[0f32; 4]; w * h];
    for y in 0..h {
        let row = &px[y * w..(y + 1) * w];
        for x in 0..w {
            let mut acc = [0f32; 4];
            for (j, kw) in k.iter().enumerate() {
                let p = row[clampi(x as isize + j as isize - rad, w)];
                for c in 0..4 {
                    acc[c] += p[c] * kw;
                }
            }
            tmp[y * w + x] = acc;
        }
    }
    let mut blur = vec![[0f32; 4]; w * h];
    for (j, kw) in k.iter().enumerate() {
        for y in 0..h {
            let sy = clampi(y as isize + j as isize - rad, h);
            let (src, dst) = (&tmp[sy * w..(sy + 1) * w], &mut blur[y * w..(y + 1) * w]);
            for (o, p) in dst.iter_mut().zip(src) {
                for c in 0..4 {
                    o[c] += p[c] * kw;
                }
            }
        }
    }
    drop(tmp);
    for ((c, &o), b) in lab.iter_mut().zip(opaque).zip(&blur) {
        if !o || b[3] <= 1e-4 {
            continue;
        }
        let sharp = |v: f32, m: f32| {
            let d = v - m / b[3];
            let wgt = (d.abs() / SHARPEN_CORE).min(1.0);
            v + amount * wgt * wgt * d
        };
        *c = Lab::new(sharp(c.l, b[0]).clamp(0.0, 100.0), sharp(c.a, b[1]), sharp(c.b, b[2]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_values_mean_no_adjustment() {
        assert!(Adjust::new(0.0, 0.0, 0.0).is_none());
        assert!(Adjust::new(f64::NAN, -0.0, f64::INFINITY).is_none());
        assert!(Adjust::new(0.1, 0.0, 0.0).is_some());
    }

    #[test]
    fn brightness_keeps_black_and_white_and_moves_mid_tones() {
        let up = Adjust::new(0.5, 0.0, 0.0).unwrap().tone(0.0, 100.0).unwrap();
        let down = Adjust::new(-0.5, 0.0, 0.0).unwrap().tone(0.0, 100.0).unwrap();
        for t in [&up, &down] {
            assert!(t.apply(Lab::new(0.0, 0.0, 0.0)).l.abs() < 0.01);
            assert!((t.apply(Lab::new(100.0, 0.0, 0.0)).l - 100.0).abs() < 0.01);
        }
        let mid = Lab::new(50.0, 20.0, -10.0);
        assert!(up.apply(mid).l > 62.0 && down.apply(mid).l < 38.0);
        assert_eq!((up.apply(mid).a, up.apply(mid).b), (20.0, -10.0), "brightness keeps chroma");
    }

    #[test]
    fn contrast_spreads_lightness_and_restores_chroma() {
        // A faded print: inks between L* 55 (navy) and 85 (yellow) on paper. Contrast pivots
        // at the middle of the artwork's range (70): navy darker, yellow lighter, both more
        // saturated.
        let a = Adjust::new(0.0, 0.5, 0.0).unwrap();
        let t = a.tone(55.0, 85.0).unwrap();
        let navy = t.apply(Lab::new(55.0, 5.0, -20.0));
        assert!((navy.l - 25.0).abs() < 0.1 && (navy.a - 15.0).abs() < 1e-3 && (navy.b + 60.0).abs() < 1e-3);
        let yellow = t.apply(Lab::new(85.0, -2.0, 30.0));
        assert_eq!(yellow.l, 100.0);
        // Chroma is capped; contrast -1 is flat grey at the pivot.
        let vivid = t.apply(Lab::new(70.0, 60.0, 60.0));
        assert!((vivid.a.hypot(vivid.b) - MAX_CHROMA).abs() < 1e-3);
        let flat =
            Adjust::new(0.0, -1.0, 0.0).unwrap().tone(55.0, 85.0).unwrap().apply(Lab::new(80.0, 30.0, 10.0));
        assert!((flat.l - 70.0).abs() < 1e-3 && flat.a == 0.0 && flat.b == 0.0);
        // The range is measured on the artwork (fg pixels) only.
        let mut lab = vec![Lab::new(55.0, 0.0, 0.0), Lab::new(85.0, 0.0, 0.0), Lab::new(98.0, 0.0, 0.0)];
        let fg = [true, true, false];
        a.apply(&mut lab, &[true; 3], &fg, 3, 1, 1.0);
        assert!((lab[0].l - 25.0).abs() < 0.2 && lab[1].l == 100.0, "{lab:?}");
        assert!(Adjust::new(0.0, 0.0, 0.5).unwrap().tone(0.0, 100.0).is_none());
    }

    #[test]
    fn sharpen_steepens_a_blurred_edge_and_leaves_noise_and_flat_areas() {
        // A soft lightness ramp from 30 to 70 over x = 8..12, plus ±1 ΔE noise on the left.
        let (w, h) = (20, 5);
        let mut lab: Vec<Lab> = (0..w * h)
            .map(|i| {
                let x = (i % w) as f32;
                let t = ((x - 8.0) / 4.0).clamp(0.0, 1.0);
                let noise = if x < 4.0 && i % 2 == 0 { 1.0 } else { 0.0 };
                Lab::new(30.0 + 40.0 * t + noise, 0.0, 0.0)
            })
            .collect();
        let src = lab.clone();
        let all = vec![true; w * h];
        Adjust::new(0.0, 0.0, 1.0).unwrap().apply(&mut lab, &all, &all, w, h, 1.0);
        let at = |v: &[Lab], x: usize| v[2 * w + x].l;
        // The ends of the ramp (where the blur differs) move apart.
        assert!(at(&lab, 8) < at(&src, 8) - 2.0, "dark side darker: {} vs {}", at(&lab, 8), at(&src, 8));
        assert!(at(&lab, 12) > at(&src, 12) + 2.0, "light side lighter: {}", at(&lab, 12));
        assert!((at(&lab, 1) - at(&src, 1)).abs() < 0.2, "noise of 1 ΔE stays: {}", at(&lab, 1));
        assert!((at(&lab, 18) - 70.0).abs() < 1e-4, "flat stays");
        // Transparent neighbours do not pull an opaque edge pixel.
        let mut edge = vec![Lab::new(60.0, 10.0, 0.0); 6];
        let opaque = [true, true, true, false, false, false];
        Adjust::new(0.0, 0.0, 1.0).unwrap().apply(&mut edge, &opaque, &opaque, 6, 1, 1.0);
        assert!((edge[2].l - 60.0).abs() < 1e-4, "{:?}", edge[2]);
    }

    #[test]
    fn crop_box_rounds_outwards_and_rejects_bad_rectangles() {
        let c = |x, y, width, height| CropRect { x, y, width, height };
        assert_eq!(
            crop_box(&c(10.4, 5.0, 20.2, 10.0), 100, 50).unwrap(),
            PxRect { x0: 10, y0: 5, x1: 31, y1: 15 }
        );
        assert_eq!(
            crop_box(&c(-10.0, -10.0, 500.0, 500.0), 100, 50).unwrap(),
            PxRect { x0: 0, y0: 0, x1: 100, y1: 50 }
        );
        assert!(crop_box(&c(0.0, 0.0, 0.0, 10.0), 100, 50).is_err());
        assert!(crop_box(&c(0.0, 0.0, f64::NAN, 10.0), 100, 50).is_err());
        assert!(crop_box(&c(150.0, 0.0, 10.0, 10.0), 100, 50).is_err(), "outside");
        let img = Decoded { width: 3, height: 2, rgba: (0..24).collect() };
        let out = crop(&img, PxRect { x0: 1, y0: 1, x1: 3, y1: 2 });
        assert_eq!((out.width, out.height), (2, 1));
        assert_eq!(out.rgba, (16..24).collect::<Vec<u8>>());
    }
}
