//! Images for the PDF: JPEG pass-through (DCTDecode), PNG decoded and deflated (with an alpha
//! soft mask), and RGBA renders encoded as JPEG. Untrusted bytes (logos, mock-ups, library
//! thumbnails) are size-checked; anything unreadable is an `Error::Invalid`.

use kasnak_core::{Error, Result};
use kasnak_render::RgbaImage;
use std::io::Cursor;

/// Largest accepted input image (bytes).
pub(crate) const MAX_IMAGE_BYTES: usize = 40 * 1024 * 1024;
/// Largest decoded PNG (bytes of pixel data).
const MAX_DECODED_BYTES: usize = 192 * 1024 * 1024;

/// Pixel layout of decoded samples.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ColorKind {
    Gray,
    Rgb,
    Cmyk,
}

/// An image ready to be written as an image XObject.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PdfImage {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) color: ColorKind,
    /// Encoded samples.
    pub(crate) data: Vec<u8>,
    /// `true` = `DCTDecode` (JPEG), `false` = `FlateDecode`.
    pub(crate) jpeg: bool,
    /// Adobe CMYK JPEGs store inverted values.
    pub(crate) invert_cmyk: bool,
    /// Deflated 8-bit alpha (soft mask), if the image is not opaque.
    pub(crate) alpha: Option<Vec<u8>>,
}

impl PdfImage {
    /// Width / height.
    pub(crate) fn aspect(&self) -> f64 {
        f64::from(self.width) / f64::from(self.height.max(1))
    }
}

/// Deflate (zlib) with a level that keeps large buffers fast.
pub(crate) fn deflate(data: &[u8]) -> Vec<u8> {
    let level = if data.len() > 4 * 1024 * 1024 { 1 } else { 6 };
    miniz_oxide::deflate::compress_to_vec_zlib(data, level)
}

/// Read a PNG or JPEG. Larger images than `max_side` pixels are downscaled (PNG only; JPEG
/// data is embedded as it is).
pub(crate) fn decode(bytes: &[u8], max_side: u32) -> Result<PdfImage> {
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err(Error::Invalid(format!("image is too large ({} bytes)", bytes.len())));
    }
    if bytes.starts_with(&[0xFF, 0xD8]) {
        jpeg(bytes)
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        png(bytes, max_side)
    } else {
        Err(Error::Invalid("image must be PNG or JPEG".into()))
    }
}

/// JPEG pass-through: read the frame header for the size and components.
fn jpeg(bytes: &[u8]) -> Result<PdfImage> {
    let bad = || Error::Invalid("unreadable JPEG".into());
    let mut i = 2;
    let mut adobe = false;
    while i + 4 <= bytes.len() {
        if bytes[i] != 0xFF {
            return Err(bad());
        }
        let marker = bytes[i + 1];
        if marker == 0xFF {
            i += 1;
            continue;
        }
        if marker == 0xD8 || (0xD0..=0xD7).contains(&marker) || marker == 0x01 {
            i += 2;
            continue;
        }
        let len = usize::from(u16::from_be_bytes([bytes[i + 2], bytes[i + 3]]));
        if len < 2 || i + 2 + len > bytes.len() {
            return Err(bad());
        }
        let seg = &bytes[i + 4..i + 2 + len];
        match marker {
            0xEE if seg.starts_with(b"Adobe") => adobe = true,
            0xC0..=0xCF if !matches!(marker, 0xC4 | 0xC8 | 0xCC) => {
                if seg.len() < 6 {
                    return Err(bad());
                }
                let height = u32::from(u16::from_be_bytes([seg[1], seg[2]]));
                let width = u32::from(u16::from_be_bytes([seg[3], seg[4]]));
                let color = match seg[5] {
                    1 => ColorKind::Gray,
                    3 => ColorKind::Rgb,
                    4 => ColorKind::Cmyk,
                    n => return Err(Error::Invalid(format!("JPEG with {n} components is not supported"))),
                };
                if width == 0 || height == 0 {
                    return Err(bad());
                }
                return Ok(PdfImage {
                    width,
                    height,
                    color,
                    data: bytes.to_vec(),
                    jpeg: true,
                    invert_cmyk: adobe && color == ColorKind::Cmyk,
                    alpha: None,
                });
            }
            0xDA | 0xD9 => return Err(bad()),
            _ => {}
        }
        i += 2 + len;
    }
    Err(bad())
}

/// PNG: decode to 8-bit gray / RGB (+ alpha), downscale, deflate.
fn png(bytes: &[u8], max_side: u32) -> Result<PdfImage> {
    let err = |e: png::DecodingError| Error::Invalid(format!("unreadable PNG: {e}"));
    let mut dec = png::Decoder::new_with_limits(Cursor::new(bytes), png::Limits { bytes: MAX_DECODED_BYTES });
    dec.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = dec.read_info().map_err(err)?;
    let size = reader.output_buffer_size().ok_or_else(|| Error::Invalid("PNG is too large".into()))?;
    if size > MAX_DECODED_BYTES {
        return Err(Error::Invalid("PNG is too large".into()));
    }
    let mut buf = vec![0; size];
    let info = reader.next_frame(&mut buf).map_err(err)?;
    let (w, h) = (info.width, info.height);
    let channels = match info.color_type {
        png::ColorType::Grayscale => 1,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        png::ColorType::Indexed => return Err(Error::Invalid("unexpected indexed PNG output".into())),
    };
    let stride = info.line_size;
    let mut pixels = Vec::with_capacity(w as usize * h as usize * channels);
    for row in buf.chunks(stride).take(h as usize) {
        pixels.extend_from_slice(&row[..(w as usize * channels).min(row.len())]);
    }
    let (w, h, pixels) = downscale(w, h, channels, pixels, max_side);
    Ok(from_samples(w, h, channels, &pixels))
}

/// Split interleaved samples into colour and alpha, deflate both (alpha only if not opaque).
fn from_samples(w: u32, h: u32, channels: usize, px: &[u8]) -> PdfImage {
    let has_alpha = channels == 2 || channels == 4;
    let color_ch = if channels <= 2 { 1 } else { 3 };
    let mut color = Vec::with_capacity(w as usize * h as usize * color_ch);
    let mut alpha = Vec::new();
    let mut opaque = true;
    for p in px.chunks_exact(channels) {
        color.extend_from_slice(&p[..color_ch]);
        if has_alpha {
            let a = p[channels - 1];
            opaque &= a == 255;
            alpha.push(a);
        }
    }
    PdfImage {
        width: w,
        height: h,
        color: if color_ch == 1 { ColorKind::Gray } else { ColorKind::Rgb },
        data: deflate(&color),
        jpeg: false,
        invert_cmyk: false,
        alpha: (has_alpha && !opaque).then(|| deflate(&alpha)),
    }
}

/// Area-average downscale so the longer side is at most `max_side` (no-op when smaller).
fn downscale(w: u32, h: u32, ch: usize, px: Vec<u8>, max_side: u32) -> (u32, u32, Vec<u8>) {
    let long = w.max(h);
    if max_side == 0 || long <= max_side {
        return (w, h, px);
    }
    let f = f64::from(long) / f64::from(max_side);
    let nw = ((f64::from(w) / f).round() as u32).max(1);
    let nh = ((f64::from(h) / f).round() as u32).max(1);
    let (sw, sh) = (w as usize, h as usize);
    let mut out = vec![0u8; nw as usize * nh as usize * ch];
    let mut acc = vec![0u32; ch];
    for y in 0..nh as usize {
        let y0 = y * sh / nh as usize;
        let y1 = ((y + 1) * sh / nh as usize).max(y0 + 1).min(sh);
        for x in 0..nw as usize {
            let x0 = x * sw / nw as usize;
            let x1 = ((x + 1) * sw / nw as usize).max(x0 + 1).min(sw);
            acc.iter_mut().for_each(|a| *a = 0);
            for sy in y0..y1 {
                let row = &px[(sy * sw + x0) * ch..(sy * sw + x1) * ch];
                for p in row.chunks_exact(ch) {
                    for (a, v) in acc.iter_mut().zip(p) {
                        *a += u32::from(*v);
                    }
                }
            }
            let n = ((y1 - y0) * (x1 - x0)) as u32;
            let o = (y * nw as usize + x) * ch;
            for (k, a) in acc.iter().enumerate() {
                out[o + k] = ((a + n / 2) / n) as u8;
            }
        }
    }
    (nw, nh, out)
}

/// An opaque render as JPEG (quality 90): small and fast for shaded stitch pictures.
pub(crate) fn from_render(img: &RgbaImage) -> Result<PdfImage> {
    let data = kasnak_render::encode_jpeg(img, 90)?;
    Ok(PdfImage {
        width: img.width,
        height: img.height,
        color: ColorKind::Rgb,
        data,
        jpeg: true,
        invert_cmyk: false,
        alpha: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png_bytes(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
        let img =
            RgbaImage { width: w, height: h, data: rgba.to_vec(), px_per_mm: 1.0, origin_px: (0.0, 0.0) };
        kasnak_render::encode_png(&img).unwrap()
    }

    #[test]
    fn png_with_alpha_gets_a_soft_mask() {
        let mut px = vec![255u8; 4 * 4 * 4];
        px[3] = 0;
        let img = decode(&png_bytes(4, 4, &px), 100).unwrap();
        assert_eq!((img.width, img.height, img.color, img.jpeg), (4, 4, ColorKind::Rgb, false));
        assert!(img.alpha.is_some());
        let opaque = decode(&png_bytes(4, 4, &[200, 200, 200, 255].repeat(16)), 100).unwrap();
        assert!(opaque.alpha.is_none());
        let raw = miniz_oxide::inflate::decompress_to_vec_zlib(&opaque.data).unwrap();
        assert_eq!(raw, vec![200u8; 48]);
    }

    #[test]
    fn large_png_is_downscaled() {
        let img = decode(&png_bytes(300, 100, &vec![90u8; 300 * 100 * 4]), 60).unwrap();
        assert_eq!((img.width, img.height), (60, 20));
        let raw = miniz_oxide::inflate::decompress_to_vec_zlib(&img.data).unwrap();
        assert!(raw.iter().all(|&v| v == 90));
    }

    #[test]
    fn jpeg_header_is_read() {
        let render = RgbaImage {
            width: 9,
            height: 7,
            data: vec![128; 9 * 7 * 4],
            px_per_mm: 1.0,
            origin_px: (0.0, 0.0),
        };
        let jpeg = kasnak_render::encode_jpeg(&render, 80).unwrap();
        let img = decode(&jpeg, 2).unwrap();
        assert_eq!((img.width, img.height, img.color, img.jpeg), (9, 7, ColorKind::Rgb, true));
        assert_eq!(img.data, jpeg, "JPEG is embedded unchanged");
    }

    #[test]
    fn garbage_is_an_error() {
        for bad in [
            &b""[..],
            b"GIF89a....",
            b"\xFF\xD8\xFF",
            b"\x89PNG\r\n\x1a\nxxxx",
            &[0xFF, 0xD8, 0xFF, 0xC0, 0, 1],
        ] {
            assert!(decode(bad, 100).is_err());
        }
        let mut big = vec![0u8; MAX_IMAGE_BYTES + 1];
        big[0] = 0xFF;
        big[1] = 0xD8;
        assert!(decode(&big, 100).is_err());
    }
}
