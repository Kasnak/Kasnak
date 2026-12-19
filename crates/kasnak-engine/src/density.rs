//! Thread-layer density grid of the planned design (CV-23 density map, EF-20 savings).
//!
//! Every thread segment of the planned stream (two consecutive needle drops; jumps, trims and
//! colour changes break the thread) is treated as a strip [`THREAD_WIDTH`] mm wide. The strip
//! is sampled along its centre line (every half cell); each sample deposits its thread area (`piece length ×
//! width`) into the cells under a `width × width` box around it (split by overlap, so a thread
//! on a cell edge counts half in each cell). A cell's value is its deposited thread area divided
//! by the cell area, rounded: the **average number of thread layers** lying on the cell
//! (0 = bare fabric). With the D-33 default density (adjacent fill rows 0.2 mm apart) one fill
//! reads about 2, a fill with its underlay about 3; overlapping objects add up.
//!
//! Cost is linear in the thread length (about 10 ns per sample, two samples per cell length); the grid is at most
//! [`MAX_DENSITY_CELLS`] cells.

use crate::Engine;
use kasnak_core::{CmdKind, Point, Rect, Result, StitchCmd};
use serde::{Deserialize, Serialize};

/// Width of a thread strip on the fabric (mm).
pub const THREAD_WIDTH: f64 = 0.4;
/// Smallest and largest requested cell size (mm).
pub const DENSITY_CELL_RANGE: (f64, f64) = (0.5, 5.0);
/// The cell size grows until the grid has at most this many cells.
pub const MAX_DENSITY_CELLS: usize = 1_000_000;

/// Thread layers per cell over the whole design (CV-23).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct DensityGrid {
    /// Top-left corner of cell (0, 0) in design mm (a multiple of `cell`).
    pub origin: Point,
    /// Cell size (mm).
    pub cell: f64,
    pub cols: u32,
    pub rows: u32,
    /// Row-major (`rows × cols`): average number of thread layers on each cell, rounded,
    /// saturating at 255.
    pub layers: Vec<u8>,
}

impl DensityGrid {
    /// Layers at cell (`col`, `row`), 0 outside the grid.
    pub fn at(&self, col: u32, row: u32) -> u8 {
        if col < self.cols && row < self.rows {
            self.layers[row as usize * self.cols as usize + col as usize]
        } else {
            0
        }
    }

    /// Layers at the design point `p`, 0 outside the grid.
    pub fn at_point(&self, p: Point) -> u8 {
        if !(p.is_finite() && self.cell > 0.0) {
            return 0;
        }
        let c = ((p.x - self.origin.x) / self.cell).floor();
        let r = ((p.y - self.origin.y) / self.cell).floor();
        if c < 0.0 || r < 0.0 || c >= self.cols as f64 || r >= self.rows as f64 {
            return 0;
        }
        self.at(c as u32, r as u32)
    }
}

impl Engine {
    /// Thread-layer coverage of the planned design on a grid of `cell` mm (clamped to
    /// 0.5–5 mm, non-finite → 1 mm, enlarged so the grid stays under about a million cells).
    /// Jumps are not thread and are left out; lock stitches and travel runs count. An empty
    /// design gives an empty grid (`cols == rows == 0`).
    pub fn density_grid(&mut self, cell: f64) -> Result<DensityGrid> {
        let _maths = self.maths();
        let pattern = self.stitch_pattern()?;
        Ok(density_of(&pattern.commands, cell))
    }
}

/// The thread segments of a command stream: consecutive needle drops.
fn segments(cmds: &[StitchCmd]) -> impl Iterator<Item = (Point, Point)> + '_ {
    cmds.windows(2).filter_map(|w| {
        (w[0].kind == CmdKind::Stitch && w[1].kind == CmdKind::Stitch)
            .then(|| (w[0].pos(), w[1].pos()))
            .filter(|(a, b)| a.is_finite() && b.is_finite())
    })
}

/// Density grid of a command stream (see the module docs): the CV-23 map of [`Engine::density_grid`]
/// for any stream, such as a machine file read with `kasnak-formats` (`kasnak measure`).
pub fn density_of(cmds: &[StitchCmd], cell: f64) -> DensityGrid {
    let (lo, hi) = DENSITY_CELL_RANGE;
    let mut cell = if cell.is_finite() { cell.clamp(lo, hi) } else { 1.0 };
    let half = THREAD_WIDTH / 2.0;
    let bounds = Rect::from_points(
        cmds.iter().filter(|c| c.kind == CmdKind::Stitch && c.pos().is_finite()).map(|c| c.pos()),
    );
    if bounds.is_empty() || !bounds.min.is_finite() || !bounds.max.is_finite() {
        return DensityGrid { origin: Point::ZERO, cell, ..Default::default() };
    }
    let b = bounds.inflate(half);
    // Grid aligned to multiples of the cell size (a stable overlay while the design changes).
    let dims = |cell: f64| -> (Point, usize, usize) {
        let origin = Point::new((b.min.x / cell).floor() * cell, (b.min.y / cell).floor() * cell);
        let cols = (((b.max.x - origin.x) / cell).floor() as usize).saturating_add(1);
        let rows = (((b.max.y - origin.y) / cell).floor() as usize).saturating_add(1);
        (origin, cols, rows)
    };
    let area = b.width().max(cell) * b.height().max(cell);
    if area / (cell * cell) > MAX_DENSITY_CELLS as f64 {
        cell = (area / MAX_DENSITY_CELLS as f64).sqrt();
    }
    let (mut origin, mut cols, mut rows) = dims(cell);
    for _ in 0..64 {
        if cols.saturating_mul(rows) <= MAX_DENSITY_CELLS {
            break;
        }
        cell *= 1.05;
        (origin, cols, rows) = dims(cell);
    }
    if cols.saturating_mul(rows) > MAX_DENSITY_CELLS {
        // Absurd coordinates (beyond what any format can hold): give up on detail.
        return DensityGrid { origin: Point::ZERO, cell, ..Default::default() };
    }

    // One padding column and row, so the 2 × 2 cells of every box are always in the buffer.
    let stride = cols + 1;
    let mut acc = vec![0f32; stride * (rows + 1)];
    deposit(cmds, origin, cell, stride, &mut acc);
    let cell_area = (cell * cell) as f32;
    let mut layers = Vec::with_capacity(cols * rows);
    for row in acc.chunks_exact(stride).take(rows) {
        layers.extend(row[..cols].iter().map(|&a| (a / cell_area).round().clamp(0.0, 255.0) as u8));
    }
    DensityGrid { origin, cell, cols: cols as u32, rows: rows as u32, layers }
}

/// Add the thread area of every segment of `cmds` to `acc` (`stride` cells per row, one padding
/// column and row) on the grid of `origin` and `cell`.
fn deposit(cmds: &[StitchCmd], origin: Point, cell: f64, stride: usize, acc: &mut [f32]) {
    let half = THREAD_WIDTH / 2.0;
    // Sample spacing: half a cell (every sample deposits its exact thread area; the spacing only
    // decides how finely it is split between neighbouring cells).
    let step = cell / 2.0;
    let inv = 1.0 / cell;
    // Box half-size and the box size relative to the cell, in cell units.
    let (hw, wc) = (half * inv, THREAD_WIDTH * inv);
    for (a, q) in segments(cmds) {
        let len = a.dist(q);
        if len < 1e-9 {
            continue;
        }
        let n = (len / step).ceil().max(1.0) as usize;
        let piece = (len / n as f64 * THREAD_WIDTH) as f32; // thread area per sample (mm²)
        // Box corner of the first sample and the per-sample increment, in cell units.
        let (dx, dy) = ((q.x - a.x) * inv / n as f64, (q.y - a.y) * inv / n as f64);
        let (sx, sy) = ((a.x - origin.x) * inv + 0.5 * dx - hw, (a.y - origin.y) * inv + 0.5 * dy - hw);
        for k in 0..n {
            let (x0, y0) = (sx + k as f64 * dx, sy + k as f64 * dy);
            let (cx, cy) = (x0.floor().max(0.0), y0.floor().max(0.0));
            // Share of the box in the first column / row (the box is narrower than a cell).
            let fx = ((cx + 1.0 - x0) / wc).clamp(0.0, 1.0) as f32;
            let fy = ((cy + 1.0 - y0) / wc).clamp(0.0, 1.0) as f32;
            let i = cy as usize * stride + cx as usize;
            if i + stride + 1 < acc.len() {
                let (top, bottom) = (piece * fy, piece * (1.0 - fy));
                acc[i] += top * fx;
                acc[i + 1] += top * (1.0 - fx);
                acc[i + stride] += bottom * fx;
                acc[i + stride + 1] += bottom * (1.0 - fx);
            }
        }
    }
}

/// Unrounded thread layers of `cmds` on the cells of `grid` (row-major, `grid.cols` per row):
/// one object's share of the map (the auto-digitize layer cap).
pub(crate) fn layers_on(grid: &DensityGrid, cmds: &[StitchCmd]) -> Vec<f32> {
    let (cols, rows) = (grid.cols as usize, grid.rows as usize);
    let stride = cols + 1;
    let mut acc = vec![0f32; stride * (rows + 1)];
    deposit(cmds, grid.origin, grid.cell, stride, &mut acc);
    let cell_area = (grid.cell * grid.cell) as f32;
    acc.chunks_exact(stride)
        .take(rows)
        .flat_map(|row| row[..cols].iter().map(move |&a| a / cell_area))
        .collect()
}
