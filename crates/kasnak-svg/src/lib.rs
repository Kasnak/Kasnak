//! # kasnak-svg
//!
//! SVG import (owned by the **io team**): converts SVG shapes into Kasnak objects.
//! Filled shapes become fill (or satin, if narrow) objects, strokes become run or satin
//! objects, colors become threads. Units are converted to mm.
//!
//! ## Frozen public API (do not change signatures without the PM)
//! - [`SvgImportOptions`], [`import_svg`]

use kasnak_core::{Error, Object, Result, Thread};
use serde::{Deserialize, Serialize};

/// Options for SVG import.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SvgImportOptions {
    /// Scale the whole drawing so its width is this many mm (keeps aspect ratio).
    /// `None` keeps the SVG's own physical size (px at 96 dpi when no units are given).
    pub target_width_mm: Option<f64>,
    /// Center the imported drawing on the design origin.
    pub center: bool,
}

impl Default for SvgImportOptions {
    fn default() -> Self {
        SvgImportOptions { target_width_mm: None, center: true }
    }
}

/// Convert an SVG document to objects. `Object::thread` indexes into the returned thread list.
pub fn import_svg(svg: &str, options: &SvgImportOptions) -> Result<(Vec<Object>, Vec<Thread>)> {
    let _ = (svg, options);
    Err(Error::NotImplemented("kasnak-svg::import_svg"))
}
