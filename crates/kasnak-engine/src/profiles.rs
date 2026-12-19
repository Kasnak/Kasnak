//! Profile and chart lookups of a design / session (D-44 user profiles, OU-03 user machines,
//! D-51 user thread charts).
//!
//! - **Machine:** the design's own copy of a user machine (`settings.custom_machine`) when
//!   `settings.machine` is its id, else the built-in profile with that id, else the first
//!   built-in one. A user machine's numbers are made safe ([`sanitize_machine`]) so a
//!   hand-edited file can neither break generation and planning nor hang a writer; the
//!   adjusted fields are reported by validation (`invalid_machine`).
//! - **Thread charts:** built-in charts first (built-in ids win on clashes), then the user's
//!   charts of this session ([`crate::Engine::set_user_charts`]).

use crate::{Engine, ThreadChart};
use kasnak_core::defaults::{builtin_machines, machine_by_id};
use kasnak_core::{Design, Hoop, MachineProfile};

/// Machine profile selected in a design (see the module docs).
pub(crate) fn machine_of(design: &Design) -> MachineProfile {
    let s = &design.settings;
    if let Some(m) = s.custom_machine.as_ref().filter(|m| m.id == s.machine) {
        return sanitize_machine(m).0;
    }
    machine_by_id(&s.machine).unwrap_or_else(|| builtin_machines().remove(0))
}

/// Is the design's machine id a built-in machine or its user machine?
pub(crate) fn machine_known(design: &Design) -> bool {
    let s = &design.settings;
    s.custom_machine.as_ref().is_some_and(|m| m.id == s.machine) || machine_by_id(&s.machine).is_some()
}

/// Fields of the design's selected user machine that had to be adjusted (empty for built-in
/// machines and for user machines with usable values).
pub(crate) fn machine_adjustments(design: &Design) -> Vec<&'static str> {
    let s = &design.settings;
    match s.custom_machine.as_ref().filter(|m| m.id == s.machine) {
        Some(m) => sanitize_machine(m).1,
        None => Vec::new(),
    }
}

/// Object-cache key of a machine: its id and every value the stitch generators read (a user
/// machine can be edited while keeping its id).
pub(crate) fn machine_cache_key(m: &MachineProfile) -> String {
    format!("{}|{:?}|{:?}|{:?}", m.id, m.max_stitch, m.min_stitch, m.trim_threshold)
}

/// Longest stitch a user machine may declare (mm); the generators use the same range.
const MAX_STITCH_RANGE: (f64, f64) = (1.0, 50.0);
/// Range of a user machine's trim threshold (mm).
const TRIM_THRESHOLD_RANGE: (f64, f64) = (0.1, 1000.0);
/// Range of a user machine's longest frame move (mm).
const MAX_JUMP_RANGE: (f64, f64) = (1.0, 1000.0);

/// A machine profile with safe numbers, and the names of the fields that were changed:
/// `max_stitch` 1–50 mm (else 7), `min_stitch` 0 – `max_stitch / 4` (else 0.3),
/// `trim_threshold` 0.1–1000 mm (else 2), `max_jump` 1–1000 mm (else 12.1), `needles` ≥ 1.
/// The same ranges the stitch generators clamp to, so generation, planning, the time model,
/// validation and the writers all see the same machine.
pub fn sanitize_machine(m: &MachineProfile) -> (MachineProfile, Vec<&'static str>) {
    let mut out = m.clone();
    let mut changed = Vec::new();
    let mut fix = |v: &mut f64, (lo, hi): (f64, f64), fallback: f64, name: &'static str| {
        let next = if v.is_finite() { v.clamp(lo, hi) } else { fallback };
        if next.to_bits() != v.to_bits() {
            *v = next;
            changed.push(name);
        }
    };
    fix(&mut out.max_stitch, MAX_STITCH_RANGE, 7.0, "max_stitch");
    let max_stitch = out.max_stitch;
    fix(&mut out.min_stitch, (0.0, max_stitch / 4.0), 0.3_f64.min(max_stitch / 4.0), "min_stitch");
    fix(&mut out.trim_threshold, TRIM_THRESHOLD_RANGE, 2.0, "trim_threshold");
    fix(&mut out.max_jump, MAX_JUMP_RANGE, 12.1, "max_jump");
    if out.needles == 0 {
        out.needles = 1;
        changed.push("needles");
    }
    (out, changed)
}

/// Can a hoop hold a design (finite, positive size)?
fn hoop_usable(h: &Hoop) -> bool {
    h.width.is_finite() && h.height.is_finite() && h.width > 0.0 && h.height > 0.0
}

/// The hoop a design is checked against (and shown in): the chosen hoop — the design's user
/// hoop when `settings.hoop` is its id and it has a usable size, else the machine hoop with
/// that id — or, when none is chosen or the id is unknown, the machine's default hoop
/// (`hoops[0]`). The same rule as validation (`hoop_too_small`).
pub(crate) fn hoop_of(design: &Design, machine: &MachineProfile) -> Option<Hoop> {
    let s = &design.settings;
    let selected = s.hoop.as_ref();
    let found = match s.custom_hoop.as_ref().filter(|c| Some(&c.id) == selected) {
        Some(c) => Some(c).filter(|c| hoop_usable(c)),
        None => selected.and_then(|id| machine.hoops.iter().find(|h| &h.id == id)),
    };
    found.or_else(|| machine.hoops.first()).cloned()
}

impl Engine {
    /// The hoop the design is checked against: the chosen hoop (user hoop included, D-44), else
    /// the machine's default hoop. `None` only for a machine without hoops.
    pub fn hoop(&self) -> Option<Hoop> {
        let _maths = self.maths();
        hoop_of(&self.design, &machine_of(&self.design))
    }

    /// Replace the user's thread charts of this session (CO-05, D-51). They are not part of
    /// the design (not saved, not undoable) and survive opening other documents. Every call
    /// that takes a chart id also finds them (auto-digitize `thread_chart`, machine import
    /// `thread_chart`, [`Engine::all_thread_charts`]); a built-in chart wins when ids clash.
    pub fn set_user_charts(&mut self, charts: Vec<ThreadChart>) {
        let _maths = self.maths();
        self.user_charts = charts;
    }

    /// The user's thread charts of this session (as given to [`Engine::set_user_charts`]).
    pub fn user_charts(&self) -> &[ThreadChart] {
        let _maths = self.maths();
        &self.user_charts
    }

    /// The thread chart with this id: a built-in chart, else a user chart of this session.
    pub fn thread_chart(&self, id: &str) -> Option<ThreadChart> {
        let _maths = self.maths();
        find_chart(id, &self.user_charts)
    }

    /// Built-in charts followed by the user's charts (user charts whose id clashes with a
    /// built-in chart, or repeats an earlier user chart, are left out).
    pub fn all_thread_charts(&self) -> Vec<ThreadChart> {
        let _maths = self.maths();
        let mut all = kasnak_threads::builtin_charts();
        for c in &self.user_charts {
            if !all.iter().any(|b| b.id == c.id) {
                all.push(c.clone());
            }
        }
        all
    }
}

/// A chart by id: built-in charts first (they win on clashes), then `user` charts.
pub fn find_chart(id: &str, user: &[ThreadChart]) -> Option<ThreadChart> {
    let id = id.trim();
    if id.is_empty() {
        return None;
    }
    kasnak_threads::find_chart(id, user)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every built-in machine (MA-01 data file) is usable as it is: numbers the engine keeps,
    /// formats Kasnak writes, hoops of 20–1500 mm with unique ids, a known class.
    #[test]
    fn builtin_machines_are_usable() {
        for m in builtin_machines() {
            assert!(sanitize_machine(&m).1.is_empty(), "{}: {:?}", m.id, sanitize_machine(&m).1);
            let writes =
                |f: &String| kasnak_formats::Format::from_extension(f).is_some_and(|f| f.can_write());
            assert!(
                !m.formats.is_empty() && m.formats.iter().all(writes),
                "{}: formats {:?}",
                m.id,
                m.formats
            );
            assert!(!m.hoops.is_empty(), "{}: no hoop", m.id);
            let mut ids = std::collections::HashSet::new();
            for h in &m.hoops {
                let ok = |v: f64| (20.0..=1500.0).contains(&v);
                assert!(ok(h.width) && ok(h.height) && ids.insert(&h.id), "{}: hoop {}", m.id, h.id);
            }
            let classes = ["home", "home-multi", "commercial", "industrial"];
            assert!(m.class.as_deref().is_none_or(|c| classes.contains(&c)), "{}: class {:?}", m.id, m.class);
        }
    }
}
