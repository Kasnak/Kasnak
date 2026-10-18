//! Click-to-digitize modes (IN-20): what a clicked region becomes besides the automatic
//! fill / columns / lines of [`RegionMode::Fill`].
//!
//! - **Satin**: thin lines (≤ 1.2 mm, elongated) become satin lines along their centre
//!   (`centre_line`, their measured width, at least 0.8 mm); strokes up to
//!   [`SATIN_MODE_MAX_MM`] wide become satin columns along the skeleton with their own,
//!   variable width (rails found by rays to the region edge; uncovered junction blobs as a
//!   small fill underneath) when the columns cover the region well; otherwise the region
//!   becomes one closed-shape (automatic) satin. Regions whose typical width exceeds
//!   [`SATIN_MODE_MAX_MM`] are not satin material: an error tells the user to use a fill.
//! - **Centre run**: the skeleton of the region as running stitch, one trail per stroke
//!   network (branches retraced), bean (×3) from 0.5 mm stroke width. The centre line is
//!   smoothed over about a quarter of the stroke width, so pixel steps of the skeleton do not
//!   show; real corners stay sharp.
//! - **Outline run**: the region boundary (outer edge, then holes) traced along the pixel
//!   cracks of the anti-aliased mask, smoothed and simplified like every other path, as one
//!   running-stitch object.
//!
//! Run lengths follow the curvature (`curve_run_length`), so small rings stay round.

use crate::classify::{Class, Classification};
use crate::color::{self, Lab};
use crate::{
    LINE_BRIDGE_MM, MIN_RUN_LEN_MM, RegionMode, SATIN_LINE_MIN_MM, Settings, Vectorize, chain_columns,
    chain_line_objects, column_object, curve_run_length, line_run_length, lines, piece_object, rings_to_path,
    segment,
};
use kasnak_core::{Error, FillParams, Object, Point, Result, RunParams, SatinParams, Shape, StitchKind};

/// Widest stroke (typical width, mm) the satin mode turns into satin.
pub(crate) const SATIN_MODE_MAX_MM: f64 = 8.0;
/// Stroke width (mm) from which a centre run is a bean (triple) run.
const BEAN_MIN_MM: f64 = 0.5;
/// Satin mode: columns are kept when they leave at most this fraction of the region
/// uncovered and cover at most this fraction twice.
const SATIN_MAX_UNCOVERED: f64 = 0.25;
const SATIN_MAX_MULTI: f64 = 0.2;

/// Objects for `mode` (not `Fill`) from the segmented selection.
#[allow(clippy::too_many_arguments)]
pub(crate) fn region_objects(
    s: &Settings,
    mode: RegionMode,
    seg: &segment::Segmentation,
    cls: &Classification,
    centers: &[Lab],
    px_mm: f64,
    vec: &Vectorize,
    to_mm: &dyn Fn(&(f64, f64)) -> Point,
) -> Result<Vec<Object>> {
    let fg: Vec<u32> = (0..seg.regions.len() as u32).filter(|&r| cls.classes[r as usize].is_some()).collect();
    match mode {
        RegionMode::Fill => Ok(Vec::new()),
        RegionMode::Satin => satin_objects(s, seg, cls, centers, &fg, px_mm, vec, to_mm),
        RegionMode::CentreRun => centre_run_objects(s, seg, centers, &fg, px_mm, vec, to_mm),
        RegionMode::OutlineRun => Ok(outline_objects(s, seg, cls, centers, &fg, px_mm, vec, to_mm)),
    }
}

fn region_mask(seg: &segment::Segmentation, regions: &[u32]) -> Vec<bool> {
    seg.id.iter().map(|id| regions.contains(id)).collect()
}

/// Satin width (mm) for a measured line width: half a pixel added (the ridge estimate is
/// that much narrow on average), rounded up to 0.1 mm, at least the narrowest satin.
fn satin_line_width(width_mm: f64, px_mm: f64) -> f64 {
    (((width_mm + 0.5 * px_mm) * 10.0).ceil() / 10.0).max(SATIN_LINE_MIN_MM)
}

#[allow(clippy::too_many_arguments)]
fn satin_objects(
    s: &Settings,
    seg: &segment::Segmentation,
    cls: &Classification,
    centers: &[Lab],
    fg: &[u32],
    px_mm: f64,
    vec: &Vectorize,
    to_mm: &dyn Fn(&(f64, f64)) -> Point,
) -> Result<Vec<Object>> {
    let mut column_params = crate::column_params(s, px_mm);
    column_params.max_half_px = 0.5 * SATIN_MODE_MAX_MM / px_mm;
    let mut objects = Vec::new();
    let mut widest: f64 = 0.0;
    for &r in fg {
        let Some(c) = cls.classes[r as usize].as_ref() else { continue };
        let color = seg.regions[r as usize].color;
        let name = color::color_name(centers[color as usize]);
        // Thin lines: satin lines along the centre.
        if c.class == Class::Run {
            let mask = region_mask(seg, &[r]);
            let pieces = lines::mask_lines(&mask, seg.w, seg.h, 0.0, MIN_RUN_LEN_MM / px_mm);
            let before = objects.len();
            for p in lines::bridge(pieces, LINE_BRIDGE_MM / px_mm, 0.0) {
                let stitch = StitchKind::Satin(SatinParams {
                    width: satin_line_width(p.width_px * px_mm, px_mm),
                    centre_line: true,
                    ..SatinParams::default()
                });
                objects.extend(piece_object(
                    &p,
                    stitch,
                    vec,
                    to_mm,
                    color as usize,
                    format!("{name} satin line"),
                ));
            }
            if objects.len() > before {
                continue;
            }
        }
        if c.width_mm > SATIN_MODE_MAX_MM {
            widest = widest.max(c.width_mm);
            continue;
        }
        // Strokes: satin columns along the skeleton when they cover the region well.
        if let Some(la) = crate::columns::decompose(seg, r, &column_params)
            && (la.uncovered_px as f64) <= SATIN_MAX_UNCOVERED * la.area_px as f64
            && (la.multi_px as f64) <= SATIN_MAX_MULTI * la.area_px as f64
        {
            let (cols, leftovers) = la.sewn();
            let rings: Vec<Vec<(f64, f64)>> = leftovers.iter().flat_map(crate::trace::trace_rings).collect();
            if let Some(path) = rings_to_path(&rings, vec, to_mm) {
                objects.push(
                    Object::new(
                        Shape::Path { path },
                        StitchKind::Fill(FillParams { angle_deg: c.fill_angle_deg, ..FillParams::default() }),
                        color as usize,
                    )
                    .with_name(format!("{name} fill")),
                );
            }
            let n0 = objects.len();
            for col in chain_columns(cols) {
                objects.extend(column_object(&col, vec, to_mm, px_mm, color, &name));
            }
            if objects.len() > n0 {
                continue;
            }
        }
        // Closed-shape satin (the stitch generator finds the columns of the shape).
        if let Some(path) = rings_to_path(&c.rings, vec, to_mm) {
            let width = ((c.width_mm * 10.0).round() / 10.0).max(1.0);
            objects.push(
                Object::new(
                    Shape::Path { path },
                    StitchKind::Satin(SatinParams { width, ..SatinParams::default() }),
                    color as usize,
                )
                .with_name(format!("{name} satin")),
            );
        }
    }
    if objects.is_empty() && widest > 0.0 {
        return Err(Error::Invalid(format!(
            "the region is about {widest:.1} mm wide: too wide for satin (up to {SATIN_MODE_MAX_MM} mm); use fill"
        )));
    }
    Ok(objects)
}

fn centre_run_objects(
    s: &Settings,
    seg: &segment::Segmentation,
    centers: &[Lab],
    fg: &[u32],
    px_mm: f64,
    vec: &Vectorize,
    to_mm: &dyn Fn(&(f64, f64)) -> Point,
) -> Result<Vec<Object>> {
    let mut objects = Vec::new();
    // One color per selection; group the regions by color anyway.
    let mut colors: Vec<u16> = fg.iter().map(|&r| seg.regions[r as usize].color).collect();
    colors.sort_unstable();
    colors.dedup();
    for color in colors {
        let regions: Vec<u32> =
            fg.iter().copied().filter(|&r| seg.regions[r as usize].color == color).collect();
        let mask = region_mask(seg, &regions);
        let name = color::color_name(centers[color as usize]);
        let pieces = lines::mask_lines(&mask, seg.w, seg.h, f64::INFINITY, MIN_RUN_LEN_MM / px_mm);
        for p in lines::bridge(pieces, LINE_BRIDGE_MM / px_mm, f64::INFINITY) {
            let width_mm = p.width_px * px_mm;
            let length = curve_run_length(&p.pts, p.closed, px_mm, line_run_length(s));
            let repeats = if width_mm >= BEAN_MIN_MM { 3 } else { 1 };
            let stitch = StitchKind::Run(RunParams { length, repeats, ..Default::default() });
            // Smooth the skeleton over about a quarter of the stroke width: Zhang–Suen centre
            // lines of wide strokes wobble by a pixel or two.
            let smooth = Vectorize {
                smooth_iterations: vec.smooth_iterations.max(centre_smoothing(p.width_px)),
                ..*vec
            };
            let label = if repeats == 3 { "bean line" } else { "line" };
            objects.extend(piece_object(
                &p,
                stitch,
                &smooth,
                to_mm,
                color as usize,
                format!("{name} {label}"),
            ));
        }
    }
    if objects.is_empty() {
        return Err(Error::Invalid(
            "the region has no centre line long enough for a run (a round or very short shape); use fill or outline run"
                .into(),
        ));
    }
    Ok(chain_line_objects(objects, None, None))
}

/// [1 2 1]/4 smoothing passes for the centre line of a stroke `width_px` wide: n passes are a
/// Gaussian of σ² = n / 2 samples², so σ ≈ width / 4 needs n = width² / 8 (capped).
fn centre_smoothing(width_px: f64) -> usize {
    ((width_px * width_px / 8.0).round() as usize).min(200)
}

#[allow(clippy::too_many_arguments)]
fn outline_objects(
    s: &Settings,
    seg: &segment::Segmentation,
    cls: &Classification,
    centers: &[Lab],
    fg: &[u32],
    px_mm: f64,
    vec: &Vectorize,
    to_mm: &dyn Fn(&(f64, f64)) -> Point,
) -> Vec<Object> {
    let mut objects = Vec::new();
    for &r in fg {
        let Some(c) = cls.classes[r as usize].as_ref() else { continue };
        let Some(path) = rings_to_path(&c.rings, vec, to_mm) else { continue };
        let color = seg.regions[r as usize].color;
        let name = color::color_name(centers[color as usize]);
        // Stitch length from the outer ring's curvature.
        let outer = c
            .rings
            .iter()
            .max_by(|a, b| crate::trace::signed_area(a).total_cmp(&crate::trace::signed_area(b)));
        let base = line_run_length(s);
        let length = outer.map_or(base, |ring| curve_run_length(ring, true, px_mm, base));
        objects.push(
            Object::new(
                Shape::Path { path },
                StitchKind::Run(RunParams { length, repeats: 1, ..Default::default() }),
                color as usize,
            )
            .with_name(format!("{name} outline")),
        );
    }
    objects
}
