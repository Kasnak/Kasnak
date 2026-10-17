//! Shared infrastructure: resolved settings, the intermediate stitch plan and helpers.

use crate::GenContext;
use kasnak_core::{CmdKind, Point, StitchCmd, UnderlayStrength};
use kasnak_geom::{Polygon, SegmentIndex};

/// Flattening tolerance for Bezier paths (mm), PLAN.md §5.4.
pub(crate) const FLATTEN_TOL: f64 = 0.02;
/// Corner threshold for resampling (degrees).
pub(crate) const CORNER_DEG: f64 = 30.0;
/// Stitch length of travel runs (mm), PLAN.md §6.2.
pub(crate) const TRAVEL_LEN: f64 = 3.0;
/// Gaps up to this length are sewn with a direct stitch instead of a jump (mm).
pub(crate) const DIRECT_GAP: f64 = 1.0;
/// Upper bound on generated needle points per object (protects memory/time).
pub(crate) const MAX_POINTS: f64 = 3_000_000.0;

/// Clamp a parameter into `[lo, hi]`; NaN / infinite values give `default`.
pub(crate) fn num(v: f64, lo: f64, hi: f64, default: f64) -> f64 {
    if v.is_finite() { v.clamp(lo, hi) } else { default }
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
        }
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

    /// Length used for travel runs.
    pub fn travel_len(&self) -> f64 {
        TRAVEL_LEN.clamp(self.min_stitch.max(0.3), self.max_stitch)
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
