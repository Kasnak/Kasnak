//! Decoding (with size limits and EXIF orientation) and resampling.
//!
//! Images are untrusted input: the header is checked before any pixel buffer is allocated
//! (dimension and total-size caps), decoder errors become [`Error`] values, never panics.

use image::{DynamicImage, ImageDecoder, ImageError, ImageReader, Limits};
use kasnak_core::{Error, Result};
use std::io::Cursor;

/// Largest accepted image (total pixels).
pub(crate) const MAX_PIXELS: u64 = 64_000_000;
/// Largest accepted side length (pixels).
pub(crate) const MAX_SIDE: u32 = 32_768;
/// Largest decoder allocation (bytes).
pub(crate) const MAX_ALLOC: u64 = 512 * 1024 * 1024;

/// A decoded image: straight (non-premultiplied) RGBA, 8 bits per channel, row-major.
pub(crate) struct Decoded {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

fn map_image_error(e: ImageError) -> Error {
    match e {
        ImageError::Limits(l) => Error::Invalid(format!("image too large: {l}")),
        ImageError::Unsupported(u) => Error::Unsupported(format!("image: {u}")),
        ImageError::Decoding(d) => Error::Parse(format!("could not decode image: {d}")),
        ImageError::IoError(io) => Error::Parse(format!("could not decode image (truncated?): {io}")),
        other => Error::Parse(format!("could not decode image: {other}")),
    }
}

/// Decode PNG / JPEG / WebP / BMP / GIF bytes into RGBA8, applying EXIF orientation.
pub(crate) fn decode(bytes: &[u8]) -> Result<Decoded> {
    if bytes.is_empty() {
        return Err(Error::Parse("empty image data".into()));
    }
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| Error::Parse(format!("could not read image: {e}")))?;
    if reader.format().is_none() {
        return Err(Error::Unsupported(
            "unrecognised image format (supported: PNG, JPEG, WebP, BMP, GIF)".into(),
        ));
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_ALLOC);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(map_image_error)?;
    let (w, h) = decoder.dimensions();
    check_dimensions(w, h)?;
    if decoder.total_bytes() > MAX_ALLOC {
        return Err(Error::Invalid(format!("image too large: {w}×{h} pixels")));
    }
    let orientation = decoder.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = DynamicImage::from_decoder(decoder).map_err(map_image_error)?;
    img.apply_orientation(orientation);
    let (width, height) = (img.width() as usize, img.height() as usize);
    let rgba = match img {
        DynamicImage::ImageRgba8(buf) => buf.into_raw(),
        other => other.into_rgba8().into_raw(),
    };
    if rgba.len() != width * height * 4 || width == 0 || height == 0 {
        return Err(Error::Parse("decoder returned an inconsistent pixel buffer".into()));
    }
    Ok(Decoded { width, height, rgba })
}

/// Reject empty or oversized dimensions before allocating anything.
pub(crate) fn check_dimensions(w: u32, h: u32) -> Result<()> {
    if w == 0 || h == 0 {
        return Err(Error::Invalid("image has zero width or height".into()));
    }
    if w > MAX_SIDE || h > MAX_SIDE || (w as u64) * (h as u64) > MAX_PIXELS {
        return Err(Error::Invalid(format!(
            "image too large: {w}×{h} pixels (limit {} megapixels, {MAX_SIDE} px per side)",
            MAX_PIXELS / 1_000_000
        )));
    }
    Ok(())
}

/// Floating-point RGBA raster with **premultiplied** color: `[r·a, g·a, b·a, a]`,
/// color in 0..255, alpha in 0..1.
#[derive(Clone)]
pub(crate) struct Raster {
    pub w: usize,
    pub h: usize,
    pub px: Vec<[f32; 4]>,
}

impl Raster {
    /// Straight color (0..255) and alpha of a pixel.
    #[inline]
    pub fn straight(&self, i: usize) -> ([f32; 3], f32) {
        let p = self.px[i];
        if p[3] > 1e-4 { ([p[0] / p[3], p[1] / p[3], p[2] / p[3]], p[3]) } else { ([0.0; 3], 0.0) }
    }
}

/// Pixel rectangle `[x0, x1) × [y0, y1)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PxRect {
    pub x0: usize,
    pub y0: usize,
    pub x1: usize,
    pub y1: usize,
}

impl PxRect {
    pub fn width(&self) -> usize {
        self.x1 - self.x0
    }
    pub fn height(&self) -> usize {
        self.y1 - self.y0
    }
}

/// Average `f×f` blocks of a region of an RGBA8 image (premultiplied, alpha-aware).
/// Partial blocks at the right/bottom edges are averaged over the pixels they contain.
pub(crate) fn box_reduce(img: &Decoded, region: PxRect, f: usize) -> Raster {
    let f = f.max(1);
    let (rw, rh) = (region.width(), region.height());
    let ow = rw.div_ceil(f).max(1);
    let oh = rh.div_ceil(f).max(1);
    let mut px = vec![[0f32; 4]; ow * oh];
    for y in region.y0..region.y1 {
        let oy = (y - region.y0) / f;
        let start = (y * img.width + region.x0) * 4;
        let end = (y * img.width + region.x1) * 4;
        let row = &img.rgba[start..end];
        let orow = &mut px[oy * ow..(oy + 1) * ow];
        for (i, p) in row.as_chunks::<4>().0.iter().enumerate() {
            let a = p[3] as f32 * (1.0 / 255.0);
            let o = &mut orow[i / f];
            o[0] += p[0] as f32 * a;
            o[1] += p[1] as f32 * a;
            o[2] += p[2] as f32 * a;
            o[3] += a;
        }
    }
    for oy in 0..oh {
        let bh = f.min(rh - oy * f);
        for ox in 0..ow {
            let bw = f.min(rw - ox * f);
            let n = (bw * bh) as f32;
            for c in &mut px[oy * ow + ox] {
                *c /= n;
            }
        }
    }
    Raster { w: ow, h: oh, px }
}

/// Filter taps for resampling `src_len` samples to `dst_len` samples with a tent filter
/// (area-like when shrinking, bilinear when enlarging).
fn taps(src_len: usize, dst_len: usize) -> Vec<(usize, Vec<f32>)> {
    let scale = src_len as f64 / dst_len as f64;
    let support = scale.max(1.0);
    (0..dst_len)
        .map(|i| {
            let center = (i as f64 + 0.5) * scale;
            let lo = (center - support).floor().max(0.0) as usize;
            let hi = ((center + support).ceil() as usize).min(src_len);
            let mut w: Vec<f32> = (lo..hi)
                .map(|j| {
                    let d = ((j as f64 + 0.5) - center).abs() / support;
                    (1.0 - d).max(0.0) as f32
                })
                .collect();
            let sum: f32 = w.iter().sum();
            if sum > 0.0 {
                w.iter_mut().for_each(|x| *x /= sum);
                (lo, w)
            } else {
                ((center.floor() as usize).min(src_len - 1), vec![1.0])
            }
        })
        .collect()
}

/// Resample a raster to `nw × nh` (separable tent filter on premultiplied values).
pub(crate) fn resample(src: &Raster, nw: usize, nh: usize) -> Raster {
    let nw = nw.max(1);
    let nh = nh.max(1);
    if nw == src.w && nh == src.h {
        return src.clone();
    }
    let tx = taps(src.w, nw);
    let ty = taps(src.h, nh);
    // Horizontal pass: src.h rows × nw.
    let mut tmp = vec![[0f32; 4]; nw * src.h];
    for y in 0..src.h {
        let row = &src.px[y * src.w..(y + 1) * src.w];
        for (x, (lo, w)) in tx.iter().enumerate() {
            let mut acc = [0f32; 4];
            for (k, wk) in w.iter().enumerate() {
                let p = row[lo + k];
                for c in 0..4 {
                    acc[c] += p[c] * wk;
                }
            }
            tmp[y * nw + x] = acc;
        }
    }
    // Vertical pass.
    let mut out = vec![[0f32; 4]; nw * nh];
    for (y, (lo, w)) in ty.iter().enumerate() {
        let orow = &mut out[y * nw..(y + 1) * nw];
        for (k, wk) in w.iter().enumerate() {
            let srow = &tmp[(lo + k) * nw..(lo + k + 1) * nw];
            for (o, p) in orow.iter_mut().zip(srow) {
                for c in 0..4 {
                    o[c] += p[c] * wk;
                }
            }
        }
    }
    Raster { w: nw, h: nh, px: out }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn box_reduce_averages_with_alpha() {
        // 2×1 image: opaque red + fully transparent green -> one pixel, red with alpha 0.5.
        let img = Decoded { width: 2, height: 1, rgba: vec![255, 0, 0, 255, 0, 255, 0, 0] };
        let r = box_reduce(&img, PxRect { x0: 0, y0: 0, x1: 2, y1: 1 }, 2);
        assert_eq!((r.w, r.h), (1, 1));
        let (c, a) = r.straight(0);
        assert!((a - 0.5).abs() < 1e-6);
        assert!((c[0] - 255.0).abs() < 1e-3 && c[1].abs() < 1e-3);
    }

    #[test]
    fn resample_preserves_constant() {
        let src = Raster { w: 7, h: 5, px: vec![[50.0, 100.0, 150.0, 1.0]; 35] };
        for (w, h) in [(3, 2), (20, 13), (7, 5)] {
            let r = resample(&src, w, h);
            assert_eq!(r.px.len(), w * h);
            for p in &r.px {
                assert!((p[0] - 50.0).abs() < 1e-3 && (p[3] - 1.0).abs() < 1e-5, "{p:?}");
            }
        }
    }

    #[test]
    fn dimension_checks() {
        assert!(check_dimensions(0, 10).is_err());
        assert!(check_dimensions(100_000, 100_000).is_err());
        assert!(check_dimensions(10_000, 10_000).is_err());
        assert!(check_dimensions(4000, 4000).is_ok());
    }
}
