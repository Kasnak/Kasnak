//! Thread-layer cap (owner rule, 2026-12-12: no 1 mm cell of the
//! density map over [`MAX_LAYERS`] thread layers, i.e. none in the view's purple "7+" band
//! (D-81); the look is kept).
//!
//! Runs on the objects of one auto-digitize before they enter the design, and on any design as
//! "Reduce thread stacks" ([`Engine::reduce_thread_stacks`], the `thread_stack` check's fix, over
//! the selected objects or all of them); one undo step either way. The design is planned on a
//! scratch engine; cells whose layers exceed [`HOT_LAYERS`] — measured on the stream rounded to the 0.1 mm grid of machine files, with a
//! margin under 6.5, which rounds to 7 — are shared out to the objects sewing there and fixed,
//! only there, one kind of fix per round, in this order:
//! 1. **Satins on the stack lose their underlay.** A satin with at least [`SHARE`] layers in the
//!    cell sits on other thread there: up to [`THIN_SATIN_MM`] wide it sews without underlay
//!    (its automatic underlay is a centre or edge run, whose work the stack under it already
//!    does); wider it keeps only an edge run (the zig-zag goes).
//! 2. **Satin piles are split.** A satin column laying [`SELF_PILE`] layers there by itself
//!    (all its stitches fanning through a tight turn) is cut into three pieces; the piece around
//!    the turn ([`TURN_MM`] each way along the centre line, or up to the end when the turn is
//!    that close to one, D-81) becomes a small tatami patch whose rows run across the column, as
//!    a professional digitizer sews a tight turn (the image crate already does this for turns at
//!    least 7 mm wide).
//! 3. **Fills under a stack get a lighter underlay** when the cell is still over by the estimate
//!    and no satin is left to change (a fill with at least [`FILL_SHARE`] layers there lies under
//!    other thread there), one step per round: a small fill (at most [`SMALL_FILL_MM2`], or so narrow that no disc of
//!    [`NARROW_FILL_MM`] fits in it) sews without underlay; a larger one keeps its tatami rows
//!    and loses only the edge run, then its rows open to the light-fabric spacing
//!    [`LIGHT_ROWS_MM`]. A large fill never loses its whole underlay.
//! 4. **Fills under a stack drop what later objects cover there** (`remove_overlaps`, D-81),
//!    once nothing above is left: it costs some visible travel, so it comes after the underlay
//!    steps and only on fills in a hot cell. Fills that already do (unset from defaults
//!    v6), that set the option themselves (`false` keeps them whole on purpose) or that are shading
//!    (`Object::shows_through`) are left alone.
//! 5. **Locks move out**: an object whose tie-in or tie-off lies in a hot cell is pinned the
//!    other way round (entry and exit swapped), once per object (D-81).
//!
//! Repeated up to [`ROUNDS`] times, until no cell is hot or nothing is left to change. A round
//! can trade a cell for its neighbour (a trimmed fill re-routes, a moved lock lands elsewhere),
//! so the objects of the round with the least summed excess are kept. What may stay over the
//! cap: two strokes lying on each other (columns crossing at a junction), which none of these
//! steps thins. Lower density was measured and left out: it opens the cloth at a turn's outer
//! side.
//!
//! The scratch engine's stitches and plan are handed over, so nothing is generated or planned
//! twice.
//! Deterministic: the same objects give the same stitches.

use crate::Engine;
use crate::density::{density_of, layers_on};
use kasnak_core::fmath::KMath as _;
use kasnak_core::{
    CmdKind, Command, Design, FillParams, Object, ObjectId, Path, PathNode, Point, Result, Shape, StitchCmd,
    StitchKind, SubPath, Thread, Underlay, UnderlayKind, UnderlayLayer, UnderlayStrength,
};
use serde::Serialize;
use std::collections::{BTreeMap, HashSet};

/// Most thread layers a 1 mm cell of an auto-digitized design may carry: 7 is the density view's
/// purple "7+" band, which the owner does not accept either (D-81).
pub const MAX_LAYERS: u8 = 6;
/// Layers above which a cell is fixed (6.5 rounds to 7).
const HOT_LAYERS: f32 = MAX_LAYERS as f32 + 0.35;
/// Satins up to this width (mm) drop their whole underlay on a stack; wider ones keep an edge
/// run (the automatic underlay up to this width is a centre or edge run; above it a zig-zag
/// lifts the column, which the stack under it already does).
const THIN_SATIN_MM: f64 = 4.0;
/// Layers an object must lay in a hot cell to be changed there.
const SHARE: f32 = 1.0;
/// Layers a fill must lay in a hot cell to get a lighter underlay.
const FILL_SHARE: f32 = 1.5;
/// Fills up to this area (mm²) may sew without underlay in a hot cell: about 17 × 17 mm, rows
/// short enough not to pucker (the automatic underlay already skips fills under 4 mm²).
const SMALL_FILL_MM2: f64 = 300.0;
/// ... and so may fills in which no disc of this diameter (mm) fits: at most two underlay rows
/// (1.5 mm apart, 0.5 mm in) fit across them.
const NARROW_FILL_MM: f64 = 5.0;
/// Underlay row spacing (mm) of the automatic fill underlay of defaults v2 per fabric strength
/// (light, standard, strong), as `kasnak-stitch` sews it.
const ROWS_MM: [f64; 3] = [2.5, 1.5, 1.2];
/// The lightest underlay rows a large fill gets (mm, the light-fabric spacing).
const LIGHT_ROWS_MM: f64 = ROWS_MM[0];
/// Layers a satin lays in one cell by itself that make it a pile (a tight turn).
const SELF_PILE: f32 = 4.5;
/// Length (mm, along the centre line, each way) of the turn piece of a split pile.
const TURN_MM: f64 = 3.5;
/// Rounds of measuring and fixing hot cells.
const ROUNDS: usize = 10;
/// Estimated layers the underlay of a satin lays in a cell.
const UNDERLAY_LAYERS: f32 = 0.4;

/// What changes on one object in a round.
#[derive(Default)]
struct Fix {
    satin_underlay: bool,
    /// The fill's next, lighter underlay.
    fill_underlay: Option<Underlay>,
    /// Centre-line position (0..1) of a pile to split around.
    split: Option<f64>,
    /// Trim the fill where later objects cover it (`remove_overlaps`).
    trim: bool,
    /// Pin entry and exit the other way round (planned start, planned end), so the tie-in
    /// moves out of the hot cell.
    swap: Option<(Point, Point)>,
}

/// How far a stitch stream is over the cap: the summed excess of its hot cells.
fn excess_of(total: &[f32]) -> f32 {
    total.iter().filter(|&&v| v > HOT_LAYERS).map(|v| v - HOT_LAYERS).sum()
}

impl Engine {
    /// Apply the layer cap to `objects` (whose `thread` indexes `threads`) before they are added
    /// to the design (auto-digitize): `objects` become the capped objects, `thread` still indexing
    /// `threads`. Returns the scratch engine, which holds this design with the capped objects,
    /// planned.
    pub(crate) fn cap_layers_of_new(&self, objects: &mut Vec<Object>, threads: &[Thread]) -> Result<Engine> {
        let mut base = (*self.design).clone();
        let mapping = base.merge_threads(threads);
        let first = base.objects.len();
        let ids: HashSet<ObjectId> = objects.iter().map(|o| o.id).collect();
        base.objects.extend(objects.drain(..).map(|mut o| {
            o.thread = mapping.get(o.thread).copied().unwrap_or(0);
            o
        }));
        let scratch = self.cap_layers(base, &ids)?;
        // Back to `threads` (the merge gives every thread one palette slot).
        objects.extend(scratch.design().objects[first..].iter().map(|o| {
            let mut o = o.clone();
            o.thread = mapping.iter().position(|&m| m == o.thread).unwrap_or(o.thread);
            o
        }));
        Ok(scratch)
    }

    /// Apply the layer cap to the objects of `base` listed in `ids` (the others stay as they are);
    /// see the module docs. Returns a scratch engine holding the capped design, planned.
    pub(crate) fn cap_layers(&self, base: Design, ids: &HashSet<ObjectId>) -> Result<Engine> {
        let mut ids = ids.clone();
        let mut objects = base.objects.clone();
        let mut scratch = self.scratch_of(&base, &objects);
        let strength = crate::fabric_of(&base).underlay;
        let version = base.settings.defaults_version;
        // Rounds can trade a cell for a neighbour (a trimmed fill re-routes, a swapped lock lands
        // elsewhere): keep the best objects seen and fall back to them at the end.
        let mut best: Option<(f32, Vec<Object>)> = None;
        let mut swapped: HashSet<ObjectId> = HashSet::new();
        for round in 0..=ROUNDS {
            let pattern = scratch.stitch_pattern()?;
            let quantised = on_machine_grid(&pattern.commands);
            let grid = density_of(&quantised, 1.0);
            let total = layers_on(&grid, &quantised);
            let hot: Vec<usize> = (0..total.len()).filter(|&c| total[c] > HOT_LAYERS).collect();
            let excess = excess_of(&total);
            if best.as_ref().is_none_or(|(b, _)| excess < *b) {
                best = Some((excess, objects.clone()));
            }
            if hot.is_empty() || round == ROUNDS {
                break;
            }
            let cell_of = |p: Point| -> Option<usize> {
                let (cx, cy) = ((p.x - grid.origin.x) / grid.cell, (p.y - grid.origin.y) / grid.cell);
                (cx >= 0.0 && cy >= 0.0 && (cx as u32) < grid.cols && (cy as u32) < grid.rows)
                    .then(|| cy as usize * grid.cols as usize + cx as usize)
            };
            let hot_set: HashSet<usize> = hot.iter().copied().collect();
            let design = scratch.design().clone();
            // Each new object's layers on the hot cells, in sewing order.
            let mut shares: Vec<(&Object, Vec<f32>)> = Vec::new();
            for o in design.objects.iter().filter(|o| ids.contains(&o.id) && o.visible && !o.guide) {
                let Ok(s) = scratch.object_stitches(o.id) else { continue };
                let all = layers_on(&grid, &on_machine_grid(&s.stitches));
                shares.push((o, hot.iter().map(|&c| all.get(c).copied().unwrap_or(0.0)).collect()));
            }
            let mut fixes: BTreeMap<ObjectId, Fix> = BTreeMap::new();
            let mut fill_fixes: BTreeMap<ObjectId, Underlay> = BTreeMap::new();
            for (h, &cell) in hot.iter().enumerate() {
                let centre = Point::new(
                    grid.origin.x + ((cell % grid.cols as usize) as f64 + 0.5) * grid.cell,
                    grid.origin.y + ((cell / grid.cols as usize) as f64 + 0.5) * grid.cell,
                );
                let mut excess = total[cell] - HOT_LAYERS;
                for (o, v) in &shares {
                    if !matches!(o.stitch, StitchKind::Satin(_)) {
                        continue;
                    }
                    if v[h] >= SHARE && underlay_on_stack(o) != o.underlay {
                        fixes.entry(o.id).or_default().satin_underlay = true;
                        excess -= UNDERLAY_LAYERS;
                    }
                    if v[h] >= SELF_PILE
                        && let Some(t) = centre_fraction(o, centre)
                    {
                        fixes.entry(o.id).or_default().split.get_or_insert(t);
                        excess -= v[h] / 2.0;
                    }
                }
                if excess <= 0.0 {
                    continue;
                }
                for (o, v) in &shares {
                    if v[h] >= FILL_SHARE
                        && let Some(u) = lighter_fill_underlay(o, strength)
                    {
                        fill_fixes.insert(o.id, u);
                    }
                }
            }
            // Fills come last: only when no satin is left to change.
            if fixes.is_empty() {
                for (id, u) in fill_fixes {
                    fixes.entry(id).or_default().fill_underlay = Some(u);
                }
            }
            // Then fills under a hot cell drop what later objects cover there (D-81).
            if fixes.is_empty() {
                for (o, v) in &shares {
                    // Shading and fills kept whole on purpose (an explicit `remove_overlaps`) stay whole.
                    if matches!(o.stitch, StitchKind::Fill(_))
                        && o.remove_overlaps.is_none()
                        && !o.removes_overlaps(version)
                        && !o.shows_through()
                        && v.iter().any(|&l| l >= FILL_SHARE)
                    {
                        fixes.entry(o.id).or_default().trim = true;
                    }
                }
            }
            // Last, a tie-in or tie-off in a hot cell moves to the object's other end (D-81).
            if fixes.is_empty() {
                for (o, v) in &shares {
                    if swapped.contains(&o.id) || !v.iter().any(|&l| l > 0.0) {
                        continue;
                    }
                    let Ok(s) = scratch.object_stitches(o.id) else { continue };
                    let (Some(a), Some(b)) = (s.entry(), s.exit()) else { continue };
                    let ends_hot = [a, b].iter().any(|&p| cell_of(p).is_some_and(|c| hot_set.contains(&c)));
                    if ends_hot && a.dist(b) > 1.0 {
                        swapped.insert(o.id);
                        fixes.entry(o.id).or_default().swap = Some((b, a));
                    }
                }
            }
            let mut commands = Vec::new();
            let mut split = false;
            let mut next: Vec<Object> = Vec::with_capacity(objects.len());
            for o in objects.drain(..) {
                let Some(fix) = fixes.get(&o.id) else {
                    next.push(o);
                    continue;
                };
                let mut changed = o.clone();
                if fix.satin_underlay {
                    changed.underlay = underlay_on_stack(&o);
                }
                if let Some(u) = &fix.fill_underlay {
                    changed.underlay = u.clone();
                }
                if fix.trim {
                    changed.remove_overlaps = Some(true);
                }
                if let Some((entry, exit)) = fix.swap {
                    changed.entry = Some(entry);
                    changed.exit = Some(exit);
                }
                if let Some(pieces) = fix.split.and_then(|t| split_turn(&changed, t)) {
                    split = true;
                    ids.extend(pieces.iter().map(|p| p.id));
                    next.extend(pieces);
                    continue;
                }
                if changed != o {
                    commands.push(Command::UpdateObject { object: changed.clone() });
                }
                next.push(changed);
            }
            objects = next;
            if split {
                scratch = self.scratch_of(&base, &objects);
            } else if commands.is_empty() {
                break;
            } else {
                scratch.apply(Command::Batch { commands, label: "Layer cap".into() })?;
            }
        }
        if let Some((_, b)) = best
            && b != objects
        {
            scratch = self.scratch_of(&base, &b);
        }
        Ok(scratch)
    }

    /// A scratch engine: `base` with `objects` (and this engine's assets).
    fn scratch_of(&self, base: &Design, objects: &[Object]) -> Engine {
        let mut design = base.clone();
        design.objects = objects.to_vec();
        let mut scratch = Engine::with_design(design);
        scratch.assets = self.assets.clone();
        scratch
    }
}

/// Layers from which a cell shows in the density view's purple "7+" band (6.5 rounds to 7).
const PURPLE_LAYERS: f32 = MAX_LAYERS as f32 + 0.5;

/// A spot of the planned design over [`MAX_LAYERS`] thread layers: 8-connected cells of the 1 mm
/// density grid in the purple band, measured on the 0.1 mm machine grid as the cap measures.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ThreadStack {
    /// Area of its cells (mm²).
    pub area_mm2: f64,
    /// Most layers in one of its cells.
    pub most: f32,
    /// Centre of that cell (design mm).
    pub at: Point,
}

/// The thread stacks of a planned stream, worst first.
pub(crate) fn thread_stacks(cmds: &[StitchCmd]) -> Vec<ThreadStack> {
    let quantised = on_machine_grid(cmds);
    let grid = density_of(&quantised, 1.0);
    let total = layers_on(&grid, &quantised);
    let (cols, rows) = (grid.cols as usize, grid.rows as usize);
    let mut seen = vec![false; total.len()];
    let mut out = Vec::new();
    for start in 0..total.len() {
        if seen[start] || total[start] < PURPLE_LAYERS {
            continue;
        }
        seen[start] = true;
        let (mut stack, mut cells, mut peak) = (vec![start], 0usize, start);
        while let Some(i) = stack.pop() {
            cells += 1;
            if total[i] > total[peak] {
                peak = i;
            }
            let (x, y) = ((i % cols) as isize, (i / cols) as isize);
            for (dx, dy) in [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
                let (nx, ny) = (x + dx, y + dy);
                if nx < 0 || ny < 0 || nx >= cols as isize || ny >= rows as isize {
                    continue;
                }
                let j = ny as usize * cols + nx as usize;
                if !seen[j] && total[j] >= PURPLE_LAYERS {
                    seen[j] = true;
                    stack.push(j);
                }
            }
        }
        let at = Point::new(
            grid.origin.x + ((peak % cols) as f64 + 0.5) * grid.cell,
            grid.origin.y + ((peak / cols) as f64 + 0.5) * grid.cell,
        );
        out.push(ThreadStack { area_mm2: cells as f64 * grid.cell * grid.cell, most: total[peak], at });
    }
    out.sort_by(|a, b| b.most.total_cmp(&a.most).then(b.area_mm2.total_cmp(&a.area_mm2)));
    out
}

impl Engine {
    /// The spots of the planned design over [`MAX_LAYERS`] thread layers, worst first (the
    /// `thread_stack` check).
    pub fn thread_stacks(&mut self) -> Result<Vec<ThreadStack>> {
        let _maths = self.maths();
        Ok(thread_stacks(&self.stitch_pattern()?.commands))
    }

    /// "Reduce thread stacks": the layer cap (the module docs) over the objects `ids` (empty =
    /// the whole design; locked, hidden and guide objects are left alone), for any design, as
    /// one undo step labelled "Reduce thread stacks". Returns how many objects changed or were
    /// added (a satin turn split into pieces); 0 = nothing lowered the stacks, no undo step.
    pub fn reduce_thread_stacks(&mut self, ids: &[ObjectId]) -> Result<usize> {
        let _maths = self.maths();
        let (commands, scratch) = self.stack_fix(ids)?;
        let changed = commands.len();
        let Some(mut scratch) = scratch.filter(|_| changed > 0) else { return Ok(0) };
        self.apply(Command::Batch { commands, label: "Reduce thread stacks".into() })?;
        // The scratch engine planned exactly this design: keep its stitches and pattern.
        if *scratch.design == *self.design {
            let pattern = scratch.stitch_pattern()?;
            self.cache.extend(scratch.cache.drain());
            self.pattern = Some((self.revision, pattern));
        }
        Ok(changed)
    }

    /// The commands of [`Engine::reduce_thread_stacks`], not applied (for callers that apply
    /// them in their own undo step); empty when nothing lowers the stacks.
    pub fn thread_stack_fix(&self, ids: &[ObjectId]) -> Result<Vec<Command>> {
        let _maths = self.maths();
        Ok(self.stack_fix(ids)?.0)
    }

    /// The fix's commands and the scratch engine that planned the fixed design.
    fn stack_fix(&self, ids: &[ObjectId]) -> Result<(Vec<Command>, Option<Engine>)> {
        let pick: HashSet<ObjectId> = self
            .design
            .objects
            .iter()
            .filter(|o| (ids.is_empty() || ids.contains(&o.id)) && o.visible && !o.locked && !o.guide)
            .map(|o| o.id)
            .collect();
        if pick.is_empty() {
            return Ok((Vec::new(), None));
        }
        let scratch = self.cap_layers((*self.design).clone(), &pick)?;
        let mut commands = Vec::new();
        for (i, o) in scratch.design().objects.iter().enumerate() {
            match self.design.object(o.id) {
                Some(old) if old == o => {}
                Some(_) => commands.push(Command::UpdateObject { object: o.clone() }),
                None => commands.push(Command::AddObject { object: o.clone(), index: Some(i) }),
            }
        }
        Ok((commands, Some(scratch)))
    }
}

/// The next lighter underlay of a fill under a hot stack (see the module docs); `None` when the
/// fill keeps what it has (not a fill, set by hand, or a large fill at its lightest).
fn lighter_fill_underlay(o: &Object, strength: UnderlayStrength) -> Option<Underlay> {
    if !matches!(o.stitch, StitchKind::Fill(_)) {
        return None;
    }
    let rows = |spacing: f64| Underlay::Manual { layers: vec![rows_layer(spacing)] };
    let standard = ROWS_MM[match strength {
        UnderlayStrength::Light => 0,
        UnderlayStrength::Standard => 1,
        UnderlayStrength::Strong => 2,
    }];
    let polys = kasnak_geom::polygons_from_rings(&crate::overlaps::area_rings(&o.shape, &o.transform));
    let small = kasnak_geom::polygon::area(&polys) <= SMALL_FILL_MM2
        || kasnak_geom::offset(&polys, -NARROW_FILL_MM / 2.0, kasnak_geom::JoinStyle::Round).is_empty();
    match &o.underlay {
        Underlay::Auto if small => Some(Underlay::None),
        Underlay::Auto => Some(rows(standard)),
        Underlay::Manual { layers }
            if !small && layers.len() == 1 && layers[0] == rows_layer(layers[0].spacing) =>
        {
            (layers[0].spacing < LIGHT_ROWS_MM).then(|| rows(LIGHT_ROWS_MM))
        }
        _ => None,
    }
}

/// The underlay rows layer of [`lighter_fill_underlay`] at `spacing`.
fn rows_layer(spacing: f64) -> UnderlayLayer {
    UnderlayLayer {
        kind: UnderlayKind::Tatami,
        spacing,
        stitch_length: 5.5,
        inset: 0.5,
        angle_offset_deg: 90.0,
        ..Default::default()
    }
}

/// Needle drops on the 0.1 mm grid machine files store.
fn on_machine_grid(cmds: &[StitchCmd]) -> Vec<StitchCmd> {
    let q = |v: f64| (v * 10.0).round() / 10.0;
    cmds.iter()
        .map(|c| if c.kind == CmdKind::Stitch { StitchCmd::new(q(c.x), q(c.y), c.kind) } else { *c })
        .collect()
}

/// The underlay of a satin lying on a stack of thread (see the module docs). Satins whose
/// underlay was set by hand keep it.
fn underlay_on_stack(o: &Object) -> Underlay {
    let StitchKind::Satin(p) = &o.stitch else { return o.underlay.clone() };
    if !matches!(o.underlay, Underlay::Auto) {
        return o.underlay.clone();
    }
    if p.width <= THIN_SATIN_MM {
        return Underlay::None;
    }
    let edge = UnderlayLayer {
        kind: UnderlayKind::EdgeRun,
        spacing: 2.0,
        stitch_length: 2.0,
        inset: 0.4,
        angle_offset_deg: 90.0,
        ..Default::default()
    };
    Underlay::Manual { layers: vec![edge] }
}

/// The rails of a column (identity transform only): the longest polyline of each, rail B
/// turned to run like rail A.
fn rails(o: &Object) -> Option<(Vec<Point>, Vec<Point>)> {
    let Shape::Column { rail_a, rail_b, .. } = &o.shape else { return None };
    if !o.transform.is_identity() {
        return None;
    }
    let longest = |path: &Path| -> Vec<Point> {
        path.flatten(0.05)
            .into_iter()
            .max_by(|a, b| a.length().total_cmp(&b.length()))
            .map(|l| l.points)
            .unwrap_or_default()
    };
    let a = longest(rail_a);
    let mut b = longest(rail_b);
    if a.len() < 2 || b.len() < 2 {
        return None;
    }
    if a[0].dist(b[0]) + a[a.len() - 1].dist(b[b.len() - 1])
        > a[0].dist(b[b.len() - 1]) + a[a.len() - 1].dist(b[0])
    {
        b.reverse();
    }
    Some((a, b))
}

/// The centre line of a column (rails paired by length fraction) and its cumulative lengths.
fn centre(a: &[Point], b: &[Point]) -> (Vec<Point>, Vec<f64>) {
    let (la, lb) = (arc(a), arc(b));
    let longest = la[la.len() - 1].max(lb[lb.len() - 1]);
    let n = ((longest / 0.25).ceil() as usize).max(1);
    let c: Vec<Point> = (0..=n)
        .map(|k| {
            let t = k as f64 / n as f64;
            at(a, &la, t).lerp(at(b, &lb, t), 0.5)
        })
        .collect();
    let cum = arc(&c);
    (c, cum)
}

/// Position (0..1 along the centre line) of the centre-line point of a column nearest `q`,
/// when `q` lies within the column's width of it.
fn centre_fraction(o: &Object, q: Point) -> Option<f64> {
    let StitchKind::Satin(p) = &o.stitch else { return None };
    let (a, b) = rails(o)?;
    let (c, cum) = centre(&a, &b);
    let total = cum[cum.len() - 1];
    let mut best: Option<(f64, f64)> = None;
    for (k, w) in c.windows(2).enumerate() {
        let d = w[1] - w[0];
        let len2 = d.x * d.x + d.y * d.y;
        let f = if len2 > 1e-18 {
            (((q - w[0]).x * d.x + (q - w[0]).y * d.y) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let dist = q.dist(w[0].lerp(w[1], f));
        if best.is_none_or(|bst| dist < bst.0) {
            best = Some((dist, cum[k] + f * (cum[k + 1] - cum[k])));
        }
    }
    let (dist, s) = best?;
    (dist <= p.width.max(1.0) + 2.0 && total > 0.0).then_some(s / total)
}

/// Cut a column around position `t` (0..1 along its centre line) into three pieces: before the
/// turn, the turn ([`TURN_MM`] each way, a tatami patch without underlay, rows across the
/// column), after it. The first piece keeps the column's id. A turn near an end (closer than
/// another [`TURN_MM`]) runs to that end instead (D-81): two pieces, or one patch for a short
/// column. `None` when the column is not a plain column.
fn split_turn(o: &Object, t: f64) -> Option<Vec<Object>> {
    if !matches!(o.stitch, StitchKind::Satin(_)) {
        return None;
    }
    let (a, b) = rails(o)?;
    let (_, cum) = centre(&a, &b);
    let half = TURN_MM / cum[cum.len() - 1].max(1e-9);
    let (mut t0, mut t1) = (t - half, t + half);
    if t0 <= half {
        t0 = 0.0;
    }
    if t1 >= 1.0 - half {
        t1 = 1.0;
    }
    let (la, lb) = (arc(&a), arc(&b));
    let part = |pts: &[Point], cum: &[f64], f0: f64, f1: f64| -> Path {
        let total = cum[cum.len() - 1];
        let mut out = vec![at(pts, cum, f0)];
        out.extend(
            pts.iter().zip(cum).filter(|(_, c)| **c > f0 * total && **c < f1 * total).map(|(p, _)| *p),
        );
        out.push(at(pts, cum, f1));
        Path {
            subpaths: vec![SubPath { nodes: out.into_iter().map(PathNode::corner).collect(), closed: false }],
        }
    };
    let piece = |f0: f64, f1: f64| -> Object {
        let rungs = match &o.shape {
            Shape::Column { rungs, .. } => rungs
                .iter()
                .filter(|r| centre_fraction(o, r[0].lerp(r[1], 0.5)).is_some_and(|f| f > f0 && f < f1))
                .copied()
                .collect(),
            _ => Vec::new(),
        };
        let mut q = o.clone();
        q.id = ObjectId::new_v4();
        q.shape = Shape::Column { rail_a: part(&a, &la, f0, f1), rail_b: part(&b, &lb, f0, f1), rungs };
        q.entry = None;
        q.exit = None;
        q
    };
    let mut first = piece(0.0, t0.max(1e-6));
    first.id = o.id;
    first.entry = o.entry;
    // The turn: a tatami patch whose rows run across the column like the satin around it (the
    // mean direction of the rungs where it starts and ends).
    let dir = |f: f64| {
        let d = at(&a, &la, f) - at(&b, &lb, f);
        2.0 * d.y.k_atan2(d.x)
    };
    let (d0, d1) = (dir(t0), dir(t1));
    let angle = 0.5 * (d0.k_sin() + d1.k_sin()).k_atan2(d0.k_cos() + d1.k_cos());
    let ring: Vec<Point> = {
        let (ra, rb) = (part(&a, &la, t0, t1), part(&b, &lb, t0, t1));
        let pa: Vec<Point> = ra.subpaths[0].nodes.iter().map(|n| n.p).collect();
        let pb: Vec<Point> = rb.subpaths[0].nodes.iter().map(|n| n.p).collect();
        pa.into_iter().chain(pb.into_iter().rev()).collect()
    };
    let mut turn = o.clone();
    turn.id = ObjectId::new_v4();
    turn.shape = Shape::Path { path: Path::polyline(&ring, true) };
    turn.stitch = StitchKind::Fill(FillParams { angle_deg: angle.to_degrees(), ..FillParams::default() });
    turn.underlay = Underlay::None;
    // The pieces hand over at the cuts, so the planner joins them with a short stitch.
    let (j0, j1) = (at(&a, &la, t0).lerp(at(&b, &lb, t0), 0.5), at(&a, &la, t1).lerp(at(&b, &lb, t1), 0.5));
    turn.entry = Some(j0);
    turn.exit = Some(j1);
    turn.name = format!("{} turn", o.name);
    let mut last = piece(t1.min(1.0 - 1e-6), 1.0);
    last.exit = o.exit;
    first.exit = Some(j0);
    last.entry = Some(j1);
    // At an end the turn takes the column's place there: its id and pinned entry / exit.
    let mut out = Vec::with_capacity(3);
    if t0 > 0.0 {
        out.push(first);
    } else {
        turn.id = o.id;
        turn.entry = o.entry;
    }
    if t1 >= 1.0 {
        turn.exit = o.exit;
    }
    out.push(turn);
    if t1 < 1.0 {
        out.push(last);
    }
    Some(out)
}

/// Cumulative lengths of a polyline.
fn arc(pts: &[Point]) -> Vec<f64> {
    let mut acc = 0.0;
    let mut out = vec![0.0];
    for w in pts.windows(2) {
        acc += w[0].dist(w[1]);
        out.push(acc);
    }
    out
}

/// The point at fraction `t` of a polyline's length (`cum` from [`arc`]).
fn at(pts: &[Point], cum: &[f64], t: f64) -> Point {
    let total = cum.last().copied().unwrap_or(0.0);
    let s = t.clamp(0.0, 1.0) * total;
    let k = cum.partition_point(|&c| c < s).clamp(1, pts.len() - 1);
    let (c0, c1) = (cum[k - 1], cum[k]);
    let f = if c1 > c0 { (s - c0) / (c1 - c0) } else { 0.0 };
    pts[k - 1].lerp(pts[k], f)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kasnak_core::SatinParams;

    fn max_layers(e: &mut Engine) -> u8 {
        e.density_grid(1.0).unwrap().layers.iter().copied().max().unwrap_or(0)
    }

    fn line(a: Point, b: Point, width: f64) -> Object {
        Object::new(
            Shape::Path { path: Path::polyline(&[a, b], false) },
            StitchKind::Satin(SatinParams { width, centre_line: true, ..Default::default() }),
            1,
        )
    }

    /// All objects generate stitches without failures.
    fn e_sews(objects: Vec<Object>) -> bool {
        let mut e = engine_with(objects);
        e.stitch_pattern().unwrap().stitch_count() > 0 && e.failed_objects().is_empty()
    }

    /// An empty engine on defaults v5: the D-81 cases, before fills drop their hidden stitching by
    /// default (v6).
    fn v5() -> Engine {
        let mut d = Engine::new().design().clone();
        d.settings.defaults_version = 5;
        Engine::with_design(d)
    }

    fn engine_with(objects: Vec<Object>) -> Engine {
        let mut e = v5();
        let commands = objects.into_iter().map(|object| Command::AddObject { object, index: None }).collect();
        e.apply(Command::Batch { commands, label: "test".into() }).unwrap();
        e
    }

    #[test]
    fn stacked_satins_on_a_fill_lose_their_underlay_only_where_hot() {
        let fill = Object::new(
            Shape::Path { path: Path::rect(-10.0, -10.0, 20.0, 20.0) },
            StitchKind::Fill(kasnak_core::FillParams::default()),
            0,
        );
        // Two satin lines on top of each other on the fill (a hot band), one on its own.
        let a = line(Point::new(-8.0, 0.0), Point::new(8.0, 0.0), 2.0);
        let b = line(Point::new(-8.0, 0.3), Point::new(8.0, 0.3), 2.0);
        let far = line(Point::new(20.0, -8.0), Point::new(20.0, 8.0), 2.0);
        let objects = vec![fill, a, b, far];
        let before = max_layers(&mut engine_with(objects.clone()));
        let threads = Engine::new().design().palette.clone();
        let mut capped = objects.clone();
        v5().cap_layers_of_new(&mut capped, &threads).unwrap();
        let after = max_layers(&mut engine_with(capped.clone()));
        eprintln!("stacked satins on a fill: max {before} → {after} layers");
        assert!(before > MAX_LAYERS, "the case must start over the cap ({before})");
        // Two satins lying on each other over a large fill (which keeps its underlay rows) is
        // the documented exception of D-81: the cell drops but may stay one layer over the cap.
        assert!(after < before && after <= MAX_LAYERS + 1, "{before} → {after}");
        assert_eq!(capped[1].underlay, Underlay::None);
        assert_eq!(capped[2].underlay, Underlay::None);
        assert_eq!(capped[3], objects[3], "the satin away from the stack keeps its underlay");
        assert_eq!(
            capped.iter().map(|o| o.id).collect::<Vec<_>>(),
            objects.iter().map(|o| o.id).collect::<Vec<_>>()
        );
        // Deterministic.
        let mut again = objects.clone();
        v5().cap_layers_of_new(&mut again, &threads).unwrap();
        assert_eq!(again, capped);
        // Nothing over the cap: nothing changes.
        let calm = vec![objects[0].clone(), objects[3].clone()];
        let mut same = calm.clone();
        v5().cap_layers_of_new(&mut same, &threads).unwrap();
        assert_eq!(same, calm);
    }

    #[test]
    fn hidden_fill_under_a_stack_is_trimmed() {
        // Three large fills on top of each other: no satin to change, underlay steps are not
        // enough, so the fills under the top one drop what it covers (D-81).
        let fill = |x: f64, angle: f64| {
            Object::new(
                Shape::Path { path: Path::rect(x, 0.0, 30.0, 30.0) },
                StitchKind::Fill(kasnak_core::FillParams { angle_deg: angle, ..Default::default() }),
                0,
            )
        };
        let objects = vec![fill(0.0, 45.0), fill(2.0, 135.0), fill(4.0, 0.0)];
        let before = max_layers(&mut engine_with(objects.clone()));
        let threads = Engine::new().design().palette.clone();
        let mut capped = objects.clone();
        v5().cap_layers_of_new(&mut capped, &threads).unwrap();
        let after = max_layers(&mut engine_with(capped.clone()));
        eprintln!("three stacked fills: max {before} → {after} layers");
        assert!(before > MAX_LAYERS, "the case must start over the cap ({before})");
        assert!(after <= MAX_LAYERS, "{before} → {after}");
        assert_eq!(
            (capped[0].remove_overlaps, capped[1].remove_overlaps),
            (Some(true), Some(true)),
            "the hidden fills are trimmed"
        );
    }

    #[test]
    fn fills_step_down_to_a_lighter_underlay_but_large_ones_keep_rows() {
        let fill = |w: f64, h: f64| {
            Object::new(
                Shape::Path { path: Path::rect(0.0, 0.0, w, h) },
                StitchKind::Fill(kasnak_core::FillParams::default()),
                0,
            )
        };
        let step = |o: &Object| lighter_fill_underlay(o, UnderlayStrength::Standard);
        // Small (15 × 15 mm) or narrow (4 mm wide): no underlay.
        assert_eq!(step(&fill(15.0, 15.0)), Some(Underlay::None));
        assert_eq!(step(&fill(4.0, 120.0)), Some(Underlay::None));
        // Large: rows only (no edge run), then light rows, then nothing lighter.
        let mut big = fill(40.0, 30.0);
        let rows = |s: f64| Underlay::Manual { layers: vec![rows_layer(s)] };
        assert_eq!(step(&big), Some(rows(1.5)));
        big.underlay = rows(1.5);
        assert_eq!(step(&big), Some(rows(LIGHT_ROWS_MM)));
        big.underlay = rows(LIGHT_ROWS_MM);
        assert_eq!(step(&big), None);
        // Underlay set by hand, and fills of light fabric, start from their own rows.
        big.underlay = Underlay::None;
        assert_eq!(step(&big), None);
        assert_eq!(lighter_fill_underlay(&fill(40.0, 30.0), UnderlayStrength::Light), Some(rows(2.5)));
        assert_eq!(lighter_fill_underlay(&fill(40.0, 30.0), UnderlayStrength::Strong), Some(rows(1.2)));
    }

    #[test]
    fn a_pile_is_split_around_a_tatami_turn() {
        // A 4 mm wide column turning back on itself.
        let arc_pts = |r: f64| -> Vec<Point> {
            let mut v = vec![Point::new(-15.0, -r)];
            v.extend((0..=24).map(|k| {
                let t = -std::f64::consts::FRAC_PI_2 + std::f64::consts::PI * k as f64 / 24.0;
                Point::new(r * t.k_cos(), r * t.k_sin())
            }));
            v.push(Point::new(-15.0, r));
            v
        };
        let mut column = Object::new(
            Shape::Column {
                rail_a: Path::polyline(&arc_pts(4.3), false),
                rail_b: Path::polyline(&arc_pts(0.3), false),
                rungs: Vec::new(),
            },
            StitchKind::Satin(SatinParams { width: 4.0, ..Default::default() }),
            0,
        );
        column.entry = Some(Point::new(-15.0, -2.0));
        let apex = centre_fraction(&column, Point::new(2.0, 0.0)).unwrap();
        assert!((apex - 0.5).abs() < 0.05, "{apex}");
        let pieces = split_turn(&column, apex).unwrap();
        assert_eq!(pieces.len(), 3);
        assert_eq!(pieces[0].id, column.id);
        assert_eq!(pieces[0].entry, column.entry);
        let StitchKind::Fill(f) = &pieces[1].stitch else { panic!("the turn is a tatami patch") };
        // Rows across the column at the turn: along the x axis (the rungs at both cuts).
        assert!(
            f.angle_deg.rem_euclid(180.0) < 20.0 || f.angle_deg.rem_euclid(180.0) > 160.0,
            "{}",
            f.angle_deg
        );
        assert_eq!(pieces[1].underlay, Underlay::None);
        // The pieces hand over at the cuts.
        assert_eq!(pieces[0].exit, pieces[1].entry);
        assert_eq!(pieces[1].exit, pieces[2].entry);
        // All three sew, and the turn piece covers the apex.
        let mut e = engine_with(pieces);
        let pattern = e.stitch_pattern().unwrap();
        assert!(
            pattern
                .commands
                .iter()
                .any(|c| c.kind == CmdKind::Stitch && c.pos().dist(Point::new(2.0, 0.0)) < 1.0)
        );
        assert!(e.failed_objects().is_empty());
        // Near an end the turn runs to that end and takes the column's place there (D-81).
        let near = split_turn(&column, 0.02).unwrap();
        assert_eq!(near.len(), 2);
        assert_eq!(near[0].id, column.id);
        assert_eq!(near[0].entry, column.entry);
        assert!(matches!(near[0].stitch, StitchKind::Fill(_)), "the end piece is the tatami patch");
        assert_eq!(near[0].exit, near[1].entry);
        assert!(e_sews(near));
    }

    fn stacked_fills() -> Vec<Object> {
        let fill = |x: f64, angle: f64| {
            Object::new(
                Shape::Path { path: Path::rect(x, 0.0, 30.0, 30.0) },
                StitchKind::Fill(kasnak_core::FillParams { angle_deg: angle, ..Default::default() }),
                0,
            )
        };
        vec![fill(0.0, 45.0), fill(2.0, 135.0), fill(4.0, 0.0)]
    }

    #[test]
    fn new_designs_drop_hidden_stitching_and_any_design_can_reduce_its_stacks() {
        // Defaults v6: three stacked hand-made fills stay within the cap by default.
        let mut v6 = Engine::new();
        let commands =
            stacked_fills().into_iter().map(|object| Command::AddObject { object, index: None }).collect();
        v6.apply(Command::Batch { commands, label: "test".into() }).unwrap();
        assert!(v6.thread_stacks().unwrap().is_empty(), "{:?}", v6.thread_stacks().unwrap());
        // The same fills in a v5 design stack up; the fix brings them under the cap in one undo step.
        let mut old = engine_with(stacked_fills());
        let stacks = old.thread_stacks().unwrap();
        assert!(!stacks.is_empty() && stacks[0].most > PURPLE_LAYERS, "{stacks:?}");
        let before = old.design().clone();
        let changed = old.reduce_thread_stacks(&[]).unwrap();
        assert!(changed > 0);
        assert_eq!(old.undo_label(), Some("Reduce thread stacks"));
        assert!(old.thread_stacks().unwrap().is_empty(), "{:?}", old.thread_stacks().unwrap());
        assert!(max_layers(&mut old) <= MAX_LAYERS);
        // Nothing left to do: no undo step.
        assert_eq!(old.reduce_thread_stacks(&[]).unwrap(), 0);
        assert!(old.undo());
        assert_eq!(*old.design(), before);
        // Only the given objects change; locked objects and shading stay as they are.
        let mut picked = engine_with(stacked_fills());
        let ids: Vec<ObjectId> = picked.design().objects.iter().map(|o| o.id).collect();
        let mut locked = picked.design().objects[0].clone();
        locked.locked = true;
        picked.apply(Command::UpdateObject { object: locked.clone() }).unwrap();
        picked.reduce_thread_stacks(&ids[..2]).unwrap();
        assert_eq!(picked.design().objects[0], locked);
        assert_eq!(picked.design().objects[2].underlay, Underlay::Auto, "not picked");
        assert_eq!(picked.design().objects[2].remove_overlaps, None, "not picked");
    }
}
