//! The sewing view: the design as the planner sees it (wave K4).
//!
//! Every planning call of the engine (the main pattern, previews, colorways, validation's
//! auto-sequence comparison, roster export) plans a **sewing view** instead of the raw design:
//!
//! - only visible objects that generated stitches, in sewing order;
//! - **guide objects** (OS-13) are left out — they never reach the planner, the auto-sequencer,
//!   colour blocks, thread usage or machine files;
//! - a **text object sewn in several threads** (per-letter / alternating colours, border or
//!   shadow threads, LT-10 / LT-17) is replaced by one *part* per thread run (see
//!   [`crate::generation`]): a copy of the text object with a derived id, the run's thread and
//!   the run's stitches. Only the last part keeps the text's connector; machine-function pins
//!   go to the part with the nearest needle drop; branch units list the parts instead of the
//!   text. The planner then plans colour changes between the parts like between any objects.
//!
//! A design with neither guides nor multi-thread text gets its own `Arc<Design>` and the
//! object stitches unchanged, so it plans bit for bit as before (D-45).

use crate::generation::{ThreadRun, split_runs};
use crate::{Engine, Generated};
use kasnak_core::{CmdKind, Connector, Design, Object, ObjectId, ObjectStitches};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// One visible object with its generation result and thread runs.
pub(crate) type Resolved = (Generated, Runs);

/// Thread runs of one generated object (`None` = sewn in its own thread).
pub(crate) type Runs = Option<Arc<Vec<ThreadRun>>>;

/// The design as planned (see the module docs).
#[derive(Clone)]
pub(crate) struct SewingView {
    /// The design to plan: the document itself, or a copy with text parts.
    pub design: Arc<Design>,
    /// Stitches of the sewn objects of `design`, in sewing order.
    pub stitches: Vec<Arc<ObjectStitches>>,
}

impl SewingView {
    /// Each sewn object with its stitches, in sewing order.
    pub fn objects(&self) -> Vec<(&Object, &ObjectStitches)> {
        let by_id: HashMap<ObjectId, &Object> = self.design.objects.iter().map(|o| (o.id, o)).collect();
        self.stitches.iter().filter_map(|s| by_id.get(&s.object).map(|o| (*o, s.as_ref()))).collect()
    }

    /// The stitches as references (planner input).
    pub fn refs(&self) -> Vec<&ObjectStitches> {
        self.stitches.iter().map(|s| s.as_ref()).collect()
    }
}

/// Id of part `k` of object `id`: derived deterministically, unique within `taken`.
fn part_id(id: ObjectId, k: usize, taken: &mut HashSet<ObjectId>) -> ObjectId {
    let mut salt = (k as u128 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15_f39c_c060_5ced_c834);
    loop {
        let candidate = ObjectId::from_u128(id.as_u128() ^ salt);
        if candidate != id && taken.insert(candidate) {
            return candidate;
        }
        salt = salt.rotate_left(17) ^ 0x5851_f42d_4c95_7f2d;
    }
}

/// Build the sewing view of `design` from its visible objects `objects` and their results.
pub(crate) fn view(design: &Arc<Design>, objects: &[&Object], results: Vec<Resolved>) -> SewingView {
    let mut sewn: Vec<(&Object, Arc<ObjectStitches>, Runs)> = Vec::new();
    for (o, (r, runs)) in objects.iter().zip(results) {
        if o.guide {
            continue;
        }
        if let Ok(s) = r {
            sewn.push((o, s, runs));
        }
    }
    if sewn.iter().all(|(_, _, runs)| runs.is_none()) {
        return SewingView {
            design: design.clone(),
            stitches: sewn.into_iter().map(|(_, s, _)| s).collect(),
        };
    }
    let mut next = (**design).clone();
    let mut taken: HashSet<ObjectId> = design.objects.iter().map(|o| o.id).collect();
    let mut stitches = Vec::with_capacity(sewn.len());
    let mut replaced: HashMap<ObjectId, Vec<Object>> = HashMap::new();
    for (o, s, runs) in sewn {
        let Some(runs) = runs else {
            stitches.push(s);
            continue;
        };
        let pieces: Vec<(usize, &[kasnak_core::StitchCmd])> = split_runs(&s.stitches, &runs)
            .into_iter()
            .filter(|(_, cmds)| cmds.iter().any(|c| c.kind == CmdKind::Stitch))
            .collect();
        let mut parts: Vec<Object> = Vec::with_capacity(pieces.len());
        for (k, (thread, cmds)) in pieces.iter().enumerate() {
            let mut part = o.clone();
            part.id = part_id(o.id, k, &mut taken);
            part.thread = *thread;
            part.pins.clear();
            if k + 1 < pieces.len() {
                part.connector = Connector::Auto;
            }
            stitches.push(Arc::new(ObjectStitches::new(part.id, cmds.to_vec())));
            parts.push(part);
        }
        // Pins go to the part with the nearest needle drop.
        for pin in &o.pins {
            let best = pieces
                .iter()
                .enumerate()
                .map(|(k, (_, cmds))| {
                    let d = cmds
                        .iter()
                        .filter(|c| c.kind == CmdKind::Stitch)
                        .map(|c| c.pos().dist(pin.at))
                        .fold(f64::INFINITY, f64::min);
                    (k, d)
                })
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(k, _)| k);
            if let Some(k) = best {
                parts[k].pins.push(pin.clone());
            }
        }
        replaced.insert(o.id, parts);
    }
    if !replaced.is_empty() {
        let ids: HashMap<ObjectId, Vec<ObjectId>> =
            replaced.iter().map(|(id, parts)| (*id, parts.iter().map(|p| p.id).collect())).collect();
        let objects = std::mem::take(&mut next.objects);
        for o in objects {
            match replaced.remove(&o.id) {
                Some(parts) => next.objects.extend(parts),
                None => next.objects.push(o),
            }
        }
        for b in &mut next.branches {
            b.members =
                b.members.iter().flat_map(|m| ids.get(m).cloned().unwrap_or_else(|| vec![*m])).collect();
        }
    }
    SewingView { design: Arc::new(next), stitches }
}

impl Engine {
    /// The sewing view of the current document (see the module docs).
    pub(crate) fn sewing_view(&mut self) -> SewingView {
        let design = self.design.clone();
        self.sewing_view_of(&design, false)
    }

    /// The sewing view of `design` (the document or a scratch copy of it; `preview` keeps
    /// generated misses in the preview cache, as [`Engine::preview_pattern`] does).
    pub(crate) fn sewing_view_of(&mut self, design: &Arc<Design>, preview: bool) -> SewingView {
        let machine = crate::profiles::machine_of(design);
        let fabric = crate::fabric_of(design);
        let visible: Vec<&Object> = design.objects.iter().filter(|o| o.visible).collect();
        let results = self.resolve_full(design, &visible, &machine, &fabric, preview);
        view(design, &visible, results)
    }
}
