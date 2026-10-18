//! PDF / Adobe Illustrator vector import (IO-02). See `docs/formats/vector.md`.
//!
//! A small, self-contained PDF reader written for this purpose (no PDF library): it reads
//! the first page's vector paths and hands them to the same placement and classification
//! steps as the SVG import, so a PDF of an artwork imports like the SVG of the same artwork.
//!
//! - **Structure:** classic and stream cross-references (also hybrid and incremental
//!   files), object streams, and a recovery scan for damaged files; encrypted files are
//!   refused. Filters: Flate (PNG / TIFF predictors), LZW, ASCIIHex, ASCII85, RunLength.
//! - **Content:** `q`/`Q`, `cm` (nested), `w`, `gs` (line width, opacity), path operators
//!   (`m l c v y h re`), painting (`S s f F f* B B* b b* n`), clipping (`W W*`, bounding box
//!   only: shapes reaching outside get "(clip ignored)"), colours in every colour space,
//!   pattern and `sh` gradients (average colour), Form XObjects (`Do`, with `/Matrix`), and
//!   optional content (layers that are off are skipped). Text and images are not imported.
//! - **Units:** PDF points (1/72 in, × `/UserUnit`) to mm; Y flipped; the page's crop box
//!   top-left is the origin and `/Rotate` is applied, so the drawing looks like the page.
//! - **Adobe Illustrator:** `.ai` files saved with PDF compatibility (the default) are PDFs
//!   and are read like any PDF; PostScript-only `.ai` / `.eps` files are refused with a hint.
//!
//! ## Limits
//! Input ≤ 128 MB, ≤ 256 MB decompressed in total, ≤ 20 000 000 content operators,
//! Form XObjects nested ≤ 32 deep, objects ≤ 64 deep, plus the SVG import's limits on
//! shapes, nodes and drawing size.

mod color;
mod content;
mod doc;
mod filter;
mod parse;

pub(crate) use content::HAIRLINE_MM;

use crate::SvgImportOptions;
use kasnak_core::{Affine, Error, Object, Result, Thread};

/// Largest accepted PDF / AI file (bytes).
pub const MAX_PDF_BYTES: usize = 128 * 1024 * 1024;

/// Convert the vector paths of the first page of a PDF (or a PDF-compatible Adobe Illustrator
/// file) to objects, exactly like [`crate::import_svg`]: filled paths become fill (or satin)
/// objects, strokes become run, bean or satin objects by width, colours become threads.
/// `Object::thread` indexes into the returned thread list.
pub fn import_pdf(bytes: &[u8], options: &SvgImportOptions) -> Result<(Vec<Object>, Vec<Thread>)> {
    if let Some(w) = options.target_width_mm
        && !(w.is_finite() && w > 0.0)
    {
        return Err(Error::Invalid(format!("target width must be a positive number of mm (got {w})")));
    }
    if bytes.len() > MAX_PDF_BYTES {
        return Err(Error::Invalid(format!(
            "PDF file is too large ({} MB; the limit is {} MB)",
            bytes.len().div_ceil(1024 * 1024),
            MAX_PDF_BYTES / (1024 * 1024)
        )));
    }
    let head = &bytes[..bytes.len().min(1024)];
    if doc::find(head, b"%PDF-").is_none() {
        let ps = head.starts_with(b"%!PS") || head.starts_with(&[0xC5, 0xD0, 0xD3, 0xC6]);
        return Err(if ps {
            Error::Unsupported(
                "this is a PostScript Illustrator / EPS file, which cannot be read; in Illustrator save it \
                 with \"Create PDF Compatible File\" on, or export it as PDF or SVG"
                    .into(),
            )
        } else {
            Error::Parse("not a PDF file (no %PDF header)".into())
        });
    }
    let mut doc = doc::Doc::open(bytes)?;
    let page = doc.first_page()?;
    let hidden = doc.hidden_layers().unwrap_or_default();
    let ctm = page_matrix(page.area, page.rotate, page.user_unit);
    let mut it = content::Interp::new(&mut doc, hidden);
    it.run_page(&page.contents, &page.resources, ctm)?;
    let text = it.stats.text > 0;
    let shapes = std::mem::take(&mut it.shapes);
    crate::place_and_classify(shapes, options, if text { no_shapes_text } else { no_shapes })
}

/// Default user space of the page to design mm: crop box top-left at the origin, Y down,
/// page rotation applied.
fn page_matrix(area: [f64; 4], rotate: i64, user_unit: f64) -> Affine {
    let k = 25.4 / 72.0 * user_unit;
    let [x0, y0, x1, y1] = area;
    match rotate {
        90 => Affine([0.0, k, k, 0.0, -k * y0, -k * x0]),
        180 => Affine([-k, 0.0, 0.0, k, k * x1, -k * y0]),
        270 => Affine([0.0, -k, -k, 0.0, k * y1, k * x1]),
        _ => Affine([k, 0.0, 0.0, -k, -k * x0, k * y1]),
    }
}

fn no_shapes() -> Error {
    Error::Invalid("the PDF contains no vector shapes to import (images are not imported)".into())
}

fn no_shapes_text() -> Error {
    Error::Invalid(
        "the PDF contains no vector shapes to import — its text must be converted to outlines first \
         (images are not imported)"
            .into(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use kasnak_core::Point;

    #[test]
    fn page_rotation() {
        let area = [0.0, 0.0, 72.0, 144.0]; // 1 in × 2 in
        let m = page_matrix(area, 0, 1.0);
        assert!(m.apply(Point::new(0.0, 144.0)).dist(Point::new(0.0, 0.0)) < 1e-9, "top-left");
        assert!(m.apply(Point::new(72.0, 0.0)).dist(Point::new(25.4, 50.8)) < 1e-9);
        // Rotated 90° clockwise: the page shows 2 in wide, 1 in high; top-left goes to top-right.
        let m = page_matrix(area, 90, 1.0);
        assert!(m.apply(Point::new(0.0, 144.0)).dist(Point::new(50.8, 0.0)) < 1e-9);
        assert!(m.apply(Point::new(0.0, 0.0)).dist(Point::new(0.0, 0.0)) < 1e-9);
        let m = page_matrix(area, 180, 1.0);
        assert!(m.apply(Point::new(0.0, 144.0)).dist(Point::new(25.4, 50.8)) < 1e-9);
        let m = page_matrix(area, 270, 1.0);
        assert!(m.apply(Point::new(0.0, 144.0)).dist(Point::new(0.0, 25.4)) < 1e-9);
    }
}
