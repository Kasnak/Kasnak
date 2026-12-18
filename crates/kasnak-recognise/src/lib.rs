//! Stitches to objects (PLAN.md D-118).
//!
//! A machine file (DST, PES, VP3, …) holds only needle points. [`recognise`] reads the stitches
//! of one colour block and finds what they were digitized as, so the design can be resized,
//! recoloured and changed with correct density:
//!
//! | found | what it looks like in the needle points | becomes |
//! |---|---|---|
//! | satin column | stitches back and forth across a band, needle points on its two edges | rails, rungs where the stitch angle must be kept, spacing |
//! | fill | parallel straight rows of several stitches, back and forth, one cell after another | outline with holes, row angle, row spacing, stitch length |
//! | running line | stitches that go on along a line | the line and its stitch length |
//! | triple (bean) run | every stitch sewn forward, back and forward | the line, three times |
//! | underlay, travel | runs and open zig-zags or rows that stitching sewn later covers | left out: Kasnak sews its own |
//! | tie-ins, tie-offs, single connecting stitches | tiny back-and-forth or lone stitches | left out |
//!
//! Anything else stays as stitches ([`Found::Stitches`]): nothing is lost.
//!
//! How (our own method): split the block at jumps and trims; fold triple stitches; join stitches
//! that go on in a straight line into **passes**; a **span** is four or more long passes that go
//! back and forth side by side. A span whose rows are all parallel and several stitches long is
//! a fill cell; one whose stitches turn with the band is a satin column; parallel single stitches
//! join a fill next to them or else become a satin at that fixed angle. Spans sewn more openly
//! than [`OPEN_SPACING`] and the runs between spans are underlay or travel when stitching sewn
//! after them covers them, and are kept otherwise. Fill cells sewn one after another at the same
//! angle and spacing that touch become one fill. Pull compensation (Kasnak's default unless the
//! caller says otherwise) is taken off satin and row ends, so the objects sew where the file did.
//! Details and measured accuracy: `docs/engine/stitches-to-objects.md`.

mod shapes;
mod trace;

use kasnak_core::{CmdKind, Point, Rect, StitchCmd};
use kasnak_geom::{JoinStyle, Polygon};
use serde::{Deserialize, Serialize};
use shapes::{Cell, Satin};
use trace::{Node, axis_diff, median};

/// Spans sewn at a same-direction spacing wider than this are open: underlay, or kept (mm).
pub const OPEN_SPACING: f64 = 1.2;
/// Spans denser than this are no satin or fill but a line sewn back over itself (mm).
const MIN_SPACING: f64 = 0.2;
/// Runs and open spans this much covered by stitching sewn after them are underlay or travel.
const COVERED: f64 = 0.7;
/// Runs shorter than this are tie-ins, tie-offs or connections (mm) …
const TINY_RUN: f64 = 1.5;
/// … and so are runs of one stitch, and of two stitches shorter than this (mm).
const SHORT_RUN: f64 = 2.5;
/// Runs whose stitches are longer than this stay stitches (mm).
const LONGEST_RUN_STITCH: f64 = 7.0;
/// Fill cells join when their angles differ by at most this (degrees) …
const JOIN_DEG: f64 = 2.5;
/// … their spacings by at most this factor …
const JOIN_SPACING: f64 = 1.34;
/// … and they come within this many row gaps of each other.
const JOIN_GAPS: f64 = 1.5;
/// Samples along runs for the cover test (mm) …
const SAMPLE_STEP: f64 = 0.5;
/// … at most this many per piece (long lines are sampled more coarsely).
const MAX_SAMPLES: f64 = 2000.0;

/// What Kasnak adds when it sews the recognised objects, taken off what the needle points
/// measure so that the objects sew where the file did.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Options {
    /// Pull compensation per side of satin columns (mm).
    pub satin_pull: f64,
    /// Pull compensation at fill row ends (mm).
    pub fill_pull: f64,
    /// The fabric's spacing factor (Kasnak multiplies spacings by it).
    pub spacing_factor: f64,
}

impl Default for Options {
    fn default() -> Self {
        Options { satin_pull: 0.2, fill_pull: 0.2, spacing_factor: 1.0 }
    }
}

/// One thing found in the stitches, in sewing order. Coordinates are those of the stitches.
#[derive(Debug, Clone, PartialEq)]
pub enum Found {
    /// A satin column: rails in sewing direction, rungs pairing rail points where the stitch
    /// angle must be kept (always at least two when the column has room), same-rail spacing
    /// (PLAN D-33), and the angle when every stitch is parallel.
    Satin {
        rail_a: Vec<Point>,
        rail_b: Vec<Point>,
        rungs: Vec<[Point; 2]>,
        spacing: f64,
        angle_deg: Option<f64>,
    },
    /// A tatami fill: outline (with holes), row angle (degrees, 0 = horizontal, positive =
    /// clockwise on screen), same-direction row spacing and stitch length (mm).
    Fill { outline: Vec<Polygon>, angle_deg: f64, spacing: f64, stitch_length: f64 },
    /// A running line (`repeats` 3 = triple run).
    Run { path: Vec<Point>, closed: bool, length: f64, repeats: u8 },
    /// Stitches kept as they are (not recognised).
    Stitches { stitches: Vec<StitchCmd> },
}

/// What [`recognise`] found, in counts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Report {
    pub satins: usize,
    pub fills: usize,
    pub runs: usize,
    pub triple_runs: usize,
    /// Pieces kept as stitches.
    pub kept: usize,
    /// Needle drops read.
    pub stitches: usize,
    /// Needle drops of underlay, travel, tie-ins and connections left out (Kasnak sews its own).
    pub dropped: usize,
    /// Needle drops kept as stitches.
    pub kept_stitches: usize,
}

impl std::ops::AddAssign for Report {
    fn add_assign(&mut self, o: Report) {
        self.satins += o.satins;
        self.fills += o.fills;
        self.runs += o.runs;
        self.triple_runs += o.triple_runs;
        self.kept += o.kept;
        self.stitches += o.stitches;
        self.dropped += o.dropped;
        self.kept_stitches += o.kept_stitches;
    }
}

/// The result of [`recognise`].
#[derive(Debug, Clone, Default)]
pub struct Recognised {
    pub found: Vec<Found>,
    /// Per item of `found`: the file cuts the thread after it (before the next one).
    pub cut_after: Vec<bool>,
    pub report: Report,
}

/// What a piece of a sequence is.
enum Kind {
    Satin(Satin, f64),
    /// A fill cell, or (`parallel_only`) parallel single stitches: a fill cell when it joins
    /// one, else a satin at that angle.
    Cell {
        cell: Cell,
        satin: Option<Satin>,
        spacing: f64,
        gap: f64,
        axis: f64,
        multi: bool,
    },
    /// An open span: underlay when covered, else kept.
    Open,
    Run {
        path: Vec<Point>,
        length: f64,
        repeats: u8,
    },
    /// Tie-ins, tie-offs, connections.
    Tiny,
    /// Kept as stitches.
    Odd,
}

struct Piece {
    seq: usize,
    /// Command range `first..=last` (for kept stitches) and the needle drops it owns.
    first: usize,
    last: usize,
    drops: usize,
    /// Needle points along the piece (for the cover test of runs and open spans).
    line: Vec<Point>,
    kind: Kind,
}

impl Piece {
    /// The area a dense piece covers.
    fn area(&self) -> Option<&Polygon> {
        match &self.kind {
            Kind::Satin(s, _) => Some(&s.area),
            Kind::Cell { cell, .. } => Some(&cell.area),
            _ => None,
        }
    }
}

fn round(v: f64, step: f64) -> f64 {
    (v / step).round() * step
}

/// Undirected axis (radians) to Kasnak's angle in degrees, in (-90, 90].
fn degrees(axis: f64) -> f64 {
    let mut d = axis.to_degrees();
    while d > 90.0 {
        d -= 180.0;
    }
    while d <= -90.0 {
        d += 180.0;
    }
    round(d, 0.1)
}

/// Read one colour block's stitches (`Stitch`, `Jump` and `Trim` commands; others are ignored).
pub fn recognise(stitches: &[StitchCmd], opts: &Options) -> Recognised {
    let factor =
        if opts.spacing_factor.is_finite() && opts.spacing_factor > 0.0 { opts.spacing_factor } else { 1.0 };
    let mut pieces: Vec<Piece> = Vec::new();
    for (si, seq) in trace::sequences(stitches).iter().enumerate() {
        let nodes = trace::fold(seq);
        let passes = trace::passes(&nodes);
        let spans: Vec<trace::Span> = trace::spans(&nodes, &passes)
            .into_iter()
            .filter(|sp| trace::measure(&nodes, &passes, sp).spacing >= MIN_SPACING)
            .collect();
        let mut at = 0;
        for span in &spans {
            let (a, b) = span.nodes(&passes);
            if a > at {
                runs(&nodes, at, a, si, &mut pieces);
            }
            let m = trace::measure(&nodes, &passes, span);
            let kind = if m.spacing > OPEN_SPACING || m.gap <= 1e-6 {
                Kind::Open
            } else if m.parallel {
                match shapes::cell(&nodes, &passes, span, &m, opts.fill_pull) {
                    Some(cell) => Kind::Cell {
                        cell,
                        satin: shapes::satin(&nodes, &passes, span, opts.satin_pull),
                        spacing: m.spacing,
                        gap: m.gap,
                        axis: m.axis,
                        multi: m.multi,
                    },
                    None => Kind::Odd,
                }
            } else {
                match shapes::satin(&nodes, &passes, span, opts.satin_pull) {
                    Some(s) => Kind::Satin(s, m.spacing),
                    None => Kind::Odd,
                }
            };
            pieces.push(piece(&nodes, a, b, si, kind));
            at = b;
        }
        if at + 1 < nodes.len() {
            runs(&nodes, at, nodes.len() - 1, si, &mut pieces);
        }
    }
    let total = stitches.iter().filter(|c| c.kind == CmdKind::Stitch && c.pos().is_finite()).count();
    assemble(stitches, pieces, total, factor)
}

fn piece(nodes: &[Node], a: usize, b: usize, seq: usize, kind: Kind) -> Piece {
    let (first, last) = (nodes[a].at, nodes[b].at);
    Piece {
        seq,
        first,
        last,
        drops: last - first + usize::from(a == 0),
        line: (a..=b).map(|k| nodes[k].p).collect(),
        kind,
    }
}

/// The nodes `a..=b` between spans: running lines, split where stitches change from single to
/// triple.
fn runs(nodes: &[Node], a: usize, b: usize, seq: usize, out: &mut Vec<Piece>) {
    let mut start = a;
    for k in a + 1..=b {
        if k == b || nodes[k + 1].count != nodes[k].count {
            let pts: Vec<Point> = (start..=k).map(|i| nodes[i].p).collect();
            let edges: Vec<f64> = pts.windows(2).map(|w| w[0].dist(w[1])).collect();
            let len: f64 = edges.iter().sum();
            let stitch = median(edges.clone()).unwrap_or(0.0);
            // A tie-in that goes out a few stitches and back to where it began.
            let spur = pts[0].dist(pts[pts.len() - 1]) <= trace::SAME
                && pts.iter().all(|q| q.dist(pts[0]) < SHORT_RUN);
            let kind = if spur || len < TINY_RUN || edges.len() == 1 || (edges.len() == 2 && len < SHORT_RUN)
            {
                Kind::Tiny
            } else if stitch > LONGEST_RUN_STITCH {
                Kind::Odd
            } else {
                Kind::Run { path: pts, length: stitch, repeats: if nodes[k].count == 3 { 3 } else { 1 } }
            };
            out.push(piece(nodes, start, k, seq, kind));
            start = k;
        }
    }
}

/// Points every [`SAMPLE_STEP`] along a polyline.
fn samples(line: &[Point]) -> Vec<Point> {
    let step = SAMPLE_STEP.max(kasnak_geom::polyline::length(line) / MAX_SAMPLES);
    let mut out = vec![line[0]];
    for w in line.windows(2) {
        let n = (w[0].dist(w[1]) / step).ceil().max(1.0) as usize;
        out.extend((1..=n).map(|i| w[0].lerp(w[1], i as f64 / n as f64)));
    }
    out
}

/// Is piece `i` (a run or an open span) underlay or travel: mostly inside stitching sewn after
/// it, inside the stitching around it when more of it follows without a cut (travel over rows
/// already sewn), or inside (or at the edge of) the span right before or after it in the same
/// sequence?
fn covered(pieces: &[Piece], areas: &[Option<Rect>], i: usize) -> bool {
    let me = &pieces[i];
    let pts = samples(&me.line);
    let bounds = Rect::from_points(pts.iter().copied());
    let goes_on = pieces[i + 1..].iter().any(|p| p.seq == me.seq && p.area().is_some());
    let overlaps = |r: &Rect| {
        r.min.x <= bounds.max.x
            && r.max.x >= bounds.min.x
            && r.min.y <= bounds.max.y
            && r.max.y >= bounds.min.y
    };
    let later: Vec<(&Polygon, Rect)> = (0..pieces.len())
        .filter(|&j| j > i || (goes_on && pieces[j].seq == me.seq))
        .filter_map(|j| Some((pieces[j].area()?, areas[j]?)))
        .filter(|(_, r)| overlaps(r))
        .collect();
    let mut beside: Vec<(&Polygon, f64)> = Vec::new();
    for j in [i.wrapping_sub(1), i + 1] {
        if let Some(p) = pieces.get(j).filter(|p| p.seq == me.seq) {
            match &p.kind {
                Kind::Satin(s, sp) => beside.push((&s.area, (0.5 * sp).max(0.3))),
                Kind::Cell { cell, gap, .. } => beside.push((&cell.area, gap.max(0.3))),
                _ => {}
            }
        }
    }
    let inside = pts
        .iter()
        .filter(|&&p| {
            later.iter().any(|(a, r)| r.contains(p) && a.contains(p))
                || beside.iter().any(|(a, d)| a.contains(p) || a.boundary_distance(p) <= *d)
        })
        .count();
    inside as f64 >= COVERED * pts.len() as f64
}

/// Decide underlay and travel, join fill cells, and write the result in sewing order.
fn assemble(stitches: &[StitchCmd], mut pieces: Vec<Piece>, total: usize, factor: f64) -> Recognised {
    let mut report = Report { stitches: total, ..Report::default() };
    // Underlay and travel (the bounds of what covers, worked out once).
    let areas: Vec<Option<Rect>> = pieces.iter().map(|p| p.area().map(|a| a.bounds())).collect();
    let drop: Vec<bool> = (0..pieces.len())
        .map(|i| match pieces[i].kind {
            Kind::Tiny => true,
            Kind::Run { .. } | Kind::Open => covered(&pieces, &areas, i),
            _ => false,
        })
        .collect();
    for (p, d) in pieces.iter_mut().zip(&drop) {
        if *d {
            report.dropped += p.drops;
        } else if matches!(p.kind, Kind::Open) {
            p.kind = Kind::Odd;
        }
    }
    let keep: Vec<usize> = (0..pieces.len()).filter(|&i| !drop[i]).collect();

    // Fill cells sewn one after another (only running lines or left-out pieces between) join
    // when they match, also through cells sewn later (a fill's cells need not touch in order).
    let mut group_of: Vec<Option<usize>> = vec![None; pieces.len()];
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut chain: Vec<usize> = Vec::new();
    for (k, &i) in keep.iter().enumerate() {
        match pieces[i].kind {
            Kind::Cell { .. } => chain.push(i),
            Kind::Run { .. } => {}
            _ => group_chain(&pieces, std::mem::take(&mut chain), &mut group_of, &mut groups),
        }
        if k + 1 == keep.len() {
            group_chain(&pieces, std::mem::take(&mut chain), &mut group_of, &mut groups);
        }
    }

    let mut found = Vec::new();
    let mut odd: Vec<StitchCmd> = Vec::new();
    // Command range of every found item, for the cuts between them.
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    let mut odd_range = (0usize, 0usize);
    let flush = |odd: &mut Vec<StitchCmd>,
                 found: &mut Vec<Found>,
                 ranges: &mut Vec<(usize, usize)>,
                 range: (usize, usize),
                 report: &mut Report| {
        if !odd.is_empty() {
            report.kept += 1;
            found.push(Found::Stitches { stitches: std::mem::take(odd) });
            ranges.push(range);
        }
    };
    let mut last_odd: Option<usize> = None;
    for &i in &keep {
        let p = &pieces[i];
        if let Kind::Odd = p.kind {
            // Pieces that do not go on from each other (a cut, or stitching left out between)
            // are objects of their own, so Kasnak ties them off and cuts between them.
            if last_odd.is_some_and(|l| l != p.first) {
                flush(&mut odd, &mut found, &mut ranges, odd_range, &mut report);
            }
            if odd.is_empty() {
                odd_range.0 = p.first;
            }
            odd_range.1 = p.last;
            let from = if last_odd == Some(p.first) { p.first + 1 } else { p.first };
            odd.extend(
                stitches[from..=p.last]
                    .iter()
                    .filter(|c| c.kind == CmdKind::Stitch)
                    .map(|c| StitchCmd::stitch(c.pos())),
            );
            report.kept_stitches += p.drops;
            last_odd = Some(p.last);
            continue;
        }
        flush(&mut odd, &mut found, &mut ranges, odd_range, &mut report);
        last_odd = None;
        match &p.kind {
            Kind::Satin(s, spacing) => {
                report.satins += 1;
                found.push(satin_of(s, *spacing / factor, None));
                ranges.push((p.first, p.last));
            }
            Kind::Cell { .. } => {
                let g = &groups[group_of[i].expect("every kept cell has a group")];
                if g[0] != i {
                    continue;
                }
                let made = fill_of(&pieces, g, factor, &mut report);
                // One fill for the group, or one satin per cell.
                if made.len() == g.len() {
                    ranges.extend(g.iter().map(|&c| (pieces[c].first, pieces[c].last)));
                } else {
                    ranges.push((p.first, g.iter().map(|&c| pieces[c].last).max().unwrap_or(p.last)));
                }
                found.extend(made);
            }
            Kind::Run { path, length, repeats } => {
                let (path, closed) = shapes::run_line(path.clone(), *length);
                if *repeats == 3 {
                    report.triple_runs += 1;
                } else {
                    report.runs += 1;
                }
                found.push(Found::Run {
                    path,
                    closed,
                    length: round(length.clamp(1.0, 6.0), 0.1),
                    repeats: *repeats,
                });
            }
            Kind::Open | Kind::Tiny | Kind::Odd => {}
        }
    }
    flush(&mut odd, &mut found, &mut ranges, odd_range, &mut report);
    // The file cut the thread between two items: a trim among the commands between them.
    let cut_after = (0..found.len())
        .map(|i| {
            ranges.get(i + 1).is_some_and(|next| {
                let (from, to) = (ranges[i].1 + 1, next.0);
                from < to && stitches[from..to].iter().any(|c| c.kind == CmdKind::Trim)
            })
        })
        .collect();
    Recognised { found, cut_after, report }
}

fn satin_of(s: &Satin, spacing: f64, angle_deg: Option<f64>) -> Found {
    Found::Satin {
        rail_a: s.rail_a.clone(),
        rail_b: s.rail_b.clone(),
        rungs: s.rungs.clone(),
        spacing: round(spacing.clamp(0.1, 2.0), 0.01),
        angle_deg,
    }
}

/// Join the cells of a chain that touch and match (connected groups, in sewing order).
fn group_chain(
    pieces: &[Piece],
    chain: Vec<usize>,
    group_of: &mut [Option<usize>],
    groups: &mut Vec<Vec<usize>>,
) {
    let n = chain.len();
    let mut root: Vec<usize> = (0..n).collect();
    fn find(root: &mut [usize], mut a: usize) -> usize {
        while root[a] != a {
            root[a] = root[root[a]];
            a = root[a];
        }
        a
    }
    for a in 0..n {
        for b in a + 1..n {
            if find(&mut root, a) != find(&mut root, b) && joins(&pieces[chain[a]], &pieces[chain[b]]) {
                let (ra, rb) = (find(&mut root, a), find(&mut root, b));
                root[ra.max(rb)] = ra.min(rb);
            }
        }
    }
    let mut index: Vec<Option<usize>> = vec![None; n];
    for a in 0..n {
        let r = find(&mut root, a);
        let g = *index[r].get_or_insert_with(|| {
            groups.push(Vec::new());
            groups.len() - 1
        });
        groups[g].push(chain[a]);
        group_of[chain[a]] = Some(g);
    }
}

/// Do two fill cells belong to one fill?
fn joins(x: &Piece, y: &Piece) -> bool {
    let (
        Kind::Cell { spacing: sx, gap: gx, axis: ax, cell: cx, .. },
        Kind::Cell { spacing: sy, axis: ay, cell: cy, .. },
    ) = (&x.kind, &y.kind)
    else {
        return false;
    };
    if axis_diff(*ax, *ay) > JOIN_DEG.to_radians() || sx.max(*sy) > JOIN_SPACING * sx.min(*sy) {
        return false;
    }
    let reach = JOIN_GAPS * gx;
    let near =
        |a: &Polygon, b: &Polygon| a.outer.iter().any(|&p| b.contains(p) || b.boundary_distance(p) <= reach);
    let (bx, by) = (cx.bounds.inflate(reach), cy.bounds);
    bx.min.x <= by.max.x
        && bx.max.x >= by.min.x
        && bx.min.y <= by.max.y
        && bx.max.y >= by.min.y
        && (near(&cx.area, &cy.area) || near(&cy.area, &cx.area))
}

/// One fill from a group of cells (or satins at a fixed angle: cells of single stitches only).
/// A fill cell of a group: cell, its satin reading, spacing, gap, axis, rows of several stitches.
type CellOf<'a> = (&'a Cell, &'a Option<Satin>, f64, f64, f64, bool);

fn fill_of(pieces: &[Piece], group: &[usize], factor: f64, report: &mut Report) -> Vec<Found> {
    let cells: Vec<CellOf> = group
        .iter()
        .filter_map(|&i| match &pieces[i].kind {
            Kind::Cell { cell, satin, spacing, gap, axis, multi } => {
                Some((cell, satin, *spacing, *gap, *axis, *multi))
            }
            _ => None,
        })
        .collect();
    // Only single stitches, parallel: satins at that angle (a fill needs rows of several stitches).
    if cells.iter().all(|c| !c.5 && c.1.is_some()) {
        report.satins += cells.len();
        return cells
            .iter()
            .filter_map(|c| c.1.as_ref().map(|s| satin_of(s, c.2 / factor, Some(degrees(c.4)))))
            .collect();
    }
    report.fills += 1;
    let spacing = median(cells.iter().map(|c| c.2).collect()).unwrap_or(0.4);
    let gap = median(cells.iter().map(|c| c.3).collect()).unwrap_or(0.2);
    let biggest =
        cells.iter().max_by(|x, y| x.0.area.area().total_cmp(&y.0.area.area())).expect("a group has a cell");
    let stitch = median(cells.iter().filter_map(|c| c.0.stitch).collect()).unwrap_or(4.0);
    // Cells meet one row gap apart: close that seam.
    let polys: Vec<Polygon> = cells.iter().map(|c| c.0.area.clone()).collect();
    let grown = kasnak_geom::offset(&polys, 0.5 * gap, JoinStyle::Miter);
    let mut outline = kasnak_geom::offset(&grown, -0.5 * gap, JoinStyle::Miter);
    if outline.is_empty() {
        outline = kasnak_geom::simplify_polygons(&polys);
    }
    vec![Found::Fill {
        outline,
        angle_deg: degrees(biggest.4),
        spacing: round((spacing / factor).clamp(0.1, 3.0), 0.01),
        stitch_length: round(stitch.clamp(2.0, 7.0), 0.1),
    }]
}

#[cfg(test)]
mod tests;
