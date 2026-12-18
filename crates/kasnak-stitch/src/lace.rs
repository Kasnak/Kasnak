//! Free-standing lace check (SP-02, D-60): finds stitching that will not hold together once
//! the water-soluble stabiliser is washed away.
//!
//! All stitches (not jumps) of the given objects are rasterised on a grid of `cell` mm (each
//! segment marks the cells it passes; a cell also records the stitch directions in 15° bins
//! and how many distinct stitches pass it).
//! - **Islands**: groups of stitched cells (8-connected) not connected to the largest group —
//!   they fall out of the lace.
//! - **One direction**: dense areas (≥ 2 stitches per cell) where every stitch within 1 mm runs
//!   within 30° of the same direction and nothing crosses them (a tatami or satin without a crossing
//!   underlay or lattice) — the parallel threads separate. Only areas at least three cells wide
//!   are reported (single run lines, beans and borders are fine).

use kasnak_core::fmath::KMath as _;
use kasnak_core::{CmdKind, ObjectStitches, Point, Rect};

/// What is wrong with a lace area.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaceIssueKind {
    /// Stitching not connected to the rest of the lace.
    Island,
    /// Dense parallel stitches with nothing crossing them.
    OneDirection,
}

/// One unsupported area found by [`lace_unsupported_areas`].
#[derive(Debug, Clone, PartialEq)]
pub struct LaceIssue {
    pub kind: LaceIssueKind,
    /// Bounds of the area (design mm).
    pub bounds: Rect,
    /// A stitched point inside the area (for a warning marker).
    pub at: Point,
    /// Covered area (mm², cells × cell²).
    pub area: f64,
}

/// Largest grid (cells); coarser cells are used beyond.
const MAX_CELLS: f64 = 4_000_000.0;

/// Areas of a free-standing lace design that will not hold together (when
/// `settings.lace`): islands not connected to the largest stitched part, and dense areas
/// stitched in one direction only. `cell` is the grid size in mm (0.5 recommended; clamped
/// to 0.2–5, coarser when the design is very large). Sorted by area, largest first.
pub fn lace_unsupported_areas(objects: &[&ObjectStitches], cell: f64) -> Vec<LaceIssue> {
    // Stitch segments.
    let mut segs: Vec<(Point, Point)> = Vec::new();
    let mut bounds = Rect::EMPTY;
    for o in objects {
        let mut last: Option<Point> = None;
        for c in &o.stitches {
            if !(c.x.is_finite() && c.y.is_finite()) {
                continue;
            }
            match c.kind {
                CmdKind::Stitch => {
                    let p = c.pos();
                    if let Some(l) = last
                        && l.dist(p) > 1e-9
                    {
                        segs.push((l, p));
                    }
                    bounds.include(p);
                    last = Some(p);
                }
                CmdKind::Jump => last = Some(c.pos()),
                _ => {}
            }
        }
        // Objects do not connect to each other through a jump between them.
    }
    if segs.is_empty() || bounds.is_empty() {
        return Vec::new();
    }
    let mut cell = if cell.is_finite() { cell.clamp(0.2, 5.0) } else { 0.5 };
    let b = bounds.inflate(cell);
    while (b.width() / cell) * (b.height() / cell) > MAX_CELLS {
        cell *= 1.5;
    }
    let nx = (b.width() / cell).ceil() as usize + 1;
    let ny = (b.height() / cell).ceil() as usize + 1;
    let mut count = vec![0u16; nx * ny];
    let mut dirs = vec![0u16; nx * ny];
    let mut stamp = vec![u32::MAX; nx * ny];
    for (si, (a, p)) in segs.iter().enumerate() {
        let d = *p - *a;
        let ang = d.y.k_atan2(d.x).rem_euclid(std::f64::consts::PI);
        let bin = ((ang / (std::f64::consts::PI / 12.0)) as u16).min(11);
        let len = d.length();
        let steps = ((len / (cell * 0.5)).ceil() as usize).clamp(1, 1_000_000);
        for k in 0..=steps {
            let q = a.lerp(*p, k as f64 / steps as f64);
            let ix = ((q.x - b.min.x) / cell) as usize;
            let iy = ((q.y - b.min.y) / cell) as usize;
            if ix >= nx || iy >= ny {
                continue;
            }
            let c = iy * nx + ix;
            if stamp[c] != si as u32 {
                stamp[c] = si as u32;
                count[c] = count[c].saturating_add(1);
                dirs[c] |= 1 << bin;
            }
        }
    }
    let covered: Vec<bool> = count.iter().map(|&n| n > 0).collect();
    let mut issues = Vec::new();
    // Islands: components of covered cells other than the largest.
    let comps = components(&covered, nx, ny);
    if comps.len() > 1 {
        let largest = (0..comps.len()).max_by_key(|&i| comps[i].len()).unwrap_or(0);
        for (i, comp) in comps.iter().enumerate() {
            if i != largest {
                issues.push(issue(LaceIssueKind::Island, comp, nx, cell, b.min));
            }
        }
    }
    // One direction: dense cells whose directions fit in two neighbouring 15° bins.
    let one_dir = |m: u16| -> bool {
        if m == 0 {
            return false;
        }
        (0..12).any(|k| {
            let allowed = (1u16 << k) | (1u16 << ((k + 1) % 12));
            m & !allowed == 0
        })
    };
    // Directions within 1 mm count as crossing (underlay rows and lattices are a few mm apart).
    let w = (1.0 / cell).ceil() as usize;
    let mut rowwise = vec![0u16; nx * ny];
    for y in 0..ny {
        for x in 0..nx {
            let (x0, x1) = (x.saturating_sub(w), (x + w).min(nx - 1));
            rowwise[y * nx + x] = (x0..=x1).fold(0, |m, xx| m | dirs[y * nx + xx]);
        }
    }
    let mut near = vec![0u16; nx * ny];
    for y in 0..ny {
        let (y0, y1) = (y.saturating_sub(w), (y + w).min(ny - 1));
        for x in 0..nx {
            near[y * nx + x] = (y0..=y1).fold(0, |m, yy| m | rowwise[yy * nx + x]);
        }
    }
    let flagged: Vec<bool> = (0..nx * ny).map(|c| count[c] >= 2 && one_dir(near[c])).collect();
    for comp in components(&flagged, nx, ny) {
        let core = comp
            .iter()
            .filter(|&&c| {
                let (x, y) = ((c % nx) as i64, (c / nx) as i64);
                (-1..=1).all(|dy| {
                    (-1..=1).all(|dx| {
                        let (xx, yy) = (x + dx, y + dy);
                        xx >= 0
                            && yy >= 0
                            && (xx as usize) < nx
                            && (yy as usize) < ny
                            && flagged[yy as usize * nx + xx as usize]
                    })
                })
            })
            .count();
        if core >= 4 {
            issues.push(issue(LaceIssueKind::OneDirection, &comp, nx, cell, b.min));
        }
    }
    issues.sort_by(|a, b| b.area.total_cmp(&a.area));
    issues
}

/// 8-connected components of the set cells.
fn components(set: &[bool], nx: usize, ny: usize) -> Vec<Vec<usize>> {
    let mut seen = vec![false; set.len()];
    let mut out = Vec::new();
    for start in 0..set.len() {
        if !set[start] || seen[start] {
            continue;
        }
        let mut comp = Vec::new();
        let mut stack = vec![start];
        seen[start] = true;
        while let Some(c) = stack.pop() {
            comp.push(c);
            let (x, y) = ((c % nx) as i64, (c / nx) as i64);
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let (xx, yy) = (x + dx, y + dy);
                    if xx < 0 || yy < 0 || xx as usize >= nx || yy as usize >= ny {
                        continue;
                    }
                    let n = yy as usize * nx + xx as usize;
                    if set[n] && !seen[n] {
                        seen[n] = true;
                        stack.push(n);
                    }
                }
            }
        }
        out.push(comp);
    }
    out
}

fn issue(kind: LaceIssueKind, comp: &[usize], nx: usize, cell: f64, origin: Point) -> LaceIssue {
    let mut r = Rect::EMPTY;
    for &c in comp {
        let (x, y) = ((c % nx) as f64, (c / nx) as f64);
        r.include(Point::new(origin.x + x * cell, origin.y + y * cell));
        r.include(Point::new(origin.x + (x + 1.0) * cell, origin.y + (y + 1.0) * cell));
    }
    let mid = comp[comp.len() / 2];
    let at =
        Point::new(origin.x + ((mid % nx) as f64 + 0.5) * cell, origin.y + ((mid / nx) as f64 + 0.5) * cell);
    LaceIssue { kind, bounds: r, at, area: comp.len() as f64 * cell * cell }
}
