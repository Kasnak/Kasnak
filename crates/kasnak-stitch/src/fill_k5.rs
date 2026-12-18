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
//! **Radial fill**: rows are spokes from `radial_centre` (shape coordinates), sewn as one tatami
//! in a spoke frame (`x` = distance from the centre, `y` = spoke index × spacing) with the usual
//! cells, routing and hidden travel. `N ≈ 2πR / s` spokes (`s` = adjacent row spacing) give the
//! nominal spacing at the outer edge; inwards, neighbouring pairs end together at staggered radii
//! (a radical-inverse sequence, seeded from the object id) so `2πr / s` spokes cross every circle
//! — exactly the tatami's thread per area (D-33) — and the remaining spokes make room for each
//! other (each new pair takes its room over 3 mm), so the spacing stays even everywhere (CV of
//! thread per 2 mm cell ≈ 0.03, `tests_k5::radial_fill_is_even_for_any_seed`). A small tatami
//! disc closes the centre; the cells are ordered and joined in the design, by travel under
//! spokes sewn later (no more cuts than a tatami of the same shape). `angle_deg` turns the
//! spoke pattern.

use kasnak_core::fmath::KMath as _;
use crate::common::{FLATTEN_TOL, Plan, num};
use crate::fill::{Cell, FillFx, FillSpec, RouteSpec, RowSpan, Variants};
use crate::motif::Drawing;
use kasnak_core::{Affine, FillParams, Motif, MotifKind, Path, Point, Result};
use kasnak_geom::polygon::all_rings;
use kasnak_geom::{Polygon, ScanRow, SegmentIndex};

/// Needle-line crossings flatter than this (degrees to the row) are ignored.
pub(crate) const NEEDLE_MIN_DEG: f64 = 15.0;
/// At most this many texture tiles per object (huge shapes with tiny tiles skip the texture).
const MAX_TILES: f64 = 250_000.0;
/// Radial fill: radius of the centre disc (mm, at least three row spacings); spokes stop there
/// and a small tatami disc closes it.
const RADIAL_CENTRE_DISC: f64 = 1.2;
/// Radial fill: a new pair of spokes takes its room over this distance (mm), centred on its
/// start.
const RADIAL_EMERGE: f64 = 3.0;
/// Radial fill: the centre disc reaches this far over the spokes' starts (mm; they meet: the
/// thread's width closes the seam, and any overlap thickens the 1–2 mm ring).
const RADIAL_DISC_OVERLAP: f64 = 0.0;
/// Radial fill: stitches along a spoke get extra needle points where the spoke bends away from
/// the straight stitch by more than this (mm).
const RADIAL_FOLLOW: f64 = 0.1;
/// Radial fill: a spoke cell may continue across at most this many spokes that lie elsewhere.
const RADIAL_SKIP: i64 = 32;
/// Radial fill: cells of at most this many spokes may start on either side.
const RADIAL_FREE_CELL: usize = 64;
/// Radial fill: outline simplification of the travel-routing polygons (mm).
const RADIAL_ROUTE_TOL: f64 = 0.05;
/// Radial fill: travel counts as hidden within this distance of a later stitch (mm).
const RADIAL_COVER: f64 = 0.35;
/// Radial fill: weight of travel near the centre in route scores (it would thicken the
/// centre, where every spoke passes)...
const RADIAL_CENTRE_TRAVEL: f64 = 6.0;
/// ... within this distance beyond the centre disc (mm).
const RADIAL_CENTRE_ZONE: f64 = 1.5;
/// Radial fill: travel round the centre disc runs this far beyond it (mm).
const RADIAL_DETOUR: f64 = 1.0;
/// Radial fill: cell entries routed per state of the order search (nearest first).
const RADIAL_ROUTE_CANDIDATES: usize = 8;
/// Radial fill: states kept per step of the order search (holes leave pieces that only an
/// early detour reaches without a cut).
const RADIAL_BEAM_WIDTH: usize = 128;
/// Radial fill: travel counts as hidden under spokes within this many spacings (seen at the
/// travel's distance from the centre) on either side.
const RADIAL_AROUND: f64 = 0.75;
/// Radial fill: [`RADIAL_AROUND`] applies from this far beyond the centre disc on (mm); closer
/// in, travel would thicken the centre.
const RADIAL_AROUND_FROM: f64 = 0.3;
/// A spoke part from the pair's start whose partner has none is dropped when shorter than this
/// (mm); longer lone parts are sewn and their cell split ([`split_at_breaks`]).
const RADIAL_LONE: f64 = 1.0;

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
    /// The areas of the objects sewn later over the fill (`GenExtras::hidden`).
    pub hidden: Option<Vec<Polygon>>,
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
        Ok(FillK5 { radial, guides, texture, lines, transform: *transform, hidden: None })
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
    let min_sin = NEEDLE_MIN_DEG.to_radians().k_sin();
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

/// The spokes of a radial fill around `c`.
///
/// `n` spokes (even) in neighbouring pairs `(2p, 2p + 1)` that start at the same distance from
/// the centre and are joined there by the pair's turn. The pairs are ordered by the base-2
/// radical inverse of their index (digitally shifted by the object's seed) and the pair of
/// rank `i` starts at `(i + ½) · s / π`, so `2π r / s` spokes (± one pair) cross every circle
/// (the tatami's density, D-33) for every seed and the starts are spread evenly over the area. No spoke starts
/// inside the centre disc `r_c`.
///
/// Spokes make room for each other: at radius `r` spoke `k` lies at the angle of its share
/// of the spokes present, each weighted by how far its pair has emerged (smoothly from 0 to 1
/// over [`RADIAL_EMERGE`] mm centred on the start, so the room taken before the start
/// balances the thread sewn closer than a spacing after it). A new pair thus opens like a
/// narrow V and its neighbours shift by a fraction of a spacing, so the spacing stays even
/// everywhere instead of leaving a gap until the next pair starts. The angles are tabulated
/// every `h` mm of radius as deviations from the spoke's own direction.
#[derive(Debug, Clone)]
pub(crate) struct Spokes {
    c: Point,
    theta0: f64,
    pub n: usize,
    pub r_c: f64,
    starts: Vec<f64>,
    h: f64,
    samples: usize,
    /// `dev[i * n + k]`: deviation of spoke `k` at radius `r_c + i·h` in spacings.
    dev: Vec<f32>,
}

impl Spokes {
    /// Spokes around `c` for an outer radius `r_out`, adjacent row spacing `s` and fill angle
    /// `theta0`; `seed` (from the object id) varies the starts.
    pub fn new(c: Point, r_out: f64, s: f64, theta0: f64, seed: u64) -> Spokes {
        let tau = std::f64::consts::TAU;
        let n = (((tau * r_out / s) / 2.0).round() as usize).clamp(4, 4_000_000) * 2;
        let r_c = RADIAL_CENTRE_DISC.max(3.0 * s).min(0.25 * r_out);
        let shift = crate::common::mix(seed ^ 0x7261_6469_616c);
        // Pairs in the order of their shifted radical inverse; the pair of rank i starts at
        // (i + ½)·s/π, so exactly the needed number of spokes crosses every circle.
        let mut order: Vec<(u64, usize)> =
            (0..n / 2).map(|p| ((p as u64).reverse_bits() ^ shift, p)).collect();
        order.sort_unstable();
        let mut pair_start = vec![0.0; n / 2];
        for (i, &(_, p)) in order.iter().enumerate() {
            pair_start[p] = ((i as f64 + 0.5) * s / std::f64::consts::PI).max(r_c);
        }
        let starts: Vec<f64> = (0..n).map(|k| pair_start[k / 2]).collect();
        // At most 400 radii and 4 million table entries (centres far outside the shape give
        // very many spokes).
        let max_samples = (4_000_000 / n).clamp(2, 400) as f64;
        let h = (0.25f64).max((r_out + 1.0 - r_c) / max_samples);
        let samples = (((r_out + 1.0 - r_c) / h).ceil() as usize + 2).max(2);
        let mut dev = vec![0f32; samples * n];
        let mut w = vec![0f64; n / 2];
        for i in 0..samples {
            let r = r_c + i as f64 * h;
            // Pair weights: smoothstep over RADIAL_EMERGE, centred on the start.
            let mut total = 0.0;
            for (wp, &st) in w.iter_mut().zip(&pair_start) {
                let t = (r - st) / RADIAL_EMERGE + 0.5;
                *wp = if t <= 0.0 {
                    0.0
                } else if t >= 1.0 {
                    1.0
                } else {
                    t * t * (3.0 - 2.0 * t)
                };
                total += 2.0 * *wp;
            }
            if total <= 1e-12 {
                continue;
            }
            // A pair of weight w takes 2w shares: ½w, its first spoke, w, its second, ½w.
            let scale = n as f64 / total;
            let mut cum = 0.0;
            for (p, &wp) in w.iter().enumerate() {
                let k = 2 * p;
                dev[i * n + k] = ((cum + 0.5 * wp) * scale - (k as f64 + 0.5)) as f32;
                dev[i * n + k + 1] = ((cum + 1.5 * wp) * scale - (k as f64 + 1.5)) as f32;
                cum += 2.0 * wp;
            }
        }
        Spokes { c, theta0, n, r_c, starts, h, samples, dev }
    }

    /// Where spoke `k` starts (both spokes of a pair alike).
    pub fn start(&self, k: usize) -> f64 {
        self.starts[k % self.n]
    }

    /// Deviation of spoke `k` at radius `r` (spacings).
    fn dev_at(&self, r: f64, k: usize) -> f64 {
        let f = ((r - self.r_c) / self.h).clamp(0.0, (self.samples - 1) as f64);
        let i = (f.floor() as usize).min(self.samples - 2);
        let t = f - i as f64;
        let k = k % self.n;
        let a = self.dev[i * self.n + k] as f64;
        let b = self.dev[(i + 1) * self.n + k] as f64;
        a + (b - a) * t
    }

    /// Spoke position `g + dev(r, g)` of a fractional spoke index `g` (any real; periodic).
    fn slot(&self, r: f64, g: f64) -> f64 {
        let n = self.n as f64;
        let k0 = g.floor();
        let t = g - k0;
        let base = k0.rem_euclid(n) as usize;
        let d0 = self.dev_at(r, base);
        let d1 = self.dev_at(r, base + 1);
        g + d0 + (d1 - d0) * t
    }

    /// Design point at radius `r` on fractional spoke `g`.
    pub fn to_world(&self, r: f64, g: f64) -> Point {
        let th = self.theta0 + std::f64::consts::TAU * (self.slot(r, g) + 0.5) / self.n as f64;
        self.c + Point::new(th.k_cos(), th.k_sin()) * r
    }

    /// Radius and fractional spoke index (in `[0, n)`) of a design point.
    pub fn coords(&self, p: Point) -> (f64, f64) {
        let d = p - self.c;
        let r = d.length();
        let n = self.n as f64;
        let target =
            ((d.y.k_atan2(d.x) - self.theta0).rem_euclid(std::f64::consts::TAU) / std::f64::consts::TAU * n
                - 0.5)
                .rem_euclid(n);
        // slot() is non-decreasing in g and less than half a turn from g: bisect around it.
        let half = 0.5 * n;
        let (mut lo, mut hi) = (target - half, target + half);
        for _ in 0..40 {
            let mid = 0.5 * (lo + hi);
            if self.slot(r, mid) < target {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        (r, (0.5 * (lo + hi)).rem_euclid(n))
    }
}

/// Local frame of the spoke tatami: `x` = distance from the centre, `y` = (spoke index −
/// `first` + ½) × `sv` (rows are the spokes).
#[derive(Debug, Clone, Copy)]
struct SpokeFrame<'a> {
    spokes: &'a Spokes,
    first: usize,
    sv: f64,
}

impl SpokeFrame<'_> {
    fn to_local(self, p: Point) -> Point {
        let (r, g) = self.spokes.coords(p);
        let n = self.spokes.n as f64;
        Point::new(r, ((g - self.first as f64).rem_euclid(n) + 0.5) * self.sv)
    }

    fn to_world(self, q: Point) -> Point {
        self.spokes.to_world(q.x, q.y / self.sv - 0.5 + self.first as f64)
    }

    /// A plan in the frame mapped to the design. Stitches along a spoke get extra needle
    /// points where the spoke bends (making room for a new pair) by more than
    /// [`RADIAL_FOLLOW`] mm, so the thread follows it and the spacing stays even.
    fn map_plan(&self, plan: Plan) -> Plan {
        let mut out = Plan::new();
        for piece in plan.pieces {
            match piece {
                crate::common::Piece::Stop => out.push_stop(),
                crate::common::Piece::Path { link, points } => {
                    let mut pts: Vec<Point> = Vec::with_capacity(points.len());
                    let mut prev: Option<(Point, Point)> = None;
                    for q in points {
                        let w = self.to_world(q);
                        if let Some(a) = prev
                            && (a.0.y - q.y).abs() < 1e-9
                        {
                            self.follow(a, (q, w), 0, &mut pts);
                        } else {
                            pts.push(w);
                        }
                        prev = Some((q, w));
                    }
                    out.push(link, pts);
                }
            }
        }
        out
    }

    /// Needle points of the stitch `a`–`b` along one spoke (each as `(frame, design)`), split
    /// while the spoke strays from the straight stitch; pushes `b`.
    fn follow(&self, a: (Point, Point), b: (Point, Point), depth: u32, out: &mut Vec<Point>) {
        let m = a.0.lerp(b.0, 0.5);
        let wm = self.to_world(m);
        if depth < 5 && a.1.dist(b.1) > 0.6 && wm.dist(a.1.lerp(b.1, 0.5)) > RADIAL_FOLLOW {
            self.follow(a, (m, wm), depth + 1, out);
            self.follow((m, wm), b, depth + 1, out);
        } else {
            out.push(b.1);
        }
    }
}

/// The polygons in the spoke frame with `first` = 0, repeated over four turns so routes may
/// wrap around and the frame may be turned by up to one turn. Rings winding around the centre
/// are closed along `x = 0`.
fn spoke_polys(spokes: &Spokes, polys: &[Polygon], sv: f64) -> Vec<Polygon> {
    let n = spokes.n as f64;
    let period = n * sv;
    let mut rings: Vec<Vec<Point>> = Vec::new();
    for ring in all_rings(polys) {
        if ring.len() < 3 {
            continue;
        }
        // Densify: steps of at most 0.5 mm and 1° as seen from the centre.
        let m = ring.len();
        let mut dense: Vec<Point> = Vec::with_capacity(m * 2);
        for i in 0..m {
            let (a, b) = (ring[i], ring[(i + 1) % m]);
            let (da, db) = (a - spokes.c, b - spokes.c);
            let dth = (db.y.k_atan2(db.x) - da.y.k_atan2(da.x) + std::f64::consts::PI)
                .rem_euclid(std::f64::consts::TAU)
                - std::f64::consts::PI;
            let k = ((a.dist(b) / 0.5).max(dth.abs().to_degrees()).ceil() as usize).clamp(1, 20_000);
            for j in 0..k {
                dense.push(a.lerp(b, j as f64 / k as f64));
            }
        }
        let mut local: Vec<Point> = Vec::with_capacity(dense.len() + 3);
        let mut prev_g: Option<f64> = None;
        for &p in &dense {
            let (r, g) = spokes.coords(p);
            let g = match prev_g {
                Some(pg) => g + ((pg - g) / n).round() * n,
                None => g,
            };
            prev_g = Some(g);
            local.push(Point::new(r, (g + 0.5) * sv));
        }
        let (first, last) = (local[0], local[local.len() - 1]);
        // Closing step back to the first point decides the winding around the centre.
        let close = {
            let (_, g) = spokes.coords(dense[0]);
            let pg = last.y / sv - 0.5;
            g + ((pg - g) / n).round() * n
        };
        let winding = (((close + 0.5) * sv - first.y) / period).round();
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

/// Spoke rows can skip each other: a spoke whose part in front of a hole has not started yet
/// only exists behind the hole. Monotone cells are therefore built along tracks: a span
/// continues the open cell whose last span it overlaps when that pairing is one-to-one, even
/// when rows without an overlapping span lie between them (at most [`RADIAL_SKIP`] rows); a
/// row that overlaps a cell's last span without continuing it closes the cell. Pull
/// compensation as in `fill::build_cells`.
fn spoke_cells(rows: &[ScanRow], min_len: f64, pull_comp: f64) -> Vec<Cell> {
    struct Open {
        cell: usize,
        last: (f64, f64),
        row: i64,
    }
    let mut cells: Vec<Cell> = Vec::new();
    let mut open: Vec<Open> = Vec::new();
    let overlaps = |a: (f64, f64), b: (f64, f64)| a.0.max(b.0) < a.1.min(b.1);
    for row in rows {
        open.retain(|o| row.index - o.row <= RADIAL_SKIP);
        let spans: Vec<(f64, f64)> = row.spans.iter().copied().filter(|s| s.1 - s.0 >= min_len).collect();
        let m = spans.len();
        // Open cells overlapped by each span, and spans overlapping each open cell.
        let up: Vec<Vec<usize>> =
            spans.iter().map(|&s| (0..open.len()).filter(|&o| overlaps(open[o].last, s)).collect()).collect();
        let mut down = vec![0usize; open.len()];
        for u in &up {
            for &o in u {
                down[o] += 1;
            }
        }
        let mut extended = vec![false; open.len()];
        let mut fresh: Vec<Open> = Vec::new();
        for (j, &(x0, x1)) in spans.iter().enumerate() {
            let (c0, c1) = if pull_comp >= 0.0 {
                let c0 = if j == 0 {
                    pull_comp
                } else {
                    pull_comp.min(((x0 - spans[j - 1].1) / 2.0 - 0.05).max(0.0))
                };
                let c1 = if j + 1 == m {
                    pull_comp
                } else {
                    pull_comp.min(((spans[j + 1].0 - x1) / 2.0 - 0.05).max(0.0))
                };
                (c0, c1)
            } else {
                let c = pull_comp.max(-(x1 - x0) * 0.25);
                (c, c)
            };
            let span = RowSpan { k: row.index, y: row.y, x0, x1, c0, c1 };
            let id = match up[j].as_slice() {
                [o] if down[*o] == 1 => {
                    extended[*o] = true;
                    open[*o].cell
                }
                _ => {
                    cells.push(Cell::default());
                    cells.len() - 1
                }
            };
            cells[id].spans.push(span);
            fresh.push(Open { cell: id, last: (x0, x1), row: row.index });
        }
        // Cells this row touched are continued by `fresh` (or closed); the others stay open.
        let mut keep: Vec<Open> = Vec::new();
        for (o, cell) in open.into_iter().enumerate() {
            if down[o] == 0 && !extended[o] {
                keep.push(cell);
            }
        }
        keep.extend(fresh);
        open = keep;
    }
    cells
}

/// The parts of a spoke sewn from its start `st` on, given its own parts `own` and those of its
/// partner `other` (same start). Parts shorter than `min_len` are left out, except the parts
/// containing the start: the pair turns there, so both spokes keep theirs when either is long
/// enough (a spoke without its partner would turn into the next pair, whose start differs).
/// A part from the start whose partner has none is kept only from [`RADIAL_LONE`] mm on.
fn pair_spans(own: &[(f64, f64)], other: &[(f64, f64)], st: f64, min_len: f64) -> Vec<(f64, f64)> {
    let from_start = |parts: &[(f64, f64)]| parts.iter().find(|p| p.0 < st && st < p.1).map(|p| p.1 - st);
    let partner = from_start(other).unwrap_or(0.0);
    own.iter()
        .filter_map(|&(a, b)| {
            if a < st && st < b {
                let len = b - st;
                let keep = if partner <= 1e-3 { len >= RADIAL_LONE } else { len.max(partner) >= min_len };
                keep.then_some((st, b))
            } else {
                (a >= st && b - a >= min_len).then_some((a, b))
            }
        })
        .collect()
}

/// Cells that begin or end in the middle of a pair (its partner in another cell, typically
/// where a hole splits the spokes) take the partner over, so every cell enters and leaves on
/// the outer side of its spokes: a cell beginning with the second spoke of a pair would have
/// to start at the spokes' starts, inside the fill, where travel rarely stays hidden.
fn align_pairs(mut cells: Vec<Cell>, ray_of: &dyn Fn(i64) -> usize, raw: &[Vec<(f64, f64)>]) -> Vec<Cell> {
    let interior = |sp: &RowSpan| !raw[ray_of(sp.k)].iter().any(|p| (p.0 - sp.x0).abs() < 1e-9);
    for c in 0..cells.len() {
        for at_end in [false, true] {
            let Some(sp) = (if at_end { cells[c].spans.last() } else { cells[c].spans.first() }).copied()
            else {
                continue;
            };
            let ray = ray_of(sp.k);
            // The first spoke should be the first of its pair, the last the second.
            if !interior(&sp) || (ray % 2 == 1) == at_end {
                continue;
            }
            let partner = ray ^ 1;
            let found = cells.iter().enumerate().find_map(|(d, cell)| {
                (d != c)
                    .then(|| {
                        cell.spans.iter().position(|q| {
                            ray_of(q.k) == partner
                                && interior(q)
                                && (q.x0 - sp.x0).abs() < 1e-9
                                // Neighbouring rows on the right side (not across the round's seam).
                                && if at_end { q.k > sp.k } else { q.k < sp.k }
                        })
                    })
                    .flatten()
                    .map(|i| (d, i))
            });
            if let Some((d, i)) = found {
                let q = cells[d].spans.remove(i);
                if at_end {
                    cells[c].spans.push(q);
                } else {
                    cells[c].spans.insert(0, q);
                }
            }
        }
    }
    cells.retain(|cl| !cl.spans.is_empty());
    cells
}

/// Cells split where their spokes stop alternating between the two of a pair (a spoke left out
/// between them): sewn on, every later turn at the starts would join two pairs. Cells whose
/// spokes all begin on an outline turn there whatever the pairing and stay whole.
fn split_at_breaks(
    cells: Vec<Cell>,
    n: usize,
    ray_of: &dyn Fn(i64) -> usize,
    raw: &[Vec<(f64, f64)>],
) -> Vec<Cell> {
    let mut out = Vec::with_capacity(cells.len());
    for cell in cells {
        let on_outline = |sp: &RowSpan| raw[ray_of(sp.k)].iter().any(|p| (p.0 - sp.x0).abs() < 1e-9);
        if cell.spans.iter().all(on_outline) {
            out.push(cell);
            continue;
        }
        let mut cur = Cell::default();
        for sp in cell.spans {
            if let Some(last) = cur.spans.last()
                && (ray_of(sp.k) + n - ray_of(last.k)).is_multiple_of(2)
            {
                out.push(std::mem::take(&mut cur));
            }
            cur.spans.push(sp);
        }
        out.push(cur);
    }
    out
}

/// Which cells' stitches lie within `cover` mm of a point, on a raster over the shape (bit
/// `c` for cell `c`, at most 64 cells).
struct CoverRaster {
    origin: Point,
    px: f64,
    nx: usize,
    ny: usize,
    masks: Vec<u64>,
}

impl CoverRaster {
    /// Raster of the cells' spokes (each span sampled every 0.5 mm along its spoke), widened by
    /// two pixels of at least 0.2 mm on every side.
    fn new(polys: &[Polygon], frame: &SpokeFrame, cells: &[Cell]) -> CoverRaster {
        let b = kasnak_geom::polygon::bounds(polys).inflate(1.0);
        let px = (b.width().max(b.height()) / 800.0).max(0.2);
        let nx = (b.width() / px).ceil() as usize + 1;
        let ny = (b.height() / px).ceil() as usize + 1;
        let mut masks = vec![0u64; nx * ny];
        for (c, cell) in cells.iter().enumerate().take(64) {
            let bit = 1u64 << c;
            for sp in &cell.spans {
                let (x0, x1) = (sp.x0 - sp.c0.max(0.0), sp.x1 + sp.c1.max(0.0));
                // Points on the spoke every 4 mm at most, straight lines between them (the spoke
                // strays from them by far less than the widening).
                let pieces = ((x1 - x0) / 4.0).ceil().max(1.0) as usize;
                let mut prev = frame.to_world(Point::new(x0, sp.y));
                for j in 1..=pieces {
                    let next = frame.to_world(Point::new(x0 + (x1 - x0) * j as f64 / pieces as f64, sp.y));
                    let steps = (prev.dist(next) / 0.8).ceil().max(1.0) as usize;
                    for k in 0..steps + usize::from(j == pieces) {
                        let q = prev.lerp(next, k as f64 / steps as f64);
                        let (x, y) = ((q.x - b.min.x) / px, (q.y - b.min.y) / px);
                        if x >= 0.0 && y >= 0.0 && x < nx as f64 && y < ny as f64 {
                            masks[y as usize * nx + x as usize] |= bit;
                        }
                    }
                    prev = next;
                }
            }
        }
        // Widen by two pixels: along rows, then across them.
        let mut tmp = vec![0u64; nx * ny];
        for y in 0..ny {
            let row = &masks[y * nx..(y + 1) * nx];
            let out = &mut tmp[y * nx..(y + 1) * nx];
            for (x, o) in out.iter_mut().enumerate() {
                let (lo, hi) = (x.saturating_sub(2), (x + 3).min(nx));
                *o = row[lo..hi].iter().fold(0, |m, v| m | v);
            }
        }
        for y in 0..ny {
            let (lo, hi) = (y.saturating_sub(2), (y + 3).min(ny));
            let out = &mut masks[y * nx..(y + 1) * nx];
            out.fill(0);
            for yy in lo..hi {
                for (o, v) in out.iter_mut().zip(&tmp[yy * nx..(yy + 1) * nx]) {
                    *o |= v;
                }
            }
        }
        CoverRaster { origin: b.min, px, nx, ny, masks }
    }

    fn at(&self, q: Point) -> u64 {
        let (x, y) = ((q.x - self.origin.x) / self.px, (q.y - self.origin.y) / self.px);
        if x < 0.0 || y < 0.0 || x >= self.nx as f64 || y >= self.ny as f64 {
            return 0;
        }
        self.masks[y as usize * self.nx + x as usize]
    }

    /// Samples of a route from `a` as runs `(length, mask)`.
    fn profile(&self, a: Point, path: &[Point]) -> Vec<(f64, u64)> {
        let mut runs: Vec<(f64, u64)> = Vec::new();
        let mut s = a;
        for &e in path {
            let d = s.dist(e);
            let n = (d / 0.4).ceil().max(1.0) as usize;
            for k in 0..n {
                let m = self.at(s.lerp(e, (k as f64 + 0.5) / n as f64));
                match runs.last_mut() {
                    Some(r) if r.1 == m => r.0 += d / n as f64,
                    _ => runs.push((d / n as f64, m)),
                }
            }
            s = e;
        }
        runs
    }
}

/// Orders and joins the cells of a radial fill in the design (beam search as
/// `fill::route_cells_in`, but travel is routed and its cover judged where the stitches really
/// lie: in the spoke frame, spokes near the centre and in front of holes look far apart and
/// the way round the centre looks long). `None` for more cells than the search takes.
#[allow(clippy::too_many_arguments)]
fn route_spokes(
    frame: &SpokeFrame,
    local: &[Polygon],
    polys: &[Polygon],
    cells: &[Cell],
    variants: &[Variants],
    rs: &RouteSpec,
    end_tol: f64,
    disc: bool,
    entry: Option<Point>,
    exit: Option<Point>,
) -> Option<Plan> {
    use crate::common::Link;
    use crate::fill::{BEAM_MAX_CELLS, JUMP_COST, MAX_VISIBLE, VISIBLE_WEIGHT};
    let n = cells.len().min(variants.len());
    if n == 0 || n > BEAM_MAX_CELLS {
        return None;
    }
    // Each cell's distinct variants: (variant, start, end) in the design, numbered.
    let mut opts: Vec<(usize, usize, Point, Point)> = Vec::new(); // (cell, variant, start, end)
    for (c, vs) in variants[..n].iter().enumerate() {
        let before = opts.len();
        for (v, pts) in vs.iter().enumerate() {
            if pts.is_empty() || vs[..v].iter().any(|q| q == pts) {
                continue;
            }
            opts.push((c, v, frame.to_world(pts[0]), frame.to_world(pts[pts.len() - 1])));
        }
        if opts.len() == before {
            return None;
        }
    }
    let m = opts.len();
    if n == 1 {
        // One cell: the variant starting nearest the entry (ending nearest the exit).
        let k = (0..m)
            .min_by(|&i, &j| {
                let d = |k: usize| {
                    entry.map_or(0.0, |e| e.dist(opts[k].2)) + exit.map_or(0.0, |x| x.dist(opts[k].3))
                };
                d(i).total_cmp(&d(j))
            })
            .unwrap_or(0);
        let mut frame_router = crate::fill::Router::new(local, rs.travel_inset);
        frame_router.end_tol = end_tol.max(1e-6);
        let fixed = crate::fill::repair_connections(&variants[0][opts[k].1], &frame_router, rs);
        let mut out = Plan::new();
        if let Some(e) = entry {
            out.push(Link::Jump, vec![e]);
        }
        out.append(frame.map_plan(Plan::single(fixed)), Link::Jump);
        return Some(out);
    }
    let raster = CoverRaster::new(polys, frame, &cells[..n]);
    // Straight routes and walks along one outline first; bridges between outlines (costly)
    // only when those would show.
    let mut router = crate::fill::Router::new(polys, rs.travel_inset);
    // Row ends lie up to the pull compensation beyond the outline.
    router.end_tol = end_tol.max(1e-6);
    let (centre, centre_r) = (frame.spokes.c, frame.spokes.r_c + RADIAL_CENTRE_ZONE);
    // Candidate routes from a start (0 = the entry, 1 + j = the end of option j) to the start
    // of option k, with and without bridges: (path, length, cover runs), built when needed.
    type Profiles = std::rc::Rc<Vec<(Vec<Point>, f64, Vec<(f64, u64)>)>>;
    let from_pt = |f: usize| if f == 0 { entry.unwrap_or(Point::ZERO) } else { opts[f - 1].3 };
    let table: std::cell::RefCell<Vec<[Option<Profiles>; 2]>> =
        std::cell::RefCell::new(vec![[None, None]; (m + 1) * m]);
    let profiles = |f: usize, k: usize, bridges: bool| -> Profiles {
        let slot = f * m + k;
        if let Some(p) = &table.borrow()[slot][usize::from(bridges)] {
            return p.clone();
        }
        let (a, b) = (from_pt(f), opts[k].2);
        let mut cands = router.candidates_with(a, b, JUMP_COST + 3.0 * a.dist(b), bridges);
        // Round the centre disc (sewn first) instead of across it.
        let (qc, _) = kasnak_geom::polyline::closest_point_on_segment(centre, a, b);
        if disc && !bridges && qc.dist(centre) < frame.spokes.r_c {
            let ra = frame.spokes.r_c + RADIAL_DETOUR;
            let (da, db) = (a - centre, b - centre);
            let aa = da.y.k_atan2(da.x);
            let turn = (db.y.k_atan2(db.x) - aa + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU)
                - std::f64::consts::PI;
            let steps = (turn.abs() * ra / 0.5).ceil().max(1.0) as usize;
            let mut path: Vec<Point> = (0..=steps)
                .map(|i| {
                    let t = aa + turn * i as f64 / steps as f64;
                    centre + Point::new(t.k_cos(), t.k_sin()) * ra
                })
                .collect();
            path.push(b);
            let mut s0 = a;
            if path.iter().all(|&e| {
                let ok = s0.dist(e) < 1e-9 || router.inside(s0, e);
                s0 = e;
                ok
            }) {
                cands.push(path);
            }
        }
        let list: Vec<_> = cands
            .into_iter()
            .filter(|path| {
                // Never across the centre disc (sewn first).
                if !disc {
                    return true;
                }
                let mut s0 = a;
                path.iter().all(|&e| {
                    let (q, _) = kasnak_geom::polyline::closest_point_on_segment(centre, s0, e);
                    s0 = e;
                    q.dist(centre) >= frame.spokes.r_c - 0.1
                })
            })
            .map(|path| {
                // Travel through the centre would thicken it (every spoke passes there):
                // its length there counts several times.
                let mut len = 0.0;
                let mut s0 = a;
                for &e in &path {
                    let d = s0.dist(e);
                    let k = (d / 0.5).ceil().max(1.0) as usize;
                    for j in 0..k {
                        let q = s0.lerp(e, (j as f64 + 0.5) / k as f64);
                        let w = if q.dist(centre) < centre_r { RADIAL_CENTRE_TRAVEL } else { 1.0 };
                        len += w * d / k as f64;
                    }
                    s0 = e;
                }
                let runs = raster.profile(a, &path);
                (path, len, runs)
            })
            .collect();
        let p = std::rc::Rc::new(list);
        table.borrow_mut()[slot][usize::from(bridges)] = Some(p.clone());
        p
    };
    // Cost of reaching option `k` from `f` while the cells in `unsewn` are still to be sewn,
    // and the route found (candidate list and index).
    let route = |f: usize, k: usize, unsewn: u64| -> (f64, Option<(Profiles, usize)>) {
        let pick = |list: &Profiles| -> Option<(usize, f64)> {
            let mut best: Option<(usize, f64)> = None;
            for (i, (_, len, runs)) in list.iter().enumerate() {
                if best.is_some_and(|b| *len >= b.1) {
                    continue;
                }
                let vis: f64 = runs.iter().filter(|r| r.1 & unsewn == 0).map(|r| r.0).sum();
                if vis > MAX_VISIBLE {
                    continue;
                }
                let cost = len + VISIBLE_WEIGHT * vis;
                if best.is_none_or(|b| cost < b.1) {
                    best = Some((i, cost));
                }
            }
            best
        };
        let list = profiles(f, k, false);
        if let Some((i, cost)) = pick(&list) {
            return (cost, Some((list, i)));
        }
        let list = profiles(f, k, true);
        match pick(&list) {
            Some((i, cost)) => (cost, Some((list, i))),
            None => (JUMP_COST + 3.0 * from_pt(f).dist(opts[k].2), None),
        }
    };
    let all: u64 = if n == 64 { u64::MAX } else { (1u64 << n) - 1 };
    #[derive(Clone)]
    struct State {
        cost: f64,
        unsewn: u64,
        /// 0 = at the entry (or nowhere), else 1 + the option sewn last.
        at: usize,
        seq: Vec<usize>,
    }
    let mut beam = vec![State { cost: 0.0, unsewn: all, at: 0, seq: Vec::new() }];
    for step in 0..n {
        let last = step + 1 == n;
        let mut next: Vec<State> = Vec::new();
        for st in &beam {
            // The nearest option starts (in the design) are routed.
            let here = (st.at > 0 || entry.is_some()).then(|| from_pt(st.at));
            let mut cands: Vec<(f64, usize)> = (0..m)
                .filter(|&k| st.unsewn & (1u64 << opts[k].0) != 0)
                .map(|k| (here.map_or(0.0, |p| p.dist(opts[k].2)), k))
                .collect();
            cands.sort_by(|a, b| a.0.total_cmp(&b.0));
            cands.truncate(RADIAL_ROUTE_CANDIDATES);
            for (_, k) in cands {
                let mut cost = st.cost + if here.is_some() { route(st.at, k, st.unsewn).0 } else { 0.0 };
                if last {
                    cost += exit.map_or(0.0, |x| opts[k].3.dist(x));
                }
                let mut seq = st.seq.clone();
                seq.push(k);
                next.push(State { cost, unsewn: st.unsewn & !(1u64 << opts[k].0), at: k + 1, seq });
            }
        }
        next.sort_by(|a, b| a.cost.total_cmp(&b.cost));
        let mut seen = std::collections::HashSet::new();
        next.retain(|s| seen.insert((s.unsewn, s.at)));
        if step > 0 {
            next.truncate(RADIAL_BEAM_WIDTH);
        }
        beam = next;
    }
    let order = beam.into_iter().next()?.seq;
    let mut frame_router = crate::fill::Router::new(local, rs.travel_inset);
    frame_router.end_tol = end_tol.max(1e-6);
    let mut out = Plan::new();
    if let Some(e) = entry {
        out.push(Link::Jump, vec![e]);
    }
    let mut unsewn = all;
    let mut at = 0;
    for k in order {
        let (c, v) = (opts[k].0, opts[k].1);
        let fixed = crate::fill::repair_connections(&variants[c][v], &frame_router, rs);
        let pts: Vec<Point> = frame
            .map_plan(Plan::single(fixed))
            .pieces
            .into_iter()
            .flat_map(|p| match p {
                crate::common::Piece::Path { points, .. } => points,
                crate::common::Piece::Stop => Vec::new(),
            })
            .collect();
        if pts.is_empty() {
            continue;
        }
        let here = (at > 0 || entry.is_some()).then(|| out.end()).flatten();
        match here.map(|p| (p, route(at, k, unsewn).1)) {
            Some((p, Some((list, i)))) => {
                // Short stitches round the centre disc (long ones would cut across it).
                let path = &list[i].0;
                let mut s0 = p;
                let near_disc = disc
                    && path.iter().any(|&e| {
                        let (q, _) = kasnak_geom::polyline::closest_point_on_segment(centre, s0, e);
                        s0 = e;
                        q.dist(centre) < frame.spokes.r_c + RADIAL_DETOUR + 0.5
                    });
                let len = if near_disc { rs.travel_len.min(0.6) } else { rs.travel_len };
                let mut walk = crate::fill::travel_stitches(p, path, len);
                if walk.last().is_some_and(|l| l.dist(pts[0]) < 1e-9) {
                    walk.pop();
                }
                walk.extend(pts);
                out.push(Link::Stitch, walk);
            }
            _ => out.push(Link::Jump, pts),
        }
        unsewn &= !(1u64 << c);
        at = k + 1;
    }
    Some(out)
}

/// Radial tatami of `polys` around `centre` (design coordinates). Empty when no spoke fits.
///
/// The spokes ([`Spokes`]) are the rows of one tatami in their own polar frame: neighbouring
/// spokes are sewn in and out, each pair turning at its common start (no thread added) and
/// the pairs joined at the outline, with the usual cells, routing and hidden travel. A small
/// tatami disc (radius `r_c`, rows at the fill's spacing and angle) closes the centre first,
/// so the spokes never converge there.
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
    if !r_out.is_finite() || r_out < 4.0 * s {
        return Plan::new();
    }
    let spokes = Spokes::new(c, r_out, s, spec.angle, fx.seed);
    let n = spokes.n;
    let sv = r_out * tau / n as f64;
    let base = spoke_polys(&spokes, polys, sv);
    // The parts of every spoke inside the shape (rows of the frame with `first` = 0).
    let ys: Vec<f64> = (0..n).map(|k| (k as f64 + 0.5) * sv).collect();
    let mut raw: Vec<Vec<(f64, f64)>> = vec![Vec::new(); n];
    for row in kasnak_geom::scan::scan_rows_at(&base, &ys) {
        if let Some(r) = raw.get_mut(row.index as usize) {
            *r = row.spans;
        }
    }
    let mut plan = Plan::new();
    // The centre disc (when the centre is well inside the shape), sewn first.
    let r_disc = spokes.r_c + RADIAL_DISC_OVERLAP;
    let mut cur = entry;
    let mut disc_sewn = false;
    if index.point_inside(c) && index.nearest(c, r_disc + 0.3).is_none() {
        let ring: Vec<Point> = (0..48)
            .map(|i| {
                let a = i as f64 / 48.0 * tau;
                c + Point::new(a.k_cos(), a.k_sin()) * r_disc
            })
            .collect();
        let disc = kasnak_geom::polygons_from_rings(&[ring]);
        let dspec =
            FillSpec { pull_comp: 0.0, min_segment: spec.min_segment.min(0.3), travel_inset: 0.1, ..*spec };
        let start =
            cur.map(|p| if p.dist(c) <= r_disc { p } else { c + (p - c).normalized() * (0.9 * r_disc) });
        let dot = crate::fill::tatami(&disc, &dspec, start, None);
        if !dot.is_empty() {
            if let (Some(p), Some(q)) = (cur, dot.start())
                && p.dist(q) > 1e-9
            {
                // From a pinned entry: straight under the spokes when it stays inside.
                let inside = !index.crosses(p, q, 1e-6) && index.point_inside(p.lerp(q, 0.5));
                plan.push(crate::common::Link::Jump, vec![p]);
                if inside {
                    let walk: Vec<Point> = kasnak_geom::resample(&[p, q], false, spec.travel_len, 180.0)
                        .into_iter()
                        .skip(1)
                        .collect();
                    plan.push(crate::common::Link::Stitch, walk);
                }
            }
            plan.append(dot, crate::common::Link::Jump);
            cur = plan.end();
            disc_sewn = true;
        }
    }
    // Where the row numbering starts: after the widest range of directions that miss the
    // shape, else at the second spoke of a pair starting at the centre disc (nearest where the
    // disc ended), so the spokes begin and end right at the disc.
    let first = {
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
        best.unwrap_or_else(|| {
            let target = cur.map_or(0.0, |p| spokes.coords(p).1);
            let off = |k: usize| {
                let d = (k as f64 - target).rem_euclid(n as f64);
                d.min(n as f64 - d)
            };
            // Prefer spokes (and their neighbours) that cross no hole: the round's seam then
            // splits no cell.
            let clear = |k: usize| (k.saturating_sub(2)..=(k + 2).min(n - 1)).all(|j| raw[j].len() == 1);
            (0..n / 2)
                .map(|p| 2 * p + 1)
                .min_by(|&a, &b| {
                    clear(b)
                        .cmp(&clear(a))
                        .then(spokes.start(a).total_cmp(&spokes.start(b)))
                        .then(off(a).total_cmp(&off(b)))
                })
                .unwrap_or(1)
        })
    };
    // From the disc on to where the first spoke starts, round the disc under the spokes' starts
    // (the routing frame would see the short way round the centre as long).
    let target = spokes.to_world(spokes.r_c, first as f64 + 1e-3);
    if disc_sewn
        && let Some(e) = cur
        && spokes.start(first) <= spokes.r_c + 1e-9
        && e.dist(target) > 0.3
    {
        let ra = r_disc + 0.03;
        let (de, dt) = (e - c, target - c);
        let ae = de.y.k_atan2(de.x);
        let turn = (dt.y.k_atan2(dt.x) - ae + std::f64::consts::PI).rem_euclid(tau) - std::f64::consts::PI;
        let steps = (turn.abs() * ra / 0.6).ceil().max(1.0) as usize;
        let mut walk: Vec<Point> = (0..=steps)
            .map(|i| {
                let a = ae + turn * i as f64 / steps as f64;
                c + Point::new(a.k_cos(), a.k_sin()) * ra
            })
            .collect();
        walk.push(target);
        plan.push(crate::common::Link::Stitch, walk);
        cur = plan.end();
    }
    let frame = SpokeFrame { spokes: &spokes, first, sv };
    let dy = first as f64 * sv;
    // Routing polygons: turned to the round's start and simplified (travel keeps an inset
    // from the outline anyway; the spans above come from the exact outline).
    let local: Vec<Polygon> = base
        .iter()
        .map(|p| {
            let mv = |r: &Vec<Point>| {
                let moved: Vec<Point> = r.iter().map(|q| Point::new(q.x, q.y - dy)).collect();
                kasnak_geom::simplify_ring(&moved, RADIAL_ROUTE_TOL)
            };
            Polygon::new(mv(&p.outer), p.holes.iter().map(mv).collect())
        })
        .filter(|p| p.outer.len() >= 3)
        .collect();
    // Rows are numbered over the spokes that cross the shape: a spoke that starts beyond the
    // outline does not separate its neighbours, a direction that misses the shape does.
    let mut rows: Vec<ScanRow> = Vec::with_capacity(n);
    let mut row_ray: Vec<usize> = Vec::with_capacity(n);
    let mut row_index: i64 = 0;
    for j in 0..n {
        let k = (j + first) % n;
        if raw[k].is_empty() {
            row_index += 1;
            continue;
        }
        let spans = pair_spans(&raw[k], &raw[k ^ 1], spokes.start(k), spec.min_segment);
        if !spans.is_empty() {
            rows.push(ScanRow { index: row_index, y: (j as f64 + 0.5) * sv, spans });
            row_ray.push(k);
            row_index += 1;
        }
    }
    if rows.is_empty() {
        return plan;
    }
    let ray_of =
        |row: i64| -> usize { row_ray[rows.partition_point(|r| r.index < row).min(row_ray.len() - 1)] };
    // Rows are filtered already (pair_spans).
    let cells = align_pairs(spoke_cells(&rows, 0.0, spec.pull_comp), &ray_of, &raw);
    let mut cells = split_at_breaks(cells, n, &ray_of, &raw);
    if cells.is_empty() {
        return plan;
    }
    for span in cells.iter_mut().flat_map(|cl| cl.spans.iter_mut()) {
        let k = ray_of(span.k);
        // Spoke starts inside the shape are not on the outline: no pull compensation there.
        let part = raw[k].iter().find(|p| p.0 <= span.x0 + 1e-9 && span.x1 <= p.1 + 1e-9).copied();
        let (a, b) = part.unwrap_or((span.x0, span.x1));
        if span.x0 > a + 1e-9 {
            span.c0 = 0.0;
        }
        if span.x1 >= b - 1e-9
            && let Some(r) = &fx.rough
        {
            let cap = crate::common::ROUGH_MAX_FRACTION * (span.x1 - span.x0);
            span.c1 -= r.depth(1, k as i64).min(cap);
        }
    }
    let needles = fx.needles.as_ref().map(|lines| {
        // Needle lines in the spoke frame (segments across its seam are left out).
        let mut segs = Vec::new();
        for line in lines.iter() {
            let dense = kasnak_geom::densify(line, false, 0.5);
            let m: Vec<Point> = dense.iter().map(|p| frame.to_local(*p)).collect();
            for w in m.windows(2) {
                if (w[1].y - w[0].y).abs() < 0.5 * n as f64 * sv && w[0].dist(w[1]) > 1e-9 {
                    segs.push((w[0], w[1]));
                }
            }
        }
        SegmentIndex::new(segs)
    });
    // Pairs turn at their common start: a cell sews its first spoke inwards when it is the
    // first of a pair, else outwards (so every turn at the starts is within a pair). Small
    // cells whose spokes all begin on an outline (pieces behind holes) may also start on the
    // other side, so they can end where the next one is reached under unsewn spokes.
    let variants: Vec<Variants> = cells
        .iter()
        .map(|cl| {
            let first_ray = ray_of(cl.spans[0].k);
            let last_ray = ray_of(cl.spans[cl.spans.len() - 1].k);
            let (fl, rl) = (first_ray % 2 == 1, last_ray % 2 == 0);
            let fwd = crate::fill::cell_points(cl, false, fl, spec, fx, needles.as_ref());
            let rev = crate::fill::cell_points(cl, true, rl, spec, fx, needles.as_ref());
            // Free only where the cell's spokes all begin on an outline (behind a hole): their
            // turns there are short whatever the pairing.
            let on_outline = cl.spans.iter().all(|sp| {
                let k = ray_of(sp.k);
                raw[k].iter().any(|p| (p.0 - sp.x0).abs() < 1e-9)
            });
            if on_outline && cl.spans.len() <= RADIAL_FREE_CELL {
                let fwd2 = crate::fill::cell_points(cl, false, !fl, spec, fx, needles.as_ref());
                let rev2 = crate::fill::cell_points(cl, true, !rl, spec, fx, needles.as_ref());
                [fwd, fwd2, rev, rev2]
            } else {
                [fwd.clone(), fwd, rev.clone(), rev]
            }
        })
        .collect();
    let rs = RouteSpec {
        spacing: sv,
        travel_inset: spec.travel_inset,
        travel_len: spec.travel_len,
        hidden: spec.hidden,
        outside_tol: spec.pull_comp.max(0.0) + 0.15,
        v5: spec.v5,
        cover: None,
        seams: false,
    };
    // Spokes of different lengths lie side by side: travel counts as hidden where any of the
    // eight rows on either side covers it. Towards the centre one spacing spans r_out / x
    // rows, so more are searched there (from RADIAL_AROUND_FROM mm beyond the centre disc on;
    // closer in, travel would thicken the centre).
    let ex = crate::fill::RouteExtras {
        rows_around: 8,
        end_tol: spec.pull_comp.max(0.0) + 0.05,
        rows_around_x: (RADIAL_AROUND * r_out, spokes.r_c + RADIAL_AROUND_FROM),
    };
    let to_local = |p: Point| frame.to_local(p);
    // In the design (small cell counts), else in the spoke frame.
    let world = route_spokes(&frame, &local, polys, &cells, &variants, &rs, ex.end_tol, disc_sewn, cur, exit);
    let routed = match world {
        Some(p) => p,
        None => frame.map_plan(crate::fill::route_cells_in(
            &local,
            &cells,
            &variants,
            &rs,
            cur.map(to_local),
            exit.map(to_local),
            &ex,
        )),
    };
    let link = if plan.is_empty() { crate::common::Link::Jump } else { crate::common::Link::Stitch };
    plan.append(routed, link);
    // Routing measures in the spoke frame, where steps near the centre look long: gaps of at
    // most 1 mm that stay inside the shape are sewn as a stitch.
    let mut prev: Option<Point> = None;
    for piece in plan.pieces.iter_mut() {
        if let crate::common::Piece::Path { link, points } = piece {
            if let (crate::common::Link::Jump, Some(a), Some(&b)) = (*link, prev, points.first())
                && a.dist(b) <= crate::common::DIRECT_GAP
                && (a.dist(b) < 1e-9 || (!index.crosses(a, b, 1e-6) && index.point_inside(a.lerp(b, 0.5))))
            {
                *link = crate::common::Link::Stitch;
            }
            prev = points.last().copied().or(prev);
        }
    }
    // Remaining jumps (around holes): travel under spokes sewn later when such a route exists.
    crate::fill::hide_jumps(plan, polys, spec.travel_inset, spec.travel_len, RADIAL_COVER, 100.0)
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
    fn radial_spokes_keep_density() {
        // Spokes crossing a circle of radius r: 2πr / s within one pair, for every seed, outside
        // the centre disc.
        for seed in 0..20 {
            let rays = Spokes::new(Point::ZERO, 30.0, 0.2, 0.0, seed);
            let n = rays.n;
            let starts: Vec<f64> = (0..n).map(|k| rays.start(k)).collect();
            for p in 0..n / 2 {
                assert_eq!(starts[2 * p], starts[2 * p + 1], "pairs start together");
            }
            let count = |r: f64| starts.iter().filter(|&&r0| r0 <= r).count() as f64;
            assert!((std::f64::consts::TAU * 30.0 / n as f64 - 0.2).abs() < 0.2 * 0.01, "outer spacing");
            for r in [1.5, 2.0, 2.7, 5.0, 11.0, 19.0, 29.0] {
                let need = std::f64::consts::TAU * r / 0.2;
                assert!(
                    (count(r) - need).abs() <= 2.0,
                    "seed {seed} r {r}: {} spokes, {need:.1} needed",
                    count(r)
                );
            }
        }
    }

    #[test]
    fn pair_spans_keep_pairs_together() {
        // Start 5: the partner's part from the start is short but kept; a part from the start
        // without a partner part is dropped when short, kept when long.
        let own = [(0.0, 5.6), (9.0, 12.0)];
        assert_eq!(pair_spans(&own, &[(0.0, 5.2)], 5.0, 0.5), vec![(5.0, 5.6), (9.0, 12.0)]);
        assert_eq!(pair_spans(&[(0.0, 5.2)], &own, 5.0, 0.5), vec![(5.0, 5.2)]);
        assert_eq!(pair_spans(&own, &[(0.0, 4.9)], 5.0, 0.5), vec![(9.0, 12.0)]);
        assert_eq!(pair_spans(&[(0.0, 8.0)], &[(0.0, 4.9)], 5.0, 0.5), vec![(5.0, 8.0)]);
        // Parts beyond a hole begin on its outline: the usual minimum length.
        assert_eq!(pair_spans(&[(0.0, 2.0), (6.0, 6.3)], &[(0.0, 2.0)], 1.0, 0.5), vec![(1.0, 2.0)]);
    }
}
