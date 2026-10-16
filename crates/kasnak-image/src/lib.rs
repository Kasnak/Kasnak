//! # kasnak-image
//!
//! Auto-digitizing (owned by the **image team**): turns a raster image (PNG/JPEG/WebP/BMP)
//! into editable embroidery objects with classic computer vision — background removal,
//! color reduction (k-means in Lab), region segmentation, contour tracing, simplification,
//! classification (satin / fill / run) and sewing order. No AI provider needed.
//! See `PLAN.md` §6.13.
//!
//! ## Frozen public API (do not change signatures without the PM)
//! - [`AutoDigitizeOptions`], [`auto_digitize`]

use kasnak_core::{Error, Object, Result, Thread};
use serde::{Deserialize, Serialize};

/// Options for auto-digitizing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AutoDigitizeOptions {
    /// Final design width in mm (height follows the aspect ratio).
    pub width_mm: f64,
    /// Maximum number of thread colors (background excluded).
    pub max_colors: usize,
    /// Detect and drop the background color.
    pub remove_background: bool,
    /// 0.0 = simple shapes, 1.0 = keep fine detail.
    pub detail: f64,
    /// Regions smaller than this (mm²) are merged into neighbours or dropped.
    pub min_region_mm2: f64,
    /// Add run-stitch outlines around fills.
    pub outlines: bool,
}

impl Default for AutoDigitizeOptions {
    fn default() -> Self {
        AutoDigitizeOptions {
            width_mm: 80.0,
            max_colors: 6,
            remove_background: true,
            detail: 0.5,
            min_region_mm2: 2.0,
            outlines: false,
        }
    }
}

/// Convert an encoded image to objects (centered on the origin).
/// `Object::thread` indexes into the returned thread list.
pub fn auto_digitize(image_bytes: &[u8], options: &AutoDigitizeOptions) -> Result<(Vec<Object>, Vec<Thread>)> {
    let _ = (image_bytes, options);
    Err(Error::NotImplemented("kasnak-image::auto_digitize"))
}
