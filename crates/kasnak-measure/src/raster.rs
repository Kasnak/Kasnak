//! Spatial measures: density grid, coverage raster (travel, bare cloth), satin piles and the
//! design's regions rasterised.

use crate::regions::{Regions, dist_seg};
use crate::stream::Stream;
use crate::{
    Density, Fill, ON_SHAPE_MM, OUTSIDE_TOLERANCE_MM, Pile, RASTER_MM, SatinSpacing, ShapeMetrics,
    THREAD_RADIUS_MM, TRAVEL_MIN_STITCH_MM,
};
use kasnak_core::{Point, Rect};
use std::collections::HashMap;

/// Rasters grow their cell beyond [`RASTER_MM`] to stay under this many cells.
const MAX_CELLS: usize = 16_000_000;
/// A segment is covered when this share of its length lies under later thread.
const COVER_SHARE: f64 = 0.5;
/// Parallel neighbours ("patterned" stitching: satin, fill): |cos| at least this …
const PARALLEL_COS: f64 = 0.85;
/// … at this perpendicular offset (mm) …
const PARALLEL_OFFSET_MM: (f64, f64) = (0.08, 0.9);
/// … overlapping by this share of the shorter stitch.
const PARALLEL_OVERLAP: f64 = 0.3;
/// Satin legs: consecutive stitches at least this long (mm) …
const SATIN_MIN_LEG_MM: f64 = 0.5;
/// … turning back (cos at most this) …
const SATIN_ANTI_COS: f64 = -0.8;
/// … with lengths within this ratio; a pass needs this many legs …
const SATIN_LEG_RATIO: f64 = 2.0;
const SATIN_MIN_LEGS: usize = 4;
/// … and a median same-rail step from `SATIN_MIN_STEP_MM` to this (mm; zig-zag underlay is more
/// open).
const SATIN_MAX_STEP_MM: f64 = 0.8;
const SATIN_MIN_STEP_MM: f64 = 0.1;
/// Fill rows: consecutive stitches turning less than this (cos) are one row …
const ROW_COS: f64 = 0.99;
/// … rows at most this many stitches apart in the stream are neighbours …
const ROW_TURN_STITCHES: usize = 3;
/// … and adjacent fill rows are at most this far apart (mm; underlay rows are wider).
const ROW_MAX_SPACING_MM: f64 = 1.0;
/// Satin width bins (mm) of reference-metrics §2.1.
const SATIN_BINS: [(f64, f64); 9] = [
    (0.0, 1.0),
    (1.0, 2.0),
    (2.0, 3.0),
    (3.0, 4.0),
    (4.0, 5.0),
    (5.0, 6.0),
    (6.0, 8.0),
    (8.0, 10.0),
    (10.0, 100.0),
];
/// Run paths count as this wide (radius, mm) when counting separate pieces.
const RUN_PIECE_RADIUS_MM: f64 = 0.15;
/// Bare cloth is counted this far (mm) inside filled shapes.
const EDGE_INSET_MM: f64 = 0.2;

pub(crate) struct Analysis {
    pub density: Density,
    pub pile: Pile,
    pub visible_travel_mm: f64,
    /// First needle drop `a` of every visible travel stitch `a → a + 1` (design-aware rule only).
    pub travel_segs: Vec<usize>,
    pub shape: Option<ShapeMetrics>,
    pub satin_spacing: Vec<SatinSpacing>,
    pub fill: Fill,
}

struct Grid {
    x0: f64,
    y0: f64,
    cell: f64,
    w: usize,
    h: usize,
}

impl Grid {
    fn new(b: Rect) -> Grid {
        let b = if b.is_empty() { Rect::from_xywh(0.0, 0.0, 1.0, 1.0) } else { b.inflate(1.0) };
        let mut cell = RASTER_MM;
        while (b.width() / cell).ceil() * (b.height() / cell).ceil() > MAX_CELLS as f64 {
            cell *= 1.5;
        }
        Grid {
            x0: b.min.x,
            y0: b.min.y,
            cell,
            w: (b.width() / cell).ceil() as usize + 1,
            h: (b.height() / cell).ceil() as usize + 1,
        }
    }

    fn len(&self) -> usize {
        self.w * self.h
    }

    fn area(&self, cells: usize) -> f64 {
        cells as f64 * self.cell * self.cell
    }

    fn at(&self, p: Point) -> Option<usize> {
        let x = ((p.x - self.x0) / self.cell).floor();
        let y = ((p.y - self.y0) / self.cell).floor();
        (x >= 0.0 && y >= 0.0 && (x as usize) < self.w && (y as usize) < self.h)
            .then(|| y as usize * self.w + x as usize)
    }

    /// Cell range whose centres may lie in `[lo, hi]` along one axis.
    fn span(&self, lo: f64, hi: f64, origin: f64, n: usize) -> std::ops::Range<usize> {
        let a = ((lo - origin) / self.cell - 0.5).ceil().max(0.0) as usize;
        let b = (((hi - origin) / self.cell - 0.5).floor() + 1.0).clamp(0.0, n as f64) as usize;
        a.min(b)..b
    }

    fn centre(&self, ix: usize, iy: usize) -> Point {
        Point::new(self.x0 + (ix as f64 + 0.5) * self.cell, self.y0 + (iy as f64 + 0.5) * self.cell)
    }

    /// Cells whose centre is within `r` of segment `a`–`b`.
    fn capsule(&self, a: Point, b: Point, r: f64, f: impl FnMut(usize)) {
        self.stroke(a, b, r, [true, true], f);
    }

    /// Cells whose centre is within `r` of segment `a`–`b`; `caps` = round ends at a / b
    /// (without one the stroke ends flat there).
    fn stroke(&self, a: Point, b: Point, r: f64, caps: [bool; 2], mut f: impl FnMut(usize)) {
        let d = b - a;
        let l2 = d.dot(d);
        for iy in self.span(a.y.min(b.y) - r, a.y.max(b.y) + r, self.y0, self.h) {
            for ix in self.span(a.x.min(b.x) - r, a.x.max(b.x) + r, self.x0, self.w) {
                let c = self.centre(ix, iy);
                let t = if l2 > 0.0 { (c - a).dot(d) / l2 } else { 0.5 };
                if (t < 0.0 && !caps[0]) || (t > 1.0 && !caps[1]) {
                    continue;
                }
                if dist_seg(c, a, b) <= r {
                    f(iy * self.w + ix);
                }
            }
        }
    }

    /// Cells whose centre is inside `rings` (even-odd).
    fn polygon(&self, rings: &[Vec<Point>], mut f: impl FnMut(usize)) {
        let b = Rect::from_points(rings.iter().flatten().copied());
        if b.is_empty() {
            return;
        }
        let mut xs = Vec::new();
        for iy in self.span(b.min.y, b.max.y, self.y0, self.h) {
            let y = self.y0 + (iy as f64 + 0.5) * self.cell;
            xs.clear();
            for ring in rings {
                let n = ring.len();
                for i in 0..n {
                    let (p, q) = (ring[i], ring[(i + 1) % n]);
                    if (p.y > y) != (q.y > y) {
                        xs.push(p.x + (y - p.y) * (q.x - p.x) / (q.y - p.y));
                    }
                }
            }
            xs.sort_by(f64::total_cmp);
            for &[x0, x1] in xs.as_chunks::<2>().0 {
                for ix in self.span(x0, x1, self.x0, self.w) {
                    f(iy * self.w + ix);
                }
            }
        }
    }
}

/// Is stitch `t` = (a2, b2) parallel to `s` = (a1, b1) at a fill-row / satin-leg distance?
fn parallel(a1: Point, b1: Point, a2: Point, b2: Point) -> bool {
    let (d1, d2) = (b1 - a1, b2 - a2);
    let (l1, l2) = (d1.length(), d2.length());
    if l1 < 0.3 || l2 < 0.3 || (d1.dot(d2) / (l1 * l2)).abs() < PARALLEL_COS {
        return false;
    }
    let u = d1 * (1.0 / l1);
    let off = ((a2 + b2) * 0.5 - a1).cross(u).abs();
    let (pa, pb) = ((a2 - a1).dot(u), (b2 - a1).dot(u));
    let overlap = pa.max(pb).min(l1) - pa.min(pb).max(0.0);
    (PARALLEL_OFFSET_MM.0..=PARALLEL_OFFSET_MM.1).contains(&off) && overlap >= PARALLEL_OVERLAP * l1.min(l2)
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    if v.is_empty() { 0.0 } else { v[v.len() / 2] }
}

/// Satin legs turn back: consecutive stitches `a→b`, `b→c`.
fn anti(a: Point, b: Point, c: Point) -> bool {
    let (d1, d2) = (b - a, c - b);
    let (l1, l2) = (d1.length(), d2.length());
    l1 >= SATIN_MIN_LEG_MM
        && l2 >= SATIN_MIN_LEG_MM
        && l1.max(l2) <= SATIN_LEG_RATIO * l1.min(l2)
        && d1.dot(d2) / (l1 * l2) <= SATIN_ANTI_COS
}

/// Fill rows: maximal runs of consecutive collinear stitches; two rows sewn one after the
/// other (at most [`ROW_TURN_STITCHES`] stitches apart), in opposite directions and overlapping,
/// are adjacent tatami rows. Spacing = distance between their lines; stitch length = the rows'
/// interior stitches.
fn fill_rows(s: &Stream, segs: &[usize]) -> Fill {
    let p = |i: usize| s.drops[i].p;
    let straight = |a: usize| {
        let (d1, d2) = (p(a + 1) - p(a), p(a + 2) - p(a + 1));
        let (l1, l2) = (d1.length(), d2.length());
        l1 >= 0.3 && l2 >= 0.3 && d1.dot(d2) >= ROW_COS * l1 * l2
    };
    let mut rows: Vec<(usize, usize)> = Vec::new();
    let mut k = 0;
    while k < segs.len() {
        let start = k;
        while k + 1 < segs.len() && segs[k + 1] == segs[k] + 1 && straight(segs[k]) {
            k += 1;
        }
        if k > start {
            rows.push((segs[start], segs[k] + 1));
        }
        k += 1;
    }
    let (mut spacing, mut lengths, mut stitches) = (Vec::new(), Vec::new(), 0);
    for w in rows.windows(2) {
        let ((a0, a1), (b0, b1)) = (w[0], w[1]);
        if b0 > a1 + ROW_TURN_STITCHES || s.drops[a1].chain != s.drops[b0].chain {
            continue;
        }
        let (u, v) = (p(a1) - p(a0), p(b1) - p(b0));
        let (lu, lv) = (u.length(), v.length());
        if u.dot(v) > -ROW_COS * lu * lv {
            continue;
        }
        let u = u * (1.0 / lu);
        let off = ((p(b0) + p(b1)) * 0.5 - p(a0)).cross(u).abs();
        let (pa, pb) = ((p(b0) - p(a0)).dot(u), (p(b1) - p(a0)).dot(u));
        let overlap = pa.max(pb).min(lu) - pa.min(pb).max(0.0);
        if !(0.08..=ROW_MAX_SPACING_MM).contains(&off) || overlap < PARALLEL_OVERLAP * lu.min(lv) {
            continue;
        }
        spacing.push(off);
        stitches += a1 - a0;
        lengths.extend((a0 + 1..a1.saturating_sub(1)).map(|i| p(i).dist(p(i + 1))));
    }
    Fill { stitches, row_spacing_p50: median(spacing), stitch_length_p50: median(lengths) }
}

/// Connected groups of set cells (4-neighbourhood).
fn count_pieces(mask: &[bool], w: usize, h: usize) -> usize {
    let mut seen = vec![false; mask.len()];
    let mut pieces = 0;
    let mut stack = Vec::new();
    for start in 0..mask.len() {
        if !mask[start] || seen[start] {
            continue;
        }
        pieces += 1;
        seen[start] = true;
        stack.push(start);
        while let Some(c) = stack.pop() {
            let (x, y) = (c % w, c / w);
            let next = [
                (x > 0).then(|| c - 1),
                (x + 1 < w).then(|| c + 1),
                (y > 0).then(|| c - w),
                (y + 1 < h).then(|| c + w),
            ];
            for n in next.into_iter().flatten() {
                if mask[n] && !seen[n] {
                    seen[n] = true;
                    stack.push(n);
                }
            }
        }
    }
    pieces
}

pub(crate) fn analyse(s: &Stream, regions: Option<&Regions>) -> Analysis {
    let drops = &s.drops;
    let segs: Vec<usize> = s.segs().collect();
    let p = |i: usize| drops[i].p;

    // Density on a 1 mm grid.
    let mut cells: HashMap<(i64, i64), u32> = HashMap::new();
    for d in drops {
        *cells.entry((d.p.x.floor() as i64, d.p.y.floor() as i64)).or_default() += 1;
    }
    let density = Density {
        max_per_mm2: cells.values().copied().max().unwrap_or(0),
        area_over_2_5_mm2: cells.values().filter(|&&n| n as f64 > 2.5).count() as f64,
        area_over_4_mm2: cells.values().filter(|&&n| n > 4).count() as f64,
    };

    let mut bounds = Rect::from_points(drops.iter().map(|d| d.p));
    if let Some(r) = regions {
        bounds = bounds.union(&r.bounds);
    }
    let grid = Grid::new(bounds);

    // Patterned stitches: a parallel neighbour in the same chain.
    let mut buckets: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    let bucket = |q: Point| ((q.x / 4.0).floor() as i64, (q.y / 4.0).floor() as i64);
    for (k, &a) in segs.iter().enumerate() {
        buckets.entry(bucket((p(a) + p(a + 1)) * 0.5)).or_default().push(k);
    }
    let patterned: Vec<bool> = segs
        .iter()
        .map(|&a| {
            let (bx, by) = bucket((p(a) + p(a + 1)) * 0.5);
            (bx - 1..=bx + 1).flat_map(|x| (by - 1..=by + 1).map(move |y| (x, y))).any(|c| {
                buckets.get(&c).into_iter().flatten().any(|&t| {
                    let b = segs[t];
                    b != a && drops[b].chain == drops[a].chain && parallel(p(a), p(a + 1), p(b), p(b + 1))
                })
            })
        })
        .collect();

    // Travel candidates, then coverage by later stitching (stamped in reverse order).
    let candidate: Vec<bool> = segs
        .iter()
        .zip(&patterned)
        .map(|(&a, &pat)| !pat && p(a).dist(p(a + 1)) >= TRAVEL_MIN_STITCH_MM)
        .collect();
    let mut cover = vec![false; grid.len()];
    let mut covered_later = vec![false; segs.len()];
    for k in (0..segs.len()).rev() {
        let (a, b) = (p(segs[k]), p(segs[k] + 1));
        if candidate[k] {
            let n = (a.dist(b) / 0.2).ceil().max(1.0) as usize;
            let hits = (0..=n)
                .filter(|&i| grid.at(a.lerp(b, i as f64 / n as f64)).is_some_and(|c| cover[c]))
                .count();
            covered_later[k] = hits as f64 >= COVER_SHARE * (n + 1) as f64;
        }
        grid.capsule(a, b, THREAD_RADIUS_MM, |c| cover[c] = true);
    }
    let visible = |k: usize| candidate[k] && !covered_later[k];
    let mut travel_segs = Vec::new();
    let visible_travel_mm = match regions {
        Some(r) => {
            travel_segs = (0..segs.len())
                .filter(|&k| visible(k))
                .filter(|&k| r.boundary_distance((p(segs[k]) + p(segs[k] + 1)) * 0.5) > ON_SHAPE_MM)
                .map(|k| segs[k])
                .collect();
            travel_segs.iter().map(|&a| p(a).dist(p(a + 1))).sum::<f64>() + 0.0
        } // an empty sum is -0.0
        None => {
            // Uncovered runs with patterned stitching before and after them in the same chain.
            let mut total = 0.0;
            let mut k = 0;
            while k < segs.len() {
                if patterned[k] {
                    k += 1;
                    continue;
                }
                let start = k;
                while k < segs.len() && !patterned[k] && drops[segs[k]].chain == drops[segs[start]].chain {
                    k += 1;
                }
                let chain = drops[segs[start]].chain;
                let before =
                    (0..start).rev().take_while(|&j| drops[segs[j]].chain == chain).any(|j| patterned[j]);
                let after =
                    (k..segs.len()).take_while(|&j| drops[segs[j]].chain == chain).any(|j| patterned[j]);
                if before && after {
                    total += (start..k)
                        .filter(|&j| visible(j))
                        .map(|j| p(segs[j]).dist(p(segs[j] + 1)))
                        .sum::<f64>();
                }
            }
            total
        }
    };

    // Satin passes and piles.
    let is_leg: Vec<bool> = segs
        .iter()
        .map(|&a| {
            let same = |i: usize, j: usize| j < drops.len() && drops[i].chain == drops[j].chain;
            (same(a, a + 2) && anti(p(a), p(a + 1), p(a + 2)))
                || (a >= 1 && same(a - 1, a) && anti(p(a - 1), p(a), p(a + 1)))
        })
        .collect();
    let mut depth = vec![0u8; grid.len()];
    let mut last = vec![0u32; grid.len()];
    let mut passes = 0u32;
    let mut satin_steps: Vec<Vec<f64>> = vec![Vec::new(); SATIN_BINS.len()];
    let mut k = 0;
    while k < segs.len() {
        if !is_leg[k] {
            k += 1;
            continue;
        }
        let start = k;
        while k + 1 < segs.len() && is_leg[k + 1] && segs[k + 1] == segs[k] + 1 {
            k += 1;
        }
        k += 1;
        let (first, last_drop) = (segs[start], segs[k - 1] + 1);
        if k - start < SATIN_MIN_LEGS {
            continue;
        }
        let mut steps: Vec<f64> = (first..=last_drop.saturating_sub(2))
            .map(|i| {
                let two = p(i).dist(p(i + 2));
                if i + 4 <= last_drop { two.min(p(i).dist(p(i + 4))) } else { two }
            })
            .collect();
        steps.sort_by(f64::total_cmp);
        // A zero step is a back-and-forth in the same holes (bean stitch, locks), not satin.
        if steps.is_empty() || !(SATIN_MIN_STEP_MM..=SATIN_MAX_STEP_MM).contains(&steps[steps.len() / 2]) {
            continue;
        }
        passes += 1;
        // Satin stitches run between turning points (split pieces merged): width = stitch
        // length, spacing = same-rail step.
        let rail: Vec<Point> = (first..=last_drop)
            .filter(|&i| {
                i == first || i == last_drop || {
                    let (d1, d2) = (p(i) - p(i - 1), p(i + 1) - p(i));
                    d1.dot(d2) < -0.5 * d1.length() * d2.length()
                }
            })
            .map(p)
            .collect();
        for j in 0..rail.len().saturating_sub(2) {
            let w = rail[j].dist(rail[j + 1]);
            if let Some(bin) = SATIN_BINS.iter().position(|&(lo, hi)| w > lo && w <= hi) {
                satin_steps[bin].push(rail[j].dist(rail[j + 2]));
            }
        }
        for i in first..last_drop {
            grid.capsule(p(i), p(i + 1), THREAD_RADIUS_MM, |c| {
                if last[c] != passes {
                    last[c] = passes;
                    depth[c] = depth[c].saturating_add(1);
                }
            });
        }
    }
    let satin_spacing = SATIN_BINS
        .iter()
        .zip(satin_steps)
        .filter(|(_, v)| !v.is_empty())
        .map(|(&(lo, hi), v)| SatinSpacing {
            width_from_mm: lo,
            width_to_mm: hi,
            stitches: v.len(),
            spacing_p50: median(v),
        })
        .collect();
    let fill = fill_rows(s, &segs);
    let pile = Pile {
        satin_passes: passes as usize,
        max_depth: depth.iter().copied().max().unwrap_or(0) as u32,
        area_3_deep_mm2: grid.area(depth.iter().filter(|&&d| d >= 3).count()),
    };

    let shape = regions.map(|r| {
        let mut area = vec![false; grid.len()];
        let mut filled = vec![false; grid.len()];
        // Shapes as drawn (areas and run paths) for counting separate pieces.
        let mut drawn = vec![false; grid.len()];
        for reg in &r.list {
            if reg.radius == 0.0 {
                for l in &reg.lines {
                    let n = l.points.len();
                    let count = if l.closed && n > 2 { n } else { n.saturating_sub(1) };
                    for i in 0..count.max(usize::from(n == 1)) {
                        grid.capsule(l.points[i], l.points[(i + 1) % n], RUN_PIECE_RADIUS_MM, |c| {
                            drawn[c] = true
                        });
                    }
                }
            }
            let mut mark = |c: usize| {
                area[c] = true;
                if reg.filled {
                    filled[c] = true;
                }
            };
            if !reg.rings.is_empty() {
                grid.polygon(&reg.rings, &mut mark);
            }
            if reg.radius > 0.0 {
                for l in &reg.lines {
                    let pts = &l.points;
                    let n = pts.len();
                    let count = if l.closed && n > 2 { n } else { n.saturating_sub(1) };
                    // Satin centre lines end flat (round joins inside). A join near an end still
                    // reaches past it: leave out cells beyond an end that lie nearest that end.
                    let past = |q: Point, end: Point, next: Point| {
                        let d = q.dist(end);
                        (q - end).dot(next - end) < 0.0
                            && d <= reg.radius
                            && (0..count).all(|i| dist_seg(q, pts[i], pts[(i + 1) % n]) >= d - 1e-9)
                    };
                    let open = !l.closed && count > 0;
                    for i in 0..count {
                        let caps = [l.closed || i > 0, l.closed || i + 1 < count];
                        grid.stroke(pts[i], pts[(i + 1) % n], reg.radius, caps, |c| {
                            let q = grid.centre(c % grid.w, c / grid.w);
                            if !(open && (past(q, pts[0], pts[1]) || past(q, pts[n - 1], pts[n - 2]))) {
                                mark(c);
                            }
                        });
                    }
                }
            }
        }
        for (d, a) in drawn.iter_mut().zip(&area) {
            *d |= *a;
        }
        let pieces = count_pieces(&drawn, grid.w, grid.h);
        let mut outside_points = 0;
        let mut outside_max: f64 = 0.0;
        for d in drops {
            // Inside by the raster (±half a cell, far below the tolerance).
            if grid.at(d.p).is_some_and(|c| area[c]) {
                continue;
            }
            let o = r.outside_distance(d.p);
            outside_max = outside_max.max(o);
            if o > OUTSIDE_TOLERANCE_MM {
                outside_points += 1;
            }
        }
        // Bare cloth: filled cells, EDGE_INSET_MM inside, with no thread.
        let inset = (EDGE_INSET_MM / grid.cell).round() as isize;
        let (w, h) = (grid.w as isize, grid.h as isize);
        let mut bare = 0usize;
        for iy in 0..h {
            for ix in 0..w {
                let c = (iy * w + ix) as usize;
                if !filled[c] || cover[c] {
                    continue;
                }
                let interior = (-inset..=inset).all(|dy| {
                    (-inset..=inset).all(|dx| {
                        let (x, y) = (ix + dx, iy + dy);
                        dx * dx + dy * dy > inset * inset
                            || (x >= 0 && y >= 0 && x < w && y < h && filled[(y * w + x) as usize])
                    })
                });
                if interior {
                    bare += 1;
                }
            }
        }
        ShapeMetrics {
            pieces,
            outside_points,
            outside_max_mm: outside_max,
            filled_area_mm2: grid.area(filled.iter().filter(|&&f| f).count()),
            bare_cloth_mm2: grid.area(bare),
        }
    });

    Analysis { density, pile, visible_travel_mm, travel_segs, shape, satin_spacing, fill }
}
