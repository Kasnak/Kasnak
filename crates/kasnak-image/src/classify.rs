//! Region classification (fill / satin columns / run) from stroke-width statistics.
//!
//! The width of a region is measured with a Euclidean distance transform to the nearest
//! boundary pixel: at *ridge* pixels (local maxima — the discrete medial axis) the local
//! stroke width is `2 · (dt + 0.5)` pixels. From the ridge values we take
//! - `typ`  = 75th percentile (typical stroke width),
//! - `line` = 90th percentile (thin-line test and widest common stroke),
//! - `max`  = maximum (largest inscribed circle).
//!
//! Elongation is `area / typ²` (≈ length / width for a stroke, < 1 for a disc). Stroke-like
//! regions — including branched line-art networks with holes — become satin columns
//! (`columns` module); parts too wide for a column are filled underneath.

use crate::distance::{LocalMask, edt};
use crate::segment::Segmentation;
use crate::trace::trace_rings;

/// How a region is stitched.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Class {
    Fill,
    /// Satin columns along the strokes.
    Satin,
    Run,
}

impl Class {
    /// Layering rank: fills first, then satins (line art), then runs.
    pub fn rank(self) -> u8 {
        match self {
            Class::Fill => 0,
            Class::Satin => 1,
            Class::Run => 2,
        }
    }
}

/// Classification thresholds (mm).
#[derive(Debug, Clone)]
pub(crate) struct ClassParams {
    /// Lines up to this width become runs (or satin lines) along the centre line.
    pub run_max_mm: f64,
    /// Typical (75th percentile) width limit for satin columns.
    pub satin_typ_max_mm: f64,
    /// Limit for the 90th percentile width of satin columns (wider spots are filled under
    /// the columns).
    pub satin_max_mm: f64,
    /// Minimum elongation (area / width²) for satin.
    pub satin_min_elongation: f64,
    /// Minimum elongation (area / line width²) for a run: a compact dot (a pupil, an iris
    /// ring of a small eye) is a small fill, not a line.
    pub run_min_elongation: f64,
}

impl Default for ClassParams {
    fn default() -> Self {
        ClassParams {
            run_max_mm: 1.2,
            satin_typ_max_mm: 6.0,
            satin_max_mm: 10.0,
            satin_min_elongation: 3.0,
            run_min_elongation: 4.0,
        }
    }
}

/// Measurements and decision for one region.
#[derive(Debug, Clone)]
pub(crate) struct RegionClass {
    pub class: Class,
    /// Typical stroke width (mm).
    pub width_mm: f64,
    /// Width of thin lines (mm).
    pub line_width_mm: f64,
    /// Own fill row angle (degrees, clockwise on screen, in (-90, 90]): perpendicular to the
    /// principal axis, 45° for roundish regions.
    pub fill_angle_deg: f64,
    /// Principal axis ratio sqrt(λ1/λ2) ≥ 1.
    pub axis_ratio: f64,
    /// Largest distance-transform value (px) inside the region.
    pub max_dt_px: f32,
    /// Region rings traced from the unexpanded region (pixel coordinates).
    pub rings: Vec<Vec<(f64, f64)>>,
}

/// Classes per region plus the distance transform used to measure them.
pub(crate) struct Classification {
    /// `None` for background regions.
    pub classes: Vec<Option<RegionClass>>,
    /// Distance (px) from every pixel to the nearest region-boundary pixel.
    pub dt: Vec<f32>,
}

fn percentile(v: &mut [f32], p: f64) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(f32::total_cmp);
    let i = ((v.len() - 1) as f64 * p).round() as usize;
    v[i.min(v.len() - 1)]
}

/// Normalise an angle in degrees to (-90, 90].
pub(crate) fn normalize_angle(mut a: f64) -> f64 {
    while a > 90.0 {
        a -= 180.0;
    }
    while a <= -90.0 {
        a += 180.0;
    }
    a
}

/// Fill angle: rows perpendicular to the principal axis of elongated regions (short rows
/// across the shape, like a satin), 45° for roundish regions.
pub(crate) fn fill_angle(axis_rad: f64, ratio: f64) -> f64 {
    if ratio >= 1.3 { normalize_angle((axis_rad.to_degrees() + 90.0).round()) } else { 45.0 }
}

/// Classify every non-background region. Background regions get `None`.
pub(crate) fn classify(seg: &Segmentation, px_mm: f64, p: &ClassParams) -> Classification {
    let (w, h) = (seg.w, seg.h);
    // Boundary pixels: any 8-neighbour in another region or outside the image.
    let mut feature = vec![false; w * h];
    for y in 0..h {
        for x in 0..w {
            let id = seg.id[y * w + x];
            let mut b = x == 0 || y == 0 || x + 1 == w || y + 1 == h;
            if !b {
                'n: for yy in y - 1..=y + 1 {
                    for xx in x - 1..=x + 1 {
                        if seg.id[yy * w + xx] != id {
                            b = true;
                            break 'n;
                        }
                    }
                }
            }
            feature[y * w + x] = b;
        }
    }
    let dt = edt(&feature, w, h);
    let mut ridges: Vec<Vec<f32>> = vec![Vec::new(); seg.regions.len()];
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let id = seg.id[i];
            if seg.regions[id as usize].is_bg() {
                continue;
            }
            let d = dt[i];
            let mut ridge = true;
            'n: for yy in y.saturating_sub(1)..=(y + 1).min(h - 1) {
                for xx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                    let j = yy * w + xx;
                    if seg.id[j] == id && dt[j] > d {
                        ridge = false;
                        break 'n;
                    }
                }
            }
            if ridge {
                ridges[id as usize].push(d);
            }
        }
    }
    let classes = seg
        .regions
        .iter()
        .enumerate()
        .map(|(rid, r)| {
            if r.is_bg() {
                return None;
            }
            let rv = &mut ridges[rid];
            let max = rv.iter().copied().fold(0f32, f32::max);
            let typ = percentile(rv, 0.75) as f64;
            let line = percentile(rv, 0.90) as f64;
            let typ_px = 2.0 * (typ + 0.5);
            let width_mm = typ_px * px_mm;
            let line_width_mm = 2.0 * (line + 0.5) * px_mm;
            let elongation = r.area as f64 / (typ_px * typ_px);
            let mask = LocalMask::of_region(seg, rid as u32, 1);
            let rings = trace_rings(&mask);
            // A line is thin everywhere: also its widest spot (a big region riddled with small
            // holes has small ridge widths but wide open areas).
            let max_mm = 2.0 * (max as f64 + 0.5) * px_mm;
            let line_px = 2.0 * (line + 0.5);
            let line_elongation = r.area as f64 / (line_px * line_px);
            let class = if line_width_mm <= p.run_max_mm
                && max_mm <= 2.5 * p.run_max_mm
                && line_elongation >= p.run_min_elongation
                && !disc_with_details(&rings, px_mm, p.run_max_mm)
            {
                Class::Run
            } else if width_mm <= p.satin_typ_max_mm
                && line_width_mm <= p.satin_max_mm
                && elongation >= p.satin_min_elongation
            {
                Class::Satin
            } else {
                Class::Fill
            };
            let (axis, ratio) = r.principal_axis();
            Some(RegionClass {
                class,
                width_mm,
                line_width_mm,
                fill_angle_deg: fill_angle(axis, ratio),
                axis_ratio: ratio,
                max_dt_px: max,
                rings,
            })
        })
        .collect();
    Classification { classes, dt }
}

/// A compact shape whose holes are all small details (an iris ring around its pupil, an "o"):
/// not a line, even when the ring itself is thin.
fn disc_with_details(rings: &[Vec<(f64, f64)>], px_mm: f64, run_max_mm: f64) -> bool {
    let mut outer: Option<&Vec<(f64, f64)>> = None;
    let mut holes = 0;
    for ring in rings {
        let a = crate::trace::signed_area(ring);
        if a > 0.0 {
            if outer.is_some() {
                return false;
            }
            outer = Some(ring);
        } else {
            // Holes larger than a small detail (a framed area) make it an outline.
            if -a * px_mm * px_mm > 2.0 * run_max_mm * run_max_mm {
                return false;
            }
            holes += 1;
        }
    }
    let Some(outer) = outer else { return false };
    if holes == 0 {
        return false;
    }
    let area = crate::trace::signed_area(outer);
    let perimeter: f64 = (0..outer.len())
        .map(|i| {
            let (a, b) = (outer[i], outer[(i + 1) % outer.len()]);
            (b.0 - a.0).hypot(b.1 - a.1)
        })
        .sum();
    // Isoperimetric ratio (1 for a disc; pixel staircases lower it to about π/4).
    4.0 * std::f64::consts::PI * area / (perimeter * perimeter).max(1e-9) >= 0.45
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quantize::BG;
    use crate::segment::segment;

    fn classify_shape(w: usize, h: usize, px_mm: f64, f: impl Fn(usize, usize) -> bool) -> RegionClass {
        let mut l = vec![BG; w * h];
        for y in 0..h {
            for x in 0..w {
                if f(x, y) {
                    l[y * w + x] = 0;
                }
            }
        }
        let s = segment(&l, w, h);
        let c = classify(&s, px_mm, &ClassParams::default());
        c.classes.into_iter().flatten().next().unwrap()
    }

    #[test]
    fn disc_is_fill() {
        let c = classify_shape(100, 100, 0.2, |x, y| (x as f64 - 50.0).hypot(y as f64 - 50.0) < 40.0);
        assert_eq!(c.class, Class::Fill);
        assert_eq!(c.fill_angle_deg, 45.0);
    }

    #[test]
    fn square_is_fill_not_satin() {
        let c = classify_shape(60, 60, 0.1, |x, y| (10..50).contains(&x) && (10..50).contains(&y));
        assert_eq!(c.class, Class::Fill, "{c:?}");
    }

    #[test]
    fn bar_is_satin_and_hairline_is_run() {
        // 3 mm wide, 30 mm long at 0.1 mm/px.
        let c = classify_shape(340, 60, 0.1, |x, y| (20..320).contains(&x) && (15..45).contains(&y));
        assert_eq!(c.class, Class::Satin, "{c:?}");
        assert!((c.width_mm - 3.0).abs() < 0.3, "{}", c.width_mm);
        // 0.8 mm wide line.
        let c = classify_shape(340, 30, 0.1, |x, y| (20..320).contains(&x) && (10..18).contains(&y));
        assert_eq!(c.class, Class::Run, "{c:?}");
    }

    #[test]
    fn wide_bar_is_fill_with_perpendicular_rows() {
        // 12 mm wide, 60 mm long at 0.2 mm/px.
        let c = classify_shape(340, 100, 0.2, |x, y| (20..320).contains(&x) && (20..80).contains(&y));
        assert_eq!(c.class, Class::Fill);
        assert_eq!(c.fill_angle_deg, 90.0);
        assert_eq!(normalize_angle(-90.0), 90.0);
        assert_eq!(normalize_angle(135.0), -45.0);
    }
}
