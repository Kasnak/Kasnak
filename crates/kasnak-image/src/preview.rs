//! Live color-reduction preview for the image dialog (wave K1, AD-04).
//!
//! [`preview_colors`] runs the color half of [`crate::auto_digitize`] — crop, brightness /
//! contrast / sharpen, background removal, line-art separation, color reduction with
//! `max_colors`, thread-chart matching, small-region merging — on a working image of at most
//! [`PREVIEW_MAX_SIDE`] px per side and [`PREVIEW_MAX_PIXELS`] in all, and paints every pixel
//! with its final color (line art in its line color, background transparent). The background
//! and the content box are found on the same 1024 px raster as in auto-digitize (adjustments do
//! not change them); the working image is that raster resampled to the preview size
//! (auto-digitize resamples the content from the full image to 300–1200 px), so the analysis is
//! the same at a lower resolution, with the same thresholds in millimetres and the denoising
//! radius scaled to the resolution. When auto-digitize itself works at the preview resolution
//! the working images match.
//!
//! It is called on every slider change, so intermediate results of the last image are cached
//! (one image, up to [`CACHE_MAX_PIXELS`]): the decoded image, the 1024 px raster of the crop,
//! background and content box, and the denoised working image *before* the adjustments (they
//! are applied to a copy on every call). A brightness / contrast / sharpen / color / chart
//! change therefore only re-runs the adjustment and the color analysis. Timings:
//! `docs/engine/auto-digitize.md`.

use crate::color::lab_to_rgb;
use crate::lineart::LineArtLayer;
use crate::prepare::{self, Background, PREVIEW_SIDE, WorkParams, Working};
use crate::raster::{self, Decoded, PxRect, Raster};
use crate::{
    Adjust, AutoDigitizeOptions, ChartMatcher, ColorPreview, DigitizeStyle, LineArtMode, Settings, adjust,
    analyze_colors, contour_index, detect_line_art, line_color_indices, no_content,
};
use kasnak_core::{Error, Result};
use kasnak_threads::ThreadChart;
use std::sync::{Arc, Mutex};

/// Longest side of the preview image (pixels).
pub const PREVIEW_MAX_SIDE: usize = 512;
/// Largest preview image (pixels): 512 × 390, or 447 × 447 for a square image. Keeps a
/// slider-driven call well under 150 ms.
pub const PREVIEW_MAX_PIXELS: usize = 200_000;
/// Largest decoded image kept for the next call (pixels; 12 MP = 48 MB).
const CACHE_MAX_PIXELS: usize = 12_000_000;

/// What the unadjusted working image depends on besides the crop.
#[derive(Clone, Copy, PartialEq)]
struct WorkKey {
    ww: usize,
    wh: usize,
    scale: u64,
    sigma: u32,
    remove_background: bool,
}

/// Intermediate results for the last image (all for the same bytes).
struct Cache {
    bytes: Vec<u8>,
    decoded: Arc<Decoded>,
    /// Crop box (`None` = whole image) of the entries below.
    crop: Option<PxRect>,
    /// Unadjusted 1024 px raster of the cropped image, its reduction factor, the cropped
    /// image size and a ≤ 512 px copy (for the content box).
    pv: Option<Arc<PreviewRasters>>,
    /// Background and content box (in `pv` pixels) with and without background removal.
    bg: [Option<(Option<Background>, PxRect)>; 2],
    /// Denoised working image before adjustments.
    work: Option<(WorkKey, Arc<Working>)>,
    /// Line art found at a higher resolution than the preview (see [`preview_lines`]).
    lines: Option<(LinesKey, Arc<Option<LineArtLayer>>)>,
}

/// What the high-resolution line-art layer depends on besides the crop.
#[derive(Clone, Copy, PartialEq)]
struct LinesKey {
    work: WorkKey,
    width_mm: u64,
    detail: u64,
    aspect: u64,
    line_art: LineArtMode,
    style: DigitizeStyle,
}

/// The background-detection raster of the crop and what is derived from it.
struct PreviewRasters {
    pv: Raster,
    factor: usize,
    size: (usize, usize),
    small: Option<Raster>,
}

static CACHE: Mutex<Option<Cache>> = Mutex::new(None);

fn with_cache<T>(f: impl FnOnce(&mut Option<Cache>) -> T) -> Option<T> {
    CACHE.lock().ok().map(|mut g| f(&mut g))
}

/// The decoded image for `bytes` (from the cache, or decoded and cached).
fn decoded_for(bytes: &[u8]) -> Result<Arc<Decoded>> {
    let hit = with_cache(|c| c.as_ref().filter(|c| c.bytes.as_slice() == bytes).map(|c| c.decoded.clone()));
    if let Some(Some(d)) = hit {
        return Ok(d);
    }
    let d = Arc::new(raster::decode(bytes)?);
    with_cache(|c| {
        *c = (d.width * d.height <= CACHE_MAX_PIXELS).then(|| Cache {
            bytes: bytes.to_vec(),
            decoded: d.clone(),
            crop: None,
            pv: None,
            bg: [None, None],
            work: None,
            lines: None,
        })
    });
    Ok(d)
}

/// Run `f` on the cache entry of `decoded` (only while it is still the cached image).
fn entry<T>(decoded: &Arc<Decoded>, f: impl FnOnce(&mut Cache) -> T) -> Option<T> {
    with_cache(|c| c.as_mut().filter(|c| Arc::ptr_eq(&c.decoded, decoded)).map(f)).flatten()
}

/// The color-reduced image as [`crate::auto_digitize`] would see it, for a live preview
/// while the user changes crop, adjustments, colors or the thread chart.
///
/// The PNG covers the whole (cropped) image at the aspect ratio of the crop, longest side ≤
/// 512 px; background pixels are transparent. `palette` lists the final colors (largest area
/// first; the contour color last when `outlines` is on), `thread_names` the matching chart
/// threads when `thread_chart` is set. Errors are those of `auto_digitize` (including
/// "nothing to digitize" when nothing is left after background removal).
pub fn preview_colors(image: &[u8], options: &AutoDigitizeOptions) -> Result<ColorPreview> {
    preview_colors_with_chart(image, options, None)
}

/// [`preview_colors`] matching the colors to `chart` (a resolved chart, e.g. one of the
/// user's own) instead of the built-in chart named by `options.thread_chart`, which is then
/// ignored. `None` = as `preview_colors`.
pub fn preview_colors_with_chart(
    image: &[u8],
    options: &AutoDigitizeOptions,
    chart: Option<&ThreadChart>,
) -> Result<ColorPreview> {
    let s = Settings::new(options)?;
    let chart = ChartMatcher::resolve(options.thread_chart.as_deref(), chart)?;
    let adjust = Adjust::new(options.brightness, options.contrast, options.sharpen);
    let decoded = decoded_for(image)?;
    let crop = match &options.crop {
        Some(c) => Some(adjust::crop_box(c, decoded.width, decoded.height)?),
        None => None,
    };
    if s.style == DigitizeStyle::Portrait {
        #[cfg(feature = "portrait-model")]
        {
            let cropped = crop.map(|r| adjust::crop(&decoded, r));
            let img: &Decoded = cropped.as_ref().unwrap_or(&decoded);
            return crate::portrait::preview(img, &s, adjust.as_ref(), chart.as_ref());
        }
        #[cfg(not(feature = "portrait-model"))]
        return Err(crate::portrait_unavailable());
    }

    // Unadjusted 1024 px raster of the crop (as auto_digitize builds it).
    let cached_pv = entry(&decoded, |c| if c.crop == crop { c.pv.clone() } else { None }).flatten();
    let pv = match cached_pv {
        Some(p) => p,
        None => {
            let cropped = crop.map(|r| adjust::crop(&decoded, r));
            let img: &Decoded = cropped.as_ref().unwrap_or(&decoded);
            let (r, f) = prepare::preview(img, PREVIEW_SIDE);
            let k = r.w.max(r.h).div_ceil(PREVIEW_MAX_SIDE).max(1);
            let small = (k > 1).then(|| raster::resample(&r, r.w.div_ceil(k), r.h.div_ceil(k)));
            let p = Arc::new(PreviewRasters { pv: r, factor: f, size: (img.width, img.height), small });
            entry(&decoded, |c| {
                c.crop = crop;
                c.pv = Some(p.clone());
                c.bg = [None, None];
                c.work = None;
                c.lines = None;
            });
            p
        }
    };
    let (pv_raster, factor, (img_w, img_h)) = (&pv.pv, pv.factor, pv.size);

    // Background exactly as auto_digitize finds it (same raster; adjustments do not change it),
    // and the content box (it sets auto_digitize's working scale) on the ≤ 512 px copy.
    let rb = s.remove_background as usize;
    let cached_bg = entry(&decoded, |c| c.bg[rb]).flatten();
    let (bg, bbox) = match cached_bg {
        Some(v) => v,
        None => {
            let bg = prepare::detect_background(pv_raster, s.remove_background).bg;
            let small = pv.small.as_ref().unwrap_or(pv_raster);
            let sb = prepare::content_bbox(small, bg.as_ref()).ok_or_else(no_content)?;
            let (fx, fy) = (pv_raster.w as f64 / small.w as f64, pv_raster.h as f64 / small.h as f64);
            let bbox = PxRect {
                x0: (sb.x0 as f64 * fx).floor() as usize,
                y0: (sb.y0 as f64 * fy).floor() as usize,
                x1: ((sb.x1 as f64 * fx).ceil() as usize).min(pv_raster.w),
                y1: ((sb.y1 as f64 * fy).ceil() as usize).min(pv_raster.h),
            };
            entry(&decoded, |c| c.bg[rb] = Some((bg, bbox)));
            (bg, bbox)
        }
    };
    let aspect = bbox.height() as f64 / bbox.width().max(1) as f64;
    let params =
        WorkParams { long_mm: s.width_mm * aspect.max(1.0), px_mm: s.px_target_mm(), max_side: s.max_side() };
    // auto_digitize's working scale, limited so the whole image fits the preview size.
    let (_, scale_d) = prepare::working_box((img_w, img_h), bbox, factor, &params);
    let scale = scale_d
        .min(PREVIEW_MAX_SIDE as f64 / img_w.max(img_h) as f64)
        .min((PREVIEW_MAX_PIXELS as f64 / (img_w as f64 * img_h as f64)).sqrt());
    let ww = ((img_w as f64 * scale).round() as usize).clamp(1, PREVIEW_MAX_SIDE);
    let wh = ((img_h as f64 * scale).round() as usize).clamp(1, PREVIEW_MAX_SIDE);

    // Working image: resampled from the 1024 px raster (no second pass over the full image),
    // converted, denoised (σ scaled with the resolution, so the filter covers the same part of
    // the image as auto_digitize's; 3×3 window below σ = 1) and masked — cached, as it does not
    // depend on the adjustments — then adjusted like auto_digitize's.
    let sigma = prepare::DENOISE_SIGMA * (scale / scale_d).min(1.0) as f32;
    let key = WorkKey {
        ww,
        wh,
        scale: scale.to_bits(),
        sigma: sigma.to_bits(),
        remove_background: s.remove_background,
    };
    let cached_work =
        entry(&decoded, |c| c.work.as_ref().filter(|(k, _)| *k == key).map(|(_, w)| w.clone())).flatten();
    let base = match cached_work {
        Some(w) => w,
        None => {
            let w = Arc::new(prepare::working_base(raster::resample(pv_raster, ww, wh), scale, bg, sigma));
            entry(&decoded, |c| c.work = Some((key, w.clone())));
            w
        }
    };
    // Line art: strokes thinner than a preview pixel would vanish, so they are found at the
    // resolution of the background raster (at most auto_digitize's), on the colors before the
    // adjustments (as auto_digitize does), cached, and drawn into the preview.
    let scale_l = scale_d.min(1.0 / factor as f64);
    let lines = (scale_l > 1.25 * scale).then(|| {
        let wl = ((img_w as f64 * scale_l).round() as usize).clamp(1, pv_raster.w.max(1));
        let hl = ((img_h as f64 * scale_l).round() as usize).clamp(1, pv_raster.h.max(1));
        let sigma_l = prepare::DENOISE_SIGMA * (scale_l / scale_d).min(1.0) as f32;
        let wkey = WorkKey {
            ww: wl,
            wh: hl,
            scale: scale_l.to_bits(),
            sigma: sigma_l.to_bits(),
            remove_background: s.remove_background,
        };
        let key = LinesKey {
            work: wkey,
            width_mm: s.width_mm.to_bits(),
            detail: s.detail.to_bits(),
            aspect: aspect.to_bits(),
            line_art: s.line_art,
            style: s.style,
        };
        let cached = entry(&decoded, |c| c.lines.as_ref().filter(|(k, _)| *k == key).map(|(_, l)| l.clone()));
        let layer = match cached.flatten() {
            Some(l) => l,
            None => {
                let work_l = prepare::working_base(raster::resample(pv_raster, wl, hl), scale_l, bg, sigma_l);
                let layer = Arc::new(fg_width(&work_l).and_then(|fw| {
                    let px_est = s.width_mm / fw as f64;
                    detect_line_art(&s, &work_l, px_est, s.width_mm * (1.0 + aspect))
                }));
                entry(&decoded, |c| c.lines = Some((key, layer.clone())));
                layer
            }
        };
        layer.as_ref().as_ref().map(|l| downsample_lines(l, (wl, hl), (ww, wh)))
    });
    drop(pv);
    let mut work: Working = (*base).clone();
    drop(base);
    let raw = adjust.as_ref().map(|a| prepare::adjust_working(&mut work, a));

    let a = analyze_colors(s, work, raw, lines, aspect, chart.as_ref())?;
    let mut centers = a.centers.clone();
    let line_idx = line_color_indices(a.line_layer.as_ref(), &a.seg, &mut centers, a.s.k, chart.as_ref());
    let contour = contour_index(&a.s, a.line_layer.as_ref(), &mut centers, chart.as_ref());

    // Final color per color index (chart thread colors when matched); `key_of` merges indices
    // on the same thread.
    let thread_of: Vec<Option<usize>> =
        centers.iter().map(|&c| chart.as_ref().map(|m| m.nearest(c))).collect();
    let rgb_of = |c: usize| match (thread_of[c], &chart) {
        (Some(t), Some(m)) => m.threads[t].color,
        _ => lab_to_rgb(centers[c]),
    };
    let key_of = |c: usize| thread_of[c].map_or(c, |t| usize::MAX / 2 + t);
    let (w, h) = (a.w, a.h);
    let mut rgba = vec![0u8; w * h * 4];
    let rgb: Vec<[u8; 4]> = (0..centers.len()).map(rgb_of).map(|c| [c.r, c.g, c.b, 255]).collect();
    let mut count = vec![0usize; centers.len()];
    for (i, px) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let c = match &a.line_layer {
            Some(l) if l.mask[i] => line_idx.get(l.labels[i] as usize).copied(),
            _ => {
                let r = &a.seg.regions[a.seg.id[i] as usize];
                (!r.is_bg()).then_some(r.color as usize)
            }
        };
        let Some(c) = c.filter(|&c| c < rgb.len()) else { continue };
        px.copy_from_slice(&rgb[c]);
        count[c] += 1;
    }
    // (key, color index, pixel count) per final color, largest first.
    let mut keys: Vec<(usize, usize, usize)> = Vec::new();
    for (c, &n) in count.iter().enumerate().filter(|(_, n)| **n > 0) {
        let k = key_of(c);
        match keys.iter_mut().find(|e| e.0 == k) {
            Some(e) => e.2 += n,
            None => keys.push((k, c, n)),
        }
    }
    if keys.is_empty() {
        return Err(no_content());
    }
    keys.sort_by(|x, y| y.2.cmp(&x.2).then(x.0.cmp(&y.0)));
    if let Some(c) = contour
        && !keys.iter().any(|e| e.0 == key_of(c))
    {
        keys.push((key_of(c), c, 0));
    }
    let palette = keys.iter().map(|e| rgb_of(e.1).to_hex()).collect();
    let thread_names = match &chart {
        Some(m) => keys.iter().filter_map(|e| thread_of[e.1].map(|t| m.threads[t].name.clone())).collect(),
        None => Vec::new(),
    };
    Ok(ColorPreview {
        png: encode_png(&rgba, w, h)?,
        width_px: w as u32,
        height_px: h as u32,
        palette,
        thread_names,
    })
}

/// Width (pixels) of the foreground of a working image.
fn fg_width(work: &Working) -> Option<usize> {
    let (mut x0, mut x1) = (usize::MAX, 0);
    for (i, &f) in work.fg.iter().enumerate() {
        if f {
            x0 = x0.min(i % work.w);
            x1 = x1.max(i % work.w + 1);
        }
    }
    (x0 < x1).then_some(x1 - x0)
}

/// A line-art layer found at `from` resolution, at `to` resolution: a pixel is line art when
/// at least a quarter of the high-resolution pixels it covers are (so a one-pixel line stays
/// visible), with their most frequent line color.
fn downsample_lines(l: &LineArtLayer, from: (usize, usize), to: (usize, usize)) -> LineArtLayer {
    let ((fw, fh), (tw, th)) = (from, to);
    let mut mask = vec![false; tw * th];
    let mut labels = vec![u8::MAX; tw * th];
    for y in 0..th {
        let (y0, y1) = (y * fh / th, ((y + 1) * fh).div_ceil(th).min(fh));
        for x in 0..tw {
            let (x0, x1) = (x * fw / tw, ((x + 1) * fw).div_ceil(tw).min(fw));
            let mut votes = [0usize; 4];
            let mut n = 0;
            for yy in y0..y1 {
                for xx in x0..x1 {
                    let i = yy * fw + xx;
                    if l.mask[i] {
                        votes[(l.labels[i] as usize).min(3)] += 1;
                        n += 1;
                    }
                }
            }
            let area = (x1 - x0).max(1) * (y1 - y0).max(1);
            if n > 0 && 4 * n >= area {
                let best = (0..4).max_by_key(|&k| (votes[k], std::cmp::Reverse(k))).unwrap_or(0);
                mask[y * tw + x] = true;
                labels[y * tw + x] = best as u8;
            }
        }
    }
    LineArtLayer {
        mask,
        labels,
        colors: l.colors.clone(),
        length_px: l.length_px * tw as f64 / fw.max(1) as f64,
    }
}

/// RGBA8 → PNG (fast compression; the reduced image has few colors and compresses well).
pub(crate) fn encode_png(rgba: &[u8], w: usize, h: usize) -> Result<Vec<u8>> {
    use image::ImageEncoder;
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    let mut out = Vec::new();
    PngEncoder::new_with_quality(&mut out, CompressionType::Fast, FilterType::Sub)
        .write_image(rgba, w as u32, h as u32, image::ExtendedColorType::Rgba8)
        .map_err(|e| Error::Other(format!("could not encode the preview PNG: {e}")))?;
    Ok(out)
}
