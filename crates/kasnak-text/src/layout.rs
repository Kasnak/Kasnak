//! Line layout and baselines, shared by the built-in stroke fonts and outline fonts.
//!
//! Shaping (font specific) produces, per line, a list of [`ShapedGlyph`]s whose geometry is in
//! *glyph-local* millimetres: origin at the pen position on the baseline, Y down. This
//! module positions the lines and glyphs:
//!
//! - pen positions advance by the glyph advance (kerning included) plus `letter_spacing`
//!   between clusters; the line width excludes trailing letter spacing;
//! - `align` puts the line start at `0` (left), `-width/2` (center) or `-width` (right),
//!   so the baseline anchor of the first line is the origin;
//! - line `i` is offset by `i * line_spacing * height_mm` "downwards" in the glyph frame;
//! - on curved baselines every glyph is placed rigidly: its baseline centre is put at the
//!   arc length `pen + advance / 2` and the glyph is rotated to the local direction.

use kasnak_core::fmath::KMath as _;
use std::f64::consts::PI;

use kasnak_core::{Affine, Baseline, Error, Path, Point, Result, StitchKind, TextAlign, TextSpec, Underlay};

// Explicit satin column rails of a part (`Shape::Column`): outline-font satin columns (LT-24)
// and variable-width strokes of converted fonts.
pub(crate) use kasnak_stitch::lettering::ColumnRails;

/// One object-to-be of a glyph: a path in glyph-local millimetres and its stitch type.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Part {
    /// The object's path. For a [`ColumnRails`] part: the closed outline of the column (used
    /// for border and shadow areas; the object itself gets `Shape::Column`).
    pub path: Path,
    pub stitch: StitchKind,
    /// Underlay to use instead of the text object's (lettering underlay of built-in fonts,
    /// `Underlay::None` for travel runs).
    pub underlay: Option<Underlay>,
    /// Hidden travel run between strokes: no lock stitches.
    pub travel: bool,
    /// `Some`: the object is a satin column with these rails (`Shape::Column`).
    pub column: Option<ColumnRails>,
    /// `Some(passes)`: an unmaterialised hollow piece (`hollow.rs`): rings of needle points as
    /// closed subpaths, outer ring first; sewn as one `Manual` path once its start is known.
    pub hollow: Option<u8>,
}

impl Part {
    /// A part that uses the text object's underlay and locks.
    pub(crate) fn new(path: Path, stitch: StitchKind) -> Part {
        Part { path, stitch, underlay: None, travel: false, column: None, hollow: None }
    }

    /// The object shape of this part after the placement `t`.
    pub(crate) fn shape(&self, t: &Affine) -> kasnak_core::Shape {
        match &self.column {
            Some(c) => {
                let c = c.transform(t);
                kasnak_core::Shape::Column { rail_a: c.rail_a, rail_b: c.rail_b, rungs: c.rungs }
            }
            None => kasnak_core::Shape::Path { path: self.path.transform(t) },
        }
    }
}

/// A shaped glyph (or cluster) ready for placement.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ShapedGlyph {
    /// Source text of the cluster, used for object names.
    pub label: String,
    /// Advance in mm, kerning included.
    pub advance: f64,
    /// True if letter spacing is added after this glyph (last glyph of a cluster).
    pub cluster_end: bool,
    pub parts: Vec<Part>,
    /// Characters of the line this glyph shows: indices into the line's characters (after
    /// `\r` removal, before tab expansion). Glyphs of one cluster share the range. Used for
    /// per-letter overrides (LT-10); may be empty for synthetic glyphs.
    pub chars: std::ops::Range<usize>,
    /// Glyph outline in glyph-local mm (outline fonts only): satin columns (LT-24) are built
    /// from it.
    pub outline: Option<Path>,
    /// East Asian fonts: side of the square cell a character takes in vertical text (mm).
    pub cell: Option<f64>,
}

pub(crate) type ShapedLine = Vec<ShapedGlyph>;

/// Where a glyph goes: glyph-local → text-local transform and its rotation (radians,
/// positive = clockwise on screen).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Placement {
    pub transform: Affine,
    pub rotation: f64,
}

/// Pen position of every glyph (relative to the alignment anchor) and the line width.
pub(crate) fn pen_positions(line: &[ShapedGlyph], letter_spacing: f64, align: TextAlign) -> (Vec<f64>, f64) {
    let mut pens = Vec::with_capacity(line.len());
    let mut x = 0.0;
    for (k, g) in line.iter().enumerate() {
        pens.push(x);
        x += g.advance;
        if k + 1 < line.len() && g.cluster_end {
            x += letter_spacing;
        }
    }
    let width = x;
    let start = match align {
        TextAlign::Left => 0.0,
        TextAlign::Center => -width / 2.0,
        TextAlign::Right => -width,
    };
    for p in &mut pens {
        *p += start;
    }
    (pens, width)
}

/// Arc-length parametrisation of a flattened path baseline.
#[derive(Debug, Clone)]
struct Track {
    pts: Vec<Point>,
    cum: Vec<f64>,
    closed: bool,
}

impl Track {
    fn new(path: &Path) -> Result<Track> {
        let poly = path
            .flatten(0.02)
            .into_iter()
            .find(|p| p.points.len() >= 2)
            .ok_or_else(|| Error::Invalid("text baseline path is empty".into()))?;
        let mut pts = poly.points;
        if pts.iter().any(|p| !p.is_finite()) {
            return Err(Error::Invalid("text baseline path has non-finite points".into()));
        }
        if poly.closed {
            pts.push(pts[0]);
        }
        let mut cum = Vec::with_capacity(pts.len());
        let mut acc = 0.0;
        cum.push(0.0);
        for w in pts.windows(2) {
            acc += w[0].dist(w[1]);
            cum.push(acc);
        }
        if acc < 1e-6 {
            return Err(Error::Invalid("text baseline path has zero length".into()));
        }
        Ok(Track { pts, cum, closed: poly.closed })
    }

    fn length(&self) -> f64 {
        self.cum[self.cum.len() - 1]
    }

    /// Point at arc length `u`; closed paths wrap, open paths extend along their end segments.
    fn point_at(&self, u: f64) -> Point {
        let total = self.length();
        let n = self.pts.len();
        let u = if self.closed { u.rem_euclid(total) } else { u };
        if u <= 0.0 {
            let d = (self.pts[1] - self.pts[0]).normalized();
            return self.pts[0] + d * u;
        }
        if u >= total {
            let d = (self.pts[n - 1] - self.pts[n - 2]).normalized();
            return self.pts[n - 1] + d * (u - total);
        }
        // First index with cum > u.
        let i = self.cum.partition_point(|&c| c <= u).clamp(1, n - 1);
        let (a, b) = (self.pts[i - 1], self.pts[i]);
        let seg = self.cum[i] - self.cum[i - 1];
        let t = if seg > 1e-12 { (u - self.cum[i - 1]) / seg } else { 0.0 };
        a.lerp(b, t)
    }

    /// Glyph position and angle: baseline centre at `u`, chord direction across the advance.
    fn place(&self, u: f64, d: f64, advance: f64) -> (Point, f64) {
        let half = (advance / 2.0).max(0.05);
        let (p0, p1) = (self.point_at(u - half), self.point_at(u + half));
        let dir = p1 - p0;
        let theta = if dir.length() > 1e-9 { dir.y.k_atan2(dir.x) } else { 0.0 };
        let normal = Point::new(-theta.k_sin(), theta.k_cos());
        (self.point_at(u) + normal * d, theta)
    }
}

/// Distance between the letters of vertical text (LT-19) as a factor of the cap height
/// (`TextSpec::letter_spacing` is added).
pub const VERTICAL_LETTER_STEP: f64 = 1.3;

/// Vertical text (LT-19): every line is a column of upright letters stacked top to bottom,
/// each letter (cluster) centred on the column axis by its ink. Letter `k` of a column sits
/// with its baseline at `start + k · step + height` (`step = VERTICAL_LETTER_STEP · height +
/// letter_spacing`, spaces take a step too); `align` puts the column top (`start`) at 0
/// (left = top), centres the column on the origin, or ends it there (right = bottom). Line
/// `i` is the column at `x = i · line_spacing · height`. The baseline setting is ignored.
///
/// East Asian fonts ([`ShapedGlyph::cell`]) are set as those languages are: the characters sit in
/// square cells (the step is the cell, and a full-width character is centred by its cell, so a
/// comma stays in its corner), and the columns run from right to left.
fn place_vertical(lines: &[ShapedLine], spec: &TextSpec) -> Vec<Vec<Placement>> {
    let h = spec.height_mm;
    let cell = lines.iter().flatten().find_map(|g| g.cell);
    let step = cell.unwrap_or(VERTICAL_LETTER_STEP * h) + spec.letter_spacing;
    let towards = if cell.is_some() { -1.0 } else { 1.0 };
    let mut out = Vec::with_capacity(lines.len());
    for (i, line) in lines.iter().enumerate() {
        let x = towards * i as f64 * spec.line_spacing * h;
        // Clusters: runs of glyphs up to `cluster_end`.
        let mut clusters: Vec<std::ops::Range<usize>> = Vec::new();
        let mut start = 0;
        for (k, g) in line.iter().enumerate() {
            if g.cluster_end || k + 1 == line.len() {
                clusters.push(start..k + 1);
                start = k + 1;
            }
        }
        let n = clusters.len();
        let length = if n == 0 { 0.0 } else { (n - 1) as f64 * step + h };
        let top = match spec.align {
            TextAlign::Left => 0.0,
            TextAlign::Center => -length / 2.0,
            TextAlign::Right => -length,
        };
        let mut placed = vec![Placement { transform: Affine::IDENTITY, rotation: 0.0 }; line.len()];
        for (k, c) in clusters.iter().enumerate() {
            let baseline = top + k as f64 * step + h;
            // Pens inside the cluster and its ink box.
            let mut pen = 0.0;
            let mut ink = kasnak_core::Rect::EMPTY;
            let mut pens = Vec::with_capacity(c.len());
            for g in &line[c.clone()] {
                pens.push(pen);
                for p in &g.parts {
                    ink = ink.union(&p.path.transform(&Affine::translate(pen, 0.0)).bounds());
                }
                pen += g.advance;
            }
            let full_width = cell.is_some_and(|c| pen > 0.8 * c);
            let cx = if ink.is_empty() || full_width { pen / 2.0 } else { ink.center().x };
            for (j, k) in c.clone().enumerate() {
                placed[k] =
                    Placement { transform: Affine::translate(pens[j] - cx + x, baseline), rotation: 0.0 };
            }
        }
        out.push(placed);
    }
    out
}

/// Position every glyph of every line.
pub(crate) fn place_lines(lines: &[ShapedLine], spec: &TextSpec) -> Result<Vec<Vec<Placement>>> {
    if spec.vertical {
        return Ok(place_vertical(lines, spec));
    }
    let track = match &spec.baseline {
        Baseline::Path { path } => Some(Track::new(path)?),
        _ => None,
    };
    let check_radius = |r: f64| -> Result<()> {
        if r.is_finite() && r > 0.0 {
            Ok(())
        } else {
            Err(Error::Invalid(format!("text baseline radius must be positive, got {r}")))
        }
    };
    match spec.baseline {
        Baseline::Arc { radius, .. } | Baseline::Circle { radius } => check_radius(radius)?,
        _ => {}
    }

    let mut out = Vec::with_capacity(lines.len());
    for (i, line) in lines.iter().enumerate() {
        let d = i as f64 * spec.line_spacing * spec.height_mm;
        let (pens, _width) = pen_positions(line, spec.letter_spacing, spec.align);
        let mut placed = Vec::with_capacity(line.len());
        for (g, &pen) in line.iter().zip(&pens) {
            let a = g.advance;
            let u = pen + a / 2.0;
            let (pos, theta) = match &spec.baseline {
                Baseline::Straight => (Point::new(u, d), 0.0),
                &Baseline::Arc { radius, clockwise: true } => {
                    let r = radius - d;
                    check_line_radius(r, i)?;
                    let phi = u / r;
                    (Point::new(r * phi.k_sin(), radius - r * phi.k_cos()), phi)
                }
                &Baseline::Arc { radius, clockwise: false } => {
                    let r = radius + d;
                    let phi = u / r;
                    (Point::new(r * phi.k_sin(), -radius + r * phi.k_cos()), -phi)
                }
                &Baseline::Circle { radius } => {
                    let r = radius - d;
                    check_line_radius(r, i)?;
                    let phi = u / r;
                    (Point::new(r * phi.k_sin(), -r * phi.k_cos()), phi)
                }
                Baseline::Path { .. } => {
                    let t = track.as_ref().expect("track built for path baselines");
                    let anchor = match spec.align {
                        TextAlign::Left => 0.0,
                        TextAlign::Center => t.length() / 2.0,
                        TextAlign::Right => t.length(),
                    };
                    t.place(anchor + u, d, a)
                }
            };
            let transform = Affine::translate(-a / 2.0, 0.0)
                .then(&Affine::rotate(theta))
                .then(&Affine::translate(pos.x, pos.y));
            placed.push(Placement { transform, rotation: normalize_angle(theta) });
        }
        out.push(placed);
    }
    Ok(out)
}

fn check_line_radius(r: f64, line: usize) -> Result<()> {
    if r > 1e-3 {
        Ok(())
    } else {
        Err(Error::Invalid(format!(
            "text line {} does not fit inside the baseline circle (radius too small for the line spacing)",
            line + 1
        )))
    }
}

/// Angle in (-PI, PI].
fn normalize_angle(a: f64) -> f64 {
    let mut a = a.rem_euclid(2.0 * PI);
    if a > PI {
        a -= 2.0 * PI;
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;
    use kasnak_core::RunParams;

    fn glyph(advance: f64) -> ShapedGlyph {
        ShapedGlyph {
            label: "x".into(),
            advance,
            cluster_end: true,
            parts: vec![Part::new(
                Path::polyline(&[Point::ZERO, Point::new(advance, 0.0)], false),
                StitchKind::Run(RunParams::default()),
            )],
            chars: 0..1,
            outline: None,
            cell: None,
        }
    }

    #[test]
    fn pens_and_alignment() {
        let line = vec![glyph(2.0), glyph(3.0), glyph(5.0)];
        let (p, w) = pen_positions(&line, 1.0, TextAlign::Left);
        assert_eq!(p, vec![0.0, 3.0, 7.0]);
        assert_eq!(w, 12.0);
        let (p, _) = pen_positions(&line, 1.0, TextAlign::Center);
        assert_eq!(p[0], -6.0);
        let (p, _) = pen_positions(&line, 1.0, TextAlign::Right);
        assert_eq!(p[2] + 5.0, 0.0);
    }

    #[test]
    fn arc_places_on_circle() {
        let lines = vec![vec![glyph(4.0), glyph(4.0), glyph(4.0)]];
        let spec =
            TextSpec { baseline: Baseline::Arc { radius: 30.0, clockwise: true }, ..TextSpec::default() };
        let pl = place_lines(&lines, &spec).unwrap();
        let centre = Point::new(0.0, 30.0);
        for p in &pl[0] {
            // Baseline centre of the glyph = transform of (advance / 2, 0).
            let q = p.transform.apply(Point::new(2.0, 0.0));
            assert!((q.dist(centre) - 30.0).abs() < 1e-9);
        }
        // The middle glyph sits at the top (origin), unrotated.
        assert!(pl[0][1].transform.apply(Point::new(2.0, 0.0)).dist(Point::ZERO) < 1e-9);
        assert!(pl[0][1].rotation.abs() < 1e-12);
        assert!(pl[0][0].rotation < 0.0 && pl[0][2].rotation > 0.0);
    }

    #[test]
    fn path_track_wraps_and_extends() {
        let t = Track::new(&Path::polyline(&[Point::ZERO, Point::new(10.0, 0.0)], false)).unwrap();
        assert!(t.point_at(-2.0).dist(Point::new(-2.0, 0.0)) < 1e-9);
        assert!(t.point_at(12.0).dist(Point::new(12.0, 0.0)) < 1e-9);
        let sq = Track::new(&Path::rect(0.0, 0.0, 10.0, 10.0)).unwrap();
        assert!((sq.length() - 40.0).abs() < 1e-9);
        assert!(sq.point_at(45.0).dist(Point::new(5.0, 0.0)) < 1e-9);
        assert!(Track::new(&Path::default()).is_err());
    }

    #[test]
    fn invalid_radius_is_an_error() {
        let lines = vec![vec![glyph(1.0)]];
        let spec = TextSpec { baseline: Baseline::Circle { radius: 0.0 }, ..TextSpec::default() };
        assert!(place_lines(&lines, &spec).is_err());
        let spec =
            TextSpec { baseline: Baseline::Arc { radius: f64::NAN, clockwise: true }, ..TextSpec::default() };
        assert!(place_lines(&lines, &spec).is_err());
    }
}
