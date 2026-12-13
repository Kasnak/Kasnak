//! # kasnak-measure
//!
//! Measures a machine stitch stream ([`StitchPattern`], as read by `kasnak-formats` from VP3,
//! DST, PES, JEF, EXP … or planned by the engine) the same way whichever program made it:
//! production totals, connectors and locks, stitch lengths, density peaks, visible travel,
//! satin piles and the home-machine sewing time of `docs/quality/reference-metrics.md` §1.
//! Given the Kasnak [`Design`] the stream was sewn from, it adds shape-aware numbers: needle
//! points outside the outlines and bare cloth inside filled shapes.
//!
//! Every definition and threshold is frozen in `docs/quality/benchmark-method.md`; change it
//! there first. Units: millimetres (mm), square millimetres (mm²), seconds (s). Positions are
//! the stream's (Y down); a design must be in the same coordinates (the engine's planned
//! stream is; for a machine file from another program align it first).
//!
//! API (keep it small and stable): [`measure`], [`cuts`], [`layer_histogram`] and
//! [`travel_runs`] (the detail behind the visible-travel total).

mod raster;
mod regions;
mod stream;
mod travel;

use kasnak_core::{Design, MachineProfile, ObjectId, ObjectStitches, Point, Rect, StitchPattern};
use serde::{Deserialize, Serialize};

/// Stitches shorter than this (mm) count as short (thread breaks, bird nests).
pub const SHORT_STITCH_MM: f64 = 0.4;
/// Stitches shorter than this (mm) are zero-length (same hole; a lock idiom), not short.
pub const ZERO_STITCH_MM: f64 = 0.05;
/// A plain stitch longer than this (mm) is a connector, not a sewn stitch.
pub const LONG_STITCH_MM: f64 = 12.0;
/// Needle points farther than this outside every outline (mm) count as outside
/// (pull compensation stays below it).
pub const OUTSIDE_TOLERANCE_MM: f64 = 0.5;
/// Running stitches shorter than this (mm) never count as travel (lock stitches are shorter).
pub const TRAVEL_MIN_STITCH_MM: f64 = 1.2;
/// Travel closer than this to an outline or a run path (mm) is that shape's own stitching.
pub const ON_SHAPE_MM: f64 = 0.35;
/// Half the width of a sewn thread (mm) for coverage.
pub const THREAD_RADIUS_MM: f64 = 0.2;
/// Cell size of the coverage rasters (mm).
pub const RASTER_MM: f64 = 0.1;
/// Cut threshold (mm) when neither the machine nor the design sets one (Kasnak's default).
pub const DEFAULT_TRIM_THRESHOLD_MM: f64 = 2.0;

/// Measurements of one stitch stream. Units: mm, mm², s.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct StitchMetrics {
    /// Needle penetrations (`Stitch` commands), locks and connector landings included.
    pub needle_drops: usize,
    /// Thread changes (`ColorChange` commands).
    pub colour_changes: usize,
    /// Machine stops without a thread change.
    pub stops: usize,
    /// Thread cuts (cut codes); cut commands with no move between them count once.
    pub trims: usize,
    /// Cuts right before a colour change, a stop or the end of the design.
    pub trims_at_block_end: usize,
    /// `Jump` commands (frame moves without a needle drop; split moves count each piece).
    pub jumps: usize,
    /// Connectors inside colour blocks (reference-metrics §1).
    pub connectors: Connectors,
    /// Lock stitches at connectors and cuts.
    pub locks: Locks,
    /// Running stitches between parts that no later stitching covers (mm). With a design:
    /// uncovered running stitches away from every outline and run path; without: uncovered
    /// running stitches between two patterned parts (satin / fill) of the same chain.
    pub visible_travel_mm: f64,
    /// Sewn stitches (consecutive needle drops without a move or cut between them), zero-length
    /// stitches left out.
    pub stitch_length: LengthStats,
    /// Stitches shorter than [`ZERO_STITCH_MM`].
    pub zero_length_stitches: usize,
    /// Stitches from [`ZERO_STITCH_MM`] to below [`SHORT_STITCH_MM`].
    pub short_stitches: usize,
    /// Plain stitches longer than [`LONG_STITCH_MM`] (also counted as connectors).
    pub long_stitches: usize,
    /// The machine's longest stitch (mm), when a machine profile was given.
    pub machine_max_stitch_mm: Option<f64>,
    /// Stitches longer than the machine's longest stitch, when a machine profile was given.
    pub over_machine_max: Option<usize>,
    /// Needle points per mm² on a 1 mm grid.
    pub density: Density,
    /// Satin columns sewn on top of each other.
    pub satin_pile: Pile,
    /// Satin same-rail spacing by column width (reference-metrics §2.1 bins).
    pub satin_spacing: Vec<SatinSpacing>,
    /// Fill (tatami) rows.
    pub fill: Fill,
    /// Home-machine time model of reference-metrics §1 (650 st/min, 0.2 s + 80 mm/s per jump,
    /// 6 s per cut, 45 s per colour change, 30 s per stop).
    pub sewing_time_s: f64,
    /// The same, counting every locked connector without a cut code as a cut (+6 s each).
    pub sewing_time_locked_moves_cut_s: f64,
    /// Bounding box of the needle drops.
    pub bounds: Rect,
    pub width_mm: f64,
    pub height_mm: f64,
    /// Shape-aware numbers (only when a design was given).
    pub shape: Option<ShapeMetrics>,
}

/// Connectors inside colour blocks: every move from one part to the next that leaves the
/// sewn path (a cut, a jump, or a plain stitch over [`LONG_STITCH_MM`]).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Connectors {
    pub total: usize,
    /// Cut code, then the move to the next part.
    pub cut_move: usize,
    /// No cut code; locked on both sides (a long move the machine or operator cuts).
    pub locked_move: usize,
    /// No cut code and not locked on both sides: thread left lying on the fabric.
    pub uncut_jump: usize,
    /// Length range (mm, straight from the last needle drop to the next) per kind.
    pub cut_move_mm: Range,
    pub locked_move_mm: Range,
    pub uncut_jump_mm: Range,
}

/// `min`..`max` (both 0 when empty).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Range {
    pub min: f64,
    pub max: f64,
}

/// Lock stitches.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Locks {
    /// Connectors with a tie-off before and a tie-in after.
    pub connectors_locked: usize,
    /// Connectors without a tie-off before them.
    pub missing_tie_off: usize,
    /// Connectors without a tie-in after them.
    pub missing_tie_in: usize,
    /// Cuts with a tie-off before them (and a tie-in after them when the thread goes on in
    /// the same colour block).
    pub trims_locked: usize,
    pub trims_unlocked: usize,
}

/// Stitch-length distribution (mm).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct LengthStats {
    pub count: usize,
    pub min: f64,
    pub p10: f64,
    pub p50: f64,
    pub p90: f64,
    pub max: f64,
}

/// Density peaks: needle points counted in 1 × 1 mm cells.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Density {
    /// Most needle points in one cell (per mm²).
    pub max_per_mm2: u32,
    /// Area of cells with more than 2.5 needle points per mm² (mm²).
    pub area_over_2_5_mm2: f64,
    /// Area of cells with more than 4 needle points per mm² (mm²).
    pub area_over_4_mm2: f64,
}

/// Satin piles: dense satin passes covering the same cloth.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Pile {
    /// Satin passes found (runs of ≥ 4 alternating legs, same-rail step ≤ 0.8 mm).
    pub satin_passes: usize,
    /// Most satin passes over one spot.
    pub max_depth: u32,
    /// Area covered by 3 or more satin passes (mm²).
    pub area_3_deep_mm2: f64,
}

/// Satin stitches of one width bin: stitch length (needle to needle, split pieces joined) in
/// `width_from_mm`..=`width_to_mm`, and the median step between needle points on the same rail.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SatinSpacing {
    pub width_from_mm: f64,
    pub width_to_mm: f64,
    pub stitches: usize,
    pub spacing_p50: f64,
}

/// Fill rows: patterned stitches that are not satin legs.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Fill {
    pub stitches: usize,
    /// Median distance to the nearest parallel row (adjacent rows, mm).
    pub row_spacing_p50: f64,
    pub stitch_length_p50: f64,
}

/// Shape-aware numbers (a design was given).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ShapeMetrics {
    /// Separate pieces of the design's shapes (connected areas and run paths): a design with
    /// `pieces` parts needs at least `pieces - 1` cuts or visible connections.
    pub pieces: usize,
    /// Needle points more than [`OUTSIDE_TOLERANCE_MM`] outside every object's outline.
    pub outside_points: usize,
    /// Farthest needle point outside the outlines (mm; searched up to 10 mm).
    pub outside_max_mm: f64,
    /// Area of the filled shapes (fill, satin) (mm²).
    pub filled_area_mm2: f64,
    /// Cloth no thread covers inside the filled shapes, 0.2 mm in from their edges (mm²).
    pub bare_cloth_mm2: f64,
}

/// Thread layers (benchmark-method §2.6a): how much of the sewn area lies under how many layers
/// of thread, from a layer grid such as `kasnak_engine::density_of` gives (the CV-23 map).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Layers {
    /// Cell size of the grid (mm).
    pub cell_mm: f64,
    /// Area under at least one layer (mm²).
    pub sewn_mm2: f64,
    /// Area under exactly 1, 2, … 7 layers, then 8 or more (mm², 8 entries).
    pub area_mm2: Vec<f64>,
    /// Layers that 95 % / 99 % of the sewn area stays at or under, and the most on one cell.
    pub p95: u8,
    pub p99: u8,
    pub max: u8,
}

impl Layers {
    /// Area under at least `k` layers (mm²).
    pub fn area_at_least(&self, k: usize) -> f64 {
        self.area_mm2.iter().skip(k.max(1) - 1).sum()
    }
}

/// Histogram of a thread-layer grid: `layers` holds one value per cell of `cell` mm.
pub fn layer_histogram(layers: &[u8], cell: f64) -> Layers {
    let mut count = [0usize; 256];
    for &l in layers {
        count[l as usize] += 1;
    }
    let sewn: usize = count[1..].iter().sum();
    let cell_area = cell * cell;
    let mut area_mm2: Vec<f64> = count[1..8].iter().map(|&n| n as f64 * cell_area).collect();
    area_mm2.push(count[8..].iter().sum::<usize>() as f64 * cell_area);
    // Nearest rank over the sewn cells.
    let rank = |q: f64| -> u8 {
        let need = (q * sewn as f64).ceil() as usize;
        let mut seen = 0;
        for (l, &n) in count.iter().enumerate().skip(1) {
            seen += n;
            if seen >= need.max(1) {
                return l as u8;
            }
        }
        0
    };
    Layers {
        cell_mm: cell,
        sewn_mm2: sewn as f64 * cell_area,
        area_mm2,
        p95: rank(0.95),
        p99: rank(0.99),
        max: (1..256).rev().find(|&l| count[l] > 0).unwrap_or(0) as u8,
    }
}

/// One thread cut.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CutInfo {
    /// Index of the cut command in `StitchPattern::commands`.
    pub at: usize,
    /// Position of the cut (mm).
    pub x: f64,
    pub y: f64,
    pub reason: CutReason,
    /// Straight distance from the last needle drop before the cut to the next one (mm; 0 when
    /// the block ends).
    pub gap_mm: f64,
    /// A tie-off before it (and a tie-in after it when the block goes on).
    pub locked: bool,
}

/// Best-effort reason for a cut.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CutReason {
    /// The block ends with a colour change or a stop.
    ColourChange,
    /// The design ends.
    End,
    /// The object asks for it (connector "trim" or a trim pin).
    ForcedByObject,
    /// Between two letters of the same lettering object.
    BetweenLetters,
    /// The gap to the next part is at least the cut threshold.
    Gap,
    /// The gap is shorter than the cut threshold (could have been travelled).
    ShortGap,
}

/// One run of visible travel (the design-aware rule of [`StitchMetrics::visible_travel_mm`]:
/// consecutive visible travel stitches; the runs' lengths add up to that total).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TravelRun {
    /// Needle drops (indices among all needle drops of the stream) where it starts and ends.
    pub first_drop: usize,
    pub last_drop: usize,
    pub start: Point,
    pub end: Point,
    pub length_mm: f64,
    /// The object it leaves and the one it goes to (the same object for travel inside one).
    pub from_object: Option<ObjectId>,
    pub to_object: Option<ObjectId>,
    pub stage: TravelStage,
    /// Planner-made runs: length of the whole connection between the two objects' own needle
    /// points (lock stitches included) and the straight distance between its ends (mm).
    pub connection_mm: Option<f64>,
    pub connection_gap_mm: Option<f64>,
}

/// The step that laid a travel run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TravelStage {
    /// Stitches of a fill object itself: the fill's router travelling between its sections.
    FillRouter,
    /// Stitches of another object itself (satin, run, …).
    ObjectStitches,
    /// Planner-made, between two parts of one object (a jump or cut inside it sewn as travel).
    InsideObject,
    /// Planner-made, between two line-art objects (runs, satin lines) chained one after another.
    LineChain,
    /// Planner-made, between two objects (a connector), lock stitches included.
    Connector,
    /// No object's stitches found next to it.
    Unknown,
}

/// Every run of visible travel of `pattern` against `design` (in the stream's coordinates),
/// attributed with `objects`: the generated stitches of the design's visible objects (any
/// order; empty = no attribution, stage [`TravelStage::Unknown`]).
pub fn travel_runs(pattern: &StitchPattern, design: &Design, objects: &[&ObjectStitches]) -> Vec<TravelRun> {
    let s = stream::parse(pattern);
    let regions = regions::Regions::build(design);
    let r = raster::analyse(&s, Some(&regions));
    travel::runs(&s, &r.travel_segs, design, objects)
}

/// The objects on both sides of a cut inside a colour block.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CutObjects {
    /// Index of the cut command in `StitchPattern::commands`.
    pub at: usize,
    pub from_object: Option<ObjectId>,
    pub to_object: Option<ObjectId>,
}

/// For every cut of `pattern` inside a colour block, the objects sewn before and after it
/// (`objects` as for [`travel_runs`]): one object on both sides is a cut inside it.
pub fn cut_objects(pattern: &StitchPattern, objects: &[&ObjectStitches]) -> Vec<CutObjects> {
    travel::cut_objects(&stream::parse(pattern), objects)
}

/// Measure `pattern`. `design` (in the stream's coordinates) enables the shape-aware numbers;
/// `machine` adds the stitches over its longest stitch.
pub fn measure(
    pattern: &StitchPattern,
    design: Option<&Design>,
    machine: Option<&MachineProfile>,
) -> StitchMetrics {
    let s = stream::parse(pattern);
    let regions = design.map(regions::Regions::build);
    let r = raster::analyse(&s, regions.as_ref());

    let mut m = StitchMetrics {
        needle_drops: s.drops.len(),
        colour_changes: s.colour_changes,
        stops: s.stops,
        trims: s.cuts.len(),
        trims_at_block_end: s.cuts.iter().filter(|c| c.after.is_none()).count(),
        jumps: s.jumps,
        long_stitches: s.long_stitches,
        sewing_time_s: s.time_s,
        visible_travel_mm: r.visible_travel_mm,
        density: r.density,
        satin_pile: r.pile,
        satin_spacing: r.satin_spacing,
        fill: r.fill,
        shape: r.shape,
        ..Default::default()
    };

    let c = &mut m.connectors;
    for k in &s.conns {
        c.total += 1;
        let (n, range) = match k.kind {
            stream::ConnKind::Cut => (&mut c.cut_move, &mut c.cut_move_mm),
            stream::ConnKind::Locked => (&mut c.locked_move, &mut c.locked_move_mm),
            stream::ConnKind::Uncut => (&mut c.uncut_jump, &mut c.uncut_jump_mm),
        };
        *range = if *n == 0 {
            Range { min: k.len, max: k.len }
        } else {
            Range { min: range.min.min(k.len), max: range.max.max(k.len) }
        };
        *n += 1;
        if k.tie_off && k.tie_in {
            m.locks.connectors_locked += 1;
        }
        m.locks.missing_tie_off += usize::from(!k.tie_off);
        m.locks.missing_tie_in += usize::from(!k.tie_in);
    }
    m.sewing_time_locked_moves_cut_s = m.sewing_time_s + 6.0 * m.connectors.locked_move as f64;
    for cut in &s.cuts {
        if s.cut_locked(cut) {
            m.locks.trims_locked += 1;
        } else {
            m.locks.trims_unlocked += 1;
        }
    }

    let mut lengths = Vec::new();
    for a in s.segs() {
        let d = s.drops[a].p.dist(s.drops[a + 1].p);
        if d < ZERO_STITCH_MM {
            m.zero_length_stitches += 1;
            continue;
        }
        if d < SHORT_STITCH_MM {
            m.short_stitches += 1;
        }
        lengths.push(d);
    }
    if let Some(mp) = machine {
        let max = mp.max_stitch;
        let long_conns = s.conns.iter().filter(|k| k.long_stitch && k.len > max).count();
        m.machine_max_stitch_mm = Some(max);
        m.over_machine_max = Some(lengths.iter().filter(|&&d| d > max + 1e-9).count() + long_conns);
    }
    lengths.sort_by(f64::total_cmp);
    if !lengths.is_empty() {
        let q = |f: f64| lengths[((lengths.len() - 1) as f64 * f).round() as usize];
        m.stitch_length = LengthStats {
            count: lengths.len(),
            min: lengths[0],
            p10: q(0.1),
            p50: q(0.5),
            p90: q(0.9),
            max: lengths[lengths.len() - 1],
        };
    }
    m.bounds = Rect::from_points(s.drops.iter().map(|d| d.p));
    if !m.bounds.is_empty() {
        m.width_mm = m.bounds.width();
        m.height_mm = m.bounds.height();
    }
    m
}

/// Every thread cut of `pattern` with a best-effort reason. `design` (in the stream's
/// coordinates) tells letters and objects apart; the cut threshold is the design's, else the
/// machine's, else [`DEFAULT_TRIM_THRESHOLD_MM`].
pub fn cuts(
    pattern: &StitchPattern,
    design: Option<&Design>,
    machine: Option<&MachineProfile>,
) -> Vec<CutInfo> {
    let s = stream::parse(pattern);
    let regions = design.map(regions::Regions::build);
    let threshold = design
        .and_then(|d| d.settings.trim_threshold)
        .or(machine.map(|m| m.trim_threshold))
        .unwrap_or(DEFAULT_TRIM_THRESHOLD_MM);
    s.cuts
        .iter()
        .map(|c| {
            let before = c.before.map(|i| s.drops[i].p);
            let gap = match (before, c.after) {
                (Some(b), Some(a)) => b.dist(s.drops[a].p),
                _ => 0.0,
            };
            let reason = match c.after {
                None if c.block_end == stream::BlockEnd::End => CutReason::End,
                None => CutReason::ColourChange,
                Some(a) => {
                    let by_shape =
                        regions.as_ref().and_then(|r| r.cut_reason(before.unwrap_or(c.at), s.drops[a].p));
                    by_shape.unwrap_or(if gap >= threshold { CutReason::Gap } else { CutReason::ShortGap })
                }
            };
            CutInfo { at: c.cmd, x: c.at.x, y: c.at.y, reason, gap_mm: gap, locked: s.cut_locked(c) }
        })
        .collect()
}

#[cfg(test)]
mod tests;
