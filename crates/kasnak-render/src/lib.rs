//! # kasnak-render
//!
//! Offscreen rendering of stitch patterns to PNG (owned by the **io team**): used by the CLI
//! preview, `.kas` thumbnails, production sheets and AI vision prompts. Flat mode draws
//! colored lines; realistic mode draws shaded thread.
//!
//! ## Frozen public API (do not change signatures without the PM)
//! - [`RenderOptions`], [`render_png`]

use kasnak_core::{Error, Result, Rgb, StitchPattern};
use serde::{Deserialize, Serialize};

/// Options for PNG rendering.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RenderOptions {
    /// Maximum image width in pixels (aspect ratio is kept).
    pub width_px: u32,
    /// Maximum image height in pixels.
    pub height_px: u32,
    /// Background color; `None` = transparent.
    pub background: Option<Rgb>,
    /// Shaded thread look instead of flat lines.
    pub realistic: bool,
    /// Draw jumps as thin dashed lines.
    pub show_jumps: bool,
    /// Empty margin around the design (pixels).
    pub padding_px: u32,
}

impl Default for RenderOptions {
    fn default() -> Self {
        RenderOptions {
            width_px: 800,
            height_px: 800,
            background: Some(Rgb::new(255, 255, 255)),
            realistic: true,
            show_jumps: false,
            padding_px: 16,
        }
    }
}

/// Render a pattern to PNG bytes.
pub fn render_png(pattern: &StitchPattern, options: &RenderOptions) -> Result<Vec<u8>> {
    let _ = (pattern, options);
    Err(Error::NotImplemented("kasnak-render::render_png"))
}
