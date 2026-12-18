//! Simplify design (wave Z, D-66): fewer threads, no tiny details, fewer trims. Pure: returns
//! commands and totals; see `EngineApi.simplifyDesign` in packages/engine-api.
//!
//! The steps run on a scratch copy of the design, in this order, each step's commands applied
//! before the next one looks (so the commands apply cleanly as one batch):
//! 1. **Details** (`min_detail_mm`): visible, unlocked objects whose stitches are smaller than
//!    the size in both directions are removed.
//! 2. **Threads** (`threads`): the two used palette slots with the closest colours (CIEDE2000)
//!    become one, keeping the slot that sews more stitches, until that many remain. Objects
//!    change slot (text colours too); the palette itself is kept.
//! 3. **Connect** (`connect_mm`): sets `settings.travel_threshold`.
//! 4. **Group threads**: the auto-sequence order (`kasnak_plan::auto_sequence`, which keeps
//!    overlapping objects in their order).
//! 5. **Unite** (`same_type` / `all`): touching closed shapes of one thread (tatami, contour,
//!    stipple, open, motif and cross fills; `same_type`: of the same stitch type) become their
//!    top object with the union outline, like Weld (AR-09). A group never grows past an object
//!    sewn between its members that overlaps it, so the layering stays. Locked objects, objects
//!    with an envelope and members of linked copies or branch units are left alone.
//!
//! Totals are those of the planned patterns (spools, colour changes, trims, needle drops) with
//! the stats time model ([`TimeModel`]).

use crate::profiles::machine_of;
use crate::shaping::{FLATTEN_TOLERANCE, polygons_to_path};
use crate::stats::TimeModel;
use crate::{Engine, apply_command, fabric_of, plan_design};
use kasnak_core::{
    Command, Design, Object, ObjectId, ObjectStitches, Rect, Result, Shape, StitchKind, StitchPattern, Thread,
};
use kasnak_geom::Polygon;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Which touching shapes "Simplify design" unites.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unite {
    #[default]
    None,
    /// Only shapes sewn with the same stitch type.
    SameType,
    All,
}

/// Options of [`Engine::simplify_design`]; a missing field leaves that aspect alone.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SimplifyOptions {
    /// Merge the most alike threads until this many remain (at least 1).
    pub threads: Option<usize>,
    /// Remove objects smaller than this in both directions (mm).
    pub min_detail_mm: Option<f64>,
    /// Sew same-colour gaps up to this length instead of trimming (`travel_threshold`, mm).
    pub connect_mm: Option<f64>,
    /// Sew each thread together (auto-sequence).
    pub group_threads: bool,
    pub unite: Unite,
}

/// Production totals of a planned design.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SimplifyTotals {
    /// Different threads (spools).
    pub threads: usize,
    pub color_changes: usize,
    pub trims: usize,
    /// Needle drops.
    pub stitches: usize,
    /// Sewing time (s), the stats time model.
    pub time_s: f64,
}

/// What "Simplify design" would do: apply `commands` as one batch (empty = nothing to do).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SimplifyResult {
    pub before: SimplifyTotals,
    pub after: SimplifyTotals,
    pub commands: Vec<Command>,
}

fn totals(p: &StitchPattern, design: &Design) -> SimplifyTotals {
    let mut spools: Vec<&Thread> = Vec::new();
    for t in &p.threads {
        if !spools.contains(&t) {
            spools.push(t);
        }
    }
    SimplifyTotals {
        threads: spools.len(),
        color_changes: p.color_change_count(),
        trims: p.trim_count(),
        stitches: p.stitch_count(),
        time_s: TimeModel::for_machine(&machine_of(design)).estimate(p),
    }
}

/// Apply `cmd` to the scratch design and keep it.
fn step(scratch: &mut Design, commands: &mut Vec<Command>, cmd: Command) -> Result<()> {
    apply_command(scratch, cmd.clone())?;
    commands.push(cmd);
    Ok(())
}

/// Every palette slot an object sews with: its thread, the tartan stripe and satin lane threads
/// and, for text, the letter, alternate, border and shadow threads.
fn slots_mut(o: &mut Object) -> Vec<&mut usize> {
    let mut v = vec![&mut o.thread];
    match &mut o.stitch {
        StitchKind::Tartan(p) => v.extend(p.sett.iter_mut().map(|s| &mut s.thread)),
        StitchKind::Satin(p) => v.extend(p.lanes.iter_mut().map(|l| &mut l.thread)),
        _ => {}
    }
    if let Shape::Text(t) = &mut o.shape {
        v.extend(t.alternate_threads.iter_mut());
        v.extend(t.glyph_overrides.iter_mut().filter_map(|g| g.thread.as_mut()));
        v.extend(t.border.as_mut().and_then(|b| b.thread.as_mut()));
        v.extend(t.shadow.as_mut().and_then(|s| s.thread.as_mut()));
    }
    v
}

fn overlaps(a: &Rect, b: &Rect) -> bool {
    !a.is_empty()
        && !b.is_empty()
        && a.min.x <= b.max.x
        && b.min.x <= a.max.x
        && a.min.y <= b.max.y
        && b.min.y <= a.max.y
}

/// Shapes "unite" may merge: closed paths sewn with a fill.
fn unitable(o: &Object) -> bool {
    !o.locked
        && o.envelope.is_none()
        && matches!(&o.shape, Shape::Path { path } if path.is_closed())
        && matches!(
            o.stitch,
            StitchKind::Fill(_)
                | StitchKind::Contour(_)
                | StitchKind::Stipple(_)
                | StitchKind::Ripple(_)
                | StitchKind::OpenFill(_)
                | StitchKind::MotifFill(_)
                | StitchKind::Cross(_)
        )
}

/// A run of touching shapes being united (indices into the sewn objects, in sewing order).
struct Unit {
    members: Vec<usize>,
    polys: Vec<Polygon>,
    bounds: Rect,
    thread: usize,
    kind: &'static str,
    /// False once an object it does not hold was sewn over it.
    open: bool,
}

impl Engine {
    /// "Simplify design" (wave Z, D-66; see the module docs): the commands that would simplify
    /// the current design and its totals before and after. Changes nothing (only the stitch
    /// caches); apply `commands` as one batch.
    pub fn simplify_design(&mut self, opts: &SimplifyOptions) -> Result<SimplifyResult> {
        let _maths = self.maths();
        let before = totals(&*self.stitch_pattern()?, &self.design);
        let mut scratch = (*self.design).clone();
        let mut commands = Vec::new();
        let (machine, fabric) = (machine_of(&scratch), fabric_of(&scratch));

        if let Some(m) = opts.min_detail_mm.filter(|m| m.is_finite() && *m > 0.0) {
            let objects: Vec<&Object> =
                scratch.objects.iter().filter(|o| o.visible && !o.guide && !o.locked).collect();
            let results = self.resolve_in(&scratch, &objects, &machine, &fabric, true);
            let ids: Vec<ObjectId> = objects
                .iter()
                .zip(&results)
                .filter(|(_, r)| {
                    r.as_ref().is_ok_and(|s| {
                        let b = s.bounds();
                        !b.is_empty() && b.width() < m && b.height() < m
                    })
                })
                .map(|(o, _)| o.id)
                .collect();
            if !ids.is_empty() {
                step(&mut scratch, &mut commands, Command::RemoveObjects { ids })?;
            }
        }

        if let Some(n) = opts.threads {
            let n = n.max(1);
            let mut sewn: HashMap<usize, usize> =
                self.thread_usage()?.into_iter().map(|u| (u.thread, u.stitches)).collect();
            let mut used: Vec<usize> = Vec::new();
            for o in scratch.objects.iter().filter(|o| o.visible && !o.guide) {
                for s in slots_mut(&mut o.clone()) {
                    if *s < scratch.palette.len() && !used.contains(s) {
                        used.push(*s);
                    }
                }
            }
            let mut to: Vec<usize> = (0..scratch.palette.len()).collect();
            while used.len() > n {
                let mut best: Option<(f64, usize, usize)> = None;
                for (i, &a) in used.iter().enumerate() {
                    for &b in &used[i + 1..] {
                        let d = kasnak_threads::ciede2000(scratch.palette[a].color, scratch.palette[b].color);
                        if best.is_none_or(|(bd, _, _)| d < bd) {
                            best = Some((d, a, b));
                        }
                    }
                }
                let Some((_, a, b)) = best else { break };
                let count = |s: usize| sewn.get(&s).copied().unwrap_or(0);
                let (keep, lose) = if count(b) > count(a) { (b, a) } else { (a, b) };
                let lost = count(lose);
                to.iter_mut().filter(|t| **t == lose).for_each(|t| *t = keep);
                *sewn.entry(keep).or_insert(0) += lost;
                used.retain(|&s| s != lose);
            }
            let mut changed = Vec::new();
            for o in &scratch.objects {
                let mut c = o.clone();
                for s in slots_mut(&mut c) {
                    *s = to.get(*s).copied().unwrap_or(*s);
                }
                if c != *o {
                    changed.push(Command::UpdateObject { object: c });
                }
            }
            for cmd in changed {
                step(&mut scratch, &mut commands, cmd)?;
            }
        }

        if let Some(c) = opts.connect_mm.filter(|c| c.is_finite() && *c >= 0.0)
            && c != scratch.settings.travel_threshold
        {
            let mut settings = scratch.settings.clone();
            settings.travel_threshold = c;
            step(&mut scratch, &mut commands, Command::SetSettings { settings })?;
        }

        if opts.group_threads {
            // As `Engine::auto_sequence`: guides never sew and keep their place.
            let visible: Vec<&Object> = scratch.objects.iter().filter(|o| o.visible).collect();
            let results = self.resolve_in(&scratch, &visible, &machine, &fabric, true);
            let ok: Vec<&ObjectStitches> = visible
                .iter()
                .zip(&results)
                .filter(|(o, _)| !o.guide)
                .filter_map(|(_, r)| r.as_ref().ok().map(|a| a.as_ref()))
                .collect();
            let order = kasnak_plan::auto_sequence(&scratch, &ok);
            if order != scratch.objects.iter().map(|o| o.id).collect::<Vec<_>>() {
                step(&mut scratch, &mut commands, Command::Reorder { ids: order })?;
            }
        }

        if opts.unite != Unite::None {
            let tied: HashSet<ObjectId> = scratch
                .links
                .iter()
                .flat_map(|l| std::iter::once(l.source).chain(l.copies.iter().copied()))
                .chain(scratch.branches.iter().flat_map(|b| b.members.iter().copied()))
                .collect();
            let sewn: Vec<&Object> = scratch.objects.iter().filter(|o| o.visible && !o.guide).collect();
            let results = self.resolve_in(&scratch, &sewn, &machine, &fabric, true);
            let mut units: Vec<Unit> = Vec::new();
            for (k, (o, r)) in sewn.iter().zip(&results).enumerate() {
                let b = r.as_ref().map(|s| s.bounds()).unwrap_or(Rect::EMPTY);
                let polys = (unitable(o) && !tied.contains(&o.id)).then(|| {
                    let Shape::Path { path } = &o.shape else { return Vec::new() };
                    kasnak_geom::polygons_from_path(&path.transform(&o.transform), FLATTEN_TOLERANCE)
                });
                let mut joined = None;
                if let Some(p) = polys.as_ref().filter(|p| !p.is_empty()) {
                    for (i, u) in units.iter_mut().enumerate() {
                        let same =
                            u.thread == o.thread && (opts.unite == Unite::All || u.kind == o.stitch.name());
                        if !u.open || !same || !overlaps(&u.bounds, &b) {
                            continue;
                        }
                        // Touching or overlapping: the union has fewer islands than the parts.
                        let union = kasnak_geom::union(&u.polys, p);
                        if union.len() < u.polys.len() + p.len() {
                            u.polys = union;
                            u.members.push(k);
                            u.bounds = u.bounds.union(&b);
                            joined = Some(i);
                            break;
                        }
                    }
                }
                // Members of a unit move up to its top object: never past an object over them.
                for (i, u) in units.iter_mut().enumerate() {
                    if Some(i) != joined && overlaps(&u.bounds, &b) {
                        u.open = false;
                    }
                }
                if let (None, Some(p)) = (joined, polys.filter(|p| !p.is_empty())) {
                    units.push(Unit {
                        members: vec![k],
                        polys: p,
                        bounds: b,
                        thread: o.thread,
                        kind: o.stitch.name(),
                        open: true,
                    });
                }
            }
            let mut updates = Vec::new();
            let mut removed = Vec::new();
            for u in units.iter().filter(|u| u.members.len() > 1) {
                let top = sewn[*u.members.last().unwrap_or(&0)];
                let Some(inverse) = top.transform.inverse() else { continue };
                let mut object = top.clone();
                object.shape = Shape::Path { path: polygons_to_path(&u.polys).transform(&inverse) };
                updates.push(Command::UpdateObject { object });
                removed.extend(u.members[..u.members.len() - 1].iter().map(|&k| sewn[k].id));
            }
            if !removed.is_empty() {
                for cmd in updates {
                    step(&mut scratch, &mut commands, cmd)?;
                }
                step(&mut scratch, &mut commands, Command::RemoveObjects { ids: removed })?;
            }
        }

        let after = if commands.is_empty() {
            before.clone()
        } else {
            let view = self.sewing_view_of(&Arc::new(scratch.clone()), true);
            totals(&plan_design(&view.design, &view.stitches)?, &scratch)
        };
        Ok(SimplifyResult { before, after, commands })
    }
}
