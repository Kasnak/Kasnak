//! Open (light, decorative) fills (FS-14) and the knockdown base (FS-16).
//!
//! Row patterns (`zigzag`, `comb`, `parallel`, `grid`, `coil`, `string`):
//! 1. Rows `spacing` apart at `angle_deg` on a global grid (like tatami rows), clipped to the
//!    shape; spans shorter than half a millimetre are dropped.
//! 2. Consecutive rows whose spans overlap one-to-one form monotone *cells*; each cell is sewn
//!    back and forth, the pattern drawn along every row between the row's two ends (which lie
//!    on the outline), so row-to-row connections run along the edge of the area.
//! 3. Cells are chosen greedily (cheapest connection from the current position, four entry
//!    corners each). A connection is a direct stitch when short, a straight stitch inside the
//!    shape up to three row spacings (not with `trapunto`), a walk along the outline (both
//!    ways tried), or a jump. With `trapunto` every connection follows the outline, so no
//!    travel crosses the open area and nothing shows through.
//!
//! Patterns along a row (local frame: x along the row, y across, row spacing `s`, stitch
//! length `L`; positions on global lattices so neighbouring rows and cells line up):
//! - `parallel`: run stitches of `L` (alternate rows offset by `L / 2`);
//! - `grid`: `parallel` at `angle` and then at `angle + 90°` (the knockdown base);
//! - `zigzag`: needle points alternate ±0.3 s across the row, `0.7 L` apart along it;
//! - `comb`: a run with teeth of 0.5 s every `L`, sewn out and back;
//! - `coil`: loops of radius 0.4 s advancing 0.8 s per loop, stitches of about 0.8 mm (6–12
//!   per loop);
//! - `string`: a wave of amplitude 0.3 s and wavelength `max(4 s, 3 L)`, random phase per row
//!   (seeded from the object id), stitches of at most `L` and an eighth wavelength.
//!
//! Points of wavy patterns that would fall outside the shape near a row end are pulled back
//! onto the row line.
//!
//! `concentric`: rings following the outline, the first half a spacing inside, then every
//! `spacing` (round offsets), sewn as loops depth-first: the next ring is one within 1.5
//! spacings, else the outermost unsewn ring nearest to the needle. A ring is reached by a
//! stitch inside the shape when it is within three spacings (1.5 with `trapunto`), else by a
//! jump, so only separate branches where the rings split can cost a jump.

use crate::common::{CORNER_DEG, DIRECT_GAP, Env, Link, Linker, MAX_POINTS, Plan, num};
use crate::rng::Rng;
use crate::shape::Geo;
use kasnak_core::fmath::KMath as _;
use kasnak_core::{Error, OpenFillParams, OpenPattern, Point, Result, Underlay};
use kasnak_geom::polygon::{all_rings, rotate_polygons};
use kasnak_geom::polyline::ring_start_near;
use kasnak_geom::{
    ArcPolyline, Frame, JoinStyle, PointGrid, Polygon, ScanRow, SegmentIndex, resample, scan_rows,
};

/// Salt of the open-fill random sequence (string phases).
const SALT: u64 = 0x4f50_454e_4649_4c4c;
/// Cost of a jump when choosing the next cell (mm-equivalent; a jump usually means a trim).
const JUMP_COST: f64 = 60.0;
/// Nearest cell entries evaluated per step.
const CANDIDATES: usize = 8;
/// Spans shorter than this are dropped (mm).
const MIN_SPAN: f64 = 0.5;

/// Open-fill generator entry point.
pub(crate) fn generate(
    geo: &Geo,
    p: &OpenFillParams,
    u: &Underlay,
    entry: Option<Point>,
    exit: Option<Point>,
    env: &Env,
    seed: u64,
) -> Result<Plan> {
    let spacing = num(p.spacing, 0.5, 50.0, 2.0);
    let length = env.stitch_len(p.stitch_length, 3.0);
    let angle = num(p.angle_deg, -1e6, 1e6, 45.0).to_radians();
    // SP-02: the lace lattice never travels across the open area (no floats).
    let trapunto = p.trapunto || p.pattern == OpenPattern::Lattice;
    let spec = Spec { pattern: p.pattern, spacing, length, angle, trapunto, seed };
    crate::area::generate(geo, u, entry, exit, env, angle, |polys, start| open_fill(polys, &spec, start, env))
}

/// Resolved parameters.
#[derive(Debug, Clone, Copy)]
struct Spec {
    pattern: OpenPattern,
    spacing: f64,
    length: f64,
    angle: f64,
    trapunto: bool,
    seed: u64,
}

fn open_fill(polys: &[Polygon], spec: &Spec, start: Option<Point>, env: &Env) -> Result<Plan> {
    let area = kasnak_geom::polygon::area(polys);
    let per_mm = match spec.pattern {
        OpenPattern::Coil => 2.0 / 0.6,
        OpenPattern::Zigzag | OpenPattern::Comb => 3.0 / spec.length,
        OpenPattern::Grid => 2.0 / spec.length,
        OpenPattern::Lattice => 4.0 / spec.length,
        _ => 1.0 / spec.length,
    };
    if area / spec.spacing * per_mm > MAX_POINTS {
        return Err(Error::Invalid("open fill would need too many stitches".into()));
    }
    let router = Router::new(polys, spec, env);
    let mut sewer = Sewer { plan: Plan::new(), cur: start, router: &router };
    match spec.pattern {
        OpenPattern::Concentric => concentric(polys, spec, &mut sewer),
        OpenPattern::Lattice => {
            outline_anchor(polys, spec, &mut sewer);
            rows(polys, spec, spec.angle, OpenPattern::Lattice, &mut sewer, env);
            rows(
                polys,
                spec,
                spec.angle + std::f64::consts::FRAC_PI_2,
                OpenPattern::Lattice,
                &mut sewer,
                env,
            );
        }
        OpenPattern::Grid => {
            rows(polys, spec, spec.angle, OpenPattern::Parallel, &mut sewer, env);
            rows(
                polys,
                spec,
                spec.angle + std::f64::consts::FRAC_PI_2,
                OpenPattern::Parallel,
                &mut sewer,
                env,
            );
        }
        pattern => rows(polys, spec, spec.angle, pattern, &mut sewer, env),
    }
    Ok(sewer.plan)
}

/// Connections inside the shape.
struct Router {
    linker: Linker,
    index: SegmentIndex,
    rings: Vec<ArcPolyline>,
    /// Segment of `index` → (ring, segment in ring).
    owner: Vec<(usize, usize)>,
    spacing: f64,
    trapunto: bool,
    travel_len: f64,
}

impl Router {
    fn new(polys: &[Polygon], spec: &Spec, env: &Env) -> Router {
        let rings: Vec<&[Point]> = all_rings(polys).into_iter().filter(|r| r.len() >= 2).collect();
        let owner = rings.iter().enumerate().flat_map(|(ri, r)| (0..r.len()).map(move |i| (ri, i))).collect();
        Router {
            linker: Linker::new(polys),
            index: SegmentIndex::from_rings(&rings),
            rings: rings.iter().map(|r| ArcPolyline::new(r, true)).collect(),
            owner,
            spacing: spec.spacing,
            trapunto: spec.trapunto,
            travel_len: env.travel_len(),
        }
    }

    /// Walk along the outline from near `a` to near `b` (the shorter way round the ring both
    /// are nearest to); ends at `b`.
    fn walk(&self, a: Point, b: Point) -> Option<(Vec<Point>, f64)> {
        let proj = |p: Point| -> Option<(usize, f64, Point)> {
            let (q, _, seg) = self.index.nearest(p, f64::INFINITY)?;
            let (r, i) = *self.owner.get(seg)?;
            let ring = &self.rings[r];
            Some((r, ring.cumulative()[i] + ring.points()[i].dist(q), q))
        };
        let (ra, sa, qa) = proj(a)?;
        let (rb, sb, qb) = proj(b)?;
        if ra != rb {
            return None;
        }
        let ring = &self.rings[ra];
        let l = ring.length();
        let fwd = (sb - sa).rem_euclid(l);
        let mut path = if fwd <= l - fwd {
            ring.sub_path(sa, sb)
        } else {
            let mut v = ring.sub_path(sb, sa);
            v.reverse();
            v
        };
        if path.first().is_none_or(|f| f.dist(qa) > 1e-9) {
            path.insert(0, qa);
        }
        path.push(b);
        let len = a.dist(qa) + fwd.min(l - fwd) + qb.dist(b);
        Some((path, len))
    }

    /// Connection from `a` to `b`: the stitches after `a` (ending at `b`) and the cost, or
    /// `None` for a jump.
    fn connect(&self, a: Point, b: Point) -> (Option<Vec<Point>>, f64) {
        let d = a.dist(b);
        if d <= DIRECT_GAP {
            return (Some(vec![b]), d);
        }
        if !self.trapunto && d <= 3.0 * self.spacing && self.linker.inside(a, b) {
            return (Some(self.travel(a, &[b])), d);
        }
        let jump = JUMP_COST + 3.0 * d;
        match self.walk(a, b) {
            Some((path, len)) if len < jump => (Some(self.travel(a, &path)), len),
            _ => (None, jump),
        }
    }

    /// Resample a travel path (from `a`) into stitches; excludes `a`.
    fn travel(&self, a: Point, path: &[Point]) -> Vec<Point> {
        let mut pts = Vec::with_capacity(path.len() + 1);
        pts.push(a);
        pts.extend_from_slice(path);
        resample(&pts, false, self.travel_len, CORNER_DEG).into_iter().skip(1).collect()
    }
}

/// Accumulates the plan.
struct Sewer<'a> {
    plan: Plan,
    cur: Option<Point>,
    router: &'a Router,
}

impl Sewer<'_> {
    /// Append needle points reached from the current position by `route` (`None` = jump).
    fn push(&mut self, route: Option<Vec<Point>>, pts: Vec<Point>) {
        let Some(&last) = pts.last() else { return };
        match route {
            Some(mut r) if self.cur.is_some() && !self.plan.is_empty() => {
                if r.last().is_some_and(|l| l.dist(pts[0]) < 1e-9) {
                    r.pop();
                }
                r.extend(pts);
                self.plan.push(Link::Stitch, r);
            }
            _ => self.plan.push(Link::Jump, pts),
        }
        self.cur = Some(last);
    }
}

/// One row span (local frame).
#[derive(Debug, Clone, Copy)]
struct Span {
    k: i64,
    y: f64,
    x0: f64,
    x1: f64,
}

/// Group spans of consecutive rows into monotone cells (a span continues a cell when it
/// overlaps exactly one span of the previous row and that span overlaps only it).
fn cells_of(rows: &[ScanRow]) -> Vec<Vec<Span>> {
    let mut cells: Vec<Vec<Span>> = Vec::new();
    let mut prev: Vec<(Span, usize)> = Vec::new();
    let mut prev_k: Option<i64> = None;
    for row in rows {
        let cur: Vec<Span> = row
            .spans
            .iter()
            .filter(|s| s.1 - s.0 >= MIN_SPAN)
            .map(|&(x0, x1)| Span { k: row.index, y: row.y, x0, x1 })
            .collect();
        let consecutive = prev_k == Some(row.index - 1);
        let overlaps = |a: &Span, b: &Span| a.x0.max(b.x0) < a.x1.min(b.x1);
        let mut next = Vec::with_capacity(cur.len());
        for s in &cur {
            let mut cell = None;
            if consecutive {
                let up: Vec<&(Span, usize)> = prev.iter().filter(|(p, _)| overlaps(p, s)).collect();
                if up.len() == 1 && cur.iter().filter(|c| overlaps(&up[0].0, c)).count() == 1 {
                    cell = Some(up[0].1);
                }
            }
            let id = cell.unwrap_or_else(|| {
                cells.push(Vec::new());
                cells.len() - 1
            });
            cells[id].push(*s);
            next.push((*s, id));
        }
        prev = next;
        prev_k = if cur.is_empty() { None } else { Some(row.index) };
    }
    cells
}

/// Needle points of one row of a pattern (local frame), from one row end to the other.
fn row_points(
    span: &Span,
    l2r: bool,
    pattern: OpenPattern,
    spec: &Spec,
    phase: f64,
    env: &Env,
) -> Vec<Point> {
    let (s, l) = (spec.spacing, spec.length);
    let y = span.y;
    let (x0, x1) = (span.x0, span.x1);
    let gap = env.min_stitch.max(0.3);
    // Lattice positions m·d + off strictly inside (x0 + gap, x1 - gap).
    let lattice = |d: f64, off: f64| -> Vec<f64> {
        let (lo, hi) = (x0 + gap, x1 - gap);
        if hi <= lo || d <= 0.0 {
            return Vec::new();
        }
        let m0 = ((lo - off) / d).ceil() as i64;
        let m1 = ((hi - off) / d).floor() as i64;
        if m1 < m0 || m1 - m0 > 10_000_000 {
            return Vec::new();
        }
        (m0..=m1).map(|m| off + m as f64 * d).collect()
    };
    let mut pts: Vec<Point> = vec![Point::new(x0, y)];
    match pattern {
        OpenPattern::Zigzag => {
            let d = (0.7 * l).max(0.5);
            let a = 0.3 * s;
            for x in lattice(d, 0.0) {
                let m = (x / d).round() as i64;
                pts.push(Point::new(x, y + if m.rem_euclid(2) == 0 { -a } else { a }));
            }
        }
        OpenPattern::Comb => {
            let t = 0.5 * s;
            for x in lattice(l, 0.0) {
                pts.push(Point::new(x, y));
                pts.push(Point::new(x, y + t));
                pts.push(Point::new(x, y));
            }
        }
        OpenPattern::Coil => {
            let r = 0.4 * s;
            let w = 0.8 * s;
            let per_loop =
                ((std::f64::consts::TAU * r / env.min_stitch.max(0.8)).round() as usize).clamp(6, 12);
            // Loop centres advance on a global lattice; each loop: x = c + w·u + r·sin(2πu),
            // y = row - r·cos(2πu), u in 0..1.
            for c in lattice(w, 0.0) {
                if c + w + r > x1 - gap || c - r < x0 + gap {
                    continue;
                }
                for q in 0..per_loop {
                    let u = q as f64 / per_loop as f64;
                    let th = u * std::f64::consts::TAU;
                    pts.push(Point::new(c + w * u + r * th.k_sin(), y - r * th.k_cos()));
                }
            }
        }
        OpenPattern::String => {
            let lambda = (4.0 * s).max(3.0 * l);
            let a = 0.3 * s;
            let d = l.min(lambda / 8.0).max(0.3);
            for x in lattice(d, 0.0) {
                pts.push(Point::new(x, y + a * (std::f64::consts::TAU * x / lambda + phase).k_sin()));
            }
        }
        OpenPattern::Lattice => {
            // Out and back on the same holes. Steps of s / n (n odd) along the row put the
            // crossings with the perpendicular rows ((k + ½)·s) in the middle of a stitch, so
            // the threads lock around each other instead of being pierced.
            let mut n = ((s / l).ceil() as usize).clamp(1, 1_000_000);
            if n.is_multiple_of(2) {
                n += 1;
            }
            let inner = lattice(s / n as f64, 0.0);
            let (a, b) = if l2r { (x0, x1) } else { (x1, x0) };
            let mut out = vec![Point::new(a, y)];
            let fwd: Vec<Point> = inner.iter().map(|&x| Point::new(x, y)).collect();
            let (go, back): (Vec<Point>, Vec<Point>) = if l2r {
                (fwd.clone(), fwd.iter().rev().copied().collect())
            } else {
                (fwd.iter().rev().copied().collect(), fwd)
            };
            out.extend(go);
            out.push(Point::new(b, y));
            out.extend(back);
            out.push(Point::new(a, y));
            return out;
        }
        OpenPattern::Parallel | OpenPattern::Grid | OpenPattern::Concentric => {
            let off = if span.k.rem_euclid(2) == 0 { 0.0 } else { l / 2.0 };
            for x in lattice(l, off) {
                pts.push(Point::new(x, y));
            }
        }
    }
    pts.push(Point::new(x1, y));
    if !l2r {
        pts.reverse();
    }
    pts
}

/// Sew one row pattern over the polygons at `angle`.
fn rows(polys: &[Polygon], spec: &Spec, angle: f64, pattern: OpenPattern, sewer: &mut Sewer, env: &Env) {
    let frame = Frame::new(angle);
    let local = rotate_polygons(polys, -angle);
    let local_index = SegmentIndex::from_polygons(&local);
    let cells = cells_of(&scan_rows(&local, spec.spacing, 0.5));
    if cells.is_empty() {
        return;
    }
    let mut rng = Rng::new(spec.seed, SALT ^ angle.to_bits());
    let phases: std::collections::HashMap<i64, f64> = if pattern == OpenPattern::String {
        let mut ks: Vec<i64> = cells.iter().flat_map(|c| c.iter().map(|s| s.k)).collect();
        ks.sort_unstable();
        ks.dedup();
        ks.into_iter().map(|k| (k, rng.range(0.0, std::f64::consts::TAU))).collect()
    } else {
        Default::default()
    };
    let wavy =
        matches!(pattern, OpenPattern::Zigzag | OpenPattern::Coil | OpenPattern::String | OpenPattern::Comb);
    // Entry / exit of a cell variant (rows reversed?, first row left to right?), world frame.
    let ends = |c: &[Span], rev: bool, left: bool| -> (Point, Point) {
        let (first, last) = if rev { (c[c.len() - 1], c[0]) } else { (c[0], c[c.len() - 1]) };
        let last_l2r = if c.len() % 2 == 1 { left } else { !left };
        let en = Point::new(if left { first.x0 } else { first.x1 }, first.y);
        let ex = Point::new(if last_l2r { last.x1 } else { last.x0 }, last.y);
        (frame.to_world(en), frame.to_world(ex))
    };
    const VARIANTS: [(bool, bool); 4] = [(false, true), (false, false), (true, true), (true, false)];
    let mut grid: PointGrid<(u32, u8)> = PointGrid::new(
        cells
            .iter()
            .enumerate()
            .flat_map(|(ci, c)| {
                VARIANTS.iter().enumerate().map(move |(v, &(r, l))| (ends(c, r, l).0, (ci as u32, v as u8)))
            })
            .collect(),
    );
    let mut done = vec![false; cells.len()];
    for _ in 0..cells.len() {
        let cands: Vec<(u32, u8)> = match sewer.cur {
            Some(p) => {
                grid.nearest_k(p, CANDIDATES, |(c, _)| !done[c as usize]).into_iter().map(|x| x.2).collect()
            }
            None => {
                // Top-most row first.
                let c = (0..cells.len()).filter(|&c| !done[c]).min_by(|&a, &b| {
                    cells[a][0].k.cmp(&cells[b][0].k).then(cells[a][0].x0.total_cmp(&cells[b][0].x0))
                });
                c.map(|c| vec![(c as u32, 0)]).unwrap_or_default()
            }
        };
        let mut best: Option<(f64, usize, usize, Option<Vec<Point>>)> = None;
        for (c, v) in cands {
            let (rev, left) = VARIANTS[v as usize];
            let en = ends(&cells[c as usize], rev, left).0;
            let (route, cost) = match sewer.cur {
                Some(p) if !sewer.plan.is_empty() => sewer.router.connect(p, en),
                Some(p) => (None, p.dist(en)),
                None => (None, 0.0),
            };
            if best.as_ref().is_none_or(|b| cost < b.0) {
                best = Some((cost, c as usize, v as usize, route));
            }
        }
        let Some((_, c, v, route)) = best else { break };
        done[c] = true;
        for (w, &(r, l)) in VARIANTS.iter().enumerate() {
            grid.remove(ends(&cells[c], r, l).0, (c as u32, w as u8));
        }
        // The cell: rows back and forth, joined along the outline side.
        let (rev, left) = VARIANTS[v];
        let spans: Vec<Span> = if rev { cells[c].iter().rev().copied().collect() } else { cells[c].clone() };
        let mut pts: Vec<Point> = Vec::new();
        // The route into the cell goes with its first piece; pieces after a jump have none.
        let mut route = route;
        for (r, span) in spans.iter().enumerate() {
            // Lattice rows go out and back, so every row starts on the same side.
            let l2r = if r % 2 == 0 || pattern == OpenPattern::Lattice { left } else { !left };
            let phase = phases.get(&span.k).copied().unwrap_or(0.0);
            let mut row = row_points(span, l2r, pattern, spec, phase, env);
            if wavy {
                for q in row.iter_mut() {
                    let near_end = (q.x - span.x0).abs() < 3.0 * spec.spacing
                        || (span.x1 - q.x).abs() < 3.0 * spec.spacing;
                    if near_end && (q.y - span.y).abs() > 1e-9 && !local_index.point_inside(*q) {
                        q.y = span.y;
                    }
                }
            }
            let row: Vec<Point> = row.into_iter().map(|q| frame.to_world(q)).collect();
            if let (Some(&a), Some(&b)) = (pts.last(), row.first()) {
                // Row-to-row connection along the edge of the area.
                match sewer.router.connect(a, b) {
                    (Some(mut path), _) => {
                        if pattern == OpenPattern::Lattice {
                            // Lace: no stitch longer than a travel stitch, even along the edge.
                            path = split_long(a, &path, sewer.router.travel_len);
                        }
                        path.pop();
                        pts.extend(path);
                    }
                    (None, _) => sewer.push(route.take(), std::mem::take(&mut pts)),
                }
            }
            pts.extend(row);
        }
        sewer.push(route.take(), pts);
    }
}

/// `path` (from `a`, excluding it) with segments longer than `max` split evenly.
fn split_long(a: Point, path: &[Point], max: f64) -> Vec<Point> {
    let mut out = Vec::with_capacity(path.len());
    let mut prev = a;
    for &q in path {
        let k = (prev.dist(q) / max).ceil().clamp(1.0, 10_000.0) as usize;
        for j in 1..k {
            out.push(prev.lerp(q, j as f64 / k as f64));
        }
        out.push(q);
        prev = q;
    }
    out
}

/// Lattice anchor (SP-02): a run around every ring first, so the lattice rows end on stitched
/// outline; rings are joined along the outline (or by a jump to a separate ring).
fn outline_anchor(polys: &[Polygon], spec: &Spec, sewer: &mut Sewer) {
    let rings: Vec<&[Point]> = all_rings(polys).into_iter().filter(|r| r.len() >= 3).collect();
    let order = crate::common::order_rings(&rings, sewer.cur);
    for i in order {
        let ring = match sewer.cur {
            Some(p) => ring_start_near(rings[i], p),
            None => rings[i].to_vec(),
        };
        let mut pts = resample(&ring, true, spec.length.min(2.0), CORNER_DEG);
        if pts.is_empty() {
            continue;
        }
        pts.push(pts[0]);
        let route = match sewer.cur {
            Some(a) if !sewer.plan.is_empty() => sewer.router.connect(a, pts[0]).0,
            _ => None,
        };
        sewer.push(route, pts);
    }
}

/// Concentric rings following the outline.
fn concentric(polys: &[Polygon], spec: &Spec, sewer: &mut Sewer) {
    let s = spec.spacing;
    let mut rings: Vec<Vec<Point>> = Vec::new();
    let mut depth: Vec<usize> = Vec::new();
    for k in 0..100_000 {
        let d = (k as f64 + 0.5) * s;
        let level = kasnak_geom::offset_valid(polys, -d, JoinStyle::Round);
        if level.is_empty() {
            break;
        }
        for r in all_rings(&level).into_iter().filter(|r| r.len() >= 3) {
            rings.push(r.to_vec());
            depth.push(k);
        }
        if rings.iter().map(|r| r.len()).sum::<usize>() as f64 > MAX_POINTS {
            break;
        }
    }
    if rings.is_empty() {
        return;
    }
    let mut done = vec![false; rings.len()];
    let samples: Vec<(Point, u32)> = rings
        .iter()
        .enumerate()
        .flat_map(|(i, r)| {
            let step = (r.len() / 8).max(1);
            r.iter().step_by(step).map(move |p| (*p, i as u32))
        })
        .collect();
    let mut grid = PointGrid::new(samples.clone());
    for _ in 0..rings.len() {
        let next = match sewer.cur {
            Some(p) => {
                let near = grid.nearest_k(p, 1, |i| !done[i as usize]).first().map(|x| (x.0, x.2 as usize));
                match near {
                    Some((d, i)) if d <= 1.5 * s + 1e-9 => Some(i),
                    _ => {
                        // Back up: the outermost unsewn ring, nearest first.
                        let top = (0..rings.len()).filter(|&i| !done[i]).map(|i| depth[i]).min();
                        top.and_then(|t| {
                            grid.nearest_k(p, 1, |i| !done[i as usize] && depth[i as usize] == t)
                                .first()
                                .map(|x| x.2 as usize)
                        })
                    }
                }
            }
            None => (0..rings.len()).find(|&i| !done[i]),
        };
        let Some(i) = next else { break };
        done[i] = true;
        for (p, t) in samples.iter().filter(|(_, t)| *t as usize == i) {
            grid.remove(*p, *t);
        }
        let ring = match sewer.cur {
            Some(p) => ring_start_near(&rings[i], p),
            None => rings[i].clone(),
        };
        let mut pts = resample(&ring, true, spec.length, CORNER_DEG);
        if pts.is_empty() {
            continue;
        }
        pts.push(pts[0]);
        let reach = if spec.trapunto { 1.5 * s } else { 3.0 * s };
        let route = match sewer.cur {
            Some(a) if !sewer.plan.is_empty() => {
                let d = a.dist(pts[0]);
                (d <= DIRECT_GAP || (d <= reach && sewer.router.linker.inside(a, pts[0])))
                    .then(|| sewer.router.travel(a, &[pts[0]]))
            }
            _ => None,
        };
        sewer.push(route, pts);
    }
}
