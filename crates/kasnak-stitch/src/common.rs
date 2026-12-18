//! Shared infrastructure: resolved settings, the intermediate stitch plan and helpers.

use crate::GenContext;
use kasnak_core::fmath::KMath as _;
use kasnak_core::{CmdKind, Point, StitchCmd, UnderlayStrength};
use kasnak_geom::{Polygon, SegmentIndex};

/// Flattening tolerance for Bezier paths (mm), PLAN.md §5.4.
pub(crate) const FLATTEN_TOL: f64 = 0.02;
/// Corner threshold for resampling (degrees).
pub(crate) const CORNER_DEG: f64 = 30.0;
/// Stitch length of travel runs (mm), PLAN.md §6.2.
pub(crate) const TRAVEL_LEN: f64 = 3.0;
/// Travel stitch length from defaults v2 (D-48; reference 2.2–2.3 mm).
pub(crate) const TRAVEL_LEN_V2: f64 = 2.5;
/// Gaps up to this length are sewn with a direct stitch instead of a jump (mm).
pub(crate) const DIRECT_GAP: f64 = 1.0;
/// Upper bound on generated needle points per object (protects memory/time).
pub(crate) const MAX_POINTS: f64 = 3_000_000.0;

/// Clamp a parameter into `[lo, hi]`; NaN / infinite values give `default`.
pub(crate) fn num(v: f64, lo: f64, hi: f64, default: f64) -> f64 {
    if v.is_finite() { v.clamp(lo, hi) } else { default }
}

// ---------------------------------------------------------------------------------------
// Wave K2 tuning tables (D-45, D-47). Every default curve of the new stitch effects lives
// here so Phase 9 sew-outs and the reference metrics can retune them in one place; the
// tables are documented in `docs/engine/stitches.md` ("Wave K2 tuning tables").
// ---------------------------------------------------------------------------------------

/// Satin auto spacing (EF-09, D-48): `(stitch length mm, spacing multiplier)`, interpolated
/// linearly and held outside the table. Measured from the professional reference
/// (`docs/quality/reference-metrics.md` §2.1): same-rail spacing 0.45 mm at 1 mm, 0.40 at
/// 2.5 mm, 0.36 at 4.5 mm, 0.31 mm from 9 mm — narrow columns more open, wide ones denser.
/// The multiplier applies to `SatinParams::spacing` (default 0.40 = factor 1.0 at 2.5 mm);
/// the stitch length is needle to needle (pull compensation included), like the reference.
pub(crate) const AUTO_SPACING: &[(f64, f64)] =
    &[(1.0, 1.12), (1.5, 1.10), (2.5, 1.00), (3.5, 0.93), (4.5, 0.90), (5.5, 0.83), (7.0, 0.80), (9.0, 0.78)];

/// Split satin from defaults v2 (D-48): the split point of a 2-piece stitch cycles through
/// these fractions of the stitch (measured from its start, so the side alternates), as the
/// reference does (37–48 %); longer stitches shift all split points alike. No piece is ever
/// longer than the split length.
pub(crate) const SPLIT_STAGGER_V2: [f64; 3] = [0.37, 0.425, 0.48];
/// From defaults v2 every generated stitch stays this far (mm) below the machine maximum:
/// machine formats round both ends to 0.1 mm, which can lengthen a stitch by up to 0.14 mm.
pub(crate) const QUANT_MARGIN_V2: f64 = 0.15;
/// Satin progress from defaults v2: at least this share of the faster rail's advance, so the
/// outer rail of curves opens at most 25 % beyond the centre spacing (reference: 18–25 % on
/// curves, median 1.23–1.25; v1 allows 33 %).
pub(crate) const RAIL_PROGRESS_V2: f64 = 0.8;
/// Wide satin in tight turns from defaults v2: on columns at least `INNER_THIN_WIDTH` mm
/// wide, where the inner rail's same-rail spacing falls below `INNER_MIN_SPACING`, a share
/// `1 − spacing / INNER_MIN_SPACING` (at most half; at least one in four on tight curves) of
/// the inner needle points is shortened (78 %), evenly spread, so the rail keeps about that
/// mean spacing (reference: inner rail 0.25 mm in wide turns).
pub(crate) const INNER_THIN_WIDTH: f64 = 6.0;
pub(crate) const INNER_MIN_SPACING: f64 = 0.22;
/// Short stitches from defaults v2 (D-48): depth of a shortened stitch (reference 79 %) and of
/// the extra step at sharp inner corners. On tight curves one inner point in four is
/// shortened (reference 8–16 % of the inner points); fans keep every other.
pub(crate) const SHORT_FRACTION_V2: f64 = 0.78;
pub(crate) const SEVERE_FRACTION_V2: f64 = 0.9;
/// Satin zig-zag underlay from defaults v2 (D-48): spacing per stitch, inset from the rails,
/// leg split length (mm).
pub(crate) const ZIGZAG_SPACING_V2: f64 = 1.25;
pub(crate) const ZIGZAG_INSET_V2: f64 = 0.25;
pub(crate) const ZIGZAG_SPLIT_V2: f64 = 4.0;
/// Fill underlay from defaults v2 (D-48): edge run stitch length and inset (0.1 mm from the
/// outline: with the fill's pull compensation it lies ≈ 0.5 mm inside the row ends, like the
/// reference; the rows keep the 0.5 mm inset of the second entry below), row spacing
/// (adjacent rows) per fabric strength (light, standard, strong) and row stitch length (mm).
pub(crate) const FILL_EDGE_V2: (f64, f64) = (2.0, 0.1);
pub(crate) const FILL_ROWS_V2: [f64; 3] = [2.5, 1.5, 1.2];
pub(crate) const FILL_ROW_LENGTH_V2: f64 = 5.5;
/// Fills at least this open (same-direction row spacing, mm) are "light": from defaults v2
/// they get no automatic tatami underlay, at most an edge run.
pub(crate) const LIGHT_FILL_SPACING: f64 = 0.8;

/// Automatic push compensation (EF-08): `(column width mm, shortening per column end mm)`,
/// interpolated linearly, held above the last entry; columns narrower than the first entry
/// get none. Scaled by the fabric: `× (1 + pull_comp_add)` (stretchy fabrics push more).
pub(crate) const AUTO_PUSH: &[(f64, f64)] = &[(1.5, 0.0), (2.0, 0.1), (4.0, 0.2), (8.0, 0.35)];
/// Push compensation never removes more than this fraction of a column's length per end.
pub(crate) const PUSH_MAX_FRACTION: f64 = 0.2;

/// Rough edges (DE-01): length of one saw tooth in needle points (satin) or rows (fill).
pub(crate) const ROUGH_TEETH: u64 = 4;
/// Rough edges never shorten a stitch / row end by more than this fraction of its length.
pub(crate) const ROUGH_MAX_FRACTION: f64 = 0.4;

/// Raised satin (OS-10): each padding pass below the top is inset by this much per side
/// for every pass still to come (mm), capped at [`RAISED_MAX_INSET`] × the width per side,
/// and sewn at [`RAISED_SPACING`] × the top spacing.
pub(crate) const RAISED_INSET: f64 = 0.3;
pub(crate) const RAISED_MAX_INSET: f64 = 0.3;
pub(crate) const RAISED_SPACING: f64 = 1.6;
/// Maximum number of satin layers.
pub(crate) const MAX_LAYERS: u8 = 5;

/// Rows along the column (OS-12): stitch length of the rows (mm) and the row-to-row needle
/// offset pattern (like tatami `stagger`).
pub(crate) const ALONG_LENGTH: f64 = 3.0;
pub(crate) const ALONG_STAGGER: u32 = 3;

/// Corner styles (EF-14) apply to corners turning between 30° and this many degrees;
/// sharper corners keep the fan (mitres and caps would become long spikes).
pub(crate) const CORNER_STYLE_MAX_DEG: f64 = 120.0;

/// Interpolate a `(x, y)` table (sorted by x), holding the ends.
pub(crate) fn table(t: &[(f64, f64)], x: f64) -> f64 {
    let Some(&(x0, y0)) = t.first() else { return 1.0 };
    if !x.is_finite() || x <= x0 {
        return y0;
    }
    for w in t.windows(2) {
        let ((xa, ya), (xb, yb)) = (w[0], w[1]);
        if x <= xb {
            let f = if xb > xa { (x - xa) / (xb - xa) } else { 1.0 };
            return ya + (yb - ya) * f;
        }
    }
    t[t.len() - 1].1
}

/// Satin auto-spacing multiplier for a stitch of length `w` (mm).
pub(crate) fn auto_spacing_factor(w: f64) -> f64 {
    table(AUTO_SPACING, w)
}

/// Automatic push compensation (mm per column end) for a column of median width `w`.
pub(crate) fn auto_push(w: f64, env: &Env) -> f64 {
    if !w.is_finite() || w < AUTO_PUSH[0].0 {
        return 0.0;
    }
    table(AUTO_PUSH, w) * (1.0 + env.pull_add.clamp(0.0, 0.5))
}

// ---------------------------------------------------------------------------------------
// Reproducible randomness (D-45: random effects are seeded from the object id).
// ---------------------------------------------------------------------------------------

/// splitmix64 finaliser.
pub(crate) fn mix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// Seed of an object: depends only on its id.
pub(crate) fn seed_of(id: &kasnak_core::ObjectId) -> u64 {
    let v = id.as_u128();
    mix(mix(v as u64) ^ (v >> 64) as u64)
}

/// Uniform value in `[0, 1)` for `(seed, a, b)`.
pub(crate) fn unit(seed: u64, a: u64, b: u64) -> f64 {
    let h = mix(seed ^ mix(a ^ mix(b.wrapping_add(0x5851_f42d_4c95_7f2d))));
    (h >> 11) as f64 / (1u64 << 53) as f64
}

/// Per-object inputs of the wave-K2 effects.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct ObjFx {
    /// Seed derived from the object id.
    pub seed: u64,
    /// User angle lines (IN-09) in design coordinates (transform applied).
    pub angle_lines: Vec<[Point; 2]>,
}

impl ObjFx {
    pub fn of(object: &kasnak_core::Object) -> ObjFx {
        let t = &object.transform;
        let angle_lines = object
            .angle_lines
            .iter()
            .map(|l| [t.apply(l[0]), t.apply(l[1])])
            .filter(|l| l[0].is_finite() && l[1].is_finite() && l[0].dist(l[1]) > 1e-6)
            .filter(|l| l.iter().all(|p| p.x.abs() < 1e6 && p.y.abs() < 1e6))
            .take(64)
            .collect();
        ObjFx { seed: seed_of(&object.id), angle_lines }
    }
}

/// Sanitised gradient density (FS-17): spacing factor along `t ∈ [0, 1]`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Profile {
    stops: Vec<(f64, f64)>,
}

impl Profile {
    /// `None` when the profile has no effect (fewer than 2 usable stops, or all factors 1).
    pub fn new(p: Option<&kasnak_core::DensityProfile>) -> Option<Profile> {
        let mut stops: Vec<(f64, f64)> = p?
            .stops
            .iter()
            .filter(|s| s.at.is_finite() && s.factor.is_finite())
            .map(|s| (s.at.clamp(0.0, 1.0), s.factor.clamp(0.5, 20.0)))
            .take(64)
            .collect();
        stops.sort_by(|a, b| a.0.total_cmp(&b.0));
        if stops.len() < 2 || stops.iter().all(|s| (s.1 - 1.0).abs() < 1e-12) {
            return None;
        }
        Some(Profile { stops })
    }

    /// Spacing factor at `t` (held outside the first / last stop).
    pub fn at(&self, t: f64) -> f64 {
        table(&self.stops, t)
    }
}

/// Sanitised rough-edge settings (DE-01).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Rough {
    pub amount: f64,
    pub randomness: f64,
    /// Effect on side A / side B.
    pub sides: [bool; 2],
    pub seed: u64,
}

impl Rough {
    pub fn new(r: Option<&kasnak_core::RoughEdge>, seed: u64) -> Option<Rough> {
        let r = r?;
        let amount = num(r.amount, 0.0, 10.0, 0.0);
        if amount <= 1e-9 {
            return None;
        }
        let sides = match r.sides {
            kasnak_core::EdgeSides::Both => [true, true],
            kasnak_core::EdgeSides::A => [true, false],
            kasnak_core::EdgeSides::B => [false, true],
        };
        Some(Rough { amount, randomness: num(r.randomness, 0.0, 1.0, 0.0), sides, seed })
    }

    /// Inward shortening (mm, before the length cap) of the `j`-th edge point on `side`:
    /// a regular saw tooth blended with seeded noise.
    pub fn depth(&self, side: usize, j: i64) -> f64 {
        if !self.sides[side.min(1)] {
            return 0.0;
        }
        let saw = j.rem_euclid(ROUGH_TEETH as i64) as f64 / (ROUGH_TEETH - 1).max(1) as f64;
        let noise = unit(self.seed, side as u64 + 0x7275_6768, j as u64);
        self.amount * ((1.0 - self.randomness) * saw + self.randomness * noise)
    }
}

/// Machine and fabric settings resolved and sanitised once per object.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Env {
    pub min_stitch: f64,
    pub max_stitch: f64,
    pub trim_threshold: f64,
    pub spacing_factor: f64,
    pub pull_add: f64,
    pub strength: UnderlayStrength,
    /// Generation defaults version (1 = before D-48, 2 = tuned to the reference).
    pub version: u32,
}

impl Env {
    pub fn new(ctx: &GenContext) -> Env {
        let max_stitch = num(ctx.machine.max_stitch, 1.0, 50.0, 7.0);
        let min_stitch = num(ctx.machine.min_stitch, 0.0, max_stitch / 4.0, 0.3);
        Env {
            min_stitch,
            max_stitch,
            trim_threshold: num(ctx.machine.trim_threshold, 0.1, 1000.0, 2.0),
            spacing_factor: num(ctx.fabric.spacing_factor, 0.25, 4.0, 1.0),
            pull_add: num(ctx.fabric.pull_comp_add, -2.0, 5.0, 0.0),
            strength: ctx.fabric.underlay,
            version: 1,
        }
    }

    /// The same settings with generation defaults `version` (0 counts as 1). From v2 every
    /// generated stitch stays [`QUANT_MARGIN_V2`] below the machine maximum, so it is still
    /// within the maximum after machine formats round both ends to 0.1 mm (D-48).
    pub fn with_version(self, version: u32) -> Env {
        let version = version.max(1);
        if version < 2 {
            return Env { version, ..self };
        }
        let max_stitch = (self.max_stitch - QUANT_MARGIN_V2).max(0.85);
        Env { version, max_stitch, min_stitch: self.min_stitch.min(max_stitch / 4.0), ..self }
    }

    /// Defaults v2 (D-48) apply.
    pub fn v2(&self) -> bool {
        self.version >= 2
    }

    /// Clamp a stitch length to the machine limits.
    pub fn stitch_len(&self, v: f64, default: f64) -> f64 {
        num(
            v,
            self.min_stitch.max(0.3),
            self.max_stitch,
            default.clamp(self.min_stitch.max(0.3), self.max_stitch),
        )
    }

    /// Length used for travel runs (D-48: 2.5 mm from defaults v2).
    pub fn travel_len(&self) -> f64 {
        let len = if self.v2() { TRAVEL_LEN_V2 } else { TRAVEL_LEN };
        len.clamp(self.min_stitch.max(0.3), self.max_stitch)
    }
}

/// How a plan piece is reached from the previous piece's last point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Link {
    /// Direct stitch (long connections are split by post-processing).
    Stitch,
    /// Jump (with a trim when the gap reaches the machine's trim threshold).
    Jump,
}

/// One element of a plan.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Piece {
    /// Needle points sewn in order, reached via `link`.
    Path { link: Link, points: Vec<Point> },
    /// Machine stop (applique).
    Stop,
}

/// Intermediate representation of an object's stitches: sewn paths and stops.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Plan {
    pub pieces: Vec<Piece>,
}

impl Plan {
    pub fn new() -> Self {
        Plan::default()
    }

    pub fn single(points: Vec<Point>) -> Self {
        let mut p = Plan::new();
        p.push(Link::Jump, points);
        p
    }

    pub fn push(&mut self, link: Link, points: Vec<Point>) {
        let points: Vec<Point> = points.into_iter().filter(|p| p.is_finite()).collect();
        if !points.is_empty() {
            self.pieces.push(Piece::Path { link, points });
        }
    }

    pub fn push_stop(&mut self) {
        self.pieces.push(Piece::Stop);
    }

    /// Append another plan; its first piece is reached with `link`.
    pub fn append(&mut self, other: Plan, link: Link) {
        let mut first = true;
        for piece in other.pieces {
            match piece {
                Piece::Path { points, .. } if first => {
                    first = false;
                    self.push(link, points);
                }
                Piece::Path { link: l, points } => self.push(l, points),
                Piece::Stop => self.push_stop(),
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        !self.pieces.iter().any(|p| matches!(p, Piece::Path { .. }))
    }

    pub fn start(&self) -> Option<Point> {
        self.pieces.iter().find_map(|p| match p {
            Piece::Path { points, .. } => points.first().copied(),
            Piece::Stop => None,
        })
    }

    pub fn end(&self) -> Option<Point> {
        self.pieces.iter().rev().find_map(|p| match p {
            Piece::Path { points, .. } => points.last().copied(),
            Piece::Stop => None,
        })
    }

    pub fn point_count(&self) -> usize {
        self.pieces
            .iter()
            .map(|p| match p {
                Piece::Path { points, .. } => points.len(),
                Piece::Stop => 0,
            })
            .sum()
    }

    /// The same stitches sewn in the opposite order.
    pub fn reversed(&self) -> Plan {
        let n = self.pieces.len();
        let mut out = Plan::new();
        for j in 0..n {
            let i = n - 1 - j;
            match &self.pieces[i] {
                Piece::Path { points, .. } => {
                    // The link into this piece (reversed) is the link that used to lead out of it.
                    let link = self.pieces[i + 1..]
                        .iter()
                        .find_map(|p| match p {
                            Piece::Path { link, .. } => Some(*link),
                            Piece::Stop => None,
                        })
                        .unwrap_or(Link::Jump);
                    let mut pts = points.clone();
                    pts.reverse();
                    out.pieces.push(Piece::Path { link, points: pts });
                }
                Piece::Stop => out.pieces.push(Piece::Stop),
            }
        }
        out
    }

    /// Map every point.
    pub fn map(mut self, f: impl Fn(Point) -> Point) -> Plan {
        for p in &mut self.pieces {
            if let Piece::Path { points, .. } = p {
                for q in points.iter_mut() {
                    *q = f(*q);
                }
            }
        }
        self
    }

    /// Convert to stitch commands.
    pub fn to_cmds(&self, trim_threshold: f64) -> Vec<StitchCmd> {
        let mut out: Vec<StitchCmd> = Vec::with_capacity(self.point_count() + 8);
        let mut cur: Option<Point> = None;
        for piece in &self.pieces {
            match piece {
                Piece::Stop => {
                    if let Some(c) = cur {
                        out.push(StitchCmd::new(c.x, c.y, CmdKind::Stop));
                    }
                }
                Piece::Path { link, points } => {
                    let first = points[0];
                    match (cur, link) {
                        (Some(c), Link::Jump) if c.dist(first) >= 0.01 => {
                            if c.dist(first) >= trim_threshold {
                                out.push(StitchCmd::new(c.x, c.y, CmdKind::Trim));
                            }
                            out.push(StitchCmd::jump(first));
                        }
                        _ => {}
                    }
                    for p in points {
                        out.push(StitchCmd::stitch(*p));
                    }
                    cur = points.last().copied();
                }
            }
        }
        out
    }
}

/// Decides whether two points can be connected by a straight stitch inside a shape.
pub(crate) struct Linker {
    index: SegmentIndex,
}

impl Linker {
    pub fn new(polys: &[Polygon]) -> Self {
        Linker { index: SegmentIndex::from_polygons(polys) }
    }

    /// True if the straight segment a–b stays inside the shape.
    pub fn inside(&self, a: Point, b: Point) -> bool {
        if a.dist(b) < 1e-9 {
            return true;
        }
        !self.index.crosses(a, b, 1e-6) && self.index.point_inside(a.lerp(b, 0.5))
    }

    /// Link for a connection: direct stitch when short or inside (up to `max_inside`), else jump.
    pub fn link(&self, a: Point, b: Point, max_inside: f64) -> Link {
        let d = a.dist(b);
        if d <= DIRECT_GAP || (d <= max_inside && self.inside(a, b)) { Link::Stitch } else { Link::Jump }
    }
}

/// Link for connections where no shape is known: direct if short, else jump.
pub(crate) fn gap_link(a: Option<Point>, b: Point) -> Link {
    match a {
        Some(a) if a.dist(b) <= DIRECT_GAP => Link::Stitch,
        _ => Link::Jump,
    }
}

/// Nearest-neighbour order of closed rings (loops start and end at the same point, so the
/// next ring is the one nearest to the previous ring's start). Spatially indexed: near-linear.
pub(crate) fn order_rings(rings: &[&[Point]], start: Option<Point>) -> Vec<usize> {
    let samples: Vec<Vec<Point>> = rings
        .iter()
        .map(|r| {
            let step = (r.len() / 8).max(1);
            r.iter().step_by(step).copied().collect()
        })
        .collect();
    let mut grid: kasnak_geom::PointGrid<usize> = kasnak_geom::PointGrid::new(
        samples.iter().enumerate().flat_map(|(i, v)| v.iter().map(move |p| (*p, i))).collect(),
    );
    let mut used = vec![false; rings.len()];
    let mut order = Vec::with_capacity(rings.len());
    let mut cur = start;
    for _ in 0..rings.len() {
        let next = match cur {
            Some(p) => grid.nearest_k(p, 1, |i| !used[i]).first().map(|x| x.2),
            None => None,
        }
        .or_else(|| (0..rings.len()).find(|&i| !used[i]));
        let Some(i) = next else { break };
        used[i] = true;
        for q in &samples[i] {
            grid.remove(*q, i);
        }
        order.push(i);
        cur = rings[i].first().copied().or(cur);
    }
    order
}

// ---------------------------------------------------------------------------------------
// Direction field of user angle lines (IN-09)
// ---------------------------------------------------------------------------------------

/// The field solver uses at most this many grid cells per side (bounded work).
pub(crate) const WARP_CELLS: usize = 40;
/// Extra weight of the field fit next to an angle line (falls off over two grid cells).
const WARP_LINE_WEIGHT: f64 = 20.0;
/// Tolerance (mm) for simplifying the mapped outline.
const WARP_SIMPLIFY: f64 = 0.02;
/// Cells per side of the coarse pre-solve.
const WARP_COARSE_CELLS: usize = 12;
/// A field whose map folds or collapses more than this fraction of its triangles is
/// rejected (the caller falls back to the mean angle).
const WARP_MAX_FOLDS: f64 = 0.01;
/// Triangles whose area shrinks below this factor count as collapsed.
const WARP_MIN_JACOBIAN: f64 = 0.08;

/// Direction of an angle line (radians).
pub(crate) fn line_angle(l: &[Point; 2]) -> f64 {
    (l[1].y - l[0].y).k_atan2(l[1].x - l[0].x)
}

/// Angle lines with their directions oriented consistently: each direction is flipped to
/// agree with the length-weighted mean (lines are axial: 0° and 180° are the same), so
/// blending turns the short way and never flips. Returns the lines' (segment, unit
/// direction) and the mean direction.
pub(crate) fn aligned_lines(lines: &[[Point; 2]]) -> (Vec<([Point; 2], Point)>, Point) {
    let dir = |l: &[Point; 2]| (l[1] - l[0]).normalized();
    let longest = lines.iter().max_by(|a, b| a[0].dist(a[1]).total_cmp(&b[0].dist(b[1])));
    let mut reference = longest.map_or(Point::new(1.0, 0.0), dir);
    let mut out: Vec<([Point; 2], Point)> = Vec::with_capacity(lines.len());
    for _ in 0..2 {
        out = lines
            .iter()
            .map(|l| {
                let d = dir(l);
                (*l, if d.dot(reference) < 0.0 { -d } else { d })
            })
            .collect();
        let sum = out.iter().fold(Point::ZERO, |acc, (l, d)| acc + *d * l[0].dist(l[1]));
        let m = sum.normalized();
        if m != Point::ZERO {
            reference = m;
        }
    }
    (out, reference)
}

/// Blended stitch direction at `p` (unit vector, same orientation as the aligned lines):
/// inverse-distance-squared weights, so each line's direction holds on the line and turns
/// smoothly between lines.
pub(crate) fn blended_dir(aligned: &[([Point; 2], Point)], p: Point, eps: f64) -> Point {
    let mut sum = Point::ZERO;
    for (l, d) in aligned {
        let dist = kasnak_geom::polyline::dist_point_segment(p, l[0], l[1]);
        sum += *d * (1.0 / (dist * dist + eps * eps));
    }
    sum.normalized()
}

/// Mean direction of the lines (radians).
pub(crate) fn mean_line_angle(lines: &[[Point; 2]]) -> f64 {
    let (_, m) = aligned_lines(lines);
    m.y.k_atan2(m.x)
}

/// A parameterisation `(u, v)` of a shape that straightens the blended direction field of
/// angle lines: `u` grows along the field, `v` across it, both about 1 per mm. Rows `v =
/// const` follow the field, so a tatami fill or scan satin generated in `(u, v)` and mapped
/// back sews curved rows / turning stitches.
///
/// Built on a grid of at most [`WARP_CELLS`]² cells (two triangles each) covering the shape:
/// `u` and `v` are the least-squares fit of `∇u = d`, `∇v = d⊥` (P1 elements, Jacobi-
/// preconditioned conjugate gradients, started from a coarse solve of
/// [`WARP_COARSE_CELLS`]² cells). Fields that fold the map are rejected.
pub(crate) struct Warp {
    origin: Point,
    h: f64,
    /// Cells per row / column.
    cx: usize,
    cy: usize,
    /// `(u, v)` per grid node (`(cx + 1) × (cy + 1)`).
    uv: Vec<Point>,
    active: Vec<bool>,
    /// Inverse lookup: buckets over `(u, v)` holding triangle ids (`cell · 2 + t`).
    b_origin: Point,
    b_size: f64,
    bw: usize,
    bh: usize,
    b_start: Vec<u32>,
    b_ids: Vec<u32>,
    /// Row spacing in `v` per mm of wanted row spacing: rows of a turning field spread
    /// apart on one side; this keeps [`WARP_ROW_PERCENTILE`] of the shape at least as dense
    /// as wanted (bounded to 0.75–1.25).
    pub row_scale: f64,
}

/// Share of the shape (by grid triangles) allowed to sew rows sparser than wanted where a
/// turning field spreads them apart.
pub(crate) const WARP_ROW_PERCENTILE: f64 = 0.2;

impl Warp {
    /// `None` for degenerate input, or when the field folds the map (directions turning too
    /// sharply), or the solver does not converge.
    pub fn new(polys: &[Polygon], lines: &[[Point; 2]]) -> Option<Warp> {
        let (aligned, d_ref) = aligned_lines(lines);
        Warp::new_oriented(polys, aligned, d_ref)
    }

    /// [`Warp::new`] for segments whose directions are already oriented (guide curves,
    /// FS-06: a curve's direction follows its drawing, so a field may turn by more than 90°),
    /// with their mean direction `d_ref`.
    pub fn new_oriented(polys: &[Polygon], aligned: Vec<([Point; 2], Point)>, d_ref: Point) -> Option<Warp> {
        // A coarse solve removes the smooth error that conjugate gradients reduce slowly on
        // the fine grid; its map starts the fine solve.
        let coarse = Warp::build(polys, &aligned, d_ref, WARP_COARSE_CELLS, None, 1e-8, 2000)?;
        Warp::build(polys, &aligned, d_ref, WARP_CELLS, Some(&coarse), 3e-5, 300)
    }

    fn build(
        polys: &[Polygon],
        aligned: &[([Point; 2], Point)],
        d_ref: Point,
        cells: usize,
        init: Option<&Warp>,
        tol: f64,
        max_iter: usize,
    ) -> Option<Warp> {
        let b = kasnak_geom::polygon::bounds(polys);
        if b.is_empty() || aligned.is_empty() {
            return None;
        }
        let extent = b.width().max(b.height());
        if !extent.is_finite() || extent <= 1e-6 {
            return None;
        }
        let h = (extent / cells as f64).max(0.05);
        let origin = Point::new(b.min.x - 2.0 * h, b.min.y - 2.0 * h);
        let cx = ((b.width() / h).ceil() as usize + 4).min(cells + 8);
        let cy = ((b.height() / h).ceil() as usize + 4).min(cells + 8);
        let nx = cx + 1;
        let node = |i: usize, j: usize| j * nx + i;
        let node_xy = |i: usize, j: usize| Point::new(origin.x + i as f64 * h, origin.y + j as f64 * h);
        let index = SegmentIndex::from_polygons(polys);
        let reach = 0.75 * h * std::f64::consts::SQRT_2;
        let mut active = vec![false; cx * cy];
        for j in 0..cy {
            for i in 0..cx {
                let c = Point::new(origin.x + (i as f64 + 0.5) * h, origin.y + (j as f64 + 0.5) * h);
                active[j * cx + i] = index.point_inside(c) || index.nearest(c, reach).is_some();
            }
        }
        // Unknowns: nodes of active cells.
        let mut var = vec![u32::MAX; nx * (cy + 1)];
        let mut nodes: Vec<usize> = Vec::new();
        for j in 0..cy {
            for i in 0..cx {
                if !active[j * cx + i] {
                    continue;
                }
                for (di, dj) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let k = node(i + di, j + dj);
                    if var[k] == u32::MAX {
                        var[k] = nodes.len() as u32;
                        nodes.push(k);
                    }
                }
            }
        }
        if nodes.is_empty() {
            return None;
        }
        let eps = h.max(0.1);
        // Edge terms (p, q, r_u, r_v, weight): w (f_p − f_q − r)² per triangle edge (P1
        // gradients on the two right triangles of each cell). Triangles near a line weigh
        // more, so the rows keep each line's direction where it is drawn.
        let mut edges: Vec<(u32, u32, f64, f64, f64)> = Vec::with_capacity(4 * cx * cy);
        let near = (2.0 * h).max(1.0);
        let weight_at = |q: Point| -> f64 {
            let d = aligned
                .iter()
                .map(|(l, _)| kasnak_geom::polyline::dist_point_segment(q, l[0], l[1]))
                .fold(f64::INFINITY, f64::min);
            1.0 + WARP_LINE_WEIGHT * (-(d / near).powi(2)).k_exp()
        };
        let mut tri_dir: Vec<(usize, Point)> = Vec::new();
        for j in 0..cy {
            for i in 0..cx {
                if !active[j * cx + i] {
                    continue;
                }
                let (n00, n10, n01, n11) =
                    (var[node(i, j)], var[node(i + 1, j)], var[node(i, j + 1)], var[node(i + 1, j + 1)]);
                for t in 0..2 {
                    let cen = Point::new(
                        origin.x + (i as f64 + if t == 0 { 2.0 / 3.0 } else { 1.0 / 3.0 }) * h,
                        origin.y + (j as f64 + if t == 0 { 1.0 / 3.0 } else { 2.0 / 3.0 }) * h,
                    );
                    let d = blended_dir(aligned, cen, eps);
                    let d = if d == Point::ZERO { d_ref } else { d };
                    let n = Point::new(-d.y, d.x);
                    let w = 0.5 * weight_at(cen);
                    tri_dir.push((2 * (j * cx + i) + t, d));
                    if t == 0 {
                        // (0,0) (1,0) (1,1): ∂x = f10 − f00, ∂y = f11 − f10.
                        edges.push((n10, n00, h * d.x, h * n.x, w));
                        edges.push((n11, n10, h * d.y, h * n.y, w));
                    } else {
                        // (0,0) (1,1) (0,1): ∂x = f11 − f01, ∂y = f01 − f00.
                        edges.push((n11, n01, h * d.x, h * n.x, w));
                        edges.push((n01, n00, h * d.y, h * n.y, w));
                    }
                }
            }
        }
        let n_ref = Point::new(-d_ref.y, d_ref.x);
        let xy: Vec<Point> = nodes.iter().map(|&k| node_xy(k % nx, k / nx)).collect();
        let start: Vec<Point> = match init {
            Some(w) => xy.iter().map(|p| w.to_uv(*p)).collect(),
            None => xy.iter().map(|p| Point::new(p.dot(d_ref), p.dot(n_ref))).collect(),
        };
        let u0: Vec<f64> = start.iter().map(|q| q.x).collect();
        let v0: Vec<f64> = start.iter().map(|q| q.y).collect();
        // The weak pull keeps the mean-direction projection (not the starting guess) so the
        // result does not depend on the coarse grid.
        let a0: Vec<f64> = xy.iter().map(|p| p.dot(d_ref)).collect();
        let b0: Vec<f64> = xy.iter().map(|p| p.dot(n_ref)).collect();
        let u = solve_edges(nodes.len(), &edges, |e| e.2, &a0, &u0, tol, max_iter)?;
        let v = solve_edges(nodes.len(), &edges, |e| e.3, &b0, &v0, tol, max_iter)?;
        let mut uv = vec![Point::new(f64::NAN, f64::NAN); nx * (cy + 1)];
        for (m, &k) in nodes.iter().enumerate() {
            uv[k] = Point::new(u[m], v[m]);
        }
        let mut warp = Warp {
            origin,
            h,
            cx,
            cy,
            uv,
            active,
            b_origin: Point::ZERO,
            b_size: 1.0,
            bw: 0,
            bh: 0,
            b_start: Vec::new(),
            b_ids: Vec::new(),
            row_scale: 1.0,
        };
        // Reject folded / collapsed maps.
        let mut bad = 0usize;
        for &(tri, _) in &tri_dir {
            let [a, b, c] = warp.tri_uv(tri);
            let j = (b - a).cross(c - a) / (0.5 * h * h);
            if j.is_nan() || j < WARP_MIN_JACOBIAN {
                bad += 1;
            }
        }
        if init.is_some() && bad as f64 > WARP_MAX_FOLDS * tri_dir.len() as f64 {
            return None;
        }
        if init.is_some() && !warp.one_to_one(polys) {
            return None;
        }
        // Row spacing in xy is Δv / |∇v|: measure |∇v| inside the shape.
        let mut grads: Vec<f64> = tri_dir
            .iter()
            .filter_map(|&(tri, _)| {
                let [a, b, c] = warp.tri_xy(tri);
                if !index.point_inside((a + b + c) * (1.0 / 3.0)) {
                    return None;
                }
                let [ua, ub, uc] = warp.tri_uv(tri);
                // Gradient of v from the three nodes (xy right triangle).
                let det = (b - a).cross(c - a);
                let gx = ((ub.y - ua.y) * (c.y - a.y) - (uc.y - ua.y) * (b.y - a.y)) / det;
                let gy = ((uc.y - ua.y) * (b.x - a.x) - (ub.y - ua.y) * (c.x - a.x)) / det;
                let g = (gx * gx + gy * gy).sqrt();
                g.is_finite().then_some(g)
            })
            .collect();
        if !grads.is_empty() {
            grads.sort_by(f64::total_cmp);
            let q = grads[((grads.len() as f64 * WARP_ROW_PERCENTILE) as usize).min(grads.len() - 1)];
            warp.row_scale = q.clamp(0.75, 1.25);
        }
        warp.build_buckets(tri_dir.iter().map(|t| t.0));
        Some(warp)
    }

    /// Grid nodes of triangle `tri` (`cell · 2 + t`), counter-clockwise in `(x, y)`.
    fn tri_nodes(&self, tri: usize) -> [(usize, usize); 3] {
        let cell = tri / 2;
        let (i, j) = (cell % self.cx, cell / self.cx);
        if tri.is_multiple_of(2) {
            [(i, j), (i + 1, j), (i + 1, j + 1)]
        } else {
            [(i, j), (i + 1, j + 1), (i, j + 1)]
        }
    }

    fn tri_uv(&self, tri: usize) -> [Point; 3] {
        let nx = self.cx + 1;
        self.tri_nodes(tri).map(|(i, j)| self.uv[j * nx + i])
    }

    fn tri_xy(&self, tri: usize) -> [Point; 3] {
        self.tri_nodes(tri)
            .map(|(i, j)| Point::new(self.origin.x + i as f64 * self.h, self.origin.y + j as f64 * self.h))
    }

    fn build_buckets(&mut self, tris: impl Iterator<Item = usize> + Clone) {
        let mut r = kasnak_core::Rect::EMPTY;
        let mut count = 0usize;
        for t in tris.clone() {
            for q in self.tri_uv(t) {
                r.include(q);
            }
            count += 1;
        }
        if count == 0 || r.is_empty() {
            return;
        }
        let size = ((r.width() * r.height()).max(1e-12) / count as f64).sqrt().max(1e-6) * 1.5;
        let bw = ((r.width() / size).ceil() as usize).clamp(1, 512);
        let bh = ((r.height() / size).ceil() as usize).clamp(1, 512);
        let size = (r.width() / bw as f64).max(r.height() / bh as f64).max(1e-9);
        let mut lists: Vec<Vec<u32>> = vec![Vec::new(); bw * bh];
        for t in tris {
            let tr = kasnak_core::Rect::from_points(self.tri_uv(t));
            let (x0, y0) = self.bucket_of_raw(tr.min, r.min, size, bw, bh);
            let (x1, y1) = self.bucket_of_raw(tr.max, r.min, size, bw, bh);
            for y in y0..=y1 {
                for x in x0..=x1 {
                    lists[y * bw + x].push(t as u32);
                }
            }
        }
        let mut start = Vec::with_capacity(bw * bh + 1);
        let mut ids = Vec::new();
        start.push(0u32);
        for l in lists {
            ids.extend(l);
            start.push(ids.len() as u32);
        }
        self.b_origin = r.min;
        self.b_size = size;
        self.bw = bw;
        self.bh = bh;
        self.b_start = start;
        self.b_ids = ids;
    }

    fn bucket_of_raw(&self, q: Point, o: Point, size: f64, bw: usize, bh: usize) -> (usize, usize) {
        let x = ((q.x - o.x) / size).floor();
        let y = ((q.y - o.y) / size).floor();
        let cl = |v: f64, n: usize| if v.is_finite() { v.clamp(0.0, (n - 1) as f64) as usize } else { 0 };
        (cl(x, bw), cl(y, bh))
    }

    /// `(u, v)` of a design point (linear extrapolation outside the grid).
    pub fn to_uv(&self, p: Point) -> Point {
        let fx = (p.x - self.origin.x) / self.h;
        let fy = (p.y - self.origin.y) / self.h;
        if !fx.is_finite() || !fy.is_finite() {
            return p;
        }
        let ci = (fx.floor().clamp(0.0, (self.cx - 1) as f64)) as usize;
        let cj = (fy.floor().clamp(0.0, (self.cy - 1) as f64)) as usize;
        let cell = if self.active[cj * self.cx + ci] { Some((ci, cj)) } else { self.nearest_active(ci, cj) };
        let Some((i, j)) = cell else { return p };
        let (s, t) = (fx - i as f64, fy - j as f64);
        let nx = self.cx + 1;
        let f = |di: usize, dj: usize| self.uv[(j + dj) * nx + i + di];
        let (f00, f10, f01, f11) = (f(0, 0), f(1, 0), f(0, 1), f(1, 1));
        if s >= t { f00 + (f10 - f00) * s + (f11 - f10) * t } else { f00 + (f11 - f01) * s + (f01 - f00) * t }
    }

    fn nearest_active(&self, ci: usize, cj: usize) -> Option<(usize, usize)> {
        let rmax = self.cx.max(self.cy) as i64;
        for r in 1..=rmax {
            let mut best: Option<(i64, usize, usize)> = None;
            for dj in -r..=r {
                for di in -r..=r {
                    if di.abs() != r && dj.abs() != r {
                        continue;
                    }
                    let (i, j) = (ci as i64 + di, cj as i64 + dj);
                    if i < 0 || j < 0 || i >= self.cx as i64 || j >= self.cy as i64 {
                        continue;
                    }
                    if self.active[j as usize * self.cx + i as usize] {
                        let d2 = di * di + dj * dj;
                        if best.is_none_or(|b| d2 < b.0) {
                            best = Some((d2, i as usize, j as usize));
                        }
                    }
                }
            }
            if let Some((_, i, j)) = best {
                return Some((i, j));
            }
        }
        None
    }

    /// Design point of a `(u, v)` point: the triangle containing it, else the nearest one
    /// found (linear extrapolation).
    pub fn to_xy(&self, q: Point) -> Point {
        if self.b_start.is_empty() || !q.is_finite() {
            return q;
        }
        let (bx, by) = self.bucket_of_raw(q, self.b_origin, self.b_size, self.bw, self.bh);
        let mut best: Option<(f64, usize, [f64; 3])> = None;
        let rmax = self.bw.max(self.bh) as i64;
        for r in 0..=rmax {
            for dy in -r..=r {
                for dx in -r..=r {
                    if dx.abs() != r && dy.abs() != r {
                        continue;
                    }
                    let (x, y) = (bx as i64 + dx, by as i64 + dy);
                    if x < 0 || y < 0 || x >= self.bw as i64 || y >= self.bh as i64 {
                        continue;
                    }
                    let c = y as usize * self.bw + x as usize;
                    for &t in &self.b_ids[self.b_start[c] as usize..self.b_start[c + 1] as usize] {
                        let t = t as usize;
                        let [a, b, cc] = self.tri_uv(t);
                        let det = (b - a).cross(cc - a);
                        if det.abs() < 1e-18 {
                            continue;
                        }
                        let l1 = (q - a).cross(cc - a) / det;
                        let l2 = (b - a).cross(q - a) / det;
                        let lam = [1.0 - l1 - l2, l1, l2];
                        let worst = lam[0].min(lam[1]).min(lam[2]);
                        if best.is_none_or(|bb| worst > bb.0) {
                            best = Some((worst, t, lam));
                        }
                    }
                }
            }
            // Inside a triangle, or the nearest candidates are found (one more ring).
            if best.is_some_and(|b| b.0 >= -1e-9) || (r >= 2 && best.is_some()) {
                break;
            }
        }
        match best {
            Some((_, t, lam)) => {
                let [a, b, c] = self.tri_xy(t);
                a * lam[0] + b * lam[1] + c * lam[2]
            }
            None => q,
        }
    }

    /// A plan made in `(u, v)` mapped back to the design. A straight segment in `(u, v)` is a
    /// curve in the design: where the straight stitch between the mapped ends strays more
    /// than `tol` from that curve, needle points are added along it (up to 15 per segment),
    /// so rows and satin stitches follow the field and stay inside the shape.
    pub fn map_plan(&self, plan: Plan, tol: f64) -> Plan {
        let mut out = Plan::new();
        for piece in plan.pieces {
            match piece {
                Piece::Stop => out.push_stop(),
                Piece::Path { link, points } => {
                    let mut pts: Vec<Point> = Vec::with_capacity(points.len());
                    let mut prev: Option<(Point, Point)> = None;
                    for q in points {
                        let xq = self.to_xy(q);
                        if let Some((a, xa)) = prev {
                            self.push_curve((a, xa), (q, xq), tol, 0, &mut pts);
                        } else {
                            pts.push(xq);
                        }
                        prev = Some((q, xq));
                    }
                    out.push(link, pts);
                }
            }
        }
        out
    }

    /// Points of the segment `a`–`b` (each as `(uv, design)`) mapped back, subdivided while
    /// the mapped middle strays more than `tol` from the chord.
    fn push_curve(&self, a: (Point, Point), b: (Point, Point), tol: f64, depth: u32, out: &mut Vec<Point>) {
        let m = a.0.lerp(b.0, 0.5);
        let xm = self.to_xy(m);
        if depth < 4 && xm.dist(a.1.lerp(b.1, 0.5)) > tol {
            self.push_curve(a, (m, xm), tol, depth + 1, out);
            self.push_curve((m, xm), b, tol, depth + 1, out);
        } else {
            out.push(b.1);
        }
    }

    /// True if the mapped outline does not cross itself, i.e. the map is one-to-one on the
    /// shape (a fold near a sharp concave corner would let rows leave the shape).
    fn one_to_one(&self, polys: &[Polygon]) -> bool {
        let rings: Vec<Vec<Point>> = kasnak_geom::polygon::all_rings(polys)
            .into_iter()
            .filter(|r| r.len() >= 3)
            .map(|r| kasnak_geom::densify(r, true, 0.5 * self.h).into_iter().map(|p| self.to_uv(p)).collect())
            .collect();
        let mut segs = Vec::new();
        for r in &rings {
            let n = r.len();
            for i in 0..n {
                segs.push((r[i], r[(i + 1) % n]));
            }
        }
        let idx = SegmentIndex::new(segs.clone());
        segs.iter().all(|(a, b)| idx.crossings(*a, *b).iter().all(|c| c.t <= 1e-9 || c.t >= 1.0 - 1e-9))
    }

    /// The polygons in `(u, v)` (boundaries densified to half a grid cell, mapped, then
    /// simplified within [`WARP_SIMPLIFY`]).
    pub fn map_polys(&self, polys: &[Polygon]) -> Vec<Polygon> {
        let rings: Vec<Vec<Point>> = kasnak_geom::polygon::all_rings(polys)
            .into_iter()
            .filter(|r| r.len() >= 3)
            .map(|r| {
                let uv: Vec<Point> =
                    kasnak_geom::densify(r, true, 0.5 * self.h).into_iter().map(|p| self.to_uv(p)).collect();
                // The densified edges are nearly straight in (u, v): fewer segments keep the
                // routing as fast as in the plain fill.
                kasnak_geom::simplify_ring(&uv, WARP_SIMPLIFY)
            })
            .collect();
        kasnak_geom::polygons_from_rings(&rings)
    }
}

/// Least squares over edge terms `w_e (f_p − f_q − r_e)²` (plus a vanishing pull towards
/// `anchor` that keeps the system definite; the free constant comes from `x0`):
/// preconditioned conjugate gradients from `x0` until the residual drops below `tol`
/// (relative) or after `max_iter` iterations.
fn solve_edges(
    n: usize,
    edges: &[(u32, u32, f64, f64, f64)],
    r_of: impl Fn(&(u32, u32, f64, f64, f64)) -> f64,
    anchor: &[f64],
    x0: &[f64],
    tol: f64,
    max_iter: usize,
) -> Option<Vec<f64>> {
    const LAMBDA: f64 = 1e-10;
    let mut diag = vec![LAMBDA; n];
    let mut rhs: Vec<f64> = anchor.iter().map(|v| LAMBDA * v).collect();
    for e in edges {
        let (p, q) = (e.0 as usize, e.1 as usize);
        diag[p] += e.4;
        diag[q] += e.4;
        let r = e.4 * r_of(e);
        rhs[p] += r;
        rhs[q] -= r;
    }
    let apply = |x: &[f64], y: &mut [f64]| {
        for (yi, (xi, _)) in y.iter_mut().zip(x.iter().zip(&diag)) {
            *yi = LAMBDA * xi;
        }
        for e in edges {
            let (p, q) = (e.0 as usize, e.1 as usize);
            let d = e.4 * (x[p] - x[q]);
            y[p] += d;
            y[q] -= d;
        }
    };
    let mut x = x0.to_vec();
    let mut ax = vec![0.0; n];
    apply(&x, &mut ax);
    let mut r: Vec<f64> = rhs.iter().zip(&ax).map(|(b, a)| b - a).collect();
    let bnorm = rhs.iter().map(|v| v * v).sum::<f64>().sqrt().max(1e-12);
    let mut z: Vec<f64> = r.iter().zip(&diag).map(|(r, d)| r / d).collect();
    let mut p = z.clone();
    let mut rz: f64 = r.iter().zip(&z).map(|(a, b)| a * b).sum();
    let mut ap = vec![0.0; n];
    for _ in 0..max_iter {
        let rn = r.iter().map(|v| v * v).sum::<f64>().sqrt();
        if rn <= tol * bnorm {
            break;
        }
        apply(&p, &mut ap);
        let pap: f64 = p.iter().zip(&ap).map(|(a, b)| a * b).sum();
        if pap.is_nan() || pap <= 0.0 {
            break;
        }
        let alpha = rz / pap;
        for i in 0..n {
            x[i] += alpha * p[i];
            r[i] -= alpha * ap[i];
        }
        for i in 0..n {
            z[i] = r[i] / diag[i];
        }
        let rz_new: f64 = r.iter().zip(&z).map(|(a, b)| a * b).sum();
        let beta = rz_new / rz.max(1e-300);
        rz = rz_new;
        for i in 0..n {
            p[i] = z[i] + beta * p[i];
        }
    }
    x.iter().all(|v| v.is_finite()).then_some(x)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    #[test]
    fn plan_to_cmds_and_reverse() {
        let mut plan = Plan::new();
        plan.push(Link::Jump, vec![p(0., 0.), p(1., 0.)]);
        plan.push(Link::Jump, vec![p(10., 0.), p(11., 0.)]);
        plan.push_stop();
        plan.push(Link::Stitch, vec![p(12., 0.)]);
        let cmds = plan.to_cmds(2.0);
        let kinds: Vec<CmdKind> = cmds.iter().map(|c| c.kind).collect();
        use CmdKind::*;
        assert_eq!(kinds, vec![Stitch, Stitch, Trim, Jump, Stitch, Stitch, Stop, Stitch]);
        let r = plan.reversed();
        assert_eq!(r.start(), Some(p(12., 0.)));
        assert_eq!(r.end(), Some(p(0., 0.)));
        let kinds: Vec<CmdKind> = r.to_cmds(2.0).iter().map(|c| c.kind).collect();
        assert_eq!(kinds, vec![Stitch, Stop, Stitch, Stitch, Trim, Jump, Stitch, Stitch]);
    }
}
