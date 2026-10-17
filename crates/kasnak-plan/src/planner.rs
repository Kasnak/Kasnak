//! The design planner: connects objects, adds locks, trims, color changes and stops.

use crate::PlanContext;
use crate::locks::lock_points;
use crate::prepare::{EPS, Op, Prepared};
use kasnak_core::{
    CmdKind, Design, LockSettings, MachineProfile, Object, ObjectStitches, Point, Result, StitchCmd,
    StitchKind, StitchPattern, Thread,
};

/// Same-color gaps up to this length are connected with one direct stitch (mm).
pub const DIRECT_STITCH_MAX: f64 = 1.0;
/// Longest stitch of a travel run (mm).
pub const TRAVEL_STITCH_MAX: f64 = 3.0;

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

/// Writes commands and tracks the machine state.
struct Emitter {
    out: Vec<StitchCmd>,
    /// Current frame position (the machine starts at the design origin).
    pos: Point,
    /// Thread is anchored in the fabric and was sewn since the last cut.
    live: bool,
    /// Shortest stitch the machine sews well (lock stitches respect it).
    min_stitch: f64,
}

impl Emitter {
    fn new(capacity: usize, min_stitch: f64) -> Self {
        Emitter { out: Vec::with_capacity(capacity), pos: Point::ZERO, live: false, min_stitch }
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
        if self.last_kind() == Some(CmdKind::Jump) {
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
        for p in lock_points(&path, locks, self.min_stitch).points {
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
struct Item {
    stitches: Prepared,
    thread: Thread,
    locks: LockSettings,
    imported: bool,
    /// A text object (glyph objects joined by jumps by the engine).
    text: bool,
    reversible: bool,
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

pub(crate) fn plan_impl(
    design: &Design,
    objects: &[&ObjectStitches],
    ctx: &PlanContext,
) -> Result<StitchPattern> {
    let machine = ctx.machine;
    let trimmer = machine.trimmer;
    let trim_thr = trim_threshold(design, machine);
    let travel_thr = travel_threshold(design);
    let min_stitch = if machine.min_stitch.is_finite() { machine.min_stitch.max(0.0) } else { 0.0 };

    let mut items: Vec<Item> = Vec::with_capacity(objects.len());
    let mut total = 0usize;
    for os in objects {
        let object = design.object(os.object);
        let Some(stitches) = Prepared::from_cmds(&os.stitches) else { continue };
        total += os.stitches.len();
        items.push(Item {
            reversible: is_reversible(object, &stitches),
            stitches,
            thread: thread_for(design, object),
            locks: object.map(|o| o.locks.clone()).unwrap_or_default(),
            imported: object.is_some_and(|o| matches!(o.stitch, StitchKind::Imported)),
            text: object.is_some_and(|o| matches!(o.shape, kasnak_core::Shape::Text(_))),
        });
    }

    let mut em = Emitter::new(total + total / 8 + 16, min_stitch);
    let mut threads: Vec<Thread> = Vec::new();
    // Index into `em.out` where the previous object's body started, and its lock settings.
    let mut prev: Option<(usize, LockSettings)> = None;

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
                em.jump(entry);
                true
            }
            Some((prev_start, prev_locks)) => {
                if threads.last() != Some(&item.thread) {
                    // Thread change: tie-off, trim, color change.
                    em.cut(prev_locks, *prev_start, trimmer);
                    em.op(CmdKind::ColorChange);
                    em.live = false;
                    threads.push(item.thread.clone());
                    em.jump(entry);
                    true
                } else if !em.live {
                    // Thread already cut (e.g. after a stop): just move.
                    em.jump(entry);
                    true
                } else {
                    let gap = em.pos.dist(entry);
                    if gap <= DIRECT_STITCH_MAX {
                        skip_entry = gap >= EPS && gap < min_stitch && s.chunks[0].len() > 1;
                        false
                    } else if gap <= travel_thr {
                        let n = (gap / TRAVEL_STITCH_MAX).ceil().max(1.0) as usize;
                        let from = em.pos;
                        for k in 1..n {
                            em.stitch(from.lerp(entry, k as f64 / n as f64));
                        }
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
            if let Some((prev_start, prev_locks)) = &prev {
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
                    let n = (gap / TRAVEL_STITCH_MAX).ceil().max(1.0) as usize;
                    let from = em.pos;
                    for k in 1..n {
                        em.stitch(from.lerp(chunk[0], k as f64 / n as f64));
                    }
                    skip_first = gap >= EPS && gap < min_stitch && chunk.len() > 1;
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
        prev = Some((start, item.locks.clone()));
    }

    if let Some((prev_start, prev_locks)) = &prev {
        em.cut(prev_locks, *prev_start, trimmer);
        em.op(CmdKind::End);
    }

    Ok(StitchPattern { commands: em.out, threads, name: design.meta.name.clone() })
}
