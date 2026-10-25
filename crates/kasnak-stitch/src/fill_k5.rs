//! Wave-K5 tatami variants (D-60): radial (FS-05), guided (FS-06), textured (FS-07) and
//! stamped (FS-08) fills and split lines (FS-09). All of them keep the tatami's rows (and so
//! its density, D-33); they change where the rows run or where the needle points fall.
//!
//! **Needle lines** (texture, stamps, split lines): polylines along which needle points are
//! aligned. Every row crossing such a line gets a needle point exactly on it (crossings at
//! less than [`NEEDLE_MIN_DEG`] to the row are ignored — they would smear into a long
//! groove); regular grid points closer than the row's minimum gap
//! (`max(min stitch, length / 4)`) to it are dropped, and of two crossings closer than that
//! gap only the first is kept. The penetrations of neighbouring rows line up along the line,
//! which shows as a fine groove: the drawing appears embossed in the fill. Textures tile a
//! pattern (`FillTexture`: `scale` mm tiles at `angle_deg`, anchored at the shape origin, so
//! the texture moves with the object); stamps and split lines are given in shape coordinates.
//!
//! **Radial fill**: rows are rays from `radial_centre` (shape coordinates), sewn as a tatami in
//! polar coordinates (`x` = distance from the centre, `y` = angle × outer radius `R`) with the
//! usual cells, routing and hidden travel (`fill::route_cells`). `N ≈ 2πR / s` rays (`s` =
//! adjacent row spacing, `N` a multiple of `2^L`) keep the spacing at the outer edge; nearer the
//! centre rays are dropped in bands: band `l` (from `0.8·R / 2^l` outwards, seams waving by up to
//! ±18 % with phases seeded from the object id, slivers merged into a neighbour band) holds the
//! rays whose index has at least `l` trailing zero bits, so the spacing stays between 0.8 and
//! 1.6 × `s` and the fill sews close to the tatami's thread per area (D-33; measured in
//! `tests_k5::radial_fill_keeps_density`). Bands are sewn from the outline inwards: each piece
//! starts on its outer side and ends on its inner side, and travel inside the seam counts as
//! hidden (the inner bands are sewn later), so holes and arms cost (almost) no trims. A small
//! star {8/3} of stitches closes the eye at the centre last. `angle_deg` turns the ray pattern.

use crate::common::{FLATTEN_TOL, Plan, num};
use crate::fill::{FillFx, FillSpec, RouteSpec, Variants, build_cells};
use crate::motif::Drawing;
use kasnak_core::{Affine, FillParams, Motif, MotifKind, Path, Point, Result};
use kasnak_geom::polygon::all_rings;
use kasnak_geom::{Polygon, ScanRow, SegmentIndex};

/// Needle-line crossings flatter than this (degrees to the row) are ignored.
pub(crate) const NEEDLE_MIN_DEG: f64 = 15.0;
/// At most this many texture tiles per object (huge shapes with tiny tiles skip the texture).
const MAX_TILES: f64 = 250_000.0;
/// Radial fill: the outermost band (all rays) reaches in to this share of the outer radius.
const RADIAL_FIRST_BAND: f64 = 0.8;
/// Radial fill: band seams vary by up to this share of their radius around the centre.
const RADIAL_STAGGER: f64 = 0.18;
/// Radial fill: band pieces thinner than this (mm) next to the outline join the neighbouring band.
const RADIAL_SLIVER: f64 = 1.5;
/// Radial fill: inner band pieces thinner than this share of the band width join the outer band.
const RADIAL_INNER_MERGE: f64 = 0.6;

/// A patterned fill's tiles.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Texture {
    drawing: Drawing,
    scale: f64,
    angle: f64,
}

/// The wave-K5 fill parameters resolved for one object (design coordinates).
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct FillK5 {
    /// Radial fill centre.
    pub radial: Option<Point>,
    /// Guide curves (at most two), flattened.
    pub guides: Vec<Vec<Point>>,
    /// Patterned fill.
    pub texture: Option<Texture>,
    /// Stamps and split lines, flattened.
    pub lines: Vec<Vec<Point>>,
    /// The object's transform (texture tiles are laid out in shape coordinates).
    pub transform: Affine,
}

fn flatten(paths: &[Path], t: &Affine) -> Vec<Vec<Point>> {
    paths
        .iter()
        .take(256)
        .flat_map(|p| p.transform(t).flatten(FLATTEN_TOL))
        .map(|pl| {
            let mut pts: Vec<Point> = pl
                .points
                .into_iter()
                .filter(|p| p.is_finite() && p.x.abs() < 1e6 && p.y.abs() < 1e6)
                .collect();
            if pl.closed && pts.len() >= 3 {
                pts.push(pts[0]);
            }
            pts
        })
        .filter(|l| l.len() >= 2)
        .collect()
}

impl FillK5 {
    /// Resolve the K5 fields of `p` (`motifs` = the design's motifs, for textures).
    pub fn of(p: &FillParams, transform: &Affine, motifs: &[Motif]) -> Result<FillK5> {
        let radial = p
            .radial_centre
            .map(|c| transform.apply(c))
            .filter(|c| c.is_finite() && c.x.abs() < 1e6 && c.y.abs() < 1e6);
        let guides: Vec<Vec<Point>> = flatten(&p.guide_curves, transform).into_iter().take(2).collect();
        let texture = match &p.texture {
            Some(t) => {
                let scale = num(t.scale, 1.0, 1000.0, 6.0);
                Some(Texture {
                    drawing: crate::motif::resolve(&t.pattern, MotifKind::Pattern, motifs, scale)?,
                    scale,
                    angle: num(t.angle_deg, -1e6, 1e6, 0.0).to_radians(),
                })
            }
            None => None,
        };
        let mut lines = flatten(&p.stamps, transform);
        lines.extend(flatten(&p.split_lines, transform));
        Ok(FillK5 { radial, guides, texture, lines, transform: *transform })
    }

    /// True when no K5 effect is set (the fill sews exactly as before wave K5).
    pub fn is_none(&self) -> bool {
        self.radial.is_none() && self.guides.is_empty() && self.texture.is_none() && self.lines.is_empty()
    }

    /// Needle lines over `polys` (design coordinates): stamps, split lines and the texture
    /// tiles covering the shape. `None` when there are none.
    pub fn needles(&self, polys: &[Polygon]) -> Option<Vec<Vec<Point>>> {
        let mut out = self.lines.clone();
        if let Some(t) = &self.texture
            && let Some(inv) = self.transform.inverse()
        {
            let b = kasnak_geom::polygon::bounds(polys);
            if !b.is_empty() {
                // Shape-space bounds → tile index range (tiles rotated by the texture angle).
                let corners = [b.min, Point::new(b.max.x, b.min.y), b.max, Point::new(b.min.x, b.max.y)];
                let (mut i0, mut i1, mut j0, mut j1) =
                    (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
                for c in corners {
                    let q = inv.apply(c).rotate(-t.angle) * (1.0 / t.scale);
                    i0 = i0.min(q.x);
                    i1 = i1.max(q.x);
                    j0 = j0.min(q.y);
                    j1 = j1.max(q.y);
                }
                let (i0, i1, j0, j1) = (i0.floor() - 1.0, i1.ceil(), j0.floor() - 1.0, j1.ceil());
                if (i1 - i0 + 1.0) * (j1 - j0 + 1.0) <= MAX_TILES {
                    let to_world = |q: Point| self.transform.apply((q * t.scale).rotate(t.angle));
                    let mut j = j0;
                    while j <= j1 {
                        let mut i = i0;
                        while i <= i1 {
                            for line in &t.drawing.lines {
                                out.push(
                                    line.iter().map(|q| to_world(Point::new(i + q.x, j + q.y))).collect(),
                                );
                            }
                            i += 1.0;
                        }
                        j += 1.0;
                    }
                }
            }
        }
        (!out.is_empty()).then_some(out)
    }
}

/// Needle lines mapped into a fill's local frame (rows horizontal) as an index.
pub(crate) fn needle_index(lines: &[Vec<Point>], map: impl Fn(Point) -> Point) -> SegmentIndex {
    let mut segs = Vec::new();
    for l in lines {
        let m: Vec<Point> = l.iter().map(|p| map(*p)).collect();
        for w in m.windows(2) {
            if w[0].dist(w[1]) > 1e-9 {
                segs.push((w[0], w[1]));
            }
        }
    }
    SegmentIndex::new(segs)
}

/// Positions along a row (local frame, row at `y` from `xs` to `xe`) where needle lines
/// cross it steeply enough, at least `gap` from the row ends and from each other.
pub(crate) fn needle_xs(idx: &SegmentIndex, y: f64, xs: f64, xe: f64, gap: f64) -> Vec<f64> {
    if idx.is_empty() || xe - xs <= 2.0 * gap {
        return Vec::new();
    }
    let min_sin = NEEDLE_MIN_DEG.to_radians().sin();
    let mut v: Vec<f64> = idx
        .crossings(Point::new(xs, y), Point::new(xe, y))
        .into_iter()
        .filter(|c| {
            let (a, b) = idx.segment(c.segment);
            (b - a).normalized().y.abs() >= min_sin
        })
        .map(|c| c.point.x)
        .filter(|&x| x > xs + gap && x < xe - gap)
        .collect();
    v.sort_by(f64::total_cmp);
    let mut out: Vec<f64> = Vec::with_capacity(v.len());
    for x in v {
        if out.last().is_none_or(|&l| x - l >= gap) {
            out.push(x);
        }
    }
    out
}

/// Merge row grid positions (sorted) with needle-line positions (sorted): grid points closer
/// than `gap` to a needle position are dropped.
pub(crate) fn merge_needles(grid: &[f64], forced: &[f64], gap: f64) -> Vec<f64> {
    let mut out = Vec::with_capacity(grid.len() + forced.len());
    let mut j = 0;
    for &g in grid {
        while j < forced.len() && forced[j] <= g {
            out.push(forced[j]);
            j += 1;
        }
        let near_prev = j > 0 && g - forced[j - 1] < gap;
        let near_next = j < forced.len() && forced[j] - g < gap;
        if !near_prev && !near_next {
            out.push(g);
        }
    }
    out.extend_from_slice(&forced[j..]);
    out
}

// ---------------------------------------------------------------------------------------
// Guided fill (FS-06)
// ---------------------------------------------------------------------------------------

/// Oriented segments of the guide curves (the second curve turned to run like the first) and
/// their length-weighted mean direction; `None` when the guides have no length. Curves are
/// thinned to at most 64 segments each.
/// Oriented guide segments `(segment, unit direction)` and their mean direction.
pub(crate) type GuideField = (Vec<([Point; 2], Point)>, Point);

pub(crate) fn guide_field(guides: &[Vec<Point>]) -> Option<GuideField> {
    let mut segs: Vec<([Point; 2], Point)> = Vec::new();
    let mut first_dir: Option<Point> = None;
    for g in guides.iter().take(2) {
        let mut pts = kasnak_geom::simplify(g, 0.05);
        let len = kasnak_geom::polyline::length(&pts);
        if len < 1e-6 {
            continue;
        }
        if pts.len() > 65 {
            pts = kasnak_geom::resample(&pts, false, len / 64.0, 180.0);
        }
        let chord = (pts[pts.len() - 1] - pts[0]).normalized();
        let chord = if chord == Point::ZERO { (pts[1] - pts[0]).normalized() } else { chord };
        match first_dir {
            None => first_dir = Some(chord),
            Some(f) if f.dot(chord) < 0.0 => pts.reverse(),
            _ => {}
        }
        for w in pts.windows(2) {
            let d = (w[1] - w[0]).normalized();
            if d != Point::ZERO {
                segs.push(([w[0], w[1]], d));
            }
        }
    }
    if segs.is_empty() {
        return None;
    }
    let sum = segs.iter().fold(Point::ZERO, |acc, (s, d)| acc + *d * s[0].dist(s[1]));
    let mean = if sum.normalized() == Point::ZERO {
        first_dir.unwrap_or(Point::new(1.0, 0.0))
    } else {
        sum.normalized()
    };
    Some((segs, mean))
}

// ---------------------------------------------------------------------------------------
// Radial fill (FS-05)
// ---------------------------------------------------------------------------------------

/// Polar frame of a radial fill.
#[derive(Debug, Clone, Copy)]
struct Polar {
    c: Point,
    theta0: f64,
    /// Outer radius (scale of the angular coordinate).
    r: f64,
}

impl Polar {
    fn to_local(self, p: Point) -> Point {
        let d = p - self.c;
        let th = (d.y.atan2(d.x) - self.theta0).rem_euclid(std::f64::consts::TAU);
        Point::new(d.length(), th * self.r)
    }

    fn to_world(self, q: Point) -> Point {
        let th = self.theta0 + q.y / self.r;
        self.c + Point::new(th.cos(), th.sin()) * q.x
    }

    /// Angle of `p` seen from the centre.
    fn angle(&self, p: Point) -> f64 {
        let d = p - self.c;
        d.y.atan2(d.x)
    }

    /// The polygons in polar coordinates, repeated over four turns (−2πR … +4πR) so routes may
    /// wrap around the seam and the frame may be turned by up to one turn. Rings winding around
    /// the centre are closed along `x = 0`.
    fn polys(&self, polys: &[Polygon]) -> Vec<Polygon> {
        let tau = std::f64::consts::TAU;
        let period = tau * self.r;
        let wrap = |a: f64| (a + std::f64::consts::PI).rem_euclid(tau) - std::f64::consts::PI;
        let mut rings: Vec<Vec<Point>> = Vec::new();
        for ring in all_rings(polys) {
            if ring.len() < 3 {
                continue;
            }
            // Densify: steps of at most 2 mm and 2° as seen from the centre.
            let mut dense: Vec<Point> = Vec::with_capacity(ring.len() * 2);
            let n = ring.len();
            for i in 0..n {
                let (a, b) = (ring[i], ring[(i + 1) % n]);
                let dth = wrap(self.angle(b) - self.angle(a)).abs();
                let k = ((a.dist(b) / 2.0).max(dth.to_degrees() / 2.0).ceil() as usize).clamp(1, 4096);
                for j in 0..k {
                    dense.push(a.lerp(b, j as f64 / k as f64));
                }
            }
            let first = self.to_local(dense[0]);
            let mut local = vec![first];
            let mut th = first.y / self.r;
            let mut prev = self.angle(dense[0]);
            for &p in &dense[1..] {
                let a = self.angle(p);
                th += wrap(a - prev);
                prev = a;
                local.push(Point::new((p - self.c).length(), th * self.r));
            }
            let close = th + wrap(self.angle(dense[0]) - prev);
            let winding = ((close * self.r - first.y) / period).round();
            if winding != 0.0 {
                let end_y = first.y + winding * period;
                local.push(Point::new(first.x, end_y));
                local.push(Point::new(0.0, end_y));
                local.push(Point::new(0.0, first.y));
            }
            let shift = if winding != 0.0 { winding.abs() * period } else { period };
            for k in [-1.0, 0.0, 1.0, 2.0] {
                rings.push(local.iter().map(|q| Point::new(q.x, q.y + k * shift)).collect());
            }
        }
        kasnak_geom::polygons_from_rings(&rings)
    }
}

/// The rays of a radial fill: `n` rays (a multiple of `2^levels`, so the level pattern wraps
/// around seamlessly), their levels and the band seams.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Rays {
    pub n: usize,
    levels: u32,
    r0: f64,
    r_min: f64,
    /// Angle of ray 0's left edge (the fill angle).
    theta0: f64,
    seed: u64,
}

impl Rays {
    /// Rays for an outer radius `r_out` and adjacent row spacing `s`; `seed` (from the object
    /// id) varies the seams.
    pub fn new(r_out: f64, s: f64, theta0: f64, seed: u64) -> Rays {
        let tau = std::f64::consts::TAU;
        let r_min = (2.0 * s).max(0.3);
        let r0 = RADIAL_FIRST_BAND * r_out;
        // Band l begins at r0 / 2^l; the innermost one reaches r_min.
        let levels = ((r0 / r_min).log2().floor()).clamp(0.0, 24.0) as u32;
        let unit = 1usize << levels;
        let n0 = tau * r_out / s;
        let n = (((n0 / unit as f64).round() as usize).max(1) * unit).clamp(8, 8_000_000);
        Rays { n, levels, r0, r_min, theta0, seed }
    }

    /// Level of ray `k` (trailing zero bits, capped).
    pub fn level(&self, k: usize) -> u32 {
        if k == 0 { self.levels } else { k.trailing_zeros().min(self.levels) }
    }

    /// Angle of ray `k`.
    pub fn angle(&self, k: usize) -> f64 {
        self.theta0 + (k as f64 + 0.5) * std::f64::consts::TAU / self.n as f64
    }

    /// Radius of seam `l` (where band `l` begins; `l` = 0 is the outermost band) on ray `k`:
    /// `r0 / 2^l` varied by up to ±[`RADIAL_STAGGER`] with a smooth wave around the centre
    /// (three waves of 12–31 mm with phases seeded from the object id), so seams are neither
    /// circles nor regular. The innermost band begins at the smallest radius.
    pub fn boundary(&self, l: u32, k: usize) -> f64 {
        if l >= self.levels {
            return self.r_min;
        }
        let r = self.r0 / 2f64.powi(l as i32);
        let th = self.angle(k);
        let mut wave = 0.0;
        for (i, (len, amp)) in [(12.0, 0.5), (19.0, 0.3), (31.0, 0.2)].into_iter().enumerate() {
            let waves = (std::f64::consts::TAU * r / len).round().max(2.0);
            let phase =
                crate::common::unit(self.seed, 0x7261_6469 + i as u64, l as u64) * std::f64::consts::TAU;
            wave += amp * (waves * th + phase).sin();
        }
        (r * (1.0 + RADIAL_STAGGER * wave)).max(self.r_min)
    }

    /// Seam `l` on ray `k` adjusted for the ray part `(a, b)`: an outer piece thinner than
    /// [`RADIAL_SLIVER`] (at most 35 % of the inner band's width) joins the inner band, an inner
    /// piece thinner than [`RADIAL_INNER_MERGE`] × that width joins the outer band, so no
    /// slivers cut cells along outlines and holes.
    fn seam(&self, l: u32, k: usize, a: f64, b: f64) -> f64 {
        let bnd = self.boundary(l, k);
        if l >= self.levels || bnd <= a || bnd >= b {
            return bnd;
        }
        // Nominal width of the inner band (l + 1).
        let w = 0.5 * self.r0 / 2f64.powi(l as i32);
        if b - bnd < RADIAL_SLIVER.min(0.35 * w) {
            // A thin outer piece joins the inner band (a little more open there).
            b
        } else if bnd - a < RADIAL_INNER_MERGE * w {
            // A thin inner piece (e.g. along a hole) joins the outer band (a little denser).
            a
        } else {
            bnd
        }
    }

    /// Where ray `k` starts.
    #[cfg(test)]
    pub fn start(&self, k: usize) -> f64 {
        self.boundary(self.level(k), k)
    }
}

/// The parts of ray `k` inside the shape: `(from, to)` distances from the centre.
fn ray_spans(index: &SegmentIndex, c: Point, th: f64, far: f64) -> Vec<(f64, f64)> {
    let dir = Point::new(th.cos(), th.sin());
    let mut ts: Vec<f64> = vec![0.0];
    ts.extend(index.crossings(c, c + dir * far).into_iter().map(|x| x.t * far));
    ts.push(far);
    ts.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    let mut spans: Vec<(f64, f64)> = Vec::new();
    for w in ts.windows(2) {
        let (a, b) = (w[0], w[1]);
        if !index.point_inside(c + dir * (0.5 * (a + b))) {
            continue;
        }
        match spans.last_mut() {
            Some(l) if (l.1 - a).abs() < 1e-9 => l.1 = b,
            _ => spans.push((a, b)),
        }
    }
    spans
}

/// Needle points of the centre dot: an eight-pointed star polygon {8/3} on a circle of radius
/// `r` around `c` (chords pass 0.38 r from the centre, no needle point at the centre), from
/// the point nearest `near` back to it.
fn centre_dot(c: Point, r: f64, near: Option<Point>) -> Vec<Point> {
    let pts: Vec<Point> = (0..8)
        .map(|i| {
            let a = i as f64 * std::f64::consts::FRAC_PI_4;
            c + Point::new(a.cos(), a.sin()) * r
        })
        .collect();
    let start =
        near.map_or(0, |p| (0..8).min_by(|&i, &j| pts[i].dist(p).total_cmp(&pts[j].dist(p))).unwrap_or(0));
    (0..=8).map(|i| pts[(start + 3 * i) % 8]).collect()
}

/// Radial tatami of `polys` around `centre` (design coordinates). Empty when no ray fits.
///
/// Sewn in bands from the outline inwards: band `l` holds the rays of level ≥ `l` between
/// their seams. Every band ends on its inner side, and travel between the pieces of a band
/// runs through the bands still to come (counted as hidden), so holes and separate arms cost
/// no trims; all row-to-row connections are short steps along a seam. A small star of
/// stitches closes the centre last.
pub(crate) fn radial(
    polys: &[Polygon],
    centre: Point,
    spec: &FillSpec,
    fx: &FillFx,
    entry: Option<Point>,
    exit: Option<Point>,
) -> Plan {
    let tau = std::f64::consts::TAU;
    let s = spec.spacing;
    let index = SegmentIndex::from_polygons(polys);
    let mut c = centre;
    if index.nearest(c, 1e-4).is_some() {
        // Exactly on the outline: the polar map would be singular there.
        c += Point::new(1e-3, 7e-4);
    }
    let r_out = all_rings(polys).iter().flat_map(|r| r.iter()).map(|p| p.dist(c)).fold(0.0, f64::max);
    if !r_out.is_finite() || r_out < 2.0 * s {
        return Plan::new();
    }
    let rays = Rays::new(r_out, s, spec.angle, fx.seed);
    let n = rays.n;
    let sv = r_out * tau / n as f64;
    let far = r_out + 1.0;
    let raw: Vec<Vec<(f64, f64)>> = (0..n).map(|k| ray_spans(&index, c, rays.angle(k), far)).collect();
    let rs = RouteSpec {
        spacing: sv,
        travel_inset: spec.travel_inset,
        travel_len: spec.travel_len,
        hidden: spec.hidden,
        outside_tol: spec.pull_comp.max(0.0) + 0.15,
    };
    // One polar frame for all bands: its polygons span several turns, so a band whose round
    // starts at ray `shift` keeps its rows at y = (shift + j + ½)·sv without wrapping, and the
    // travel router is built once.
    let polar = Polar { c, theta0: spec.angle, r: r_out };
    let period = tau * r_out;
    let local = polar.polys(polys);
    let router = crate::fill::TravelRouter::new(&local, spec.travel_inset);
    let needles = fx.needles.as_ref().map(|lines| {
        // Needle lines in polar coordinates over two turns (segments across the seam are left
        // out).
        let mut segs = Vec::new();
        for line in lines.iter() {
            let dense = kasnak_geom::densify(line, false, 0.5);
            let m: Vec<Point> = dense.iter().map(|p| polar.to_local(*p)).collect();
            for w in m.windows(2) {
                if (w[1].y - w[0].y).abs() < 0.5 * period && w[0].dist(w[1]) > 1e-9 {
                    for turn in [0.0, period] {
                        segs.push((Point::new(w[0].x, w[0].y + turn), Point::new(w[1].x, w[1].y + turn)));
                    }
                }
            }
        }
        SegmentIndex::new(segs)
    });
    // The centre dot (when the centre is well inside the shape) covers the innermost eye.
    let r_dot = rays.r_min + 0.1;
    let dot = index.point_inside(c) && index.nearest(c, r_dot + 0.2).is_none();
    // Directions that miss the shape: when there are some, every band's round starts after
    // the widest such gap, so a band's rows run without a break (its first or last row is then
    // next to where the previous band ended).
    let gap_end = {
        let (mut best, mut best_len, mut run) = (None, 0usize, 0usize);
        for j in 0..2 * n {
            if raw[j % n].is_empty() {
                run += 1;
            } else {
                if run > best_len && run < n {
                    best_len = run;
                    best = Some(j % n);
                }
                run = 0;
            }
        }
        best
    };
    let mut plan = Plan::new();
    let mut cur = entry;
    for l in 0..=rays.levels {
        // The band's round starts after the widest gap, else at the ray nearest the needle.
        let shift = match (gap_end, cur) {
            (Some(g), _) => g,
            (None, Some(p)) => ((polar.to_local(p).y / sv).floor() as usize) % n,
            (None, None) => 0,
        };
        let base_y = shift as f64 * sv;
        // Local position of a design point within this band's turn.
        let to_local = |p: Point| {
            let q = polar.to_local(p);
            if q.y < base_y { Point::new(q.x, q.y + period) } else { q }
        };
        // Rows are numbered over the band's rays that cross the shape: a ray whose band part
        // lies beyond the outline does not separate its neighbours, a direction that misses
        // the shape does.
        let mut rows: Vec<ScanRow> = Vec::new();
        let mut row_ray: Vec<usize> = Vec::new();
        let mut row_index: i64 = 0;
        for j in 0..n {
            let k = (j + shift) % n;
            if rays.level(k) < l {
                continue;
            }
            if raw[k].is_empty() {
                row_index += 1;
                continue;
            }
            let spans: Vec<(f64, f64)> = raw[k]
                .iter()
                .map(|&(a, b)| {
                    let lo = rays.seam(l, k, a, b);
                    let hi = if l == 0 { f64::INFINITY } else { rays.seam(l - 1, k, a, b) };
                    (a.max(lo), b.min(hi))
                })
                .filter(|(a, b)| b > a)
                .collect();
            if !spans.is_empty() {
                rows.push(ScanRow { index: row_index, y: base_y + (j as f64 + 0.5) * sv, spans });
                row_ray.push(k);
                row_index += 1;
            }
        }
        let mut cells = build_cells(&rows, spec.min_segment, spec.pull_comp);
        if cells.is_empty() {
            continue;
        }
        for span in cells.iter_mut().flat_map(|cl| cl.spans.iter_mut()) {
            let i = rows.partition_point(|r| r.index < span.k);
            let Some(&k) = row_ray.get(i) else { continue };
            // Band seams are not on the outline: no pull compensation there.
            let part = raw[k].iter().find(|p| p.0 <= span.x0 + 1e-9 && span.x1 <= p.1 + 1e-9).copied();
            let (a, b) = part.unwrap_or((span.x0, span.x1));
            if span.x0 > a + 1e-9 {
                span.c0 = 0.0;
            }
            if span.x1 < b - 1e-9 {
                span.c1 = 0.0;
            } else if let Some(r) = &fx.rough {
                let cap = crate::common::ROUGH_MAX_FRACTION * (span.x1 - span.x0);
                span.c1 -= r.depth(1, k as i64).min(cap);
            }
        }
        // Every cell ends on its inner side (towards the bands still to come) and starts on its
        // outer side (where the previous band ended): with an even row count the needle first
        // travels in under the first row.
        let variants: Vec<Variants> = cells
            .iter()
            .map(|cl| {
                let left = cl.spans.len() % 2 == 0;
                let mut fwd = crate::fill::cell_points(cl, false, left, spec, fx, needles.as_ref());
                let mut rev = crate::fill::cell_points(cl, true, left, spec, fx, needles.as_ref());
                if left {
                    let lead_in = |span: &crate::fill::RowSpan, pts: &mut Vec<Point>| {
                        let Some(&inn) = pts.first() else { return };
                        let out = Point::new(span.x1 + span.c1.max(0.0), span.y);
                        let mut pre = kasnak_geom::resample(&[out, inn], false, spec.travel_len, 180.0);
                        pre.pop();
                        pre.append(pts);
                        *pts = pre;
                    };
                    lead_in(&cl.spans[0], &mut fwd);
                    lead_in(&cl.spans[cl.spans.len() - 1], &mut rev);
                }
                [fwd.clone(), fwd, rev.clone(), rev]
            })
            .collect();
        // Travel inside the seam (bands still to come, and the dot) is hidden.
        let inner = |q: Point| -> bool {
            if l >= rays.levels {
                return dot && q.x < r_dot;
            }
            let k = ((q.y.rem_euclid(period) / sv).floor() as usize).min(n - 1);
            q.x < rays.boundary(l, k) - 0.05 && (dot || q.x > rays.r_min)
        };
        let ex = crate::fill::RouteExtras { router: Some(&router), later: Some(&inner) };
        let band = crate::fill::route_cells_in(&local, &cells, &variants, &rs, cur.map(to_local), None, &ex);
        if band.is_empty() {
            continue;
        }
        let link = if plan.is_empty() { crate::common::Link::Jump } else { crate::common::Link::Stitch };
        plan.append(band.map(|q| polar.to_world(q)), link);
        cur = plan.end();
    }
    if dot && !plan.is_empty() {
        let star = centre_dot(c, r_dot, cur);
        let link = if cur.is_some_and(|p| p.dist(star[0]) <= 2.0 * r_dot + 1.0) {
            crate::common::Link::Stitch
        } else {
            crate::common::Link::Jump
        };
        plan.push(link, star);
        cur = plan.end();
    }
    if let (Some(x), Some(p)) = (exit, cur)
        && p.dist(x) > 1.0
    {
        // A pinned exit: travel there (on top, like the tatami's last travel).
        let x = if index.point_inside(x) { x } else { index.nearest(x, f64::INFINITY).map_or(x, |q| q.0) };
        let inside = !index.crosses(p, x, 1e-6) && index.point_inside(p.lerp(x, 0.5));
        let link = if inside { crate::common::Link::Stitch } else { crate::common::Link::Jump };
        let pts = if inside {
            kasnak_geom::resample(&[p, x], false, spec.travel_len, 180.0).into_iter().skip(1).collect()
        } else {
            vec![x]
        };
        plan.push(link, pts);
    }
    plan
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_drops_grid_points_near_needles() {
        let grid = [0.0, 4.0, 8.0, 12.0];
        let forced = [3.5, 6.0, 12.5];
        assert_eq!(merge_needles(&grid, &forced, 1.0), vec![0.0, 3.5, 6.0, 8.0, 12.5]);
        assert_eq!(merge_needles(&grid, &[], 1.0), grid.to_vec());
    }

    #[test]
    fn radial_levels_keep_mean_density() {
        // Rays crossing a circle of radius r: mean count ≈ 2πr / s between the level radii.
        let rays = Rays::new(30.0, 0.2, 0.0, 7);
        let n = rays.n;
        let starts: Vec<f64> = (0..n).map(|k| rays.start(k)).collect();
        let count = |r: f64| starts.iter().filter(|&&r0| r0 <= r).count() as f64;
        assert!((std::f64::consts::TAU * 30.0 / n as f64 - 0.2).abs() < 0.2 * 0.03, "outer spacing");
        for r in [2.0, 5.0, 11.0, 19.0, 29.0] {
            let spacing = std::f64::consts::TAU * r / count(r);
            assert!(spacing > 0.2 * 0.7 && spacing < 0.2 * 1.7, "r {r}: spacing {spacing} ({n} rays)");
        }
    }
}
