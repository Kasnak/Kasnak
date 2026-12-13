//! The design planner: connects objects, adds locks, trims, color changes and stops.

use crate::PlanContext;
use crate::extras::{BASTING_STITCH, BastingRun, PlanExtras, basting_ring};
use crate::field::{Field, design_hoop};
use crate::locks::lock_points;
use crate::pins::apply_pins;
use crate::prepare::{EPS, Op, Prepared};
use crate::route::{CoverGrid, travel_stitches};
use crate::sequence::{Node, group_colors, order_block, overlap_pairs};
use crate::units::{LineGraph, RUN_ROUTE_DETOUR, RUN_ROUTE_MAX_MM, Redwork, unit_map};
use kasnak_core::{
    Anchor, Basting, CmdKind, Connector, Design, FunctionPin, LockSettings, MachineProfile, Object, ObjectId,
    ObjectStitches, PinKind, Point, Rect, Result, RunStyle, StitchCmd, StitchKind, StitchPattern, Thread,
};
use std::borrow::Cow;
use std::collections::HashMap;

/// Longest hidden travel with a detour between members of a branch unit (mm; D-40 allows 25).
pub const UNIT_ROUTE_MM: f64 = 60.0;
/// Longest detour of hidden travel inside a branch unit relative to the straight distance.
pub const UNIT_DETOUR: f64 = 4.0;

/// Same-color gaps up to this length are connected with one direct stitch (mm).
pub const DIRECT_STITCH_MAX: f64 = 1.0;
/// Default longest stitch of a travel run (mm): the default of `DesignSettings::travel_length`
/// (SQ-07). The planner uses [`travel_length`].
pub const TRAVEL_STITCH_MAX: f64 = 2.5;

/// Designs from this `defaults_version` on show travel only when it is short (see the crate
/// docs, "Defaults v6").
pub(crate) const HIDDEN_TRAVEL_VERSION: u32 = 6;
/// v6: the part of hidden travel that may show, in travel thresholds (v5: 2).
pub(crate) const V6_EXPOSED: f64 = 1.25;

/// The `edge` index of a route (`CoverGrid::route_within`): v6 passes over any stitching
/// (only [`V6_EXPOSED`] of it may show). Before v6 the block's first item index was compared
/// with sewing positions, which in effect allowed the same; kept for byte-identical plans.
fn route_edge(v6: bool, block_start: usize) -> usize {
    if v6 { 0 } else { block_start }
}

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
    cmds: Cow<'a, [StitchCmd]>,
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
    // ----- wave K5 (D-58, D-61); all "no effect" for designs without these features -----
    /// The object (`None` for planner-made runs and unknown ids).
    id: Option<ObjectId>,
    /// Function pins (SM-03), applied when the item is sewn.
    pins: Cow<'a, [FunctionPin]>,
    /// Branch sub-unit (SQ-09 / SQ-10): members of one sub-unit sew one after another.
    unit: Option<usize>,
    /// A plain single-pass running stitch (redwork routes; unit travel along its line).
    plain_run: bool,
    /// A running-stitch line (any style): v6 travel may run along it (`line_route`).
    line: bool,
    /// Appliqué (AP-06): how far outside its outline its cover hides what lies under it (mm).
    cover_hide: Option<f64>,
    /// Redwork route replacing the plain runs of a redwork sub-unit (rooted when sewn).
    redwork: Option<Redwork>,
    /// A planner-made run (basting `First`) after which the thread changes block.
    break_after: bool,
}

impl<'a> Item<'a> {
    /// A planner-made run (basting, registration mark) in `thread`.
    fn synthetic(points: Vec<Point>, thread: Thread, connector: Connector) -> Option<Item<'a>> {
        let stitches = Prepared::from_points(points)?;
        let cmds: Vec<StitchCmd> = stitches.chunks[0].iter().map(|p| StitchCmd::stitch(*p)).collect();
        Some(Item {
            cmds: Cow::Owned(cmds),
            area: false,
            stitches,
            thread,
            locks: LockSettings::default(),
            imported: false,
            text: false,
            reversible: false,
            connector,
            id: None,
            pins: Cow::Borrowed(&[]),
            unit: None,
            plain_run: false,
            line: false,
            cover_hide: None,
            redwork: None,
            break_after: false,
        })
    }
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
/// in sewing order (input order, or the colour grouping of defaults 6). Objects without a needle
/// drop are in no block. Uses the planner's own rules (consecutive objects with equal threads
/// share a block; reordering within blocks never moves an object to another block), so `color_blocks(..).len() == plan(..).threads.len()`.
///
/// With a basting run sewn `First` (HO-10) the plan starts with a block of its own in the first
/// block's thread; it is listed with the members of the first block (whose thread it uses).
pub fn color_blocks(design: &Design, objects: &[&ObjectStitches]) -> Vec<Vec<usize>> {
    let order: Vec<usize> = group_colors(design, objects).unwrap_or_else(|| (0..objects.len()).collect());
    let by_id: std::collections::HashMap<kasnak_core::ObjectId, &Object> =
        design.objects.iter().map(|o| (o.id, o)).collect();
    let mut blocks: Vec<Vec<usize>> = Vec::new();
    let mut last: Option<Thread> = None;
    for i in order {
        let os = objects[i];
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
    if design_basting(design) == Basting::First && !blocks.is_empty() {
        blocks.insert(0, blocks[0].clone());
    }
    blocks
}

/// The basting the planner adds on its own (HO-10): the design's setting for single-hoop
/// designs; multi-hoop designs are basted per hooping by the engine.
fn design_basting(design: &Design) -> Basting {
    if design.hoopings.is_empty() { design.settings.basting } else { Basting::Off }
}

/// The extras a design asks for by itself (basting around the design, inside its hoop), or
/// `None`.
fn design_extras(
    design: &Design,
    objects: &[&ObjectStitches],
    machine: &MachineProfile,
) -> Option<PlanExtras> {
    let when = design_basting(design);
    if when == Basting::Off {
        return None;
    }
    let bounds = Rect::from_points(
        objects
            .iter()
            .flat_map(|o| o.stitches.iter())
            .filter(|c| c.kind == CmdKind::Stitch && c.x.is_finite() && c.y.is_finite())
            .map(|c| c.pos()),
    );
    let field = design_hoop(design, machine).and_then(|h| Field::new(&h, Point::ZERO, 0.0));
    let stitch = if machine.max_stitch.is_finite() && machine.max_stitch > 1.0 {
        BASTING_STITCH.min(machine.max_stitch)
    } else {
        BASTING_STITCH
    };
    let ring = basting_ring(bounds, design.settings.basting_margin, stitch, field.as_ref());
    (!ring.is_empty()).then(|| PlanExtras { basting: Some(BastingRun { when, ring }), ..Default::default() })
}

pub(crate) fn plan_impl(
    design: &Design,
    objects: &[&ObjectStitches],
    ctx: &PlanContext,
    options: &PlanOptions,
    extras: Option<&PlanExtras>,
) -> Result<StitchPattern> {
    // Defaults 6: same-thread colour blocks joined where layering allows.
    let grouped: Vec<&ObjectStitches>;
    let objects = match group_colors(design, objects) {
        Some(order) => {
            grouped = order.into_iter().map(|i| objects[i]).collect();
            &grouped[..]
        }
        None => objects,
    };
    let own;
    let extras = match extras {
        Some(e) => Some(e).filter(|e| !e.is_empty()),
        None => {
            own = design_extras(design, objects, ctx.machine);
            own.as_ref()
        }
    };
    let units = !design.branches.is_empty();
    let with_units = plan_core(design, objects, ctx, options, extras, units)?;
    if units {
        // Units never cost production time (D-47): keep the plan of separate objects when it
        // has fewer trims — or, for appliqué batches, when the stops they save do not outweigh
        // the trims they add (a stop costs the operator about five trims, see the time model).
        let separate = plan_core(design, objects, ctx, options, extras, false)?;
        let cost = |p: &StitchPattern| p.trim_count() + 5 * p.stop_count();
        if cost(&separate) < cost(&with_units) {
            return Ok(separate);
        }
    }
    Ok(with_units)
}

/// Is `o` a plain single-pass running stitch (usable in redwork routes)?
fn is_plain_run(o: &Object) -> bool {
    matches!(&o.stitch, StitchKind::Run(r) if r.style == RunStyle::Plain && r.repeats <= 1 && r.passes <= 1)
        && matches!(o.shape, kasnak_core::Shape::Path { .. } | kasnak_core::Shape::Points { .. })
}

fn plan_core(
    design: &Design,
    objects: &[&ObjectStitches],
    ctx: &PlanContext,
    options: &PlanOptions,
    extras: Option<&PlanExtras>,
    use_units: bool,
) -> Result<StitchPattern> {
    let machine = ctx.machine;
    let trimmer = machine.trimmer;
    let trim_thr = trim_threshold(design, machine);
    let travel_thr = travel_threshold(design);
    let travel_len = travel_length(design, machine);
    let min_stitch = if machine.min_stitch.is_finite() { machine.min_stitch.max(0.0) } else { 0.0 };
    // Defaults v5 (D-67): no thread left lying, travel only where later stitching hides it.
    let v5 = design.settings.defaults_version >= 5;
    let v6 = design.settings.defaults_version >= HIDDEN_TRAVEL_VERSION;

    let by_id: std::collections::HashMap<kasnak_core::ObjectId, &Object> =
        design.objects.iter().map(|o| (o.id, o)).collect();
    let mut items: Vec<Item> = Vec::with_capacity(objects.len());
    let mut total = 0usize;
    for os in objects {
        let object = by_id.get(&os.object).copied();
        let Some(stitches) = Prepared::from_cmds(&os.stitches) else { continue };
        total += os.stitches.len();
        let pins: &[FunctionPin] = object.map(|o| o.pins.as_slice()).unwrap_or(&[]);
        items.push(Item {
            cmds: Cow::Borrowed(&os.stitches),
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
            id: Some(os.object),
            pins: Cow::Borrowed(pins),
            unit: None,
            plain_run: object.is_some_and(is_plain_run),
            line: object.is_some_and(|o| matches!(o.stitch, StitchKind::Run(_))),
            cover_hide: object.and_then(cover_hide),
            redwork: None,
            break_after: false,
        });
    }

    if use_units {
        assign_units(&mut items, design, min_stitch);
        gather_units(&mut items);
        batch_appliques(&mut items);
    }
    if options.reorder_within_blocks {
        reorder_blocks(&mut items);
    }
    if let Some(extras) = extras {
        add_extras(&mut items, extras);
    }
    // D-67: sewing position of each item's first needle drop (v5 travel hides only under
    // stitching sewn after it).
    let bases: Vec<usize> = if v5 {
        items
            .iter()
            .scan(0usize, |n, it| {
                let b = *n;
                *n += it.stitches.chunks.iter().map(Vec::len).sum::<usize>();
                Some(b)
            })
            .collect()
    } else {
        Vec::new()
    };
    // Coverage of area objects for hidden travel runs (indices = final sewing order, v5: sewing
    // positions); built on the first route attempt only.
    let grid: std::cell::OnceCell<Option<CoverGrid>> = std::cell::OnceCell::new();
    // Detour limits of hidden travel and how much of it may lie on stitching of the colour block
    // already sewn (v5: twice the travel threshold; travel over bare cloth stays within the
    // threshold itself, D-67).
    // v6: only V6_EXPOSED travel thresholds of it may show (on stitching of any colour).
    let (route_mm, detour, exposed_max) = if v6 {
        (crate::route::V5_ROUTE_MM, crate::route::V5_DETOUR, V6_EXPOSED * travel_thr)
    } else if v5 {
        (crate::route::V5_ROUTE_MM, crate::route::V5_DETOUR, 2.0 * travel_thr)
    } else {
        (crate::route::MAX_ROUTE_MM, crate::route::MAX_DETOUR, 0.0)
    };
    let routable = |gap: f64| options.route_travel && gap <= crate::route::MAX_STRAIGHT_MM;

    let mut em = Emitter::new(total + total / 8 + 16, min_stitch);
    let mut threads: Vec<Thread> = Vec::new();
    // Index into `em.out` where the previous object's body started, its lock settings and its
    // connector to this object.
    let mut prev: Option<(usize, LockSettings, Connector)> = None;
    // Index of the first item of the current color block.
    let mut block_start = 0usize;
    // K5: the previous item forces a colour change (basting `First`), the previous item's
    // branch sub-unit, and the run-line graphs of sub-units (built on first use).
    let mut force_change = false;
    let mut prev_unit: Option<usize> = None;
    let mut unit_graphs: HashMap<usize, Option<LineGraph>> = HashMap::new();
    // v6: the run lines sewn from each colour block on, by block start (built on first use).
    let mut line_graphs: HashMap<usize, Option<LineGraph>> = HashMap::new();
    let snap = min_stitch.max(0.3);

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
        // SQ-10: a redwork route starts (and ends) where it is nearest to the machine.
        if let Some(r) = &items[i].redwork {
            let circuits = r.rooted(em.pos);
            let n = circuits.len();
            items[i].stitches = Prepared {
                chunks: circuits,
                connectors: vec![Vec::new(); n - 1],
                leading_stops: 0,
                trailing_stops: 0,
            };
        }
        // SM-03: pinned functions split the stitches as they are sewn.
        let mut end_pin: Option<PinKind> = None;
        if !items[i].pins.is_empty() {
            let (pinned, end) = apply_pins(&items[i].stitches, &items[i].pins);
            items[i].stitches = pinned;
            end_pin = end;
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
                if threads.last() != Some(&item.thread) || force_change {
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
                    // Hidden travel runs over areas of the current block or later (v4), or under
                    // stitching sewn from now on, inside the block's stitched areas (v5, D-67).
                    let from = (if v5 { bases[i] } else { block_start }, route_edge(v6, block_start));
                    if gap <= DIRECT_STITCH_MAX {
                        skip_entry = gap >= EPS && gap < min_stitch && s.chunks[0].len() > 1;
                        false
                    } else if !v5 && gap <= travel_thr {
                        straight_travel(&mut em, entry, travel_len);
                        false
                    } else if let Some(path) = routable(gap)
                        .then(|| {
                            grid.get_or_init(|| build_grid(&items, v5.then_some(&bases), v6))
                                .as_ref()?
                                .route_within(em.pos, entry, from, route_mm, detour, exposed_max)
                        })
                        .flatten()
                    {
                        // Hidden travel run through areas sewn later (or just sewn).
                        for p in travel_stitches(&path, travel_len, min_stitch.max(EPS)) {
                            em.stitch(p);
                        }
                        false
                    } else if let Some(path) = item.unit.filter(|u| prev_unit == Some(*u)).and_then(|u| {
                        let grid = (options.route_travel && gap <= crate::route::MAX_STRAIGHT_MM)
                            .then(|| {
                                grid.get_or_init(|| build_grid(&items, v5.then_some(&bases), v6)).as_ref()
                            })
                            .flatten();
                        unit_route(grid, &mut unit_graphs, &items, u, em.pos, entry, from, exposed_max, snap)
                    }) {
                        // SQ-09: inside a branch unit, a longer hidden detour or travel along
                        // the unit's run lines (over their own needle holes).
                        for p in travel_stitches(&path, travel_len, min_stitch.max(EPS)) {
                            em.stitch(p);
                        }
                        false
                    } else if let Some(path) = v6
                        .then(|| line_route(&mut line_graphs, &items, block_start, em.pos, entry, snap))
                        .flatten()
                    {
                        // v6: along run lines still to be sewn (or of this thread, just sewn).
                        for p in travel_stitches(&path, travel_len, min_stitch.max(EPS)) {
                            em.stitch(p);
                        }
                        false
                    } else if *connector == Connector::Travel {
                        // SQ-06: no hidden way, travel anyway (a visible run, no trim).
                        straight_travel(&mut em, entry, travel_len);
                        false
                    } else if v5 && (gap <= travel_thr || gap < trim_thr) {
                        // D-67: too short to cut and no hidden way: a short travel stitch,
                        // locked on both sides (never a jump left lying on the fabric).
                        em.tie_off(prev_locks, *prev_start);
                        straight_travel(&mut em, entry, travel_len);
                        true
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
        // v5: sewing position of the next needle drop (D-67).
        let mut now = bases.get(i).copied().unwrap_or(0);
        for (ci, chunk) in s.chunks.iter().enumerate() {
            let mut skip_first = ci == 0 && skip_entry;
            if ci > 0 {
                now += s.chunks[ci - 1].len();
                let ops = &s.connectors[ci - 1];
                let gap = em.pos.dist(chunk[0]);
                // v5 sews every plain jump that is not cut (D-67).
                let sew_jump = v5 && ops.is_empty() && !item.imported && em.live;
                if ops.is_empty() && item.text && em.live && gap <= DIRECT_STITCH_MAX.max(travel_thr) {
                    // Joining glyph objects of one text: the connection lies over the just-sewn
                    // stitches, so sew it (direct stitch or travel run) instead of jumping.
                    straight_travel(&mut em, chunk[0], travel_len);
                    skip_first = gap >= EPS && gap < min_stitch && chunk.len() > 1;
                } else if let Some(path) = (!item.imported
                    && em.live
                    && gap > DIRECT_STITCH_MAX
                    && (ops.is_empty() && (v5 || gap >= trim_thr) || ops.as_slice() == [Op::Trim]))
                .then(|| {
                    routable(gap)
                        .then(|| {
                            grid.get_or_init(|| build_grid(&items, v5.then_some(&bases), v6))
                                .as_ref()?
                                .route_within(
                                    em.pos,
                                    chunk[0],
                                    (if v5 { now } else { block_start }, route_edge(v6, block_start)),
                                    route_mm,
                                    detour,
                                    exposed_max,
                                )
                        })
                        .flatten()
                        .or_else(|| {
                            v6.then(|| {
                                line_route(&mut line_graphs, &items, block_start, em.pos, chunk[0], snap)
                            })
                            .flatten()
                        })
                })
                .flatten()
                {
                    // A trim (or long jump) inside the object that can be hidden: travel through
                    // this object's area or areas sewn later instead of trimming.
                    for p in travel_stitches(&path, travel_len, min_stitch.max(EPS)) {
                        em.stitch(p);
                    }
                } else if sew_jump && gap <= DIRECT_STITCH_MAX {
                    // D-67: a direct stitch instead of a short jump.
                    skip_first = gap >= EPS && gap < min_stitch && chunk.len() > 1;
                } else if sew_jump && (gap <= travel_thr || gap < trim_thr) {
                    // D-67: too short to cut and no hidden way: a locked travel stitch.
                    em.tie_off(&item.locks, start);
                    straight_travel(&mut em, chunk[0], travel_len);
                    pending_tie_in = true;
                } else if ops.is_empty() {
                    // Plain jump inside the object: long jumps get a trim (except imported
                    // stitches, which are sewn as-is).
                    if !item.imported && gap >= trim_thr && em.live {
                        em.cut(&item.locks, start, trimmer);
                        pending_tie_in = true;
                    }
                    em.jump(chunk[0]);
                } else if ops.iter().all(|o| *o == Op::PinTieOff) {
                    // SM-03: pinned tie-off; the thread is not cut, sewing goes straight on.
                    em.tie_off(&item.locks, start);
                } else {
                    let mut trimmed = false;
                    for op in ops {
                        if *op == Op::PinTieOff {
                            // A trim or stop at the same stitch ties off anyway.
                            continue;
                        }
                        em.tie_off(&item.locks, start);
                        match op {
                            Op::Trim | Op::PinTrim => {
                                em.trim();
                                trimmed = true;
                            }
                            Op::Stop => {
                                if trimmer && !trimmed {
                                    em.trim();
                                }
                                em.op(CmdKind::Stop);
                            }
                            Op::PinTieOff => {}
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
        // SM-03: a pin at the last needle drop acts as the connection to the next object.
        let (locks, connector) = match end_pin {
            None => (item.locks.clone(), item.connector),
            Some(PinKind::Trim) => (item.locks.clone(), Connector::Trim),
            Some(PinKind::Stop) => (item.locks.clone(), Connector::Stop),
            Some(PinKind::TieOff) => {
                em.tie_off(&item.locks, start);
                (LockSettings { tie_off: false, ..item.locks.clone() }, item.connector)
            }
        };
        prev = Some((start, locks, connector));
        force_change = item.break_after;
        prev_unit = item.unit;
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
        // Gathered members of a branch unit (SQ-09) move as one unit too.
        let mut units: Vec<Vec<usize>> = Vec::with_capacity(m);
        for k in 0..m {
            match units.last_mut() {
                Some(u)
                    if block[k - 1].connector != Connector::Auto
                        || (block[k].unit.is_some() && block[k].unit == block[k - 1].unit) =>
                {
                    u.push(k)
                }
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
            let cmds: Vec<&[StitchCmd]> = cand.iter().map(|&k| block[k].cmds.as_ref()).collect();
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

/// v6: travel from `from` to `to` along the run lines of the colour block starting at item
/// `block_start` and of every later block, or `None`. Lines still to be sewn cover it; lines of the
/// block already sewn are the same thread, so it only doubles them (as redwork does).
fn line_route(
    graphs: &mut HashMap<usize, Option<LineGraph>>,
    items: &[Item],
    block_start: usize,
    from: Point,
    to: Point,
    snap: f64,
) -> Option<Vec<Point>> {
    let graph = graphs.entry(block_start).or_insert_with(|| {
        let lines: Vec<Vec<Point>> = items[block_start..]
            .iter()
            .filter(|it| it.line)
            .flat_map(|it| it.stitches.chunks.iter().cloned())
            .collect();
        let g = LineGraph::new(&lines, snap);
        (!g.is_empty()).then_some(g)
    });
    let limit = RUN_ROUTE_MAX_MM.min((RUN_ROUTE_DETOUR * from.dist(to)).max(25.0));
    graph.as_ref()?.route(from, to, limit)
}

/// Coverage grid of the area objects (indices = sewing order, or with `bases` the sewing
/// position of every needle drop, D-67), or `None` without area objects. `fine`: the v6 grid
/// ([`CoverGrid::with_cells`]).
fn build_grid(items: &[Item], bases: Option<&Vec<usize>>, fine: bool) -> Option<CoverGrid> {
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
    CoverGrid::with_cells(
        b,
        items
            .iter()
            .enumerate()
            .filter(|(_, it)| it.area)
            .map(|(k, it)| (bases.map_or(k, |b| b[k]), it.stitches.chunks.as_slice())),
        bases.is_some(),
        fine,
    )
}

// ----- wave K5: branch units, redwork, extras ------------------------------------------------

/// Give every member of a branch unit (D-61) its sub-unit: one per unit and colour block. The
/// plain runs of a redwork sub-unit are replaced by one route item at the first one's place.
fn assign_units(items: &mut Vec<Item>, design: &Design, min_stitch: f64) {
    let map = unit_map(design);
    if map.is_empty() {
        return;
    }
    let mut ids: HashMap<(usize, usize), usize> = HashMap::new();
    let mut redwork: Vec<usize> = Vec::new();
    let mut block = 0usize;
    for k in 0..items.len() {
        if k > 0 && items[k].thread != items[k - 1].thread {
            block += 1;
        }
        let Some(&u) = items[k].id.as_ref().and_then(|id| map.get(id)) else { continue };
        let n = ids.len();
        let sub = *ids.entry((u, block)).or_insert(n);
        if sub == n && design.branches[u].redwork {
            redwork.push(sub);
        }
        items[k].unit = Some(sub);
    }
    let snap = min_stitch.max(0.3);
    for sub in redwork {
        let members: Vec<usize> = (0..items.len())
            .filter(|&k| items[k].unit == Some(sub) && items[k].plain_run && !items[k].stitches.has_stop())
            .collect();
        let Some(&first) = members.first() else { continue };
        let lines: Vec<Vec<Point>> =
            members.iter().flat_map(|&k| items[k].stitches.chunks.iter().cloned()).collect();
        let Some(route) = Redwork::new(&lines, snap) else { continue };
        let rooted = route.rooted(items[first].stitches.entry());
        let n = rooted.len();
        let composite = Item {
            cmds: Cow::Owned(members.iter().flat_map(|&k| items[k].cmds.iter().copied()).collect()),
            area: false,
            stitches: Prepared {
                chunks: rooted,
                connectors: vec![Vec::new(); n - 1],
                leading_stops: 0,
                trailing_stops: 0,
            },
            thread: items[first].thread.clone(),
            locks: items[first].locks.clone(),
            imported: false,
            text: false,
            reversible: false,
            connector: Connector::Auto,
            id: items[first].id,
            pins: Cow::Owned(members.iter().flat_map(|&k| items[k].pins.iter().cloned()).collect()),
            unit: Some(sub),
            plain_run: true,
            line: true,
            cover_hide: None,
            redwork: Some(route),
            break_after: false,
        };
        let mut composite = Some(composite);
        let old = std::mem::take(items);
        for (k, it) in old.into_iter().enumerate() {
            if k == first {
                items.extend(composite.take());
            } else if !members.contains(&k) {
                items.push(it);
            }
        }
    }
}

/// Overlapping pairs `(a, b)`, `a < b`, of `block` (indices into it), with a bounding-box
/// prefilter (the same test as reordering).
fn block_overlaps(block: &[Item]) -> std::collections::HashSet<(usize, usize)> {
    let m = block.len();
    let bounds: Vec<Rect> = block
        .iter()
        .map(|it| Rect::from_points(it.stitches.chunks.iter().flatten().copied()).inflate(0.5))
        .collect();
    let touches = |x: &Rect, y: &Rect| {
        x.min.x <= y.max.x && y.min.x <= x.max.x && x.min.y <= y.max.y && y.min.y <= x.max.y
    };
    let cand: Vec<usize> =
        (0..m).filter(|&k| (0..m).any(|l| l != k && touches(&bounds[k], &bounds[l]))).collect();
    let cmds: Vec<&[StitchCmd]> = cand.iter().map(|&k| block[k].cmds.as_ref()).collect();
    overlap_pairs(&cmds).into_iter().map(|(a, b)| (cand[a as usize], cand[b as usize])).collect()
}

/// Sew the members of each sub-unit one after another (SQ-09): every sub-unit of a colour
/// block moves to its first member's place, in the order that chains them best, unless a
/// non-member between two members overlaps the later one (the layering would change); the
/// sub-unit is split there.
fn gather_units(items: &mut Vec<Item>) {
    if !items.iter().any(|it| it.unit.is_some()) {
        return;
    }
    let mut next_id = items.iter().filter_map(|it| it.unit).max().unwrap_or(0) + 1;
    let mut slots: Vec<Option<Item>> = std::mem::take(items).into_iter().map(Some).collect();
    let n = slots.len();
    let mut i = 0;
    while i < n {
        let thread = slots[i].as_ref().map(|it| it.thread.clone());
        let mut j = i + 1;
        while j < n && slots[j].as_ref().map(|it| &it.thread) == thread.as_ref() {
            j += 1;
        }
        let mut block: Vec<Item> = slots[i..j].iter_mut().filter_map(Option::take).collect();
        gather_block(&mut block, &mut next_id);
        items.extend(block);
        i = j;
    }
}

fn gather_block(block: &mut Vec<Item>, next_id: &mut usize) {
    let m = block.len();
    let mut subs: Vec<usize> = Vec::new();
    for it in block.iter() {
        if let Some(u) = it.unit
            && !subs.contains(&u)
        {
            subs.push(u);
        }
    }
    if !subs.iter().any(|&u| block.iter().filter(|it| it.unit == Some(u)).count() > 1) {
        return;
    }
    let ov = block_overlaps(block);
    // Groups of members (indices into `block`) that may sew together.
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for u in subs {
        let members: Vec<usize> = (0..m).filter(|&k| block[k].unit == Some(u)).collect();
        let mut sub_groups: Vec<Vec<usize>> = Vec::new();
        let mut cur = vec![members[0]];
        for &b in &members[1..] {
            let conflict = (cur[0] + 1..b).any(|x| block[x].unit != Some(u) && ov.contains(&(x, b)));
            if conflict {
                sub_groups.push(std::mem::replace(&mut cur, vec![b]));
            } else {
                cur.push(b);
            }
        }
        sub_groups.push(cur);
        // Every group after the first is a sub-unit of its own.
        for g in sub_groups.iter().skip(1) {
            let id = *next_id;
            *next_id += 1;
            for &k in g {
                block[k].unit = Some(id);
            }
        }
        groups.extend(sub_groups);
    }
    // Internal order of each group: nearest neighbour + 2-opt from its first member, members
    // that overlap keep their order, open runs may turn round.
    let mut order_of: HashMap<usize, Vec<usize>> = HashMap::new();
    for g in groups.iter().filter(|g| g.len() > 1) {
        let nodes: Vec<Node> = g
            .iter()
            .map(|&k| Node {
                color: 0,
                entry: Some(block[k].stitches.entry()),
                exit: Some(block[k].stitches.exit()),
                reversible: block[k].reversible,
            })
            .collect();
        let local: Vec<usize> = (0..g.len()).collect();
        let mut preds: Vec<Vec<usize>> = vec![Vec::new(); g.len()];
        for (a, &ka) in g.iter().enumerate() {
            for (b, &kb) in g.iter().enumerate().skip(a + 1) {
                if ov.contains(&(ka, kb)) {
                    preds[b].push(a);
                }
            }
        }
        let (seq, flips, _) = order_block(&nodes, &local, &preds, Some(block[g[0]].stitches.entry()));
        let ordered: Vec<usize> = seq.iter().map(|&s| g[s]).collect();
        for (pos, &s) in seq.iter().enumerate() {
            if flips[pos] && block[g[s]].reversible {
                let k = g[s];
                block[k].stitches = block[k].stitches.reversed();
            }
        }
        order_of.insert(g[0], ordered);
    }
    let skip: std::collections::HashSet<usize> =
        order_of.iter().flat_map(|(first, o)| o.iter().copied().filter(move |k| k != first)).collect();
    let mut slots: Vec<Option<Item>> = std::mem::take(block).into_iter().map(Some).collect();
    for k in 0..m {
        if let Some(order) = order_of.get(&k) {
            for &x in order {
                block.extend(slots[x].take());
            }
        } else if !skip.contains(&k) {
            block.extend(slots[k].take());
        }
    }
}

/// Put the planner-made runs around the objects: `lead` and the basting run first (in the
/// first object's thread), `tail` last (in the last object's thread).
fn add_extras(items: &mut Vec<Item>, extras: &PlanExtras) {
    let (Some(first), Some(last)) = (items.first(), items.last()) else { return };
    let (first_thread, last_thread, first_entry) =
        (first.thread.clone(), last.thread.clone(), first.stitches.entry());
    let mut head: Vec<Item> = extras
        .lead
        .iter()
        .filter_map(|mark| Item::synthetic(mark.clone(), first_thread.clone(), Connector::Auto))
        .collect();
    if let Some(b) = &extras.basting
        && b.when != Basting::Off
        && b.ring.len() >= 3
    {
        // Start (and end) where the design begins, so the move to the first object is short.
        let k = (0..b.ring.len())
            .min_by(|&x, &y| b.ring[x].dist(first_entry).total_cmp(&b.ring[y].dist(first_entry)))
            .unwrap_or(0);
        let mut pts: Vec<Point> = b.ring[k..].iter().chain(b.ring[..k].iter()).copied().collect();
        pts.push(b.ring[k]);
        let connector = if b.when == Basting::BeforeFirstStop { Connector::Stop } else { Connector::Auto };
        if let Some(mut it) = Item::synthetic(pts, first_thread.clone(), connector) {
            it.break_after = b.when == Basting::First;
            head.push(it);
        }
    }
    let tail: Vec<Item> = extras
        .tail
        .iter()
        .filter_map(|mark| Item::synthetic(mark.clone(), last_thread.clone(), Connector::Auto))
        .collect();
    items.splice(0..0, head);
    items.extend(tail);
}

/// How far outside an appliqué's outline its cover hides what lies under it (AP-06): half the
/// satin cover width less 0.3 mm; other covers hide nothing outside the fabric.
fn cover_hide(o: &Object) -> Option<f64> {
    match &o.stitch {
        StitchKind::Applique(a) => Some(match a.cover {
            kasnak_core::AppliqueCover::Satin if a.cover_width.is_finite() => {
                (a.cover_width / 2.0 - 0.3).max(0.0)
            }
            _ => 0.0,
        }),
        _ => None,
    }
}

/// An item's stitches split into stages at its stops: `(chunks, connectors)` per stage and the
/// connector that ends each stage but the last.
type Stages = (Vec<(Vec<Vec<Point>>, Vec<Vec<Op>>)>, Vec<Vec<Op>>);

fn stages(p: &Prepared) -> Stages {
    let mut out = vec![(vec![p.chunks[0].clone()], Vec::new())];
    let mut ends = Vec::new();
    for (ci, ops) in p.connectors.iter().enumerate() {
        if ops.contains(&Op::Stop) {
            ends.push(ops.clone());
            out.push((vec![p.chunks[ci + 1].clone()], Vec::new()));
        } else if let Some(last) = out.last_mut() {
            last.1.push(ops.clone());
            last.0.push(p.chunks[ci + 1].clone());
        }
    }
    (out, ends)
}

/// Even-odd point in rings.
fn in_rings(rings: &[Vec<Point>], q: Point) -> bool {
    let mut inside = false;
    for r in rings {
        let n = r.len();
        for i in 0..n {
            let (a, b) = (r[i], r[(i + 1) % n]);
            if (a.y > q.y) != (b.y > q.y) && q.x < a.x + (q.y - a.y) / (b.y - a.y) * (b.x - a.x) {
                inside = !inside;
            }
        }
    }
    inside
}

fn near_rings(rings: &[Vec<Point>], q: Point, d: f64) -> bool {
    rings.iter().any(|r| {
        (0..r.len()).any(|i| {
            let (a, b) = (r[i], r[(i + 1) % r.len()]);
            let ab = b - a;
            let l2 = ab.dot(ab);
            let t = if l2 > 0.0 { ((q - a).dot(ab) / l2).clamp(0.0, 1.0) } else { 0.0 };
            a.lerp(b, t).dist(q) <= d
        })
    })
}

/// Appliqué batching (AP-06): a sub-unit of appliqués with the same stages sews as one item —
/// every member's placement line, one stop, every tack-down, one stop, every cover. A lower
/// member's cover is dropped where a later (upper) member hides it: inside the upper piece's
/// placement line or within its satin cover's reach outside it.
fn batch_appliques(items: &mut Vec<Item>) {
    let mut k = 0;
    while k < items.len() {
        let Some(u) = items[k].unit else {
            k += 1;
            continue;
        };
        let mut end = k + 1;
        while end < items.len() && items[end].unit == Some(u) {
            end += 1;
        }
        let run = k..end;
        let all_applique = items[run.clone()].iter().all(|it| it.cover_hide.is_some() && it.pins.is_empty());
        let staged: Vec<Stages> = items[run.clone()].iter().map(|it| stages(&it.stitches)).collect();
        let count = staged[0].0.len();
        if end - k < 2 || !all_applique || count < 2 || staged.iter().any(|s| s.0.len() != count) {
            k = end;
            continue;
        }
        // Placement rings of every member (stage count − 3 with a cover, else the first).
        let placement = count.saturating_sub(3);
        let rings: Vec<Vec<Vec<Point>>> = staged.iter().map(|s| s.0[placement].0.clone()).collect();
        let hide: Vec<f64> = items[run.clone()].iter().map(|it| it.cover_hide.unwrap_or(0.0)).collect();
        let mut chunks: Vec<Vec<Point>> = Vec::new();
        let mut connectors: Vec<Vec<Op>> = Vec::new();
        for s in 0..count {
            let mut stage_started = false;
            for (m, st) in staged.iter().enumerate() {
                let (stage_chunks, stage_ops) = &st.0[s];
                // Covers (the last stage, when there is one) of lower members under upper ones.
                let hidden = |q: Point| {
                    count >= 3
                        && s == count - 1
                        && (m + 1..staged.len())
                            .any(|j| in_rings(&rings[j], q) || near_rings(&rings[j], q, hide[j]))
                };
                let mut pieces: Vec<Vec<Point>> = Vec::new();
                let mut ops_out: Vec<Vec<Op>> = Vec::new();
                for (ci, chunk) in stage_chunks.iter().enumerate() {
                    let mut cur: Vec<Point> = Vec::new();
                    let mut first_piece = true;
                    let mut flush = |cur: &mut Vec<Point>, first_piece: &mut bool| {
                        if cur.is_empty() {
                            return;
                        }
                        if !pieces.is_empty() {
                            ops_out.push(if *first_piece && ci > 0 {
                                stage_ops[ci - 1].clone()
                            } else {
                                Vec::new()
                            });
                        }
                        pieces.push(std::mem::take(cur));
                        *first_piece = false;
                    };
                    for &q in chunk {
                        if hidden(q) {
                            flush(&mut cur, &mut first_piece);
                        } else {
                            cur.push(q);
                        }
                    }
                    flush(&mut cur, &mut first_piece);
                }
                if pieces.is_empty() {
                    continue;
                }
                if !chunks.is_empty() {
                    // Between stages: the first member's stop; between members: a plain move.
                    connectors.push(if !stage_started && s > 0 {
                        staged[0].1[s - 1].clone()
                    } else {
                        Vec::new()
                    });
                }
                stage_started = true;
                chunks.extend(pieces);
                connectors.extend(ops_out);
            }
        }
        if chunks.is_empty() {
            k = end;
            continue;
        }
        let first = &items[k];
        let composite = Item {
            cmds: Cow::Owned(items[run.clone()].iter().flat_map(|it| it.cmds.iter().copied()).collect()),
            area: true,
            stitches: Prepared {
                chunks,
                connectors,
                leading_stops: first.stitches.leading_stops,
                trailing_stops: 0,
            },
            thread: first.thread.clone(),
            locks: first.locks.clone(),
            imported: false,
            text: false,
            reversible: false,
            connector: items[end - 1].connector,
            id: first.id,
            pins: Cow::Borrowed(&[]),
            unit: Some(u),
            plain_run: false,
            line: false,
            cover_hide: None,
            redwork: None,
            break_after: false,
        };
        items.splice(run, std::iter::once(composite));
        k += 1;
    }
}

/// Hidden travel between two members of sub-unit `unit` (SQ-09): through areas with the unit's
/// longer detour, else along the unit's run lines.
#[allow(clippy::too_many_arguments)]
fn unit_route(
    grid: Option<&CoverGrid>,
    graphs: &mut HashMap<usize, Option<LineGraph>>,
    items: &[Item],
    unit: usize,
    from: Point,
    to: Point,
    window: (usize, usize),
    max_exposed: f64,
    snap: f64,
) -> Option<Vec<Point>> {
    if let Some(path) =
        grid.and_then(|g| g.route_within(from, to, window, UNIT_ROUTE_MM, UNIT_DETOUR, max_exposed))
    {
        return Some(path);
    }
    let graph = graphs.entry(unit).or_insert_with(|| {
        let lines: Vec<Vec<Point>> = items
            .iter()
            .filter(|it| it.unit == Some(unit) && it.plain_run)
            .flat_map(|it| it.stitches.chunks.iter().cloned())
            .collect();
        let g = LineGraph::new(&lines, snap);
        (!g.is_empty()).then_some(g)
    });
    let limit = RUN_ROUTE_MAX_MM.min((RUN_ROUTE_DETOUR * from.dist(to)).max(25.0));
    graph.as_ref()?.route(from, to, limit)
}
