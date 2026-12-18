//! Multi-hooping (HO-07 layout, HO-08 split lines with overlap, HO-09 registration marks,
//! HO-10 basting per hooping; D-58): `Engine::hooping_plan` and `Engine::export_hoopings`.
//!
//! A design with `Design::hoopings` is sewn in several hoopings, in list order. Each hooping is
//! a hoop (`Hooping::hoop`, rectangle or oval) placed on the design at `center`, rotated
//! clockwise by `rotation_deg`. The main pattern (`stitch_pattern`, export) stays the whole
//! design; these calls split it:
//!
//! 1. **Fields.** Each hooping sews inside its hoop's sewing field shrunk by [`FIELD_MARGIN`].
//! 2. **Whole objects first** (`HoopingSettings::prefer_edges`, default): an object whose
//!    needle drops all fit one field is sewn whole in one hooping, so the joins between
//!    hoopings follow object (colour) edges and gaps. Of the hoopings that can hold it, the
//!    first one that keeps the layering is used: never earlier than a hooping that already
//!    sews something under it (shared 1 mm cells).
//! 3. **Split objects.** An object no field holds (or every object, without `prefer_edges`)
//!    is cut along the split lines: a point belongs to the hooping whose centre is nearest
//!    among the fields containing it (the split line is the bisector between hoop centres,
//!    inside the fields' overlap), and each part reaches `overlap / 2` past the line, so parts
//!    overlap by `overlap` mm. The cut works on the generated stitches: every stitch crossing a
//!    split line ends exactly at the part's boundary (new needle drop there), fill rows simply
//!    stop at the line, satin stitches are kept on the side of their needle drops; pieces
//!    shorter than 0.5 mm are dropped. The planner then adds locks, travel and trims per part.
//! 4. **Registration marks** (`registration_marks`): for every hooping after the first, up to
//!    two crosshairs ([`kasnak_plan::crosshair`]) in the overlap of its field with the earlier
//!    hooping it overlaps most, as far apart as possible and preferably on bare fabric (≥ 4 mm
//!    from any needle drop). They are sewn **last** in that earlier hooping and **first** in
//!    the later one, in the thread of the last / first colour block (no extra colour change).
//! 5. **Basting** per hooping (`baste_each`, or the first hooping when
//!    `DesignSettings::basting` is on): a rounded rectangle `basting_margin` mm around the
//!    hooping's needle drops (axis-aligned in the hoop), inside the field, sewn after the
//!    marks — `first` (own colour block) or `before_first_stop` as set (`first` when only
//!    `baste_each` asks for it).
//! 6. **Files.** Each hooping is planned in its own hoop frame (origin = hoop centre, hoop
//!    axes), so a file is centred on its hoop; pins, start / end points move along. Files are
//!    named `"<design> - k of n.<ext>"` and listed in sewing order; hoopings with nothing to
//!    sew are skipped.
//!
//! [`Engine::hooping_plan`] reports per hooping the stitch and colour-block counts and the part
//! outlines (design mm, for the canvas), the design areas no field covers (convex hulls of the
//! uncovered needle drops of each object) and warnings; export refuses while anything is
//! uncovered.

use crate::sewing::SewingView;
use crate::{Engine, Format, NamedFile, Severity, Warning, current_timestamp, sanitize_file_stem};
use kasnak_core::{
    Anchor, CmdKind, Design, Error, GroupId, Hooping, HoopingSettings, Object, ObjectId, ObjectStitches,
    Point, Polyline, Rect, Result, Shape, StitchCmd, StitchPattern, TextSpec,
};
use kasnak_plan::{BastingRun, Field, PlanExtras};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Safety margin inside each hoop's sewing field (mm).
pub const FIELD_MARGIN: f64 = 0.5;
/// Parts of a split object shorter than this are dropped (mm of thread).
pub const MIN_PART_MM: f64 = 0.5;
/// Distance a registration mark keeps from needle drops when it can (mm).
pub const MARK_CLEARANCE: f64 = 4.0;
/// How warnings name a hooping: `Hooping "Left"` when named, `Hooping 2` (1-based) when not.
fn hooping_label(h: &Hooping, index: usize) -> String {
    if h.name.trim().is_empty() {
        format!("Hooping {}", index + 1)
    } else {
        format!("Hooping \"{}\"", h.name)
    }
}

/// Cell size of the layering test between hoopings (mm).
const LAYER_CELL: f64 = 1.0;

/// One hooping in a [`HoopingPlan`].
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct HoopingSummary {
    pub id: GroupId,
    pub stitch_count: usize,
    /// Colour blocks of the hooping's file.
    pub color_count: usize,
    /// Outlines of the object parts sewn in this hooping (design mm).
    pub outlines: Vec<Polyline>,
    /// Registration-mark centres (design mm) sewn first, to align with an earlier hooping.
    #[serde(default)]
    pub marks_in: Vec<Point>,
    /// Registration-mark centres (design mm) sewn last, for the next hooping to align with.
    #[serde(default)]
    pub marks_out: Vec<Point>,
}

/// How the design splits over its hoopings (`HoopingPlan` in `@kasnak/engine-api`).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct HoopingPlan {
    pub hoopings: Vec<HoopingSummary>,
    /// Design areas no hooping covers (design mm); must be empty to export.
    pub uncovered: Vec<Polyline>,
    pub warnings: Vec<Warning>,
}

/// One part of an object sewn in a hooping.
struct Part {
    /// Index into the view's sewn objects.
    object: usize,
    /// Stitches in design mm.
    stitches: Vec<StitchCmd>,
    whole: bool,
}

/// The split of a design over its hoopings.
struct Split {
    fields: Vec<Option<Field>>,
    parts: Vec<Vec<Part>>,
    /// Registration marks (design mm) sewn first / last in each hooping.
    lead: Vec<Vec<Point>>,
    tail: Vec<Vec<Point>>,
    /// Centres of the marks sewn first (aligning to an earlier hooping) / last (for a later
    /// hooping) in each hooping (design mm), for the order sheet.
    marks_in: Vec<Vec<Point>>,
    marks_out: Vec<Vec<Point>>,
    uncovered: Vec<Polyline>,
    uncovered_drops: usize,
    warnings: Vec<Warning>,
}

fn warning(
    severity: Severity,
    code: &str,
    message: String,
    object: Option<ObjectId>,
    position: Option<Point>,
) -> Warning {
    Warning { severity, code: code.into(), message, object, position, stitches: None, hidden: false }
}

/// Which hooping a point belongs to, and with which overlap.
struct Regions<'a> {
    fields: &'a [Option<Field>],
    half_overlap: f64,
}

impl Regions<'_> {
    /// Signed distance of `p` past the split line between hoopings `i` and `j`, towards `j`
    /// (`None` when both share a centre: the earlier one owns the overlap).
    fn past(&self, i: usize, j: usize, p: Point) -> Option<f64> {
        let (ci, cj) = (self.fields[i]?.center, self.fields[j]?.center);
        let d = cj - ci;
        let len = d.length();
        (len > 1e-6).then(|| (p - ci.lerp(cj, 0.5)).dot(d) / len)
    }

    /// Is `p` in the part of the design hooping `i` sews?
    fn contains(&self, i: usize, p: Point) -> bool {
        let Some(fi) = &self.fields[i] else { return false };
        if !fi.contains(p) {
            return false;
        }
        for (j, fj) in self.fields.iter().enumerate() {
            let Some(fj) = fj else { continue };
            if j == i || !fj.contains(p) {
                continue;
            }
            match self.past(i, j, p) {
                Some(d) if d > self.half_overlap => return false,
                None if j < i => return false,
                _ => {}
            }
        }
        true
    }

    /// Parameter intervals of segment `a → b` inside hooping `i`'s part.
    fn clip(&self, i: usize, a: Point, b: Point) -> Vec<(f64, f64)> {
        let mut ts = vec![0.0, 1.0];
        for (j, f) in self.fields.iter().enumerate() {
            let Some(f) = f else { continue };
            if let Some((t0, t1)) = f.clip_segment(a, b) {
                ts.push(t0);
                ts.push(t1);
            }
            if j != i {
                // Where the segment crosses the offset split line.
                if let (Some(da), Some(db)) = (self.past(i, j, a), self.past(i, j, b))
                    && (da - db).abs() > 1e-12
                {
                    let t = (self.half_overlap - da) / (db - da);
                    if (0.0..=1.0).contains(&t) {
                        ts.push(t);
                    }
                }
            }
        }
        ts.sort_by(f64::total_cmp);
        ts.dedup_by(|x, y| (*x - *y).abs() < 1e-12);
        let mut out: Vec<(f64, f64)> = Vec::new();
        for w in ts.windows(2) {
            if w[1] - w[0] < 1e-12 {
                continue;
            }
            if self.contains(i, a.lerp(b, 0.5 * (w[0] + w[1]))) {
                match out.last_mut() {
                    Some(last) if (last.1 - w[0]).abs() < 1e-12 => last.1 = w[1],
                    _ => out.push((w[0], w[1])),
                }
            }
        }
        out
    }
}

/// Clip a generated stitch stream to hooping `i`'s part (see the module docs).
fn clip_stream(regions: &Regions, i: usize, cmds: &[StitchCmd]) -> Vec<StitchCmd> {
    let mut out: Vec<StitchCmd> = Vec::new();
    let mut prev: Option<Point> = None;
    // The last emitted needle drop is `prev` (the thread continues from it).
    let mut open = false;
    let start_chunk = |out: &mut Vec<StitchCmd>, a: Point| {
        if !out.is_empty() {
            out.push(StitchCmd::jump(a));
        }
        out.push(StitchCmd::stitch(a));
    };
    for c in cmds {
        if !(c.x.is_finite() && c.y.is_finite()) {
            continue;
        }
        let q = c.pos();
        match c.kind {
            CmdKind::Stitch => {
                match prev {
                    Some(p) if p.dist(q) > 1e-9 => {
                        let iv = regions.clip(i, p, q);
                        let mut ends_open = false;
                        for (t0, t1) in iv {
                            let (a, b) = (p.lerp(q, t0), p.lerp(q, t1));
                            if !(t0 < 1e-12 && open) {
                                start_chunk(&mut out, a);
                            }
                            out.push(StitchCmd::stitch(b));
                            ends_open = t1 > 1.0 - 1e-12;
                        }
                        open = ends_open;
                    }
                    Some(_) => {}
                    None => {
                        open = regions.contains(i, q);
                        if open {
                            start_chunk(&mut out, q);
                        }
                    }
                }
                prev = Some(q);
            }
            CmdKind::Jump => {
                prev = None;
                open = false;
            }
            CmdKind::Trim => {
                if out.last().is_some_and(|l| l.kind == CmdKind::Stitch) {
                    let l = out[out.len() - 1].pos();
                    out.push(StitchCmd::new(l.x, l.y, CmdKind::Trim));
                }
                prev = None;
                open = false;
            }
            CmdKind::Stop => {
                if let Some(l) = out.last().copied()
                    && l.kind != CmdKind::Stop
                {
                    out.push(StitchCmd::new(l.x, l.y, CmdKind::Stop));
                }
            }
            CmdKind::ColorChange | CmdKind::End => {}
        }
    }
    drop_slivers(out)
}

/// Remove chunks (runs of needle drops) with less than [`MIN_PART_MM`] of thread.
fn drop_slivers(cmds: Vec<StitchCmd>) -> Vec<StitchCmd> {
    let mut out: Vec<StitchCmd> = Vec::with_capacity(cmds.len());
    let mut k = 0;
    while k < cmds.len() {
        if cmds[k].kind != CmdKind::Stitch {
            out.push(cmds[k]);
            k += 1;
            continue;
        }
        let mut e = k + 1;
        while e < cmds.len() && cmds[e].kind == CmdKind::Stitch {
            e += 1;
        }
        let len: f64 = cmds[k..e].windows(2).map(|w| w[0].pos().dist(w[1].pos())).sum();
        if len >= MIN_PART_MM {
            out.extend_from_slice(&cmds[k..e]);
        } else if out.last().is_some_and(|l| l.kind == CmdKind::Jump) {
            out.pop();
        }
        k = e;
    }
    if !out.iter().any(|c| c.kind == CmdKind::Stitch) {
        out.clear();
    }
    out
}

fn needle_drops(cmds: &[StitchCmd]) -> impl Iterator<Item = Point> + '_ {
    cmds.iter().filter(|c| c.kind == CmdKind::Stitch && c.x.is_finite() && c.y.is_finite()).map(|c| c.pos())
}

/// 1 mm cells covered by the thread of `cmds`.
fn cells(cmds: &[StitchCmd]) -> HashSet<(i64, i64)> {
    let key = |p: Point| ((p.x / LAYER_CELL).floor() as i64, (p.y / LAYER_CELL).floor() as i64);
    let mut out = HashSet::new();
    let mut prev: Option<Point> = None;
    for c in cmds {
        if c.kind != CmdKind::Stitch || !c.pos().is_finite() {
            prev = None;
            continue;
        }
        let p = c.pos();
        if let Some(q) = prev {
            let n = (q.dist(p) / LAYER_CELL).ceil().min(64.0) as usize;
            for s in 1..n {
                out.insert(key(q.lerp(p, s as f64 / n as f64)));
            }
        }
        out.insert(key(p));
        prev = Some(p);
    }
    out
}

/// Convex hull (closed, clockwise on screen) of `pts`, grown by `grow` mm.
fn hull(mut pts: Vec<Point>, grow: f64) -> Polyline {
    let mut grown = Vec::with_capacity(pts.len() * 4);
    for p in pts.drain(..) {
        for (dx, dy) in [(grow, 0.0), (-grow, 0.0), (0.0, grow), (0.0, -grow)] {
            grown.push(Point::new(p.x + dx, p.y + dy));
        }
    }
    grown.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    grown.dedup_by(|a, b| a.dist(*b) < 1e-9);
    if grown.len() < 3 {
        return Polyline { points: grown, closed: true };
    }
    let cross = |o: Point, a: Point, b: Point| (a - o).cross(b - o);
    let mut lower: Vec<Point> = Vec::new();
    for &p in &grown {
        while lower.len() >= 2 && cross(lower[lower.len() - 2], lower[lower.len() - 1], p) <= 0.0 {
            lower.pop();
        }
        lower.push(p);
    }
    let mut upper: Vec<Point> = Vec::new();
    for &p in grown.iter().rev() {
        while upper.len() >= 2 && cross(upper[upper.len() - 2], upper[upper.len() - 1], p) <= 0.0 {
            upper.pop();
        }
        upper.push(p);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    Polyline { points: lower, closed: true }
}

/// Split the sewing view over `hoopings` (see the module docs).
fn split(view: &SewingView, design: &Design, hoopings: &[Hooping]) -> Split {
    let settings = &design.settings.hooping;
    let overlap = if settings.overlap.is_finite() { settings.overlap.clamp(0.0, 50.0) } else { 2.0 };
    let mut warnings = Vec::new();
    let fields: Vec<Option<Field>> = hoopings
        .iter()
        .enumerate()
        .map(|(i, h)| {
            let f = Field::new(&h.hoop, h.center, h.rotation_deg).map(|f| f.inset(FIELD_MARGIN));
            if f.is_none() {
                warnings.push(warning(
                    Severity::Error,
                    "hooping_invalid",
                    format!("{} has no usable hoop size or position.", hooping_label(h, i)),
                    None,
                    None,
                ));
            }
            f
        })
        .collect();
    let regions = Regions { fields: &fields, half_overlap: overlap / 2.0 };
    let n = hoopings.len();
    let sewn = view.objects();
    let mut parts: Vec<Vec<Part>> = (0..n).map(|_| Vec::new()).collect();
    let mut layer: Vec<HashSet<(i64, i64)>> = vec![HashSet::new(); n];
    let mut uncovered = Vec::new();
    let mut uncovered_drops = 0usize;
    let mut split_count = 0usize;
    for (k, (o, s)) in sewn.iter().enumerate() {
        let drops: Vec<Point> = needle_drops(&s.stitches).collect();
        if drops.is_empty() {
            continue;
        }
        let outside: Vec<Point> =
            drops.iter().copied().filter(|p| !fields.iter().flatten().any(|f| f.contains(*p))).collect();
        if !outside.is_empty() {
            uncovered_drops += outside.len();
            uncovered.push(hull(outside, 0.5));
        }
        let holders: Vec<usize> = (0..n)
            .filter(|&i| fields[i].as_ref().is_some_and(|f| drops.iter().all(|p| f.contains(*p))))
            .collect();
        let my_cells = cells(&s.stitches);
        if settings.prefer_edges && !holders.is_empty() {
            let below = (0..n).filter(|&h| !layer[h].is_disjoint(&my_cells)).max();
            let pick = holders.iter().copied().find(|&h| below.is_none_or(|b| h >= b));
            let h = match pick {
                Some(h) => h,
                None => {
                    let h = *holders.last().unwrap_or(&0);
                    warnings.push(warning(
                        Severity::Warning,
                        "hooping_layer_order",
                        format!(
                            "\"{}\" is sewn in hooping {} but lies on stitching of a later hooping.",
                            o.name,
                            h + 1
                        ),
                        Some(o.id),
                        drops.first().copied(),
                    ));
                    h
                }
            };
            layer[h].extend(my_cells);
            parts[h].push(Part { object: k, stitches: s.stitches.clone(), whole: true });
            continue;
        }
        let mut pieces = 0;
        for i in 0..n {
            if fields[i].is_none() {
                continue;
            }
            let clipped = clip_stream(&regions, i, &s.stitches);
            if clipped.is_empty() {
                continue;
            }
            pieces += 1;
            let c = cells(&clipped);
            if (i + 1..n).any(|later| !layer[later].is_disjoint(&c)) {
                warnings.push(warning(
                    Severity::Warning,
                    "hooping_layer_order",
                    format!(
                        "A part of \"{}\" in hooping {} lies under stitching of an earlier part sewn later.",
                        o.name,
                        i + 1
                    ),
                    Some(o.id),
                    None,
                ));
            }
            layer[i].extend(c);
            let whole = clipped.len() == s.stitches.len() && holders.contains(&i);
            parts[i].push(Part { object: k, stitches: clipped, whole });
        }
        if pieces > 1 {
            split_count += 1;
        }
    }
    if split_count > 0 {
        warnings.push(warning(
            Severity::Info,
            "hooping_split",
            format!("{split_count} object(s) are split between hoopings with {overlap:.1} mm overlap."),
            None,
            None,
        ));
    }
    if uncovered_drops > 0 {
        warnings.push(warning(
            Severity::Error,
            "hooping_uncovered",
            format!("{uncovered_drops} needle drops lie outside every hooping; add or move a hooping."),
            None,
            uncovered.first().and_then(|p: &Polyline| p.points.first().copied()),
        ));
    }
    for (i, h) in hoopings.iter().enumerate() {
        if fields[i].is_some() && parts[i].is_empty() {
            warnings.push(warning(
                Severity::Info,
                "hooping_empty",
                format!("{} sews nothing.", hooping_label(h, i)),
                None,
                Some(h.center),
            ));
        }
    }
    // ---- registration marks ---------------------------------------------------------------
    let mut lead: Vec<Vec<Point>> = vec![Vec::new(); n];
    let mut tail: Vec<Vec<Point>> = vec![Vec::new(); n];
    let mut marks_in: Vec<Vec<Point>> = vec![Vec::new(); n];
    let mut marks_out: Vec<Vec<Point>> = vec![Vec::new(); n];
    if settings.registration_marks {
        let all: Vec<Point> = sewn.iter().flat_map(|(_, s)| needle_drops(&s.stitches)).collect();
        let index = DropIndex::new(&all);
        for i in 1..n {
            let Some(fi) = fields[i] else { continue };
            if parts[i].is_empty() {
                continue;
            }
            let reach = kasnak_plan::MARK_ARM + 1.0;
            let (inner_i, b) = (fi.inset(reach), fi.bounds());
            // The earlier hooping this one overlaps most.
            let mut best: Option<(usize, Vec<Point>)> = None;
            for j in 0..i {
                let Some(fj) = fields[j] else { continue };
                if parts[j].is_empty() {
                    continue;
                }
                let inner_j = fj.inset(reach);
                let mut cand = Vec::new();
                let step = 2.0;
                let mut y = b.min.y;
                while y <= b.max.y {
                    let mut x = b.min.x;
                    while x <= b.max.x {
                        let p = Point::new(x, y);
                        if inner_i.contains(p) && inner_j.contains(p) {
                            cand.push(p);
                        }
                        x += step;
                    }
                    y += step;
                }
                if best.as_ref().is_none_or(|(_, c)| cand.len() > c.len()) {
                    best = Some((j, cand));
                }
            }
            let Some((j, cand)) = best.filter(|(_, c)| !c.is_empty()) else {
                warnings.push(warning(
                    Severity::Warning,
                    "hooping_no_marks",
                    format!(
                        "{} does not overlap an earlier hooping enough for registration marks.",
                        hooping_label(&hoopings[i], i)
                    ),
                    None,
                    Some(hoopings[i].center),
                ));
                continue;
            };
            let clear: Vec<f64> = cand.iter().map(|p| index.clearance(*p, 2.0 * MARK_CLEARANCE)).collect();
            let best_clear = clear.iter().copied().fold(0.0, f64::max);
            let want = MARK_CLEARANCE.min(best_clear);
            let ok: Vec<usize> = (0..cand.len()).filter(|&k| clear[k] >= want - 1e-9).collect();
            // Two marks as far apart as possible among the clear candidates.
            let mut pair = (ok[0], ok[0], 0.0);
            let stride = (ok.len() / 300).max(1);
            for a in ok.iter().step_by(stride) {
                for b in ok.iter().step_by(stride) {
                    let d = cand[*a].dist(cand[*b]);
                    if d > pair.2 {
                        pair = (*a, *b, d);
                    }
                }
            }
            let mut marks = vec![cand[pair.0]];
            if pair.2 >= 10.0 {
                marks.push(cand[pair.1]);
            }
            if best_clear < MARK_CLEARANCE {
                warnings.push(warning(
                    Severity::Warning,
                    "hooping_marks_on_design",
                    format!(
                        "The registration marks between hoopings {} and {} lie on the design (no bare fabric in the overlap).",
                        j + 1,
                        i + 1
                    ),
                    None,
                    Some(marks[0]),
                ));
            }
            for m in marks {
                marks_in[i].push(m);
                marks_out[j].push(m);
                let cross = kasnak_plan::crosshair(m);
                lead[i].extend(std::iter::once(Point::new(f64::NAN, f64::NAN)).chain(cross.iter().copied()));
                tail[j].extend(std::iter::once(Point::new(f64::NAN, f64::NAN)).chain(cross));
            }
        }
    }
    Split { fields, parts, lead, tail, marks_in, marks_out, uncovered, uncovered_drops, warnings }
}

/// Runs separated by NaN points → separate runs.
fn runs(points: &[Point]) -> Vec<Vec<Point>> {
    points.split(|p| !p.is_finite()).filter(|r| r.len() > 1).map(|r| r.to_vec()).collect()
}

/// Grid of needle drops for clearance queries.
struct DropIndex {
    cell: f64,
    map: HashMap<(i64, i64), Vec<Point>>,
}

impl DropIndex {
    fn new(points: &[Point]) -> DropIndex {
        let cell = 4.0;
        let mut map: HashMap<(i64, i64), Vec<Point>> = HashMap::new();
        for p in points {
            map.entry(((p.x / cell).floor() as i64, (p.y / cell).floor() as i64)).or_default().push(*p);
        }
        DropIndex { cell, map }
    }

    /// Distance to the nearest needle drop, capped at `cap`.
    fn clearance(&self, p: Point, cap: f64) -> f64 {
        let r = (cap / self.cell).ceil() as i64;
        let (cx, cy) = ((p.x / self.cell).floor() as i64, (p.y / self.cell).floor() as i64);
        let mut best = cap;
        for x in cx - r..=cx + r {
            for y in cy - r..=cy + r {
                if let Some(v) = self.map.get(&(x, y)) {
                    for q in v {
                        best = best.min(q.dist(p));
                    }
                }
            }
        }
        best
    }
}

/// One planned hooping: its pattern in hoop coordinates.
struct Planned {
    pattern: StitchPattern,
}

/// A light copy of `o` for planning (no shape data; text stays text).
fn light(o: &Object) -> Object {
    let mut c = o.clone();
    c.shape = match &o.shape {
        Shape::Text(_) => Shape::Text(TextSpec::default()),
        _ => Shape::Points { points: Vec::new() },
    };
    c
}

impl Engine {
    /// Plan every hooping (hoop coordinates). `colorway` picks the threads.
    fn plan_hoopings(
        &mut self,
        colorway: Option<usize>,
    ) -> Result<(Split, Vec<Option<Planned>>, SewingView)> {
        let design = self.design_arc();
        self.plan_hoopings_for(&design, colorway)
    }

    /// [`Engine::plan_hoopings`] for `design`: the document, or a copy of it with other hoopings
    /// / hooping settings (live previews). The objects are always the document's.
    fn plan_hoopings_for(
        &mut self,
        design: &Arc<Design>,
        colorway: Option<usize>,
    ) -> Result<(Split, Vec<Option<Planned>>, SewingView)> {
        let design = design.clone();
        if design.hoopings.is_empty() {
            return Err(Error::Invalid("the design has no hoopings".into()));
        }
        self.check_colorway(colorway)?;
        let view = self.sewing_view();
        let split = split(&view, &design, &design.hoopings);
        let machine = self.machine();
        let fabric = self.fabric();
        let options = kasnak_plan::PlanOptions::for_design(&design);
        let sewn = view.objects();
        let n = design.hoopings.len();
        let settings = &design.settings;
        let mut out = Vec::with_capacity(n);
        let first_sewn = split.parts.iter().position(|p| !p.is_empty());
        for i in 0..n {
            let (Some(field), false) = (split.fields[i], split.parts[i].is_empty()) else {
                out.push(None);
                continue;
            };
            let local = |p: Point| field.local(p);
            let mut sub = Design::new();
            sub.meta = design.meta.clone();
            sub.settings = settings.clone();
            sub.palette = design.colorway_palette(colorway);
            sub.branches = view.design.branches.clone();
            let anchor = |a: Anchor| match a {
                Anchor::Point { at } if field.contains(at) => Anchor::Point { at: local(at) },
                Anchor::Point { .. } => Anchor::Auto,
                other => other,
            };
            sub.settings.start = anchor(settings.start);
            sub.settings.end = anchor(settings.end);
            let mut stitches: Vec<ObjectStitches> = Vec::with_capacity(split.parts[i].len());
            for part in &split.parts[i] {
                let (o, whole) = (sewn[part.object].0, sewn[part.object].1);
                let mut c = light(o);
                // Pins move with the part that has the object's nearest needle drop.
                c.pins.retain(|pin| {
                    let best =
                        needle_drops(&whole.stitches).map(|p| p.dist(pin.at)).fold(f64::INFINITY, f64::min);
                    let mine =
                        needle_drops(&part.stitches).map(|p| p.dist(pin.at)).fold(f64::INFINITY, f64::min);
                    mine <= best + 1e-9
                });
                for pin in &mut c.pins {
                    pin.at = local(pin.at);
                }
                if !sub.objects.iter().any(|x| x.id == c.id) {
                    sub.objects.push(c);
                }
                let cmds = part.stitches.iter().map(|s| {
                    let q = local(s.pos());
                    StitchCmd::new(q.x, q.y, s.kind)
                });
                stitches.push(ObjectStitches::new(o.id, cmds.collect()));
            }
            // Basting of this hooping, axis-aligned in the hoop, inside the field.
            let basting = if settings.hooping.baste_each
                || (Some(i) == first_sewn && !settings.basting.is_off())
            {
                let when =
                    if settings.basting.is_off() { kasnak_core::Basting::First } else { settings.basting };
                let bounds = Rect::from_points(
                    stitches.iter().flat_map(|s| needle_drops(&s.stitches).collect::<Vec<_>>()),
                );
                let ring = kasnak_plan::basting_ring(
                    bounds,
                    settings.basting_margin,
                    kasnak_plan::BASTING_STITCH.min(machine.max_stitch.max(1.0)),
                    Some(&field.at_origin()),
                );
                (!ring.is_empty()).then_some(BastingRun { when, ring })
            } else {
                None
            };
            let to_local = |pts: &[Point]| -> Vec<Vec<Point>> {
                runs(pts).into_iter().map(|r| r.into_iter().map(local).collect()).collect()
            };
            let extras =
                PlanExtras { lead: to_local(&split.lead[i]), tail: to_local(&split.tail[i]), basting };
            let refs: Vec<&ObjectStitches> = stitches.iter().collect();
            let ctx = kasnak_plan::PlanContext { machine: &machine, fabric: &fabric };
            let mut pattern = kasnak_plan::plan_with_extras(&sub, &refs, &ctx, &options, &extras)?;
            pattern.name = design.meta.name.clone();
            out.push(Some(Planned { pattern }));
        }
        Ok((split, out, view))
    }

    /// How the design splits over its hoopings (D-58; see `hooping.rs`).
    pub fn hooping_plan(&mut self) -> Result<HoopingPlan> {
        let _maths = self.maths();
        self.hooping_plan_with(None, None)
    }

    /// [`Engine::hooping_plan`] with other hoopings and / or hooping settings than the
    /// document's (`None` = the document's), for live previews while the user drags hoops or
    /// edits the settings. Nothing changes in the document or its history; the objects'
    /// stitches come from the cache.
    pub fn hooping_plan_with(
        &mut self,
        hoopings: Option<&[Hooping]>,
        settings: Option<&HoopingSettings>,
    ) -> Result<HoopingPlan> {
        let _maths = self.maths();
        let design = if hoopings.is_none() && settings.is_none() {
            self.design_arc()
        } else {
            let mut d = (*self.design_arc()).clone();
            if let Some(h) = hoopings {
                d.hoopings = h.to_vec();
            }
            if let Some(s) = settings {
                d.settings.hooping = s.clone();
            }
            Arc::new(d)
        };
        Ok(self.summarize(&design, None)?.0)
    }

    /// The plan of `design`'s hoopings with the split and the planned hoopings behind it.
    fn summarize(
        &mut self,
        design: &Arc<Design>,
        colorway: Option<usize>,
    ) -> Result<(HoopingPlan, Split, Vec<Option<Planned>>)> {
        let (split, planned, view) = self.plan_hoopings_for(design, colorway)?;
        let sewn: Vec<Object> = view.objects().iter().map(|(o, _)| (*o).clone()).collect();
        let regions = Regions {
            fields: &split.fields,
            half_overlap: design.settings.hooping.overlap.clamp(0.0, 50.0) / 2.0,
        };
        let mut hoopings = Vec::with_capacity(design.hoopings.len());
        for (i, h) in design.hoopings.iter().enumerate() {
            let mut outlines = Vec::new();
            for part in &split.parts[i] {
                let o = &sewn[part.object];
                let Ok(polys) = self.outlines_of(o) else { continue };
                if part.whole {
                    outlines.extend(polys.iter().cloned());
                    continue;
                }
                for poly in polys.iter() {
                    let mut pts = poly.points.clone();
                    if poly.closed && !pts.is_empty() {
                        pts.push(pts[0]);
                    }
                    let mut cur: Vec<Point> = Vec::new();
                    for w in pts.windows(2) {
                        for (t0, t1) in regions.clip(i, w[0], w[1]) {
                            let (a, b) = (w[0].lerp(w[1], t0), w[0].lerp(w[1], t1));
                            if cur.last().is_none_or(|l| l.dist(a) > 1e-9) {
                                if cur.len() > 1 {
                                    outlines
                                        .push(Polyline { points: std::mem::take(&mut cur), closed: false });
                                }
                                cur = vec![a];
                            }
                            cur.push(b);
                        }
                    }
                    if cur.len() > 1 {
                        outlines.push(Polyline { points: cur, closed: false });
                    }
                }
            }
            let (stitch_count, color_count) = planned[i]
                .as_ref()
                .map(|p| (p.pattern.stitch_count(), p.pattern.threads.len()))
                .unwrap_or((0, 0));
            hoopings.push(HoopingSummary {
                id: h.id,
                stitch_count,
                color_count,
                outlines,
                marks_in: split.marks_in[i].clone(),
                marks_out: split.marks_out[i].clone(),
            });
        }
        let plan =
            HoopingPlan { hoopings, uncovered: split.uncovered.clone(), warnings: split.warnings.clone() };
        Ok((plan, split, planned))
    }

    /// The hooping order sheet (report kind `hoopings`, D-58): one entry per hooping in sewing
    /// order with its hoop and placement, stitch count, colour blocks, sewing time, registration
    /// marks (design mm; `marks_in` = sewn first, aligning to an earlier hooping; `marks_out` =
    /// sewn last for a later one), part outlines and machine-file name (`"<design> - k of n"`
    /// plus the machine's first format; `None` for a hooping that sews nothing). Empty for a
    /// design without hoopings.
    pub(crate) fn hooping_sheet(
        &mut self,
        colorway: Option<usize>,
    ) -> Result<Vec<kasnak_report::HoopingSheetEntry>> {
        let design = self.design_arc();
        if design.hoopings.is_empty() {
            return Ok(Vec::new());
        }
        let (plan, split, planned) = self.summarize(&design, colorway)?;
        let machine = self.machine();
        let model = crate::TimeModel::for_machine(&machine);
        let ext = machine.formats.first().map(|f| f.trim().to_ascii_lowercase()).filter(|f| !f.is_empty());
        let title = match sanitize_file_stem(&design.meta.name) {
            s if s.is_empty() => "design".to_string(),
            s => s,
        };
        let sewn = |i: usize| planned[i].as_ref().map(|p| &p.pattern).filter(|p| p.stitch_count() > 0);
        let total = (0..design.hoopings.len()).filter(|&i| sewn(i).is_some()).count();
        let mut k = 0;
        let mut out = Vec::with_capacity(design.hoopings.len());
        for (i, h) in design.hoopings.iter().enumerate() {
            let pattern = sewn(i);
            let file = pattern.map(|_| {
                k += 1;
                match &ext {
                    Some(e) => format!("{title} - {k} of {total}.{e}"),
                    None => format!("{title} - {k} of {total}"),
                }
            });
            out.push(kasnak_report::HoopingSheetEntry {
                name: if h.name.trim().is_empty() { format!("Hooping {}", i + 1) } else { h.name.clone() },
                hoop: Some(h.hoop.clone()),
                center: h.center,
                rotation_deg: h.rotation_deg,
                stitch_count: pattern.map_or(0, |p| p.stitch_count()),
                threads: pattern.map(|p| p.threads.clone()).unwrap_or_default(),
                estimated_seconds: pattern.map_or(0.0, |p| model.estimate(p)),
                marks_in: split.marks_in[i].clone(),
                marks_out: split.marks_out[i].clone(),
                outlines: plan.hoopings[i].outlines.clone(),
                file,
            });
        }
        Ok(out)
    }

    /// One machine file per hooping, in sewing order, each centred on its hoop (D-58; see
    /// `hooping.rs`). Errors while parts of the design lie outside every hooping.
    pub fn export_hoopings(
        &mut self,
        format: Format,
        options: &crate::ExportOptions,
    ) -> Result<Vec<NamedFile>> {
        let _maths = kasnak_core::fmath::Scope::for_version(self.design.settings.defaults_version);
        if !format.can_write() {
            return Err(Error::Unsupported(format!("Kasnak cannot write {} files", format.extension())));
        }
        let (split, planned, _) = self.plan_hoopings(options.colorway)?;
        if split.uncovered_drops > 0 {
            return Err(Error::Invalid(format!(
                "{} needle drops lie outside every hooping; add or move a hooping before exporting",
                split.uncovered_drops
            )));
        }
        let design = self.design_arc();
        let machine = self.machine();
        let palette = design.colorway_palette(options.colorway);
        let needles = &design.settings.needles;
        let files: Vec<&StitchPattern> =
            planned.iter().flatten().map(|p| &p.pattern).filter(|p| p.stitch_count() > 0).collect();
        let total = files.len();
        let title = match sanitize_file_stem(&design.meta.name) {
            s if s.is_empty() => "design".to_string(),
            s => s,
        };
        let ext = format.extension();
        let mut out = Vec::with_capacity(total);
        for (k, pattern) in files.into_iter().enumerate() {
            let label = format!("{title} - {} of {total}", k + 1);
            let block_needles: Vec<u8> = pattern
                .threads
                .iter()
                .map(|t| {
                    palette.iter().position(|p| p == t).and_then(|s| needles.get(s).copied()).unwrap_or(0)
                })
                .collect();
            let write =
                kasnak_formats::WriteOptions { name: Some(label.clone()), timestamp: current_timestamp() };
            let bytes =
                kasnak_formats::write_with_needles(format, pattern, &machine, &write, &block_needles)?;
            out.push(NamedFile { name: format!("{label}.{ext}"), bytes });
        }
        Ok(out)
    }

    /// The stitch stream of hooping `index` (0-based, in `Design::hoopings` order) as its file
    /// sews it: the parts of the objects in this hooping with their locks, travel and trims, the
    /// registration marks (first / last) and the basting run, in **hoop coordinates** (origin =
    /// hoop centre, hoop axes; map with the hooping's `center` and `rotation_deg` to place it on
    /// the design). For the simulator and the hooping preview. Errors: no hoopings, or the
    /// hooping sews nothing.
    pub fn hooping_pattern(&mut self, index: usize) -> Result<Arc<StitchPattern>> {
        let _maths = self.maths();
        let (_, planned, _) = self.plan_hoopings(None)?;
        planned
            .into_iter()
            .nth(index)
            .flatten()
            .map(|p| Arc::new(p.pattern))
            .ok_or_else(|| Error::Invalid(format!("hooping {index} sews nothing")))
    }
}
