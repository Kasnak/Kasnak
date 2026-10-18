//! Image-dialog calls of the engine (wave K1, D-46; owned by the image team).
//!
//! [`Engine::preview_colors`] forwards to `kasnak_image::preview_colors`: the color-reduced
//! image exactly as auto-digitize would see it (crop, brightness / contrast / sharpen,
//! background removal, `max_colors`, thread-chart matching), for a live preview while the
//! user moves the sliders. It needs no document, so it is an associated function.

use crate::Engine;
use kasnak_core::Result;
use kasnak_image::AutoDigitizeOptions;

pub use kasnak_image::{ColorPreview, CropRect, RegionMode};

impl Engine {
    /// Color-reduction preview of an image for the auto-digitize dialog (see
    /// `kasnak_image::preview_colors`): a PNG of at most 512 px per side with the background
    /// transparent, the final colors (largest area first) and, with `thread_chart`, the thread
    /// names. Fast enough to call on every slider change (the decoded image and intermediate
    /// rasters of the last image are cached).
    pub fn preview_colors(image: &[u8], options: &AutoDigitizeOptions) -> Result<ColorPreview> {
        kasnak_image::preview_colors(image, options)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 64×64 PNG: red square on white.
    fn png() -> Vec<u8> {
        let mut img = image::RgbaImage::from_pixel(64, 64, image::Rgba([255, 255, 255, 255]));
        for y in 16..48 {
            for x in 16..48 {
                img.put_pixel(x, y, image::Rgba([220, 30, 30, 255]));
            }
        }
        let mut out = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
        out
    }

    #[test]
    fn preview_colors_forwards_to_the_image_crate() {
        let p = Engine::preview_colors(&png(), &AutoDigitizeOptions::default()).unwrap();
        assert_eq!(p.palette.len(), 1);
        assert!(p.width_px > 0 && p.width_px == p.height_px);
        assert!(Engine::preview_colors(b"not an image", &AutoDigitizeOptions::default()).is_err());
    }
}
