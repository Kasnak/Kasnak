//! Lettering with a converted embroidery font (`.kasfont`): characters → glyph strokes →
//! satin columns (`Shape::Column` rails built from the centre line and its width profile),
//! running stitches for tiny text, tatami fill for areas.
//!
//! Strokes are routed with the built-in fonts' router (`builtin::route`), so the sewing
//! order, the hidden travel under later columns and the joint end extensions work exactly
//! as for `kasnak-sans`.

use kasnak_core::{
    FillParams, GlyphStitch, Path, Point, RunParams, SatinParams, StitchKind, SubPath, TextSpec, Underlay,
};

use super::latin;
use super::model::{FLATTEN_TOL, KGlyph, KasFont, SAMPLE_STEP};
use crate::builtin::{Parity, Stroke};
use crate::layout::{ColumnRails, Part, ShapedGlyph, ShapedLine};
use crate::stroke::{clear_joints, lettering_underlay, run_length};

/// Distance (font units) within which stroke ends are joined (as in the built-in fonts).
const JOIN_TOL: f64 = 4.0;
/// Shortest travel run worth emitting (mm).
const MIN_TRAVEL_MM: f64 = 0.1;
/// Stitch length of hidden travel runs (mm).
const TRAVEL_STITCH_MM: f64 = 1.5;
/// Shortest stroke in running-stitch mode (mm); dots are lengthened to this.
const MIN_RUN_STROKE_MM: f64 = 0.6;
/// Spacing of rail points (mm) and of rungs along a column (mm).
const RAIL_STEP_MM: f64 = 0.4;
const RUNG_STEP_MM: f64 = 1.0;
/// Heaviest extra width from `weight` as a fraction of the cap height.
const MAX_GROWTH_RATIO: f64 = 0.08;

/// How the glyphs of one text object are sewn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Mode {
    Satin,
    Run { repeats: u8, length: f64 },
}

/// Size-dependent conversion of font units to millimetres.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Scale {
    /// mm per font unit.
    pub scale: f64,
    pub height: f64,
    pub weight: f64,
    pub min_width: f64,
    /// Accent lift (font units) so heavier strokes never close the gap to the letter.
    pub lift: f64,
    /// Halves of a cut stroke just meet (`Split::joined`, defaults v8).
    pub joined: bool,
    /// The rungs of a column say how its rails pair (`SatinParams::centre_line`), not the distances between
    /// their ends (defaults v9).
    pub by_rungs: bool,
    /// A move to another part of the character is left to the planner (cut or hidden), also when
    /// travel follows it, instead of being sewn as part of that travel (defaults v9).
    pub cut_moves: bool,
}

impl Scale {
    pub(crate) fn new(font: &KasFont, spec: &TextSpec, defaults_version: u32) -> Scale {
        // The East Asian fonts (D-112) never sewed any other way.
        let east_asian = font.cell().is_some();
        let scale = spec.height_mm / f64::from(super::kasfont::CAP);
        let mut s = Scale {
            scale,
            height: spec.height_mm,
            weight: spec.weight,
            min_width: font.style.min_width_mm,
            lift: 0.0,
            joined: defaults_version >= crate::JOINED_STROKES_VERSION,
            by_rungs: east_asian || defaults_version >= crate::PAIRED_BY_RUNGS_VERSION,
            cut_moves: east_asian || defaults_version >= crate::CUT_MOVES_VERSION,
        };
        let m = font.median_width;
        s.lift = (s.width(m) / scale - m).max(0.0);
        s
    }

    /// Satin width (mm) of a stroke `w` font units wide.
    pub(crate) fn width(&self, w: f64) -> f64 {
        let base = w * self.scale;
        let growth = ((self.weight - 1.0) * base).clamp(-0.5 * base, MAX_GROWTH_RATIO * self.height);
        (base + growth).max(self.min_width)
    }

    /// Font units (Y up) → glyph-local millimetres (Y down).
    fn map(&self, p: Point, lift: bool) -> Point {
        let dy = if lift { self.lift } else { 0.0 };
        Point::new(p.x * self.scale, -(p.y + dy) * self.scale)
    }
}

pub(crate) fn mode(font: &KasFont, spec: &TextSpec) -> Mode {
    let run =
        |heavy: bool| Mode::Run { repeats: if heavy { 3 } else { 1 }, length: run_length(spec.height_mm) };
    match spec.glyph_stitch {
        GlyphStitch::Auto if spec.height_mm < font.style.run_below_mm => run(spec.weight >= 0.9),
        GlyphStitch::Run => run(spec.weight > 1.2),
        // Hollow outlines (D-64) are drawn around the satin columns (`hollow.rs`).
        _ => Mode::Satin,
    }
}

/// One sewing element of a glyph in glyph-local millimetres.
#[derive(Debug, Clone, PartialEq)]
enum Piece {
    /// A satin column: centre line, width at every point, closed loop or not.
    /// `supported`: joint length at its start and end (`StrokeEnd::supported`, mm; 0 before v8).
    Column { centre: Vec<Point>, widths: Vec<f64>, closed: bool, supported: [f64; 2] },
    /// A running stitch along a centre line.
    Run { pts: Vec<Point>, closed: bool },
    /// Hidden travel under later strokes.
    Travel { pts: Vec<Point> },
}

/// Unit tangent of a polyline at its start (pointing into it) and end (pointing out).
fn end_tangents(pts: &[Point]) -> (Point, Point) {
    let n = pts.len();
    let t0 = pts.iter().skip(1).map(|&q| q - pts[0]).find(|d| d.length() > 1e-9).map(Point::normalized);
    let t1 =
        pts.iter().rev().skip(1).map(|&q| pts[n - 1] - q).find(|d| d.length() > 1e-9).map(Point::normalized);
    (t0.unwrap_or(Point::new(1.0, 0.0)), t1.unwrap_or(Point::new(1.0, 0.0)))
}

/// The pieces of one glyph in sewing order (route for `parity`).
fn sequence(kg: &KGlyph, sc: &Scale, mode: Mode, parity: Parity) -> Vec<Piece> {
    let glyph = &kg.glyph;
    let route = glyph.route(parity);
    let whole_origin: Vec<usize> = (0..glyph.strokes.len()).collect();
    let (strokes, exts, origin): (&[Stroke], &[[f64; 2]], &[usize]) = match &route.split {
        Some(split) => (&split.strokes, &split.ext, &split.origin),
        None => (&glyph.strokes, &glyph.ext, &whole_origin),
    };
    let mut out = Vec::with_capacity(strokes.len() * 2);
    let mut pen: Option<Point> = None;
    let mut pen_node: Option<Point> = None;
    let width = |i: usize, p: Point| kg.profiles.get(i).map_or(0.0, |w| sc.width(w.at(p)) / sc.scale);
    let ends = if sc.joined && mode == Mode::Satin { glyph.ends(route, &width) } else { Vec::new() };
    for step in &route.steps {
        let Some(stroke) = strokes.get(step.stroke) else { continue };
        if stroke.segs.is_empty() {
            continue;
        }
        let parent = origin.get(step.stroke).copied().unwrap_or(0);
        let Some(profile) = kg.profiles.get(parent) else { continue };
        let ext = exts.get(step.stroke).copied().unwrap_or([0.0, 0.0]);
        let (s, ext) =
            if step.reversed { (stroke.reversed(), [ext[1], ext[0]]) } else { (stroke.clone(), ext) };
        let closed = s.is_loop(JOIN_TOL);
        let mut font_pts = kasnak_geom::densify(&s.flatten(FLATTEN_TOL), false, SAMPLE_STEP);
        if closed && font_pts.len() > 2 && font_pts[0].dist(font_pts[font_pts.len() - 1]) < JOIN_TOL {
            font_pts.pop();
        }
        let widths_units: Vec<f64> = font_pts.iter().map(|&p| profile.at(p)).collect();
        let mut centre: Vec<Point> = font_pts.iter().map(|&p| sc.map(p, s.lift)).collect();
        let mut widths: Vec<f64> = widths_units.iter().map(|&w| sc.width(w)).collect();
        let mut supported = [0.0; 2];
        if !closed && centre.len() >= 2 {
            let (t0, t1) = end_tangents(&centre);
            let (mut e0, mut e1) = match mode {
                Mode::Satin => (ext[0] * widths[0], ext[1] * widths[widths.len() - 1]),
                Mode::Run { .. } => (0.0, 0.0),
            };
            if let Some(&[a, b]) = ends.get(step.stroke) {
                let (a, b) = if step.reversed { (b, a) } else { (a, b) };
                let (w0, w1) = (widths[0], widths[widths.len() - 1]);
                (e0, e1) = (a.extension(w0), b.extension(w1));
                supported = [a.supported(w0), b.supported(w1)];
            }
            if let Mode::Run { .. } = mode {
                let len: f64 = centre.windows(2).map(|w| w[0].dist(w[1])).sum();
                if len < MIN_RUN_STROKE_MM {
                    e0 = (MIN_RUN_STROKE_MM - len) / 2.0;
                    e1 = e0;
                }
            }
            if e0 > 1e-9 {
                centre.insert(0, centre[0] - t0 * e0);
                widths.insert(0, widths[0]);
            }
            if e1 > 1e-9 {
                let last = centre[centre.len() - 1];
                centre.push(last + t1 * e1);
                widths.push(widths[widths.len() - 1]);
            }
        }
        let (first, last) = (centre[0], centre[centre.len() - 1]);
        let to_mm = |p: Point| sc.map(p, s.lift);
        let via: Vec<Point> = if !step.travel.is_empty() {
            step.travel.clone()
        } else {
            match pen_node {
                Some(node) if node.dist(s.start) <= JOIN_TOL => vec![s.start],
                _ => Vec::new(),
            }
        };
        if let Some(from) = pen
            && !via.is_empty()
        {
            let mut pts: Vec<Point> = Vec::with_capacity(via.len() + 2);
            let moved = sc.cut_moves && pen_node.is_some_and(|n| n.dist(via[0]) > JOIN_TOL);
            if !moved {
                pts.push(from);
            }
            pts.extend(via.iter().map(|&p| to_mm(p)));
            pts.push(first);
            pts.dedup_by(|a, b| a.dist(*b) < 1e-6);
            let len: f64 = pts.windows(2).map(|w| w[0].dist(w[1])).sum();
            if pts.len() >= 2 && len >= MIN_TRAVEL_MM {
                out.push(Piece::Travel { pts });
            }
        }
        let returns = closed || parity == Parity::Return;
        pen = Some(if returns { first } else { last });
        pen_node = Some(if returns { s.start } else { s.end() });
        out.push(match mode {
            Mode::Satin => Piece::Column { centre, widths, closed, supported },
            Mode::Run { .. } => Piece::Run { pts: centre, closed },
        });
    }
    out
}

/// Rails of a column around a centre polyline with per-point widths. Rail points that would
/// run backwards (inside tight curves) stay put, so the rails never fold.
fn rails(centre: &[Point], widths: &[f64], closed: bool) -> (Vec<Point>, Vec<Point>, Vec<Point>) {
    // Resample so the width profile and curves are followed closely.
    let mut c: Vec<Point> = Vec::new();
    let mut w: Vec<f64> = Vec::new();
    let n = centre.len();
    let segs = if closed { n } else { n.saturating_sub(1) };
    for i in 0..segs {
        let (a, b) = (centre[i], centre[(i + 1) % n]);
        let (wa, wb) = (widths[i], widths[(i + 1) % n]);
        let k = ((a.dist(b) / RAIL_STEP_MM).ceil() as usize).max(1);
        for j in 0..k {
            let t = j as f64 / k as f64;
            c.push(a.lerp(b, t));
            w.push(wa + (wb - wa) * t);
        }
    }
    if !closed && n > 0 {
        c.push(centre[n - 1]);
        w.push(widths[n - 1]);
    }
    let m = c.len();
    let mut ra = Vec::with_capacity(m);
    let mut rb = Vec::with_capacity(m);
    for i in 0..m {
        let prev = if i > 0 {
            c[i - 1]
        } else if closed {
            c[m - 1]
        } else {
            c[i]
        };
        let next = if i + 1 < m {
            c[i + 1]
        } else if closed {
            c[0]
        } else {
            c[i]
        };
        let mut t = (next - prev).normalized();
        if t.length() < 0.5 {
            t = Point::new(1.0, 0.0);
        }
        let nrm = Point::new(-t.y, t.x);
        ra.push(c[i] + nrm * (w[i] / 2.0));
        rb.push(c[i] - nrm * (w[i] / 2.0));
    }
    for rail in [&mut ra, &mut rb] {
        for i in 1..m {
            let dir = c[i] - c[i - 1];
            if (rail[i] - rail[i - 1]).dot(dir) < 0.0 {
                rail[i] = rail[i - 1];
            }
        }
    }
    (ra, rb, c)
}

fn polyline(pts: &[Point], closed: bool) -> Path {
    Path::polyline(pts, closed)
}

fn ring_subpath(pts: &[Point]) -> SubPath {
    SubPath { nodes: pts.iter().map(|&p| kasnak_core::PathNode::corner(p)).collect(), closed: true }
}

/// Columns of East Asian fonts up to this width (mm) are supported by a centre run alone: their
/// strokes cross and meet so often that an edge run too would pile up thread.
const LIGHT_UNDERLAY_MM: f64 = 2.5;

/// Satin column part from a centre line with widths.
fn column_part(
    centre: &[Point],
    widths: &[f64],
    closed: bool,
    sc: &Scale,
    underlay: &Underlay,
    font: &KasFont,
) -> Part {
    let pull_comp = font.style.pull_comp_mm;
    let (ra, rb, _) = rails(centre, widths, closed);
    let max_w = widths.iter().copied().fold(0.0, f64::max);
    // Rungs every RUNG_STEP_MM along the centre.
    let mut rungs = Vec::new();
    let mut acc = f64::INFINITY;
    for i in 0..ra.len() {
        if i > 0 {
            acc += ((ra[i] + rb[i]) * 0.5).dist((ra[i - 1] + rb[i - 1]) * 0.5);
        }
        let last = i + 1 == ra.len();
        if acc >= RUNG_STEP_MM || (last && !closed) {
            rungs.push([ra[i], rb[i]]);
            acc = 0.0;
        }
    }
    let light = font.cell().is_some() && max_w <= LIGHT_UNDERLAY_MM;
    let (layers, _) = lettering_underlay(underlay, if light { 1.0 } else { max_w });
    let outline = if closed {
        let mut inner = rb.clone();
        inner.reverse();
        Path { subpaths: vec![ring_subpath(&ra), ring_subpath(&inner)] }
    } else {
        let mut ring = ra.clone();
        ring.extend(rb.iter().rev());
        polyline(&ring, true)
    };
    Part {
        path: outline,
        stitch: StitchKind::Satin(SatinParams {
            pull_comp,
            centre_line: sc.by_rungs,
            ..SatinParams::default()
        }),
        underlay: layers,
        travel: false,
        column: Some(ColumnRails { rail_a: polyline(&ra, closed), rail_b: polyline(&rb, closed), rungs }),
        hollow: None,
    }
}

/// Join a running-stitch polyline to the previous part when it starts where that one ends.
fn merge_run(prev: &mut Part, pts: &[Point]) -> bool {
    if prev.travel || prev.column.is_some() || !matches!(prev.stitch, StitchKind::Run(_)) {
        return false;
    }
    let Some(sp) = prev.path.subpaths.last_mut() else { return false };
    if sp.closed {
        return false;
    }
    match (sp.nodes.last(), pts.first()) {
        (Some(end), Some(&start)) if end.p.dist(start) < 1e-6 => {
            sp.nodes.extend(pts.iter().skip(1).map(|&p| kasnak_core::PathNode::corner(p)));
            true
        }
        _ => false,
    }
}

/// Objects of one glyph.
fn glyph_parts(kg: &KGlyph, sc: &Scale, mode: Mode, underlay: &Underlay, font: &KasFont) -> Vec<Part> {
    let parity = match mode {
        Mode::Satin => lettering_underlay(underlay, 1.0).1,
        Mode::Run { .. } => Parity::Far,
    };
    let mut parts: Vec<Part> = Vec::new();
    for piece in sequence(kg, sc, mode, parity) {
        match piece {
            Piece::Travel { pts } => parts.push(Part {
                path: polyline(&pts, false),
                stitch: StitchKind::Run(RunParams {
                    length: TRAVEL_STITCH_MM,
                    repeats: 1,
                    ..Default::default()
                }),
                underlay: Some(Underlay::None),
                travel: true,
                column: None,
                hollow: None,
            }),
            Piece::Column { centre, widths, closed, supported } => {
                let mut part = column_part(&centre, &widths, closed, sc, underlay, font);
                part.underlay = part.underlay.map(|u| clear_joints(u, supported));
                parts.push(part);
            }
            Piece::Run { pts, closed } => {
                let Mode::Run { repeats, length } = mode else { continue };
                if !closed
                    && let Some(prev) = parts.last_mut()
                    && merge_run(prev, &pts)
                {
                    continue;
                }
                parts.push(Part::new(
                    polyline(&pts, closed),
                    StitchKind::Run(RunParams { length, repeats, ..Default::default() }),
                ));
            }
        }
    }
    for rings in &kg.areas {
        let subpaths: Vec<SubPath> = rings
            .iter()
            .filter(|r| r.len() >= 3)
            .map(|r| ring_subpath(&r.iter().map(|&p| sc.map(p, false)).collect::<Vec<_>>()))
            .collect();
        if subpaths.is_empty() {
            continue;
        }
        let path = Path { subpaths };
        let stitch = match mode {
            Mode::Satin => StitchKind::Fill(FillParams {
                angle_deg: crate::GLYPH_FILL_ANGLE_DEG,
                pull_comp: font.style.pull_comp_mm,
                ..FillParams::default()
            }),
            Mode::Run { repeats, length } => {
                StitchKind::Run(RunParams { length, repeats, ..Default::default() })
            }
        };
        parts.push(Part::new(path, stitch));
    }
    parts
}

/// Characters that produce nothing (format controls, zero-width spaces).
fn is_ignorable(c: char) -> bool {
    (c.is_control() && c != '\t')
        || matches!(c, '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{2064}' | '\u{FEFF}')
}

fn is_space_like(c: char) -> bool {
    c.is_whitespace() || c == '\u{00A0}'
}

fn is_combining(c: char) -> bool {
    ('\u{0300}'..='\u{036F}').contains(&c)
}

struct Cluster {
    base: char,
    marks: Vec<char>,
    text: String,
    chars: std::ops::Range<usize>,
}

fn clusters(line: &str) -> Vec<Cluster> {
    let mut out: Vec<Cluster> = Vec::new();
    for (j, c) in line.chars().enumerate() {
        if is_ignorable(c) {
            continue;
        }
        if is_combining(c) {
            match out.last_mut() {
                Some(cl) if !is_space_like(cl.base) => {
                    cl.marks.push(c);
                    cl.text.push(c);
                    cl.chars.end = j + 1;
                }
                _ => out.push(Cluster { base: ' ', marks: vec![c], text: c.to_string(), chars: j..j + 1 }),
            }
            continue;
        }
        out.push(Cluster { base: c, marks: Vec::new(), text: c.to_string(), chars: j..j + 1 });
    }
    out
}

/// The glyph(s) of a cluster: the precomposed letter when the font has it, else the base
/// followed by the font's combining mark glyphs (zero advance), else just the base.
fn cluster_glyphs<'f>(font: &'f KasFont, cl: &Cluster, vertical: bool) -> (char, Vec<&'f KGlyph>) {
    let mut base = cl.base;
    let mut rest: Vec<char> = Vec::new();
    for &m in &cl.marks {
        match latin::compose(base, m) {
            Some(c) if rest.is_empty() && font.glyph(c).is_some() => base = c,
            _ => rest.push(m),
        }
    }
    let glyph = if vertical { font.vertical_glyph(base) } else { font.glyph(base) };
    let mut out = vec![glyph.unwrap_or_else(|| font.notdef())];
    out.extend(rest.iter().filter_map(|&m| font.glyph(m)));
    (base, out)
}

/// Memo key of a cluster's parts (`prefix`: font and settings).
fn cluster_key(prefix: &crate::cache::Key, glyphs: &[&KGlyph]) -> crate::cache::Key {
    let mut key = prefix.clone_with(glyphs.len() as u64);
    for g in glyphs {
        key = key.u(std::ptr::from_ref(*g) as usize as u64).f(g.glyph.advance);
    }
    key
}

/// The parts of one cluster: the base glyph and any combining marks without a precomposed
/// glyph (drawn at the base's advance, their outlines overhanging to the left as in the source
/// font); outlined for `GlyphStitch::Outline`.
fn cluster_parts(
    font: &KasFont,
    glyphs: &[&KGlyph],
    sc: &Scale,
    mode: Mode,
    underlay: &Underlay,
    spec: &TextSpec,
) -> Vec<Part> {
    let mut parts = glyph_parts(glyphs[0], sc, mode, underlay, font);
    let shift = kasnak_core::Affine::translate(glyphs[0].glyph.advance * sc.scale, 0.0);
    for g in &glyphs[1..] {
        for mut p in glyph_parts(g, sc, mode, underlay, font) {
            p.path = p.path.transform(&shift);
            if let Some(c) = &p.column {
                p.column = Some(c.transform(&shift));
            }
            parts.push(p);
        }
    }
    if spec.glyph_stitch == GlyphStitch::Outline {
        parts = crate::hollow::from_parts(&parts, spec, crate::hollow::OUTLINE_PASSES);
    }
    parts
}

/// Shape all lines of `text` with a converted font.
pub(crate) fn shape_lines(
    font: &KasFont,
    text: &str,
    spec: &TextSpec,
    underlay: &Underlay,
    defaults_version: u32,
) -> Vec<ShapedLine> {
    let mode = mode(font, spec);
    let sc = Scale::new(font, spec, defaults_version);
    let (mode_tag, repeats, run_len) = match mode {
        Mode::Satin => (0, 0, 0.0),
        Mode::Run { repeats, length } => (1, u64::from(repeats), length),
    };
    let cache_key = crate::cache::Key::new("kasfont")
        .s(&font.name)
        .u(std::ptr::from_ref(font) as usize as u64)
        .f(sc.scale)
        .f(sc.height)
        .f(sc.weight)
        .f(sc.min_width)
        .f(sc.lift)
        .u(mode_tag)
        .u(repeats)
        .f(run_len)
        .u(u64::from(spec.glyph_stitch == GlyphStitch::Outline))
        .u(u64::from(sc.joined))
        .u(u64::from(sc.by_rungs))
        .u(u64::from(sc.cut_moves))
        .s(&format!("{underlay:?}"));
    if let Some(layout) = font.layout()
        && let Some(face) = rustybuzz::Face::from_slice(&layout.tables, 0)
    {
        let shaper =
            Shaper { font, face, scale: layout.scale, sc: &sc, mode, underlay, spec, key: &cache_key };
        return text.split('\n').map(|line| shaper.line(line)).collect();
    }
    let cell = font.cell().map(|c| c * sc.scale);
    let space = font.glyph(' ').map(|g| g.glyph.advance).unwrap_or(250.0);
    if spec.glyph_stitch == GlyphStitch::Outline {
        // Hollow outlines are costly to build: build the new letters side by side first.
        let mut jobs = Vec::new();
        for line in text.split('\n') {
            for cl in clusters(line) {
                if cl.marks.is_empty() && (cl.base == '\t' || is_space_like(cl.base)) {
                    continue;
                }
                let glyphs = cluster_glyphs(font, &cl, spec.vertical).1;
                let key = cluster_key(&cache_key, &glyphs);
                let sc = &sc;
                jobs.push((key, move || cluster_parts(font, &glyphs, sc, mode, underlay, spec)));
            }
        }
        crate::cache::prefill(jobs);
    }
    text.split('\n')
        .map(|line| {
            let cls = clusters(line);
            let bases: Vec<char> = cls.iter().map(|cl| cluster_glyphs(font, cl, false).0).collect();
            cls.iter()
                .enumerate()
                .map(|(k, cl)| {
                    let label = cl.text.clone();
                    let chars = cl.chars.clone();
                    if cl.marks.is_empty() && (cl.base == '\t' || is_space_like(cl.base)) {
                        let units = if cl.base == '\t' { space * 4.0 } else { space };
                        let units = if cl.base == ' ' || cl.base == '\t' {
                            units
                        } else {
                            font.glyph(cl.base).map(|g| g.glyph.advance).unwrap_or(space)
                        };
                        return ShapedGlyph {
                            label,
                            advance: units * sc.scale,
                            cluster_end: true,
                            parts: Vec::new(),
                            chars,
                            outline: None,
                            cell,
                        };
                    }
                    let (base, glyphs) = cluster_glyphs(font, cl, spec.vertical);
                    let mut advance = glyphs[0].glyph.advance * sc.scale;
                    if let Some(&next) = bases.get(k + 1) {
                        advance += font.kern(base, next) * sc.scale;
                    }
                    // The parts depend only on the font, the glyphs and the settings: memoised
                    // (cache.rs), so an edit re-sews only the letters that changed.
                    let key = cluster_key(&cache_key, &glyphs);
                    let parts =
                        crate::cache::parts(&key, || cluster_parts(font, &glyphs, &sc, mode, underlay, spec));
                    ShapedGlyph { label, advance, cluster_end: true, parts, chars, outline: None, cell }
                })
                .collect()
        })
        .collect()
}

/// Text shaped by a font's own rules (D-117): Arabic, Hebrew, Thai, Devanagari…
struct Shaper<'a> {
    font: &'a KasFont,
    face: rustybuzz::Face<'a>,
    /// Source font units → `.kasfont` units.
    scale: f64,
    sc: &'a Scale,
    mode: Mode,
    underlay: &'a Underlay,
    spec: &'a TextSpec,
    key: &'a crate::cache::Key,
}

/// Writings whose letters connect, so neighbours that meet are sewn as one (D-117): Arabic and the
/// scripts of India (the headline of Devanagari, Bengali, Gurmukhi…).
fn joins_script(c: char) -> bool {
    matches!(c, '\u{0600}'..='\u{08FF}' | '\u{0900}'..='\u{0DFF}' | '\u{FB50}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFC}')
}

/// Can this letter join the letter after it? Not the Arabic letters that join only the one before them (Unicode
/// joining type R: ا د ذ ر ز و ة ژ ڈ ڑ ے …) and the hamza, which joins none.
fn joins_next_letter(c: char) -> bool {
    !matches!(
        c,
        '\u{0621}'..='\u{0625}'
            | '\u{0627}'
            | '\u{0629}'
            | '\u{062F}'..='\u{0632}'
            | '\u{0648}'
            | '\u{0671}'..='\u{0673}'
            | '\u{0675}'..='\u{0677}'
            | '\u{0688}'..='\u{0699}'
            | '\u{06C0}'
            | '\u{06C3}'..='\u{06CB}'
            | '\u{06CD}'
            | '\u{06CF}'
            | '\u{06D2}'
            | '\u{06D3}'
            | '\u{06D5}'
            | '\u{06EE}'
            | '\u{06EF}'
            | '\u{0759}'..='\u{075B}'
            | '\u{076B}'
            | '\u{076C}'
            | '\u{0771}'
            | '\u{0773}'
            | '\u{0774}'
            | '\u{0778}'
            | '\u{0779}'
    )
}

/// One glyph as the shaper placed it (`.kasfont` units, Y up, from the start of its run).
#[derive(Debug, Clone, Copy)]
struct Placed {
    gid: u16,
    /// Pen position before it, and where it is drawn (pen + offset).
    pen: f64,
    at: Point,
    advance: f64,
    /// Index of its cluster in the run.
    cluster: usize,
}

impl Shaper<'_> {
    /// One line: its runs in drawing order (right-to-left runs come out of the shaper drawn left to
    /// right), each split into letters; letters that join (Arabic, the Devanagari headline) are one.
    fn line(&self, line: &str) -> ShapedLine {
        let chars: Vec<char> = line.chars().collect();
        let mut out = Vec::new();
        for (range, rtl) in crate::bidi::visual_runs(&chars) {
            self.run(&chars, range, rtl, line, &mut out);
        }
        out
    }

    fn kglyph(&self, gid: u16) -> Option<&KGlyph> {
        if gid == 0 { Some(self.font.notdef()) } else { self.font.glyph_by_id(gid) }
    }

    fn run(
        &self,
        chars: &[char],
        range: std::ops::Range<usize>,
        rtl: bool,
        line: &str,
        out: &mut ShapedLine,
    ) {
        let text: String = chars[range.clone()].iter().map(|&c| if c == '\t' { ' ' } else { c }).collect();
        // Byte offset in `text` → character index in the line.
        let mut char_at: Vec<usize> = Vec::with_capacity(text.len() + 1);
        for (j, c) in chars[range.clone()].iter().enumerate() {
            let n = if *c == '\t' { 1 } else { c.len_utf8() };
            char_at.extend(std::iter::repeat_n(range.start + j, n));
        }
        char_at.push(range.end);
        let mut buf = rustybuzz::UnicodeBuffer::new();
        buf.push_str(&text);
        buf.set_direction(if rtl {
            rustybuzz::Direction::RightToLeft
        } else {
            rustybuzz::Direction::LeftToRight
        });
        buf.guess_segment_properties();
        let shaped = rustybuzz::shape(&self.face, &[], buf);
        // Clusters: their first byte, then the characters they cover.
        let mut starts: Vec<usize> = shaped.glyph_infos().iter().map(|i| i.cluster as usize).collect();
        starts.sort_unstable();
        starts.dedup();
        let mut placed: Vec<Placed> = Vec::with_capacity(starts.len());
        let mut pen = 0.0;
        for (info, pos) in shaped.glyph_infos().iter().zip(shaped.glyph_positions()) {
            let first = info.cluster as usize;
            let mut advance = f64::from(pos.x_advance) * self.scale;
            if char_at.get(first).is_some_and(|&j| chars[j] == '\t') {
                advance *= 4.0;
            }
            placed.push(Placed {
                gid: u16::try_from(info.glyph_id).unwrap_or(0),
                pen,
                at: Point::new(
                    pen + f64::from(pos.x_offset) * self.scale,
                    f64::from(pos.y_offset) * self.scale,
                ),
                advance,
                cluster: starts.binary_search(&first).unwrap_or(0),
            });
            pen += advance;
        }
        let chars_of = |k: usize| -> std::ops::Range<usize> {
            let a = char_at[starts[k]];
            let b = starts.get(k + 1).map_or(range.end, |&s| char_at[s]);
            a..b.max(a + 1)
        };
        // Does spacing glyph `i` join the next spacing glyph? Only in writings whose letters connect
        // (Arabic, the headline of Devanagari): touching serifs of Latin letters stay apart.
        let connects = |p: &Placed| char_at.get(starts[p.cluster]).is_some_and(|&j| joins_script(chars[j]));
        let spacing: Vec<usize> = (0..placed.len()).filter(|&i| placed[i].advance > 0.0).collect();
        let mut joins_next = vec![false; placed.len()];
        for w in spacing.windows(2) {
            let (a, b) = (placed[w[0]], placed[w[1]]);
            if !connects(&a) || !connects(&b) {
                continue;
            }
            if a.cluster != b.cluster {
                // In reading order: a letter that never joins the next one (ا د ر و…), or a zero-width
                // non-joiner between them, keeps them apart even where the font lets them touch.
                let (first, second) = if rtl { (b, a) } else { (a, b) };
                let (r1, r2) = (chars_of(first.cluster), chars_of(second.cluster));
                if !joins_next_letter(chars[r1.start])
                    || chars[r1.start.min(r2.start)..r1.start.max(r2.start)].contains(&'\u{200C}')
                {
                    continue;
                }
            }
            if let (Some(ga), Some(gb)) = (self.kglyph(a.gid), self.kglyph(b.gid)) {
                let la: Vec<Stroke> = ga.glyph.strokes.iter().map(|s| s.map(&|p| p + a.at)).collect();
                let lb: Vec<Stroke> = gb.glyph.strokes.iter().map(|s| s.map(&|p| p + b.at)).collect();
                joins_next[w[0]] = !super::model::join_ends(&la, &lb, b.at.x).is_empty()
                    || super::model::strokes_cross(&la, &lb);
            }
        }
        // Letters: clusters, and clusters joined to the one before them. A cluster of zero-width glyphs
        // only (the alef of a lam-alef drawn as two glyphs) belongs to the letter it is drawn on: the
        // next one in a right-to-left run, the one before in a left-to-right run.
        let n = placed.len();
        let cluster_end =
            |a: usize| (a + 1..n).find(|&i| placed[i].cluster != placed[a].cluster).unwrap_or(n);
        let zero_width = |a: usize, b: usize| placed[a..b].iter().all(|g| g.advance <= 0.0);
        let mut k = 0;
        while k < n {
            let mut end = cluster_end(k);
            while end < n {
                let last_spacing = (k..end).rev().find(|&i| placed[i].advance > 0.0);
                let joins = last_spacing.is_some_and(|i| joins_next[i]);
                let next = cluster_end(end);
                if joins || (if rtl { zero_width(k, end) } else { zero_width(end, next) }) {
                    end = next;
                    continue;
                }
                break;
            }
            out.push(self.letter(&placed[k..end], &joins_next[k..end], &chars_of, line));
            k = end;
        }
    }

    /// One letter (or joined letters) from its placed glyphs.
    fn letter(
        &self,
        glyphs: &[Placed],
        joins_next: &[bool],
        chars_of: &dyn Fn(usize) -> std::ops::Range<usize>,
        line: &str,
    ) -> ShapedGlyph {
        let origin = Point::new(glyphs[0].pen, 0.0);
        let advance: f64 = glyphs.iter().map(|g| g.advance).sum();
        let (lo, hi) = glyphs
            .iter()
            .map(|g| chars_of(g.cluster))
            .fold((usize::MAX, 0), |(lo, hi), r| (lo.min(r.start), hi.max(r.end)));
        let label: String = line.chars().skip(lo).take(hi - lo).collect();
        let mut key = self.key.clone_with(glyphs.len() as u64);
        for g in glyphs {
            key = key.u(u64::from(g.gid)).f(g.at.x - origin.x).f(g.at.y);
        }
        let parts = crate::cache::parts(&key, || {
            let sc = self.sc;
            let mut parts = Vec::new();
            let mut push = |kg: &KGlyph, d: Point| {
                let shift = kasnak_core::Affine::translate(d.x * sc.scale, -d.y * sc.scale);
                for mut p in glyph_parts(kg, sc, self.mode, self.underlay, self.font) {
                    p.path = p.path.transform(&shift);
                    if let Some(c) = &p.column {
                        p.column = Some(c.transform(&shift));
                    }
                    parts.push(p);
                }
            };
            // Spacing glyphs, joined ones as one, then marks.
            let mut chain: Vec<(&KGlyph, Point)> = Vec::new();
            for (g, &joins) in glyphs.iter().zip(joins_next).filter(|(g, _)| g.advance > 0.0) {
                let Some(kg) = self.kglyph(g.gid) else { continue };
                chain.push((kg, g.at - origin));
                if !joins {
                    match chain.len() {
                        1 => push(chain[0].0, chain[0].1),
                        _ => push(&KGlyph::joined(&chain, advance), Point::ZERO),
                    }
                    chain.clear();
                }
            }
            match chain.len() {
                0 => {}
                1 => push(chain[0].0, chain[0].1),
                _ => push(&KGlyph::joined(&chain, advance), Point::ZERO),
            }
            for g in glyphs.iter().filter(|g| g.advance <= 0.0) {
                if let Some(kg) = self.kglyph(g.gid) {
                    push(kg, g.at - origin);
                }
            }
            if self.spec.glyph_stitch == GlyphStitch::Outline {
                parts = crate::hollow::from_parts(&parts, self.spec, crate::hollow::OUTLINE_PASSES);
            }
            parts
        });
        ShapedGlyph {
            label,
            advance: advance * self.sc.scale,
            cluster_end: true,
            parts,
            chars: lo..hi,
            outline: None,
            cell: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rails_follow_width_and_never_fold() {
        let centre = vec![Point::new(0.0, 0.0), Point::new(10.0, 0.0)];
        let (a, b, _) = rails(&centre, &[1.0, 3.0], false);
        assert!((a[0].dist(b[0]) - 1.0).abs() < 1e-9);
        assert!((a[a.len() - 1].dist(b[b.len() - 1]) - 3.0).abs() < 1e-9);
        // A tight turn: the inner rail never runs backwards.
        let centre =
            vec![Point::new(0.0, 0.0), Point::new(5.0, 0.0), Point::new(5.2, 0.4), Point::new(0.0, 0.8)];
        let (a, b, c) = rails(&centre, &[2.0; 4], false);
        assert_eq!(a.len(), b.len());
        for rail in [&a, &b] {
            for i in 1..rail.len().min(c.len()) {
                assert!((rail[i] - rail[i - 1]).dot(c[i] - c[i - 1]) >= -1e-9);
            }
        }
    }
}
