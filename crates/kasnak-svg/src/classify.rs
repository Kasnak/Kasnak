//! Choosing stitch types for imported shapes.

use crate::geometry::{
    Ring, depths, equivalent_rectangle, has_same_direction_overlap, islands, max_inscribed_radius, moments,
    nesting, nonzero_boundaries,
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
/// Widest satin made from a stroke (mm); wider strokes are clamped.
pub const SATIN_MAX_STROKE_MM: f64 = 7.0;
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

    let (groups, depth) = if n > MAX_ANALYSIS_RINGS {
        ((vec![(0..n).collect::<Vec<_>>()]), vec![0; n])
    } else {
        let nest = nesting(&rings);
        let keep = if even_odd { vec![true; n] } else { nonzero_boundaries(&rings, &nest) };
        let depth = depths(&nest, &keep);
        let groups = if !even_odd && has_same_direction_overlap(&rings, &nest, &keep) {
            islands(&rings, &nest, &keep, &depth)
        } else {
            vec![(0..n).filter(|&i| keep[i]).collect()]
        };
        (groups, depth)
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
            let stitch = classify_fill(single, m.area, perimeter, m.principal_axis());
            let note = (parts_total > 1).then(|| format!("part {} of {parts_total}", k + 1));
            Some(Planned { shape: Shape::Path { path: Path { subpaths } }, stitch, note })
        })
        .collect()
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
/// - Wider strokes are satin. Open subpaths become one centre-line satin
///   (`SatinParams::width`). A closed subpath cannot be a centre line (a closed satin *path*
///   means "fill the enclosed area"), so each closed stroke becomes a `Shape::Column` whose
///   two closed rails are the stroke's outer and inner edges — a satin ring. If the ring's
///   hole would close up (the stroke is wider than the shape), it becomes a fill of the
///   stroke's outer edge instead.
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
    let width = round_tenth(width_mm.min(SATIN_MAX_STROKE_MM));
    let note = (width_mm > SATIN_MAX_STROKE_MM)
        .then(|| format!("stroke {width_mm:.1} mm narrowed to {SATIN_MAX_STROKE_MM:.0} mm"));
    let satin = StitchKind::Satin(SatinParams { width, ..Default::default() });

    // Keep the subpath order: runs of open subpaths share one centre-line object.
    let mut out = Vec::new();
    let mut open: Vec<SubPath> = Vec::new();
    let flush = |open: &mut Vec<SubPath>, out: &mut Vec<Planned>| {
        if !open.is_empty() {
            let path = Path { subpaths: std::mem::take(open) };
            out.push(Planned { shape: Shape::Path { path }, stitch: satin.clone(), note: None });
        }
    };
    for sp in &path.subpaths {
        if !sp.closed {
            open.push(sp.clone());
            continue;
        }
        flush(&mut open, &mut out);
        let single = Path { subpaths: vec![sp.clone()] };
        let Some(pts) = single.flatten(FLATTEN_TOL).pop().map(|p| p.points) else { continue };
        if pts.len() < 3 {
            continue;
        }
        out.extend(ring_satin(&pts, width, &satin));
    }
    flush(&mut open, &mut out);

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

/// A satin ring along the closed centre line `pts` (or a fill when the hole closes up).
fn ring_satin(pts: &[Point], width: f64, satin: &StitchKind) -> Vec<Planned> {
    let half = width / 2.0;
    let a = offset_closed(pts, half);
    let b = offset_closed(pts, -half);
    let (outer, inner) =
        if Ring::new(a.clone()).area.abs() >= Ring::new(b.clone()).area.abs() { (a, b) } else { (b, a) };
    let centre = Ring::new(pts.to_vec());
    if max_inscribed_radius(&centre, half / 4.0) <= half * 1.05 {
        return fill_objects(&Path::polyline(&outer, true), false);
    }
    vec![Planned {
        shape: Shape::Column {
            rail_a: Path::polyline(&outer, true),
            rail_b: Path::polyline(&inner, true),
            rungs: Vec::new(),
        },
        stitch: satin.clone(),
        note: None,
    }]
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
        let wide = one(9.0);
        match wide.stitch {
            StitchKind::Satin(s) => assert_eq!(s.width, 7.0),
            other => panic!("{other:?}"),
        }
        assert!(wide.note.unwrap().contains("9.0 mm"));
        assert!(
            stroke_objects(&Path::polyline(&[Point::new(1.0, 1.0), Point::new(1.0, 1.0)], false), 2.0)
                .is_empty()
        );
    }

    #[test]
    fn closed_strokes() {
        let ring = Path::rect(0.0, 0.0, 10.0, 10.0);
        // Run: stays a closed path.
        let r = stroke_objects(&ring, 0.3);
        assert!(path(&r[0]).is_closed());
        // Satin: a column with closed rails 1.5 mm outside and inside the centre line.
        let s = stroke_objects(&ring, 3.0);
        assert_eq!(s.len(), 1);
        match &s[0].shape {
            Shape::Column { rail_a, rail_b, rungs } => {
                assert!(rail_a.is_closed() && rail_b.is_closed() && rungs.is_empty());
                let (a, b) = (rail_a.bounds(), rail_b.bounds());
                assert!((a.width() - 13.0).abs() < 1e-9, "{a:?}");
                assert!((b.width() - 7.0).abs() < 1e-9, "{b:?}");
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(kind(&s[0]), "satin");
        // An open path whose ends meet is a ring too.
        let pts = [
            Point::new(0.0, 0.0),
            Point::new(10.0, 0.0),
            Point::new(10.0, 10.0),
            Point::new(0.0, 10.0),
            Point::new(0.0, 0.0),
        ];
        let s = stroke_objects(&Path::polyline(&pts, false), 3.0);
        assert!(matches!(s[0].shape, Shape::Column { .. }));
        // Stroke wider than the ring's hole: filled outer edge.
        let s = stroke_objects(&Path::rect(0.0, 0.0, 4.0, 4.0), 5.0);
        assert_eq!(kind(&s[0]), "fill");
        assert!((path(&s[0]).bounds().width() - 9.0).abs() < 1e-9);
        // Mixed open and closed subpaths: one object each, in order.
        let mut mixed = Path::polyline(&[Point::new(0.0, 20.0), Point::new(20.0, 20.0)], false);
        mixed.subpaths.push(ring.subpaths[0].clone());
        let s = stroke_objects(&mixed, 2.0);
        assert_eq!(s.len(), 2);
        assert!(matches!(s[0].shape, Shape::Path { .. }) && matches!(s[1].shape, Shape::Column { .. }));
        assert_eq!(s[1].note.as_deref(), Some("part 2 of 2"));
    }

    #[test]
    fn angles() {
        assert_eq!(normalize_angle(135.0), -45.0);
        assert_eq!(normalize_angle(90.0), -90.0);
        assert_eq!(normalize_angle(-100.0), 80.0);
        assert_eq!(normalize_angle(45.0), 45.0);
    }
}
