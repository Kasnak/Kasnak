//! The design planner: connects objects, adds locks, trims, color changes and stops.

use crate::PlanContext;
use crate::locks::lock_points;
use crate::prepare::{EPS, Op, Prepared};
use crate::route::{CoverGrid, travel_stitches};
use crate::sequence::{Node, order_block, overlap_pairs};
use kasnak_core::{
    Anchor, CmdKind, Connector, Design, LockSettings, MachineProfile, Object, ObjectStitches, Point, Rect,
    Result, StitchCmd, StitchKind, StitchPattern, Thread,
};

/// Same-color gaps up to this length are connected with one direct stitch (mm).
pub const DIRECT_STITCH_MAX: f64 = 1.0;
/// Default longest stitch of a travel run (mm): the default of `DesignSettings::travel_length`
/// (SQ-07). The planner uses [`travel_length`].
pub const TRAVEL_STITCH_MAX: f64 = 2.5;

/// Planner options for [`crate::plan_with`]. [`crate::plan`] uses [`PlanOptions::for_design`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlanOptions {
    /// Sew same-thread connections longer than the travel threshold, and trims inside objects,
    /// as **hidden travel runs** when a path exists inside areas of objects sewn later or areas
    /// already sewn in the current color block (see `route.rs`); otherwise they stay jumps
    /// (+ trims).
    pub route_travel: bool,
    /// Within a color block, sew objects in the order that chains the nearest exits and entries
    /// (overlapping objects keep their relative order, so the look does not change).
    pub reorder_within_blocks: bool,
}

impl Default for PlanOptions {
    fn default() -> Self {
        PlanOptions { route_travel: true, reorder_within_blocks: true }
    }
}

impl PlanOptions {
    /// Defaults for a design: everything on, except reordering on caps (the built-in `cap`
    /// fabric or a user fabric made from it), whose centre-out sewing order is set by the user.
    pub fn for_design(design: &Design) -> PlanOptions {
        PlanOptions { reorder_within_blocks: !is_cap(design), ..PlanOptions::default() }
    }
}

/// True when the design is sewn on a cap frame (`FabricProfile::cap`).
pub fn is_cap(design: &Design) -> bool {
    let s = &design.settings;
    if let Some(f) = s.custom_fabric.as_ref().filter(|f| f.id == s.fabric) {
        return f.cap;
    }
    kasnak_core::defaults::fabric_by_id(&s.fabric).is_some_and(|f| f.cap)
}

/// Effective trim threshold: the design setting overrides the machine default.
pub fn trim_threshold(design: &Design, machine: &MachineProfile) -> f64 {
    match design.settings.trim_threshold {
        Some(t) if t.is_finite() && t >= 0.0 => t,
        _ if machine.trim_threshold.is_finite() && machine.trim_threshold >= 0.0 => machine.trim_threshold,
        _ => 2.0,
    }
}

/// Effective travel threshold (sanitised design setting).
pub fn travel_threshold(design: &Design) -> f64 {
    let t = design.settings.travel_threshold;
    if t.is_finite() && t >= 0.0 { t } else { kasnak_core::DesignSettings::default().travel_threshold }
}

/// Effective longest stitch of travel runs (SQ-07): `design.settings.travel_length`
/// (non-finite or ≤ 0 → [`TRAVEL_STITCH_MAX`]) clamped to the machine's stitch range
/// (`min_stitch`, at least 0.1 mm, up to `max_stitch`).
pub fn travel_length(design: &Design, machine: &MachineProfile) -> f64 {
    let t = design.settings.travel_length;
    let t = if t.is_finite() && t > 0.0 { t } else { TRAVEL_STITCH_MAX };
    let lo = if machine.min_stitch.is_finite() { machine.min_stitch.max(0.1) } else { 0.1 };
    let hi = if machine.max_stitch.is_finite() { machine.max_stitch.max(lo) } else { t.max(lo) };
    t.clamp(lo, hi)
}

/// Where the frame starts (SQ-11), when it is not the design origin: the planned stream always
/// starts at the origin (hoop centre), so `Auto` and `Centre` need nothing extra.
fn start_anchor(design: &Design) -> Option<Point> {
    match design.settings.start {
        Anchor::Point { at } if at.is_finite() => Some(at),
        _ => None,
    }
}

/// Where the frame goes after the last stitch (SQ-11); `None` = stays there (`Auto`).
fn end_anchor(design: &Design) -> Option<Point> {
    match design.settings.end {
        Anchor::Auto => None,
        Anchor::Centre => Some(Point::ZERO),
        Anchor::Point { at } => at.is_finite().then_some(at),
    }
}

/// Writes commands and tracks the machine state.
struct Emitter {
    out: Vec<StitchCmd>,
    /// Current frame position (the machine starts at the design origin).
    pos: Point,
    /// Thread is anchored in the fabric and was sewn since the last cut.
    live: bool,
    /// Shortest stitch the machine sews well (lock stitches respect it).
    min_stitch: f64,
    /// Commands before this index are never merged with a following jump (the move to a start
    /// anchor stays a move of its own).
    keep: usize,
}

impl Emitter {
    fn new(capacity: usize, min_stitch: f64) -> Self {
        Emitter { out: Vec::with_capacity(capacity), pos: Point::ZERO, live: false, min_stitch, keep: 0 }
    }

    /// A jump that later jumps do not replace (the move to the start anchor).
    fn anchor_jump(&mut self, p: Point) {
        self.jump(p);
        self.keep = self.out.len();
    }

    fn last_kind(&self) -> Option<CmdKind> {
        self.out.last().map(|c| c.kind)
    }

    fn stitch(&mut self, p: Point) {
        if !p.is_finite() {
            return;
        }
        if self.last_kind() == Some(CmdKind::Stitch) && self.pos.dist(p) < EPS {
            return;
        }
        self.out.push(StitchCmd::stitch(p));
        self.pos = p;
        self.live = true;
    }

    fn jump(&mut self, p: Point) {
        if !p.is_finite() || self.pos.dist(p) < EPS {
            return;
        }
        if self.last_kind() == Some(CmdKind::Jump) && self.out.len() > self.keep {
            self.out.pop();
        }
        self.out.push(StitchCmd::jump(p));
        self.pos = p;
    }

    fn op(&mut self, kind: CmdKind) {
        self.out.push(StitchCmd::new(self.pos.x, self.pos.y, kind));
    }

    fn trim(&mut self) {
        if self.live {
            self.op(CmdKind::Trim);
            self.live = false;
        }
    }

    /// Tie-off along the stitches sewn since `since` (index into `out`).
    fn tie_off(&mut self, locks: &LockSettings, since: usize) {
        if !locks.tie_off || !self.live {
            return;
        }
        let mut path: Vec<Point> = Vec::new();
        let mut len = 0.0;
        for c in self.out[since.min(self.out.len())..].iter().rev() {
            if c.kind != CmdKind::Stitch {
                break;
            }
            if let Some(q) = path.last() {
                len += q.dist(c.pos());
            }
            path.push(c.pos());
            if len > 25.0 {
                break;
            }
        }
        // The tie-off has its own shape (D-48); objects without one use the tie-in's.
        for p in lock_points(&path, &locks.tie_off_settings(), self.min_stitch).points {
            self.stitch(p);
        }
    }

    /// Needle drop at `chunk[0]` followed by tie-in stitches along the chunk. Returns the index
    /// of the chunk point to continue with (points covered by the lock are skipped).
    fn tie_in(&mut self, locks: &LockSettings, chunk: &[Point]) -> usize {
        self.stitch(chunk[0]);
        if !locks.tie_in {
            return 1;
        }
        let lock = lock_points(chunk, locks, self.min_stitch);
        for p in &lock.points {
            self.stitch(*p);
        }
        lock.resume
    }

    /// Cut the thread: tie-off (with `locks`, along stitches since `since`), then trim when
    /// the machine has a trimmer.
    fn cut(&mut self, locks: &LockSettings, since: usize, trimmer: bool) {
        self.tie_off(locks, since);
        if trimmer {
            self.trim();
        }
    }
}

/// One object ready for planning.
struct Item<'a> {
    /// The generator output (for overlap tests).
    cmds: &'a [StitchCmd],
    /// An area object (fill, satin, contour, applique, text) whose stitches hide travel runs.
    area: bool,
    stitches: Prepared,
    thread: Thread,
    locks: LockSettings,
    imported: bool,
    /// A text object (glyph objects joined by jumps by the engine).
    text: bool,
    reversible: bool,
    /// How to get to the next object (SQ-06).
    connector: Connector,
}

/// Sew a straight travel run from the current position towards `to` (stitches of at most
/// `max`). Only the points in between are sewn; the caller's next needle drop is `to`.
fn straight_travel(em: &mut Emitter, to: Point, max: f64) {
    let gap = em.pos.dist(to);
    let n = (gap / max).ceil().max(1.0) as usize;
    let from = em.pos;
    for k in 1..n {
        em.stitch(from.lerp(to, k as f64 / n as f64));
    }
}

fn distance_to(from: Option<Point>, to: Point) -> f64 {
    from.map_or(0.0, |p| p.dist(to))
}

/// Can an object be sewn backwards without changing how it looks? Open run-like objects
/// (running / bean stitch) without pinned entry/exit points and without stops.
pub(crate) fn is_reversible(object: Option<&Object>, prepared: &Prepared) -> bool {
    match object {
        Some(o) => {
            matches!(o.stitch, StitchKind::Run(_))
                && o.entry.is_none()
                && o.exit.is_none()
                && !prepared.has_stop()
                && prepared.entry().dist(prepared.exit()) >= EPS
        }
        None => false,
    }
}

/// Thread of an object (the first palette thread for unknown objects).
pub(crate) fn thread_for(design: &Design, object: Option<&Object>) -> Thread {
    match object {
        Some(o) => design.thread_of(o),
        None => design
            .palette
            .first()
            .cloned()
            .unwrap_or_else(|| Thread::new(kasnak_core::Rgb::new(0, 0, 0), "Black")),
    }
}

/// The colour blocks [`crate::plan`] makes from `objects`: for each block of the planned
/// pattern (`StitchPattern::threads[b]`), the indices into `objects` of the objects sewn in it,
/// in input order. Objects without a needle drop are in no block. Uses the planner's own rules
/// (consecutive objects with equal threads share a block; reordering within blocks never moves
/// an object to another block), so `color_blocks(..).len() == plan(..).threads.len()`.
pub fn color_blocks(design: &Design, objects: &[&ObjectStitches]) -> Vec<Vec<usize>> {
    let by_id: std::collections::HashMap<kasnak_core::ObjectId, &Object> =
        design.objects.iter().map(|o| (o.id, o)).collect();
    let mut blocks: Vec<Vec<usize>> = Vec::new();
    let mut last: Option<Thread> = None;
    for (i, os) in objects.iter().enumerate() {
        if Prepared::from_cmds(&os.stitches).is_none() {
            continue;
        }
        let thread = thread_for(design, by_id.get(&os.object).copied());
        match blocks.last_mut() {
            Some(b) if last.as_ref() == Some(&thread) => b.push(i),
            _ => {
                blocks.push(vec![i]);
                last = Some(thread);
            }
        }
    }
    blocks
}

pub(crate) fn plan_impl(
    design: &Design,
    objects: &[&ObjectStitches],
    ctx: &PlanContext,
    options: &PlanOptions,
) -> Result<StitchPattern> {
    let machine = ctx.machine;
    let trimmer = machine.trimmer;
    let trim_thr = trim_threshold(design, machine);
    let travel_thr = travel_threshold(design);
    let travel_len = travel_length(design, machine);
    let min_stitch = if machine.min_stitch.is_finite() { machine.min_stitch.max(0.0) } else { 0.0 };

    let by_id: std::collections::HashMap<kasnak_core::ObjectId, &Object> =
        design.objects.iter().map(|o| (o.id, o)).collect();
    let mut items: Vec<Item> = Vec::with_capacity(objects.len());
    let mut total = 0usize;
    for os in objects {
        let object = by_id.get(&os.object).copied();
        let Some(stitches) = Prepared::from_cmds(&os.stitches) else { continue };
        total += os.stitches.len();
        items.push(Item {
            cmds: &os.stitches,
            area: object.is_some_and(|o| {
                matches!(
                    o.stitch,
                    StitchKind::Fill(_)
                        | StitchKind::Satin(_)
                        | StitchKind::Contour(_)
                        | StitchKind::Applique(_)
                ) || matches!(o.shape, kasnak_core::Shape::Text(_))
            }),
            reversible: is_reversible(object, &stitches),
            stitches,
            thread: thread_for(design, object),
            locks: object.map(|o| o.locks.clone()).unwrap_or_default(),
            imported: object.is_some_and(|o| matches!(o.stitch, StitchKind::Imported)),
            text: object.is_some_and(|o| matches!(o.shape, kasnak_core::Shape::Text(_))),
            connector: object.map(|o| o.connector).unwrap_or_default(),
        });
    }

    if options.reorder_within_blocks {
        reorder_blocks(&mut items);
    }
    // Coverage of area objects for hidden travel runs (indices = final sewing order); built on
    // the first route attempt only.
    let grid: std::cell::OnceCell<Option<CoverGrid>> = std::cell::OnceCell::new();
    let routable = |gap: f64| options.route_travel && gap <= crate::route::MAX_STRAIGHT_MM;

    let mut em = Emitter::new(total + total / 8 + 16, min_stitch);
    let mut threads: Vec<Thread> = Vec::new();
    // Index into `em.out` where the previous object's body started, its lock settings and its
    // connector to this object.
    let mut prev: Option<(usize, LockSettings, Connector)> = None;
    // Index of the first item of the current color block.
    let mut block_start = 0usize;

    for i in 0..items.len() {
        // ---- orientation (entry / exit) -------------------------------------------------
        if items[i].reversible {
            let from = prev.as_ref().map(|_| em.pos);
            let look = |p: Point| -> f64 {
                match items.get(i + 1) {
                    Some(n) if n.reversible => p.dist(n.stitches.entry()).min(p.dist(n.stitches.exit())),
                    Some(n) => p.dist(n.stitches.entry()),
                    None => 0.0,
                }
            };
            let s = &items[i].stitches;
            let fwd = distance_to(from, s.entry()) + look(s.exit());
            let rev = distance_to(from, s.exit()) + look(s.entry());
            if rev + 1e-9 < fwd {
                items[i].stitches = items[i].stitches.reversed();
            }
        }
        let item = &items[i];
        let s = &item.stitches;
        let entry = s.entry();

        // ---- connection from the previous object --------------------------------------
        // `pending_tie_in`: the thread was cut (or this is the start), so the next needle
        // drop gets a tie-in. `skip_entry`: direct connection shorter than the machine
        // minimum stitch, so the entry needle drop is skipped.
        let mut skip_entry = false;
        let mut pending_tie_in = match &prev {
            None => {
                threads.push(item.thread.clone());
                block_start = i;
                if let Some(at) = start_anchor(design) {
                    // SQ-11: the frame moves to the start point first, then to the entry.
                    em.anchor_jump(at);
                }
                em.jump(entry);
                true
            }
            Some((prev_start, prev_locks, connector)) => {
                if threads.last() != Some(&item.thread) {
                    // Thread change: tie-off, trim, color change (whatever the connector: the
                    // thread is cut and the colour change pauses the machine anyway).
                    em.cut(prev_locks, *prev_start, trimmer);
                    em.op(CmdKind::ColorChange);
                    em.live = false;
                    threads.push(item.thread.clone());
                    block_start = i;
                    em.jump(entry);
                    true
                } else if !em.live {
                    // Thread already cut (e.g. after a stop): just move.
                    em.jump(entry);
                    true
                } else if matches!(connector, Connector::Trim | Connector::Stop) {
                    // SQ-06: tie off and trim (trimmer only), and pause for a stop.
                    em.cut(prev_locks, *prev_start, trimmer);
                    if *connector == Connector::Stop {
                        em.op(CmdKind::Stop);
                    }
                    em.jump(entry);
                    true
                } else {
                    let gap = em.pos.dist(entry);
                    if gap <= DIRECT_STITCH_MAX {
                        skip_entry = gap >= EPS && gap < min_stitch && s.chunks[0].len() > 1;
                        false
                    } else if gap <= travel_thr {
                        straight_travel(&mut em, entry, travel_len);
                        false
                    } else if let Some(path) = routable(gap)
                        .then(|| {
                            grid.get_or_init(|| build_grid(&items)).as_ref()?.route(
                                em.pos,
                                entry,
                                block_start,
                            )
                        })
                        .flatten()
                    {
                        // Hidden travel run through areas sewn later (or just sewn).
                        for p in travel_stitches(&path, travel_len, min_stitch.max(EPS)) {
                            em.stitch(p);
                        }
                        false
                    } else if *connector == Connector::Travel {
                        // SQ-06: no hidden way, travel anyway (a visible run, no trim).
                        straight_travel(&mut em, entry, travel_len);
                        false
                    } else {
                        // Jump; long jumps get locks and a trim. Without a trimmer the jump
                        // thread is cut by hand later, so the locks are still added.
                        let cut = gap >= trim_thr;
                        if cut {
                            em.cut(prev_locks, *prev_start, trimmer);
                        }
                        em.jump(entry);
                        cut
                    }
                }
            }
        };
        for _ in 0..s.leading_stops {
            if let Some((prev_start, prev_locks, _)) = &prev {
                em.cut(prev_locks, *prev_start, trimmer);
            }
            em.op(CmdKind::Stop);
            pending_tie_in = true;
        }

        // ---- object body ----------------------------------------------------------------
        let start = em.out.len();
        for (ci, chunk) in s.chunks.iter().enumerate() {
            let mut skip_first = ci == 0 && skip_entry;
            if ci > 0 {
                let ops = &s.connectors[ci - 1];
                let gap = em.pos.dist(chunk[0]);
                if ops.is_empty() && item.text && em.live && gap <= DIRECT_STITCH_MAX.max(travel_thr) {
                    // Joining glyph objects of one text: the connection lies over the just-sewn
                    // stitches, so sew it (direct stitch or travel run) instead of jumping.
                    straight_travel(&mut em, chunk[0], travel_len);
                    skip_first = gap >= EPS && gap < min_stitch && chunk.len() > 1;
                } else if let Some(path) = (!item.imported
                    && em.live
                    && gap > DIRECT_STITCH_MAX
                    && (ops.is_empty() && gap >= trim_thr || ops.as_slice() == [Op::Trim]))
                .then(|| {
                    routable(gap)
                        .then(|| {
                            grid.get_or_init(|| build_grid(&items)).as_ref()?.route(
                                em.pos,
                                chunk[0],
                                block_start,
                            )
                        })
                        .flatten()
                })
                .flatten()
                {
                    // A trim (or long jump) inside the object that can be hidden: travel through
                    // this object's area or areas sewn later instead of trimming.
                    for p in travel_stitches(&path, travel_len, min_stitch.max(EPS)) {
                        em.stitch(p);
                    }
                } else if ops.is_empty() {
                    // Plain jump inside the object: long jumps get a trim (except imported
                    // stitches, which are sewn as-is).
                    if !item.imported && gap >= trim_thr && em.live {
                        em.cut(&item.locks, start, trimmer);
                        pending_tie_in = true;
                    }
                    em.jump(chunk[0]);
                } else {
                    let mut trimmed = false;
                    for op in ops {
                        em.tie_off(&item.locks, start);
                        match op {
                            Op::Trim => {
                                em.trim();
                                trimmed = true;
                            }
                            Op::Stop => {
                                if trimmer && !trimmed {
                                    em.trim();
                                }
                                em.op(CmdKind::Stop);
                            }
                        }
                    }
                    pending_tie_in = true;
                    em.jump(chunk[0]);
                }
            }
            let rest = if pending_tie_in {
                let resume = em.tie_in(&item.locks, chunk);
                pending_tie_in = false;
                &chunk[resume.min(chunk.len())..]
            } else if skip_first {
                &chunk[1..]
            } else {
                &chunk[..]
            };
            for p in rest {
                em.stitch(*p);
            }
        }
        for _ in 0..s.trailing_stops {
            em.cut(&item.locks, start, trimmer);
            em.op(CmdKind::Stop);
        }
        prev = Some((start, item.locks.clone(), item.connector));
    }

    // The last object's connector is ignored: tie-off, trim, then (SQ-11) the move to the end
    // point.
    if let Some((prev_start, prev_locks, _)) = &prev {
        em.cut(prev_locks, *prev_start, trimmer);
        if let Some(at) = end_anchor(design) {
            em.jump(at);
        }
        em.op(CmdKind::End);
    }

    Ok(StitchPattern { commands: em.out, threads, name: design.meta.name.clone() })
}

/// Travel of an order: sum of gaps between consecutive objects, starting at `start`.
fn travel_of(items: &[&Item], start: Point) -> f64 {
    let mut pos = start;
    let mut total = 0.0;
    for it in items {
        total += pos.dist(it.stitches.entry());
        pos = it.stitches.exit();
    }
    total
}

/// Within every color block (a run of consecutive same-thread objects), sew the objects in the
/// order that chains the nearest exits and entries: nearest neighbour + 2-opt from the previous
/// block's exit, keeping the relative order of overlapping objects (same rules as
/// auto-sequence, so the look does not change). Kept only when it shortens the block's travel.
fn reorder_blocks(items: &mut Vec<Item>) {
    let mut slots: Vec<Option<Item>> = std::mem::take(items).into_iter().map(Some).collect();
    let n = slots.len();
    let mut pos = Point::ZERO;
    let mut i = 0;
    while i < n {
        let thread = slots[i].as_ref().map(|it| it.thread.clone());
        let mut j = i + 1;
        while j < n && slots[j].as_ref().map(|it| &it.thread) == thread.as_ref() {
            j += 1;
        }
        let block: Vec<Item> = slots[i..j].iter_mut().filter_map(Option::take).collect();
        let m = block.len();
        // Units: an object with an explicit connector (SQ-06) keeps its successor, so chains of
        // them move as one unit. Without explicit connectors every object is its own unit.
        let mut units: Vec<Vec<usize>> = Vec::with_capacity(m);
        for k in 0..m {
            match units.last_mut() {
                Some(u) if block[k - 1].connector != Connector::Auto => u.push(k),
                _ => units.push(vec![k]),
            }
        }
        let mut unit_of = vec![0usize; m];
        for (u, members) in units.iter().enumerate() {
            for &k in members {
                unit_of[k] = u;
            }
        }
        // The block's last object keeps its successor (the next block's first object) too: its
        // unit stays last.
        let pinned_last = j < n && m > 0 && block[m - 1].connector != Connector::Auto;
        let nu = units.len();
        let mut order: Vec<usize> = (0..nu).collect();
        if (2..=2000).contains(&nu) {
            let nodes: Vec<Node> = units
                .iter()
                .map(|u| {
                    let (first, last) = (&block[u[0]], &block[u[u.len() - 1]]);
                    Node {
                        color: 0,
                        entry: Some(first.stitches.entry()),
                        exit: Some(last.stitches.exit()),
                        reversible: u.len() == 1 && first.reversible,
                    }
                })
                .collect();
            // Only objects whose bounds touch another object's bounds can overlap; rasterize
            // just those.
            let bounds: Vec<Rect> = block
                .iter()
                .map(|it| Rect::from_points(it.stitches.chunks.iter().flatten().copied()).inflate(0.5))
                .collect();
            let touches = |x: &Rect, y: &Rect| {
                x.min.x <= y.max.x && y.min.x <= x.max.x && x.min.y <= y.max.y && y.min.y <= x.max.y
            };
            let cand: Vec<usize> =
                (0..m).filter(|&k| (0..m).any(|l| l != k && touches(&bounds[k], &bounds[l]))).collect();
            let cmds: Vec<&[StitchCmd]> = cand.iter().map(|&k| block[k].cmds).collect();
            // Overlapping objects keep their order; units are consecutive in the current order,
            // so the unit precedence stays acyclic.
            let mut preds: Vec<Vec<usize>> = vec![Vec::new(); nu];
            for (a, b) in overlap_pairs(&cmds) {
                let (ua, ub) = (unit_of[cand[a as usize]], unit_of[cand[b as usize]]);
                if ua != ub {
                    preds[ub].push(ua);
                }
            }
            if pinned_last {
                preds[nu - 1].extend(0..nu - 1);
            }
            let (seq, _flips, _end) = order_block(&nodes, &order, &preds, Some(pos));
            let current: Vec<&Item> = block.iter().collect();
            let proposed: Vec<&Item> =
                seq.iter().flat_map(|&u| units[u].iter().map(|&k| &block[k])).collect();
            if travel_of(&proposed, pos) + 1e-6 < travel_of(&current, pos) {
                order = seq;
            }
        }
        let mut block: Vec<Option<Item>> = block.into_iter().map(Some).collect();
        for u in order {
            for &k in &units[u] {
                if let Some(it) = block[k].take() {
                    pos = it.stitches.exit();
                    items.push(it);
                }
            }
        }
        i = j;
    }
}

/// Coverage grid of the area objects (indices = sewing order), or `None` without area objects.
fn build_grid(items: &[Item]) -> Option<CoverGrid> {
    if !items.iter().any(|it| it.area) {
        return None;
    }
    let mut b = Rect::EMPTY;
    for it in items {
        for c in &it.stitches.chunks {
            for p in c {
                b.include(*p);
            }
        }
    }
    CoverGrid::new(
        b,
        items.iter().enumerate().filter(|(_, it)| it.area).map(|(k, it)| (k, it.stitches.chunks.as_slice())),
    )
}
