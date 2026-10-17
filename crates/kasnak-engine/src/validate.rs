//! Validation rules (PLAN.md §6.14). Codes are stable; see `docs/engine/engine.md`.

use crate::geometry::{column_width, max_inscribed_diameter, object_outlines, transform_scale};
use crate::{Severity, Warning};
use kasnak_core::{
    CmdKind, Design, MachineProfile, Object, ObjectId, ObjectStitches, Point, Rect, Shape, StitchKind,
    StitchPattern,
};

use std::sync::Arc;

/// Thread coverage limit for the density check: mm of thread per mm² averaged over a 2 × 2 mm
/// window. One layer at the PLAN D-33 spacing (0.2 mm between rows) is about 5 plus underlay;
/// professionally digitized designs measure 14–17 where layers overlap and sew fine, so the limit
/// is set at roughly four layers.
pub const DENSITY_LIMIT: f64 = 20.0;
/// Objects whose stitches fit inside this size (mm) are "tiny".
pub const TINY_OBJECT_MM: f64 = 1.0;
/// At most this many dense areas are reported individually (after one summary warning).
const MAX_DENSITY_AREAS: usize = 3;

/// One visible object with its generation result.
pub(crate) struct ObjectResult<'a> {
    pub object: &'a Object,
    pub stitches: std::result::Result<Arc<ObjectStitches>, String>,
}

pub(crate) struct ValidateInput<'a> {
    pub design: &'a Design,
    pub machine: &'a MachineProfile,
    pub machine_known: bool,
    pub fabric_known: bool,
    pub pattern: &'a StitchPattern,
    pub objects: Vec<ObjectResult<'a>>,
    /// The pattern planned in the auto-sequence order, when that order differs.
    pub resequenced: Option<StitchPattern>,
    /// Asset name of a backdrop image the engine does not have.
    pub backdrop_missing: Option<String>,
}

fn warn(
    severity: Severity,
    code: &str,
    message: String,
    object: Option<ObjectId>,
    position: Option<Point>,
) -> Warning {
    Warning { severity, code: code.into(), message, object, position }
}

fn label(o: &Object) -> String {
    if o.name.is_empty() { format!("{} object", o.stitch.name()) } else { format!("\"{}\"", o.name) }
}

pub(crate) fn validate(input: &ValidateInput) -> Vec<Warning> {
    let mut out = Vec::new();
    let design = input.design;
    let machine = input.machine;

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
    if !input.fabric_known {
        out.push(warn(
            Severity::Warning,
            "unknown_fabric",
            format!("Fabric profile \"{}\" is unknown; using the default fabric.", design.settings.fabric),
            None,
            None,
        ));
    }

    hoop_checks(input, &mut out);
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
            Ok(s) => object_checks(o, s, machine, &mut out),
        }
    }
    for o in &design.objects {
        if o.thread >= design.palette.len() {
            out.push(warn(
                Severity::Warning,
                "thread_out_of_range",
                format!(
                    "{} uses thread #{} but the palette has {} threads; it is sewn in black.",
                    label(o),
                    o.thread + 1,
                    design.palette.len()
                ),
                Some(o.id),
                None,
            ));
        }
    }

    planned_stream_checks(input, &mut out);
    density_checks(input, &mut out);
    sequence_checks(input, &mut out);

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

fn fits(w: f64, h: f64, hw: f64, hh: f64) -> bool {
    w <= hw + 1e-6 && h <= hh + 1e-6
}

fn hoop_checks(input: &ValidateInput, out: &mut Vec<Warning>) {
    let b = input.pattern.bounds();
    if b.is_empty() {
        return;
    }
    let (w, h) = (b.width(), b.height());
    let machine = input.machine;
    let selected = input.design.settings.hoop.as_ref();
    let hoop = selected.and_then(|id| machine.hoops.iter().find(|h| &h.id == id));
    if let (Some(id), None) = (selected, hoop) {
        out.push(warn(
            Severity::Warning,
            "unknown_hoop",
            format!("Hoop \"{id}\" is not available for {} {}.", machine.brand, machine.model),
            None,
            None,
        ));
    }
    match hoop {
        Some(hp) => {
            if !fits(w, h, hp.width, hp.height) {
                let rotate =
                    if fits(h, w, hp.width, hp.height) { " It fits if rotated by 90°." } else { "" };
                out.push(warn(
                    Severity::Error,
                    "hoop_too_small",
                    format!(
                        "Design is {w:.1} × {h:.1} mm but hoop \"{}\" sews at most {:.0} × {:.0} mm.{rotate}",
                        hp.name, hp.width, hp.height
                    ),
                    None,
                    Some(b.center()),
                ));
            } else {
                // Origin = hoop centre: does the design leave the sewing field?
                let field = Rect::new(
                    Point::new(-hp.width / 2.0, -hp.height / 2.0),
                    Point::new(hp.width / 2.0, hp.height / 2.0),
                )
                .inflate(1e-6);
                if !(field.contains(b.min) && field.contains(b.max)) {
                    out.push(warn(
                        Severity::Warning,
                        "outside_hoop",
                        format!(
                            "Design extends beyond the {} sewing field around the hoop centre; move it towards the centre.",
                            hp.name
                        ),
                        None,
                        Some(b.center()),
                    ));
                }
            }
        }
        None => {
            if !machine.hoops.is_empty()
                && !machine
                    .hoops
                    .iter()
                    .any(|hp| fits(w, h, hp.width, hp.height) || fits(h, w, hp.width, hp.height))
            {
                let largest = machine
                    .hoops
                    .iter()
                    .max_by(|a, b| (a.width * a.height).total_cmp(&(b.width * b.height)))
                    .map(|hp| format!(" (largest hoop: {:.0} × {:.0} mm)", hp.width, hp.height))
                    .unwrap_or_default();
                out.push(warn(
                    Severity::Error,
                    "hoop_too_small",
                    format!(
                        "Design is {w:.1} × {h:.1} mm, larger than every hoop of {} {}{largest}.",
                        machine.brand, machine.model
                    ),
                    None,
                    Some(b.center()),
                ));
            }
        }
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

fn object_checks(o: &Object, s: &ObjectStitches, machine: &MachineProfile, out: &mut Vec<Warning>) {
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
    if b.width().max(b.height()) < TINY_OBJECT_MM && !matches!(o.stitch, StitchKind::Imported) {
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
    if let Some((width, split)) = satin_width(o)
        && width > split + 0.05
    {
        let message = format!(
            "Satin {} is up to {width:.1} mm wide (split width {split:.1} mm); wide parts are \
             sewn as split satin. Consider a fill for wide areas.",
            label(o)
        );
        out.push(warn(Severity::Warning, "satin_too_wide", message, Some(o.id), Some(b.center())));
    }
    // Stitch lengths (thread segments between consecutive needle drops).
    let min = machine.min_stitch;
    let max = machine.max_stitch;
    let (mut short, mut long) = (0usize, 0usize);
    let (mut shortest, mut longest) = (f64::INFINITY, 0.0f64);
    let (mut short_at, mut long_at) = (None, None);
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
                            short_at = Some(p);
                        }
                    }
                    if len > max + 0.1 {
                        long += 1;
                        if len > longest {
                            longest = len;
                            long_at = Some(p);
                        }
                    }
                }
                prev = Some(p);
            }
            _ => prev = None,
        }
    }
    if short > 0 {
        out.push(warn(
            Severity::Warning,
            "stitch_too_short",
            format!(
                "{} has {short} stitch{} shorter than {min:.1} mm (shortest {shortest:.2} mm); very short stitches can break the thread.",
                label(o),
                if short == 1 { "" } else { "es" }
            ),
            Some(o.id),
            short_at,
        ));
    }
    if long > 0 {
        out.push(warn(
            Severity::Warning,
            "stitch_too_long",
            format!(
                "{} has {long} stitch{} longer than {max:.1} mm (longest {longest:.1} mm); long stitches are loose and can snag.",
                label(o),
                if long == 1 { "" } else { "es" }
            ),
            Some(o.id),
            long_at,
        ));
    }
}

/// Grid-based thread coverage (mm of thread per mm²) over 2 × 2 mm windows.
fn density_checks(input: &ValidateInput, out: &mut Vec<Warning>) {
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
            if d > DENSITY_LIMIT {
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
                 {DENSITY_LIMIT:.0}). Remove overlapping layers or increase the spacing; the worst \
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
                 (limit {DENSITY_LIMIT:.0}). Remove overlapping layers or increase the spacing.",
                pos.x, pos.y
            ),
            object,
            Some(pos),
        ));
    }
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
    let key = |p: Point| ((p.x * 1000.0).round() as i64, (p.y * 1000.0).round() as i64);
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
    for w in input.pattern.commands.windows(2) {
        if w[0].kind != CmdKind::Stitch || w[1].kind != CmdKind::Stitch {
            continue;
        }
        let (a, b) = (w[0].pos(), w[1].pos());
        let len = a.dist(b);
        if known.contains(&key(b)) {
            continue;
        }
        if is_short(len) {
            short.push((len, b));
        } else if is_long(len) {
            long.push((len, b));
        }
    }
    let plural = |n: usize| if n == 1 { "" } else { "es" };
    if let Some(&(_, at)) = short.first() {
        let shortest = short.iter().map(|s| s.0).fold(f64::INFINITY, f64::min);
        out.push(warn(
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
        ));
    }
    if let Some(&(_, at)) = long.first() {
        let longest = long.iter().map(|s| s.0).fold(0.0, f64::max);
        out.push(warn(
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
        ));
    }
}
