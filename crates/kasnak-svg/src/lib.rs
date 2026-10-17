//! # kasnak-svg
//!
//! SVG import (owned by the **io team**): converts SVG shapes into Kasnak objects.
//! Filled shapes become fill (or satin, if narrow) objects, strokes become run or satin
//! objects, colors become threads. Units are converted to mm.
//!
//! ## Pipeline
//! 1. **Parse** with `roxmltree` (DTD allowed; entity-expansion and node limits) and pre-scan
//!    the XML: reject documents nested deeper than 256 levels or whose `<use>` references
//!    expand to more than a million elements; collect names (`inkscape:label`, `<title>`,
//!    `id`).
//! 2. **Simplify** with `usvg` (no text, no system fonts, external images never loaded):
//!    resolves CSS, `use`, transforms, `viewBox` and units. All shapes become paths in CSS
//!    pixels; Kasnak converts at 96 dpi (`mm = px × 25.4 / 96`). Y points down in both.
//! 3. **Collect** every visible path in document order (= sewing order). An element with a
//!    fill and a stroke yields two objects, in its `paint-order`. Invisible elements
//!    (`display:none`, `visibility:hidden`, zero opacity) are skipped.
//! 4. **Place:** `target_width_mm` scales uniformly (the width includes stroke widths);
//!    `center` moves the drawing's bounding box centre to the design origin.
//! 5. **Classify:**
//!    - *Fills* keep holes as subpaths (Kasnak fills use the even-odd rule). For
//!      `fill-rule="nonzero"`, contours that do not change the filled area are dropped and
//!      partially overlapping same-direction contours are split into separate objects.
//!      A single-contour shape whose equivalent rectangle (same area and perimeter) is
//!      narrower than 5 mm and at least 3× longer than wide becomes an auto satin
//!      (closed path); everything else becomes a tatami fill with rows 45° off the shape's
//!      long axis (45° for round shapes).
//!    - *Strokes* (open or closed paths): width < 0.6 mm → run, 0.6–1 mm → bean
//!      (`repeats: 3`), 1–7 mm → satin centre line with `SatinParams::width` = stroke width,
//!      wider → satin clamped to 7 mm with a note in the name. Closed strokes (and open ones
//!      whose ends meet) stay closed paths for runs. A closed satin *path* would mean "fill
//!      the area", so a closed satin stroke becomes a `Shape::Column` whose closed rails are
//!      the stroke's outer and inner edges (a satin ring); if the stroke is so wide that the
//!      ring's hole closes up, its outer edge is filled instead. A stroke with several
//!      closed subpaths yields one object per ring ("part k of n").
//! 6. **Threads:** one per distinct color in order of first use; gradients use the average
//!    color of their stops, patterns their first solid color; opacity is ignored.
//!
//! ## Not imported (by design)
//! Text (convert text to paths first), raster images, filters, markers' own styling beyond
//! what `usvg` resolves, dash patterns (sewn as continuous lines). Clip paths and masks are
//! ignored — the full shape is imported and its name gets "(clip ignored)".
//!
//! ## Limits
//! Input ≤ 32 MB, ≤ 1 000 000 XML nodes, ≤ 20 000 shapes, ≤ 2 000 000 path nodes, drawing
//! ≤ 10 m (after scaling).
//!
//! ## Frozen public API (do not change signatures without the PM)
//! - [`SvgImportOptions`], [`import_svg`]

#![warn(missing_docs)]

mod classify;
mod convert;
mod geometry;
mod prescan;

use kasnak_core::{Affine, Error, Object, Rect, Result, Rgb, Thread};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use usvg::roxmltree;

pub use classify::{
    BEAN_MIN_STROKE_MM, RUN_MAX_STROKE_MM, SATIN_MAX_FILL_WIDTH_MM, SATIN_MAX_STROKE_MM,
    SATIN_MAX_WIDTH_VARIATION, SATIN_MIN_ELONGATION,
};
pub use convert::MM_PER_PX;

/// Largest accepted SVG document (bytes).
pub const MAX_SVG_BYTES: usize = 32 * 1024 * 1024;
/// Largest accepted size of the imported drawing (mm, after scaling).
pub const MAX_DESIGN_EXTENT_MM: f64 = 10_000.0;
/// Largest accepted number of XML nodes.
pub const MAX_XML_NODES: u32 = 1_000_000;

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
    if let Some(w) = options.target_width_mm
        && !(w.is_finite() && w > 0.0)
    {
        return Err(Error::Invalid(format!("target width must be a positive number of mm (got {w})")));
    }
    if svg.len() > MAX_SVG_BYTES {
        return Err(Error::Invalid(format!(
            "SVG file is too large ({} MB; the limit is {} MB)",
            svg.len().div_ceil(1024 * 1024),
            MAX_SVG_BYTES / (1024 * 1024)
        )));
    }
    let svg = svg.trim_start_matches('\u{feff}');
    prescan::check_raw_depth(svg)?;
    // No entity resolver: external entities are never loaded.
    let xml_options =
        roxmltree::ParsingOptions { allow_dtd: true, nodes_limit: MAX_XML_NODES, ..Default::default() };
    let doc = roxmltree::Document::parse_with_options(svg, xml_options)
        .map_err(|e| Error::Parse(format!("invalid SVG: {e}")))?;
    if !doc.root_element().has_tag_name("svg") {
        return Err(Error::Parse("invalid SVG: the root element is not <svg>".into()));
    }
    let names = prescan::prescan(&doc)?;

    let usvg_options = usvg::Options {
        // Never load external or embedded images (untrusted input, and images are not
        // imported anyway).
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_data: Box::new(|_, _, _| None),
            resolve_string: Box::new(|_, _| None),
        },
        ..usvg::Options::default()
    };
    let tree = usvg::Tree::from_xmltree(&doc, &usvg_options)
        .map_err(|e| Error::Parse(format!("invalid SVG: {e}")))?;
    let (shapes, _stats) = convert::collect(&tree, &names)?;
    if shapes.is_empty() {
        return Err(no_shapes());
    }

    // Placement: uniform scale to the target width, then centre.
    let mut bounds = Rect::EMPTY;
    for s in &shapes {
        let b = s.path.bounds();
        let b = match s.kind {
            convert::PaintKind::Stroke { width_mm } => b.inflate(width_mm / 2.0),
            convert::PaintKind::Fill { .. } => b,
        };
        bounds = bounds.union(&b);
    }
    if bounds.is_empty() || !bounds.min.is_finite() || !bounds.max.is_finite() {
        return Err(no_shapes());
    }
    let scale = match options.target_width_mm {
        Some(w) if bounds.width() > 1e-9 => w / bounds.width(),
        _ => 1.0,
    };
    let (dx, dy) = if options.center {
        let c = bounds.center();
        (-c.x * scale, -c.y * scale)
    } else {
        (0.0, 0.0)
    };
    let place = Affine([scale, 0.0, 0.0, scale, dx, dy]);
    // Absurd sizes would make the stitch generators produce billions of stitches.
    let extent = bounds.width().max(bounds.height()) * scale;
    if !extent.is_finite() || extent > MAX_DESIGN_EXTENT_MM {
        return Err(Error::Invalid(format!(
            "the drawing is too large to embroider ({extent:.0} mm; the limit is {MAX_DESIGN_EXTENT_MM:.0} mm) — \
             set a target width"
        )));
    }

    // Plan every shape first, so a stroke can tell whether its element also produced a fill.
    let planned: Vec<(convert::RawShape, Vec<classify::Planned>)> = shapes
        .into_iter()
        .map(|s| {
            let path = s.path.transform(&place);
            let planned = match s.kind {
                convert::PaintKind::Fill { even_odd } => classify::fill_objects(&path, even_odd),
                convert::PaintKind::Stroke { width_mm } => classify::stroke_objects(&path, width_mm * scale),
            };
            (s, planned)
        })
        .collect();
    let filled: HashSet<usize> = planned
        .iter()
        .filter(|(s, p)| matches!(s.kind, convert::PaintKind::Fill { .. }) && !p.is_empty())
        .map(|(s, _)| s.element)
        .collect();

    let mut threads: Vec<Thread> = Vec::new();
    let mut objects: Vec<Object> = Vec::new();
    for (s, planned) in planned {
        if planned.is_empty() {
            continue;
        }
        let thread = thread_index(&mut threads, s.color);
        let is_stroke = matches!(s.kind, convert::PaintKind::Stroke { .. });
        for p in planned {
            let mut name = match &s.name {
                Some(base) if is_stroke && filled.contains(&s.element) => format!("{base} outline"),
                Some(base) => base.clone(),
                None => format!("{} {}", kind_label(&p.stitch), objects.len() + 1),
            };
            if let Some(note) = &p.note {
                name = format!("{name} ({note})");
            }
            if s.clipped {
                name.push_str(" (clip ignored)");
            }
            objects.push(Object::new(p.shape, p.stitch, thread).with_name(name));
        }
    }
    if objects.is_empty() {
        return Err(no_shapes());
    }
    Ok((objects, threads))
}

fn no_shapes() -> Error {
    Error::Invalid(
        "the SVG contains no shapes to import (text must be converted to paths; images are not imported)"
            .into(),
    )
}

fn kind_label(stitch: &kasnak_core::StitchKind) -> &'static str {
    match stitch {
        kasnak_core::StitchKind::Run(_) => "Run",
        kasnak_core::StitchKind::Satin(_) => "Satin",
        _ => "Fill",
    }
}

/// Index of `color` in `threads`, adding it if new.
fn thread_index(threads: &mut Vec<Thread>, color: Rgb) -> usize {
    if let Some(i) = threads.iter().position(|t| t.color == color) {
        return i;
    }
    threads.push(Thread::new(color, color.to_hex()));
    threads.len() - 1
}
