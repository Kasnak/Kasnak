//! Wave K5 decorative tools, mirroring the app (`packages/ui/src/decor/`):
//! - `edit_links`: linked copies (AR-18 mirror, AR-19 wreath / kaleidoscope, AR-20 array;
//!   D-59) — copies are clones placed with `kasnak_engine::links`, inserted right after their
//!   source; the engine keeps them in sync with the source after every command;
//! - link followers on every commit (the app's `withLinkFollowers`): a copy edited on its own
//!   is unlinked (else the next sync would overwrite it), a thread-only change keeps the link
//!   with the copies' own threads, and moving the source with all its copies moves the link;
//! - `edit_styles`: named stitch styles shared with the design (CU-07, D-61) and the app's
//!   starter styles;
//! - `edit_motifs`: motifs / fill patterns embedded in the design (D-60);
//! - branching / redwork units (SQ-09, SQ-10, D-61) for `edit_groups`.

use crate::exec::{Ctx, Outcome, error_text};
use crate::params::{PKind, boolean, check_shape, coerce, point_arg};
use crate::params_k45::builtin_motif_ids;
use crate::summary::{group_short_id, label, link_kind_text, short_id, stitch_name, truncate};
use kasnak_core::{
    Affine, BranchUnit, Command, Design, GroupId, Link, LinkKind, LockSettings, MirrorAxis, Motif, MotifKind,
    NamedStyle, Object, ObjectId, Point, Rect, RunStyle, Shape, StitchKind, Underlay,
};
use kasnak_engine::links::{copy_from, link_placements};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};

/// Operations of `edit_links`.
pub(crate) const LINK_OPS: &[&str] =
    &["mirror", "wreath", "array", "update", "sync_thread", "unlink", "remove_copies"];
/// Operations of `edit_styles`.
pub(crate) const STYLE_OPS: &[&str] = &["save", "apply", "rename", "delete"];
/// Operations of `edit_motifs`.
pub(crate) const MOTIF_OPS: &[&str] = &["from_object", "rename", "delete"];
/// Most copies one link may make (the app's `LINK_UI_MAX`).
const LINK_MAX: usize = 200;
/// Wreath positions (the app's `WREATH_MIN` / `WREATH_MAX`).
const WREATH_RANGE: (f64, f64) = (2.0, 72.0);
/// Array rows / columns (the app's `ARRAY_MAX`).
const ARRAY_MAX: f64 = 30.0;
/// Gap between array cells by default (mm).
const ARRAY_GAP: f64 = 5.0;
/// Most styles / motifs a design keeps from this tool.
const MAX_DESIGN_STYLES: usize = 100;
const MAX_DESIGN_MOTIFS: usize = 200;

// ----- link followers ----------------------------------------------------------------------

fn flatten(cmds: &[Command], out: &mut Vec<Command>) {
    for c in cmds {
        match c {
            Command::Batch { commands, .. } => flatten(commands, out),
            other => out.push(other.clone()),
        }
    }
}

/// Values equal within `tol` (numbers), recursively.
fn near(a: &Value, b: &Value, tol: f64) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => match (x.as_f64(), y.as_f64()) {
            (Some(x), Some(y)) => (x - y).abs() <= tol,
            _ => x == y,
        },
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(p, q)| near(p, q, tol))
        }
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| near(v, w, tol)))
        }
        _ => a == b,
    }
}

fn near_affine(a: &Affine, b: &Affine, tol: f64) -> bool {
    a.0.iter().zip(b.0.iter()).all(|(x, y)| (x - y).abs() <= tol)
}

/// The object without what a copy keeps for itself (name, visibility, lock, connector; thread
/// when the link does not sync it).
fn synced_part(o: &Object, sync_thread: bool) -> Value {
    let mut v = serde_json::to_value(o).unwrap_or(Value::Null);
    if let Value::Object(m) = &mut v {
        for k in ["id", "name", "visible", "locked", "connector"] {
            m.remove(k);
        }
        if !sync_thread {
            m.remove("thread");
        }
    }
    v
}

/// `kind` carried along by the world transform `m` (`None` when the link cannot express it).
fn moved_kind(kind: &LinkKind, m: &Affine) -> Option<LinkKind> {
    match kind {
        LinkKind::Mirror { axis, centre } => Some(LinkKind::Mirror { axis: *axis, centre: m.apply(*centre) }),
        LinkKind::Wreath { count, centre, kaleidoscope } => {
            Some(LinkKind::Wreath { count: *count, centre: m.apply(*centre), kaleidoscope: *kaleidoscope })
        }
        LinkKind::Array { rows, cols, dx, dy } => {
            if m.0[1].abs() > 1e-9 || m.0[2].abs() > 1e-9 {
                return None;
            }
            Some(LinkKind::Array { rows: *rows, cols: *cols, dx: dx * m.0[0], dy: dy * m.0[3] })
        }
    }
}

/// `cmds` plus the `SetLinks` that keeps the design's links valid (the app's
/// `withLinkFollowers`), and how many copies were unlinked.
pub(crate) fn with_link_followers(d: &Design, cmds: Vec<Command>) -> (Vec<Command>, usize) {
    if d.links.is_empty() {
        return (cmds, 0);
    }
    let mut flat = Vec::new();
    flatten(&cmds, &mut flat);
    if flat.iter().any(|c| matches!(c, Command::SetLinks { .. })) {
        return (cmds, 0);
    }
    let updates: HashMap<ObjectId, &Object> = flat
        .iter()
        .filter_map(|c| match c {
            Command::UpdateObject { object } => Some((object.id, object)),
            _ => None,
        })
        .collect();
    if updates.is_empty() {
        return (cmds, 0);
    }
    let mut changed = false;
    let mut unlinked = 0;
    let mut links = Vec::with_capacity(d.links.len());
    for l in &d.links {
        if !l.copies.iter().any(|id| !id.is_nil() && updates.contains_key(id)) {
            links.push(l.clone());
            continue;
        }
        let Some(old_source) = d.object(l.source) else {
            links.push(l.clone());
            continue;
        };
        let sync = l.sync_thread;
        if let Some(new_source) = updates.get(&l.source) {
            // Source and copies together: a rigid move of the whole link moves the link along.
            let m = old_source.transform.inverse().map(|inv| inv.then(&new_source.transform));
            let Some(m) = m.filter(|m| !near_affine(m, &Affine::IDENTITY, 1e-9)) else {
                links.push(l.clone()); // a settings edit of all: the copies follow the source
                continue;
            };
            if let Some(kind) = moved_kind(&l.kind, &m) {
                let placements = link_placements(&kind, new_source);
                let fits = l.copies.iter().enumerate().all(|(k, id)| {
                    if id.is_nil() {
                        return true;
                    }
                    let cur = updates.get(id).copied().or_else(|| d.object(*id));
                    match (cur, placements.get(k)) {
                        (Some(cur), Some(t)) => {
                            near_affine(&copy_from(new_source, t, cur, sync).transform, &cur.transform, 1e-6)
                        }
                        _ => false,
                    }
                });
                if fits {
                    changed = true;
                    links.push(Link { kind, ..l.clone() });
                    continue;
                }
            }
            // Not expressible (e.g. a mirror pair turned): the copies keep what was done.
            changed = true;
            unlinked += l.copies.iter().filter(|c| !c.is_nil()).count();
            continue;
        }
        // Copies edited on their own: unlink the ones the engine would overwrite. A new thread
        // only keeps the link: the copies then keep their own threads.
        let placements = link_placements(&l.kind, old_source);
        let mut own_threads = !sync;
        let copies: Vec<ObjectId> = l
            .copies
            .iter()
            .enumerate()
            .map(|(k, id)| {
                let (Some(next), Some(t)) = (updates.get(id).filter(|_| !id.is_nil()), placements.get(k))
                else {
                    return *id;
                };
                let expected = copy_from(old_source, t, next, sync);
                if near(&synced_part(&expected, sync), &synced_part(next, sync), 1e-6) {
                    return *id;
                }
                if sync && near(&synced_part(&expected, false), &synced_part(next, false), 1e-6) {
                    own_threads = true;
                    return *id;
                }
                unlinked += 1;
                ObjectId::nil()
            })
            .collect();
        if copies == l.copies && own_threads == !sync {
            links.push(l.clone());
            continue;
        }
        changed = true;
        if copies.iter().any(|c| !c.is_nil()) {
            links.push(Link {
                copies,
                sync_thread: if own_threads { false } else { l.sync_thread },
                ..l.clone()
            });
        }
    }
    if !changed {
        return (cmds, 0);
    }
    let mut out = cmds;
    out.push(Command::SetLinks { links });
    (out, unlinked)
}

// ----- branching / redwork -------------------------------------------------------------------

/// A plain single-pass running line: what a redwork route replaces.
fn is_redwork_line(o: &Object) -> bool {
    matches!(&o.stitch, StitchKind::Run(p) if p.repeats == 1 && p.passes <= 1 && matches!(p.style, RunStyle::Plain))
        && matches!(o.shape, Shape::Path { .. })
}

/// Units after taking `ids` out (units too short are dropped).
fn without_members(units: &[BranchUnit], ids: &HashSet<ObjectId>) -> Vec<BranchUnit> {
    units
        .iter()
        .map(|u| BranchUnit {
            members: u.members.iter().copied().filter(|m| !ids.contains(m)).collect(),
            ..u.clone()
        })
        .filter(|u| u.members.len() >= if u.redwork { 1 } else { 2 })
        .collect()
}

// ----- styles --------------------------------------------------------------------------------

/// The app's starter styles (`decor/styles.ts`): name, style, whether it sets the underlay.
pub(crate) fn starter_styles() -> Vec<(NamedStyle, bool)> {
    let style = |name: &str, stitch: Value, underlay: Option<Value>| -> Option<(NamedStyle, bool)> {
        let stitch: StitchKind = serde_json::from_value(stitch).ok()?;
        let has = underlay.is_some();
        let underlay: Underlay = underlay.map(serde_json::from_value).transpose().ok()?.unwrap_or_default();
        Some((
            NamedStyle {
                id: format!("starter:{name}"),
                name: name.into(),
                stitch,
                underlay,
                locks: LockSettings::default(),
            },
            has,
        ))
    };
    let layer = |kind: &str, spacing: f64, len: f64, inset: f64, angle: f64| json!({"kind": kind, "spacing": spacing, "stitch_length": len, "inset": inset, "angle_offset_deg": angle});
    let with = |kind: StitchKind, extra: Value| -> Value {
        let mut v = serde_json::to_value(kind).unwrap_or(Value::Null);
        if let (Value::Object(m), Value::Object(e)) = (&mut v, extra) {
            m.extend(e);
        }
        v
    };
    [
        style(
            "small_lettering_satin",
            with(
                StitchKind::Satin(Default::default()),
                json!({"spacing": 0.38, "pull_comp": 0.15, "auto_spacing": true, "short_stitches": true}),
            ),
            Some(json!({"mode": "manual", "layers": [layer("center_run", 2.0, 2.0, 0.0, 90.0)]})),
        ),
        style(
            "towel_fill",
            with(StitchKind::Fill(Default::default()), json!({"spacing": 0.36, "stitch_length": 3.5, "pull_comp": 0.35})),
            Some(json!({"mode": "manual", "layers": [layer("edge_run", 2.0, 2.5, 0.5, 0.0), layer("tatami", 1.5, 3.0, 0.6, 90.0)]})),
        ),
        style(
            "light_background_fill",
            with(StitchKind::Fill(Default::default()), json!({"spacing": 0.7, "stitch_length": 5.0, "random_offset": 0.3})),
            Some(json!({"mode": "none"})),
        ),
        style("bold_outline", with(StitchKind::Run(Default::default()), json!({"length": 2.5, "repeats": 3})), None),
        style(
            "lace_lattice",
            with(StitchKind::OpenFill(Default::default()), json!({"pattern": "lattice", "spacing": 2.0})),
            Some(json!({"mode": "none"})),
        ),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// Can `o` take a style of `stitch` (its shape supports the stitch type)? (`styleFits`)
fn style_fits(o: &Object, stitch: &StitchKind) -> bool {
    if o.locked || matches!(o.shape, Shape::Stitches { .. }) {
        return false;
    }
    if matches!(o.shape, Shape::Text(_)) {
        return matches!(stitch, StitchKind::Satin(_) | StitchKind::Fill(_));
    }
    o.stitch.name() == stitch.name() || check_shape(stitch, &o.shape).is_ok()
}

/// The object's stitch with the style applied, keeping what belongs to the shape (`styledStitch`).
fn styled_stitch(o: &Object, stitch: &StitchKind) -> StitchKind {
    let mut next = stitch.clone();
    match (&mut next, &o.stitch) {
        (StitchKind::Satin(n), StitchKind::Satin(c)) => {
            n.width = c.width;
            n.centre_line = c.centre_line;
            n.angle_deg = c.angle_deg;
        }
        (StitchKind::Fill(n), StitchKind::Fill(c)) => {
            n.angle_deg = c.angle_deg;
            n.radial_centre = c.radial_centre;
            n.guide_curves = c.guide_curves.clone();
            n.stamps = c.stamps.clone();
            n.split_lines = c.split_lines.clone();
        }
        _ => {}
    }
    let cur_angle = match &o.stitch {
        StitchKind::Fill(p) => Some(p.angle_deg),
        StitchKind::OpenFill(p) => Some(p.angle_deg),
        StitchKind::MotifFill(p) => Some(p.angle_deg),
        _ => None,
    };
    if let Some(a) = cur_angle {
        match &mut next {
            StitchKind::Fill(p) => p.angle_deg = a,
            StitchKind::OpenFill(p) => p.angle_deg = a,
            StitchKind::MotifFill(p) => p.angle_deg = a,
            _ => {}
        }
    }
    next
}

/// The style of an object's settings (`styleFromObject`: shape-bound fill values dropped).
fn style_from_object(o: &Object, name: &str) -> NamedStyle {
    let mut stitch = o.stitch.clone();
    if let StitchKind::Fill(p) = &mut stitch {
        p.radial_centre = None;
        p.guide_curves.clear();
        p.stamps.clear();
        p.split_lines.clear();
    }
    NamedStyle {
        id: ObjectId::new_v4().to_string(),
        name: truncate(name.trim(), 80),
        stitch,
        underlay: o.underlay.clone(),
        locks: o.locks.clone(),
    }
}

/// A motif drawing re-scaled as a fill pattern tile (the app's `asPattern`).
fn as_pattern(m: &Motif) -> Motif {
    let pts: Vec<Point> = m.path.flatten(0.01).into_iter().flat_map(|l| l.points).collect();
    let mut out = m.clone();
    out.kind = MotifKind::Pattern;
    if pts.is_empty() {
        return out;
    }
    let r = Rect::from_points(pts.iter().copied());
    let ext = r.width().max(r.height());
    let ext = if ext > 0.0 { ext } else { 1.0 };
    let t = Affine::translate(-r.min.x, -r.min.y).then(&Affine::scale(1.0 / ext, 1.0 / ext));
    out.path = m.path.transform(&t);
    out
}

/// Ids of the motifs / patterns the design's objects use.
fn used_motif_ids(d: &Design) -> HashSet<String> {
    let mut out = HashSet::new();
    for o in &d.objects {
        match &o.stitch {
            StitchKind::MotifRun(p) => {
                out.insert(p.motif.clone());
            }
            StitchKind::MotifFill(p) => {
                out.insert(p.motif.clone());
            }
            StitchKind::Fill(p) => {
                if let Some(t) = &p.texture {
                    out.insert(t.pattern.clone());
                }
            }
            _ => {}
        }
    }
    out
}

fn round1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

impl Ctx<'_> {
    // ----- edit_links ------------------------------------------------------------------------

    pub(crate) fn edit_links(&mut self, args: &Map<String, Value>) -> Outcome {
        let op = crate::arrange::op_arg(args, LINK_OPS)?;
        match op.as_str() {
            "mirror" | "symmetry" | "wreath" | "kaleidoscope" | "array" | "grid" => {
                self.links_create(args, &op)
            }
            "update" | "edit" => self.links_update(args),
            "sync_thread" => self.links_sync_thread(args),
            "unlink" => self.links_unlink(args, false),
            "remove_copies" | "delete_copies" => self.links_unlink(args, true),
            other => Err(format!("unknown op '{other}'. Use one of: {}", LINK_OPS.join(", "))),
        }
    }

    /// Union of the objects' bounds (engine bounds; shape bounds as a fallback).
    fn bounds_of(&mut self, ids: &[ObjectId]) -> Option<Rect> {
        let set: HashSet<ObjectId> = ids.iter().copied().collect();
        let r = match self.engine.object_bounds() {
            Ok(list) => {
                list.into_iter().filter(|(id, _)| set.contains(id)).fold(Rect::EMPTY, |a, (_, r)| a.union(&r))
            }
            Err(_) => ids
                .iter()
                .filter_map(|id| self.design().object(*id))
                .fold(Rect::EMPTY, |a, o| a.union(&crate::summary::object_bounds(o))),
        };
        (!r.is_empty()).then_some(r)
    }

    /// A link kind from the arguments (`base` = the current kind of `update`, else the app's
    /// defaults around `sel`).
    fn link_kind_arg(
        &self,
        args: &Map<String, Value>,
        kind_name: &str,
        base: Option<&LinkKind>,
        sel: Option<Rect>,
        notes: &mut Vec<String>,
    ) -> Result<LinkKind, String> {
        let r = sel.unwrap_or(Rect::new(Point::new(-10.0, -10.0), Point::new(10.0, 10.0)));
        let (cx, cy, w, h) = ((r.min.x + r.max.x) / 2.0, (r.min.y + r.max.y) / 2.0, r.width(), r.height());
        let centre_arg = |default: Point| -> Result<Point, String> {
            match args.get("centre").or_else(|| args.get("center")).filter(|v| !v.is_null()) {
                Some(v) => point_arg(v).ok_or_else(|| "centre must be [x, y] in mm".to_string()),
                None => Ok(default),
            }
        };
        Ok(match kind_name {
            "mirror" | "symmetry" => {
                let (axis0, centre0) = match base {
                    Some(LinkKind::Mirror { axis, centre }) => (*axis, *centre),
                    _ => {
                        // Drawn on one side of the hoop centre: mirror across the centre line;
                        // else beside itself.
                        let x = if r.max.x <= 1e-6 || r.min.x >= -1e-6 { 0.0 } else { round1(r.max.x) };
                        (MirrorAxis::Horizontal, Point::new(x, round1(cy)))
                    }
                };
                let axis =
                    match args.get("axis").and_then(Value::as_str).map(|s| s.trim().to_ascii_lowercase()) {
                        None => axis0,
                        Some(a) => match a.as_str() {
                            "horizontal" | "left_right" | "x" => MirrorAxis::Horizontal,
                            "vertical" | "top_bottom" | "y" => MirrorAxis::Vertical,
                            "both" | "quad" | "four" => MirrorAxis::Both,
                            other => {
                                return Err(format!(
                                    "axis must be horizontal, vertical or both (got {other})"
                                ));
                            }
                        },
                    };
                LinkKind::Mirror { axis, centre: centre_arg(centre0)? }
            }
            "wreath" | "kaleidoscope" => {
                let (count0, centre0, k0) = match base {
                    Some(LinkKind::Wreath { count, centre, kaleidoscope }) => {
                        (*count as f64, *centre, *kaleidoscope)
                    }
                    _ => {
                        // Off the hoop centre: around the hoop centre; on it: around a point below.
                        let on = r.min.x < 0.0 && r.max.x > 0.0 && r.min.y < 0.0 && r.max.y > 0.0;
                        let c = if on {
                            Point::new(round1(cx), round1(r.max.y + h.max(10.0)))
                        } else {
                            Point::ZERO
                        };
                        (6.0, c, kind_name == "kaleidoscope")
                    }
                };
                let count = match args.get("count").filter(|v| !v.is_null()) {
                    Some(v) => coerce("count", PKind::F(WREATH_RANGE.0, WREATH_RANGE.1), v, notes)?
                        .as_f64()
                        .unwrap_or(6.0),
                    None => count0,
                };
                let kaleidoscope = match args.get("kaleidoscope").filter(|v| !v.is_null()) {
                    Some(v) => boolean(v).ok_or("kaleidoscope must be true or false")?,
                    None => k0,
                };
                LinkKind::Wreath { count: count.round() as u32, centre: centre_arg(centre0)?, kaleidoscope }
            }
            _ => {
                let (rows0, cols0, dx0, dy0) = match base {
                    Some(LinkKind::Array { rows, cols, dx, dy }) => (*rows as f64, *cols as f64, *dx, *dy),
                    _ => (2.0, 2.0, round1(w + ARRAY_GAP), round1(h + ARRAY_GAP)),
                };
                let int = |k: &str, d: f64, notes: &mut Vec<String>| -> Result<f64, String> {
                    match args.get(k).filter(|v| !v.is_null()) {
                        Some(v) => {
                            Ok(coerce(k, PKind::F(1.0, ARRAY_MAX), v, notes)?.as_f64().unwrap_or(d).round())
                        }
                        None => Ok(d),
                    }
                };
                let rows = int("rows", rows0, notes)?;
                let cols = int("cols", cols0, notes)?;
                let step = |k: &str, d: f64, notes: &mut Vec<String>| -> Result<f64, String> {
                    match args.get(k).filter(|v| !v.is_null()) {
                        Some(v) => Ok(coerce(k, PKind::F(-2000.0, 2000.0), v, notes)?.as_f64().unwrap_or(d)),
                        None => Ok(d),
                    }
                };
                let (dx, dy) = (step("dx", dx0, notes)?, step("dy", dy0, notes)?);
                if rows * cols < 2.0 {
                    return Err("an array needs at least 2 cells (rows × cols)".into());
                }
                LinkKind::Array { rows: rows as u32, cols: cols as u32, dx, dy }
            }
        })
    }

    /// New copy objects for slots `from..to` of a link of `kind` (placed like the engine).
    fn make_copies(source: &Object, kind: &LinkKind, from: usize, to: usize, sync: bool) -> Vec<Object> {
        let placements = link_placements(kind, source);
        let base = if source.name.trim().is_empty() {
            source.stitch.name().to_string()
        } else {
            source.name.clone()
        };
        (from..to.min(placements.len()))
            .map(|k| {
                let mut blank = source.clone();
                blank.id = ObjectId::new_v4();
                blank.name = truncate(&format!("{base} copy {}", k + 1), 60);
                blank.connector = Default::default();
                copy_from(source, &placements[k], &blank, sync)
            })
            .collect()
    }

    /// `AddObject` commands placing each new object right after `after` (in order).
    fn insert_after(d: &Design, adds: &[(Object, ObjectId)]) -> Vec<Command> {
        let mut order: Vec<ObjectId> = d.objects.iter().map(|o| o.id).collect();
        let mut cmds = Vec::new();
        for (obj, after) in adds {
            let index = order.iter().position(|x| x == after).map_or(order.len(), |i| i + 1);
            order.insert(index, obj.id);
            cmds.push(Command::AddObject { object: obj.clone(), index: Some(index) });
        }
        cmds
    }

    /// `link` turned into `kind`: copies added at the end or the surplus ones removed.
    fn relink(d: &Design, link: &Link, kind: LinkKind) -> (Link, Vec<(Object, ObjectId)>, Vec<ObjectId>) {
        let Some(source) = d.object(link.source) else { return (link.clone(), Vec::new(), Vec::new()) };
        let want = link_placements(&kind, source).len().min(LINK_MAX);
        let have = link.copies.len();
        let ids: Vec<ObjectId> =
            std::iter::once(link.source).chain(link.copies.iter().copied().filter(|c| !c.is_nil())).collect();
        let last = ids
            .iter()
            .filter_map(|id| d.object_index(*id))
            .max()
            .map(|i| d.objects[i].id)
            .unwrap_or(link.source);
        if want >= have {
            let made = Self::make_copies(source, &kind, have, want, link.sync_thread);
            let mut after = last;
            let adds: Vec<(Object, ObjectId)> = made
                .into_iter()
                .map(|o| {
                    let a = after;
                    after = o.id;
                    (o, a)
                })
                .collect();
            let mut copies = link.copies.clone();
            copies.extend(adds.iter().map(|(o, _)| o.id));
            (Link { kind, copies, ..link.clone() }, adds, Vec::new())
        } else {
            let removes = link.copies[want..].iter().copied().filter(|c| !c.is_nil()).collect();
            (Link { kind, copies: link.copies[..want].to_vec(), ..link.clone() }, Vec::new(), removes)
        }
    }

    fn links_create(&mut self, args: &Map<String, Value>, op: &str) -> Outcome {
        let ids = self.ids_arg(args)?;
        let d = self.design().clone();
        let mut skipped = Vec::new();
        let mut sources = Vec::new();
        for id in &ids {
            let o = self.object(*id)?;
            let is_copy = d.links.iter().any(|l| l.copies.contains(id));
            if o.locked {
                skipped.push(format!("{} is locked", label(&d, &o)));
            } else if is_copy {
                skipped.push(format!("{} is a linked copy (use its source)", label(&d, &o)));
            } else if o.guide {
                skipped.push(format!("{} is a guide", label(&d, &o)));
            } else {
                sources.push(*id);
            }
        }
        if sources.is_empty() {
            return Err(format!("no object can get linked copies ({})", skipped.join("; ")));
        }
        let mut notes = Vec::new();
        let sel = self.bounds_of(&sources);
        let kind_name = match op {
            "symmetry" => "mirror",
            "grid" => "array",
            other => other,
        };
        let kind = self.link_kind_arg(args, kind_name, None, sel, &mut notes)?;
        let mut links = d.links.clone();
        let mut adds: Vec<(Object, ObjectId)> = Vec::new();
        let mut removes = Vec::new();
        let mut changes = Vec::new();
        for id in &sources {
            let source = d.object(*id).cloned().ok_or("object vanished")?;
            if let Some(i) = links.iter().position(|l| l.source == *id) {
                let (l, a, r) = Self::relink(&d, &links[i], kind.clone());
                changes.push(format!(
                    "{}: linked copies → {} ({} copies)",
                    label(&d, &source),
                    link_kind_text(&kind),
                    l.copies.len()
                ));
                links[i] = l;
                adds.extend(a);
                removes.extend(r);
                continue;
            }
            let count = link_placements(&kind, &source).len();
            if count > LINK_MAX {
                notes.push(format!("only the first {LINK_MAX} of {count} copies are made"));
            }
            let copies = Self::make_copies(&source, &kind, 0, count.min(LINK_MAX), true);
            if copies.is_empty() {
                continue;
            }
            changes.push(format!(
                "{}: {} ({} cop{})",
                label(&d, &source),
                link_kind_text(&kind),
                copies.len(),
                if copies.len() == 1 { "y" } else { "ies" }
            ));
            links.push(Link {
                id: GroupId::new_v4(),
                source: *id,
                copies: copies.iter().map(|o| o.id).collect(),
                kind: kind.clone(),
                sync_thread: true,
            });
            let mut after = *id;
            for o in copies {
                let a = after;
                after = o.id;
                adds.push((o, a));
            }
        }
        let made: Vec<String> = adds.iter().map(|(o, _)| o.id.to_string()).collect();
        let mut cmds = Self::insert_after(&d, &adds);
        if !removes.is_empty() {
            cmds.push(Command::RemoveObjects { ids: removes });
        }
        cmds.push(Command::SetLinks { links });
        let lbl = match kind_name {
            "mirror" => "Mirror symmetry",
            "array" => "Array",
            _ => "Wreath",
        };
        self.commit_labeled(cmds, changes.clone(), lbl.to_string())?;
        let len = self.id_len();
        let copies: Vec<String> =
            made.iter().filter_map(|s| s.parse::<ObjectId>().ok()).map(|id| short_id(id, len)).collect();
        Ok((
            json!({"ok": true, "changed": changes, "copies": copies, "skipped": skipped, "notes": notes}),
            None,
        ))
    }

    /// Links named by `link` (link id, or a source / copy object), else the links of `ids`.
    fn links_arg(&self, args: &Map<String, Value>) -> Result<Vec<usize>, String> {
        let d = self.design();
        if d.links.is_empty() {
            return Err("the design has no linked copies".into());
        }
        let of_object = |id: ObjectId| d.links.iter().position(|l| l.source == id || l.copies.contains(&id));
        if let Some(r) = args.get("link").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) {
            let hex: String = r.chars().filter(|c| *c != '-').collect::<String>().to_ascii_lowercase();
            if hex.len() >= 4 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
                let found: Vec<usize> = d
                    .links
                    .iter()
                    .enumerate()
                    .filter(|(_, l)| l.id.simple().to_string().starts_with(&hex))
                    .map(|(i, _)| i)
                    .collect();
                if found.len() == 1 {
                    return Ok(found);
                }
            }
            let id = crate::summary::resolve_object(d, r)?;
            return of_object(id).map(|i| vec![i]).ok_or_else(|| format!("{r} is not linked"));
        }
        let ids = self.ids_arg(args)?;
        let mut out: Vec<usize> = ids.iter().filter_map(|id| of_object(*id)).collect();
        out.sort_unstable();
        out.dedup();
        if out.is_empty() {
            return Err(
                "the objects are not linked; give `link` (see list_objects / the design context)".into()
            );
        }
        Ok(out)
    }

    fn links_update(&mut self, args: &Map<String, Value>) -> Outcome {
        let idx = self.links_arg(args)?;
        let d = self.design().clone();
        let mut notes = Vec::new();
        let mut links = d.links.clone();
        let mut adds = Vec::new();
        let mut removes = Vec::new();
        let mut changes = Vec::new();
        for i in idx {
            let l = &d.links[i];
            let name = match l.kind {
                LinkKind::Mirror { .. } => "mirror",
                LinkKind::Wreath { .. } => "wreath",
                LinkKind::Array { .. } => "array",
            };
            let kind = self.link_kind_arg(args, name, Some(&l.kind), None, &mut notes)?;
            if kind == l.kind {
                continue;
            }
            let (nl, a, r) = Self::relink(&d, l, kind.clone());
            changes.push(format!(
                "Link {}: {} → {}",
                group_short_id(l.id),
                link_kind_text(&l.kind),
                link_kind_text(&kind)
            ));
            links[i] = nl;
            adds.extend(a);
            removes.extend(r);
        }
        if changes.is_empty() {
            return Ok((json!({"ok": true, "message": "nothing changed", "notes": notes}), None));
        }
        let mut cmds = Self::insert_after(&d, &adds);
        if !removes.is_empty() {
            cmds.push(Command::RemoveObjects { ids: removes });
        }
        cmds.push(Command::SetLinks { links });
        self.commit_labeled(cmds, changes.clone(), "Change linked copies".into())?;
        Ok((json!({"ok": true, "changed": changes, "notes": notes}), None))
    }

    fn links_sync_thread(&mut self, args: &Map<String, Value>) -> Outcome {
        let idx = self.links_arg(args)?;
        let on = match args.get("on").or_else(|| args.get("sync_thread")) {
            None => true,
            Some(v) => boolean(v).ok_or("on must be true or false")?,
        };
        let mut links = self.design().links.clone();
        let mut changes = Vec::new();
        for i in idx {
            if links[i].sync_thread != on {
                links[i].sync_thread = on;
                changes.push(format!(
                    "Link {}: copies {} the source's thread",
                    group_short_id(links[i].id),
                    if on { "use" } else { "keep their own instead of" }
                ));
            }
        }
        if changes.is_empty() {
            return Ok((json!({"ok": true, "message": "nothing changed"}), None));
        }
        self.commit_labeled(vec![Command::SetLinks { links }], changes.clone(), "Copies’ thread".into())?;
        Ok((json!({"ok": true, "changed": changes}), None))
    }

    fn links_unlink(&mut self, args: &Map<String, Value>, remove: bool) -> Outcome {
        let idx = self.links_arg(args)?;
        let d = self.design().clone();
        let gone: HashSet<usize> = idx.iter().copied().collect();
        let links: Vec<Link> =
            d.links.iter().enumerate().filter(|(i, _)| !gone.contains(i)).map(|(_, l)| l.clone()).collect();
        let copies: Vec<ObjectId> =
            idx.iter().flat_map(|i| d.links[*i].copies.iter().copied().filter(|c| !c.is_nil())).collect();
        let mut cmds = vec![Command::SetLinks { links }];
        let change = if remove {
            cmds.push(Command::RemoveObjects { ids: copies.clone() });
            format!("Removed {} linked cop{}", copies.len(), if copies.len() == 1 { "y" } else { "ies" })
        } else {
            format!(
                "Unlinked {} cop{} (now independent objects)",
                copies.len(),
                if copies.len() == 1 { "y" } else { "ies" }
            )
        };
        let lbl = if remove { "Remove linked copies" } else { "Unlink copies" };
        self.commit_labeled(cmds, vec![change.clone()], lbl.into())?;
        Ok((json!({"ok": true, "changed": [change]}), None))
    }

    // ----- branching / redwork (edit_groups) ------------------------------------------------

    pub(crate) fn branch_units(&mut self, args: &Map<String, Value>, op: &str) -> Outcome {
        let ids = self.ids_arg(args)?;
        let d = self.design().clone();
        if op == "unbranch" {
            let sel: HashSet<ObjectId> = ids.iter().copied().collect();
            if !d.branches.iter().any(|u| u.members.iter().any(|m| sel.contains(m))) {
                return Ok((
                    json!({"ok": true, "message": "the objects are not in a branching / redwork unit"}),
                    None,
                ));
            }
            let units = without_members(&d.branches, &sel);
            let change =
                format!("Removed branching of {} object{}", sel.len(), if sel.len() == 1 { "" } else { "s" });
            self.commit_labeled(
                vec![Command::SetBranches { branches: units }],
                vec![change.clone()],
                "Remove branching".into(),
            )?;
            return Ok((json!({"ok": true, "changed": [change]}), None));
        }
        let redwork = op == "redwork";
        let set: HashSet<ObjectId> = ids.iter().copied().collect();
        let members: Vec<&Object> =
            d.objects.iter().filter(|o| set.contains(&o.id) && !o.guide && o.visible).collect();
        let lines = members.iter().filter(|o| is_redwork_line(o)).count();
        if redwork && lines == 0 {
            return Err(
                "redwork needs plain single running lines (run, 1 repeat, 1 pass, plain style)".into()
            );
        }
        if !redwork && members.len() < 2 {
            return Err("branching needs at least two visible, stitched objects".into());
        }
        let member_ids: Vec<ObjectId> = members.iter().map(|o| o.id).collect();
        let taken: HashSet<ObjectId> = member_ids.iter().copied().collect();
        let mut units = without_members(&d.branches, &taken);
        units.push(BranchUnit { id: GroupId::new_v4(), members: member_ids.clone(), redwork });
        let mut notes = Vec::new();
        if redwork && lines < members.len() {
            notes.push(format!(
                "{} object(s) are not plain running lines; they are sewn as usual inside the unit",
                members.len() - lines
            ));
        }
        let change = format!(
            "{} of {} object{} (sewn as one unit: travel along its own lines, no trims)",
            if redwork { "Redwork route" } else { "Branch" },
            members.len(),
            if members.len() == 1 { "" } else { "s" }
        );
        let lbl = if redwork { "Redwork route" } else { "Branch" };
        self.commit_labeled(
            vec![Command::SetBranches { branches: units }],
            vec![change.clone()],
            lbl.into(),
        )?;
        Ok((json!({"ok": true, "changed": [change], "notes": notes}), None))
    }

    // ----- edit_styles -------------------------------------------------------------------------

    /// A style by id / name: the design's, then the starter styles. Returns (style, sets underlay).
    fn style_arg(&self, args: &Map<String, Value>) -> Result<(NamedStyle, bool), String> {
        let r = args
            .get("style")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or("style is required (a style id or name; list_catalog styles)")?;
        let d = self.design();
        if let Some(s) = d.styles.iter().find(|s| s.id == r || s.name.eq_ignore_ascii_case(r)) {
            return Ok((s.clone(), true));
        }
        let key = r.trim_start_matches("starter:").to_ascii_lowercase().replace([' ', '-'], "_");
        if let Some(s) = starter_styles().into_iter().find(|(s, _)| s.name == key) {
            return Ok(s);
        }
        let mut names: Vec<String> = d.styles.iter().map(|s| s.name.clone()).collect();
        names.extend(starter_styles().into_iter().map(|(s, _)| s.name));
        Err(format!("unknown style '{r}'. Styles: {}", names.join(", ")))
    }

    pub(crate) fn edit_styles(&mut self, args: &Map<String, Value>) -> Outcome {
        let op = crate::arrange::op_arg(args, STYLE_OPS)?;
        let d = self.design().clone();
        match op.as_str() {
            "save" | "save_from" | "add" => {
                let id =
                    *self.ids_arg(args)?.first().ok_or("give the object whose settings become the style")?;
                let o = self.object(id)?;
                if matches!(o.shape, Shape::Text(_))
                    || matches!(o.stitch, StitchKind::Manual | StitchKind::Imported)
                {
                    return Err(format!(
                        "{}: text and manual / imported stitches cannot be saved as a style",
                        label(&d, &o)
                    ));
                }
                if d.styles.len() >= MAX_DESIGN_STYLES {
                    return Err(format!("the design already has {MAX_DESIGN_STYLES} styles"));
                }
                let name = args
                    .get("name")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(String::from)
                    .unwrap_or_else(
                        || if o.name.trim().is_empty() { stitch_name(&o) } else { o.name.clone() },
                    );
                let style = style_from_object(&o, &name);
                let change =
                    format!("Style '{}' ({}) saved from {}", style.name, style.stitch.name(), label(&d, &o));
                let mut styles = d.styles.clone();
                styles.push(style.clone());
                self.commit_labeled(
                    vec![Command::SetStyles { styles }],
                    vec![change.clone()],
                    "Share style with the design".into(),
                )?;
                Ok((
                    json!({"ok": true, "changed": [change], "style": {"id": style.id, "name": style.name}}),
                    None,
                ))
            }
            "apply" | "use" => {
                let (style, sets_underlay) = self.style_arg(args)?;
                let ids = self.ids_arg(args)?;
                let mut cmds = Vec::new();
                let mut changes = Vec::new();
                let mut skipped = Vec::new();
                for id in ids {
                    let o = self.object(id)?;
                    if !style_fits(&o, &style.stitch) {
                        skipped.push(format!(
                            "{}: cannot take a {} style",
                            label(&d, &o),
                            style.stitch.name()
                        ));
                        continue;
                    }
                    let mut n = o.clone();
                    if !matches!(o.shape, Shape::Text(_)) {
                        n.stitch = styled_stitch(&o, &style.stitch);
                    }
                    if sets_underlay {
                        n.underlay = style.underlay.clone();
                    }
                    n.locks = style.locks.clone();
                    if n == o {
                        continue;
                    }
                    changes.push(format!("{}: style '{}' ({})", label(&d, &o), style.name, stitch_name(&n)));
                    cmds.push(Command::UpdateObject { object: n });
                }
                if cmds.is_empty() {
                    return Ok((
                        json!({"ok": true, "changed": [], "skipped": skipped, "message": "nothing changed"}),
                        None,
                    ));
                }
                self.commit_labeled(cmds, changes.clone(), format!("Apply style “{}”", style.name))?;
                Ok((json!({"ok": true, "changed": changes, "skipped": skipped}), None))
            }
            "rename" | "delete" | "remove" => {
                let (style, _) = self.style_arg(args)?;
                let Some(i) = d.styles.iter().position(|s| s.id == style.id) else {
                    return Err(format!("'{}' is a starter style, not one of the design's", style.name));
                };
                let mut styles = d.styles.clone();
                let (change, lbl) = if op == "rename" {
                    let name = args
                        .get("name")
                        .and_then(Value::as_str)
                        .map(|s| truncate(s.trim(), 80))
                        .filter(|s| !s.is_empty())
                        .ok_or("name is required")?;
                    if name == styles[i].name {
                        return Ok((json!({"ok": true, "message": "nothing changed"}), None));
                    }
                    let c = format!("Style '{}' renamed to '{name}'", styles[i].name);
                    styles[i].name = name;
                    (c, "Rename style")
                } else {
                    let s = styles.remove(i);
                    (
                        format!("Style '{}' removed from the design (objects keep their settings)", s.name),
                        "Stop sharing style",
                    )
                };
                self.commit_labeled(vec![Command::SetStyles { styles }], vec![change.clone()], lbl.into())?;
                Ok((json!({"ok": true, "changed": [change]}), None))
            }
            other => Err(format!("unknown op '{other}'. Use one of: {}", STYLE_OPS.join(", "))),
        }
    }

    // ----- edit_motifs -------------------------------------------------------------------------

    pub(crate) fn edit_motifs(&mut self, args: &Map<String, Value>) -> Outcome {
        let op = crate::arrange::op_arg(args, MOTIF_OPS)?;
        let d = self.design().clone();
        match op.as_str() {
            "from_object" | "make" | "create" => {
                let id =
                    *self.ids_arg(args)?.first().ok_or("give the object whose lines become the motif")?;
                let o = self.object(id)?;
                if o.guide || matches!(o.shape, Shape::Text(_)) {
                    return Err(format!(
                        "{}: guides and text cannot become a motif (lines and outlines can)",
                        label(&d, &o)
                    ));
                }
                if d.motifs.len() >= MAX_DESIGN_MOTIFS {
                    return Err(format!("the design already has {MAX_DESIGN_MOTIFS} motifs"));
                }
                let pattern =
                    match args.get("kind").and_then(Value::as_str).map(|s| s.trim().to_ascii_lowercase()) {
                        None => false,
                        Some(k) if k == "motif" => false,
                        Some(k) if k == "pattern" || k == "fill_pattern" || k == "texture" => true,
                        Some(k) => return Err(format!("kind must be motif or pattern (got {k})")),
                    };
                let made = self.engine.motif_from_object(id).map_err(|e| error_text(&e))?;
                let name = args
                    .get("name")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(String::from)
                    .unwrap_or_else(|| {
                        if o.name.trim().is_empty() { made.name.clone() } else { o.name.clone() }
                    });
                let mut motif = Motif { name: truncate(&name, 80), kind: MotifKind::Motif, ..made };
                if pattern {
                    motif = as_pattern(&motif);
                }
                if d.motifs.iter().any(|m| m.id == motif.id) {
                    motif.id = format!("{}{}", kasnak_engine::MOTIF_ID_PREFIX, ObjectId::new_v4().simple());
                }
                let what = if pattern { "fill pattern" } else { "motif" };
                let change = format!("New {what} '{}' ({}) from {}", motif.name, motif.id, label(&d, &o));
                let mut motifs = d.motifs.clone();
                motifs.push(motif.clone());
                let lbl = if pattern { "Make fill pattern" } else { "Make motif" };
                self.commit_labeled(vec![Command::SetMotifs { motifs }], vec![change.clone()], lbl.into())?;
                let usage = if pattern {
                    "use it as set_params texture {pattern: id} on a fill"
                } else {
                    "use it with set_stitch_type motif_run / motif_fill and params {motif: id}"
                };
                Ok((
                    json!({"ok": true, "changed": [change], "motif": {"id": motif.id, "name": motif.name, "kind": what}, "hint": usage}),
                    None,
                ))
            }
            "rename" | "delete" | "remove" => {
                let r = args
                    .get("motif")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or("motif is required (an id or name of the design's motifs)")?;
                let i = d.motifs.iter().position(|m| m.id == r || m.name.eq_ignore_ascii_case(r)).ok_or_else(|| {
                    if r.starts_with("builtin:") || builtin_motif_ids().iter().any(|b| b.trim_start_matches("builtin:") == r) {
                        format!("'{r}' is a built-in motif; only the design's motifs can be renamed or removed")
                    } else {
                        let names: Vec<String> = d.motifs.iter().map(|m| format!("{} ({})", m.name, m.id)).collect();
                        format!("unknown motif '{r}'. The design's motifs: {}", if names.is_empty() { "none".into() } else { names.join(", ") })
                    }
                })?;
                let mut motifs = d.motifs.clone();
                let (change, lbl) = if op == "rename" {
                    let name = args
                        .get("name")
                        .and_then(Value::as_str)
                        .map(|s| truncate(s.trim(), 80))
                        .filter(|s| !s.is_empty())
                        .ok_or("name is required")?;
                    let c = format!("Motif '{}' renamed to '{name}'", motifs[i].name);
                    motifs[i].name = name;
                    (c, "Rename motif")
                } else {
                    let used = used_motif_ids(&d);
                    if used.contains(&motifs[i].id) {
                        let users: Vec<String> = d
                            .objects
                            .iter()
                            .filter(|o| match &o.stitch {
                                StitchKind::MotifRun(p) => p.motif == motifs[i].id,
                                StitchKind::MotifFill(p) => p.motif == motifs[i].id,
                                StitchKind::Fill(p) => {
                                    p.texture.as_ref().is_some_and(|t| t.pattern == motifs[i].id)
                                }
                                _ => false,
                            })
                            .take(10)
                            .map(|o| label(&d, o))
                            .collect();
                        return Err(format!(
                            "motif '{}' is used by {}; change those objects first",
                            motifs[i].name,
                            users.join(", ")
                        ));
                    }
                    let m = motifs.remove(i);
                    (format!("Motif '{}' removed from the design", m.name), "Remove motif")
                };
                self.commit_labeled(vec![Command::SetMotifs { motifs }], vec![change.clone()], lbl.into())?;
                Ok((json!({"ok": true, "changed": [change]}), None))
            }
            other => Err(format!("unknown op '{other}'. Use one of: {}", MOTIF_OPS.join(", "))),
        }
    }
}

/// List entries for `list_catalog motifs`: built-in motifs and patterns, then the design's.
pub(crate) fn motif_catalog(d: &Design) -> Value {
    let kind = |k: MotifKind| if k == MotifKind::Pattern { "pattern" } else { "motif" };
    let builtin = kasnak_engine::Engine::builtin_motifs();
    let list = |want: MotifKind| -> Vec<Value> {
        builtin.iter().filter(|m| m.kind == want).map(|m| json!({"id": m.id, "name": m.name})).collect()
    };
    json!({
        "motifs": list(MotifKind::Motif),
        "patterns": list(MotifKind::Pattern),
        "design": d.motifs.iter().map(|m| json!({"id": m.id, "name": m.name, "kind": kind(m.kind)})).collect::<Vec<_>>(),
        "usage": "motifs: set_stitch_type motif_run (lines) / motif_fill (areas, columns) with params {motif: id}; patterns: fill texture {pattern: id, scale, angle_deg}. A motif of your own: edit_motifs from_object",
    })
}

/// List entries for `list_catalog styles`.
pub(crate) fn style_catalog(d: &Design) -> Value {
    json!({
        "design": d.styles.iter().map(|s| json!({"id": s.id, "name": s.name, "stitch": s.stitch.name()})).collect::<Vec<_>>(),
        "starter": starter_styles().into_iter().map(|(s, _)| json!({"name": s.name, "stitch": s.stitch.name()})).collect::<Vec<_>>(),
        "usage": "edit_styles apply {style, ids}; save an object's settings: edit_styles save {ids: [id], name}",
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use kasnak_core::{FillParams, Path};

    #[test]
    fn copy_edits_unlink_and_thread_only_keeps_the_link() {
        let mut d = Design::new();
        let src = Object::new(
            Shape::Path { path: Path::rect(5.0, 0.0, 10.0, 10.0) },
            StitchKind::Fill(FillParams::default()),
            0,
        );
        let kind = LinkKind::Mirror { axis: MirrorAxis::Horizontal, centre: Point::ZERO };
        let copy = Ctx::make_copies(&src, &kind, 0, 1, true).remove(0);
        d.objects = vec![src.clone(), copy.clone()];
        d.links = vec![Link {
            id: GroupId::new_v4(),
            source: src.id,
            copies: vec![copy.id],
            kind,
            sync_thread: true,
        }];
        kasnak_engine::links::sync_links(&mut d);
        // Renaming a copy keeps the link.
        let mut renamed = d.objects[1].clone();
        renamed.name = "x".into();
        let (cmds, n) = with_link_followers(&d, vec![Command::UpdateObject { object: renamed }]);
        assert_eq!((cmds.len(), n), (1, 0));
        // A new thread keeps the link, the copies keep their own threads.
        let mut recoloured = d.objects[1].clone();
        recoloured.thread = 2;
        let (cmds, n) = with_link_followers(&d, vec![Command::UpdateObject { object: recoloured }]);
        assert_eq!(n, 0);
        assert!(matches!(&cmds[1], Command::SetLinks { links } if !links[0].sync_thread));
        // Moving only the copy unlinks it (the link is gone).
        let mut moved = d.objects[1].clone();
        moved.transform = Affine::translate(3.0, 0.0).then(&moved.transform);
        let (cmds, n) = with_link_followers(&d, vec![Command::UpdateObject { object: moved }]);
        assert_eq!(n, 1);
        assert!(matches!(&cmds[1], Command::SetLinks { links } if links.is_empty()));
        // Moving source and copy together moves the mirror line.
        let mv = Affine::translate(0.0, 4.0);
        let mut s2 = d.objects[0].clone();
        s2.transform = s2.transform.then(&mv);
        let mut c2 = d.objects[1].clone();
        c2.transform = c2.transform.then(&mv);
        let (cmds, n) = with_link_followers(
            &d,
            vec![Command::UpdateObject { object: s2 }, Command::UpdateObject { object: c2 }],
        );
        assert_eq!(n, 0);
        assert!(
            matches!(&cmds[2], Command::SetLinks { links } if matches!(links[0].kind, LinkKind::Mirror { centre, .. } if (centre.y - 4.0).abs() < 1e-9))
        );
    }

    #[test]
    fn starter_styles_parse() {
        let s = starter_styles();
        assert_eq!(s.len(), 5);
        assert!(s.iter().any(|(x, under)| x.name == "bold_outline" && !under));
        assert!(
            matches!(&s[4].0.stitch, StitchKind::OpenFill(p) if p.pattern == kasnak_core::OpenPattern::Lattice)
        );
    }
}
