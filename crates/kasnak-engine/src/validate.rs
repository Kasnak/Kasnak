//! Validation rules (PLAN.md §6.14). Codes are stable; see `docs/engine/engine.md`.
//!
//! Wave Z (D-66): the pre-flight checks take their limits from the machine's `check_limits`
//! (a missing value = the built-in constant below); findings about particular stitches carry
//! `stitches`, a half-open index range into the planned pattern's commands; issues listed in
//! `Design::hidden_issues` are still returned, marked `hidden`.

use kasnak_core::fmath::KMath as _;
use crate::geometry::{column_width, max_inscribed_diameter, object_outlines, transform_scale};
use crate::{Severity, Warning};
use kasnak_core::{
    CmdKind, Design, Hoop, HoopShape, MachineProfile, Object, ObjectId, ObjectStitches, Point, Rect, Shape,
    StitchKind, StitchPattern,
};

use std::collections::HashMap;
use std::sync::Arc;

/// Thread coverage limit for the density check: mm of thread per mm² averaged over a 2 × 2 mm
/// window. One layer at the PLAN D-33 spacing (0.2 mm between rows) is about 5 plus underlay;
/// professionally digitized designs measure 14–17 where layers overlap and sew fine, so the limit
/// is set at roughly four layers.
pub const DENSITY_LIMIT: f64 = 20.0;
/// Objects whose stitches fit inside this size (mm) are "tiny".
pub const TINY_OBJECT_MM: f64 = 1.0;

// ----- built-in check limits (wave Z, D-66; `CheckLimits` overrides each) --------------------

/// Satin at most this wide (mm) sews as a ridge of needle holes, not a column: the narrowest
/// satin in the professional reference designs is 0.5 mm (reference-metrics §13.2).
pub const NARROWEST_SATIN_MM: f64 = 0.5;
/// Fills smaller than this (mm) in both directions cannot lay down rows of 4 mm tatami
/// stitches with underlay and pull compensation; they sew as a knot (satin or a run suits them).
pub const SMALLEST_FILL_MM: f64 = 2.0;
/// Fill parts narrower than this (mm) are a row or two of short stitches that pull into a gap
/// or ridge; a satin column is the usual answer (reference fills turn to satin below ~1 mm).
pub const NARROWEST_FILL_MM: f64 = 1.0;
/// Capital letters lower than this (mm) close up; Kasnak's small-text font is made for 5 mm
/// (reference-metrics §13.2) and 5 mm is the common shop minimum.
pub const SMALLEST_LETTERS_MM: f64 = 5.0;
/// A jump thread longer than this (mm) left uncut lies loose on the work and snags; the
/// reference designs cut every connector of 4 mm and more (reference-metrics §6).
pub const LONGEST_UNCUT_JUMP_MM: f64 = 4.0;
/// Stitching between two cuts spanning less than this (mm) has nothing to hold the thread
/// when the trimmer pulls it: the piece pulls out (Kasnak's own pieces start at 1 mm, the
/// smallest part the hooping split keeps is 0.5 mm of thread).
pub const SHORTEST_PIECE_MM: f64 = 1.0;
/// Room (mm) kept free at the edge of the sewing field so the presser foot clears the hoop;
/// the same margin "fit to hoop" leaves.
pub const HOOP_MARGIN_MM: f64 = 1.0;
/// Needle drops at least this many in one spot (a [`PILE_SPOT_MM`] square) pile up: the
/// thread frays and the needle can cut the fabric. Locks and double runs reuse a hole 2–4 times;
/// Kasnak's appliqué start (three passes, each locked) reaches 8.
pub const PILE_DROPS: u32 = 10;
/// Size (mm) of a "spot" for [`PILE_DROPS`]: about a needle hole with the thread in it.
pub const PILE_SPOT_MM: f64 = 0.2;
/// Cloth narrower than this (mm) between two stitched areas closes up: pull compensation widens
/// each side by about 0.2 mm (D-48) and a thread is 0.4 mm wide ([`crate::THREAD_WIDTH`]): 2 × 0.2 + 0.4.
pub const NARROWEST_GAP_MM: f64 = 0.8;
/// Areas closer than this (mm) touch on purpose (the outline flattening tolerance).
const TOUCH_MM: f64 = 0.05;

/// The check limits of a machine: its `check_limits`, else the built-in values.
pub(crate) struct Limits {
    narrowest_satin: f64,
    /// `None` = each satin's own split width.
    widest_satin: Option<f64>,
    smallest_fill: f64,
    pub(crate) narrowest_fill: f64,
    smallest_letters: f64,
    narrowest_gap: f64,
    longest_uncut_jump: f64,
    shortest_piece: f64,
    density: f64,
    hoop_margin: f64,
}

impl Limits {
    pub(crate) fn of(machine: &MachineProfile) -> Limits {
        let c = machine.check_limits.clone().unwrap_or_default();
        // A hand-edited `.kasmachine` may hold anything: only finite, non-negative values count.
        let ok = |v: Option<f64>| v.filter(|x| x.is_finite() && *x >= 0.0);
        Limits {
            narrowest_satin: ok(c.narrowest_satin).unwrap_or(NARROWEST_SATIN_MM),
            widest_satin: ok(c.widest_satin),
            smallest_fill: ok(c.smallest_fill).unwrap_or(SMALLEST_FILL_MM),
            narrowest_fill: ok(c.narrowest_fill).unwrap_or(NARROWEST_FILL_MM),
            smallest_letters: ok(c.smallest_letters).unwrap_or(SMALLEST_LETTERS_MM),
            narrowest_gap: ok(c.narrowest_gap).unwrap_or(NARROWEST_GAP_MM),
            longest_uncut_jump: ok(c.longest_uncut_jump).unwrap_or(LONGEST_UNCUT_JUMP_MM),
            shortest_piece: ok(c.shortest_piece_between_cuts).unwrap_or(SHORTEST_PIECE_MM),
            density: ok(c.density).unwrap_or(DENSITY_LIMIT),
            hoop_margin: ok(c.hoop_margin).unwrap_or(HOOP_MARGIN_MM),
        }
    }
}

type Key = (i64, i64);

/// Position key at 1 µm.
fn key(p: Point) -> Key {
    ((p.x * 1000.0).round() as i64, (p.y * 1000.0).round() as i64)
}

/// A grid cell as one `u64` that sorts like `(x, y)` (cells within ±2³¹; sorting these is
/// several times faster than sorting tuples).
fn pack(x: i64, y: i64) -> u64 {
    let half = |v: i64| (v.clamp(i32::MIN as i64, i32::MAX as i64) - i32::MIN as i64) as u64;
    (half(x) << 32) | half(y)
}

fn unpack(k: u64) -> Key {
    ((k >> 32) as i64 + i32::MIN as i64, (k & 0xffff_ffff) as i64 + i32::MIN as i64)
}

/// Pattern range of the stitch between `a` and `b` (the planner may sew it backwards), for
/// findings that point at a stitch. A linear search: findings are few.
fn segment(pattern: &StitchPattern, a: Point, b: Point) -> Option<[usize; 2]> {
    let (a, b) = (key(a), key(b));
    pattern
        .commands
        .windows(2)
        .position(|w| {
            let (p, q) = (key(w[0].pos()), key(w[1].pos()));
            w[0].kind == CmdKind::Stitch
                && w[1].kind == CmdKind::Stitch
                && ((p, q) == (a, b) || (p, q) == (b, a))
        })
        .map(|i| [i, i + 2])
}
/// At most this many dense areas are reported individually (after one summary warning).
const MAX_DENSITY_AREAS: usize = 3;

/// Cell size of the free-standing lace check (mm).
pub const LACE_CELL_MM: f64 = 0.5;

/// Free-standing lace (SP-02): every area must be held by the lattice or by stitching that
/// crosses it. One warning per unsupported area, at a stitched point inside it.
fn lace_checks(input: &ValidateInput, out: &mut Vec<Warning>) {
    for issue in &input.lace {
        let (code, message) = match issue.kind {
            kasnak_stitch::LaceIssueKind::Island => (
                "lace_island",
                format!(
                    "Free-standing lace: stitching of about {:.1} mm² is not connected to the rest of the lace; it will fall out when the stabiliser is washed away. Join it with a lattice or overlapping stitches.",
                    issue.area
                ),
            ),
            kasnak_stitch::LaceIssueKind::OneDirection => (
                "lace_one_direction",
                format!(
                    "Free-standing lace: an area of about {:.1} mm² has stitches in one direction only; it will unravel without the stabiliser. Add a crossing layer (lattice or underlay at another angle).",
                    issue.area
                ),
            ),
        };
        out.push(warn(Severity::Warning, code, message, None, Some(issue.at)));
    }
}

/// One visible object with its generation result.
pub(crate) struct ObjectResult<'a> {
    pub object: &'a Object,
    pub stitches: std::result::Result<Arc<ObjectStitches>, String>,
    /// [`narrow_parts`] of the object (fills only; the engine caches it with the stitches).
    pub narrow: Narrow,
    /// Text the small-text font would sew better: the smallest height its own font sews well
    /// (`Some` only when the small-text font covers the text's height and is not its font).
    pub font_min: Option<f64>,
}

/// Parts of a fill narrower than the limit: (count, estimated width of the largest, its centre).
pub(crate) type Narrow = Option<(usize, f64, Point)>;

pub(crate) struct ValidateInput<'a> {
    pub design: &'a Design,
    pub machine: &'a MachineProfile,
    pub machine_known: bool,
    /// Fields of the selected user machine that were unusable and replaced (OU-03).
    pub machine_adjusted: Vec<&'static str>,
    pub fabric_known: bool,
    pub pattern: &'a StitchPattern,
    pub objects: Vec<ObjectResult<'a>>,
    /// The pattern planned in the auto-sequence order, when that order differs.
    pub resequenced: Option<StitchPattern>,
    /// Asset name of a backdrop image the engine does not have.
    pub backdrop_missing: Option<String>,
    /// Free-standing lace (SP-02, D-60): areas the lace check found unsupported (empty when
    /// `settings.lace` is off).
    pub lace: Vec<kasnak_stitch::LaceIssue>,
}

fn warn(
    severity: Severity,
    code: &str,
    message: String,
    object: Option<ObjectId>,
    position: Option<Point>,
) -> Warning {
    Warning { severity, code: code.into(), message, object, position, stitches: None, hidden: false }
}

fn label(o: &Object) -> String {
    if o.name.is_empty() { format!("{} object", o.stitch.name()) } else { format!("\"{}\"", o.name) }
}

pub(crate) fn validate(input: &ValidateInput) -> Vec<Warning> {
    let mut out = Vec::new();
    let design = input.design;
    let machine = input.machine;
    let limits = Limits::of(machine);

    if !input.machine_known {
        out.push(warn(
            Severity::Warning,
            "unknown_machine",
            format!(
                "Machine profile \"{}\" is unknown; using \"{}\" instead.",
                design.settings.machine, machine.id
            ),
            None,
            None,
        ));
    }
    if !input.machine_adjusted.is_empty() {
        out.push(warn(
            Severity::Warning,
            "invalid_machine",
            format!(
                "Machine profile \"{}\" has unusable values ({}); safe values are used instead.",
                design.settings.machine,
                input.machine_adjusted.join(", ")
            ),
            None,
            None,
        ));
    }
    if !input.fabric_known {
        out.push(warn(
            Severity::Warning,
            "unknown_fabric",
            format!("Fabric profile \"{}\" is unknown; using the default fabric.", design.settings.fabric),
            None,
            None,
        ));
    }

    hoop_checks(input, &limits, &mut out);
    if let Some(name) = &input.backdrop_missing {
        out.push(warn(
            Severity::Warning,
            "backdrop_missing",
            format!("The backdrop image \"{name}\" is missing; add the image again or remove the backdrop."),
            None,
            None,
        ));
    }

    // ---- per object ---------------------------------------------------------------------
    for r in &input.objects {
        let o = r.object;
        match &r.stitches {
            Err(msg) => out.push(warn(
                Severity::Error,
                "object_failed",
                format!("Could not generate stitches for {}: {msg}. It is left out of the design.", label(o)),
                Some(o.id),
                object_anchor(o),
            )),
            Ok(s) => object_checks(r, s, machine, &limits, input.pattern, &mut out),
        }
    }
    // Guides are never stitched (OS-13): no warnings about them.
    for o in design.objects.iter().filter(|o| !o.guide) {
        // Tartan stripes and satin lanes sew their own threads (FS-20, OS-15).
        let bad =
            std::iter::once(o.thread).chain(o.stitch.extra_threads()).find(|t| *t >= design.palette.len());
        if let Some(t) = bad {
            out.push(warn(
                Severity::Warning,
                "thread_out_of_range",
                format!(
                    "{} uses thread #{} but the palette has {} threads; it is sewn in black.",
                    label(o),
                    t + 1,
                    design.palette.len()
                ),
                Some(o.id),
                None,
            ));
        }
    }

    planned_stream_checks(input, &mut out);
    cut_checks(input, &limits, &mut out);
    gap_checks(input, limits.narrowest_gap, &mut out);
    fill_direction_checks(input, &mut out);
    pile_checks(input, &mut out);
    density_checks(input, limits.density, &mut out);
    thread_stack_checks(input, &mut out);
    sequence_checks(input, &mut out);
    lace_checks(input, &mut out);

    for w in &mut out {
        w.hidden = design.hidden_issues.iter().any(|h| h.code == w.code && h.object == w.object);
    }
    // Errors first, then warnings, then infos (stable within a severity).
    out.sort_by_key(|w| match w.severity {
        Severity::Error => 0,
        Severity::Warning => 1,
        Severity::Info => 2,
    });
    out
}

fn object_anchor(o: &Object) -> Option<Point> {
    object_outlines(o).ok().and_then(|polys| {
        let b = crate::geometry::polylines_bounds(&polys);
        if b.is_empty() { None } else { Some(b.center()) }
    })
}

/// Sewing area of a hoop (mm²), for picking the smallest one.
fn field_area(h: &Hoop) -> f64 {
    match h.shape {
        HoopShape::Rect => h.width * h.height,
        HoopShape::Oval => std::f64::consts::FRAC_PI_4 * h.width * h.height,
    }
}

/// A hoop with a usable size.
fn usable(h: &Hoop) -> bool {
    h.width.is_finite() && h.height.is_finite() && h.width > 0.0 && h.height > 0.0
}

/// The design's needle positions, reduced to what the hoop checks need: the bounding box and
/// (computed on demand, for oval hoops) the convex hull.
struct Footprint {
    bounds: Rect,
    points: Vec<Point>,
    hull: Option<Vec<Point>>,
}

impl Footprint {
    fn hull(&mut self) -> &[Point] {
        if self.hull.is_none() {
            self.hull = Some(kasnak_geom::convex_hull(&self.points));
        }
        self.hull.as_deref().unwrap_or(&[])
    }

    /// Can the design be placed inside the hoop's sewing field (any position)? `rotated`
    /// turns the design by 90°.
    fn fits(&mut self, h: &Hoop, rotated: bool) -> bool {
        let (hw, hh) = if rotated { (h.height, h.width) } else { (h.width, h.height) };
        match h.shape {
            HoopShape::Rect => self.bounds.width() <= hw + 1e-6 && self.bounds.height() <= hh + 1e-6,
            HoopShape::Oval => {
                // Scale the ellipse to a unit circle: the design fits iff the smallest circle
                // enclosing its scaled points has a radius ≤ 1.
                if self.bounds.width() > hw + 1e-6 || self.bounds.height() > hh + 1e-6 {
                    return false;
                }
                let (sx, sy) = (2.0 / hw, 2.0 / hh);
                let scaled: Vec<Point> = self.hull().iter().map(|p| Point::new(p.x * sx, p.y * sy)).collect();
                let (_, r) = min_enclosing_circle(&scaled);
                r <= 1.0 + 1e-6 * sx.max(sy)
            }
        }
    }

    /// Does the design stay inside the hoop's sewing field around the hoop centre (origin)?
    fn inside(&mut self, h: &Hoop) -> bool {
        let (a, b) = (h.width / 2.0, h.height / 2.0);
        let field = Rect::new(Point::new(-a, -b), Point::new(a, b)).inflate(1e-6);
        if !(field.contains(self.bounds.min) && field.contains(self.bounds.max)) {
            return false;
        }
        match h.shape {
            HoopShape::Rect => true,
            HoopShape::Oval => {
                let eps = 1e-6 / a.min(b);
                self.hull().iter().all(|p| (p.x / a).powi(2) + (p.y / b).powi(2) <= 1.0 + eps)
            }
        }
    }
}

/// Smallest circle enclosing `pts` (centre, radius): randomized incremental algorithm
/// (Welzl, 1991), expected linear time; points are visited in a fixed pseudo-random order so
/// the result is reproducible.
pub(crate) fn min_enclosing_circle(pts: &[Point]) -> (Point, f64) {
    let mut p: Vec<Point> = pts.iter().copied().filter(|q| q.is_finite()).collect();
    if p.is_empty() {
        return (Point::ZERO, 0.0);
    }
    let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
    for i in (1..p.len()).rev() {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        p.swap(i, (seed >> 33) as usize % (i + 1));
    }
    let outside = |c: Point, r: f64, q: Point| q.dist(c) > r * (1.0 + 1e-12) + 1e-12;
    let (mut c, mut r) = (p[0], 0.0);
    for i in 1..p.len() {
        if !outside(c, r, p[i]) {
            continue;
        }
        (c, r) = (p[i], 0.0);
        for j in 0..i {
            if !outside(c, r, p[j]) {
                continue;
            }
            c = p[i].lerp(p[j], 0.5);
            r = p[i].dist(p[j]) / 2.0;
            for k in 0..j {
                if outside(c, r, p[k]) {
                    (c, r) = circle_through(p[i], p[j], p[k]);
                }
            }
        }
    }
    (c, r)
}

/// Smallest circle through / around three points (circumcircle, or the widest pair's circle
/// when the points are collinear or the triangle is obtuse).
fn circle_through(a: Point, b: Point, c: Point) -> (Point, f64) {
    let pair = |p: Point, q: Point| (p.lerp(q, 0.5), p.dist(q) / 2.0);
    let candidates = [pair(a, b), pair(b, c), pair(a, c)];
    let covers = |(m, r): (Point, f64)| [a, b, c].iter().all(|q| q.dist(m) <= r * (1.0 + 1e-12) + 1e-12);
    let mut best: Option<(Point, f64)> =
        candidates.into_iter().filter(|&x| covers(x)).min_by(|x, y| x.1.total_cmp(&y.1));
    let d = 2.0 * (a.x * (b.y - c.y) + b.x * (c.y - a.y) + c.x * (a.y - b.y));
    if d.abs() > 1e-18 {
        let (a2, b2, c2) = (a.dot(a), b.dot(b), c.dot(c));
        let m = Point::new(
            (a2 * (b.y - c.y) + b2 * (c.y - a.y) + c2 * (a.y - b.y)) / d,
            (a2 * (c.x - b.x) + b2 * (a.x - c.x) + c2 * (b.x - a.x)) / d,
        );
        let r = m.dist(a).max(m.dist(b)).max(m.dist(c));
        if m.is_finite() && best.is_none_or(|(_, br)| r < br) {
            best = Some((m, r));
        }
    }
    best.unwrap_or_else(|| {
        // Degenerate: the widest pair.
        candidates.into_iter().max_by(|x, y| x.1.total_cmp(&y.1)).unwrap_or((a, 0.0))
    })
}

fn hoop_checks(input: &ValidateInput, limits: &Limits, out: &mut Vec<Warning>) {
    let points: Vec<Point> = input.pattern.commands.iter().filter(|c| c.is_move()).map(|c| c.pos()).collect();
    let b = Rect::from_points(points.iter().copied());
    if b.is_empty() {
        return;
    }
    let mut fp = Footprint { bounds: b, points, hull: None };
    let (w, h) = (b.width(), b.height());
    let machine = input.machine;
    let settings = &input.design.settings;
    let selected = settings.hoop.as_ref();
    // The design's own user hoop (D-44) wins over a machine hoop with the same id.
    let custom = settings.custom_hoop.as_ref().filter(|c| Some(&c.id) == selected);
    let found = match custom {
        Some(c) if usable(c) => Some(c),
        Some(_) => None,
        None => selected.and_then(|id| machine.hoops.iter().find(|h| &h.id == id)),
    };
    if let (Some(id), None) = (selected, found) {
        let message = if custom.is_some() {
            format!("Custom hoop \"{id}\" has no usable size; checking against the machine's default hoop.")
        } else {
            format!(
                "Hoop \"{id}\" is not available for {} {}; checking against its default hoop.",
                machine.brand, machine.model
            )
        };
        out.push(warn(Severity::Warning, "unknown_hoop", message, None, None));
    }
    // The hoop the user sees: the chosen one, else the machine's first (default) hoop.
    let (hp, chosen) = match found {
        Some(hp) => (hp, true),
        None => match machine.hoops.first() {
            Some(hp) => (hp, false),
            None => return,
        },
    };
    if !usable(hp) {
        return;
    }
    let oval = hp.shape == HoopShape::Oval;
    let kind = if oval { "oval " } else { "" };
    let which = if chosen {
        format!("{kind}hoop \"{}\"", hp.name)
    } else {
        format!("the default {kind}hoop \"{}\" (no hoop chosen)", hp.name)
    };
    if !fp.fits(hp, false) {
        let rotate = if fp.fits(hp, true) { " It fits if rotated by 90°." } else { "" };
        // Hoops the user can switch to: the machine's and the design's own user hoop.
        let mut options: Vec<&Hoop> = machine.hoops.iter().filter(|x| usable(x)).collect();
        if let Some(c) =
            settings.custom_hoop.as_ref().filter(|c| usable(c) && !options.iter().any(|x| x.id == c.id))
        {
            options.push(c);
        }
        let larger = options
            .into_iter()
            .filter(|x| fp.fits(x, false))
            .min_by(|a, b| field_area(a).total_cmp(&field_area(b)))
            .map(|x| format!(" Hoop \"{}\" is large enough.", x.name))
            .unwrap_or_default();
        let message = if oval {
            format!(
                "Design is {w:.1} × {h:.1} mm and does not fit the oval sewing field of {which} \
                 ({:.0} × {:.0} mm).{rotate}{larger}",
                hp.width, hp.height
            )
        } else {
            format!(
                "Design is {w:.1} × {h:.1} mm but {which} sews at most {:.0} × {:.0} mm.{rotate}{larger}",
                hp.width, hp.height
            )
        };
        out.push(warn(Severity::Error, "hoop_too_small", message, None, Some(b.center())));
        return;
    }
    // Origin = hoop centre: does the design leave the sewing field?
    if !fp.inside(hp) {
        out.push(warn(
            Severity::Warning,
            "outside_hoop",
            format!(
                "Design extends beyond the {kind}sewing field of {which} around the hoop centre; move it \
                 towards the centre."
            ),
            None,
            Some(b.center()),
        ));
        return;
    }
    // Inside the field: does it keep the margin? Clearance of a needle position from the edge;
    // shortcut: for ovals measured along the ray from the centre (exact for round hoops, a bit
    // generous for long ovals), use the true distance if long ovals give false passes.
    let (ha, hb) = (hp.width / 2.0, hp.height / 2.0);
    let clearance = |p: Point| match hp.shape {
        HoopShape::Rect => (ha - p.x.abs()).min(hb - p.y.abs()),
        HoopShape::Oval => {
            let k = ((p.x / ha).powi(2) + (p.y / hb).powi(2)).sqrt();
            if k > 1e-9 { p.length() * (1.0 / k - 1.0) } else { ha.min(hb) }
        }
    };
    let points: &[Point] = if oval { fp.hull() } else { &fp.points };
    let closest = points.iter().map(|&p| (clearance(p), p)).min_by(|x, y| x.0.total_cmp(&y.0));
    if let Some((c, at)) = closest
        && c + 0.05 < limits.hoop_margin
    {
        out.push(warn(
            Severity::Warning,
            "near_hoop_edge",
            format!(
                "The design comes within {:.1} mm of the edge of the sewing field of {which}; keep at \
                 least {:.1} mm free so the presser foot clears the hoop. Move it towards the centre \
                 or make it a little smaller.",
                c.max(0.0),
                limits.hoop_margin
            ),
            None,
            Some(at),
        ));
    }
}

/// Satin width of an object, if it is a satin.
fn satin_width(o: &Object) -> Option<(f64, f64)> {
    let StitchKind::Satin(params) = &o.stitch else { return None };
    let width = match &o.shape {
        Shape::Column { .. } => column_width(o)?,
        Shape::Path { path } if path.is_closed() && !params.centre_line => {
            let rings = path.transform(&o.transform).flatten(crate::geometry::OUTLINE_TOLERANCE);
            max_inscribed_diameter(&rings)
        }
        Shape::Path { .. } => params.width * transform_scale(o),
        _ => return None,
    };
    Some((width, params.split_width))
}

/// Fills for the fill-size checks: tatami, contour and stipple (open and decorative fills are
/// meant to be light).
pub(crate) fn is_fill(o: &Object) -> bool {
    matches!(o.shape, Shape::Path { .. })
        && matches!(o.stitch, StitchKind::Fill(_) | StitchKind::Contour(_) | StitchKind::Stipple(_))
}

/// Parts of a fill's outline narrower than `limit`: what a disc of diameter `limit` cannot reach
/// (morphological opening). Parts smaller than `limit²` are ignored, so ordinary corners (which
/// lose their tips too) pass; spikes sharper than about 20° do not. Returns the number of
/// parts, the largest part's estimated width (2 × area / perimeter) and its centre.
pub(crate) fn narrow_parts(o: &Object, limit: f64) -> Narrow {
    use kasnak_geom::{JoinStyle, difference, offset, offset_valid, polygons_from_path};
    let Shape::Path { path } = &o.shape else { return None };
    if limit <= 0.0 {
        return None;
    }
    let polys = polygons_from_path(&path.transform(&o.transform), crate::shaping::FLATTEN_TOLERANCE);
    let r = limit / 2.0;
    let opened = offset_valid(&offset(&polys, -r, JoinStyle::Round), r, JoinStyle::Round);
    let parts: Vec<_> =
        difference(&polys, &opened).into_iter().filter(|p| p.area() >= limit * limit).collect();
    let worst = parts.iter().max_by(|a, b| a.area().total_cmp(&b.area()))?;
    Some((parts.len(), 2.0 * worst.area() / worst.perimeter().max(1e-9), worst.bounds().center()))
}

fn object_checks(
    r: &ObjectResult,
    s: &ObjectStitches,
    machine: &MachineProfile,
    limits: &Limits,
    pattern: &StitchPattern,
    out: &mut Vec<Warning>,
) {
    let (o, narrow, font_min) = (r.object, r.narrow, r.font_min);
    let count = s.stitch_count();
    if count == 0 {
        out.push(warn(
            Severity::Warning,
            "empty_object",
            format!("{} produces no stitches.", label(o)),
            Some(o.id),
            object_anchor(o),
        ));
        return;
    }
    let b = s.bounds();
    let tiny = b.width().max(b.height()) < TINY_OBJECT_MM;
    if tiny && !matches!(o.stitch, StitchKind::Imported) {
        out.push(warn(
            Severity::Warning,
            "tiny_object",
            format!(
                "{} is only {:.2} × {:.2} mm; objects smaller than about {TINY_OBJECT_MM} mm cannot sew cleanly.",
                label(o),
                b.width(),
                b.height()
            ),
            Some(o.id),
            Some(b.center()),
        ));
    }
    if let Some((width, split)) = satin_width(o) {
        let message = match limits.widest_satin {
            None if width > split + 0.05 => Some(format!(
                "Satin {} is up to {width:.1} mm wide (split width {split:.1} mm); wide parts are \
                 sewn as split satin. Consider a fill for wide areas.",
                label(o)
            )),
            Some(max) if width > max + 0.05 => Some(format!(
                "Satin {} is up to {width:.1} mm wide; this machine's limit is {max:.1} mm. Use a fill \
                 for wide areas or make the column narrower.",
                label(o)
            )),
            _ => None,
        };
        if let Some(message) = message {
            out.push(warn(Severity::Warning, "satin_too_wide", message, Some(o.id), Some(b.center())));
        }
        if width + 1e-6 < limits.narrowest_satin {
            out.push(warn(
                Severity::Warning,
                "satin_too_narrow",
                format!(
                    "Satin {} is at most {width:.2} mm wide; satin narrower than {:.1} mm sews as a \
                     ridge of needle holes. Widen it or use a running stitch (triple run).",
                    label(o),
                    limits.narrowest_satin
                ),
                Some(o.id),
                Some(b.center()),
            ));
        }
    }
    if is_fill(o) && !tiny {
        if b.width() < limits.smallest_fill && b.height() < limits.smallest_fill {
            out.push(warn(
                Severity::Warning,
                "fill_too_small",
                format!(
                    "Fill {} is only {:.1} × {:.1} mm; fills smaller than {:.1} mm sew as a knot. Use a \
                     satin or a running stitch, or remove it.",
                    label(o),
                    b.width(),
                    b.height(),
                    limits.smallest_fill
                ),
                Some(o.id),
                Some(b.center()),
            ));
        } else if let Some((n, width, at)) = narrow {
            out.push(warn(
                Severity::Warning,
                "fill_too_narrow",
                format!(
                    "Fill {} is narrower than {:.1} mm in {n} place{} (about {width:.1} mm); such thin \
                     parts sew as a few short rows that pull apart. Widen them or sew them as satin.",
                    label(o),
                    limits.narrowest_fill,
                    if n == 1 { "" } else { "s" }
                ),
                Some(o.id),
                Some(at),
            ));
        }
    }
    if let Shape::Text(spec) = &o.shape {
        let cap = spec.height_mm * transform_scale(o);
        if cap.is_finite() && cap + 1e-6 < limits.smallest_letters {
            out.push(warn(
                Severity::Warning,
                "letters_too_small",
                format!(
                    "Lettering {} has {cap:.1} mm capitals; letters lower than {:.1} mm close up. Make \
                     it larger or use a font made for small text.",
                    label(o),
                    limits.smallest_letters
                ),
                Some(o.id),
                Some(b.center()),
            ));
        } else if let Some(min) = font_min.filter(|m| cap.is_finite() && cap + 1e-6 < *m) {
            out.push(warn(
                Severity::Warning,
                "text_below_font_range",
                format!(
                    "Lettering {} is {cap:.1} mm high; its font sews well from {min:.1} mm and smaller \
                     letters fill in. Use Kasnak Small for this size, or make it {min:.1} mm.",
                    label(o)
                ),
                Some(o.id),
                Some(b.center()),
            ));
        }
    }
    // Stitch lengths (thread segments between consecutive needle drops). Satins with
    // `keep_long` keep long stitches on purpose (EF-13: the machine splits them).
    let min = machine.min_stitch;
    let max = machine.max_stitch;
    let long_wanted = matches!(&o.stitch, StitchKind::Satin(p) if p.keep_long);
    let (mut short, mut long) = (0usize, 0usize);
    let (mut shortest, mut longest) = (f64::INFINITY, 0.0f64);
    // The worst stitch of each kind: (start, end).
    let (mut short_at, mut long_at) = (None::<(Point, Point)>, None::<(Point, Point)>);
    let mut prev: Option<Point> = None;
    for c in &s.stitches {
        match c.kind {
            CmdKind::Stitch => {
                let p = c.pos();
                if let Some(q) = prev {
                    let len = q.dist(p);
                    if len >= 0.01 && len + 1e-6 < min {
                        short += 1;
                        if len < shortest {
                            shortest = len;
                            short_at = Some((q, p));
                        }
                    }
                    if len > max + 0.1 && !long_wanted {
                        long += 1;
                        if len > longest {
                            longest = len;
                            long_at = Some((q, p));
                        }
                    }
                }
                prev = Some(p);
            }
            _ => prev = None,
        }
    }
    if short > 0 {
        out.push(Warning {
            stitches: short_at.and_then(|(q, p)| segment(pattern, q, p)),
            ..warn(
                Severity::Warning,
                "stitch_too_short",
                format!(
                    "{} has {short} stitch{} shorter than {min:.1} mm (shortest {shortest:.2} mm); very short stitches can break the thread.",
                    label(o),
                    if short == 1 { "" } else { "es" }
                ),
                Some(o.id),
                short_at.map(|(_, p)| p),
            )
        });
    }
    if long > 0 {
        out.push(Warning {
            stitches: long_at.and_then(|(q, p)| segment(pattern, q, p)),
            ..warn(
                Severity::Warning,
                "stitch_too_long",
                format!(
                    "{} has {long} stitch{} longer than {max:.1} mm (longest {longest:.1} mm); long stitches are loose and can snag.",
                    label(o),
                    if long == 1 { "" } else { "es" }
                ),
                Some(o.id),
                long_at.map(|(_, p)| p),
            )
        });
    }
}

/// Cuts of the planned pattern (wave Z): stitching between two cuts (trims or thread changes;
/// the thread starts cut) spanning less than the shortest piece, per object, and jumps longer
/// than the longest uncut jump sewn without a cut (one design-level warning).
fn cut_checks(input: &ValidateInput, limits: &Limits, out: &mut Vec<Warning>) {
    let cmds = &input.pattern.commands;
    // Pieces: (range, needle drops, span, centre).
    let mut pieces: Vec<([usize; 2], usize, f64, Point)> = Vec::new();
    let (mut first, mut last, mut drops, mut b) = (None, 0, 0, Rect::EMPTY);
    // Uncut jumps: (length, range, middle).
    let mut jumps: Vec<(f64, [usize; 2], Point)> = Vec::new();
    let mut prev: Option<(usize, Point)> = None;
    let (mut jumped, mut cut) = (false, false);
    for (i, c) in cmds.iter().enumerate() {
        match c.kind {
            CmdKind::Stitch => {
                let p = c.pos();
                if let Some((j, q)) = prev
                    && jumped
                    && !cut
                    && q.dist(p) > limits.longest_uncut_jump
                {
                    jumps.push((q.dist(p), [j, i + 1], q.lerp(p, 0.5)));
                }
                (prev, jumped, cut) = (Some((i, p)), false, false);
                first.get_or_insert(i);
                (last, drops) = (i, drops + 1);
                b.include(p);
            }
            CmdKind::Jump => jumped = true,
            CmdKind::Trim | CmdKind::ColorChange => {
                cut = true;
                if let Some(f) = first.take() {
                    let span = b.width().k_hypot(b.height());
                    if span < limits.shortest_piece {
                        pieces.push(([f, last + 1], drops, span, b.center()));
                    }
                }
                (drops, b) = (0, Rect::EMPTY);
            }
            _ => {}
        }
    }
    let plural = |n: usize, one: &'static str, many: &'static str| if n == 1 { one } else { many };
    // Each piece belongs to the object with a needle drop where the piece has one (locks and
    // travel may not); built only when there are pieces to report.
    let mut owner_of: Vec<Option<usize>> = Vec::new();
    if !pieces.is_empty() {
        let mut at: HashMap<Key, usize> = HashMap::new();
        for (k, r) in input.objects.iter().enumerate() {
            for c in r.stitches.iter().flat_map(|s| &s.stitches).filter(|c| c.kind == CmdKind::Stitch) {
                at.entry(key(c.pos())).or_insert(k);
            }
        }
        owner_of = pieces
            .iter()
            .map(|p| cmds[p.0[0]..p.0[1]].iter().find_map(|c| at.get(&key(c.pos())).copied()))
            .collect();
    }
    let mut owners: Vec<Option<usize>> = Vec::new();
    for o in &owner_of {
        if !owners.contains(o) {
            owners.push(*o);
        }
    }
    for owner in owners {
        let mine: Vec<_> =
            pieces.iter().zip(&owner_of).filter(|(_, o)| **o == owner).map(|(p, _)| p).collect();
        let Some(worst) = mine.iter().min_by(|a, b| a.2.total_cmp(&b.2)) else { continue };
        let n = mine.len();
        let what = match owner.and_then(|k| input.objects.get(k)) {
            Some(r) => format!("{} is sewn as", label(r.object)),
            None => "The design has".to_string(),
        };
        out.push(Warning {
            stitches: Some(worst.0),
            ..warn(
                Severity::Warning,
                "piece_too_short",
                format!(
                    "{what} {n} piece{} of stitching between two cuts spanning less than {:.1} mm \
                     (smallest {:.2} mm, {} stitch{}); the trimmer can pull such pieces out. Make it \
                     larger, remove it or join it to its neighbour without a cut.",
                    plural(n, "", "s"),
                    limits.shortest_piece,
                    worst.2,
                    worst.1,
                    plural(worst.1, "", "es")
                ),
                owner.and_then(|k| input.objects.get(k)).map(|r| r.object.id),
                Some(worst.3),
            )
        });
    }
    if let Some(longest) = jumps.iter().max_by(|a, b| a.0.total_cmp(&b.0)) {
        let n = jumps.len();
        out.push(Warning {
            stitches: Some(longest.1),
            ..warn(
                Severity::Warning,
                "jump_not_trimmed",
                format!(
                    "{n} jump{} longer than {:.1} mm {} not trimmed (longest {:.1} mm); loose jump \
                     threads snag and must be cut by hand. Lower the trim threshold in the design \
                     settings.",
                    plural(n, "", "s"),
                    limits.longest_uncut_jump,
                    plural(n, "is", "are"),
                    longest.0
                ),
                None,
                Some(longest.2),
            )
        });
    }
}

/// Needle drops piled in one spot (Info): at least [`PILE_DROPS`] in a [`PILE_SPOT_MM`] square.
/// One design-level finding, at the worst spot.
fn pile_checks(input: &ValidateInput, out: &mut Vec<Warning>) {
    // Half-spot cells; a spot is a 2 × 2 block of cells, keyed by its top-left cell. Sorted runs
    // instead of a hash map: one sort of all needle drops is the whole cost.
    let cell = PILE_SPOT_MM / 2.0;
    let mut keys: Vec<u64> = input
        .pattern
        .commands
        .iter()
        .filter(|c| c.kind == CmdKind::Stitch && c.pos().is_finite())
        .map(|c| pack((c.x / cell).floor() as i64, (c.y / cell).floor() as i64))
        .collect();
    keys.sort_unstable();
    let mut cells: Vec<(u64, u32)> = Vec::new();
    for k in keys {
        match cells.last_mut() {
            Some(last) if last.0 == k => last.1 += 1,
            _ => cells.push((k, 1)),
        }
    }
    let at_cell = |(x, y): Key| cells.binary_search_by_key(&pack(x, y), |c| c.0).map_or(0, |i| cells[i].1);
    let count = |x: i64, y: i64| -> u32 {
        [(x, y), (x + 1, y), (x, y + 1), (x + 1, y + 1)].map(at_cell).iter().sum()
    };
    let mut spots: Vec<(u32, Key)> = Vec::new();
    // A spot holding PILE_DROPS has a cell holding at least a quarter of them.
    for (x, y) in cells.iter().filter(|c| c.1 * 4 >= PILE_DROPS).map(|c| unpack(c.0)) {
        for k in [(x - 1, y - 1), (x - 1, y), (x, y - 1), (x, y)] {
            let n = count(k.0, k.1);
            if n >= PILE_DROPS {
                spots.push((n, k));
            }
        }
    }
    // Worst first; overlapping spots count once.
    spots.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut taken: std::collections::HashSet<Key> = std::collections::HashSet::new();
    let mut distinct: Vec<(u32, Key)> = Vec::new();
    for s in spots {
        if taken.insert(s.1) {
            distinct.push(s);
            for dy in -1..=1 {
                for dx in -1..=1 {
                    taken.insert((s.1.0 + dx, s.1.1 + dy));
                }
            }
        }
    }
    let Some(&(most, (x, y))) = distinct.first() else { return };
    let at = Point::new((x + 1) as f64 * cell, (y + 1) as f64 * cell);
    let n = distinct.len();
    out.push(warn(
        Severity::Info,
        "needle_pile",
        format!(
            "Needle drops pile up in {n} spot{} (up to {most} in {PILE_SPOT_MM:.1} mm near ({:.1}, {:.1}) \
             mm); the thread can fray or the needle cut the fabric there. Look for stacked lock \
             stitches, satin points or repeated runs.",
            if n == 1 { "" } else { "s" },
            at.x,
            at.y
        ),
        None,
        Some(at),
    ));
}

/// The outline of a stitched area (fills, satin areas and columns, appliqué) in design mm.
fn area_polygons(o: &Object) -> Option<Vec<kasnak_geom::Polygon>> {
    use kasnak_geom::{polygons_from_path, polygons_from_polylines};
    if !crate::geometry::is_area(o) {
        return None;
    }
    let polys = match &o.shape {
        Shape::Path { path } => {
            polygons_from_path(&path.transform(&o.transform), crate::shaping::FLATTEN_TOLERANCE)
        }
        _ => polygons_from_polylines(&crate::geometry::column_rings(o)),
    };
    (!polys.is_empty()).then_some(polys)
}

/// Clear gap between two areas narrower than `limit`: (gap, point in it). `None` when they are
/// further apart, touch (within [`TOUCH_MM`]) or overlap (one holds a corner of the other, or
/// their outlines cross). The gap between outlines is the smallest corner-to-outline distance.
fn gap(a: &[kasnak_geom::Polygon], b: &[kasnak_geom::Polygon], limit: f64) -> Option<(f64, Point)> {
    let mut best: Option<(f64, Point)> = None;
    for (from, to) in [(a, b), (b, a)] {
        let near = kasnak_geom::polygon::bounds(to).inflate(limit);
        for &p in from.iter().flat_map(|q| q.rings()).flatten().filter(|p| near.contains(**p)) {
            if kasnak_geom::polygon::contains(to, p) {
                return None;
            }
            for (_, pr) in to.iter().filter_map(|q| q.closest_boundary_point(p)) {
                if best.is_none_or(|(d, _)| pr.dist < d) {
                    best = Some((pr.dist, p.lerp(pr.point, 0.5)));
                }
            }
        }
    }
    best.filter(|&(d, _)| d > TOUCH_MM && d < limit && kasnak_geom::intersection(a, b).is_empty())
}

/// Cloth between two stitched areas of different objects narrower than `limit` (it closes up):
/// one warning per object, for its narrowest gap to an object sewn before it.
fn gap_checks(input: &ValidateInput, limit: f64, out: &mut Vec<Warning>) {
    if limit <= 0.0 {
        return;
    }
    let areas: Vec<(&Object, Vec<kasnak_geom::Polygon>, Rect)> = input
        .objects
        .iter()
        .filter(|r| r.stitches.is_ok())
        .filter_map(|r| area_polygons(r.object).map(|p| (r.object, p)))
        .map(|(o, p)| {
            let b = kasnak_geom::polygon::bounds(&p).inflate(limit / 2.0);
            (o, p, b)
        })
        .collect();
    let apart =
        |a: &Rect, b: &Rect| a.max.x < b.min.x || b.max.x < a.min.x || a.max.y < b.min.y || b.max.y < a.min.y;
    for (j, (o, polys, bounds)) in areas.iter().enumerate() {
        let narrowest = areas[..j]
            .iter()
            .filter(|(_, _, b)| !apart(b, bounds))
            .filter_map(|(other, p, _)| gap(p, polys, limit).map(|(d, at)| (d, at, *other)))
            .min_by(|x, y| x.0.total_cmp(&y.0));
        if let Some((d, at, other)) = narrowest {
            out.push(warn(
                Severity::Warning,
                "gap_too_narrow",
                format!(
                    "{} is only {d:.2} mm from {}; cloth narrower than {limit:.1} mm between stitched \
                     areas closes up when the stitches pull in. Move them apart or let them overlap.",
                    label(o),
                    label(other)
                ),
                Some(o.id),
                Some(at),
            ));
        }
    }
}

/// Fill rows lying on an earlier fill's rows at less than this angle (degrees) sink into them.
pub const SAME_DIRECTION_DEG: f64 = 15.0;
/// The turn the fix gives the upper fill (degrees).
pub const FILL_TURN_DEG: f64 = 45.0;
/// Cell size (mm) for the stacked-fill overlap.
const STACK_CELL_MM: f64 = 0.5;

/// Cells (`STACK_CELL_MM`) the thread of `s` covers, sorted: needle drops and points every cell
/// along stitches up to 10 mm (longer moves are not thread).
fn thread_cells(s: &ObjectStitches) -> Vec<u64> {
    let key = |p: Point| {
        let c = |v: f64| (v / STACK_CELL_MM).floor().clamp(-1.0e9, 1.0e9) as i64;
        pack(c(p.x), c(p.y))
    };
    let mut cells = Vec::new();
    let mut prev: Option<Point> = None;
    for c in &s.stitches {
        if c.kind != CmdKind::Stitch || !c.pos().is_finite() {
            prev = None;
            continue;
        }
        let p = c.pos();
        if let Some(q) = prev.filter(|q| q.dist(p) <= 10.0) {
            let n = (q.dist(p) / STACK_CELL_MM).ceil() as usize;
            cells.extend((1..n).map(|k| key(q.lerp(p, k as f64 / n as f64))));
        }
        cells.push(key(p));
        prev = Some(p);
    }
    cells.sort_unstable();
    cells.dedup();
    cells
}

/// Direction (degrees in 0..180) most of the thread of `s` runs in: stitch lengths in 1° bins,
/// summed over ±3°. `None` without stitches longer than 0.5 mm.
fn row_direction(s: &ObjectStitches) -> Option<f64> {
    let mut bins = [0.0f64; 180];
    let mut prev: Option<Point> = None;
    for c in &s.stitches {
        if c.kind != CmdKind::Stitch {
            prev = None;
            continue;
        }
        let p = c.pos();
        if let Some(q) = prev {
            let len = q.dist(p);
            if len > 0.5 && len <= 10.0 {
                let a = (p.y - q.y).k_atan2(p.x - q.x).to_degrees().rem_euclid(180.0);
                bins[(a as usize).min(179)] += len;
            }
        }
        prev = Some(p);
    }
    let window = |i: usize| (0..7).map(|k| bins[(i + 180 + k - 3) % 180]).sum::<f64>();
    let best = (0..180).max_by(|&a, &b| window(a).total_cmp(&window(b)))?;
    (window(best) > 0.0).then_some(best as f64 + 0.5)
}

/// Angle between two row directions (degrees, 0..=90).
fn direction_gap(a: f64, b: f64) -> f64 {
    let d = (a - b).rem_euclid(180.0);
    d.min(180.0 - d)
}

/// Tatami fills sewn on an earlier tatami fill whose rows run within [`SAME_DIRECTION_DEG`] of
/// theirs (a quarter of the upper fill's thread or more lies on it, at least 4 mm²): the rows
/// sink into each other and both pull the same way. One info per upper fill, suggesting its
/// angle turned by [`FILL_TURN_DEG`] (the message ends "to N°.", read by the fixes).
fn fill_direction_checks(input: &ValidateInput, out: &mut Vec<Warning>) {
    let fills: Vec<(&Object, f64, f64, Vec<u64>)> = input
        .objects
        .iter()
        .filter_map(|r| {
            let StitchKind::Fill(p) = &r.object.stitch else { return None };
            if !matches!(r.object.shape, Shape::Path { .. })
                || p.radial_centre.is_some()
                || !p.guide_curves.is_empty()
            {
                return None;
            }
            let s = r.stitches.as_ref().ok()?;
            Some((r.object, p.angle_deg, row_direction(s)?, thread_cells(s)))
        })
        .collect();
    let min_cells = (4.0 / (STACK_CELL_MM * STACK_CELL_MM)) as usize;
    for (j, (upper, angle, dir, cells)) in fills.iter().enumerate() {
        let shared = |other: &[u64]| {
            let (mut a, mut b, mut n) = (0, 0, 0);
            while a < cells.len() && b < other.len() {
                match cells[a].cmp(&other[b]) {
                    std::cmp::Ordering::Less => a += 1,
                    std::cmp::Ordering::Greater => b += 1,
                    std::cmp::Ordering::Equal => (a, b, n) = (a + 1, b + 1, n + 1),
                }
            }
            n
        };
        let under = fills[..j]
            .iter()
            .filter(|(_, _, d, _)| direction_gap(*dir, *d) < SAME_DIRECTION_DEG)
            .map(|(lower, _, _, c)| (shared(c), *lower))
            .filter(|(n, _)| *n >= min_cells && 4 * n >= cells.len())
            .max_by_key(|(n, _)| *n);
        if let Some((_, lower)) = under {
            let turned = (angle + FILL_TURN_DEG).rem_euclid(180.0);
            out.push(warn(
                Severity::Info,
                "fills_same_direction",
                format!(
                    "Fill {} lies on {} with its rows running the same way: the rows sink into each \
                     other and both pull the same way. Turn {} to {}°.",
                    label(upper),
                    label(lower),
                    label(upper),
                    fmt_angle(turned)
                ),
                Some(upper.id),
                None,
            ));
        }
    }
}

/// An angle for messages: whole degrees, or one decimal.
fn fmt_angle(a: f64) -> String {
    let r = (a * 10.0).round() / 10.0;
    if r.fract() == 0.0 { format!("{r:.0}") } else { format!("{r:.1}") }
}

/// Grid-based thread coverage (mm of thread per mm²) over 2 × 2 mm windows.
fn density_checks(input: &ValidateInput, limit: f64, out: &mut Vec<Warning>) {
    // Dense grid over the stitched area: 1 mm cells (coarser for huge designs, at most ~4M
    // cells). Each stitch segment adds its length to the cells it crosses (sampled every
    // half cell).
    let mut b = Rect::EMPTY;
    for r in &input.objects {
        if let Ok(s) = &r.stitches {
            b = b.union(&s.bounds());
        }
    }
    if b.is_empty() || !b.min.is_finite() || !b.max.is_finite() {
        return;
    }
    let mut cell = 1.0f64;
    while (b.width() / cell + 3.0) * (b.height() / cell + 3.0) > 4.0e6 {
        cell *= 2.0;
    }
    let nx = (b.width() / cell).floor() as usize + 2;
    let ny = (b.height() / cell).floor() as usize + 2;
    let mut coverage = vec![0f32; nx * ny];
    let mut topmost = vec![u32::MAX; nx * ny];
    let index = |p: Point| -> usize {
        let ix = (((p.x - b.min.x) / cell).floor().max(0.0) as usize).min(nx - 1);
        let iy = (((p.y - b.min.y) / cell).floor().max(0.0) as usize).min(ny - 1);
        iy * nx + ix
    };
    let step = cell * 0.5;
    for (k, r) in input.objects.iter().enumerate() {
        let Ok(s) = &r.stitches else { continue };
        let mut prev: Option<Point> = None;
        for c in &s.stitches {
            if c.kind != CmdKind::Stitch || !c.pos().is_finite() {
                prev = None;
                continue;
            }
            let p = c.pos();
            if let Some(q) = prev {
                let len = q.dist(p);
                if len > 0.0 && len <= 15.0 {
                    let n = (len / step).ceil().max(1.0) as usize;
                    let piece = (len / n as f64) as f32;
                    for i in 0..n {
                        let at = index(q.lerp(p, (i as f64 + 0.5) / n as f64));
                        coverage[at] += piece;
                        topmost[at] = k as u32;
                    }
                }
            }
            prev = Some(p);
        }
    }
    // Dense 2×2-cell windows, keyed by their top-left cell.
    let window = |ix: usize, iy: usize| -> f64 {
        let i = iy * nx + ix;
        (coverage[i] + coverage[i + 1] + coverage[i + nx] + coverage[i + nx + 1]) as f64 / (4.0 * cell * cell)
    };
    let mut dense = vec![0f64; nx * ny];
    let mut any = false;
    for iy in 0..ny - 1 {
        for ix in 0..nx - 1 {
            let d = window(ix, iy);
            if d > limit {
                dense[iy * nx + ix] = d;
                any = true;
            }
        }
    }
    if !any {
        return;
    }
    // Cluster dense windows (8-connected); one warning per cluster at its densest window.
    let mut seen = vec![false; nx * ny];
    let mut clusters: Vec<(usize, f64)> = Vec::new(); // (densest window index, density)
    for start in 0..nx * ny {
        if dense[start] <= 0.0 || seen[start] {
            continue;
        }
        seen[start] = true;
        let mut stack = vec![start];
        let mut best = (start, dense[start]);
        while let Some(i) = stack.pop() {
            if dense[i] > best.1 {
                best = (i, dense[i]);
            }
            let (ix, iy) = ((i % nx) as isize, (i / nx) as isize);
            for dy in -1..=1isize {
                for dx in -1..=1isize {
                    let (x, y) = (ix + dx, iy + dy);
                    if x < 0 || y < 0 || x >= nx as isize || y >= ny as isize {
                        continue;
                    }
                    let j = y as usize * nx + x as usize;
                    if dense[j] > 0.0 && !seen[j] {
                        seen[j] = true;
                        stack.push(j);
                    }
                }
            }
        }
        clusters.push(best);
    }
    clusters.sort_by(|a, b| b.1.total_cmp(&a.1));
    let total = clusters.len();
    let area = |(i, d): (usize, f64)| -> (Point, f64, Option<ObjectId>) {
        let (ix, iy) = (i % nx, i / nx);
        let pos = Point::new(b.min.x + (ix as f64 + 1.0) * cell, b.min.y + (iy as f64 + 1.0) * cell);
        // Topmost object contributing to the window.
        let object = [i, i + 1, i + nx, i + nx + 1]
            .iter()
            .map(|&c| topmost[c])
            .filter(|&k| k != u32::MAX)
            .max()
            .and_then(|k| input.objects.get(k as usize))
            .map(|r| r.object.id);
        (pos, d, object)
    };
    // One summary when several areas are too dense, then the worst few areas.
    if total > 1 {
        let (pos, d, _) = area(clusters[0]);
        out.push(warn(
            Severity::Warning,
            "density_too_high",
            format!(
                "Stitches are very dense in {total} areas (up to {d:.1} mm of thread per mm², limit \
                 {limit:.0}). Remove overlapping layers or increase the spacing; the worst \
                 areas are listed below."
            ),
            None,
            Some(pos),
        ));
    }
    for &c in clusters.iter().take(MAX_DENSITY_AREAS) {
        let (pos, d, object) = area(c);
        out.push(warn(
            Severity::Warning,
            "density_too_high",
            format!(
                "Stitches are very dense near ({:.1}, {:.1}) mm: about {d:.1} mm of thread per mm² \
                 (limit {limit:.0}). Remove overlapping layers or increase the spacing.",
                pos.x, pos.y
            ),
            object,
            Some(pos),
        ));
    }
}

/// Spots over [`crate::MAX_LAYERS`] thread layers (owner rule: nothing in the density view's purple
/// "7+" band), one warning for the design; its fix is `Engine::reduce_thread_stacks`.
fn thread_stack_checks(input: &ValidateInput, out: &mut Vec<Warning>) {
    let stacks = crate::layer_cap::thread_stacks(&input.pattern.commands);
    let Some(worst) = stacks.first() else { return };
    let n = stacks.len();
    let area: f64 = stacks.iter().map(|s| s.area_mm2).sum();
    out.push(warn(
        Severity::Warning,
        "thread_stack",
        format!(
            "Thread lies over {} layers deep in {n} spot{} ({area:.1} mm² in all, up to {:.0} layers near \
             ({:.1}, {:.1}) mm): the fabric puckers and the needle can deflect or break there. Reduce \
             thread stacks lightens what lies under them.",
            crate::MAX_LAYERS,
            if n == 1 { "" } else { "s" },
            worst.most.round(),
            worst.at.x,
            worst.at.y
        ),
        None,
        Some(worst.at),
    ));
}

fn sequence_checks(input: &ValidateInput, out: &mut Vec<Warning>) {
    let Some(alt) = &input.resequenced else { return };
    let p = input.pattern;
    let (cc, ac) = (p.color_change_count(), alt.color_change_count());
    if ac < cc {
        out.push(warn(
            Severity::Warning,
            "too_many_color_changes",
            format!("The design changes thread {cc} times; auto-sequence can reduce this to {ac}."),
            None,
            None,
        ));
    }
    let (ct, at) = (p.trim_count(), alt.trim_count());
    if at + 3 <= ct && (at as f64) <= ct as f64 * 0.8 {
        out.push(warn(
            Severity::Info,
            "too_many_trims",
            format!("The design has {ct} trims; auto-sequence can reduce this to {at}."),
            None,
            None,
        ));
    }
}

/// Stitch lengths of the planned stream: lock stitches, travel runs and direct connections are
/// added by the planner, so a design's warnings match those of its exported file. Only
/// stitches not already reported for an object are counted (one design-level warning per rule).
fn planned_stream_checks(input: &ValidateInput, out: &mut Vec<Warning>) {
    let (min, max) = (input.machine.min_stitch, input.machine.max_stitch);
    let is_short = |len: f64| len >= 0.01 && len + 1e-6 < min;
    let is_long = |len: f64| len > max + 0.1;
    // Segment ends already reported per object.
    let mut known: std::collections::HashSet<(i64, i64)> = std::collections::HashSet::new();
    for r in &input.objects {
        let Ok(s) = &r.stitches else { continue };
        for w in s.stitches.windows(2) {
            if w[0].kind == CmdKind::Stitch && w[1].kind == CmdKind::Stitch {
                let len = w[0].pos().dist(w[1].pos());
                if is_short(len) || is_long(len) {
                    known.insert(key(w[1].pos()));
                }
            }
        }
    }
    let (mut short, mut long) = (Vec::new(), Vec::new());
    for (i, w) in input.pattern.commands.windows(2).enumerate() {
        if w[0].kind != CmdKind::Stitch || w[1].kind != CmdKind::Stitch {
            continue;
        }
        let (a, b) = (w[0].pos(), w[1].pos());
        let len = a.dist(b);
        if known.contains(&key(b)) {
            continue;
        }
        if is_short(len) {
            short.push((len, b, [i, i + 2]));
        } else if is_long(len) {
            long.push((len, b, [i, i + 2]));
        }
    }
    let plural = |n: usize| if n == 1 { "" } else { "es" };
    if let Some(&(_, at, range)) = short.first() {
        let shortest = short.iter().map(|s| s.0).fold(f64::INFINITY, f64::min);
        out.push(Warning {
            stitches: Some(range),
            ..warn(
                Severity::Warning,
                "stitch_too_short",
                format!(
                    "{} stitch{} added while planning (lock stitches or connections) {} shorter than \
                     {min:.1} mm (shortest {shortest:.2} mm).",
                    short.len(),
                    plural(short.len()),
                    if short.len() == 1 { "is" } else { "are" }
                ),
                None,
                Some(at),
            )
        });
    }
    if let Some(&(_, at, range)) = long.first() {
        let longest = long.iter().map(|s| s.0).fold(0.0, f64::max);
        out.push(Warning {
            stitches: Some(range),
            ..warn(
                Severity::Warning,
                "stitch_too_long",
                format!(
                    "{} stitch{} added while planning {} longer than {max:.1} mm (longest {longest:.1} mm).",
                    long.len(),
                    plural(long.len()),
                    if long.len() == 1 { "is" } else { "are" }
                ),
                None,
                Some(at),
            )
        });
    }
}
