//! Preparation: background detection, auto-crop, working resolution and denoising.
//!
//! 1. A *preview* raster (longest side ≤ [`PREVIEW_SIDE`]) is used to detect the background
//!    and the content bounding box.
//! 2. The content (plus a small margin) is cut from the full-resolution image and resampled to
//!    the working resolution (shrunk with an area filter, small images enlarged bilinearly so
//!    anti-aliased edges give smooth contours).
//! 3. Colors are converted to CIELAB and denoised with a small bilateral filter.

use crate::adjust::{Adjust, Tone};
use crate::color::{Lab, lab_to_rgb, rgb_to_lab};
use crate::raster::{Decoded, PxRect, Raster, box_reduce, resample};
use kasnak_core::{Error, Result, Rgb};

/// Longest side of the preview raster used for background detection.
pub(crate) const PREVIEW_SIDE: usize = 1024;
/// Smallest working resolution (longest side, pixels).
pub(crate) const MIN_WORK_SIDE: f64 = 300.0;
/// Never enlarge the source more than this.
pub(crate) const MAX_UPSCALE: f64 = 8.0;

/// A color-keyed background.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Background {
    pub lab: Lab,
    pub rgb: Rgb,
    /// ΔE76 tolerance: pixels closer than this to `lab` are background.
    pub tol: f32,
    /// Noise of the border background (ΔE76 standard deviation).
    pub sigma: f32,
}

impl Background {
    #[inline]
    pub fn matches(&self, c: Lab) -> bool {
        c.dist2(self.lab) <= self.tol * self.tol
    }
}

/// Result of background detection on the preview.
pub(crate) struct BgInfo {
    pub has_transparency: bool,
    pub bg: Option<Background>,
}

/// Downscale the decoded image so its longest side is at most `max_side`.
pub(crate) fn preview(img: &Decoded, max_side: usize) -> (Raster, usize) {
    let long = img.width.max(img.height);
    let f = long.div_ceil(max_side.max(1)).max(1);
    let full = PxRect { x0: 0, y0: 0, x1: img.width, y1: img.height };
    (box_reduce(img, full, f), f)
}

/// Detect transparency and (optionally) a dominant, color-keyed border background.
pub(crate) fn detect_background(r: &Raster, remove_background: bool) -> BgInfo {
    let has_transparency = r.px.iter().any(|p| p[3] < 0.5);
    if !remove_background {
        return BgInfo { has_transparency, bg: None };
    }
    // Border pixels (each once).
    let mut border = Vec::with_capacity(2 * (r.w + r.h));
    for x in 0..r.w {
        border.push(x);
        if r.h > 1 {
            border.push((r.h - 1) * r.w + x);
        }
    }
    for y in 1..r.h.saturating_sub(1) {
        border.push(y * r.w);
        if r.w > 1 {
            border.push(y * r.w + r.w - 1);
        }
    }
    let transparent = border.iter().filter(|&&i| r.px[i][3] < 0.5).count();
    if transparent * 2 >= border.len() {
        // Transparency already is the background.
        return BgInfo { has_transparency, bg: None };
    }
    let opaque: Vec<([f32; 3], Lab)> = border
        .iter()
        .filter(|&&i| r.px[i][3] >= 0.5)
        .map(|&i| {
            let (c, _) = r.straight(i);
            (c, rgb_to_lab(c[0], c[1], c[2]))
        })
        .collect();
    if opaque.is_empty() {
        return BgInfo { has_transparency, bg: None };
    }
    // Most common 5-bit-per-channel bin.
    let key = |c: &[f32; 3]| {
        let q = |v: f32| ((v.clamp(0.0, 255.0) as u32) >> 3) as usize;
        (q(c[0]) << 10) | (q(c[1]) << 5) | q(c[2])
    };
    let mut hist = vec![0u32; 1 << 15];
    for (c, _) in &opaque {
        hist[key(c)] += 1;
    }
    let mut best = 0;
    for (i, &n) in hist.iter().enumerate() {
        if n > hist[best] {
            best = i;
        }
    }
    let seed: Vec<Lab> = opaque.iter().filter(|(c, _)| key(c) == best).map(|(_, l)| *l).collect();
    let mut center = mean_lab(&seed);
    // Refine twice with a fixed radius.
    let mut members: Vec<Lab> = Vec::new();
    for _ in 0..2 {
        members = opaque.iter().map(|(_, l)| *l).filter(|l| l.dist(center) <= 12.0).collect();
        if members.is_empty() {
            return BgInfo { has_transparency, bg: None };
        }
        center = mean_lab(&members);
    }
    let coverage = members.len() as f64 / opaque.len() as f64;
    if coverage < 0.3 {
        return BgInfo { has_transparency, bg: None };
    }
    let var: f32 = members.iter().map(|l| l.dist2(center)).sum::<f32>() / members.len() as f32;
    let tol = (3.0 * var.sqrt() + 7.0).clamp(9.0, 20.0);
    let sigma = var.sqrt();
    BgInfo { has_transparency, bg: Some(Background { lab: center, rgb: lab_to_rgb(center), tol, sigma }) }
}

pub(crate) fn mean_lab(v: &[Lab]) -> Lab {
    if v.is_empty() {
        return Lab::default();
    }
    let n = v.len() as f64;
    let (mut l, mut a, mut b) = (0f64, 0f64, 0f64);
    for c in v {
        l += c.l as f64;
        a += c.a as f64;
        b += c.b as f64;
    }
    Lab::new((l / n) as f32, (a / n) as f32, (b / n) as f32)
}

/// Background mask of an image given per-pixel opacity and colors.
///
/// Transparent pixels are always background. With a color-keyed background, pixels matching
/// the background color that are connected to the image border (through matching or
/// transparent pixels) are background. Enclosed areas of a matching color (letter counters,
/// the inside of a ring) are background only when they have the *same paint* as the border
/// background: their mean color is within `max(1.2, 1.5 σ)` ΔE of it. A slightly different
/// near-background color (a white subject on an off-white page) stays foreground.
pub(crate) fn background_mask(
    w: usize,
    h: usize,
    opaque: &dyn Fn(usize) -> bool,
    color: &dyn Fn(usize) -> Lab,
    bg: Option<&Background>,
) -> Vec<bool> {
    let n = w * h;
    let Some(bg) = bg else {
        return (0..n).map(|i| !opaque(i)).collect();
    };
    let matches: Vec<bool> = (0..n).map(|i| !opaque(i) || bg.matches(color(i))).collect();
    // Flood fill from the border.
    let mut mask = vec![false; n];
    let mut stack: Vec<usize> = Vec::new();
    let seed = |i: usize, mask: &mut Vec<bool>, stack: &mut Vec<usize>| {
        if matches[i] && !mask[i] {
            mask[i] = true;
            stack.push(i);
        }
    };
    for x in 0..w {
        seed(x, &mut mask, &mut stack);
        seed((h - 1) * w + x, &mut mask, &mut stack);
    }
    for y in 0..h {
        seed(y * w, &mut mask, &mut stack);
        seed(y * w + w - 1, &mut mask, &mut stack);
    }
    let flood = |stack: &mut Vec<usize>, mask: &mut Vec<bool>, pred: &dyn Fn(usize) -> bool| {
        let mut visited = Vec::new();
        while let Some(p) = stack.pop() {
            visited.push(p);
            let (x, y) = (p % w, p / w);
            let mut go = |q: usize| {
                if pred(q) && !mask[q] {
                    mask[q] = true;
                    stack.push(q);
                }
            };
            if x > 0 {
                go(p - 1);
            }
            if x + 1 < w {
                go(p + 1);
            }
            if y > 0 {
                go(p - w);
            }
            if y + 1 < h {
                go(p + w);
            }
        }
        visited
    };
    flood(&mut stack, &mut mask, &|q| matches[q]);
    // Enclosed matching components: same paint as the background?
    let same_tol = (1.5 * bg.sigma).max(1.2);
    let mut seen = mask.clone();
    for start in 0..n {
        if !matches[start] || seen[start] {
            continue;
        }
        seen[start] = true;
        let comp = flood(&mut vec![start], &mut seen, &|q| matches[q]);
        let (mut l, mut a, mut b, mut k) = (0f64, 0f64, 0f64, 0usize);
        for &p in &comp {
            if opaque(p) {
                let c = color(p);
                l += c.l as f64;
                a += c.a as f64;
                b += c.b as f64;
                k += 1;
            }
        }
        let same = k == 0
            || Lab::new((l / k as f64) as f32, (a / k as f64) as f32, (b / k as f64) as f32).dist(bg.lab)
                <= same_tol;
        if same {
            for p in comp {
                mask[p] = true;
            }
        }
    }
    mask
}

/// Bounding box of foreground pixels of a raster (opaque and not background).
pub(crate) fn content_bbox(r: &Raster, bg: Option<&Background>) -> Option<PxRect> {
    let lab: Vec<Lab> = (0..r.w * r.h)
        .map(|i| {
            let (c, _) = r.straight(i);
            rgb_to_lab(c[0], c[1], c[2])
        })
        .collect();
    let mask = background_mask(r.w, r.h, &|i| r.px[i][3] >= 0.5, &|i| lab[i], bg);
    let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0usize, 0usize);
    for y in 0..r.h {
        for x in 0..r.w {
            if mask[y * r.w + x] {
                continue;
            }
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x + 1);
            y1 = y1.max(y + 1);
        }
    }
    (x0 < x1 && y0 < y1).then_some(PxRect { x0, y0, x1, y1 })
}

/// The working image: CIELAB colors, opacity and the foreground mask at working resolution.
#[derive(Clone)]
pub(crate) struct Working {
    pub w: usize,
    pub h: usize,
    /// Denoised color per pixel (undefined where not opaque).
    pub lab: Vec<Lab>,
    /// Alpha ≥ 0.5.
    pub opaque: Vec<bool>,
    /// Opaque and not background (see [`background_mask`]).
    pub fg: Vec<bool>,
    pub bg: Option<Background>,
    /// Working pixels per source pixel (> 1 when a small image was enlarged).
    pub upscale: f64,
}

/// Parameters controlling the working resolution.
pub(crate) struct WorkParams {
    /// Final design size of the longest content side (mm).
    pub long_mm: f64,
    /// Target pixel size (mm).
    pub px_mm: f64,
    /// Upper bound of the working longest side (pixels).
    pub max_side: f64,
}

/// Working scale (working pixels per source pixel) for the content box `preview_bbox` of the
/// preview, and the source-pixel crop (content plus a margin of ~3 working pixels).
pub(crate) fn working_box(
    img_size: (usize, usize),
    preview_bbox: PxRect,
    preview_factor: usize,
    params: &WorkParams,
) -> (PxRect, f64) {
    let f = preview_factor.max(1);
    // Content box in source pixels.
    let cx0 = preview_bbox.x0 * f;
    let cy0 = preview_bbox.y0 * f;
    let cx1 = (preview_bbox.x1 * f).min(img_size.0);
    let cy1 = (preview_bbox.y1 * f).min(img_size.1);
    let (cw, ch) = ((cx1 - cx0).max(1) as f64, (cy1 - cy0).max(1) as f64);
    let long_src = cw.max(ch);
    let target_long =
        (params.long_mm / params.px_mm).clamp(MIN_WORK_SIDE, params.max_side).min(long_src * MAX_UPSCALE);
    let scale = target_long / long_src;
    // Margin of ~3 working pixels (at least 1 source pixel) around the content.
    let margin = ((3.0 / scale).ceil() as usize).max(1);
    let crop = PxRect {
        x0: cx0.saturating_sub(margin),
        y0: cy0.saturating_sub(margin),
        x1: (cx1 + margin).min(img_size.0),
        y1: (cy1 + margin).min(img_size.1),
    };
    (crop, scale)
}

/// Build the working image for the content region of `img`. `adjust` (brightness / contrast
/// / sharpen) is applied to the denoised CIELAB colors after the background mask.
pub(crate) fn build_working(
    img: &Decoded,
    preview_bbox: PxRect,
    preview_factor: usize,
    bg: Option<Background>,
    params: &WorkParams,
    adjust: Option<&Adjust>,
) -> Result<(Working, Option<Before>)> {
    let (crop, scale) = working_box((img.width, img.height), preview_bbox, preview_factor, params);
    build_working_region(img, crop, scale, bg, adjust)
}

/// Build the working image for the source-pixel box `crop` of `img` at `scale` working pixels
/// per source pixel.
pub(crate) fn build_working_region(
    img: &Decoded,
    crop: PxRect,
    scale: f64,
    bg: Option<Background>,
    adjust: Option<&Adjust>,
) -> Result<(Working, Option<Before>)> {
    let ww = ((crop.width() as f64 * scale).round() as usize).max(1);
    let wh = ((crop.height() as f64 * scale).round() as usize).max(1);
    if ww * wh > 4_000_000 {
        return Err(Error::Invalid("working image too large".into()));
    }
    // Integer pre-reduction keeps memory bounded, then an exact resample.
    let g = ((1.0 / scale) / 2.0).floor().max(1.0) as usize;
    let reduced = box_reduce(img, crop, g);
    let raster = resample(&reduced, ww, wh);
    drop(reduced);
    Ok(working_from(raster, scale, bg, adjust, DENOISE_SIGMA))
}

/// CIELAB conversion, denoising, the foreground mask and the adjustments of a working raster
/// (`scale` = working pixels per source pixel). Also returns the colors before the adjustments
/// and the tone curve (when there are adjustments).
pub(crate) fn working_from(
    raster: Raster,
    scale: f64,
    bg: Option<Background>,
    adjust: Option<&Adjust>,
    denoise_sigma: f32,
) -> (Working, Option<Before>) {
    let mut w = working_base(raster, scale, bg, denoise_sigma);
    let before = adjust.map(|a| adjust_working(&mut w, a));
    (w, before)
}

/// The working colors before brightness / contrast / sharpen and the tone curve applied: the
/// structure of the artwork (line art, automatic color count) is decided on the colors before
/// the adjustments, which only recolor it.
pub(crate) struct Before {
    pub lab: Vec<Lab>,
    pub tone: Option<Tone>,
}

/// CIELAB conversion, denoising and the foreground mask of a working raster (no adjustments;
/// the live preview keeps this while the adjustment sliders move).
pub(crate) fn working_base(
    raster: Raster,
    scale: f64,
    bg: Option<Background>,
    denoise_sigma: f32,
) -> Working {
    let (ww, wh) = (raster.w, raster.h);
    let n = ww * wh;
    let mut lab = vec![Lab::default(); n];
    let mut opaque = vec![false; n];
    for i in 0..n {
        let (c, a) = raster.straight(i);
        if a >= 0.5 {
            opaque[i] = true;
            lab[i] = rgb_to_lab(c[0], c[1], c[2]);
        }
    }
    let lab = bilateral_sigma(&lab, &opaque, ww, wh, denoise_sigma);
    let bgmask = background_mask(ww, wh, &|i| opaque[i], &|i| lab[i], bg.as_ref());
    let fg: Vec<bool> = (0..n).map(|i| opaque[i] && !bgmask[i]).collect();
    Working { w: ww, h: wh, lab, opaque, fg, bg, upscale: scale }
}

/// Brightness / contrast / sharpen on the denoised colors (noise is not amplified). The
/// background was found on the original colors; its color follows the adjustment. Returns the
/// colors before the adjustment (the automatic color count is decided on them).
pub(crate) fn adjust_working(w: &mut Working, a: &Adjust) -> Before {
    let lab = w.lab.clone();
    let tone = a.apply(&mut w.lab, &w.opaque, &w.fg, w.w, w.h, w.upscale);
    if let (Some(t), Some(b)) = (&tone, &mut w.bg) {
        b.lab = t.apply(b.lab);
        b.rgb = lab_to_rgb(b.lab);
    }
    Before { lab, tone }
}

/// Edge-preserving 5×5 bilateral filter in CIELAB (σs = 1.5 px, σr = 5 ΔE).
/// Transparent pixels neither contribute nor change.
#[cfg(test)]
pub(crate) fn bilateral(lab: &[Lab], opaque: &[bool], w: usize, h: usize) -> Vec<Lab> {
    bilateral_sigma(lab, opaque, w, h, DENOISE_SIGMA)
}

/// Spatial σ (pixels) of the working-image bilateral filter.
pub(crate) const DENOISE_SIGMA: f32 = 1.5;

/// [`bilateral`] with spatial σ `sigma_s` (window 5×5, or 3×3 for σ ≤ 1). The live preview
/// works at a lower resolution than auto-digitize and scales σ with it, so the filter covers
/// the same part of the image.
pub(crate) fn bilateral_sigma(lab: &[Lab], opaque: &[bool], w: usize, h: usize, sigma_s: f32) -> Vec<Lab> {
    let big_r: isize = if sigma_s <= 1.0 { 1 } else { 2 };
    const SIGMA_R: f32 = 5.0;
    const LUT_SCALE: f32 = 4.0;
    let max_d2 = (3.0 * SIGMA_R) * (3.0 * SIGMA_R);
    let lut_len = (max_d2 * LUT_SCALE) as usize + 1;
    let range_lut: Vec<f32> =
        (0..lut_len).map(|i| (-(i as f32 / LUT_SCALE) / (2.0 * SIGMA_R * SIGMA_R)).exp()).collect();
    let mut spatial = [[0f32; 5]; 5];
    for dy in -big_r..=big_r {
        for dx in -big_r..=big_r {
            spatial[(dy + big_r) as usize][(dx + big_r) as usize] =
                (-((dx * dx + dy * dy) as f32) / (2.0 * sigma_s * sigma_s)).exp();
        }
    }
    let mut out = lab.to_vec();
    // Same order of operations as a plain double loop (bit-identical results); slices instead
    // of per-tap index arithmetic and bounds checks.
    let r = big_r as usize;
    for y in 0..h {
        let (ylo, yhi) = (y.saturating_sub(r), (y + r).min(h - 1));
        for x in 0..w {
            let i = y * w + x;
            if !opaque[i] {
                continue;
            }
            let c = lab[i];
            let (xlo, xhi) = (x.saturating_sub(r), (x + r).min(w - 1));
            // Exact shortcut: a uniform window (common in logos) filters to itself.
            let uniform = (ylo..=yhi).all(|yy| {
                let row = yy * w;
                opaque[row + xlo..=row + xhi].iter().all(|&o| o)
                    && lab[row + xlo..=row + xhi].iter().all(|&q| q == c)
            });
            if uniform {
                continue;
            }
            // Sums of l, a, b and the weight as four independent lanes (each in the same order
            // as scalar sums; 1.0 · w = w exactly).
            let mut acc = [0f32; 4];
            for yy in ylo..=yhi {
                let row = yy * w;
                let taps = &spatial[yy + r - y][xlo + r - x..=xhi + r - x];
                let qs = &lab[row + xlo..=row + xhi];
                let os = &opaque[row + xlo..=row + xhi];
                for ((q, &o), &sp) in qs.iter().zip(os).zip(taps) {
                    if !o {
                        continue;
                    }
                    let d2 = c.dist2(*q);
                    if d2 >= max_d2 {
                        continue;
                    }
                    let wgt = sp * range_lut[(d2 * LUT_SCALE) as usize];
                    let v = [q.l, q.a, q.b, 1.0];
                    for k in 0..4 {
                        acc[k] += v[k] * wgt;
                    }
                }
            }
            let [sl, sa, sb, sw] = acc;
            if sw > 0.0 {
                out[i] = Lab::new(sl / sw, sa / sw, sb / sw);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raster_from(w: usize, h: usize, f: impl Fn(usize, usize) -> [f32; 4]) -> Raster {
        let mut px = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                let p = f(x, y);
                px.push([p[0] * p[3], p[1] * p[3], p[2] * p[3], p[3]]);
            }
        }
        Raster { w, h, px }
    }

    #[test]
    fn detects_white_border_background() {
        let r = raster_from(40, 30, |x, y| {
            if (10..30).contains(&x) && (10..20).contains(&y) { [200.0, 0.0, 0.0, 1.0] } else { [255.0; 4] }
        });
        let info = detect_background(&r, true);
        let bg = info.bg.expect("background");
        assert_eq!(bg.rgb, Rgb::new(255, 255, 255));
        assert!(!info.has_transparency);
        let bb = content_bbox(&r, Some(&bg)).unwrap();
        assert_eq!(bb, PxRect { x0: 10, y0: 10, x1: 30, y1: 20 });
    }

    #[test]
    fn transparent_border_means_no_color_key() {
        let r = raster_from(20, 20, |x, _| if x > 5 && x < 15 { [0.0, 0.0, 255.0, 1.0] } else { [0.0; 4] });
        let info = detect_background(&r, true);
        assert!(info.has_transparency);
        assert!(info.bg.is_none());
        assert_eq!(content_bbox(&r, None).unwrap().width(), 9);
    }

    #[test]
    #[ignore = "timing; run with --release -- --ignored --nocapture"]
    fn bilateral_timing_512() {
        let (w, h) = (512, 512);
        let mut rng = crate::quantize::Rng::new(9);
        let lab: Vec<Lab> = (0..w * h)
            .map(|i| {
                let base = if (i % w) < w / 2 { 50.0 } else { 70.0 };
                Lab::new(base + rng.next_f64() as f32 * 6.0, 10.0 + rng.next_f64() as f32 * 4.0, -5.0)
            })
            .collect();
        let opaque = vec![true; w * h];
        let mut best = f64::MAX;
        let mut check = 0f32;
        for _ in 0..5 {
            let t = std::time::Instant::now();
            let out = bilateral(&lab, &opaque, w, h);
            best = best.min(t.elapsed().as_secs_f64() * 1000.0);
            check = out.iter().map(|c| c.l + c.a).sum();
        }
        println!("bilateral 512x512: {best:.1} ms (checksum {check})");
    }

    #[test]
    fn bilateral_keeps_edges_and_smooths_noise() {
        let (w, h) = (10, 10);
        let mut lab = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let noise = if (x + y) % 2 == 0 { 1.5 } else { -1.5 };
                lab.push(if x < 5 {
                    Lab::new(50.0 + noise, 60.0, 40.0)
                } else {
                    Lab::new(30.0, -20.0, -50.0)
                });
            }
        }
        let out = bilateral(&lab, &vec![true; w * h], w, h);
        // Edge stays sharp.
        assert!(out[5 * w + 4].dist(Lab::new(50.0, 60.0, 40.0)) < 2.0);
        assert!(out[5 * w + 5].dist(Lab::new(30.0, -20.0, -50.0)) < 1.0);
        // Noise reduced.
        assert!((out[5 * w + 2].l - 50.0).abs() < 1.0);
    }
}
