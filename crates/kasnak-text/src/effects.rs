//! Wave K4 lettering features applied after shaping and layout (D-54):
//!
//! - **per-letter overrides** (LT-10): move / rotate / scale / colour single letters;
//! - **alternating threads** (LT-17): palette indices cycled letter by letter;
//! - **letter order** (LT-14): automatic, strictly left to right, or centre-out;
//! - **border** and **shadow** (LT-17): extra objects around / behind the letters;
//! - **outline satin columns** (LT-24, generation defaults ≥ [`OUTLINE_COLUMNS_VERSION`]).
//!
//! Vertical text (LT-19) is a layout mode (`layout.rs`). Text that uses none of these takes
//! the plain path in `lib.rs`, which is the pre-K4 code (D-45: bit-identical output).
//!
//! ## Letters
//! A *letter* is one cluster of the shaped text (one glyph, or a base with its marks, or a
//! ligature). Letter indices count the characters of `TextSpec::text` without `\n`
//! (`GlyphOverride::index`); a cluster answers to every character it shows (an override of
//! the first character wins, else the first override listed).
//!
//! ## Sewing order
//! Shadow objects first, then the letters, then the border. Letters are grouped by thread in
//! order of first appearance (one colour change per thread, not per letter); inside a group
//! they follow `letter_order`. The objects of one letter keep their routed order and their
//! hidden travel runs.

use std::collections::HashMap;

use kasnak_core::{
    Affine, BorderStitch, Error, LetterOrder, Object, Path, Point, Rect, Result, RunParams, SatinParams,
    ShadowStitch, StitchKind, TextSpec,
};
use kasnak_geom::stroke::{offset_polygons, stroke};
use kasnak_geom::{JoinStyle, Polygon};

use crate::layout::{self, Part, ShapedGlyph, ShapedLine};
use crate::stroke::{MAX_SATIN_WIDTH_MM, MIN_SATIN_WIDTH_MM};

/// Generation defaults version from which outline-font glyphs (system and embedded TrueType /
/// OpenType fonts) are sewn as satin columns split along their skeleton (LT-24). Older
/// designs keep the previous output (whole-glyph fill or auto satin, D-45).
pub const OUTLINE_COLUMNS_VERSION: u32 = 3;

/// Name suffix of the border objects of a text (`Text "Kasnak" (border)`).
pub const BORDER_SUFFIX: &str = "(border)";
/// Name suffix of the shadow objects of a text (`Text "Kasnak" (shadow)`).
pub const SHADOW_SUFFIX: &str = "(shadow)";

/// Largest per-letter scale factor accepted.
pub const MAX_LETTER_SCALE: f64 = 20.0;
/// Re-shaping at a scaled height is done for at most this many distinct scale factors;
/// letters with further factors are scaled geometrically.
const MAX_RESHAPED_SCALES: usize = 16;
/// Flattening tolerance for border and shadow areas (mm).
const AREA_TOLERANCE: f64 = 0.05;
/// Width of the area covered by a running stitch / bean stitch (mm), for borders and shadows.
const RUN_AREA_WIDTH: f64 = 0.5;
const BEAN_AREA_WIDTH: f64 = 0.8;
/// Border holes (counters) are sewn only when both sides of their box exceed this many
/// border widths (narrower counters would be filled by the border itself).
const HOLE_MIN_WIDTHS: f64 = 2.0;
/// Border rings with a smaller area (mm²) are dropped.
const MIN_RING_AREA: f64 = 0.3;

/// Shapes the same text with another `TextSpec` (used to re-shape letters at a scaled size).
pub(crate) type Shaper<'a> = &'a dyn Fn(&TextSpec) -> Result<Vec<ShapedLine>>;

/// True if `spec` uses no wave K4 feature, so the plain (pre-K4) expansion applies.
/// `placeholder` does not change the expansion.
pub(crate) fn is_plain(spec: &TextSpec, lines: &[ShapedLine], defaults_version: u32) -> bool {
    spec.glyph_overrides.is_empty()
        && spec.border.is_none()
        && spec.shadow.is_none()
        && spec.alternate_threads.is_empty()
        && !spec.vertical
        && spec.letter_order == LetterOrder::Auto
        && !(defaults_version >= OUTLINE_COLUMNS_VERSION
            && lines.iter().flatten().any(|g| g.outline.is_some()))
}

/// Validation of the wave K4 fields (called from `lib.rs::validate`).
pub(crate) fn validate(spec: &TextSpec) -> Result<()> {
    for o in &spec.glyph_overrides {
        if !o.offset.is_finite() || !o.rotation_deg.is_finite() {
            return Err(Error::Invalid(format!(
                "letter {}: offset and rotation must be finite numbers",
                o.index
            )));
        }
        if !(o.scale.is_finite() && o.scale > 0.0 && o.scale <= MAX_LETTER_SCALE) {
            return Err(Error::Invalid(format!(
                "letter {}: scale must be between 0 and {MAX_LETTER_SCALE}, got {}",
                o.index, o.scale
            )));
        }
        if spec.height_mm * o.scale > 2000.0 {
            return Err(Error::Invalid(format!("letter {}: scaled letter is taller than 2000 mm", o.index)));
        }
    }
    if let Some(b) = &spec.border {
        if !(b.offset.is_finite() && (0.0..=100.0).contains(&b.offset)) {
            return Err(Error::Invalid(format!(
                "border offset must be between 0 and 100 mm, got {}",
                b.offset
            )));
        }
        if b.stitch == BorderStitch::Satin && !(b.width.is_finite() && b.width > 0.0 && b.width <= 20.0) {
            return Err(Error::Invalid(format!("border width must be between 0 and 20 mm, got {}", b.width)));
        }
    }
    if let Some(s) = &spec.shadow
        && (!s.offset.is_finite() || s.offset.length() > 100.0)
    {
        return Err(Error::Invalid("shadow offset must be finite and at most 100 mm".into()));
    }
    Ok(())
}

/// One letter (cluster) of the laid-out text.
struct Letter {
    line: usize,
    /// Glyph indices in the line.
    glyphs: std::ops::Range<usize>,
    /// Letter indices (characters of `TextSpec::text` without `\n`).
    chars: std::ops::Range<usize>,
}

/// A part with its final placement.
struct Placed<'a> {
    part: std::borrow::Cow<'a, Part>,
    label: &'a str,
    transform: Affine,
    /// Rotation of the letter frame (degrees) for stitch angles.
    rotation_deg: f64,
}

/// Map (line, character column of the `\r`-free line) → letter index of `TextSpec::text`
/// (characters without `\n`).
fn letter_index_map(text: &str) -> Vec<Vec<usize>> {
    let mut lines = vec![Vec::new()];
    let mut idx = 0usize;
    for c in text.chars() {
        match c {
            '\n' => lines.push(Vec::new()),
            '\r' => idx += 1,
            _ => {
                if let Some(l) = lines.last_mut() {
                    l.push(idx);
                }
                idx += 1;
            }
        }
    }
    lines
}

fn letters_of(lines: &[ShapedLine], text: &str) -> Vec<Letter> {
    let map = letter_index_map(text);
    let mut out = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let cols = map.get(i).map(Vec::as_slice).unwrap_or(&[]);
        let index = |col: usize| cols.get(col).copied().unwrap_or(usize::MAX);
        let mut start = 0;
        for (k, g) in line.iter().enumerate() {
            if g.cluster_end || k + 1 == line.len() {
                let glyphs = start..k + 1;
                let lo = line[glyphs.clone()].iter().map(|g| g.chars.start).min().unwrap_or(0);
                let hi = line[glyphs.clone()].iter().map(|g| g.chars.end).max().unwrap_or(0);
                let chars = if hi > lo { index(lo)..index(hi - 1).saturating_add(1) } else { 0..0 };
                out.push(Letter { line: i, glyphs, chars });
                start = k + 1;
            }
        }
    }
    out
}

/// Expansion with wave K4 features. `lines` come from the shaper for `spec`.
pub(crate) fn expand(
    object: &Object,
    spec: &TextSpec,
    mut lines: Vec<ShapedLine>,
    shaper: Shaper,
    defaults_version: u32,
) -> Result<Vec<Object>> {
    let use_columns = defaults_version >= OUTLINE_COLUMNS_VERSION;
    let mut column_cache = crate::columns::Cache::default();
    if use_columns {
        crate::columns::apply(&mut lines, spec, &object.underlay, &mut column_cache);
    }
    let placements = layout::place_lines(&lines, spec)?;
    let letters = letters_of(&lines, &spec.text);

    // Per-letter override (LT-10).
    let override_of = |l: &Letter| {
        let hits = || spec.glyph_overrides.iter().filter(|o| l.chars.contains(&o.index));
        hits().find(|o| o.index == l.chars.start).or_else(|| hits().next())
    };

    // Letters re-shaped at scaled heights (exact satin widths and stitch choice per size).
    let mut scaled: HashMap<u64, Option<Vec<ShapedLine>>> = HashMap::new();
    for l in &letters {
        if let Some(o) = override_of(l)
            && o.scale != 1.0
            && !scaled.contains_key(&o.scale.to_bits())
            && scaled.len() < MAX_RESHAPED_SCALES
        {
            let s_spec = TextSpec { height_mm: spec.height_mm * o.scale, ..spec.clone() };
            let reshaped = shaper(&s_spec).ok().map(|mut ls| {
                if use_columns {
                    crate::columns::apply(&mut ls, &s_spec, &object.underlay, &mut column_cache);
                }
                ls
            });
            // Only usable if the glyph structure is the same.
            let same = reshaped.as_ref().is_some_and(|r| {
                r.len() == lines.len() && r.iter().zip(&lines).all(|(a, b)| a.len() == b.len())
            });
            scaled.insert(o.scale.to_bits(), if same { reshaped } else { None });
        }
    }

    // Place every letter's parts.
    let mut placed: Vec<Vec<Placed>> = Vec::with_capacity(letters.len());
    for l in &letters {
        let line = &lines[l.line];
        let pls = &placements[l.line];
        let mut parts = Vec::new();
        match override_of(l) {
            None => {
                for k in l.glyphs.clone() {
                    let (g, pl) = (&line[k], &pls[k]);
                    for p in &g.parts {
                        parts.push(Placed {
                            part: std::borrow::Cow::Borrowed(p),
                            label: &g.label,
                            transform: pl.transform,
                            rotation_deg: pl.rotation.to_degrees(),
                        });
                    }
                }
            }
            Some(o) => {
                let frame = pls[l.glyphs.start];
                let s = o.scale;
                let advance = |gs: &[ShapedGlyph]| gs.iter().map(|g| g.advance).sum::<f64>();
                let a = advance(&line[l.glyphs.clone()]);
                let reshaped = scaled.get(&s.to_bits()).and_then(|r| r.as_ref()).map(|r| &r[l.line]);
                let centre = Point::new(a / 2.0, -s * spec.height_mm / 2.0);
                let around = Affine::rotate_about(o.rotation_deg.to_radians(), centre)
                    .then(&Affine::translate(o.offset.x, o.offset.y))
                    .then(&frame.transform);
                let rotation_deg = frame.rotation.to_degrees() + o.rotation_deg;
                match reshaped.filter(|_| s != 1.0) {
                    Some(r) => {
                        let gs = &r[l.glyphs.clone()];
                        let shift = (a - advance(gs)) / 2.0;
                        let mut pen = 0.0;
                        for g in gs {
                            let t = Affine::translate(pen + shift, 0.0).then(&around);
                            for p in &g.parts {
                                parts.push(Placed {
                                    part: std::borrow::Cow::Owned(p.clone()),
                                    label: &line[l.glyphs.start].label,
                                    transform: t,
                                    rotation_deg,
                                });
                            }
                            pen += g.advance;
                        }
                    }
                    None => {
                        let scale = Affine::translate(-a / 2.0, 0.0)
                            .then(&Affine::scale(s, s))
                            .then(&Affine::translate(a / 2.0, 0.0));
                        let mut pen = 0.0;
                        for g in &line[l.glyphs.clone()] {
                            let t = Affine::translate(pen, 0.0).then(&scale).then(&around);
                            for p in &g.parts {
                                let mut p = p.clone();
                                scale_stitch(&mut p.stitch, s);
                                parts.push(Placed {
                                    part: std::borrow::Cow::Owned(p),
                                    label: &g.label,
                                    transform: t,
                                    rotation_deg,
                                });
                            }
                            pen += g.advance;
                        }
                    }
                }
            }
        }
        placed.push(parts);
    }

    // Threads (alternating colours count letters that sew something, in reading order).
    let mut threads = vec![object.thread; letters.len()];
    let mut inked = 0usize;
    let mut reading: Vec<usize> = (0..letters.len()).collect();
    reading.sort_by_key(|&i| (letters[i].line, letters[i].chars.start));
    for &i in &reading {
        if placed[i].iter().all(|p| p.part.travel) {
            continue;
        }
        if !spec.alternate_threads.is_empty() {
            threads[i] = spec.alternate_threads[inked % spec.alternate_threads.len()];
        }
        inked += 1;
        if let Some(t) = override_of(&letters[i]).and_then(|o| o.thread) {
            threads[i] = t;
        }
    }

    // Letter order (LT-14), then grouping by thread.
    let has_ink = |i: usize| placed[i].iter().any(|p| !p.part.travel);
    let centre_of = |i: usize| -> Point {
        let r =
            placed[i].iter().fold(Rect::EMPTY, |r, p| r.union(&p.part.path.transform(&p.transform).bounds()));
        r.center()
    };
    let mut order: Vec<usize> = Vec::with_capacity(letters.len());
    for line in 0..lines.len() {
        let mut ls: Vec<usize> =
            (0..letters.len()).filter(|&i| letters[i].line == line && has_ink(i)).collect();
        if spec.letter_order != LetterOrder::Auto {
            let key = |i: usize| {
                let c = centre_of(i);
                if spec.vertical { c.y } else { c.x }
            };
            let keys: Vec<f64> = ls.iter().map(|&i| key(i)).collect();
            let mut idx: Vec<usize> = (0..ls.len()).collect();
            idx.sort_by(|&a, &b| keys[a].total_cmp(&keys[b]));
            ls = idx.into_iter().map(|k| ls[k]).collect();
        }
        if spec.letter_order == LetterOrder::CentreOut {
            ls = centre_out(&ls);
        }
        order.extend(ls);
    }
    let mut groups: Vec<(usize, Vec<usize>)> = Vec::new();
    for i in order {
        match groups.iter_mut().find(|(t, _)| *t == threads[i]) {
            Some((_, g)) => g.push(i),
            None => groups.push((threads[i], vec![i])),
        }
    }

    // Letter objects.
    let mut letter_objects: Vec<Object> = Vec::new();
    for (thread, members) in &groups {
        for &i in members {
            for p in &placed[i] {
                let mut o = crate::glyph_object(object, spec, p.label, &p.part, &p.transform, p.rotation_deg);
                o.thread = *thread;
                letter_objects.push(o);
            }
        }
    }

    // Border and shadow (LT-17).
    let mut out = Vec::new();
    if spec.border.is_some() || spec.shadow.is_some() {
        let areas: Vec<Polygon> =
            letter_objects.iter().filter(|o| !is_travel(o)).flat_map(object_area).collect();
        let label = text_label(&spec.text);
        if let Some(sh) = &spec.shadow {
            out.extend(shadow_objects(object, spec, &label, &areas, sh, &mut column_cache));
        }
        out.append(&mut letter_objects);
        if let Some(b) = &spec.border {
            out.extend(border_objects(object, &label, &areas, b));
        }
    } else {
        out = letter_objects;
    }
    Ok(out)
}

fn is_travel(o: &Object) -> bool {
    o.name.ends_with(crate::TRAVEL_SUFFIX)
}

/// Middle letter first, then alternating sides (left first), for an ordered list.
fn centre_out(ls: &[usize]) -> Vec<usize> {
    let n = ls.len();
    if n == 0 {
        return Vec::new();
    }
    let m = (n - 1) / 2;
    let mut out = vec![ls[m]];
    for d in 1..n {
        if d <= m {
            out.push(ls[m - d]);
        }
        if m + d < n {
            out.push(ls[m + d]);
        }
    }
    out
}

/// Geometric scaling of a part's stitch (fallback when a letter cannot be re-shaped).
fn scale_stitch(stitch: &mut StitchKind, s: f64) {
    if let StitchKind::Satin(p) = stitch
        && p.width > 0.0
    {
        p.width = (p.width * s).clamp(MIN_SATIN_WIDTH_MM, MAX_SATIN_WIDTH_MM.max(p.width));
    }
}

/// Short label of a text for border / shadow object names.
fn text_label(text: &str) -> String {
    let flat: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let flat = flat.trim();
    if flat.chars().count() > 24 {
        format!("{}…", flat.chars().take(23).collect::<String>())
    } else {
        flat.into()
    }
}

/// The area a glyph object covers (text-local coordinates), for borders and shadows.
pub(crate) fn object_area(o: &Object) -> Vec<Polygon> {
    let path = match &o.shape {
        kasnak_core::Shape::Path { path } => path,
        kasnak_core::Shape::Column { rail_a, rail_b, .. } => {
            let a = rail_a.flatten(AREA_TOLERANCE);
            let b = rail_b.flatten(AREA_TOLERANCE);
            let (Some(a), Some(b)) = (a.first(), b.first()) else { return Vec::new() };
            if a.closed && b.closed {
                return kasnak_geom::polygons_from_rings(&[a.points.clone(), b.points.clone()]);
            }
            let mut ring = a.points.clone();
            ring.extend(b.points.iter().rev().copied());
            return kasnak_geom::boolean::simplify_rings(&[ring], kasnak_geom::FillRule::NonZero);
        }
        _ => return Vec::new(),
    };
    let lines = || -> (Vec<Vec<Point>>, Vec<Vec<Point>>) {
        let mut open = Vec::new();
        let mut rings = Vec::new();
        for pl in path.flatten(AREA_TOLERANCE) {
            if pl.closed { rings.push(pl.points) } else { open.push(pl.points) }
        }
        (open, rings)
    };
    match &o.stitch {
        StitchKind::Satin(p) if p.centre_line || !path.is_closed() => {
            let (open, rings) = lines();
            let w = p.width.max(0.1);
            let mut polys = stroke(&open, false, w, JoinStyle::Bevel, AREA_TOLERANCE);
            polys.extend(stroke(&rings, true, w, JoinStyle::Round, AREA_TOLERANCE));
            polys
        }
        StitchKind::Run(r) if !path.is_closed() => {
            let (open, _) = lines();
            let w = if r.repeats > 1 { BEAN_AREA_WIDTH } else { RUN_AREA_WIDTH };
            stroke(&open, false, w, JoinStyle::Round, AREA_TOLERANCE)
        }
        _ if path.is_closed() => kasnak_geom::polygons_from_path(path, AREA_TOLERANCE),
        _ => {
            let (open, rings) = lines();
            let mut polys = stroke(&open, false, RUN_AREA_WIDTH, JoinStyle::Round, AREA_TOLERANCE);
            polys.extend(stroke(&rings, true, RUN_AREA_WIDTH, JoinStyle::Round, AREA_TOLERANCE));
            polys
        }
    }
}

/// Settings shared by border / shadow objects (copied from the text object).
fn effect_object(object: &Object, path: Path, stitch: StitchKind, thread: usize, name: String) -> Object {
    let mut o = Object::new(kasnak_core::Shape::Path { path }, stitch, thread).with_name(name);
    o.transform = object.transform;
    o.underlay = object.underlay.clone();
    o.locks = object.locks.clone();
    o.visible = object.visible;
    o
}

/// Border around the lettering: union of the letters grown by `offset` (+ half the satin
/// width, so the satin's inner edge is `offset` from the letters), outer rings and large
/// counters, each sewn as a closed run / bean / centre-line satin loop.
fn border_objects(
    object: &Object,
    label: &str,
    areas: &[Polygon],
    b: &kasnak_core::TextBorder,
) -> Vec<Object> {
    if areas.is_empty() {
        return Vec::new();
    }
    let (stitch, half) = match b.stitch {
        BorderStitch::Run => (StitchKind::Run(RunParams::default()), 0.0),
        BorderStitch::Bean => (StitchKind::Run(RunParams { repeats: 3, ..RunParams::default() }), 0.0),
        BorderStitch::Satin => (
            StitchKind::Satin(SatinParams { width: b.width, centre_line: true, ..SatinParams::default() }),
            b.width / 2.0,
        ),
    };
    let band = if b.stitch == BorderStitch::Satin { b.width } else { 1.0 };
    let grown = offset_polygons(areas, b.offset + half, JoinStyle::Round, AREA_TOLERANCE);
    let mut polys: Vec<&Polygon> = grown.iter().filter(|p| p.area() > MIN_RING_AREA).collect();
    polys.sort_by(|a, b| a.bounds().min.x.total_cmp(&b.bounds().min.x));
    let thread = b.thread.unwrap_or(object.thread);
    let name = format!("Text \"{label}\" {}", BORDER_SUFFIX);
    let mut out = Vec::new();
    for p in polys {
        let mut rings = vec![p.outer.clone()];
        for h in &p.holes {
            let r = Rect::from_points(h.iter().copied());
            if r.width().min(r.height()) > HOLE_MIN_WIDTHS * band {
                rings.push(h.clone());
            }
        }
        for ring in rings {
            let ring = kasnak_geom::simplify_ring(&ring, 0.01);
            if ring.len() < 3 {
                continue;
            }
            out.push(effect_object(
                object,
                Path::polyline(&ring, true),
                stitch.clone(),
                thread,
                name.clone(),
            ));
        }
    }
    out
}

/// Shadow: the letters shifted by `offset`, minus the letters; sewn before them as areas
/// (satin columns for narrow pieces, tatami for wide ones) or as running outlines.
fn shadow_objects(
    object: &Object,
    spec: &TextSpec,
    label: &str,
    areas: &[Polygon],
    sh: &kasnak_core::TextShadow,
    cache: &mut crate::columns::Cache,
) -> Vec<Object> {
    if areas.is_empty() || sh.offset.length() < 1e-6 {
        return Vec::new();
    }
    let letters = kasnak_geom::simplify_polygons(areas);
    let t = Affine::translate(sh.offset.x, sh.offset.y);
    let shifted: Vec<Polygon> = letters.iter().map(|p| p.transformed(&t)).collect();
    let region = kasnak_geom::difference(&shifted, &letters);
    let thread = sh.thread.unwrap_or(object.thread);
    let name = format!("Text \"{label}\" {}", SHADOW_SUFFIX);
    let mut out = Vec::new();
    match sh.stitch {
        ShadowStitch::Run => {
            let mut polys: Vec<&Polygon> = region.iter().filter(|p| p.area() > MIN_RING_AREA * 0.5).collect();
            polys.sort_by(|a, b| a.bounds().min.x.total_cmp(&b.bounds().min.x));
            for p in polys {
                for ring in p.rings() {
                    let ring = kasnak_geom::simplify_ring(ring, 0.01);
                    if ring.len() >= 3 {
                        out.push(effect_object(
                            object,
                            Path::polyline(&ring, true),
                            StitchKind::Run(RunParams::default()),
                            thread,
                            name.clone(),
                        ));
                    }
                }
            }
        }
        ShadowStitch::Fill => {
            for part in crate::columns::area_parts(&region, spec, &object.underlay, cache) {
                let mut o = crate::glyph_object(object, spec, label, &part, &Affine::IDENTITY, 0.0);
                o.name = if part.travel { format!("{name} {}", crate::TRAVEL_SUFFIX) } else { name.clone() };
                o.thread = thread;
                out.push(o);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn centre_out_alternates_from_the_middle() {
        assert_eq!(centre_out(&[0, 1, 2, 3, 4]), vec![2, 1, 3, 0, 4]);
        assert_eq!(centre_out(&[0, 1, 2, 3]), vec![1, 0, 2, 3]);
        assert_eq!(centre_out(&[7]), vec![7]);
        assert!(centre_out(&[]).is_empty());
    }

    #[test]
    fn letter_indices_skip_newlines() {
        let m = letter_index_map("ab\ncd\r\ne");
        assert_eq!(m, vec![vec![0, 1], vec![2, 3], vec![5]]);
    }
}
