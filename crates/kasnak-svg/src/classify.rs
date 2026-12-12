//! Choosing stitch types for imported shapes.

use crate::geometry::{
    Nesting, Ring, depths, equivalent_rectangle, has_same_direction_overlap, islands, max_inscribed_radius,
    moments, nesting, nonzero_boundaries,
};
use kasnak_core::{FillParams, Path, Point, RunParams, SatinParams, Shape, StitchKind, SubPath};

/// Filled shapes narrower than this (mm, estimated) and elongated become satin.
pub const SATIN_MAX_FILL_WIDTH_MM: f64 = 5.0;
/// Minimum length / width ratio for a filled shape to become satin.
pub const SATIN_MIN_ELONGATION: f64 = 3.0;
/// Satin candidates may be at most this much wider at their widest point than on average.
pub const SATIN_MAX_WIDTH_VARIATION: f64 = 1.6;
/// Strokes narrower than this (mm) become running stitch.
pub const RUN_MAX_STROKE_MM: f64 = 1.0;
/// Strokes at least this wide (mm) but below [`RUN_MAX_STROKE_MM`] become bean stitch.
pub const BEAN_MIN_STROKE_MM: f64 = 0.6;
/// Widest satin made from a stroke (mm): wider strokes are sewn as a fill of their outline (wave Z,
/// D-66; satin wider than its split width is split satin). Before: strokes were clamped to 7 mm.
pub const SATIN_MAX_STROKE_MM: f64 = 12.0;
/// A stroke whose outline covers less than this share of length × width folds on tight bends
/// (satin would pile up on the inside): it is sewn as a fill of its outline.
const STROKE_MIN_COVER: f64 = 0.9;
/// Below this axis ratio a shape counts as round and gets the default fill angle.
const ROUND_AXIS_RATIO: f64 = 1.15;
/// Flattening tolerance for the analysis (mm).
const FLATTEN_TOL: f64 = 0.05;
/// Subpaths smaller than this (mm²) are dropped from fills.
const MIN_RING_AREA: f64 = 0.01;
/// Above this many subpaths the pairwise containment analysis is skipped.
const MAX_ANALYSIS_RINGS: usize = 1000;
/// Strokes shorter than this (mm) are dropped.
const MIN_STROKE_LENGTH: f64 = 0.1;
/// Open subpaths whose ends are closer than this (mm) count as closed.
const CLOSE_GAP: f64 = 0.05;

/// One object to create.
#[derive(Debug, Clone)]
pub(crate) struct Planned {
    pub shape: Shape,
    pub stitch: StitchKind,
    /// Extra information for the object name.
    pub note: Option<String>,
}

/// Round to 0.1 mm.
fn round_tenth(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

/// Normalise an angle in degrees to `[-90, 90)` (fill rows are direction-less).
fn normalize_angle(a: f64) -> f64 {
    (a + 90.0).rem_euclid(180.0) - 90.0
}

/// Objects for a filled path (already in final design coordinates).
///
/// Holes are kept as subpaths (even-odd interpretation, which is how Kasnak paths are
/// filled). For `nonzero` paths, subpaths that are not real boundaries (e.g. a contour drawn
/// in the same direction inside another) are removed; if same-direction contours overlap
/// partially, each island becomes its own object so the overlap stays filled.
pub(crate) fn fill_objects(path: &Path, even_odd: bool) -> Vec<Planned> {
    let polys = path.flatten(FLATTEN_TOL);
    let mut rings = Vec::new();
    let mut source = Vec::new();
    for (i, poly) in polys.into_iter().enumerate().take(path.subpaths.len()) {
        if poly.points.len() < 3 {
            continue;
        }
        let ring = Ring::new(poly.points);
        if ring.area.abs() >= MIN_RING_AREA && ring.area.is_finite() {
            rings.push(ring);
            source.push(i);
        }
    }
    let n = rings.len();
    if n == 0 {
        return Vec::new();
    }

    let (groups, depth, letters) = if n > MAX_ANALYSIS_RINGS {
        ((vec![(0..n).collect::<Vec<_>>()]), vec![0; n], false)
    } else {
        let nest = nesting(&rings);
        let keep = if even_odd { vec![true; n] } else { nonzero_boundaries(&rings, &nest) };
        let depth = depths(&nest, &keep);
        match lettering_islands(&rings, &nest, &keep, &depth) {
            Some(letters) => (letters, depth, true),
            None => {
                let groups = if !even_odd && has_same_direction_overlap(&rings, &nest, &keep) {
                    islands(&rings, &nest, &keep, &depth)
                } else {
                    vec![(0..n).filter(|&i| keep[i]).collect()]
                };
                (groups, depth, false)
            }
        }
    };

    let parts_total = groups.len();
    groups
        .into_iter()
        .enumerate()
        .filter(|(_, g)| !g.is_empty())
        .filter_map(|(k, g)| {
            let parts: Vec<(&Ring, f64)> =
                g.iter().map(|&i| (&rings[i], if depth[i].is_multiple_of(2) { 1.0 } else { -1.0 })).collect();
            let m = moments(&parts)?;
            let perimeter: f64 = g.iter().map(|&i| rings[i].perimeter).sum();
            let subpaths = g
                .iter()
                .map(|&i| SubPath { nodes: path.subpaths[source[i]].nodes.clone(), closed: true })
                .collect();
            let single = (g.len() == 1).then(|| &rings[g[0]]);
            let (stitch, note) = if letters {
                // Satin like lettering: the generator splits branched letters into columns.
                (StitchKind::Satin(SatinParams::default()), format!("letter {} of {parts_total}", k + 1))
            } else {
                (
                    classify_fill(single, m.area, perimeter, m.principal_axis()),
                    format!("part {} of {parts_total}", k + 1),
                )
            };
            let note = (parts_total > 1).then_some(note);
            Some(Planned { shape: Shape::Path { path: Path { subpaths } }, stitch, note })
        })
        .collect()
}

/// A drawing counts as lettering (wave Z, D-66: text exported as filled outlines) when its
/// islands (outer contours with their holes) are at least this many letters…
const LETTER_MIN: usize = 3;
/// …islands lower than this share of the tallest are marks (dots, accents, punctuation),
/// at most as many as the letters…
const LETTER_MARK_RATIO: f64 = 0.4;
/// …every letter is stroke-like: its stroke width (2 × area / perimeter) at most this share
/// of its height…
const LETTER_MAX_STROKE_RATIO: f64 = 0.3;
/// …and between these widths (mm; satin columns work), within this factor of each other…
const LETTER_STROKE_MM: (f64, f64) = (0.4, 6.0);
const LETTER_STROKE_SPREAD: f64 = 2.5;
/// …and the letters stand in one line: their vertical extents share a band, and this share
/// of them ends on a common baseline (within this share of the tallest letter).
const LETTER_BASELINE_SHARE: f64 = 0.6;
const LETTER_BASELINE_TOL: f64 = 0.15;

/// The islands of a filled path that looks like one line of lettering, left to right, or
/// `None`. Deliberately strict (one straight line, no islands inside holes, uniform strokes),
/// so logos and ordinary shapes keep the usual classification.
fn lettering_islands(
    rings: &[Ring],
    nest: &Nesting,
    keep: &[bool],
    depth: &[usize],
) -> Option<Vec<Vec<usize>>> {
    if (0..rings.len()).any(|i| keep[i] && depth[i] > 1) {
        return None;
    }
    let mut isl = islands(rings, nest, keep, depth);
    if isl.len() < LETTER_MIN || isl.iter().any(|g| !depth[g[0]].is_multiple_of(2)) {
        return None;
    }
    // (bounds, stroke width) per island.
    let info: Vec<(kasnak_core::Rect, f64)> = isl
        .iter()
        .map(|g| {
            let area = rings[g[0]].area.abs() - g[1..].iter().map(|&i| rings[i].area.abs()).sum::<f64>();
            let perimeter: f64 = g.iter().map(|&i| rings[i].perimeter).sum();
            (rings[g[0]].bbox, 2.0 * area / perimeter.max(1e-9))
        })
        .collect();
    let tallest = info.iter().map(|(b, _)| b.height()).fold(0.0, f64::max);
    let main: Vec<&(kasnak_core::Rect, f64)> =
        info.iter().filter(|(b, _)| b.height() >= LETTER_MARK_RATIO * tallest).collect();
    if main.len() < LETTER_MIN || info.len() - main.len() > main.len() {
        return None;
    }
    let (lo, hi) = LETTER_STROKE_MM;
    let stroke_ok = |(b, w): &&(kasnak_core::Rect, f64)| {
        *w >= lo && *w <= hi && *w <= LETTER_MAX_STROKE_RATIO * b.height()
    };
    let (wmin, wmax) = main.iter().fold((f64::INFINITY, 0.0f64), |(a, b), (_, w)| (a.min(*w), b.max(*w)));
    if !main.iter().all(stroke_ok) || wmax > LETTER_STROKE_SPREAD * wmin {
        return None;
    }
    let top = main.iter().map(|(b, _)| b.min.y).fold(f64::NEG_INFINITY, f64::max);
    let bottom = main.iter().map(|(b, _)| b.max.y).fold(f64::INFINITY, f64::min);
    if top >= bottom {
        return None;
    }
    let mut bottoms: Vec<f64> = main.iter().map(|(b, _)| b.max.y).collect();
    bottoms.sort_by(f64::total_cmp);
    let base = bottoms[bottoms.len() / 2];
    let on_base = bottoms.iter().filter(|y| (**y - base).abs() <= LETTER_BASELINE_TOL * tallest).count();
    if (on_base as f64) < LETTER_BASELINE_SHARE * main.len() as f64 {
        return None;
    }
    isl.sort_by(|a, b| rings[a[0]].bbox.min.x.total_cmp(&rings[b[0]].bbox.min.x));
    Some(isl)
}

/// Satin for narrow elongated single-contour shapes, otherwise tatami fill with the row
/// angle 45° off the shape's long axis (45° for round shapes).
///
/// "Narrow" uses the rectangle with the same area and perimeter (≈ stroke width and
/// centre-line length for band-like shapes of any curvature). Spiky shapes such as small
/// stars also have a small equivalent width, so the widest point (largest inscribed circle)
/// must not exceed [`SATIN_MAX_WIDTH_VARIATION`] × that width.
fn classify_fill(ring: Option<&Ring>, area: f64, perimeter: f64, axis: (f64, f64)) -> StitchKind {
    if let Some(ring) = ring
        && let Some((w, l)) = equivalent_rectangle(area, perimeter)
        && w < SATIN_MAX_FILL_WIDTH_MM
        && l / w >= SATIN_MIN_ELONGATION
        && 2.0 * max_inscribed_radius(ring, w / 6.0) <= SATIN_MAX_WIDTH_VARIATION * w
    {
        return StitchKind::Satin(SatinParams { width: round_tenth(w).max(0.1), ..Default::default() });
    }
    let (angle, ratio) = axis;
    let angle_deg = if ratio >= ROUND_AXIS_RATIO && angle.is_finite() {
        normalize_angle((angle + 45.0).round())
    } else {
        FillParams::default().angle_deg
    };
    StitchKind::Fill(FillParams { angle_deg, ..Default::default() })
}

/// Objects for a stroked path of the given width (mm, final design scale).
///
/// - Narrow strokes are runs (bean stitch from [`BEAN_MIN_STROKE_MM`]); closed paths stay
///   closed.
/// - Wider strokes are one satin whose path is the stroke's centre line
///   (`SatinParams::width`); if any subpath is closed, `centre_line` is set so closed
///   subpaths are sewn as border loops instead of filled areas. A closed subpath whose
///   stroke is so wide that no hole remains becomes a fill of the stroke's outer edge.
pub(crate) fn stroke_objects(path: &Path, width_mm: f64) -> Vec<Planned> {
    let path = close_touching_ends(path);
    let length: f64 = path.flatten(FLATTEN_TOL).iter().map(|p| p.length()).sum();
    if !length.is_finite() || length < MIN_STROKE_LENGTH || !width_mm.is_finite() {
        return Vec::new();
    }
    if width_mm < RUN_MAX_STROKE_MM {
        let repeats = if width_mm >= BEAN_MIN_STROKE_MM { 3 } else { 1 };
        return vec![Planned {
            shape: Shape::Path { path },
            stitch: StitchKind::Run(RunParams { repeats, ..Default::default() }),
            note: None,
        }];
    }
    let width = round_tenth(width_mm);
    // Wave Z (D-66): full width; wider than satin can sew, or folding on tight bends: fill
    // the stroke's outline.
    let outline = kasnak_geom::stroke::stroke_mixed(
        &path.flatten(FLATTEN_TOL).iter().filter(|p| !p.closed).map(|p| p.points.clone()).collect::<Vec<_>>(),
        &path.flatten(FLATTEN_TOL).iter().filter(|p| p.closed).map(|p| p.points.clone()).collect::<Vec<_>>(),
        width,
        kasnak_geom::JoinStyle::Bevel,
        FLATTEN_TOL,
    );
    if width > SATIN_MAX_STROKE_MM || kasnak_geom::polygon::area(&outline) < STROKE_MIN_COVER * length * width
    {
        let mut fill = Path::default();
        for poly in &outline {
            for ring in poly.rings() {
                fill.subpaths.extend(Path::polyline(ring, true).subpaths);
            }
        }
        let mut out = fill_objects(&fill, true);
        for p in &mut out {
            p.note = Some(format!("stroke {width_mm:.1} mm as a fill of its outline"));
        }
        return out;
    }
    let note: Option<String> = None;

    // One centre-line satin for all subpaths (`centre_line` makes closed ones border loops);
    // rings too small for their stroke width become fills of their outer edge.
    let mut centre: Vec<SubPath> = Vec::new();
    let mut solid: Vec<Planned> = Vec::new();
    for sp in &path.subpaths {
        if sp.closed {
            let single = Path { subpaths: vec![sp.clone()] };
            let Some(pts) = single.flatten(FLATTEN_TOL).pop().map(|p| p.points) else { continue };
            if pts.len() >= 3
                && let Some(fills) = solid_ring(&pts, width)
            {
                solid.extend(fills);
                continue;
            }
        }
        centre.push(sp.clone());
    }
    let mut out = Vec::new();
    if !centre.is_empty() {
        let centre_line = centre.iter().any(|s| s.closed);
        out.push(Planned {
            shape: Shape::Path { path: Path { subpaths: centre } },
            stitch: StitchKind::Satin(SatinParams { width, centre_line, ..Default::default() }),
            note: None,
        });
    }
    out.extend(solid);

    let total = out.len();
    for (k, p) in out.iter_mut().enumerate() {
        let part = (total > 1).then(|| format!("part {} of {total}", k + 1));
        p.note = match (&note, part) {
            (Some(n), Some(part)) => Some(format!("{n}, {part}")),
            (Some(n), None) => Some(n.clone()),
            (None, part) => part,
        };
    }
    out
}

/// Treat open subpaths whose ends meet (within 0.05 mm) as closed.
fn close_touching_ends(path: &Path) -> Path {
    Path {
        subpaths: path
            .subpaths
            .iter()
            .map(|sp| {
                let n = sp.nodes.len();
                if sp.closed || n < 3 || sp.nodes[0].p.dist(sp.nodes[n - 1].p) > CLOSE_GAP {
                    return sp.clone();
                }
                let mut nodes = sp.nodes.clone();
                let last = nodes.pop().expect("n >= 3");
                nodes[0].h_in = last.h_in;
                SubPath { nodes, closed: true }
            })
            .collect(),
    }
}

/// If a closed stroke of `width` along `pts` leaves no hole (the stroke is wider than the
/// shape), the fill objects for its outer edge; otherwise `None` (sew it as a border loop).
fn solid_ring(pts: &[Point], width: f64) -> Option<Vec<Planned>> {
    let half = width / 2.0;
    if max_inscribed_radius(&Ring::new(pts.to_vec()), half / 4.0) > half * 1.05 {
        return None;
    }
    let a = offset_closed(pts, half);
    let b = offset_closed(pts, -half);
    let outer = if Ring::new(a.clone()).area.abs() >= Ring::new(b.clone()).area.abs() { a } else { b };
    Some(fill_objects(&Path::polyline(&outer, true), false))
}
/// Offset a closed polyline by `d` (positive = to the left of the direction of travel in a
/// Y-down system) with mitred corners, limited to twice the offset.
fn offset_closed(pts: &[Point], d: f64) -> Vec<Point> {
    let n = pts.len();
    (0..n)
        .map(|i| {
            let prev = pts[(i + n - 1) % n];
            let cur = pts[i];
            let next = pts[(i + 1) % n];
            let n1 = (cur - prev).normalized().perp();
            let n2 = (next - cur).normalized().perp();
            let m = (n1 + n2).normalized();
            if m.length() < 0.5 {
                // A 180° turn: offset along the incoming normal.
                return cur + n1 * d;
            }
            let cos_half = m.dot(n1).max(0.5);
            cur + m * (d / cos_half)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(p: &Planned) -> &'static str {
        p.stitch.name()
    }

    fn path(p: &Planned) -> &Path {
        match &p.shape {
            Shape::Path { path } => path,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn rectangles() {
        // Narrow and long: satin with its width.
        let r = fill_objects(&Path::rect(0.0, 0.0, 30.0, 3.0), false);
        assert_eq!(r.len(), 1);
        match &r[0].stitch {
            StitchKind::Satin(s) => assert!((s.width - 3.0).abs() < 1e-9),
            other => panic!("{other:?}"),
        }
        // Wide: fill, rows 45° off the long (horizontal) axis.
        let r = fill_objects(&Path::rect(0.0, 0.0, 40.0, 20.0), false);
        match &r[0].stitch {
            StitchKind::Fill(f) => assert_eq!(f.angle_deg, 45.0),
            other => panic!("{other:?}"),
        }
        // Tall: long axis vertical (90°) → 135° ≡ −45°.
        let r = fill_objects(&Path::rect(0.0, 0.0, 20.0, 40.0), false);
        match &r[0].stitch {
            StitchKind::Fill(f) => assert_eq!(f.angle_deg, -45.0),
            other => panic!("{other:?}"),
        }
        // Square-ish / round: default.
        let r = fill_objects(&Path::ellipse(0.0, 0.0, 10.0, 10.0), false);
        assert_eq!(kind(&r[0]), "fill");
        // Short and narrow (aspect < 3): fill.
        assert_eq!(kind(&fill_objects(&Path::rect(0.0, 0.0, 6.0, 3.0), false)[0]), "fill");
    }

    #[test]
    fn holes_are_kept() {
        let mut p = Path::rect(0.0, 0.0, 20.0, 20.0);
        let mut hole = Path::rect(5.0, 5.0, 10.0, 10.0);
        hole.subpaths[0].nodes.reverse();
        p.subpaths.push(hole.subpaths[0].clone());
        for even_odd in [false, true] {
            let r = fill_objects(&p, even_odd);
            assert_eq!(r.len(), 1);
            assert_eq!(path(&r[0]).subpaths.len(), 2, "even_odd = {even_odd}");
            assert_eq!(kind(&r[0]), "fill", "a ring with a hole is never satin");
        }
        // Same direction inner contour: a hole for even-odd only.
        let mut p = Path::rect(0.0, 0.0, 20.0, 20.0);
        p.subpaths.push(Path::rect(5.0, 5.0, 10.0, 10.0).subpaths[0].clone());
        assert_eq!(path(&fill_objects(&p, true)[0]).subpaths.len(), 2);
        assert_eq!(path(&fill_objects(&p, false)[0]).subpaths.len(), 1);
    }

    /// "LOI." as one even-odd outline path, 10 mm tall, 1.5 mm strokes.
    fn loi() -> Path {
        let p = Point::new;
        let mut path =
            Path::polyline(&[p(0., 0.), p(1.5, 0.), p(1.5, 8.5), p(6., 8.5), p(6., 10.), p(0., 10.)], true);
        let mut hole = Path::rect(9.5, 1.5, 3.0, 7.0);
        hole.subpaths[0].nodes.reverse(); // a hole under nonzero too
        for r in [Path::rect(8.0, 0.0, 6.0, 10.0), hole, Path::rect(16.0, 0.0, 1.5, 10.0)] {
            path.subpaths.extend(r.subpaths);
        }
        path.subpaths.extend(Path::rect(19.0, 8.5, 1.5, 1.5).subpaths);
        path
    }

    #[test]
    fn outline_lettering_becomes_one_satin_per_letter() {
        for even_odd in [true, false] {
            let r = fill_objects(&loi(), even_odd);
            assert_eq!(r.len(), 4, "L, O with its hole, I, the dot");
            assert!(r.iter().all(|o| kind(o) == "satin"), "{r:?}");
            let xs: Vec<f64> = r.iter().map(|o| path(o).bounds().min.x).collect();
            assert_eq!(xs, vec![0.0, 8.0, 16.0, 19.0], "left to right");
            assert_eq!(path(&r[1]).subpaths.len(), 2, "the O keeps its hole");
            assert_eq!(r[0].note.as_deref(), Some("letter 1 of 4"));
        }
    }

    #[test]
    fn logos_are_not_lettering() {
        // Blobs (strokes too wide for their height).
        let mut logo = Path::ellipse(0.0, 0.0, 20.0, 20.0);
        for x in [30.0, 45.0] {
            logo.subpaths.extend(Path::ellipse(x, 10.0, 5.0, 5.0).subpaths);
        }
        assert_eq!(fill_objects(&logo, true).len(), 1);
        // Bars that do not stand in one line.
        let mut bars = Path::rect(0.0, 0.0, 1.5, 10.0);
        for (x, y) in [(5.0, 20.0), (10.0, 40.0)] {
            bars.subpaths.extend(Path::rect(x, y, 1.5, 10.0).subpaths);
        }
        assert_eq!(fill_objects(&bars, true).len(), 1);
        // Two letters are not enough.
        let mut two = loi();
        two.subpaths.truncate(3);
        assert_eq!(fill_objects(&two, true).len(), 1);
    }

    #[test]
    fn overlapping_nonzero_contours_split() {
        let mut p = Path::rect(0.0, 0.0, 20.0, 20.0);
        p.subpaths.push(Path::rect(10.0, 10.0, 20.0, 20.0).subpaths[0].clone());
        let r = fill_objects(&p, false);
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].note.as_deref(), Some("part 1 of 2"));
        assert_eq!(fill_objects(&p, true).len(), 1);
    }

    #[test]
    fn open_strokes() {
        let line = Path::polyline(&[Point::new(0.0, 0.0), Point::new(20.0, 0.0)], false);
        let one = |w| {
            let mut v = stroke_objects(&line, w);
            assert_eq!(v.len(), 1);
            v.remove(0)
        };
        let run = |w| match one(w).stitch {
            StitchKind::Run(r) => r.repeats,
            other => panic!("{other:?}"),
        };
        assert_eq!(run(0.3), 1);
        assert_eq!(run(0.8), 3);
        match one(2.54).stitch {
            StitchKind::Satin(s) => assert!((s.width - 2.5).abs() < 1e-9),
            other => panic!("{other:?}"),
        }
        // Wave Z (D-66): full width (split satin above the split width), no longer clamped to 7 mm.
        let wide = one(9.0);
        match &wide.stitch {
            StitchKind::Satin(s) => assert_eq!(s.width, 9.0),
            other => panic!("{other:?}"),
        }
        assert!(wide.note.is_none());
        // Wider than satin can sew: a fill of the stroke outline (20 × 14 mm, butt ends).
        let outline = stroke_objects(&line, 14.0);
        assert_eq!(kind(&outline[0]), "fill");
        let b = path(&outline[0]).bounds();
        assert!((b.width() - 20.0).abs() < 1e-6 && (b.height() - 14.0).abs() < 1e-6, "{b:?}");
        // A tight bend would fold the satin: fill of the outline too.
        let hairpin = Path::polyline(
            &[Point::new(0.0, 0.0), Point::new(20.0, 0.0), Point::new(20.0, 4.0), Point::new(0.0, 4.0)],
            false,
        );
        assert_eq!(kind(&stroke_objects(&hairpin, 6.0)[0]), "fill");
        assert_eq!(kind(&stroke_objects(&hairpin, 2.0)[0]), "satin");
        assert!(
            stroke_objects(&Path::polyline(&[Point::new(1.0, 1.0), Point::new(1.0, 1.0)], false), 2.0)
                .is_empty()
        );
    }

    #[test]
    fn closed_strokes() {
        let centre_line = |p: &Planned| match &p.stitch {
            StitchKind::Satin(s) => s.centre_line,
            other => panic!("{other:?}"),
        };
        let ring = Path::rect(0.0, 0.0, 10.0, 10.0);
        // Run: stays a closed path.
        let r = stroke_objects(&ring, 0.3);
        assert!(path(&r[0]).is_closed());
        // Satin: the closed path itself, sewn as a border loop of the stroke width.
        let s = stroke_objects(&ring, 3.0);
        assert_eq!(s.len(), 1);
        assert!(path(&s[0]).is_closed());
        assert_eq!(path(&s[0]), &ring, "curves and nodes are kept");
        assert!(centre_line(&s[0]));
        // An open path whose ends meet is a loop too.
        let pts = [
            Point::new(0.0, 0.0),
            Point::new(10.0, 0.0),
            Point::new(10.0, 10.0),
            Point::new(0.0, 10.0),
            Point::new(0.0, 0.0),
        ];
        let s = stroke_objects(&Path::polyline(&pts, false), 3.0);
        assert!(path(&s[0]).is_closed() && centre_line(&s[0]));
        assert_eq!(path(&s[0]).subpaths[0].nodes.len(), 4);
        // Open strokes do not need the flag.
        let s = stroke_objects(&Path::polyline(&pts[..3], false), 3.0);
        assert!(!centre_line(&s[0]));
        // Stroke wider than the ring's hole: filled outer edge.
        let s = stroke_objects(&Path::rect(0.0, 0.0, 4.0, 4.0), 5.0);
        assert_eq!(kind(&s[0]), "fill");
        assert!((path(&s[0]).bounds().width() - 9.0).abs() < 1e-9);
        // Mixed open and closed subpaths: one satin object with both.
        let mut mixed = Path::polyline(&[Point::new(0.0, 20.0), Point::new(20.0, 20.0)], false);
        mixed.subpaths.push(ring.subpaths[0].clone());
        let s = stroke_objects(&mixed, 2.0);
        assert_eq!(s.len(), 1);
        assert_eq!(path(&s[0]).subpaths.len(), 2);
        assert!(centre_line(&s[0]));
    }

    #[test]
    fn angles() {
        assert_eq!(normalize_angle(135.0), -45.0);
        assert_eq!(normalize_angle(90.0), -90.0);
        assert_eq!(normalize_angle(-100.0), 80.0);
        assert_eq!(normalize_angle(45.0), 45.0);
    }
}
