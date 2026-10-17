//! Content-addressed assets (PLAN.md D-36): backdrop images kept by the engine outside the
//! design JSON, stored in `.kas` files under `assets/`.

use kasnak_core::{Affine, Backdrop, Error, Point, Result};

/// Largest accepted asset (bytes).
pub const MAX_ASSET_BYTES: usize = 25 * 1024 * 1024;
/// Folder of assets inside `.kas` files.
pub(crate) const KAS_ASSET_PREFIX: &str = "assets/";

/// A supported image: file extension and size in pixels after EXIF orientation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ImageProbe {
    pub ext: &'static str,
    pub width: u32,
    pub height: u32,
}

/// Check that `bytes` are a PNG, JPEG, WebP, BMP or GIF image (format and header; the pixels
/// are not decoded) and return its format and oriented size.
pub(crate) fn probe_image(bytes: &[u8]) -> Result<ImageProbe> {
    use image::{ImageDecoder, ImageFormat, ImageReader, metadata::Orientation};
    let unsupported = || Error::Invalid("not a supported image (PNG, JPEG, WebP, BMP or GIF)".into());
    let reader =
        ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().map_err(|_| unsupported())?;
    let ext = match reader.format() {
        Some(ImageFormat::Png) => "png",
        Some(ImageFormat::Jpeg) => "jpg",
        Some(ImageFormat::WebP) => "webp",
        Some(ImageFormat::Bmp) => "bmp",
        Some(ImageFormat::Gif) => "gif",
        _ => return Err(unsupported()),
    };
    let mut decoder = reader.into_decoder().map_err(|e| Error::Invalid(format!("damaged image: {e}")))?;
    let (w, h) = decoder.dimensions();
    let swap = matches!(
        decoder.orientation().unwrap_or(Orientation::NoTransforms),
        Orientation::Rotate90
            | Orientation::Rotate270
            | Orientation::Rotate90FlipH
            | Orientation::Rotate270FlipH
    );
    let (width, height) = if swap { (h, w) } else { (w, h) };
    if width == 0 || height == 0 {
        return Err(Error::Invalid("the image is empty".into()));
    }
    Ok(ImageProbe { ext, width, height })
}

/// 64-bit FNV-1a hash (stable across platforms and versions).
fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// Content-addressed asset name: `backdrop-<16 hex digits>.<ext>`.
pub(crate) fn content_name(bytes: &[u8], ext: &str) -> String {
    format!("backdrop-{:016x}.{ext}", fnv1a64(bytes))
}

/// Is `name` safe as an asset name (a plain file name)?
pub(crate) fn is_safe_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        && !name.starts_with('.')
}

/// Transform from image pixels (origin top-left, Y down) of an image of `px` size to design
/// coordinates, following the backdrop placement (centre, size, rotation clockwise on screen).
pub(crate) fn pixel_to_design(b: &Backdrop, px: (u32, u32)) -> Option<Affine> {
    let (w, h) = (px.0 as f64, px.1 as f64);
    if !(b.width.is_finite() && b.height.is_finite() && b.width > 0.0 && b.height > 0.0)
        || w <= 0.0
        || h <= 0.0
    {
        return None;
    }
    let rot = if b.rotation_deg.is_finite() { b.rotation_deg.to_radians() } else { 0.0 };
    let t = Affine::translate(-w / 2.0, -h / 2.0)
        .then(&Affine::scale(b.width / w, b.height / h))
        .then(&Affine::rotate(rot))
        .then(&Affine::translate(b.center.x, b.center.y));
    t.0.iter().all(|v| v.is_finite()).then_some(t)
}

/// Pixel of the backdrop image under the design point `p`, if it lies on the image.
pub(crate) fn design_to_pixel(b: &Backdrop, px: (u32, u32), p: Point) -> Option<Point> {
    let q = pixel_to_design(b, px)?.inverse()?.apply(p);
    let inside = q.x >= 0.0 && q.y >= 0.0 && q.x < px.0 as f64 && q.y < px.1 as f64;
    inside.then_some(q)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// 2 × 1 RGB PNG (stored deflate), built by hand.
    pub fn tiny_png() -> Vec<u8> {
        fn crc(data: &[u8]) -> u32 {
            let mut c = 0xFFFF_FFFFu32;
            for &b in data {
                c ^= b as u32;
                for _ in 0..8 {
                    c = if c & 1 != 0 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 };
                }
            }
            !c
        }
        fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
            out.extend_from_slice(&(data.len() as u32).to_be_bytes());
            let mut c = kind.to_vec();
            c.extend_from_slice(data);
            out.extend_from_slice(&c);
            out.extend_from_slice(&crc(&c).to_be_bytes());
        }
        let raw = [0u8, 255, 0, 0, 0, 0, 255];
        let mut z = vec![0x78, 0x01, 1, raw.len() as u8, 0, !(raw.len() as u8), 0xFF];
        z.extend_from_slice(&raw);
        let (mut a, mut s) = (1u32, 0u32);
        for &b in &raw {
            a = (a + b as u32) % 65_521;
            s = (s + a) % 65_521;
        }
        z.extend_from_slice(&((s << 16) | a).to_be_bytes());
        let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&2u32.to_be_bytes());
        ihdr.extend_from_slice(&1u32.to_be_bytes());
        ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
        chunk(&mut png, b"IHDR", &ihdr);
        chunk(&mut png, b"IDAT", &z);
        chunk(&mut png, b"IEND", &[]);
        png
    }

    #[test]
    fn probe_and_names() {
        let png = tiny_png();
        assert_eq!(probe_image(&png).unwrap(), ImageProbe { ext: "png", width: 2, height: 1 });
        assert!(probe_image(b"not an image").is_err());
        assert!(probe_image(&png[..20]).is_err());
        let n = content_name(&png, "png");
        assert!(n.starts_with("backdrop-") && n.ends_with(".png") && n.len() == "backdrop-".len() + 16 + 4);
        assert_eq!(n, content_name(&png, "png"), "content-addressed");
        assert!(is_safe_name(&n));
        assert!(!is_safe_name("../x.png") && !is_safe_name("a/b.png") && !is_safe_name(""));
    }

    #[test]
    fn placement_mapping() {
        let b = Backdrop {
            asset: "x.png".into(),
            center: Point::new(10.0, 20.0),
            width: 100.0,
            height: 50.0,
            rotation_deg: 0.0,
            ..Default::default()
        };
        let px = (200, 100);
        assert_eq!(design_to_pixel(&b, px, Point::new(10.0, 20.0)), Some(Point::new(100.0, 50.0)));
        assert_eq!(design_to_pixel(&b, px, Point::new(-40.0, -5.0)), Some(Point::new(0.0, 0.0)));
        assert_eq!(design_to_pixel(&b, px, Point::new(70.0, 20.0)), None, "outside");
        // Rotated by 90° clockwise: the image's +x axis points down the screen (+y).
        let r = Backdrop { rotation_deg: 90.0, ..b.clone() };
        let q = design_to_pixel(&r, px, Point::new(10.0, 30.0)).unwrap();
        assert!(q.dist(Point::new(120.0, 50.0)) < 1e-9, "{q:?}");
        // Round trip.
        let t = pixel_to_design(&r, px).unwrap();
        let p = t.apply(Point::new(37.0, 81.0));
        assert!(design_to_pixel(&r, px, p).unwrap().dist(Point::new(37.0, 81.0)) < 1e-9);
        assert!(pixel_to_design(&Backdrop { width: 0.0, ..b }, px).is_none());
    }
}
